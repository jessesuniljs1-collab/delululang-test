//! The reference-capability checking PASS (Stage 7, phases 7c–7f) — the second checking axis.
//!
//! Runs as a separate walk AFTER type inference (build-order deviation 4): it reads the type
//! checker's resolved per-node types (`node_types`) and signature types (`fn_types`) and never
//! participates in unification — rows and rcaps cannot bleed into each other by construction
//! (playbook trap 1).
//!
//! Fail-closed discipline (the kitchen rule): the pass distinguishes "I know this rcap" from
//! "I could not determine it". Rules that GUARD something (writes, mutating methods, later:
//! sends) refuse on Unknown; pure reads through Unknown flow on, because every dangerous use
//! of their result is itself guarded downstream.
//!
//! v0.7 precision notes (recorded, not hidden):
//! - Pattern-bound names have no tracked rcap (patterns carry no node types); writing through
//!   one is refused as undeterminable. The corpus performs no such writes. Since RW 2.47 a name
//!   bound to plain data or a handle (`has_no_write_surface`, the type read from the scrutinee)
//!   is `val`, so it may be stored where `val` is required; a composite stays undetermined.
//! - Generic field types resolve to Unknown (no substitution here); a write's VALUE check is
//!   skipped when the destination rcap is undeterminable — the receiver-writability check
//!   (the race-relevant half) always runs.

use std::collections::{HashMap, HashSet};

use delulu_diag::{Confidence, Diagnostic, Edit, Repair, Span};
use delulu_syntax::ast::*;

use crate::rcaps::{alias, can_write, default_rcap, sendable, subcap, viewpoint};
use crate::resolve::{DeclTable, TypeDefKind};
use crate::ty::{Type, TypeDefId};

/// What the pass knows about an expression's reference capability.
#[derive(Clone, Copy, Debug, PartialEq)]
enum K {
    /// An ordinary (possibly aliased) value seen at this rcap; storing it goes through
    /// `alias(κ)` (spec §3).
    Known(Rcap),
    /// An unaliased value carrying its FULL rcap: a `consume`d binding, a `recover` result,
    /// or a call returning a written unique rcap. Storing it uses κ directly.
    Unaliased(Rcap),
    /// A freshly created composite literal — provably without aliases. `natural` is its rcap
    /// when bound without demand (`ref`); `lift_val`/`lift_iso` say whether its CONTENTS
    /// permit lifting the whole value to deep immutability / uniqueness.
    ///
    /// `blame` is the span of the FIRST element that forbids the `val` lift (verification finding
    /// NE-02). Without it the refusal said only "a fresh value whose contents forbid the lift" —
    /// true, and unusable: a reader with a ten-element literal was told one of them is the problem
    /// and left to find out which.
    Fresh {
        natural: Rcap,
        lift_val: bool,
        lift_iso: bool,
        blame: Option<Span>,
        /// Whether something in it is KNOWN to be writable elsewhere, where `lift_val: false` may only mean that its
        /// capability is undetermined.
        writable: bool,
    },
    Unknown,
}

/// Where a returned value goes (RET-RCAP-1).
#[derive(Clone, Copy)]
struct RetDest {
    rcap: Rcap,
    /// Whether the result type writes it. A written one is a demand, which a value of undetermined capability does not
    /// meet; one that is only its type's default is not (`check_storable`).
    written: bool,
    /// A lambda's result, whose parameters with a write surface are undetermined: a fresh value holding one is then no
    /// proof of anything, so only what is KNOWN to be writable is refused, unless the type demands more.
    lambda: bool,
}

struct Binding {
    rcap: Option<Rcap>,
    ty: Option<Type>,
    /// `Some` while the binding still holds a fresh, never-escaped literal: the (lift_val,
    /// lift_iso) of that literal. Cleared the moment the binding escapes (aliased into a
    /// call, another binding, a store, or a closure capture).
    fresh_lift: Option<(bool, bool)>,
    /// Definite-unassignment (phase 7d, spec §3): `Some((site, loop_carried))` once the
    /// binding has been `consume`d on SOME path reaching here — a possibly-consumed binding
    /// is a dead binding (the unique reference may already have been transferred). The bool
    /// marks a consume carried in from a previous loop iteration, for a clearer message.
    consumed: Option<(Span, bool)>,
    /// Did the AUTHOR write this binding's reference capability (`let xs: ref List[Int] = …`)?
    ///
    /// Only relevant to C64's argument lift (D62), and it is the whole reason that lift is safe to
    /// have: an inferred binding holding a fresh literal may be lifted to `val` at a call, giving up
    /// its write access. A binding whose `ref` the author wrote asked for write access explicitly,
    /// and silently demoting it would override an annotation — which is the class of behaviour this
    /// language exists to refuse. Such a binding keeps its annotation and its DL1603.
    rcap_written: bool,
    /// Why this binding is `val` when nothing wrote `val`, if that is so: a later refused write names it.
    why_val: Option<WhyVal>,
}

/// Why a binding is `val` though no `val` was written for it.
#[derive(Clone)]
enum WhyVal {
    /// A call lifted it to `val` (C64) — the argument, the callee and its parameter (A1).
    Lift { at: Span, callee: String, param: String },
    /// Its written type names no reference capability, which reads as `val` (C6) — the type as written.
    Written { at: Span },
}

pub fn check_rcaps(
    module: &Module,
    table: &DeclTable,
    node_types: &HashMap<NodeId, Type>,
    fn_types: &HashMap<String, Type>,
) -> (Vec<Diagnostic>, HashSet<NodeId>) {
    let mut pass = Pass {
        table,
        node_types,
        fn_types,
        diags: Vec::new(),
        scopes: Vec::new(),
        recover_boundary: None,
        capture_boundary: None,
        ret_dest: None,
        iso_moves: HashSet::new(),
        assigned_at: usize::MAX,
    };
    for item in &module.items {
        match item {
            Item::Fn(f) => pass.check_fn(f),
            Item::Actor(a) => pass.check_actor(a),
            // Stage 8 (phase 8a): test bodies walk under the SAME rcap rules — consume flow
            // and the recover/capture boundaries do not relax inside a `test` block.
            Item::Test(t) => pass.check_test(t),
            // A constant's value holds lambdas too, and was never walked: one that pushed to its `val` parameter checked.
            Item::Const(c) => {
                pass.scopes.clear();
                pass.push_scope();
                pass.ret_dest = None;
                let k = pass.walk_expr(&c.value);
                pass.pop_scope();
                // CONST-KEEP-1 (D-V2-250): every function sees a constant, so one that holds a function with something of its own
                // to write is a variable they all share, which a module may not have.
                if node_types.get(&c.value.id()).is_some_and(|t| holds_fn(t, table)) && !proven_val(k) {
                    pass.diags.push(
                        Diagnostic::error(
                            "DL0305",
                            format!(
                                "constant `{0}` holds a function that may keep something from one call to the next, or nothing here says \
                                 that it does not: write it as a `fn`, or give the function that makes it a result type `val fn(…)`",
                                c.name.name
                            ),
                        )
                        .with_span(c.value.span(), "a constant is the same at every use"),
                    );
                }
            }
            _ => {}
        }
    }
    (pass.diags, pass.iso_moves)
}

struct Pass<'a> {
    table: &'a DeclTable,
    node_types: &'a HashMap<NodeId, Type>,
    fn_types: &'a HashMap<String, Type>,
    diags: Vec<Diagnostic>,
    scopes: Vec<HashMap<String, Binding>>,
    /// Scope depth at the innermost `recover` entry: references to bindings BELOW this index
    /// cross the recover boundary and must be `val`/`tag` (or consumed `iso`) — DL1605.
    recover_boundary: Option<usize>,
    /// Scope depth at the innermost lambda entry: a `consume` of a binding below this index
    /// would consume a CAPTURE — refused (the closure may run any number of times).
    capture_boundary: Option<usize>,
    /// What a `return` in the innermost function, a lambda included, must be storable as. RET-RCAP-1 (D-V2-244): it was
    /// a parameter that the walk of an `if`'s block, a `match` arm's and a loop's dropped, so `if now { return ys }` gave
    /// a `ref` out as `val` and the caller wrote through what the program held as deeply immutable. A lambda's result
    /// was not asked at all.
    ret_dest: Option<RetDest>,
    /// Send/spawn argument node ids that are statically-proven iso MOVES (phase 7i): the
    /// runtime's `--debug-rcaps` verifies each one's graph is unaliased at the boundary.
    iso_moves: HashSet<NodeId>,
    /// The outermost scope a name was assigned in by the lambda being walked: one below the lambda's own is a name it
    /// captured, so the closure writes and is no `val`.
    assigned_at: usize,
}

/// How a binding is being referenced, for the centralized use path.
#[derive(Clone, Copy, PartialEq)]
enum UseKind {
    Read,
    Consume,
}

impl<'a> Pass<'a> {
    // ----- environment ------------------------------------------------------

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }
    fn pop_scope(&mut self) {
        self.scopes.pop();
    }
    fn bind(&mut self, name: &str, b: Binding) {
        if let Some(s) = self.scopes.last_mut() {
            s.insert(name.to_string(), b);
        }
    }
    fn lookup(&self, name: &str) -> Option<&Binding> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }
    fn lookup_mut(&mut self, name: &str) -> Option<&mut Binding> {
        self.scopes.iter_mut().rev().find_map(|s| s.get_mut(name))
    }
    /// The binding stops being a provably-unaliased fresh value.
    fn mark_escaped(&mut self, name: &str) {
        if let Some(b) = self.lookup_mut(name) {
            b.fresh_lift = None;
        }
    }

    /// THE centralized reference path (7d): every read, consume, and lvalue-base lookup goes
    /// through here, so the consume flow analysis and the recover/lambda boundary rules
    /// cannot be dodged by spelling. Returns the binding's rcap (even on error, for recovery).
    fn use_binding(&mut self, name: &str, span: Span, kind: UseKind) -> Option<Rcap> {
        // Find the binding and the scope depth it lives at.
        struct Found {
            depth: usize,
            rcap: Option<Rcap>,
            consumed: Option<(Span, bool)>,
        }
        let mut found: Option<Found> = None;
        for (depth, scope) in self.scopes.iter().enumerate().rev() {
            if let Some(b) = scope.get(name) {
                found = Some(Found { depth, rcap: b.rcap, consumed: b.consumed });
                break;
            }
        }
        let Found { depth, rcap, consumed } = found?;

        // Use after consume (DL1602) — including possibly-consumed (branch joins) and
        // loop-carried consumes.
        if let Some((site, loop_carried)) = consumed {
            let mut d = Diagnostic::error("DL1602", format!("use of `{name}` after `consume` — the binding is dead"))
                .with_span(span, "used here");
            d = if loop_carried {
                d.with_secondary_span(site, "consumed here — by the next loop iteration this binding is already dead")
            } else {
                d.with_secondary_span(site, "consumed here")
            };
            self.diags.push(d);
            return rcap;
        }

        // The recover boundary (DL1605, spec §3): only val/tag outer bindings are visible;
        // a consumed iso may be transferred in.
        if let Some(rb) = self.recover_boundary {
            if depth < rb {
                let allowed =
                    matches!((kind, rcap), (_, Some(Rcap::Val) | Some(Rcap::Tag)) | (UseKind::Consume, Some(Rcap::Iso)));
                if !allowed {
                    let shown = rcap.map(|r| format!("`{}`", r.name())).unwrap_or_else(|| "an undetermined capability".into());
                    self.diags.push(
                        Diagnostic::error(
                            "DL1605",
                            format!(
                                "recover block references non-sendable outer binding `{name}` ({shown}) — only `val`, `tag`, or a consumed `iso` may cross into recover"
                            ),
                        )
                        .with_span(span, "crosses the recover boundary"),
                    );
                    return rcap;
                }
            }
        }

        match kind {
            UseKind::Read => {}
            UseKind::Consume => {
                // Consuming a CAPTURE is refused: the closure may run any number of times,
                // and each run would kill the same outer binding again (the closure skip
                // branch — kitchen rule).
                if let Some(cb) = self.capture_boundary {
                    if depth < cb {
                        self.diags.push(
                            Diagnostic::error(
                                "DL1602",
                                format!("cannot `consume` captured binding `{name}` — a closure may run any number of times"),
                            )
                            .with_span(span, "consume of a capture"),
                        );
                        return rcap;
                    }
                }
                if let Some(b) = self.scopes[depth].get_mut(name) {
                    b.consumed = Some((span, false));
                    b.fresh_lift = None;
                }
            }
        }
        rcap
    }

    /// Snapshot every visible binding's consumed state, name-keyed per scope depth
    /// (for branch joins).
    fn consumed_snapshot(&self) -> Vec<HashMap<String, Option<(Span, bool)>>> {
        self.scopes.iter().map(|s| s.iter().map(|(n, b)| (n.clone(), b.consumed)).collect()).collect()
    }

    fn consumed_restore(&mut self, snap: &[HashMap<String, Option<(Span, bool)>>]) {
        for (scope, states) in self.scopes.iter_mut().zip(snap) {
            for (n, b) in scope.iter_mut() {
                if let Some(st) = states.get(n) {
                    b.consumed = *st;
                }
            }
        }
    }

    /// Join: consumed on ANY branch ⇒ consumed after (possibly-consumed is dead).
    fn consumed_join(&mut self, other: &[HashMap<String, Option<(Span, bool)>>]) {
        for (scope, states) in self.scopes.iter_mut().zip(other) {
            for (n, b) in scope.iter_mut() {
                if b.consumed.is_none() {
                    if let Some(st) = states.get(n) {
                        b.consumed = *st;
                    }
                }
            }
        }
    }

    // ----- entry ------------------------------------------------------------

    fn check_fn(&mut self, f: &FnDecl) {
        self.scopes.clear();
        self.push_scope();
        let sig_params: Vec<Type> = match self.fn_types.get(&f.name.name) {
            Some(Type::Fn { params, .. }) => params.clone(),
            _ => Vec::new(),
        };
        for (i, p) in f.params.iter().enumerate() {
            let ty = sig_params.get(i).cloned();
            let rcap = p.ty.written_rcap().or_else(|| ty.as_ref().and_then(|t| self.default_of(t)));
            self.bind(&p.name.name, Binding { rcap, ty, fresh_lift: None, consumed: None, rcap_written: false, why_val: None });
        }
        let written = f.ret.as_ref().and_then(|r| r.written_rcap());
        let ret_dest = written
            .or_else(|| match self.fn_types.get(&f.name.name) {
                Some(Type::Fn { ret, .. }) => self.default_of(ret),
                _ => None,
            })
            .map(|rcap| RetDest { rcap, written: written.is_some(), lambda: false });
        self.ret_dest = ret_dest;
        self.walk_block_with_tail(&f.body, ret_dest, f.ret.is_some());
        self.pop_scope();
    }

    /// A `test` body (Stage 8, phase 8a) is an ordinary body under this pass: `test_root`
    /// binds at `Root`'s default rcap and the block walks with a `Unit` tail.
    fn check_test(&mut self, t: &TestDecl) {
        self.scopes.clear();
        self.push_scope();
        let root = Type::Root;
        let rcap = self.default_of(&root);
        self.bind(
            "test_root",
            Binding { rcap, ty: Some(root), fresh_lift: None, consumed: None, rcap_written: false, why_val: None },
        );
        let ret_dest = self.default_of(&Type::Unit).map(|rcap| RetDest { rcap, written: false, lambda: false });
        self.ret_dest = ret_dest;
        self.walk_block_with_tail(&t.body, ret_dest, false);
        self.pop_scope();
    }

    fn default_of(&self, t: &Type) -> Option<Rcap> {
        let comps = |id: TypeDefId| -> Option<Vec<Type>> { components_of(self.table, id) };
        default_rcap(t, &comps)
    }

    // ----- actors (7e): T-Behavior/T-Ctor sendability + member bodies -------

    fn check_actor(&mut self, a: &ActorDecl) {
        // Every behavior/ctor parameter must be SENDABLE — iso, val, or tag — else DL1601
        // (T-Behavior/T-Ctor: crossing an actor boundary is the whole game). Undecidable
        // sendability refuses too: a guarantee that cannot be established is not granted.
        self.check_boundary_params(&a.name.name, "new", &a.ctor.params);
        for b in &a.behaviors {
            self.check_boundary_params(&a.name.name, &b.name.name, &b.params);
        }
        // Member bodies, with `self : ref ActorType` bound.
        let self_ty = Type::Actor(a.name.name.clone(), Vec::new());
        self.check_actor_member(&a.name.name, "new", &a.ctor.params, &a.ctor.body, false, &self_ty);
        for b in &a.behaviors {
            self.check_actor_member(&a.name.name, &b.name.name, &b.params, &b.body, false, &self_ty);
        }
        for f in &a.fns {
            self.check_actor_member(&a.name.name, &f.name.name, &f.params, &f.body, f.ret.is_some(), &self_ty);
        }
    }

    fn check_boundary_params(&mut self, actor: &str, member: &str, params: &[Param]) {
        let key = format!("{actor}.{member}");
        let sig_params: Vec<Type> = match self.fn_types.get(&key) {
            Some(Type::Fn { params, .. }) => params.clone(),
            _ => Vec::new(),
        };
        for (i, p) in params.iter().enumerate() {
            let ty = sig_params.get(i);
            let rcap = p.ty.written_rcap().or_else(|| ty.and_then(|t| self.default_of(t)));
            match rcap {
                Some(k) if sendable(k) => {}
                Some(k) => {
                    // Invariant 36 / acceptance criterion 11: PyObj is actor-PINNED — CPython
                    // has thread affinity, so a Python object lives and dies on the actor
                    // that created it. The refusal explains the pinning, not just the rcap.
                    let msg = if matches!(ty, Some(Type::PyObj)) {
                        format!(
                            "`{key}` parameter `{}` is a PyObj, which is pinned to its creating actor (CPython affinity) and can never cross an actor boundary",
                            p.name.name
                        )
                    } else {
                        format!(
                            "`{key}` parameter `{}` is `{}`, which is not sendable — a value crossing an actor boundary must be `iso` (consumed), `val` (deeply immutable), or `tag` (opaque identity)",
                            p.name.name,
                            k.name()
                        )
                    };
                    self.diags.push(Diagnostic::error("DL1601", msg).with_span(p.ty.span(), "not sendable"));
                }
                None => {
                    self.diags.push(
                        Diagnostic::error(
                            "DL1601",
                            format!(
                                "`{key}` parameter `{}`'s sendability could not be determined — annotate it `iso`, `val`, or `tag` (a boundary guarantee is never guessed)",
                                p.name.name
                            ),
                        )
                        .with_span(p.ty.span(), "undecidable sendability"),
                    );
                }
            }
        }
    }

    fn check_actor_member(&mut self, actor: &str, member: &str, params: &[Param], body: &Block, has_ret: bool, self_ty: &Type) {
        self.scopes.clear();
        self.push_scope();
        // T-Behavior: `self : ref ActorType` — the ONLY ref to an actor anywhere; every
        // external reference is tag (spec §2 default + DL1607).
        self.bind(
            "self",
            Binding {
                rcap: Some(Rcap::Ref),
                ty: Some(self_ty.clone()),
                fresh_lift: None,
                consumed: None,
                rcap_written: false,
                why_val: None,
            },
        );
        let key = format!("{actor}.{member}");
        let sig_params: Vec<Type> = match self.fn_types.get(&key) {
            Some(Type::Fn { params, .. }) => params.clone(),
            _ => Vec::new(),
        };
        for (i, p) in params.iter().enumerate() {
            let ty = sig_params.get(i).cloned();
            let rcap = p.ty.written_rcap().or_else(|| ty.as_ref().and_then(|t| self.default_of(t)));
            self.bind(&p.name.name, Binding { rcap, ty, fresh_lift: None, consumed: None, rcap_written: false, why_val: None });
        }
        let ret_dest = has_ret
            .then(|| match self.fn_types.get(&key) {
                Some(Type::Fn { ret, .. }) => self.default_of(ret),
                _ => None,
            })
            .flatten()
            .map(|rcap| RetDest { rcap, written: false, lambda: false });
        self.ret_dest = ret_dest;
        self.walk_block_with_tail(body, ret_dest, has_ret);
        self.pop_scope();
    }

    // ----- statements -------------------------------------------------------

    /// Walk a block; `ret_dest`/`has_ret` describe the enclosing function's return position
    /// so the tail expression (and every `return`) gets the storability check + fresh lift.
    fn walk_block_with_tail(&mut self, b: &Block, ret_dest: Option<RetDest>, has_ret: bool) {
        self.push_scope();
        let n = b.stmts.len();
        for (i, stmt) in b.stmts.iter().enumerate() {
            let is_tail = has_ret && i + 1 == n;
            match stmt {
                Stmt::Expr(e) if is_tail => {
                    let k = self.walk_expr(e);
                    self.check_return_position(e, k, ret_dest);
                }
                other => self.walk_stmt(other),
            }
        }
        self.pop_scope();
    }

    /// Enrich the one case NE-02 found unclimbable: `let xs: val C = [ … ]` where an element of the
    /// literal is `ref`, refused `DL1603` with **no repair**, a message about "the lift" naming
    /// nothing, and an `explain DL1603` that talked about a `val` closure capturing a `ref` — a
    /// different case entirely. The rule itself is right: a `val` container is deeply immutable, so
    /// its contents must be able to live under deep immutability. What was missing was everything
    /// that makes a rule learnable.
    ///
    /// Three things are added, and only when the shape matches exactly: the element that forbids
    /// the lift is pointed at, the message says what the writer has to decide, and a `safe` repair
    /// drops the `val` annotation (the binding then takes its default rcap and the program checks).
    /// The repair is `safe`, never `exact`, so `delulu fix` will NOT apply it for you: deleting an
    /// annotation the author wrote is a judgement about intent, and `val` may be exactly what was
    /// meant — in which case the fix is to build `val` contents instead. Nothing here changes what
    /// is accepted; the same programs are refused, with a refusal a reader can act on.
    fn explain_val_binding(&mut self, before: usize, vk: K, dest: Rcap, ty: Option<&TypeExpr>, name_span: Span) {
        if self.diags.len() != before + 1 || dest != Rcap::Val {
            return;
        }
        let K::Fresh { lift_val: false, blame, .. } = vk else { return };
        let Some(TypeExpr::Rcap { rcap: Rcap::Val, inner, span: rcap_span }) = ty else { return };
        let d = &mut self.diags[before];
        if d.code != "DL1603" {
            return;
        }
        d.message.push_str(
            " — a `val` container is deeply immutable, so every element must be able to live under \
             deep immutability, and this one cannot",
        );
        if let Some(b) = blame {
            d.spans.push(delulu_diag::LabeledSpan {
                span: b,
                label: Some("this element is `ref`: it is mutable and aliasable".to_string()),
                secondary: true,
            });
        }
        // The WHOLE annotation goes, not just the word `val`, and the difference is the fix
        // working: `List[List[Int]]` defaults to `val` under the spec §2 rule, so deleting the
        // keyword alone leaves the same demand and the same refusal. With no annotation the binding
        // takes the literal's own `ref`, which is what NE-02 recorded as the shape that checks and
        // runs. From just after the name to the end of the type: `: val List[List[Int]]`.
        let _ = inner;
        let cut_start = name_span.end;
        let cut_end = rcap_span.end;
        if cut_end > cut_start {
            let repair = Repair {
                id: "drop-val-annotation",
                confidence: Confidence::Safe,
                authority_widening: false,
                requires_human: false,
                edits: vec![Edit { file: rcap_span.file, start_byte: cut_start, end_byte: cut_end, insert: String::new() }],
                reason: None,
            };
            // Through `with_repair`, not by pushing onto `repairs` directly: that builder is the one
            // place the editless-repair rule is enforced (NE-07), and a site that goes around it is
            // a site the rule does not reach.
            let taken = self.diags.remove(before);
            self.diags.insert(before, taken.with_repair(repair));
        }
    }

    fn walk_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let { name, ty, value, span, .. } => {
                let vk = self.walk_expr(value);
                let vty = self.node_types.get(&value.id()).cloned();
                let written = ty.as_ref().and_then(|t| t.written_rcap());
                let annotated_default = ty.as_ref().and_then(|_| vty.as_ref().and_then(|t| self.default_of(t)));
                let dest = written.or(annotated_default);
                if let Some(d) = dest {
                    let before = self.diags.len();
                    self.check_storable(vk, d, *span, "binding", written.is_some());
                    self.explain_val_binding(before, vk, d, ty.as_ref(), name.span);
                }
                // The binding's rcap: the annotation's demand, else what the value provides.
                let rcap = dest.or(match vk {
                    K::Known(k) => Some(alias(k)),
                    K::Unaliased(k) => Some(k),
                    K::Fresh { natural, .. } => Some(natural),
                    K::Unknown => None,
                });
                let fresh_lift = match vk {
                    K::Fresh { lift_val, lift_iso, .. } => Some((lift_val, lift_iso)),
                    _ => None,
                };
                // If the value was another binding, that binding is now aliased.
                self.escape_arg(value);
                // C6 (the agent test campaign): `let b: List[Int] = []` is `val` by its written type, where `let b = []` is
                // `ref`; a refused write through it says so, at the type.
                let why_val = match (written, annotated_default, ty) {
                    (None, Some(Rcap::Val), Some(t)) => Some(WhyVal::Written { at: t.span() }),
                    _ => None,
                };
                self.bind(
                    &name.name,
                    Binding { rcap, ty: vty, fresh_lift, consumed: None, rcap_written: written.is_some(), why_val },
                );
            }
            Stmt::Assign { target, value, span, .. } => {
                let vk = self.walk_expr(value);
                self.escape_arg(value);
                // INDEX-TARGET-1: the target's indices run after the value, so a `consume` written in `xs[…]` kills its
                // binding for what follows (it was never walked, and a use after it was accepted).
                for idx in target.index_exprs() {
                    self.walk_expr(idx);
                }
                self.check_write(target, vk, *span);
            }
            Stmt::While { cond, body, .. } => {
                // Loop-carried consume: a consume anywhere in the body kills the binding for
                // every LATER iteration, so an outer binding consumed in the body is dead at
                // body entry — every in-body use (including the consume itself, which would
                // re-consume a dead binding) and every post-loop use gets DL1602.
                //
                // The condition is of every iteration too: `while eat(consume x) { }` handed on the same `iso` each time, and
                // one the body consumed was read by the next condition (LOOP-COND-1, D-V2-256).
                let mut carried = Vec::new();
                consumed_free_in_expr(cond, &mut HashSet::new(), &mut carried);
                consumed_free_names(body, &mut HashSet::new(), &mut carried);
                for (name, site) in &carried {
                    if let Some(b) = self.lookup_mut(name) {
                        if b.consumed.is_none() {
                            b.consumed = Some((*site, true));
                        }
                    }
                }
                self.walk_expr(cond);
                self.walk_block_with_tail(body, None, false);
            }
            Stmt::For { var, iter, body, .. } => {
                self.walk_expr(iter);
                // Same loop-carried consume as `while`: a consume in the body is dead on the next
                // iteration.
                let mut carried = Vec::new();
                consumed_free_names(body, &mut HashSet::new(), &mut carried);
                for (name, site) in &carried {
                    if let Some(b) = self.lookup_mut(name) {
                        if b.consumed.is_none() {
                            b.consumed = Some((*site, true));
                        }
                    }
                }
                // The loop variable binds each element; its rcap is the element type's default,
                // read from the iterable's checked `List[T]` type. Scoped to the body alone.
                let elem_ty = self.node_types.get(&iter.id()).and_then(|t| match t {
                    Type::List(inner) => Some((**inner).clone()),
                    _ => None,
                });
                let rcap = elem_ty.as_ref().and_then(|t| self.default_of(t));
                self.push_scope();
                self.bind(
                    &var.name,
                    Binding { rcap, ty: elem_ty, fresh_lift: None, consumed: None, rcap_written: false, why_val: None },
                );
                self.walk_block_with_tail(body, None, false);
                self.pop_scope();
            }
            Stmt::Break { .. } | Stmt::Continue { .. } => {}
            Stmt::Return { value, .. } => {
                if let Some(v) = value {
                    let k = self.walk_expr(v);
                    self.check_return_position(v, k, self.ret_dest);
                }
            }
            Stmt::Expr(e) => {
                self.walk_expr(e);
            }
        }
    }

    /// Return/tail position: a fresh-born, never-escaped local lifts freely (control leaves
    /// the frame, so the binding provably dies with no other alias); everything else is the
    /// ordinary storability check against the return rcap.
    fn check_return_position(&mut self, e: &Expr, k: K, ret_dest: Option<RetDest>) {
        let Some(RetDest { rcap: dest, written, lambda }) = ret_dest else { return };
        if lambda && !written && matches!(k, K::Fresh { writable: false, .. }) {
            return;
        }
        if let Expr::Var { path, .. } = e {
            if path.segs.len() == 1 {
                if let Some(b) = self.lookup(&path.segs[0].name) {
                    if let Some((lift_val, lift_iso)) = b.fresh_lift {
                        let ok = match dest {
                            Rcap::Val => lift_val,
                            Rcap::Iso | Rcap::Trn => lift_iso,
                            _ => true,
                        };
                        if !ok {
                            self.diags.push(
                                Diagnostic::error(
                                    "DL1603",
                                    format!("this value's contents do not permit lifting it to `{}` at return", dest.name()),
                                )
                                .with_span(e.span(), "returned here"),
                            );
                        }
                        return;
                    }
                }
            }
        }
        self.check_storable(k, dest, e.span(), "return value", written);
    }

    /// The storability rule (spec §3): an unconsumed value stores through `alias(κ)`; a
    /// consumed/recovered value through its full κ; a fresh literal lifts per its contents.
    /// Let a `let`-bound literal be passed to a `val` parameter (campaign finding **C64**, ruling
    /// **D62**).
    ///
    /// `let p = P { x: 1 }` then `f(p)` was DL1603, while `f(P { x: 1 })` inlined was fine — and so
    /// was the same value arriving from a call's return or a `match` binding. Four spellings of one
    /// program, one of them refused, so the rule was protecting nothing: **extract-variable turned a
    /// working program into a compile error.** The diagnostic even said the value "aliases as `ref`"
    /// where there was one binding and one use.
    ///
    /// The machinery was already here and half-wired. A record or list literal evaluates to
    /// `K::Fresh { lift_val, lift_iso }`, `Stmt::Let` carries that onto the binding as `fresh_lift`
    /// (`Some` exactly while the binding still holds a fresh, never-escaped literal), and the lattice
    /// already permits the lift — `rcaps.rs` asserts `subcap(Iso, Val)`. But `fresh_lift` was consulted
    /// in exactly one place, `check_return_position`. Nothing asked it at an argument.
    ///
    /// **The lift costs the caller its write access, and that is what makes it sound.** A `val` is
    /// immutable *and* sendable, so the callee may keep it — hand it to an actor, store it. If the
    /// local could still be written afterwards, that guarantee would be invalidated behind the
    /// callee's back. So the binding is demoted to `val` here: a later `p.x = 5` is refused, which is
    /// the negative half of this fix and is witnessed.
    ///
    /// Scoped deliberately to `val` destinations. `iso`/`trn` mean *transfer*, and the right spelling
    /// for that is `consume` — quietly consuming a binding because it happened to be fresh would be a
    /// second, invisible way to move a unique reference.
    fn lift_fresh_arg(&mut self, arg: &Expr, dest: Rcap, k: K, captured: Option<(bool, bool)>, callee: &str, param: &str) -> K {
        if dest != Rcap::Val {
            return k;
        }
        // `fresh_lift` is `Some` only while the binding provably holds a fresh, unaliased literal.
        // It was captured before `escape_arg` cleared it.
        let Some((lift_val, lift_iso)) = captured else { return k };
        if !lift_val {
            return k; // the contents themselves forbid it; `check_storable` will say so
        }
        let Expr::Var { path, .. } = arg else { return k };
        if path.segs.len() != 1 {
            return k;
        }
        let name = path.segs[0].name.clone();
        let natural = self.lookup(&name).and_then(|b| b.rcap).unwrap_or(Rcap::Ref);
        // The caller gives up write access here. This is the load-bearing half.
        if let Some(b) = self.lookup_mut(&name) {
            // A binding already `val` by its written type keeps that reason: the call took nothing from it.
            if b.rcap != Some(Rcap::Val) {
                b.why_val = Some(WhyVal::Lift { at: arg.span(), callee: callee.to_string(), param: param.to_string() });
            }
            b.rcap = Some(Rcap::Val);
            b.fresh_lift = None;
        }
        K::Fresh { natural, lift_val, lift_iso, blame: None, writable: !lift_val }
    }

    /// The `fresh_lift` of a bare-variable expression, if it still has one. Read at argument sites
    /// *before* the argument escapes (C64/D62).
    fn fresh_lift_of(&self, e: &Expr) -> Option<(bool, bool)> {
        let Expr::Var { path, .. } = e else { return None };
        if path.segs.len() != 1 {
            return None;
        }
        let b = self.lookup(&path.segs[0].name)?;
        // An author-written rcap is never lifted: `let xs: ref List[Int] = [1]` asked for write
        // access, and quietly turning it into `val` to make a call type-check would override an
        // annotation. That case keeps its DL1603, and its message is honest about why.
        if b.rcap_written {
            return None;
        }
        b.fresh_lift
    }

    fn check_storable(&mut self, k: K, dest: Rcap, span: Span, what: &str, dest_written: bool) {
        let ok = match k {
            K::Known(kk) => subcap(alias(kk), dest),
            K::Unaliased(kk) => subcap(kk, dest),
            K::Fresh { natural, lift_val, lift_iso, .. } => match dest {
                Rcap::Val => lift_val,
                Rcap::Iso | Rcap::Trn => lift_iso,
                d => subcap(natural, d),
            },
            // A guard consulted on an unknown refuses only when the destination made an
            // explicit demand; a defaulted destination over an undeterminable value would
            // refuse ordinary generic code the rules have nothing to say about.
            K::Unknown => !dest_written,
        };
        if !ok {
            let hint = match k {
                K::Known(Rcap::Iso) => " — `consume` it to transfer the unique reference",
                K::Unknown => " — the value's reference capability could not be determined",
                // A13: a `ref` handed to a parameter whose type names no capability (so `val`). The two ways out, where
                // the agent found none and rewrote its program: a parameter the function only reads may be `box`, which
                // reads a `ref` as well as a `val`; or the caller hands over a copy. A `val` the author wrote is left be.
                K::Known(Rcap::Ref) | K::Unaliased(Rcap::Ref)
                    if dest == Rcap::Val && !dest_written && what.starts_with("argument ") =>
                {
                    " — the parameter's type names no reference capability, which reads as `val`. If the function only reads \
                     it, declare the parameter `box` (write `box` before its type), which reads a `ref` as well as a `val`; \
                     or pass a copy (a list's `.concat([])` is one)"
                }
                _ => "",
            };
            let shown = match k {
                K::Known(kk) => format!("`{}` (aliases as `{}`)", kk.name(), alias(kk).name()),
                K::Unaliased(kk) => format!("`{}`", kk.name()),
                K::Fresh { .. } => "a fresh value whose contents forbid the lift".to_string(),
                K::Unknown => "an undetermined capability".to_string(),
            };
            self.diags.push(
                Diagnostic::error("DL1603", format!("cannot store {shown} where `{}` is required ({what}){hint}", dest.name()))
                    .with_span(span, format!("`{}` required here", dest.name())),
            );
        }
    }

    // ----- writes (spec §3: receiver ∈ {iso, trn, ref}; box/val/tag → DL1604) ----

    fn check_write(&mut self, target: &LValue, vk: K, span: Span) {
        match target {
            LValue::Var(name) => {
                if let Some(at) = self.scopes.iter().rposition(|s| s.contains_key(&name.name)) {
                    self.assigned_at = self.assigned_at.min(at);
                }
                let dest = self.lookup(&name.name).and_then(|b| b.rcap);
                if let Some(d) = dest {
                    self.check_storable(vk, d, span, "assignment", false);
                }
                if let Some(b) = self.lookup_mut(&name.name) {
                    b.fresh_lift = None; // rebinding: no longer the tracked fresh literal
                    b.consumed = None; // assignment REVIVES a consumed var (definite re-assignment)
                }
            }
            LValue::Field(base, fname) => {
                let (recv_k, recv_ty) = self.resolve_lvalue(base);
                let lift = self.lift_of_lvalue(base);
                self.require_writable_receiver(recv_k, target.span(), "field", lift);
                // Value side: storable at the field's declared rcap (alias table unless
                // consumed). Undeterminable field rcap ⇒ the value check is skipped (the
                // receiver check above — the race-relevant half — already ran).
                if let Some((f_rcap, _)) = recv_ty.as_ref().and_then(|t| self.field_info(t, &fname.name)) {
                    self.check_storable(vk, f_rcap, span, &format!("field `{}`", fname.name), true);
                }
            }
            LValue::Index(base, _) => {
                let (recv_k, recv_ty) = self.resolve_lvalue(base);
                // RW 2.37: a `Str` written through an index is refused by the type checker (DL0405), which says a string
                // does not change in place; a second refusal about a list's element would be about nothing there is.
                if matches!(recv_ty, Some(Type::Str)) {
                    return;
                }
                let lift = self.lift_of_lvalue(base);
                // "list element", as a `push` or a `pop` names it: an index assigns into a list alone (RW 6.41: it was
                // "element", and the sentence read "cannot write a element").
                self.require_writable_receiver(recv_k, target.span(), "list element", lift);
                if let Some(Type::List(elem)) = recv_ty {
                    if let Some(d) = self.default_of(&elem) {
                        self.check_storable(vk, d, span, "list element", false);
                    }
                }
            }
        }
    }

    /// The binding at the root of a receiver (`xs`, `p.q`, `p.items`), and the call that lifted it to `val`, if one did.
    fn lift_of_expr(&self, e: &Expr) -> Option<(String, WhyVal)> {
        match e {
            Expr::Var { path, .. } if path.segs.len() == 1 => {
                let name = &path.segs[0].name;
                self.lookup(name).and_then(|b| b.why_val.clone()).map(|w| (name.clone(), w))
            }
            Expr::Field { recv, .. } | Expr::Index { recv, .. } => self.lift_of_expr(recv),
            _ => None,
        }
    }

    /// [`Self::lift_of_expr`] for an assignment's target.
    fn lift_of_lvalue(&self, lv: &LValue) -> Option<(String, WhyVal)> {
        match lv {
            LValue::Var(id) => self.lookup(&id.name).and_then(|b| b.why_val.clone()).map(|w| (id.name.clone(), w)),
            LValue::Field(base, _) | LValue::Index(base, _) => self.lift_of_lvalue(base),
        }
    }

    /// `lift`: the receiver's binding and the call that lifted it to `val` (C64), which the refusal names (A1). Without
    /// it the write was refused at the write alone, and nothing pointed at the call that took the write access away.
    fn require_writable_receiver(&mut self, k: K, span: Span, what: &str, lift: Option<(String, WhyVal)>) {
        let refusal = match k {
            K::Known(kk) | K::Unaliased(kk) => {
                if can_write(kk) {
                    None
                } else {
                    Some(format!(
                        "cannot write a {what} through a `{}` receiver — writes require `iso`, `trn`, or `ref`",
                        kk.name()
                    ))
                }
            }
            K::Fresh { natural, .. } => {
                if can_write(natural) {
                    None
                } else {
                    Some(format!("cannot write a {what} through this receiver"))
                }
            }
            K::Unknown => {
                Some(format!("cannot write a {what}: the receiver's reference capability could not be determined — annotate it"))
            }
        };
        if let Some(msg) = refusal {
            let d = match lift {
                Some((name, WhyVal::Lift { at, callee, param })) => {
                    let msg = format!(
                        "{msg}: `{name}` became `val` where it was passed to `{callee}`'s parameter `{param}`, which is `val` \
                         and may keep it. If `{callee}` only reads it, declare that parameter `box`, which reads a `ref` \
                         without keeping it; otherwise write before the call"
                    );
                    Diagnostic::error("DL1604", msg)
                        .with_span(span, "write refused")
                        .with_secondary_span(at, format!("`{name}` became `val` here"))
                }
                Some((name, WhyVal::Written { at })) => {
                    let msg = format!(
                        "{msg}: `{name}`'s written type names no reference capability, which reads as `val`. Write `ref` \
                         before it to write through `{name}` (`let {name}: ref …`), or leave the type out"
                    );
                    Diagnostic::error("DL1604", msg)
                        .with_span(span, "write refused")
                        .with_secondary_span(at, format!("`{name}` is `val` by this type"))
                }
                None => Diagnostic::error("DL1604", msg).with_span(span, "write refused"),
            };
            self.diags.push(d);
        }
    }

    /// One value crossing an actor boundary (send or spawn argument) — invariant 33: what
    /// arrives must satisfy the parameter's (necessarily sendable) rcap. Arrival is
    /// `alias(κ)` for an ordinary value, full κ when consumed/recovered, and the lift rules
    /// for a fresh literal — so an UNCONSUMED iso aliases as `tag` and cannot satisfy an
    /// `iso` parameter: DL1601 with the exact `consume` repair (spec §10). A `tag` alias of
    /// an iso CAN satisfy a `tag` parameter (opaque identity travels freely).
    fn check_send_arg(&mut self, k: K, dest: Option<Rcap>, arg: &Expr) {
        // The declaration fence (7e) already refused undeterminable parameter rcaps; a None
        // here means that diagnostic exists — don't stack a second one on every send.
        let Some(dest) = dest else { return };
        if matches!(k, K::Unaliased(Rcap::Iso)) {
            self.iso_moves.insert(arg.id());
        }
        let span = arg.span();
        // Alone or inside another value: an `Option[PyObj]` was let through, and stopped at the boundary as a checker's bug.
        if let Some(what) = self.node_types.get(&arg.id()).and_then(|t| pinned(t, self.table, &mut HashSet::new())) {
            let message = match what {
                "PyObj" => {
                    "a PyObj can never cross an actor boundary — it is pinned to its creating actor (CPython affinity, invariant 36)"
                        .to_string()
                }
                what => format!("{what} can never cross an actor boundary: it belongs to the actor that made it"),
            };
            let label = if what == "PyObj" { "PyObj is actor-pinned" } else { "stays where it was made" };
            self.diags.push(Diagnostic::error("DL1601", message).with_span(span, label));
            return;
        }
        let ok = match k {
            K::Unaliased(kk) => subcap(kk, dest),
            K::Known(kk) => subcap(alias(kk), dest),
            K::Fresh { natural, lift_val, lift_iso, .. } => match dest {
                Rcap::Val => lift_val,
                Rcap::Iso | Rcap::Trn => lift_iso,
                d => subcap(natural, d),
            },
            K::Unknown => false,
        };
        if ok {
            return;
        }
        match k {
            K::Known(Rcap::Iso) => {
                // Uniqueness makes it sendable — but only by transfer, never by alias.
                let mut d = Diagnostic::error(
                    "DL1601",
                    "an `iso` value must be `consume`d to cross an actor boundary — the unique reference transfers, it never copies",
                )
                .with_span(span, "add `consume`");
                if matches!(arg, Expr::Var { path, .. } if path.segs.len() == 1) {
                    d = d.with_repair(Repair {
                        id: "consume-iso-send",
                        confidence: Confidence::Exact,
                        authority_widening: false,
                        requires_human: false,
                        edits: vec![Edit {
                            file: span.file,
                            start_byte: span.start,
                            end_byte: span.start,
                            insert: "consume ".into(),
                        }],
                        reason: None,
                    });
                }
                self.diags.push(d);
            }
            K::Unknown => {
                self.diags.push(
                    Diagnostic::error(
                        "DL1601",
                        "this value's sendability could not be determined — a boundary guarantee is never guessed; annotate the value `iso`, `val`, or `tag`",
                    )
                    .with_span(span, "undecidable sendability"),
                );
            }
            K::Known(kk) | K::Unaliased(kk) => {
                self.diags.push(
                    Diagnostic::error(
                        "DL1601",
                        format!(
                            "a `{}` value cannot cross this actor boundary as `{}` — only `iso` (consumed), `val` (deeply immutable), or `tag` (opaque identity) travel",
                            kk.name(),
                            dest.name()
                        ),
                    )
                    .with_span(span, "not sendable"),
                );
            }
            K::Fresh { .. } => {
                self.diags.push(
                    Diagnostic::error(
                        "DL1601",
                        "this fresh value's contents are not sendable — something aliased and mutable rides along",
                    )
                    .with_span(span, "contents not sendable"),
                );
            }
        }
    }

    /// Parameter destination rcaps for a boundary member (`Actor.member`): written rcap or
    /// the default of the settled signature type, positionally.
    fn boundary_dests(&self, actor: &str, member: &str, params: &[Param]) -> Vec<Option<Rcap>> {
        let key = format!("{actor}.{member}");
        let sig: Vec<Type> = match self.fn_types.get(&key) {
            Some(Type::Fn { params, .. }) => params.clone(),
            _ => Vec::new(),
        };
        params
            .iter()
            .enumerate()
            .map(|(i, p)| p.ty.written_rcap().or_else(|| sig.get(i).and_then(|t| self.default_of(t))))
            .collect()
    }

    /// The rcap + type of an lvalue path (viewpoint-adapting through each field hop).
    fn resolve_lvalue(&mut self, lv: &LValue) -> (K, Option<Type>) {
        match lv {
            LValue::Var(name) => {
                let rcap = self.use_binding(&name.name, name.span, UseKind::Read);
                let ty = self.lookup(&name.name).and_then(|b| b.ty.clone());
                (rcap.map(K::Known).unwrap_or(K::Unknown), ty)
            }
            LValue::Field(base, fname) => {
                let (bk, bty) = self.resolve_lvalue(base);
                let info = bty.as_ref().and_then(|t| self.field_info(t, &fname.name));
                let k = match (bk, &info) {
                    (K::Known(o) | K::Unaliased(o), Some((f_rcap, _))) => match viewpoint(o, *f_rcap) {
                        Some(v) => K::Known(v),
                        None => {
                            self.diags.push(
                                Diagnostic::error(
                                    "DL1604",
                                    "no field access through a `tag` receiver — tag is identity/send only",
                                )
                                .with_span(lv.span(), "field access refused"),
                            );
                            K::Unknown
                        }
                    },
                    (K::Fresh { natural, .. }, Some((f_rcap, _))) => {
                        viewpoint(natural, *f_rcap).map(K::Known).unwrap_or(K::Unknown)
                    }
                    _ => K::Unknown,
                };
                (k, info.and_then(|(_, t)| t))
            }
            LValue::Index(base, _) => {
                let (bk, bty) = self.resolve_lvalue(base);
                let elem = match bty {
                    Some(Type::List(e)) => Some((*e).clone()),
                    _ => None,
                };
                let k = match (bk, &elem) {
                    (K::Known(o) | K::Unaliased(o), Some(et)) => {
                        self.default_of(et).and_then(|f| viewpoint(o, f)).map(K::Known).unwrap_or(K::Unknown)
                    }
                    _ => K::Unknown,
                };
                (k, elem)
            }
        }
    }

    /// Field lookup on a record or actor type: (declared-or-default rcap, field type if
    /// resolvable).
    fn field_info(&self, recv: &Type, fname: &str) -> Option<(Rcap, Option<Type>)> {
        let te = match recv {
            Type::Record(id, _) => {
                let td = self.table.type_def(*id);
                let TypeDefKind::Record(fields) = &td.kind else { return None };
                fields.iter().find(|(n, _)| n == fname).map(|(_, t)| t)?
            }
            Type::Actor(name, _) => {
                let adef = self.table.actors.get(name)?;
                adef.fields.iter().find(|(n, _, _)| n == fname).map(|(_, t, _)| t)?
            }
            _ => return None,
        };
        let fty = lower_shallow(te, self.table);
        let rcap = te.written_rcap().or_else(|| fty.as_ref().and_then(|t| self.default_of(t)));
        Some((rcap?, fty))
    }

    // ----- expressions ------------------------------------------------------

    fn walk_expr(&mut self, e: &Expr) -> K {
        match e {
            Expr::Lit { .. } => K::Known(Rcap::Val),
            Expr::Var { path, span, .. } => {
                if path.segs.len() == 1 {
                    let name = &path.segs[0].name;
                    if self.lookup(name).is_some() {
                        return self.use_binding(name, *span, UseKind::Read).map(K::Known).unwrap_or(K::Unknown);
                    }
                    // A nullary constructor (`None`, `Red`) — the type checker's next resolution after a local — has its
                    // type's default capability, as a constructor called with fields (`Some(2)`) has (RCAP-CTOR-1).
                    if name == "None" || self.table.variant_ctor(name).is_some_and(|(_, fields)| fields.is_empty()) {
                        return self.default_k(e);
                    }
                    // A top-level fn used as a value captures nothing — a `val` closure.
                    if self.table.fns.contains_key(name) {
                        return K::Known(Rcap::Val);
                    }
                    // Module consts are pure values (§5.5).
                    if self.table.consts.contains_key(name) {
                        return K::Known(Rcap::Val);
                    }
                }
                K::Unknown
            }
            Expr::List { items, .. } => {
                let ks: Vec<K> = items.iter().map(|i| self.walk_expr(i)).collect();
                let spans: Vec<Span> = items.iter().map(|i| i.span()).collect();
                for (i, item) in items.iter().enumerate() {
                    self.escape_arg(item);
                    let _ = (i, &ks);
                }
                fresh_composite(&ks, &spans)
            }
            Expr::Record { path, fields, span, .. } => {
                let mut ks = Vec::new();
                let mut fspans: Vec<Span> = Vec::new();
                for (fname, fe) in fields {
                    let k = self.walk_expr(fe);
                    self.escape_arg(fe);
                    // Field-declared rcap constrains the literal, too.
                    if let Some(ty) = self.node_types.get(&e.id()) {
                        if let Some((f_rcap, _)) = self.field_info(ty, &fname.name) {
                            // Only enforce explicit written demands here; defaulted field
                            // rcaps are satisfied by the lift rules on the whole literal.
                            if self.written_field_rcap(ty, &fname.name).is_some() {
                                self.check_storable(k, f_rcap, *span, &format!("field `{}`", fname.name), true);
                            }
                        }
                    }
                    ks.push(k);
                    fspans.push(fe.span());
                }
                let _ = path;
                fresh_composite(&ks, &fspans)
            }
            Expr::Call { callee, args, .. } => {
                self.walk_expr(callee);
                // Free BUILTINS have known retention behavior (they are the prelude, §11):
                // `push(list, v)` mutates its first argument in place — the write rule, not
                // an escape — and stores the second; the pure ones retain nothing at all.
                if let Expr::Var { path, .. } = &**callee {
                    if path.segs.len() == 1 && !self.table.fns.contains_key(&path.segs[0].name) {
                        match path.segs[0].name.as_str() {
                            "push" => {
                                if let Some(recv) = args.first() {
                                    let rk = self.walk_expr(recv);
                                    if matches!(self.node_types.get(&recv.id()), Some(Type::List(_))) {
                                        self.require_writable_receiver(
                                            rk,
                                            recv.span(),
                                            "list element (push)",
                                            self.lift_of_expr(recv),
                                        );
                                    }
                                }
                                for a in args.iter().skip(1) {
                                    self.walk_expr(a);
                                    self.escape_arg(a);
                                }
                                return K::Known(Rcap::Val);
                            }
                            // `Map()` is a CONSTRUCTOR, so it evaluates to a fresh, unaliased
                            // composite — exactly like a list or record literal (D62). Without this
                            // it fell to `default_k`, which reports the TYPE's default rcap: `val`
                            // for a map of val-defaulting components. The result was that
                            // `let m = Map()` followed by `m.insert(k, v)` was DL1604 — a map you
                            // could create and never fill, which is the four-spellings-of-one-program
                            // shape D62 was written about.
                            "Map" => {
                                for a in args {
                                    self.walk_expr(a);
                                }
                                return fresh_composite(&[], &[]);
                            }
                            "str" | "len" | "int" | "float" | "parse_int" | "parse_float" | "range" => {
                                for a in args {
                                    self.walk_expr(a);
                                }
                                return self.default_k(e);
                            }
                            _ => {}
                        }
                    }
                }
                // The captured `fresh_lift` is read BEFORE `escape_arg` clears it. Passing an argument
                // IS an escape, so by the time the storability check below runs the binding no longer
                // remembers it was a fresh literal — which is why C64's lift has to be captured here
                // rather than looked up later.
                let arg_ks: Vec<(K, Option<(bool, bool)>)> = args
                    .iter()
                    .map(|a| {
                        let k = self.walk_expr(a);
                        let lift = self.fresh_lift_of(a);
                        self.escape_arg(a);
                        (k, lift)
                    })
                    .collect();
                if let Expr::Var { path, .. } = &**callee {
                    if path.segs.len() == 1 {
                        if let Some(sig) = self.table.fns.get(&path.segs[0].name).cloned() {
                            // Argument storability against each parameter's rcap — a `val`
                            // parameter fed an aliased `ref` would let the callee treat (and
                            // later SEND) shared mutable state as immutable. Undeterminable
                            // parameter rcaps (generics) skip the check; the send sites that
                            // could exploit them are themselves fail-closed.
                            let sig_tys: Vec<Type> = match self.fn_types.get(&path.segs[0].name) {
                                Some(Type::Fn { params, .. }) => params.clone(),
                                _ => Vec::new(),
                            };
                            for (i, p) in sig.params.iter().enumerate() {
                                let dest = p.ty.written_rcap().or_else(|| sig_tys.get(i).and_then(|t| self.default_of(t)));
                                if let (Some(d), Some((k, lift)), Some(a)) = (dest, arg_ks.get(i), args.get(i)) {
                                    let k = self.lift_fresh_arg(a, d, *k, *lift, &path.segs[0].name, &p.name.name);
                                    self.check_storable(
                                        k,
                                        d,
                                        a.span(),
                                        &format!("argument `{}`", p.name.name),
                                        p.ty.written_rcap().is_some(),
                                    );
                                }
                            }
                            // A call returning a WRITTEN unique rcap hands it over unaliased
                            // (the callee proved it at its own return).
                            if let Some(w) = sig.ret.as_ref().and_then(|r| r.written_rcap()) {
                                return match w {
                                    Rcap::Iso | Rcap::Trn => K::Unaliased(w),
                                    other => K::Known(other),
                                };
                            }
                        }
                    }
                }
                // RET-RCAP-1: a function VALUE's type carries no parameter's capability, so nothing here held a `ref`
                // argument to what the function may do with it, its handing it back included. The result is then no
                // `val` this pass can vouch for: undetermined, so a write, a send and a written `val` refuse it.
                let through_a_value = match &**callee {
                    Expr::Var { path, .. } => {
                        let name = &path.segs[0].name;
                        path.segs.len() == 1 && (self.lookup(name).is_some() || self.table.consts.contains_key(name))
                    }
                    _ => true,
                };
                // A `box` is a view of what someone else may write, and a fresh list can hold a `ref`; a function given as
                // an argument is `box` by default and is nothing to write.
                let writable = |k: &K, t: Option<&Type>| match k {
                    K::Known(Rcap::Box_) => !matches!(t, Some(Type::Fn { .. })),
                    k => {
                        matches!(
                            k,
                            K::Known(Rcap::Ref | Rcap::Trn | Rcap::Iso)
                                | K::Unaliased(Rcap::Ref)
                                | K::Fresh { writable: true, .. }
                        )
                    }
                };
                if through_a_value
                    && args.iter().zip(&arg_ks).any(|(a, (k, _))| {
                        let t = self.node_types.get(&a.id());
                        writable(k, t) && !t.is_some_and(has_no_write_surface)
                    })
                    && !self.node_types.get(&e.id()).is_some_and(has_no_write_surface)
                {
                    return K::Unknown;
                }
                self.default_k(e)
            }
            Expr::Method { recv, name, args, span, .. } => {
                let rk = self.walk_expr(recv);
                let arg_ks: Vec<K> = args
                    .iter()
                    .map(|a| {
                        let k = self.walk_expr(a);
                        self.escape_arg(a);
                        k
                    })
                    .collect();
                // Mutating methods require a writable receiver (the write rule). The set lives in
                // `MUTATING_LIST_METHODS` rather than in this condition, because a mutator that
                // forgot to register would be a SILENT hole in `val` — the write allowed through a
                // deeply-immutable reference with nothing saying so. P3 added `pop`, which is how
                // this stopped being "the one mutating method the stdlib has".
                let recv_ty = self.node_types.get(&recv.id());
                if crate::prim_table::MUTATING_LIST_METHODS.contains(&name.name.as_str())
                    && matches!(recv_ty, Some(Type::List(_)))
                {
                    let what = format!("list element ({})", name.name);
                    self.require_writable_receiver(rk, *span, &what, self.lift_of_expr(recv));
                }
                // The same rule for a `Map`. Stated as its own condition rather than folded into the
                // one above because the receiver TYPE is part of the rule: `insert` on a record field
                // named `insert` is not a map write, and a condition that only looked at the method
                // name would say it was.
                if crate::prim_table::MUTATING_MAP_METHODS.contains(&name.name.as_str())
                    && matches!(recv_ty, Some(Type::Map(_, _)))
                {
                    let what = format!("map entry ({})", name.name);
                    self.require_writable_receiver(rk, *span, &what, self.lift_of_expr(recv));
                }
                // T-Send argument sendability (7f, spec §4): everything crossing an actor
                // boundary must ARRIVE at the parameter's rcap, and an unconsumed iso gets
                // DL1601 with the EXACT `consume` repair.
                if let Some(Type::Actor(aname, _)) = recv_ty {
                    let aname = aname.clone();
                    let beh_params =
                        self.table.actors.get(&aname).and_then(|adef| adef.behavior(&name.name)).map(|b| b.params.clone());
                    if let Some(params) = beh_params {
                        let dests = self.boundary_dests(&aname, &name.name, &params);
                        for ((a, k), dest) in args.iter().zip(&arg_ks).zip(dests) {
                            self.check_send_arg(*k, dest, a);
                        }
                    }
                }
                // SECRET-KEEP-1 (D-V2-250): the function is handed the PLAINTEXT, and an empty row says only that it performs no
                // effect. One that writes to something it captured kept a copy: `k.map(fn(x: Str) -> Str { push(seen, x); x })`,
                // and `seen` was printed by a program whose report named no `Declassify`. A `val` function writes nothing.
                if matches!(recv_ty, Some(Type::Secret(_))) && name.name == "map" {
                    let keeps = |k: &K| !matches!(k, K::Known(Rcap::Val) | K::Unaliased(Rcap::Val));
                    if let (Some(a), Some(true)) = (args.first(), arg_ks.first().map(keeps)) {
                        self.diags.push(
                            Diagnostic::error(
                                "DL0603",
                                "`Secret.map` hands its function the secret, and this one may keep it: it writes to something \
                                 outside itself, or nothing here says that it does not",
                            )
                            .with_span(
                                a.span(),
                                "let it capture only what does not change (`let xs: val List[Int] = …`), assign no name from outside \
                                 it, and write a parameter that is passed on as `val fn(Str) -> Str`",
                            ),
                        );
                    }
                }
                // T-SyncMethod (7e): an actor's `fn` method is callable only from `self` —
                // `self` is the ONLY `ref` to an actor; every outsider holds `tag`, and tag
                // denies synchronous access. Messages are the only cross-actor interface.
                if let Some(Type::Actor(aname, _)) = recv_ty {
                    if let Some(adef) = self.table.actors.get(aname) {
                        if adef.sync_fn(&name.name).is_some() && !matches!(rk, K::Known(Rcap::Ref) | K::Unaliased(Rcap::Ref)) {
                            self.diags.push(
                                Diagnostic::error(
                                    "DL1604",
                                    format!(
                                        "`{}.{}` is a synchronous method, callable only from `self` — an actor reference is `tag`, and messages are the only cross-actor interface",
                                        aname, name.name
                                    ),
                                )
                                .with_span(*span, "send a message (`be` behavior) instead"),
                            );
                        }
                    }
                }
                self.default_k(e)
            }
            Expr::Field { recv, name, span, .. } => {
                let rk = self.walk_expr(recv);
                let recv_ty = self.node_types.get(&recv.id()).cloned();
                // An actor's fields are its own, read through `self`, its one `ref` (ACTOR-FIELD-1, D-V2-250): of a generic
                // one, whose field's type is not known here, the read was let through and stopped as a compiler-bug fault.
                if matches!(recv_ty, Some(Type::Actor(..))) && rk != K::Known(Rcap::Ref) {
                    self.diags.push(
                        Diagnostic::error("DL1604", "no field access through a `tag` receiver — tag is identity/send only")
                            .with_span(*span, "field access refused"),
                    );
                    return K::Unknown;
                }
                match (rk, recv_ty.as_ref().and_then(|t| self.field_info(t, &name.name))) {
                    (K::Known(o) | K::Unaliased(o), Some((f, _))) => match viewpoint(o, f) {
                        Some(v) => K::Known(v),
                        None => {
                            self.diags.push(
                                Diagnostic::error(
                                    "DL1604",
                                    "no field access through a `tag` receiver — tag is identity/send only",
                                )
                                .with_span(*span, "field access refused"),
                            );
                            K::Unknown
                        }
                    },
                    (K::Fresh { natural, .. }, Some((f, _))) => viewpoint(natural, f).map(K::Known).unwrap_or(K::Unknown),
                    _ => K::Unknown,
                }
            }
            Expr::Index { recv, index, .. } => {
                let rk = self.walk_expr(recv);
                self.walk_expr(index);
                let elem = match self.node_types.get(&recv.id()) {
                    Some(Type::List(e)) => Some((**e).clone()),
                    _ => None,
                };
                match (rk, elem) {
                    (K::Known(o) | K::Unaliased(o), Some(et)) => {
                        self.default_of(&et).and_then(|f| viewpoint(o, f)).map(K::Known).unwrap_or(K::Unknown)
                    }
                    _ => K::Unknown,
                }
            }
            Expr::Unary { operand, .. } => {
                self.walk_expr(operand);
                K::Known(Rcap::Val)
            }
            // RW 2.36: a range is the prelude's `range(lo, hi)` written as an operator, and its list is judged as that
            // call's is (its type's default), not as an arithmetic result's `val`.
            Expr::Binary { op: BinOp::Range | BinOp::RangeInclusive, lhs, rhs, .. } => {
                self.walk_expr(lhs);
                self.walk_expr(rhs);
                self.default_k(e)
            }
            Expr::Binary { lhs, rhs, .. } => {
                self.walk_expr(lhs);
                self.walk_expr(rhs);
                K::Known(Rcap::Val)
            }
            Expr::If { cond, then_, else_, .. } => {
                self.walk_expr(cond);
                // Branch-sensitive consume states: consumed on EITHER branch ⇒ dead after.
                let pre = self.consumed_snapshot();
                let a = self.walk_block_value(then_);
                let after_then = self.consumed_snapshot();
                self.consumed_restore(&pre);
                let b = match else_ {
                    Some(e2) => self.walk_expr(e2),
                    None => K::Known(Rcap::Val),
                };
                self.consumed_join(&after_then);
                self.join_arms(&[a, b], e)
            }
            Expr::Match { scrutinee, arms, .. } => {
                self.walk_expr(scrutinee);
                let pre = self.consumed_snapshot();
                let mut arm_states = Vec::new();
                let mut out: Vec<K> = Vec::new();
                for arm in arms {
                    self.consumed_restore(&pre);
                    self.push_scope();
                    let scrut_ty = self.node_types.get(&scrutinee.id()).cloned();
                    self.bind_pattern(&arm.pattern, scrut_ty.as_ref());
                    let k = self.walk_expr(&arm.body);
                    self.pop_scope();
                    arm_states.push(self.consumed_snapshot());
                    out.push(k);
                }
                self.consumed_restore(&pre);
                for st in &arm_states {
                    self.consumed_join(st);
                }
                self.join_arms(&out, e)
            }
            Expr::Lambda { params, ret, body, .. } => {
                // Closure rcap inference (spec §3): all captures val/tag ⇒ val (sendable);
                // otherwise ref. Captures are free variables resolved in the enclosing env.
                let mut bound: HashSet<String> = params.iter().map(|p| p.name.name.clone()).collect();
                let mut captured: Vec<String> = Vec::new();
                free_vars_block(body, &mut bound, &mut captured);
                let mut all_immutable = true;
                for c in &captured {
                    match self.lookup(c).and_then(|b| b.rcap) {
                        Some(Rcap::Val) | Some(Rcap::Tag) => {}
                        Some(_) => all_immutable = false,
                        // Unresolved in the env: a module fn/const (val) or unknown — a
                        // sendability claim must not rest on a capture we cannot see, unless
                        // it is a known top-level item.
                        None => {
                            // A builtin (`len`, `push`) and a constructor hold nothing either.
                            let named = self.table.fns.contains_key(c)
                                || self.table.consts.contains_key(c)
                                || crate::check::PRELUDE_BUILTINS.contains(&c.as_str())
                                || self.table.declares_ctor(c);
                            if !named {
                                all_immutable = false;
                            }
                        }
                    }
                    self.mark_escaped(c);
                }
                // Walk the body for rule violations inside (captures already marked). The
                // capture boundary makes `consume` of a capture refusable (a closure may run
                // any number of times), while the enclosing recover boundary — if any —
                // still applies to reads that reach past it.
                let saved_cb = self.capture_boundary;
                let own = self.scopes.len();
                self.capture_boundary = Some(own);
                let assigned_outside = std::mem::replace(&mut self.assigned_at, usize::MAX);
                self.push_scope();
                let param_types = match self.node_types.get(&e.id()) {
                    Some(Type::Fn { params, .. }) => params.clone(),
                    _ => Vec::new(),
                };
                for (i, p) in params.iter().enumerate() {
                    // An `Int`, a `Str` or a handle has nothing to write, so it is `val` however it came (RW 2.47's fact
                    // about every such value). Any other parameter stays undetermined unless it says: a function value's
                    // type carries no capability, so no caller was held to one.
                    let plain = param_types.get(i).is_some_and(has_no_write_surface).then_some(Rcap::Val);
                    // Nor does `val` written for a FUNCTION say it here: no caller of a function value was held to it (RW 2.56),
                    // and `val` is what vouches that a function keeps nothing of a secret (SECRET-KEEP-1).
                    let vouched = !matches!(param_types.get(i), Some(Type::Fn { .. }));
                    let rcap = p.ty.written_rcap().filter(|_| vouched).or(plain);
                    self.bind(
                        &p.name.name,
                        Binding { rcap, ty: None, fresh_lift: None, consumed: None, rcap_written: false, why_val: None },
                    );
                }
                // RET-RCAP-1: what a lambda gives back is held to its result type, as a function's result is.
                let written = ret.as_ref().and_then(|r| r.written_rcap());
                let dest = written
                    .or_else(|| match self.node_types.get(&e.id()) {
                        Some(Type::Fn { ret, .. }) => self.default_of(ret),
                        _ => None,
                    })
                    .map(|rcap| RetDest { rcap, written: written.is_some(), lambda: true });
                let outer = std::mem::replace(&mut self.ret_dest, dest);
                self.walk_block_with_tail(body, dest, true);
                self.ret_dest = outer;
                self.pop_scope();
                self.capture_boundary = saved_cb;
                let keeps_nothing = self.assigned_at >= own;
                self.assigned_at = self.assigned_at.min(assigned_outside);
                K::Known(if all_immutable && keeps_nothing { Rcap::Val } else { Rcap::Ref })
            }
            Expr::Try { inner, .. } => {
                self.walk_expr(inner);
                self.default_k(e)
            }
            Expr::Block(b) => self.walk_block_value(b),
            // T-Consume (spec §3): yields the binding's FULL rcap, unaliased, and kills the
            // binding — flow-sensitively, through the centralized use path.
            Expr::Consume { name, span, .. } => {
                self.use_binding(&name.name, *span, UseKind::Consume).map(K::Unaliased).unwrap_or(K::Unknown)
            }
            // T-Recover (spec §3): the body checks under the boundary restriction — only
            // val/tag (or consumed iso) outer bindings are visible (DL1605 via use_binding) —
            // and the result lifts to the target: full κ, unaliased.
            Expr::Recover { target, body, .. } => {
                let saved = self.recover_boundary;
                self.recover_boundary = Some(self.scopes.len());
                let k = self.walk_block_value(body);
                self.recover_boundary = saved;
                // A function that writes what it captured writes it whatever it is called, and whatever holds it: nothing makes it
                // `val`.
                if self.node_types.get(&e.id()).is_some_and(|t| holds_fn(t, self.table)) && !proven_val(k) {
                    return K::Unknown;
                }
                // Nor does it make its own what others already hold: `recover { K }` of a constant, or of a `val` binding, was an
                // `iso`, and what was written through it was read through the `val` (RECOVER-VAL-1, D-V2-256).
                let scalar =
                    matches!(self.node_types.get(&e.id()), Some(Type::Int | Type::Float | Type::Bool | Type::Str | Type::Unit));
                if let (
                    false,
                    K::Known(shared @ (Rcap::Val | Rcap::Tag | Rcap::Box_))
                    | K::Unaliased(shared @ (Rcap::Val | Rcap::Tag | Rcap::Box_)),
                ) = (scalar, k)
                {
                    return K::Known(shared);
                }
                K::Unaliased(target.unwrap_or(Rcap::Iso))
            }
            // T-Spawn (7f): construction is a send to the new actor — constructor arguments
            // cross the boundary and get the same sendability rule as behavior sends.
            Expr::Spawn { actor, args, .. } => {
                let arg_ks: Vec<K> = args
                    .iter()
                    .map(|a| {
                        let k = self.walk_expr(a);
                        self.escape_arg(a);
                        k
                    })
                    .collect();
                let aname = actor.segs.last().map(|s| s.name.clone()).unwrap_or_default();
                let ctor_params = self.table.actors.get(&aname).map(|adef| adef.ctor_params.clone());
                if let Some(params) = ctor_params {
                    let dests = self.boundary_dests(&aname, "new", &params);
                    for ((a, k), dest) in args.iter().zip(&arg_ks).zip(dests) {
                        self.check_send_arg(*k, dest, a);
                    }
                }
                K::Known(Rcap::Tag)
            }
        }
    }

    fn walk_block_value(&mut self, b: &Block) -> K {
        self.push_scope();
        let n = b.stmts.len();
        let mut out = K::Known(Rcap::Val);
        for (i, stmt) in b.stmts.iter().enumerate() {
            if i + 1 == n {
                if let Stmt::Expr(e) = stmt {
                    out = self.walk_expr(e);
                    // A local of THIS block that still holds its own fresh value, never shared, is the value's only name,
                    // and that name ends here: what leaves is fresh, as a list literal in its place would be.
                    if let (Expr::Var { path, .. }, Some(scope)) = (e, self.scopes.last()) {
                        let own = path.segs.first().filter(|_| path.segs.len() == 1).and_then(|s| scope.get(&s.name));
                        if let Some((lift_val, lift_iso)) = own.and_then(|b| b.fresh_lift) {
                            out = K::Fresh { natural: Rcap::Ref, lift_val, lift_iso, blame: None, writable: !lift_val };
                        }
                    }
                    continue;
                }
            }
            self.walk_stmt(stmt);
        }
        self.pop_scope();
        out
    }

    /// Pattern-bound names (documented at module top). `ty` is the type the pattern matches, where it is known: the
    /// scrutinee's checked type, then each variant field's. A name bound to a value with no write surface at all, an
    /// `Int`, a `Str`, a handle (`has_no_write_surface`), is `val`: that is a fact about every such value, however
    /// the program came by it. Any other pattern-bound name stays undetermined, so a write through it is refused and a
    /// send of it fails closed; giving a record or a list its type's default here is RW 2.45's decision, not this.
    /// RW 2.47: `Some(v) => { p.x = v }`, an `Int` stored in an `Int` field, was DL1603 "undetermined".
    fn bind_pattern(&mut self, p: &Pattern, ty: Option<&Type>) {
        match p {
            Pattern::Bind(id) => {
                let plain = ty.filter(|t| has_no_write_surface(t)).cloned();
                let rcap = plain.as_ref().map(|_| Rcap::Val);
                self.bind(
                    &id.name,
                    Binding { rcap, ty: plain, fresh_lift: None, consumed: None, rcap_written: false, why_val: None },
                );
            }
            Pattern::Variant { path, fields, .. } => {
                let name = path.segs.last().map(|s| s.name.as_str()).unwrap_or_default();
                let field_types: Vec<Option<Type>> = match ty {
                    Some(Type::Option(t)) if name == "Some" => vec![Some((**t).clone())],
                    Some(Type::Result(o, _)) if name == "Ok" => vec![Some((**o).clone())],
                    Some(Type::Result(_, e)) if name == "Err" => vec![Some((**e).clone())],
                    Some(Type::Sum(id, _)) => match &self.table.type_def(*id).kind {
                        TypeDefKind::Sum(variants) => variants
                            .iter()
                            .find(|(v, _)| v == name)
                            .map(|(_, ts)| ts.iter().map(|te| lower_shallow(te, self.table)).collect())
                            .unwrap_or_default(),
                        _ => Vec::new(),
                    },
                    _ => Vec::new(),
                };
                for (i, f) in fields.iter().enumerate() {
                    let fty = field_types.get(i).cloned().flatten();
                    self.bind_pattern(f, fty.as_ref());
                }
            }
            Pattern::Wildcard(_) | Pattern::Lit(_, _) => {}
        }
    }

    /// Passing a named binding anywhere it may be retained ends its fresh-unescaped life — through an `if`, a `match` or a
    /// block that gives it too: `keep = if now { a } else { keep }` shares `a` as `keep = a` does.
    fn escape_arg(&mut self, e: &Expr) {
        match e {
            Expr::Var { path, .. } if path.segs.len() == 1 => self.mark_escaped(&path.segs[0].name),
            Expr::If { then_, else_, .. } => {
                self.escape_tail(then_);
                if let Some(e) = else_ {
                    self.escape_arg(e);
                }
            }
            Expr::Match { arms, .. } => arms.iter().for_each(|a| self.escape_arg(&a.body)),
            Expr::Block(b) => self.escape_tail(b),
            _ => {}
        }
    }

    /// [`Pass::escape_arg`] of what a block gives, unless that is a local of its own.
    fn escape_tail(&mut self, b: &Block) {
        let Some(Stmt::Expr(e)) = b.stmts.last() else { return };
        let own = |n: &str| b.stmts.iter().any(|s| matches!(s, Stmt::Let { name, .. } if name.name == n));
        if !matches!(e, Expr::Var { path, .. } if path.segs.len() == 1 && own(&path.segs[0].name)) {
            self.escape_arg(e);
        }
    }

    /// What an `if` or a `match` gives, from what its arms do. Arms that agree give that. Where they differ the type's
    /// default stood for all of them, so `if c { a } else { [2] }` was a `val` though `a` is a `ref` the caller still
    /// writes through (RET-RCAP-1). One writable arm now makes the whole a `ref` when the others could be one, and
    /// undetermined when they could not.
    fn join_arms(&self, arms: &[K], e: &Expr) -> K {
        let agreed = arms.first().copied().filter(|a| arms.iter().all(|k| k == a) && *a != K::Unknown);
        if let Some(k) = agreed {
            return k;
        }
        let writable =
            |k: &K| matches!(k, K::Known(Rcap::Ref | Rcap::Trn) | K::Unaliased(Rcap::Ref) | K::Fresh { writable: true, .. });
        if !arms.iter().any(writable) || self.node_types.get(&e.id()).is_some_and(has_no_write_surface) {
            return self.default_k(e);
        }
        if arms.iter().all(|k| writable(k) || matches!(k, K::Fresh { .. })) {
            K::Known(Rcap::Ref)
        } else {
            K::Unknown
        }
    }

    fn default_k(&self, e: &Expr) -> K {
        self.node_types.get(&e.id()).and_then(|t| self.default_of(t)).map(K::Known).unwrap_or(K::Unknown)
    }

    fn written_field_rcap(&self, recv: &Type, fname: &str) -> Option<Rcap> {
        let Type::Record(id, _) = recv else { return None };
        let TypeDefKind::Record(fields) = &self.table.type_def(*id).kind else { return None };
        fields.iter().find(|(n, _)| n == fname).and_then(|(_, te)| te.written_rcap())
    }
}

/// The K of a freshly built composite from its element Ks: `ref`-born; liftable to `val` iff
/// every element may live under deep immutability; liftable to `iso` iff every element is
/// sendable-or-unique (nothing aliased and mutable rides along).
///
/// `spans` is positionally aligned with `elems` and only used to BLAME the first element that
/// forbids the `val` lift, so the refusal can point at it (NE-02).
fn fresh_composite(elems: &[K], spans: &[Span]) -> K {
    let mut lift_val = true;
    let mut lift_iso = true;
    let mut blame: Option<Span> = None;
    for (i, k) in elems.iter().enumerate() {
        let was = lift_val;
        let note = |lift_val: bool, blame: &mut Option<Span>| {
            if was && !lift_val && blame.is_none() {
                *blame = spans.get(i).copied();
            }
        };
        match k {
            K::Known(kk) => {
                if !subcap(alias(*kk), Rcap::Val) {
                    lift_val = false;
                }
                if !sendable(alias(*kk)) {
                    lift_iso = false;
                }
            }
            K::Unaliased(kk) => {
                if !subcap(*kk, Rcap::Val) {
                    lift_val = false;
                }
                if !sendable(*kk) {
                    lift_iso = false;
                }
            }
            K::Fresh { lift_val: lv, lift_iso: li, .. } => {
                lift_val &= lv;
                lift_iso &= li;
            }
            K::Unknown => {
                lift_val = false;
                lift_iso = false;
            }
        }
        note(lift_val, &mut blame);
    }
    let writable = elems.iter().any(|k| match k {
        K::Known(kk) => !subcap(alias(*kk), Rcap::Val),
        K::Unaliased(kk) => !subcap(*kk, Rcap::Val),
        K::Fresh { writable, .. } => *writable,
        K::Unknown => false,
    });
    K::Fresh { natural: Rcap::Ref, lift_val, lift_iso, blame, writable }
}

/// Component types of a user type for the default-rcap rule (records: field types; sums: all
/// variant field types), resolved SHALLOWLY — generics unsubstituted resolve to `None`, which
/// the default rule treats as undeterminable (fail closed).
/// RW 2.47: a type none of whose values can be written, by anyone, through any reference: plain data and the
/// unforgeable handles (`rcaps::default_rcap`'s unconditional `val`s). A value of such a type is `val` however it was
/// obtained. A composite (a record, a list, an `Option`) is not here: its default may be `val` while the value bound is a
/// `ref` someone else writes.
fn has_no_write_surface(t: &Type) -> bool {
    matches!(
        t,
        Type::Int
            | Type::Float
            | Type::Bool
            | Type::Str
            | Type::Unit
            | Type::Cap(_)
            | Type::Secret(_)
            | Type::Plugin(_)
            | Type::Root
            | Type::Foreign(_)
            | Type::Verified
            | Type::Contained
    )
}

/// Is a value of this capability a `val` by what it is made of, not only by a name given to it?
fn proven_val(k: K) -> bool {
    matches!(k, K::Known(Rcap::Val) | K::Unaliased(Rcap::Val) | K::Fresh { lift_val: true, .. })
}

/// Does a value of type `t` hold a function, itself or in anything in it?
fn holds_fn(t: &Type, table: &DeclTable) -> bool {
    fn written(t: &TypeExpr, within: TypeDefId, table: &DeclTable, seen: &mut HashSet<TypeDefId>) -> bool {
        match t {
            TypeExpr::Fn { .. } => true,
            TypeExpr::Rcap { inner, .. } => written(inner, within, table, seen),
            TypeExpr::Named { path, args, .. } => {
                let named = path.segs.last().and_then(|s| table.type_in(within, &s.name));
                args.iter().any(|a| written(a, within, table, seen)) || named.is_some_and(|id| declared(id, table, seen))
            }
        }
    }
    fn declared(id: TypeDefId, table: &DeclTable, seen: &mut HashSet<TypeDefId>) -> bool {
        seen.insert(id)
            && match &table.type_def(id).kind {
                TypeDefKind::Record(fields) => fields.iter().any(|(_, t)| written(t, id, table, seen)),
                TypeDefKind::Sum(variants) => variants.iter().flat_map(|(_, ts)| ts).any(|t| written(t, id, table, seen)),
                TypeDefKind::Alias(t) => written(t, id, table, seen),
            }
    }
    match t {
        Type::Fn { .. } => true,
        Type::List(a) | Type::Option(a) | Type::Secret(a) | Type::Plugin(a) => holds_fn(a, table),
        Type::Result(a, b) | Type::Map(a, b) => holds_fn(a, table) || holds_fn(b, table),
        Type::Record(id, args) | Type::Sum(id, args) => {
            args.iter().any(|a| holds_fn(a, table)) || declared(*id, table, &mut HashSet::new())
        }
        _ => false,
    }
}

/// What in a value of type `t` belongs to the thread that made it, in words.
///
/// What a record or a variant was DECLARED to hold is asked too: `Held(h)` of `type H = Held(mathlib) | No` checked, and the run
/// stopped at the boundary as a checker bug (PINNED-FIELD-1, D-V2-255).
fn pinned(t: &Type, table: &DeclTable, seen: &mut HashSet<TypeDefId>) -> Option<&'static str> {
    match t {
        Type::PyObj => Some("PyObj"),
        Type::Plugin(_) => Some("a plugin's handle"),
        Type::Foreign(_) | Type::ForeignPtr => Some("a foreign library's handle"),
        Type::List(a) | Type::Option(a) | Type::Secret(a) => pinned(a, table, seen),
        Type::Result(a, b) | Type::Map(a, b) => pinned(a, table, seen).or_else(|| pinned(b, table, seen)),
        Type::Actor(_, args) => args.iter().find_map(|a| pinned(a, table, seen)),
        Type::Record(id, args) | Type::Sum(id, args) => args.iter().find_map(|a| pinned(a, table, seen)).or_else(|| {
            if !seen.insert(*id) {
                return None;
            }
            // Part by part: one this pass cannot name does not hide the others.
            parts_of(table, *id).into_iter().filter_map(|te| lower_shallow(te, table)).find_map(|t| pinned(&t, table, seen))
        }),
        _ => None,
    }
}

pub(crate) fn components_of(table: &DeclTable, id: TypeDefId) -> Option<Vec<Type>> {
    parts_of(table, id).into_iter().map(|te| lower_shallow(te, table)).collect()
}

/// Every type written in the declaration of `id`.
fn parts_of(table: &DeclTable, id: TypeDefId) -> Vec<&TypeExpr> {
    match &table.type_def(id).kind {
        TypeDefKind::Record(fields) => fields.iter().map(|(_, t)| t).collect(),
        TypeDefKind::Sum(variants) => variants.iter().flat_map(|(_, ts)| ts.iter()).collect(),
        TypeDefKind::Alias(t) => vec![t],
    }
}

/// A small structural TypeExpr → Type lowering, deep enough for rcap defaults and field
/// chains. Deliberately partial: generics, row machinery, and anything ambiguous return
/// `None` (undeterminable — the pass fails closed where a rule needs the answer).
fn lower_shallow(te: &TypeExpr, table: &DeclTable) -> Option<Type> {
    match te {
        TypeExpr::Rcap { inner, .. } => lower_shallow(inner, table),
        TypeExpr::Fn { .. } => Some(Type::Fn { params: Vec::new(), ret: Box::new(Type::Unit), row: crate::ty::Row::pure() }),
        TypeExpr::Named { path, args, .. } => {
            if path.segs.len() != 1 {
                return None;
            }
            let name = path.segs[0].name.as_str();
            Some(match name {
                "Int" => Type::Int,
                "Float" => Type::Float,
                "Bool" => Type::Bool,
                "Str" => Type::Str,
                "Unit" => Type::Unit,
                "Root" => Type::Root,
                "ForeignPtr" => Type::ForeignPtr,
                "PyObj" => Type::PyObj,
                "List" => Type::List(Box::new(lower_shallow(args.first()?, table)?)),
                "Option" => Type::Option(Box::new(lower_shallow(args.first()?, table)?)),
                "Result" => {
                    Type::Result(Box::new(lower_shallow(args.first()?, table)?), Box::new(lower_shallow(args.get(1)?, table)?))
                }
                "Secret" => Type::Secret(Box::new(lower_shallow(args.first()?, table)?)),
                "Cap" => {
                    let arg = args.first()?;
                    let TypeExpr::Named { path, .. } = arg else { return None };
                    Type::Cap(crate::ty::ResourceKind::from_name(&path.segs.last()?.name)?)
                }
                _ => {
                    if table.foreigns.contains_key(name) {
                        Type::Foreign(name.to_string())
                    } else if let Some(adef) = table.actors.get(name) {
                        if !adef.generics.is_empty() {
                            return None; // unsubstituted generics: undeterminable
                        }
                        Type::Actor(name.to_string(), Vec::new())
                    } else {
                        let id = *table.type_ix.get(name)?;
                        let td = table.type_def(id);
                        if !td.generics.is_empty() {
                            return None; // unsubstituted generics: undeterminable
                        }
                        match td.kind {
                            TypeDefKind::Record(_) => Type::Record(id, Vec::new()),
                            TypeDefKind::Sum(_) => Type::Sum(id, Vec::new()),
                            TypeDefKind::Alias(ref t) => return lower_shallow(&t.clone(), table),
                        }
                    }
                }
            })
        }
    }
}

/// The names a closure's body reads from where it was made — its free variables, its parameters bound — each once, in the
/// order first read. The checker judges a closure sendable by these (`Expr::Lambda` above), and the runtime carries exactly
/// these across an actor boundary (CLOSURE-SEND-1), so what is judged and what is sent are one set.
pub fn closure_captures(params: &[String], body: &Block) -> Vec<String> {
    let mut bound: HashSet<String> = params.iter().cloned().collect();
    let mut out = Vec::new();
    free_vars_block(body, &mut bound, &mut out);
    let mut seen = HashSet::new();
    out.retain(|n| seen.insert(n.clone()));
    out
}

/// Free variables of a block: single-segment `Var`/`Consume` names not bound within.
fn free_vars_block(b: &Block, bound: &mut HashSet<String>, out: &mut Vec<String>) {
    let added: Vec<String> = Vec::new();
    let mut local_added = added;
    for stmt in &b.stmts {
        match stmt {
            Stmt::Let { name, value, .. } => {
                free_vars_expr(value, bound, out);
                if bound.insert(name.name.clone()) {
                    local_added.push(name.name.clone());
                }
            }
            Stmt::Assign { target, value, .. } => {
                free_vars_lvalue(target, bound, out);
                free_vars_expr(value, bound, out);
            }
            Stmt::While { cond, body, .. } => {
                free_vars_expr(cond, bound, out);
                free_vars_block(body, bound, out);
            }
            Stmt::For { var, iter, body, .. } => {
                free_vars_expr(iter, bound, out);
                // `var` is bound only within the body — scope it there, not for the rest of the
                // block the way a `let` binds.
                let added = bound.insert(var.name.clone());
                free_vars_block(body, bound, out);
                if added {
                    bound.remove(&var.name);
                }
            }
            Stmt::Break { .. } | Stmt::Continue { .. } => {}
            Stmt::Return { value, .. } => {
                if let Some(v) = value {
                    free_vars_expr(v, bound, out);
                }
            }
            Stmt::Expr(e) => free_vars_expr(e, bound, out),
        }
    }
    for name in local_added {
        bound.remove(&name);
    }
}

fn free_vars_lvalue(lv: &LValue, bound: &mut HashSet<String>, out: &mut Vec<String>) {
    match lv {
        LValue::Var(id) => {
            if !bound.contains(&id.name) {
                out.push(id.name.clone());
            }
        }
        LValue::Field(base, _) => free_vars_lvalue(base, bound, out),
        LValue::Index(base, idx) => {
            free_vars_lvalue(base, bound, out);
            free_vars_expr(idx, bound, out);
        }
    }
}

fn free_vars_expr(e: &Expr, bound: &mut HashSet<String>, out: &mut Vec<String>) {
    match e {
        Expr::Var { path, .. } => {
            if path.segs.len() == 1 && !bound.contains(&path.segs[0].name) {
                out.push(path.segs[0].name.clone());
            }
        }
        Expr::Consume { name, .. } => {
            if !bound.contains(&name.name) {
                out.push(name.name.clone());
            }
        }
        Expr::Lit { .. } => {}
        Expr::List { items, .. } => items.iter().for_each(|i| free_vars_expr(i, bound, out)),
        Expr::Record { fields, .. } => fields.iter().for_each(|(_, v)| free_vars_expr(v, bound, out)),
        Expr::Call { callee, args, .. } => {
            free_vars_expr(callee, bound, out);
            args.iter().for_each(|a| free_vars_expr(a, bound, out));
        }
        Expr::Method { recv, args, .. } => {
            free_vars_expr(recv, bound, out);
            args.iter().for_each(|a| free_vars_expr(a, bound, out));
        }
        Expr::Field { recv, .. } => free_vars_expr(recv, bound, out),
        Expr::Index { recv, index, .. } => {
            free_vars_expr(recv, bound, out);
            free_vars_expr(index, bound, out);
        }
        Expr::Unary { operand, .. } => free_vars_expr(operand, bound, out),
        Expr::Binary { lhs, rhs, .. } => {
            free_vars_expr(lhs, bound, out);
            free_vars_expr(rhs, bound, out);
        }
        Expr::If { cond, then_, else_, .. } => {
            free_vars_expr(cond, bound, out);
            free_vars_block(then_, bound, out);
            if let Some(e2) = else_ {
                free_vars_expr(e2, bound, out);
            }
        }
        Expr::Match { scrutinee, arms, .. } => {
            free_vars_expr(scrutinee, bound, out);
            for arm in arms {
                let mut names = Vec::new();
                pattern_names(&arm.pattern, &mut names);
                let newly: Vec<String> = names.into_iter().filter(|n| bound.insert(n.clone())).collect();
                free_vars_expr(&arm.body, bound, out);
                for n in newly {
                    bound.remove(&n);
                }
            }
        }
        Expr::Lambda { params, body, .. } => {
            let newly: Vec<String> = params.iter().map(|p| p.name.name.clone()).filter(|n| bound.insert(n.clone())).collect();
            free_vars_block(body, bound, out);
            for n in newly {
                bound.remove(&n);
            }
        }
        Expr::Try { inner, .. } => free_vars_expr(inner, bound, out),
        Expr::Block(b) => free_vars_block(b, bound, out),
        Expr::Spawn { args, .. } => args.iter().for_each(|a| free_vars_expr(a, bound, out)),
        Expr::Recover { body, .. } => free_vars_block(body, bound, out),
    }
}

fn pattern_names(p: &Pattern, out: &mut Vec<String>) {
    match p {
        Pattern::Bind(id) => out.push(id.name.clone()),
        Pattern::Variant { fields, .. } => fields.iter().for_each(|f| pattern_names(f, out)),
        Pattern::Wildcard(_) | Pattern::Lit(_, _) => {}
    }
}

/// `consume` targets free in a block (respecting let/param/pattern shadowing) — the loop
/// pre-scan that makes consume-in-a-loop refuse loop-carried dead bindings.
fn consumed_free_names(b: &Block, bound: &mut HashSet<String>, out: &mut Vec<(String, Span)>) {
    let mut local_added: Vec<String> = Vec::new();
    for stmt in &b.stmts {
        match stmt {
            Stmt::Let { name, value, .. } => {
                consumed_free_in_expr(value, bound, out);
                if bound.insert(name.name.clone()) {
                    local_added.push(name.name.clone());
                }
            }
            Stmt::Assign { target, value, .. } => {
                consumed_free_in_expr(value, bound, out);
                for idx in target.index_exprs() {
                    consumed_free_in_expr(idx, bound, out);
                }
            }
            Stmt::While { cond, body, .. } => {
                consumed_free_in_expr(cond, bound, out);
                consumed_free_names(body, bound, out);
            }
            Stmt::For { var, iter, body, .. } => {
                consumed_free_in_expr(iter, bound, out);
                let added = bound.insert(var.name.clone());
                consumed_free_names(body, bound, out);
                if added {
                    bound.remove(&var.name);
                }
            }
            Stmt::Break { .. } | Stmt::Continue { .. } => {}
            Stmt::Return { value: Some(v), .. } => consumed_free_in_expr(v, bound, out),
            Stmt::Return { value: None, .. } => {}
            Stmt::Expr(e) => consumed_free_in_expr(e, bound, out),
        }
    }
    for n in local_added {
        bound.remove(&n);
    }
}

fn consumed_free_in_expr(e: &Expr, bound: &mut HashSet<String>, out: &mut Vec<(String, Span)>) {
    match e {
        Expr::Consume { name, span, .. } => {
            if !bound.contains(&name.name) {
                out.push((name.name.clone(), *span));
            }
        }
        Expr::Lit { .. } | Expr::Var { .. } => {}
        Expr::List { items, .. } => items.iter().for_each(|i| consumed_free_in_expr(i, bound, out)),
        Expr::Record { fields, .. } => fields.iter().for_each(|(_, v)| consumed_free_in_expr(v, bound, out)),
        Expr::Call { callee, args, .. } => {
            consumed_free_in_expr(callee, bound, out);
            args.iter().for_each(|a| consumed_free_in_expr(a, bound, out));
        }
        Expr::Method { recv, args, .. } => {
            consumed_free_in_expr(recv, bound, out);
            args.iter().for_each(|a| consumed_free_in_expr(a, bound, out));
        }
        Expr::Field { recv, .. } => consumed_free_in_expr(recv, bound, out),
        Expr::Index { recv, index, .. } => {
            consumed_free_in_expr(recv, bound, out);
            consumed_free_in_expr(index, bound, out);
        }
        Expr::Unary { operand, .. } => consumed_free_in_expr(operand, bound, out),
        Expr::Binary { lhs, rhs, .. } => {
            consumed_free_in_expr(lhs, bound, out);
            consumed_free_in_expr(rhs, bound, out);
        }
        Expr::If { cond, then_, else_, .. } => {
            consumed_free_in_expr(cond, bound, out);
            consumed_free_names(then_, bound, out);
            if let Some(e2) = else_ {
                consumed_free_in_expr(e2, bound, out);
            }
        }
        Expr::Match { scrutinee, arms, .. } => {
            consumed_free_in_expr(scrutinee, bound, out);
            for arm in arms {
                let mut names = Vec::new();
                pattern_names(&arm.pattern, &mut names);
                let newly: Vec<String> = names.into_iter().filter(|n| bound.insert(n.clone())).collect();
                consumed_free_in_expr(&arm.body, bound, out);
                for n in newly {
                    bound.remove(&n);
                }
            }
        }
        // A consume inside a nested lambda is refused by the capture-boundary rule at walk
        // time, not treated as this loop iteration's consume.
        Expr::Lambda { .. } => {}
        Expr::Try { inner, .. } => consumed_free_in_expr(inner, bound, out),
        Expr::Block(b) => consumed_free_names(b, bound, out),
        Expr::Spawn { args, .. } => args.iter().for_each(|a| consumed_free_in_expr(a, bound, out)),
        Expr::Recover { body, .. } => consumed_free_names(body, bound, out),
    }
}
