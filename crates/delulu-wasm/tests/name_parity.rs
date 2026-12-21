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
