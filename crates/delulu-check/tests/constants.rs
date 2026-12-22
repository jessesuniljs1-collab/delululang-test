//! Top-level constants (`let NAME[: T] = value` at module level) are checked (CONST-UNCHECKED-1, 2026-10-24).
//!
//! Found by the agent test campaign's zero-authority agent (Haiku 5.5): the checker's item loop matched functions,
//! actors and tests and passed every other item with `_ => {}`, so a constant's value was never type-checked, never
//! name-resolved and never held to a row. The runtime evaluates every constant before `main`, on the comment "consts
//! are pure (checker invariant)" — an invariant nothing checked. `let Y: Int = "not an int"` checked clean and ran;
//! `let W = spawn Worker()` performed `Async` that `authority` never named; `let T = root.clock().now_ms()` checked
//! clean and faulted at run time ("unbound name `root`").

use delulu_check::check_source;

fn errors(src: &str) -> Vec<(String, String)> {
    check_source(0, src).diagnostics.iter().filter(|d| d.is_error()).map(|d| (d.code.to_string(), d.message.clone())).collect()
}

fn refused_with(src: &str, code: &str, words: &str) {
    let es = errors(src);
    assert!(
        es.iter().any(|(c, m)| c == code && m.contains(words)),
        "expected {code} saying `{words}`, got {es:?}\nsource:\n{src}"
    );
}

fn clean(src: &str) {
    let es = errors(src);
    assert!(es.is_empty(), "expected clean, got {es:?}\nsource:\n{src}");
}

#[test]
fn a_constant_value_must_match_its_declared_type() {
    refused_with("module m\nlet Y: Int = \"not an int\"\nfn main() { }\n", "DL0401", "constant");
}

#[test]
fn a_constant_value_names_only_what_is_in_scope() {
    refused_with("module m\nlet X = nosuch_name\nfn main() { }\n", "DL0301", "nosuch_name");
    // `root` is `main`'s parameter: a constant, evaluated before `main`, holds no authority.
    refused_with("module m\nlet T = root.clock().now_ms()\nfn main(root: Root) { }\n", "DL0301", "root");
}

#[test]
fn a_constant_value_performs_no_effect() {
    refused_with(
        "module m\n\
         actor Worker {\n\
         \x20 var done: Int\n\
         \x20 new() { self.done = 0 }\n\
         \x20 be job(n: Int) { self.done = self.done + n }\n\
         }\n\
         let W = spawn Worker()\n\
         fn main() { }\n",
        "DL0501",
        "Async",
    );
}

#[test]
fn an_unannotated_constant_has_one_type_at_every_use() {
    // Its uses were each given a fresh type, so `X + "a"` with `X = 1` checked clean and failed at run time.
    refused_with("module m\nlet X = 1\nfn f() -> Str { X + \"a\" }\n", "DL0401", "");
    clean("module m\nlet X = 1\nfn f() -> Int { X + 2 }\n");
}

#[test]
fn honest_constants_still_check() {
    clean(
        "module m\n\
         let BASE: Str = \"https://api.example.com/v1\"\n\
         let LIMIT = 10\n\
         let NAMES: List[Str] = [\"a\", \"b\"]\n\
         let DOUBLE = fn(x: Int) -> Int { x * 2 }\n\
         fn twice() -> Int { DOUBLE(LIMIT) }\n\
         fn url() -> Str { BASE + \"/items\" }\n\
         fn count() -> Int { NAMES.len() }\n",
    );
}

/// CONST-TYPE-1 (D-V2-245): a constant has one type, whatever the order. A use in an EARLIER constant's value had a type of
/// its own that nothing compared with the real one, so a `! {Write}` function was taken for a pure one and a program
/// `delulu authority` called pure wrote to the console.
#[test]
fn a_later_constant_has_its_own_type_in_an_earlier_one() {
    refused_with(
        "module m\n\
         let RUN = fn(c: Cap[Console]) -> Unit { let f: fn(Cap[Console]) -> Unit = LATE\n f(c) }\n\
         let LATE = fn(c: Cap[Console]) -> Unit ! {Write} { c.println(\"x\") }\n",
        "DL0401",
        "",
    );
    refused_with("module m\nlet G = fn() -> Int { L }\nlet L = \"s\"\n", "DL0401", "");
    clean("module m\nlet A: Int = B + 1\nlet B = 2\nlet G = fn() -> Int { A + C }\nlet C = A * 2\n");
    // A later one whose spelling does not say its type: the function it calls does.
    let made = |ty: &str| {
        format!(
            "module m\nlet A: {ty} = B\nlet G = fn() -> {ty} {{ B }}\nlet B = twice(2)\nfn twice(x: Int) -> Int {{ x + x }}\n"
        )
    };
    clean(&made("Int"));
    refused_with(&made("Str"), "DL0401", "a constant's value must match how an earlier constant uses it");
}

/// CONST-FACTS-1 (D-V2-245): a function a constant holds touches no authority. The report walks from `main` through
/// functions, so what such a one minted was in no report and on no grant line.
#[test]
fn a_function_a_constant_holds_touches_no_authority() {
    for (value, words) in [
        ("fn(r: Root) -> Secret[Str] { r.secret(\"API_KEY\") }", "the secret `API_KEY`"),
        ("fn(r: Root) -> Cap[FsWrite] { r.fs_write(\"out\") }", "the capability `FsWrite`"),
        ("fn(c: Cap[Console]) -> Unit ! {Write} { c.println(\"x\") }", "the capability `Console`"),
        // By a function's name, through one it calls, and from inside a list.
        ("mint", "the capability `FsWrite`, through `mint`"),
        ("fn(r: Root) -> Int { let _ = relay(r)\n 1 }", "through `mint`"),
        ("[fn(r: Root) -> Cap[FsWrite] { r.fs_write(\"out\") }]", "the capability `FsWrite`"),
    ] {
        let src = format!(
            "module m\nfn mint(r: Root) -> Cap[FsWrite] {{ r.fs_write(\"out\") }}\nfn relay(r: Root) -> Cap[FsWrite] {{ mint(r) }}\nlet K = {value}\n"
        );
        refused_with(&src, "DL0305", words);
    }
    clean("module m\nfn twice(x: Int) -> Int { x + x }\nlet Q = fn(x: Int) -> Int { twice(twice(x)) }\nlet T = twice\nlet N = twice(4)\n");
}

#[test]
fn a_constant_value_returns_from_nothing() {
    refused_with("module m\nlet N: Int = if true { return } else { 1 }\n", "DL0401", "no function to `return` from");
    clean("module m\nlet N = [1, 5].filter(fn(x: Int) -> Bool { return x > 1 })\n");
}

/// A constant's lambda is held to the write rule as a function's body is; it was never walked.
#[test]
fn a_constants_lambda_writes_through_no_val() {
    refused_with("module m\nlet POKE = fn(xs: val List[Int]) -> Unit { push(xs, 9) }\n", "DL1604", "");
}

/// What a constant's spelling says of its type is what another module takes it to be, so it must be its type: a function
/// that calls an effectful parameter and writes no row reads as pure there.
#[test]
fn a_function_constant_with_an_effect_writes_its_row() {
    let src = |row: &str| format!("module m\nlet APPLY = fn(f: fn() -> Unit ! {{Write}}) -> Unit{row} {{ f() }}\n");
    refused_with(&src(""), "DL0401", "an effectful function writes its row");
    clean(&src(" ! {Write}"));
    refused_with(
        &format!("{}fn main(root: Root) {{ APPLY(fn() {{ root.console().println(\"x\") }}) }}\n", src(" ! {Write}")),
        "DL0501",
        "function `main` performs effect `Write`",
    );
}
