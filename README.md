# DeluluLang

> **Authority and effects are part of the type of every program — total, verifiable, and
> enforced across all code, all dependencies, and every plugin.**
>
> One note on that sentence, because it is the first thing anyone reads. Until 2026-09-20 a
> *running program* could not load a plugin at all: `root.plugin_host()` was a stub that faulted with
> `DL0703`. **V2 phase P2 built it.** A program now loads a `.dpx` under an operator's
> `--grant plugin=<path>`, optionally pinned by hash in the package's `[plugins] allow`, and calls its
> exports — with the whole Stage-6 load sequence between the two, and every refusal catchable as a
> `PluginErr`. What is still refused, and says so: a grant carrying `Declassify` or `ForeignCall` (their
> enforcement lives in custody, which a plugin's own interpreter cannot share), and the `Contained`
> class on Windows. See `delulu explain E-PLUGIN`.
>
> **And one exception, found 2026-11-05 and closed 2026-11-06:** a program could take a plugin's export at a
> *narrower* effect row than the export's own, because `p.get` never compared the type the program asked for with the
> export's (rule R-Get; [`REMAINING_WORK.md`](docs/REMAINING_WORK.md) 4.95, HIGH). It does now: a `get` whose type
> leaves out an effect the export performs, or names other parameter or return types, is refused as `VerifyFailed`
> before the export can run — in the program and inside a plugin that is handed another. So a function's row,
> `delulu authority` and a package's ceiling hold for a program that loads a plugin. A program loads only
> **Verified** plugins; a request for `Plugin[Contained]` is refused at `load` as one (4.96).

DeluluLang (`.delulu`) is a programming language where every function, module, and plugin
carries its **authority and effects in its type**, so the compiler can answer — mechanically —
the question no mainstream toolchain can: *"what can this program actually do to my system?"*

```delulu
fn fib(n: Int) -> Int {                       // provably pure: no row means !{}
  if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
}

fn greet(out: Cap[Console], name: Str) ! {Write} {   // the row is what it does;
  out.println("hello, " + name)                      // the capability is its permission
}
```

Primary users: AI agents, LLMs, and future AI systems — the population for whom unrestricted
authority is most dangerous. Humans use it to learn and to **review AI-written code**. No
discrimination between holders: the only asymmetry is the grant relation — what you grant
cannot exceed what you hold, and what you granted cannot break you.

## Status

**2.0.1 is the first release you can download** (V2, below; D-V2-149). 2.0.0 was published on 2026-12-22 and withdrawn the same day,
replaced by 2.0.1 (D-V2-261). 1.0.0 was tagged on 2026-07-20 in the development
history and never distributed, so it carries no support promise (`docs/release/SUPPORT_MATRIX.md`, D-V2-155).
Stages 1–10 are built and closed, from the skeleton through the "Industrial" stage.
The language core has been change-frozen since Stage 9; `docs/design/STABILITY.md` is the contract.

What that does and does not mean:

| | |
|---|---|
| **Built and tested** | 9 language crates (plus 4 that only measure and map this repository), ~199,000 lines of Rust (the Survey's count, 2026-11-02). 192 test binaries — on CI (`master`'s push run `41432793125` on `cab3bc8`, 2026-11-02) 2,671 tests pass on Linux x86-64 and on arm64, 2,643 on macOS and 2,601 on Windows, 0 failed; the differences are platform-gated tests (named test-by-test for an earlier snapshot in [`CROSS_PLATFORM_VERIFICATION.md`](docs/design/CROSS_PLATFORM_VERIFICATION.md)), not an unexplained gap. Conformance coverage is a hard per-commit gate at 100%, and [`tests/core-invariance/SNAPSHOT.txt`](tests/core-invariance/SNAPSHOT.txt) records the exact bytes the toolchain answers with for every program the repository ships — so work on the tooling cannot quietly move the language. The size figures are recounted from the tree by [the Survey](docs/survey/SURVEY.md) and a test fails when they drift. |
| **Formally checked (in part)** | The custody grant tree is **model-checked** — TLA+/TLC explores 585,771 distinct states of grant/delegate/revoke/expire and finds no invariant violation ([`docs/design/models/`](docs/design/models/)), and the model is *shown* to have teeth by rediscovering a real historical bug when the fix is removed. Order-theoretic laws of the `⊑` order are checked by exhaustive enumeration and proved in Z3 — and since 2026-08-06 `⊑` is a genuine partial order on the canonical representatives the broker actually stores, rather than only a preorder on spellings. The **higher-order fragment of the effect calculus is machine-checked in Lean 4.32.2** ([`docs/design/models/lean/`](docs/design/models/lean/)), including a proof that the calculus *as written* admitted a trace escaping its row (finding C88); `#print axioms` reports all three theorems depend on **no axioms at all**. **The full type system is still NOT mechanized** — the Lean development covers the higher-order fragment, and `DELULU_CORE.md` §9's formalization of the rest remains open. |
| **Mapped** | [`docs/survey/`](docs/survey/) — a map of this repository generated from this repository, where every edge cites the file and line it was read from. Ask it `impact <id>` before changing anything: it walks the whole blast radius, citing every hop. Start there. |
| **Verified on** | Windows (native) and Linux (WSL), every gate green on both — and since 2026-09-27 the microVM on this machine's WSL2 KVM, the jailer included. |
| **Verified on CI** | **Green on every job, on all three operating systems, run after run** — most recently `master`'s push run `41432793125` (2026-11-02, `cab3bc8`: every job green, 0 tests failed) and the launch branch's `everything` run `41416143488` (2026-11-02, `2673054`: 18 of 18 jobs, Miri and the heavy gates among them); every push run before them was read and recorded too, with the jobs added on 2026-09-27 that build the microVM guest image from source on a KVM runner and boot it, and build it twice and require identical bytes. The first all-green run was run 5, 2026-09-14, every job: the whole suite on macOS (Apple Silicon) and on Linux x86-64 and arm64 (1,657 tests each) and on Windows (1,647), 0 failed anywhere; the CLI sweep, the 50,000-program fuzz campaign, conformance, clippy, `cargo deny`, the editor build, the formal models, and Miri on `delulu-atlas`, `delulu-diag` and the FFI decoder. It took four earlier runs, each read and recorded with what it found. On 2026-09-17, on the public runners, every push job was green again and `heavy-gates` passed its first run. macOS links its own libffi, because the copy `libffi-sys` bundles has aarch64 assembly current Apple clang rejects. Nothing has run on a developer's Mac. Details: [`CROSS_PLATFORM_VERIFICATION.md`](docs/design/CROSS_PLATFORM_VERIFICATION.md) §9. |
| **Deployment** | What a deployment actually protects, and what you must do to get it, is [`docs/DEPLOYMENT.md`](docs/DEPLOYMENT.md) — three tiers, and `delulu doctor` reports which one you are actually in. The short version: a program running as **your own OS user** is not contained by anything here; run untrusted or autonomous code as a separate account. |
| **Distributed** | **2.0.1** is published on [the Releases page](https://github.com/jessesuniljs1-collab/DeluluLang/releases) as archives for four targets — Linux x86-64 and arm64, macOS on Apple Silicon, Windows x86-64 — with `SHA256SUMS` and a build attestation for each (`gh attestation verify`). There is no package-manager or crates.io entry. You can also build from source. See [Installing](#installing). The public repository's history starts at 2.0.0; development, with its whole history, happens in the testing repository [`delululang-test`](https://github.com/jessesuniljs1-collab/delululang-test) (D-V2-243). |
| **Licensed** | Code under **Apache-2.0**. Free to use, modify, distribute, and sell. See [License](#license). |
| **Specified, not built** | Named here because a status table listing only what exists is half a status. [`docs/REMAINING_WORK.md`](docs/REMAINING_WORK.md) is the full set, each item checked against the current binary. **What a new reader meets first** (found 2026-11-02): constructs a Java or Python programmer reaches for are missing — methods on one's own types and interfaces, tuples, sets, JSON, the command line and environment (`REMAINING_WORK.md` 2.33, 2.39–2.41). Of 53 everyday programs, 35 run ([`measurements/everyday/`](measurements/everyday/RECORD.md), 2026-12-22) — and the default interpreter is slow on computation (3.24; `--engine wasm` is the fast path). Beyond those, **the DIR-level optimizer and native backend do not exist** (`@jit` is a leash, not a tier). The **microVM isolation layer** was the other until 2026-09-27, when V2 phase PS-C built it for Linux x86_64 with KVM (`run --isolation microvm`: the interpreter in its own kernel under Firecracker, no network or filesystem device; as root, under Firecracker's jailer); there is no distributed guest image — you build one from source. The standard library was the third of these until 2026-09-20, when V2 phase P3 gave `List` fifteen methods, `Str` ten, and added `Map[K, V]` — with `sort` on floats, `contains` on secrets and non-scalar map keys refused rather than guessed at, each refusal naming its reason. |
| **Not certified** | Under any regime, for any domain, including the autonomy domains Stage 10 addresses. |
| **V2 in progress** | Since 2026-09-17 the project is executing [DeluluLang V2](docs/DELULULANG_V2/V2_README.md), one phase at a time, each recorded. **Done** (each with its CI run read green): machine-contract truth; the sandbox — a program runs as a guest holding no authority, in a jailed process on all three systems (`--sandbox`) or in its own kernel under Firecracker on Linux with KVM (`--isolation microvm`); budgets for every run, as an authority dimension; a network client; run-time plugin loading; a standard library; the Agent Skill and the agent surfaces (`delulu mcp`, schemas, checked edits); a release workflow (it packages, checks, attests and installs four targets; 2.0.0 is its first release); an external launcher (`--sandbox-backend external:CMD`, level 3, whose wall DeluluLang reports as unmeasured) and its attestation seam (`--require-attestation`, an attester's signed word checked before the program is sent — reported as the attester's, never as the host's); deeper verification (P7: NIST vectors, parser fuzzing, Miri on every test, the core calculus restated as progress-or-fault); the sandbox's boundary confirmed before a program is sent, host loss ending the guest on every backend, and NVIDIA OpenShell as a tested backend and a policy target (PS-E — from a study of OpenShell, [`V2_OPENSHELL_STUDY.md`](docs/DELULULANG_V2/V2_OPENSHELL_STUDY.md), nothing of it copied); safe autonomy as far as software reaches (P8 — the control program in a guest, a signed Verified driver, an out-of-band monitor that quarantines a run); authority checked at a boundary, proposals to the operator, secrets bound to endpoints, and network grants scoped to URL paths and methods (P9, complete since 2026-11-02: `GET`, `POST`, `PUT`, `PATCH` and `DELETE`, D-V2-208). **2.0.0 released** at the owner's word of 2026-12-22, through the gate in [`docs/release/CHECKLIST-2.0.md`](docs/release/CHECKLIST-2.0.md). **Next: the everyday language**, in the order of the roadmap ([`docs/DELULULANG_AI_FIRST_RECOVERY_PLAN.md`](docs/DELULULANG_AI_FIRST_RECOVERY_PLAN.md) §5). The work ran in Claude Code cloud sessions from 2026-09-28 to 2026-10-16; since 2026-10-17 an on-demand routine continues it when the laptop is away ([`docs/CLOUD_ROUTINE.md`](docs/CLOUD_ROUTINE.md)). Nothing in this table changes until a phase's record says it did. |
| **The sandbox's default is not the strongest** | `--sandbox` runs under the `contained` profile unless you name another: it requires egress, resource and host-loss confinement, but **not filesystem confinement** (a macOS guest can still read files), and an external launcher's wall it cannot measure is *reported*, not refused (D-V2-59, D-V2-92). For untrusted or autonomous code use `--sandbox-profile hostile-agent`, which requires all five boundary properties and refuses the run otherwise. |

A continuing hardening effort — testing every stage to failure and fixing what breaks — is tracked in
[`docs/design/HARDENING_CAMPAIGN.md`](docs/design/HARDENING_CAMPAIGN.md), with the later passes in
their own dated records: [`PRODUCTION_READINESS_2026-08-09.md`](docs/archive/v1/design/PRODUCTION_READINESS_2026-08-09.md)
and [`PRODUCTION_READINESS_2026-08-10.md`](docs/archive/v1/design/PRODUCTION_READINESS_2026-08-10.md). Each names
the defects it found, the witness that failed against the pre-fix code, and what was left open.

The most recent found a **dangling symlink that escaped filesystem containment** and a **guard seal
that gated nothing while the CLI reported `ok`** — both in subsystems that had already been fixed,
red-teamed and pinned with regression tests. That is the honest shape of this work: the checklist
being green is where the search starts, not where it ends.

## Installing

**2.0.1 is released** as archives on [the Releases page](https://github.com/jessesuniljs1-collab/DeluluLang/releases) — there is no registry or
package-manager entry. Verify a download with `sha256sum -c SHA256SUMS` and
`gh attestation verify <archive> -R jessesuniljs1-collab/DeluluLang`. The same archive can be produced
from this tree:

```sh
scripts/package-toolchain.sh          # → dist/delulu-<version>-<target>.tar.gz
```

That archive needs no Rust toolchain to use — binary, licences, examples and `SHA256SUMS` — which is
what makes the toolchain distributable at all. [`INSTALL.md`](INSTALL.md) covers it, why the shipped
binary carries no embedded Python, and why `cargo install delulu` from crates.io is deliberately not
offered.

To build and use it directly from source instead:

**Prerequisites:** [rustup](https://rustup.rs). Nothing else — the toolchain version is pinned by
`rust-toolchain.toml` and rustup installs it automatically on first build. Do **not** run
`rustup default stable`; the pin exists so that every build is reproducible.

```sh
git clone <this repository> DeluluLang   # or use the tree you already have
cd DeluluLang
cargo build --release                    # first build fetches and compiles dependencies
./target/release/delulu --help
```

Put it on your `PATH` with either of:

```sh
cargo install --path crates/delulu   # installs to ~/.cargo/bin
# or copy ./target/release/delulu (delulu.exe on Windows) wherever you keep binaries
```

An installed `delulu` does not update itself. Run the install again after you pull, and reinstall the VS Code
extension from [`editors/vscode`](editors/vscode). `delulu --version` cannot tell an old build from a new one
([`REMAINING_WORK.md`](docs/REMAINING_WORK.md) 6.53).

`cargo test --workspace` runs the full suite if you want to verify the build yourself.

**Optional: building without Python.** The default build embeds CPython for the `foreign.python`
boundary. If you do not need it, or Python is awkward on your platform, build with
`--no-default-features` — a first-class, gate-tested configuration:

```sh
cargo build --release -p delulu --no-default-features
```

## Your first program

```sh
delulu new hello        # a package that already checks, tests and runs
cd hello
delulu run . --grant console
```

The generated package declares a ceiling equal to **exactly what its code does** — one effect —
because tightening that line is the habit worth forming. `delulu new hello --lib` starts a library,
whose ceiling is empty.

Or write it by hand. Save this as `hello.delulu`:

```delulu
module hello

fn main(root: Root) ! {Write} {
    let out = root.console()
    out.println("Hello, Delulu")
}
```

Check it, ask what it can do, then run it:

```sh
delulu check hello.delulu
delulu authority hello.delulu
delulu run hello.delulu --grant console
```

**The `--grant console` is not boilerplate — it is the whole language.** Leave it off and the
program fails with `DL0703`, because DeluluLang programs hold **zero ambient authority**: the right
to write to your terminal is something a human hands over, once, explicitly. Every capability works
this way — files, network, secrets, clocks, and actuators. `delulu authority` prints the complete
list for any program before you run it.

Next: [`docs/GETTING_STARTED.md`](docs/GETTING_STARTED.md) walks from here to writing real programs
— types, effects, errors, packages, and the parts of the language the samples do not cover.

## The commands that matter

```sh
delulu new <name> [--lib]            # a package that already checks, tests and runs
delulu add --path <dir>              # a dependency, pinned at exactly the authority it needs
delulu check <file>... | <package>   # diagnostics with typed, machine-applicable repairs
delulu fix <file>                    # apply them — never one that widens authority unless named
delulu authority <file|package>      # everything this program can do, computed from the code
delulu why <Effect> <file|package>   # why it can do that, at function granularity
delulu run <file> --grant K[=V]      # run it, under exactly the authority you hand over
delulu run <file> --sandbox          # ...as a jailed guest holding no authority of its own
delulu run <file> --isolation microvm  # ...in its own kernel under Firecracker (Linux + KVM)
delulu run <file> --engine wasm      # ...compiled to WebAssembly: far faster on computation
delulu build <file> --target wasm    # a .dwx that carries its authority, checked when it runs
delulu repl                          # try expressions and declarations one line at a time
delulu sandbox probe                 # which isolation levels this host can give, attempt by attempt
delulu test                          # tests, each holding only its own declared row
delulu explain DL0501                # long-form docs for any diagnostic code
delulu fmt <path>                    # one canonical style, zero options
```

Add `--json` to any of them for the machine-readable envelope. (`run` is the exception: its standard
output is the program's, and its envelope goes to the file `--report-out` names — see
[`docs/for-agents.md`](docs/for-agents.md).) `delulu --help` is the complete reference and is kept in sync
with the code by a build gate.

## In your editor

One language server — `delulu lsp`, LSP 3.17 over stdio — and every editor consumes the same one.
There are no editor-specific features by rule, so the diagnostics you see while typing *are* the
compiler's: same codes, same spans, same typed repairs as `delulu check --json`. Zed, Helix, Neovim,
Kate, Emacs and JetBrains need three lines of config; VS Code has a packaged extension in
[`editors/vscode`](editors/vscode). It launches the `delulu` on your `PATH` unless the setting
`delulu.serverPath` names another, so the editor is only as current as that binary.

**Inside a package** (since 2026-11-06, [`REMAINING_WORK.md`](docs/REMAINING_WORK.md) 6.72), a module is checked as
its package — the check `delulu check <package-dir>` runs, with your unsaved buffers in place of the files on disk — so
a module that uses an import shows no false `DL0301`, and an effect the manifest does not allow shows its `DL1009` at
the top of the file. Hover and inlay hints still read the file alone: over a name another module exports, hover
shows an unsettled type (`'t0`) instead of the name's type (row 6.82); go-to-definition and signature help reach the
other module.

You get diagnostics, hover carrying the effect row, completion, signature help, definition,
references, rename, document and workspace symbols, semantic tokens, inlay hints showing *inferred*
effect rows, quick fixes from the checker's own repairs, and **Format Document** running the same
formatter as `delulu fmt` — byte for byte, enforced by a test, so your editor and CI can never
disagree about whether a file is formatted. Two commands are specific to this language: **Show
authority report** (what can this program do?) and **Show authority atlas** (the call graph with each
function's effect row on it).

The editor is part of the attack surface and is treated that way.
[`docs/editors.md`](docs/editors.md) names what was found there and what refuses it — including a
setting that let a cloned repository choose which binary the extension launched, and a duplicate
command registration that left the language server dead in every workspace while the whole test suite
stayed green.

**Pass `check` all your files at once.** On Windows 82% of a small `check` is the operating system
creating a process — the compiler's own work on a 35-line file is under 1.5 ms — so twenty separate
invocations cost 711 ms where one costs 48. The numbers, the controls that produced them, and what
they rule out are in [`measurements/agent-loop/RECORD.md`](measurements/agent-loop/RECORD.md).

Shell completion is generated from that same command list, so it can never offer a command that
does not exist or miss one that does:

```sh
delulu completions bash        # also zsh, fish, powershell — see `delulu completions --help`
```

## Documentation

| Where | What |
|---|---|
| [`HANDOFF.md`](HANDOFF.md) | **Picking this repository up cold — human or AI.** A current briefing: where things stand, the standing rules, what DeluluLang is, how to work here, and the project's memory written down. Its history — the ledger, the feature tour, dated numbers — is kept in [`docs/archive/v1/HANDOFF_HISTORY.md`](docs/archive/v1/HANDOFF_HISTORY.md). |
| [`docs/DELULULANG_V2/V2_README.md`](docs/DELULULANG_V2/V2_README.md) | **DeluluLang V2 — the active development path since 2026-09-17.** The plan being executed, phase by phase, with its status, logs and decisions. |
| [`docs/GETTING_STARTED.md`](docs/GETTING_STARTED.md) | Install → first program → real programs. Start here. |
| [`docs/book/THE_DELULULANG_BOOK.md`](docs/book/THE_DELULULANG_BOOK.md) | The complete guide, 20 chapters. Read Ch. 6 if you review AI-written code. |
| [`docs/for-agents.md`](docs/for-agents.md) | The one page an agent harness should pin. |
| [`docs/review/`](docs/review/) | **Independent reviews by AI sessions** (2026-11-04/05): Codex's strategic review, and Claude Code's independent verification, AI-first compiler-pipeline audit and hidden-complexity audit — each with the evidence it ran. A finding there becomes work only as a `REMAINING_WORK.md` row re-run against the binary; the most serious, 4.95, was closed on 2026-11-06 (above). |
| [`docs/QUESTIONS.md`](docs/QUESTIONS.md) | **Hard questions, answered with evidence** — can authority be bypassed, how it compares to a sandbox, what the maths does and does not prove, whether several agents can share one machine, and the things this project cannot claim. Start here if you are evaluating it. |
| [`docs/REMAINING_WORK.md`](docs/REMAINING_WORK.md) | **Everything that is specified, described, or implied and is not built** — in one place, each row checked against the current binary rather than inherited from prose. What the microVM layer does not have yet, the mechanization that covers one fragment, the backend that does not exist, and more. Read it before planning work, or before believing a feature exists. |
| [`docs/DEPLOYMENT.md`](docs/DEPLOYMENT.md) | **What a deployment protects, and what you must do to get it.** Three tiers with the exact commands, how to verify each with `delulu doctor`, per-platform status, an explicit list of what is *not* protected, and why strict anchored-root mode is not yet the default. Read this before running anything you did not write. |
| [`docs/MATHEMATICS.md`](docs/MATHEMATICS.md) | **Every mathematical structure the language uses** — what it is, where, why that structure, and *how strong* the result is, with each claim assigned to exactly one of seven proof-boundary categories. Includes the claims this project has **retracted** and the category that is still **empty**. |
| [`docs/reference/`](docs/reference/) | Generated reference: grammar, tokens, primitives, diagnostics, CLI contracts, coverage. |
| [`docs/design/CONSTITUTION.md`](docs/design/CONSTITUTION.md) | The v1.0 constitution — identity, semantics, honesty clauses. |
| [`docs/design/SOUNDNESS_AUDIT.md`](docs/design/SOUNDNESS_AUDIT.md) | Rules R-1…R-8 that keep authority in the type, and the five holes they close. |
| [`docs/design/STABILITY.md`](docs/design/STABILITY.md) | What is promised to stay put, and what is not. |
| [`docs/release/CHECKPOINT-1.0.md`](docs/release/CHECKPOINT-1.0.md) | The state of the project in one page: architecture, testing, and every known limitation named without softening — §8 is the list, and it has grown as the campaigns found more. |
| [`SECURITY.md`](SECURITY.md) · [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) · [`rfcs/`](rfcs/) | Reporting, contributing, conduct, and changing the language. |

## Honesty

This project never claims "faster than C," "lowest tokens," or "unbreakable." Guarantees are
stated relative to a named threat model, and every trust assumption (compiler, hardware,
hypervisor, side channels) is named. See the constitution, §5.14 and §9.

Strength comes from defense in depth, and **the honest form of that sentence names which layers
actually exist.** The constitution specifies four: type-system proof → WASM/WASI floor → microVM
isolation → human-held broker keys. **All four are built — the microVM layer only since 2026-09-27,
and only on Linux x86_64 with KVM** (V2 phase PS-C: the interpreter in its own kernel under
Firecracker's jailer, with an image you build from source). On every other host it refuses with
`DL1408` rather than launch anything weaker under the `microvm` name, so count it only where it runs.
Until 2026-08-23 this line listed all four as sources of strength while the microVM layer was a probe
that always refused; from then until 2026-09-27 it said so.
[`docs/REMAINING_WORK.md`](docs/REMAINING_WORK.md) §4.1 has the detail.

**The word "unbreakable" is never used, and on 2026-08-03 two adversarial passes showed why.** A
nine-line program made the toolchain report `effects: (none — provably pure)` for something that
performed I/O at run time, through one missing `else` in the checker. It is fixed, the witness is
kept, and [`docs/QUESTIONS.md`](docs/QUESTIONS.md) §1.1 leads with it rather than burying it —
because a project that only publishes its wins has told you nothing about its losses.

**A second one, found and fixed the same day, is worth knowing before you trust `Secret`.**
`delulu why Declassify` reported *"program cannot perform `Declassify`"* for a program that printed
an entire API key. `Secret.map` hands its closure the plaintext and gated only on *purity* (since 2.0.0 the closure also works
on copies, so it keeps nothing) — and
purity is not confidentiality — while `Secret.verify` returned the answer as an untainted `Bool`.
Composed, they are an equality oracle against an attacker-chosen string, iterable to full recovery.
`verify` now carries the `Declassify` effect, so that program is refused unless it declares it.

**The fix buys visibility, not impossibility, and the difference is stated rather than blurred.** A
program that declares `!{Declassify}` may still do this — and `delulu authority` then tells you
before you run it (`exposure: API_KEY declassifiable -> files/console`). That *is* the guarantee:
declassification is an effect, and effects are in the type. One residue is open — `verify` needs no
`Cap[Declassify]` where `expose` does — and closing it is an RFC, not a patch. So: holding a secret
grants the ability to learn one chosen bit per call without a declassify capability, but never
without declaring the effect. Mechanism and witness:
[`docs/design/PROOF_CAMPAIGN.md`](docs/design/PROOF_CAMPAIGN.md) §IF-1.

Six more things worth knowing before you evaluate it:

- **Performance is measured, never promised.** DeluluLang is **not competitive with C** on the measured
  workloads — whole processes, 8.9×–489.5× slower on the interpreter and 9.8×–15.7× on the WASM engine, which
  runs all six benchmarks (Study C, 2026-10-19, on the laptop's WSL) — and
  [`measurements/study-c/REPORT.md`](measurements/study-c/REPORT.md) says so in those words. The interpreter, the
  default engine, walks the program's tree and finds each variable by name, so it is about 100× slower than
  `--engine wasm` on computation: use the WASM engine for heavy work ([`REMAINING_WORK.md`](docs/REMAINING_WORK.md)
  3.24).
- **The everyday language is still narrow.** There are no methods on your own types or interfaces, no tuples or
  sets, no sort by a key, no JSON, and no access to the command line's arguments or the environment
  ([`REMAINING_WORK.md`](docs/REMAINING_WORK.md) 2.33, 2.39–2.41). [`measurements/everyday/`](measurements/everyday/RECORD.md)
  runs 53 everyday programs and says which of them work. The security model is complete well ahead of these.
- **Foreign code is outside the proof.** A `ForeignCall` is a hole in the guarantee. It is
  *enumerated* in the authority report rather than hidden, which is the honest version, not a fix.
- **The network client is new, and deliberately narrow.** Since V2 phase PS-B (2026-09-25)
  `http.get` fetches over verified HTTPS — rustls, the platform's trust store, no plain-HTTP path —
  from the hosts a grant names. The host resolves each name itself, refuses loopback, private and
  cloud-metadata addresses unless `--grant net.special=HOST` says so, pins the address, re-checks
  every redirect and bounds the response. A sandboxed guest reaches the network only through that
  same host-side client. It does `GET`, `POST`, `PUT`, `PATCH` and `DELETE`, each
  judged by its method at every check (D-V2-183, D-V2-208), and a redirect never carries a method other than `GET`
  to another origin.
- **Independent reviews (2026-11-04/05) found open defects, each re-run and recorded.** Closed since, on
  2026-11-06: the plugin row above (4.95), the signing commands' unknown options (4.97), the package-blind language
  server and `edit` (6.72, 6.69), the `.dwx` that could not run a `main` of another shape (3.28), and the deep
  recursion that aborted, instead of raising `DL0905`, under `hostile-agent` or a `ulimit -v` (3.29), and the
  refusal that named one missing grant at a time (6.73: it names every grant the run lacks, and `run --preflight`
  refuses before anything runs), the MCP server that could not cancel a call or answer a `ping` behind one (6.74),
  and the sandboxed fault that reached neither the envelope nor the report (6.75). Open: a guest that ends without saying goodbye has no outcome of its own
  (6.84). None is a containment escape. **Now, at the owner's word: the language basics.** Compound assignment
  (`x += 1`) landed 2026-11-08, math with its checked forms (`x.sqrt()`, `n.checked_div(d)`) 2026-11-09, and ranges
  (`for i in 0..n`, `1..=n`, `step_by`) 2026-11-10; next strings, methods, tuples, argv and JSON (`docs/REMAINING_WORK.md` §8
  item 7).
  They are in [`docs/review/`](docs/review/) and [`REMAINING_WORK.md`](docs/REMAINING_WORK.md).
- **The guarantee is about the authority boundary, not intent.** A dependency that was always
  granted `Net` and starts using it differently is not caught by this, and nothing here claims
  otherwise.

## License

**Code: [Apache-2.0](LICENSE).** Free to use, modify, distribute, and sell — by anyone, human or
AI, for any purpose, including commercially. The license carries an explicit patent grant and, via
its `NOTICE` mechanism, keeps the authorship attribution attached through redistribution.

**Name.** The license covers the code. Its §6 grants no permission to use the licensor's names or
marks, beyond the reasonable and customary use of describing where the work came from and
reproducing `NOTICE`.

**Creator:** Jesse Sunil, the original creator of DeluluLang, recorded in [`NOTICE`](NOTICE).
Project governance is in [`GOVERNANCE.md`](GOVERNANCE.md).

---

*Be delulu: write code as if no program can ever exceed its authority — then make the compiler
make it true.* 🐦‍🔥
