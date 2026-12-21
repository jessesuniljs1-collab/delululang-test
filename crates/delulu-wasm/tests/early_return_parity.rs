//! INLINE-RET-1 (D-V2-244) — a `return` or a `?` in a body the WASM engine inlines leaves THAT body. The engine compiles a
//! lambda and a generic function into the function that calls it, and each compiled its `return` to a WASM `return`: so
//! `Some(1).map(fn(x: Int) -> Int { return x * 10 })` ended the function around it, and a checked program printed another
//! answer than on the interpreter. Each expected answer below was worked by hand.

use std::rc::Rc;

use delulu_check::check_source;
use delulu_runtime::{set_capture, take_capture, Grants, Interp, Value};
use delulu_wasm::{compile_checked, run_main, HostConfig};

fn run_both(src: &str) -> (String, String) {
    let checked = check_source(0, src);
    assert!(!checked.has_errors(), "program should check clean:\n{src}\n{:?}", checked.diagnostics);
    let wasm = compile_checked(&checked.module, &checked.result).unwrap_or_else(|e| panic!("should compile: {e:?}\n{src}"));
    let w = run_main(&wasm, &HostConfig { console: true, ..HostConfig::default() })
        .unwrap_or_else(|e| panic!("the WASM engine should run it: {}\n{src}", e.message()));
    set_capture(true);
    let g = Grants { console: true, ..Default::default() };
    let ran = Interp::new(&checked.module).run_main(Value::Root(Rc::new(g.build_root())));
    let i = take_capture().unwrap_or_default();
    assert!(ran.is_ok(), "the interpreter should run it: {:?}\n{src}", ran.err().map(|f| f.message.to_string()));
    (w, i)
}

const DECLS: &str = "fn num(t: Str) -> Result[Int, Str] {\n  parse_int(t).ok_or(\"bad \" + t)\n}\n\n\
fn id[T](x: T) -> T {\n  return x\n}\n\n\
fn pick[T](xs: List[T], d: T) -> T {\n  for x in xs {\n    return x\n  }\n  d\n}\n\n";

#[test]
fn an_early_return_leaves_the_inlined_body_alone() {
    let cases: &[(&str, &str)] = &[
        // In each builtin that takes a function, with work after it in the function around it.
        ("Some(1).map(fn(x: Int) -> Int { return x * 10 }).unwrap_or(0) + 1", "11"),
        ("Some(3).and_then(fn(x: Int) -> Option[Int] { if x > 2 { return None }\n Some(x) }).unwrap_or(7) + 1", "8"),
        ("len([1, 5, 2].map(fn(x: Int) -> Int { if x == 5 { return 0 }\n x })) + 1", "4"),
        ("[1, 5, 2].filter(fn(x: Int) -> Bool { if x > 1 { return true }\n false }).len() * 10", "20"),
        ("[1, 5, 2].find(fn(x: Int) -> Bool { return x > 1 }).unwrap_or(0) + 100", "105"),
        ("[1, 5, 2].fold(0, fn(a: Int, x: Int) -> Int { if x == 5 { return a }\n a + x }) * 2", "6"),
        // A lambda bound to a name, called twice, one call inside the other; a return inside a loop, and inside a block.
        ("let clamp = fn(x: Int) -> Int { if x > 9 { return 9 }\n if x < 0 { return 0 }\n x }\n clamp(clamp(50) - 20) + clamp(4)", "4"),
        ("let first = fn(xs: List[Int]) -> Int { for x in xs { if x % 2 == 0 { return x } }\n -1 }\n first([1, 4, 6]) * 10 + first([1])", "39"),
        // A lambda inside a lambda: each leaves itself.
        ("let f = fn(x: Int) -> Int { let g = fn(y: Int) -> Int { return y + 1 }\n return g(x) * 10 }\n f(1) + 1", "21"),
        // A generic function, inlined at its call.
        ("id(1) + 1", "2"),
        ("pick([7, 8], 0) + pick([], 5)", "12"),
        // `?` leaves the lambda with its `Err`, and the function around it goes on.
        ("let next = fn(t: Str) -> Result[Int, Str] { let n = num(t)?\n Ok(n + 1) }\n len(str(next(\"4\")) + str(next(\"x\")))", "15"),
        ("Some(\"x\").map(fn(t: Str) -> Result[Int, Str] { Ok(num(t)? + 1) }).is_some()", "true"),
        // Used as a value for its effect alone: a `Unit` body.
        ("let f = fn(x: Int) -> Unit { if x > 0 { return }\n }\n f(1)\n 3", "3"),
    ];
    for (e, want) in cases {
        let ty = if *want == "true" { "Bool" } else { "Int" };
        let src = format!(
            "module m\n\n{DECLS}fn f() -> {ty} {{\n  {e}\n}}\n\nfn main(root: Root) ! {{Write}} {{\n  root.console().println(str(f()))\n}}\n"
        );
        let (w, i) = run_both(&src);
        assert_eq!(i, format!("{want}\n"), "the interpreter:\n{src}");
        assert_eq!(w, i, "the WASM engine against the interpreter:\n{src}");
    }
}

/// Where the type to leave with is not written and not settled, the engine refuses in words; it never guesses.
#[test]
fn an_early_return_of_an_unwritten_type_is_refused() {
    let src = "module m\n\nfn main(root: Root) ! {Write} {\n  let ys = [1, 2].map(fn(x: Int) { return x + 1 })\n  root.console().println(str(ys))\n}\n";
    let checked = check_source(0, src);
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);
    let e = compile_checked(&checked.module, &checked.result).expect_err("outside the WASM fragment");
    assert!(e.message().contains("whose result type is not written"), "{}", e.message());
}
