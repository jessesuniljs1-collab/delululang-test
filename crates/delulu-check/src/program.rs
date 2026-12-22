//! Whole-program (multi-module) checking (Stage 2, §5). Stage 1's `check_source` handles one
//! module in isolation; this assembles a package's module graph into a single **global type
//! registry** (so a `TypeDefId` means the same thing across modules), gives each module a scope
//! of its own declarations plus the `pub` items it imports, checks each module against that
//! scope, and computes whole-program authority across the graph.
//!
//! The Stage-1 single-file path is untouched — this is additive.

use std::collections::{HashMap, HashSet, VecDeque};

use serde_json::{json, Value};

use delulu_diag::Diagnostic;
use delulu_syntax::ast::*;

use crate::authority::ScopeInfo;
use crate::check::{check_module, FnFacts};
use crate::package::Package;
use crate::resolve::{classify_generics, ConstSig, DeclTable, FnSig, ForeignDef, ForeignFnDef, TypeDef, TypeDefKind};
use crate::ty::{Effect, ResourceKind, Type, TypeDefId};

/// The checked program: diagnostics plus whole-program facts keyed by qualified name (`mod::fn`).
pub struct Program {
    pub diagnostics: Vec<Diagnostic>,
    pub facts: HashMap<String, FnFacts>,
    /// `CheckResult::given`, keyed as `facts` is.
    pub given: HashMap<String, std::collections::BTreeSet<Effect>>,
    pub fn_types: HashMap<String, Type>,
    /// Per module: which module owns each fn name visible in it (for cross-module reachability).
    pub call_owner: HashMap<String, HashMap<String, String>>,
    pub entry_module: Option<String>,
    /// Names for the `TypeDefId`s appearing in `fn_types`, so a consumer can print `Sample`
    /// instead of `T9` (C12). Indexed by id; the registry is global across the program.
    pub type_names: crate::ty::TypeNameList,
    /// Per module, the type the checker settled for each node (`CheckResult::node_types`) — node ids are per module, so
    /// one map each. What a package's `authority` report names its requests by (P9-05 (c), D-V2-168).
    pub node_types: HashMap<String, HashMap<delulu_syntax::ast::NodeId, Type>>,
}

impl Program {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(|d| d.is_error())
    }
}

/// Check an already-loaded package. Load diagnostics (parse, DL0303/DL0304) are carried in.
pub fn check_program(pkg: &Package) -> Program {
    let mut diagnostics: Vec<Diagnostic> = pkg.diagnostics.to_vec();

    // ----- 1. global type registry (prelude + every module's types) -------------------------
    let mut gtypes: Vec<TypeDef> = Vec::new();
    push_prelude(&mut gtypes);
    // Derived, never listed. See `prelude_index`.
    let prelude_ix: HashMap<String, TypeDefId> = prelude_index(&gtypes);

    // module name -> its own type declarations (name, global id, is_pub)
    let mut owned_types: HashMap<String, Vec<(String, TypeDefId, bool)>> = HashMap::new();
    for unit in &pkg.modules {
        let mut seen = HashSet::new();
        let mut mine = Vec::new();
        for item in &unit.module.items {
            if let Item::Type(td) = item {
                if !seen.insert(td.name.name.clone()) {
                    diagnostics.push(dup(&unit.name, "type", &td.name.name, td.span));
                    continue;
                }
                // C23: builtin type names are intercepted before user scope on EVERY path. The
                // single-module path refuses in `resolve.rs`; the package path must refuse too, or
                // the same inert declaration is accepted merely by living in a package.
                if let Some(d) = crate::resolve::shadows_a_builtin_type("type", &td.name) {
                    diagnostics.push(d);
                    continue;
                }
                let id = TypeDefId(gtypes.len() as u32);
                gtypes.push(TypeDef {
                    name: td.name.name.clone(),
                    generics: td.generics.iter().map(|g| g.name.clone()).collect(),
                    kind: build_kind(&td.kind),
                });
                mine.push((td.name.name.clone(), id, td.public));
            }
        }
        owned_types.insert(unit.name.clone(), mine);
    }

    // ----- 2. own fns / consts / effects per module -----------------------------------------
    let mut owned_fns: HashMap<String, Vec<FnSig>> = HashMap::new();
    let mut owned_consts: HashMap<String, Vec<ConstSig>> = HashMap::new();
    let mut owned_effects: HashMap<String, Vec<(String, bool)>> = HashMap::new();
    for unit in &pkg.modules {
        let mut fns = Vec::new();
        let mut consts = Vec::new();
        let mut effects = Vec::new();
        let mut names = HashSet::new();
        for item in &unit.module.items {
            match item {
                Item::Fn(f) => {
                    // The rules a single file's names answer to (`resolve`): a package's were never asked, so `check` passed
                    // a `fn len` that `run` then refused.
                    if let Some(d) = crate::resolve::refused_value_name("function", &f.name) {
                        diagnostics.push(d);
                        continue;
                    }
                    if !names.insert(f.name.name.clone()) {
                        diagnostics.push(dup(&unit.name, "value", &f.name.name, f.span));
                        continue;
                    }
                    let generics: Vec<String> = f.generics.iter().map(|g| g.name.clone()).collect();
                    let (gkinds, mut gd) = classify_generics(&generics, f);
                    diagnostics.append(&mut gd);
                    fns.push(FnSig {
                        name: f.name.name.clone(),
                        public: f.public,
                        generics,
                        gkinds,
                        params: f.params.clone(),
                        ret: f.ret.clone(),
                        row: f.row.clone(),
                    });
                }
                Item::Const(c) => {
                    if let Some(d) = crate::resolve::refused_value_name("constant", &c.name) {
                        diagnostics.push(d);
                        continue;
                    }
                    if !names.insert(c.name.name.clone()) {
                        diagnostics.push(dup(&unit.name, "value", &c.name.name, c.span));
                        continue;
                    }
                    consts.push(ConstSig::of(c));
                }
                Item::Effect(e) => match crate::resolve::shadows_a_core_effect(&e.name) {
                    // C23, the authority-bearing case: `effect Write` is inert because rows
                    // resolve core effects first. Refused on the package path as well.
                    Some(d) => diagnostics.push(d),
                    None if effects.iter().any(|(n, _)| *n == e.name.name) => {
                        diagnostics.push(dup(&unit.name, "effect", &e.name.name, e.name.span))
                    }
                    None => effects.push((e.name.name.clone(), e.public)),
                },
                _ => {}
            }
        }
        owned_fns.insert(unit.name.clone(), fns);
        owned_consts.insert(unit.name.clone(), consts);
        owned_effects.insert(unit.name.clone(), effects);
    }

    // ----- 3. per-module scope (own + imported pub) and check --------------------------------
    let mut facts: HashMap<String, FnFacts> = HashMap::new();
    let mut fn_types: HashMap<String, Type> = HashMap::new();
    let mut given: HashMap<String, std::collections::BTreeSet<Effect>> = HashMap::new();
    let mut call_owner: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut node_types: HashMap<String, HashMap<delulu_syntax::ast::NodeId, Type>> = HashMap::new();

    // The types a module can name: its own, and its imports' `pub` ones.
    let sees = |t: &str| -> HashMap<String, TypeDefId> {
        let mut view: HashMap<String, TypeDefId> = owned_types[t].iter().map(|(n, id, _)| (n.clone(), *id)).collect();
        for i in pkg.modules.iter().filter(|u| u.name == t).flat_map(|u| &u.module.imports) {
            for (n, id, is_pub) in owned_types.get(&i.path.dotted()).into_iter().flatten() {
                if *is_pub {
                    view.entry(n.clone()).or_insert(*id);
                }
            }
        }
        view
    };
    let views: HashMap<String, HashMap<String, TypeDefId>> =
        pkg.modules.iter().map(|u| (u.name.clone(), sees(&u.name))).collect();
    let mut names = HashMap::new();
    for u in &pkg.modules {
        let own = |name: &str| owned_types[&u.name].iter().find(|(n, _, _)| n == name).map(|(_, id, _)| *id);
        crate::resolve::field_names_of(&u.module, own, &views[&u.name], &mut names);
    }
    let field_names = std::rc::Rc::new(names);

    for unit in &pkg.modules {
        let m = &unit.name;
        let mut type_ix = prelude_ix.clone();
        let mut fns: HashMap<String, FnSig> = HashMap::new();
        let mut consts: HashMap<String, ConstSig> = HashMap::new();
        let mut user_effects: HashSet<String> = HashSet::new();
        let mut owner: HashMap<String, String> = HashMap::new();
        let mut fn_order: Vec<String> = Vec::new();

        // Own declarations (all visible to their own module).
        for (name, id, _pub) in &owned_types[m] {
            type_ix.insert(name.clone(), *id);
        }
        for sig in &owned_fns[m] {
            fns.insert(sig.name.clone(), sig.clone());
            owner.insert(sig.name.clone(), m.clone());
            fn_order.push(sig.name.clone());
        }
        for c in &owned_consts[m] {
            consts.insert(c.name.clone(), c.clone());
        }
        for (e, _) in &owned_effects[m] {
            user_effects.insert(e.clone());
        }

        // Imported pub declarations from other modules in the package.
        for imp in &unit.module.imports {
            let target = imp.path.dotted();
            if !pkg.index.contains_key(&target) {
                continue; // DL0303 already reported at load
            }
            for (name, id, is_pub) in &owned_types[&target] {
                if *is_pub {
                    insert_unique_type(&mut type_ix, name, *id, m, &mut diagnostics, imp);
                }
            }
            for sig in &owned_fns[&target] {
                if sig.public {
                    if fns.contains_key(&sig.name) {
                        diagnostics.push(dup(m, "imported value", &sig.name, imp.span));
                    } else {
                        fns.insert(sig.name.clone(), sig.clone());
                        owner.insert(sig.name.clone(), target.clone());
                    }
                }
            }
            for c in &owned_consts[&target] {
                consts.entry(c.name.clone()).or_insert_with(|| c.clone());
            }
            for (e, is_pub) in &owned_effects[&target] {
                if *is_pub {
                    user_effects.insert(e.clone());
                }
            }
        }

        // IMPORT-NAMES-1: every module anything here comes from, straight or through a type it names, means by a type's
        // name what this one does.
        for imp in &unit.module.imports {
            let mut queue = vec![imp.path.dotted()];
            let mut seen: HashSet<String> = HashSet::from([m.clone()]);
            while let Some(t) = queue.pop() {
                let Some(other) = pkg.modules.iter().find(|u| u.name == t) else { continue };
                if !seen.insert(t.clone()) {
                    continue;
                }
                let view = &views[&t];
                let given = crate::resolve::names_given(&other.module);
                if let Some(name) = crate::resolve::clashing_name((&type_ix, &unit.module), (view, &other.module), &given) {
                    diagnostics.push(crate::resolve::clash(m, &t, &name, imp.span));
                    break;
                }
                let named: HashSet<TypeDefId> = given.iter().filter_map(|n| view.get(n).copied()).collect();
                queue.extend(
                    owned_types.iter().filter(|(_, ts)| ts.iter().any(|(_, id, _)| named.contains(id))).map(|(o, _)| o.clone()),
                );
            }
        }

        // Foreign blocks (Stage 4): register each module's own `foreign` lib types.
        let mut foreigns: HashMap<String, ForeignDef> = HashMap::new();
        for item in &unit.module.items {
            if let Item::Foreign(fd) = item {
                let fname = fd.name.name.clone();
                if let Some(d) = crate::resolve::shadows_a_builtin_type("foreign lib", &fd.name) {
                    diagnostics.push(d);
                    continue;
                }
                if type_ix.contains_key(&fname) || foreigns.contains_key(&fname) {
                    diagnostics.push(dup(m, "type", &fname, fd.span));
                    continue;
                }
                let ffns = fd
                    .fns
                    .iter()
                    .map(|f| ForeignFnDef {
                        name: f.name.name.clone(),
                        params: f.params.clone(),
                        ret: f.ret.clone(),
                        span: f.span,
                    })
                    .collect();
                foreigns.insert(fname.clone(), ForeignDef { abi: fd.abi.clone(), name: fname, fns: ffns });
            }
        }

        // Cross-MODULE actor visibility is post-v0.7: an actor is declared and used within one module.
        let actors = crate::resolve::actors_of(&unit.module, &type_ix, &foreigns, &mut diagnostics);
        for member in crate::resolve::actor_members(&actors) {
            owner.insert(member, m.clone());
        }
        let field_names = field_names.clone();
        let table =
            DeclTable { types: gtypes.clone(), type_ix, user_effects, fns, consts, foreigns, actors, field_names, fn_order };
        let result = check_module(&unit.module, &table);
        diagnostics.extend(result.diags.iter().cloned());
        for (name, f) in result.facts {
            facts.insert(format!("{m}::{name}"), f);
        }
        for (name, t) in result.fn_types {
            fn_types.insert(format!("{m}::{name}"), t);
        }
        for (name, g) in result.given {
            given.insert(format!("{m}::{name}"), g);
        }
        node_types.insert(m.clone(), result.node_types);
        call_owner.insert(m.clone(), owner);
    }

    let entry_module = pkg.entry_module().map(|u| u.name.clone());
    let type_names = crate::ty::TypeNameList(gtypes.iter().map(|d| d.name.clone()).collect());
    Program { diagnostics, facts, given, fn_types, call_owner, entry_module, type_names, node_types }
}

/// The whole-program authority report (§10.5), computed across the module graph from `main`.
pub fn program_authority(program: &Program, program_name: &str, scopes: &ScopeInfo) -> Value {
    let mut effects: std::collections::BTreeSet<Effect> = Default::default();
    let mut cap_kinds: std::collections::BTreeSet<ResourceKind> = Default::default();
    let mut secrets: std::collections::BTreeSet<String> = Default::default();

    let reachable = reachable_qualified(program);
    for key in &reachable {
        if let Some(f) = program.facts.get(key) {
            effects.extend(f.effects.iter().cloned());
            cap_kinds.extend(f.cap_kinds.iter().cloned());
            secrets.extend(f.secret_names.iter().cloned());
        }
    }
    if program.entry_module.is_none() {
        effects.extend(program.given.values().flatten().cloned());
    }

    let mut capabilities = Vec::new();
    for k in &cap_kinds {
        // `ForeignLoad`/`Python` are disclosed under the "outside the proof" separator, not as
        // ordinary capability lines (spec §6, mirrors `authority_report`). `PluginHost` is an ordinary
        // line since P2 gave it a grant spelling — see the longer note in `authority.rs`.
        if matches!(k, ResourceKind::Declassify | ResourceKind::ForeignLoad | ResourceKind::Python) {
            continue;
        }
        capabilities.push(json!({ "kind": k.name(), "scopes": scopes.for_kind(*k) }));
    }

    let mut pure_functions: Vec<String> = program.facts.iter().filter(|(_, f)| f.pure).map(|(n, _)| n.clone()).collect();
    pure_functions.sort();

    let effect_names: Vec<&str> = effects.iter().map(|e| e.name()).collect();

    json!({
        "program": program_name,
        "modules": program.call_owner.keys().cloned().collect::<std::collections::BTreeSet<_>>(),
        "effects": effect_names,
        "capabilities": capabilities,
        "secrets": secrets.into_iter().collect::<Vec<_>>(),
        "foreign_calls": scopes.foreign_calls.clone(),
        "contained_plugins": [],
        "pure_functions": pure_functions,
    })
}

/// The effect names the program can perform, reachable from `main` (or all functions for a
/// library). This is the package's computed authority, checked against its manifest (DL1009).
pub fn program_effects(program: &Program) -> Vec<String> {
    let mut effects: std::collections::BTreeSet<String> = Default::default();
    for key in reachable_qualified(program) {
        if let Some(f) = program.facts.get(&key) {
            for e in &f.effects {
                effects.insert(e.name().to_string());
            }
        }
    }
    if program.entry_module.is_none() {
        effects.extend(program.given.values().flatten().map(|e| e.name().to_string()));
    }
    effects.into_iter().collect()
}

fn reachable_qualified(program: &Program) -> HashSet<String> {
    let mut seen = HashSet::new();
    let mut queue: VecDeque<(String, String)> = VecDeque::new();
    match &program.entry_module {
        Some(m) => queue.push_back((m.clone(), "main".to_string())),
        None => {
            // No entry: treat every function as reachable (library authority).
            return program.facts.keys().cloned().collect();
        }
    }
    while let Some((m, f)) = queue.pop_front() {
        let key = format!("{m}::{f}");
        if !seen.insert(key.clone()) {
            continue;
        }
        if let Some(facts) = program.facts.get(&key) {
            for callee in &facts.callees {
                if let Some(owner) = program.call_owner.get(&m).and_then(|o| o.get(callee)) {
                    queue.push_back((owner.clone(), callee.clone()));
                }
            }
        }
    }
    seen
}

// ----- helpers -------------------------------------------------------------

pub(crate) fn build_kind(kind: &TypeDeclKind) -> TypeDefKind {
    match kind {
        TypeDeclKind::Record(fields) => TypeDefKind::Record(fields.iter().map(|f| (f.name.name.clone(), f.ty.clone())).collect()),
        TypeDeclKind::Sum(variants) => {
            TypeDefKind::Sum(variants.iter().map(|v| (v.name.name.clone(), v.fields.clone())).collect())
        }
        TypeDeclKind::Alias(t) => TypeDefKind::Alias(t.clone()),
    }
}

/// The prelude's name → id map, derived from what [`push_prelude`] actually pushed.
///
/// Every construction path used to write this list by hand, and the dependency-graph path in
/// `deps.rs` had **two of the seven entries** — `IoErr` and `NetErr` — right next to its own comment
/// saying "all three refuse identically; a rule that holds on two paths out of three holds nowhere".
/// So a package-based program naming `PyErr`, `ForeignErr`, `Limits`, `Grant` or `PluginErr` resolved
/// against a table that did not contain it. The Stage-6 `Grant` case surfaced it as a PANIC in the
/// checker (`type_ix["Grant"]`) the moment P2 gave programs a reason to write one.
///
/// Deriving it removes the class of defect rather than the instance: a type added to `push_prelude`
/// is in the index of all three paths, with no list to remember.
pub(crate) fn prelude_index(gtypes: &[TypeDef]) -> HashMap<String, TypeDefId> {
    gtypes.iter().enumerate().map(|(i, t)| (t.name.clone(), TypeDefId(i as u32))).collect()
}

pub(crate) fn push_prelude(gtypes: &mut Vec<TypeDef>) {
    let mk = |name: &str, variants: &[(&str, &[&str])]| TypeDef {
        name: name.to_string(),
        generics: vec![],
        kind: TypeDefKind::Sum(
            variants
                .iter()
                .map(|(vn, fs)| {
                    let ftys = fs
                        .iter()
                        .map(|f| TypeExpr::Named {
                            path: Path { segs: vec![Ident { name: (*f).to_string(), span: dummy() }] },
                            args: vec![],
                            span: dummy(),
                        })
                        .collect();
                    ((*vn).to_string(), ftys)
                })
                .collect(),
        ),
    };
    gtypes.push(mk("IoErr", &[("NotFound", &[]), ("Denied", &[]), ("Other", &["Str"])]));
    gtypes.push(mk("NetErr", &[("Refused", &[]), ("Timeout", &[]), ("Other", &["Str"])]));
    // Stage-4 foreign stdlib surface (spec §8): ForeignErr (sum) + PyErr (record).
    gtypes.push(mk(
        "ForeignErr",
        &[("NotGranted", &[]), ("SymbolMissing", &["Str"]), ("BadReturn", &["Str"]), ("Unavailable", &["Str"])],
    ));
    let str_ty = || TypeExpr::Named {
        path: Path { segs: vec![Ident { name: "Str".to_string(), span: dummy() }] },
        args: vec![],
        span: dummy(),
    };
    gtypes.push(TypeDef {
        name: "PyErr".to_string(),
        generics: vec![],
        kind: TypeDefKind::Record(vec![("kind".to_string(), str_ty()), ("message".to_string(), str_ty())]),
    });
    // Stage-6 `std.plugin` (spec §4). Must stay byte-for-byte the same shape and ORDER as
    // `resolve::register_plugin_prelude`, so a `TypeDefId` means the same thing in the
    // single-module and whole-program paths (asserted by
    // `the_two_prelude_paths_agree_on_every_type_id`).
    let int_ty = || TypeExpr::Named {
        path: Path { segs: vec![Ident { name: "Int".to_string(), span: dummy() }] },
        args: vec![],
        span: dummy(),
    };
    gtypes.push(TypeDef {
        name: "Limits".to_string(),
        generics: vec![],
        kind: TypeDefKind::Record(vec![
            ("fuel".to_string(), int_ty()),
            ("mem_mb".to_string(), int_ty()),
            ("wall_ms".to_string(), int_ty()),
        ]),
    });
    let list_str = || TypeExpr::Named {
        path: Path { segs: vec![Ident { name: "List".to_string(), span: dummy() }] },
        args: vec![str_ty()],
        span: dummy(),
    };
    let named = |n: &str| TypeExpr::Named {
        path: Path { segs: vec![Ident { name: n.to_string(), span: dummy() }] },
        args: vec![],
        span: dummy(),
    };
    gtypes.push(TypeDef {
        name: "Grant".to_string(),
        generics: vec![],
        kind: TypeDefKind::Record(vec![
            ("effects".to_string(), list_str()),
            ("fs_read".to_string(), list_str()),
            ("fs_write".to_string(), list_str()),
            ("net".to_string(), list_str()),
            ("secrets".to_string(), list_str()),
            ("declassify".to_string(), list_str()),
            ("limits".to_string(), named("Limits")),
            ("require_signed".to_string(), named("Bool")),
        ]),
    });
    gtypes.push(mk(
        "PluginErr",
        &[
            ("NotGranted", &["Str"]),
            ("VerifyFailed", &["Str"]),
            ("BadArtifact", &["Str"]),
            ("Revoked", &["Int"]),
            ("LimitExceeded", &["Str"]),
            ("ApiMismatch", &["Str"]),
        ],
    ));
    // Stage 10 (10e/10f, Track D): the actuation error sum. `Envelope` is the command refusal —
    // the COMMAND dies, not the process (spec §5.1); `LeaseRevoked` (10f) is the different thing
    // a control program must react to differently, which is exactly why it is a separate variant
    // and not a reason string: you clamp a bad setpoint and retry, but when you no longer hold
    // the device you STOP (build-order D11b). `NoDevice` is the honest answer from a device
    // surface with no adapter attached.
    gtypes.push(mk("ActuateErr", &[("Envelope", &["Str"]), ("LeaseRevoked", &["Str"]), ("NoDevice", &[])]));
    // Stage 10 (10h, Track F): the compute-dispatch error sum. **Appended LAST in both prelude
    // paths** — the order law (`the_two_prelude_paths_agree_on_every_type_id`) means a new prelude
    // type goes on the END or every later type's `TypeDefId` shifts under it.
    //
    // Every variant name is DISTINCT from `ActuateErr`'s on purpose. Bare constructors resolve to
    // the unique sum type declaring them (`resolve.rs`), so reusing `Envelope`/`NoDevice` here
    // would make BOTH ambiguous and break every 10e/10f program that matches them bare — a
    // stability-contract break disguised as a naming convenience (build-order D11b, learned again).
    //
    // `KernelEnvelope` is the DL1907 refusal — the dispatch dies, not the process. `UnknownKernel`
    // is naming a kernel this grant never carried, which is a different mistake from asking too
    // much of one it did. `NoAdapter` is the honest answer from a compute surface with no adapter
    // attached: absence, never a fabricated result (invariant 50's rule, applied to silicon).
    gtypes.push(mk("ComputeErr", &[("KernelEnvelope", &["Str"]), ("UnknownKernel", &["Str"]), ("NoAdapter", &[])]));
}

fn dummy() -> delulu_diag::Span {
    delulu_diag::Span::new(u32::MAX, 0, 0)
}

pub(crate) fn dup(module: &str, what: &str, name: &str, span: delulu_diag::Span) -> Diagnostic {
    Diagnostic::error("DL0302", format!("duplicate {what} `{name}` in module `{module}`")).with_span(span, "already defined")
}

pub(crate) fn insert_unique_type(
    type_ix: &mut HashMap<String, TypeDefId>,
    name: &str,
    id: TypeDefId,
    module: &str,
    diags: &mut Vec<Diagnostic>,
    imp: &Import,
) {
    if type_ix.contains_key(name) {
        diags.push(dup(module, "imported type", name, imp.span));
    } else {
        type_ix.insert(name.to_string(), id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::load_package;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("delulu_prog_test_{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        dir
    }
    fn write(dir: &Path, rel: &str, contents: &str) {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, contents).unwrap();
    }

    #[test]
    fn cross_module_call_type_checks_and_authority_crosses_the_graph() {
        let dir = scratch("xmod");
        write(
            &dir,
            "src/util.delulu",
            "module app.util\npub fn announce(out: Cap[Console]) ! {Write} { out.println(\"hi from util\") }\n",
        );
        write(
            &dir,
            "src/main.delulu",
            "module app\nimport app.util\nfn main(root: Root) ! {Write} { let out = root.console()\n announce(out) }\n",
        );
        let pkg = load_package(&dir);
        assert!(!pkg.has_errors(), "load: {:?}", pkg.diagnostics);
        let program = check_program(&pkg);
        assert!(!program.has_errors(), "check: {:?}", program.diagnostics);

        let report = program_authority(&program, "app", &ScopeInfo::default());
        let effects: Vec<String> =
            report["effects"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        assert_eq!(effects, vec!["Write"], "Write must cross the module boundary from main → util.announce");
        // announce (in app.util) is reachable and effectful; it is NOT in pure_functions.
        let pure: Vec<String> =
            report["pure_functions"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        assert!(!pure.contains(&"app.util::announce".to_string()));
    }

    #[test]
    fn private_item_is_not_importable() {
        let dir = scratch("private");
        write(&dir, "src/util.delulu", "module app.util\nfn private_helper() -> Int { 0 }\n");
        write(&dir, "src/main.delulu", "module app\nimport app.util\nfn main(root: Root) -> Int { private_helper() }\n");
        let pkg = load_package(&dir);
        let program = check_program(&pkg);
        // private_helper is not `pub`, so it is not visible in `app` → unknown name (DL0301).
        assert!(program.diagnostics.iter().any(|d| d.code == "DL0301"), "{:?}", program.diagnostics);
    }

    /// The single-module (`resolve`) and whole-program (`push_prelude`) paths build the prelude
    /// independently. A `TypeDefId` must mean the SAME type in both, or a `Type::Record(id)` checked
    /// in one path would silently denote a different type in the other — and DIR, which stores those
    /// ids, would be re-verified against the wrong table. This guards that invariant by name.
    #[test]
    fn the_two_prelude_paths_agree_on_every_type_id() {
        let (single, diags) = crate::resolve::resolve(&delulu_syntax::parse_file(0, "module m\n").0);
        assert!(diags.is_empty(), "{diags:?}");
        let mut whole: Vec<TypeDef> = Vec::new();
        push_prelude(&mut whole);
        assert_eq!(single.types.len(), whole.len(), "the two prelude paths must register the same number of types");
        for (i, w) in whole.iter().enumerate() {
            let s = &single.types[i];
            assert_eq!(s.name, w.name, "prelude TypeDefId({i}) disagrees between the two paths");
            assert_eq!(
                single.type_ix.get(&w.name).copied(),
                Some(TypeDefId(i as u32)),
                "`{}` must resolve to TypeDefId({i}) in the single-module path",
                w.name
            );
        }
        // The Stage-6 std.plugin surface is present in both.
        for n in ["Limits", "Grant", "PluginErr"] {
            assert!(single.type_ix.contains_key(n), "`{n}` must be in the prelude");
        }
    }

    #[test]
    fn pub_type_crosses_modules() {
        let dir = scratch("pubtype");
        write(
            &dir,
            "src/geom.delulu",
            "module geom\npub type Point { x: Int, y: Int }\npub fn origin() -> Point { Point { x: 0, y: 0 } }\n",
        );
        write(&dir, "src/main.delulu", "module app\nimport geom\nfn get_x() -> Int { let p = origin()\n p.x }\n");
        let pkg = load_package(&dir);
        let program = check_program(&pkg);
        assert!(!program.has_errors(), "{:?}", program.diagnostics);
    }
}
