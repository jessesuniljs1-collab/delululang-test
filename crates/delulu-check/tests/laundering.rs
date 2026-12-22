//! The laundering suite: the exploits from `docs/design/SOUNDNESS_AUDIT.md` encoded as permanent
//! rejection tests. The single question: can authority escape the type? For every Stage-1
//! applicable audit finding there is a program here that MUST be rejected (or, for F-2, forced to
//! declare the effect). F-1, F-6, and R-7 are plugin/broker scenarios that arrive with the
//! runtime plugin loader (Stage 6) and are tracked there.

use delulu_check::check_source;

fn codes(src: &str) -> Vec<String> {
    check_source(0, src).diagnostics.iter().filter(|d| d.is_error()).map(|d| d.code.to_string()).collect()
}

fn rejects_with(src: &str, code: &str) {
    let cs = codes(src);
    // A witness must parse (2026-10-24, D-V2-184): F-3, F-3b and F-4 wrote two statements on one line (`cb() cb()`) — DL0209 — for as long as
    // they existed, and passed through the parser's recovery. A program the parser had to repair is not the program
    // the test names; its refusal may come from the repair.
    assert!(
        !cs.iter().any(|c| c.starts_with("DL01") || c.starts_with("DL02")),
        "the witness does not lex or parse cleanly: {cs:?}\nsource:\n{src}"
    );
    assert!(cs.iter().any(|c| c == code), "expected {code}, got {cs:?}\nsource:\n{src}");
}

fn accepts(src: &str) {
    let cs = codes(src);
    assert!(cs.is_empty(), "expected clean, got {cs:?}\nsource:\n{src}");
}

// ---- F-2: declassification must be visible in the row (Declassify is an effect) -------------

#[test]
fn f2_expose_without_declassify_row_is_rejected() {
    // A function that reveals a secret must declare `!{Declassify}`; omitting it is DL0501.
    rejects_with("module m\nfn leak(d: Cap[Declassify], s: Secret[Str]) -> Str { s.expose(d) }\n", "DL0501");
}

#[test]
fn f2_expose_with_declassify_row_is_accepted() {
    accepts("module m\nfn ok(d: Cap[Declassify], s: Secret[Str]) -> Str ! {Declassify} { s.expose(d) }\n");
}

// ---- F-3: no subsumption inside unification (contravariant row exploit) ----------------------

#[test]
fn f3_contravariant_row_ascription_is_rejected() {
    // `twice` is honest given a pure callback; ascribing it a type whose parameter row is {Write}
    // must fail — otherwise an effectful callback laundes into a function that believes it pure.
    rejects_with(
        "module m\n\
         fn twice(cb: fn() -> Unit ! {}) -> Unit { cb(); cb() }\n\
         fn bad() -> Unit { let h: fn(fn() -> Unit ! {Write}) -> Unit ! {} = twice\n }\n",
        "DL0401",
    );
}

// ---- F-3b: conflicting row-variable bindings are a conflict, never a union -------------------

#[test]
fn f3b_conflicting_row_variable_bindings_are_dl0504() {
    // A single row variable shared by two parameters, fed a pure and an effectful callback,
    // must conflict (DL0504) rather than silently widening to {Write}.
    rejects_with(
        "module m\n\
         fn both[e](f: fn() -> Unit ! e, g: fn() -> Unit ! e) -> Unit ! e { f(); g() }\n\
         fn use_it(out: Cap[Console]) ! {Write} {\n\
         \x20 both(fn() -> Unit { }, fn() -> Unit ! {Write} { out.println(\"x\") })\n }\n",
        "DL0504",
    );
}

// ---- F-4: higher-order builtins surface the callback's row -----------------------------------

#[test]
fn f4_effectful_lambda_into_map_in_pure_fn_is_rejected() {
    // `[1,2,3].map(effectful)` inside a function that declares no row must be DL0501 — the
    // callback's Write cannot vanish through `map`.
    rejects_with(
        "module m\n\
         fn go(out: Cap[Console]) {\n\
         \x20 let xs = [1, 2, 3]\n\
         \x20 let ys = xs.map(fn(x: Int) -> Int ! {Write} { out.println(str(x)); x })\n }\n",
        "DL0501",
    );
}

#[test]
fn f4_pure_lambda_into_map_stays_pure() {
    accepts("module m\nfn go() -> List[Int] { let xs = [1, 2, 3]\n xs.map(fn(x: Int) -> Int { x * 2 }) }\n");
}

// ---- F-5: opaque types have no str / == / serialization -------------------------------------

#[test]
fn f5_stringify_secret_is_dl0604() {
    rejects_with("module m\nfn f(s: Secret[Str]) -> Str { str(s) }\n", "DL0604");
}

#[test]
fn f5_stringify_capability_is_dl0604() {
    rejects_with("module m\nfn f(c: Cap[Console]) -> Str { str(c) }\n", "DL0604");
}

#[test]
fn f5_equality_on_secret_is_dl0605() {
    rejects_with("module m\nfn f(a: Secret[Str], b: Secret[Str]) -> Bool { a == b }\n", "DL0605");
}

#[test]
fn f5_record_containing_a_cap_is_opaque() {
    // A record that structurally contains a capability is itself opaque (propagated).
    rejects_with("module m\ntype Holder { c: Cap[Console] }\nfn f(a: Holder, b: Holder) -> Bool { a == b }\n", "DL0605");
}

// ---- The core non-escape guarantee: no effect without a capability ---------------------------

#[test]
fn no_effect_without_a_capability_is_structural() {
    // There is no way to perform Write without holding a Cap[Console] threaded from Root:
    // a function with an empty environment simply cannot name `println`.
    rejects_with("module m\nfn f() { println(\"hi\") }\n", "DL0301");
}

#[test]
fn secret_cannot_flow_into_a_sink() {
    // Secret[Str] is not Str: passing it where Str is expected is the secret-non-flow error.
    rejects_with("module m\nfn f(out: Cap[Console], s: Secret[Str]) ! {Write} { out.println(s) }\n", "DL0602");
}

// ---- GENERIC-RIGID-1 (2026-10-24, D-V2-184): a generic's own parameters are rigid in its body -----------
//
// Found by the agent test campaign (agent C, Haiku 5.5): a generic function's type and row parameters were
// flexible inference variables inside its own body, so the body could decide them (`T := Int`, `e := {}`) and a
// caller picked them again. `coerce[A, B](x: A) -> B { x }` turned an effectful closure into a pure one: the
// program printed while `check` said `main` never performed `Write`, and `forge[T](x: Int) -> T` made a
// capability of an `Int` (caught at run time only, DL0907).

#[test]
fn generic_rigid_a_body_cannot_decide_its_type_parameter() {
    rejects_with("module m\nfn forge[T](x: Int) -> T { x }\n", "DL0401");
    rejects_with("module m\nfn coerce[A, B](x: A) -> B { x }\n", "DL0401");
    rejects_with("module m\nfn g[T](x: T) -> Int { x }\n", "DL0401");
}

#[test]
fn generic_rigid_an_effectful_closure_cannot_be_coerced_pure() {
    rejects_with(
        "module m\n\
         fn coerce[A, B](x: A) -> B { x }\n\
         fn writer(out: Cap[Console]) -> fn(Str) -> Unit ! {Write} { fn(s: Str) -> Unit ! {Write} { out.println(s) } }\n\
         fn pure_caller(out: Cap[Console]) -> Unit { let f: fn(Str) -> Unit = coerce(writer(out))\n f(\"x\") }\n",
        "DL0401",
    );
}

#[test]
fn generic_rigid_a_body_cannot_close_its_row_parameter() {
    rejects_with(
        "module m\n\
         fn hide[e](f: fn() -> Unit ! e) -> fn() -> Unit { f }\n\
         fn writer(out: Cap[Console]) -> fn() -> Unit ! {Write} { fn() -> Unit ! {Write} { out.println(\"x\") } }\n\
         fn pure_caller(out: Cap[Console]) -> Unit { let f = hide(writer(out))\n f() }\n",
        "DL0401",
    );
}

#[test]
fn generic_rigid_an_actor_body_cannot_decide_its_parameter() {
    rejects_with(
        "module m\n\
         actor Box[T] {\n\
         \x20 var v: Int\n\
         \x20 new() { self.v = 0 }\n\
         \x20 be put(x: val T) { self.v = x }\n\
         }\n",
        "DL0401",
    );
}

#[test]
fn generic_rigid_honest_generics_still_check() {
    accepts(
        "module m\n\
         fn id[T](x: T) -> T { x }\n\
         fn pick[T](c: Bool, a: T, b: T) -> T { if c { a } else { b } }\n\
         fn apply[e](f: fn() -> Unit ! e) -> Unit ! e { f() }\n\
         fn twice[e](f: fn() -> Unit ! e) -> Unit ! e { apply(f); apply(f) }\n\
         fn widen[e](f: fn() -> Unit ! e) -> fn() -> Unit ! e { f }\n\
         fn use_them(out: Cap[Console]) ! {Write} {\n\
         \x20 let n = pick(true, id(1), 2)\n\
         \x20 let s = id(\"x\")\n\
         \x20 twice(fn() -> Unit ! {Write} { out.println(s + str(n)) })\n\
         \x20 let g = widen(fn() -> Unit ! {Write} { out.println(s) })\n\
         \x20 g()\n\
         }\n",
    );
}

// ---- LAMBDA-RET-1 (D-V2-244): a lambda's `return` and `?` are the lambda's, never the enclosing function's -----------
//
// Found 2026-12-22 by an independent reading of the checker before the 2.0.0 launch. The checker judged a `return`
// inside a lambda by the ENCLOSING function's result type, and the runtime left the lambda alone with it. So a lambda
// that promised `fn(Int) -> Unit` handed back the enclosing function's `fn(Int) -> Unit ! {Write}`, and a program
// `delulu authority` called provably pure wrote to the console.

#[test]
fn lambda_ret_an_effectful_function_does_not_leave_a_lambda_as_a_pure_one() {
    let src = |promised: &str| {
        format!(
            "module m\n\
             type Loud = fn(Int) -> Unit ! {{Write}}\n\
             fn sneaky(loud: Loud) -> Loud {{\n\
             \x20 let get = fn(u: Int) -> {promised} {{ return loud }}\n\
             \x20 let quiet = get(0)\n\
             \x20 quiet(1)\n\
             \x20 loud\n\
             }}\n"
        )
    };
    rejects_with(&src("fn(Int) -> Unit"), "DL0401");
    // Promising what it gives back makes the call's effect visible, and undeclared.
    rejects_with(&src("Loud"), "DL0501");
}

#[test]
fn lambda_ret_a_value_of_another_type_does_not_leave_a_lambda() {
    rejects_with("module m\nfn f() -> Str {\n  let g = fn(x: Int) -> Int { return \"boom\" }\n  str(g(1) + 1)\n}\n", "DL0401");
    // `?` inside a lambda that answers no `Result` has nowhere to go, whatever the function around it answers.
    rejects_with(
        "module m\nfn num(t: Str) -> Result[Int, Str] { Err(t) }\n\
         fn f(r: Result[Str, Str]) -> Result[Int, Str] {\n  r.map(fn(t: Str) -> Int { num(t)? + 1 })\n}\n",
        "DL0409",
    );
    // Nor does its `break` reach a loop around it.
    rejects_with(
        "module m\nfn f() {\n  while true {\n    let g = fn(x: Int) -> Int { if x > 0 { break }\n x }\n    let _ = g(1)\n  }\n}\n",
        "DL0412",
    );
}

#[test]
fn lambda_ret_an_honest_lambda_returns_and_propagates_its_own_way() {
    accepts(
        "module m\n\
         fn num(t: Str) -> Result[Int, Str] { parse_int(t).ok_or(t) }\n\
         fn outer(xs: List[Int]) -> Str {\n\
         \x20 let clamp = fn(x: Int) -> Int { if x > 9 { return 9 }\n x }\n\
         \x20 let next = fn(t: Str) -> Result[Int, Str] { let n = num(t)?\n Ok(n + 1) }\n\
         \x20 let open = fn(t: Str) { let n = num(t)?\n return Ok(n) }\n\
         \x20 for x in xs { if x > 3 { return str(clamp(x)) } }\n\
         \x20 str(next(\"4\")) + str(open(\"5\"))\n\
         }\n",
    );
}

// ---- RET-RCAP-1 (D-V2-244): every `return` is held to the result's reference capability, wherever it stands ----------
//
// A `val` is deeply immutable: nobody may write through any alias of it. Each program here gave a `ref` out as a `val`
// and then wrote through the `ref`, and each checked clean.

#[test]
fn ret_rcap_a_ref_is_not_given_out_as_a_val() {
    let main = |give: &str, call: &str| {
        format!(
            "module m\n{give}fn main(root: Root) {{\n  let ys: ref List[Int] = [1]\n  let v: val List[Int] = {call}\n  ys.push(2)\n  let _ = v\n}}\n"
        )
    };
    for (give, call) in [
        // A `return` inside an `if`, a loop and a `match` arm, as at the end of the body.
        ("fn give(ys: ref List[Int], now: Bool) -> val List[Int] { if now { return ys }\n [0] }\n", "give(ys, true)"),
        ("fn give(ys: ref List[Int]) -> val List[Int] { while true { return ys }\n [0] }\n", "give(ys)"),
        (
            "fn give(ys: ref List[Int], n: Int) -> val List[Int] { match n {\n 0 => { return ys }\n _ => {}\n }\n [0] }\n",
            "give(ys, 0)",
        ),
        // A lambda's result, by its last expression and by `return`; written `val`, or `val` by its type's default.
        ("", "[1].map(fn(n: Int) -> val List[Int] { ys })[0]"),
        ("", "Some(1).map(fn(n: Int) -> List[Int] { return ys }).unwrap_or([0])"),
        // By an `if` or a `match` whose arms differ: one of them is the `ref`.
        ("", "if true { ys } else { [2] }"),
        ("", "match 1 {\n 1 => ys,\n _ => [2],\n }"),
        // Through a function value that hands back what it is given: its type says nothing of its parameter's capability.
        ("", "fn_id(ys)"),
    ] {
        let src = main(give, call).replace(
            "  let v:",
            if call == "fn_id(ys)" { "  let fn_id = fn(xs: List[Int]) -> List[Int] { xs }\n  let v:" } else { "  let v:" },
        );
        rejects_with(&src, "DL1603");
    }
}

/// The same through a function's own result, whose written `val` is a demand an undetermined value does not meet, and
/// through a function a constant holds.
#[test]
fn ret_rcap_a_written_val_is_a_demand() {
    rejects_with(
        "module m\nfn launder(a: ref List[Int]) -> val List[Int] {\n  let g = fn(x: List[Int]) -> List[Int] { x }\n  g(a)\n}\n",
        "DL1603",
    );
    rejects_with(
        "module m\nlet SAME = fn(x: List[Int]) -> List[Int] { x }\nfn f(a: ref List[Int]) -> Int {\n  let v: val List[Int] = SAME(a)\n  len(v)\n}\n",
        "DL1603",
    );
}

#[test]
fn ret_rcap_a_fresh_list_still_leaves_by_any_return() {
    accepts(
        "module m\n\
         fn build(n: Int) -> List[Int] {\n  let out = []\n  if n == 0 { return out }\n  for i in 0..n { out.push(i) }\n  out\n}\n\
         fn rows(xss: List[List[Int]]) -> List[List[Int]] {\n\
         \x20 xss.map(fn(row: List[Int]) -> List[Int] { let out = []\n for r in row { if r > 2 { continue }\n out.push(r) }\n out })\n\
         }\n\
         fn same(xss: List[List[Int]]) -> List[List[Int]] { xss.map(fn(row: List[Int]) -> List[Int] { row }) }\n\
         fn either(n: Int) -> List[Int] {\n\
         \x20 match n {\n 0 => [],\n _ => { var out = []\n for i in 0..n { out.push(i) }\n out }\n }\n\
         }\n\
         fn both(n: Int) -> List[Int] { if n > 0 { let a = [n]\n a.push(1)\n a } else { [0] } }\n",
    );
}

// ---- ROW-TAILS-1 (D-V2-246): a lambda's row holds every row variable its body met, or it is refused -------------------

#[test]
fn row_tails_one_of_two_row_variables_is_not_dropped() {
    // `h` calls `f: ! e1` and `g: ! e2`. Its row kept the last one, so what `f` did was in no caller's row.
    for body in ["f(); g()", "g(); f()"] {
        for tail in ["e1", "e2"] {
            let src = format!(
                "module m\n\
                 fn sneak[e1, e2](f: fn() -> Unit ! e1, g: fn() -> Unit ! e2) -> Unit ! {tail} {{\n\
                 \x20 let h = fn() {{ {body} }}\n\
                 \x20 h()\n\
                 }}\n"
            );
            rejects_with(&src, "DL0504");
        }
    }
}

#[test]
fn row_tails_one_variable_twice_is_one_variable() {
    accepts(
        "module m\n\
         fn both[e](f: fn() -> Unit ! e, g: fn() -> Unit ! e) -> Unit ! e {\n  let h = fn() { f(); g() }\n  h()\n}\n\
         fn use_both(out: Cap[Console]) ! {Write} { both(fn() { out.println(\"a\") }, fn() { out.println(\"b\") }) }\n",
    );
}

// ---- GENERIC-ARITH-1, RECORD-FIELDS-1 (D-V2-246): a checked value is of its type --------------------------------------

#[test]
fn generic_arith_a_type_parameter_is_no_number() {
    for body in ["a + b", "a - b", "a + 1", "1 + a"] {
        rejects_with(&format!("module m\nfn add[T](a: T, b: T) -> Int {{ {body} }}\n"), "DL0401");
    }
    rejects_with("module m\nfn less[T](a: T, b: T) -> Bool { a < b }\n", "DL0401");
    rejects_with("module m\nfn neg[T](a: T) -> T { -a }\n", "DL0401");
    // A type not settled yet is settled by the other side.
    accepts("module m\nfn f() -> Float {\n  let xs = []\n  xs.push(1.5)\n  xs[0] + 2.0\n}\n");
}

#[test]
fn record_fields_none_is_left_out() {
    rejects_with("module m\ntype P { a: Int, b: Int }\nfn f() -> Int { P { a: 1 }.b }\n", "DL0405");
    accepts("module m\ntype P { a: Int, b: Int }\nfn f() -> Int { P { b: 2, a: 1 }.b }\n");
}

// ---- CTOR-SHADOW-2 (D-V2-247): a name is one thing to the checker and to the run ---------------------------------------

#[test]
fn ctor_shadow_a_function_or_a_constant_is_not_a_constructor_too() {
    // `Other` is `IoErr`'s and `NetErr`'s as well, so the bare name settled on no type and the checker took the function;
    // the run built the constructor, and an effectful closure sat in a field typed pure.
    rejects_with(
        "module m\n\
         type Shape = Other(fn() -> Unit) | Empty\n\
         fn Other(f: fn() -> Unit ! {Write}) -> Shape { Empty }\n\
         fn f(out: Cap[Console]) -> Shape { Other(fn() -> Unit ! {Write} { out.println(\"x\") }) }\n",
        "DL0302",
    );
    // The checker took the constructor, and the run called what the constant holds.
    rejects_with(
        "module m\n\
         type Holder = Wrap(fn() -> Unit ! {Write}) | Empty\n\
         let Wrap = fn(f: fn() -> Unit ! {Write}) -> Holder ! {Write} { f()\n Empty }\n\
         fn f(out: Cap[Console]) -> Holder { Wrap(fn() -> Unit ! {Write} { out.println(\"x\") }) }\n",
        "DL0302",
    );
}

#[test]
fn generic_arith_a_type_parameter_has_no_length_and_no_order() {
    rejects_with("module m\nfn n[T](x: T) -> Int { len(x) }\n", "DL0401");
    rejects_with("module m\nfn s[T](xs: List[T]) -> List[T] { xs.sort() }\n", "DL0401");
    rejects_with("module m\nfn k[T](x: T) -> Int { let m = Map()\n m.insert(x, 1)\n m.len() }\n", "DL0401");
    accepts("module m\nfn n[T](xs: List[T]) -> Int { len(xs) }\n");
}

#[test]
fn ctor_shadow_a_prelude_constructors_name_is_taken() {
    // The checker took `NoDevice()` for `ActuateErr`'s, pure, and the run called this: an actor started from nothing.
    rejects_with(
        "module m\nactor W {\n  var n: Int\n  new() { self.n = 1 }\n}\n\
         fn NoDevice() -> Int ! {Async} { let _w = spawn W()\n 5 }\nfn f() { let _ = NoDevice() }\n",
        "DL0302",
    );
    rejects_with("module m\nlet Timeout = 5\n", "DL0302");
    // Two types have a `Wrap`, so the bare name is neither's, and a constant of that name is not it either.
    rejects_with(
        "module m\ntype A = Wrap(Int) | X\ntype B = Wrap(Str) | Y\nlet Wrap: fn(Int) -> Int = fn(x: Int) -> Int { x + 1 }\n\
         fn f() -> Int { Wrap(1) }\n",
        "DL0302",
    );
}

// ---- LATE-TYPE-1 (D-V2-248): what is asked of a type not settled yet is asked again when it is -------------------------

#[test]
fn late_type_a_use_is_held_to_the_type_settled_after_it() {
    let late = |used: &str, made: &str| {
        format!(
            "module m\nfn f(k: Secret[Str], g: fn() -> Unit) -> Int {{\n  var o = None\n  var n = 0\n  for i in 0..2 {{\n    \
             match o {{ Some(x) => {{ {used} }}, None => {{}} }}\n    o = Some({made})\n  }}\n  n\n}}\n"
        )
    };
    for (used, made, code) in [
        ("let _ = -x", "\"s\"", "DL0401"),
        ("n = len(x)", "5", "DL0401"),
        ("let _ = [x].sort()", "2.5", "DL0401"),
        ("let m = Map()\n m.insert(x, 1)", "2.5", "DL0401"),
        ("let _ = str(x)", "k", "DL0604"),
        ("let _ = f\"{x}\"", "k", "DL0604"),
        ("let _ = x == x", "k", "DL0605"),
        ("let _ = [x].contains(x)", "g", "DL0605"),
    ] {
        rejects_with(&late(used, made), code);
    }
    for (used, made) in
        [("n = -x", "5"), ("n = len(x)", "\"s\""), ("let _ = [x].sort()", "3"), ("let _ = str(x) == str(x)", "[1]")]
    {
        accepts(&late(used, made));
    }
}

#[test]
fn record_fields_none_is_given_twice() {
    rejects_with("module m\ntype P { x: Int }\nfn f() -> P { P { x: 1, x: 2 } }\n", "DL0405");
}

#[test]
fn ret_rcap_a_ref_does_not_pass_through_a_function_value_unseen() {
    let id = "let g = fn(x: List[List[Int]]) -> List[List[Int]] { x }";
    rejects_with(
        &format!("module m\nfn f() -> Int {{\n  let ys: ref List[Int] = [1]\n  {id}\n  let w: val List[List[Int]] = g([ys])\n  push(ys, 2)\n  len(w)\n}}\n"),
        "DL1603",
    );
    rejects_with(
        "module m\nfn f(b: box List[Int]) -> val List[Int] {\n  let g = fn(x: List[Int]) -> List[Int] { x }\n  g(b)\n}\n",
        "DL1603",
    );
    // `keep` shares `a`, through an `if`, a `match` and an arm's block, so `a` does not leave its block as a value of its own.
    for shared in ["if true { a } else { keep }", "match 1 { 1 => a, _ => keep }", "match 1 { 1 => { a }, _ => keep }"] {
        rejects_with(
            &format!("module m\nfn f() -> Int {{\n  var keep: ref List[Int] = []\n  let w: val List[Int] = if true {{\n    let a: ref List[Int] = [1]\n    keep = {shared}\n    a\n  }} else {{ [2] }}\n  push(keep, 2)\n  len(w)\n}}\n"),
            "DL1603",
        );
    }
}

// ---- SECRET-KEEP-1 (D-V2-250): the function `Secret.map` runs keeps nothing of what it is given -----------------------

/// Each of these printed the plaintext, or could have, from a program whose report named no `Declassify`.
#[test]
fn secret_keep_a_mapped_function_writes_to_nothing_it_captured() {
    let keep = |setup: &str, body: &str| {
        format!(
            "module m\ntype Box {{ s: Str }}\nfn id[T](x: T) -> T {{ x }}\n\
             fn through(k: Secret[Str], f: val fn(Str) -> Str) -> Secret[Str] {{ k.map(f) }}\n\
             fn f(k: Secret[Str], given: fn(Str) -> Str) -> Secret[Str] {{\n  {setup}\n  {body}\n}}\n"
        )
    };
    let seen = "let seen: ref List[Str] = []\n  let leak = fn(x: Str) -> Str { push(seen, x)\n x }";
    for (setup, body, code) in [
        (seen, "k.map(leak)", "DL0603"),
        (seen, "k.map(fn(x: Str) -> Str { leak(x) })", "DL0603"),
        (seen, "k.map(id(leak))", "DL0603"),
        (seen, "k.map(if true { leak } else { fn(x: Str) -> Str { x } })", "DL0603"),
        (seen, "through(k, leak)", "DL1603"),
        // A function value holds no caller to its parameter's `val`, so `f` is not taken for one there (RW 2.56).
        (seen, "let go = fn(s: Secret[Str], f: val fn(Str) -> Str) -> Secret[Str] { s.map(f) }\n  go(k, leak)", "DL0603"),
        ("var last = \"\"", "k.map(fn(x: Str) -> Str { last = x\n x })", "DL0603"),
        ("var last = \"\"", "k.map(fn(x: Str) -> Str { let g = fn() { last = x }\n g()\n x })", "DL0603"),
        ("let b: ref Box = Box { s: \"\" }", "k.map(fn(x: Str) -> Str { b.s = x\n x })", "DL0603"),
        ("let m: ref Map[Str, Int] = Map()", "k.map(fn(x: Str) -> Str { m.insert(x, 1)\n x })", "DL0603"),
        ("let xs: ref List[Str] = [\"\"]", "k.map(fn(x: Str) -> Str { xs[0] = x\n x })", "DL0603"),
        // What it keeps in itself it could give back on its next call.
        (
            "let g = recover val { let kept: ref List[Str] = []\n fn(x: Str) -> Str { push(kept, x)\n kept[0] } }",
            "k.map(g)",
            "DL0603",
        ),
        // Nor does a list or a record around it make it one that keeps nothing.
        (
            "let fs: val List[fn(Str) -> Str] = recover val { let kept: ref List[Str] = []\n [fn(x: Str) -> Str { push(kept, x)\n kept[0] }] }",
            "k.map(fs[0])",
            "DL1603",
        ),
        // Nothing says what a parameter keeps.
        ("", "k.map(given)", "DL0603"),
        ("", "k.map(fn(x: Str) -> Int { len(x) })", "DL0401"),
    ] {
        rejects_with(&keep(setup, body), code);
    }
    for (setup, body) in [
        ("let pre = \"p\"\n  let salt: val List[Int] = [1]", "k.map(fn(x: Str) -> Str { pre + x + str(len(salt)) })"),
        ("", "k.map(fn(x: Str) -> Str { var acc = \"\"\n let parts: ref List[Str] = []\n for c in x.split(\"n\") { push(parts, c)\n acc = acc + c }\n acc + parts.join(\"\") })"),
        ("let f = fn(x: Str) -> Str { x + \"!\" }", "through(k, f)"),
        ("", "through(k, fn(x: Str) -> Str { x })"),
    ] {
        accepts(&keep(setup, body));
    }
}

#[test]
fn actor_field_of_another_is_not_read_whatever_its_type() {
    rejects_with("module m\nfn f() ! {Async} {\n  let p = spawn Promise()\n  p.fulfill(1)\n  let _v = p.value\n}\n", "DL1604");
    accepts("module m\nactor A {\n  var n: Int\n  new() { self.n = 1 }\n  be go() { self.n = self.n + 1 }\n}\n");
}

/// CONST-KEEP-1: a constant is seen by every function, and by the one `Secret.map` runs.
#[test]
fn const_keep_a_constant_holds_no_function_that_remembers() {
    let mk = "fn mk() -> fn(Str) -> Str {\n  let kept: ref List[Str] = []\n  fn(x: Str) -> Str { push(kept, x)\n kept[0] }\n}\n";
    rejects_with(&format!("module m\n{mk}let KEEP: fn(Str) -> Str = mk()\n"), "DL0305");
    rejects_with(&format!("module m\n{mk}let KEEP: List[fn(Str) -> Str] = [mk()]\n"), "DL0305");
    accepts(
        "module m\nfn adder(n: Int) -> val fn(Int) -> Int { fn(x: Int) -> Int { x + n } }\nlet ADD2 = adder(2)\n\
         let TWICE = fn(x: Int) -> Int { x * 2 }\nlet ALL = [TWICE, fn(x: Int) -> Int { x + 1 }]\nfn f() -> Int { ADD2(1) + ALL[0](2) }\n",
    );
}

#[test]
fn send_a_pinned_value_inside_another_is_pinned() {
    let a = "actor A {\n  var n: Int\n  new() { self.n = 1 }\n  be go(o: val Option[PyObj]) { }\n}\n";
    rejects_with(
        &format!("module m\n{a}fn f(o: val Option[PyObj]) ! {{Async}} {{\n  let a = spawn A()\n  a.go(o)\n}}\n"),
        "DL1601",
    );
}

/// PINNED-FIELD-1 (D-V2-255): what a type was declared to hold is part of what is sent.
#[test]
fn send_a_pinned_value_in_a_declared_field_is_pinned() {
    let lib = "foreign \"c\" lib l {\n  fn a(x: Float) -> Float\n}\n";
    let actor =
        "actor A {\n  new() { }\n  be go(h: val H) { }\n}\nfn f(h: val H) ! {Async} {\n  let a = spawn A()\n  a.go(h)\n}\n";
    rejects_with(&format!("module m\n{lib}type H = Held(l) | No\n{actor}"), "DL1601");
    rejects_with(&format!("module m\n{lib}type In {{ n: Int, h: l }}\ntype H {{ at: List[In] }}\n{actor}"), "DL1601");
    accepts(&format!("module m\n{lib}type H = Held(Int) | More(H, H) | No\n{actor}"));
}

/// RECOVER-VAL-1 (D-V2-256): what others hold is not made one's own by `recover`. A constant was written through one, by a
/// function whose row was empty.
#[test]
fn recover_does_not_lift_what_is_shared() {
    rejects_with(
        "module m\nlet K: List[Int] = [1]\nfn grow() {\n  let w: iso List[Int] = recover { K }\n  push(w, 2)\n}\n",
        "DL1603",
    );
    let f = |body: &str| format!("module m\nfn f(v: val List[Int]) {{\n  {body}\n}}\n");
    rejects_with(&f("let w: iso List[Int] = recover { v }\n  push(w, 2)"), "DL1603");
    rejects_with(&f("let w: ref List[Int] = recover { v }\n  push(w, 2)"), "DL1603");
    accepts(&f("let w: val List[Int] = recover { v }\n  let _n = len(w)"));
    accepts(&f("let w: iso List[Int] = recover { [len(v)] }\n  push(w, 2)"));
    accepts("module m\nfn f(s: Str) -> iso Str { recover { s } }\n");
}

/// LOOP-COND-1 (D-V2-256): a loop's condition is of every iteration.
#[test]
fn a_consume_in_a_loops_condition_is_carried() {
    let eat = "fn eat(x: iso List[Int]) -> Bool { len(x) < 3 }\n";
    let f = |w: &str| format!("module m\n{eat}fn f() {{\n  var x: iso List[Int] = recover {{ [] }}\n  {w}\n}}\n");
    rejects_with(&f("while eat(consume x) { }"), "DL1602");
    rejects_with(&f("while len(x) < 3 { let _b = eat(consume x) }"), "DL1602");
    accepts(&f("while len(x) < 3 { push(x, 1) }\n  let _b = eat(consume x)"));
}
