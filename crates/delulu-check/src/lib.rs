//! DeluluLang name resolution, type & effect/authority checking — the soundness core.
//!
//! Pipeline: `parse` (delulu-syntax) → `resolve` (declaration table) → `check` (the T-*
//! judgment, §6.2). The checker is where authority cannot escape the type: every rule from
//! `SOUNDNESS_AUDIT.md` (R-1…R-7) is enforced here or in `unify`.

pub mod authority;
pub mod check;
pub mod deps;
pub mod dir;
// RW 5.4 (V2 P7): the fuzz properties, one copy each — the cargo-fuzz targets and the suite call them.
pub mod deprecation;
#[doc(hidden)]
pub mod fuzz;
pub mod lockfile;
pub mod main_outcome;
pub mod manifest;
pub mod package;
pub mod plugin;
pub mod prim_table;

/// The language edition this toolchain speaks (spec §2.2, invariant 43). Distinct from the
/// toolchain's own version: the edition moves only with strictly-additive minors, so a package
/// pinning an older one still means exactly what it said.
pub const LANGUAGE_EDITION: &str = "1.0";
pub mod program;
pub mod rcap_check;
pub mod rcaps;
pub mod resolve;
pub mod ty;
pub mod unify;

pub use authority::{authority_report, ScopeInfo};
pub use check::{CheckResult, FnFacts, PluginGet};
pub use deps::{
    check_package_overlaid, check_pins, check_self_authority, check_workspace, package_authority, package_root_of,
    resolve_workspace, resolve_workspace_overlaid, supply_chain_gate, CheckedPackage, PackageAuthority, ResolvedPackage,
    Workspace,
};
pub use dir::{deserialize as dir_deserialize, serialize as dir_serialize, verify as dir_verify, Dir, DirError};
pub use lockfile::{
    authority_widened, compute_entry, compute_lockfile, content_hash, enforce_semver_law, verify_locked, LockEntry, Lockfile,
};
pub use main_outcome::main_error_shown;
pub use manifest::{AuthoritySpec, DepSource, Dependency, Manifest, PackageKind};
pub use package::{
    canonical_file, load_package, load_package_into, load_package_overlaid, LoadedModules, ModuleUnit, Overlay, Package,
};
pub use plugin::{check_plugin_module, render_type, PluginAuthority, PluginManifest, PLUGIN_API_SUPPORTED};
pub use program::{check_program, program_authority, program_effects, Program};
pub use resolve::{ActorDef, DeclTable, FnSig, GKind, STD_ACTORS_SRC};
pub use ty::{Effect, PluginClass, ResourceKind, Row, RowVar, Type, TypeDefId};

use delulu_diag::{Diagnostic, FileId};
use delulu_syntax::ast::Module;

/// The full result of checking one source file.
pub struct Checked {
    pub module: Module,
    pub table: DeclTable,
    pub result: CheckResult,
    /// Parse + resolve + check diagnostics, in phase order.
    pub diagnostics: Vec<Diagnostic>,
}

impl Checked {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(|d| d.is_error())
    }
}

/// Lex, parse, resolve, and check one source file. Always returns a `Checked` (possibly with
/// diagnostics) so downstream stages — the CLI, the REPL, tests — can decide how to proceed.
pub fn check_source(file: FileId, src: &str) -> Checked {
    let (module, mut diagnostics) = delulu_syntax::parse_file(file, src);
    let (table, rdiags) = resolve::resolve(&module);
    diagnostics.extend(rdiags);
    let result = check::check_module(&module, &table);
    diagnostics.extend(result.diags.iter().cloned());
    Checked { module, table, result, diagnostics }
}

/// Flatten an already-checked multi-module program into one `Checked`, so the single-module
/// execution path can run it (campaign finding **C59**, ruling **D61**).
///
/// **This is an execution vehicle, not a check.** The authoritative check is
/// [`deps::check_workspace`], which enforces per-module visibility, package authority ceilings and
/// dependency pins. Callers MUST run that first and refuse on its errors; this turns an accepted
/// program into something `Interp` can execute, and re-checks the flattened form only to *discover
/// collisions*, never to admit a program the workspace rejected.
///
/// **It flattens SOURCE TEXT, and that is the whole design.** The obvious implementation — merge the
/// module ASTs — is wrong in a way that is easy to ship and hard to debug: each module was parsed
/// separately, so their `NodeId`s start from zero and OVERLAP. Every side table the checker keys by
/// node id (`node_types`, and through it the reference-capability analysis) then silently reads one
/// module's entry for another module's expression. The first attempt did exactly this and produced a
/// nonsense `box`-vs-`val` complaint about a program that is correct — a wrong answer, not an error.
/// Re-parsing one concatenated text gives one numbering, and the flattened program is then a real
/// DeluluLang program whose semantics are simply the language's.
///
/// Flattening is sound exactly when no two modules define the same top-level name. When they do the
/// merged form has a duplicate and the re-check says so, which is why a collision is DISCOVERED
/// rather than silently resolved by merge order. The caller refuses it with a message naming the
/// limitation, in the same spirit as the WASM backend's DL1201: a bounded capability with a
/// fail-closed edge beats an unbounded one that sometimes runs the wrong function. Lifting it needs
/// per-module resolution inside `Interp`, for which the checker already computes
/// `Program::call_owner`.
///
/// **What is taken out of each text is exactly what the parser read as its header and its imports** (FLAT-TEXT-1, D-V2-249).
/// Every line that BEGAN with `module ` or `import ` was dropped, inside a comment too, and a comment that opened or closed
/// on such a line then covered other text: a program whose `check` and `authority` saw one `main` ran another, reading a
/// secret no report named. [`check_flattened`] holds the result to the modules that were checked, whatever the text did.
pub fn flatten_sources(entry_module: &str, sources: &[(&str, &delulu_syntax::ast::Module)]) -> String {
    let mut attrs: Vec<&str> = Vec::new();
    let mut body = String::new();
    for (src, m) in sources {
        let end = |span: delulu_diag::Span| (span.end as usize).min(src.len());
        // The header is the file's first words: nothing before its name but comments and its own attributes.
        let mut cut = vec![(0, end(m.name.span()))];
        cut.extend(m.imports.iter().map(|i| (i.span.start as usize, end(i.span))));
        for a in &m.attrs {
            let text = &src[a.span.start as usize..end(a.span)];
            if !attrs.contains(&text) {
                attrs.push(text);
            }
        }
        let mut at = 0;
        for (from, to) in cut {
            body.push_str(&src[at..from.max(at)]);
            // Its lines stay, empty, and so does no `;` that ended it.
            body.extend(src[from..to].chars().filter(|c| *c == '\n'));
            let rest = &src[to..];
            let gap = rest.len() - rest.trim_start_matches([' ', '\t']).len();
            at = if rest[gap..].starts_with(';') { to + gap + 1 } else { to };
        }
        body.push_str(&src[at..]);
        body.push_str("\n\n");
    }
    // A hint on any module's header is asked of the program that runs (`@jit`, and the policy that may refuse it).
    let attrs: String = attrs.iter().map(|a| format!("{a}\n")).collect();
    format!("{attrs}module {entry_module}\n{body}")
}

/// Check the flattened form of `modules` ([`flatten_sources`]), adding the collision the check itself cannot see
/// (FLAT-CTOR-1, D-V2-247). In one scope a constructor is taken before a function of its name, so where one module has a
/// constructor `Wrap` and another a function `Wrap`, the function's callers built the first one's value: a program that
/// checked ran something else, and a dependency's PRIVATE type was enough. It is a DL0302 here, as two functions of one name
/// are.
pub fn check_flattened(file: FileId, flat: &str, modules: &[&delulu_syntax::ast::Module]) -> Checked {
    use delulu_syntax::ast::{Item, TypeDeclKind};
    let mut checked = check_source(file, flat);
    let mut ctors: std::collections::BTreeMap<&str, usize> = Default::default();
    let mut shared: Vec<String> = Vec::new();
    for (at, m) in modules.iter().enumerate() {
        for item in &m.items {
            if let Item::Type(d) = item {
                if let TypeDeclKind::Sum(vs) = &d.kind {
                    for v in vs {
                        let first = *ctors.entry(&v.name.name).or_insert(at);
                        if first != at {
                            let (here, there) = (m.name.dotted(), modules[first].name.dotted());
                            shared.push(format!("`{}` is a constructor in module `{here}` and in `{there}`", v.name.name));
                        }
                    }
                }
            }
        }
    }
    // FLAT-TEXT-1: the flattened program is the checked modules' items, one after another, or it does not run.
    let whole = delulu_syntax::ast::Module {
        name: checked.module.name.clone(),
        imports: Vec::new(),
        items: modules.iter().flat_map(|m| m.items.iter().cloned()).collect(),
        attrs: checked.module.attrs.clone(),
        recovered: checked.module.recovered.clone(),
    };
    let same = delulu_syntax::fmt::same_tree(&checked.module, &whole);
    let collision =
        |message: String| delulu_diag::Diagnostic::error("DL0302", message).with_bare_span(delulu_diag::Span::new(file, 0, 0));
    // Two of one name are a collision only where the bare name is written, which the check above refused as unknown: say
    // why first.
    if !same {
        checked.diagnostics.insert(
            0,
            collision("the program these modules make when they are joined is not the one that was checked".to_string()),
        );
    }
    if checked.has_errors() {
        checked.diagnostics.splice(0..0, shared.into_iter().map(collision));
    }
    for (at, m) in modules.iter().enumerate() {
        for item in &m.items {
            let (what, name) = match item {
                Item::Fn(f) => ("a function", &f.name.name),
                Item::Const(c) => ("a constant", &c.name.name),
                _ => continue,
            };
            if let Some(&owner) = ctors.get(name.as_str()).filter(|&&o| o != at) {
                let (here, there) = (m.name.dotted(), modules[owner].name.dotted());
                checked
                    .diagnostics
                    .push(collision(format!("`{name}` is {what} in module `{here}` and a constructor in `{there}`")));
            }
        }
    }
    checked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(src: &str) -> Checked {
        check_source(0, src)
    }

    fn errors(src: &str) -> Vec<String> {
        check(src).diagnostics.iter().filter(|d| d.is_error()).map(|d| d.code.to_string()).collect()
    }

    /// FLAT-TEXT-1: the joined program is the modules that were checked, and anything else is refused, whatever made it so.
    #[test]
    fn a_joined_program_that_is_not_the_checked_one_is_refused() {
        let of = |src: &str| delulu_syntax::parse_file(0, src).0;
        let (a, b) = ("module a; import b\nfn f() -> Int { g() }\n", "module b\n\npub fn g() -> Int { 1 }\n");
        let (ma, mb) = (of(a), of(b));
        let flat = flatten_sources("a", &[(a, &ma), (b, &mb)]);
        assert!(!check_flattened(0, &flat, &[&ma, &mb]).has_errors(), "{flat}");
        for other in [flat.replace("{ 1 }", "{ 2 }"), format!("{flat}fn h() {{}}\n"), flat.replace("fn f", "pub fn f")] {
            let said = check_flattened(0, &other, &[&ma, &mb]);
            assert!(said.diagnostics.iter().any(|d| d.message.contains("is not the one that was checked")), "{other}");
        }
    }

    // ----- prelude-builtin collisions (HARDENING_CAMPAIGN C11) ---------------

    #[test]
    fn a_function_named_after_a_prelude_builtin_is_refused_at_its_definition() {
        // Before: this checked CLEAN in isolation. The definition was accepted and every call
        // to it silently resolved to the builtin instead, so the only symptom was a type error
        // at a call site naming `Option` — a type the author never wrote — for a function
        // declared to return `Result`. Nothing anywhere named the collision.
        let c = check(
            "module m\ntype E = Bad\nfn parse_int(s: Str) -> Result[Int, E] { Ok(1) }\nfn use_it(s: Str) -> Int { match parse_int(s) { Ok(n) => n, Err(e) => 0 } }\n",
        );
        let d = c.diagnostics.iter().find(|d| d.is_error() && d.code == "DL0302").expect("expected DL0302 at the definition");
        assert!(d.message.contains("prelude builtin"), "the message must name the cause: {d:?}");
    }

    #[test]
    fn a_refused_builtin_name_does_not_panic_the_checker() {
        // `check_fn` looked its signature up with `.expect("fn in table")`. Refusing to register
        // a name therefore turned a bad program into a HOST PANIC, one skipped registration
        // away at all times. A host panic is never an acceptable answer to a bad program.
        for name in crate::check::PRELUDE_BUILTINS {
            let src = format!("module m\nfn {name}(x: Int) -> Int {{ x }}\n");
            let c = check(&src);
            assert!(c.has_errors(), "`{name}` must be refused as a declared name");
            assert!(c.diagnostics.iter().any(|d| d.code == "DL0302"), "`{name}` should be DL0302, got {:?}", c.diagnostics);
        }
    }

    #[test]
    fn the_builtin_list_matches_the_names_the_checker_actually_intercepts() {
        // The drift guard. `PRELUDE_BUILTINS` is the refusal list; `check_builtin_call` is the
        // interception list. If a builtin is added to one and not the other, a name becomes
        // silently un-callable again — which is the exact defect this pair of lists exists to
        // prevent. `None` is intercepted as a bare name rather than a call, so it is the one
        // entry that legitimately does not appear as a call arm.
        let src = include_str!("check.rs");
        let start = src.find("fn check_builtin_call").expect("check_builtin_call exists");
        let body = &src[start..];
        let end = body.find("\n            _ => None,").expect("the builtin match ends with a `_` arm");
        let mut intercepted: Vec<&str> = Vec::new();
        for line in body[..end].lines() {
            let t = line.trim_start();
            if let Some(rest) = t.strip_prefix('"') {
                if let Some(q) = rest.find('"') {
                    if rest[q..].trim_start_matches('"').trim_start().starts_with("=>") {
                        intercepted.push(&rest[..q]);
                    }
                }
            }
        }
        intercepted.sort_unstable();
        intercepted.dedup();
        let mut declared: Vec<&str> = crate::check::PRELUDE_BUILTINS.iter().copied().filter(|n| *n != "None").collect();
        declared.sort_unstable();
        assert_eq!(
            intercepted, declared,
            "PRELUDE_BUILTINS and the names `check_builtin_call` intercepts have diverged. \
             Any name in one and not the other is either un-refusable or un-callable."
        );
    }

    /// RW 2.36: every prelude builtin's argument count is read — by `builtin_arity`'s gate, or by an arm's own refusal
    /// (`load`, `assert`, `assert_eq`, `range`, `Map`). A builtin added to the prelude with neither would take any number of
    /// arguments again, as eleven did: so each is called with one argument too many and must be DL0403.
    #[test]
    fn every_prelude_builtin_reads_its_argument_count() {
        let own = ["load", "assert", "assert_eq", "range", "Map"];
        for name in crate::check::PRELUDE_BUILTINS.iter().copied().filter(|n| *n != "None") {
            let n = match crate::check::builtin_arity(name) {
                Some((n, _)) => {
                    assert!(!own.contains(&name), "`{name}` is counted twice: by the gate and by its own arm");
                    n
                }
                None => {
                    assert!(own.contains(&name), "`{name}` has no count: add it to `builtin_arity`, or give its arm one");
                    match name {
                        "load" => 3,
                        "assert" => 1,
                        "assert_eq" | "range" => 2,
                        _ => 0,
                    }
                }
            };
            let args = vec!["1"; n + 1].join(", ");
            let c = check(&format!("module m\nfn f() -> Int {{\n    let v = {name}({args})\n    0\n}}\n"));
            let wrong_count = |d: &&delulu_diag::Diagnostic| {
                matches!(d.code, "DL0403" | "DL0401") && (d.message.contains("argument") || d.message.contains("takes"))
            };
            assert!(c.diagnostics.iter().any(|d| wrong_count(&d)), "`{name}` with {} argument(s): {:?}", n + 1, c.diagnostics);
        }
    }

    #[test]
    fn pure_function_checks_clean_and_is_pure() {
        let c = check("module m\nfn fib(n: Int) -> Int { if n < 2 { n } else { fib(n-1) + fib(n-2) } }\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert!(c.result.facts["fib"].pure);
    }

    #[test]
    fn undeclared_effect_is_dl0501() {
        // greet calls println (Write) but declares no row.
        let e = errors("module m\nfn greet(out: Cap[Console], n: Str) { out.println(n) }\n");
        assert!(e.contains(&"DL0501".to_string()), "{e:?}");
    }

    #[test]
    fn declared_effect_makes_it_check() {
        let c = check("module m\nfn greet(out: Cap[Console], n: Str) ! {Write} { out.println(n) }\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert_eq!(c.result.facts["greet"].effects.iter().next().unwrap().name(), "Write");
    }

    #[test]
    fn secret_cannot_flow_into_println_is_dl0602() {
        // println expects Str; a Secret[Str] cannot flow there — the dedicated secret-non-flow
        // diagnostic (Secret[T] is not T).
        let e = errors("module m\nfn f(out: Cap[Console], s: Secret[Str]) ! {Write} { out.println(s) }\n");
        assert!(e.contains(&"DL0602".to_string()), "{e:?}");
    }

    /// P9-04 (b)/(c), D-V2-131: `get_with_secret` takes the secret as a `Secret[Str]` — the one position a secret
    /// may stand in a request — and nothing else in that position, while the header map stays `Map[Str, Str]`, so a
    /// secret cannot ride in a plain header (where no audience would be judged). Its effect is `Net`, never
    /// `Declassify`: the program never reads the bytes.
    #[test]
    fn a_secret_rides_only_in_get_with_secrets_secret_position() {
        let head = "module m\nfn f(h: Cap[Http], s: Secret[Str], hs: Map[Str, Str]) -> Result[Str, NetErr] ! {Net} { ";
        let ok = check(&format!("{head}h.get_with_secret(\"https://a.example.com/\", hs, \"Authorization\", s) }}\n"));
        assert!(!ok.has_errors(), "{:?}", ok.diagnostics);
        assert!(
            ok.result.facts["f"].effects.contains(&Effect::Net) && !ok.result.facts["f"].effects.contains(&Effect::Declassify)
        );
        let plain =
            errors(&format!("{head}h.get_with_secret(\"https://a.example.com/\", hs, \"Authorization\", \"plain\") }}\n"));
        assert!(!plain.is_empty(), "a Str is not a secret: {plain:?}");
        let as_name = errors(&format!("{head}h.get_with_secret(\"https://a.example.com/\", hs, s, s) }}\n"));
        assert!(as_name.contains(&"DL0602".to_string()), "a secret is not a header's NAME: {as_name:?}");
        let in_map = errors("module m\nfn f(s: Secret[Str]) ! {} { let hs = Map()\n hs.insert(\"Authorization\", s)\n let n: Map[Str, Str] = hs }\n");
        assert!(!in_map.is_empty(), "a secret cannot sit in a Map[Str, Str]: {in_map:?}");
    }

    #[test]
    fn stringifying_a_secret_is_dl0604() {
        let e = errors("module m\nfn f(s: Secret[Str]) -> Str { str(s) }\n");
        assert!(e.contains(&"DL0604".to_string()), "{e:?}");
    }

    #[test]
    fn equality_on_secret_is_dl0605() {
        let e = errors("module m\nfn f(a: Secret[Str], b: Secret[Str]) -> Bool { a == b }\n");
        assert!(e.contains(&"DL0605".to_string()), "{e:?}");
    }

    /// EQ-FN-1 (D-V2-166): a function has no structural equality — `f == f` was admitted and answered `false` — so `==`,
    /// `!=`, `assert_eq` and `List.contains` refuse one, in a list or a record field too, in words about functions. A
    /// function still has a `str`.
    #[test]
    fn equality_on_a_function_is_dl0605_in_its_own_words() {
        let srcs = [
            "module m\nfn f() -> Bool {\n  let g = fn(x: Int) -> Int { x }\n  g == g\n}\n",
            "module m\nfn f(g: fn(Int) -> Int, h: fn(Int) -> Int) -> Bool {\n  g != h\n}\n",
            "module m\nfn f(gs: List[fn(Int) -> Int], g: fn(Int) -> Int) -> Bool {\n  gs.contains(g)\n}\n",
            "module m\ntype Op {\n  run: fn(Int) -> Int,\n}\nfn f(a: Op, b: Op) -> Bool {\n  a == b\n}\n",
            "module m\nfn f(g: fn(Int) -> Int) {\n  assert_eq(g, g)\n}\n",
        ];
        for src in srcs {
            let c = check(src);
            let d = c.diagnostics.iter().find(|d| d.code == "DL0605");
            assert!(d.is_some_and(|d| d.message.contains("a function")), "{src}\n{:?}", c.diagnostics);
        }
        let shown = check("module m\nfn f() -> Str {\n  let g = fn(x: Int) -> Int { x }\n  str(g)\n}\n");
        assert!(!shown.has_errors(), "a function still has a `str`: {:?}", shown.diagnostics);
    }

    /// OPAQUE-FIELD-1: the walk over a record's field types named no `Map`, no `Plugin` and no actor, so a record holding
    /// `Map[Str, Secret[Str]]` or an actor reference was admitted to `==` (and to `str`), which the same type outside a
    /// record is refused. A record of plain data still compares and prints.
    #[test]
    fn an_opaque_type_inside_a_record_field_is_seen() {
        for src in [
            "module m\ntype Vault {\n  m: Map[Str, Secret[Str]],\n}\nfn f(a: Vault, b: Vault) -> Bool {\n  a == b\n}\n",
            "module m\nactor W {\n  var n: Int\n  new() { self.n = 0 }\n}\ntype Box {\n  w: W,\n}\nfn f(a: Box, b: Box) -> Bool {\n  a == b\n}\n",
            "module m\ntype Vault {\n  m: Map[Str, Secret[Str]],\n}\nfn f(a: Vault) -> Str {\n  str(a)\n}\n",
            "module m\ntype R {\n  p: Plugin[Verified],\n}\nfn f(a: R, b: R) -> Bool {\n  a == b\n}\n",
        ] {
            let e = errors(src);
            assert!(e.contains(&"DL0605".to_string()) || e.contains(&"DL0604".to_string()), "{src}\n{e:?}");
        }
        let plain = check("module m\ntype P {\n  m: Map[Str, Int],\n  xs: List[Str],\n}\nfn f(a: P, b: P) -> Str {\n  str(a == b) + str(a)\n}\n");
        assert!(!plain.has_errors(), "{:?}", plain.diagnostics);
    }

    /// OPAQUE-FIELD-2 (the laptop, 2026-10-23): a field whose type is a user generic, `b: Box[Secret[Str]]`, had its written
    /// arguments replaced by `Unit` unasked, so the record holding it was admitted to `==` and `str` — which `Box[Secret[Str]]`
    /// outside a record is refused. The runtime failed safe (two secrets or two closures compare `false`; a secret prints
    /// `«secret»`), so `w == w` answered `false`. A `Box` of plain data in a record still compares and prints.
    #[test]
    fn an_opaque_argument_of_a_generic_inside_a_record_field_is_seen() {
        let boxed = "module m\ntype Box[T] {\n  v: T,\n}\n";
        for (field, use_) in [
            ("Box[Secret[Str]]", "a == b"),
            ("Box[Secret[Str]]", "str(a) == str(b)"),
            ("Box[fn(Int) -> Int]", "a == b"),
            ("Box[List[Option[Secret[Str]]]]", "a != b"),
            ("Box[Box[Cap[Console]]]", "a == b"),
        ] {
            let src = format!("{boxed}type W {{\n  b: {field},\n}}\nfn f(a: W, b: W) -> Bool {{\n  {use_}\n}}\n");
            let e = errors(&src);
            assert!(e.contains(&"DL0605".to_string()) || e.contains(&"DL0604".to_string()), "{src}\n{e:?}");
        }
        let plain = check(&format!(
            "{boxed}type W {{\n  b: Box[List[Str]],\n}}\nfn f(a: W, b: W) -> Str {{\n  str(a == b) + str(a)\n}}\n"
        ));
        assert!(!plain.has_errors(), "{:?}", plain.diagnostics);
    }

    // ----- C23: no declaration may shadow a builtin type or core effect ----
    //
    // Every one of these programs was ACCEPTED before the fix, and every one of them was inert:
    // the declaration had no effect anywhere, and no diagnostic was produced at any line. The
    // hazard is review, not execution — `type Cap = Int` in a source file invites a reader to
    // believe `Cap[FsRead]` is a user type, in a language whose premise is that authority can be
    // read off the source.

    #[test]
    fn every_builtin_type_name_is_refused_as_a_user_type() {
        for name in crate::check::PRELUDE_TYPES {
            let src = format!("module m\ntype {name} = Int\nfn g() -> Int {{ 1 }}\n");
            let e = errors(&src);
            assert!(
                e.contains(&"DL0302".to_string()),
                "`type {name} = Int` must be DL0302 — it would be silently inert, got {e:?}"
            );
        }
    }

    #[test]
    fn every_core_effect_name_is_refused_as_a_user_effect() {
        // The authority-bearing half: `effect Write` left every `! {Write}` row meaning the CORE
        // Write effect, so the author's "private" effect was the one that reaches the filesystem.
        for name in crate::check::CORE_EFFECT_NAMES {
            let src = format!("module m\neffect {name}\nfn g() -> Int {{ 1 }}\n");
            let e = errors(&src);
            assert!(e.contains(&"DL0302".to_string()), "`effect {name}` must be DL0302 — it would be silently inert, got {e:?}");
        }
    }

    #[test]
    fn a_secret_alias_named_int_cannot_hide_inside_a_foreign_signature() {
        // The program that started C23: `type Int = Secret[Str]` then a foreign signature naming
        // `Int`. It checked CLEAN. Both engines lower foreign params by name, so no secret ever
        // actually crossed (`DL0602` still refused the value, verified) — but the file read as
        // though one could, and that is not a state this language may accept.
        let e = errors("module m\ntype Int = Secret[Str]\nforeign \"c\" lib l { fn f(x: Int) -> Float }\n");
        assert!(e.contains(&"DL0302".to_string()), "{e:?}");
    }

    #[test]
    fn an_alias_in_a_foreign_signature_names_its_target_and_offers_the_edit() {
        // C24. `type Meters = (Int)` is a genuine alias (the parenthesised form — see C28 for why
        // the bare `type Meters = Int` is a single-variant SUM instead). The fence still refuses it,
        // deliberately: both engines lower foreign signatures by type NAME through one shared path
        // that cannot see module aliases, so expanding here and not there is how ABI confusion
        // starts. What changed is that the refusal now names the target and hands over the edit,
        // instead of claiming `Meters` is not a marshallable type when `Meters` IS an Int.
        let c = check("module m\ntype Meters = (Int)\nforeign \"c\" lib l { fn f(x: Meters) -> Float }\n");
        let d = c
            .diagnostics
            .iter()
            .find(|d| d.code == "DL1301")
            .unwrap_or_else(|| panic!("expected DL1301, got {:?}", c.diagnostics));
        assert!(d.message.contains("alias for `Int`"), "must name the target: {}", d.message);
        let r = d.repairs.first().expect("an exact repair must be offered");
        assert_eq!(r.edits[0].insert, "Int", "the repair must write the underlying type");
        // Criterion 3 still holds: no repair may launder a secret across the FFI.
        for r in &d.repairs {
            assert!(!r.id.contains("expose"));
        }
    }

    #[test]
    fn an_alias_for_a_function_type_is_the_no_callbacks_rule_not_a_marshalling_complaint() {
        // C24. `type F = fn(Int) -> Int` used to report DL1301 ("F does not marshal") — true, and
        // useless. R-6a is about what the type MEANS, and this one means a re-entry point into
        // verified code, so it is DL1302 with the alias's expansion pointed at.
        let c = check("module m\ntype F = fn(Int) -> Int\nforeign \"c\" lib l { fn f(cb: F) -> Int }\n");
        let d = c
            .diagnostics
            .iter()
            .find(|d| d.code == "DL1302")
            .unwrap_or_else(|| panic!("expected DL1302, got {:?}", c.diagnostics));
        assert!(d.message.contains("R-6a"), "{}", d.message);
        assert!(d.repairs.is_empty(), "DL1302 is requires_human — no machine repairs");
    }

    #[test]
    fn a_cyclic_alias_cannot_hang_the_foreign_fence() {
        // The skip-branch case for C24's alias walk. `type A = A` is accepted by the checker (C16),
        // so an unbounded resolver would turn three lines of source into a hung compiler. Bounded
        // walk: this must return an error promptly, not spin.
        let e = errors("module m\ntype A = (A)\nforeign \"c\" lib l { fn f(x: A) -> Int }\n");
        assert!(e.contains(&"DL1301".to_string()), "{e:?}");
    }

    #[test]
    fn a_foreign_lib_or_actor_may_not_take_a_builtin_type_name() {
        // Both join the TYPE namespace and are matched AFTER the builtins, so the handle type
        // would be unnameable — a block whose type no signature could ever mention.
        let e = errors("module m\nforeign \"c\" lib Int { fn f(x: Int) -> Int }\n");
        assert!(e.contains(&"DL0302".to_string()), "foreign lib named Int: {e:?}");
    }

    // ----- Stage 4: the foreign marshallability fence (phase 4b) -----------

    #[test]
    fn marshallable_foreign_block_checks_clean() {
        let c = check("module m\nforeign \"c\" lib mathlib { fn cos(x: Float) -> Float\n fn puts(s: Str) -> Int }\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn foreignptr_marshals_but_pyobj_does_not() {
        let c = check("module m\nforeign \"c\" lib l { fn f(p: ForeignPtr) -> ForeignPtr }\n");
        assert!(!c.has_errors(), "ForeignPtr must marshal: {:?}", c.diagnostics);
        let e = errors("module m\nforeign \"c\" lib l { fn g(o: PyObj) -> Int }\n");
        assert!(e.contains(&"DL1301".to_string()), "PyObj must not marshal: {e:?}");
    }

    #[test]
    fn secret_param_in_foreign_sig_is_dl1301_and_never_suggests_expose() {
        let c = check("module m\nforeign \"c\" lib l { fn f(s: Secret[Str]) -> Int }\n");
        let d = c
            .diagnostics
            .iter()
            .find(|d| d.code == "DL1301")
            .unwrap_or_else(|| panic!("expected DL1301, got {:?}", c.diagnostics));
        // Criterion 3 (NON-NEGOTIABLE): the fence must NEVER suggest laundering a secret across
        // the FFI — `expose` may not appear anywhere in the diagnostic's repairs.
        for r in &d.repairs {
            assert!(!r.id.contains("expose"), "a repair id must not mention `expose`");
            for e in &r.edits {
                assert!(!e.insert.contains("expose"), "no repair may insert `expose`");
            }
        }
    }

    #[test]
    fn other_unmarshallable_types_in_foreign_sig_are_dl1301() {
        // Cap, the lib handle itself, List, and user types are all unmarshallable.
        for sig in ["fn f(c: Cap[FsRead]) -> Int", "fn f(m: l) -> Int", "fn f(xs: List[Int]) -> Int", "fn f(x: Int) -> List[Int]"]
        {
            let src = format!("module m\nforeign \"c\" lib l {{ {sig} }}\n");
            let e = errors(&src);
            assert!(e.contains(&"DL1301".to_string()), "expected DL1301 for `{sig}`: {e:?}");
        }
    }

    #[test]
    fn function_typed_param_in_foreign_sig_is_dl1302_with_r6a() {
        let c = check("module m\nforeign \"c\" lib l { fn f(cb: fn(Int) -> Int) -> Int }\n");
        let d = c
            .diagnostics
            .iter()
            .find(|d| d.code == "DL1302")
            .unwrap_or_else(|| panic!("expected DL1302, got {:?}", c.diagnostics));
        assert!(d.message.contains("R-6a"), "DL1302 must reference rule R-6a: {}", d.message);
        assert!(d.repairs.is_empty(), "DL1302 is requires_human — no machine repairs");
    }

    #[test]
    fn nested_function_type_in_foreign_sig_is_dl1302() {
        // A function type nested inside a composite still trips the no-callbacks rule.
        let e = errors("module m\nforeign \"c\" lib l { fn f(xs: List[fn() -> Int]) -> Int }\n");
        assert!(e.contains(&"DL1302".to_string()), "{e:?}");
    }

    #[test]
    fn stringifying_a_foreign_handle_is_dl0604() {
        // A lib handle is R-5 opaque.
        let e = errors("module m\nforeign \"c\" lib l { }\nfn f(h: l) -> Str { str(h) }\n");
        assert!(e.contains(&"DL0604".to_string()), "{e:?}");
    }

    // ----- Stage 4: ForeignCall effect + T-ForeignBind + T-ForeignCall (4c) -----

    #[test]
    fn calling_a_foreign_method_without_foreigncall_in_row_is_dl0501() {
        let e = errors(
            "module m\nforeign \"c\" lib mathlib { fn cos(x: Float) -> Float }\nfn bad(m: mathlib) -> Float { m.cos(1.0) }\n",
        );
        assert!(e.contains(&"DL0501".to_string()), "{e:?}");
    }

    #[test]
    fn calling_a_foreign_method_with_foreigncall_declared_checks_clean() {
        let c = check(
            "module m\nforeign \"c\" lib mathlib { fn cos(x: Float) -> Float }\nfn good(m: mathlib) -> Float ! {ForeignCall} { m.cos(1.0) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        // T-ForeignCall: the method call carries exactly `{ForeignCall}`.
        assert!(c.result.facts["good"].effects.contains(&Effect::ForeignCall));
    }

    #[test]
    fn foreign_method_argument_types_are_checked() {
        // `cos` wants a Float; passing an Int is a type mismatch (DL0401/DL0402 class).
        let c = check(
            "module m\nforeign \"c\" lib mathlib { fn cos(x: Float) -> Float }\nfn f(m: mathlib) -> Float ! {ForeignCall} { m.cos(1) }\n",
        );
        assert!(c.has_errors(), "an Int arg to a Float foreign param must be rejected");
    }

    #[test]
    fn foreigncall_propagates_up_the_call_chain() {
        // This is exactly the chain `delulu why ForeignCall` walks: main -> mid -> leaf -> m.cos.
        // `main` derives the handle from its `Root` the way a program that runs must (§5.1): it was
        // written `fn main(m: mathlib)`, which checked clean only because nothing held `main` to the
        // one argument the runtime passes it (V2 P4-08).
        let c = check(
            "module m\n\
             foreign \"c\" lib mathlib { fn cos(x: Float) -> Float }\n\
             fn leaf(m: mathlib) -> Float ! {ForeignCall} { m.cos(1.0) }\n\
             fn mid(m: mathlib) -> Float ! {ForeignCall} { leaf(m) }\n\
             fn main(root: Root) -> Result[Float, ForeignErr] ! {ForeignCall} {\n \
             let load = root.foreign_load()\n let m: mathlib = root.foreign(load)?\n Ok(mid(m)) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert!(c.result.facts["main"].effects.contains(&Effect::ForeignCall));
    }

    #[test]
    fn binding_a_foreign_lib_is_pure() {
        // T-ForeignBind: deriving a handle is not an effect (using it is).
        let c = check(
            "module m\nforeign \"c\" lib mathlib { fn cos(x: Float) -> Float }\nfn get(root: Root, load: Cap[ForeignLoad]) -> Result[mathlib, ForeignErr] { root.foreign(load) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert!(c.result.facts["get"].pure, "binding a foreign lib must be pure");
    }

    // ----- Stage 4: root.foreign_load() + bind-site resolution (4d/4e) -----

    #[test]
    fn root_foreign_load_mints_cap_foreignload_and_is_pure() {
        // Head-chef ruling (normative in the Book ch. 14): `root.foreign_load() ->
        // Cap[ForeignLoad]` is a pure derivation from Root, like every other root.X() constructor.
        let c = check("module m\nfn get(root: Root) -> Cap[ForeignLoad] { root.foreign_load() }\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert!(c.result.facts["get"].pure, "minting Cap[ForeignLoad] must be pure");
        assert!(
            c.result.facts["get"].cap_kinds.contains(&ResourceKind::ForeignLoad),
            "the report must know the program wields ForeignLoad"
        );
    }

    #[test]
    fn foreign_bind_sites_resolve_their_lib_for_the_runtime() {
        // The `[M]` of `root.foreign[M](load)` is inferred from context; the interpreter needs the
        // resolved lib name per bind site to know which library to load (phase 4d).
        let c = check(
            "module m\nforeign \"c\" lib mathlib { fn cos(x: Float) -> Float }\nfn get(root: Root, load: Cap[ForeignLoad]) -> Result[mathlib, ForeignErr] { root.foreign(load) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert_eq!(c.result.foreign_binds.len(), 1, "{:?}", c.result.foreign_binds);
        assert_eq!(c.result.foreign_binds.values().next().map(String::as_str), Some("mathlib"));
    }

    #[test]
    fn full_bind_chain_with_root_foreign_load_checks_clean() {
        // The canonical Book ch. 14 shape: mint the load cap, bind with `?`, call the symbol.
        let c = check(
            "module m\nforeign \"c\" lib mathlib { fn cos(x: Float) -> Float }\n\
             fn compute(root: Root) -> Result[Float, ForeignErr] ! {ForeignCall} { let load = root.foreign_load()\n \
             let m: mathlib = root.foreign(load)?\n Ok(m.cos(1.0)) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert_eq!(c.result.foreign_binds.values().next().map(String::as_str), Some("mathlib"));
        assert!(c.result.facts["compute"].effects.contains(&Effect::ForeignCall));
    }

    #[test]
    fn foreignload_is_not_an_ordinary_capability_line_in_the_report() {
        // ForeignLoad/Python disclose under the "outside the proof" separator (`foreign_calls`),
        // never as a plain capability row (spec §6) — the foreign section is the single place the
        // proof's holes are enumerated.
        let c = check("module m\nfn main(root: Root) { let _l = root.foreign_load() }\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        let report = authority_report("m", &c.result, &ScopeInfo::default());
        let caps = report["capabilities"].as_array().unwrap();
        assert!(caps.iter().all(|cap| cap["kind"] != "ForeignLoad"), "{caps:?}");
    }

    #[test]
    fn a_pure_program_authority_report_is_unchanged_by_stage4() {
        // Activating ForeignCall must not perturb a program that never touches foreign code.
        let c = check("module m\nfn f(n: Int) -> Int { n + 1 }\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        let report = authority_report("m", &c.result, &ScopeInfo::default());
        let effects: Vec<String> =
            report["effects"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        assert!(effects.is_empty(), "a pure program must have no effects, got {effects:?}");
        assert_eq!(report["foreign_calls"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn row_polymorphism_pure_lambda_stays_pure() {
        let c = check(
            "module m\nfn apply[T, U, e](f: fn(T) -> U ! e, x: T) -> U ! e { f(x) }\nfn g() -> Int { apply(fn(x: Int) -> Int { x * 2 }, 21) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert!(c.result.facts["g"].pure);
    }

    // ----- Stage 4: embedded CPython (phase 4f, spec §5) -------------------

    #[test]
    fn python_surface_checks_clean_with_foreigncall() {
        // The criterion-2 shape: import, build a list, call a method, convert back. Every `std.py`
        // op has row exactly `{ForeignCall}`.
        let c = check(
            "module m\n\
             fn work(py: Cap[Python]) -> Result[Float, PyErr] ! {ForeignCall} {\n\
               let np = py.import(\"numpy\")?\n\
               let xs = py.list([py.of_float(1.0), py.of_float(2.0)])\n\
               let m = np.call_method(\"mean\", [xs])?\n\
               py.to_float(m) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert!(c.result.facts["work"].effects.contains(&Effect::ForeignCall));
    }

    #[test]
    fn root_python_is_pure_and_returns_result_cap_python() {
        // T-Py binding: `root.python(load) -> Result[Cap[Python], ForeignErr]` is PURE (deriving the
        // handle is not an effect), and the report knows the program wields Python.
        let c = check(
            "module m\nfn get(root: Root, load: Cap[ForeignLoad]) -> Result[Cap[Python], ForeignErr] { root.python(load) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert!(c.result.facts["get"].pure, "minting Cap[Python] must be pure");
        assert!(c.result.facts["get"].cap_kinds.contains(&ResourceKind::Python));
    }

    #[test]
    fn python_cap_is_not_an_ordinary_capability_row_in_the_report() {
        // Like ForeignLoad, Python discloses under the "outside the proof" separator, never as a
        // plain capability line (spec §6).
        let c = check(
            "module m\nfn main(root: Root) ! {ForeignCall} { let load = root.foreign_load()\n let _p = root.python(load) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        let report = authority_report("m", &c.result, &ScopeInfo::default());
        let caps = report["capabilities"].as_array().unwrap();
        assert!(caps.iter().all(|cap| cap["kind"] != "Python"), "{caps:?}");
    }

    #[test]
    fn closure_into_pyobj_call_is_dl1302_not_a_plain_mismatch() {
        // Spec §4.4 / R-6a: `obj.call([closure])` is the no-callbacks rule, DL1302 — the spec wants
        // the R-6a diagnostic, not a bare type mismatch. A pure-closure list (`List[fn]`) is caught
        // by the Python-arg fence.
        let e = errors("module m\nfn f(o: PyObj, g: fn(Int) -> Int) -> Result[PyObj, PyErr] ! {ForeignCall} { o.call([g]) }\n");
        assert!(e.contains(&"DL1302".to_string()), "{e:?}");
        assert!(!e.contains(&"DL0401".to_string()), "the R-6a diagnostic must replace the plain mismatch: {e:?}");
    }

    #[test]
    fn closure_mixed_into_pyobj_list_literal_is_dl1302() {
        // A closure alongside real PyObj elements: the mismatch surfaces at element unification, and
        // a function-into-PyObj is DL1302 (a closure can never become a Python value).
        let e = errors(
            "module m\nfn f(py: Cap[Python], o: PyObj) -> Result[PyObj, PyErr] ! {ForeignCall} { o.call([py.of_int(1), fn(x: Int) -> Int { x }]) }\n",
        );
        assert!(e.contains(&"DL1302".to_string()), "{e:?}");
    }

    #[test]
    fn pyobj_in_a_foreign_c_signature_is_dl1301() {
        // `PyObj` is opaque and NOT marshallable across the C boundary (spec §3 T-Py): the 4b fence
        // rejects it via M(τ).
        let e = errors("module m\nforeign \"c\" lib bad { fn takes(p: PyObj) -> Int }\n");
        assert!(e.contains(&"DL1301".to_string()), "{e:?}");
    }

    #[test]
    fn stringifying_a_pyobj_is_dl0604() {
        // `PyObj` is R-5 opaque: no str/serialize.
        let e = errors("module m\nfn f(o: PyObj) -> Str { str(o) }\n");
        assert!(e.contains(&"DL0604".to_string()), "{e:?}");
    }

    // ----- Stage 6: the plugin type surface (Plugin[C], load, get, unload) ----------------

    /// The Stage-1 §8.2 host API shape. `[C]`/`[F]` are inference-from-context (build-order
    /// deviation 4 — Stage-1 §6: "no turbofish"), so the class comes from the annotation.
    #[test]
    fn load_types_as_result_plugin_with_load_and_read_in_the_row() {
        let c = check(
            "module m\nfn go(root: Root, g: Grant) -> Result[Plugin[Verified], PluginErr] ! {Load, Read} {\n\
             let host = root.plugin_host()\n Ok(load(host, \"p.dpx\", g)?) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        // `load` carries {Load, Read}: bringing in code after compile time is itself in the row.
        let f = &c.result.facts["go"];
        assert!(f.effects.contains(&Effect::Load) && f.effects.contains(&Effect::Read), "{f:?}");
        assert!(f.cap_kinds.contains(&ResourceKind::PluginHost));
    }

    #[test]
    fn load_without_load_in_the_row_is_dl0501() {
        // A program that can bring in runtime code MUST say so in its row.
        let e = errors(
            "module m\nfn go(root: Root, g: Grant) -> Result[Plugin[Verified], PluginErr] ! {Read} {\n\
             let host = root.plugin_host()\n Ok(load(host, \"p.dpx\", g)?) }\n",
        );
        assert!(e.contains(&"DL0501".to_string()), "{e:?}");
    }

    #[test]
    fn the_class_annotation_pins_c_and_the_two_classes_never_unify() {
        // Invariant 29 in the types: Verified and Contained are nominal and never coerce.
        let c = check(
            "module m\nfn go(root: Root, g: Grant) -> Result[Plugin[Contained], PluginErr] ! {Load, Read} {\n\
             let host = root.plugin_host()\n Ok(load(host, \"p.dpx\", g)?) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        // Annotating the same load as the OTHER class in one function is a type error.
        let e = errors(
            "module m\nfn go(root: Root, g: Grant) ! {Load, Read} {\n\
             let host = root.plugin_host()\n\
             let p: Plugin[Verified] = load(host, \"p.dpx\", g)?\n\
             let q: Plugin[Contained] = p\n }\n",
        );
        assert!(!e.is_empty(), "Verified must never unify with Contained");
    }

    #[test]
    fn get_on_a_verified_plugin_yields_the_annotated_type_and_its_row_flows_to_the_caller() {
        // The flagship's typing shape (criterion 1): a zero-authority export types pure, and the
        // host's row is unchanged by calling it.
        let c = check(
            "module m\nfn use_it(p: Plugin[Verified]) -> Result[Str, PluginErr] {\n\
             let shout: fn(Str) -> Str ! {} = p.get(\"shout\")?\n Ok(shout(\"hi\")) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert!(c.result.facts["use_it"].pure, "a pure export leaves the host's row pure");
    }

    #[test]
    fn an_effectful_export_forces_the_caller_to_declare_the_effect() {
        // Audit F-1's compile-time half (criterion 2): F's row flows into the caller via T-Call, so
        // the honest annotation only compiles when the caller's row admits it. No new rule needed.
        let e = errors(
            "module m\nfn use_it(p: Plugin[Verified]) -> Result[Str, PluginErr] {\n\
             let f: fn() -> Str ! {Net} = p.get(\"scan\")?\n Ok(f()) }\n",
        );
        assert!(e.contains(&"DL0501".to_string()), "calling a !{{Net}} export needs Net in the row: {e:?}");

        let c = check(
            "module m\nfn use_it(p: Plugin[Verified]) -> Result[Str, PluginErr] ! {Net} {\n\
             let f: fn() -> Str ! {Net} = p.get(\"scan\")?\n Ok(f()) }\n",
        );
        assert!(!c.has_errors(), "with Net declared it checks: {:?}", c.diagnostics);
    }

    #[test]
    fn a_function_typed_param_to_a_contained_export_is_dl0803_at_compile_time() {
        // R-6a / audit F-6a (criterion 7): DL0803, at the `get` call site, at COMPILE time.
        let e = errors(
            "module m\nfn use_it(p: Plugin[Contained]) -> Result[Int, PluginErr] {\n\
             let f: fn(fn(Int) -> Int) -> Int = p.get(\"apply\")?\n Ok(f(fn(x: Int) -> Int { x })) }\n",
        );
        assert!(e.contains(&"DL0803".to_string()), "{e:?}");
    }

    #[test]
    fn a_nested_function_typed_param_to_a_contained_export_is_also_dl0803() {
        // "anywhere in F, including nested" — a funcref inside a composite is still a funcref.
        let e = errors(
            "module m\nfn use_it(p: Plugin[Contained]) -> Result[Int, PluginErr] {\n\
             let f: fn(List[fn() -> Int]) -> Int = p.get(\"apply_all\")?\n Ok(f([])) }\n",
        );
        assert!(e.contains(&"DL0803".to_string()), "{e:?}");
    }

    #[test]
    fn a_function_typed_param_to_a_verified_export_is_allowed() {
        // The asymmetry IS the Verified/Contained split: Verified code is re-proved at load, so the
        // callback's row is real and R-4 composes it. Only Contained refuses (R-6a).
        let c = check(
            "module m\nfn use_it(p: Plugin[Verified]) -> Result[Int, PluginErr] {\n\
             let f: fn(fn(Int) -> Int) -> Int = p.get(\"apply\")?\n Ok(f(fn(x: Int) -> Int { x })) }\n",
        );
        assert!(!c.has_errors(), "Verified plugins accept callbacks: {:?}", c.diagnostics);
    }

    // ----- R-6a is FAIL-CLOSED at a Contained `get` (DL1509) ------------------------------------
    //
    // These two were found FAILING OPEN in review and are permanent witnesses. R-6a is a security
    // rule: "inference could not tell" must refuse, never skip.

    /// (a) `F` never pinned — no annotation, no unifying use. R-6a is undecidable, so it refuses.
    #[test]
    fn an_unpinned_get_on_a_contained_plugin_is_dl1509_not_a_silent_skip() {
        let e = errors(
            "module m\nfn use_it(p: Plugin[Contained]) -> Result[Int, PluginErr] {\n\
             let f = p.get(\"x\")?\n Ok(1) }\n",
        );
        assert!(e.contains(&"DL1509".to_string()), "an unresolved F must refuse, never skip: {e:?}");
    }

    /// (b) GENERIC LAUNDERING — the regression that matters. A generic's variables are instantiated
    /// FRESH per call site, so the body's `T` is never unified with the closure the caller passes:
    /// `F` reads as `fn('t0) -> Str`, `type_contains_fn` says false, and R-6a would never fire while
    /// a closure reaches an opaque module at runtime. DL1509 closes it at the `get` site.
    #[test]
    fn generic_laundering_of_a_closure_into_a_contained_export_is_dl1509() {
        let e = errors(
            "module m\n\
             fn helper[T](p: Plugin[Contained], x: T) -> Result[Str, PluginErr] {\n\
               let f: fn(T) -> Str ! {} = p.get(\"g\")?\n Ok(f(x)) }\n\
             fn caller(p: Plugin[Contained]) -> Result[Str, PluginErr] {\n\
               helper(p, fn(n: Int) -> Int { n }) }\n",
        );
        assert!(
            e.contains(&"DL1509".to_string()),
            "a generic parameter could be instantiated with a function type — R-6a must refuse, not skip: {e:?}"
        );
    }

    /// The fail-closed rule is scoped: a concrete, function-free Contained signature still checks.
    #[test]
    fn a_concrete_function_free_contained_get_still_checks_clean() {
        let c = check(
            "module m\nfn use_it(p: Plugin[Contained]) -> Result[Str, PluginErr] ! {Read} {\n\
             let f: fn(Str) -> Str ! {Read} = p.get(\"scan\")?\n Ok(f(\"x\")) }\n",
        );
        assert!(!c.has_errors(), "a concrete Contained signature is fine: {:?}", c.diagnostics);
    }

    /// And it does not touch Verified: generics there are safe, because Verified code is re-proved
    /// at load and a callback's row is real (R-4).
    #[test]
    fn a_generic_get_on_a_verified_plugin_is_not_refused() {
        let c = check(
            "module m\n\
             fn helper[T](p: Plugin[Verified], x: T) -> Result[Str, PluginErr] {\n\
               let f: fn(T) -> Str ! {} = p.get(\"g\")?\n Ok(f(x)) }\n",
        );
        assert!(!c.has_errors(), "Verified plugins are unaffected by the R-6a fence: {:?}", c.diagnostics);
    }

    #[test]
    fn a_plugin_handle_is_r5_opaque() {
        // A plugin handle binds a live broker node: stringifying or comparing one would leak or
        // forge authority identity.
        assert!(errors("module m\nfn f(p: Plugin[Verified]) -> Str { str(p) }\n").contains(&"DL0604".to_string()));
        assert!(errors("module m\nfn f(a: Plugin[Verified], b: Plugin[Verified]) -> Bool { a == b }\n")
            .contains(&"DL0605".to_string()));
    }

    #[test]
    fn unload_types_as_unit() {
        let c = check("module m\nfn drop_it(p: Plugin[Verified]) { p.unload() }\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn grant_and_limits_are_ordinary_records_that_confer_nothing() {
        // spec §4: they DESCRIBE authority; building one is pure and needs no capability at all.
        let c = check(
            "module m\nfn mk() -> Grant {\n\
             Grant { effects: [\"Read\"], fs_read: [\"./docs\"], fs_write: [], net: [], secrets: [],\n\
             declassify: [], limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 }, require_signed: false } }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert!(c.result.facts["mk"].pure, "constructing a Grant confers nothing and is pure");
    }

    #[test]
    fn the_reference_program_checks_clean() {
        let src = include_str!("../../../examples/demo.delulu");
        let c = check(src);
        assert!(!c.has_errors(), "reference program should check clean: {:?}", c.diagnostics);
        // Authority report: main can Read and Write, nothing else.
        let report = authority_report("demo", &c.result, &ScopeInfo::default());
        let effects: Vec<String> =
            report["effects"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        assert_eq!(effects, vec!["Read", "Write"]);
        let pure: Vec<String> =
            report["pure_functions"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        assert!(pure.contains(&"fib".to_string()) && pure.contains(&"apply".to_string()));
        assert_eq!(report["secrets"][0], "API_KEY");
    }

    // ----- Stage 7 phase 7c: viewpoint adaptation + read/write rules (criterion 4) ------

    #[test]
    fn write_through_a_box_receiver_is_dl1604() {
        let e = errors("module m\ntype P { x: Int }\nfn f(p: box P) { p.x = 1 }\n");
        assert!(e.contains(&"DL1604".to_string()), "{e:?}");
    }

    #[test]
    fn write_through_a_val_defaulted_param_is_dl1604() {
        // No written rcap: `P` is a record of only-val fields, so the param defaults `val` —
        // deeply immutable, not writable.
        let e = errors("module m\ntype P { x: Int }\nfn f(p: P) { p.x = 1 }\n");
        assert!(e.contains(&"DL1604".to_string()), "{e:?}");
    }

    #[test]
    fn write_through_a_ref_receiver_is_clean() {
        let c = check("module m\ntype P { x: Int }\nfn f(p: ref P) { p.x = 1 }\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn field_access_through_tag_is_dl1604() {
        let e = errors("module m\ntype P { x: Int }\nfn f(p: tag P) -> Int { p.x }\n");
        assert!(e.contains(&"DL1604".to_string()), "{e:?}");
    }

    #[test]
    fn field_read_through_box_is_clean() {
        let c = check("module m\ntype P { x: Int }\nfn f(p: box P) -> Int { p.x }\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn push_on_a_val_defaulted_list_param_is_dl1604() {
        // `List[Int]` defaults `val` (spec §2): a parameter so typed is immutable data.
        let e = errors("module m\nfn f(xs: List[Int]) { xs.push(1) }\n");
        assert!(e.contains(&"DL1604".to_string()), "{e:?}");
    }

    #[test]
    fn push_on_a_ref_list_param_is_clean() {
        let c = check("module m\nfn f(xs: ref List[Int]) { xs.push(1) }\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn free_form_push_gets_the_same_write_rule_as_method_push() {
        // `push(xs, v)` and `xs.push(v)` are the same mutation; the write rule must not be
        // dodgeable by spelling (kitchen rule: hunt the skip branch).
        let e = errors("module m\nfn f(xs: List[Int]) { push(xs, 1) }\n");
        assert!(e.contains(&"DL1604".to_string()), "{e:?}");
        let c = check("module m\nfn g(xs: ref List[Int]) { push(xs, 1) }\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn build_and_return_lifts_a_fresh_unescaped_local() {
        // The bread-and-butter pattern: build a list mutably, return it at the (val-defaulted)
        // return type. The local is fresh-born and never escaped, so the lift is sound —
        // mutating it via `push` is receiver use, not an escape.
        let c = check(
            "module m\nfn build(n: Int) -> List[Int] {\n\
             let xs = [0]\n\
             var i = 0\n\
             while i < n { xs.push(i)\ni = i + 1 }\n\
             xs\n}\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn an_escaped_local_cannot_lift_at_return() {
        // Passing xs to a call could retain an alias; returning it as (defaulted) val after
        // that would let the caller and the retained alias disagree about immutability.
        let e = errors(
            "module m\nfn sink(xs: ref List[Int]) { }\n\
             fn f() -> List[Int] {\n\
             let xs = [1]\n\
             sink(xs)\n\
             xs\n}\n",
        );
        assert!(e.contains(&"DL1603".to_string()), "{e:?}");
    }

    #[test]
    fn storing_an_aliased_ref_where_iso_is_demanded_is_dl1603_with_consume_hint() {
        let c = check(
            "module m\nfn f() {\n\
             let xs: ref List[Int] = [1]\n\
             let ys: iso List[Int] = xs\n}\n",
        );
        let d = c.diagnostics.iter().find(|d| d.code == "DL1603");
        assert!(d.is_some(), "{:?}", c.diagnostics);
    }

    #[test]
    fn a_val_lambda_capturing_a_ref_is_dl1603() {
        // Criterion: a `val` (sendable) claim cannot rest on a mutable capture (spec §3).
        let e = errors(
            "module m\nfn g() {\n\
             let xs: ref List[Int] = [1]\n\
             let f: val fn() -> Int = fn() -> Int { xs.len() }\n}\n",
        );
        assert!(e.contains(&"DL1603".to_string()), "{e:?}");
    }

    #[test]
    fn a_pure_lambda_is_val_and_flows_into_fn_params() {
        // Deviation 9: fn positions default `box`, so both val and ref closures pass; and an
        // all-val-capture lambda satisfies an explicit `val` demand.
        let c = check(
            "module m\nfn apply(f: fn(Int) -> Int, x: Int) -> Int { f(x) }\n\
             fn g() -> Int { apply(fn(n: Int) -> Int { n * 2 }, 3) }\n\
             fn h() {\n\
             let f: val fn(Int) -> Int = fn(n: Int) -> Int { n + 1 }\n}\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn passing_an_aliased_ref_list_where_the_param_defaults_val_is_dl1603() {
        // The laundering channel: a val parameter fed shared mutable state could later be
        // sent across an actor boundary as "immutable".
        let e = errors(
            "module m\nfn reader(xs: List[Int]) -> Int { xs.len() }\n\
             fn f() -> Int {\n\
             let xs: ref List[Int] = [1]\n\
             reader(xs)\n}\n",
        );
        assert!(e.contains(&"DL1603".to_string()), "{e:?}");
    }

    // ----- C64 / D62: a named fresh literal is still a fresh literal -------------------

    /// C64. `let p = P { x: 1 }` then `f(p)` was DL1603, while the SAME value inlined, returned from
    /// a call, or bound by a `match` was fine. Four spellings of one program, one refused — so the
    /// rule protected nothing, and extract-variable turned a working program into a compile error.
    #[test]
    fn a_let_bound_record_literal_may_be_passed_to_a_val_param() {
        let c = check(
            "module m
type P { x: Int }
fn f(p: P) -> Int { p.x }
             fn g() -> Int {
 let p = P { x: 1 }
 f(p)
}
",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn a_let_bound_list_literal_may_be_passed_to_a_val_param() {
        let c = check(
            "module m
fn reader(xs: List[Int]) -> Int { xs.len() }
             fn g() -> Int {
 let xs = [1, 2, 3]
 reader(xs)
}
",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    /// Passing it twice is fine: `val` is immutable and shareable, so two readers is exactly what it
    /// is for. Only WRITING after the lift is a problem.
    #[test]
    fn a_lifted_fresh_literal_may_be_shared_more_than_once() {
        let c = check(
            "module m
type P { x: Int }
fn f(p: P) -> Int { p.x }
             fn g() -> Int {
 let p = P { x: 1 }
 f(p) + f(p)
}
",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    /// **The load-bearing negative.** Lifting to `val` costs the caller its write access, and that is
    /// what makes the lift sound: `val` is immutable AND sendable, so the callee may keep it — hand
    /// it to an actor, store it. A later write through the local would invalidate a guarantee
    /// somebody else is relying on, so it is refused.
    #[test]
    fn writing_a_fresh_literal_after_lifting_it_to_val_is_refused() {
        let e = errors(
            "module m
type P { x: Int }
fn f(p: P) -> Int { p.x }
             fn g() -> Int {
 var p = P { x: 1 }
 let n = f(p)
 p.x = 5
 n
}
",
        );
        assert!(e.iter().any(|c| c == "DL1603" || c == "DL1604"), "a write after the lift must be refused: {e:?}");
    }

    /// A1 of the agent test campaign (2026-10-24): the refused write was reported at the write alone. The call that lifted
    /// the binding to `val` was accepted and nothing pointed at it, and the guide still said such a call is DL1603. The
    /// DL1604 now names the call, the callee and its parameter, labels the argument, and says what to write instead: a
    /// `box` parameter reads without keeping. For a record field and for a list method alike.
    #[test]
    fn a_write_refused_after_a_lift_names_the_call_that_lifted_it() {
        for (src, call_at) in [
            (
                "module m\nfn len_of(xs: List[Int]) -> Int { xs.len() }\nfn g() -> Int {\n let xs = [1, 2]\n let n = len_of(xs)\n xs.push(4)\n n\n}\n",
                "len_of(xs)",
            ),
            (
                "module m\ntype P { x: Int }\nfn f(p: P) -> Int { p.x }\nfn g() -> Int {\n var p = P { x: 1 }\n let n = f(p)\n p.x = 5\n n\n}\n",
                "f(p)",
            ),
            // Through a nested field, as an assignment's target and as a method's receiver: the refusal follows the
            // receiver to the binding at its root.
            (
                "module m\ntype Q { x: Int }\ntype P { q: Q }\nfn f(p: P) -> Int { p.q.x }\nfn g() -> Int {\n var p = P { q: Q { x: 1 } }\n let n = f(p)\n p.q.x = 5\n n\n}\n",
                "f(p)",
            ),
            (
                "module m\ntype P { items: List[Int] }\nfn f(p: P) -> Int { p.items.len() }\nfn g() -> Int {\n var p = P { items: [1] }\n let n = f(p)\n p.items.push(4)\n n\n}\n",
                "f(p)",
            ),
        ] {
            let c = check(src);
            let d = c.diagnostics.iter().find(|d| d.code == "DL1604").unwrap_or_else(|| panic!("{:?}", c.diagnostics));
            let arg_at = src.find(call_at).unwrap() + call_at.find('(').unwrap() + 1;
            let lift = d.spans.iter().find(|s| s.secondary).unwrap_or_else(|| panic!("no label at the lifting call: {d:?}"));
            assert_eq!(lift.span.start as usize, arg_at, "the label sits on the argument the call lifted: {d:?}");
            let callee = call_at.split('(').next().unwrap();
            assert!(d.message.contains(&format!("`{callee}`")), "the message names the callee: {}", d.message);
            assert!(d.message.contains("`box`"), "and the parameter a read-only callee can take instead: {}", d.message);
        }
    }

    /// And an AUTHOR-WRITTEN rcap is never lifted. `let xs: ref List[Int]` asked for write access;
    /// quietly demoting it to `val` so a call type-checks would override an annotation, which is the
    /// class of silent behaviour this language exists to refuse. This is the case that caught the
    /// first version of the fix.
    #[test]
    fn an_explicitly_ref_binding_is_not_lifted_even_when_freshly_built() {
        let e = errors(
            "module m
fn reader(xs: List[Int]) -> Int { xs.len() }
             fn f() -> Int {
 let xs: ref List[Int] = [1]
 reader(xs)
}
",
        );
        assert!(e.contains(&"DL1603".to_string()), "an explicit `ref` keeps its meaning: {e:?}");
    }

    /// RCAP-CTOR-1. A nullary constructor written into a field — `p.c = Red`, `n.next = None` — was refused DL1603, "an
    /// undetermined capability", while the same value in the literal, or through a `let`, was accepted: the capability
    /// pass knew a local, a function and a constant by name, and not a constructor. It now has its type's default
    /// capability, as `Some(1)` has. The control: a `ref` list stored into the same `val` field is still refused.
    #[test]
    fn a_nullary_constructor_stored_into_a_field_has_its_types_capability() {
        let fields = "module m
type Color = Red | Green
type P {
  c: Color,
  o: Option[Int],
  l: List[Int],
}
fn f() -> Int {
  var p = P { c: Green, o: Some(1), l: [] }
";
        for store in ["p.c = Red", "p.o = None", "p.c = Red\n  p.o = None\n  p.l = []"] {
            let e = errors(&format!("{fields}  {store}\n  1\n}}\n"));
            assert!(e.is_empty(), "`{store}` stores a value with no contents: {e:?}");
        }
        let e = errors(&format!("{fields}  let r: ref List[Int] = [1]\n  p.l = r\n  1\n}}\n"));
        assert!(e.contains(&"DL1603".to_string()), "a `ref` list is still not a `val` field's: {e:?}");
        // A local born of a nullary constructor takes the constructor called with fields, and the other way round —
        // the shape a first version of this fix refused (it made `None` a fresh `ref`, and `Some(2)` is `val`).
        for rebind in ["var o = None\n  o = Some(2)", "var o = Some(1)\n  o = None", "var c = Red\n  c = Green"] {
            let e = errors(&format!("{fields}  {rebind}\n  1\n}}\n"));
            assert!(e.is_empty(), "`{rebind}`: {e:?}");
        }
    }

    // ----- NE-02: the `val` container over `ref` contents ---------------------------------

    /// NE-02. `let xs: val C = [ … ]` with a `ref` element was refused DL1603 with **no repair**, a
    /// message that named nothing ("a fresh value whose contents forbid the lift"), and an
    /// `explain DL1603` about a `val` closure capturing a `ref` — a different case. The rule is
    /// right; everything that makes a rule learnable was missing.
    ///
    /// The refusal is unchanged in OUTCOME. What is tested here is that it now points at the
    /// element, says why, and carries a way out.
    #[test]
    fn a_val_container_over_ref_contents_names_the_element_and_offers_a_repair() {
        let src = "module m\nfn f() {\n let a: ref List[Int] = [1, 2]\n let rows: val List[List[Int]] = [a]\n}\n";
        let c = check(src);
        let d = c
            .diagnostics
            .iter()
            .find(|d| d.code == "DL1603")
            .unwrap_or_else(|| panic!("the refusal must stand: {:?}", c.diagnostics));

        // It says what the writer has to decide, not only that a rule was broken.
        assert!(
            d.message.contains("deeply immutable"),
            "the message must say why a `val` container needs `val` contents: {}",
            d.message
        );
        // It points at the element that forbids the lift. The primary span is the binding; the
        // secondary one is the offending element, and a reader with ten elements needs that.
        let blamed =
            d.spans.iter().find(|s| s.secondary).unwrap_or_else(|| panic!("the element must be pointed at: {:?}", d.spans));
        assert!(
            blamed.label.as_deref().unwrap_or("").contains("`ref`"),
            "and the label must name its capability: {:?}",
            blamed.label
        );
        let elem = &src[blamed.span.start as usize..blamed.span.end as usize];
        assert_eq!(elem, "a", "the span must cover the element, not the whole literal");

        // And a way out: `safe`, because deleting an annotation the author wrote is a judgement
        // about intent — `delulu fix` applies only `exact` repairs and will not do this one.
        let r = d
            .repairs
            .iter()
            .find(|r| r.id == "drop-val-annotation")
            .unwrap_or_else(|| panic!("a repair must be offered: {:?}", d.repairs));
        assert_eq!(r.confidence, delulu_diag::Confidence::Safe);
        assert!(!r.authority_widening, "dropping an rcap annotation is not an authority change");
        assert_eq!(r.edits.len(), 1);
        let e = &r.edits[0];
        assert_eq!(
            &src[e.start_byte as usize..e.end_byte as usize],
            ": val List[List[Int]]",
            "the WHOLE annotation goes: an annotated `List[List[Int]]` still defaults to `val`"
        );
        // The repair, applied, produces a program that checks. A repair that does not is worse than
        // none, because it looks like progress.
        let mut fixed = src.to_string();
        fixed.replace_range(e.start_byte as usize..e.end_byte as usize, &e.insert);
        let after = check(&fixed);
        assert!(!after.has_errors(), "the repair must actually fix it — got {:?} for:\n{fixed}", after.diagnostics);
    }

    /// The control, and the reason the rule is not "reject `val` containers": a `val` container of
    /// immutable data is accepted, and so is one built from a fresh literal, which lifts on its own.
    #[test]
    fn a_val_container_of_val_contents_is_still_accepted() {
        let c = check("module m\nfn f() {\n let xs: val List[Int] = [1, 2, 3]\n}\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        let c2 = check("module m\nfn f() {\n let rows: val List[List[Int]] = [[1], [2]]\n}\n");
        assert!(!c2.has_errors(), "a fresh inner literal lifts: {:?}", c2.diagnostics);
    }

    /// The enrichment must not leak into the OTHER DL1603 cases. A `val` closure over a `ref`
    /// capture is the case the explanation always described, and it has no element to blame and no
    /// annotation whose removal would fix it.
    #[test]
    fn the_closure_case_keeps_its_own_shape() {
        let c = check(
            "module m\nfn g() {\n\
             let xs: ref List[Int] = [1]\n\
             let f: val fn() -> Int = fn() -> Int { xs.len() }\n}\n",
        );
        let d = c.diagnostics.iter().find(|d| d.code == "DL1603").expect("still DL1603");
        assert!(
            d.repairs.iter().all(|r| r.id != "drop-val-annotation"),
            "the closure case must not be offered the container repair: {:?}",
            d.repairs
        );
    }

    // ===== C12 · a diagnostic names the types it is about ==================================
    //
    // `Type::Record`/`Type::Sum` store a table INDEX, and the printer had no table, so every
    // nominal type in every message read `T11`. The ledger carried this as "does not reproduce"
    // on the strength of a re-test that used `Int` and `Str` — types that print themselves.

    fn messages(src: &str) -> String {
        check(src).diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("\n")
    }

    /// C12 exactly as it was written down: two PRELUDE sums inside one generic. This is the
    /// reproduction the "does not reproduce" verdict was supposed to have run.
    #[test]
    fn a_mismatch_between_two_prelude_sums_names_both_of_them() {
        let m = messages(
            "module m
fn take_io(r: Result[Str, IoErr]) -> Str { match r { Ok(s) => s, Err(_e) => \"io\" } }
             pub fn fetch(h: Cap[Http]) -> Str ! {Net} { take_io(h.get(\"https://example.com\")) }
",
        );
        assert!(m.contains("Result[Str, IoErr]"), "the expected type must be named: {m}");
        assert!(m.contains("Result[Str, NetErr]"), "the found type must be named: {m}");
        assert!(!m.contains("T0"), "no table index may survive into a message: {m}");
    }

    /// And the case an author hits constantly, which the finding never mentioned: their OWN
    /// types. `expected T11, found T12` is the same defect with the blast radius the filed
    /// version missed.
    #[test]
    fn a_mismatch_between_two_user_declared_types_names_both_of_them() {
        let m = messages(
            "module m
type Celsius { v: Float }
type Fahrenheit { v: Float }
type Verdict = Cold | Hot
type Status = Up | Down
fn want_c(c: Celsius) -> Float { c.v }
fn want_v(v: Verdict) -> Int { match v { Cold => 0, Hot => 1 } }
             pub fn main() -> Float {
 let f = Fahrenheit { v: 1.0 }
 let s = Up
 let _ = want_v(s)
 want_c(f)
}
",
        );
        assert!(m.contains("expected `Celsius`, found `Fahrenheit`"), "{m}");
        assert!(m.contains("expected `Verdict`, found `Status`"), "{m}");
    }

    /// The nesting matters: a name has to survive being wrapped. A printer fixed only at the top
    /// level would still say `List[T11]`.
    #[test]
    fn a_named_type_survives_nesting_inside_a_generic() {
        let m = messages(
            "module m
type Sample { v: Int }
fn want(xs: List[Sample]) -> Int { xs.len() }
             pub fn main() -> Int { want([1]) }
",
        );
        assert!(m.contains("List[Sample]"), "the name must survive nesting: {m}");
    }

    /// The fallback is the skip branch, so it is witnessed rather than assumed. When no name is
    /// available the printer must produce something that CANNOT be mistaken for a type an author
    /// wrote — `T11` could be; `<type #11>` cannot.
    #[test]
    fn an_unnameable_type_renders_as_visibly_unresolved_not_as_a_plausible_name() {
        use crate::ty::{NoTypeNames, Type, TypeDefId};
        let t = Type::List(Box::new(Type::Sum(TypeDefId(11), vec![])));
        let s = t.show(&NoTypeNames).to_string();
        assert_eq!(s, "List[<type #11>]", "an unresolved name must announce itself");
    }

    #[test]
    fn a_fresh_literal_argument_satisfies_a_val_param() {
        let c = check(
            "module m\nfn reader(xs: List[Int]) -> Int { xs.len() }\n\
             fn f() -> Int { reader([1, 2, 3]) }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn viewpoint_write_requires_the_adapted_receiver_to_be_writable() {
        // p: ref Outer, Outer.inner declared `box Inner` — writing inner.x goes through
        // ref ▷ box = box, which is not writable.
        let e = errors(
            "module m\ntype Inner { x: Int }\ntype Outer { inner: box Inner }\n\
             fn f(p: ref Outer) { p.inner.x = 1 }\n",
        );
        assert!(e.contains(&"DL1604".to_string()), "{e:?}");
    }

    #[test]
    fn recover_lifts_a_mutable_build_to_iso_here_already() {
        // The 7c half of criterion 3: the lift itself (env restriction lands in 7d).
        let c = check(
            "module m\nfn f() {\n\
             let xs: iso List[Int] = recover { let ys = [1]\nys.push(2)\nys }\n}\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    // ----- Stage 7 phase 7d: consume flow analysis + the recover boundary ---------------

    #[test]
    fn use_after_consume_is_dl1602_with_the_consume_site() {
        let c = check(
            "module m\nfn f() {\n\
             let xs: iso List[Int] = recover { [1] }\n\
             let ys: iso List[Int] = consume xs\n\
             let n = xs.len()\n}\n",
        );
        let d = c.diagnostics.iter().find(|d| d.code == "DL1602").expect("DL1602 expected");
        assert!(d.spans.iter().any(|s| s.secondary), "carries the consume site: {d:?}");
    }

    #[test]
    fn double_consume_is_dl1602() {
        let e = errors(
            "module m\nfn sink(v: iso List[Int]) { }\n\
             fn f() {\n\
             let xs: iso List[Int] = recover { [1] }\n\
             sink(consume xs)\n\
             sink(consume xs)\n}\n",
        );
        assert!(e.contains(&"DL1602".to_string()), "{e:?}");
    }

    #[test]
    fn consume_in_one_branch_kills_the_binding_after_the_join() {
        // Possibly-consumed is dead: the unique reference may already have been transferred.
        let e = errors(
            "module m\nfn sink(v: iso List[Int]) { }\n\
             fn f(c: Bool) {\n\
             let xs: iso List[Int] = recover { [1] }\n\
             if c { sink(consume xs) } else { }\n\
             let n = xs.len()\n}\n",
        );
        assert!(e.contains(&"DL1602".to_string()), "{e:?}");
    }

    #[test]
    fn consume_inside_a_loop_is_loop_carried_dead() {
        // By the second iteration the binding is already gone; the consume itself is refused.
        let e = errors(
            "module m\nfn sink(v: iso List[Int]) { }\n\
             fn f(c: Bool) {\n\
             let xs: iso List[Int] = recover { [1] }\n\
             while c { sink(consume xs) }\n}\n",
        );
        assert!(e.contains(&"DL1602".to_string()), "{e:?}");
    }

    #[test]
    fn assignment_revives_a_consumed_var() {
        let c = check(
            "module m\nfn sink(v: iso List[Int]) { }\n\
             fn f() {\n\
             var xs: iso List[Int] = recover { [1] }\n\
             sink(consume xs)\n\
             xs = recover { [2] }\n\
             let n = xs.len()\n}\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn use_before_consume_in_straight_line_is_clean() {
        let c = check(
            "module m\nfn sink(v: iso List[Int]) { }\n\
             fn f() {\n\
             let xs: iso List[Int] = recover { [1] }\n\
             let n = xs.len()\n\
             sink(consume xs)\n}\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn recover_referencing_an_outer_ref_is_dl1605() {
        // Criterion 3's reject half: mutable state must not leak into the re-proved region.
        let e = errors(
            "module m\nfn f() {\n\
             let outer: ref List[Int] = [1]\n\
             let xs: iso List[Int] = recover { outer }\n}\n",
        );
        assert!(e.contains(&"DL1605".to_string()), "{e:?}");
    }

    #[test]
    fn recover_referencing_an_outer_val_is_clean() {
        let c = check(
            "module m\nfn f(seed: Int) {\n\
             let xs: iso List[Int] = recover { [seed, seed + 1] }\n}\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn recover_may_consume_an_outer_iso_in() {
        let c = check(
            "module m\nfn f() {\n\
             let xs: iso List[Int] = recover { [1] }\n\
             let ys: iso List[Int] = recover { let zs = consume xs\nzs }\n}\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn a_lambda_inside_recover_cannot_capture_an_outer_ref() {
        // The closure skip branch: the boundary applies through a capture, not just a
        // direct reference.
        let e = errors(
            "module m\nfn f() {\n\
             let outer: ref List[Int] = [1]\n\
             let g: val fn() -> Int = recover val { fn() -> Int { outer.len() } }\n}\n",
        );
        assert!(e.contains(&"DL1605".to_string()), "{e:?}");
    }

    #[test]
    fn consuming_a_capture_inside_a_closure_is_refused() {
        // A closure may run any number of times; each run would kill the same binding.
        let e = errors(
            "module m\nfn sink(v: iso List[Int]) { }\n\
             fn f() {\n\
             let xs: iso List[Int] = recover { [1] }\n\
             let g = fn() { sink(consume xs) }\n}\n",
        );
        assert!(e.contains(&"DL1602".to_string()), "{e:?}");
    }

    // ----- Stage 7 phase 7e: actor declarations (T-Actor/Ctor/Behavior/SyncMethod) ------

    const COUNTER: &str = "module m\n\
        actor Counter {\n\
        var count: Int\n\
        let label: Str\n\
        new(start: Int, label: Str) { self.count = start\nself.label = label }\n\
        be add(n: Int) { self.count = self.count + n }\n\
        fn doubled() -> Int { self.count * 2 }\n\
        }\n";

    #[test]
    fn a_well_formed_actor_checks_clean() {
        let c = check(COUNTER);
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        // Members register as Actor.member facts.
        assert!(c.result.facts.contains_key("Counter.add"), "behavior facts registered");
        assert!(c.result.facts.contains_key("Counter.new"), "ctor facts registered");
    }

    #[test]
    fn a_ref_behavior_param_is_dl1601() {
        let e = errors(
            "module m\nactor A { var xs: List[Int]\nnew() { self.xs = [] }\n\
             be feed(v: ref List[Int]) { } }\n",
        );
        assert!(e.contains(&"DL1601".to_string()), "{e:?}");
    }

    #[test]
    fn a_val_defaulted_behavior_param_is_clean() {
        // List[Int] defaults val — sendable; Int/Str default val — sendable.
        let c = check(
            "module m\nactor A { var total: Int\nnew() { self.total = 0 }\n\
             be feed(vs: List[Int], name: Str) { self.total = vs.len() } }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn a_pyobj_behavior_param_is_dl1601_with_the_pinning_explanation() {
        // Acceptance criterion 11: PyObj is actor-pinned (invariant 36 — CPython affinity).
        let c = check("module m\nactor A { var n: Int\nnew() { self.n = 0 }\nbe feed(p: PyObj) { } }\n");
        let d = c.diagnostics.iter().find(|d| d.code == "DL1601").expect("DL1601 expected");
        assert!(d.message.contains("pinned"), "the pinning explanation: {}", d.message);
        assert!(d.message.contains("CPython"), "names the affinity: {}", d.message);
    }

    #[test]
    fn undecidable_param_sendability_is_dl1601() {
        // A bare generic parameter: sendability cannot be established — never guessed.
        let e = errors("module m\nactor Cell[T] { var n: Int\nnew() { self.n = 0 }\nbe put(v: T) { } }\n");
        assert!(e.contains(&"DL1601".to_string()), "{e:?}");
    }

    #[test]
    fn a_written_val_generic_param_is_sendable() {
        // The Promise pattern (spec §8): `val T` is sendable by annotation.
        let c = check("module m\nactor Cell[T] { var n: Int\nnew() { self.n = 0 }\nbe put(v: val T) { } }\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn a_non_tag_rcap_on_an_actor_type_is_dl1607() {
        let c = check(&format!("{COUNTER}fn f(a: ref Counter) {{ }}\n"));
        let d = c.diagnostics.iter().find(|d| d.code == "DL1607").expect("DL1607 expected");
        assert!(!d.repairs.is_empty(), "carries the exact normalize repair");
    }

    #[test]
    fn a_bare_actor_type_is_implicitly_tag_and_clean() {
        let c = check(&format!("{COUNTER}fn f(a: Counter) {{ }}\n"));
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn an_external_sync_call_on_an_actor_reference_is_dl1604() {
        // T-SyncMethod: outsiders hold tag; messages are the only cross-actor interface.
        let e = errors(&format!("{COUNTER}fn f(a: Counter) -> Int {{ a.doubled() }}\n"));
        assert!(e.contains(&"DL1604".to_string()), "{e:?}");
    }

    #[test]
    fn a_sync_call_from_self_is_clean_and_carries_the_row() {
        let c = check(
            "module m\nactor A {\n\
             var n: Int\n\
             new() { self.n = 0 }\n\
             be report(out: Cap[Console]) ! {Write} { out.println(str(self.describe())) }\n\
             fn describe() -> Int { self.n }\n\
             }\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn field_access_through_an_actor_reference_is_dl1604() {
        // An outsider's actor reference is tag: no field access at all.
        let e = errors(&format!("{COUNTER}fn f(a: Counter) -> Int {{ a.count }}\n"));
        assert!(e.contains(&"DL1604".to_string()), "{e:?}");
    }

    #[test]
    fn a_constructor_that_misses_a_field_is_refused() {
        let e = errors("module m\nactor A { var x: Int\nlet y: Str\nnew(x: Int) { self.x = x } }\n");
        assert!(e.contains(&"DL0405".to_string()), "{e:?}");
    }

    #[test]
    fn a_behavior_with_an_undeclared_effect_is_dl0501() {
        let e = errors(
            "module m\nactor A { var n: Int\nnew() { self.n = 0 }\n\
             be log(out: Cap[Console]) { out.println(\"x\") } }\n",
        );
        assert!(e.contains(&"DL0501".to_string()), "{e:?}");
    }

    #[test]
    fn stringifying_an_actor_reference_is_refused() {
        // Actor references are opaque identity (tag) — no str, no ==.
        let e = errors(&format!("{COUNTER}fn f(a: Counter) -> Str {{ str(a) }}\n"));
        assert!(e.contains(&"DL0604".to_string()), "{e:?}");
    }

    // ----- Stage 7 phase 7f: Async + T-Spawn/T-Send (causal rows, criteria 2 & 5) -------

    #[test]
    fn spawn_and_send_check_clean_under_async_and_carry_the_causal_edge() {
        let c = check(&format!(
            "{COUNTER}fn go() ! {{Async}} {{\n\
             let a = spawn Counter(0, \"c\")\n\
             a.add(5)\n}}\n"
        ));
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        assert!(c.result.facts["go"].effects.contains(&Effect::Async), "Async in go's row");
        // The causal edge for `delulu why` (criterion 5): send sites are callees.
        assert!(c.result.facts["go"].callees.contains("Counter.add"), "{:?}", c.result.facts["go"].callees);
        assert!(c.result.facts["go"].callees.contains("Counter.new"));
    }

    #[test]
    fn spawn_without_async_in_the_row_is_dl0501() {
        let e = errors(&format!("{COUNTER}fn go() {{\nlet a = spawn Counter(0, \"c\")\n}}\n"));
        assert!(e.contains(&"DL0501".to_string()), "{e:?}");
    }

    #[test]
    fn criterion5_a_send_site_must_cover_the_behaviors_row() {
        // The behavior is !{Write}; a send from an !{Async}-only function is DL0501 — the
        // effect system and the actor system are ONE system (invariant 35).
        let src = "module m\n\
            actor Logger {\n\
            var out: Cap[Console]\n\
            new(out: Cap[Console]) { self.out = out }\n\
            be log(msg: Str) ! {Write} { self.out.println(msg) }\n\
            }\n";
        let e = errors(&format!("{src}fn go(l: Logger) ! {{Async}} {{ l.log(\"x\") }}\n"));
        assert!(e.contains(&"DL0501".to_string()), "{e:?}");
        let c = check(&format!("{src}fn go(l: Logger) ! {{Async, Write}} {{ l.log(\"x\") }}\n"));
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn a_constructor_row_is_the_spawners_row() {
        // T-Spawn: row {Async} ∪ row(A.new) — a Read-ing constructor makes the spawner Read.
        let src = "module m\n\
            actor Loader {\n\
            var data: Str\n\
            new(fs: Cap[FsRead]) ! {Read} { self.data = \"\" }\n\
            }\n";
        let e = errors(&format!("{src}fn go(fs: Cap[FsRead]) ! {{Async}} {{ let a = spawn Loader(fs) }}\n"));
        assert!(e.contains(&"DL0501".to_string()), "{e:?}");
        let c = check(&format!("{src}fn go(fs: Cap[FsRead]) ! {{Async, Read}} {{ let a = spawn Loader(fs) }}\n"));
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn criterion2_sending_a_ref_list_is_dl1601() {
        let src = "module m\n\
            actor Sink { var n: Int\nnew() { self.n = 0 }\nbe feed(vs: List[Int]) { } }\n";
        let e = errors(&format!(
            "{src}fn go(s: Sink) ! {{Async}} {{\n\
             let xs: ref List[Int] = [1]\n\
             s.feed(xs)\n}}\n"
        ));
        assert!(e.contains(&"DL1601".to_string()), "{e:?}");
    }

    #[test]
    fn criterion2_an_unconsumed_iso_gets_dl1601_with_the_exact_consume_repair() {
        let src = "module m\n\
            actor Sink { var n: Int\nnew() { self.n = 0 }\nbe take(vs: iso List[Int]) { } }\n";
        let c = check(&format!(
            "{src}fn go(s: Sink) ! {{Async}} {{\n\
             let xs: iso List[Int] = recover {{ [1] }}\n\
             s.take(xs)\n}}\n"
        ));
        let d = c.diagnostics.iter().find(|d| d.code == "DL1601").expect("DL1601 expected");
        let r = d.repairs.first().expect("the exact consume repair");
        assert_eq!(r.edits[0].insert, "consume ");
    }

    #[test]
    fn criterion2_a_consumed_iso_crosses_and_the_sender_loses_it() {
        let src = "module m\n\
            actor Sink { var n: Int\nnew() { self.n = 0 }\nbe take(vs: iso List[Int]) { } }\n";
        let c = check(&format!(
            "{src}fn go(s: Sink) ! {{Async}} {{\n\
             let xs: iso List[Int] = recover {{ [1] }}\n\
             s.take(consume xs)\n}}\n"
        ));
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        // …and any later use is DL1602 (the binding is dead — the list is GONE).
        let e = errors(&format!(
            "{src}fn go(s: Sink) ! {{Async}} {{\n\
             let xs: iso List[Int] = recover {{ [1] }}\n\
             s.take(consume xs)\n\
             let n = xs.len()\n}}\n"
        ));
        assert!(e.contains(&"DL1602".to_string()), "{e:?}");
    }

    #[test]
    fn spawn_of_an_unknown_actor_is_dl0301() {
        let e = errors("module m\nfn go() ! {Async} { let a = spawn Ghost(1) }\n");
        assert!(e.contains(&"DL0301".to_string()), "{e:?}");
    }

    // ----- D-V2-19 (P1-F1): no DL0404 cascade after DL0301, by poison propagation -------

    #[test]
    fn an_unknown_callee_is_dl0301_alone() {
        for src in [
            "module m\nfn main() -> Int {\n  f(1)\n}\n",
            "module m\nfn main() -> Int {\n  let g = f\n  g(1)\n}\n",
            "module m\nfn main() -> Int {\n  f(1)(2)\n}\n",
        ] {
            assert_eq!(errors(src), vec!["DL0301".to_string()], "{src}");
        }
    }

    #[test]
    fn a_generic_callee_is_still_dl0404() {
        // The witness that the suppression is not "any inference variable": this program has no
        // earlier error, and it must stay refused with the same code (D-V2-19 acceptance).
        let e = errors("module m\nfn apply[F](f: F, x: Int) {\n  f(x)\n}\n");
        assert_eq!(e, vec!["DL0404".to_string()], "{e:?}");
    }

    // ----- Stage 7 phase 7j: Promise[T] row plumbing (criterion 9, spec §8) -------------

    #[test]
    fn criterion9_an_effectful_callback_surfaces_in_the_callers_row() {
        // then's send site carries {Async} ∪ e — the R-4 law applied to a stdlib actor.
        let src = |row: &str| {
            format!(
                "module p\nfn go(out: Cap[Console]) ! {row} {{\n\
                 let pr = spawn Promise()\n\
                 pr.then(fn(v: val Str) ! {{Write}} {{ out.println(v) }})\n\
                 pr.fulfill(\"hi\")\n}}\n"
            )
        };
        let e = errors(&src("{Async}"));
        assert!(e.contains(&"DL0501".to_string()), "the callback's Write must surface: {e:?}");
        let c = check(&src("{Async, Write}"));
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn criterion9_a_pure_callback_keeps_the_caller_at_async_only() {
        let c = check(
            "module p\nfn go() ! {Async} {\n\
             let pr = spawn Promise()\n\
             pr.then(fn(v: val Int) { })\n\
             pr.fulfill(7)\n}\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn criterion9_fulfill_sites_charge_async_only() {
        // fulfill's `e` binds at THEN sites (no fulfill argument can constrain it); charging
        // fulfill callers for an unconstrainable tail would refuse every fulfill-only fn.
        let c = check(
            "module p\nfn feed() ! {Async} {\n\
             let pr = spawn Promise()\n\
             pr.fulfill(\"data\")\n}\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn async_is_an_ordinary_row_citizen() {
        // Row polymorphism, manifests, `why` — Async obeys every row rule; here: it flows
        // through a row-polymorphic higher-order function like any effect.
        let c = check(&format!(
            "{COUNTER}fn apply[e](f: fn() -> Unit ! e) ! e {{ f() }}\n\
             fn go(a: Counter) ! {{Async}} {{ apply(fn() ! {{Async}} {{ a.add(1) }}) }}\n"
        ));
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    // ===== Stage 8, phase 8a: `test` blocks + assert/assert_eq (spec §2, invariant 41) =====

    #[test]
    fn a_test_block_type_checks_with_test_root_and_asserts() {
        let c = check(
            "module m\nfn double(n: Int) -> Int { n * 2 }\n\
             test \"double doubles\" {\n  assert_eq(double(21), 42)\n  assert(double(0) == 0)\n}\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn a_test_row_bounds_its_body_like_a_fn_row() {
        // Undeclared Write inside a test — DL0501 with the same widening repair as a fn,
        // and the message names the TEST honestly, not a phantom "function".
        let c = check("module m\ntest \"writes\" {\n  let out = test_root.console()\n  out.println(\"hi\")\n}\n");
        let d = c.diagnostics.iter().find(|d| d.code == "DL0501").expect("DL0501 expected");
        assert!(d.message.contains("test \"writes\""), "honest wording: {}", d.message);
        assert!(
            d.repairs.iter().any(|r| r.id == "add_effect_to_row" && r.authority_widening),
            "the agent-facing repair must be present"
        );
        // With the row declared, the same body checks clean.
        let ok = check("module m\ntest \"writes\" ! {Write} {\n  let out = test_root.console()\n  out.println(\"hi\")\n}\n");
        assert!(!ok.has_errors(), "{:?}", ok.diagnostics);
    }

    #[test]
    fn a_test_declaring_an_unperformed_effect_warns_dl0502() {
        let c = check("module m\ntest \"lazy\" ! {Write} {\n  assert(true)\n}\n");
        assert!(c.diagnostics.iter().any(|d| d.code == "DL0502" && d.message.contains("test \"lazy\"")), "{:?}", c.diagnostics);
    }

    #[test]
    fn assert_eq_on_a_secret_is_dl0605_r5_holds_in_tests() {
        // "Comparing secrets in tests is refused like everywhere else" (spec §2).
        let e = errors("module m\nfn f(a: Secret[Str], b: Secret[Str]) { assert_eq(a, b) }\n");
        assert!(e.contains(&"DL0605".to_string()), "{e:?}");
    }

    #[test]
    fn assert_takes_exactly_one_bool() {
        let e = errors("module m\nfn f() { assert(1) }\n");
        assert!(!e.is_empty(), "assert(Int) must be a type error");
        let e2 = errors("module m\nfn f() { assert(true, false) }\n");
        assert!(e2.contains(&"DL0401".to_string()), "{e2:?}");
    }

    #[test]
    fn asserts_are_pure_a_rowless_test_stays_pure() {
        // Assertions add no effects: a test with no row and only asserts checks clean (pure).
        let c = check("module m\ntest \"pure\" {\n  assert_eq(1 + 1, 2)\n}\n");
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
    }

    #[test]
    fn a_broken_test_body_still_surfaces_at_check() {
        // THE KITCHEN RULE'S skip branch: "compiled out of builds" must never become
        // "diagnosed never" — a type error inside a test block is a check error.
        let c = check("module m\ntest \"broken\" {\n  let x: Int = \"not an int\"\n  assert(x == 0)\n}\n");
        assert!(c.has_errors(), "a broken test body must fail `delulu check`");
    }

    #[test]
    fn a_test_body_must_produce_unit() {
        let c = check("module m\ntest \"leaks a value\" {\n  41 + 1\n}\n");
        assert!(c.has_errors(), "a non-Unit tail in a test body must be refused");
    }

    // ===== Stage 8, phase 8b: the catalog layer (spec §6.1, invariant 39) ==============

    /// Criterion 7's seed, end to end on a REAL diagnostic: the slang catalog renders the
    /// human header from the site's typed args; the en-US human path is byte-identical to
    /// the pre-catalog renderer; and the machine envelope's `message` stays the in-code
    /// en-US prose — the envelope API cannot even see a catalog (invariant 39 by
    /// construction).
    #[test]
    fn criterion7_seed_dl0501_slang_human_vs_frozen_machine_envelope() {
        use delulu_diag::{envelope, render_human, render_human_localized, Catalog, Palette, SourceMap};
        let src = "module m\nfn greet(out: Cap[Console], n: Str) { out.println(n) }\n";
        let c = check(src);
        let d = c.diagnostics.iter().find(|d| d.code == "DL0501").expect("DL0501");
        assert!(d.args.iter().any(|(k, v)| k == "fn" && v.contains("greet")), "the site carries typed args: {:?}", d.args);

        let mut map = SourceMap::new();
        map.add_file("m.delulu", src);
        let slang = Catalog::delulu_slang();
        let human = render_human_localized(d, &map, &Palette::none(), Some(slang));
        assert!(human.contains("no cap 💀"), "slang voice renders: {human}");
        assert!(human.contains("function `greet`"), "{human}");
        assert!(human.contains("delulu explain E-DL0501"), "the explain pointer survives");

        // en-US human output: byte-identical with and without the catalog layer present.
        assert_eq!(
            render_human(d, &map),
            render_human_localized(d, &map, &Palette::none(), None),
            "the catalog layer must not move a single en-US byte"
        );

        // The machine envelope: en-US prose, catalog-blind.
        let env = envelope("check", &c.diagnostics, None, &map);
        let msg = env["diagnostics"][0]["message"].as_str().unwrap();
        assert!(msg.contains("performs effect"), "envelope message is en-US: {msg}");
        assert!(!msg.contains("no cap"), "slang can never reach the machine channel");
    }

    #[test]
    fn tests_leave_no_trace_in_authority_facts_invariant_38() {
        // The SAME module with and without a test block yields identical facts — tests are
        // compiled out, so authority reports cannot change (invariants 38 + 41).
        let with = check(
            "module m\nfn double(n: Int) -> Int { n * 2 }\n\
             test \"t\" ! {Write} {\n  let out = test_root.console()\n  out.println(str(double(2)))\n}\n",
        );
        let without = check("module m\nfn double(n: Int) -> Int { n * 2 }\n");
        assert!(!with.has_errors(), "{:?}", with.diagnostics);
        let mut a: Vec<_> = with.result.facts.keys().collect();
        let mut b: Vec<_> = without.result.facts.keys().collect();
        a.sort();
        b.sort();
        assert_eq!(a, b, "a test block must not add authority facts");
        assert_eq!(
            with.result.facts["double"].effects, without.result.facts["double"].effects,
            "existing facts must be untouched"
        );
    }

    // ----- MATCH-EXHAUST-1: a match covers every case at every depth -------------------------

    /// The types the exhaustiveness cases below match on.
    const MATCH_TYPES: &str = "module m\n\
        type Color = Red | Green | Blue\n\
        type Shape = Circle(Color) | Square(Int)\n\
        type P = P(Bool, Bool)\n\
        type Tree = Leaf | Node(Tree, Int, Tree)\n";

    /// `fn f(x: <ty>) -> Int { match x { <arms> } }` after the types.
    fn match_on(ty: &str, arms: &str) -> String {
        format!("{MATCH_TYPES}fn f(x: {ty}) -> Int {{\n  match x {{\n    {arms}\n  }}\n}}\n")
    }

    /// Each match leaves a case uncovered below its top level — or, for a literal, beside it — and is refused with the
    /// first such case named. Before, `check_exhaustive` asked only which constructors the arms named at the top, so
    /// each of these checked clean and then faulted at run time (DL0907, "checker guarantees exhaustiveness").
    #[test]
    fn a_match_leaving_a_case_inside_a_constructor_is_refused_naming_it() {
        let cases = [
            ("Option[Color]", "Some(Red) => 0,\n    Some(Blue) => 1,\n    None => 2,", "Some(Green)"),
            ("Shape", "Circle(Red) => 0,\n    Circle(Green) => 1,\n    Square(n) => n,", "Circle(Blue)"),
            ("Result[Option[Int], Str]", "Ok(Some(n)) => n,\n    Err(e) => 0,", "Ok(None)"),
            ("P", "P(true, _) => 0,\n    P(_, true) => 1,", "P(false, false)"),
            ("P", "P(true, true) => 0,\n    P(false, _) => 1,", "P(true, false)"),
            ("Option[Str]", "Some(\"a\") => 0,\n    None => 1,", "Some(_)"),
            ("Tree", "Leaf => 0,\n    Node(Leaf, n, Leaf) => n,", "Node(Node(_, _, _), _, _)"),
            ("Int", "0 => 0,\n    1 => 1,", "_"),
            ("Bool", "true => 1,", "false"),
            ("Str", "\"a\" => 0,", "_"),
        ];
        for (ty, arms, missing) in cases {
            let src = match_on(ty, arms);
            let c = check(&src);
            let errs: Vec<_> = c.diagnostics.iter().filter(|d| d.is_error()).collect();
            assert_eq!(errs.len(), 1, "one error for:\n{src}\n{errs:?}");
            assert_eq!(errs[0].code, "DL0407", "{src}");
            assert_eq!(errs[0].message, format!("non-exhaustive match: missing {missing}"), "{src}");
        }
    }

    /// Matches that cover every case — by naming each, by a field's `_` or name, by a later catch-all, through a recursive
    /// type — check clean, and a top-level miss is still named as it was (`missing None`).
    #[test]
    fn a_match_covering_every_case_at_every_depth_checks_clean() {
        let clean = [
            ("Option[Color]", "Some(Red) => 0,\n    Some(Green) => 1,\n    Some(Blue) => 2,\n    None => 3,"),
            ("Option[Color]", "Some(Red) => 0,\n    Some(_) => 1,\n    None => 2,"),
            ("Option[Int]", "Some(0) => 0,\n    Some(n) => n,\n    None => 1,"),
            ("Result[Option[Int], Str]", "Ok(Some(n)) => n,\n    Ok(None) => 0,\n    Err(_) => 1,"),
            ("P", "P(true, _) => 0,\n    P(_, true) => 1,\n    P(false, false) => 2,"),
            ("Tree", "Leaf => 0,\n    Node(Leaf, n, _) => n,\n    Node(Node(_, _, _), n, _) => n,"),
            ("Bool", "true => 1,\n    false => 0,"),
            ("Int", "0 => 0,\n    n => n,"),
            ("Shape", "Circle(Red) => 0,\n    other => 1,"),
        ];
        for (ty, arms) in clean {
            let src = match_on(ty, arms);
            assert_eq!(errors(&src), Vec::<String>::new(), "should check clean:\n{src}");
        }
        let c = check(&match_on("Option[Color]", "Some(Red) => 0,"));
        let msgs: Vec<_> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect();
        assert_eq!(msgs, ["non-exhaustive match: missing None"], "a top-level miss is named as before");
        // A pattern already refused is not searched: its match carries the one error that names it.
        let bad = match_on("Option[Color]", "Some(Purple) => 0,\n    None => 1,");
        assert_eq!(errors(&bad), ["DL0405"], "{bad}");
    }

    /// A match whose search outruns its limit is refused in words, never passed unproved: the pigeonhole principle for
    /// eight pigeons and seven holes — each arm one clause ruled out — covers every case, but proving it needs an
    /// exponential search; seven pigeons and six holes are proved within the limit. Under Miri, whose limit is ten
    /// thousand cells, the pair is five pigeons in four holes refused (43,367 cells to prove) and four in three proved
    /// (3,694).
    #[test]
    fn a_match_the_search_cannot_finish_is_refused_not_passed() {
        let php = |holes: usize| {
            let pigeons = holes + 1;
            let n = pigeons * holes;
            let mut rows: Vec<Vec<&str>> = Vec::new();
            for i in 0..pigeons {
                let mut r = vec!["_"; n];
                for h in 0..holes {
                    r[i * holes + h] = "false";
                }
                rows.push(r);
            }
            for h in 0..holes {
                for i in 0..pigeons {
                    for j in i + 1..pigeons {
                        let mut r = vec!["_"; n];
                        r[i * holes + h] = "true";
                        r[j * holes + h] = "true";
                        rows.push(r);
                    }
                }
            }
            let arms: Vec<String> = rows.iter().enumerate().map(|(k, r)| format!("    P({}) => {k},", r.join(", "))).collect();
            let fields = vec!["Bool"; n].join(", ");
            format!("module m\ntype P = P({fields})\nfn f(p: P) -> Int {{\n  match p {{\n{}\n  }}\n}}\n", arms.join("\n"))
        };
        let (proved, refused) = if cfg!(miri) { (3, 4) } else { (6, 7) };
        assert_eq!(errors(&php(proved)), Vec::<String>::new(), "{proved} holes are proved");
        let c = check(&php(refused));
        let msgs: Vec<_> = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| (d.code, d.message.as_str())).collect();
        assert_eq!(
            msgs,
            [("DL0407", "non-exhaustive match: the checker's search could not prove it covers every case within its limit")]
        );
    }
}

// ----- type-alias declarations are validated where they are written (C53/C54, ruling D47) ------

#[cfg(test)]
mod alias_declaration_tests {
    use super::check_source;

    fn errors(src: &str) -> Vec<String> {
        check_source(0, src).diagnostics.iter().filter(|d| d.is_error()).map(|d| d.code.to_string()).collect()
    }

    const MAIN: &str = "\nfn main(root: Root) ! {Write} {\n    let c = root.console()\n    c.println(\"x\")\n}\n";

    /// **A cyclic alias must be REFUSED, not crash the compiler.**
    ///
    /// `lower_type` expands an alias by recursing into its target, so a cycle is unbounded recursion.
    /// Each of these aborted the process with `has overflowed its stack` (exit `0xC00000FD`) as soon
    /// as the alias was USED — a hard crash on three lines of ordinary source, and a denial of
    /// service for anything that compiles code it did not write.
    ///
    /// Note what could not see it: a stack overflow aborts without printing `panicked at`, so the
    /// no-panic sweeps that match that message (D44c) were blind to it. Third time a gate has missed
    /// the failure it exists to catch.
    #[test]
    fn a_cyclic_type_alias_is_refused_at_its_declaration() {
        for (what, src) in [
            ("direct self-reference", "module m\ntype A = A\n"),
            ("two-step cycle", "module m\ntype A = B\ntype B = A\n"),
            ("three-step cycle", "module m\ntype A = B\ntype B = C\ntype C = A\n"),
            ("cycle through a generic argument", "module m\ntype A = List[A]\n"),
            ("cycle through a reference-capability wrapper", "module m\ntype A = iso A\n"),
            ("cycle through a function type", "module m\ntype A = fn(A) -> Int\n"),
        ] {
            let decl_only = errors(&format!("{src}{MAIN}"));
            assert!(
                decl_only.contains(&"DL0304".to_string()),
                "{what}: the cycle must be reported at the DECLARATION, even unused: {decl_only:?}"
            );
            // And with a use, which is the shape that used to crash rather than diagnose.
            let used = errors(&format!("{src}\nfn f(x: A) -> Int {{ 1 }}\n{MAIN}"));
            assert!(used.contains(&"DL0304".to_string()), "{what}: using it must still diagnose, never abort: {used:?}");
        }
    }

    /// The other half: an alias target must RESOLVE where it is written. `type Meters = Metres` — a
    /// typo — used to check clean, with DL0301 arriving only at a use site. In a library whose own
    /// code never uses the alias, that diagnostic landed on a consumer who did not make the mistake.
    #[test]
    fn an_unused_alias_to_an_unknown_type_is_refused_at_its_declaration() {
        for src in [
            "module m\ntype Meters = Metres\n",
            "module m\ntype X = (Nonexistent)\n",
            "module m\ntype Y = List[Nonexistent]\n",
            "module m\ntype Z = fn(Nonexistent) -> Int\n",
        ] {
            let got = errors(&format!("{src}{MAIN}"));
            assert!(
                got.contains(&"DL0301".to_string()),
                "an unused alias to an unknown type must be refused where it is written: {got:?}\n{src}"
            );
        }
    }

    /// The cases the fix must NOT break, and the ones a naive cycle check would.
    #[test]
    fn forward_references_chains_and_recursive_nominals_still_work() {
        // A forward reference: the alias is declared BEFORE its target. Resolution runs after the
        // whole module's type names are known, so this has to keep working.
        assert!(
            errors(&format!("module m\ntype Early = Late\ntype Late {{ a: Int }}\nfn f(x: Early) -> Int {{ x.a }}\n{MAIN}"))
                .is_empty(),
            "an alias may name a type declared later in the module"
        );
        // A long terminating chain. C16 verified 5000 of these resolve; the cycle check must not
        // mistake depth for a cycle.
        let mut chain = String::from("module m\ntype A0 = Int\n");
        for i in 1..200 {
            chain.push_str(&format!("type A{i} = A{}\n", i - 1));
        }
        chain.push_str("fn f(x: A199) -> Int { x + 1 }\n");
        assert!(errors(&format!("{chain}{MAIN}")).is_empty(), "a 200-deep terminating chain is legal");
        // Generic aliases.
        assert!(
            errors(&format!("module m\ntype Pair[T] = List[T]\nfn f(x: Pair[Int]) -> Int {{ 1 }}\n{MAIN}")).is_empty(),
            "a generic alias is legal"
        );
        // A RECURSIVE RECORD is legal and must not be confused with a cyclic alias: a record is
        // nominal and is never expanded, so resolution terminates.
        assert!(
            errors(&format!("module m\ntype Node {{ next: Option[Node], v: Int }}\nfn f(n: Node) -> Int {{ n.v }}\n{MAIN}"))
                .is_empty(),
            "a recursive RECORD is legal — only aliases expand"
        );
        // And a sum likewise.
        assert!(
            errors(&format!("module m\ntype Tree = Leaf | Branch(Tree)\nfn f(t: Tree) -> Int {{ 1 }}\n{MAIN}")).is_empty(),
            "a recursive SUM is legal for the same reason"
        );
    }

    /// `main`'s signature is the runtime's: no parameter, or one `Root` (P4-08's finding). Every
    /// shape that checked clean and then could not run is refused, with the code for its mistake;
    /// the shapes the runtime honours still check.
    #[test]
    fn main_takes_the_root_or_nothing() {
        let codes = |src: &str| -> Vec<&'static str> {
            let c = check_source(0, src);
            c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.code).collect()
        };
        for ok in [
            "module m\nfn main() {}\n",
            "module m\nfn main(root: Root) ! {Write} { root.console().println(\"x\") }\n",
            "module m\nfn main(r: Root) {}\n",
        ] {
            assert!(codes(ok).is_empty(), "{ok}: {:?}", codes(ok));
        }
        assert_eq!(
            codes("module m\nfn main(r: Cap[FsRead], w: Cap[FsWrite]) ! {Read, Write} { }\n"),
            vec!["DL0403", "DL0401"],
            "the benchmark's program: two parameters, and the first is not the Root"
        );
        assert_eq!(codes("module m\nfn main(n: Int) {}\n"), vec!["DL0401"]);
        assert_eq!(codes("module m\nfn main(root: Root, n: Int) {}\n"), vec!["DL0403"]);
        // A function that is not `main` may take anything.
        assert!(codes("module m\nfn helper(n: Int) -> Int { n }\nfn main() {}\n").is_empty());
    }
}

// ----- a pattern binding spelled like a constructor of the matched type (RW 2.26, D-V2-203) ------

#[cfg(test)]
mod constructor_binding_tests {
    use super::check_source;

    const MAIN: &str = "\nfn main(root: Root) ! {Write} {\n    let c = root.console()\n    c.println(\"x\")\n}\n";

    /// Each refusal: the code, the constructor named in the message, and the text the repair inserts.
    fn refusals(src: &str) -> Vec<(String, String, String)> {
        check_source(0, &format!("{src}{MAIN}"))
            .diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| {
                let insert = d.repairs.iter().flat_map(|r| r.edits.iter()).map(|e| e.insert.clone()).collect::<String>();
                (d.code.to_string(), d.message.clone(), insert)
            })
            .collect()
    }

    /// **RW 2.26.** A lowercase name in a pattern binds, so over `type T = foo | bar` the arms `foo => 1, bar => 2`
    /// matched every `T` with the first and answered 1 for `bar`, on both engines, with the checker silent. Before
    /// D-V2-203 every one of these checked clean.
    #[test]
    fn a_binding_spelled_like_a_constructor_of_the_matched_type_is_refused() {
        for (what, src, ctor, insert) in [
            (
                "a nullary constructor at the top",
                "module m\ntype T = foo | bar\nfn f(t: T) -> Int { match t { foo => 1, _ => 2 } }\n",
                "foo",
                "()",
            ),
            (
                "a constructor with a field",
                "module m\ntype T = empty | cell(Int)\nfn f(t: T) -> Int { match t { cell => 1 } }\n",
                "cell",
                "(_)",
            ),
            (
                "inside `Some`",
                "module m\ntype T = empty | cell(Int)\nfn f(o: Option[T]) -> Int { match o { Some(empty) => 1, _ => 0 } }\n",
                "empty",
                "()",
            ),
            (
                "a generic sum type",
                "module m\ntype Opt[A] = nothing | just(A, A)\nfn f(o: Opt[Int]) -> Int { match o { just => 1 } }\n",
                "just",
                "(_, _)",
            ),
        ] {
            let got = refusals(src);
            assert_eq!(got.len(), 1, "{what}: exactly one refusal, the binding's: {got:?}");
            let (code, message, edit) = &got[0];
            assert_eq!(code, "DL0302", "{what}: {message}");
            assert!(message.contains(&format!("`{ctor}` is a constructor of")), "{what}: names the constructor: {message}");
            assert_eq!(edit, insert, "{what}: the repair writes the constructor's call form");
        }
    }

    /// What stays as it was: a binding spelled like a constructor of ANOTHER type, the call form `foo()`, an ordinary
    /// binding, and capitalized constructors.
    #[test]
    fn a_binding_that_names_no_constructor_of_the_matched_type_checks() {
        for (what, src) in [
            (
                "another type's constructor",
                "module m\ntype T = foo | bar\ntype U = other | more\nfn f(u: U) -> Int { match u { foo => 1 } }\n",
            ),
            ("the call form", "module m\ntype T = foo | bar\nfn f(t: T) -> Int { match t { foo() => 1, bar() => 2 } }\n"),
            ("an ordinary binding", "module m\ntype T = foo | bar\nfn f(t: T) -> Int { match t { x => 1 } }\n"),
            (
                "capitalized constructors",
                "module m\ntype C = Red | Green\nfn f(c: C) -> Int { match c { Red => 1, green => 2 } }\n",
            ),
        ] {
            assert!(refusals(src).is_empty(), "{what} must check clean: {:?}", refusals(src));
        }
    }
}

// ----- an arm no value reaches (DL0413, D-V2-204) ------------------------------------------------

#[cfg(test)]
mod unreachable_arm_tests {
    use super::check_source;

    /// The line of each DL0413 with the line of the arm it names as completing the cover, and every error's code.
    fn dead_arms(src: &str) -> (Vec<(u32, Option<u32>)>, Vec<String>) {
        let c = check_source(0, src);
        let line_of = |at: u32| 1 + src[..at as usize].matches('\n').count() as u32;
        let lines = c
            .diagnostics
            .iter()
            .filter(|d| d.code == "DL0413")
            .map(|d| {
                assert!(!d.is_error(), "DL0413 is a warning: {}", d.message);
                let at = d.primary_span().expect("DL0413 points at the arm").start;
                let cover = d.spans.iter().find(|s| s.secondary).map(|s| line_of(s.span.start));
                (line_of(at), cover)
            })
            .collect();
        let errors = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.code.to_string()).collect();
        (lines, errors)
    }

    const TYPES: &str = "module m\ntype C = Red | Green | Blue\ntype P[A] = none | one(A) | two(A, A)\n";

    /// **D-V2-204.** Each match below checked clean, with no word, and its marked arm never ran: the first arm that
    /// matches wins on both engines. The line each warning must name is the arm's own.
    #[test]
    fn an_arm_no_value_reaches_warns_dl0413() {
        for (what, body, dead_line, cover_line) in [
            ("a name above a constructor", "fn f(c: C) -> Int { match c {\nx => 1,\nRed => 2,\n} }\n", 6, 5),
            ("a constructor twice", "fn f(c: C) -> Int { match c {\nRed => 1,\nRed => 2,\n_ => 3,\n} }\n", 6, 5),
            ("`Some(_)` above `Some(Red)`", "fn f(o: Option[C]) -> Int { match o {\nSome(_) => 1,\nNone => 2,\nSome(Red) => 3,\n} }\n", 7, 5),
            ("an integer twice", "fn f(n: Int) -> Int { match n {\n0 => 1,\n0 => 2,\n_ => 3,\n} }\n", 6, 5),
            ("a string twice", "fn f(s: Str) -> Int { match s {\n\"a\" => 1,\n\"a\" => 2,\n_ => 3,\n} }\n", 6, 5),
            ("`_` after `true` and `false`", "fn f(b: Bool) -> Int { match b {\ntrue => 1,\nfalse => 2,\n_ => 3,\n} }\n", 7, 6),
            ("`_` after every constructor", "fn f(c: C) -> Int { match c {\nRed => 1,\nGreen => 2,\nBlue => 3,\n_ => 4,\n} }\n", 8, 7),
            ("nested, two deep", "fn f(o: Option[Option[C]]) -> Int { match o {\nSome(Some(_)) => 1,\nSome(None) => 2,\nNone => 3,\nSome(Some(Blue)) => 4,\n} }\n", 8, 5),
            ("a field of a generic sum", "fn f(p: P[Int]) -> Int { match p {\ntwo(_, 0) => 1,\ntwo(x, y) => 2,\ntwo(1, 0) => 3,\n_ => 4,\n} }\n", 7, 5),
            ("`Ok(_)` above `Ok(1)`", "fn f(r: Result[Int, Str]) -> Int { match r {\nOk(_) => 1,\nOk(1) => 2,\nErr(_) => 3,\n} }\n", 6, 5),
        ] {
            let (lines, errors) = dead_arms(&format!("{TYPES}{body}"));
            assert!(errors.is_empty(), "{what}: the program still checks: {errors:?}");
            assert_eq!(lines, vec![(dead_line, Some(cover_line))], "{what}: one DL0413, at the dead arm, naming the arm that covers it");
        }
    }

    /// Every arm here is reached by some value, so none is reported: a constructor before `_`, literals before `_`, a
    /// narrower pattern above a wider one, and a pair of fields that differ in either.
    #[test]
    fn an_arm_some_value_reaches_is_not_reported() {
        for (what, body) in [
            ("constructors then `_`", "fn f(c: C) -> Int { match c {\nRed => 1,\nGreen => 2,\n_ => 3,\n} }\n"),
            (
                "the narrow above the wide",
                "fn f(o: Option[C]) -> Int { match o {\nSome(Red) => 1,\nSome(_) => 2,\nNone => 3,\n} }\n",
            ),
            ("literals then `_`", "fn f(n: Int) -> Int { match n {\n0 => 1,\n1 => 2,\n_ => 3,\n} }\n"),
            ("`true` and `false`", "fn f(b: Bool) -> Int { match b {\ntrue => 1,\nfalse => 2,\n} }\n"),
            (
                "fields that differ",
                "fn f(p: P[Int]) -> Int { match p {\ntwo(0, _) => 1,\ntwo(_, 0) => 2,\ntwo(_, _) => 3,\n_ => 4,\n} }\n",
            ),
            (
                "a lowercase constructor's call form",
                "fn f(p: P[Int]) -> Int { match p {\nnone() => 1,\none(_) => 2,\ntwo(_, _) => 3,\n} }\n",
            ),
        ] {
            let (lines, errors) = dead_arms(&format!("{TYPES}{body}"));
            assert!(errors.is_empty(), "{what}: {errors:?}");
            assert!(lines.is_empty(), "{what}: no arm is dead, but DL0413 named lines {lines:?}");
        }
    }
}

// ----- a binding never read (DL0414, D-V2-206) -----------------------------------------------------

#[cfg(test)]
mod unread_binding_tests {
    use super::check_source;

    /// Each DL0414 as (its line, the name it names), and every error's code.
    fn unread(src: &str) -> (Vec<(u32, String)>, Vec<String>) {
        let c = check_source(0, src);
        let line_of = |at: u32| 1 + src[..at as usize].matches('\n').count() as u32;
        let found = c
            .diagnostics
            .iter()
            .filter(|d| d.code == "DL0414")
            .map(|d| {
                assert!(!d.is_error(), "DL0414 is a warning: {}", d.message);
                let at = d.primary_span().expect("DL0414 points at the binding").start;
                let name = d.message.split('`').nth(1).unwrap_or_default().to_string();
                (line_of(at), name)
            })
            .collect();
        let errors = c.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.code.to_string()).collect();
        (found, errors)
    }

    const HEAD: &str = "module m\ntype P { a: Int }\n";

    /// **D-V2-206.** Each binding marked here is never read before its block ends, and each checked with no word. The
    /// warning names it at its own line: a `let`, a `var` only ever written, one shadowed before a read, one in an
    /// inner block, in a closure's body and in a loop's body, and the second of `let x = x + 1`.
    #[test]
    fn a_binding_never_read_warns_dl0414() {
        for (what, body, line, name) in [
            ("a `let`", "fn f() -> Int {\nlet x = 1\n0\n}\n", 4, "x"),
            ("a `var` only written", "fn f() -> Int {\nvar n = 0\nn = 5\n0\n}\n", 4, "n"),
            ("shadowed before a read", "fn f() -> Int {\nlet x = 1\nlet x = 2\nx\n}\n", 4, "x"),
            ("in an inner block", "fn f(b: Bool) -> Int {\nif b {\nlet y = 3\n0\n} else {\n1\n}\n}\n", 5, "y"),
            ("in a closure's body", "fn f() -> Int {\nlet g = fn() -> Int {\nlet z = 1\n0\n}\ng()\n}\n", 5, "z"),
            ("in a loop's body", "fn f() -> Int {\nfor i in [1, 2] {\nlet w = i\n}\n0\n}\n", 5, "w"),
            ("the second of `let x = x + 1`", "fn f() -> Int {\nlet x = 1\nlet x = x + 1\n0\n}\n", 5, "x"),
        ] {
            let (found, errors) = unread(&format!("{HEAD}{body}"));
            assert!(errors.is_empty(), "{what}: the program still checks: {errors:?}");
            assert_eq!(found, vec![(line, name.to_string())], "{what}: one DL0414, at the binding");
        }
    }

    /// **D-V2-207.** The repair `prefix-underscore` names the binding and every assignment to it `_x`. Applied to each
    /// shape above, the program checks with no DL0414 and no error, and a `var` only written has each write renamed.
    #[test]
    fn the_repair_names_the_binding_and_each_assignment_to_it_unread() {
        let apply = |src: &str| -> String {
            let c = check_source(0, src);
            let mut edits: Vec<(u32, String)> = c
                .diagnostics
                .iter()
                .filter(|d| d.code == "DL0414")
                .flat_map(|d| {
                    let r = d.repairs.iter().find(|r| r.id == "prefix-underscore").expect("DL0414 offers prefix-underscore");
                    assert!(r.requires_human && !r.authority_widening, "a human decides; nothing widens");
                    r.edits.iter().map(|e| {
                        assert_eq!(e.start_byte, e.end_byte, "an insertion");
                        (e.start_byte, e.insert.clone())
                    })
                })
                .collect();
            edits.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
            let mut out = src.to_string();
            for (at, insert) in edits {
                out.insert_str(at as usize, &insert);
            }
            out
        };
        for body in [
            "fn f() -> Int {\nlet x = 1\n0\n}\n",
            "fn f() -> Int {\nvar n = 0\nn = 5\nn = 6\n0\n}\n",
            "fn f() -> Int {\nlet x = 1\nlet x = 2\nx\n}\n",
            "fn f(b: Bool) -> Int {\nif b {\nlet y = 3\n0\n} else {\n1\n}\n}\n",
            "fn f() -> Int {\nvar n = 0\nlet g = fn() -> Int {\nn = 1\n0\n}\ng()\n}\n",
            "fn f() -> Int {\nfor i in [1, 2] {\nlet w = i\n}\n0\n}\n",
        ] {
            let fixed = apply(&format!("{HEAD}{body}"));
            let (found, errors) = unread(&fixed);
            assert!(errors.is_empty() && found.is_empty(), "the repaired program checks clean: {errors:?} {found:?}\n{fixed}");
        }
        assert!(
            apply(&format!("{HEAD}fn f() -> Int {{\nvar n = 0\nn = 5\nn = 6\n0\n}}\n")).contains("var _n = 0\n_n = 5\n_n = 6\n"),
            "each assignment is renamed with the binding"
        );
    }

    /// **D-V2-207, the capture.** Renaming `x` to `_x` changes what the program does when `_x` already means something
    /// inside the binding's scope: `let _x = 5`, `let x = 1`, then `_x` read — the renamed binding shadows the first,
    /// and the program printed 1 where it printed 5, and checked clean (the laptop's draft, 2026-11-02). So the repair
    /// is withheld whenever the name `_x` is read, written or bound between the binding and the end of its block, and
    /// offered when `_x` is met only before the binding (its own value among those) or after its block has closed.
    #[test]
    fn the_repair_is_withheld_where_the_new_name_is_already_spoken_for() {
        let offered = |src: &str| -> Vec<(String, bool)> {
            let c = check_source(0, src);
            assert!(!c.diagnostics.iter().any(|d| d.is_error()), "the program checks: {src}");
            c.diagnostics
                .iter()
                .filter(|d| d.code == "DL0414")
                .map(|d| {
                    let name = d.message.split('`').nth(1).unwrap_or_default().to_string();
                    (name, d.repairs.iter().any(|r| r.id == "prefix-underscore"))
                })
                .collect()
        };
        for (what, src) in [
            ("an earlier `_x` read after", "fn f() -> Int {\nlet _x = 5\nlet x = 1\n_x\n}\n"),
            ("a later `_x` that a write would reach", "fn f() -> Int {\nvar x = 0\nvar _x = 7\nx = 2\n_x\n}\n"),
            ("a parameter `_x` read after", "fn f(_x: Int) -> Int {\nlet x = 1\n_x\n}\n"),
            ("a function `_x` called after", "fn _x() -> Int {\n3\n}\nfn f() -> Int {\nlet x = 1\n_x()\n}\n"),
            ("a constant `_x` read after", "let _x: Int = 3\nfn f() -> Int {\nlet x = 1\n_x\n}\n"),
            ("`_x` read in a closure after", "fn f() -> Int {\nlet _x = 5\nlet x = 1\nlet g = fn() -> Int {\n_x\n}\ng()\n}\n"),
            (
                "an inner `_x` before a write",
                "fn f(b: Bool) -> Int {\nvar x = 0\nif b {\nvar _x = 1\nx = 2\n_x\n} else {\n0\n}\n}\n",
            ),
            // Met only as an assignment's target: renamed, `_x = 3` would write the inner binding, and the outer `_x`
            // read after the block would stay 7 (M1049).
            ("an outer `_x` only assigned", "fn f(b: Bool) -> Int {\nvar _x = 7\nif b {\nvar x = 0\n_x = 3\n}\n_x\n}\n"),
            // Met only as a binding: renamed, `x = \"b\"` would assign a `Str` to the inner `_x`, an `Int`, and the
            // repaired program would not check (M1050).
            ("an inner `_x` only bound", "fn f(b: Bool) -> Int {\nvar x = \"a\"\nif b {\nvar _x = 1\nx = \"b\"\n}\n0\n}\n"),
        ] {
            assert_eq!(offered(&format!("{HEAD}{src}")), vec![("x".to_string(), false)], "{what}: warned, and no repair");
        }
        for (what, src) in [
            ("`_x` met only before the binding", "fn f() -> Int {\nlet _x = 5\nlet y = _x\nlet x = 1\ny\n}\n"),
            ("`_x` in the binding's own value", "fn f() -> Int {\nlet _x = 5\nlet x = _x + 1\n0\n}\n"),
            (
                "`_x` read after the binding's block closed",
                "fn f(b: Bool) -> Int {\nlet _x = 5\nlet r = if b {\nlet x = 1\n0\n} else {\n1\n}\nr + _x\n}\n",
            ),
        ] {
            assert_eq!(offered(&format!("{HEAD}{src}")), vec![("x".to_string(), true)], "{what}: warned, and repaired");
        }
    }

    /// Every binding here is read, so none is reported: in an expression, only in an assignment's index (INDEX-TARGET-1),
    /// as the base a field or an element is written through, only in a closure, in a loop's condition, by a later
    /// statement after it was written, from either branch after a shadow in one, and one whose name begins with `_`.
    #[test]
    fn a_binding_read_is_not_reported() {
        for (what, body) in [
            ("in an expression", "fn f() -> Int {\nlet x = 1\nx + 1\n}\n"),
            ("only in an index", "fn f() -> Int {\nlet i = 0\nvar xs = [1, 2]\nxs[i] = 5\nxs[0]\n}\n"),
            ("the base of an element written", "fn f() -> Int {\nvar xs = [1, 2]\nlet ys = xs\nys[0] = 5\nxs[0]\n}\n"),
            ("the base of a field written", "fn f() -> Int {\nvar q = P { a: 1 }\nlet p = q\np.a = 2\nq.a\n}\n"),
            ("only in a closure", "fn f() -> Int {\nlet x = 1\nlet g = fn() -> Int { x }\ng()\n}\n"),
            ("in a loop's condition", "fn f() -> Int {\nvar n = 0\nwhile n < 3 {\nn = n + 1\n}\n0\n}\n"),
            ("read after it is written", "fn f() -> Int {\nvar n = 0\nn = 5\nn\n}\n"),
            ("a shadow in one branch", "fn f(b: Bool) -> Int {\nlet x = 1\nif b {\nlet x = 2\nx\n} else {\nx\n}\n}\n"),
            ("a name that begins with `_`", "fn f() -> Int {\nlet _x = 1\nvar _n = 0\n_n = 2\n0\n}\n"),
        ] {
            let (found, errors) = unread(&format!("{HEAD}{body}"));
            assert!(errors.is_empty(), "{what}: {errors:?}");
            assert!(found.is_empty(), "{what}: every binding is read, but DL0414 named {found:?}");
        }
    }
}

// ----- only a `var` binding is assigned (RW 2.46, D-V2-222) ----------------------------------------------------------

#[cfg(test)]
mod let_binding_tests {
    use super::check_source;

    const HEAD: &str = "module m\ntype P { x: Int }\n";

    /// Each error's code and message.
    fn errors(src: &str) -> Vec<(String, String)> {
        check_source(0, src)
            .diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| (d.code.to_string(), d.message.clone()))
            .collect()
    }

    /// **RW 2.46.** The parser recorded `mutable` on every binding and no pass read it, so `let x = 1` then `x = 2`
    /// checked clean and printed `2`, while DL0207's explanation said a `let` cannot be assigned. Each binding that is
    /// not a `var` is refused by name, plainly and compound, and says what bound it.
    #[test]
    fn an_assignment_to_a_binding_that_is_not_a_var_is_dl0207_naming_what_bound_it() {
        for (what, body, name, binder) in [
            ("a `let`", "fn f() -> Int {\nlet x = 1\nx = 2\nx\n}\n", "x", "a `let` binding"),
            ("a `let`, compound", "fn f() -> Int {\nlet x = 1\nx += 2\nx\n}\n", "x", "a `let` binding"),
            ("a `let` of a string", "fn f() -> Str {\nlet s = \"a\"\ns += \"b\"\ns\n}\n", "s", "a `let` binding"),
            ("a parameter", "fn f(n: Int) -> Int {\nn = n + 1\nn\n}\n", "n", "a parameter"),
            ("a parameter, compound", "fn f(n: Int) -> Int {\nn -= 1\nn\n}\n", "n", "a parameter"),
            ("a closure's parameter", "fn f() -> Int {\nlet g = fn(k: Int) -> Int {\nk = 2\nk\n}\ng(1)\n}\n", "k", "a parameter"),
            ("a loop's variable", "fn f() -> Int {\nfor v in [1, 2] {\nv += 1\n}\n0\n}\n", "v", "a `for` loop's variable"),
            (
                "a pattern's binding",
                "fn f() -> Int {\nmatch Some(3) {\nSome(k) => {\nk = 4\nk\n}\nNone => 0\n}\n}\n",
                "k",
                "a pattern's binding",
            ),
            (
                "an inner `let` shadowing an outer `var`",
                "fn f() -> Int {\nvar z = 0\nif z == 0 {\nlet z = 7\nz = 8\n}\nz\n}\n",
                "z",
                "a `let` binding",
            ),
        ] {
            let found = errors(&format!("{HEAD}{body}"));
            assert_eq!(
                found,
                vec![("DL0207".to_string(), format!("cannot assign to `{name}`: it is {binder}"))],
                "{what}: one DL0207, naming the binding"
            );
        }
    }

    /// The twins: what assigns today and must go on checking clean. A `var`, plainly and compound; a `var` shadowing a
    /// `let`; a field and an index written through a `let` (the reference capability decides that, not the binding);
    /// a closure assigning a `var` it captured; an outer `var` assigned after an inner `let` of its name went out of
    /// scope.
    #[test]
    fn a_var_and_a_place_reached_through_any_binding_are_assigned_as_before() {
        for (what, body) in [
            ("a `var`", "fn f() -> Int {\nvar x = 1\nx = 2\nx += 3\nx\n}\n"),
            ("a `var` shadowing a `let`", "fn f() -> Int {\nlet y = 1\nvar y = y\ny *= 5\ny\n}\n"),
            ("a field through a `let`", "fn f() -> Int {\nlet p = P { x: 1 }\np.x = 2\np.x += 3\np.x\n}\n"),
            ("an index through a `let`", "fn f() -> Int {\nlet xs = [1, 2]\nxs[0] = 5\nxs[1] += 1\nxs[0]\n}\n"),
            ("an index through a parameter", "fn f(xs: ref List[Int]) -> Int {\nxs[0] = 5\nxs[0]\n}\n"),
            ("a captured `var`", "fn f() -> Int {\nvar t = 0\nlet add = fn(k: Int) -> Unit { t = t + k }\nadd(4)\nt\n}\n"),
            ("an outer `var` after an inner `let`", "fn f() -> Int {\nvar z = 0\nif z == 0 {\nlet z = 7\n}\nz = 4\nz\n}\n"),
            ("a `var` inside a loop", "fn f() -> Int {\nvar s = 0\nfor v in [1, 2] {\nvar w = v\nw *= 2\ns += w\n}\ns\n}\n"),
        ] {
            let found = errors(&format!("{HEAD}{body}"));
            assert!(found.is_empty(), "{what}: checks clean, got {found:?}");
        }
    }

    /// The repair `let-to-var` rewrites the keyword and nothing else, exact and widening nothing; applied, the program
    /// checks clean. A parameter, a loop's variable and a pattern's binding are offered no edit: there is no keyword
    /// to change, and which name to bind is the writer's.
    #[test]
    fn let_to_var_rewrites_the_keyword_and_the_program_then_checks() {
        let src = format!(
            "{HEAD}fn f(xs: List[Int]) -> Int {{\n  let total = 0\n  for x in xs {{\n    total += x\n  }}\n  total\n}}\n"
        );
        let c = check_source(0, &src);
        let d = c.diagnostics.iter().find(|d| d.code == "DL0207").expect("DL0207");
        assert_eq!(d.repairs.len(), 1, "one repair");
        let r = &d.repairs[0];
        assert_eq!(r.id, "let-to-var");
        assert!(!r.requires_human && !r.authority_widening, "exact, widening nothing");
        assert_eq!(r.edits.len(), 1);
        let e = &r.edits[0];
        assert_eq!(&src[e.start_byte as usize..e.end_byte as usize], "let", "the edit covers the keyword alone");
        assert_eq!(e.insert, "var");
        let mut fixed = src.clone();
        fixed.replace_range(e.start_byte as usize..e.end_byte as usize, &e.insert);
        assert!(fixed.contains("  var total = 0\n"));
        assert!(errors(&fixed).is_empty(), "the repaired program checks clean: {:?}", errors(&fixed));

        for body in [
            "fn f(n: Int) -> Int {\nn = 2\nn\n}\n",
            "fn f() -> Int {\nfor v in [1] {\nv = 2\n}\n0\n}\n",
            "fn f() -> Int {\nmatch Some(3) {\nSome(k) => {\nk = 4\nk\n}\nNone => 0\n}\n}\n",
        ] {
            let c = check_source(0, &format!("{HEAD}{body}"));
            let d = c.diagnostics.iter().find(|d| d.code == "DL0207").expect("DL0207");
            assert!(d.repairs.is_empty(), "no edit is offered: {body}");
        }
    }
}

// ----- a pattern's binding of plain data is `val` (RW 2.47) ---------------------------------------------------------

#[cfg(test)]
mod pattern_binding_rcap_tests {
    use super::check_source;

    const HEAD: &str = "module m\ntype P { x: Int, s: Str }\ntype Two = Pair(Int, Str) | Nil\n";

    fn errors(src: &str) -> Vec<String> {
        check_source(0, src).diagnostics.iter().filter(|d| d.is_error()).map(|d| d.code.to_string()).collect()
    }

    /// **RW 2.47.** The reference-capability pass gave every pattern-bound name no capability, so storing one into a
    /// record's field was DL1603 *"cannot store an undetermined capability where `val` is required"*, even for an
    /// `Int` out of `Some`. A value with no write surface at all is `val` however it was obtained: from `Some`, `Ok`,
    /// `Err`, a program's own variant, a nested pattern.
    #[test]
    fn a_pattern_bound_int_or_str_is_stored_into_a_field() {
        for (what, body) in [
            ("`Some` of a literal", "match Some(3) {\nSome(v) => { p.x = v }\nNone => {}\n}"),
            ("`Some` from parse_int", "match parse_int(\"4\") {\nSome(v) => { p.x = v }\nNone => {}\n}"),
            ("through a `let`", "match Some(3) {\nSome(v) => {\nlet w = v\np.x = w\n}\nNone => {}\n}"),
            ("`Ok` and `Err`", "let r: Result[Int, Str] = Err(\"e\")\nmatch r {\nOk(v) => { p.x = v }\nErr(e) => { p.s = e }\n}"),
            ("a program's own variant", "match Pair(1, \"z\") {\nPair(a, b) => {\np.x = a\np.s = b\n}\nNil => {}\n}"),
            ("nested", "match Some(Some(2)) {\nSome(Some(v)) => { p.x = v }\n_ => {}\n}"),
        ] {
            let src = format!("{HEAD}fn f() -> Int {{\nlet p = P {{ x: 0, s: \"\" }}\n{body}\np.x\n}}\n");
            assert!(errors(&src).is_empty(), "{what}: checks clean, got {:?}", errors(&src));
        }
    }

    /// The twins that must stay refused: a record or a list taken out of a pattern is not given a capability (its
    /// type's default may be `val` while the value is a `ref` another name writes; RW 2.45 decides that), so writing
    /// through it still fails closed.
    #[test]
    fn a_pattern_bound_record_or_list_stays_undetermined() {
        for (what, body) in [
            ("a record from `Some`", "let q = P { x: 0, s: \"\" }\nmatch Some(q) {\nSome(w) => { w.x = 5 }\nNone => {}\n}"),
            ("a list from `Some`", "match Some([1]) {\nSome(w) => { w.push(2) }\nNone => {}\n}"),
        ] {
            let src = format!("{HEAD}fn f() -> Int {{\n{body}\n0\n}}\n");
            let found = errors(&src);
            assert!(found.iter().any(|c| c == "DL1604"), "{what}: still refused (DL1604), got {found:?}");
        }
        // A `ref` list taken out of `Some` and stored where `val` is required would let its other name write a value
        // the field promises no one writes: refused, because the binding is not `val`.
        let src = "module m\ntype H { xs: List[Int] }\nfn f() -> Int {\nlet h = H { xs: [] }\nlet ys: ref List[Int] = [1]\nmatch Some(ys) {\nSome(w) => { h.xs = w }\nNone => {}\n}\nys.push(2)\n0\n}\n";
        assert_eq!(errors(src), vec!["DL1603".to_string()], "a `ref` list out of a pattern is not stored as `val`");
    }
}

#[cfg(test)]
mod math_spelling_tests {
    use super::check_source;

    /// Each error's code and message.
    fn errors(src: &str) -> Vec<(String, String)> {
        check_source(0, src)
            .diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| (d.code.to_string(), d.message.clone()))
            .collect()
    }

    fn body(stmt: &str) -> String {
        format!("module m\nfn f(n: Int, x: Float) -> Float {{\n  {stmt}\n}}\n")
    }

    /// **RW 2.38 (D-V2-223).** Math is written as methods, so `abs(x)` — the spelling most languages use, and the one a
    /// model reaches for first — names nothing. The refusal stays DL0301, alone, and says how the call is written, with
    /// the receiver types that have it and, for a `Float`-only one, the conversion an `Int` needs.
    #[test]
    fn a_math_function_spelling_is_dl0301_saying_how_the_method_is_written() {
        for (stmt, says) in [
            ("float(abs(n))", "math is written as a method of `Int` and `Float` — `x.abs()`, not `abs(x)`"),
            ("float(max(n, 2))", "a method of `Int` and `Float` — `a.max(b)`, not `max(a, b)`"),
            ("float(clamp(n, 0, 9))", "`x.clamp(lo, hi)`, not `clamp(x, lo, hi)`"),
            ("sqrt(x)", "a method of `Float` — `x.sqrt()`, not `sqrt(x)` (an `Int` converts first: `float(n).sqrt()`)"),
            ("atan2(x, 1.0)", "`a.atan2(b)`, not `atan2(a, b)` (an `Int` converts first: `float(n).atan2(…)`)"),
            ("float(checked_add(n, 1))", "math is written as a method of `Int` — `a.checked_add(b)`"),
        ] {
            let e = errors(&body(stmt));
            assert_eq!(e.len(), 1, "`{stmt}`: one error, no cascade: {e:?}");
            assert_eq!(e[0].0, "DL0301", "`{stmt}`: {e:?}");
            assert!(e[0].1.contains(says), "`{stmt}` should say {says:?}: {}", e[0].1);
        }
        // A name that is no math method keeps the plain message.
        let e = errors(&body("float(absolute(n))"));
        assert_eq!(e, vec![("DL0301".to_string(), "unknown name `absolute`".to_string())]);
    }

    /// A program's own `fn abs` is still its own: the methods take no name from a program (C11's reason for methods).
    #[test]
    fn a_program_may_still_declare_its_own_abs() {
        let src = "module m\nfn abs(n: Int) -> Int {\n  if n < 0 { 0 - n } else { n }\n}\n\
                   fn f(n: Int) -> Int {\n  abs(n) + n.abs()\n}\n";
        assert!(errors(src).is_empty(), "{:?}", errors(src));
    }

    /// A math method of the OTHER number type: DL0405, saying which type has it and how to reach it.
    #[test]
    fn a_method_of_the_other_number_type_says_how_to_reach_it() {
        for (stmt, says) in [
            ("n.sqrt()", "`sqrt` is a `Float` method — convert first, `float(n).sqrt()`"),
            ("n.pow(2.0)", ""),
            ("n.atan2(x)", "convert first, `float(n).atan2(…)`"),
            ("float(n.to_int())", "an `Int` is already an `Int`: no conversion is needed"),
            ("x.checked_add(1.0)", "`checked_add` is an `Int` method — `x.to_int()` gives an `Option[Int]`"),
        ] {
            let e = errors(&body(stmt));
            if says.is_empty() {
                // `pow` is a method of both: its refusal is the argument's type, DL0401.
                assert_eq!(e.first().map(|d| d.0.as_str()), Some("DL0401"), "`{stmt}`: {e:?}");
                continue;
            }
            assert_eq!(e.first().map(|d| d.0.as_str()), Some("DL0405"), "`{stmt}`: {e:?}");
            assert!(e[0].1.contains(says), "`{stmt}` should say {says:?}: {}", e[0].1);
        }
        // A method no number type has keeps the plain message.
        let e = errors(&body("n.frobnicate()"));
        assert_eq!(e.first().map(|d| d.1.as_str()), Some("type `Int` has no method `frobnicate`"));
    }
}
