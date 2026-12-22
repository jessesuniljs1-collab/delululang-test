//! The type & effect/authority judgment (spec §6.2–§6.5). THE HEART.
//!
//! Core soundness properties enforced here (audit §D, rules R-1…R-7):
//! - Effects arise ONLY from capability operations (T-CapOp) and `Secret.expose` (Declassify).
//!   A function holding no capability performs no effect; the row is a sound over-approximation.
//! - Rows are checked by *subset* at the function boundary (T-Fn): `ε_body ⊆ ε_declared`.
//!   Subsumption exists only here and at annotated lambdas — never inside unification (R-3).
//! - Capabilities are unforgeable: `Cap[R]`/`Root`/`Secret[T]` have no literal or constructor.
//! - Secrets do not launder: `Secret[T]` is not `T` (DL0602); opaque types have no
//!   `str`/`==`/serialization (DL0604/DL0605, R-5); `expose` carries `Declassify` (R-2).

use std::collections::{BTreeSet, HashMap, HashSet};

use delulu_diag::{Confidence, Diagnostic, Edit, Repair, Span};
use delulu_syntax::ast::*;

use crate::resolve::{DeclTable, FnSig, GKind, TypeDefKind};
use crate::ty::{Effect, ResourceKind, Row, RowVar, Type, TypeDefId};
use crate::unify::{InferCtx, UnifyError};

/// The prelude's free builtins (§11) — every name `check_builtin_call` intercepts, plus `None`,
/// which is intercepted as a bare name.
///
/// These are resolved at the call site BEFORE user scope. A module that declares
/// `fn parse_int(...)` therefore had its definition accepted and every call to it silently
/// routed to the builtin instead, and the only symptom was a type error at the call site
/// naming a type the author never wrote. `resolve.rs` refuses the redefinition (DL0302) so the
/// collision is reported where it is caused. See `HARDENING_CAMPAIGN.md` C11.
pub const PRELUDE_BUILTINS: &[&str] = &[
    "Ok",
    "Err",
    "Some",
    "None",
    "load",
    "assert",
    "assert_eq",
    "str",
    "len",
    "int",
    "float",
    "parse_int",
    "parse_float",
    "range",
    "push",
    "Map",
];

/// RW 2.36: the argument count of each prelude builtin that has no refusal of its own for it, and its usage as the refusal
/// writes it. `load`, `assert`, `assert_eq`, `range` and `Map` say their own; `None` is not called.
pub fn builtin_arity(name: &str) -> Option<(usize, &'static str)> {
    Some(match name {
        "Ok" => (1, "Ok(value)"),
        "Err" => (1, "Err(error)"),
        "Some" => (1, "Some(value)"),
        "str" => (1, "str(value)"),
        "len" => (1, "len(text_list_or_map)"),
        "int" => (1, "int(float)"),
        "float" => (1, "float(int)"),
        "parse_int" => (1, "parse_int(text)"),
        "parse_float" => (1, "parse_float(text)"),
        "push" => (2, "push(list, value)"),
        _ => return None,
    })
}

/// The builtin TYPE names [`Checker::lower_type`] intercepts before it ever consults user scope.
///
/// This list must stay in lockstep with the `match name.as_str()` arm in `lower_type`; the test
/// `every_builtin_type_name_is_refused_as_a_user_type` walks this constant, and
/// `no_builtin_type_name_resolves_to_a_user_definition` is the behavioural half.
///
/// Why refusing is the only honest answer (`HARDENING_CAMPAIGN.md` C23): a `type Int = Secret[Str]`
/// declaration was *accepted* and then had no effect whatsoever, because `Int` is matched before
/// `table.type_ix` is searched. The author got no diagnostic anywhere, and a later reader of that
/// file — human or agent — would reasonably conclude `Int` meant a secret throughout. For a
/// language whose entire premise is that a program's authority can be read off its source, a
/// declaration that silently means nothing is the worst possible outcome: it misleads review
/// without ever failing. `Root`, `Cap`, `Secret`, and `Plugin` are on this list, so the mislead
/// lands squarely on the authority-bearing types.
pub const PRELUDE_TYPES: &[&str] = &[
    "Int",
    "Float",
    "Bool",
    "Str",
    "Unit",
    "Root",
    "List",
    "Option",
    "Result",
    "Secret",
    "Cap",
    "ForeignPtr",
    "PyObj",
    "Plugin",
    "Verified",
    "Contained",
    "Map",
];

/// The core effect names [`Checker::lower_row`] intercepts before it consults `user_effects` —
/// mirroring [`PRELUDE_TYPES`] for the effect namespace, and kept in lockstep with
/// [`crate::ty::Effect::core_from_name`].
///
/// This is the C23 case that actually touches Authority. `effect Write` was accepted and did
/// nothing: every `! {Write}` row still meant the CORE `Write` effect, so an author who believed
/// they had declared a private effect had in fact written the one that grants filesystem and
/// console reach — and the authority report could not tell the reader otherwise, because by the
/// time it ran there was only ever one `Write`.
pub const CORE_EFFECT_NAMES: &[&str] =
    &["Read", "Write", "Net", "Clock", "Rand", "Declassify", "ForeignCall", "Load", "Async", "Actuate"];

/// What the checker learned about one function, for the authority report and reachability.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FnFacts {
    pub effects: BTreeSet<Effect>,
    pub cap_kinds: BTreeSet<ResourceKind>,
    pub callees: BTreeSet<String>,
    pub uses_secret: bool,
    pub declassifies: bool,
    pub pure: bool,
    /// Secret names requested via `root.secret("NAME")` — for the authority report.
    pub secret_names: BTreeSet<String>,
}

/// What a use asks of a type that is not settled where it is used (`Checker::needs`).
#[derive(Clone, Copy)]
enum Need {
    /// `-x`: a number.
    Negate,
    /// `len(x)`: a `Str`, a `List` or a `Map`.
    Count,
    /// `xs.sort()`: elements with an order.
    Sort,
    /// A `Map`'s key.
    Key,
    /// `str(x)` or an f-string's hole: nothing opaque.
    Text,
    /// `==`, `!=`, `assert_eq`, `contains`: nothing opaque and no function.
    Equal,
}

pub struct CheckResult {
    pub diags: Vec<Diagnostic>,
    pub facts: HashMap<String, FnFacts>,
    /// The effects of the functions each function hands to its caller, where it hands out any (AUTH-GIVEN-1): the caller's
    /// row shows them when it runs one, and the ceiling of the package that WROTE them has to.
    pub given: HashMap<String, BTreeSet<Effect>>,
    pub main_row: Option<BTreeSet<Effect>>,
    pub main_present: bool,
    /// Type of the last top-level binding checked (for the REPL). Keyed by fn name.
    pub fn_types: HashMap<String, Type>,
    /// Which `foreign` lib each `root.foreign(load)` call site binds (Stage 4, phase 4d). The
    /// grammar has no method type-argument syntax, so `[M]` in `root.foreign[M](load)` is inferred
    /// from context; the interpreter needs that resolved name to know which library to dlopen and
    /// which symbols to resolve. Keyed by the `Expr::Method` node id of the `root.foreign(..)` call.
    pub foreign_binds: HashMap<NodeId, String>,
    /// The post-check typed AST's per-node resolved type (Stage 6 / DIR §2.3). Every expression
    /// and block node carries the fully-substituted type the checker assigned it — the side table
    /// the AST comment always promised. Populated after the substitution is settled; keyed by
    /// `NodeId`. This is what DIR serializes so a Verified plugin can be re-checked without
    /// re-inferring.
    pub node_types: HashMap<NodeId, Type>,
    /// Each type definition's name, indexed by its `TypeDefId`: what a backend reading `node_types` needs to name a
    /// `Type::Sum` or a `Type::Record` (A10: an empty list of a user sum, filled by `push` later, on WASM).
    pub type_names: Vec<String>,
    /// The per-node resolved effect row, companion to `node_types` (DIR §2.3). The row is the
    /// resolved effect set the node performs; polymorphic tails that never bound to concrete
    /// effects are dropped (they contribute nothing observable — the boundary subset check in
    /// `check_fn` is the authoritative gate, and DIR re-verification replays it).
    pub node_rows: HashMap<NodeId, Row>,
    /// What each function's body PERFORMS, keyed like `facts` (`name`, or `Actor.member`), settled
    /// once inference is. `facts[..].effects` is the DECLARED row — the sound upper bound the
    /// authority report uses — and this is the other half: an editor shows both when they differ
    /// (P4-07), which is exactly when DL0501 (performs more) or DL0502 (declares more) fires.
    /// Never serialized and never read by the authority report, so it changes no output.
    pub performed: HashMap<String, BTreeSet<Effect>>,
    /// Send/spawn argument nodes that are statically-proven iso MOVES (Stage 7 phase 7i):
    /// what the runtime's `--debug-rcaps` verifies unaliased at each actor boundary.
    pub iso_moves: HashSet<NodeId>,
    /// Every `p.get(name)` call site, keyed by its `Expr::Method` node id: the function type `F` the
    /// program asked for, settled, and the class it asked it of (RW 4.95). Rule R-Get's runtime half —
    /// `row(export) ⊆ row(F)` with exact parameter and return types — needs `F`, and before this table
    /// the annotation never reached the run: the interpreter handed out any export by name, so a host
    /// typed a `! {Write}` export `! {}` and wrote a file from a function `authority` called pure.
    pub plugin_gets: HashMap<NodeId, PluginGet>,
    /// Every `load(host, path, grant)` call site, keyed by its `Expr::Call` node id: the class the program
    /// asked for, settled — `Type::Verified`, `Type::Contained`, or a variable no annotation pinned (RW 4.96).
    /// The runtime used to request Verified whatever the program wrote, so a `Plugin[Contained]` request
    /// either ran a Verified plugin under the other class's rules or was refused for a request never made.
    pub plugin_loads: HashMap<NodeId, Type>,
}

/// One `p.get(name)` site as inference settled it (RW 4.95): what the interpreter checks the loaded
/// export against before it hands out the callable — the `root.foreign` bind-site pattern.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginGet {
    /// The function type the program asked for — the annotation that pins `F` (deviation 4), through
    /// the final substitution. Anything still unresolved in it is refused at run time, never guessed.
    pub f: Type,
    /// The receiver's class marker, settled: `Type::Verified`, `Type::Contained`, or a variable no
    /// annotation pinned.
    pub class: Type,
}

/// Effect-row accumulator: concrete effects plus any polymorphic tails still in play.
/// Kept sound by resolving tails through the substitution before the boundary check.
#[derive(Clone, Default)]
struct RowAcc {
    effects: BTreeSet<Effect>,
    tails: BTreeSet<RowVar>,
}

impl RowAcc {
    fn add_effect(&mut self, e: Effect) {
        self.effects.insert(e);
    }
    fn add_row(&mut self, r: &Row) {
        self.effects.extend(r.effects.iter().cloned());
        if let Some(t) = r.tail {
            self.tails.insert(t);
        }
    }
    fn merge(&mut self, other: &RowAcc) {
        self.effects.extend(other.effects.iter().cloned());
        self.tails.extend(other.tails.iter().cloned());
    }
}

/// The genv maps a function's generics to fresh inference variables for this checking pass.
#[derive(Clone, Default)]
struct Genv {
    types: HashMap<String, Type>,
    rows: HashMap<String, RowVar>,
}

/// What a row boundary belongs to — `function `f`` or `test "name"` (Stage 8, phase 8a).
/// Carries exactly what DL0501/DL0502 and the `add_effect_to_row` repair need, so fns and
/// tests share one boundary check without synthesizing a fake `FnDecl`.
struct RowSubject<'a> {
    /// Leads the message: `function `f`` keeps every pre-Stage-8 diagnostic byte-identical.
    desc: String,
    /// Where "declared row is here" points (fn name / test name string).
    head_span: Span,
    row: Option<&'a RowExpr>,
    /// Insertion point for a fresh `! {…}` row when none was written.
    body_start: u32,
}

/// The names `p` binds, those of its parts included.
fn names_bound<'p>(p: &'p Pattern, into: &mut Vec<&'p Ident>) {
    match p {
        Pattern::Bind(n) => into.push(n),
        Pattern::Variant { fields, .. } => fields.iter().for_each(|f| names_bound(f, into)),
        Pattern::Wildcard(_) | Pattern::Lit(..) => {}
    }
}

pub fn check_module(module: &Module, table: &DeclTable) -> CheckResult {
    let mut checker = Checker {
        table,
        cx: InferCtx::new(),
        diags: Vec::new(),
        facts: HashMap::new(),
        performed_rows: HashMap::new(),
        fn_types: HashMap::new(),
        pending_foreign_binds: Vec::new(),
        pending_gets: Vec::new(),
        pending_loads: Vec::new(),
        cyclic_aliases: std::collections::HashSet::new(),
        poisoned: std::collections::HashSet::new(),
        node_types_raw: HashMap::new(),
        node_row_accs: HashMap::new(),
        too_large_at: None,
        var_names: VarNames::default(),
        const_types: HashMap::new(),
        const_fns: Vec::new(),
        pending_needs: Vec::new(),
        lower_in: None,
        given: HashMap::new(),
        recovered: module.recovered.iter().copied().collect(),
    };
    // BEFORE anything lowers a type: validate the alias declarations themselves. Cycles must be
    // known first (`lower_type` expands an alias by recursing, so a cycle is a stack overflow, not a
    // diagnostic), and an alias target must resolve where it is WRITTEN rather than only where it is
    // used. See `check_type_aliases`.
    checker.check_type_aliases(module);
    module.items.iter().for_each(|item| checker.names_once(item));
    // Top-level constants first, so a use anywhere sees the type its value has (CONST-UNCHECKED-1). Each has ONE type from
    // the start, settled by its value and by every use of it, before or after (CONST-TYPE-1): a use in an earlier
    // constant's value was given a type of its own that nothing compared with the real one.
    for item in &module.items {
        if let Item::Const(c) = item {
            // The type it writes, or that its spelling makes evident, so `let A = G(1)` above `let G = fn(x: Int) -> Int
            // { … }` is a call of a function. What is wrong with that type is said where the constant is checked.
            let said = checker.diags.len();
            let t = match crate::resolve::ConstSig::of(c).ty {
                Some(te) => checker.lower_type(&te, &Genv::default(), &mut FnFacts::default()),
                None => checker.cx.fresh_type(),
            };
            checker.diags.truncate(said);
            checker.const_types.insert(c.name.name.clone(), t);
        }
    }
    for item in &module.items {
        if let Item::Const(c) = item {
            checker.check_const(c);
        }
    }
    for item in &module.items {
        match item {
            Item::Fn(f) => checker.check_fn(f),
            // Stage 7 (phase 7e): T-Actor — fields, exactly one `new`, behaviors, sync fns.
            Item::Actor(a) => checker.check_actor(a),
            // Stage 8 (phase 8a): T-Test — typed like a Unit-returning fn, compiled out of
            // builds. Checked HERE so a broken test surfaces at `delulu check` — "compiled
            // out" must never mean "diagnosed never" (the kitchen rule's skip branch).
            Item::Test(t) => checker.check_test(t),
            _ => {}
        }
    }
    checker.check_const_authority();
    // The compile-time foreign fence (T-ForeignSig): every foreign signature must marshal.
    for item in &module.items {
        if let Item::Foreign(fd) = item {
            checker.check_foreign_decl(fd);
        }
    }
    // Resolve each `root.foreign(load)` call site's inferred lib type `M` now that the whole
    // program's substitution is settled (the annotation/use that pins `M` may occur anywhere in the
    // function body). A call whose handle never resolves to a concrete `Type::Foreign` is skipped —
    // such a program cannot call a method on the handle either, so the interpreter never needs it.
    let mut foreign_binds: HashMap<NodeId, String> = HashMap::new();
    for (id, tv) in &checker.pending_foreign_binds {
        if let Type::Foreign(name) = checker.cx.apply_type(&Type::Var(*tv)) {
            foreign_binds.insert(*id, name);
        }
    }
    // R-6a / DL0803 (Stage 6, audit F-6): a function-typed parameter ANYWHERE in `F` — including
    // nested inside a composite — at a `get` on a **Contained** plugin is a compile error. An
    // opaque module holding a funcref could invoke it at moments no caller's row accounts for, so
    // the rule is permanent, not a deferred feature. Decided here because the class and `F` are
    // only known once the whole module's substitution has settled.
    //
    // Verified plugins accept callbacks (rows composed per R-4) — their code is re-proved at load,
    // so the callback's row is real. The asymmetry IS the Verified/Contained split, in the types.
    // The rule is FAIL-CLOSED. R-6a is a security rule, so "we could not tell" must refuse, never
    // skip: an unresolved variable anywhere in `F` can be instantiated with a function type at some
    // call site — and because a generic's variables are instantiated FRESH per call site, the
    // body's own variable is never unified with the caller's argument. Without this, a closure
    // launders into an opaque module through a generic helper and R-6a never fires (DL1509).
    checker.settle_needs();
    let pending_gets = std::mem::take(&mut checker.pending_gets);
    // RW 4.95: each site's settled `F` and class, for the interpreter's R-Get — recorded for every site,
    // whatever its class, before the R-6a loop below skips the Verified ones.
    let plugin_gets: HashMap<NodeId, PluginGet> = pending_gets
        .iter()
        .map(|(id, _, f_var, class_ty)| {
            (*id, PluginGet { f: checker.cx.apply_type(&Type::Var(*f_var)), class: checker.cx.apply_type(class_ty) })
        })
        .collect();
    let plugin_loads: HashMap<NodeId, Type> =
        checker.pending_loads.iter().map(|(id, class)| (*id, checker.cx.apply_type(class))).collect();
    for (_, span, f_var, class_ty) in pending_gets {
        if !matches!(checker.cx.apply_type(&class_ty), Type::Contained) {
            continue;
        }
        let f = checker.cx.apply_type(&Type::Var(f_var));
        match &f {
            // A function-typed parameter that is CONCRETELY present: the R-6a refusal proper.
            Type::Fn { params, .. } if params.iter().any(type_contains_fn) => {
                checker.diags.push(
                    Diagnostic::error(
                        "DL0803",
                        "a function-typed value cannot be passed to a Contained plugin export — no callbacks, by rule R-6a",
                    )
                    .with_span(span, "this `get` types an export of an opaque module")
                    .with_secondary_span(
                        span,
                        "an opaque module holding a re-entry point into verified code could invoke it at times no caller's row accounts for",
                    ),
                );
            }
            // Concrete and function-free: the only accepting case.
            Type::Fn { .. } if !type_contains_var(&f) => {}
            // Everything else is underdetermined — refuse and demand a concrete signature.
            _ => {
                checker.diags.push(
                    Diagnostic::error(
                        "DL1509",
                        format!(
                            "a Contained plugin export's signature must be concrete at the `get` site — `{}` still contains an unresolved type, so rule R-6a cannot be decided here",
                            checker.ty(&f)
                        ),
                    )
                    .with_span(span, "annotate this `get` with a concrete function signature")
                    .with_secondary_span(
                        span,
                        "an unresolved type could be instantiated with a function type at some call site, which R-6a forbids for an opaque module — this refusal is fail-closed, never a guess",
                    ),
                );
            }
        }
    }

    let main_present = table.fns.contains_key("main");
    let main_row = checker.facts.get("main").map(|f| f.effects.clone());

    // Settle the DIR side tables now that the whole substitution is fixed: resolve every recorded
    // node type through the final substitution, and collapse each node's raw effect accumulator to
    // its resolved effect set (DIR §2.3). This runs after all functions are checked so that later
    // unifications are reflected in earlier nodes' types.
    let mut node_types: HashMap<NodeId, Type> = HashMap::with_capacity(checker.node_types_raw.len());
    let refused_before = checker.cx.too_large();
    let written_before = checker.cx.written();
    for (id, (raw, _)) in &checker.node_types_raw {
        node_types.insert(*id, checker.cx.apply_type(raw));
    }
    if !refused_before && checker.cx.too_large() {
        checker.too_large_at = refused_in_node_order(&checker.cx, &checker.node_types_raw, written_before);
    }
    let mut node_rows: HashMap<NodeId, Row> = HashMap::with_capacity(checker.node_row_accs.len());
    for (id, acc) in &checker.node_row_accs {
        node_rows.insert(*id, checker.resolve_row_acc(acc));
    }

    // Stage 7 (phases 7c–7f): the reference-capability pass — the SECOND checking axis, run
    // over the settled types so it never participates in unification (build-order deviation 4).
    let fn_types_settled: HashMap<String, Type> =
        checker.fn_types.iter().map(|(k, v)| (k.clone(), checker.cx.apply_type(v))).collect();
    // A type too large to write out (RW 2.3, D-V2-179) refuses the program: its types were settled only to their top
    // past the limit, and the second axis does not read them.
    let iso_moves = if checker.cx.too_large() {
        let mut d = Diagnostic::error(
            "DL0211",
            format!(
                "a type here is too large to check: written out it has more than {} parts (or the module's large types \
                 more than {} in all) — a value built from itself, like `Pair {{ l: a, r: a }}` at every step, doubles \
                 its type each time; give it a recursive type (`type Tree = Leaf | Node(Tree, Tree)`) instead",
                crate::unify::TYPE_PARTS_LIMIT,
                crate::unify::TYPE_PARTS_TOTAL
            ),
        );
        if let Some(span) = checker.too_large_at {
            d = d.with_span(span, "this type is too large to write out");
        }
        checker.diags.push(d);
        HashSet::new()
    } else {
        let (rcap_diags, iso_moves) = crate::rcap_check::check_rcaps(module, table, &node_types, &fn_types_settled);
        checker.diags.extend(rcap_diags);
        iso_moves
    };

    // A body's row tails settle only now; each resolves to the concrete effects it bound to.
    let performed: HashMap<String, BTreeSet<Effect>> = checker
        .performed_rows
        .iter()
        .map(|(k, acc)| {
            let mut effects = acc.effects.clone();
            for &t in &acc.tails {
                effects.extend(checker.cx.apply_row(&Row { effects: BTreeSet::new(), tail: Some(t) }).effects);
            }
            (k.clone(), effects)
        })
        .collect();

    CheckResult {
        diags: checker.diags,
        iso_moves,
        facts: checker.facts,
        given: checker.given,
        performed,
        main_row,
        main_present,
        fn_types: checker.fn_types,
        foreign_binds,
        plugin_gets,
        plugin_loads,
        node_types,
        type_names: table.types.iter().map(|t| t.name.clone()).collect(),
        node_rows,
    }
}

/// The node a settle refused as too large to write out (RW 2.3, D-V2-179), named the same on every run: the settle ran
/// in the table's order, so it is run again here in node order, counting rather than writing: the first node whose type
/// alone passes [`TYPE_PARTS_LIMIT`](crate::unify::TYPE_PARTS_LIMIT), or at which the large types, from what was
/// written before the settle, pass [`TYPE_PARTS_TOTAL`](crate::unify::TYPE_PARTS_TOTAL).
fn refused_in_node_order(cx: &InferCtx, raw: &HashMap<NodeId, (Type, Span)>, written_before: u64) -> Option<Span> {
    use crate::unify::{TYPE_PARTS_FREE, TYPE_PARTS_LIMIT, TYPE_PARTS_TOTAL};
    let mut nodes: Vec<(&NodeId, &(Type, Span))> = raw.iter().collect();
    nodes.sort_unstable_by_key(|(id, _)| id.0);
    let mut written = written_before;
    for (_, (t, span)) in nodes {
        let left = TYPE_PARTS_TOTAL.saturating_sub(written);
        let limit = TYPE_PARTS_LIMIT.min(usize::try_from(left).unwrap_or(usize::MAX)).max(TYPE_PARTS_FREE);
        match cx.parts_within(t, limit) {
            None => return Some(*span),
            Some(parts) if parts > TYPE_PARTS_FREE => written = written.saturating_add(parts as u64),
            Some(_) => {}
        }
    }
    None
}

/// Lower a **concrete** type expression (no generics in scope) against a module's declaration
/// table — the Stage-6 entry point for plugin-manifest export signature strings (spec §2.1). This
/// reuses the checker's own `lower_type` rule code, so a manifest signature means *exactly* what
/// the same text means in source. Any lowering error (unknown type, bad arity, unknown effect,
/// row variable — signatures are monomorphic) is returned as `Err`; the caller maps it to DL1501.
pub fn lower_export_signature(t: &delulu_syntax::ast::TypeExpr, table: &DeclTable) -> Result<Type, String> {
    let mut checker = Checker {
        table,
        cx: InferCtx::new(),
        diags: Vec::new(),
        facts: HashMap::new(),
        performed_rows: HashMap::new(),
        fn_types: HashMap::new(),
        pending_foreign_binds: Vec::new(),
        pending_gets: Vec::new(),
        pending_loads: Vec::new(),
        // A plugin-manifest signature is lowered against the HOST's already-validated decl table, so
        // no alias in scope here can be cyclic — `check_module` refused any that were. Empty is the
        // correct value, not a shortcut.
        cyclic_aliases: std::collections::HashSet::new(),
        poisoned: std::collections::HashSet::new(),
        node_types_raw: HashMap::new(),
        node_row_accs: HashMap::new(),
        too_large_at: None,
        var_names: VarNames::default(),
        const_types: HashMap::new(),
        const_fns: Vec::new(),
        pending_needs: Vec::new(),
        lower_in: None,
        given: HashMap::new(),
        recovered: std::collections::HashSet::new(),
    };
    let ty = checker.lower_type(t, &Genv::default(), &mut FnFacts::default());
    if let Some(d) = checker.diags.iter().find(|d| d.is_error()) {
        return Err(format!("{}: {}", d.code, d.message));
    }
    Ok(ty)
}

struct Checker<'a> {
    table: &'a DeclTable,
    cx: InferCtx,
    diags: Vec<Diagnostic>,
    facts: HashMap<String, FnFacts>,
    /// Each function body's row as inferred, tails unsettled; see [`CheckResult::performed`].
    performed_rows: HashMap<String, RowAcc>,
    fn_types: HashMap<String, Type>,
    /// `root.foreign(load)` call sites and the fresh handle var each produced, resolved to a
    /// concrete lib name after all functions are checked (see `check_module`).
    pending_foreign_binds: Vec<(NodeId, crate::ty::TypeVar)>,
    /// `p.get(name)` call sites (Stage 6): the site's node id (RW 4.95 — the interpreter's key), its
    /// span, the fresh `F` variable the annotation will pin, and the receiver's class marker. R-6a/DL0803
    /// is decided once inference settles (see `check_module`), because neither `F` nor the class is known
    /// when the method is checked; and the settled `F` is what the run's R-Get checks the export against.
    pending_gets: Vec<(NodeId, Span, crate::ty::TypeVar, Type)>,
    /// `load(..)` call sites (RW 4.96): the call's node id and the fresh class variable its `Plugin[C]` carries,
    /// settled in `check_module` for the interpreter's `load`.
    pending_loads: Vec<(NodeId, Type)>,
    /// DIR §2.3 side tables, recorded raw (pre-substitution) during checking and resolved once at
    /// the end of `check_module`. `node_types_raw` holds each node's assigned type (possibly with
    /// inference variables); `node_row_accs` holds each node's raw effect accumulator.
    /// Type aliases that participate in a cycle, by name. Populated once, before anything lowers a
    /// type, by [`Checker::check_type_aliases`]. `lower_type`'s alias arm EXPANDS the target by
    /// recursing, so a cycle there is unbounded recursion — `type A = A` plus one use of `A` aborted
    /// the compiler with a stack overflow (`HARDENING_CAMPAIGN.md` C54). Consulting this set is what
    /// makes that structurally impossible rather than merely diagnosed.
    cyclic_aliases: std::collections::HashSet<String>,
    /// Inference variables born from an error already reported (D-V2-19, poison propagation): the
    /// fresh type handed back for an unknown name, and the result of a call already refused. A
    /// callee whose type resolves to one of these is not reported again as DL0404 — the first
    /// diagnostic explains it. A variable from a generic or an unannotated binding is never here,
    /// so `fn apply[F](f: F, x: Int) { f(x) }` is still DL0404.
    poisoned: std::collections::HashSet<crate::ty::TypeVar>,
    node_types_raw: HashMap<NodeId, (Type, Span)>,
    node_row_accs: HashMap<NodeId, RowAcc>,
    /// Where a type was first too large to write out (RW 2.3, D-V2-179): the expression being checked, or the node
    /// being settled, when the inference context first refused one. The program is refused there with DL0211.
    too_large_at: Option<Span>,
    /// The names the author wrote for the rigid generics of the bodies checked (GENERIC-RIGID-1), so a mismatch names
    /// `T` and `e` rather than `'t0` and `'r0`.
    var_names: VarNames,
    /// Each top-level constant's type, as its value was checked (CONST-UNCHECKED-1): an unannotated constant has one
    /// type at every use, not a fresh one per use.
    const_types: HashMap<String, Type>,
    /// The constants whose value holds a function, each with where it is and what its value touches
    /// ([`Checker::check_const_authority`]).
    const_fns: Vec<(String, Span, FnFacts)>,
    /// What was asked of a type not settled yet ([`Checker::needs`]).
    pending_needs: Vec<(Need, Type, Span)>,
    /// The declared type whose fields are being lowered, when their names are to be read as it reads them (FIELD-SCOPE-1).
    lower_in: Option<TypeDefId>,
    /// Each function's [`Checker::given_effects`], when it has any.
    given: HashMap<String, BTreeSet<Effect>>,
    /// The parser's placeholders (`Module::recovered`, C13): each is typed unknown, its parse error already said.
    recovered: std::collections::HashSet<NodeId>,
}

/// Rigid generics' declared names, by variable number (GENERIC-RIGID-1).
#[derive(Default)]
struct VarNames {
    types: HashMap<u32, String>,
    rows: HashMap<u32, String>,
}

/// The declaration table's names, and the rigid generics' names beside them, for printing a type.
struct NamesWithVars<'a> {
    table: &'a DeclTable,
    vars: &'a VarNames,
}

impl crate::ty::TypeNames for NamesWithVars<'_> {
    fn type_name(&self, id: crate::ty::TypeDefId) -> Option<&str> {
        self.table.type_name(id)
    }
    fn type_var_name(&self, v: u32) -> Option<&str> {
        self.vars.types.get(&v).map(String::as_str)
    }
    fn row_var_name(&self, v: u32) -> Option<&str> {
        self.vars.rows.get(&v).map(String::as_str)
    }
}

/// Per-function-body checking context.
struct FnCtx {
    #[allow(dead_code)]
    name: String,
    genv: Genv,
    /// The return type of the INNERMOST function being checked, a lambda included (for `?` and `return`). LAMBDA-RET-1
    /// (D-V2-244): a lambda was checked with its enclosing function's here, while the runtime leaves the lambda alone. So
    /// `return` handed a value of the outer function's type to a caller promised the lambda's, a `! {Write}` function
    /// typed as `! {}` among them: a program `authority` called provably pure wrote to the console.
    ret: Type,
    /// True inside a lambda that writes no result type: `ret` is then a type variable that its `return`s, its `?`s and its
    /// last expression settle between them.
    ret_open: bool,
    /// Whether there is a function here for `return` to leave: false in a constant's value alone, outside any lambda in it.
    returns: bool,
    /// Local variable environment (name → type).
    locals: Vec<HashMap<String, Type>>,
    facts: FnFacts,
    /// How many `while`/`for` bodies enclose the statement being checked. `break`/`continue` are
    /// legal only when this is > 0 (Tier 1); a bare `break` at function level is DL0412.
    loop_depth: u32,
    /// DL0414 (D-V2-206): each scope's `let` and `var` bindings in the order bound, each with whether anything has read
    /// it. Kept beside `locals`, one entry a scope (`sync_lets` keeps the lengths equal).
    lets: Vec<Vec<LetUse>>,
    /// Per scope, a name's newest binding when that binding is a `let` or `var`: its place in `lets`. A parameter or
    /// pattern binding of the same name, bound later, takes the name back out.
    let_index: Vec<HashMap<String, usize>>,
    /// RW 2.46 (D-V2-222): per scope, what bound each local name, so `name = v` is refused unless a `var` bound it.
    binders: Vec<HashMap<String, Binder>>,
    /// When each name was last met in this body, read, written or bound (D-V2-207): DL0414's repair renames `x` to
    /// `_x` only where no `_x` is met inside the binding's scope.
    names: NameClock,
}

/// A clock over the names a body meets (D-V2-207). Every local read, every assignment and every binding goes through
/// [`FnCtx`]'s `lookup`, `lookup_to_assign` and `bind`, and a name that is not local (a function, a constant, a builtin,
/// a constructor) is asked of `lookup` first, so meeting a name there is meeting every use the body makes of it.
#[derive(Default)]
struct NameClock {
    now: std::cell::Cell<u64>,
    last: std::cell::RefCell<HashMap<String, u64>>,
}

impl NameClock {
    fn meet(&self, name: &str) {
        let t = self.now.get() + 1;
        self.now.set(t);
        let mut last = self.last.borrow_mut();
        match last.get_mut(name) {
            Some(at) => *at = t,
            None => {
                last.insert(name.to_string(), t);
            }
        }
    }
    /// Whether `name` was met after `since`.
    fn met_since(&self, name: &str, since: u64) -> bool {
        self.last.borrow().get(name).is_some_and(|&t| t > since)
    }
}

/// RW 2.46 (D-V2-222): what bound a local name. Only a `var` binding can be assigned (`x = v`, `x += v`); a field or an
/// index reached through any binding is written as the reference capability allows (DL1604), not by the binding's kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Binder {
    Var,
    /// `let`, with its statement's span: the statement starts at the keyword, which the repair rewrites.
    Let(Span),
    Param,
    Loop,
    Pattern,
}

impl Binder {
    /// What DL0207 calls the binding, and the label that says how to make the write possible.
    fn refusal(self, name: &str) -> (&'static str, String) {
        match self {
            Binder::Var => unreachable!("a `var` binding is assignable"),
            Binder::Let(_) => ("a `let` binding", format!("declare it `var {name}` to reassign it")),
            Binder::Param => ("a parameter", format!("bind a `var` from it (`var {name}2 = {name}`) and assign that")),
            Binder::Loop => ("a `for` loop's variable", format!("bind a `var` from it (`var {name}2 = {name}`) and assign that")),
            Binder::Pattern => ("a pattern's binding", format!("bind a `var` from it (`var {name}2 = {name}`) and assign that")),
        }
    }
}

/// One `let` or `var` binding (DL0414): its name, where it is written, whether a read has reached it, and each
/// assignment to it (`x = v`), which the repair renames with it.
struct LetUse {
    name: String,
    span: Span,
    read: std::cell::Cell<bool>,
    writes: std::cell::RefCell<Vec<Span>>,
    /// The name clock when it was bound: a name met after this, before its block closes, is met inside its scope.
    bound_at: u64,
}

impl FnCtx {
    fn push_scope(&mut self) {
        self.locals.push(HashMap::new());
        self.sync_lets();
    }
    /// Close the innermost scope, handing back its `let` and `var` bindings so the caller can name the unread ones.
    fn pop_scope(&mut self) -> Vec<LetUse> {
        self.sync_lets();
        self.locals.pop();
        self.let_index.pop();
        self.binders.pop();
        self.lets.pop().unwrap_or_default()
    }
    fn sync_lets(&mut self) {
        self.lets.resize_with(self.locals.len(), Vec::new);
        self.let_index.resize_with(self.locals.len(), HashMap::new);
        self.binders.resize_with(self.locals.len(), HashMap::new);
    }
    fn bind(&mut self, name: &str, ty: Type, binder: Binder) {
        self.names.meet(name);
        self.locals.last_mut().unwrap().insert(name.to_string(), ty);
        self.sync_lets();
        if let Some(index) = self.let_index.last_mut() {
            index.remove(name);
        }
        if let Some(binders) = self.binders.last_mut() {
            binders.insert(name.to_string(), binder);
        }
    }
    /// A `let` or `var` binding: bound as any other, and remembered so DL0414 can name it if nothing reads it.
    fn bind_let(&mut self, name: &str, ty: Type, span: Span, binder: Binder) {
        self.bind(name, ty, binder);
        let (Some(lets), Some(index)) = (self.lets.last_mut(), self.let_index.last_mut()) else { return };
        index.insert(name.to_string(), lets.len());
        lets.push(LetUse {
            name: name.to_string(),
            span,
            read: std::cell::Cell::new(false),
            writes: std::cell::RefCell::new(Vec::new()),
            bound_at: self.names.now.get(),
        });
    }
    /// An assignment `name = v` at `at`: the binding it reaches keeps the place, so a repair that renames the binding
    /// renames the assignment too (DL0414's `prefix-underscore`).
    fn note_write(&self, name: &str, at: Span) {
        for (i, scope) in self.locals.iter().enumerate().rev() {
            if scope.contains_key(name) {
                if let Some(&k) = self.let_index.get(i).and_then(|index| index.get(name)) {
                    if let Some(l) = self.lets.get(i).and_then(|lets| lets.get(k)) {
                        l.writes.borrow_mut().push(at);
                    }
                }
                return;
            }
        }
    }
    /// A read of `name`: its type, and the binding it reaches marked read (DL0414).
    fn lookup(&self, name: &str) -> Option<Type> {
        self.names.meet(name);
        for (i, scope) in self.locals.iter().enumerate().rev() {
            if let Some(t) = scope.get(name) {
                if let Some(&k) = self.let_index.get(i).and_then(|index| index.get(name)) {
                    if let Some(l) = self.lets.get(i).and_then(|lets| lets.get(k)) {
                        l.read.set(true);
                    }
                }
                return Some(t.clone());
            }
        }
        None
    }
    /// The type of `name` for an assignment to it, which writes and does not read: the binding is not marked. With it,
    /// what bound the name (RW 2.46): only a `var` binding may be assigned.
    fn lookup_to_assign(&self, name: &str) -> Option<(Type, Binder)> {
        self.names.meet(name);
        let (i, ty) = self.locals.iter().enumerate().rev().find_map(|(i, scope)| scope.get(name).map(|t| (i, t.clone())))?;
        // `bind` writes the binder beside the type, in the same scope, so this always finds one; the fallback, which no
        // program reaches (mutant M1194 survives for that reason), refuses rather than allows.
        let binder = self.binders.get(i).and_then(|b| b.get(name)).copied().unwrap_or(Binder::Param);
        Some((ty, binder))
    }
}

impl<'a> Checker<'a> {
    // ===== function checking ==============================================

    fn check_fn(&mut self, f: &FnDecl) {
        // A function is absent from the table only when `resolve` refused to register it and
        // already said why — a name that collides with a prelude builtin, today. Returning is
        // correct: there is no signature to check against, and the reason is already reported.
        // This was an `expect("fn in table")`, i.e. a host panic one skipped registration away,
        // and a host panic is never an acceptable answer to a bad program (Stage 9, D15).
        let Some(sig) = self.table.fns.get(&f.name.name).cloned() else {
            return;
        };
        let genv = self.make_body_genv(&sig);

        // Lower the signature.
        let param_types: Vec<Type> = f.params.iter().map(|p| self.lower_type(&p.ty, &genv, &mut FnFacts::default())).collect();
        let ret = match &f.ret {
            Some(t) => self.lower_type(t, &genv, &mut FnFacts::default()),
            None => Type::Unit,
        };
        let declared_row = match &f.row {
            Some(r) => self.lower_row(r, &genv),
            None => Row::pure(),
        };
        if f.name.name == "main" {
            self.check_main_signature(f, &param_types);
        }

        // Record the function's static type (rows never erase — invariant 3).
        let fn_ty = Type::Fn { params: param_types.clone(), ret: Box::new(ret.clone()), row: declared_row.clone() };
        self.fn_types.insert(f.name.name.clone(), fn_ty);

        let mut ctx = FnCtx {
            name: f.name.name.clone(),
            genv,
            ret: ret.clone(),
            ret_open: false,
            returns: true,
            locals: vec![HashMap::new()],
            facts: FnFacts::default(),
            loop_depth: 0,
            lets: Vec::new(),
            let_index: Vec::new(),
            binders: Vec::new(),
            names: NameClock::default(),
        };
        // Bind parameters, noting capability kinds they carry.
        for (p, ty) in f.params.iter().zip(&param_types) {
            self.note_caps_in(ty, &mut ctx.facts);
            ctx.bind(&p.name.name, ty.clone(), Binder::Param);
        }

        // Check the body; its value type must match the return type.
        let (body_ty, body_row) = self.check_block(&f.body, &mut ctx);
        self.expect_type(&ret, &body_ty, f.body.span, "function body type must match the return type");

        // Boundary check: ε_body ⊆ ε_declared (T-Fn), and unused declared effects (DL0502).
        let subj = RowSubject {
            desc: format!("function `{}`", f.name.name),
            head_span: f.name.span,
            row: f.row.as_ref(),
            body_start: f.body.span.start,
        };
        self.check_row_subset(&body_row, &declared_row, &subj);
        self.performed_rows.insert(f.name.name.clone(), body_row.clone());

        // Finalize facts: the function's authority is its declared row (sound upper bound).
        let mut facts = std::mem::take(&mut ctx.facts);
        facts.effects = self.resolved_effects(&declared_row);
        facts.pure = facts.effects.is_empty();
        facts.declassifies = facts.effects.contains(&Effect::Declassify);
        self.facts.insert(f.name.name.clone(), facts);

        // AUTH-GIVEN-1 (D-V2-247): what a function hands out is its package's code, whoever runs it.
        use delulu_syntax::ast::Rcap;
        let mut given = BTreeSet::new();
        self.given_effects(&ret, true, &mut given, &mut Vec::new());
        for (p, ty) in f.params.iter().zip(&param_types) {
            self.given_effects(ty, false, &mut given, &mut Vec::new());
            // Through a parameter it may write, it can leave a function behind too: `s.f = …`, `push(fs, …)`. A record or
            // a list that holds a function is a `ref` unless it says otherwise.
            let settled = self.cx.apply_type(ty);
            let held = |id| crate::rcap_check::components_of(self.table, id);
            let rcap = p.ty.written_rcap().or_else(|| crate::rcaps::default_rcap(&settled, &held));
            if !matches!(rcap, Some(Rcap::Val | Rcap::Box_ | Rcap::Tag)) {
                self.given_effects(ty, true, &mut given, &mut Vec::new());
            }
        }
        if !given.is_empty() {
            self.given.insert(f.name.name.clone(), given);
        }
    }

    // ===== actors (Stage 7 phase 7e: T-Actor / T-Ctor / T-Behavior / T-SyncMethod) ======

    /// Check an `actor` declaration (spec §4). `var` fields are actor-internal state — owned,
    /// isolated, reached only via the actor's own turn — NOT the banned module-level ambient
    /// `var`. Members check like functions with `self : ref ActorType` bound; parameter
    /// SENDABILITY (DL1601) is the rcap pass's rule, not this one (two axes, two owners).
    fn check_actor(&mut self, a: &ActorDecl) {
        let Some(adef) = self.table.actors.get(&a.name.name).cloned() else { return };

        // Actor generics: row-kinded when they appear as a row tail anywhere in a member
        // signature (the Promise[T] + `! e` pattern), type-kinded otherwise. Rigid in the members' bodies, as a
        // function's are in its own (GENERIC-RIGID-1): `spawn` picks them, the body holds for every pick.
        let row_kinded = actor_row_kinded_generics(&adef);
        let mut genv = Genv::default();
        let mut targs: Vec<Type> = Vec::new();
        for g in &adef.generics {
            if row_kinded.contains(g) {
                let v = self.rigid_row_named(g);
                genv.rows.insert(g.clone(), v);
            } else {
                let v = self.rigid_type_named(g);
                genv.types.insert(g.clone(), v.clone());
                targs.push(v);
            }
        }
        let self_ty = Type::Actor(a.name.name.clone(), targs);

        // Field types must lower cleanly (T-Actor).
        for (_, te, _) in &adef.fields {
            let _ = self.lower_type(te, &genv, &mut FnFacts::default());
        }

        // Construction is a send to the new actor (T-Ctor): checked like a behavior.
        self.check_actor_member(&a.name.name, "new", &a.ctor.params, &a.ctor.row, &a.ctor.body, None, &genv, &self_ty);
        for b in &a.behaviors {
            self.check_actor_member(&a.name.name, &b.name.name, &b.params, &b.row, &b.body, None, &genv, &self_ty);
        }
        for f in &a.fns {
            self.check_actor_member(&a.name.name, &f.name.name, &f.params, &f.row, &f.body, f.ret.as_ref(), &genv, &self_ty);
        }

        // Definite initialization (v0.7, flow-insensitive): `new` must assign every field —
        // a field read before any assignment would be a value from nowhere. Same fault
        // family as a missing record field (DL0405).
        let mut assigned = HashSet::new();
        collect_self_field_assigns(&a.ctor.body, &mut assigned);
        for (fname, _, _) in &adef.fields {
            if !assigned.contains(fname) {
                self.diags.push(
                    Diagnostic::error("DL0405", format!("actor `{}`'s constructor never assigns field `{fname}`", a.name.name))
                        .with_span(a.ctor.span, "every field must be assigned in `new`"),
                );
            }
        }
    }

    /// One actor member (ctor / behavior / sync fn), checked with `self : ref ActorType`.
    /// Facts and signature types register under `Actor.member` so authority reporting and
    /// the rcap pass see them like any function.
    #[allow(clippy::too_many_arguments)]
    fn check_actor_member(
        &mut self,
        actor: &str,
        member: &str,
        params: &[Param],
        row: &Option<RowExpr>,
        body: &Block,
        ret: Option<&TypeExpr>,
        genv: &Genv,
        self_ty: &Type,
    ) {
        let param_types: Vec<Type> = params.iter().map(|p| self.lower_type(&p.ty, genv, &mut FnFacts::default())).collect();
        let ret_ty = match ret {
            Some(t) => self.lower_type(t, genv, &mut FnFacts::default()),
            None => Type::Unit,
        };
        let declared_row = match row {
            Some(r) => self.lower_row(r, genv),
            None => Row::pure(),
        };
        let key = format!("{actor}.{member}");
        self.fn_types.insert(
            key.clone(),
            Type::Fn { params: param_types.clone(), ret: Box::new(ret_ty.clone()), row: declared_row.clone() },
        );
        let mut ctx = FnCtx {
            name: key.clone(),
            genv: genv.clone(),
            ret: ret_ty.clone(),
            ret_open: false,
            returns: true,
            locals: vec![HashMap::new()],
            facts: FnFacts::default(),
            loop_depth: 0,
            lets: Vec::new(),
            let_index: Vec::new(),
            binders: Vec::new(),
            names: NameClock::default(),
        };
        ctx.bind("self", self_ty.clone(), Binder::Param);
        for (p, ty) in params.iter().zip(&param_types) {
            self.note_caps_in(ty, &mut ctx.facts);
            ctx.bind(&p.name.name, ty.clone(), Binder::Param);
        }
        let (body_ty, body_row) = self.check_block(body, &mut ctx);
        if ret.is_some() {
            self.expect_type(&ret_ty, &body_ty, body.span, "method body type must match the return type");
        }
        self.check_member_row_subset(&body_row, &declared_row, body.span, &key);
        self.performed_rows.insert(key.clone(), body_row.clone());
        let mut facts = std::mem::take(&mut ctx.facts);
        facts.effects = self.resolved_effects(&declared_row);
        facts.pure = facts.effects.is_empty();
        facts.declassifies = facts.effects.contains(&Effect::Declassify);
        self.facts.insert(key, facts);
    }

    /// The T-Fn boundary check applied to an actor member: ε_body ⊆ ε_declared (DL0501).
    /// Member declarations carry no `FnDecl` shape, so this reports without the auto-repair
    /// edit machinery — the message still names the exact missing effects.
    fn check_member_row_subset(&mut self, body: &RowAcc, declared: &Row, span: Span, what: &str) {
        let declared_resolved = self.cx.apply_row(declared);
        let mut body_effects = body.effects.clone();
        let mut uncovered_tail = false;
        for &t in &body.tails {
            let r = self.cx.apply_row(&Row { effects: BTreeSet::new(), tail: Some(t) });
            body_effects.extend(r.effects.iter().cloned());
            if let Some(rt) = r.tail {
                if declared_resolved.tail != Some(rt) {
                    uncovered_tail = true;
                }
            }
        }
        let missing: Vec<Effect> = body_effects.iter().filter(|e| !declared_resolved.effects.contains(*e)).cloned().collect();
        if !missing.is_empty() || uncovered_tail {
            let list = missing.iter().map(|e| e.name()).collect::<Vec<_>>().join(", ");
            let msg = if missing.is_empty() {
                format!("`{what}` performs effects its declared row does not cover")
            } else {
                format!("`{what}` performs effect(s) not in its declared row: {list}")
            };
            self.diags.push(Diagnostic::error("DL0501", msg).with_span(span, "declare these effects in the member's row"));
        }
    }

    /// T-Spawn (spec §4): `spawn A(ā)` — `ā` match `A.new`'s params; type `tag A`; row
    /// `{Async} ∪ row(A.new)`. Generics instantiate fresh per spawn site (type-kinded flow
    /// into the actor reference's arguments; row-kinded get fresh row variables, R-4-style).
    fn check_spawn(&mut self, actor: &Path, args: &[Expr], span: Span, ctx: &mut FnCtx) -> (Type, RowAcc) {
        let mut acc = RowAcc::default();
        let arg_tys: Vec<(Type, Span)> = args
            .iter()
            .map(|a| {
                let (t, r) = self.check_expr(a, ctx);
                acc.add_row_acc(&r);
                (self.cx.apply_type(&t), a.span())
            })
            .collect();
        let name = actor.segs.last().expect("path has segments").name.clone();
        let Some(adef) = self.table.actors.get(&name).cloned() else {
            self.diags.push(
                Diagnostic::error("DL0301", format!("unknown actor `{}`", actor.dotted()))
                    .with_span(span, "`spawn` needs an actor declared in this module"),
            );
            return (self.cx.fresh_type(), acc);
        };
        let row_kinded = actor_row_kinded_generics(&adef);
        let mut agenv = Genv::default();
        let mut targs: Vec<Type> = Vec::new();
        for g in &adef.generics {
            if row_kinded.contains(g) {
                let v = self.cx.fresh_row_var();
                agenv.rows.insert(g.clone(), v);
            } else {
                let v = self.cx.fresh_type();
                agenv.types.insert(g.clone(), v.clone());
                targs.push(v);
            }
        }
        if adef.ctor_params.len() != arg_tys.len() {
            self.diags.push(
                Diagnostic::error(
                    "DL0403",
                    format!("`{name}.new` expects {} argument(s), found {}", adef.ctor_params.len(), arg_tys.len()),
                )
                .with_span(span, "wrong number of constructor arguments"),
            );
        }
        for (p, (at, aspan)) in adef.ctor_params.iter().zip(&arg_tys) {
            let expected = self.lower_type(&p.ty, &agenv, &mut ctx.facts);
            self.expect_type(&expected, at, *aspan, "spawn argument type mismatch");
        }
        acc.add_effect(Effect::Async);
        if let Some(r) = &adef.ctor_row {
            let row = self.lower_row(r, &agenv);
            acc.add_row(&row);
        }
        ctx.facts.callees.insert(format!("{name}.new"));
        (Type::Actor(name, targs), acc)
    }

    // ===== the foreign marshallability fence (T-ForeignSig, spec §3) ======

    /// Check every parameter and return type of every function in a `foreign` block. This is the
    /// actual compile-time security surface of Stage 4 (playbook 4b): it must be bulletproof.
    fn check_foreign_decl(&mut self, fd: &ForeignDecl) {
        for f in &fd.fns {
            for p in &f.params {
                self.check_marshallable(&p.ty);
            }
            if let Some(ret) = &f.ret {
                self.check_marshallable(ret);
            }
        }
    }

    /// `M(τ)`: only `Int Float Bool Str Unit ForeignPtr` marshal (DL1301 otherwise, span on the
    /// offending type). A function type *anywhere* (including nested) is the no-callbacks rule
    /// (DL1302, R-6a) and takes priority over DL1301.
    ///
    /// Both diagnostics are emitted with **no repairs** — they are `requires_human` situations
    /// (spec §7), and DL1301 must NEVER suggest `expose` to launder a secret across the FFI
    /// (criterion 3). An empty repair list satisfies both, and matches how every other
    /// `requires_human` code in the compiler is emitted.
    fn check_marshallable(&mut self, t: &TypeExpr) {
        // R-6a / invariant 22: no function pointer crosses the boundary, at any depth → DL1302.
        if let Some(fspan) = first_fn_type(t) {
            self.diags.push(
                Diagnostic::error(
                    "DL1302",
                    "a function-typed value cannot cross the foreign boundary — no callbacks, by rule R-6a",
                )
                .with_span(fspan, "unverifiable code must never hold a re-entry point into verified code")
                .with_secondary_span(t.span(), "in this foreign signature type"),
            );
            return;
        }
        // An alias standing in for a function type is still the no-callbacks rule: R-6a is about
        // what the type MEANS, and `type F = fn(Int) -> Int` means a re-entry point. Reporting it as
        // "F does not marshal" would be true and useless.
        if let Some(fspan) = self.alias_chain_reaches_fn(t) {
            self.diags.push(
                Diagnostic::error(
                    "DL1302",
                    "a function-typed value cannot cross the foreign boundary — no callbacks, by rule R-6a",
                )
                .with_span(t.span(), "this alias expands to a function type")
                .with_secondary_span(fspan, "the function type is declared here"),
            );
            return;
        }
        if !is_marshallable_type_expr(t) {
            // An alias whose expansion WOULD marshal is the confusing case (`HARDENING_CAMPAIGN.md`
            // C24): `type Meters = Int` reads as an Int everywhere else in the language, so the bare
            // "only Int, Float, … marshal" message looked like the compiler had lost track of what
            // `Meters` was. Foreign signatures are matched by NAME, deliberately — the interpreter's
            // `lower_foreign_sig` and the WASM host share exactly one lowering and neither can see
            // this module's aliases, so expanding here and not there is how ABI confusion starts.
            // Name the rule, and hand over the edit.
            if let Some(target) = self.marshallable_alias_target(t) {
                let span = t.span();
                self.diags.push(
                    Diagnostic::error(
                        "DL1301",
                        format!(
                            "`{}` is an alias for `{target}`, and a foreign signature must name the marshallable type directly",
                            render_type_expr(t)
                        ),
                    )
                    .with_span(
                        span,
                        format!("write `{target}` here — both engines marshal by type name through one shared path that cannot see module aliases"),
                    )
                    .with_repair(Repair {
                        id: "name-the-marshallable-type",
                        confidence: Confidence::Exact,
                        authority_widening: false,
                        requires_human: false,
                        edits: vec![Edit {
                            file: span.file,
                            start_byte: span.start,
                            end_byte: span.end,
                            insert: target,
                        }],
                        reason: None,
                    }),
                );
                return;
            }
            self.diags.push(
                Diagnostic::error(
                    "DL1301",
                    format!("type `{}` cannot be marshalled across the foreign boundary", render_type_expr(t)),
                )
                .with_span(t.span(), "only Int, Float, Bool, Str, Unit, and ForeignPtr marshal"),
            );
        }
    }

    /// Walk a single-segment alias chain and return the marshallable builtin it ultimately names.
    ///
    /// The walk is BOUNDED, and it is kept bounded even though `check_type_aliases` now refuses a
    /// cyclic alias outright (C54): this runs on the foreign-signature path, the bound costs nothing,
    /// and a resolver that cannot loop is worth more than one that relies on an earlier pass having
    /// run. 32 hops is far past any real alias chain.
    fn marshallable_alias_target(&self, t: &TypeExpr) -> Option<String> {
        let mut cur = t.clone();
        for _ in 0..32 {
            let TypeExpr::Named { path, args, .. } = &cur else { return None };
            if path.segs.len() != 1 || !args.is_empty() {
                return None;
            }
            let name = path.segs[0].name.clone();
            if MARSHALLABLE_TYPE_NAMES.contains(&name.as_str()) {
                return Some(name);
            }
            let &id = self.table.type_ix.get(&name)?;
            match &self.table.type_def(id).kind {
                TypeDefKind::Alias(inner) => cur = inner.clone(),
                _ => return None,
            }
        }
        None
    }

    /// The span of the function type an alias chain expands to, if any (same bounded walk as
    /// [`Self::marshallable_alias_target`], same reason).
    fn alias_chain_reaches_fn(&self, t: &TypeExpr) -> Option<Span> {
        let mut cur = t.clone();
        for _ in 0..32 {
            match &cur {
                TypeExpr::Fn { span, .. } => return Some(*span),
                TypeExpr::Named { path, args, .. } if path.segs.len() == 1 && args.is_empty() => {
                    let name = &path.segs[0].name;
                    if MARSHALLABLE_TYPE_NAMES.contains(&name.as_str()) {
                        return None;
                    }
                    let &id = self.table.type_ix.get(name)?;
                    match &self.table.type_def(id).kind {
                        TypeDefKind::Alias(inner) => cur = inner.clone(),
                        _ => return None,
                    }
                }
                _ => return None,
            }
        }
        None
    }

    /// Validate every type ALIAS declaration, before any type is lowered. Two rules, in this order
    /// because the second is unsafe without the first.
    ///
    /// **1. An alias chain may not cycle** (`HARDENING_CAMPAIGN.md` C54, reshaping C16). `lower_type`
    /// expands an alias by recursing into its target, so a cycle is unbounded recursion. `type A = A`
    /// with a single use of `A` aborted the compiler — `has overflowed its stack`, exit
    /// `0xC00000FD` — and so did `type A = B; type B = A` and `type A = List[A]`. This was a hard
    /// crash on ordinary input, which for anything that compiles code it did not write (an editor, a
    /// CI runner, a registry) is a denial of service.
    ///
    /// C16 recorded cyclic aliases as *hygiene* on the evidence that 5000-deep terminating chains
    /// resolve and secrets cannot launder through a cycle. Both of those hold. What that pass never
    /// tested was a cycle that is actually USED, and the declaration alone is harmless precisely
    /// because nothing lowers it. The verdict was right about what it measured and wrong about the
    /// class.
    ///
    /// Note what the crash was invisible to: a stack overflow aborts the process without producing
    /// `panicked at`, so the no-panic sweeps — which match that message (D44c) — could not see it.
    /// That is the third time a gate has been blind to the failure it exists to catch.
    ///
    /// **Only alias→alias edges can cycle**, which is what makes the graph small: a reference to a
    /// record or a sum terminates, because `lower_type` returns `Type::Record`/`Type::Sum` for those
    /// without expanding anything.
    ///
    /// **2. An alias target must resolve where it is WRITTEN** (C53). `type Meters = Metres` — a
    /// typo — used to check clean, with DL0301 arriving only at a use site; in a library whose own
    /// code never uses the alias, the diagnostic landed on a consumer who did not make the mistake.
    /// This is the C11/C23 family: a declaration accepted and then silently inert. Lowering the
    /// target here reports it at the declaration, and reuses the real resolver rather than
    /// duplicating its notion of what names exist.
    fn check_type_aliases(&mut self, module: &Module) {
        use delulu_syntax::ast::TypeDeclKind;

        // The alias graph: alias name -> the alias names its target mentions, anywhere.
        // "Anywhere" and not just at the head, because `type A = List[A]` recurses through an
        // argument just as surely as `type A = A` recurses through the head.
        let mut targets: Vec<(&Ident, &TypeExpr)> = Vec::new();
        for item in &module.items {
            if let Item::Type(td) = item {
                if let TypeDeclKind::Alias(t) = &td.kind {
                    targets.push((&td.name, t));
                }
            }
        }
        if targets.is_empty() {
            return;
        }
        let is_alias = |name: &str| {
            self.table.type_ix.get(name).is_some_and(|&id| matches!(self.table.type_def(id).kind, TypeDefKind::Alias(_)))
        };
        let mut edges: HashMap<String, Vec<String>> = HashMap::new();
        for (name, t) in &targets {
            let mut mentioned = Vec::new();
            collect_named_types(t, &mut mentioned);
            mentioned.retain(|n| is_alias(n));
            edges.insert(name.name.clone(), mentioned);
        }

        // Depth-first cycle detection over that graph. `on_stack` is the current path, so any edge
        // back into it closes a cycle — including a self-edge.
        let mut cyclic: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (name, _) in &targets {
            let mut on_stack: Vec<String> = Vec::new();
            let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
            find_alias_cycle(&name.name, &edges, &mut on_stack, &mut seen, &mut cyclic);
        }

        // One diagnostic per declaration that participates, pointing at the declaration a reader can
        // actually edit, and naming the chain so a multi-step cycle is followable.
        for (name, _) in &targets {
            if !cyclic.contains(&name.name) {
                continue;
            }
            let mut chain = vec![name.name.clone()];
            let mut cur = name.name.clone();
            for _ in 0..32 {
                let Some(next) = edges.get(&cur).and_then(|v| v.iter().find(|n| cyclic.contains(*n))) else {
                    break;
                };
                if chain.len() > 1 && *next == chain[0] {
                    chain.push(next.clone());
                    break;
                }
                chain.push(next.clone());
                cur = next.clone();
            }
            self.diags.push(
                Diagnostic::error(
                    "DL0304",
                    format!(
                        "type alias `{}` is part of a cycle ({}) — an alias must eventually name a \
                         real type, and expanding this one would never terminate",
                        name.name,
                        chain.join(" = ")
                    ),
                )
                .with_span(name.span, "this alias expands to itself"),
            );
        }
        self.cyclic_aliases = cyclic;

        // Now the targets can be lowered safely: `lower_type`'s alias arm consults
        // `cyclic_aliases` and refuses to recurse, so the pass below cannot overflow.
        for (name, t) in targets {
            if self.cyclic_aliases.contains(&name.name) {
                continue; // already reported; lowering adds nothing but noise
            }
            let mut genv = Genv::default();
            if let Some(&id) = self.table.type_ix.get(&name.name) {
                for g in self.table.type_def(id).generics.clone() {
                    genv.types.insert(g, self.cx.fresh_type());
                }
            }
            self.lower_type(t, &genv, &mut FnFacts::default());
        }
    }

    fn make_genv(&mut self, sig: &FnSig) -> Genv {
        self.genv_for(sig, false)
    }

    /// The generics of the function whose BODY is being checked: rigid (GENERIC-RIGID-1, D-V2-184). The caller picks
    /// `T` and `e`; the body must hold for every choice, so it may not decide either — not `T := Int`, not `e := {}`.
    fn make_body_genv(&mut self, sig: &FnSig) -> Genv {
        self.genv_for(sig, true)
    }

    fn rigid_type_named(&mut self, name: &str) -> Type {
        let t = self.cx.fresh_rigid_type();
        if let Type::Var(crate::ty::TypeVar(v)) = t {
            self.var_names.types.insert(v, name.to_string());
        }
        t
    }

    fn rigid_row_named(&mut self, name: &str) -> RowVar {
        let v = self.cx.fresh_rigid_row_var();
        self.var_names.rows.insert(v.0, name.to_string());
        v
    }

    fn genv_for(&mut self, sig: &FnSig, rigid: bool) -> Genv {
        let mut genv = Genv::default();
        for g in &sig.generics {
            match sig.gkinds.get(g).copied().unwrap_or(GKind::Type) {
                GKind::Type => {
                    let v = if rigid { self.rigid_type_named(g) } else { self.cx.fresh_type() };
                    genv.types.insert(g.clone(), v);
                }
                GKind::Row => {
                    let v = if rigid { self.rigid_row_named(g) } else { self.cx.fresh_row_var() };
                    genv.rows.insert(g.clone(), v);
                }
            }
        }
        genv
    }

    /// T-Test (Stage 8, phase 8a): a `test` body types like a `Unit`-returning fn with
    /// `test_root: Root` bound; the declared row (omitted = pure) bounds the body — the same
    /// DL0501 boundary and `add_effect_to_row` repair as everywhere else. Facts are
    /// deliberately NOT recorded: tests are compiled out of builds (invariant 41), so they
    /// must never appear in authority reports (invariant 38 keeps prior output byte-stable).
    /// A top-level constant (`let NAME[: T] = value`, CONST-UNCHECKED-1, 2026-10-24). Its value is checked as an
    /// expression with nothing in scope but the module's items, held to its declared type, and must be pure: the
    /// runtime evaluates every constant before `main` (`eval_consts`), where nothing holds authority and no row is
    /// declared. Until this, the item loop passed constants with `_ => {}`: a value was never typed, resolved or
    /// held to a row, so `let W = spawn Worker()` performed `Async` no report named.
    fn check_const(&mut self, c: &ConstDecl) {
        let genv = Genv::default();
        let mut ctx = FnCtx {
            name: format!("constant `{}`", c.name.name),
            genv,
            ret: Type::Unit,
            ret_open: false,
            returns: false,
            locals: vec![HashMap::new()],
            facts: FnFacts::default(),
            loop_depth: 0,
            lets: Vec::new(),
            let_index: Vec::new(),
            binders: Vec::new(),
            names: NameClock::default(),
        };
        let (ty, row) = self.check_expr(&c.value, &mut ctx);
        let ty = match &c.ty {
            Some(te) => {
                let declared = self.lower_type(te, &ctx.genv, &mut FnFacts::default());
                self.expect_type(&declared, &ty, c.value.span(), "a constant's value must match its declared type");
                declared
            }
            None => ty,
        };
        if let Some(used) = self.const_types.get(&c.name.name).cloned() {
            self.expect_type(&used, &ty, c.value.span(), "a constant's value must match how an earlier constant uses it");
        }
        // What another module will take this constant's type to be, from its spelling (`resolve::evident_type`), is what it
        // is. A lambda that writes no row reads as pure there, and one that calls an effectful parameter is not.
        if c.ty.is_none() {
            if let Some(te) = crate::resolve::evident_type(&c.value) {
                let evident = self.lower_type(&te, &ctx.genv, &mut FnFacts::default());
                let why = "a constant is known elsewhere by what its value writes, so an effectful function writes its row";
                self.expect_type(&evident, &ty, c.value.span(), why);
            }
        }
        // A function is a value's only way to carry authority out of a constant: nothing else a constant can hold does.
        if self.opaque_for(&self.cx.apply_type(&ty), true, &mut HashSet::new()) {
            self.const_fns.push((c.name.name.clone(), c.value.span(), std::mem::take(&mut ctx.facts)));
        }
        let mut effects = row.effects.clone();
        let mut open = false;
        for &t in &row.tails {
            let r = self.cx.apply_row(&Row { effects: BTreeSet::new(), tail: Some(t) });
            effects.extend(r.effects.iter().cloned());
            open |= r.tail.is_some();
        }
        if !effects.is_empty() || open {
            let list = effects.iter().map(|e| e.name()).collect::<Vec<_>>().join(", ");
            let what = if effects.is_empty() { "may perform an effect".to_string() } else { format!("performs `{list}`") };
            self.diags.push(
                Diagnostic::error(
                    "DL0501",
                    format!(
                        "constant `{}`'s value {what}: a constant is evaluated before `main`, holding no authority and \
                         declaring no row, so its value must be pure — compute it in a function that declares the effect",
                        c.name.name
                    ),
                )
                .with_span(c.value.span(), "this value is evaluated before `main`"),
            );
        }
        // AUTH-GIVEN-1: whoever imports the module runs what the constant holds.
        let mut given = BTreeSet::new();
        self.given_effects(&ty, true, &mut given, &mut Vec::new());
        if !given.is_empty() {
            self.given.insert(c.name.name.clone(), given);
        }
        self.const_types.insert(c.name.name.clone(), ty);
    }

    /// A constant may hold a function only if that function touches no authority (CONST-FACTS-1, D-V2-245).
    ///
    /// `delulu authority` walks from `main` through the functions it calls. A function held by a constant is none of
    /// those, so `let GRAB = fn(r: Root) -> Secret[Str] { r.secret(\"KEY\") }` minted a secret that no report named, and no
    /// grant line did. Everything the value names is asked, through every function it reaches; one that is another module's
    /// cannot be, and is refused. A pure function of data (`fn(x: Int) -> Int { x * 2 }`) is what a constant may hold.
    fn check_const_authority(&mut self) {
        for (name, span, facts) in std::mem::take(&mut self.const_fns) {
            let mut why: Option<String> = None;
            let mut seen: HashSet<String> = HashSet::new();
            let mut queue: Vec<(Option<String>, FnFacts)> = vec![(None, facts)];
            while let Some((through, f)) = queue.pop() {
                let by = through.map(|t| format!(", through `{t}`")).unwrap_or_default();
                if let Some(k) = f.cap_kinds.iter().next() {
                    why = Some(format!("uses the capability `{}`{by}", k.name()));
                } else if let Some(s) = f.secret_names.iter().next() {
                    why = Some(format!("asks for the secret `{s}`{by}"));
                } else if f.uses_secret || f.declassifies {
                    why = Some(format!("handles a secret{by}"));
                }
                if why.is_some() {
                    break;
                }
                for callee in &f.callees {
                    if !seen.insert(callee.clone()) {
                        continue;
                    }
                    match self.facts.get(callee) {
                        Some(cf) => queue.push((Some(callee.clone()), cf.clone())),
                        None => why = Some(format!("calls `{callee}`, whose authority is not known here")),
                    }
                }
            }
            if let Some(why) = why {
                self.diags.push(
                    Diagnostic::error(
                        "DL0305",
                        format!(
                            "constant `{name}` holds a function that {why}: a constant is data, and `delulu authority` reads \
                             what a program can do from its functions — write it as one, `fn {}(…)`",
                            name.to_lowercase()
                        ),
                    )
                    .with_span(span, "this function touches authority"),
                );
            }
        }
    }

    fn check_test(&mut self, t: &TestDecl) {
        let genv = Genv::default();
        let declared_row = match &t.row {
            Some(r) => self.lower_row(r, &genv),
            None => Row::pure(),
        };
        let mut ctx = FnCtx {
            name: format!("test \"{}\"", t.name),
            genv,
            ret: Type::Unit,
            ret_open: false,
            returns: true,
            locals: vec![HashMap::new()],
            facts: FnFacts::default(),
            loop_depth: 0,
            lets: Vec::new(),
            let_index: Vec::new(),
            binders: Vec::new(),
            names: NameClock::default(),
        };
        // The runner (8g) scopes this Root by the test manifest; the TYPE is just Root.
        self.note_caps_in(&Type::Root, &mut ctx.facts);
        ctx.bind("test_root", Type::Root, Binder::Param);

        let (body_ty, body_row) = self.check_block(&t.body, &mut ctx);
        self.expect_type(&Type::Unit, &body_ty, t.body.span, "a test body must produce `Unit`");

        let subj = RowSubject {
            desc: format!("test \"{}\"", t.name),
            head_span: t.name_span,
            row: t.row.as_ref(),
            body_start: t.body.span.start,
        };
        self.check_row_subset(&body_row, &declared_row, &subj);
    }

    /// `main` is called with exactly one argument, the program's `Root` — the interpreter's
    /// `call_fn("main", vec![root])` — and every capability is derived from it (§5.1: "All authority
    /// originates in the `Root` value passed to `main`"). So `main` takes no parameter, or one of type
    /// `Root`, and nothing else.
    ///
    /// Nothing checked this. `fn main(r: Cap[FsRead], w: Cap[FsWrite])` checked clean, its authority
    /// report asked for `fs.read=PATH` as if a capability could arrive from nowhere, and at run time
    /// the `Root` landed in `r` and the first method call faulted as DL0907 — "checker bug", which is
    /// what it was: the checker had accepted a program the runtime cannot run. `fn main(n: Int)`
    /// bound the `Root` to an `Int`. Found by the AI usability benchmark (V2 P4-08), where a model
    /// with no documentation wrote exactly the first signature.
    fn check_main_signature(&mut self, f: &FnDecl, param_types: &[Type]) {
        if let Some(extra) = f.params.get(1) {
            self.diags.push(
                Diagnostic::error(
                    "DL0403",
                    format!(
                        "`main` is called with one argument, the program's `Root`, but it declares {} parameters",
                        f.params.len()
                    ),
                )
                .with_span(extra.ty.span(), "`main` receives nothing here"),
            );
        }
        if let (Some(p), Some(ty)) = (f.params.first(), param_types.first()) {
            if *ty != Type::Root {
                self.diags.push(
                    Diagnostic::error(
                        "DL0401",
                        format!(
                            "`main`'s parameter receives the program's `Root`, but it is declared `{}` — declare \
                             `{}: Root` and derive what it needs from it (`root.fs_read(\"./data\")`): all \
                             authority originates in the `Root` (§5.1)",
                            self.ty(ty),
                            p.name.name
                        ),
                    )
                    .with_span(p.ty.span(), "this receives the `Root`"),
                );
            }
        }
    }

    /// The subset check at the function boundary (T-Fn). Emits DL0501 (undeclared effect,
    /// with an authority-widening repair) and DL0502 (declared-but-unused, narrowing repair).
    fn check_row_subset(&mut self, body: &RowAcc, declared: &Row, subj: &RowSubject) {
        // Resolve body tails through the substitution; a tail equal to the declared row's tail
        // is covered, anything else contributes possibly-unknown effects.
        let declared_resolved = self.cx.apply_row(declared);
        let mut body_effects = body.effects.clone();
        let mut uncovered_tail = false;
        for &t in &body.tails {
            let r = self.cx.apply_row(&Row { effects: BTreeSet::new(), tail: Some(t) });
            body_effects.extend(r.effects.iter().cloned());
            if let Some(rt) = r.tail {
                if declared_resolved.tail != Some(rt) {
                    uncovered_tail = true;
                }
            }
        }

        let missing: Vec<Effect> = body_effects.difference(&declared_resolved.effects).cloned().collect();
        if !missing.is_empty() || uncovered_tail {
            let list = missing.iter().map(|e| e.name()).collect::<Vec<_>>().join(", ");
            let msg = if missing.is_empty() {
                format!("{} may perform an effect not declared in its row", subj.desc)
            } else {
                format!(
                    "{} performs effect{} `{}` not declared in its row",
                    subj.desc,
                    if missing.len() == 1 { "" } else { "s" },
                    list
                )
            };
            let mut diag = Diagnostic::error("DL0501", msg).with_span(subj.head_span, "declared row is here");
            if !missing.is_empty() {
                // Catalog args (Stage 8, spec §6.1): `{fn}` carries the full subject desc so
                // localized prose stays honest for `test` blocks too.
                diag = diag
                    .with_arg("fn", subj.desc.clone())
                    .with_arg("effect", list.clone())
                    .with_repair(self.add_effect_repair(subj, &declared_resolved, &missing));
            }
            self.diags.push(diag);
        }

        // DL0502: a declared concrete effect the body never performs (narrowing → safe).
        let unused: Vec<Effect> = declared_resolved.effects.difference(&body_effects).cloned().collect();
        if let Some(row) = subj.row.filter(|_| !unused.is_empty()) {
            let list = unused.iter().map(|e| e.name()).collect::<Vec<_>>().join(", ");
            self.diags.push(
                Diagnostic::warning(
                    "DL0502",
                    format!(
                        "{} declares effect{} `{}` it never performs",
                        subj.desc,
                        if unused.len() == 1 { "" } else { "s" },
                        list
                    ),
                )
                .with_arg("fn", subj.desc.clone())
                .with_arg("effect", list.clone())
                .with_span(row.span, "declared here")
                // NE-07: this repair has never carried edits, and the flags said otherwise.
                // Narrowing a row is not a mechanical deletion — the effect may be declared
                // because a caller is about to need it, or because the row is a published
                // interface — so the decision is a person's and the flags now say so. Removing it
                // NARROWS authority, which is why it is `safe` rather than `authority_widening`;
                // the two are different questions and the answers stay separate.
                .with_repair(Repair {
                    id: "remove_effect_from_row",
                    confidence: Confidence::Safe,
                    authority_widening: false,
                    requires_human: true,
                    edits: vec![],
                    reason: Some(
                        "narrowing a declared row is a review decision, not a mechanical edit: \
                         the effect may be declared for a caller that does not perform it yet, or \
                         because the row is a published interface. Delete it yourself, or leave it.",
                    ),
                }),
            );
        }
    }

    fn add_effect_repair(&self, subj: &RowSubject, declared: &Row, missing: &[Effect]) -> Repair {
        let add = missing.iter().map(|e| e.name()).collect::<Vec<_>>().join(", ");
        // Insert into an existing `!{...}` or add a fresh row after the signature.
        let (start, end, text) = match subj.row {
            Some(r) => {
                // Insert before the closing brace of the row span.
                let insert_at = r.span.end.saturating_sub(1);
                let sep = if declared.effects.is_empty() { "" } else { ", " };
                (insert_at, insert_at, format!("{sep}{add}"))
            }
            None => {
                let at = subj.body_start;
                (at, at, format!("! {{{add}}} "))
            }
        };
        Repair {
            id: "add_effect_to_row",
            confidence: Confidence::Exact,
            authority_widening: true,
            requires_human: false,
            edits: vec![Edit { file: subj.head_span.file, start_byte: start, end_byte: end, insert: text }],
            reason: None,
        }
    }

    // ===== blocks and statements ==========================================

    fn check_block(&mut self, block: &Block, ctx: &mut FnCtx) -> (Type, RowAcc) {
        ctx.push_scope();
        let mut acc = RowAcc::default();
        let mut value_ty = Type::Unit;
        let n = block.stmts.len();
        for (i, stmt) in block.stmts.iter().enumerate() {
            let is_last = i + 1 == n;
            match stmt {
                Stmt::Let { name, ty, value, mutable, span } => {
                    let (vt, vr) = self.check_expr(value, ctx);
                    acc.add_row_acc(&vr);
                    let binder = if *mutable { Binder::Var } else { Binder::Let(*span) };
                    if let Some(ann) = ty {
                        let at = self.lower_type(ann, &ctx.genv, &mut ctx.facts);
                        self.expect_type(&at, &vt, value.span(), "let binding type mismatch");
                        ctx.bind_let(&name.name, at, name.span, binder);
                    } else {
                        ctx.bind_let(&name.name, vt, name.span, binder);
                    }
                    value_ty = Type::Unit;
                }
                Stmt::Assign { target, value, span, .. } => {
                    let (tt, tr) = self.check_lvalue(target, ctx);
                    acc.add_row_acc(&tr);
                    let (vt, vr) = self.check_expr(value, ctx);
                    acc.add_row_acc(&vr);
                    self.expect_type(&tt, &vt, *span, "assignment type mismatch");
                    value_ty = Type::Unit;
                }
                Stmt::While { cond, body, .. } => {
                    let (ct, cr) = self.check_expr(cond, ctx);
                    acc.add_row_acc(&cr);
                    self.expect_type_coded(&Type::Bool, &ct, cond.span(), "`while` condition must be Bool", Some("DL0408"));
                    ctx.loop_depth += 1;
                    let (_, br) = self.check_block(body, ctx);
                    ctx.loop_depth -= 1;
                    acc.add_row_acc(&br);
                    value_ty = Type::Unit;
                }
                Stmt::For { var, iter, body, .. } => {
                    // The iterable is checked in the enclosing scope; its effects join the block's.
                    let (it, ir) = self.check_expr(iter, ctx);
                    acc.add_row_acc(&ir);
                    // It must be a `List[T]`; the loop variable is then `T`. On anything else, emit
                    // DL0411 and bind a fresh type var so the body still checks against *something*
                    // rather than cascading — the same fail-soft the index lvalue uses.
                    let elem = match self.cx.apply_type(&it) {
                        Type::List(inner) => *inner,
                        other => {
                            self.diags.push(
                                Diagnostic::error(
                                    "DL0411",
                                    format!("`for` iterates a `List`, but this is `{}`", self.ty(&other)),
                                )
                                .with_span(iter.span(), "expected a `List` here"),
                            );
                            self.cx.fresh_type()
                        }
                    };
                    // Bind the loop variable in a scope of its own so it does not leak past the loop,
                    // then check the body one loop level deeper so `break`/`continue` are legal in it.
                    ctx.push_scope();
                    ctx.bind(&var.name, elem, Binder::Loop);
                    ctx.loop_depth += 1;
                    let (_, br) = self.check_block(body, ctx);
                    ctx.loop_depth -= 1;
                    ctx.pop_scope();
                    acc.add_row_acc(&br);
                    value_ty = Type::Unit;
                }
                Stmt::Break { span } | Stmt::Continue { span } => {
                    // A gate that dies in the else branch: `break`/`continue` outside any loop is
                    // DL0412, refused rather than silently accepted and then mishandled at run time.
                    if ctx.loop_depth == 0 {
                        let word = if matches!(stmt, Stmt::Break { .. }) { "break" } else { "continue" };
                        self.diags.push(
                            Diagnostic::error("DL0412", format!("`{word}` is only valid inside a `while` or `for` loop"))
                                .with_span(*span, "not inside a loop"),
                        );
                    }
                    value_ty = Type::Unit;
                }
                Stmt::Return { value, span } => {
                    if !ctx.returns {
                        self.diags.push(
                            Diagnostic::error(
                                "DL0401",
                                "a constant's value has no function to `return` from: write the value itself, or compute it in \
                                 a function and call that",
                            )
                            .with_span(*span, "not inside a function"),
                        );
                    }
                    match value {
                        Some(e) => {
                            let (vt, vr) = self.check_expr(e, ctx);
                            acc.add_row_acc(&vr);
                            let ret = ctx.ret.clone();
                            self.expect_type(&ret, &vt, e.span(), "return type mismatch");
                        }
                        None => {
                            let ret = ctx.ret.clone();
                            self.expect_type(&ret, &Type::Unit, *span, "return type mismatch");
                        }
                    }
                    // A block that ENDS in `return` produces no value — control has left the function — so it takes
                    // whatever type its context expects: a fresh variable, not `Unit`, which refused `fn f() -> Int { …
                    // return x }` DL0401 (2026-10-25). The returned value was held to the return type just above.
                    value_ty = if is_last { self.cx.fresh_type() } else { Type::Unit };
                }
                Stmt::Expr(e) => {
                    let (t, r) = self.check_expr(e, ctx);
                    acc.add_row_acc(&r);
                    value_ty = if is_last { t } else { Type::Unit };
                }
            }
        }
        let lets = ctx.pop_scope();
        self.report_unread_lets(lets, &ctx.names);
        // Record the block node in the DIR side tables (§2.3): its value type and accumulated row.
        self.node_types_raw.insert(block.id, (value_ty.clone(), block.span));
        self.node_row_accs.insert(block.id, acc.clone());
        (value_ty, acc)
    }

    /// DL0414 (D-V2-206): a `let` or `var` binding nothing read before its block closed. A write is not a read, so a
    /// `var` only ever assigned is named too. A name that begins with `_` says the binding is meant to go unread.
    ///
    /// The block has just closed, so `names` has met everything inside each binding's scope: a `_x` met after the
    /// binding was met there.
    fn report_unread_lets(&mut self, lets: Vec<LetUse>, names: &NameClock) {
        for l in lets.into_iter().filter(|l| !l.read.get() && !l.name.starts_with('_')) {
            let mut warning = Diagnostic::warning("DL0414", format!("`{}` is bound here and never read", l.name))
                .with_span(l.span, format!("never read: remove it, or name it `_{}` to say so", l.name));
            // The repair names the binding and every assignment to it `_x` (D-V2-207). That changes nothing the program
            // does only if `_x` means nothing else inside the binding's scope: there, a read of an outer `_x`, a write
            // that a later `_x` would take, or a call of a function `_x` would reach the renamed binding instead. So it
            // is offered only when no `_x` is met between the binding and the end of its block. A human decides: an
            // unread binding may be a mistake that renaming would hide (the Book's `ok`, D-V2-206).
            if !names.met_since(&format!("_{}", l.name), l.bound_at) {
                let edits = std::iter::once(l.span)
                    .chain(l.writes.take())
                    .map(|at| Edit { file: at.file, start_byte: at.start, end_byte: at.start, insert: "_".to_string() })
                    .collect();
                warning = warning.with_repair(Repair {
                    id: "prefix-underscore",
                    confidence: Confidence::Safe,
                    authority_widening: false,
                    requires_human: true,
                    edits,
                    reason: None,
                });
            }
            self.diags.push(warning);
        }
    }

    /// An assignment's target: the type it stores, and the row of the index expressions it holds. INDEX-TARGET-1: the
    /// index was never checked — its effects joined no row (a function the checker and `authority` called pure printed
    /// when it ran), a name in it was never resolved, a `Str` index passed, and a non-list base got a fresh type. An index
    /// is checked here as `xs[i]` is read: an `Int`, its row the statement's, a base that is no list DL0405.
    fn check_lvalue(&mut self, lv: &LValue, ctx: &mut FnCtx) -> (Type, RowAcc) {
        self.check_lvalue_at(lv, ctx, true)
    }

    /// `whole`: `lv` is the whole target, so a name there is written and not read (DL0414). The base of `p.f = v` or
    /// `xs[i] = v` is read: the binding is how the write reaches a record or a list another name may share.
    fn check_lvalue_at(&mut self, lv: &LValue, ctx: &mut FnCtx, whole: bool) -> (Type, RowAcc) {
        match lv {
            LValue::Var(name) => {
                match if whole { ctx.lookup_to_assign(&name.name) } else { ctx.lookup(&name.name).map(|t| (t, Binder::Var)) } {
                    Some((t, binder)) => {
                        if whole {
                            ctx.note_write(&name.name, name.span);
                            // RW 2.46 (D-V2-222): only a `var` binding is a variable. DL0207's explanation always said so;
                            // until this the checker read `mutable` nowhere, and `let x = 1; x = 2` ran.
                            if binder != Binder::Var {
                                let (what, help) = binder.refusal(&name.name);
                                let mut d =
                                    Diagnostic::error("DL0207", format!("cannot assign to `{}`: it is {what}", name.name))
                                        .with_span(name.span, help);
                                // A `let` becomes a `var` by its keyword alone, and that changes nothing else the program
                                // means: `mutable` is read only here. The program then runs as it did before this refusal.
                                if let Binder::Let(stmt) = binder {
                                    d = d.with_secondary_span(stmt, "bound by `let` here").with_repair(Repair {
                                        id: "let-to-var",
                                        confidence: Confidence::Exact,
                                        authority_widening: false,
                                        requires_human: false,
                                        edits: vec![Edit {
                                            file: stmt.file,
                                            start_byte: stmt.start,
                                            end_byte: stmt.start + 3,
                                            insert: "var".to_string(),
                                        }],
                                        reason: None,
                                    });
                                }
                                self.diags.push(d);
                            }
                        }
                        (t, RowAcc::default())
                    }
                    None => {
                        self.diags.push(
                            Diagnostic::error("DL0301", format!("unknown name `{}`", name.name))
                                .with_span(name.span, "not found in this scope"),
                        );
                        (self.fresh_poisoned(), RowAcc::default())
                    }
                }
            }
            LValue::Field(base, field) => {
                let (bt, acc) = self.check_lvalue_at(base, ctx, false);
                (self.field_type(&bt, field, ctx), acc)
            }
            LValue::Index(base, idx) => {
                let (bt, mut acc) = self.check_lvalue_at(base, ctx, false);
                let (it, ir) = self.check_expr(idx, ctx);
                acc.add_row_acc(&ir);
                self.expect_type(&Type::Int, &it, idx.span(), "index must be Int");
                let elem = match self.cx.apply_type(&bt) {
                    Type::List(inner) => *inner,
                    // RW 2.37: a `Str` is read by index and never written through one — a string does not change in place.
                    Type::Str => {
                        self.diags.push(
                            Diagnostic::error(
                                "DL0405",
                                "a `Str` cannot be changed in place: `s[i]` reads a character, and no index writes one",
                            )
                            .with_span(
                                base.span(),
                                "build a new string instead, e.g. `s.slice(0, i) + \"x\" + s.slice(i + 1, len(s))`",
                            ),
                        );
                        self.cx.fresh_type()
                    }
                    other => {
                        if !self.is_poisoned(&other) {
                            self.diags.push(
                                Diagnostic::error("DL0405", format!("cannot index a value of type `{}`", self.ty(&other)))
                                    .with_span(base.span(), "not indexable"),
                            );
                        }
                        self.cx.fresh_type()
                    }
                };
                (elem, acc)
            }
        }
    }

    // ===== expressions ====================================================

    /// Record the DIR side tables for one node (the raw type and raw effect accumulator), then
    /// return them unchanged. The single choke point every `check_expr` call flows through, so the
    /// typed AST is captured without perturbing any typing rule (invariant: recording is a pure
    /// side effect — it never changes what the checker computes or reports).
    fn check_expr(&mut self, e: &Expr, ctx: &mut FnCtx) -> (Type, RowAcc) {
        let (ty, acc) = self.check_expr_inner(e, ctx);
        if self.too_large_at.is_none() && self.cx.too_large() {
            self.too_large_at = Some(e.span());
        }
        self.node_types_raw.insert(e.id(), (ty.clone(), e.span()));
        self.node_row_accs.insert(e.id(), acc.clone());
        (ty, acc)
    }

    /// Resolve a raw effect accumulator to the node's concrete effect row: expand every bound tail
    /// through the substitution and union its effects; drop tails that never bound (they add no
    /// observable effect). Used only to settle the DIR side tables (§2.3).
    fn resolve_row_acc(&self, acc: &RowAcc) -> Row {
        let mut effects = acc.effects.clone();
        for t in &acc.tails {
            let r = self.cx.apply_row(&Row { effects: BTreeSet::new(), tail: Some(*t) });
            effects.extend(r.effects);
        }
        Row { effects, tail: None }
    }

    fn check_expr_inner(&mut self, e: &Expr, ctx: &mut FnCtx) -> (Type, RowAcc) {
        match e {
            Expr::Lit { id, .. } if self.recovered.contains(id) => (self.cx.fresh_type(), RowAcc::default()),
            Expr::Lit { kind, .. } => (self.lit_type(kind), RowAcc::default()),
            Expr::Var { path, span, .. } => (self.check_var(path, *span, ctx), RowAcc::default()),
            Expr::List { items, span, .. } => self.check_list(items, *span, ctx),
            Expr::Record { path, fields, span, .. } => self.check_record(path, fields, *span, ctx),
            Expr::Call { callee, args, span, id } => self.check_call(callee, args, *span, *id, ctx),
            Expr::Method { recv, name, args, span, id } => self.check_method(recv, name, args, *span, *id, ctx),
            Expr::Field { recv, name, .. } => {
                let (rt, rr) = self.check_expr(recv, ctx);
                (self.field_type(&rt, name, ctx), rr)
            }
            Expr::Index { recv, index, .. } => {
                let (rt, mut rr) = self.check_expr(recv, ctx);
                let (it, ir) = self.check_expr(index, ctx);
                rr.add_row_acc(&ir);
                self.expect_type(&Type::Int, &it, index.span(), "index must be Int");
                let out = match self.cx.apply_type(&rt) {
                    Type::List(inner) => *inner,
                    // RW 2.37: `s[i]` is the `i`th character of `s`, a one-character `Str` (DL0903 past either end).
                    Type::Str => Type::Str,
                    other => {
                        self.diags.push(
                            Diagnostic::error("DL0405", format!("cannot index a value of type `{}`", self.ty(&other)))
                                .with_span(recv.span(), "not indexable"),
                        );
                        self.cx.fresh_type()
                    }
                };
                (out, rr)
            }
            Expr::Unary { op, operand, span, .. } => self.check_unary(*op, operand, *span, ctx),
            Expr::Binary { op, lhs, rhs, span, .. } => self.check_binary(*op, lhs, rhs, *span, ctx),
            Expr::If { cond, then_, else_, span, .. } => self.check_if(cond, then_, else_.as_deref(), *span, ctx),
            Expr::Match { scrutinee, arms, span, .. } => self.check_match(scrutinee, arms, *span, ctx),
            Expr::Lambda { params, ret, row, body, .. } => self.check_lambda(params, ret.as_ref(), row.as_ref(), body, ctx),
            Expr::Try { inner, span, .. } => self.check_try(inner, *span, ctx),
            Expr::Block(b) => {
                let (t, r) = self.check_block(b, ctx);
                (t, r)
            }
            // T-Spawn (Stage 7 phase 7f, spec §4): `spawn A(ā)` types as `tag A` with row
            // `{Async} ∪ row(A.new)` — creating an actor is itself the Async effect, and the
            // constructor's effects are causally the spawner's (invariant 35).
            Expr::Spawn { actor, args, span, .. } => self.check_spawn(actor, args, *span, ctx),
            Expr::Consume { name, span, .. } => {
                (self.check_var(&Path { segs: vec![name.clone()] }, *span, ctx), RowAcc::default())
            }
            Expr::Recover { body, .. } => self.check_block(body, ctx),
        }
    }

    fn lit_type(&self, kind: &LitKind) -> Type {
        match kind {
            LitKind::Int(_) => Type::Int,
            LitKind::Float(_) => Type::Float,
            LitKind::Str(_) => Type::Str,
            LitKind::Bool(_) => Type::Bool,
        }
    }

    fn check_var(&mut self, path: &Path, span: Span, ctx: &mut FnCtx) -> Type {
        if path.segs.len() == 1 {
            let name = &path.segs[0].name;
            if let Some(t) = ctx.lookup(name) {
                return t;
            }
            // Nullary constructors.
            if name.as_str() == "None" {
                return Type::Option(Box::new(self.cx.fresh_type()));
            }
            // A nullary user/prelude variant constructor used as a value (`Red`, `NotFound`, …).
            if let Some((id, fields)) = self.table.variant_ctor(name) {
                self.constant_named_like_a_ctor(name, span);
                if fields.is_empty() {
                    let def = self.table.type_def(id).clone();
                    let args: Vec<Type> = def.generics.iter().map(|_| self.cx.fresh_type()).collect();
                    return Type::Sum(id, args);
                }
                self.diags.push(
                    Diagnostic::error("DL0403", format!("constructor `{name}` needs {} field(s)", fields.len()))
                        .with_span(span, "missing constructor arguments"),
                );
                return self.cx.fresh_type();
            }
            // A reference to a top-level function value (row carried — invariant 3).
            if let Some(sig) = self.table.fns.get(name).cloned() {
                // CTOR-SHADOW-2 (D-V2-247): two types have a constructor of this name, so the bare name settled on neither
                // and the function was taken. The run builds the constructor. A `! {Write}` closure given to a pure-typed
                // field that way was then called from a program `authority` called pure.
                if self.table.declares_ctor(name) {
                    self.diags.push(
                        Diagnostic::error(
                            "DL0302",
                            format!(
                                "`{name}` is a function and a constructor of more than one type, so what this names is not \
                                 settled: rename the function"
                            ),
                        )
                        .with_span(span, "a function, or a constructor?"),
                    );
                }
                ctx.facts.callees.insert(name.clone());
                return self.instantiate_fn(&sig);
            }
            if let Some(c) = self.table.consts.get(name) {
                if self.table.declares_ctor(name) {
                    self.constant_named_like_a_ctor(name, span);
                }
                // The type its value has (CONST-UNCHECKED-1), the same one at every use (CONST-TYPE-1).
                if let Some(t) = self.const_types.get(name) {
                    return t.clone();
                }
                // Another module's: the type written or evident there, which that module's own check held it to.
                if let Some(ty) = &c.ty {
                    return self.lower_type(&ty.clone(), &ctx.genv, &mut ctx.facts);
                }
                // Another module's, whose body is not checked here and whose type its spelling does not say.
                self.diags.push(
                    Diagnostic::error(
                        "DL0401",
                        format!(
                            "`{name}` is another module's constant, and nothing there says its type: write it where the \
                             constant is, `let {name}: T = …`"
                        ),
                    )
                    .with_span(span, "its type is not known here"),
                );
                return self.fresh_poisoned();
            }
        }
        // RW 2.38 (D-V2-223): math is written as methods (`x.abs()`, `a.max(b)`), so `abs(x)` — the spelling most
        // languages use — names nothing. Say how it is written instead.
        let message = match math_method_spelling(path) {
            Some(how) => format!("unknown name `{}`: {how}", path.dotted()),
            None => format!("unknown name `{}`", path.dotted()),
        };
        self.diags.push(Diagnostic::error("DL0301", message).with_span(span, "not found in this scope"));
        self.fresh_poisoned()
    }

    /// A fresh inference variable standing for a value whose error has already been reported
    /// (D-V2-19). See `Checker::poisoned`.
    fn fresh_poisoned(&mut self) -> Type {
        let t = self.cx.fresh_type();
        if let Type::Var(v) = t {
            self.poisoned.insert(v);
        }
        t
    }

    /// Whether `t` (already resolved) is an inference variable born from a reported error — either
    /// a poisoned variable itself or one a poisoned variable was unified into.
    fn is_poisoned(&self, t: &Type) -> bool {
        let Type::Var(v) = t else { return false };
        if self.poisoned.contains(v) {
            return true;
        }
        self.poisoned.iter().any(|p| self.cx.apply_type(&Type::Var(*p)) == *t)
    }

    fn check_list(&mut self, items: &[Expr], _span: Span, ctx: &mut FnCtx) -> (Type, RowAcc) {
        let elem = self.cx.fresh_type();
        let mut acc = RowAcc::default();
        for it in items {
            let (t, r) = self.check_expr(it, ctx);
            acc.add_row_acc(&r);
            self.expect_type(&elem, &t, it.span(), "list elements must share a type");
        }
        (Type::List(Box::new(elem)), acc)
    }

    /// CTOR-SHADOW-2 (D-V2-247): a constructor this program's checker takes, whose name a constant has too. A run looks
    /// among the module's values first and calls what the constant holds.
    fn constant_named_like_a_ctor(&mut self, name: &str, span: Span) {
        if self.table.consts.contains_key(name) {
            self.diags.push(
                Diagnostic::error("DL0302", format!("`{name}` is a constant and a constructor: rename one of them"))
                    .with_span(span, "a constant, or a constructor?"),
            );
        }
    }

    fn check_record(&mut self, path: &Path, fields: &[(Ident, Expr)], span: Span, ctx: &mut FnCtx) -> (Type, RowAcc) {
        let name = path.segs.last().unwrap().name.clone();
        let mut acc = RowAcc::default();
        let Some(&id) = self.table.type_ix.get(&name) else {
            self.diags.push(Diagnostic::error("DL0301", format!("unknown type `{name}`")).with_span(span, "not a type"));
            return (self.cx.fresh_type(), acc);
        };
        let def = self.table.type_def(id).clone();
        let TypeDefKind::Record(deffields) = &def.kind else {
            self.diags
                .push(Diagnostic::error("DL0401", format!("`{name}` is not a record type")).with_span(span, "not a record"));
            return (self.cx.fresh_type(), acc);
        };
        // Fresh type args for the record's generics.
        let mut genv = Genv::default();
        let args: Vec<Type> = def
            .generics
            .iter()
            .map(|g| {
                let v = self.cx.fresh_type();
                genv.types.insert(g.clone(), v.clone());
                v
            })
            .collect();
        for (at, (fname, fexpr)) in fields.iter().enumerate() {
            let (ft, fr) = self.check_expr(fexpr, ctx);
            acc.add_row_acc(&fr);
            if fields[..at].iter().any(|(before, _)| before.name == fname.name) {
                self.diags.push(
                    Diagnostic::error("DL0405", format!("record `{name}` is given its field `{}` twice", fname.name))
                        .with_span(fname.span, "given a value already"),
                );
            }
            if let Some((_, decl_ty)) = deffields.iter().find(|(n, _)| *n == fname.name) {
                let expected = self.lower_type(&decl_ty.clone(), &genv, &mut ctx.facts);
                self.expect_type(&expected, &ft, fexpr.span(), "record field type mismatch");
            } else {
                self.diags.push(
                    Diagnostic::error("DL0405", format!("record `{name}` has no field `{}`", fname.name))
                        .with_span(fname.span, "unknown field"),
                );
            }
        }
        // RECORD-FIELDS-1 (D-V2-246): a record holds every field its type names. One left out checked, and reading it was a
        // compiler-bug fault.
        let missing: Vec<String> = deffields
            .iter()
            .filter(|(n, _)| !fields.iter().any(|(given, _)| given.name == *n))
            .map(|(n, _)| format!("`{n}`"))
            .collect();
        if !missing.is_empty() {
            let (s, them) = if missing.len() == 1 { ("", "it") } else { ("s", "each") };
            self.diags.push(
                Diagnostic::error("DL0405", format!("record `{name}` is missing its field{s} {}", missing.join(", ")))
                    .with_span(span, format!("give {them} a value")),
            );
        }
        (Type::Record(id, args), acc)
    }

    fn check_call(&mut self, callee: &Expr, args: &[Expr], span: Span, node_id: NodeId, ctx: &mut FnCtx) -> (Type, RowAcc) {
        // Builtins and value constructors when the callee is a bare, unshadowed name.
        if let Expr::Var { path, .. } = callee {
            if path.segs.len() == 1 && ctx.lookup(&path.segs[0].name).is_none() {
                let name = path.segs[0].name.as_str();
                if let Some(res) = self.check_builtin_call(name, args, span, node_id, ctx) {
                    return res;
                }
                // A user/prelude variant constructor with fields (`Say(x)`, `Other(m)`, …).
                if let Some((id, fields)) = self.table.variant_ctor(name) {
                    self.constant_named_like_a_ctor(name, callee.span());
                    let def = self.table.type_def(id).clone();
                    let mut genv = Genv::default();
                    let targs: Vec<Type> = def
                        .generics
                        .iter()
                        .map(|g| {
                            let v = self.cx.fresh_type();
                            genv.types.insert(g.clone(), v.clone());
                            v
                        })
                        .collect();
                    let mut acc = RowAcc::default();
                    if args.len() != fields.len() {
                        self.diags.push(
                            Diagnostic::error(
                                "DL0403",
                                format!("constructor `{name}` expects {} field(s), found {}", fields.len(), args.len()),
                            )
                            .with_span(span, "wrong number of arguments"),
                        );
                    }
                    for (arg, fty) in args.iter().zip(&fields) {
                        let (at, ar) = self.check_expr(arg, ctx);
                        acc.add_row_acc(&ar);
                        let expected = self.lower_type(&fty.clone(), &genv, &mut ctx.facts);
                        self.expect_type(&expected, &at, arg.span(), "constructor field type mismatch");
                    }
                    return (Type::Sum(id, targs), acc);
                }
            }
        }
        let (callee_ty, mut acc) = self.check_expr(callee, ctx);
        let callee_ty = self.cx.apply_type(&callee_ty);
        match callee_ty {
            Type::Fn { params, ret, row } => {
                if params.len() != args.len() {
                    self.diags.push(
                        Diagnostic::error("DL0403", format!("expected {} argument(s), found {}", params.len(), args.len()))
                            .with_span(span, "wrong number of arguments"),
                    );
                }
                for (arg, pty) in args.iter().zip(&params) {
                    let (at, ar) = self.check_expr(arg, ctx);
                    acc.add_row_acc(&ar);
                    self.expect_type(pty, &at, arg.span(), "argument type mismatch");
                }
                acc.add_row(&row); // T-Call: the callee's row joins ours.
                (*ret, acc)
            }
            other => {
                // D-V2-19: a callee whose type was born from an error already reported (DL0301 on
                // an unknown name, or a call already refused) is not reported again; any other
                // non-function — a generic parameter included — still is.
                if !self.is_poisoned(&other) {
                    self.diags.push(
                        Diagnostic::error("DL0404", format!("value of type `{}` is not callable", self.ty(&other)))
                            .with_span(callee.span(), "not a function"),
                    );
                }
                for arg in args {
                    let (_, ar) = self.check_expr(arg, ctx);
                    acc.add_row_acc(&ar);
                }
                (self.fresh_poisoned(), acc)
            }
        }
    }

    /// Prelude constructors and free builtins (§11). Returns None if `name` is not a builtin.
    ///
    /// Every name here is intercepted at the CALL site before user scope is consulted, which is
    /// why `PRELUDE_BUILTINS` exists and why redefining one is refused at the declaration.
    fn check_builtin_call(
        &mut self,
        name: &str,
        args: &[Expr],
        span: Span,
        node_id: NodeId,
        ctx: &mut FnCtx,
    ) -> Option<(Type, RowAcc)> {
        let mut acc = RowAcc::default();
        // RW 2.36: a builtin's argument count, said once and before its arguments are judged. Eleven of them never read
        // it: `str(1, 2)` printed `1`, `Some()` was `Some(())`, `len("ab", "c")` was 2, `push(xs)` pushed nothing. `load`,
        // `assert`, `assert_eq`, `range` and `Map` say their own count, in words of their own.
        if let Some((n, usage)) = builtin_arity(name) {
            if args.len() != n {
                self.diags.push(
                    Diagnostic::error("DL0403", format!("`{name}` expects {n} argument(s), found {}: `{usage}`", args.len()))
                        .with_span(span, "wrong number of arguments"),
                );
            }
        }
        let check_args = |slf: &mut Self, ctx: &mut FnCtx, acc: &mut RowAcc| -> Vec<Type> {
            args.iter()
                .map(|a| {
                    let (t, r) = slf.check_expr(a, ctx);
                    acc.add_row_acc(&r);
                    slf.cx.apply_type(&t)
                })
                .collect()
        };
        match name {
            "Ok" => {
                let ts = check_args(self, ctx, &mut acc);
                let ok = ts.into_iter().next().unwrap_or(Type::Unit);
                Some((Type::Result(Box::new(ok), Box::new(self.cx.fresh_type())), acc))
            }
            "Err" => {
                let ts = check_args(self, ctx, &mut acc);
                let err = ts.into_iter().next().unwrap_or(Type::Unit);
                Some((Type::Result(Box::new(self.cx.fresh_type()), Box::new(err)), acc))
            }
            "Some" => {
                let ts = check_args(self, ctx, &mut acc);
                let inner = ts.into_iter().next().unwrap_or(Type::Unit);
                Some((Type::Option(Box::new(inner)), acc))
            }
            // T-Load (Stage 6, spec §3.1 / Stage-1 §8.2):
            //   load(host: Cap[PluginHost], path: Str, grant: Grant)
            //       -> Result[Plugin[C], PluginErr] ! {Load, Read}
            // `C` is a fresh variable pinned by the binding's annotation (deviation 4). The row is
            // `{Load, Read}` — bringing in code after compile time is itself an effect the host's
            // row must declare, and reading the artifact is a Read.
            "load" => {
                let ts = check_args(self, ctx, &mut acc);
                // C7 (the agent test campaign): with the wrong number of arguments, none can be matched to its
                // parameter by place — `load("x.dpx")` had its path judged as the host and was called a forged
                // capability. The count is the mistake, and it is said alone.
                if ts.len() != 3 {
                    self.diags.push(
                        Diagnostic::error(
                            "DL0403",
                            format!("`load` expects 3 argument(s), found {}: `load(host, path, grant)`", ts.len()),
                        )
                        .with_span(span, "wrong number of arguments"),
                    );
                } else {
                    self.expect_named_arg(&ts, 0, &Type::Cap(ResourceKind::PluginHost), span, "load");
                    self.expect_named_arg(&ts, 1, &Type::Str, span, "load");
                    // Never index: a prelude type missing from THIS path's table is a checker defect,
                    // and a defect must be a diagnostic rather than a panic — `main.rs` states that a
                    // runtime fault is a diagnostic, and a compile-time one has no excuse to be worse.
                    // This line WAS an index, and it panicked on the dependency-graph path, whose prelude
                    // index named two of the seven types (fixed in `program::prelude_index`).
                    let Some(grant_id) = self.table.type_ix.get("Grant").copied() else {
                        self.diags.push(
                            Diagnostic::error(
                                "DL0907",
                                "the prelude type `Grant` is missing from this program's type table \
                                 (a checker defect, not a mistake in this program)",
                            )
                            .with_span(span, "`load` needs the prelude's `Grant` type here"),
                        );
                        return Some((Type::Unit, acc));
                    };
                    let grant_ty = Type::Record(grant_id, vec![]);
                    self.expect_named_arg(&ts, 2, &grant_ty, span, "load");
                }
                acc.add_effect(Effect::Load);
                acc.add_effect(Effect::Read);
                ctx.facts.cap_kinds.insert(ResourceKind::PluginHost);
                let class = self.cx.fresh_type();
                // RW 4.96: the class this call asks for, settled once inference is, reaches the run's `load`.
                self.pending_loads.push((node_id, class.clone()));
                let err = Type::Sum(self.table.type_ix["PluginErr"], vec![]);
                Some((Type::result(Type::Plugin(Box::new(class)), err), acc))
            }
            // Stage 8 (phase 8a, spec §2/§8): the two test assertions — prelude builtins,
            // PURE (they add no effects; a pure test stays pure through its asserts).
            "assert" => {
                let ts = check_args(self, ctx, &mut acc);
                if ts.len() != 1 {
                    self.diags.push(
                        Diagnostic::error("DL0401", "assert takes exactly one Bool condition")
                            .with_span(span, "assert(condition)"),
                    );
                } else if let Some(t) = ts.first() {
                    self.expect_type(&Type::Bool, t, span, "assert takes a Bool condition");
                }
                Some((Type::Unit, acc))
            }
            "assert_eq" => {
                let ts = check_args(self, ctx, &mut acc);
                if ts.len() != 2 {
                    self.diags.push(
                        Diagnostic::error("DL0401", "assert_eq takes exactly two values of one type")
                            .with_span(span, "assert_eq(left, right)"),
                    );
                } else if let (Some(a), Some(b)) = (ts.first(), ts.get(1)) {
                    self.expect_type(a, b, span, "assert_eq compares two values of one type");
                    // R-5: opaque types have no structural equality — comparing secrets in
                    // tests is refused exactly like `==` refuses it everywhere else.
                    self.needs(Need::Equal, a, span);
                    if self.lacks_equality(a) || self.lacks_equality(b) {
                        let d = self.no_equality(a, b, span);
                        self.diags.push(d);
                    }
                }
                Some((Type::Unit, acc))
            }
            "str" => {
                let ts = check_args(self, ctx, &mut acc);
                if let Some(t) = ts.first() {
                    self.needs(Need::Text, t, span);
                    if self.is_opaque(t, &mut HashSet::new()) {
                        self.diags.push(
                            Diagnostic::error("DL0604", format!("value of type `{}` cannot be stringified", self.ty(t)))
                                .with_span(span, "opaque type (Secret/Cap/Root or a value containing one)"),
                        );
                    }
                }
                Some((Type::Str, acc))
            }
            // RW 2.36: `len` counts a `Str` (its characters), a `List` or a `Map`. Its argument was never read: `len(5)`
            // was 0, and so was `len(m)` of a `Map` holding pairs — a wrong answer, not a refusal.
            "len" => {
                let ts = check_args(self, ctx, &mut acc);
                if let (Some(t), Some(a)) = (ts.first(), args.first()) {
                    let t = self.cx.apply_type(t);
                    self.needs(Need::Count, &t, a.span());
                    if !matches!(t, Type::Str | Type::List(_) | Type::Map(..)) && !self.is_open(&t) {
                        self.diags.push(
                            Diagnostic::error(
                                "DL0401",
                                format!("`len` counts a `Str`, a `List` or a `Map`, and this is `{}`", self.ty(&t)),
                            )
                            .with_span(a.span(), "not a `Str`, a `List` or a `Map`"),
                        );
                    }
                }
                Some((Type::Int, acc))
            }
            "int" => {
                let ts = check_args(self, ctx, &mut acc);
                if let Some(t) = ts.first() {
                    self.expect_type(&Type::Float, t, span, "int() expects a Float");
                }
                Some((Type::Int, acc))
            }
            "float" => {
                let ts = check_args(self, ctx, &mut acc);
                if let Some(t) = ts.first() {
                    self.expect_type(&Type::Int, t, span, "float() expects an Int");
                }
                Some((Type::Float, acc))
            }
            // RW 2.36: each reads a `Str`; `parse_int(5)` was `None`.
            "parse_int" => {
                let ts = check_args(self, ctx, &mut acc);
                if let Some(t) = ts.first() {
                    self.expect_type(&Type::Str, t, span, "parse_int() reads a Str");
                }
                Some((Type::Option(Box::new(Type::Int)), acc))
            }
            "parse_float" => {
                let ts = check_args(self, ctx, &mut acc);
                if let Some(t) = ts.first() {
                    self.expect_type(&Type::Str, t, span, "parse_float() reads a Str");
                }
                Some((Type::Option(Box::new(Type::Float)), acc))
            }
            // RW 2.36: `range(lo, hi)` is `lo..hi`. Its arguments were never read, so `range(1.5, "x")` and `range(1)` were
            // an empty list and `range(0, 3, 9)` ignored its third; each is refused now, and a step is said how to write.
            "range" => {
                let ts = check_args(self, ctx, &mut acc);
                if ts.len() == 2 {
                    for (t, a) in ts.iter().zip(args) {
                        self.range_bound(t, a.span(), "range(lo, hi)");
                    }
                } else {
                    let help = if ts.len() == 3 {
                        ": a range has no step — `(lo..hi).step_by(k)` counts in steps of `k`"
                    } else {
                        ": `range(lo, hi)`, or `lo..hi`"
                    };
                    self.diags.push(
                        Diagnostic::error("DL0403", format!("`range` expects 2 argument(s), found {}{help}", ts.len()))
                            .with_span(span, "wrong number of arguments"),
                    );
                }
                Some((Type::List(Box::new(Type::Int)), acc))
            }
            // `Map()` — the empty map (P3, D-V2-29). A free builtin rather than a literal or a
            // static method, because the language has neither: `Ok`, `Err`, `Some` and `None` set
            // that precedent and this follows it. Both parameters come back as fresh inference
            // variables, so `let m = Map()` is usable and the KEY is judged at the first call that
            // pins it — `m.insert(1.5, "x")` is refused there, at the site that chose the key.
            "Map" => {
                let ts = check_args(self, ctx, &mut acc);
                if let Some((_, aspan)) = args.first().map(|a| ((), a.span())) {
                    let _ = ts;
                    self.diags.push(
                        Diagnostic::error("DL0403", "`Map()` takes no arguments — insert into it instead")
                            .with_span(aspan, "unexpected argument"),
                    );
                }
                let k = self.cx.fresh_type();
                let v = self.cx.fresh_type();
                Some((Type::Map(Box::new(k), Box::new(v)), acc))
            }
            "push" => {
                let ts = check_args(self, ctx, &mut acc);
                // RW 2.36: the first argument is the list. Anything else was let through, and the interpreter then faulted
                // DL0907, "a checker bug" — which it was.
                if let (Some(t), Some(a)) = (ts.first(), args.first()) {
                    match self.cx.apply_type(t) {
                        Type::List(_) => {}
                        Type::Var(_) => {
                            let elem = self.cx.fresh_type();
                            self.expect_type(&Type::List(Box::new(elem)), t, a.span(), "push(list, value) pushes onto a List");
                        }
                        other => self.diags.push(
                            Diagnostic::error(
                                "DL0401",
                                format!("`push(list, value)` pushes onto a `List`, and this is `{}`", self.ty(&other)),
                            )
                            .with_span(a.span(), "not a `List`"),
                        ),
                    }
                }
                // Unify the element into the list, then yield Unit (push mutates in place).
                if let (Some(t), Some(v)) = (ts.first(), ts.get(1)) {
                    if let Type::List(elem) = self.cx.apply_type(t) {
                        self.expect_type(&elem, v, span, "pushed element type must match the list");
                    }
                }
                Some((Type::Unit, acc))
            }
            _ => None,
        }
    }

    /// Whether `rt` is a record with a field `name` written as a function type.
    fn field_holds_a_function(&self, rt: &Type, name: &str) -> bool {
        let Type::Record(id, _) = rt else { return false };
        let TypeDefKind::Record(fields) = &self.table.type_def(*id).kind else { return false };
        fields.iter().any(|(n, ty)| {
            let mut ty = ty;
            while let TypeExpr::Rcap { inner, .. } = ty {
                ty = inner;
            }
            n == name && matches!(ty, TypeExpr::Fn { .. })
        })
    }

    fn check_method(
        &mut self,
        recv: &Expr,
        name: &Ident,
        args: &[Expr],
        span: Span,
        node_id: NodeId,
        ctx: &mut FnCtx,
    ) -> (Type, RowAcc) {
        let (rt, mut acc) = self.check_expr(recv, ctx);
        let rt = self.cx.apply_type(&rt);
        // Capture literal secret names for the authority report (`root.secret("NAME")`).
        if matches!(rt, Type::Root) && name.name == "secret" {
            if let Some(Expr::Lit { kind: LitKind::Str(s), .. }) = args.first() {
                ctx.facts.secret_names.insert(s.clone());
            }
        }
        let arg_tys: Vec<(Type, Span)> = args
            .iter()
            .map(|a| {
                let (t, r) = self.check_expr(a, ctx);
                acc.add_row_acc(&r);
                (self.cx.apply_type(&t), a.span())
            })
            .collect();

        // R-4 (builtin-callback law, audit F-4): a method that invokes a function argument must
        // surface that argument's effect row into the caller. Without this, an effectful lambda
        // passed to `map` inside a "pure" function would escape the row entirely.
        if let Some(cb) = higher_order_callback_arg(&rt, &name.name) {
            match arg_tys.get(cb) {
                Some((Type::Fn { row, .. }, _)) => {
                    let r = self.cx.apply_row(row);
                    acc.add_row(&r);
                }
                // FAIL CLOSED — campaign finding C88, and the single worst defect this campaign
                // found. This used to be an `if let` with no `else`: when the argument's type was
                // not *syntactically* a function the row was silently dropped, and "silently
                // dropped" means treated as pure.
                //
                // A bare type parameter is enough to reach it, because a rigid generic can never be
                // known to be a function:
                //
                //     fn go[T](xs: List[Int], f: T) -> Int { let ys = xs.map(f)  1 }
                //     go([1], fn(x: Int) -> Int ! {Write} { out.println("escaped"); x })
                //
                // That program checked clean, `delulu authority` reported "(none — provably pure)"
                // and listed `go` and `main` under "pure fns", `delulu why Write` answered "program
                // cannot perform `Write`" — and it printed at run time. Verbatim the F-3/F-4 exploit
                // `SOUNDNESS_AUDIT.md` calls a total soundness failure, reopened through the one
                // branch the law was never written for.
                //
                // R-3's discipline is that rows unify by EQUALITY and there is no subsumption: a row
                // the checker cannot determine is therefore not `{}`, it is unknown, and a builtin
                // that will *invoke* this value cannot be allowed to assume the pure case. This is
                // the project's own skip-branch rule — write the "what if the checker could not
                // tell" case before claiming the law holds.
                //
                // `Secret.map` is deliberately excluded: it has its own arm below that refuses the
                // same shape with a message tuned to secrets, and reporting both would give two
                // diagnostics for one mistake. `exactly_one_diagnostic_for_an_unknown_row_on_secret_map`
                // pins that, so the exclusion cannot rot into a silent gap if that arm ever moves.
                Some((other, aspan)) if !matches!(rt, Type::Secret(_)) => {
                    self.diags.push(
                        Diagnostic::error(
                            "DL0401",
                            format!(
                                "argument type mismatch: `{}` invokes its function argument, so that argument's \
                                 effect row must be known here — found `{}`",
                                name.name,
                                self.ty(other)
                            ),
                        )
                        .with_span(
                            *aspan,
                            "give this a function type with an explicit row; a bare type parameter \
                             hides the row, and an unknown row cannot be assumed empty",
                        ),
                    );
                }
                // Arity is checked by the ordinary call rules; nothing to add here. The `Secret`
                // receiver excluded above lands here too, and is refused by its own arm.
                _ => {}
            }
        }

        // T-Send (Stage 7 phase 7f, spec §4): `a.beh(ā)` on an actor reference types as
        // `Unit` with row `{Async} ∪ row(beh)` — every send site's row contains the target
        // behavior's row, which is exactly what makes whole-program authority `row(main)`
        // across the actor boundary (invariant 35; the DL0501 of criterion 5 falls out of
        // the ordinary boundary check). Row-kinded actor generics instantiate FRESH per
        // send site (the R-4 law — Promise.then's `e` plumbing, criterion 9).
        // Argument SENDABILITY (unconsumed iso → DL1601 + consume repair) is the rcap
        // pass's rule.
        if let Type::Actor(aname, atargs) = &rt {
            if let Some(adef) = self.table.actors.get(aname).cloned() {
                if let Some(beh) = adef.behavior(&name.name).cloned() {
                    let row_kinded = actor_row_kinded_generics(&adef);
                    let mut agenv = Genv::default();
                    let mut ti = atargs.iter();
                    for g in &adef.generics {
                        if row_kinded.contains(g) {
                            let v = self.cx.fresh_row_var();
                            agenv.rows.insert(g.clone(), v);
                        } else if let Some(t) = ti.next() {
                            agenv.types.insert(g.clone(), t.clone());
                        }
                    }
                    if beh.params.len() != arg_tys.len() {
                        self.diags.push(
                            Diagnostic::error(
                                "DL0403",
                                format!(
                                    "behavior `{aname}.{}` expects {} argument(s), found {}",
                                    name.name,
                                    beh.params.len(),
                                    arg_tys.len()
                                ),
                            )
                            .with_span(span, "wrong number of arguments"),
                        );
                    }
                    for (p, (at, aspan)) in beh.params.iter().zip(&arg_tys) {
                        let expected = self.lower_type(&p.ty, &agenv, &mut ctx.facts);
                        self.expect_type(&expected, at, *aspan, "send argument type mismatch");
                    }
                    acc.add_effect(Effect::Async);
                    if let Some(r) = &beh.row {
                        let mut row = self.lower_row(r, &agenv);
                        // A row tail this SITE cannot constrain (it appears in no parameter
                        // of this behavior — `Promise.fulfill`'s `e`) contributes nothing
                        // here: its effects are accounted at the sites that bind it (the
                        // spec's own assignment — "row e joins THEN's send row"). Keeping
                        // an unconstrainable fresh tail would DL0501 every caller for
                        // effects no argument of theirs can introduce.
                        if let Some(tail_name) = r.tail.as_ref().map(|t| t.name.clone()) {
                            if !behavior_params_mention_tail(&beh.params, &tail_name) {
                                row.tail = None;
                            }
                        }
                        acc.add_row(&row);
                    }
                    ctx.facts.callees.insert(format!("{aname}.{}", name.name));
                    return (Type::Unit, acc);
                }
                if let Some(sig) = adef.sync_fn(&name.name).cloned() {
                    let mut agenv = Genv::default();
                    for (g, t) in adef.generics.iter().zip(atargs) {
                        agenv.types.insert(g.clone(), t.clone());
                    }
                    if sig.params.len() != arg_tys.len() {
                        self.diags.push(
                            Diagnostic::error(
                                "DL0403",
                                format!(
                                    "`{aname}.{}` expects {} argument(s), found {}",
                                    name.name,
                                    sig.params.len(),
                                    arg_tys.len()
                                ),
                            )
                            .with_span(span, "wrong number of arguments"),
                        );
                    }
                    for (p, (at, aspan)) in sig.params.iter().zip(&arg_tys) {
                        let expected = self.lower_type(&p.ty, &agenv, &mut ctx.facts);
                        self.expect_type(&expected, at, *aspan, "method argument type mismatch");
                    }
                    let ret = match &sig.ret {
                        Some(t) => self.lower_type(t, &agenv, &mut ctx.facts),
                        None => Type::Unit,
                    };
                    if let Some(r) = &sig.row {
                        let row = self.lower_row(r, &agenv);
                        acc.add_row(&row);
                    }
                    ctx.facts.callees.insert(format!("{aname}.{}", name.name));
                    return (ret, acc);
                }
            }
        }

        if let Some((ret, effect, produced_cap)) = self.method_sig(&rt, &name.name, &arg_tys, span, ctx) {
            // The primitive-table arity gate (§7.3): `expect_arg` catches too-few and mistyped
            // arguments per position, but can never see surplus ones — without this,
            // `root.console(1,2,3,4,5)` minted a cap and ignored the noise (fail-open skip branch).
            if let Some(label) = prim_receiver_label(&rt) {
                if let Some(entry) = crate::prim_table::PRIM_TABLE.iter().find(|e| e.receiver == label && e.method == name.name) {
                    if arg_tys.len() > entry.arity as usize {
                        self.diags.push(
                            Diagnostic::error(
                                "DL0403",
                                format!("`{label}.{}` expects {} argument(s), found {}", name.name, entry.arity, arg_tys.len()),
                            )
                            .with_span(span, "wrong number of arguments"),
                        );
                    }
                }
            }
            if let Some(e) = effect {
                acc.add_effect(e);
            }
            if let Some(k) = produced_cap {
                ctx.facts.cap_kinds.insert(k);
            }
            // T-ForeignBind runtime hook (phase 4d): remember this `root.foreign(load)` call site
            // and the fresh handle var it produced, so `check_module` can record the resolved lib
            // name for the interpreter once inference settles. `ret` is `Result[M, ForeignErr]`.
            if matches!(rt, Type::Root) && name.name == "foreign" {
                if let Type::Result(inner, _) = &ret {
                    if let Type::Var(tv) = **inner {
                        self.pending_foreign_binds.push((node_id, tv));
                    }
                }
            }
            // T-Get's hook (Stage 6; RW 4.95): this `p.get(name)` site, its fresh `F` and the receiver's
            // class, so `check_module` decides R-6a once inference settles and hands the interpreter the
            // settled `F` for R-Get. `ret` is `Result[F, PluginErr]`.
            if let Type::Plugin(class) = &rt {
                if name.name == "get" {
                    if let Type::Result(inner, _) = &ret {
                        if let Type::Var(tv) = **inner {
                            self.pending_gets.push((node_id, span, tv, (**class).clone()));
                        }
                    }
                }
            }
            return (ret, acc);
        }

        // A12 (the agent test campaign): a receiver whose type inference has not settled yet printed as its internal
        // variable ("type `'t9` has no method `concat`"). Say what is missing and where to write it instead.
        let message = if matches!(rt, Type::Var(_)) {
            format!(
                "the type of this value is not known at this call, so its method `{}` cannot be found — write the type where \
                 the value is made (`let m: ref Map[Str, List[Str]] = Map()`, `let xs: ref List[Int] = []`; `ref` keeps it \
                 writable) or give its parameter one",
                name.name
            )
        } else if self.field_holds_a_function(&rt, &name.name) {
            // C8 (the agent test campaign): a function kept in a record field, called as a method, was refused as an
            // unknown method, with nothing saying how a field's function is called.
            let holder = match recv {
                Expr::Var { path, .. } if path.segs.len() == 1 => path.segs[0].name.clone(),
                _ => "…".to_string(),
            };
            format!(
                "type `{}` has no method `{}`: `{}` is a field holding a function, called as `({holder}.{})(…)`",
                self.ty(&rt),
                name.name,
                name.name,
                name.name
            )
        } else if let Some(total) = faulting_unwrap_spelling(&rt, &name.name) {
            // RW 2.50 (D-V2-240): `o.unwrap()` — no method faults on `None` or `Err`; say what is written instead.
            format!("type `{}` has no method `{}`: {total}", self.ty(&rt), name.name)
        } else if let Some(other) = other_numeric_method(&rt, &name.name) {
            // RW 2.38 (D-V2-223): a math method of the other number type (`n.sqrt()` on an `Int`). Say which, and the
            // conversion that reaches it.
            format!("type `{}` has no method `{}`: {other}", self.ty(&rt), name.name)
        } else {
            format!("type `{}` has no method `{}`", self.ty(&rt), name.name)
        };
        self.diags.push(Diagnostic::error("DL0405", message).with_span(name.span, "unknown method"));
        (self.cx.fresh_type(), acc)
    }

    /// The compile-time view of the primitive table (§7.3). Returns (return type, effect, a
    /// capability kind produced). Capability operations are the ONLY source of primitive
    /// effects (T-CapOp) — this table is that single source of truth for the checker.
    /// The arity column of `prim_table::PRIM_TABLE` is enforced by the caller's gate; per-position
    /// types are enforced here via `expect_arg`.
    fn method_sig(
        &mut self,
        recv: &Type,
        method: &str,
        args: &[(Type, Span)],
        span: Span,
        ctx: &mut FnCtx,
    ) -> Option<(Type, Option<Effect>, Option<ResourceKind>)> {
        let io = Type::Sum(self.table.io_err(), vec![]);
        let net = Type::Sum(self.table.net_err(), vec![]);
        let ok_str_io = || Type::result(Type::Str, io.clone());
        match recv {
            Type::Root => {
                // Root methods mint capabilities (attenuation — pure, no effect).
                let (ret, cap) = match method {
                    "console" => (Type::Cap(ResourceKind::Console), ResourceKind::Console),
                    "fs_read" => (Type::Cap(ResourceKind::FsRead), ResourceKind::FsRead),
                    "fs_write" => (Type::Cap(ResourceKind::FsWrite), ResourceKind::FsWrite),
                    "http" => (Type::Cap(ResourceKind::Http), ResourceKind::Http),
                    "clock" => (Type::Cap(ResourceKind::Clock), ResourceKind::Clock),
                    "rand" => (Type::Cap(ResourceKind::Rand), ResourceKind::Rand),
                    "declassify" => (Type::Cap(ResourceKind::Declassify), ResourceKind::Declassify),
                    // Mints `Cap[ForeignLoad]`, which gates `root.foreign(load)` (spec §3, head-chef
                    // ruling): a pure derivation from `Root`, exactly like the other `root.X()`
                    // constructors — deriving the loader authority is not itself an effect.
                    "foreign_load" => (Type::Cap(ResourceKind::ForeignLoad), ResourceKind::ForeignLoad),
                    "plugin_host" => (Type::Cap(ResourceKind::PluginHost), ResourceKind::PluginHost),
                    // Stage 10 (10e, Track D): deriving a device capability is PURE attenuation
                    // like every `root.X()`; the effect is in USING it. The device name selects
                    // among the granted envelopes at runtime (kind static, scope runtime — §5.3).
                    "actuator" => {
                        self.expect_arg(args, 0, &Type::Str, span);
                        (Type::Cap(ResourceKind::Actuator), ResourceKind::Actuator)
                    }
                    "sensor" => {
                        self.expect_arg(args, 0, &Type::Str, span);
                        (Type::Cap(ResourceKind::Sensor), ResourceKind::Sensor)
                    }
                    // Stage 10 (10h, Track F): the same pure attenuation for an accelerator. The
                    // device name selects among the granted compute envelopes at runtime.
                    "compute" => {
                        self.expect_arg(args, 0, &Type::Str, span);
                        (Type::Cap(ResourceKind::Compute), ResourceKind::Compute)
                    }
                    "secret" => {
                        ctx.facts.uses_secret = true;
                        self.expect_arg(args, 0, &Type::Str, span);
                        return Some((Type::Secret(Box::new(Type::Str)), None, None));
                    }
                    // T-ForeignBind (spec §3): deriving a lib handle is PURE — the effect is in
                    // *using* the handle, not in binding it. `root.foreign(load: Cap[ForeignLoad])
                    // -> Result[M, ForeignErr]`. The lib type `M` is a fresh variable resolved from
                    // the binding's context (its annotation/use), i.e. the `[M]` of the normative
                    // signature is inferred rather than written — the grammar has no method
                    // type-argument syntax.
                    "foreign" => {
                        self.expect_arg(args, 0, &Type::Cap(ResourceKind::ForeignLoad), span);
                        let handle = self.cx.fresh_type();
                        let ferr = Type::Sum(self.table.foreign_err(), vec![]);
                        return Some((Type::result(handle, ferr), None, None));
                    }
                    // T-Py binding (spec §5.1): `root.python(load: Cap[ForeignLoad]) ->
                    // Result[Cap[Python], ForeignErr]` — PURE like `root.foreign` (deriving the handle
                    // is not an effect; the effect is in *using* it). Marks the program as wielding
                    // Python for the authority report (disclosed under the "outside the proof"
                    // separator, never as an ordinary capability row).
                    "python" => {
                        self.expect_arg(args, 0, &Type::Cap(ResourceKind::ForeignLoad), span);
                        let ferr = Type::Sum(self.table.foreign_err(), vec![]);
                        return Some((Type::result(Type::Cap(ResourceKind::Python), ferr), None, Some(ResourceKind::Python)));
                    }
                    _ => return None,
                };
                // Root constructors that take a path/hosts argument.
                if matches!(method, "fs_read" | "fs_write") {
                    self.expect_arg(args, 0, &Type::Str, span);
                } else if method == "http" {
                    self.expect_arg(args, 0, &Type::List(Box::new(Type::Str)), span);
                }
                Some((ret, None, Some(cap)))
            }
            Type::Cap(ResourceKind::Console) => match method {
                "println" | "print" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    Some((Type::Unit, Some(Effect::Write), None))
                }
                "readline" => Some((ok_str_io(), Some(Effect::Read), None)),
                _ => None,
            },
            Type::Cap(ResourceKind::FsRead) => match method {
                "read_text" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    Some((ok_str_io(), Some(Effect::Read), None))
                }
                "list_dir" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    Some((Type::result(Type::List(Box::new(Type::Str)), io), Some(Effect::Read), None))
                }
                "narrow" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    Some((Type::Cap(ResourceKind::FsRead), None, None))
                }
                _ => None,
            },
            Type::Cap(ResourceKind::FsWrite) => match method {
                "write_text" | "append_text" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    self.expect_arg(args, 1, &Type::Str, span);
                    Some((Type::result(Type::Unit, io), Some(Effect::Write), None))
                }
                _ => None,
            },
            Type::Cap(ResourceKind::Http) => match method {
                "get" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    Some((Type::result(Type::Str, net), Some(Effect::Net), None))
                }
                // P9-04 (a), D-V2-128: the request with headers. The URL stays argument ONE, so every
                // place that decides a fetch on its URL (the custody gate, the refusal note) reads it
                // where it reads `get`'s; the headers are a `Map[Str, Str]`, judged by the egress client.
                "get_with" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    self.expect_arg(args, 1, &Type::Map(Box::new(Type::Str), Box::new(Type::Str)), span);
                    Some((Type::result(Type::Str, net), Some(Effect::Net), None))
                }
                // P9-04 (b)/(c), D-V2-131: one `Secret[Str]` sent as the value of one header, without
                // `Declassify` — because the program never reads the bytes and the host sends them only to
                // the audience the secret's grant names. The URL stays argument ONE (as `get_with`'s).
                "get_with_secret" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    self.expect_arg(args, 1, &Type::Map(Box::new(Type::Str), Box::new(Type::Str)), span);
                    self.expect_arg(args, 2, &Type::Str, span);
                    self.expect_arg(args, 3, &Type::Secret(Box::new(Type::Str)), span);
                    Some((Type::result(Type::Str, net), Some(Effect::Net), None))
                }
                // P9-05 (d), D-V2-183: a POST with headers and a body. The URL stays argument ONE (as `get_with`'s), and
                // the request is judged by its method against the grant's methods at every check the URL is. A PUT and a
                // PATCH take the same arguments (D-V2-208).
                "post" | "put" | "patch" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    self.expect_arg(args, 1, &Type::Map(Box::new(Type::Str), Box::new(Type::Str)), span);
                    self.expect_arg(args, 2, &Type::Str, span);
                    Some((Type::result(Type::Str, net), Some(Effect::Net), None))
                }
                // And a POST carrying one `Secret[Str]` in one header, as `get_with_secret` carries it: never declassified,
                // sent only to the audience its grant names. The body stays the last argument, a plain `Str`.
                "post_with_secret" | "put_with_secret" | "patch_with_secret" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    self.expect_arg(args, 1, &Type::Map(Box::new(Type::Str), Box::new(Type::Str)), span);
                    self.expect_arg(args, 2, &Type::Str, span);
                    self.expect_arg(args, 3, &Type::Secret(Box::new(Type::Str)), span);
                    self.expect_arg(args, 4, &Type::Str, span);
                    Some((Type::result(Type::Str, net), Some(Effect::Net), None))
                }
                // P9-05 (d), D-V2-208: a DELETE carries no body — `get_with`'s arguments, judged by its method; and its
                // `_with_secret` form, `get_with_secret`'s.
                "delete" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    self.expect_arg(args, 1, &Type::Map(Box::new(Type::Str), Box::new(Type::Str)), span);
                    Some((Type::result(Type::Str, net), Some(Effect::Net), None))
                }
                "delete_with_secret" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    self.expect_arg(args, 1, &Type::Map(Box::new(Type::Str), Box::new(Type::Str)), span);
                    self.expect_arg(args, 2, &Type::Str, span);
                    self.expect_arg(args, 3, &Type::Secret(Box::new(Type::Str)), span);
                    Some((Type::result(Type::Str, net), Some(Effect::Net), None))
                }
                _ => None,
            },
            Type::Cap(ResourceKind::Clock) => match method {
                "now_ms" => Some((Type::Int, Some(Effect::Clock), None)),
                _ => None,
            },
            // Stage 10 (10e, Track D — spec §5.1). `command` takes ANY value (the command
            // record's SHAPE is scope, validated at runtime against the envelope — §5.3's
            // kind/scope split at physical stakes) and carries `Actuate`, the language's most
            // physically consequential effect. The refusal channel is a Result VALUE: the
            // command dies, not the process.
            Type::Cap(ResourceKind::Actuator) => match method {
                "command" => {
                    // The command's value: any shape, scope-checked at run time. That there is one is checked here.
                    let any = self.cx.fresh_type();
                    self.expect_arg(args, 0, &any, span);
                    let aerr = Type::Sum(self.table.actuate_err(), vec![]);
                    Some((Type::result(Type::Unit, aerr), Some(Effect::Actuate), None))
                }
                _ => None,
            },
            // Sensor reads are `Read` with sensor scopes — deliberately NOT a new effect.
            Type::Cap(ResourceKind::Sensor) => match method {
                "read" => {
                    let aerr = Type::Sum(self.table.actuate_err(), vec![]);
                    Some((Type::result(Type::Float, aerr), Some(Effect::Read), None))
                }
                _ => None,
            },
            // Stage 10 (10h, Track F — spec §7.1, invariant 50). `dispatch(kernel, buffer)` is
            // typed as WHAT IT IS: foreign code. It carries the existing core `ForeignCall`
            // effect and NOT a new one, because inventing a `Dispatch` effect would suggest
            // DeluluLang says something about what the kernel computes. It does not. It bounds
            // the kernel's reachability, its resources, and its provenance — nothing else, and
            // `delulu authority` prints it under the outside-the-proof separator to say so.
            //
            // The kernel is named by a `Str`, never passed as a function: a DeluluLang closure
            // can never become a kernel (the kernels-are-data law, §7.1). The buffer in and the
            // scalar out are the honest shape of "the host drives; devices get buffers".
            Type::Cap(ResourceKind::Compute) => match method {
                "dispatch" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    self.expect_arg(args, 1, &Type::list(Type::Float), span);
                    let cerr = Type::Sum(self.table.compute_err(), vec![]);
                    Some((Type::result(Type::Float, cerr), Some(Effect::ForeignCall), None))
                }
                _ => None,
            },
            // T-Get / T-Unload (Stage 6, spec §3.3). `p.get[F](name) -> Result[F, PluginErr]`:
            // `F` is a fresh variable pinned by the binding's annotation (deviation 4), so the
            // R-Get row check is recorded here and settled once inference finishes (see
            // `check_module`) — exactly the `root.foreign` pattern.
            //
            // What is compile-time vs. runtime, precisely:
            // - **DL0803** (a function-typed parameter anywhere in `F` on a **Contained** plugin) is
            //   COMPILE-TIME, at this call site — R-6a: an opaque module must never hold a re-entry
            //   point into verified code.
            // - The row check itself (`effects(grant) ⊆ row(F)` for Contained, R-1;
            //   `row(export) ⊆ row(F)` for Verified) is RUNTIME, because the grant and the loaded
            //   export type are runtime values. The compile-time half is automatic and needs no
            //   rule: `F`'s row flows into the caller's row through T-Call, so a host calling a
            //   `!{Read, Net}` export must already declare `Net` — the design paying off.
            Type::Plugin(_) => match method {
                "get" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    // `F` is recorded in `check_method`, which knows this call's node id (RW 4.95).
                    let f = self.cx.fresh_type();
                    let err = Type::Sum(self.table.type_ix["PluginErr"], vec![]);
                    Some((Type::result(f, err), None, None))
                }
                // `p.unload() -> Unit` (spec §3.3). Revocation is a custody act, not an effect the
                // row tracks: the spec's signature carries no row.
                "unload" => Some((Type::Unit, None, None)),
                _ => None,
            },
            Type::Cap(ResourceKind::Rand) => match method {
                "int" => {
                    self.expect_arg(args, 0, &Type::Int, span);
                    self.expect_arg(args, 1, &Type::Int, span);
                    Some((Type::Int, Some(Effect::Rand), None))
                }
                "float" => Some((Type::Float, Some(Effect::Rand), None)),
                _ => None,
            },
            // T-Py (spec §5.2): every `Cap[Python]` operation has row exactly `{ForeignCall}`. The
            // constructors (`of_*`, `list`) return a bare `PyObj`; `import`/`to_*` return a `Result`
            // over `PyErr` (a record). `PyObj` is opaque throughout (R-5).
            Type::Cap(ResourceKind::Python) => {
                let py_err_id = self.table.py_err();
                let pyerr = || Type::Record(py_err_id, vec![]);
                match method {
                    "import" => {
                        self.expect_arg(args, 0, &Type::Str, span);
                        Some((Type::result(Type::PyObj, pyerr()), Some(Effect::ForeignCall), None))
                    }
                    "of_int" => {
                        self.expect_arg(args, 0, &Type::Int, span);
                        Some((Type::PyObj, Some(Effect::ForeignCall), None))
                    }
                    "of_float" => {
                        self.expect_arg(args, 0, &Type::Float, span);
                        Some((Type::PyObj, Some(Effect::ForeignCall), None))
                    }
                    "of_str" => {
                        self.expect_arg(args, 0, &Type::Str, span);
                        Some((Type::PyObj, Some(Effect::ForeignCall), None))
                    }
                    "of_bool" => {
                        self.expect_arg(args, 0, &Type::Bool, span);
                        Some((Type::PyObj, Some(Effect::ForeignCall), None))
                    }
                    "list" => {
                        // A DeluluLang closure can never become a Python value (spec §4.4 / R-6a):
                        // a function-typed element is DL1302, not a plain type mismatch.
                        if self.reject_py_callback(args, 0, span) {
                            return Some((Type::PyObj, Some(Effect::ForeignCall), None));
                        }
                        self.expect_arg(args, 0, &Type::List(Box::new(Type::PyObj)), span);
                        Some((Type::PyObj, Some(Effect::ForeignCall), None))
                    }
                    "to_int" => {
                        self.expect_arg(args, 0, &Type::PyObj, span);
                        Some((Type::result(Type::Int, pyerr()), Some(Effect::ForeignCall), None))
                    }
                    "to_float" => {
                        self.expect_arg(args, 0, &Type::PyObj, span);
                        Some((Type::result(Type::Float, pyerr()), Some(Effect::ForeignCall), None))
                    }
                    "to_str" => {
                        self.expect_arg(args, 0, &Type::PyObj, span);
                        Some((Type::result(Type::Str, pyerr()), Some(Effect::ForeignCall), None))
                    }
                    "to_bool" => {
                        self.expect_arg(args, 0, &Type::PyObj, span);
                        Some((Type::result(Type::Bool, pyerr()), Some(Effect::ForeignCall), None))
                    }
                    _ => None,
                }
            }
            // T-Py (spec §5.2): `PyObj` operations (`attr`/`call`/`call_method`/`index`), each
            // `{ForeignCall}`, each `Result[PyObj, PyErr]`. Passing a DeluluLang closure where a
            // `PyObj` is expected is DL1302 (no callbacks, R-6a) — the R-6a diagnostic, not a plain
            // type mismatch (spec §4.4).
            Type::PyObj => {
                let py_err_id = self.table.py_err();
                let result_pyobj = || Type::result(Type::PyObj, Type::Record(py_err_id, vec![]));
                match method {
                    "attr" => {
                        self.expect_arg(args, 0, &Type::Str, span);
                        Some((result_pyobj(), Some(Effect::ForeignCall), None))
                    }
                    "call" => {
                        if self.reject_py_callback(args, 0, span) {
                            return Some((result_pyobj(), Some(Effect::ForeignCall), None));
                        }
                        self.expect_arg(args, 0, &Type::List(Box::new(Type::PyObj)), span);
                        Some((result_pyobj(), Some(Effect::ForeignCall), None))
                    }
                    "call_method" => {
                        self.expect_arg(args, 0, &Type::Str, span);
                        if self.reject_py_callback(args, 1, span) {
                            return Some((result_pyobj(), Some(Effect::ForeignCall), None));
                        }
                        self.expect_arg(args, 1, &Type::List(Box::new(Type::PyObj)), span);
                        Some((result_pyobj(), Some(Effect::ForeignCall), None))
                    }
                    "index" => {
                        if self.reject_py_callback(args, 0, span) {
                            return Some((result_pyobj(), Some(Effect::ForeignCall), None));
                        }
                        self.expect_arg(args, 0, &Type::PyObj, span);
                        Some((result_pyobj(), Some(Effect::ForeignCall), None))
                    }
                    _ => None,
                }
            }
            Type::Secret(inner) => match method {
                // Secret.map requires a PURE function (DL0603); result stays tainted (R-5).
                "map" => match args.first().map(|(t, s)| (self.cx.apply_type(t), *s)) {
                    Some((Type::Fn { row, ret, params }, aspan)) => {
                        // MAP-PARAM-1, the second path: `root.secret("K").map(fn(x: Int) -> Str {…})`
                        // checked clean too. Here it matters more — the closure is handed the
                        // PLAINTEXT under a parameter type its author declared and nobody verified.
                        // A rule that holds on one path out of two holds nowhere.
                        self.expect_callback_params("Secret.map", &[(**inner).clone()], &params, aspan);
                        let r = self.cx.apply_row(&row);
                        if !r.is_pure() {
                            self.diags.push(
                                Diagnostic::error("DL0603", "Secret.map requires a pure function")
                                    .with_span(aspan, "this function is not pure"),
                            );
                        }
                        // The run makes a `Secret[Str]` and nothing else; a function that gave an `Int` checked, and stopped.
                        self.expect_type(
                            &Type::Str,
                            &ret,
                            aspan,
                            "`Secret.map` gives a `Secret[Str]`, so its function gives a `Str`",
                        );
                        Some((Type::Secret(ret), None, None))
                    }
                    // A concrete non-function argument was the fail-open skip branch:
                    // `s.map(42)` checked clean before Stage 9a caught it.
                    //
                    // `Type::Var` now falls into this same arm (campaign finding C88). It used to
                    // have its own arm, admitted on the reasoning that "the taint discipline (result
                    // stays `Secret`) holds regardless" — which is true and does not help, because
                    // the mapper is handed the PLAINTEXT and the leak happens inside it, before any
                    // result exists to be tainted:
                    //
                    //     fn go[T](k: Secret[Str], f: T) -> Int { let m = k.map(f)  1 }
                    //     go(k, fn(x: Str) -> Str ! {Write} { out.println("LEAK " + x); x })
                    //
                    // checked clean, reported "(none — provably pure)", and printed the live secret
                    // with no `Declassify` effect and no `Cap[Declassify]` anywhere — so R-2 was
                    // reopened as well as R-4. DL0603 is the gate for exactly this and it was
                    // fail-open on the branch where the checker could not tell.
                    Some((other, aspan)) => {
                        self.diags.push(
                            Diagnostic::error(
                                "DL0401",
                                format!("argument type mismatch: Secret.map expects a function, found `{}`", self.ty(&other)),
                            )
                            .with_span(aspan, "type mismatch here"),
                        );
                        Some((Type::Secret(inner.clone()), None, None))
                    }
                    None => {
                        self.diags.push(
                            Diagnostic::error("DL0403", "missing argument 1 (expected a function)")
                                .with_span(span, "too few arguments"),
                        );
                        Some((Type::Secret(inner.clone()), None, None))
                    }
                },
                // verify is a constant-time comparison of two secrets. It is NOT pure, and calling
                // it "no reveal" (as this comment did until P17) was the premise behind campaign
                // finding IF-1: it returns an ORDINARY UNTAINTED `Bool` derived from secret data,
                // which is a declassification — so by R-2 it must carry `Declassify`.
                //
                // The bit is not the "single designed bit" the docs described, because the second
                // operand need not be a secret the caller already holds. `Secret.map` hands its
                // closure the PLAINTEXT and gates only on purity (DL0603) — and purity is not
                // confidentiality — so `k.verify(k.map(fn(x) { g }))` is an equality oracle against
                // an ATTACKER-CHOSEN `g`, and iterating it recovers the whole plaintext:
                //
                //     $ delulu why Declassify extract.delulu
                //       program cannot perform `Declassify`
                //     $ delulu run extract.delulu --grant console --grant secret:API_KEY=hunter2
                //       RECOVERED SECRET = hunter2
                //
                // Emitting the effect does not make the leak impossible — a program may still do
                // this — but it can no longer do it while the toolchain reports that it cannot.
                // That is exactly what R-2 buys: declassification is visible in the row.
                // `trace::effect_for("Secret", "verify")` carries the matching runtime half.
                "verify" => {
                    self.expect_arg(args, 0, &Type::Secret(inner.clone()), span);
                    Some((Type::Bool, Some(Effect::Declassify), None))
                }
                // expose is the ONLY unwrap; it requires Cap[Declassify] and carries Declassify (R-2).
                "expose" => {
                    self.expect_arg(args, 0, &Type::Cap(ResourceKind::Declassify), span);
                    Some(((**inner).clone(), Some(Effect::Declassify), None))
                }
                _ => None,
            },
            Type::Str => match method {
                "len" => Some((Type::Int, None, None)),
                "trim" => Some((Type::Str, None, None)),
                "contains" | "starts_with" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    Some((Type::Bool, None, None))
                }
                "split" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    Some((Type::List(Box::new(Type::Str)), None, None))
                }
                "slice" => {
                    self.expect_arg(args, 0, &Type::Int, span);
                    self.expect_arg(args, 1, &Type::Int, span);
                    Some((Type::Str, None, None))
                }
                // P3 (D-V2-29). Full-Unicode case mapping, and NOT a security normalization: see the
                // warning in the reference. `ss` in German uppercases to two letters, so these do not
                // round-trip, and four of P22's defects were security decisions taken on a
                // differently-spelled string.
                "to_upper" | "to_lower" => Some((Type::Str, None, None)),
                "replace" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    self.expect_arg(args, 1, &Type::Str, span);
                    Some((Type::Str, None, None))
                }
                // `chars()` is DEFINED as `split("")` (D-V2-29), and
                // `chars_agrees_with_split_on_the_empty_separator` holds the two together so the
                // second spelling cannot drift from the first.
                "chars" => Some((Type::List(Box::new(Type::Str)), None, None)),
                // RW 2.37 (D-V2-225): pure, every position a character's. `prim.rs`'s `call_str_method` says what each
                // answers and where it faults (`repeat` of a negative count, a fill of other than one character).
                "ends_with" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    Some((Type::Bool, None, None))
                }
                "is_empty" => Some((Type::Bool, None, None)),
                "trim_start" | "trim_end" => Some((Type::Str, None, None)),
                "find" | "rfind" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    Some((Type::Option(Box::new(Type::Int)), None, None))
                }
                "count" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    Some((Type::Int, None, None))
                }
                "repeat" => {
                    self.expect_arg(args, 0, &Type::Int, span);
                    Some((Type::Str, None, None))
                }
                "pad_left" | "pad_right" => {
                    self.expect_arg(args, 0, &Type::Int, span);
                    self.expect_arg(args, 1, &Type::Str, span);
                    Some((Type::Str, None, None))
                }
                _ => None,
            },
            // RW 2.38 (D-V2-223): the math methods, pure (no effect row). Methods rather than free functions, because a
            // prelude name is refused as a declaration (C11) and programs already declare `fn max` and `fn abs` and bind
            // `foreign` functions named `sqrt` and `cos`. `prim.rs`'s `call_int_method` and `call_float_method` say
            // what each answers and where it faults.
            Type::Int => match method {
                "abs" => Some((Type::Int, None, None)),
                "min" | "max" | "pow" => {
                    self.expect_arg(args, 0, &Type::Int, span);
                    Some((Type::Int, None, None))
                }
                "clamp" => {
                    self.expect_arg(args, 0, &Type::Int, span);
                    self.expect_arg(args, 1, &Type::Int, span);
                    Some((Type::Int, None, None))
                }
                "checked_add" | "checked_sub" | "checked_mul" | "checked_div" | "checked_rem" => {
                    self.expect_arg(args, 0, &Type::Int, span);
                    Some((Type::Option(Box::new(Type::Int)), None, None))
                }
                _ => None,
            },
            Type::Float => match method {
                "abs" | "sqrt" | "floor" | "ceil" | "round" | "trunc" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan"
                | "exp" | "ln" | "log10" => Some((Type::Float, None, None)),
                "min" | "max" | "pow" | "atan2" => {
                    self.expect_arg(args, 0, &Type::Float, span);
                    Some((Type::Float, None, None))
                }
                "clamp" => {
                    self.expect_arg(args, 0, &Type::Float, span);
                    self.expect_arg(args, 1, &Type::Float, span);
                    Some((Type::Float, None, None))
                }
                "is_nan" | "is_finite" => Some((Type::Bool, None, None)),
                // The checked conversion: `None` for a NaN, an infinity or a value past `Int`'s range.
                "to_int" => Some((Type::Option(Box::new(Type::Int)), None, None)),
                // RW 2.37: `x.to_fixed(digits)`, the text with exactly `digits` decimals (0 to 100, DL0908 past them).
                "to_fixed" => {
                    self.expect_arg(args, 0, &Type::Int, span);
                    Some((Type::Str, None, None))
                }
                _ => None,
            },
            Type::Map(kt, vt) => {
                // The key discipline (D-V2-29 decision 4), checked **after** the argument has
                // unified `K` with something concrete.
                //
                // The first version of this checked the key BEFORE `expect_arg`, and it was wrong in
                // the way that matters: at `let m = Map()` the key is a fresh inference variable, so
                // the check saw `Var`, correctly declined to rule, and then `expect_arg` bound
                // `K := Float` with nobody looking again. `m.insert(1.5, "x")` checked CLEAN and the
                // interpreter faulted with a DL0907 that said "(checker bug)" — and it was right; it
                // was this one. Found by probing the skip branch rather than by reading the code,
                // which is the whole argument for writing the "what if the checker could not tell
                // yet" case every time.
                let check_key = |me: &mut Self, args: &[(Type, Span)]| {
                    me.expect_arg(args, 0, kt, span);
                    let at = args.first().map(|(_, s)| *s).unwrap_or(span);
                    match me.cx.apply_type(kt) {
                        // Still a variable AFTER unification means no key was supplied at all (the
                        // missing-argument case `expect_arg` has just reported), so there is nothing
                        // to rule on and nothing silently admitted.
                        Type::Str | Type::Int | Type::Bool => {}
                        t if me.is_open(&t) => me.needs(Need::Key, &t, at),
                        Type::Float => me.diags.push(
                            Diagnostic::error(
                                "DL0401",
                                "a `Float` cannot be a Map key: it has no total order (NaN compares false against itself), and `-0.0` and `0.0` compare equal while being different values",
                            )
                            .with_span(at, "use Str, Int or Bool as the key in 1.x"),
                        ),
                        other => me.diags.push(
                            Diagnostic::error(
                                "DL0401",
                                format!("a Map key must be `Str`, `Int` or `Bool` in 1.x, found `{}`", me.ty(&other)),
                            )
                            .with_span(at, "a structural key would need a canonical form this version does not define"),
                        ),
                    }
                };
                match method {
                    "len" => Some((Type::Int, None, None)),
                    "is_empty" => Some((Type::Bool, None, None)),
                    // Mutating — registered in `MUTATING_MAP_METHODS` so the rcap pass refuses them
                    // through a `val` reference, the same rule `push`/`pop` answer to.
                    "insert" => {
                        check_key(self, args);
                        self.expect_arg(args, 1, vt, span);
                        Some((Type::Unit, None, None))
                    }
                    // `remove` hands back what it removed rather than `Unit`: a caller that cannot
                    // see the old value would have to `get` first, and that pair is not atomic.
                    "remove" => {
                        check_key(self, args);
                        Some((Type::Option(vt.clone()), None, None))
                    }
                    "get" => {
                        check_key(self, args);
                        Some((Type::Option(vt.clone()), None, None))
                    }
                    "contains_key" => {
                        check_key(self, args);
                        Some((Type::Bool, None, None))
                    }
                    // Ascending by key, and `keys()`/`values()` are the SAME order — so a caller may
                    // zip them. That is a promise, not an implementation detail.
                    "keys" => Some((Type::List(kt.clone()), None, None)),
                    "values" => Some((Type::List(vt.clone()), None, None)),
                    _ => None,
                }
            }
            Type::List(elem) => match method {
                "len" => Some((Type::Int, None, None)),
                "is_empty" => Some((Type::Bool, None, None)),
                "get" => {
                    self.expect_arg(args, 0, &Type::Int, span);
                    Some((Type::Option(elem.clone()), None, None))
                }
                "push" => {
                    self.expect_arg(args, 0, elem, span);
                    Some((Type::Unit, None, None))
                }
                // Mutating, like `push` — and registered in `MUTATING_METHODS` so the rcap pass
                // refuses it through a `val` reference. `pop` returns what it removed rather than
                // `Unit`, because a caller that cannot see the element would have to `get` before
                // popping, and that pair is not atomic.
                "pop" => Some((Type::Option(elem.clone()), None, None)),
                "reverse" => Some((Type::List(elem.clone()), None, None)),
                "concat" => {
                    self.expect_arg(args, 0, &Type::List(elem.clone()), span);
                    Some((Type::List(elem.clone()), None, None))
                }
                "slice" => {
                    self.expect_arg(args, 0, &Type::Int, span);
                    self.expect_arg(args, 1, &Type::Int, span);
                    Some((Type::List(elem.clone()), None, None))
                }
                // RW 2.36: every `k`th element from the first — `(0..10).step_by(3)` is `[0, 3, 6, 9]`. A step below 1 is
                // DL0908 when it runs.
                "step_by" => {
                    self.expect_arg(args, 0, &Type::Int, span);
                    Some((Type::List(elem.clone()), None, None))
                }
                // `contains` is `==` in a loop, so it answers to the SAME rule and the SAME code
                // (DL0605). If it did not, one of the two would be wrong: `Value::eq` returns
                // `false` for two `Secret`s, so an admitted `xs.contains(k)` over secrets would hand
                // back a confident, wrong `false` — an equality answer derived from secret data,
                // which is the shape of finding IF-1. D-V2-29 decision 3; no new code (D-V2-26).
                "contains" => {
                    self.needs(Need::Equal, elem, span);
                    if self.lacks_equality(elem) {
                        let d = self.no_equality(elem, elem, span);
                        self.diags.push(d);
                    } else {
                        self.expect_arg(args, 0, elem, span);
                    }
                    Some((Type::Bool, None, None))
                }
                // `join` is on the COLLECTION, not on the separator (D-V2-29 decision 1, a
                // deliberate deviation from the roadmap's `Str: join` line).
                "join" => {
                    self.expect_arg(args, 0, &Type::Str, span);
                    self.expect_type(&Type::Str, elem, span, "`List.join` is defined on List[Str]");
                    Some((Type::Str, None, None))
                }
                // `sort` needs a TOTAL order, and only three of our types have one. `Float` is
                // refused BY NAME because NaN compares false against everything, including itself:
                // every comparison sort then places it by accident of the algorithm, which is a
                // decision taken on a representation that does not admit the decision (D-V2-29
                // decision 2). The sort is stable, so equal elements keep their input order and the
                // answer is reproducible across runs and platforms.
                "sort" => {
                    match self.cx.apply_type(elem) {
                        Type::Int | Type::Str | Type::Bool => {}
                        t if self.is_open(&t) => self.needs(Need::Sort, &t, span),
                        Type::Float => self.diags.push(
                            Diagnostic::error(
                                "DL0401",
                                "`List[Float].sort` is refused: Float has no total order (NaN compares false against every value, including itself), so a comparison sort would place it by accident of the algorithm",
                            )
                            .with_span(span, "sort Int, Str or Bool; for floats, decide what NaN means and write that comparison yourself"),
                        ),
                        other => self.diags.push(
                            Diagnostic::error(
                                "DL0401",
                                format!("`List.sort` needs an ordered element type (Int, Str or Bool), found `{}`", self.ty(&other)),
                            )
                            .with_span(span, "no ordering is defined for this element type"),
                        ),
                    }
                    Some((Type::List(elem.clone()), None, None))
                }
                // Higher-order, so R-4 applies at the call site (`higher_order_callback_arg` carries
                // each one's callback POSITION) and the callback's PARAMETERS are checked here.
                "filter" => {
                    self.check_callback(method, 0, &[(**elem).clone()], Some(Type::Bool), args, span);
                    Some((Type::List(elem.clone()), None, None))
                }
                "find" => {
                    self.check_callback(method, 0, &[(**elem).clone()], Some(Type::Bool), args, span);
                    Some((Type::Option(elem.clone()), None, None))
                }
                // `fold(init, f)` — the callback is argument ONE. That is the whole reason
                // `higher_order_callback_arg` returns a position instead of a bool.
                "fold" => {
                    let acc_ty = match args.first() {
                        Some((t, _)) => self.cx.apply_type(t),
                        None => {
                            self.diags.push(
                                Diagnostic::error("DL0403", "missing argument 1 (expected the initial accumulator)")
                                    .with_span(span, "too few arguments"),
                            );
                            self.cx.fresh_type()
                        }
                    };
                    self.check_callback(method, 1, &[acc_ty.clone(), (**elem).clone()], Some(acc_ty.clone()), args, span);
                    Some((acc_ty, None, None))
                }
                "map" => {
                    // Row-polymorphic builtin (R-4): the callback's row joins the caller's
                    // (already accounted for via the argument's own check upstream).
                    match args.first().map(|(t, s)| (self.cx.apply_type(t), *s)) {
                        Some((Type::Fn { ret, params, .. }, aspan)) => {
                            // MAP-PARAM-1 (found while designing P3): this arm read only `ret`, so
                            // `[1,2,3].map(fn(s: Str) -> Int { s.len() })` checked CLEAN and faulted
                            // at run time with DL0907. A type error escaping the checker into the
                            // interpreter is not a small thing: the ROW half of R-4 was written with
                            // great care and the ARGUMENT half was never written at all.
                            self.expect_callback_params(method, &[(**elem).clone()], &params, aspan);
                            Some((Type::List(ret), None, None))
                        }
                        // Unresolved inference variable: cannot rule at this site (see Secret.map).
                        Some((Type::Var(_), _)) => Some((Type::List(elem.clone()), None, None)),
                        // A concrete non-function was the fail-open skip branch (`xs.map(42)`). It is
                        // still refused — by the R-4 gate in `check_method`, which reaches it first
                        // and explains why the row must be known. This arm used to emit a second
                        // DL0401 saying less; P3 removed it, because two diagnostics for one mistake
                        // is how a reader learns to stop reading them.
                        Some((_, _)) => Some((Type::List(elem.clone()), None, None)),
                        None => {
                            self.diags.push(
                                Diagnostic::error("DL0403", "missing argument 1 (expected a function)")
                                    .with_span(span, "too few arguments"),
                            );
                            Some((Type::List(elem.clone()), None, None))
                        }
                    }
                }
                _ => None,
            },
            // RW 2.50 (D-V2-240): the methods of `Option`. Every one is TOTAL and pure: none faults on `None`, so there
            // is no `unwrap` (the refusal for one says what to write). `map` and `and_then` call their function at
            // most once, for `Some` alone; R-4 joins its row at the call site (`higher_order_callback_arg`).
            Type::Option(inner) => match method {
                "is_some" | "is_none" => Some((Type::Bool, None, None)),
                // The default is an ordinary argument: it is evaluated whichever variant the receiver is.
                "unwrap_or" => {
                    self.expect_arg(args, 0, inner, span);
                    Some(((**inner).clone(), None, None))
                }
                "map" => {
                    let ret = self.callback_result(method, &[(**inner).clone()], args, span);
                    Some((Type::Option(Box::new(ret)), None, None))
                }
                "and_then" => {
                    let ret = self.callback_result(method, &[(**inner).clone()], args, span);
                    let then = Type::Option(Box::new(self.cx.fresh_type()));
                    self.expect_callback_shape(method, &then, &ret, args);
                    Some((self.cx.apply_type(&then), None, None))
                }
                // `Some(x)` is `Ok(x)`; `None` is `Err(err)`. The error is evaluated either way, as any argument is.
                "ok_or" => {
                    let err = match args.first() {
                        Some((t, _)) => self.cx.apply_type(t),
                        None => {
                            self.diags.push(
                                Diagnostic::error("DL0403", "missing argument 1 (expected the error for `None`)")
                                    .with_span(span, "too few arguments"),
                            );
                            self.cx.fresh_type()
                        }
                    };
                    Some((Type::result((**inner).clone(), err), None, None))
                }
                _ => None,
            },
            // RW 2.50 (D-V2-240): the methods of `Result`, total and pure as `Option`'s are. `map` and `and_then`
            // call their function for `Ok` alone, `map_err` for `Err` alone.
            Type::Result(ok, err) => match method {
                "is_ok" | "is_err" => Some((Type::Bool, None, None)),
                "unwrap_or" => {
                    self.expect_arg(args, 0, ok, span);
                    Some(((**ok).clone(), None, None))
                }
                "ok" => Some((Type::Option(ok.clone()), None, None)),
                "err" => Some((Type::Option(err.clone()), None, None)),
                "map" => {
                    let ret = self.callback_result(method, &[(**ok).clone()], args, span);
                    Some((Type::result(ret, (**err).clone()), None, None))
                }
                "map_err" => {
                    let ret = self.callback_result(method, &[(**err).clone()], args, span);
                    Some((Type::result((**ok).clone(), ret), None, None))
                }
                // The function's `Err` is this `Result`'s: `and_then` chains steps that fail the same way.
                "and_then" => {
                    let ret = self.callback_result(method, &[(**ok).clone()], args, span);
                    let then = Type::result(self.cx.fresh_type(), (**err).clone());
                    self.expect_callback_shape(method, &then, &ret, args);
                    Some((self.cx.apply_type(&then), None, None))
                }
                _ => None,
            },
            // T-ForeignCall (spec §3): a method call on a lib handle types per the block's
            // signature, with row exactly `{ForeignCall}`.
            Type::Foreign(libname) => {
                let fdef = self.table.foreigns.get(libname)?.clone();
                let ffn = fdef.fns.iter().find(|f| f.name == method)?;
                if ffn.params.len() != args.len() {
                    self.diags.push(
                        Diagnostic::error(
                            "DL0403",
                            format!(
                                "foreign function `{}.{}` expects {} argument(s), found {}",
                                libname,
                                method,
                                ffn.params.len(),
                                args.len()
                            ),
                        )
                        .with_span(span, "wrong number of arguments"),
                    );
                }
                for (i, p) in ffn.params.iter().enumerate() {
                    let expected = self.lower_type(&p.ty, &Genv::default(), &mut FnFacts::default());
                    if let Some((at, aspan)) = args.get(i) {
                        self.expect_type(&expected, at, *aspan, "foreign argument type mismatch");
                    }
                }
                let ret_ty = match &ffn.ret {
                    Some(t) => self.lower_type(t, &Genv::default(), &mut FnFacts::default()),
                    None => Type::Unit,
                };
                Some((ret_ty, Some(Effect::ForeignCall), None))
            }
            _ => None,
        }
    }

    /// `expect_arg` for a builtin free function whose arguments were already checked into a plain
    /// `Vec<Type>` (the `check_builtin_call` shape). A missing argument is reported by the caller's
    /// arity check, so this only unifies what is present.
    fn expect_named_arg(&mut self, args: &[Type], i: usize, expected: &Type, span: Span, what: &str) {
        if let Some(t) = args.get(i) {
            self.expect_type(expected, t, span, &format!("`{what}` argument {} type mismatch", i + 1));
        }
    }

    /// R-4's other half: a higher-order builtin must agree with its callback's PARAMETERS, not only
    /// with its row and its result. Finding **MAP-PARAM-1** — see `List.map` in `method_sig`.
    fn expect_callback_params(&mut self, what: &str, expected: &[Type], params: &[Type], aspan: Span) {
        if params.len() != expected.len() {
            self.diags.push(
                Diagnostic::error(
                    "DL0403",
                    format!(
                        "`{what}` calls its function argument with {} argument(s); this function takes {}",
                        expected.len(),
                        params.len()
                    ),
                )
                .with_span(aspan, "wrong number of parameters for this callback"),
            );
            return;
        }
        for (i, (e, a)) in expected.iter().zip(params).enumerate() {
            let msg = format!("`{what}` calls this function with argument {} of type", i + 1);
            self.expect_type(e, a, aspan, &msg);
        }
    }

    /// Check a higher-order builtin's callback in ONE place: it must BE a function, its parameters
    /// must be what the builtin will pass it, and its result must be what the builtin will do with
    /// the answer. Every disagreement is a diagnostic and the caller still yields a type, so one
    /// mistake does not cascade.
    fn check_callback(
        &mut self,
        what: &str,
        at: usize,
        params: &[Type],
        ret: Option<Type>,
        args: &[(Type, Span)],
        call_span: Span,
    ) {
        match args.get(at).map(|(t, s)| (self.cx.apply_type(t), *s)) {
            Some((Type::Fn { params: got, ret: got_ret, .. }, aspan)) => {
                self.expect_callback_params(what, params, &got, aspan);
                if let Some(want) = ret {
                    self.expect_type(&want, &got_ret, aspan, &format!("`{what}` requires its function to return"));
                }
            }
            // NOT reported here — by either branch. The R-4 gate in `check_method` has already
            // refused a non-function argument, whether it was an inference variable (campaign
            // finding C88) or a concrete `Int`, and its message is the better one because it says
            // WHY the row must be known. Reporting again would give two diagnostics for one mistake,
            // which `exactly_one_diagnostic_for_a_non_function_callback` now pins for all four
            // higher-order List methods — generalizing the Secret.map case that was pinned alone.
            Some(_) => {}
            None => self.diags.push(
                Diagnostic::error("DL0403", format!("missing argument {} (expected a function)", at + 1))
                    .with_span(call_span, "too few arguments"),
            ),
        }
    }

    /// The result type of the function a higher-order builtin is handed as its FIRST argument, its parameters checked
    /// against what the builtin will pass it (R-4's argument half, MAP-PARAM-1). An argument that is no function was
    /// refused by the R-4 gate in `check_method` already, and a missing one is refused here; either way the caller
    /// gets a fresh type, so one mistake is one diagnostic (RW 2.50).
    fn callback_result(&mut self, what: &str, params: &[Type], args: &[(Type, Span)], call_span: Span) -> Type {
        match args.first().map(|(t, s)| (self.cx.apply_type(t), *s)) {
            Some((Type::Fn { params: got, ret, .. }, aspan)) => {
                self.expect_callback_params(what, params, &got, aspan);
                *ret
            }
            Some(_) => self.cx.fresh_type(),
            None => {
                self.diags.push(
                    Diagnostic::error("DL0403", "missing argument 1 (expected a function)")
                        .with_span(call_span, "too few arguments"),
                );
                self.cx.fresh_type()
            }
        }
    }

    /// Hold the result of a higher-order builtin's function to the shape the builtin needs (`and_then`'s function
    /// answers an `Option`, or a `Result` with this one's error), placed at the function argument.
    fn expect_callback_shape(&mut self, what: &str, want: &Type, got: &Type, args: &[(Type, Span)]) {
        let Some((Type::Fn { .. }, aspan)) = args.first().map(|(t, s)| (self.cx.apply_type(t), *s)) else { return };
        // An answer of another kind altogether is refused by the kind's name: unifying it would print the
        // payload this call has not settled as an inference variable (`Option['t2]`).
        let got = self.cx.apply_type(got);
        let kind = match (want, &got) {
            (Type::Option(_), Type::Option(_) | Type::Var(_)) | (Type::Result(..), Type::Result(..) | Type::Var(_)) => None,
            (Type::Option(_), _) => Some("an `Option`"),
            _ => Some("a `Result`"),
        };
        match kind {
            Some(kind) => self.diags.push(
                Diagnostic::error(
                    "DL0401",
                    format!("`{what}` requires its function to return {kind}, found `{}`", self.ty(&got)),
                )
                .with_span(
                    aspan,
                    format!("`{what}` chains a step that may itself be absent or fail; for a plain value use `map`"),
                ),
            ),
            None => self.expect_type(want, &got, aspan, &format!("`{what}` requires its function to return")),
        }
    }

    fn expect_arg(&mut self, args: &[(Type, Span)], i: usize, expected: &Type, call_span: Span) {
        match args.get(i) {
            Some((t, s)) => self.expect_type(expected, t, *s, "argument type mismatch"),
            None => self.diags.push(
                Diagnostic::error("DL0403", format!("missing argument {} (expected `{}`)", i + 1, self.ty(expected)))
                    .with_span(call_span, "too few arguments"),
            ),
        }
    }

    /// Reject a function-typed argument crossing into `PyObj`-land (spec §4.4 / R-6a): a DeluluLang
    /// closure can never become a Python callable, and no `fn → PyObj` conversion exists anywhere in
    /// the `std.py` surface. The natural failure of `py.list([closure])` / `obj.call([closure])`
    /// would be a plain type mismatch (DL0401); the spec wants the R-6a diagnostic (DL1302). Returns
    /// `true` (and emits DL1302, suppressing the follow-on DL0401) when argument `i` contains a
    /// function type at any depth.
    fn reject_py_callback(&mut self, args: &[(Type, Span)], i: usize, span: Span) -> bool {
        let Some((t, aspan)) = args.get(i) else { return false };
        let (resolved, aspan) = (self.cx.apply_type(t), *aspan);
        if type_contains_fn(&resolved) {
            self.diags.push(
                Diagnostic::error(
                    "DL1302",
                    "a function-typed value cannot cross the foreign boundary — no callbacks, by rule R-6a",
                )
                .with_span(aspan, "unverifiable code must never hold a re-entry point into verified code")
                .with_secondary_span(span, "in this Python call"),
            );
            return true;
        }
        false
    }

    /// DUP-NAME-1 (D-V2-254): one name is one thing, wherever a declaration lists names. Two behaviours `go` both checked: a send
    /// ran the first, and what `delulu authority` says of the actor was read from the second, so a secret and a capability were
    /// in no report. Which of two is meant was never the reader's to guess, nor three parts of the toolchain's.
    fn names_once(&mut self, item: &Item) {
        let params = |ps: &'_ [Param]| ps.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        match item {
            Item::Fn(f) => {
                self.once(&format!("the parameters of `{}`", f.name.name), &params(&f.params));
                self.once(&format!("the type and row variables of `{}`", f.name.name), &f.generics);
            }
            Item::Type(d) => {
                self.once(&format!("the parameters of type `{}`", d.name.name), &d.generics);
                match &d.kind {
                    TypeDeclKind::Record(fields) => {
                        self.once(&format!("the fields of `{}`", d.name.name), fields.iter().map(|f| &f.name))
                    }
                    TypeDeclKind::Sum(vs) => self.once(&format!("the variants of `{}`", d.name.name), vs.iter().map(|v| &v.name)),
                    TypeDeclKind::Alias(_) => {}
                }
            }
            Item::Foreign(l) => {
                self.once(&format!("the functions of library `{}`", l.name.name), l.fns.iter().map(|f| &f.name));
                for f in &l.fns {
                    self.once(&format!("the parameters of `{}`", f.name.name), &params(&f.params));
                }
            }
            Item::Actor(a) => {
                let name = &a.name.name;
                self.once(&format!("the type and row variables of `{name}`"), &a.generics);
                // Fields, behaviours and functions are all `self.name`.
                let members = a.fields.iter().map(|f| &f.name);
                let members = members.chain(a.behaviors.iter().map(|b| &b.name)).chain(a.fns.iter().map(|f| &f.name));
                self.once(&format!("the members of actor `{name}`"), members);
                let of = a
                    .behaviors
                    .iter()
                    .map(|b| (&b.name.name[..], &b.params))
                    .chain(a.fns.iter().map(|f| (&f.name.name[..], &f.params)));
                for (member, ps) in of.chain([("new", &a.ctor.params)]) {
                    self.once(&format!("the parameters of `{name}.{member}`"), &params(ps));
                    if let Some(p) = ps.iter().find(|p| p.name.name == "self") {
                        let d = Diagnostic::error(
                            "DL0302",
                            format!("a parameter of `{name}.{member}` is named `self`, which is the actor"),
                        );
                        self.diags.push(d.with_span(p.name.span, "give it another name"));
                    }
                }
                for f in &a.fns {
                    self.once(&format!("the type and row variables of `{name}.{}`", f.name.name), &f.generics);
                }
            }
            Item::Effect(_) | Item::Const(_) | Item::Test(_) => {}
        }
    }

    /// Refuse the second of two equal names in `names`, which are what `of` says. `_` names nothing.
    fn once<'n>(&mut self, of: &str, names: impl IntoIterator<Item = &'n Ident>) {
        let mut met = HashSet::new();
        for n in names {
            if n.name != "_" && !met.insert(n.name.as_str()) {
                self.diags.push(
                    Diagnostic::error("DL0302", format!("`{}` is there twice among {of}", n.name))
                        .with_span(n.span, "the second: which one a use means could not be told"),
                );
            }
        }
    }

    fn field_type(&mut self, recv: &Type, field: &Ident, _ctx: &mut FnCtx) -> Type {
        match self.cx.apply_type(recv) {
            // Actor fields type here; WHO may reach them is the rcap pass's rule (only
            // `self` is `ref`; a `tag` receiver's field access is DL1604 there).
            Type::Actor(aname, atargs) => {
                if let Some(adef) = self.table.actors.get(&aname).cloned() {
                    if let Some((_, te, _)) = adef.fields.iter().find(|(n, _, _)| *n == field.name) {
                        let mut genv = Genv::default();
                        for (g, t) in adef.generics.iter().zip(&atargs) {
                            genv.types.insert(g.clone(), t.clone());
                        }
                        return self.lower_type(&te.clone(), &genv, &mut FnFacts::default());
                    }
                }
                self.diags.push(
                    Diagnostic::error("DL0405", format!("no field `{}` on actor `{aname}`", field.name))
                        .with_span(field.span, "unknown field"),
                );
                self.cx.fresh_type()
            }
            Type::Record(id, args) => {
                // Clone ONLY the one field's type expression and the generics, never the whole
                // definition. This is on the per-field-access path, so cloning the definition cost
                // one deep copy of every field per access: a function reading N fields of an
                // N-field record did N² field-entry clones, which at N=2000 was 632 ms of a 632 ms
                // check (`HARDENING_CAMPAIGN.md` C48). The clone was here to release the borrow on
                // `self.table` before `lower_type` takes `&mut self`; a scoped block does that
                // without copying anything the caller does not need.
                let found = {
                    let def = self.table.type_def(id);
                    match &def.kind {
                        TypeDefKind::Record(fields) => {
                            fields.iter().find(|(n, _)| *n == field.name).map(|(_, ty)| (ty.clone(), def.generics.clone()))
                        }
                        _ => None,
                    }
                };
                if let Some((ty, generics)) = found {
                    let mut genv = Genv::default();
                    for (g, a) in generics.iter().zip(&args) {
                        genv.types.insert(g.clone(), a.clone());
                    }
                    return self.lower_type(&ty, &genv, &mut FnFacts::default());
                }
                // Only the failing path pays for the name, and only once.
                let name = self.table.type_def(id).name.clone();
                self.diags.push(
                    Diagnostic::error("DL0405", format!("no field `{}` on `{name}`", field.name))
                        .with_span(field.span, "unknown field"),
                );
                self.cx.fresh_type()
            }
            other => {
                self.diags.push(
                    Diagnostic::error("DL0405", format!("type `{}` has no field `{}`", self.ty(&other), field.name))
                        .with_span(field.span, "not a record"),
                );
                self.cx.fresh_type()
            }
        }
    }

    fn check_unary(&mut self, op: UnOp, operand: &Expr, _span: Span, ctx: &mut FnCtx) -> (Type, RowAcc) {
        let (t, r) = self.check_expr(operand, ctx);
        let t = self.cx.apply_type(&t);
        match op {
            UnOp::Neg => {
                // A generic's own parameter is no number (GENERIC-ARITH-1); a type not settled yet may turn out to be one.
                let open = self.is_open(&t);
                self.needs(Need::Negate, &t, operand.span());
                if !t.is_numeric() && !open {
                    self.diags.push(
                        Diagnostic::error("DL0401", format!("cannot negate `{}`", self.ty(&t)))
                            .with_span(operand.span(), "expected Int or Float"),
                    );
                }
                (t, r)
            }
            UnOp::Not => {
                // RW 2.35: `!n` on an `Int` is another language's bit flip; say which operator this one has.
                if t == Type::Int {
                    self.diags.push(
                        Diagnostic::error(
                            "DL0401",
                            "`!` negates a `Bool`, and this is an `Int`: to flip an `Int`'s bits write `~`",
                        )
                        .with_span(operand.span(), "an `Int`: `~n` is its bits flipped, `n == 0` is whether it is zero"),
                    );
                    // Which the writer meant is not known (C's `!n` is `n == 0`, Rust's flips the bits), so the value
                    // is poisoned (D-V2-19): one refusal, and none after it whichever type its place wants.
                    return (self.fresh_poisoned(), r);
                } else {
                    self.expect_type(&Type::Bool, &t, operand.span(), "`!` expects Bool");
                }
                (Type::Bool, r)
            }
            // RW 2.35: `~n`, an `Int`'s bits flipped.
            UnOp::BitNot => {
                if t == Type::Bool {
                    self.diags.push(
                        Diagnostic::error(
                            "DL0401",
                            "`~` flips the bits of an `Int`, and this is a `Bool`: to negate a `Bool` write `!`",
                        )
                        .with_span(operand.span(), "a `Bool`"),
                    );
                    // Poisoned (D-V2-19), so `if ~b` is one refusal, not a second for its condition.
                    return (self.fresh_poisoned(), r);
                }
                self.bitwise_operand(&t, operand.span(), "~");
                (Type::Int, r)
            }
        }
    }

    /// RW 2.35: one operand of a bitwise operator is an `Int`. A `Float` is the likely mistake, and its refusal says
    /// that a `Float` has no bits to work on and how one becomes an `Int`.
    fn bitwise_operand(&mut self, t: &Type, span: Span, op: &str) {
        if self.cx.apply_type(t) == Type::Float {
            self.diags.push(
                Diagnostic::error("DL0401", format!("`{op}` works on the bits of an `Int`, and this operand is a `Float`"))
                    .with_span(span, "a `Float`: convert it first, `int(x)` (or `x.to_int()` to ask whether it fits)"),
            );
        } else {
            self.expect_type(&Type::Int, t, span, &format!("`{op}` works on the bits of an `Int`"));
        }
    }

    fn check_binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, span: Span, ctx: &mut FnCtx) -> (Type, RowAcc) {
        let (lt, mut acc) = self.check_expr(lhs, ctx);
        let (rt, rr) = self.check_expr(rhs, ctx);
        acc.add_row_acc(&rr);
        let lt = self.cx.apply_type(&lt);
        let rt = self.cx.apply_type(&rt);
        use BinOp::*;
        let out = match op {
            Add => {
                // Int+Int, Float+Float, or Str+Str (concatenation).
                if matches!(lt, Type::Str) || matches!(rt, Type::Str) {
                    self.expect_type(&Type::Str, &lt, lhs.span(), "`+` on strings requires both sides Str");
                    self.expect_type(&Type::Str, &rt, rhs.span(), "`+` on strings requires both sides Str");
                    Type::Str
                } else {
                    self.numeric_binop(&lt, &rt, lhs.span(), rhs.span(), span)
                }
            }
            Sub | Mul | Div | Rem => self.numeric_binop(&lt, &rt, lhs.span(), rhs.span(), span),
            Lt | Le | Gt | Ge => {
                // A6 (the agent test campaign): a comparison was refused as "arithmetic", and `"a" < "b"` once per
                // side. Two `Str`s are one mistake, said once.
                if self.cx.apply_type(&lt) == Type::Str && self.cx.apply_type(&rt) == Type::Str {
                    self.diags.push(
                        Diagnostic::error("DL0401", "a `Str` has no order: `<`, `<=`, `>` and `>=` compare `Int` or `Float`")
                            .with_span(span, "both sides are `Str` (`List[Str].sort()` orders strings by code point)"),
                    );
                } else {
                    self.numeric_operands(&lt, &rt, lhs.span(), rhs.span(), span, "comparison expects Int or Float");
                }
                Type::Bool
            }
            Eq | Ne => {
                self.needs(Need::Equal, &lt, span);
                if self.lacks_equality(&lt) || self.lacks_equality(&rt) {
                    let d = self.no_equality(&lt, &rt, span);
                    self.diags.push(d);
                } else {
                    self.expect_type(&lt, &rt, span, "equality requires matching types");
                }
                Type::Bool
            }
            And | Or => {
                self.expect_type(&Type::Bool, &lt, lhs.span(), "logical operator expects Bool");
                self.expect_type(&Type::Bool, &rt, rhs.span(), "logical operator expects Bool");
                Type::Bool
            }
            // RW 2.36: `lo..hi` and `lo..=hi` are the prelude's `range` written as operators — the `Int`s between two
            // `Int` bounds, as a `List[Int]`.
            Range | RangeInclusive => {
                let form = if op == Range { "lo..hi" } else { "lo..=hi" };
                self.range_bound(&lt, lhs.span(), form);
                self.range_bound(&rt, rhs.span(), form);
                Type::List(Box::new(Type::Int))
            }
            // RW 2.37: one step of an f-string. Its left side is the text so far; its hole is checked as `str(hole)` is —
            // a value holding a secret, a capability or `Root` has no text (DL0604, R-5), whatever spells the conversion.
            Interp => {
                self.expect_type(&Type::Str, &lt, lhs.span(), "an f-string's text is a `Str`");
                self.needs(Need::Text, &rt, rhs.span());
                if self.is_opaque(&rt, &mut HashSet::new()) {
                    self.diags.push(
                        Diagnostic::error("DL0604", format!("value of type `{}` cannot be stringified", self.ty(&rt)))
                            .with_span(rhs.span(), "an f-string hole: opaque type (Secret/Cap/Root or a value containing one)"),
                    );
                }
                Type::Str
            }
            // RW 2.35: the five bitwise operators, each of two `Int`s and an `Int`. Two `Bool`s are the likely mistake
            // for `&`, `|` and `^` (other languages allow them there), said once with the operator a `Bool` takes.
            BitAnd | BitOr | BitXor | Shl | Shr => {
                let sym = match op {
                    BitAnd => "&",
                    BitOr => "|",
                    BitXor => "^",
                    Shl => "<<",
                    _ => ">>",
                };
                let logical = match op {
                    BitAnd => Some("`&&`"),
                    BitOr => Some("`||`"),
                    BitXor => Some("`!=`"),
                    _ => None,
                };
                match logical {
                    Some(logical) if lt == Type::Bool && rt == Type::Bool => {
                        self.diags.push(
                            Diagnostic::error(
                                "DL0401",
                                format!("`{sym}` works on the bits of two `Int`s, and both sides are `Bool`: for `Bool`s write {logical}"),
                            )
                            .with_span(span, format!("two `Bool`s: write {logical}")),
                        );
                        // Poisoned (D-V2-19), so `if a & b` is one refusal, not a second DL0408 for a condition that
                        // is an `Int`.
                        self.fresh_poisoned()
                    }
                    _ => {
                        self.bitwise_operand(&lt, lhs.span(), sym);
                        self.bitwise_operand(&rt, rhs.span(), sym);
                        Type::Int
                    }
                }
            }
        };
        (out, acc)
    }

    /// RW 2.36: a bound of `lo..hi`, `lo..=hi` or `range(lo, hi)` is an `Int`. A `Float` is the likely mistake (a range
    /// in steps of a fraction), and its refusal says how that is written.
    fn range_bound(&mut self, t: &Type, span: Span, form: &str) {
        if self.cx.apply_type(t) == Type::Float {
            self.diags.push(
                Diagnostic::error("DL0401", format!("a range counts in `Int`s, and this bound of `{form}` is a `Float`"))
                    .with_span(
                        span,
                        "a `Float` bound: for fractional steps count in `Int`s and scale, \
                         `(0..n).map(fn(i: Int) -> Float { float(i) * 0.5 })`",
                    ),
            );
        } else {
            self.expect_type(&Type::Int, t, span, &format!("a bound of `{form}` is an `Int`"));
        }
    }

    fn numeric_binop(&mut self, lt: &Type, rt: &Type, ls: Span, rs: Span, span: Span) -> Type {
        self.numeric_operands(lt, rt, ls, rs, span, "arithmetic expects Int or Float")
    }

    /// Two operands that must be one numeric type; `what` names the operator's kind in a refusal.
    fn numeric_operands(&mut self, lt: &Type, rt: &Type, ls: Span, rs: Span, span: Span, what: &str) -> Type {
        let lt = self.cx.apply_type(lt);
        let rt = self.cx.apply_type(rt);
        match (&lt, &rt) {
            (Type::Int, Type::Int) => Type::Int,
            (Type::Float, Type::Float) => Type::Float,
            (Type::Int, Type::Float) | (Type::Float, Type::Int) => {
                self.diags.push(
                    Diagnostic::error("DL0402", "mixed Int and Float (no implicit coercion — use `int()`/`float()`)")
                        .with_span(span, "operands have different numeric types"),
                );
                Type::Int
            }
            // GENERIC-ARITH-1 (D-V2-246): a type not settled yet is settled by the other side, and a generic's own
            // parameter is refused, because it is whatever a caller makes it. Both were waved through, so `fn add[T](a: T,
            // b: T) -> Int { a + b }` checked, and `add("a", "b")` was a `Str` in an `Int`'s place.
            (Type::Var(_), other) if other.is_numeric() => {
                self.expect_type(other, &lt, ls, what);
                other.clone()
            }
            (other, Type::Var(_)) if other.is_numeric() => {
                self.expect_type(other, &rt, rs, what);
                other.clone()
            }
            _ => {
                self.expect_type(&Type::Int, &lt, ls, what);
                self.expect_type(&Type::Int, &rt, rs, what);
                Type::Int
            }
        }
    }

    fn check_if(&mut self, cond: &Expr, then_: &Block, else_: Option<&Expr>, _span: Span, ctx: &mut FnCtx) -> (Type, RowAcc) {
        let (ct, mut acc) = self.check_expr(cond, ctx);
        self.expect_type_coded(&Type::Bool, &ct, cond.span(), "`if` condition must be Bool", Some("DL0408"));
        let (tt, tr) = self.check_block(then_, ctx);
        acc.add_row_acc(&tr);
        match else_ {
            Some(e) => {
                let (et, er) = self.check_expr(e, ctx);
                acc.add_row_acc(&er);
                self.expect_type(&tt, &et, e.span(), "`if` branches must have the same type");
                (tt, acc)
            }
            None => {
                // No else: the `if` is a statement, value Unit.
                (Type::Unit, acc)
            }
        }
    }

    fn check_match(&mut self, scrutinee: &Expr, arms: &[Arm], span: Span, ctx: &mut FnCtx) -> (Type, RowAcc) {
        let (st, mut acc) = self.check_expr(scrutinee, ctx);
        let st = self.cx.apply_type(&st);
        let result_ty = self.cx.fresh_type();
        let mut covered: HashSet<String> = HashSet::new();
        let mut has_wildcard = false;
        let mut pattern_errors = false;

        for arm in arms {
            ctx.push_scope();
            let at = self.diags.len();
            self.check_pattern(&arm.pattern, &st, ctx, &mut covered, &mut has_wildcard);
            let mut bound = Vec::new();
            names_bound(&arm.pattern, &mut bound);
            self.once("the names this pattern binds", bound);
            pattern_errors |= self.diags[at..].iter().any(Diagnostic::is_error);
            let (bt, br) = self.check_expr(&arm.body, ctx);
            acc.add_row_acc(&br);
            self.expect_type(&result_ty, &bt, arm.body.span(), "match arms must have the same type");
            ctx.pop_scope();
        }

        let at = self.diags.len();
        self.check_exhaustive(&st, &covered, has_wildcard, span);
        if !pattern_errors && self.diags.len() == at {
            self.check_nested_exhaustive(&st, arms, span);
        }
        if !pattern_errors {
            self.check_reachable_arms(&st, arms);
        }
        (result_ty, acc)
    }

    fn check_pattern(
        &mut self,
        pat: &Pattern,
        scrut: &Type,
        ctx: &mut FnCtx,
        covered: &mut HashSet<String>,
        has_wildcard: &mut bool,
    ) {
        match pat {
            Pattern::Wildcard(_) => *has_wildcard = true,
            Pattern::Bind(name) => {
                if let Some(arity) = self.own_constructor_arity(scrut, &name.name) {
                    self.binding_spelled_like_a_constructor(name, scrut, arity);
                }
                *has_wildcard = true;
                ctx.bind(&name.name, self.cx.apply_type(scrut), Binder::Pattern);
            }
            Pattern::Lit(kind, s) => {
                let lt = self.lit_type(kind);
                self.expect_type(scrut, &lt, *s, "pattern type mismatch");
            }
            Pattern::Variant { path, fields, span } => {
                let vname = path.segs.last().unwrap().name.clone();
                covered.insert(vname.clone());
                let field_tys = self.variant_field_types(scrut, &vname, *span);
                if field_tys.len() != fields.len() {
                    self.diags.push(
                        Diagnostic::error(
                            "DL0403",
                            format!("variant `{vname}` binds {} field(s), pattern has {}", field_tys.len(), fields.len()),
                        )
                        .with_span(*span, "wrong number of fields"),
                    );
                }
                for (fp, ft) in fields.iter().zip(field_tys) {
                    self.check_pattern(fp, &ft, ctx, &mut HashSet::new(), &mut false);
                }
            }
        }
    }

    /// RW 2.26 (D-V2-203): the number of fields of the matched type's own constructor spelled `name`, if it has one.
    /// Only a sum type declared in the program can have one: `Ok`, `Err`, `Some` and `None` are capitalized, and the
    /// parser reads a capitalized name as a constructor already.
    fn own_constructor_arity(&mut self, scrut: &Type, name: &str) -> Option<usize> {
        let Type::Sum(id, _) = self.cx.apply_type(scrut) else { return None };
        match &self.table.type_def(id).kind {
            TypeDefKind::Sum(variants) => variants.iter().find(|(n, _)| n == name).map(|(_, tys)| tys.len()),
            _ => None,
        }
    }

    /// RW 2.26 (D-V2-203). A lowercase name in a pattern is a new binding, by the parser's convention
    /// (`parse_pattern_inner`), so `match t { foo => 1, bar => 2 }` over `type T = foo | bar` matched every `T` with
    /// its first arm and answered 1 for `bar`, on both engines and with no word from the checker. A binding spelled
    /// like a constructor of the very type it matches is refused, DL0302: it would shadow that constructor, as a second
    /// definition of one name would. It is the other half of DL0405, which refuses a capitalized name that is no
    /// constructor of the type. `foo()` matches the constructor, and the repair writes it.
    fn binding_spelled_like_a_constructor(&mut self, name: &Ident, scrut: &Type, arity: usize) {
        let ty = self.ty(&self.cx.apply_type(scrut));
        let n = &name.name;
        let call = format!("({})", vec!["_"; arity].join(", "));
        self.diags.push(
            Diagnostic::error(
                "DL0302",
                format!(
                    "`{n}` is a constructor of `{ty}`, but a lowercase name in a pattern is a new binding: this pattern \
                     matches every `{ty}`, not `{n}` — write `{n}{call}` to match the constructor, or rename the binding"
                ),
            )
            .with_span(name.span, format!("binds any `{ty}`; it does not match the constructor `{n}`"))
            .with_repair(Repair {
                id: "match-the-constructor",
                confidence: Confidence::Suggest,
                authority_widening: false,
                requires_human: false,
                edits: vec![Edit {
                    file: name.span.file,
                    start_byte: name.span.end,
                    end_byte: name.span.end,
                    insert: call.clone(),
                }],
                reason: None,
            }),
        );
    }

    fn variant_field_types(&mut self, scrut: &Type, vname: &str, span: Span) -> Vec<Type> {
        match self.cx.apply_type(scrut) {
            Type::Result(ok, err) => match vname {
                "Ok" => vec![*ok],
                "Err" => vec![*err],
                _ => {
                    self.bad_variant(vname, "Result", span);
                    vec![]
                }
            },
            Type::Option(inner) => match vname {
                "Some" => vec![*inner],
                "None" => vec![],
                _ => {
                    self.bad_variant(vname, "Option", span);
                    vec![]
                }
            },
            Type::Sum(id, args) => {
                let def = self.table.type_def(id).clone();
                if let TypeDefKind::Sum(variants) = &def.kind {
                    if let Some((_, tys)) = variants.iter().find(|(n, _)| n == vname) {
                        let mut genv = Genv::default();
                        for (g, a) in def.generics.iter().zip(&args) {
                            genv.types.insert(g.clone(), a.clone());
                        }
                        return tys.iter().map(|t| self.lower_type(&t.clone(), &genv, &mut FnFacts::default())).collect();
                    }
                }
                self.bad_variant(vname, &def.name, span);
                vec![]
            }
            other => {
                self.diags.push(
                    Diagnostic::error("DL0401", format!("cannot match variant `{vname}` against `{}`", self.ty(&other)))
                        .with_span(span, "not a sum type"),
                );
                vec![]
            }
        }
    }

    fn bad_variant(&mut self, vname: &str, ty: &str, span: Span) {
        self.diags
            .push(Diagnostic::error("DL0405", format!("`{ty}` has no variant `{vname}`")).with_span(span, "unknown variant"));
    }

    fn check_exhaustive(&mut self, scrut: &Type, covered: &HashSet<String>, has_wildcard: bool, span: Span) {
        if has_wildcard {
            return;
        }
        let required: Vec<&str> = match self.cx.apply_type(scrut) {
            Type::Result(_, _) => vec!["Ok", "Err"],
            Type::Option(_) => vec!["Some", "None"],
            Type::Sum(id, _) => {
                let def = self.table.type_def(id).clone();
                if let TypeDefKind::Sum(variants) = &def.kind {
                    let missing: Vec<String> = variants.iter().map(|(n, _)| n.clone()).filter(|n| !covered.contains(n)).collect();
                    if !missing.is_empty() {
                        self.diags.push(
                            Diagnostic::error("DL0407", format!("non-exhaustive match: missing {}", missing.join(", ")))
                                .with_span(span, "add the missing arms or a `_` wildcard"),
                        );
                    }
                    return;
                }
                return;
            }
            _ => return,
        };
        let missing: Vec<&str> = required.into_iter().filter(|v| !covered.contains(*v)).collect();
        if !missing.is_empty() {
            self.diags.push(
                Diagnostic::error("DL0407", format!("non-exhaustive match: missing {}", missing.join(", ")))
                    .with_span(span, "add the missing arms or a `_` wildcard"),
            );
        }
    }

    /// MATCH-EXHAUST-1: the arms cover every value of the scrutinee's type, at every depth — `Some(Red)` and `None` leave
    /// `Some(Blue)`; `0 => …` on an `Int` leaves every other `Int`; `true => …` leaves `false`. `check_exhaustive` asks
    /// only which constructors the arms name at the top, so these checked and then faulted at run time with DL0907
    /// ("checker guarantees exhaustiveness"), or, on the WASM engine, took another arm. Asked when the top-level check and
    /// every pattern passed, so each match carries at most one DL0407. The search is Maranget's: a value no arm matches,
    /// built constructor by constructor, its first missing case named. A match whose search outruns its limit
    /// (`EXHAUSTIVE_BUDGET`) is refused too, in words, since the guarantee is what the engines rely on.
    fn check_nested_exhaustive(&mut self, scrut: &Type, arms: &[Arm], span: Span) {
        let rows: Vec<Vec<Option<&Pattern>>> = arms.iter().map(|a| vec![refutable(&a.pattern)]).collect();
        let mut search = Search { left: EXHAUSTIVE_BUDGET, spent: false };
        let missing = self.uncovered(&rows, std::slice::from_ref(scrut), &mut search);
        let message = match missing {
            Some(w) => format!("non-exhaustive match: missing {}", w.into_iter().next().unwrap_or_else(|| "_".into())),
            None if search.spent => {
                "non-exhaustive match: the checker's search could not prove it covers every case within its limit".to_string()
            }
            None => return,
        };
        self.diags.push(Diagnostic::error("DL0407", message).with_span(span, "add the missing arms or a `_` wildcard"));
    }

    /// A value of the types `tys` that no row of `rows` matches, as one pattern per column (`_` for any value of a type
    /// with no finite set of constructors), or `None` when the rows cover every value — or when the search has spent its
    /// limit, which it records (`Search::spent`).
    fn uncovered(&mut self, rows: &[Vec<Option<&Pattern>>], tys: &[Type], search: &mut Search) -> Option<Vec<String>> {
        // A row that holds any value in every column matches everything that is left.
        if rows.iter().any(|r| r.iter().all(Option::is_none)) {
            return None;
        }
        let Some((t0, rest)) = tys.split_first() else {
            return Some(Vec::new());
        };
        // A step costs the cells it reads, so a wide match spends its steps as fast as a deep search does.
        let cost = u32::try_from(rows.len().saturating_mul(tys.len())).unwrap_or(u32::MAX).max(1);
        if search.left < cost {
            search.spent = true;
            return None;
        }
        search.left -= cost;
        let t0 = self.cx.apply_type(t0);
        let heads: BTreeSet<String> = rows.iter().filter_map(|r| head_name(r[0])).collect();
        let sig = self.ctor_sig(&t0).filter(|s| !s.is_empty());
        if let Some(sig) = &sig {
            if sig.iter().all(|(n, _)| heads.contains(n)) {
                for (name, fts) in sig {
                    let k = fts.len();
                    let spec = specialize(rows, name, k);
                    let tys2: Vec<Type> = fts.iter().cloned().chain(rest.iter().cloned()).collect();
                    if let Some(mut w) = self.uncovered(&spec, &tys2, search) {
                        let tail = w.split_off(k);
                        let c = if k == 0 { name.clone() } else { format!("{name}({})", w.join(", ")) };
                        return Some(std::iter::once(c).chain(tail).collect());
                    }
                }
                return None;
            }
        }
        // The arms name only some constructors, or the type has none to name (an `Int`, a `Str`, a record): the values no
        // arm names are matched only by the rows that hold any value here.
        let default: Vec<Vec<Option<&Pattern>>> = rows.iter().filter(|r| r[0].is_none()).map(|r| r[1..].to_vec()).collect();
        let w = self.uncovered(&default, rest, search)?;
        let c = match sig.as_ref().and_then(|s| s.iter().find(|(n, _)| !heads.contains(n))) {
            Some((n, fts)) if !heads.is_empty() => {
                if fts.is_empty() {
                    n.clone()
                } else {
                    format!("{n}({})", vec!["_"; fts.len()].join(", "))
                }
            }
            _ => "_".into(),
        };
        Some(std::iter::once(c).chain(w).collect())
    }

    /// DL0413 (D-V2-204): an arm no value reaches, because the arms above it match every value its pattern matches —
    /// `x => …` above `Red => …`, `Red` twice, `Some(_)` above `Some(Red)`, `0` twice, a `_` after `true` and `false`.
    /// The first arm that matches wins, on both engines, so such an arm never runs; it checked clean and said nothing.
    /// A warning, since what the program does is what its arms say. Asked when every pattern passed, with its own search
    /// limit: an arm is reported only when it is proved unreachable, and a search that spends its limit stops asking.
    fn check_reachable_arms(&mut self, scrut: &Type, arms: &[Arm]) {
        let mut search = Search { left: EXHAUSTIVE_BUDGET, spent: false };
        let mut rows: Vec<Vec<Option<&Pattern>>> = Vec::with_capacity(arms.len());
        for arm in arms {
            let row = vec![refutable(&arm.pattern)];
            if !rows.is_empty() && !self.useful(&rows, &row, std::slice::from_ref(scrut), &mut search) {
                let mut diag = Diagnostic::warning(
                    "DL0413",
                    "this arm is never reached: the arms above it match every value its pattern matches",
                )
                .with_span(arm.pattern.span(), "no value reaches this pattern");
                // The arm that completes the cover — the first `k` for which arms `0..=k` take every value this one
                // matches — so a reader knows which arm to move, not only that one is dead. Not asked again once the
                // search has spent its limit: the warning stands, proved, and only this pointer is left out.
                let mut cover = None;
                for k in 1..=rows.len() {
                    let reached = self.useful(&rows[..k], &row, std::slice::from_ref(scrut), &mut search);
                    if search.spent {
                        break;
                    }
                    if !reached {
                        cover = Some(k);
                        break;
                    }
                }
                if let Some(k) = cover {
                    let label = if k == 1 {
                        "the first arm already matches every value it does"
                    } else {
                        "with the arms above it, this arm already matches every value it does"
                    };
                    diag = diag.with_secondary_span(arms[k - 1].pattern.span(), label);
                }
                self.diags.push(diag);
            }
            if search.spent {
                return;
            }
            rows.push(row);
        }
    }

    /// Whether the row `q` matches a value of the types `tys` that no row of `rows` matches: Maranget's usefulness,
    /// the question `uncovered` asks of a row that holds any value. A search that spends its limit answers `true`, and
    /// records it (`Search::spent`), so nothing is called unreachable unproved.
    fn useful(&mut self, rows: &[Vec<Option<&Pattern>>], q: &[Option<&Pattern>], tys: &[Type], search: &mut Search) -> bool {
        // A row that holds any value in every column matches everything `q` could.
        if rows.iter().any(|r| r.iter().all(Option::is_none)) {
            return false;
        }
        let Some((t0, rest)) = tys.split_first() else {
            return true;
        };
        let cost = u32::try_from(rows.len().saturating_add(1).saturating_mul(tys.len())).unwrap_or(u32::MAX).max(1);
        if search.left < cost {
            search.spent = true;
            return true;
        }
        search.left -= cost;
        let t0 = self.cx.apply_type(t0);
        let sig = self.ctor_sig(&t0).filter(|s| !s.is_empty());
        match q[0] {
            // A constructor (or `true`, `false`): the rows that can match a value it builds, field by field.
            Some(p @ (Pattern::Variant { .. } | Pattern::Lit(LitKind::Bool(_), _))) => {
                let name = head_name(Some(p)).unwrap_or_default();
                let Some((_, fts)) = sig.as_ref().and_then(|s| s.iter().find(|(n, _)| *n == name)) else {
                    return true;
                };
                let k = fts.len();
                let q2: Vec<Option<&Pattern>> = specialize(std::slice::from_ref(&q.to_vec()), &name, k).pop().unwrap_or_default();
                if q2.len() != k + rest.len() {
                    return true;
                }
                let tys2: Vec<Type> = fts.iter().cloned().chain(rest.iter().cloned()).collect();
                self.useful(&specialize(rows, &name, k), &q2, &tys2, search)
            }
            // Another literal, of a type no finite set of constructors names: the rows with the same literal or any value.
            Some(Pattern::Lit(lit, _)) => {
                let same: Vec<Vec<Option<&Pattern>>> = rows
                    .iter()
                    .filter(|r| match r[0] {
                        None => true,
                        Some(Pattern::Lit(l, _)) => l == lit,
                        Some(_) => false,
                    })
                    .map(|r| r[1..].to_vec())
                    .collect();
                self.useful(&same, &q[1..], rest, search)
            }
            Some(_) => true,
            // Any value: useful if some constructor the rows leave, or every constructor in turn, leaves a value.
            None => {
                let heads: BTreeSet<String> = rows.iter().filter_map(|r| head_name(r[0])).collect();
                if let Some(sig) = sig.filter(|s| s.iter().all(|(n, _)| heads.contains(n))) {
                    for (name, fts) in &sig {
                        let k = fts.len();
                        let q2: Vec<Option<&Pattern>> = std::iter::repeat_n(None, k).chain(q[1..].iter().copied()).collect();
                        let tys2: Vec<Type> = fts.iter().cloned().chain(rest.iter().cloned()).collect();
                        if self.useful(&specialize(rows, name, k), &q2, &tys2, search) {
                            return true;
                        }
                    }
                    return false;
                }
                let default: Vec<Vec<Option<&Pattern>>> =
                    rows.iter().filter(|r| r[0].is_none()).map(|r| r[1..].to_vec()).collect();
                self.useful(&default, &q[1..], rest, search)
            }
        }
    }

    /// The constructors of `t` and each one's field types — `true` and `false` for a `Bool` — or `None` for a type whose
    /// values no finite set of patterns names.
    fn ctor_sig(&mut self, t: &Type) -> Option<Vec<(String, Vec<Type>)>> {
        Some(match t {
            Type::Bool => vec![("true".into(), vec![]), ("false".into(), vec![])],
            Type::Option(inner) => vec![("Some".into(), vec![(**inner).clone()]), ("None".into(), vec![])],
            Type::Result(ok, err) => vec![("Ok".into(), vec![(**ok).clone()]), ("Err".into(), vec![(**err).clone()])],
            Type::Sum(id, args) => {
                let def = self.table.type_def(*id).clone();
                let TypeDefKind::Sum(variants) = &def.kind else { return None };
                let mut genv = Genv::default();
                for (g, a) in def.generics.iter().zip(args) {
                    genv.types.insert(g.clone(), a.clone());
                }
                // Lowered as `variant_field_types` lowers them; anything wrong in them was reported where it is written.
                let at = self.diags.len();
                let sig = variants
                    .iter()
                    .map(|(n, tys)| (n.clone(), tys.iter().map(|t| self.lower_type(t, &genv, &mut FnFacts::default())).collect()))
                    .collect();
                self.diags.truncate(at);
                sig
            }
            _ => return None,
        })
    }

    fn check_lambda(
        &mut self,
        params: &[Param],
        ret: Option<&TypeExpr>,
        row: Option<&RowExpr>,
        body: &Block,
        ctx: &mut FnCtx,
    ) -> (Type, RowAcc) {
        self.once("this function's parameters", params.iter().map(|p| &p.name));
        let param_types: Vec<Type> = params.iter().map(|p| self.lower_type(&p.ty, &ctx.genv, &mut ctx.facts)).collect();
        // A capability its parameter holds in a field is one it uses, as one written `Cap[…]` is (AUTH-FIELD-1).
        param_types.iter().for_each(|t| self.note_caps_in(t, &mut ctx.facts));
        // A lambda body is checked in the enclosing function's local scope plus its params.
        ctx.push_scope();
        for (p, ty) in params.iter().zip(&param_types) {
            ctx.bind(&p.name.name, ty.clone(), Binder::Param);
        }
        // LAMBDA-RET-1 (D-V2-244): the body's `return` and `?` leave the lambda, and its `break` and `continue` reach no
        // loop around it, so all of them are judged by the lambda's own result type and its own loops.
        let ret_ty = match ret {
            Some(t) => self.lower_type(t, &ctx.genv, &mut ctx.facts),
            None => self.cx.fresh_type(),
        };
        let outer = (
            std::mem::replace(&mut ctx.ret, ret_ty.clone()),
            std::mem::replace(&mut ctx.ret_open, ret.is_none()),
            std::mem::replace(&mut ctx.loop_depth, 0),
            std::mem::replace(&mut ctx.returns, true),
        );
        let (body_ty, body_row) = self.check_block(body, ctx);
        (ctx.ret, ctx.ret_open, ctx.loop_depth, ctx.returns) = outer;
        ctx.pop_scope();

        // T-Lambda: the row is inferred as exactly the body's row, unless annotated (then checked).
        let inferred = self.acc_to_row(&body_row, body.span);
        let final_row = match row {
            Some(r) => {
                let declared = self.lower_row(r, &ctx.genv);
                // Annotated lambda: body ⊆ declared (a subsumption site, like T-Fn).
                if !self.row_covered(&inferred, &declared) {
                    self.diags.push(
                        Diagnostic::error("DL0501", "lambda performs an effect not in its declared row")
                            .with_span(r.span, "declared here"),
                    );
                }
                declared
            }
            None => inferred,
        };
        self.expect_type(&ret_ty, &body_ty, body.span, "lambda body type must match its return type");
        let ret_ty = self.cx.apply_type(&ret_ty);
        let mut acc = RowAcc::default();
        // The lambda VALUE is pure to construct; its row lives in its type, surfacing when called.
        let _ = &mut acc;
        (Type::Fn { params: param_types, ret: Box::new(ret_ty), row: final_row }, acc)
    }

    fn check_try(&mut self, inner: &Expr, span: Span, ctx: &mut FnCtx) -> (Type, RowAcc) {
        let (it, acc) = self.check_expr(inner, ctx);
        let it = self.cx.apply_type(&it);
        match it {
            Type::Result(ok, err) => {
                match self.cx.apply_type(&ctx.ret) {
                    Type::Result(_, re) => {
                        self.expect_type(&re, &err, span, "`?` error type must match the function's Result error type");
                    }
                    // A lambda that writes no result type: this `?` says it is a `Result` with this error.
                    open @ Type::Var(_) if ctx.ret_open => {
                        let result = Type::result(self.cx.fresh_type(), (*err).clone());
                        self.expect_type(&open, &result, span, "`?` makes this function return Result");
                    }
                    _ => {
                        self.diags.push(
                            Diagnostic::error("DL0409", "`?` is only allowed in a function that returns Result")
                                .with_span(span, "this function does not return Result"),
                        );
                    }
                }
                (*ok, acc) // pure control flow — no effect
            }
            other => {
                self.diags.push(
                    Diagnostic::error("DL0409", format!("`?` requires a Result value, found `{}`", self.ty(&other)))
                        .with_span(inner.span(), "not a Result"),
                );
                (self.cx.fresh_type(), acc)
            }
        }
    }

    // ===== instantiation, lowering, helpers ===============================

    /// Instantiate a function signature at a use site with fresh inference variables per generic.
    fn instantiate_fn(&mut self, sig: &FnSig) -> Type {
        let genv = self.make_genv(sig);
        let params = sig.params.iter().map(|p| self.lower_type(&p.ty, &genv, &mut FnFacts::default())).collect();
        let ret = match &sig.ret {
            Some(t) => self.lower_type(t, &genv, &mut FnFacts::default()),
            None => Type::Unit,
        };
        let row = match &sig.row {
            Some(r) => self.lower_row(r, &genv),
            None => Row::pure(),
        };
        Type::Fn { params, ret: Box::new(ret), row }
    }

    fn lower_type(&mut self, t: &TypeExpr, genv: &Genv, facts: &mut FnFacts) -> Type {
        match t {
            // Stage 7 (build-order deviation 4): the rcap axis lives BESIDE `Type` — lowering
            // ignores the prefix, permanently; the rcap checker reads it from the AST/side
            // tables. This is what keeps rows and rcaps from bleeding into unification.
            // One rcap rule DOES live here because it is about the TYPE: an actor type is
            // always `tag` (spec §2) — any other written rcap is DL1607 with the exact
            // normalize repair (delete the prefix; the default is already tag).
            TypeExpr::Rcap { rcap, inner, span } => {
                let lowered = self.lower_type(inner, genv, facts);
                if matches!(lowered, Type::Actor(_, _)) && *rcap != delulu_syntax::ast::Rcap::Tag {
                    let prefix = Span::new(span.file, span.start, inner.span().start);
                    self.diags.push(
                        Diagnostic::error(
                            "DL1607",
                            format!("an actor type is always `tag` — `{}` cannot apply to it", rcap.name()),
                        )
                        .with_span(*span, "actor references are opaque identity (tag)")
                        .with_repair(Repair {
                            id: "normalize-actor-rcap",
                            confidence: Confidence::Exact,
                            authority_widening: false,
                            requires_human: false,
                            edits: vec![Edit {
                                file: prefix.file,
                                start_byte: prefix.start,
                                end_byte: prefix.end,
                                insert: String::new(),
                            }],
                            reason: None,
                        }),
                    );
                }
                lowered
            }
            TypeExpr::Named { path, args, span } => {
                if path.segs.len() == 1 {
                    let name = &path.segs[0].name;
                    if let Some(v) = genv.types.get(name) {
                        if !args.is_empty() {
                            self.diags.push(
                                Diagnostic::error("DL0406", format!("type parameter `{name}` takes no arguments"))
                                    .with_span(*span, "unexpected type arguments"),
                            );
                        }
                        return v.clone();
                    }
                    match name.as_str() {
                        "Int" => return Type::Int,
                        "Float" => return Type::Float,
                        "Bool" => return Type::Bool,
                        "Str" => return Type::Str,
                        "Unit" => return Type::Unit,
                        "Root" => return Type::Root,
                        "List" => return Type::List(Box::new(self.lower_one_arg(args, genv, facts, *span))),
                        "Option" => return Type::Option(Box::new(self.lower_one_arg(args, genv, facts, *span))),
                        "Result" => {
                            let (a, b) = self.lower_two_args(args, genv, facts, *span);
                            return Type::Result(Box::new(a), Box::new(b));
                        }
                        // `Map[K, V]` (P3, D-V2-29). The KEY restriction is not enforced here: at a
                        // type annotation `K` may still be an inference variable, and refusing a
                        // variable would refuse `fn f[K](m: Map[K, Int])` outright. It is enforced at
                        // the call sites that pin `K` to something concrete — `get`, `insert`,
                        // `remove`, `contains_key` — which is where a bad key can first exist.
                        "Map" => {
                            let (a, b) = self.lower_two_args(args, genv, facts, *span);
                            return Type::Map(Box::new(a), Box::new(b));
                        }
                        "Secret" => return Type::Secret(Box::new(self.lower_one_arg(args, genv, facts, *span))),
                        "Cap" => return self.lower_cap(args, *span, facts),
                        "ForeignPtr" => return Type::ForeignPtr,
                        "PyObj" => return Type::PyObj,
                        // `Plugin[C]` (Stage 6 §3). `C` is an ordinary inference position holding a
                        // class marker, so `let p: Plugin[Contained] = load(…)` pins the `C` that
                        // `load` returned fresh (build-order deviation 4 — the grammar has no
                        // turbofish, per Stage-1 §6).
                        "Plugin" => return Type::Plugin(Box::new(self.lower_one_arg(args, genv, facts, *span))),
                        "Verified" => return Type::Verified,
                        "Contained" => return Type::Contained,
                        _ => {}
                    }
                    // An actor name is an actor-reference type (Stage 7, spec §2) — always
                    // `tag` (DL1607 for any other written rcap; enforced in the Rcap arm).
                    if let Some(adef) = self.table.actors.get(name) {
                        // Row-kinded actor generics (`Promise[T, e]`'s `e`) are invisible
                        // in TYPE position — the written arity counts type-kinded only.
                        let row_kinded = actor_row_kinded_generics(adef);
                        let type_arity = adef.generics.iter().filter(|g| !row_kinded.contains(*g)).count();
                        if args.len() != type_arity {
                            self.diags.push(
                                Diagnostic::error(
                                    "DL0406",
                                    format!("actor `{name}` expects {type_arity} type argument(s), found {}", args.len()),
                                )
                                .with_span(*span, "wrong number of type arguments"),
                            );
                        }
                        let targs: Vec<Type> = args.iter().map(|a| self.lower_type(a, genv, facts)).collect();
                        return Type::Actor(name.clone(), targs);
                    }
                    // A `foreign … lib M` block name is the nominal opaque handle type `M` (§2).
                    if self.table.foreigns.contains_key(name) {
                        if !args.is_empty() {
                            self.diags.push(
                                Diagnostic::error("DL0406", format!("foreign lib type `{name}` takes no type arguments"))
                                    .with_span(*span, "unexpected type arguments"),
                            );
                        }
                        return Type::Foreign(name.clone());
                    }
                    let named = match self.lower_in {
                        Some(owner) => self.table.type_in(owner, name),
                        None => self.table.type_ix.get(name).copied(),
                    };
                    if let Some(id) = named {
                        let def = self.table.type_def(id).clone();
                        if args.len() != def.generics.len() {
                            self.diags.push(
                                Diagnostic::error(
                                    "DL0406",
                                    format!("type `{name}` expects {} argument(s), found {}", def.generics.len(), args.len()),
                                )
                                .with_span(*span, "wrong number of type arguments"),
                            );
                        }
                        let targs: Vec<Type> = args.iter().map(|a| self.lower_type(a, genv, facts)).collect();
                        return match def.kind {
                            TypeDefKind::Record(_) => Type::Record(id, targs),
                            TypeDefKind::Sum(_) => Type::Sum(id, targs),
                            // A cyclic alias is never expanded. Expanding one is unbounded recursion
                            // and used to abort the compiler with a stack overflow (C54); the cycle
                            // has already been reported at its declaration by `check_type_aliases`,
                            // so this yields a fresh variable and lets checking continue rather than
                            // reporting the same cycle once per use site.
                            TypeDefKind::Alias(_) if self.cyclic_aliases.contains(name) => self.cx.fresh_type(),
                            TypeDefKind::Alias(inner) => {
                                let mut agenv = Genv::default();
                                for (g, a) in def.generics.iter().zip(&targs) {
                                    agenv.types.insert(g.clone(), a.clone());
                                }
                                let outer = self.lower_in;
                                self.lower_in = outer.map(|_| id);
                                let t = self.lower_type(&inner, &agenv, facts);
                                self.lower_in = outer;
                                t
                            }
                        };
                    }
                    // `with_arg("type", ..)` is not decoration: `check_workspace` reads it to tell
                    // this apart from an ordinary unknown name. An imported signature is lowered in
                    // the IMPORTER's scope, so this fires with a span inside the dependency's own
                    // source — see `reframe_foreign_scope_errors` (C58).
                    self.diags.push(
                        Diagnostic::error("DL0301", format!("unknown type `{name}`"))
                            .with_arg("type", name.clone())
                            .with_span(*span, "not a type"),
                    );
                    return self.cx.fresh_type();
                }
                self.diags.push(
                    Diagnostic::error("DL0301", format!("unknown type `{}`", path.dotted()))
                        .with_arg("type", path.dotted())
                        .with_span(*span, "not a type"),
                );
                self.cx.fresh_type()
            }
            TypeExpr::Fn { params, ret, row, .. } => {
                let params = params.iter().map(|p| self.lower_type(p, genv, facts)).collect();
                let ret = match ret {
                    Some(r) => self.lower_type(r, genv, facts),
                    None => Type::Unit,
                };
                let row = match row {
                    Some(r) => self.lower_row(r, genv),
                    None => Row::pure(),
                };
                Type::Fn { params, ret: Box::new(ret), row }
            }
        }
    }

    fn lower_one_arg(&mut self, args: &[TypeExpr], genv: &Genv, facts: &mut FnFacts, span: Span) -> Type {
        if args.len() != 1 {
            self.diags.push(Diagnostic::error("DL0406", "expected exactly one type argument").with_span(span, "here"));
            return self.cx.fresh_type();
        }
        self.lower_type(&args[0], genv, facts)
    }

    fn lower_two_args(&mut self, args: &[TypeExpr], genv: &Genv, facts: &mut FnFacts, span: Span) -> (Type, Type) {
        if args.len() != 2 {
            self.diags.push(Diagnostic::error("DL0406", "expected exactly two type arguments").with_span(span, "here"));
            return (self.cx.fresh_type(), self.cx.fresh_type());
        }
        (self.lower_type(&args[0], genv, facts), self.lower_type(&args[1], genv, facts))
    }

    fn lower_cap(&mut self, args: &[TypeExpr], span: Span, facts: &mut FnFacts) -> Type {
        if args.len() != 1 {
            self.diags.push(Diagnostic::error("DL0406", "`Cap` expects one resource kind").with_span(span, "here"));
            return self.cx.fresh_type();
        }
        if let TypeExpr::Named { path, args: inner, span: ispan } = &args[0] {
            if path.segs.len() == 1 && inner.is_empty() {
                if let Some(k) = ResourceKind::from_name(&path.segs[0].name) {
                    facts.cap_kinds.insert(k);
                    return Type::Cap(k);
                }
            }
            self.diags.push(
                Diagnostic::error("DL0307", format!("`{}` is not a capability resource kind", path.dotted()))
                    .with_span(*ispan, "unknown resource kind"),
            );
        } else {
            self.diags.push(Diagnostic::error("DL0307", "`Cap` expects a resource kind name").with_span(span, "here"));
        }
        self.cx.fresh_type()
    }

    fn lower_row(&mut self, r: &RowExpr, genv: &Genv) -> Row {
        let mut effects = BTreeSet::new();
        for path in &r.effects {
            let name = &path.segs.last().unwrap().name;
            if let Some(e) = Effect::core_from_name(name) {
                effects.insert(e);
            } else if self.table.user_effects.contains(name) {
                effects.insert(Effect::User(name.clone()));
            } else {
                self.diags.push(
                    Diagnostic::error("DL0306", format!("unknown effect `{name}`"))
                        .with_span(path.span(), "not a declared effect"),
                );
            }
        }
        let tail = match &r.tail {
            Some(t) => match genv.rows.get(&t.name) {
                Some(v) => Some(*v),
                None => {
                    self.diags.push(
                        Diagnostic::error("DL0306", format!("unknown effect-row variable `{}`", t.name))
                            .with_span(t.span, "not a row generic"),
                    );
                    None
                }
            },
            None => None,
        };
        Row { effects, tail }
    }

    fn note_caps_in(&self, ty: &Type, facts: &mut FnFacts) {
        match ty {
            Type::Cap(k) => {
                facts.cap_kinds.insert(*k);
            }
            Type::List(t) | Type::Option(t) | Type::Secret(t) => self.note_caps_in(t, facts),
            Type::Result(a, b) | Type::Map(a, b) => {
                self.note_caps_in(a, facts);
                self.note_caps_in(b, facts);
            }
            // AUTH-FIELD-1 (D-V2-247): a capability a record or a sum holds is one its holder can use. `fn f(e: Env)` with
            // `type Env { net: Cap[Http] }` reached the network with no capability on its report.
            Type::Record(id, args) | Type::Sum(id, args) => {
                args.iter().for_each(|a| self.note_caps_in(a, facts));
                self.note_caps_in_def(*id, facts, &mut HashSet::new());
            }
            Type::Fn { params, ret, .. } => {
                for p in params {
                    self.note_caps_in(p, facts);
                }
                self.note_caps_in(ret, facts);
            }
            _ => {}
        }
    }

    /// The capability kinds the declaration of type `id` names, in its fields and in the types they name.
    fn note_caps_in_def(&self, id: TypeDefId, facts: &mut FnFacts, seen: &mut HashSet<TypeDefId>) {
        if !seen.insert(id) {
            return;
        }
        let def = self.table.type_def(id);
        let written: Vec<&TypeExpr> = match &def.kind {
            TypeDefKind::Record(fields) => fields.iter().map(|(_, t)| t).collect(),
            TypeDefKind::Sum(variants) => variants.iter().flat_map(|(_, ts)| ts).collect(),
            TypeDefKind::Alias(t) => vec![t],
        };
        let mut queue = written;
        while let Some(t) = queue.pop() {
            match t {
                TypeExpr::Named { path, args, .. } if path.segs.len() == 1 => {
                    let name = path.segs[0].name.as_str();
                    if let ("Cap", [TypeExpr::Named { path: kind, .. }]) = (name, args.as_slice()) {
                        facts.cap_kinds.extend(ResourceKind::from_name(&kind.dotted()));
                        continue;
                    }
                    queue.extend(args);
                    if let Some(inner) = self.table.type_in(id, name) {
                        self.note_caps_in_def(inner, facts, seen);
                    }
                }
                TypeExpr::Named { args, .. } => queue.extend(args),
                TypeExpr::Rcap { inner, .. } => queue.push(inner),
                TypeExpr::Fn { params, ret, .. } => {
                    queue.extend(params);
                    queue.extend(ret.as_deref());
                }
            }
        }
    }

    /// Ask `need` of `ty` again once every type is settled, if part of it is not settled here (LATE-TYPE-1, D-V2-247):
    /// `var o = None`, then `Some(x) => -x`, then `o = Some("s")` negated a `Str` in a program that checked.
    fn needs(&mut self, need: Need, ty: &Type, at: Span) {
        if type_contains_var(&self.cx.apply_type(ty)) {
            self.pending_needs.push((need, ty.clone(), at));
        }
    }

    fn settle_needs(&mut self) {
        for (need, ty, at) in std::mem::take(&mut self.pending_needs) {
            let t = self.cx.apply_type(&ty);
            // Still open: no value of it is ever made. A generic's own parameter was judged where it was used.
            if matches!(t, Type::Var(_)) {
                continue;
            }
            let shown = self.ty(&t);
            let refused = match need {
                Need::Negate if !t.is_numeric() => ("DL0401", format!("cannot negate `{shown}`")),
                Need::Count if !matches!(t, Type::Str | Type::List(_) | Type::Map(..)) => {
                    ("DL0401", format!("`len` counts a `Str`, a `List` or a `Map`, and this is `{shown}`"))
                }
                Need::Sort if !matches!(t, Type::Int | Type::Str | Type::Bool) => {
                    ("DL0401", format!("`List.sort` needs an ordered element type (Int, Str or Bool), found `{shown}`"))
                }
                Need::Key if !matches!(t, Type::Int | Type::Str | Type::Bool) => {
                    ("DL0401", format!("a Map key must be `Str`, `Int` or `Bool` in 1.x, found `{shown}`"))
                }
                Need::Text if self.is_opaque(&t, &mut HashSet::new()) => {
                    ("DL0604", format!("value of type `{shown}` cannot be stringified"))
                }
                Need::Equal if self.lacks_equality(&t) => {
                    let d = self.no_equality(&t, &t, at);
                    self.diags.push(d);
                    continue;
                }
                _ => continue,
            };
            self.diags.push(
                Diagnostic::error(refused.0, refused.1)
                    .with_span(at, "its type is settled later in the program, and this is what it is"),
            );
        }
    }

    /// Not settled yet, and not a generic's own parameter: a type variable something may still decide.
    fn is_open(&self, t: &Type) -> bool {
        matches!(t, Type::Var(v) if !self.cx.rigid_type(v.0))
    }

    /// The effects of the code a value of type `ty` can carry to whoever receives it: the rows of the functions in it that
    /// the giver wrote (`out`), as against those it only asks for. A function's parameters turn the direction round.
    ///
    /// `seen` holds the declared types on the way, each with its arguments and direction, so a recursive one ends. One that
    /// grows as it recurs is followed [`GIVEN_DEEP`] types far: every row in it was met on its first two rounds.
    fn given_effects(&mut self, ty: &Type, out: bool, into: &mut BTreeSet<Effect>, seen: &mut Vec<(Type, bool)>) {
        const GIVEN_DEEP: usize = 256;
        match self.cx.apply_type(ty) {
            Type::Fn { params, ret, row } => {
                if out {
                    into.extend(self.cx.apply_row(&row).effects);
                }
                params.iter().for_each(|p| self.given_effects(p, !out, into, seen));
                self.given_effects(&ret, out, into, seen);
            }
            Type::List(t) | Type::Option(t) | Type::Secret(t) => self.given_effects(&t, out, into, seen),
            Type::Result(a, b) | Type::Map(a, b) => {
                self.given_effects(&a, out, into, seen);
                self.given_effects(&b, out, into, seen);
            }
            // What an actor holds is handed out by a send to it, whichever way the actor itself went: a `Promise` taken as a
            // parameter is fulfilled with a function (D-V2-254).
            Type::Actor(_, args) => args.iter().for_each(|t| self.given_effects(t, true, into, seen)),
            ref declared @ (Type::Record(id, ref args) | Type::Sum(id, ref args)) => {
                let met = (declared.clone(), out);
                if seen.len() >= GIVEN_DEEP || seen.contains(&met) {
                    return;
                }
                seen.push(met);
                let def = self.table.type_def(id).clone();
                let written: Vec<TypeExpr> = match def.kind {
                    TypeDefKind::Record(fields) => fields.into_iter().map(|(_, t)| t).collect(),
                    TypeDefKind::Sum(variants) => variants.into_iter().flat_map(|(_, ts)| ts).collect(),
                    TypeDefKind::Alias(t) => vec![t],
                };
                let mut genv = Genv::default();
                for (g, a) in def.generics.iter().zip(args) {
                    genv.types.insert(g.clone(), a.clone());
                }
                for t in &written {
                    // A type that does not lower here was reported where it is written.
                    let at = self.diags.len();
                    let outer = self.lower_in.replace(id);
                    let field = self.lower_type(t, &genv, &mut FnFacts::default());
                    self.lower_in = outer;
                    self.diags.truncate(at);
                    self.given_effects(&field, out, into, seen);
                }
            }
            _ => {}
        }
    }

    /// A lambda's row, from all its body did. A row type has one tail, so tails that are still open must be ONE variable.
    /// ROW-TAILS-1 (D-V2-246): the last one stood for all, so `fn() { f(); g() }` over `f: fn() -> Unit ! e1` and
    /// `g: … ! e2` had the row `! e2`, and what `f` did was in no caller's row and in no report. Two that can be made one
    /// are; two parameters of an enclosing function cannot, and are refused.
    fn acc_to_row(&mut self, acc: &RowAcc, span: Span) -> Row {
        let mut effects = acc.effects.clone();
        let mut tail: Option<RowVar> = None;
        for &t in &acc.tails {
            let mut r = self.cx.apply_row(&Row { effects: BTreeSet::new(), tail: Some(t) });
            if let (Some(kept), Some(open)) = (tail, r.tail) {
                if kept != open {
                    let one = |v| Row { effects: BTreeSet::new(), tail: Some(v) };
                    if self.cx.unify_row(&one(kept), &one(open)).is_err() {
                        self.diags.push(
                            Diagnostic::error(
                                "DL0504",
                                "this function calls values with two different row variables, and its own row can hold one: \
                                 give both the same variable, or call one of them outside it",
                            )
                            .with_span(span, "two open rows meet here"),
                        );
                    }
                    tail = self.cx.apply_row(&one(kept)).tail;
                    r = self.cx.apply_row(&one(open));
                }
            }
            effects.extend(r.effects.iter().cloned());
            if r.tail.is_some() {
                tail = r.tail;
            }
        }
        Row { effects, tail }
    }

    /// Is `inner` covered by `outer` (both resolved)? Concrete ⊆ concrete and any tail matches.
    fn row_covered(&self, inner: &Row, outer: &Row) -> bool {
        let inner = self.cx.apply_row(inner);
        let outer = self.cx.apply_row(outer);
        inner.effects.is_subset(&outer.effects) && (inner.tail.is_none() || inner.tail == outer.tail)
    }

    fn resolved_effects(&self, r: &Row) -> BTreeSet<Effect> {
        self.cx.apply_row(r).effects
    }

    /// Structural opacity (R-5): Secret/Cap/Root, or a composite containing one.
    fn is_opaque(&self, t: &Type, visiting: &mut HashSet<TypeDefId>) -> bool {
        self.opaque_for(&self.cx.apply_type(t), false, visiting)
    }

    /// Does `t` have no structural equality — an opaque type anywhere in it, or a function (D-V2-166)? What `==`, `!=`,
    /// `assert_eq` and `List.contains` refuse with DL0605. A closure has a `str` (`<fn>`) but no equality: `Value::eq` has
    /// no answer for two of them, so `f == f` was admitted and answered `false` (EQ-FN-1).
    fn lacks_equality(&self, t: &Type) -> bool {
        self.opaque_for(&self.cx.apply_type(t), true, &mut HashSet::new())
    }

    /// The walk behind `is_opaque` and `lacks_equality`; with `fns`, a function type counts too. `t` is written out
    /// (`apply_type`) once, by the caller, and walked as it stands, each part once (RW 2.3): written out again at every
    /// part, a type whose variables share their bindings was walked as its exponential tree. A variable left in it is
    /// unbound, or stands for a part of a type too large to write out, whose program is refused (DL0211).
    fn opaque_for(&self, t: &Type, fns: bool, visiting: &mut HashSet<TypeDefId>) -> bool {
        match t {
            Type::Fn { .. } => fns,
            Type::Secret(_) | Type::Cap(_) | Type::Root => true,
            // R-5: ForeignPtr, PyObj, and a foreign lib handle are opaque (no str/==/serialize).
            Type::ForeignPtr | Type::PyObj | Type::Foreign(_) => true,
            // R-5 (Stage 6): a plugin handle is opaque. It binds a live broker node; stringifying
            // or comparing one would leak/forge authority identity, and it must never serialize.
            Type::Plugin(_) => true,
            // Stage 7: an actor reference is opaque identity (tag) — no str, no ==, never
            // serialized. Identity comparison is a post-1.0 question, not an accident.
            Type::Actor(_, _) => true,
            Type::List(inner) | Type::Option(inner) => self.opaque_for(inner, fns, visiting),
            // A `Map` is opaque if EITHER side is. Added by pattern, not by instance: a new
            // composite type that forgets this arm falls into the `_` below, where opaque becomes
            // `false` and `Map[Str, Secret[Str]] == m` is silently admitted. That is the shape of
            // the skip-branch rule — write the case where the checker could not tell.
            Type::Result(a, b) | Type::Map(a, b) => self.opaque_for(a, fns, visiting) || self.opaque_for(b, fns, visiting),
            Type::Record(id, args) | Type::Sum(id, args) => {
                if args.iter().any(|a| self.opaque_for(a, fns, visiting)) {
                    return true;
                }
                if !visiting.insert(*id) {
                    return false;
                }
                let def = self.table.type_def(*id);
                let mut genv = Genv::default();
                for (g, a) in def.generics.iter().zip(args) {
                    genv.types.insert(g.clone(), a.clone());
                }
                let opaque = match &def.kind {
                    TypeDefKind::Record(fields) => {
                        fields.iter().any(|(_, ft)| self.type_expr_opaque(ft, *id, &genv, fns, visiting))
                    }
                    TypeDefKind::Sum(variants) => {
                        variants.iter().any(|(_, fts)| fts.iter().any(|ft| self.type_expr_opaque(ft, *id, &genv, fns, visiting)))
                    }
                    TypeDefKind::Alias(inner) => self.type_expr_opaque(inner, *id, &genv, fns, visiting),
                };
                visiting.remove(id);
                opaque
            }
            _ => false,
        }
    }

    /// DL0605 for an equality on `a` and `b`, in words that fit them: an opaque type's (its long-standing text), or a
    /// function's (D-V2-166).
    fn no_equality(&self, a: &Type, b: &Type, span: Span) -> Diagnostic {
        if self.is_opaque(a, &mut HashSet::new()) || self.is_opaque(b, &mut HashSet::new()) {
            Diagnostic::error("DL0605", "opaque types (Secret/Cap/Root) have no structural equality")
                .with_span(span, "use `Secret.verify` for secrets")
        } else {
            Diagnostic::error("DL0605", "a function has no structural equality")
                .with_span(span, "compare what the functions compute, not the functions")
        }
    }

    /// Opacity check that works on an AST type (used inside record/sum definitions).
    ///
    /// It must name every type `opaque_for` does (OPAQUE-FIELD-1: it named no `Map`, no `Plugin` and no actor, so a record
    /// holding `Map[Str, Secret[Str]]` or an actor reference was admitted to `==`, which the same type outside a record is
    /// refused). With `fns`, a function type counts too.
    /// `within` is the type whose field this is: its names are read where it is declared.
    fn type_expr_opaque(
        &self,
        t: &TypeExpr,
        within: TypeDefId,
        genv: &Genv,
        fns: bool,
        visiting: &mut HashSet<TypeDefId>,
    ) -> bool {
        match t {
            TypeExpr::Named { path, args, .. } => {
                if path.segs.len() == 1 {
                    let name = &path.segs[0].name;
                    if let Some(v) = genv.types.get(name) {
                        return self.opaque_for(v, fns, visiting);
                    }
                    match name.as_str() {
                        "Secret" | "Cap" | "Root" | "ForeignPtr" | "PyObj" | "Plugin" => return true,
                        "List" | "Option" => {
                            return args.first().map(|a| self.type_expr_opaque(a, within, genv, fns, visiting)).unwrap_or(false)
                        }
                        "Result" | "Map" => return args.iter().any(|a| self.type_expr_opaque(a, within, genv, fns, visiting)),
                        _ => {}
                    }
                    if self.table.foreigns.contains_key(name) || self.table.actors.contains_key(name) {
                        return true;
                    }
                    if let Some(id) = self.table.type_in(within, name) {
                        // Its written arguments are asked first, as `opaque_for` asks a type's arguments: `Box[Secret[Str]]`
                        // and `Box[fn(Int) -> Int]` are opaque whatever `Box` declares (OPAQUE-FIELD-2: each argument stood
                        // for `Unit` unasked, so a record holding one was admitted to `==` and `str`, which the same type
                        // outside a record is refused).
                        if args.iter().any(|a| self.type_expr_opaque(a, within, genv, fns, visiting)) {
                            return true;
                        }
                        let targs: Vec<Type> = args.iter().map(|_| Type::Unit).collect();
                        return self.opaque_for(&Type::Sum(id, targs), fns, &mut visiting.clone());
                    }
                }
                false
            }
            TypeExpr::Fn { .. } => fns,
            // Opacity is a property of the core type; the rcap prefix does not change it.
            TypeExpr::Rcap { inner, .. } => self.type_expr_opaque(inner, within, genv, fns, visiting),
        }
    }

    /// Render a type for a diagnostic, naming its records and sums.
    ///
    /// Every message that shows a type goes through here. A `Record`/`Sum` is stored as a table
    /// index, so without the table the printer can only say `T11` — which is what C12 was.
    fn ty(&self, t: &Type) -> String {
        t.show(&NamesWithVars { table: self.table, vars: &self.var_names }).to_string()
    }

    fn expect_type(&mut self, expected: &Type, actual: &Type, span: Span, msg: &str) {
        self.expect_type_coded(expected, actual, span, msg, None)
    }

    /// `expect_type` with a caller-supplied code for the plain-mismatch case. The specific codes
    /// the registry allocates (DL0408 for a non-Bool condition) must actually be reachable, or
    /// they are frozen at 1.0 as codes nothing can ever produce.
    fn expect_type_coded(&mut self, expected: &Type, actual: &Type, span: Span, msg: &str, mismatch_code: Option<&'static str>) {
        match self.cx.unify_type(expected, actual) {
            Ok(()) => {}
            Err(e) => {
                let ea = self.cx.apply_type(expected);
                let aa = self.cx.apply_type(actual);
                // A secret used where its plain type is expected is the "secret cannot flow"
                // case (§6.4 rule 1) — reported as DL0602, not a generic type mismatch.
                if secret_mismatch(&ea, &aa) {
                    let inner = if matches!(ea, Type::Secret(_)) { self.ty(&aa) } else { self.ty(&ea) };
                    self.diags.push(
                        Diagnostic::error(
                            "DL0602",
                            format!("secret value cannot flow here: `Secret[..]` is not `{inner}` (secrets never coerce)"),
                        )
                        .with_arg("inner", inner)
                        .with_span(span, "a secret cannot be used where a plain value is expected"),
                    );
                    return;
                }
                // A DeluluLang closure can never become a `PyObj` (spec §4.4 / R-6a): a function type
                // unified against `PyObj` is the no-callbacks rule, not a plain mismatch (DL1302, not
                // DL0401). This catches a closure element inside a `List[PyObj]` literal, where the
                // failure surfaces at element-unification time.
                if fn_pyobj_mismatch(&ea, &aa) {
                    self.diags.push(
                        Diagnostic::error(
                            "DL1302",
                            "a function-typed value cannot cross the foreign boundary — no callbacks, by rule R-6a",
                        )
                        .with_span(span, "unverifiable code must never hold a re-entry point into verified code"),
                    );
                    return;
                }
                // A capability where a plain value stands (or the reverse) is the forgery case
                // (§5.1): capabilities are derived from `Root`, never constructed, cast, or
                // coerced into being. Reported as DL0601 so the authority failure reads as what
                // it is rather than as an ordinary type mismatch.
                if capability_mismatch(&ea, &aa) {
                    self.diags.push(
                        Diagnostic::error(
                            "DL0601",
                            format!(
                                "a capability cannot be constructed or forged: `{}` is not `{}` \
                                 (capabilities are derived from `Root`)",
                                self.ty(&ea),
                                self.ty(&aa)
                            ),
                        )
                        .with_span(span, "a capability value has no constructor"),
                    );
                    return;
                }
                let code = match e {
                    UnifyError::RowConflict => "DL0504",
                    _ => mismatch_code.unwrap_or("DL0401"),
                };
                self.diags.push(
                    Diagnostic::error(code, format!("{msg}: expected `{}`, found `{}`", self.ty(&ea), self.ty(&aa)))
                        .with_span(span, "type mismatch here"),
                );
            }
        }
    }
}

/// The marshallable allowlist for a foreign signature (T-ForeignSig): exactly
/// `Int Float Bool Str Unit ForeignPtr`, with no type arguments. Everything else — `Secret[T]`,
/// `Cap[R]`, `Root`, `Plugin[_]`, `PyObj`, a lib handle, `List[..]`, user types — is DL1301.
/// `M(τ)`'s allowlist, by name — the ONE list. Both engines lower foreign signatures by type name
/// (`delulu_runtime::interp::lower_foreign_sig`, shared with the WASM host), so this list and
/// `FKind::from_type_name` are two halves of one rule and must never drift apart.
pub const MARSHALLABLE_TYPE_NAMES: &[&str] = &["Int", "Float", "Bool", "Str", "Unit", "ForeignPtr"];

fn is_marshallable_type_expr(t: &TypeExpr) -> bool {
    match t {
        TypeExpr::Named { path, args, .. } => {
            args.is_empty() && path.segs.len() == 1 && MARSHALLABLE_TYPE_NAMES.contains(&path.segs[0].name.as_str())
        }
        TypeExpr::Fn { .. } => false,
        // An rcap prefix never appears in a foreign signature (the FFI predates rcaps and
        // marshals by copy); refuse rather than silently strip it.
        TypeExpr::Rcap { .. } => false,
    }
}

/// The span of the first function type appearing anywhere in `t` (including nested inside type
/// arguments, e.g. `List[fn(Int) -> Int]`) — the trigger for DL1302 (invariant 22).
fn first_fn_type(t: &TypeExpr) -> Option<Span> {
    match t {
        TypeExpr::Fn { span, .. } => Some(*span),
        TypeExpr::Named { args, .. } => args.iter().find_map(first_fn_type),
        TypeExpr::Rcap { inner, .. } => first_fn_type(inner),
    }
}

/// Whether a resolved [`Type`] contains a function type at any depth — the DL1302 trigger for an
/// argument crossing into `PyObj`-land (spec §4.4 / R-6a). Mirrors [`first_fn_type`] on the lowered
/// side, used where the offending value is an inferred argument type rather than a written signature.
fn type_contains_fn(t: &Type) -> bool {
    match t {
        Type::Fn { .. } => true,
        Type::List(e) | Type::Option(e) | Type::Secret(e) => type_contains_fn(e),
        Type::Result(o, e) => type_contains_fn(o) || type_contains_fn(e),
        Type::Record(_, args) | Type::Sum(_, args) => args.iter().any(type_contains_fn),
        _ => false,
    }
}

/// Whether a substituted [`Type`] still contains an inference variable at any depth — including
/// inside a function type's parameters and return, which [`type_contains_fn`] deliberately does not
/// recurse into.
///
/// This is the **fail-closed** test behind DL1509 (build-order deviation 5). At a Contained `get`
/// site an unresolved variable is not "unknown but probably fine": a generic's variables are
/// instantiated *fresh per call site* (see `instantiate_fn`), so the variable standing in a generic
/// helper's body is never unified with what the caller actually passes. A closure can therefore
/// reach an opaque module while the body's `F` still reads as `fn('t0) -> Str` — exactly the
/// re-entry point R-6a exists to forbid. Refusing here keeps R-6a decidable at the one site the
/// spec requires it (the `get` call site, compile-time).
fn type_contains_var(t: &Type) -> bool {
    match t {
        Type::Var(_) => true,
        Type::List(e) | Type::Option(e) | Type::Secret(e) | Type::Plugin(e) => type_contains_var(e),
        Type::Result(o, e) => type_contains_var(o) || type_contains_var(e),
        Type::Record(_, args) | Type::Sum(_, args) => args.iter().any(type_contains_var),
        Type::Fn { params, ret, .. } => params.iter().any(type_contains_var) || type_contains_var(ret),
        _ => false,
    }
}

/// Actor generics that appear as a ROW TAIL anywhere in a member signature are row-kinded
/// (the `actor Promise[T, e] { be then(f: … ! e) ! e }` pattern); the rest are type-kinded.
fn actor_row_kinded_generics(adef: &crate::resolve::ActorDef) -> HashSet<String> {
    fn scan_type(te: &TypeExpr, out: &mut HashSet<String>) {
        match te {
            TypeExpr::Fn { params, ret, row, .. } => {
                params.iter().for_each(|p| scan_type(p, out));
                if let Some(r) = ret {
                    scan_type(r, out);
                }
                if let Some(r) = row {
                    if let Some(t) = &r.tail {
                        out.insert(t.name.clone());
                    }
                }
            }
            TypeExpr::Named { args, .. } => args.iter().for_each(|a| scan_type(a, out)),
            TypeExpr::Rcap { inner, .. } => scan_type(inner, out),
        }
    }
    fn scan_member(params: &[Param], row: &Option<RowExpr>, tails: &mut HashSet<String>) {
        for p in params {
            scan_type(&p.ty, tails);
        }
        if let Some(r) = row {
            if let Some(t) = &r.tail {
                tails.insert(t.name.clone());
            }
        }
    }
    let mut tails = HashSet::new();
    scan_member(&adef.ctor_params, &adef.ctor_row, &mut tails);
    for b in &adef.behaviors {
        scan_member(&b.params, &b.row, &mut tails);
    }
    for f in &adef.fns {
        scan_member(&f.params, &f.row, &mut tails);
        if let Some(r) = &f.ret {
            scan_type(r, &mut tails);
        }
    }
    adef.generics.iter().filter(|g| tails.contains(*g)).cloned().collect()
}

/// Does any parameter's written type mention `tail` as a row tail (at any fn-type depth)?
/// The T-Send tail rule: a site can only be charged for a row variable one of its own
/// arguments can bind.
fn behavior_params_mention_tail(params: &[Param], tail: &str) -> bool {
    fn scan(te: &TypeExpr, tail: &str) -> bool {
        match te {
            TypeExpr::Fn { params, ret, row, .. } => {
                row.as_ref().and_then(|r| r.tail.as_ref()).is_some_and(|t| t.name == tail)
                    || params.iter().any(|p| scan(p, tail))
                    || ret.as_ref().is_some_and(|r| scan(r, tail))
            }
            TypeExpr::Named { args, .. } => args.iter().any(|a| scan(a, tail)),
            TypeExpr::Rcap { inner, .. } => scan(inner, tail),
        }
    }
    params.iter().any(|p| scan(&p.ty, tail))
}

/// Field names assigned as `self.f = …` anywhere in the constructor body (flow-insensitive,
/// v0.7) — the definite-initialization scan.
fn collect_self_field_assigns(b: &Block, out: &mut HashSet<String>) {
    fn scan_expr(e: &Expr, out: &mut HashSet<String>) {
        match e {
            Expr::If { then_, else_, .. } => {
                collect_self_field_assigns(then_, out);
                if let Some(e2) = else_ {
                    scan_expr(e2, out);
                }
            }
            Expr::Match { arms, .. } => arms.iter().for_each(|a| scan_expr(&a.body, out)),
            Expr::Block(inner) => collect_self_field_assigns(inner, out),
            _ => {}
        }
    }
    for stmt in &b.stmts {
        match stmt {
            Stmt::Assign { target: LValue::Field(base, fname), .. } => {
                if let LValue::Var(v) = &**base {
                    if v.name == "self" {
                        out.insert(fname.name.clone());
                    }
                }
            }
            Stmt::While { body, .. } => collect_self_field_assigns(body, out),
            // A `for` body assigns `self.field` exactly as a `while` body can. Without this arm the
            // catch-all below swallowed it, so an actor constructor that assigned a field ONLY
            // inside a `for` loop was falsely reported as never assigning it (DL0405). `break`/
            // `continue` assign nothing and correctly fall through.
            Stmt::For { body, .. } => collect_self_field_assigns(body, out),
            Stmt::Expr(e) => scan_expr(e, out),
            _ => {}
        }
    }
}

/// Render a `TypeExpr` compactly for a diagnostic message, without lowering it (lowering an
/// unmarshallable type could emit unrelated diagnostics).
/// The cells the exhaustiveness search may read for one `match` (MATCH-EXHAUST-1) — a step reads its rows' cells — far
/// past any match a person writes, whose search reads a few cells per arm. A match whose search spends them is refused
/// (DL0407), never passed unproved. Under Miri a cell costs about a millisecond, and the test that spends the full limit
/// ran 3.3 hours and its job out of time (run 39746314492); every other match its tests check reads at most 11 cells, so
/// there the limit is ten thousand, and the same refusal is reached in seconds.
const EXHAUSTIVE_BUDGET: u32 = if cfg!(miri) { 10_000 } else { 10_000_000 };

/// The exhaustiveness search's cells left, and whether it wanted more.
struct Search {
    left: u32,
    spent: bool,
}

/// The rows of `rows` that can match a value built by the constructor `name` of `k` fields, each with its first cell
/// replaced by that constructor's `k` field cells: a row that holds any value there holds any value in each field, and
/// a row naming another constructor is dropped.
fn specialize<'p>(rows: &[Vec<Option<&'p Pattern>>], name: &str, k: usize) -> Vec<Vec<Option<&'p Pattern>>> {
    rows.iter()
        .filter_map(|r| {
            let fields: Vec<Option<&Pattern>> = match r[0] {
                None => vec![None; k],
                Some(Pattern::Variant { path, fields, .. })
                    if path.segs.last().is_some_and(|s| s.name == name) && fields.len() == k =>
                {
                    fields.iter().map(refutable).collect()
                }
                Some(Pattern::Lit(LitKind::Bool(b), _)) if b.to_string() == name => Vec::new(),
                _ => return None,
            };
            Some(fields.into_iter().chain(r[1..].iter().copied()).collect())
        })
        .collect()
}

/// A pattern as a cell of the exhaustiveness search: `None` for one that matches any value (`_`, a name).
fn refutable(p: &Pattern) -> Option<&Pattern> {
    match p {
        Pattern::Wildcard(_) | Pattern::Bind(_) => None,
        p => Some(p),
    }
}

/// The constructor a cell names — a variant's name, `true` or `false` — or, for another literal, a name no type's
/// constructors hold.
fn head_name(p: Option<&Pattern>) -> Option<String> {
    match p? {
        Pattern::Variant { path, .. } => path.segs.last().map(|s| s.name.clone()),
        Pattern::Lit(LitKind::Bool(b), _) => Some(b.to_string()),
        Pattern::Lit(..) => Some("<literal>".into()),
        Pattern::Wildcard(_) | Pattern::Bind(_) => None,
    }
}

fn render_type_expr(t: &TypeExpr) -> String {
    match t {
        TypeExpr::Named { path, args, .. } => {
            let base = path.dotted();
            if args.is_empty() {
                base
            } else {
                let inner = args.iter().map(render_type_expr).collect::<Vec<_>>().join(", ");
                format!("{base}[{inner}]")
            }
        }
        TypeExpr::Fn { .. } => "a function type".to_string(),
        TypeExpr::Rcap { rcap, inner, .. } => format!("{} {}", rcap.name(), render_type_expr(inner)),
    }
}

/// Exactly one side is a function type and the other is `PyObj` — a closure being smuggled into (or
/// out of) `PyObj`-land, the no-callbacks rule (spec §4.4 / R-6a), reported as DL1302 not DL0401.
fn fn_pyobj_mismatch(a: &Type, b: &Type) -> bool {
    let is_fn = |t: &Type| matches!(t, Type::Fn { .. });
    (is_fn(a) && matches!(b, Type::PyObj)) || (matches!(a, Type::PyObj) && is_fn(b))
}

/// Exactly one side is a capability (`Cap[_]` or `Root`) and the other is a concrete non-capability
/// type — i.e. a program is trying to produce a capability from something that is not one, or to
/// use one where a plain value belongs. Variables are excluded: an unresolved side is not yet a
/// forgery attempt, it is simply unknown.
fn capability_mismatch(a: &Type, b: &Type) -> bool {
    let is_cap = |t: &Type| matches!(t, Type::Cap(_) | Type::Root);
    let concrete = |t: &Type| !matches!(t, Type::Var(_));
    (is_cap(a) ^ is_cap(b)) && concrete(a) && concrete(b)
}

/// The `prim_table` receiver label for a checked receiver type (the §7.3 arity gate). `None` for
/// receivers whose methods are not primitive-table entries: foreign lib handles carry their own
/// DL0403 fence in `method_sig`, and non-primitive surfaces have their own typing rules.
/// RW 2.38 (D-V2-223): how a math method is written, for an unknown name that is one (`abs`, `max`, `sqrt`) — `None`
/// for any other name. Read from the primitive table, so a method added there is named here too.
fn math_method_spelling(path: &delulu_syntax::ast::Path) -> Option<String> {
    let [seg] = path.segs.as_slice() else { return None };
    let name = seg.name.as_str();
    let on = |r: &str| crate::prim_table::PRIM_TABLE.iter().find(|e| e.receiver == r && e.method == name);
    let (int, float) = (on("int"), on("float"));
    let arity = int.or(float)?.arity;
    let call = match arity {
        0 => format!("`x.{name}()`, not `{name}(x)`"),
        1 => format!("`a.{name}(b)`, not `{name}(a, b)`"),
        _ => format!("`x.{name}(lo, hi)`, not `{name}(x, lo, hi)`"),
    };
    Some(match (int, float) {
        (Some(_), Some(_)) => format!("math is written as a method of `Int` and `Float` — {call}"),
        (Some(_), None) => format!("math is written as a method of `Int` — {call}"),
        _ if name == "to_int" => format!("math is written as a method of `Float` — {call}"),
        _ => {
            let args = if arity == 0 { "()" } else { "(…)" };
            format!("math is written as a method of `Float` — {call} (an `Int` converts first: `float(n).{name}{args}`)")
        }
    })
}

/// RW 2.50 (D-V2-240): for `o.unwrap()` or `r.expect("…")` on an `Option` or a `Result`, what is written instead —
/// `None` for any other receiver or name. DeluluLang has no method that faults on `None` or `Err`: a value that may
/// be absent is given a default, matched, or passed up with `?`.
fn faulting_unwrap_spelling(recv: &Type, name: &str) -> Option<String> {
    if !matches!(name, "unwrap" | "expect" | "unwrap_err" | "expect_err" | "get" | "value") {
        return None;
    }
    let (empty, test) = match recv {
        Type::Option(_) => ("`None`", "`is_some()`"),
        Type::Result(..) => ("`Err`", "`is_ok()`"),
        _ => return None,
    };
    Some(format!(
        "no method faults on {empty} — give a default with `unwrap_or(default)`, `match` both cases, pass the failure up \
         with `?`, or ask {test} first"
    ))
}

/// RW 2.38 (D-V2-223): for `n.sqrt()` on an `Int` (or `x.checked_add(1)` on a `Float`), what the other number type's
/// method of that name is and how to reach it — `None` when neither number type has it, or `recv` is not a number.
fn other_numeric_method(recv: &Type, name: &str) -> Option<String> {
    let entry = |r: &str| crate::prim_table::PRIM_TABLE.iter().find(|e| e.receiver == r && e.method == name);
    let has = |r: &str| entry(r).is_some();
    match recv {
        Type::Int if name == "to_int" => Some("an `Int` is already an `Int`: no conversion is needed".to_string()),
        Type::Int if has("float") => {
            let args = if entry("float").is_some_and(|e| e.arity == 0) { "()" } else { "(…)" };
            Some(format!(
                "`{name}` is a `Float` method — convert first, `float(n).{name}{args}`, or write a `Float` literal (`2.0`)"
            ))
        }
        Type::Float if has("int") => Some(format!(
            "`{name}` is an `Int` method — `x.to_int()` gives an `Option[Int]` to call it on (`Float` arithmetic never \
             faults: a NaN or an infinity is its answer)"
        )),
        _ => None,
    }
}

fn prim_receiver_label(recv: &Type) -> Option<&'static str> {
    Some(match recv {
        Type::Root => "root",
        Type::Cap(ResourceKind::Console) => "console",
        Type::Cap(ResourceKind::FsRead) => "fs_read",
        Type::Cap(ResourceKind::FsWrite) => "fs_write",
        Type::Cap(ResourceKind::Http) => "http",
        Type::Cap(ResourceKind::Clock) => "clock",
        Type::Cap(ResourceKind::Rand) => "rand",
        Type::Cap(ResourceKind::Python) => "python",
        Type::PyObj => "pyobj",
        Type::Secret(_) => "secret",
        Type::Str => "str",
        Type::Int => "int",
        Type::Float => "float",
        Type::List(_) => "list",
        Type::Map(_, _) => "map",
        Type::Option(_) => "option",
        Type::Result(_, _) => "result",
        Type::Plugin(_) => "plugin",
        // Finding **ARITY-LABEL-1**, found while adding `Map` and older than `Map`. These three were
        // in `PRIM_TABLE` — whose own documentation calls the arity column NORMATIVE and says "the
        // checker's too-many-arguments gate (DL0403) reads it at the method-call site" — and were
        // absent from this function, so for the three AUTHORITY-BEARING DEVICE receivers the gate did
        // not read it and never had. Witnessed against the pre-fix binary:
        //
        //     let s = root.sensor("arm/joint")
        //     let v = s.read(1, 2, 3, 4, 5)     // table says arity 0 → checked CLEAN
        //     let a = root.actuator("arm/gripper")
        //     let r = a.command("open", 1, 2, 3) // table says arity 1 → checked CLEAN
        //
        // while the control `console.println("a","b","c")` correctly gave DL0403. That is verbatim
        // the fail-open skip branch the gate above was written for — `root.console(1,2,3,4,5)`
        // minting a cap and ignoring the noise — reopened through a receiver added later, because
        // this function is a second list nobody kept in lockstep with the first.
        //
        // `every_table_receiver_is_labelled_for_the_arity_gate` now pins the correspondence, so the
        // class is closed rather than these three instances.
        Type::Cap(ResourceKind::Actuator) => "actuator",
        Type::Cap(ResourceKind::Sensor) => "sensor",
        Type::Cap(ResourceKind::Compute) => "compute",
        _ => return None,
    })
}

/// Exactly one side is a `Secret` and the other is a concrete non-secret type (not a variable) —
/// i.e. a secret is flowing into, or out of, a plain-typed position.
fn secret_mismatch(a: &Type, b: &Type) -> bool {
    let one_secret = matches!(a, Type::Secret(_)) ^ matches!(b, Type::Secret(_));
    let concrete = |t: &Type| !matches!(t, Type::Var(_));
    one_secret && concrete(a) && concrete(b)
}

// Small helper so RowAcc can absorb another accumulator ergonomically.
impl RowAcc {
    fn add_row_acc(&mut self, other: &RowAcc) {
        self.merge(other);
    }
}

/// Methods that invoke a function argument, and **which argument** they invoke (R-4).
///
/// The position is the whole point. Until P3 this was a `bool` and the R-4 gate read
/// `arg_tys.first()`, which is right for `map`, `filter` and `find` — and wrong for `fold`, whose
/// callback is argument 1 (`xs.fold(0, fn(acc, x) { … })`). A `bool` here would have let
/// `xs.fold(0, effectful)` past the gate reading the *accumulator's* type, finding a non-function,
/// and — before C88 — dropping the row; after C88 it would have reported a confusing DL0401 about
/// the accumulator. Either way the law would have been decided about the wrong argument.
///
/// What pins each entry is end to end: `delulu/tests/stdlib_p3.rs`'s
/// `every_higher_order_builtin_surfaces_its_callbacks_row` gives each `List` method an effectful
/// callback and requires its row to surface (a wrong index — `fold` read at 0 — or a dropped entry
/// fails it), and `delulu-check/tests/secret_oracle.rs`'s `an_impure_mappers_row_surfaces_in_its_caller`
/// does the same for `Secret.map`. A method added here needs its line in one of them. (Until routine
/// run 4 this comment named a unit test, `every_higher_order_callback_position_is_where_method_sig_…`,
/// that never existed, and nothing pinned `Secret.map`'s entry: a mutant removing it passed.)
fn higher_order_callback_arg(recv: &Type, method: &str) -> Option<usize> {
    match (recv, method) {
        (Type::List(_), "map") | (Type::List(_), "filter") | (Type::List(_), "find") => Some(0),
        (Type::List(_), "fold") => Some(1),
        (Type::Secret(_), "map") => Some(0),
        // RW 2.50 (D-V2-240): the `Option` and `Result` methods that call a function. Each calls it at most once, and
        // only for the variant it reads — but the row joins the caller's whichever variant the value turns out to be,
        // because the checker cannot know.
        (Type::Option(_), "map" | "and_then") => Some(0),
        (Type::Result(..), "map" | "map_err" | "and_then") => Some(0),
        _ => None,
    }
}

/// Every type name mentioned anywhere in a type expression, head or argument, in source order.
/// Used by the alias-cycle check, which must see `A` inside `List[A]` as well as at the head.
fn collect_named_types(t: &TypeExpr, out: &mut Vec<String>) {
    match t {
        TypeExpr::Named { path, args, .. } => {
            if path.segs.len() == 1 {
                out.push(path.segs[0].name.clone());
            }
            for a in args {
                collect_named_types(a, out);
            }
        }
        TypeExpr::Fn { params, ret, .. } => {
            for p in params {
                collect_named_types(p, out);
            }
            if let Some(r) = ret {
                collect_named_types(r, out);
            }
        }
        // A reference-capability wrapper (`iso T`, `val T`, …) still mentions `T`, and an alias can
        // cycle through one.
        TypeExpr::Rcap { inner, .. } => collect_named_types(inner, out),
    }
}

/// Mark every alias reachable from `name` that lies on a cycle. `on_stack` is the current DFS path,
/// so an edge back into it closes a cycle; `seen` keeps the walk linear in the graph's size.
fn find_alias_cycle(
    name: &str,
    edges: &HashMap<String, Vec<String>>,
    on_stack: &mut Vec<String>,
    seen: &mut std::collections::HashSet<String>,
    cyclic: &mut std::collections::HashSet<String>,
) {
    if let Some(at) = on_stack.iter().position(|n| n == name) {
        // Everything from the first occurrence onward is on the cycle itself.
        for n in &on_stack[at..] {
            cyclic.insert(n.clone());
        }
        cyclic.insert(name.to_string());
        return;
    }
    if !seen.insert(name.to_string()) {
        return;
    }
    on_stack.push(name.to_string());
    if let Some(next) = edges.get(name) {
        for n in next {
            find_alias_cycle(n, edges, on_stack, seen, cyclic);
        }
    }
    on_stack.pop();
}
