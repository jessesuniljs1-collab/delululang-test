---
name: delulu
description: Write, check and run DeluluLang (.delulu) — a language where every function carries its authority and effects in its type, so what a program can do to a machine is a compile-time fact. Use when you see .delulu files, a delulu.toml, a .dpx plugin artifact, or when asked what a program is allowed to do. Also use before running code you did not write: `delulu run --sandbox` executes it as a guest that holds no authority of its own.
---

# DeluluLang, for an agent

`--json` is the contract. The human text is not: prose may improve in any release, and the JSON
envelope's existing fields will not change meaning. `docs/for-agents.md` in the repository is the
pinned reference this file points at; read it when you need the field-by-field detail.

## The loop

```
delulu check <file>... --json           # diagnostics + typed repairs — MANY FILES, ONE PROCESS
delulu check <package-dir> --json       # or a whole package, resolved together
delulu authority <file|dir> --json      # what this program can do to the machine
delulu run <file> --json --no-prompt    # run; never block waiting for a human
delulu test --json                      # run tests under an authority ceiling
delulu fmt <file>                       # canonical form; the only correct spelling
delulu edit <file> --expect-hash H --edits JSON --json   # a checked edit; refused if the file moved
delulu explain DL0501                   # long-form docs for any diagnostic code
```

Five rules, each of which exists because getting it wrong cost someone real time.

1. **`--no-prompt` everywhere.** Without it a command needing a grant may wait for a human. With it,
   the command refuses instead of hanging.
2. **Read the exit code, not only the output.** A verdict string and an exit code that disagree is a
   bug; one such bug is on record. Exit codes are below.
3. **Batch `check`, and batch nothing else.** Starting the process is the cost, not compiling: twenty
   files in twenty invocations cost 711 ms, the same twenty in one cost 48. Every *other* command
   takes exactly one path and refuses a second rather than silently using the first.
4. **In a long edit→check loop, use `delulu lsp`.** It pays the process cost once, it is the same
   compiler so its answers cannot drift, and `textDocument/codeAction` hands you the checker's own
   typed repairs with `data.authority_widening` and `data.requires_human` set — so you can apply the
   safe ones by policy rather than by parsing prose.
5. **Never apply a repair whose `authority_widening` is true** without a human saying so. A repair
   that widens what a program may do is never marked preferred, and that flag is why.

## What trips agents, specifically

**Effect rows are part of the signature.** `fn f(...) -> T ! {Read, Write}` declares what `f` may do.
A function that performs an effect not in its row does not compile. The row of a caller must contain
the rows of everything it calls, so authority composes upward to `main` — that is the whole design,
and `delulu why <Effect> <file>` prints the chain that puts an effect there.

**`main` takes the `Root`, and nothing else.** `fn main(root: Root)` (or `fn main()` for a program
that needs no authority). Every capability is derived from it — `root.console()`,
`root.fs_read("./data")` — never taken as a parameter of `main`: the runtime hands `main` the `Root`
and nothing more, and the checker refuses any other signature.

**The kit a first program needs** (measured: agents given only this file spent most of their checks
discovering it — `measurements/ai-usability/`). `str(x)` turns a value into `Str`; `parse_int(s)`
returns `Option[Int]`; a list has `len()`, `push(x)` and `get(i)`, which returns `Option[T]`; a
`Str` has `split(sep)`, `trim()`, `len()`, `contains(s)`; `for x in xs { … }` iterates a list.
**Ranges:** `0..n` is `0` up to but not including `n`, `1..=n` includes `n` — each a `List[Int]`, so
`for i in 0..n { … }` counts (building no list, so any `n` is fine), and `(0..10).step_by(2)`,
`(0..n).reverse()` and `(1..=n).map(f)` work as on any list. There is no three-argument `range`:
write `(lo..hi).step_by(k)`. `for _ in 0..n` repeats a body `n` times.
**Strings:** `f"hello {name}, {n + 1} items"` is an f-string — each `{…}` hole is `str(…)` of any
expression, `{{` and `}}` are braces, and a plain `"…{x}…"` stays literal text. A hole holds an expression, never a
Python format spec: `{x:.2f}` is refused — write `{x.to_fixed(2)}` (decimals) or `{s.pad_left(8, " ")}` (a width,
`pad_right` to the other side; the fill is one character, `"0"` pads a number). `s[i]` is the `i`th character (a
one-character `Str`, DL0903 past the end; a string never changes in place). Every position counts characters:
`s.find(sub)` and `s.rfind(sub)` give `Option[Int]`, `s.count(sub)`, `s.slice(lo, hi)`, `len(s)`. Also
`ends_with`, `starts_with`, `repeat(n)`, `trim_start`, `trim_end`, `is_empty`, `replace`, `to_upper`, `to_lower`,
`split`, `chars`. A Float literal needs its fraction: `1.0e-9`, never `1e-9`; `str` prints a very large or small
`Float` with an exponent (`1.0e300`). A `match` on a `Str` with literal arms works on both engines.
**Bits:** `&`, `|`, `^`, `~` (bits flipped), `<<` and `>>` work on an `Int`'s 64 bits, with `&=`, `|=`, `^=`, `<<=`,
`>>=`; literals may be `0xFF`, `0o755` or `0b1010`, grouped by `_`. They bind as in Python and Rust: tighter than a
comparison (`x & 1 == 0` is `(x & 1) == 0`), looser than arithmetic, `&` before `^` before `|`; `fmt` prints the
parentheses anyway wherever one stands beside a different operator. `>>` copies the sign in (`-8 >> 1` is `-4`); `<<`
drops bits past the 64th (`1 << 63` is the smallest `Int`); a count outside 0 to 63 is DL0908, never taken modulo 64 —
mask a count from data first (`1 << (n & 63)`). `&`, `|`, `^` on `Bool`s are refused naming `&&`, `||`, `!=`; `!` on an
`Int` names `~`. A mutable binding is `var x = 0`, never `let mut`.
**`Option` and `Result`:** nothing faults on `None` or `Err`, so there is no `unwrap`. Give a default
(`parse_int(s).unwrap_or(0)`), ask (`is_some()`, `is_none()`, `is_ok()`, `is_err()`), change the value inside
(`o.map(f)`, `r.map_err(f)`), chain a step that may itself be absent or fail (`o.and_then(f)`), cross over
(`o.ok_or(err)`, `r.ok()`, `r.err()`), `match` both cases, or use `?` inside a function that returns `Result`.
**`main` may return `Result[Unit, E]`**: `?` works there, and an `Err` ends the run as DL0909, exit 1, with the error
printed — so let a failed read or write reach `main`. A match arm that does nothing is `None => {}`; one that assigns or `continue`s wraps it in
braces: `Some(v) => { best = v }`, `_ => { continue }`.

**`let` binds once; `var` is a variable.** `var total = 0`, then `total += x` (or `-=`, `*=`, `/=`,
`%=`, or `total = total + x`). Assigning a `let`, a parameter, a `for` loop's variable or a pattern's
binding is DL0207, and for a `let` it carries the exact repair `let-to-var` (measured: agents given
only this file reassigned a `let` — `measurements/ai-usability/`). A field or an index is written
through any binding the value allows: `let out = []` can still `push`, `p.x = 1` is a write to `p`.

**Capability-relative paths.** `root.fs_read("./data")` mints a capability rooted at `./data`; every
path used through it is relative to THAT root, not to the working directory. `w.write_text("out.txt", …)`
writes `<root>/out.txt`. A path escaping its root is refused, and so is one that only looks like it
does not escape — `..`, a symlink, a case difference on a case-insensitive filesystem.

**`val` and `ref`.** Reference capabilities are a second axis beside effects. Anything crossing an
actor boundary must be sendable: `iso` (consumed), `val` (deeply immutable) or `tag` (opaque identity).
A `val` closure can still be `!{Write}` — the two axes are independent and both are checked.

**What the checker asks of names and secrets.** One name is one thing: no list of names has it twice, and a function or constant
may not be named as a constructor (`Some`, `Ok`). A module's constant holds data, or a function that captured nothing it could
write. `k.map(f)` on a `Secret[Str]` runs `f` on the plaintext: `f` is pure, writes to nothing outside itself, and is written
`val fn(Str) -> Str` where it is a parameter; what it answers is a `Secret` still.

**Grants are the operator's, not the program's.** A program declares what it needs; a human grants it:

```
--grant console                      --grant clock          --grant rand
--grant fs.read=PATH                 --grant fs.write=PATH
--grant net=HOST                     --grant net.special=169.254.169.254   # metadata/loopback: explicit only
--grant net=HOST/v1/*/items/**       # that host under those paths only: `*` one segment, `**` the rest (last)
--grant net=HOST:GET,POST/v1/**      # and by those methods only (in the order GET,HEAD,POST,PUT,PATCH,DELETE);
                                     # no methods named = GET alone; `h.post(url, headers, body)` and
                                     # `h.post_with_secret(url, headers, header, secret, body)` need `:POST`;
                                     # `h.put`/`h.patch` (post's arguments), `h.delete(url, headers)` and their
                                     # `_with_secret` forms need `:PUT`, `:PATCH`, `:DELETE`
--grant "secret:NAME=env:VAR"        --grant declassify
--grant foreign.c=LOGICAL:PATH       --grant foreign.python=numpy
--grant plugin=PATH                  # where a program may LOAD a plugin artifact from
--grant-manifest                     # accept what the package's delulu.toml declares
```

`delulu authority <file> --json` lists `required_grants` — the flags to pass, derived from the code.
Do not guess them; that list is the answer.

**A manifest declares, a grant confers.** `[authority]` in `delulu.toml` is the package's ceiling, and
`--grant-manifest` accepts it. Two things it deliberately cannot confer: `exec.native`, and plugin
loading. A package cannot grant itself the right to emit native code or to load code.

## Running code you did not write

```
delulu sandbox policy app.delulu --json          # what a run WOULD be confined by; nothing runs
delulu run app.delulu --sandbox --mode audit     # what the run would NEED; still nothing runs
delulu run app.delulu --sandbox --sandbox-profile hostile-agent --grant console --report-out r.json
delulu sandbox status --json                     # what THIS host can confine, measured by launching
```

`--sandbox` runs the program as a guest process holding **no authority of its own**: its capabilities
are opaque handles, and the host performs every effect under the same checks an ordinary run makes.
Profiles are `dev`, `contained` (the default) and `hostile-agent`; they differ in what a guest may
CONSUME, never in who performs its effects. `--limits mem=N,cpu=S` may narrow a profile and never
widen it. `hostile-agent` also refuses (DL1408) a boundary missing any of `sandbox.properties`' five;
`contained` refuses one this host measured without egress, resource or host-loss confinement.

**Read the report, not the program's output** — the program writes to stdout and could forge anything
there. Under `--report-out F` the runtime writes `F`, and three fields in its `sandbox` object matter
more than the rest:

- `posture` — filesystem writes, filesystem reads, network, new programs, memory, processor time,
  privilege escalation, identity — each answered from what was **actually applied**.
- `limitations` — every one of those questions that **nothing is enforcing on this host**.
  `identity_separation` is there wherever the guest runs as the same OS user (macOS, and Linux without user namespaces), and
  `fully_enforced` is true only when it is the only entry. **This is the field to read** before you
  decide to run something.
- `denied` — what the program TRIED and was refused, each entry naming its code.

The sandbox is **opt-in**: ask for it. It refuses rather than downgrading — a program using actors,
foreign C, Python, plugins or accelerators (`Compute`) exits 2 with a named refusal before anything runs, and a secret is
refused at its first use (exit 1, recorded as a channel violation), because a secret's bytes never cross
the channel. A sandbox that quietly did not apply is the failure the design exists to prevent. `--sandbox=off` is the explicit
opposite; say it deliberately.

`delulu explain E-SANDBOX` is the full model with every caveat.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | success |
| 1 | the program or its authority was rejected, it faulted, or its `main` returned `Err` (DL0909) — diagnostics explain it |
| 2 | the invocation was wrong, or a requirement was refused (bad flag, missing grant, unsupported surface) |
| 3 | a trace escaped its row under `--assert-trace` (DL1101) — a soundness failure, not a usage error |

A command that refuses tells you what to add. A command that cannot is a bug worth reporting.

## The JSON envelope

Every `--json` command emits exactly one object: `command`, `schema`, `delulu_version`,
`diagnostics[]`, `summary{errors,warnings}`, plus the command's own payload. Diagnostics carry `code`,
`message`, `severity`, `spans[]` (each with its own `file`), and `repairs[]` with `confidence`,
`authority_widening` and `requires_human`. Read `summary.errors`, not the prose.

## What to tell your users honestly

- Authority and effects are compile-time facts about DeluluLang code. **Foreign C and Python are holes
  in that guarantee** — enumerated, not eliminated. A `ForeignCall` in a row is that hole, named.
- The sandbox is a second wall **under** the OS account boundary, not instead of it. A guest runs as
  the same user.
- Certification is NONE: no safety standard, no external audit, in any regime.
- The standard library is modest but no longer tiny: `List` has fifteen methods, `Str` ten, and
  `Map[K, V]` exists (keys `Str`/`Int`/`Bool`, iteration ascending by key). There is no `Set`.
- Three refusals are deliberate and each says why: `sort` on `List[Float]` (no total order — NaN),
  `contains` on secrets or capabilities (`DL0605`, same as `==` — use `Secret.verify`), and a `Map`
  key that is not `Str`/`Int`/`Bool`. **`to_upper`/`to_lower` are not a security normalization** —
  never case-fold to compare a path, a host name or a capability.
- **Math is methods, not functions** (RW 2.38): `n.abs()`, `a.max(b)`, `n.clamp(lo, hi)`, `n.pow(e)` on `Int`;
  `x.sqrt()`, `x.floor()`, `x.round()` (half away from zero), `x.pow(y)`, `x.sin()` … `y.atan2(x)`, `x.exp()`,
  `x.ln()`, `x.log10()`, `x.is_nan()` on `Float`. `abs(x)` is DL0301 and its message says `x.abs()`. An `Int`
  overflow or a zero divisor stops the program (DL0901, DL0902); **ask first** with `n.checked_add(m)` (and `_sub`,
  `_mul`, `_div`, `_rem`), each an `Option[Int]` that is `None` exactly where the operator would stop. `int(x)`
  saturates (a NaN is `0`); `x.to_int()` is the checked form. Every one runs on both engines with the same digits on
  every OS.
- Most of the collection methods compile to WebAssembly too (RW 3.4, `docs/for-agents.md`). A construct the WASM
  backend does not support is refused by `--engine wasm` with DL1201 before the program runs; omit the flag and the
  interpreter runs it.

## References

- `docs/for-agents.md` — the pinned, field-by-field reference. Stable anchors: `[agents.start]`,
  `[agents.exit-codes]`, `[agents.json-envelope]`, `[agents.diagnostics]`, `[agents.repairs]`,
  `[agents.edit]`, `[agents.atlas-chain]`, `[agents.authority]`, `[agents.effects]`, `[agents.tests]`, `[agents.sandbox]`,
  `[agents.mcp]`, `[agents.registry]`, `[agents.determinism]`, `[agents.env]`, `[agents.limits]`.
- `docs/reference/primitives.md` — every primitive with its row, generated from the compiler's table.
- `delulu toolchain --json` — this toolchain as data, read from the binary's own tables: every
  command with the options its help documents, the ten effects, every `--grant` form with an example
  that parses, the primitive table, budgets and sandbox profiles, every diagnostic code and topic.
  Read it instead of guessing a flag.
- `delulu schema <name> --json` — the closed JSON Schema of an output (envelope, diagnostic, repair,
  authority, atlas, sandbox, policy, run-report, toolchain, edit, chain); `delulu schema validate <name>
  <file>` checks a file against one.
- `delulu atlas chain <file> --json` — the program down to the machine in ten links: authority,
  effects and who performs them, capabilities, the sandbox policy (and whether `--sandbox` would carry
  it), resources, plugins, actors, devices, the execution boundary. See `[agents.atlas-chain]`.
- `delulu edit <file> --expect-hash H (--edits JSON | --node ID --with TEXT) --json` — write an edit
  only if the file still has the bytes you read (blake3 `H`), then check it; the answer carries the
  new hash, the diagnostics, and `authority.widened` — what the edit adds to what the program may
  do. By Atlas id it replaces one function, type or actor member, formatted. See `[agents.edit]`.
- `delulu examples --json` — the shipped programs, each known to check, with its authority report
  and the `run` line its grants spell. Start from one of these rather than from nothing.
- `delulu mcp` — the same answers as MCP tools (check, authority, why, explain, atlas, toolchain,
  schema, examples, the sandbox preview), all read-only; see `[agents.mcp]`.
- `delulu explain <CODE>` — any diagnostic, and the named topics `E-SANDBOX`, `E-PLUGIN`, `E-GUARD`,
  `E-ACTOR`, `E-REVOKE`, `E-ATLAS`, `E-PALETTE`.
- `delulu doctor` — is this checkout healthy, and what does this host actually enforce.
