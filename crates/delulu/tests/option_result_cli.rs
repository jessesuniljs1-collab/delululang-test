//! **RW 2.50: the methods of `Option` and `Result`** (D-V2-240), through the real binary.
//!
//! What these hold: a function handed to `map`, `and_then` or `map_err` brings its effects into the caller's row, for
//! each of the five methods that call one, whichever variant the value turns out to be; a function whose row the checker
//! cannot know is refused; nothing faults on `None` or `Err`, and `unwrap` or `expect` says what is written instead;
//! each mistake is one diagnostic; `authority` counts what such a function uses; and a program prints the same on both
//! engines, a lambda whose body ends in a bare `Ok(…)` included (WASM-LAMBDA-RET-1).

use std::path::PathBuf;
use std::process::{Command, Output};

/// Write `src` to a directory of its own and run `delulu ARGS… FILE`.
fn delulu(src: &str, args: &[&str]) -> Output {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir: PathBuf = std::env::temp_dir().join(format!("delulu-optres-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("p.delulu");
    std::fs::write(&file, src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_delulu"))
        .args(args)
        .arg(&file)
        .current_dir(&dir)
        .env("DELULU_STATE_DIR", dir.join("state"))
        .env("DELULU_NO_FIRST_RUN", "1")
        .env("DELULU_NO_COLOR", "1")
        .output()
        .expect("run the delulu binary");
    let _ = std::fs::remove_dir_all(&dir);
    out
}

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

/// `delulu check` refuses the program with `code`, once, and its words hold every one of `needles`.
fn refused(src: &str, code: &str, needles: &[&str]) {
    let o = delulu(src, &["check"]);
    let t = text(&o);
    assert_eq!(o.status.code(), Some(1), "should be refused with {code}:\n{src}\n{t}");
    assert_eq!(t.matches("error[").count(), 1, "one refusal, no cascade:\n{src}\n{t}");
    assert!(t.contains(&format!("error[{code}]")), "expected {code}:\n{src}\n{t}");
    for n in needles {
        assert!(t.contains(n), "expected {n:?} in:\n{t}");
    }
}

fn accepted(src: &str) {
    let o = delulu(src, &["check"]);
    assert!(o.status.success(), "should check clean:\n{src}\n{}", text(&o));
}

/// The five methods that call a function: the receiver's type, the call with `F` standing for the function, the
/// function's parameter and its result, and what its body answers.
const CALLS: &[(&str, &str, &str, &str)] = &[
    ("Option[Int]", "map", "Int", "1"),
    ("Option[Int]", "and_then", "Option[Int]", "Some(1)"),
    ("Result[Int, Int]", "map", "Int", "1"),
    ("Result[Int, Int]", "and_then", "Result[Int, Int]", "Ok(1)"),
    ("Result[Int, Int]", "map_err", "Int", "1"),
];

/// Rule R-4 at each of the five: the function's `Write` is the caller's, so an undeclared one is DL0501 and a declared
/// one checks — the value is `None` or `Err` or not, the checker cannot know, so the row is always joined.
#[test]
fn a_function_handed_to_a_method_brings_its_effects_to_the_caller() {
    for (recv, method, ret, body) in CALLS {
        let src = |row: &str| {
            format!(
                "module p\n\nfn f(out: Cap[Console], v: {recv}) -> Bool{row} {{\n    \
                 let r = v.{method}(fn(x: Int) -> {ret} ! {{Write}} {{\n        out.println(\"x\")\n        {body}\n    }})\n    r == r\n}}\n"
            )
        };
        refused(&src(""), "DL0501", &["function `f` performs effect `Write` not declared in its row"]);
        accepted(&src(" ! {Write}"));
    }
}

/// C88's rule at each of the five: a parameter of a bare type is no function the checker can read a row from.
#[test]
fn a_function_whose_row_is_not_known_is_refused() {
    for (recv, method, _, _) in CALLS {
        let src = format!("module p\n\nfn f[G](v: {recv}, g: G) -> Int {{\n    let r = v.{method}(g)\n    0\n}}\n");
        let o = delulu(&src, &["check"]);
        let t = text(&o);
        assert_eq!(o.status.code(), Some(1), "{method}: {t}");
        assert!(t.contains("error[DL0401]") && t.contains("effect row must be known here"), "{method}: {t}");
    }
}

/// `authority` sees through the call: the network a mapped function reaches is the program's.
#[test]
fn authority_counts_what_a_mapped_function_uses() {
    let src = "module p\n\nfn main(root: Root) ! {Net, Write} {\n    let c = root.console()\n    let h = root.http([\"example.com\"])\n\
               \x20   let page = parse_int(\"1\").map(fn(n: Int) -> Bool ! {Net} { h.get(f\"https://example.com/{n}\").is_ok() })\n\
               \x20   c.println(str(page.unwrap_or(false)))\n}\n";
    let o = delulu(src, &["authority", "--json"]);
    assert!(o.status.success(), "{}", text(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("JSON");
    assert_eq!(v["authority"]["effects"], serde_json::json!(["Net", "Write"]), "{v}");
}

#[test]
fn nothing_faults_and_the_refusals_say_what_is_written() {
    let f = |recv: &str, body: &str| format!("module p\n\nfn f(v: {recv}) -> Int {{\n    {body}\n}}\n");
    refused(&f("Option[Int]", "v.unwrap()"), "DL0405", &["no method faults on `None`", "unwrap_or(default)", "`is_some()`"]);
    refused(&f("Result[Int, Str]", "v.expect(\"x\")"), "DL0405", &["no method faults on `Err`", "`?`", "`is_ok()`"]);
    refused(&f("Option[Int]", "v.unwrap_or(\"x\")"), "DL0401", &[]);
    refused(&f("Option[Int]", "v.unwrap_or()"), "DL0403", &[]);
    refused(&f("Option[Int]", "v.is_some(1)\n    0"), "DL0403", &["`option.is_some` expects 0 argument(s)"]);
    refused(
        &f("Option[Int]", "v.and_then(fn(x: Int) -> Int { x }).unwrap_or(0)"),
        "DL0401",
        &["requires its function to return an `Option`, found `Int`", "for a plain value use `map`"],
    );
    refused(&f("Result[Int, Str]", "v.map(fn(x: Str) -> Int { 0 }).unwrap_or(0)"), "DL0401", &[]);
}

/// The everyday forms on both engines, printing the same.
#[test]
fn the_everyday_forms_print_the_same_on_both_engines() {
    let src = "module p\n\ntype Bad = NotANumber | OutOfRange(Int)\n\n\
        fn port(text: Str) -> Result[Int, Bad] {\n    parse_int(text).ok_or(NotANumber).and_then(fn(n: Int) -> Result[Int, Bad] {\n        \
        if n > 65535 { Err(OutOfRange(n)) } else { Ok(n) }\n    })\n}\n\n\
        fn main(root: Root) ! {Write} {\n    let c = root.console()\n    for t in [\"80\", \"x\", \"70000\"] {\n        \
        let p = port(t)\n        c.println(f\"{t}: {p.is_ok()} {p.unwrap_or(8080)} {p.ok()} {p.err()}\")\n    }\n    \
        c.println(str(port(\"4\").and_then(fn(n: Int) -> Result[Float, Bad] { Ok(float(n) / 8.0) }).unwrap_or(0.0)))\n    \
        c.println(str(Some(3).and_then(fn(n: Int) -> Option[List[Int]] { Some([n, n]) }).unwrap_or([])))\n}\n";
    let want = "80: true 80 Some(80) None\nx: false 8080 None Some(NotANumber)\n70000: false 8080 None Some(OutOfRange(70000))\n0.5\n[3, 3]\n";
    for args in [&["run", "--grant", "console"][..], &["run", "--engine", "wasm", "--grant", "console"][..]] {
        let o = delulu(src, args);
        assert!(o.status.success(), "{args:?}: {}", text(&o));
        assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), want, "{args:?}");
    }
}
