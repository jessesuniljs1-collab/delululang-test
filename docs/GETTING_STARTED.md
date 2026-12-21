# Getting started with DeluluLang

This page takes you from an installed `delulu` to writing real programs. It assumes you can
program in something else and want the parts of DeluluLang that are *not* like that thing.

**Every code block on this page is a real file in [`examples/guide/`](../examples/guide/), and a
CI gate checks that all of them compile and that none of them fails at runtime with a compiler
bug.** That gate exists because this project shipped a reference sample that checked clean and
could not run; see [`design/HARDENING_CAMPAIGN.md`](design/HARDENING_CAMPAIGN.md) C13.

Install first — see [Installing](../README.md#installing) in the README.

---

## 1. The one idea that is different

Your program starts with **nothing**. Not "nothing dangerous" — nothing at all. It cannot print,
read a file, tell the time, or generate a random number until a human hands it that right on the
command line.

```delulu
module hello

fn main(root: Root) ! {Write} {
    let out = root.console()
    out.println("Hello, Delulu")
}
```

```sh
delulu run hello.delulu                    # DL0703 — `console` was not granted
delulu run hello.delulu --grant console    # Hello, Delulu
```

Two halves make this work, and you need both:

- **`Cap[Console]`** is the *permission* — an unforgeable value you must be handed.
- **`! {Write}`** is the *row* — the function's public promise about what it may do.

A capability without a matching row is a type error. A row you cannot back with a capability is a
promise you cannot keep. Together they mean `delulu authority` can compute, from the code alone,
everything a program can do to your machine:

```sh
delulu authority hello.delulu
```

```
Authority of `hello` — what this program can do to your system:
  effects:      Write
  capabilities:
    - Console  stdio
  secrets:      (none)
  pure fns:     (none)
  foreign:      (none — no code outside the guarantee)
```

## 2. Types — records and sums

[`examples/guide/01_types.delulu`](../examples/guide/01_types.delulu)

A **record** uses braces:

```delulu
type Point {
    x: Float,
    y: Float,
}
```

A **sum** uses `=` and `|`. This is the one most people guess wrong — it is not braces:

```delulu
type Shape = Circle(Float) | Rect(Float, Float) | Empty
```

Sums are recursive, which is what makes trees, lists, and syntax nodes possible:

```delulu
type Tree = Leaf | Node(Tree, Int, Tree)
```

`match` takes a sum apart, and the checker proves the match is **exhaustive** — miss a variant and
you get `DL0407` before the program runs:

```delulu
fn area(s: Shape) -> Float {
    match s {
        Circle(r) => 3.14159 * r * r
        Rect(w, h) => w * h
        Empty => 0.0
    }
}
```

## 3. Lists and `Option`

[`examples/guide/02_option_and_lists.delulu`](../examples/guide/02_option_and_lists.delulu)

`List.get` is **total**: it returns `Option[T]`, never a crash and never a silent wrong answer.
There is no way to index a list unsafely, so "index out of bounds" is not a class of bug here.

```delulu
fn at_or(xs: List[Int], i: Int, fallback: Int) -> Int {
    match xs.get(i) {
        Some(v) => v
        None => fallback
    }
}
```

`push` **mutates in place and yields `Unit`** — it is a statement, not an expression. Note the
binding is `let`: what changes is the list cell, not which list the name refers to.

**A written type with no capability keyword means `val`, read-only, in a `let` as in a parameter.**
`let out = []` can be pushed to; `let out: List[Int] = []` cannot (DL1604, which points at the type).
To write the type and keep the write access, say so: `let out: ref List[Int] = []`. The same holds for
a `Map`: `let m: ref Map[Str, Int] = Map()`.

```delulu
fn evens_up_to(n: Int) -> List[Int] {
    let out = []
    var i = 0
    while i <= n {
        if i % 2 == 0 { out.push(i) }
        i = i + 1
    }
    out
}
```

There is no `()` unit literal, so "else do nothing" is written by leaving the `else` off — an `if`
without `else` is a statement.

**Iterating a list is a `for` loop.** `for x in xs { … }` binds `x` to each element of a `List[T]`
in turn; `break` ends the loop early and `continue` skips to the next element. The loop performs no
effect of its own — its authority is exactly its body's, so a `for` with a pure body stays proved
pure.

```delulu
fn sum_positive(xs: List[Int]) -> Int {
    var total = 0
    for x in xs {
        if x == 0 { continue }   // skip zeros
        if x < 0 { break }       // stop at the first negative
        total = total + x
    }
    total
}
```

The list is fixed when the loop starts, so mutating it inside the body cannot change how many times
the loop runs. `break`/`continue` outside a loop are a compile error (`DL0412`), and `for` over
anything that is not a list is `DL0411`.

**Counting is a range.** `0..n` is the `Int`s from `0` up to but not including `n`, and `1..=n` runs
up to and including `n`; `range(lo, hi)` is `lo..hi` written as a call. A range is a `List[Int]`, so
every list method takes one, and a `for` over it counts without building the list:

```delulu
fn triangle(n: Int) -> Int {
    var total = 0
    for i in 1..=n {
        total += i
    }
    total
}

fn evens(n: Int) -> List[Int] {
    (0..n).step_by(2)   // [0, 2, 4, …]; `(0..n).reverse()` counts down
}
```

A range binds looser than arithmetic, so `0..n + 1` is `0..(n + 1)`. Its bounds are `Int`s (a
`Float` bound is `DL0401`, and the message says how to step by a fraction); `for _ in 0..n` repeats
a body `n` times. A range used as a list holds at most 268,435,456 values (`DL0908` past that); a
`for` over one has no such limit.

**Text is built with an f-string.** `f"…"` interpolates: each `{…}` hole is any expression, turned into text exactly
as `str(…)` turns it (so a secret is refused there too, `DL0604`), and `{{`/`}}` write a brace. A plain `"…{x}…"` is
literal text, as it always was. A hole holds one expression — Python's `{x:.2f}` is refused with the method to call:

```delulu
fn row(name: Str, qty: Int, price: Float) -> Str {
    f"{name.pad_right(10, " ")}|{str(qty).pad_left(4, "0")}|{price.to_fixed(2)}"
}
// row("tea", 7, 2.675) is "tea       |0007|2.67"
```

`s[i]` is the `i`th character, a one-character `Str` (`DL0903` past either end); a string never changes in place, so
`s[i] = …` is `DL0405`. Every position counts characters, never bytes: `len(s)`, `s.slice(lo, hi)`, and
`s.find(sub)` / `s.rfind(sub)`, which return `Option[Int]`. `s.count(sub)`, `s.ends_with(t)`, `s.repeat(n)`,
`s.trim_start()`, `s.trim_end()` and `s.is_empty()` complete the everyday set; `x.to_fixed(d)` writes a `Float` with `d`
decimals, rounded as Python's `f"{x:.2f}"` rounds. `str` of a `Float` is the shortest text that reads back as the same
number, with an exponent below `0.0001` and from `1.0e16` up — `str(1.0e300)` is `1.0e300` — and a Float literal
always has its fraction (`1e300` is `DL0104`, whose message spells `1.0e300`). A `match` on a `Str` with literal arms
(`"left" => …`) runs on both engines.

**Bits are an `Int`'s.** `&`, `|`, `^` and `~` work on an `Int`'s 64 bits, `<<` and `>>` move them, each with its
compound form (`flags |= 1 << 3`), and a literal may be written in hexadecimal, octal or binary, grouped by `_`:

```delulu
fn perms(mode: Int) -> Str {
    let r = if (mode & 0o4) != 0 { "r" } else { "-" }
    let w = if (mode & 0o2) != 0 { "w" } else { "-" }
    let x = if (mode & 0o1) != 0 { "x" } else { "-" }
    r + w + x
}
// perms(0o755 >> 6) is "rwx"; perms(0b101) is "r-x"; 0xC0FFEE & 0xFF is 238
```

They bind as in Python and Rust — tighter than a comparison, so `x & 1 == 0` asks whether `x` is even, and looser
than arithmetic, so `1 << n - 1` is `1 << (n - 1)` — but `delulu fmt` writes the parentheses anyway wherever a bitwise
operator stands beside a different one, because C, Java and JavaScript read `x & 1 == 0` the other way. `>>` copies
the sign in (`-8 >> 1` is `-4`) and `<<` drops the bits it pushes past the 64th (`1 << 63` is the smallest `Int`). A
count outside 0 to 63 is `DL0908`, never quietly taken modulo 64 as the hardware takes it: hold a count that comes from
data in range first, `1 << (n & 63)`. `&`, `|` and `^` on two `Bool`s are refused with the operator a `Bool` takes
(`&&`, `||`, `!=`), and `!n` on an `Int` with `~`.

> **The collection surface, and the three places it deliberately refuses.** As of 2026-09-20
> (V2 phase P3) `List` has fifteen methods — `len`, `is_empty`, `get`, `push`, `pop`, `map`,
> `filter`, `find`, `fold`, `sort`, `reverse`, `concat`, `slice`, `contains`, `join` — `Str` has ten,
> and `Map[K, V]` exists. Until then `List` had four and there was no map at all, which is worth
> knowing if you read an older document.
>
> The higher-order ones carry their callback's effect row into yours (audit rule **R-4**), so a
> `filter` whose predicate prints makes *your* function `!{Write}` too. That is the design, not a
> restriction: it is what stops an effect hiding inside a lambda.
>
> Three refusals will find you eventually, and each says why:
>
> - **`xs.sort()` on a `List[Float]`** is refused. `Float` has no total order — NaN compares false
>   against every value including itself — so a comparison sort places it by accident of the
>   algorithm. Decide what NaN means for your data and write that comparison yourself.
> - **`xs.contains(x)` on secrets or capabilities** is refused with the same code `==` gives
>   (`DL0605`). Use `Secret.verify`, which is constant-time and carries `Declassify`.
> - **A `Map` key must be `Str`, `Int` or `Bool`** in 1.x. A `Float` key is refused for the reason
>   above plus `-0.0 == 0.0`; a structural key would need a canonical form this version does not
>   define.
>
> `Map` iteration is **ascending by key**, and `keys()` and `values()` come back in that same order,
> so you can pair them position by position. That is a promise, not an implementation detail: map
> output is reproducible across runs and platforms, which is why a test can compare it.
>
> `to_upper`/`to_lower` are full Unicode and are **not a security normalization** — never case-fold
> to compare a path, a host name or a capability. `str(x)` still exists, and a `for` loop over an
> accumulator is still the right answer when no method fits.
>
> **Math is written as methods** (RW 2.38): `(-3).abs()`, `a.max(b)`, `n.clamp(0, 10)`, `2.pow(10)`,
> `2.0.sqrt()`, `x.round()`, `x.pow(1.5)`, `angle.sin()`, `y.atan2(x)`, `x.ln()`. An `Int` that
> overflows, or a division by zero, stops the program on purpose (DL0901, DL0902); to ask first, use
> the checked forms — `n.checked_div(d)` is an `Option[Int]`, `None` exactly where `n / d` would stop.
> A `Float` never stops: `(-1.0).sqrt()` is `NaN`, which `x.is_nan()` tells you. And `x.to_int()` is
> the careful way from a `Float` to an `Int` (`None` for a NaN or an infinity), where `int(x)` would
> quietly answer `0` or `Int`'s limit.

## 4. Errors

[`examples/guide/03_errors.delulu`](../examples/guide/03_errors.delulu)

There are no exceptions. A function that can fail says so in its type, and the caller deals with
it. No invisible control flow is what keeps the effect row an honest summary of what a call can do.

The error type is an ordinary sum, so a caller can `match` on *why* something failed instead of
picking apart a message string:

```delulu
type ParseErr = Empty | NotANumber(Str)

fn to_int(s: Str) -> Result[Int, ParseErr] {
    if s.len() == 0 {
        Err(Empty)
    } else {
        match parse_int(s) {
            Some(n) => Ok(n)
            None => Err(NotANumber(s))
        }
    }
}

fn describe(s: Str) -> Str {
    match to_int(s) {
        Ok(n) => "parsed " + str(n)
        Err(e) => match e {
            Empty => "empty input"
            NotANumber(bad) => "not a number: " + bad
        }
    }
}
```

That also shows the conversion you will write constantly: the prelude builtin `parse_int` answers
`Option[Int]` — "a number or not" — and wrapping it in a `Result` records *which* failure happened.

`?` propagates an `Err` to the caller unchanged, and only where the error types already line up —
there is no implicit conversion, because a silent error conversion is exactly the invisible
behaviour this language refuses:

```delulu
fn read_two(fs: Cap[FsRead]) -> Result[Str, IoErr] ! {Read} {
    let a = fs.read_text("a.txt")?
    let b = fs.read_text("b.txt")?
    Ok(a + b)
}
```

`return` leaves a function early, with a value its return type must accept — as a statement, or where an expression
is expected, such as a match arm: `None => return Err(NotANumber(s))` (`delulu fmt` writes that arm as a block).

**Filesystem calls fail with `IoErr`; network calls fail with `NetErr`.** Different sums, different
variants, and `?` will not bridge them for you.

## 5. Effects and rows

[`examples/guide/04_effects.delulu`](../examples/guide/04_effects.delulu)

Omit the row and the function is **pure** — it may perform no effect at all, and the compiler
proves it rather than trusting a comment:

```delulu
fn normalize(name: Str) -> Str {
    name.trim()
}
```

Effects accumulate up the call graph. A function that calls an effectful one must declare that
effect too, all the way up to `main`:

```delulu
fn greet(out: Cap[Console], name: Str) ! {Write} {
    out.println("hello, " + normalize(name))
}

fn banner(out: Cap[Console]) ! {Write} {
    greet(out, "world")
}
```

**Row polymorphism** is what stops that from being unbearable. `e` is a row variable, so `apply`
has *exactly* the row of the function it is handed — a pure callback keeps it pure:

```delulu
fn apply[T, U, e](f: fn(T) -> U ! e, x: T) -> U ! e {
    f(x)
}
```

Named functions are values: `apply(double, 21)` works, as does `xs.map(double)`.

## 6. Capabilities — effects and resource kinds are different words

[`examples/guide/05_capabilities.delulu`](../examples/guide/05_capabilities.delulu)

This trips up nearly everyone:

| In the row (an **effect**) | In the type (a **resource kind**) |
|---|---|
| `! {Read}` | `Cap[FsRead]` |
| `! {Write}` | `Cap[FsWrite]`, `Cap[Console]` |
| `! {Net}` | `Cap[Http]` |
| `! {Declassify}` | `Cap[Declassify]` |

Writing `Cap[Net]` is `DL0307`. The split is deliberate (constitution invariant 6): **the row
proves what *kind* of thing a function can do and is checked at compile time; the capability's
scope decides *which* file or host and is checked when it runs.** Nothing claims a compile-time
guarantee about a specific path or hostname — the language cannot prove one without dependent
types, and it refuses to imply otherwise.

Minting a capability is **pure**. Deriving the handle performs no effect and puts none in the row; *using* it
does. It is still checked when it runs: a mint the run was not granted is refused at that call (DL0703), on an
ordinary run and under `--lease` alike, so `root.fs_read("./a")` fails where it is written, before any read.

**`Cap[Http]` fetches over verified HTTPS, and only from the hosts you grant.** `client.get(url)`
type-checks, is counted in the authority report, is checked against the granted hosts, and then the
runtime makes the request itself: it resolves the name, refuses the address if it is loopback,
private or a cloud-metadata endpoint (unless you granted that host with `--grant net.special=HOST`),
connects to exactly the address it checked, and verifies the certificate against your system's
trust store. A redirect goes through the same checks, and the response is size-bounded. Your program
gets `Ok(body)` or `Err(NetErr)` — and when the answer is `Refused`, the reason is printed on stderr
for you, not handed to the program. Plain `http://` is refused, always.

**A request can carry headers:** `client.get_with(url, headers)`, where `headers` is a `Map[Str, Str]`
(`let hs = Map()` then `hs.insert("Accept", "application/json")`). The same checks hold, and the
headers are held to rules of their own before anything is resolved: each name an HTTP token, each
value printable ASCII with no line break, no two names that differ only in case, at most 32 of them —
and none of the headers the runtime sends itself (`Host`, the framing and connection headers,
`Proxy-*`, `Accept-Encoding`). They go only to the host and port your URL names: a redirect elsewhere
drops them. The run report lists, for each hop, the NAMES of the headers it carried — never a value.

**A request can carry a secret — only to where its grant says.** `client.get_with_secret(url, headers,
"Authorization", token)` sends the `Secret[Str]` `token` as that header's value; your program never reads
it, so this needs no `Declassify`. The grant names the secret's **audience**:
`--grant secret:API_TOKEN@api.example.com=VALUE` (or `=env:VAR`; several hosts with commas, a port after
a colon — `@api.example.com,uploads.example.com:8443`). The host and port of your URL must be in it, or
the request is refused before anything is resolved (`[egress: audience]` on stderr; the program gets
`Refused`); a secret granted with no `@` is sent nowhere. A redirect to another host or port drops the
secret with the other headers. `token.map(fn(s: Str) -> Str { "Bearer " + s })` keeps the audience. The
run report names, for each hop, which secret it carried — never its bytes. Trust the audience with the
secret: what a server in it does with the bytes, echoing them back included, is the server's. Under
`--broker daemon` or `--lease` the bytes are the broker's: it hands them to the run's network client for
the one origin the request names, only if the run's grant node names that origin for the secret, and
records a `send` — so a delegation says where a secret may go: `delulu grants delegate --secret API_TOKEN
--secret-to API_TOKEN@api.example.com …` (a child may name fewer origins, never another one). A leased
run's send is guarded like a declassification: approve it per destination, `delulu guard request g_NODE
--use declassify:API_TOKEN@api.example.com:443 --why "…"`. Not yet: a `--sandbox` guest (it holds no
secret). Under `--engine wasm` it runs as on the interpreter (`get_with_secret` since D-V2-174,
`post_with_secret` since 2026-10-23). `put_with_secret`, `patch_with_secret` and `delete_with_secret` send it by
their own methods (D-V2-208), each needing its method in the grant (`--grant net=api.example.com:PUT`).

Secrets have no string form and no equality. **Two** operations get information out to your program,
and **both carry the `Declassify` effect**, so "this function reveals something about a secret" is visible in
its type: `expose` yields the whole value and also needs `Cap[Declassify]`; `verify` yields one bit,
constant-time, and needs no capability. `verify` is usually the one you want — but it is not free,
and a function calling it must declare `!{Declassify}`.

**What this does and does not buy.** `Secret.map` hands its closure the plaintext, gated only on
purity — and purity is not confidentiality — so `map` and `verify` compose into an equality oracle
against a string you choose. Declaring the effect makes that **visible**, not impossible. Treat
`Secret` as protection against accidental disclosure and an honest report of deliberate disclosure.
See `docs/QUESTIONS.md` §1.7.

## 7. Actors

[`examples/guide/06_actors.delulu`](../examples/guide/06_actors.delulu)

An actor owns its state; a reference to one is `tag`, which lets you send and read nothing.

```delulu
actor Worker {
    var done: Int

    new(worker_id: Int) { self.done = 0 }

    be job(n: Int) {
        self.done = self.done + n
    }
}
```

**The rule that is easy to miss:** sending to another actor is an *effect*. A behavior that sends
must declare `! {Async}`, like any other effect anywhere else. Concurrency is not a parallel
system here — it rides the same rows as everything else.

```delulu
be dispatch(w: tag Worker, n: Int) ! {Async} {
    w.job(n)
}
```

## 8. Packages

A package is a directory with a `delulu.toml` and a `src/`:

```toml
[package]
name = "greeter"
version = "0.1.0"
kind = "bin"

[authority]
effects  = ["Read", "Write"]
fs.read  = ["./config"]
fs.write = []
net      = []
secrets  = []
```

```delulu
// src/main.delulu
module greeter
import greeter.greetings

fn main(root: Root) ! {Write} {
    let out = root.console()
    out.println(salutation("world"))
}
```

```sh
delulu check examples/greeter        # resolves deps, verifies pins AND authority
delulu authority examples/greeter    # the whole package's authority
```

**Sources must live under `src/`.** A `.delulu` file sitting beside `delulu.toml` is not part of the
package — the toolchain only looks in `src/`. `delulu build` refuses a package it found no modules in
rather than reporting a clean build of nothing, so if you see

```
note: no `.delulu` modules found under <pkg>/src — a DeluluLang package keeps its sources in `src/`
```

move the file into `src/`. Note also which commands take which argument: `build`, `check`,
`authority`, and `plugin build` accept a **package directory** (`check` and `authority` also accept a
single file); `run` takes a **single file** only. Naming a directory where `run` expects a file says
so and points you at `build`.

The `[authority]` block is a **ceiling**. Code that exceeds what the manifest declares is an error,
so a dependency cannot quietly grow new powers in a patch release — that is what
`delulu authority --diff <old.lock> <new.lock>` is for, and it belongs in your CI.

**`import` must come before the first item**, directly under the `module` header.

## 9. Tests

`test` blocks live next to the code and are compiled out of builds:

```delulu
test "double doubles" {
    assert_eq(double(21), 42)
}

test "the console writes under a declared row" ! {Write} {
    let out = test_root.console()
    out.println("hi")
}
```

Tests hold **no ambient authority**: each gets exactly its declared row, bounded by the package's
`[test-authority]` ceiling. An absent ceiling means pure. Run them with `delulu test` — inside a
package that is all you type; outside one, name the file or directory.

> **The second test above needs a ceiling.** In a standalone file there is no `delulu.toml`, so it
> is refused with `DL1703` — *"the package [test-authority] ceiling allows only []"* — unless you
> name one on the command line: `delulu test file.delulu --test-authority 'effects = ["Write"]'`
> takes the manifest's `[test-authority]` syntax, is that file's only ceiling, and inside a package
> may only narrow the package's own (a wider row is `DL1703` before any test runs). For a project,
> the reviewable place is still the manifest: `delulu new myapp`, put the test in `src/`, and
> declare the ceiling.
>
> ```toml
> [test-authority]
> effects = ["Write"]
> # fs_read = ["./fixtures"]   # scopes too, when a test reads
> ```
>
> A ceiling is a *ceiling*, not a grant: a test still gets only what its own row declares, and a row
> wider than the ceiling is `DL1703`. That is what makes the manifest line reviewable — one place a
> reader sees the most any test in this package may do.

## 10. Things that will bite you

Collected from actually writing programs against this language. Each one is a rule that is real,
enforced, and easy to meet once you know it.

| Symptom | Cause |
|---|---|
| `DL0201` on `type T { A, B(X) }` | Sums use `=` and `\|`, not braces. |
| `DL0405` "has no method" on a list element | `List.get` returns `Option[T]`. Give a default (`xs.get(0).unwrap_or(0)`), or match it. |
| `DL0909` "`main` returned `Err`" | Your `main` said the run failed, often through `?`. The message shows the error; exit code 1. |
| `DL0401` expected `List[Int]`, found `Unit` | `push` mutates and returns `Unit`; it is a statement. |
| `DL1603` `ref` where `val` is required | A list you annotated `let xs: ref List[Int]` was passed to a parameter, and parameters default to `val`. Take `box List[Int]` if the function only reads it, or `ref List[Int]` if it writes. |
| `DL1604` on a `push` or a field write, after a call | A `let`-bound literal you did not annotate becomes `val` when you pass it to a `val` parameter, because the callee may keep it, so a later write is refused. The error names that call. Take `box List[Int]` in a function that only reads, or write before the call. |
| `DL1604` on a `push`, "is `val` by this type" | A written type with no capability keyword means `val`: `let xs: List[Int] = []` cannot be pushed to. Write `let xs: ref List[Int] = []`, or leave the type out. |
| `DL0202` expected an expression, found `)` | There is no `()` literal. Drop the `else` instead. |
| `DL0201` "a match arm's body is an expression" | Wrap an assignment in a block: `Some(d) => { acc = d }`. |
| `DL0302` "is a prelude builtin" | You named a function `str`, `len`, `int`, `float`, `parse_int`, `range`, `push`, `load`, `assert`, `assert_eq`, `Ok`, `Err`, `Some`, or `None`. Rename it. |
| `DL0302` "is a builtin type" / "is a core effect" | You wrote `type Int = …`, `type Cap = …`, `effect Write`, or similar. The name resolves to the builtin before your declaration, so the declaration would silently do nothing — it is refused instead of ignored. Rename it. |
| `DL0307` "not a capability resource kind" | You wrote an effect name in `Cap[…]`. See §6. |
| `DL0501` "performs effect Async" in a `be` | A behavior that sends to another actor must declare `! {Async}`. |
| `DL0208` on a perfectly good `import` | Imports go before the first item. |
| `DL0905` at runtime | Recursion passed the interpreter's bound of **10,000** frames. It is not configurable. On `--engine wasm` the bound is the guest's stack, so it depends on each frame's size: a one-parameter recursion reached 16,351 calls and was refused by 16,448 (*"guest stack exhausted"*, 2026-10-29). Write a recursion that may go that deep as a loop. |
| `DL0703` at runtime | You did not grant the capability. The message now tells you the exact flag. |
| `DL0107` "bidirectional control character" | Your source (often pasted or AI-generated) contains an invisible text-reordering character that can make code render differently than it runs. It is refused, not warned. If a *string* truly needs the code point, write it as `\u{202e}`. |
| Integer result is wrong | It is not — overflow is `DL0901` and aborts. Arithmetic is checked, not wrapping. |

## 11. Writing DeluluLang in your own keywords (optional)

A **morph** renames the language's keywords at the surface. The program does not change: same AST,
same authority, same content hash, byte-identical reports. Two ship as working examples —
`morphs/zh-CN-keywords.toml` and `morphs/compact-ai.toml` (short aliases for token-hungry AI
workflows).

```sh
delulu morph list                                   # what is installed
delulu morph info zh-CN-keywords                    # the keyword table
delulu morph render hello.delulu --to zh-CN-keywords > hello.zh.delulu
delulu run hello.zh.delulu --grant console          # runs directly
delulu morph render hello.zh.delulu --to-canonical  # and back, byte-identical
```

A rendered file carries `//! morph: <id>` on line 1, which is how `check`, `run`, `authority`, and
`fmt` know how to read it. The result:

```text
//! morph: zh-CN-keywords
模块 demo
函数 main(root: Root) ! {Write} { 令 out = root.console()
 out.println("hi") }
```

Three things to know before you use one:

- **Only keywords move.** Identifiers, string literals, and comments are never morphed — those are
  prose, and a morph is not a translator.
- **Canonical is the shared truth.** A package's `src/` must be canonical, and diagnostics quote the
  canonical spelling. If two people read one repo through different morphs, they are provably reading
  the same program; canonical is the coordinate system that makes that true.
- **No token-savings number is claimed.** `compact-ai` may or may not save tokens with *your*
  tokenizer. Measure before adopting it; canonical is already terse.

Writing your own morph is a TOML file with a `[keywords]` table — `delulu morph check <file>` validates
it. It is refused if two keywords share an alias (DL1710), if an alias is another keyword's spelling
(DL1711 — `let = "fn"` would make the word `fn` mean `let`), or if an alias is not a single token
(DL1712).

## 12. Your editor

DeluluLang ships **one** language server — `delulu lsp`, LSP 3.17 over stdio — and every editor
consumes the same one. There are no editor-specific features by rule, so the diagnostics you see
while typing are the compiler's own: same codes, same spans, same repairs as `delulu check --json`.
Inside a package, a module is checked as its package — what `delulu check <package-dir>` checks, with your
unsaved buffers in place of the files on disk (`docs/REMAINING_WORK.md` row 6.72, closed 2026-11-06).

Any LSP-capable editor needs three lines:

```
command:   delulu lsp
languages: delulu   (files: *.delulu)
transport: stdio
```

**VS Code** has a packaged extension in the repository:

```
cd editors/vscode
npm install
npm run package     # -> delulu-lang.vsix
code --install-extension delulu-lang.vsix
```

You get diagnostics, hover with the effect row, completion, signature help, go-to-definition,
find-references, rename, document and workspace symbols, semantic tokens, inlay hints showing
inferred effect rows, quick fixes from the checker's own typed repairs, and **Format Document**
running the same formatter as `delulu fmt` — byte for byte, enforced by a test, so your editor and
`delulu fmt --check` in CI can never disagree about whether a file is formatted.

On top of the server the extension adds snippets (each one carries its effect row), build/test/check
tasks, a problem matcher, a status bar showing whether the server is up, and two commands worth
knowing:

- **DeluluLang: Show authority report** — the §10.5 answer to *what can this program do?*
- **DeluluLang: Show authority atlas** — the call graph with each function's effect row on it,
  rendered beside the file.

Three code lenses appear on `main` and `test` blocks: **▶ run**, **▶ run test** (that one test, by
name), and **authority: {…}**.

`delulu.serverPath` tells the extension where the binary is, if it is not on your `PATH`. It is
**machine-scoped on purpose**: a workspace cannot set it, because the extension launches it as a
process the moment a `.delulu` file is opened, and a repository that could set it would get code
execution from nothing more than your opening it. If the server cannot start, the extension says
which binary it looked for and how many `PATH` entries it searched, rather than leaving you with a
dead editor.

Zed, Helix, Neovim, Kate, Emacs and JetBrains all work from the three-line config above.
[`editors.md`](editors.md) has the per-editor detail and the deliberate limits.

## 13. Where to go next

- [The DeluluLang Book](book/THE_DELULULANG_BOOK.md) — 20 chapters. Chapter 6, *Reading Authority*,
  is the flagship skill; Chapter 11 is for reviewing AI-written code.
- [**`DEPLOYMENT.md`**](DEPLOYMENT.md) — **read this before you run code you did not write.**
  Everything in this guide assumes you are running your own programs on your own machine, which is
  the right posture for learning. A program running as *your* OS user is not contained by anything
  here; the three deployment tiers, and how to check with `delulu doctor` which one you are actually
  in, are there.
- **Running code you did not write:** `delulu run app.delulu --sandbox --grant … --report-out r.json`
  runs it as a guest that holds no authority of its own — every effect is decided and performed by
  your `delulu` — in a jailed process on all three systems; `--isolation microvm` gives it its own
  kernel on Linux with KVM, and `--sandbox-backend external:CMD` hands the wall to your own launcher.
  Read the report, not the program's output: it says which level you actually got.
  [`for-agents.md`](for-agents.md) `[agents.sandbox]` and `DEPLOYMENT.md` have the details.
- [`for-agents.md`](for-agents.md) — pin this if you are an agent harness.
- [`reference/`](reference/) — grammar, tokens, primitives, diagnostics, CLI contracts.
- `delulu explain <CODE>` — long-form docs for any diagnostic you hit.
- [`REMAINING_WORK.md`](REMAINING_WORK.md) — everything currently known to be missing or wrong, each
  row checked against the binary; [`design/HARDENING_CAMPAIGN.md`](design/HARDENING_CAMPAIGN.md) is
  the campaign that found much of it.
