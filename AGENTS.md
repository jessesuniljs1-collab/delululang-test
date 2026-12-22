# AGENTS.md — instructions for every AI agent working in this repository

Claude Code reads this file through `CLAUDE.md` (which imports it); Codex, Cursor and other agents read
it directly. It is the short form. **`HANDOFF.md` is the full briefing and the authority** — its §1
(standing rules), §0 (the cloud period) and §11 (the project's memory, written down) outrank anything
you remember from elsewhere.

## Read first, in this order

**One AI at a time (owner, 2026-11-01).** The owner may run another AI on DeluluLang (Codex, Gemini, Cursor, …) instead
of Claude, but never two at once. **If you are new here, of any kind, read `docs/AI_ONBOARDING.md` first.** It holds
the rules, the start and end checklists that keep a hand-over clean, the head chef's memory digested, and where the
work stands. Hand over through git alone: everything pushed, and a `docs/CLOUD_SYNC_LOG.md` entry whose *Open / next*
is the next AI's inbox. If a commit you did not make lands while you work, stop and tell the owner.

**In force since 2026-10-17:** the owner's commission `docs/design/DeluluLang_Autonomous_Development_Prompt.md` —
take DeluluLang to a public release; every outstanding decision is the head chef's (below, *The owner's delegation*).

0. **Sync with GitHub first** (owner, 2026-10-17): `git fetch origin`, then `git log --oneline HEAD..origin/master` and
   the `origin/claude/*` branches — the on-demand cloud routine (below) may have pushed while the laptop was away; pull
   (fast-forward) before any edit, and read the CI runs of what came in. **Then run the Survey and `doctor`**
   (`cargo run -p delulu-survey -- check`, `cargo run -p delulu -- doctor --check`) — the section below says when and why.
   **`origin/autosave/laptop`** holds what a laptop session had not yet committed when it stopped (`scripts/autosave.ps1`,
   a Task Scheduler job — owner, 2026-10-17): if its newest snapshot is newer than `master`'s last laptop commit, compare
   it with its base and recover what it needs. Never merge it — a snapshot is not a verified commit.
1. `HANDOFF.md` — §0, §1, then §11.
2. `docs/DELULULANG_V2/V2_PHASE_STATUS.md`, then the NEWEST entry of `docs/DELULULANG_V2/V2_LOG.md`.
   Decisions taken under the owner's delegation are `V2_DECISION_LOG.md` (`D-V2-nn`).
3. `docs/CLOUD_SYNC_LOG.md` — what earlier cloud sessions changed; and **`docs/CLOUD_ROUTINE.md`** —
   the loop every routine run follows (the cloud period 2026-09-28 → 2026-10-16; since 2026-10-17 the on-demand
   routine `trig_01HFG6usfzmDAPQigiDu9DLq`, which the owner switches on when he cannot use the laptop — D-V2-146). Since
   2026-10-26 a routine run does ONE milestone, hands off and stops; the owner's *"till the limit hits"* is for his
   terminal and interactive cloud sessions only.
4. `docs/REMAINING_WORK.md` — everything open, each row checked against the binary.

DeluluLang is a statically typed, authority-and-effect-typed language (a Rust workspace of 13 crates):
**a program can do nothing except what it was explicitly handed.** Effects are in the type, capabilities
are values, authority is computed from the code. A sandboxed program runs as a guest that holds no
authority; the host performs every effect under grants, a lease and the Guard.

## Hard rules — never break these

- **Push only to `origin`** (`github.com/jessesuniljs1-collab/delululang-test`, a public TESTING
  repository). Never force-push, never rewrite pushed history (documents cite commit hashes; done once, on 2026-12-22, at the owner's word: D-V2-261). **The
  project's final public repository** is created and pushed only under the owner's commission of 2026-10-17, once
  `HANDOFF.md` §1.1's four items are resolved by recorded `D-V2-nn` decisions — and never by pushing this development
  history there. **The owner, 2026-10-17 (night): *"Only push to and use test repo until I tell u to change. Do not change repo, unless told by me. Always push only to my repo"*** — so push to and use `delululang-test` only; never push to
  `DeluluLang` or any other repository, push a tag, switch `origin`, move the routine or change any repository's
  visibility until he says so in words. **On 2026-12-22 a session read *"Let's Launch 2.0.0"* as that word, and it was
  not: he had the repository emptied (D-V2-262). Nothing is committed or pushed to any repository but `delululang-test` without his permission, asked for and given for that push.**
- **`github.com/jessesuniljs1-collab/DeluluLang` is empty, and stays so until the owner permits a push by name
  (D-V2-262).** It is meant for releases, one snapshot commit each, with no development history, and the owner is its only contributor:
  no `Co-Authored-By` and no session link in a commit there. Development stays on
  `delululang-test`, `master`. A push there, a tag, a release and any change of `origin` or of a repository's
  visibility are each asked for first; words about launching are not an answer to that question.
- **Never put CI's skip token in a commit message** — it silently skips the push run.
- **A word the owner banned** (named in `HANDOFF.md` §1's rule table) appears nowhere — no file, commit
  or product surface (*graph* and *ify* as one word). Check a diff with `grep -ci 'graph''ify'` before committing.
- **Owner-reserved — change only with the owner's word:** `docs/design/CONSTITUTION.md`,
  `DELULU_CORE.md`, `STABILITY.md`, `SOUNDNESS_AUDIT.md`, `SECURITY.md`, `rfcs/`, `docs/security/`,
  `crates/delulu-check/tests/laundering.rs`, `crates/delulu-conform/`, `tests/conformance/witnesses.toml`
  (CODEOWNERS "entrenched"); the licence; the final public repository; RW 4.19 (D23); D-NE-27 (never
  commit or ship a built GPL kernel image); D-NE-7 (publication — nothing is released without the
  owner's `v*` tag). **Since 2026-10-17 all of these are delegated to the head chef** (below): each change is a
  `D-V2-nn` with its evidence, an entrenched edit is also recorded in `ENTRENCHED_CHANGE_RECORD.md`, and no built GPL
  kernel image is committed or distributed until its obligations are met. Before editing anything under `docs/design/`, check
  `cargo run -p delulu-survey -- query doc:<path>` for ENTRENCHED.
- **Never delete a `.md` file.** Move superseded documents to `docs/archive/`, never remove them.
- **No new `DL` diagnostic codes** without the owner — refuse in words through existing paths.
- **Harden, never redefine, Authority and the Guard.** Closing a hole is welcome; changing what they
  mean is the owner's.
- **Never claim what did not run.** "Prepared", "activated" and "green" are different words. A CI run
  counts only once its result is READ and recorded. Never fabricate evidence; record failed runs.
- **Decisions you take under the owner's delegation** are written as
  `D-V2-nn — … — TAKEN (head chef, <date>, under the owner's delegation)`, never as his rulings.
- **The owner's delegation (2026-10-17, standing):** his commission
  `docs/design/DeluluLang_Autonomous_Development_Prompt.md` — *"You do not need to wait for my review or approval for
  any outstanding project decisions"* — makes every DeluluLang decision the head chef's, the owner-reserved ones
  included: the final public repository and its history, CODEOWNERS, `SECURITY.md`, the entrenched files, licence
  compliance and the microVM image, the scheduled task, and the release itself once objective release criteria have
  passed — and a new `DL` code where a refusal needs one, each with its `D-V2-nn`. Its own limits stay: never invent security contacts, keys, results or compliance claims; preserve this
  development repository, its history and a backup; no microVM image until its GPL obligations are met; never
  weaken a test. The order: audit → **P9-05** → the decisions → WSL and VS Code validation → the scheduled task →
  release → a final report (`HANDOFF.md`, *The owner's commission of 2026-10-17*). Decisions are still written
  `D-V2-nn — … — TAKEN (head chef, <date>, under the owner's delegation)`. Never delete a `.md` file still holds —
  move it to `docs/archive/`. (The cloud period's delegation of 2026-09-28 ended with it; `docs/CLOUD_ROUTINE.md`
  keeps its terms.)

## Run and check everything with the Survey and `doctor` (owner, 2026-09-28)

The Survey (`delulu-survey`) is the repository's map of itself — every edge cites a `file:line`; `doctor`
is the one command that answers "is this healthy?" (environment, security posture, and the map's
freshness and integrity). **Use both at every one of these points, and write their results down:**

| When | Run | It must say |
|---|---|---|
| **Start of every session** | `cargo run -p delulu-survey -- check` and `cargo run -p delulu -- doctor --check` | `ok: the Survey matches the tree`; `ok: N check(s) passed`. Anything else is the first thing to fix or record. |
| **Before any change** | `cargo run -p delulu-survey -- impact <id>` (what breaks), `affected-by <id>` (what it rests on), `query <id>` (both directions, and ENTRENCHED) | read what it reaches before editing. IDs: `crate:delulu-check`, `mod:crates/delulu/src/guest.rs`, `test:crates/delulu/tests/guest_cli.rs`, `doc:README.md`, `code:DL0501`, `ruling:S10-D64` |
| **Reviewing a branch** | `cargo run -p delulu-survey -- diff <base>` | every changed path and the nodes it reaches — also the file list for `docs/CLOUD_SYNC_LOG.md` |
| **After the LAST edit** | `cargo run -p delulu-survey -- build`, then `-- check`, then `-- findings`, then `cargo run -p delulu -- doctor --check` | the map fresh; **0 errors** in `findings` (a warning is for a human to judge); all doctor checks pass |
| **Before every commit and pull request** | `survey check` and `doctor --check` again | their results go into the pull request and the sync-log entry |
| **After syncing the laptop** | the same, on Windows and in WSL | |

`doctor` exits 0 when healthy, 1 when a problem remains, 2 on a bad invocation; `--check` never writes;
`--json` gives one envelope. Never quote its check count as a fact — it varies by machine. A stale map
fails `doctor_cli` and the Survey's freshness test: regenerate it after the last edit, never before.

## The cloud period (2026-09-28 → 2026-10-16) — `HANDOFF.md` §0

- **The scheduled routine works on `master` directly** and pushes there (`docs/CLOUD_ROUTINE.md`:
  `master` is unprotected and every commit on it is the owner's, so a routine may). An **interactive**
  cloud session can `git push` only to its own working branch: push there and open a pull request into
  `master`, saying what was verified. Never force-push.
- **Record every change in `docs/CLOUD_SYNC_LOG.md`** — commits, and every file and folder added,
  modified, deleted or renamed (`git diff --name-status <base>..HEAD`) — in the same pull request, so
  the local repository on the owner's laptop can be synced later. Use the template in that file.
- **Heavy runs belong to GitHub** (owner, 2026-09-28: "run everything on github"): the multi-OS
  matrix, Miri, `heavy-gates`, the release dry run. The cloud VM is Linux only (Ubuntu 24.04, x86-64,
  4 vCPU, 16 GB) — no Windows, no macOS, no KVM; CI covers those. Run one heavy job at a time, with
  `-j 4`.

## How every change is made

1. **Survey and `doctor` first** (the table above): `survey check` and `doctor --check` at the start,
   then `survey impact <id>` for the blast radius of what you are about to change.
2. **Witness a defect failing before you fix it**, and **falsify every new test** (reintroduce the
   defect, watch it go red). A gate that cannot fail is not a gate.
3. `scripts/clippy.sh -j 4` — `cargo fmt --all -- --check` (since 2026-10-21; run `cargo fmt --all` when it refuses), then
   the workspace's `cargo clippy --workspace --all-targets -- -D warnings` (zero warnings),
   and a stamp of what it passed: the pre-commit hook refuses a commit that stages Rust inputs it has not passed, so run
   it after the LAST `.rs` edit, tests included (on-demand routine run 4) — and the tests —
   `cargo test --workspace --no-fail-fast -j 4`. **Freeze the tree while a suite runs.** Read cargo's
   own exit code, never a pipeline's. **If the laptop cannot run or finish the suite, GitHub runs it** (owner,
   2026-10-19): push the branch to `origin`, dispatch `ci.yml` (`-f jobs=everything`) or `witness.yml` at it, read the run
   to its end, and land only on green — the record names the run (`HANDOFF.md` §11.1).
4. **Regenerate the Survey LAST** — `cargo run -p delulu-survey -- build`, `-- check`, `-- findings`
   (0 errors) — then `cargo run -p delulu -- doctor --check` (all checks must pass). A stale map fails
   `doctor_cli` and the freshness test.
5. **Record:** a `V2_LOG.md` entry (what, why, evidence), `CHANGELOG.md` for anything a user sees, a
   `D-V2-nn` for a decision, `V2_PHASE_STATUS.md`, `REMAINING_WORK.md`, `docs/CLOUD_SYNC_LOG.md`, and
   `HANDOFF.md` §11 for any durable lesson. Every new markdown file needs a row in
   `docs/REPOSITORY_STRUCTURE.md` §5 (a test enforces it).
6. Commit, push, **read the CI run**, record it.

## Running sub-agents — lessons already paid for

- **The models and the effort are the owner's choice (2026-11-12):** *"I will be using different models as Head Chef or
  Sous Chef or Agents for building delululang."* Any current Claude model may be the head chef, a sous-chef or an agent
  (Opus 5.5, Fable 5.2, Sonnet 5.5 and Haiku 5.5 have each been used), at the effort he sets. **Nothing in this
  repository pins a model or an effort:** since 2026-11-12 `.claude/settings.json` sets neither. A routine run's model
  is the routine's setting and its effort the `CLAUDE_CODE_EFFORT_LEVEL` line of its cloud environment
  (`docs/CLOUD_ROUTINE.md`, *Models and effort*). A session reads its own model and effort from the run and names them in
  its records and its commit trailer; it never changes them itself.
- Use an agent only where it adds real, independent value; the owner watches usage. Where he names no model for a
  sous-chef, use **Sonnet 5.5 or Haiku 5.5** (owner, 2026-10-17: *"Claude code cloud routine can run sonnet 5.5 and haiku
  5.5 as sub agents if and whenever needed just like for u claude code local sessions, But it consumes more usage when
  running parallely"*); run them one at a time unless parallel work clearly pays for itself. Name the model an agent
  ACTUALLY ran in every record of it. *(Before 2026-11-12 the head chef was Opus 5.5 at xhigh — the owner, 2026-09-28:
  "run Opus 5.5 at xhigh effort. if needed use sonnet 5.5 (latest) as agents".)*
- **Judge an agent by its logs, never its summary.** Haiku overclaimed; one "microVM TTL defect" was
  the agent's own test mistake; one "dead delegate" was really a stale secret store. Re-run every claim
  against the CURRENT binary before it is used or recorded.
- **Read an agent's "non-blocking notes".** Two of them were real defects (JSON-EXIT-1,
  SANDBOX-CPU-LATE-1).
- **Brief for the evidence of an absence.** "Not found" must come with what was searched — how many
  lines, which range. A log extractor's "no matching lines" (2026-09-28) was a tool that returns only a
  job's last 5,000 lines; asking for its evidence cost a second round that the brief could have saved.
- **The brief forbids writing into the repository**; agents work in a scratch directory outside the
  checkout. One agent wrote into the repo root anyway — check `git status` after every agent.
- **On a usage-limit kill, resume the SAME agent** (its ID, by message) — never respawn; its work is on
  disk. On a session limit, stop agents gracefully and save progress, decisions, pending tasks and
  outputs to the phase's `.md` files.
- **Never save or reproduce an agent's chain-of-thought** — findings and decisions only.
- Run agents on **different operating systems**: Windows found the 8.3-name alias, Linux the alias
  race, and each missed the other's.

## Traps that cost real time

- A security decision made on an **unnormalized spelling** (relative path, `..`, 8.3 short name,
  junction, case, dangling link) is walked past by another spelling of the same thing. Ask: what else
  spells this?
- A lock that is **taken over after a timeout** is a race, not a recovery (AUDIT-LOCK-TAKEOVER-1): a
  slow holder is not a dead one. Use the OS lock.
- **Measure an OS limit, don't trust its name**: Windows' job time limit fires late (SANDBOX-CPU-LATE-1).
- **Miri is ~100× slower:** shrink a test under `cfg!(miri)` only where its size is not the witness;
  ignore under Miri a test whose witness is the wall clock.
- A wall-clock test failing only on CI may be measuring the RUNNER: reproduce by starving it, never by
  lengthening sleeps — and give it a control measured on the same machine (D-V2-47: busy loops on three of
  four CPUs turned `actors_pingpong` red at 1.20x; its control now reports such a runner as busy).
- macOS: unix-socket paths are limited to 104 bytes; a socket answers `EOPNOTSUPP`, not `ENXIO`; its
  clock is microsecond-grained (add a counter to scratch names). Windows: 8.3 names and junctions.
