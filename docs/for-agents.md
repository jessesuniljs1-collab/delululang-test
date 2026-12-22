# DeluluLang for machines

**The one page an agent harness should pin.** Everything here is part of the stability contract
(`docs/design/STABILITY.md`) unless marked otherwise. Anchors on this page are stable.

---

## [agents.start] Start here

```
delulu check <file>... --json          # diagnostics, with typed repairs — MANY FILES, ONE PROCESS
delulu check <package> --json          # or a whole package, resolved together
delulu authority <file|package> --json # what this program can do
delulu run <file> --json --no-prompt   # run, never block on a human
delulu test --json                     # run tests under an authority ceiling
delulu explain DL0501                  # long-form docs for any code
delulu toolchain --json                # this toolchain as data: commands, flags, grants, effects, codes
delulu schema <name> --json            # the closed JSON Schema of an output; `schema validate` checks one
delulu examples --json                 # the shipped programs, each with its authority and its run line
```

`toolchain --json` is read from the binary's own tables — the command list the dispatcher uses, the
usage text `--help` is cut from, the grant parser's forms (each with an example that parses), the
primitive table, the budgets, the sandbox levels, the diagnostic registry — so it cannot describe a
flag that does not exist. Ask it before guessing an option.

Four rules that will save you time:

1. **`--json` is the contract; the human text is not.** Prose may improve in any release. The JSON
   envelope's existing fields will not change meaning.
2. **`--no-prompt` everywhere.** Without it, a command that needs a grant may wait for a human.
   With it, the command refuses instead of hanging.
3. **Read the exit code, not just the output.** A verdict string and an exit code that disagree is
   a bug — one such bug is on record (`docs/security/DRILL-001.md`), which is why this warning is
   here.
4. **Batch your `check` calls, and do not batch anything else.** Starting the process is the cost,
   not compiling: on Windows 82% of a small `check` is the operating system creating a process, and
   the compiler's own work on a 35-line file is under 1.5 ms. Twenty files in twenty invocations
   cost 711 ms; the same twenty in one cost 48. Still **one** envelope, with every diagnostic
   carrying the file it came from in `spans[].file`. Every *other* command takes exactly one path
   and refuses a second rather than silently using the first — measurements and the defect that
   found this are in [`measurements/agent-loop/RECORD.md`](../measurements/agent-loop/RECORD.md).

   If you are running a long edit→check loop, `delulu lsp` pays the process cost once and every
   check after that is the sub-millisecond part.

   **Inside a package** the server checks a module as its package — the check `delulu check <package-dir> --json` runs,
   with every open buffer in place of its file — and republishes every open module of it, so the fast answer is the true
   one there too (`docs/REMAINING_WORK.md` row 6.72, closed 2026-11-06). Hover and inlay hints still read the file
   alone: over a name another module exports, hover shows an unsettled type (`'t0`) instead of the name's type
   (row 6.82); go-to-definition and signature help reach the other module.

5. **Over `delulu lsp`, ask for what you need rather than shelling out per question.** The server is
   the same compiler, so its answers cannot drift from `delulu check --json` (inside a package, from
   `delulu check <package-dir> --json`). Four of them are worth
   knowing about specifically:

   - `workspace/executeCommand` with `delulu.authority` returns the §10.5 authority report as JSON —
     what this program can do to the machine — without a second process. **Send this name, not
     `delulu.showAuthority`**: that one is the *editor's* command, which exists to render the report
     for a human, and the two are deliberately distinct (a client that registers the protocol name
     itself collides with its own language client and kills the server — see `docs/editors.md`).
   - `workspace/executeCommand` with `delulu.guardStatus` returns exactly what `delulu guard status
     --json` prints — the Guard's mode, rules, pending requests and live permits, or the CLI's own
     `DL1401` when no broker is running (the Guard fails closed without one). It only reads; approving,
     denying and changing a rule stay in the CLI, behind the owner code. Hovering a function name
     shows its declared row as `authority:` and, when the body performs something different, a
     `performs:` line and which effects are declared but unused (DL0502) or used but undeclared (DL0501).
   - `textDocument/formatting` runs the same formatter as `delulu fmt`, byte for byte, enforced by a
     test. Format through the server in a loop rather than spawning `fmt` per file.
   - `textDocument/codeAction` carries the checker's own typed repairs, with
     `data.authority_widening` and `data.requires_human` set, so a harness can apply the safe ones
     and refuse the rest **by policy rather than by parsing prose**. A repair that widens what the
     program may do is never marked preferred.

   The server is analysis-only: it never runs code, never loads a plugin, and holds no broker lease.
   A compromised workspace cannot use it as an effector.

### [agents.survey] If you are here to change the compiler, not to use it

One command answers "is this checkout healthy?" — `delulu doctor` checks the environment and, when
run inside the DeluluLang source tree, regenerates the repository map if it is behind and verifies
its integrity. `delulu doctor --json` emits one envelope; `--check` never writes.

That promise was **false until 2026-08-03** on the run you are most likely to care about. `doctor`
printed its envelope without recording that it had, so any run that *found a problem* exited nonzero
and collected a second, fallback envelope on top — two objects, exactly when the answer mattered. It
escaped every sweep because the contract gate checked that each named command appears in `--help` and
never the reverse, and `doctor` was named in no list at all. Both are fixed and both are now guarded:
the gate reads the dispatcher itself, so the next command cannot be born unswept.

This page is about *driving* DeluluLang. If you are an agent **changing this repository**, read
[`AGENTS.md`](../AGENTS.md) at its root first — the rules, the Survey-and-`doctor` routine for every
session and every change, and the record every cloud session keeps. Then start at
[`docs/survey/SURVEY.md`](survey/SURVEY.md) — a map of the repository generated from the repository,
where every edge cites the file and line it was read from. Ask it the question you actually have:

```
cargo run -p delulu-survey -- impact <id>       # everything that breaks if this changes
cargo run -p delulu-survey -- affected-by <id>  # everything this rests on
cargo run -p delulu-survey -- path <a> <b>      # how one reaches the other, hop by hop
cargo run -p delulu-survey -- rdeps <id>        # what points at it — ONE HOP
cargo run -p delulu-survey -- diff <rev>        # what a CHANGE breaks: every file git says changed
                                                # since <rev> (working tree and untracked included,
                                                # or a range A..B), entrenched ones named, and the
                                                # union of their impacts, each hop traced to its file
```

**Every read-only verb takes `--json`** — `query`, `rdeps`, `impact`, `affected-by`, `diff`,
`findings`, `check` — and answers with **one object** carrying `tool`, `verb` and `schema`, so you can branch
before reading anything else. Three properties are worth knowing before you build on it:

- **Every edge and every hop keeps its citation**: `"via": {"kind": …, "file": …, "line": …}`. The
  provenance law — *a relation that cannot be pointed at in the text is not in the map* — holds in
  the machine channel exactly as it does in the human one. You can disagree with any single hop by
  opening the file it names.
- **`query --json` always carries `entrenched`**, set to `null` for an ordinary node rather than
  omitted. A missing field cannot be told apart from "this tool did not answer", and those must never
  look alike — see the entrenchment note below before changing anything it names.
- **The JSON walk is uncapped.** The human render truncates at 25 children per parent because a
  saturating list stops informing a reader; a caller that asked for the whole blast radius gets all
  of it and can page through it itself.

```
cargo run -p delulu-survey -- impact mod:crates/delulu-check/src/check.rs --json
  → {"tool":"delulu-survey","verb":"impact","schema":1,"node":…,"reached":135,"hops":[…]}
```

An option the tool does not know is **refused with exit 2, never ignored**. Until 2026-08-03 `--json`
was itself in that category — accepted, unimplemented, and answered with prose. If you are reading a
version that does that, you are on an older build.

**Use `impact`, not `rdeps`, when the question is blast radius.** `rdeps` is one hop and says so:
`mod:crates/delulu-check/src/check.rs` — the module that decides what type-checks — has **one
structural** edge arriving at it and reaches **134** nodes transitively. Every hop names the node it
came from and the file and line it was read from, so a chain can be walked back and disagreed with
exactly like a single edge.

**`query` answers "may I change this?" before you ask "what breaks if I do?"** A handful of paths are
**entrenched** — Constitution §10 puts them behind the project lead specifically, not any maintainer,
and invariant 44 requires an entrenchment analysis before any of them moves. `query` prints that
first, with the `.github/CODEOWNERS` line it was read from:

```
ENTRENCHED — changing this needs @jessesuniljs1-collab specifically, not any maintainer
        matched by `/docs/design/CONSTITUTION.md` at .github/CODEOWNERS:12
```

If you see it, stop and propose the change rather than making it. Nineteen nodes carry it: the
constitution, `DELULU_CORE.md`, `STABILITY.md`, `/rfcs/`, `SECURITY.md`, `/docs/security/`, the
soundness audit and its laundering suite, and the conformance machinery.

[`docs/survey/DISCREPANCIES.md`](survey/DISCREPANCIES.md) lists where the repository currently
disagrees with itself — worth reading before you trust a number you found in prose.

## [agents.exit-codes] Exit codes

| Code | Meaning |
|---|---|
| `0` | Success. The command did what was asked. |
| `1` | Diagnostics or a failed verification. The program is wrong, or the check did not pass — or, for `run`, it stopped at a fault or its `main` returned `Err`. |
| `2` | Usage error. Your invocation was wrong; the program was never examined. |

**`1` and `2` mean genuinely different things.** `2` means fix your command line; `1` means fix the
code. Never collapse them.

**A `main` that returns `Err` is a failed run** (DL0909, since 2.0.0, D-V2-241). `fn main(root: Root) -> Result[Unit, E]`
ends in `Ok` when its work is done; an `Err`, returned or passed up by `?`, exits `1` with *"`main` returned `Err`: …"* on
standard error, as a DL0909 diagnostic under `--json` and in the run report (`outcome: {ran: true, exit: 1}`), on both
engines, for a `.dwx` and under `--sandbox`; a `--signoff` is withheld. What the program did first stands. An error whose
type can hold a secret or a capability is reported without its contents. Before 2.0.0 the `Err` was dropped and the run
exited `0`, so a harness that read that exit code read a failed job as done. Any other answer from `main` is ignored.

## [agents.json-envelope] The JSON envelope

Every `--json` command emits one object:

```json
{
  "command": "check",
  "schema": 1,
  "delulu_version": "2.0.1",
  "diagnostics": [ ... ],
  "summary": { "errors": 1, "warnings": 0 }
}
```

- `schema` is versioned and **additive**. New fields may appear; existing ones will not change type
  or meaning. **Ignore unknown fields** — that is what makes the additive promise usable.
- `summary.errors == 0` is the machine-readable definition of "this passed".
- **Exactly one object, including on failure.** A usage or I/O error — a missing argument, an
  unreadable path, a malformed flag — still emits one envelope, with `summary.errors = 1` and an
  additive `error` object (`kind`, `exit`, `message`); the human-readable reason is on stderr. `exit`
  is the process's own exit code, and `kind` is `usage` for `2` and `failed` for anything else — a
  run stopped by a ceiling ran, so it is `failed` with `exit: 1` (until 2026-09-28 every such failure
  said `usage` and `2`, collapsing the two codes the table above keeps apart). No DL
  code is invented for these, because the code registry is a stable contract and a usage error is not
  a language diagnostic, so `diagnostics` is `[]`.
- **A report that says "no" counts what it found.** `schema validate <name> <file> --json` on a document
  that does not conform exits 1 with `summary.errors` equal to the number of problems, an `error` object
  (`kind: "failed"`, `exit: 1`) and the problems in `validate.errors` beside `validate.valid: false`
  (since 2026-11-17, RW 6.79; it said `summary.errors: 0`). `authority` refuses a `--broker`,
  `--isolation` or `--foreign-isolation` value that `run` refuses, in the same words, exit 2 — a report
  is never labelled with a mode no run can have (RW 6.78).

  This is gated, not merely promised: `crates/delulu/tests/json_contract.rs` sweeps every subcommand
  against malformed-argument shapes and asserts stdout parses as **exactly one** JSON value. It was
  added because the promise used to be false — most commands emitted nothing at all on failure
  (campaign C2) — and because the first fix made two commands emit *two* objects, which a
  "does it look like JSON?" check would have missed.
- **`run` is the exception, by design:** under `--json` its stdout is the PROGRAM's, so the run's
  own envelope — the `sandbox` object (isolation level, mode, limits, break-glass), the outcome and
  the `egress` record —
  goes to the file named by `--report-out <path>`, written by the runtime in every outcome and
  refused inside any `fs.write` grant; never trust a `sandbox` object read from a program's stdout.
  **One exception today:** a run you stop with a signal (SIGTERM, SIGINT) exits 143 or 130 and
  writes no report (`docs/REMAINING_WORK.md` row 6.68), so read a missing report after a kill as
  "stopped from outside", not as a crash of the program.
  A run stopped by its **budget** (`--limits`) exits 1 with **nothing** on standard output, even under `--json`;
  the report's `outcome.stopped_by` says which budget (row 6.60). Read the report, not standard output, for the outcome.
  **The report path is proved before the program starts** (since 2026-11-14, D-V2-227): a `--report-out` or
  `--trace-out` that names a directory, lies in a directory that does not exist, or cannot be opened for writing is
  refused with exit `2` — nothing ran, so correcting the path and running again repeats nothing. If the report or the
  trace is lost *after* the program ran (the disk filled, the path changed under it), the exit is `1` and `failed`,
  never `2`: stderr says *the program ran*, and a program's own failing code is kept. Do not re-run for the record alone
  unless repeating the program's effects is safe.
  **A run refused before its program started says why in the report:** `outcome.ran` is `false`, `diagnostics`
  carries what refused it (the checker's diagnostics, a manifest's `DL0701`, `--preflight`'s `DL0703` with
  `missing_grants`), and `summary` counts them — on the sandboxed route as on the ordinary one, where
  `sandbox.backend` is `none` because no backend was started. A usage error in the command line itself (an unknown
  flag, a budget that cannot be meant) is decided before any of this and may leave no report: read exit `2`.
- **Diagnostic volume is bounded on the human channel and not on yours.** `--json` reports every
  diagnostic; the human render caps at 50 with a note saying how many were withheld. If you are
  parsing, use `--json` and you lose nothing. (Campaign C32: one 10 KB file used to produce 76 MB of
  stderr, which is a context-window attack whether or not anyone meant it as one.)

### [agents.locale-invariance] The machine surface is locale-invariant

Setting a locale changes human prose and **never** the JSON. Codes, field names, spans, and repair
ids are identical under every locale (invariant 39). If you see a translated key in `--json`, that
is a bug — report it.

## [agents.diagnostics] Diagnostics

```json
{
  "code": "DL0501",
  "severity": "error",
  "message": "function `f` performs effect `Write` not declared in its row",
  "explanation_id": "E-DL0501",
  "spans": [{ "file": "src/main.delulu",
              "start": { "byte": 102, "line": 5, "col": 4 },
              "end":   { "byte": 103, "line": 5, "col": 5 },
              "label": "declared row is here" }],
  "repairs": [ ... ]
}
```

- **`code` is the stable identity.** Match on it, never on `message`.
- **A code you cannot look up still has an answer.** `delulu explain <code>` resolves codes the
  registry does not allocate — retired, never allocated, reserved, or named by a specification the
  implementation never grew — and says which, with the reason. Exit 0 means answered; exit 1 means
  genuinely unrecorded, which is the only case that should be read as a typo. The full table is
  `docs/reference/diagnostics.md`, "Codes this compiler cannot emit".
- **Byte offsets are the truth**; line/column are derived for humans. Edit by byte range.
- `explanation_id` feeds `delulu explain`.

## [agents.repairs] Repairs — and the one you must not apply

```json
{
  "id": "add_effect_to_row",
  "confidence": "exact",
  "authority_widening": true,
  "requires_human": false,
  "edits": [{ "file": "…", "range": { "start_byte": 123, "end_byte": 123 }, "insert": "! {Write} " }]
}
```

Apply edits **back to front** by `start_byte`, so earlier offsets stay valid.

**Or do not implement it at all: `delulu fix <file> --json` applies them for you**, under exactly
the policy below — only `exact` repairs, never an `authority_widening` one unless you name it with
`--accept-widening <id>`, and never at all if the file is stored in a surface morph (its repairs
describe the canonical text, not the bytes on disk). Every repair comes back with a `verdict`
saying what happened to it, so a skipped one is visible rather than looking like nothing to do.

**`fix` exits 1 while the result still has an error, and 0 only when it has none** (since 2026-11-17, RW 6.55;
it exited 0 whatever was left). The envelope's `diagnostics` and `summary` describe **the program after the
repairs** — with `--dry-run`, the program the repairs would leave — so `summary.errors` is what is still wrong, and
`fix.errors_before` / `fix.errors_after` say what changed. A loop that reads the exit code or `summary.errors` now
stops when the program is clean, never when `fix` merely ran.

> ### `authority_widening: true` means DO NOT APPLY AUTOMATICALLY.
>
> A widening repair silences a diagnostic by giving the program **more authority**. It is exact and
> it is correct for a human who has decided the effect belongs there. A machine applying it has not
> fixed the program — it has removed the objection. Surface it to a human instead.

`requires_human: true` means the same thing for a different reason: the repair needs a judgement
the tool cannot make. Most such repairs carry no edit and a `reason`; one that carries edits
(DL0414's `prefix-underscore`, which renames a binding never read to `_x`, `confidence: "safe"`)
changes nothing the program does — it is withheld wherever `_x` already means something in the
binding's scope — and it is still a person's call: the binding may be a mistake the rename would
hide. `delulu fix` applies neither.

**Honest coverage number:** as measured in Study B, **8.3%** of real defects currently offer a
machine-applicable repair, and a loop with no model reaches a clean program on **none** of them —
either the only repair widens authority (refused above) or it addresses a warning while the error
stands. Do not build a harness that assumes repairs will get you to green. See
`measurements/study-b/REPORT.md`.

## [agents.edit] Checked edits — when you are not the only writer

You read a file, compute an edit, and write it back. If a person or another agent changed the file in
between, your byte offsets now point somewhere else, and the edit lands in the wrong place without a
word. `delulu edit` refuses that:

```
delulu edit <file> --expect-hash <blake3> --edits '<JSON list>'  [--dry-run] [--if-checks] --json
delulu edit <file> --expect-hash <blake3> --node <Atlas id> --with '<one item>'  [--dry-run] [--if-checks] --json
```

- `--expect-hash` is the blake3 of the bytes you computed the edit against (hex; any case). If the
  file no longer has them the edit is **refused** — exit 2, nothing written — and the answer's
  `edit.hash` is the file's hash **now**, so you re-read and recompute instead of guessing. You do
  not need a hashing library: every `edit` answer, applied or refused, carries the hash.
- `--edits` takes the **repair edit shape** (`[{ "range": { "start_byte", "end_byte" }, "insert" }]`,
  `file` allowed and ignored), so a repair's `edits` pass straight through. Ranges must lie on
  character boundaries and must not overlap; they apply together or not at all. `@FILE` reads the
  list from a file.
- `--node` addresses one function, type, or actor member by the id the Atlas printed
  (`fn:app/app.main`, `type:app/app.Point`, `fn:app/app.Worker.job`) and `--with` replaces it. The
  replacement must be exactly one item of that kind; it is formatted on its own, so the rest of the
  file keeps its form. An id the file no longer has is refused as stale: ask the Atlas again.
- The result is **checked** before the answer: `diagnostics` and `summary` are the edited file's,
  exit 1 if it has errors. `--if-checks` writes only a result with no errors; `--dry-run` writes
  nothing. The write is one rename, so no reader sees half an edit.
- `edit.authority` compares what the program may do before and after (`effects`,
  `required_grants`, `foreign_calls`), and `edit.authority.widened` lists what the edit **adds**.
  A non-empty `widened` is the same signal as `authority_widening: true` on a repair: a person
  decides it, not a loop. It is `null` when either side does not check.
- **In a package, `edit` checks the package.** A file under the `src/` of the nearest `delulu.toml`
  above it is checked as that package, with the edited text in its place — the check
  `delulu check <package-dir>` runs once it is written, its manifest ceiling (`DL1009`) included —
  and `before`, `after` and `widened` are the package's authority (`delulu authority <package-dir>`).
  So `--if-checks` writes only an edit the whole package accepts: an error anywhere in it, the
  edit's or one already there, holds the write. An id must name the file's own package
  (`fn:<package>/<module>.<name>`; for a loose file, its module); another package's, or none, is
  refused (`docs/REMAINING_WORK.md` row 6.69, closed 2026-11-06).
- A file stored in a surface morph is refused: offsets and Atlas ids refer to the canonical text.
- The answer is described by `delulu schema edit` (a closed `anyOf` of the applied and the refused
  shape).

## [agents.atlas-chain] The Atlas chain — from the program down to the machine

`delulu atlas chain <file|package> [--sandbox-profile P] --json` answers an auditor's question in one
object: from this program down to the machine, what is there? Ten links, in the order the answer's
`links` array states: `program` → `authority` → `effects` (each with the functions that perform it)
→ `capabilities` (each with the resources it designates) → `sandbox_policy` (the policy a confined
run would hold it to — the same derivation and hash as `delulu sandbox policy` — and whether the
channel carries the program, in the guest's own words) → `resources` (who requires or declassifies
each, with the scopes the code names) → `plugins` → `actors` → `devices` (actuators, sensors,
compute) → `execution_boundary` (what an ordinary run and a sandboxed run are, custody, the foreign
boundary). It is a view over `atlas/1`, never a second model: every fact is read from the Atlas and
the sandbox derivation, and a test holds it against `sandbox policy`, `authority` and the Atlas for
every example. For a package, `carried` is answered from the flattened program `run <dir> --sandbox`
hands its guest (since P5); it is `null` only where there is no sandboxed run to ask about — a saved
Atlas, or a package `delulu run` would refuse. The shape is `delulu schema chain`; the MCP tool is
`atlas_chain`.

## [agents.authority] The authority report

```
delulu authority <file|package> --json
```

```json
{ "authority": {
    "program": "greeter",
    "effects": ["Write"],
    "capabilities": [{ "kind": "Console", "scopes": ["stdio"] }],
    "secrets": ["API_KEY"],
    "foreign_calls": [],
    "foreign_isolation": "inproc",
    "custody": "embedded",
    "modules": [...], "pure_functions": [...] } }
```

This is the identity claim in one command: **everything this program can do, computed from the
code**. If `effects` does not list it, the program cannot do it — with one honest exception,
`foreign_calls`, which are holes in the proof and are enumerated as such rather than hidden.

**Credential exposure — the join you are expected to make.** These fields are deliberately raw; the
conclusion that matters is a join across three of them:

> `Declassify` ∈ `effects` **and** `secrets` non-empty **and** egress reach
> (`foreign_calls` non-empty, or `Net`, or `Write` ∈ `effects`)
> ⟹ *a credential can leave this program.*

`Declassify` means `expose(Cap[Declassify])` **can** be called — a capability, not an observed
behaviour. Once a secret is exposed it is an ordinary `Str` and the type system stops tracking it, so
this join is the last static point at which the question can be asked. Compute it before you accept a
program, generate one, or grant `declassify`; the human-readable report prints the same conclusion as
an `exposure:` line. (`STAGE4_SPECIFICATION.md` §6.1.)

If you are **writing** DeluluLang rather than auditing it: a hardcoded credential in a string literal
is not a secret and the language cannot know it was meant to be one. Secrets enter through
`root.secret("NAME")`, whose value the human supplies at grant time. `Secret[T]` is opaque —
`str(s)` is DL0604, `a == b` is DL0605, and it cannot cross the foreign boundary (DL1301) — so a
credential you thread as a `Secret[T]` cannot be printed, logged, compared, or marshalled by accident,
which is the property worth having in generated code.

`delulu authority --diff <old.lock> <new.lock> --json` reports whether an upgrade widened
authority. This is the check to run in CI on every dependency bump.

**Before you run a program someone else wrote — or one you generated — ask whether it stays inside
the authority you mean to give it** (P9-01): `delulu authority <file-or-package-dir> --within <grant>... --json`, the
boundary in the `--grant` grammar (or `--within-file FILE`, one grant a line; an empty file is the
empty boundary). `authority.within.result` is `within` (exit 0), or `exceeds`, `unsupported` or
`inconclusive` (exit 1); each finding names the `--grant` line the program needs, why the boundary
does not cover it, and `at` — the file, line and column of the call that asks. The boundary is only
checked against, never granted, and each request is decided exactly as `run --grant BOUNDARY` would
decide it at that call. A scope the source computes is `inconclusive` against a boundary that grants
some of its kind — never `within`, because the answer is a claim about every run.

`delulu grants diff <old.grants> <new.grants> --json` (P9-02) is the same question asked of a CHANGE of
grant set: each finding names what NEW adds — `effect_expansion`, `scope_expansion`,
`special_use_reach`, `device_reach_expansion` or `secret_reach_expansion` (a secret whose audience names an
origin OLD's does not, D-V2-131) — with no severity grade; exit 1 when it adds anything.
`delulu grants diff g_OLD g_NEW --json` asks it of two lease nodes, through their broker, and adds
`budget_expansion`; between nodes `secret_reach_expansion` names a `NAME@host:port` pair NEW's node holds and OLD's
does not (P9-04 (d), D-V2-133).

`delulu authority FILE --json` names every place the program SENDS a secret (P9-04 (e), D-V2-135) — a
`secret_destinations` array, present only when it sends one: `{"secret", "to", "at"}` per `http.get_with_secret`
call, `secret` the grant name when the source shows it (`root.secret("NAME")`, a `let`-bound one, a `Secret.map` of
it), `to` the URL literal's origin (`host:port`, the spelling an audience must name — `secret:NAME@host:port=…`). The
literal may be written at the call, or bound to a name by a `let` in the body or by a constant of the module
(`let API: Str = "https://…"` among its items). Either is `null` when the source does not show it (a computed URL, a
secret passed in as a parameter, a name a `for` or a match arm rebinds, a name assigned in a branch, a loop or a
closure) — never a guess.

Since 2026-10-23 (RW 2.11, D-V2-180) those sends are part of what the program asks for. `--grants` names a sent secret's
audience: `secret:API_TOKEN@api.example.com:8443=VALUE`, with `HOST` for a send whose URL the source computes, and
`secret:NAME@host:port=VALUE` for a send of a secret the source does not name. A grant without the audience lets the
program hold the secret and refuses every send of it. `--within` decides each send against the boundary's audience for its
secret: *exceeds* when the boundary grants the secret with no audience, or with one that does not name the origin;
*inconclusive* for a computed URL, or for a secret the source does not name that only some of the boundary's secrets may
reach. `deploy plan` decides the same against a profile, whose `secrets` entries may name an audience as a grant does
(`secrets = ["API_TOKEN@api.example.com:8443"]`). Each request (`get`, `get_with`, `get_with_secret` on a `Cap[Http]`) is
decided too, by its path against the boundary's `net` entries as the call decides it (D-V2-181): a request outside a
path-scoped entry *exceeds*, named at the request by the narrowest line that takes it (`net=example.com/admin`).

**A refusal for one grant names every grant the run lacks** (RW 6.73, since 2026-11-06).
- **What the refusal carries.** A run is decided at each use, so the first DL0703 comes after the effects before it.
  That refusal now lists, as `missing_grants` on the `--json` envelope and in the `--report-out` report, every grant the
  program's text asks for that this run does not hold. The list is `authority --within` asked of the run's own grants.
  Each other missing call is also a secondary span of the diagnostic. Add them all at once instead of paying one run per
  grant.
- **Nothing done before a refusal: `run --preflight`.** The program's text is decided against the run's grants before
  `main` starts. A grant it lacks is DL0703 naming every one, nothing runs (`outcome.ran: false`), and no partial file is
  left. This holds on the ordinary run and under `--sandbox` alike.
- **What stays lazy.** A scope the program computes is still decided at its call. Against no grant of its kind it is
  refused up front, by its placeholder (`fs.write=PATH`).
- **Not yet.** A `.dwx` refuses `--preflight` by name. A sandboxed run refused before its guest starts writes a report
  too, with `ran: false`.

**When a run is refused, ask for the narrowest grant, not a wider one** (P9-03): run with `--report-out FILE` —
sandboxed or not, the report records the refusal and the call it was made at — then `delulu grants propose FILE --json`.
`proposal` is the `--grant` line(s) of that call's own requirement, read from the program's source, never a line the
runtime or the program worded; `proposes` is `false` (exit 1) with a `reason` when there is none — a scope the source
computes, a refusal a grant does not answer, a program changed since the run. A request the egress client refused
because its host is a special-use address leaves no refused call (the program got `Err`), and is proposed from the report's
`egress` record: `net.special=` for the run's node's own entry for that host, or the host alone (A19, D-V2-188). It grants
nothing: whoever holds the authority decides, and `grants diff` tells them what the proposal adds.

**To ask for it, file it** (D-V2-125): a `run --lease` run prints the node it holds; `delulu grants propose FILE --node g_ID
--json` files the proposal with the broker as that node's request — `filed.id` is its `pp_` id. Nothing is granted until an
operator answers: `grants approve pp_ID --parent g_THEIRS` delegates, under THEIR node, your node's authority joined with
the ask, and hands you a new lease token — re-run under it; your old node is never widened, and approving under your own
node is refused (DL0802). An approval is a boundary only when the approving node is out of your reach. On one OS
account, a process that can reach the broker can name any node's id, its parent's included, and approve a proposal under
it. A separate OS account for the operator (`docs/DEPLOYMENT.md` Tier 2), or strict anchored roots with the anchor key held
elsewhere, makes the answer the operator's (the same-user residual, DISC-1; `docs/REMAINING_WORK.md` row 4.91). Read the answer with `delulu grants proposals --json`: `status` is `pending`, `approved` (with
`approved.node`) or `rejected` (with the operator's `reason` — propose narrower, or not at all). An operator may approve
within a standing node automatically (`grants auto-approve --parent g_B`, D-V2-126): what your approval would mint must be
within that node, and guarded authority (declassify, native code) is never approved that way — a person approves it.

## [agents.effects] The effect kinds

There are **ten** core effects: `Read`, `Write`, `Net`, `Clock`, `Rand`, `Declassify`,
`ForeignCall`, `Load` (bringing in a plugin after compile time), `Async` (`spawn` and behaviour
sends — an effect only; there is no futures runtime and no `await`), and `Actuate` (commanding a
physical device). A module may declare more with `effect Name`; those are user effects and are
reported by name.

**Annotate a plugin's export with its real type.** `let f: fn(…) -> T ! {…} = p.get("name")?` is checked against
the export when the program runs (rule R-Get; RW 4.95, closed 2026-11-06): a row that leaves out an effect the export
performs, or other parameter or return types, is refused as `VerifyFailed` before the export can run. Read the real
signature with `delulu plugin inspect <file.dpx> --json` (`exports`) and copy it. `authority`'s `plugins:` section
shows each loaded plugin's `grant.effects`. A program loads only **Verified** plugins: `Plugin[Contained]` is refused
at `load`, before a byte is read (RW 4.96).

`Async` asks for no grant, so **no lease or grant can refuse an actor program**: a lease bounds what a run
can reach, and spawning an actor reaches nothing outside the run. What bounds how much it computes, actors
included, is the run's budget, `--limits mem=N,cpu=S,wall=S` (D-V2-189). `delulu authority` lists `Async`
among a program's effects, so an operator can see an actor program before running it.

The list is closed — `delulu_check::ty::Effect::core_from_name` accepts exactly these ten and
nothing else, and a `type` or `effect` declaration that shadows one is refused rather than silently
ignored. If you are enumerating effects in a harness, enumerate all ten: a report carrying `Load`,
`Async` or `Actuate` is not malformed.

**Kind is static; scope is runtime.** The type proves what *kind* of thing a function can do; the
capability decides *which* file or host. Do not report path-level guarantees as static — they are
not, and saying so would be a claim the language deliberately refuses to make.

### [agents.cap-paths] A path is relative to the capability, not to the working directory

**If you generate DeluluLang, this is the rule most likely to make your program wrong while every
check passes.** A `Cap[FsRead]` minted for `./config` is *rooted* there, so the path you hand it is
relative to that root:

```delulu
let reader = root.fs_read("./config")
reader.read_text("app.txt")            // reads ./config/app.txt
reader.read_text("./config/app.txt")   // looks under ./config/config — returns Err(IoErr::NotFound)
```

There is **no diagnostic** for the second line: it is a well-typed program that asks for a file that
is not there, so you get an ordinary `Err` and a plausible-looking "not found". The same holds for
`fs_write`. Two subtrees means two capabilities. `delulu explain E-DL0703` repeats the rule, and
`examples/guide/05_capabilities.delulu` had it wrong until 2026-09-18 — the CI gate now asserts that
the guide's read *succeeds*, not merely that it runs. Under `--trace-effects` a filesystem record
also carries `resolved_path` and `scope_root`, so the trace shows where the path actually pointed.
A trace record is a DISPATCH — the program attempted the operation. When it is then refused (the
custody: a revoked lease, a guarded or sealed use; the broker's `expose`/`verify`; or the effect itself,
a path outside its capability), the next record says so: `op` is `<method>.refused`, with the same
`effect`, and `detail` is the code and its words (the code alone where a secret was involved). Read a
dispatch with no `.refused` after it as performed.

## [agents.tests] Running tests

```
delulu test --json
```

Tests hold **no ambient authority** (invariant 41): each gets exactly its declared row, bounded by
the package's `[test-authority]` ceiling. An absent ceiling means PURE. Exceeding it is `DL1703`.

**An effectful test needs a ceiling.** It comes from `delulu.toml`'s `[test-authority]`, or — for a
standalone file — from `delulu test f.delulu --test-authority 'effects = ["Write"]'` (the manifest's
syntax, repeatable per line; the file's only ceiling; inside a package it may only narrow the
package's, and a wider row is `DL1703` before any test runs). If you generate tests that perform
effects, prefer a package around them, so the ceiling is reviewable in one place:

```toml
[test-authority]
effects = ["Read", "Write"]
fs.read = ["./fixtures"]
```

Inside a package, bare `delulu test` targets the package; outside one it refuses rather than guess a
directory.

**A package's tests read inside the package.** A folder outside it, named in the package's own `[test-authority]`, is not
given: whoever runs the tests names it, with `--test-authority 'fs.read = ["…"]'` (D-V2-252).

**Zero tests is exit 0 — when you asked for no test in particular.** A file or package with no `test` block passes
with `summary.passed: 0` and `failed: 0`; read `passed` if "no test ran" must not count as success.

**What you NAMED must exist, or nothing runs and the exit is 2** (since 2026-11-17, RW 6.51; each of these was a
green run of nothing):

- **a path that is not there** — an argument that contains `/` or `\`, ends in `.delulu` or `.solulu`, or is `.` or
  `..`, and names nothing on disk — is refused: *"`test` was given a path that does not exist"*. It is never read as
  a filter;
- **a filter that matches no test** is refused before the first test runs: *"`test` was given a filter that matches
  no test"*, with how many tests were found. Every filter you give must match at least one test name (a filter
  selects the tests whose name contains it). A program that does not check is reported as before, exit 1 — its
  names cannot be searched;
- **an option the command does not know**, with one dash or two (`-v`, `--filter`), is refused.

Under `--json` each of these is the usage envelope (`error.kind: "usage"`, `error.exit: 2`), with the reason on
standard error.

## [agents.sandbox] Running code you did not write

```
delulu sandbox policy app.delulu --json     # what confinement a run would have — nothing runs
delulu run app.delulu --sandbox --mode audit   # what the run would NEED — still nothing runs
delulu run app.delulu --sandbox --sandbox-profile hostile-agent --grant console --report-out r.json
```

`--sandbox` runs the program as a **guest that holds no authority of its own**. Its capabilities are
opaque handles; the host performs every effect, under the same checks a normal run makes, and the
operating system confines the guest as well: a Job Object on Windows, a deny-default Seatbelt profile
on macOS,
and on Linux resource limits, no-new-privs, a Landlock ruleset (nothing writable anywhere, reads only
from the system paths, no TCP) and a seccomp filter.

The guest also reports what it applied to itself — as its first request to the host, before its
program runs, accepted only in the host's own words for those layers — so the report counts them
(since 2026-09-25); on a host that cannot apply them it says so instead. Read the report rather than
assuming the list above.

**A sandboxed run's fault is in its answer** (rows 6.75 and 3.29, closed 2026-11-06).
- **Where it appears.** A fault the guest's program ends at reaches the `--json` envelope and the report's
  `diagnostics`, as an unsandboxed run's does: `DL0902`, `DL0905` and the rest, at its call. The span is labelled
  *"as the guest reports it"*, because it is the guest's word, as its exit status is. The host checks it first: only a
  registered code, words bounded, and a span placed only inside the program it sent.
- **A refusal.** A refusal the host made is the host's own diagnostic, *"refused by the host here"*, with the
  `missing_grants` list (row 6.73).
- **Deep recursion.** Under `hostile-agent` it is now DL0905, not an abort.
- **Still open.**
  - A guest that ends without saying goodbye (killed by a signal, or a channel closed) is reported as exit 1 with an
    empty `diagnostics` and no outcome of its own (row 6.84). Read that as "the guest failed", with the reason on stderr.

**Three isolation levels**, and the report's `level` says which one you got: **L1** `--sandbox` (a
jailed process, all three systems); **L2** `--isolation microvm` (its own kernel under Firecracker —
Linux x86_64 with KVM and an image built from source; elsewhere `DL1408`, never something weaker);
**L3** `--sandbox --sandbox-backend external:CMD` (your launcher — Docker with gVisor, Kata, a cloud
sandbox — carries the guest; the report says level 3 and **no host guarantee**, because DeluluLang
measured none of that wall). The report names the file the launcher's word resolved to and its BLAKE3,
`sandbox.launcher_path` and `sandbox.launcher_blake3` (a bare name is looked up in `PATH`'s absolute
directories only); `--launcher-digest HEX` pins it, and any other file is never started (PS-E-04). Add
`--require-attestation HEX` and the program is sent only after the
launcher's attester has signed a statement over this run's nonce with that ed25519 key; its claims come
back as `sandbox.attestation` — the attester's word, never counted as a host guarantee (PS-D-02;
`delulu sandbox attest` is a software attester, `DEPLOYMENT.md` has the format). A statement that names
the launcher its attester measured (`launcher_blake3`, `--measure-launcher FILE`) is refused for any
other launcher than the one started (D-V2-89). At every level the host
decides and performs every effect, and the guest is sent the program only after it has confirmed its
boundary for this run's `sandbox.generation` (PS-E-01). `sandbox.properties` says which of five
properties that boundary has — filesystem and egress confinement, a privilege floor, host loss ending
the guest, a resource ceiling — each `established`, `absent` or `unknown`, and by what or why not.

Three profiles (the owner's ruling D-V2-25), differing in what a guest may consume, never in who
performs its effects: `dev`, `contained` (the default), `hostile-agent`. `--limits mem=N,cpu=S` may
**narrow** a profile and never widen it. `hostile-agent` also requires every one of the five properties
to be `established`, and refuses (DL1408, exit 2) before the program is sent where one is not — on
macOS's jailed guest and with an unattested external launcher, for example (D-V2-59). At L3 a property
is met instead by a claim of the attester the run pinned that NAMES it — `--guarantee
egress_confinement:HOW` — and the report keeps that claim beside the state, which stays `unknown`, as
`sandbox.properties.<name>.attested = {attester, by}` (D-V2-87); a property it does not name still
refuses. `contained` requires three of the five — `egress_confinement`, `resource_ceiling` and
`host_loss_ends_guest`, which every operating system gives a guest it starts — and refuses (DL1408, exit 2,
the program never sent) one this host measured as `absent`; an external launcher's wall, `unknown`
throughout, is reported and not refused by it (D-V2-92). At L3 what the guest says it applied to itself is `sandbox.guest_reported` — the guest's word,
never a host guarantee.

Read the report, not the program's output. Under `--report-out F` the runtime writes the run report
to `F`: the `sandbox` object with `requested_level` and the actual `level`, the backend, the limits,
the mode, `host_guarantees` (what was actually applied), a `policy_hash`, and three fields worth more
than the rest —

- `posture`: the questions you actually have, answered from what was applied — filesystem writes,
  filesystem reads, network, new programs, memory, processor time, privilege escalation, identity;
- `limitations`: every one of those questions that **nothing is enforcing** on this host.
  `identity_separation` is there wherever the guest runs as the same OS user — macOS, and Linux hosts
  that forbid user namespaces (RW 4.4); a Windows guest (a per-run AppContainer) and a Linux guest with
  a subordinate uid are separate identities. `fully_enforced` is true only when that is the only one;
- `denied`: what the program TRIED and was refused, each entry naming its code, with `denied_total`
  in case there were more than the report keeps. On an unfamiliar program this is the first field to
  read.

A preview (`sandbox policy`, or `--mode audit`) carries none of those three: they are measurements of
a run, and a run that did not happen has nothing to measure. The report is never written to standard
output, because the program writes there too and could forge it (D-V2-21).

**What it refuses, rather than quietly not applying:** an unknown profile, an unreadable limit, and
any program whose surface the channel cannot carry yet — today that means actors, foreign C, Python,
plugins and accelerators (`Compute`). A refusal names the surface and exits 2, having run nothing. A control
program's actuators and sensors ARE carried (P8-01): the host performs each `command` and `read` against the
run's device broker — envelope, rate, lease, dead-man, e-stop and the DL1905 sign-off gate as an ordinary run
has them — and each refusal is a value the program is told and a line in the report's `denied`. A sandboxed run has
no trace, so its report's top-level `devices` is the host watchdog's journal: each `lease.revoked` and
`failstate.engaged`, with the device, `at_ms` and the reason (`delulu schema run-report`). A secret is refused at
its first use instead, because a secret's bytes never cross the channel.
`sandbox policy --json` reports the same thing in advance, in `unsupported_surface`.

`--sandbox=off` is the explicit opposite. Say it deliberately: an unconfined run should be a sentence
someone wrote, not a default nobody noticed.

The sandbox is **opt-in**, and that is a ruling rather than an oversight (D-V2-26): it becomes the
default once the channel can carry the surfaces it currently refuses. PS-B and PS-C have passed and
those surfaces are still refused, so asking for it is still the only way to get it — so ask for it.
(An operator can make it mandatory on a host: `delulu sandbox require`, `DEPLOYMENT.md`.)

## [agents.mcp] The MCP server

`delulu mcp` is a Model Context Protocol server on standard input and output (newline-delimited
JSON-RPC, protocol revisions `2025-06-18`, `2025-03-26` and `2024-11-05`). Point an agent host at it
from the workspace you want answered:

```json
{ "mcpServers": { "delulu": { "command": "delulu", "args": ["mcp"] } } }
```

Its tools are `check`, `authority`, `why`, `explain`, `atlas`, `atlas_query`, `atlas_chain`, `toolchain`, `schema`,
`examples`, `sandbox_policy` and `sandbox_probe`; inside the DeluluLang source tree also
`survey_query`, `survey_impact`, `survey_diff` and `doctor_check`. **Every one is read-only, by construction:** each
runs this binary's own `--json` subcommand with a fixed argument list, so its `structuredContent` is
exactly what the CLI prints, and no tool runs a program, grants authority, loads code or writes a
file — `delulu edit` is deliberately not a tool, and a test holds every command to a declared
read-only or acting class so a new one cannot become a tool unreviewed. A tool argument that begins
with `-` is refused, so nothing can be passed through as an option. A command that reports errors (a program that does not check) is a successful call — read
`summary.errors` in the answer — and a refused argument is `isError: true` with the reason. To run a
program, use the CLI: granting authority stays a person's decision.

**Calls run beside each other, and a cancel is honoured** (row 6.74, since 2026-11-06).
- **Concurrency.** Up to four tool calls run at once; later ones wait their turn. `ping`, `initialize` and `tools/list`
  are answered at once, even behind a slow call. Replies may come back in a different order from the requests: match
  them by `id`.
- **Cancellation.** `notifications/cancelled` with the call's `requestId` stops the call. Its child process is killed,
  and no reply is sent for it, as the protocol says a server should. A Survey tool answers in-process and runs to its
  end, but its answer is still not sent. A cancel for an id already answered is ignored.
- **`outputSchema`.** Every tool that answers with the CLI's envelope declares it as `outputSchema`: the
  `delulu schema envelope` document, with the command's own payload named where a closed schema describes it
  (`authority`, `atlas`, `chain`, `policy`, `toolchain`). The Survey tools declare none.
- **Size.** A command's whole output still comes back in one reply (row 6.62).

## [agents.registry] Registry

```
delulu add <pkg> --index <dir|url> --json   # authority BEFORE download
delulu login --registry <url> --token <t>   # never echoes the token
```

The index line's authority is **recomputed server-side from the artifact**, so it is the artifact's
authority and not the publisher's claim (`docs/design/REGISTRY_POLICY.md`). Read it before you
install anything.

## [agents.determinism] Determinism

`delulu run --seed N --clock fixed:MS` fixes randomness and time. `delulu test` is deterministic by
construction. Byte-identical output across runs is a tested property for `--json`, the atlas, and
plugin inspection — if you see nondeterminism there, it is a bug.

A `Cap[Rand]` has two methods. `r.int(lo, hi)` draws an `Int` from `lo` up to but **not including** `hi`, so
`r.int(1, 7)` rolls a die and `r.int(5, 6)` is always 5. A range holding no value, `hi <= lo`, faults with `DL0908`, an
argument the operation does not accept (D-V2-190). `r.float()` draws a `Float` between 0 and 1. Under `--seed N` both
draw the same sequence on the interpreter and the WASM engine, and each seed draws a sequence of its own (D-V2-191: since
2.0.0 the seed is mixed first, so a sequence recorded under 1.x differs).

**Actors.** `--seed` and `--clock fixed:` reach every actor (D-V2-192). Each actor draws from a stream of its own,
derived from who spawned it and when, so its draws are the same on one worker thread or many; every worker reads the
fixed clock. What they do not fix is the **order** in which different actors' turns interleave: messages are ordered per
sender only (Stage 7), so the lines several actors print may come in another order on another run, even on one worker
(`--actors-threads 1` narrows the orders but does not promise one). Compare such output as a set, or let one actor
collect the results and print them in an order the program decides.

## [agents.env] Environment variables

| Variable | Effect |
|---|---|
| `DELULU_NO_FIRST_RUN=1` | Suppress the first-run picker and welcome. **Set this in CI.** |
| `DELULU_HOME` | State directory (keys, credentials). Isolate it per job. **It does not hold the human-facing settings:** the theme, the locale choice and installed locale catalogs are read from `$HOME/.delulu` (or `DELULU_THEME_FILE`, `DELULU_CONFIG_FILE`, `DELULU_LOCALES_DIR`), so set `HOME` per job too if those must not leak in. They change human text only; JSON never changes. |
| `DELULU_COLOR=never` / `NO_COLOR` | No ANSI. `--json` is never colored regardless. |
| `DELULU_BROKER` | `embedded` or `daemon`. |
| `DELULU_MORPH_PATH` | Where to find surface morphs, searched after `./morphs`. |

## [agents.morphs] Surface morphs — your surface, if you measure a win

A **morph** renames the language's keywords. `morphs/compact-ai.toml` ships as a short-alias profile
(`F` for `fn`, `L` for `let`, …). `delulu morph render <file> --to compact-ai` converts a file;
`--to-canonical` converts it back, byte-identically. A converted file carries `//! morph: <id>` on
line 1 and `check`/`run`/`authority` read it directly.

**Default to canonical, and here is the honest reason.** Canonical DeluluLang is already terse,
regular, and ASCII-stable, and the machine envelope never passes through a morph at all — codes, JSON,
spans, DIR, and every hash are computed on canonical, so a morph buys you nothing on the surfaces you
actually parse. The only thing it can buy is tokenizer cost on the *source text*, and that is
tokenizer-specific: **measure it with your own tokenizer before adopting one.** This project claims no
number.

If you author your own morph, the rules that will refuse it are worth knowing up front: an alias may
not be another keyword's canonical spelling (DL1711 — `let = "fn"` would make the word `fn` mean
`let`, which is a lie told to whoever reviews the file next, including you), two keywords may not
share an alias (DL1710), and an alias must lex as exactly one token with no bidi controls (DL1712).
Scripts and emoji are otherwise unrestricted.

### Every run has a budget

An ordinary `run` — not only a sandboxed one — is held to **1 GiB of memory and 5 minutes of processor
time** unless `--limits mem=BYTES,cpu=SECONDS,wall=SECONDS` says otherwise (the owner's ruling
D-V2-25). There is no unlimited: zero is refused before anything runs, as is a dimension nobody
enforces. A run that spends a budget is stopped, exits 1, and its report says so in
`outcome.stopped_by` — `{"dimension": "memory" | "cpu" | "wall", ...}` with the budget and the value
the watchdog measured. The report's `sandbox.limits` carries the budgets the run was held to and
`enforced_by`, which states the mechanism and its resolution. Nothing in a stop message proposes
raising the budget: a budget is the operator's decision about what a program may consume, not a fix
for the program. Under `--sandbox`, `--limits` may only narrow the profile's own limits.

A budget is also AUTHORITY (PS-B-05). Whoever delegates to you can hand one down with
`grants delegate --budget mem=BYTES,cpu=SECONDS`, and a delegation made below that one without naming
a budget inherits it. When you run under `--lease`, the node's budget is what you are held to and your
default: `--limits` may ask for less and is refused, before `main`, if it asks for more. A delegation
that asks for a larger budget than its parent holds is DL0802, and its repair is the meet. Under
`--sandbox`, a flag the sandboxed run does not apply is refused rather than ignored. `--lease` and
`--broker` apply there (REMAINING_WORK 4.20): the guest performs nothing itself, and each use it asks of the
host is judged by the lease's node first (`guest: error[DL0904]: lease … does not grant …`).

On Windows a `--sandbox` guest also runs as a separate identity (PS-B-03): a per-run AppContainer with
no network and none of the operator's files. On Linux, where the host allows user namespaces, it runs
as a subordinate uid (PS-B-03b): none of the files only the operator's account may read, though what
every account may read stays readable. Read it from the run report, not from this sentence:
`sandbox.posture.identity` is `a per-run AppContainer` or `a subordinate uid in its own user
namespace` only when the launch applied one, and otherwise `identity_separation` is listed under
`limitations`.

A host may REQUIRE the sandbox (`delulu sandbox status` says whether). There, `run` without
`--sandbox`, `test` and `repl` exit 2 with "this host requires the sandbox"; the fix is `--sandbox`,
not a workaround. Break-glass is the operator's alone: a ticket signed by a key that is not on the
host. An agent never mints, holds or asks for one on its own behalf.

## [agents.limits] What to tell your users honestly

Repeating what the rest of the project says, because a harness author is the person most likely to
overstate it downstream:

- **The Guard does not contain a program running as the same OS user, and this is the one that
  matters most to a harness author.** DeluluLang's containment is enforced by a broker process; to
  the kernel, a program running as your user is the same principal as that broker, so it can read
  the broker key, edit its policy, or kill it. If your harness runs *generated* code, run it as a
  **separate OS account** — that is the only configuration in which the boundary is enforced by
  something other than the code's good behaviour, and it is verified with a real second UID. The
  three deployment tiers, what each is worth, and how to check which one you are in are in
  [`DEPLOYMENT.md`](DEPLOYMENT.md); `delulu doctor` reports a `security posture` section, and
  **running it as the agent account is how you test the boundary** — if it can write the broker's
  state directory, the boundary is not there.
- **The guarantee is about the authority boundary, not intent.** A dependency that was always
  granted `Net` and starts using it differently is not caught.
- **The network client is verified HTTPS alone, host-side: `GET`, `POST`, `PUT`, `PATCH` and `DELETE`.** Each request is
  performed by the runtime (for a `--sandbox` guest, by the HOST — the guest has no socket and no
  resolver): allowlisted host, name resolved once and pinned, special-use addresses refused unless the
  host was granted with `--grant net.special=HOST` (never plain `net=`; under a lease, only when its node was delegated
  `--net-special HOST` — a node delegated plain `--net` with such a host is refused at that connect, which `grants
  delegate` and `certify` say when the grant is written, D-V2-187, D-V2-188), every redirect re-checked,
  a grant's path pattern held on every hop (`--grant net=api.example.com/v1/**`, P9-05 (a): `*` one
  segment, `**` the rest; the program asks for the same scope, `root.http(["api.example.com/v1/**"])`;
  a path outside it, or one a server could read another way — `..`, `//`, `;`, an escaped `/` — is
  refused at the call, DL0904, under every custody), and its methods (`--grant net=api.example.com:GET,POST/v1/**`,
  P9-05 (d), D-V2-182: named after the host in the order GET, HEAD, POST, PUT, PATCH, DELETE, each once; an entry
  naming none allows GET alone, and a request outside the methods named is refused, DL0904),
  response bounded, TLS verified against the platform store, no plain HTTP. The program sees only
  `NetErr`'s three variants; `Refused` is deliberately opaque. The reason is machine-readable in the
  run report: `egress.records[].reason` under `--report-out` (for a guest, also in `sandbox.denied`).
  **A refusal has two shapes, on purpose** (B8 of the agent test campaign, kept 2026-10-31). A request outside what
  the grant names (its host, its path pattern, its method) ends the run, DL0904 at the call, exit 1: the program asked
  for more than it was given. A request the egress client refuses for what the URL itself is (its scheme, userinfo, a
  special-use address, a backslash) is `Err(Refused)` to the program, which decides what follows, so the run may exit
  0; the operator's note on standard error (`[egress: scheme]`) and the report's `reason` say why. A harness that must
  know of every refused request reads the report, not the exit code alone.
  `http.get_with(url, headers)` (a `Map[Str, Str]`, P9-04 (a)) sends headers under the same checks: each
  name an HTTP token, each value printable ASCII with no line break, no two names that differ only in
  case, at most 32 — and never `Host`, the framing and connection headers, `Proxy-*` or
  `Accept-Encoding` (reason `header`, nothing connected). They go only to the URL's own host and port;
  a redirect elsewhere drops them. The report names the headers each hop carried, never a value.
  `http.get_with_secret(url, headers, header, secret)` (P9-04 (b)/(c), D-V2-131) sends a `Secret[Str]` as
  one header's value — no `Declassify`, because the program never reads it — and ONLY to the secret's
  audience: `--grant secret:NAME@HOST[:PORT][,…]=VALUE`. A URL whose host and port are outside it, or a
  secret granted with no audience, is refused before anything is resolved (reason `audience`, nothing
  connected); each hop's report record names the secret it carried (`secret`), never its bytes. Under
  `--broker daemon`/`--lease` (P9-04 (d), D-V2-133/134) the broker sends it: your node's `secret_to` must name
  `NAME@host:port` (`grants delegate --secret NAME --secret-to NAME@HOST[:PORT]`, one origin a flag, a child
  never naming one its parent does not — DL0802), the request is judged before the broker is asked, and the
  chain records a `send` with the pair; a delegated node's send is guarded (DL1410) until a person approves
  `declassify:NAME@host:port` — one for another destination does not buy it; a rule or permit on the secret's NAME
  (`declassify:NAME`) covers every send of it, and a seal on it refuses them all (D-V2-137). Not yet in a
  `--sandbox` guest (DL1401: no secret crosses the channel). Under `--engine wasm` it runs as on the interpreter
  (D-V2-174; `post_with_secret` since 2026-10-23).
  `http.post(url, headers, body)` (P9-05 (d), D-V2-183) was the first request that is not a GET: the program mints
  `root.http(["api.example.com:POST/v1/**"])` and the operator grants the same (`--grant net=api.example.com:POST/v1/**`;
  `--grants` prints it). Under an entry naming no methods it is refused at the call, DL0904, *"a `POST` to … is outside
  the methods the grant names"*. Its headers follow `get_with`'s rules, and its body is at most 1 MiB (reason
  `request-too-large`). A 301, 302 or 303 after it is followed as a GET with no body, judged as a GET; a 307 or 308
  keeps the POST and its body, only to the URL's own origin (elsewhere: reason `body-elsewhere`). Each hop's report
  record names its `method` when it is not a GET, and under `--broker daemon`/`--lease` the chain's `use` record does
  too, beside `url_path` (OCSF `http_request.http_method`). From a `--sandbox` guest the host performs it, and under
  `--engine wasm` (since 2026-10-23) the WASM host does, its custody asked by the method; `post_with_secret` too. `http.post_with_secret(url, headers, header, secret, body)` is the authenticated POST: the
  secret as `get_with_secret` sends it (its audience only; under `--broker daemon`/`--lease` the broker's `send`), the
  body as `post`'s; a capability minted without POST refuses it before the broker is asked for a byte.
  `http.put(url, headers, body)`, `http.patch(url, headers, body)` and `http.delete(url, headers)` (D-V2-208) are the
  other requests: each minted and granted by its method (`root.http(["api.example.com:PUT,PATCH,DELETE/v1/**"])`), each
  refused at the call under an entry that does not name it, judged on every hop, recorded and decided by `--within` as a
  POST is. A DELETE carries no body. Each has a `_with_secret` form: `put_with_secret` and `patch_with_secret` take
  `post_with_secret`'s arguments, `delete_with_secret` takes `get_with_secret`'s. Redirects follow the Fetch standard:
  a 301 or 302 keeps a PUT, a PATCH or a DELETE (only a POST becomes a GET there), a 303 makes each a GET with no body,
  and a request that keeps a method other than GET goes only to the URL's own origin (elsewhere: reason
  `body-elsewhere`, or `method-elsewhere` for a DELETE). There is no `head`: a program is answered a body, never a
  response's headers. They run from a `--sandbox` guest and on `--engine wasm`.
  `delulu sandbox probe --json` says which isolation level this host can give. Level 2,
  `--isolation microvm` (PS-C), runs the same guest in its own kernel with no network device, no
  filesystem device and no IP stack, on Linux x86_64 with KVM, a Firecracker binary and a guest image
  (`DELULU_FIRECRACKER`, `DELULU_MICROVM_IMAGE`); the run report then says `level: 2`, and where it
  cannot be given the run refuses with DL1408 rather than running at level 1.
- **Foreign code is outside the proof.** `ForeignCall` is a hole, enumerated in the report.
- **The collection surface, and what it refuses.** As of 2026-09-20 (V2 phase P3) `List` has fifteen
  methods (`len`, `is_empty`, `get`, `push`, `pop`, `map`, `filter`, `find`, `fold`, `sort`,
  `reverse`, `concat`, `slice`, `contains`, `join`), `Str` has ten (twenty since 2026-11-10, *Strings* below), and `Map[K, V]` exists
  (`Map()` constructs one; `len`, `is_empty`, `get`, `contains_key`, `insert`, `remove`, `keys`,
  `values`). There is no `Set`. Four things a generator needs to know:
  - **`fold`'s callback is argument 1** — `xs.fold(init, fn(acc, x) { … })`. Every higher-order one
    carries its callback's row into the caller (R-4), so a printing predicate makes the enclosing
    function `!{Write}`; `delulu authority` will say so.
  - **`Map` iteration is ascending by key, and `keys()`/`values()` share that order**, so they can be
    paired position by position. Map output is reproducible across runs, platforms and allocators —
    safe to compare in a test. Keys are `Str`, `Int` or `Bool`; anything else is refused.
  - **Three deliberate refusals**, each naming its reason in the diagnostic: `sort` on `List[Float]`
    (`Float` has no total order — NaN compares false against itself, so a comparison sort places it by
    accident of the algorithm); `contains` on an opaque element type (`DL0605`, the same code `==`
    gives — use `Secret.verify`, which is constant-time and carries `Declassify`); a `Map` key that is
    not one of the three scalars. Do not work around these by reaching for a flag; there is none, and
    the refusal is the answer.
  - **Ranges** (RW 2.36, D-V2-224): `lo..hi` is `lo` up to but not including `hi`, `lo..=hi` includes `hi`; both are
    `range(lo, hi)`'s `List[Int]` written as operators, on both engines. A `for` over one counts without building a list,
    so `for i in 0..n` is right for any `n`; as a value a range holds at most 268,435,456 values (DL0908 past it, in the
    same words on both engines). A range binds looser than arithmetic and tighter than comparison (`0..n + 1`,
    `xs == 0..3`) and does not chain (`a..b..c` is DL0201). There is no three-argument `range` (DL0403 names
    `(lo..hi).step_by(k)`); count down with `(lo..hi).reverse()`; `for _ in 0..n` repeats a body. `...` is DL0101. Every
    free builtin takes exactly its arguments (`str(1, 2)` is DL0403; `len` reads a `Str`, a `List` or a `Map`).
  - **Strings** (RW 2.37, D-V2-225): `f"…{expr}…"` interpolates, each hole `str(expr)` — the checker refuses a
    secret, a capability or `Root` in a hole as `str` does (DL0604), and an effect or capability used in a hole is in
    the function's row and in `authority` like any other call. `{{` and `}}` are braces; a plain string is never
    interpolated. A hole is one expression: `{x:.2f}`, `{x!r}` and `{x=}` are DL0201 naming `x.to_fixed(2)` and
    `s.pad_left(8, " ")`; `{}` is DL0202; a lone `}` is DL0101; an f-string ends on its line (DL0102). `s[i]` is a
    one-character `Str` (DL0903 past either end, the list's words); `s[i] = …` is DL0405. Positions are characters:
    `find`/`rfind` → `Option[Int]`, `count`, `ends_with`, `repeat(n)`, `pad_left(width, fill)` / `pad_right` (one-character
    fill), `trim_start`, `trim_end`, `is_empty`; `Float.to_fixed(digits)` (0–100 digits), ties to even on the exact value as
    Python's `:.Nf`. A `repeat` or pad past 2^28 bytes is DL0908 before anything is allocated. `str(Float)` uses an
    exponent outside 1e-4..1e16, spelled as a literal (`1.0e300`, `6.123233995736766e-17`); `1e300` is DL0104 with that
    spelling. All pure, the same answers and faults on both engines (the WASM engine calls the interpreter's own
    functions). A `match` on a `Str`, an `Int` or a `Bool` with literal arms compiles on WASM too.
  - **Bitwise operators** (RW 2.35, D-V2-226): `&`, `|`, `^`, `~`, `<<` and `>>` on an `Int`'s 64 bits in two's
    complement, the compound forms `&=`, `|=`, `^=`, `<<=`, `>>=`, and `0b`/`0o` literals beside `0x` (any base grouped
    by `_`; a digit the base lacks is DL0104 naming it; a literal past `Int`'s largest is DL0104 in any base, naming
    `1 << 63` and `~`). Precedence, loosest first: `||`, `&&`, comparisons, ranges, `|`, `^`, `&`, the shifts, `+ -`,
    `* / %`, prefix — Python's and Rust's order, never C's (`x & 1 == 0` is `(x & 1) == 0`); all left-associative. `fmt`
    parenthesizes a bitwise or shift operator beside any different binary operator, so the canonical text shows the
    grouping to a reader from C, Java or JavaScript. `>>` is arithmetic (the sign copied in); `<<` drops bits past the
    64th and is not a checked multiplication (`1 << 63` is `Int`'s smallest, no DL0901); a count outside 0 to 63 is
    DL0908 in the same words on both engines, never a count modulo 64. `&`, `|`, `^` and `~` cannot fault. Refusals,
    each once (DL0401): two `Bool`s under `&`, `|`, `^` (naming `&&`, `||`, `!=`), a `Float` operand (naming `int(x)`),
    `!` on an `Int` (naming `~`), `~` on a `Bool` (naming `!`); a line that begins with `|` is DL0202 (*end the line
    above with the operator*). Pure, on both engines. No unsigned shift (`>>>`), no wrapping arithmetic, no bit counts
    and no `Int` text in another base yet (RW 2.52): mask instead (`(x >> n) & ~(-1 << (64 - n))` is a logical shift
    for `n` from 1 to 63 — `(1 << (64 - n)) - 1` would overflow at `n` = 1), and write the loops.
  - **`Option` and `Result` have methods** (RW 2.50, D-V2-240), every one total and pure: `Option`: `is_some`, `is_none`,
    `unwrap_or(default)`, `map(f)`, `and_then(f)`, `ok_or(err)`; `Result`: `is_ok`, `is_err`, `unwrap_or(default)`,
    `ok()`, `err()`, `map(f)`, `map_err(f)`, `and_then(f)`. There is no `unwrap` and no `expect`: nothing faults on `None`
    or `Err`, and DL0405 says what is written instead. A default and an error are ordinary arguments, evaluated whichever
    variant the value is; a function is called at most once, for the one variant its method names, and its effects are
    the caller's either way (DL0501 when undeclared). `and_then`'s function answers an `Option` or a `Result` itself
    (DL0401 names `map` for a plain value). Both engines agree. `DL1201` on `--target wasm`: `map` or `and_then` over a
    `Unit` payload, and a function whose parameter is a `Unit` (RW 3.37).
  - **Math is written as methods** (RW 2.38, D-V2-223), so a program's own `fn abs` or `fn max` keeps its meaning.
    `Int`: `abs`, `min`, `max`, `clamp(lo, hi)`, `pow(e)`, and the checked forms `checked_add`, `checked_sub`,
    `checked_mul`, `checked_div`, `checked_rem`. `Float`: `abs`, `min`, `max`, `clamp`, `sqrt`, `floor`, `ceil`,
    `round`, `trunc`, `pow`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `exp`, `ln`, `log10`, `is_nan`,
    `is_finite`, and the checked conversion `to_int`. All are pure (no effect row) and run on both engines with the same
    answers — the WASM engine calls the interpreter's own functions, and the transcendental ones are the `libm` crate's,
    so the digits do not depend on the OS. They are not always the correctly rounded digits: `1.0.exp()` is
    `2.7182818284590455`, one ulp above e (Python on Linux prints `2.718281828459045`), so compare a transcendental
    answer within a tolerance, not digit for digit with another language. What a generator needs to know:
    - **`abs(x)` names nothing** (DL0301, whose message says `x.abs()`); `n.sqrt()` on an `Int` is DL0405, whose
      message says `float(n).sqrt()`. Numbers never mix implicitly: `x.max(0)` on a `Float` is DL0401 — write `0.0`.
    - **`n.checked_op(m)` is `None` exactly where `n op m` stops the program** (DL0901 overflow, DL0902 a zero divisor;
      `Int`'s minimum `/ -1` and `% -1` overflow). `abs` of `Int`'s minimum and a `pow` past the range are DL0901.
    - **DL0908** is a value no answer exists for: `n.pow(e)` with `e < 0` (write `2.0.pow(-1.0)`), `clamp(lo, hi)` with
      `lo > hi` or a NaN bound.
    - **A `Float` never faults:** a NaN or an infinity is a value (`(-1.0).sqrt()` is `NaN`, `0.0.ln()` is `-inf`).
      `min`/`max` are IEEE 754-2019's `minimumNumber`/`maximumNumber` (a NaN loses; `-0.0` is below `0.0`), so the
      order of the operands never changes the answer. `round` is half away from zero (`2.5.round()` is `3.0`, not
      Python's `2`). `y.atan2(x)` is C's `atan2(y, x)`: the receiver is `y`.
    - **`int(x)` saturates and keeps that meaning** (a NaN is `0`, an infinity `Int`'s limit); `x.to_int()` asks
      first — `Some` of `x` truncated toward zero, `None` for a NaN, an infinity or a value past the range.
  - **`to_upper`/`to_lower` are full Unicode and are not a security normalization.** They do not
    round-trip (`ß` uppercases to `SS`). **Never case-fold to compare a path, a host name, or
    anything that decides an authority question** — four defects in this project's own P22 campaign
    were security decisions taken on a differently-spelled string.
  - **Most of this compiles to WebAssembly** (RW 3.4). Since 2026-10-21 a `List` of scalars, records
    or sums compiles with all fifteen methods, indexing and `for`, as does `Str.split`. A `Map`
    compiles with all eight methods, any of the three key types, and any value a list may hold. The
    host orders a map's keys and a `sort` by the interpreter's own rule, so both engines iterate and
    sort identically. `str` and `==` of either compile too. Since 2026-10-22 they nest: a list of
    lists, a list of options, a map of lists, and a map inside a list, an option or a record field.
    Since 2026-10-23 a capability or a secret may sit in a list, an option, a record field or a
    map's value: the slot holds the host's handle, as a variable does. Still `DL1201` on
    `--target wasm`: a list or a record field holding a function. Run those on the interpreter.
- **Soundness is design-level plus audit-rule plus test-enforced.** The Delulu Core mechanization is
  open work.
- **Not everything is covered yet.** `docs/reference/coverage.md` reports per-item conformance
  status from a live run. Items marked other than `covered` are outside the stability promise.
- **Performance is measured, never promised** — `measurements/study-c/REPORT.md`.
  DeluluLang is **not competitive with C** on the measured workloads (8.9×–489.5× slower on the
  interpreter, 9.8×–15.7× on the WASM engine, which runs all six — Study C, 2026-10-19), and the report says
  so in those words. Do not let a harness's marketing copy imply otherwise. Study C's interpreter figures predate
  2026-10-29, when A14 took 1.5× to 2.1× off loops and calls (`loop_sum_1m` 694 → 327 ms, old binary against new on one
  Windows laptop); its next run re-measures the ratios.
- **Choose the engine by the work.** For computation (sorting, loops over numbers, recursion), use `--engine wasm` or
  `build --target wasm`. It is about 100× faster: a merge sort of 100,000 `Int`s takes 5.0 s on the interpreter and
  56 ms on WASM (2026-10-29). Counting 372,300 words into a `Map[Str, Int]` is faster on WASM too: 0.29 s, against
  0.63–0.80 s interpreted (2026-10-29). The interpreter runs the whole language, and some programs only run there: actors, and a
  list or a record field holding a function. A program WASM cannot compile is refused with `DL1201`, naming its line,
  and never runs half-compiled. A run that faults reads the same on both engines: its code once, the same words, and
  the line and column of the expression that faulted (since 2026-10-31); a `.dwx` names its file instead, having no
  source to point into.
- **Nesting is capped at 128 levels in all four recursive-descent classes** — expressions
  (`DL0210`), types (`DL0211`), patterns (`DL0212`) and blocks (`DL0213`). These are the limits in
  this list a code *generator* is realistically able to hit. A human never writes 128-deep nesting; a
  program emitting one nested construct per element of a large structure can. If you generate
  DeluluLang, emit a `let` binding per level rather than one deep expression, and prefer a loop over
  deeply nested blocks.

  **An inferred type is capped too** (since 2026-10-23, RW 2.3, D-V2-179): written out, a type may have
  at most 100,000 parts, and the module's large types (over 1,000 parts each) 2,000,000 in all; past
  either, `delulu check` refuses with `DL0211` at the expression. A generator reaches it only by building
  a value from itself step after step (`let a2 = Pair { l: a1, r: a1 }`), which doubles the type every
  line. Give such a value a recursive type instead. Before the cap, 22 such lines took `check` 5.8 s and
  each further line doubled it.

  **Deep runtime *data* is a separate axis and is now safe too.** Building a recursive value
  millions deep — `type Chain = Nil | Link(Chain)` in an accumulator loop — used to abort the host
  during teardown *after* the program had finished, with no diagnostic. Value teardown is iterative
  as of 2026-08-10, so depth costs heap rather than native stack. Call depth remains bounded by
  `DL0905`: on the interpreter at 10,000 frames; on `--engine wasm` by the guest's stack, so the depth
  depends on each frame's size (a one-parameter recursion: 16,351 calls ran, 16,448 were refused,
  2026-10-29). A program that runs on one engine near the other's bound is refused there, so write a
  recursion that may go thousands deep as a loop.

  Stated with its history because it is recent: before 2026-08-04 there was no limit, and a valid
  module nested 100,000 deep did not produce a diagnostic — it overflowed the stack and killed the
  process (exit 127, no code, no span, nothing catchable). `delulu check` is the gate your harness
  relies on, so a crash there is worse than a rejection. It now answers. Note that this **narrowed
  the accepted language**: input that used to compile at extreme depth now returns `DL0210`.
