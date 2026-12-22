//! D-V2-248 — a name is the same thing on both engines, and the first arm that fits is taken on both. Found by reading each
//! engine's lookup beside the checker's, before the 2.0.0 launch. Each expected answer was worked by hand.

use std::rc::Rc;

use delulu_check::check_source;
use delulu_runtime::{set_capture, take_capture, Grants, Interp, Value};
use delulu_wasm::{compile_checked, run_main, HostConfig};

fn interp(src: &str) -> String {
    let checked = check_source(0, src);
    assert!(!checked.has_errors(), "should check clean:\n{src}\n{:?}", checked.diagnostics);
    set_capture(true);
    let g = Grants { console: true, ..Default::default() };
    let ran = Interp::new(&checked.module).run_main(Value::Root(Rc::new(g.build_root())));
    let out = take_capture().unwrap_or_default();
    assert!(ran.is_ok(), "the interpreter should run it: {:?}\n{src}", ran.err().map(|f| f.message.to_string()));
    out
}

/// The WASM engine's answer, or `None` where it refuses the program.
fn wasm(src: &str) -> Option<String> {
    let checked = check_source(0, src);
    let bytes = compile_checked(&checked.module, &checked.result).ok()?;
    let host = HostConfig { console: true, ..HostConfig::default() };
    Some(run_main(&bytes, &host).unwrap_or_else(|e| panic!("the WASM engine should run it: {}\n{src}", e.message())))
}

fn program(decls: &str, body: &str) -> String {
    format!("module m\n\n{decls}\n\nfn main(root: Root) ! {{Write}} {{\n  let out = root.console()\n  {body}\n}}\n")
}

/// WASM-ARM-ORDER-1: an arm after a `_` or a name was taken when its constructor matched.
#[test]
fn no_arm_after_a_catch_all_is_taken() {
    let decls = "type C = Red | Blue | Mix(Int)\n\nfn first(c: C) -> Int {\n  match c {\n    Blue => 3,\n    _ => 1,\n    Red => 2,\n    \
                 Mix(n) => n\n  }\n}\n\nfn named(c: C) -> Str {\n  match c {\n    other => str(other),\n    Red => \"red\"\n  }\n}\n\n\
                 fn number(n: Int) -> Int {\n  match n {\n    _ => 1,\n    2 => 5\n  }\n}";
    let src = program(decls, "out.println(f\"{first(Red)} {first(Blue)} {first(Mix(9))} {named(Red)} {number(2)}\")");
    assert_eq!(interp(&src), "1 3 1 Red 1\n");
    assert_eq!(wasm(&src).as_deref(), Some("1 3 1 Red 1\n"), "{src}");
}

/// WASM-COVER-1: a name bound to a `Unit` or to a function value read as an OLDER local of that name. Reading one is refused
/// where the engine has no value for it, and what does not read it runs.
#[test]
fn a_name_bound_to_no_local_never_reads_as_an_older_one() {
    let unit = "fn nothing() {\n}\n\nfn made() -> Result[Unit, Str] {\n  Ok(nothing())\n}";
    for (decls, body, answer) in [
        (unit, "let x = 41\n  match made() {\n    Ok(x) => out.println(str(x)),\n    Err(e) => out.println(e)\n  }", "()\n"),
        ("", "let n = 1\n  let n = fn() -> Int { 2 }\n  out.println(str(n))", "<fn>\n"),
        ("", "let n = 1\n  let show = fn(n: fn() -> Int) -> Str { str(n) }\n  out.println(show(fn() -> Int { n }))", "<fn>\n"),
    ] {
        let src = program(decls, body);
        assert_eq!(interp(&src), answer, "{src}");
        assert_eq!(wasm(&src), None, "the WASM engine must refuse it, not answer with the older local:\n{src}");
    }
    let src = program(
        unit,
        "let x = 41\n  match made() {\n    Ok(x) => out.println(\"ok\"),\n    Err(e) => out.println(e)\n  }\n  let n = 1\n  \
         let g = fn(n: Int) -> Int { n + 1 }\n  out.println(f\"{x} {g(n)} {n}\")",
    );
    assert_eq!(interp(&src), "ok\n41 2 1\n");
    assert_eq!(wasm(&src).as_deref(), Some("ok\n41 2 1\n"), "{src}");
}

/// FOLD-ORDER-1: arguments run left to right, `fold`'s start before its function.
#[test]
fn folds_start_runs_before_its_function() {
    let decls = "type P { f: fn(Int, Int) -> Int }\n\nfn start(out: Cap[Console]) -> Int ! {Write} {\n  out.println(\"start\")\n  0\n}\n\n\
                 fn step(out: Cap[Console]) -> P ! {Write} {\n  out.println(\"step\")\n  P { f: fn(a: Int, x: Int) -> Int { a + x } }\n}";
    let src = program(decls, "out.println(str([1, 2].fold(start(out), step(out).f)))");
    assert_eq!(interp(&src), "start\nstep\n3\n");
}

/// **ROW-GATE-1 (D-V2-251).** A run performs no effect its program was not checked to have, on either engine: the row the
/// report shows is held at the effect. Each program is run under a row that leaves one of its effects out, as a checker that
/// was wrong about it would have given.
#[test]
fn no_run_performs_an_effect_outside_its_row() {
    let row = |effects: &[&str]| -> std::collections::BTreeSet<String> { effects.iter().map(|e| e.to_string()).collect() };
    let secrets = "let k = root.secret(\"K\")\n  out.println(\"first\")\n  let _b = k.verify(k)\n  out.println(\"second\")";
    for (decls, body, has, missing, printed) in [
        ("", "out.println(\"x\")", &["Write"][..], "Write", ""),
        ("", "out.println(\"x\")\n  out.println(str(root.clock().now_ms() > 0))", &["Write", "Clock"], "Clock", "x\n"),
        ("", secrets, &["Write", "Declassify"], "Declassify", "first\n"),
    ] {
        let src = format!(
            "module m\n\n{decls}\n\nfn main(root: Root) ! {{{}}} {{\n  let out = root.console()\n  {body}\n}}\n",
            has.join(", ")
        );
        let checked = check_source(0, &src);
        assert!(!checked.has_errors(), "{src}\n{:?}", checked.diagnostics);
        let less: Vec<&str> = has.iter().copied().filter(|e| *e != missing).collect();
        let secrets = std::collections::HashMap::from([("K".to_string(), "v".to_string())]);

        set_capture(true);
        let g = Grants { console: true, clock: true, secrets: secrets.clone(), ..Default::default() };
        let root = Value::Root(Rc::new(g.build_root()));
        let ran = Interp::new(&checked.module).with_row(std::sync::Arc::new(row(&less))).run_main(root);
        assert_eq!(take_capture().unwrap_or_default(), printed, "{src}");
        let fault = ran.expect_err("refused");
        assert!(fault.code == "DL1101" && fault.message.contains(&format!("would perform `{missing}`")), "{}", fault.message);

        let bytes = compile_checked(&checked.module, &checked.result).unwrap_or_else(|e| panic!("{e:?}\n{src}"));
        let mut host = HostConfig {
            console: true,
            clock: true,
            declared_effects: Some(row(&less)),
            row_checked_here: true,
            ..HostConfig::default()
        };
        host.secrets.values = secrets;
        let said = run_main(&bytes, &host).err().map(|e| e.message().to_string()).unwrap_or_default();
        assert!(said.contains("DL1101") && said.contains(&format!("would perform `{missing}`")), "{said}\n{src}");
    }
}

/// The same for an actor's spawn, and for a library's call: binding one is no effect, on either engine (D-V2-252).
#[test]
fn the_wasm_engine_asks_before_a_spawn() {
    let src = "module m\n\nactor A {\n  var n: Int\n  new() { self.n = 1 }\n  be go() { self.n = 2 }\n}\n\n\
               fn main(root: Root) ! {Async} {\n  let a = spawn A()\n  a.go()\n}\n";
    let checked = check_source(0, src);
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);
    let bytes = compile_checked(&checked.module, &checked.result).unwrap_or_else(|e| panic!("{e:?}"));
    let host = |row: &[&str]| HostConfig {
        declared_effects: Some(row.iter().map(|e| e.to_string()).collect()),
        row_checked_here: true,
        ..HostConfig::default()
    };
    let table = delulu_wasm::actor_table(&checked.module);
    let go = |row: &[&str]| delulu_wasm::run_main_actors(&bytes, &host(row), &table);
    assert!(go(&["Async"]).is_ok());
    let said = go(&[]).err().map(|e| e.message().to_string()).unwrap_or_default();
    assert!(said.contains("DL1101") && said.contains("would perform `Async`"), "{said}");
    // The spawn by itself, for a send after it is asked too.
    let alone = src.replace("  a.go()\n", "").replace("let a = spawn", "let _a = spawn");
    let checked = check_source(0, &alone);
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);
    let bytes = compile_checked(&checked.module, &checked.result).unwrap_or_else(|e| panic!("{e:?}"));
    let said = delulu_wasm::run_main_actors(&bytes, &host(&[]), &delulu_wasm::actor_table(&checked.module));
    assert!(said.err().is_some_and(|e| e.message().contains("DL1101")), "a spawn alone is asked");
}

/// SECRET-KEEP-1, with the checker's word taken for nothing: each program here is REFUSED by the checker (DL0603, DL1603) and
/// run all the same. What `Secret.map`'s function holds is the plaintext, so no effect happens while it runs, though `main` has
/// it, and what it writes to a constant is gone with the call (D-V2-252).
#[test]
fn a_mapped_function_reaches_nothing_even_unchecked() {
    let run = |decls: &str, body: &str| {
        let src = format!(
            "module m\n\n{decls}\n\nfn main(root: Root) ! {{Write}} {{\n  let out = root.console()\n  let k = root.secret(\"K\")\n  \
             {body}\n}}\n"
        );
        let checked = check_source(0, &src);
        assert!(checked.has_errors(), "the checker refuses it too:\n{src}");
        let g = Grants {
            console: true,
            secrets: std::collections::HashMap::from([("K".to_string(), "hunter2".to_string())]),
            ..Default::default()
        };
        set_capture(true);
        let ran = Interp::new(&checked.module).run_main(Value::Root(Rc::new(g.build_root())));
        (take_capture().unwrap_or_default(), ran.err().map(|f| f.code.to_string()))
    };
    let (printed, fault) = run("", "let _m = k.map(fn(s: Str) -> Str {\n    out.println(s)\n    s\n  })");
    assert_eq!((printed.as_str(), fault.as_deref()), ("", Some("DL0603")));
    let keep = "let _m = k.map(fn(s: Str) -> Str {\n    push(LOG, s)\n    s\n  })\n  out.println(\"kept \" + LOG.join(\",\"))";
    assert_eq!(run("let LOG: List[Str] = [\"start\"]", keep), ("kept start\n".to_string(), None));
}

/// A tree whose branches are shared is copied once a branch: 2^40 paths, forty nodes.
#[test]
fn a_shared_tree_is_copied_once_a_branch() {
    let src = "module m\n\ntype T = Leaf | Node(T, T)\n\n\
               fn grow(n: Int, t: T) -> T { if n == 0 { t } else { grow(n - 1, Node(t, t)) } }\n\n\
               fn left(t: T) -> Int {\n  match t {\n    Leaf => 0,\n    Node(a, _) => 1 + left(a)\n  }\n}\n\n\
               fn main(root: Root) ! {Write, Declassify} {\n  let k = root.secret(\"K\")\n  let x: val T = grow(40, Leaf)\n  \
               let m = k.map(fn(s: Str) -> Str { s + str(left(x)) })\n  root.console().println(m.expose(root.declassify()))\n}\n";
    let checked = check_source(0, src);
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);
    let g = Grants {
        console: true,
        declassify: true,
        secrets: std::collections::HashMap::from([("K".to_string(), "v".to_string())]),
        ..Default::default()
    };
    set_capture(true);
    let ran = Interp::new(&checked.module).run_main(Value::Root(Rc::new(g.build_root())));
    assert!(ran.is_ok(), "{:?}", ran.err().map(|f| f.message));
    assert_eq!(take_capture().unwrap_or_default(), "v40\n");
}

/// IF-UNIT-1 (D-V2-253): an `if` without an `else` is `Unit`, whatever its block ends in. The interpreter handed on the block's
/// value, so a function of type `Unit` answered `5`.
#[test]
fn an_if_without_an_else_is_unit() {
    let src = "module m\n\nfn f() -> Unit { if true { 5 } }\n\nfn g(n: Int) -> Unit { if n > 0 { \"x\" } }\n\n\
               fn main(root: Root) ! {Write} {\n  let out = root.console()\n  out.println(str(f()) + str(g(1)) + str(f() == g(0)))\n}\n";
    let checked = check_source(0, src);
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);
    set_capture(true);
    let g = Grants { console: true, ..Default::default() };
    let ran = Interp::new(&checked.module).run_main(Value::Root(Rc::new(g.build_root())));
    assert!(ran.is_ok(), "{:?}", ran.err().map(|f| f.message));
    assert_eq!(take_capture().unwrap_or_default(), "()()true\n");
}
