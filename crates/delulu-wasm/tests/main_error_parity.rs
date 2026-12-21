//! DL0909 (D-V2-241) — a `main` that returns `Err` ends its run as a failure, in the same words on both engines. Until
//! then both dropped the value: the run printed nothing about it and exited 0.
//!
//! What must hold: the error is shown as `str` shows it; one whose TYPE can hold a secret or a capability is not shown,
//! whichever value it holds; `Ok`, and a `main` that answers anything but a `Result`, end as they did; what the program
//! printed first stands; an actor program still drains to quiescence before the run ends; and a module whose `main`
//! answers no `Result` compiles to the bytes it did.

use std::rc::Rc;

use delulu_check::check_source;
use delulu_runtime::{Grants, Interp, Value};
use delulu_wasm::{actor_table, compile_checked, run_main, run_main_actors, HostConfig};

/// How the run ends on the interpreter and on the WASM engine: `Ok(())`, or `CODE: words`.
fn ends(src: &str) -> (Result<(), String>, Result<(), String>) {
    let checked = check_source(0, src);
    assert!(!checked.has_errors(), "program should check clean:\n{src}\n{:?}", checked.diagnostics);
    let wasm = compile_checked(&checked.module, &checked.result).unwrap_or_else(|e| panic!("should compile: {e:?}\n{src}"));
    let cfg = HostConfig { console: true, ..HostConfig::default() };
    let w = run_main(&wasm, &cfg).map(|_| ()).map_err(|e| e.message().trim_start_matches("WASM trap: ").to_string());
    let g = Grants { console: true, ..Default::default() };
    let i = Interp::new(&checked.module)
        .run_main(Value::Root(Rc::new(g.build_root())))
        .map(|_| ())
        .map_err(|f| format!("{}: {}", f.code, f.message));
    (i, w)
}

fn fails_with(src: &str, words: &str) {
    let (i, w) = ends(src);
    assert_eq!(i, Err(format!("DL0909: {words}")), "the interpreter:\n{src}");
    assert_eq!(w, i, "the WASM engine against the interpreter:\n{src}");
}

fn succeeds(src: &str) {
    let (i, w) = ends(src);
    assert_eq!((i, w), (Ok(()), Ok(())), "{src}");
}

#[test]
fn an_err_from_main_is_dl0909_on_both_engines() {
    let types = "module m\n\ntype Why = Missing | Bad(Str, Int)\ntype At { line: Int, why: Why }\n\n";
    for (ret, value, shown) in [
        ("Str", "\"it went wrong\"", "it went wrong"),
        ("Int", "7", "7"),
        ("Float", "1.5", "1.5"),
        ("Bool", "false", "false"),
        ("Why", "Missing", "Missing"),
        ("Why", "Bad(\"line\", 7)", "Bad(line, 7)"),
        ("At", "At { line: 3, why: Missing }", "At { line: 3, why: Missing }"),
        ("List[Str]", "[\"a\", \"b\"]", "[a, b]"),
        ("Option[Int]", "Some(4)", "Some(4)"),
        ("IoErr", "NotFound", "NotFound"),
    ] {
        // With the root taken and not taken, and an `Ok` side of each width a cell's slot may hold.
        for (params, ok) in [("", "Int"), ("root: Root", "Str"), ("root: Root", "Unit"), ("", "Float")] {
            fails_with(
                &format!("{types}fn main({params}) -> Result[{ok}, {ret}] {{\n  Err({value})\n}}\n"),
                &format!("`main` returned `Err`: {shown}"),
            );
        }
    }
}

/// `?` hands a step's `Err` to `main`'s result, and what was printed before it stands.
#[test]
fn a_question_mark_in_main_ends_the_run() {
    let src = |n: &str| {
        format!(
            "module m\n\nfn step(n: Int) -> Result[Int, Str] {{\n  if n < 0 {{ Err(\"negative\") }} else {{ Ok(n) }}\n}}\n\n\
             fn main(root: Root) -> Result[Int, Str] ! {{Write}} {{\n  let c = root.console()\n  let a = step({n})?\n  c.println(str(a))\n  Ok(a)\n}}\n"
        )
    };
    fails_with(&src("0 - 1"), "`main` returned `Err`: negative");
    succeeds(&src("1"));
}

/// The positive half: `Ok`, and every other answer, end the run as they did.
#[test]
fn an_ok_and_any_other_answer_from_main_end_the_run_well() {
    for (ret, value) in [
        ("Result[Int, Str]", "Ok(3)"),
        ("Result[Str, Int]", "Ok(\"Err\")"),
        ("Option[Int]", "None"),
        ("Int", "1"),
        ("Bool", "false"),
    ] {
        succeeds(&format!("module m\n\nfn main() -> {ret} {{\n  {value}\n}}\n"));
    }
    succeeds("module m\n\nfn main(root: Root) ! {Write} {\n  root.console().println(\"x\")\n}\n");
}

/// The error's TYPE decides whether it is shown, so both engines agree and a secret's neighbour gives nothing away.
#[test]
fn an_error_whose_type_can_hold_a_secret_is_not_shown() {
    let hidden = "`main` returned `Err`; its error is not shown, because its type can hold a secret or a capability";
    fails_with("module m\n\ntype Why = Plain(Str) | Held(Secret[Str])\n\nfn main() -> Result[Int, Why] {\n  Err(Plain(\"near it\"))\n}\n", hidden);
    // On the `Ok` side it hides nothing: the error is still a plain `Str`.
    fails_with(
        "module m\n\nfn open(root: Root) -> Result[Cap[Console], Str] {\n  Err(\"closed\")\n}\n\n\
         fn main(root: Root) -> Result[Cap[Console], Str] {\n  open(root)\n}\n",
        "`main` returned `Err`: closed",
    );
}

/// An actor program's `main` that fails still drains: every message sent before it returned is handled, as on the
/// interpreter, whose actors run to quiescence whatever `main` answered.
#[test]
fn an_actor_program_drains_before_its_err_ends_the_run() {
    let src = "module m\n\nactor Teller {\n  var n: Int\n  new() {\n    self.n = 0\n  }\n  be add(k: Int) {\n    self.n = self.n + k\n  }\n}\n\n\
        fn main() -> Result[Int, Str] ! {Async} {\n  let a = spawn Teller()\n  a.add(1)\n  a.add(2)\n  Err(\"after sends\")\n}\n";
    let checked = check_source(0, src);
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);
    let wasm = compile_checked(&checked.module, &checked.result).expect("compiles");
    let e = run_main_actors(&wasm, &HostConfig::default(), &actor_table(&checked.module)).expect_err("main failed");
    assert!(e.message().contains("DL0909: `main` returned `Err`: after sends"), "{}", e.message());
}

/// The interpreter reads `main`'s result through an alias, a generic one and one of another included.
#[test]
fn an_aliased_result_is_a_result() {
    for (decl, ret) in [
        ("type Out = Result[Int, Str]", "Out"),
        ("type Out[T] = Result[T, Str]", "Out[Int]"),
        ("type R[E] = Result[Int, E]\ntype Out = R[Str]", "Out"),
        ("type Swap[E, T] = Result[T, E]", "Swap[Str, Int]"),
    ] {
        let src = format!("module m\n\n{decl}\n\nfn main() -> {ret} {{\n  Err(\"x\")\n}}\n");
        let checked = check_source(0, &src);
        assert!(!checked.has_errors(), "{src}{:?}", checked.diagnostics);
        let f =
            Interp::new(&checked.module).run_main(Value::Root(Rc::new(Grants::default().build_root()))).expect_err("main failed");
        assert_eq!((f.code, f.message.to_string().as_str()), ("DL0909", "`main` returned `Err`: x"), "{src}");
    }
    // The secret stands in the argument written for the parameter.
    let hidden = "module m\n\ntype Out[T] = Result[Int, T]\ntype Why = Plain(Str) | Held(Secret[Str])\n\nfn main() -> Out[Why] {\n  Err(Plain(\"near it\"))\n}\n";
    let checked = check_source(0, hidden);
    let f = Interp::new(&checked.module).run_main(Value::Root(Rc::new(Grants::default().build_root()))).expect_err("main failed");
    assert!(!f.message.contains("near it"), "{}", f.message);
}

/// A `main` the backend cannot hold is refused where it is compiled, never left out of a module that then cannot run.
#[test]
fn a_main_the_backend_cannot_hold_is_refused_not_dropped() {
    let src = "module m\n\ntype Out = Result[Int, Str]\n\nfn main() -> Out {\n  Err(\"x\")\n}\n";
    let checked = check_source(0, src);
    assert!(!checked.has_errors(), "{:?}", checked.diagnostics);
    let e = compile_checked(&checked.module, &checked.result).expect_err("outside the WASM fragment");
    assert!(e.message().contains("a `main` whose parameter or result type"), "{}", e.message());
    // The interpreter reads the alias.
    let ran = Interp::new(&checked.module).run_main(Value::Root(Rc::new(Grants::default().build_root())));
    assert_eq!(ran.expect_err("main failed").code, "DL0909");
}
