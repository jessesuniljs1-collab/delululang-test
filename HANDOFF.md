# HANDOFF — DeluluLang

**For:** whoever picks this repository up next, human or AI.
**What this is:** a current briefing — the standing rules, what DeluluLang is, how to work here, and
the project's memory written down. It was rewritten on **2026-09-27** (V2 phase P6) from a 1,200-line
document that had grown a ledger, a feature tour, dated numbers, a problems list and a per-platform
record alongside the briefing. Those sections are kept **verbatim, with their original numbers**, in
[`docs/archive/v1/HANDOFF_HISTORY.md`](docs/archive/v1/HANDOFF_HISTORY.md); the last section here says
where each one went, so a citation of "`HANDOFF.md` §8" still finds its text. Nothing was deleted.
**Brought up to date on 2026-09-28** for the cloud period (§0): the state below, §0 itself, and §11 —
the assistant's memory — which now also travels file by file in
[`docs/assistant-memory/`](docs/assistant-memory/).
**Repository:** on the owner's laptop at `D:\nelan\DeluluLang` — a Rust workspace of 13 crates — and on GitHub, **publicly since
2026-09-17**: `origin` → `https://github.com/jessesuniljs1-collab/delululang-test.git` (§1.1).

## The owner's commission of 2026-10-17 — take DeluluLang public

**What.** On 2026-10-17, back at the laptop, the owner put
[`docs/design/DeluluLang_Autonomous_Development_Prompt.md`](docs/design/DeluluLang_Autonomous_Development_Prompt.md)
in front of the head chef — *"let's cook this for entire world to use. update memory and other files"*. In its own
words: *"You do not need to wait for my review or approval for any outstanding project decisions … Make the decisions
yourself, execute the appropriate work, test it, and document the outcomes"*, and *"Once the required release criteria
have actually passed, you are authorized to proceed with the appropriate public release without waiting for another
approval from me."*

**What it changes.** Every decision this file reserved to the owner is now the head chef's, taken on evidence and
recorded as a `D-V2-nn`: the final public repository and its history (§1.1's four items), `SECURITY.md`'s
`PENDING-PUBLIC` controls, the entrenched files (each edit also in `ENTRENCHED_CHANGE_RECORD.md`), rustfmt and a code of
conduct, the root-issuance default (RW 4.5), RW 4.19 (D23), P8-04's option (c), a review of D-V2-49, D-V2-59 and
D-V2-110 to D-V2-137, licence compliance and the microVM image (D-NE-27, PS-C-05), the scheduled task, versioning and
the release (D-NE-7). Where §1 or §11.1 below reserves one of these to the owner, read this section first.

**What it keeps** — the prompt's own limits, which outrank its autonomy: never invent security contact details, keys,
verification results or compliance claims; preserve the development repository (`delululang-test`), its history and a
recoverable backup — never destroy it to make a clean public one, so §1's never-rewrite-pushed-history rule stands for
it; inspect remotes before any git operation; never distribute a microVM image until its GPL obligations are met;
release only on objective readiness, never because CI is green; record honest blockers; never weaken a test to pass.

**The licence is not open.** The owner decided it on 2026-07-24 — Apache-2.0, `NOTICE`, `TRADEMARK.md` (ruling D27,
§11.1). On 2026-11-27 he withdrew the name policy: `TRADEMARK.md` is deleted, `NOTICE` holds attribution only, and no
file states trademark rights that are not established, since none is registered or applied for (D-V2-239). On 2026-10-17 the head chef wrongly told him it was undecided, and the prompt took that over. What is open is a
binary distribution's compliance (third-party notices) and the GPL microVM image.

**The order** (the prompt's §1–§7): audit the state → **P9-05** → the decisions → the WSL microVM images, the WSL suite
and the VS Code end-to-end test → the scheduled task → the release → an evidence-based final report. Progress:
`docs/DELULULANG_V2/V2_LOG.md` (entries from 2026-10-17), `V2_PHASE_STATUS.md` (row 17, the release program) and
`docs/CLOUD_SYNC_LOG.md`.

**The on-demand routine (D-V2-146).** On 2026-10-17 the owner asked for a new cloud routine he runs *"occasionally
whenever I can't use my laptop"*, paused at the start: `trig_01HFG6usfzmDAPQigiDu9DLq` (Opus 5.5, **`25 */4 * * *` UTC since
2026-11-01** — 01:55, 05:55, 09:55, 13:55, 17:55, 21:55 IST, the owner's times; `5 */6 * * *` from 2026-10-21 — push and
e-mail notifications, created disabled; **paused since 2026-11-01**, the owner: *"Let routine be paused, I will resume it
whenever I want"*; he can still start one run by hand while it stays paused, as he did for runs 17 to 19 on 2026-11-02). It follows `docs/CLOUD_ROUTINE.md` (its *Since 2026-10-17* paragraphs) and
does what a Linux VM can verify; the launch, the WSL microVM images and the Windows VS Code test stay the laptop's. **So
every session — laptop or cloud — starts by fetching `origin`** and reading what came in (`AGENTS.md`, *Read first* 0).

**Readiness, 2026-11-02.** Told that 2.0 was ready to ship, the owner answered: *"Fundamental things that are needed in a
programming language are not in delululang. Still cannot write complete program like in java or python."* A probe
bore him out: 25 of 39 everyday constructs were refused (RW 1.15, 2.33–2.40). The release checklist had measured
quality, security and proof, never an ordinary program. So "objective readiness" now includes writing the programs
users will write (§11.2). Whether the launch waited for the language basics was his choice, asked that day; on
2026-12-22 he said to launch (D-V2-243).

**Commit identity.** From 2026-10-17 this repository commits as
`227307678+jessesuniljs1-collab@users.noreply.github.com` (a repository-local `git config user.email`; account id
227307678, read with `gh api user`), so no new commit carries the owner's personal address.

## Where things stand (2026-09-28)

*(A dated snapshot. For anything after 2026-10-17 read the commission section above, `V2_PHASE_STATUS.md` row 17 and the newest
`docs/CLOUD_SYNC_LOG.md` entry.)*

- **DeluluLang V2 is executing** — the active source of truth is `docs/DELULULANG_V2/` (start at
  `V2_README.md`).
- **Done**, each phase's CI run read green: V2-0 (workspace and documents), P1 (machine-contract truth),
  PS-0 (sandbox truth), PS-A (the process sandbox and its effect channel), P2 (run-time plugin loading),
  P4a (the Agent Skill), P3 (a standard library), PS-B (budgets as authority, the egress proxy, identity,
  break-glass), P4b–e (agent surfaces: `delulu mcp`, schemas, checked edits, Atlas and Survey tooling,
  the usability benchmark), **PS-C** (the microVM: `--isolation microvm` on Linux + KVM under
  Firecracker's jailer — except PS-C-05, a distributed guest image, which is the owner's under
  D-NE-27), **P6** (this file, the README and the Book) and **P5** (distribution: the release workflow,
  whose dry run packages, checks and installs four targets and publishes nothing — only the owner's
  first `v*` tag releases anything, D-NE-7).
- **Done in the cloud period** (the first routine run, 2026-09-28, each CI run read green):
  - **P7, verification depth — complete.** The NIST vectors checked byte-exact (`nist_kat.rs`), six
    `cargo-fuzz` targets under AddressSanitizer, the Miri-slow tests shrunk under `cfg!(miri)`; the
    `miri-slow` run `36381950975` on `60ad875` green on all three crates, closing REMAINING_WORK 5.6
    (its predecessor `36368020490` had found AUDIT-LOCK-TAKEOVER-1); and RW 5.2/5.3 —
    `DELULU_CORE.md` v0.3, progress-or-fault and the higher-order primitive, an entrenched edit under the
    owner's delegation (D-V2-49, flagged for his review).
  - **PS-D, external launchers and the attestation seam.** PS-D-01 is done:
    `--sandbox --sandbox-backend external:CMD`, level 3, measured by nobody and reported so (D-V2-46).
    **PS-D-02 is built** (2026-09-28, the first cloud routine run, D-V2-48): `--require-attestation HEX`
    at L3, `delulu sandbox attest` as the software attester. **PS-D is complete** — `982e3a6`'s push
    run `36395256154` green on every job.
- **Studied on the laptop the same evening — NVIDIA OpenShell** (the open runtime of NVIDIA's Open Agent
  Safety Platform, launched 2026-09-28), on the owner's commission *"studied and incorporated not just as
  copy but as real engineering"*: `docs/DELULULANG_V2/V2_OPENSHELL_STUDY.md` — the two designs side by
  side, what DeluluLang takes and why, what it does not. It added **PS-E** (the boundary, confirmed),
  **P8-04** (an out-of-band monitor, the shape of NVIDIA's Sentry) and **P9** (authority at the
  boundary); D-V2-52 to D-V2-55. Nothing of OpenShell is copied into the repository.
- **Begun in the cloud (routine run 2, 2026-09-28 night): PS-E-01's first step** (D-V2-56). Building it
  found the host's FIRST channel frame was the program itself, so a guest that never confined itself had
  already received it (witnessed red on `78d9ca3`). Now `delulu-sandbox-channel/3`: the host opens with a
  per-run generation and no program, the guest confirms its boundary, and `boundary.rs`'s `Confirmed` is
  the only way the program is sent; and every run reports its boundary's five properties (D-V2-57 —
  macOS's gaps visible: reads open, no memory ceiling, no death signal). The CI workflows moved to their
  Node-24 action majors and `ubuntu-24.04`. A red-team sous-chef found seven defects around the new
  guarantee (which held); all verified and fixed the same run (D-V2-58) but F7 (RW 4.31). And, on CI's
  measured properties, `hostile-agent` now requires all five (D-V2-59 — flagged for the owner).
- **Routine run 3 (2026-09-29):** `witness.yml` (one test on one runner, by hand) and
  `scripts/check-other-os.sh` (clippy for macOS and Windows from Linux), so a CI-only defect is witnessed red on a branch
  before its fix reaches `master`; with them **PS-E-02 on macOS** — a guest computing when its host was
  killed lived on until its CPU ceiling (red on a runner); a watcher OUTSIDE the guest now ends it and the
  external launcher (D-V2-60).
- **PS-E-03 begun (routine run 3, D-V2-61):** an escaped-guest harness found H1, H2 and H3 all real — an
  escaped Linux guest could open sockets (and connect to the operator's own), read other processes'
  `environ`, make io_uring/memfd/userfaultfd/pidfd calls and a user namespace — plus H7, the operator's
  terminal; all closed, each with a mutant. H4 too: a serving host is non-dumpable (D-V2-62). And H8, new:
  an escaped guest typed into the operator's terminal with `TIOCSTI` — refused now (D-V2-63); H9, new: it
  could signal the operator's processes — now only itself (D-V2-64); H10, new: or change their limits,
  priority, CPUs and scheduling — refused (D-V2-65). H5: below ABI 3 the report claimed writes denied —
  exact now (D-V2-66).
- **PS-E complete (routine run 12, D-V2-93)** — `contained` requires egress, resource and host-loss confinement (D-V2-92),
  with three residuals kept open: E-03's H6, macOS's launcher window, macOS's reads. **Next: P8** (P8-01 first), then P9.
- **P8-01 complete (routine run 13, D-V2-95)** — a control program runs in a guest, at L1 and L2: the host performs its actuator commands and
  sensor reads by the interpreter's own body against the run's device broker; the broker starts at the guest's first request after its
  program. P8-02 (a signed Verified driver, D-V2-96/97 — RW 4.7 closed) and P8-03 (the simulator as a device process,
  D-V2-98) complete (routine run 14).
- **P8-04 in progress (routine run 15, 2026-10-09):** step 1 MEASURED before building on it — an envelope's refusal was
  not in the audit chain (AUDIT-REFUSAL-1, fixed, D-V2-100) and the chain's seq was not unique (AUDIT-SEQ-1, fixed,
  D-V2-102); step 3 (b) built — `delulu monitor watch` quarantines a run under its node and the revocation's record says
  why (D-V2-101); HTTP-SCHEME-1 fixed on the way. **Routine run 16 (2026-10-10):** ACTOR-CUSTODY-1 closed — an actor's
  effects answer to the run's custody and brokers (D-V2-103); PLUGIN-CUSTODY-1 the same — a plugin export runs under the
  host's custody and devices, and plugins are callable under the daemon at last (D-V2-104); RW 4.48 and AUDIT-DAY-1 closed
  (D-V2-105); RW 4.51 (a plugin's node revoked when its run ends). **Routine run 17 (2026-10-10):** P8-04 step 5 — a dead
  monitor quarantines: the broker holds a dead-man for its node (D-V2-106); CLOSURE-SCOPE-1 found by its red-team pass and
  closed (D-V2-107), RW 4.56 (D-V2-108 — a plugin node's revoke reaches its running export's next use) and RW 4.58 for
  revocations and mints (D-V2-109 — a lost audit record is never answered as success). **Routine run 18 (2026-10-11):** RW 4.59
  closed — a guest's devices start at its first request, so its own check of the program no longer costs it its first heartbeat
  (D-V2-110); and RW 4.58's rest for device refusals and adoptions, with one wait for the audit chain per daemon request
  (D-V2-111); and RW 4.46 — a refused fetch is a `deny` in the chain citing its `allow` (D-V2-112) — and with it P8-04's
  `special-use` rule (D-V2-113). Its red-team pass broke two of those fixes within the hour (F1/F2, F3 — fixed the same run) and
  found **RW 4.61** (guard operations answer success with no record — reproduced; the bypass closed the same run, D-V2-114).
  **Routine run 19 (2026-10-12):** the cloud period's closing entry begun in `docs/CLOUD_SYNC_LOG.md` (kept current by every run
  until 2026-10-16); RW 4.61 closed — twelve daemon operations whose record was lost, four of them beyond the red team's list: a
  loosening undone, a claim withdrawn, a tightening in force and said (D-V2-115); and P8-04's `break-glass` rule — a lease run
  records its break-glass use on its own node, and `monitor watch --rule break-glass` fires on it (D-V2-116): every step of
  P8-04 is built, and **P8 is complete as far as software reaches** — `44d3cdb`'s push run `38278927092` read green (residuals
  named in D-V2-116); P9-01's build order read against the code (`docs/DELULULANG_V2/V2_P9_DESIGN.md`).
  **Next: P9** (P9-01 `authority --within` first), beside RW 4.57 and 4.53 (with the pass's F4 and F6); RW 4.60 closed the same run (D-V2-117).
  **Routine run 20 (2026-10-12): P9-01 built** — `delulu authority FILE --within BOUNDARY` answers within, exceeds, unsupported or
  inconclusive, each request named with the call that makes it, each decided by the runtime's own mint (D-V2-118); and
  **SECRET-HIDDEN-1** closed beside it (a secret read under a computed name was missing from `--grants`); and **P9-02's first
  slice** — `delulu grants diff OLD NEW` names what a change of grant set adds, by category (D-V2-119) — and its lease nodes
  (D-V2-120): **P9-02 built** (`secret_reach_expansion` waits for P9-04); P9-03 read against the code — its premise measured false
  for DL0703 — and its step 1 built (D-V2-121).
  **Routine run 21 (2026-10-13):** P9-03 step 1b — a sandboxed run's report records the HOST's refusal at the call the guest's
  request named, the ordinary run's code, message and span (D-V2-122); and step 2 — `delulu grants propose REPORT`, the
  narrowest grant for the refused call, read from the report and the program's source: that call's own requirement, through
  every minting call (D-V2-123); and `authority DIR --within` and `grants propose` for a package directory (D-V2-124).
  `master` went red once (`4635a43`, two witnesses that measured more than their subject) and was fixed the same run.
  **Routine run 22 (2026-10-13): P9-03 step 3** — a proposal is filed with the broker against the refused run's node, listed
  with what an approval would mint, approved as a delegation under the APPROVER's own node of the node's authority joined
  with the ask (a proposer's own approval DL0802; the proposer's node never changed; a re-run under the new lease), or
  rejected with a reason the agent reads (D-V2-125).
  And **P9-03 step 4** the same run — `delulu grants auto-approve --parent g_B`: the operator's standing delegation is a node,
  approving every pending proposal whose mint it bounds and never guarded authority (D-V2-126): **P9-03 complete**.
  **Routine run 23 (2026-10-14): P9-04 step (a)** — `Cap[Http].get_with(url, headers: Map[Str, Str])`, a request with
  headers: judged by the egress client before anything is resolved (RFC 9110 tokens, no line break in a value, no name in two
  cases, bounds, never `Host` or the other headers the client owns) and sent only to the URL's own origin; each hop records the
  header names, never a value; a `Map` crosses the sandbox channel; `PRIM_TABLE_VERSION` 6 (D-V2-128). The conformance anchor
  is the period's second entrenched edit (`ENTRENCHED_CHANGE_RECORD.md`). The same run: RW 4.62 and RW 4.64 — a refused
  operation is in the trace after its dispatch, identically on both engines (D-V2-129); the DIR verify timing witness bounded
  against a control timed on the same machine (D-V2-130, after a runner-measuring red); rustls 0.23.46 (RUSTSEC-2026-0346–0349).
  **Routine run 24 (2026-10-14): P9-04 steps (b) and (c), as one slice** — `Cap[Http].get_with_secret(url, headers, header,
  secret)` sends a `Secret[Str]` as one header's value (no `Declassify`: the program never reads it) only to the AUDIENCE its
  grant names, `secret:NAME@HOST[:PORT][,…]=VALUE`: refused before anything is resolved outside it, and judged again on every
  hop that would carry it; a secret granted with no audience is sent nowhere; each hop records the secret's name, never its
  bytes; `grants diff` reports `secret_reach_expansion` between grant files (D-V2-131, `PRIM_TABLE_VERSION` 7, the period's
  third entrenched edit). A daemon or leased run refuses (DL0904) until the broker holds the audience.
  **Routine run 25 (2026-10-15): P9-04 step (d)'s first half** — the broker's `secret_to` dimension: a node's secret carries
  its audience (`NAME@host:port` pairs, inclusion, a pair only beside its name), `grants delegate --secret-to`, a daemon run's
  node keeping its grant line's audience, `grants diff` between nodes (`secret_reach_expansion`); the Z3 model 34 obligations
  (D-V2-133); and **its second half** — the broker SENDS a secret for a daemon or leased run, for the one origin its node
  names, after the request is judged without the bytes; Guard-gated on the pair (`declassify:NAME@host:port`), recorded as
  `send`, a lost record handing over nothing (D-V2-134). And **step (e)**: `authority --json`'s `secret_destinations` — where a program sends each secret, as far as its source shows,
  never guessed (D-V2-135). **P9-04 complete. Next: P9-05** (method-and-path network scopes).
- **Before PS-E closed, its open items were:** E-03's H6 (macOS and Windows under the escaped-guest harness) and a red-team
  pass on the filter; E-01's `contained` set (attesters' claims as properties were built by routine run 11, D-V2-87; a
  macOS guest's memory ceiling — the host's sampler — by routine run 12, D-V2-90, so macOS's reads are its one gap); E-04's
  macOS `fexecve` (its attestation binding — a v2 statement naming the launcher its attester measured — routine run 11,
  D-V2-89). E-02, E-05 ((a) routine run
  8, D-V2-82; (b) routine runs 9–10, D-V2-83, D-V2-85 — the guest inside a real OpenShell sandbox) and E-06 (routine run
  7, D-V2-78, D-V2-80) are complete. Then **P8** (P8-01 the
  control program in a guest, P8-02 the Verified-class adapter, P8-03 a reference transport, P8-04),
  then **P9**. A real device stays environment-blocked. ADAPTER-SPELL-1 (the subprocess driver verified
  as one file and started as another) was found and fixed while sizing P8.
- **Last pushed from the laptop:** `Cloud handoff (7)` — the laptop synced with the first routine run's
  13 commits (`5798c01..1525a87`, a fast-forward; the Survey matched the tree, 0 errors, `doctor` 29/29
  on Windows), and the OpenShell study. Earlier, CI on `608bea0` was green on every job — 1,967 tests
  passed on Windows, 1,985 on Linux, 1,975 on macOS, 0 failed.
- **Resume from `docs/DELULULANG_V2/V2_PHASE_STATUS.md`, then the newest entry in
  `docs/DELULULANG_V2/V2_LOG.md`, then `docs/CLOUD_SYNC_LOG.md`.** Decisions taken under the owner's
  delegation are `V2_DECISION_LOG.md` (`D-V2-nn`).
- **What is open**, everywhere: `docs/REMAINING_WORK.md`. **What only the owner can decide:**
  `V2_DECISION_LOG.md`, *Owner decisions carried from V1, still open*; the owner-reserved list in
  `AGENTS.md`; and §1.1's gate for the final public repository.

> **Status: PRODUCTION READY WITH DOCUMENTED DEPLOYMENT REQUIREMENTS** — Windows and Linux, in the
> Tier-2 deployment of `docs/DEPLOYMENT.md` (the 2026-08-10 campaign's verdict). macOS is verified by CI
> but not covered by the verdict: the Tier-2 cross-account boundary was tested with a real second UID on
> Linux only. The verdict is about containment and deployment. It says nothing about the everyday language,
> which on 2026-11-02 still lacked basics a Java or Python programmer reaches for (RW 1.15, 2.33–2.40).

Read §1 and §2 before touching anything. The rest is reference.

> ### If you are Claude Code, read this first
>
> **On the owner's laptop**, assistant memory for this project lives at
> `C:\Users\jesse\.claude\projects\D--nelan-DeluluLang\memory\`, keyed by project path, and a session
> opened at `D:\nelan\DeluluLang` loads its `MEMORY.md` automatically. It lives **outside the
> repository**: it does not travel with a clone and is not shared with another account or machine.
>
> **In a cloud session there is no memory directory at all** — Claude Code's auto memory is
> machine-local. Two copies travel with the repository instead: **§11 of this file** (the durable
> content, organised by purpose, and the authority if anything disagrees) and
> **[`docs/assistant-memory/`](docs/assistant-memory/)** (the memory directory itself, file by file,
> snapshotted on 2026-09-28 and sanitized for a public repository — read its `MEMORY.md` index at the
> start of a session). `CLAUDE.md`, which imports `AGENTS.md`, is loaded into every session; this file
> is not — read §0, §1 and §11.

---

## 0. The cloud period — 2026-09-28 to 2026-10-16

**What.** The owner needs the laptop for other work until **2026-10-16**. DeluluLang is developed from
**Claude Code cloud sessions** (claude.ai/code, the Claude app, or `claude --cloud`) on the GitHub
repository, which is already connected to Claude; the laptop's checkout is synced afterwards (owner,
2026-09-28).

**How a cloud session differs from the laptop** (Claude Code's documentation, read 2026-09-28 —
*Use Claude Code in the cloud*, *Configure cloud environments*, *How Claude remembers your project*):

| | The laptop | A cloud session |
|---|---|---|
| Machine | Windows 11, and WSL2 Ubuntu 20.04 with KVM | a fresh Ubuntu 24.04 x86-64 VM: 4 vCPUs, 16 GB, 30 GB of disk |
| Tools | Rust 1.96.1, Python, WSL, the microVM lab (§11.3) | Rust, Python 3, GCC/Clang, Docker and `gh` pre-installed; `rust-toolchain.toml` installs 1.96.1 on the first `cargo` call (crates.io and `static.rust-lang.org` are on the default Trusted network list) |
| Pushing | to `master` directly | **only to the session's own branch** → a pull request into `master`, which the owner merges; CI runs on pull requests |
| Memory | auto memory, loaded every session | none — §11 and `docs/assistant-memory/` |
| Other operating systems | native Windows; macOS through CI | all through CI |
| KVM and the microVM | the WSL2 lab | none documented — CI's `microvm` job |
| Agent-pass folders | `D:\nelan\DeluluLang\local\agent-transcripts\` (gitignored) | nothing persists outside the repository — record verified results in `V2_LOG.md` |

**Rules for the cloud period** — §1 still holds in full; these are added to it:

1. **Record every change in [`docs/CLOUD_SYNC_LOG.md`](docs/CLOUD_SYNC_LOG.md)**, in the same pull
   request: commits, and every file and folder added, modified, deleted or renamed — the owner's
   instruction, *"keep a record of files and folders changed, to be synced with the local repo later."*
   The file has the template and the sync procedure.
2. **Pushing.** The scheduled routine works on `master` and pushes there (`docs/CLOUD_ROUTINE.md`); an
   interactive cloud session pushes only its own branch and opens a pull request into `master`. Never
   force-push, delete no branch, and say what was verified and which CI runs were read.
3. **Heavy runs go to GitHub** (owner, 2026-09-28: *"run everything on github"*): the three-OS matrix,
   Miri and `miri-slow`, `heavy-gates`, the release dry run, `channel-measure`,
   `host-capability-probe` — `gh workflow run ci.yml --ref <branch> -f jobs=…`. In the VM, run the
   suite alone with `-j 4`.
4. **Durable facts go into §11** and, in the same format, into `docs/assistant-memory/` — there is no
   memory directory to write to.
5. **The owner's delegation (2026-09-28, later that day):** *"I want the development of delululang to be continued in my absentia. No need to wait for any of my input, Claude u can take better decisions than me on delululang. Run verification loops and loop engineering."*
   Every DeluluLang decision is the head chef's until he is back. At noon he widened it while creating
   the routine: *"create it. I want opus 5.5 at xhigh effort. run verification loops. routine should be set for every 5hr till oct 16 … Can start PS-D-02. Tell to finish all the phases and verify. Set up loop engineering. any file or folder is allowed to modified or created or even deleted. If every phase is built continue improving and verifying delululang the lang of the future."* So **any file or folder may be created, modified or deleted** —
   entrenched files included, each edit recorded in `ENTRENCHED_CHANGE_RECORD.md` — **except four
   things that stay his**: the final public repository, the licence, D-NE-7 (no tag, no release) and
   D-NE-27. His morning stop before PS-D-02 is superseded. The engine is a **Claude Code routine** — a
   saved prompt that runs as a cloud session every few hours with the laptop off — and every run follows
   **[`docs/CLOUD_ROUTINE.md`](docs/CLOUD_ROUTINE.md)**: orient, check health, verify the previous run,
   choose one piece of work, build it through the inner loop, close it, watch CI, record.
6. **Run and check everything with the Survey and `doctor`** (owner, 2026-09-28): `survey check` and
   `doctor --check` at the start of every session; `survey impact`/`affected-by`/`query` before every
   change; `survey build`, `check`, `findings` (0 errors) and `doctor --check` after the last edit and
   before every commit and pull request — and their results in the pull request and the sync-log entry.
   `survey diff <base>` lists a branch's changed paths for that entry. The full table is in `AGENTS.md`;
   §4 of this file explains the Survey.

**What the laptop holds that the cloud does not** — check or redo after the sync: the WSL2 KVM lab and
its guest images (§11.3); the agent-pass folders (§11.3; their verified results are in `V2_LOG.md`);
`.claude/worktrees/` (a stale 2026-07-18 copy — never delete it without asking); the auto-memory
directory itself.

**Syncing back** is written out in `docs/CLOUD_SYNC_LOG.md`, *Syncing the laptop afterwards*: a clean
laptop tree, a fast-forward pull, the CRLF check, the Survey and `doctor`, the suite on Windows and in
WSL, each entry's "redo on the laptop" items, and the memory carried back by hand.

**PS-D-02 — built on 2026-09-28 by the first cloud routine run (D-V2-48).** The design it was built
from, kept because D-V2-48 records where the build departed from it (the reference attester became the
verb `delulu sandbox attest --key SEEDFILE --attester NAME …`, beside `sandbox ticket`, rather than a new
top-level command; and `delulu` now reads nothing after a bare `--`):

1. The seam verifies a **statement**, not a platform. An attestation document is
   `{"format":"delulu-attestation-v1","statement":{"nonce","attester","guarantees":[…]},"signature"}` —
   ed25519 over `"delulu-attestation-v1\n"` followed by the statement's canonical JSON. Whoever signs
   it — a verifier service that checked a hardware quote, a CI system that built the launcher's image,
   an operator — is the attester, and its word is exactly as good as its key's custody. DeluluLang
   checks the signature against a key the **operator pinned** and the nonce it chose for this run,
   nothing else. (`ed25519-dalek` is already in `delulu-runtime`; `delulu keygen` already mints seeds.)
2. The nonce is fresh per run (32 bytes of OS randomness), given to the launcher as
   `DELULU_ATTEST_NONCE`; the launcher writes the document, atomically (temporary file, then rename),
   to the path in `DELULU_ATTEST_OUT`, inside the host's per-run directory. A replayed document fails on
   the nonce.
3. `delulu run … --sandbox-backend external:CMD --require-attestation HEX` reads and checks it after the
   launcher starts and **before the host sends the program** — so on refusal the program never ran and
   no effect was performed under the grants or a lease. At L3 only: L1 and L2 are measured, and the flag
   there is exit 2.
4. The report gains `sandbox.attestation = {attester, guarantees, verified}` — the attester's claims,
   labelled as the attester's, beside `host_guarantees` (still empty) and never merged into them. The
   level stays 3; L4 `attested` waits for a hardware attester.
5. A reference attester, `delulu attest launch --key NAME --guarantee TEXT … -- COMMAND…`, signs the
   statement with a `keygen` seed and runs the command with the channel on its standard input and
   output. It is a **software** attester — it says what its key's holder says — and the tests' fake one.
6. A lease-level constraint ("this node may only be used attested") is **not** part of it: it changes
   the authority model, which is RFC territory and the owner's governance.

**PS-E, P8-04 and P9 — designed on 2026-09-28 (evening) from the study of NVIDIA OpenShell.** The owner
paused the routine, had the laptop synced with the first run's commits, commissioned the study, and had
the routine resumed afterwards. `docs/DELULULANG_V2/V2_OPENSHELL_STUDY.md` is the record: what was read
(57 documentation pages, the seven architecture diagrams from their sources, the repository at
`36b0386`), the two designs side by side, and each slice's design, witness and falsifier. The routine's
order (`docs/CLOUD_ROUTINE.md` step 4) is now **PS-E → P8 (with P8-04) → P9**. Its §4.3 items are
hypotheses until an escaped-guest witness is red; its terms (D-V2-52) — nothing of OpenShell copied,
none of its crates a dependency — bind every run.

---

## 1. Standing rules — these are not suggestions

| Rule | Why |
| --- | --- |
| **Push only to the testing remote — nowhere else.** `origin` is `github.com/jessesuniljs1-collab/delululang-test`, **public since 2026-09-17** (private from 2026-09-14). No other remote, and never rewrite history that has been pushed. **Push every commit there as soon as it is made**, so the local repository and GitHub stay in sync — no need to ask first (owner's standing permission, 2026-09-17). **In a cloud session (§0), `git push` reaches only the session's own branch: push there, open a pull request into `master`, and the owner merges.** | Owner's instruction, 2026-09-14, replacing the *"NEVER push to GitHub"* that held from the first commit (and is why CI never ran before then). The remote exists for **testing on macOS and other operating systems** (CI) and for **editing from the cloud**, and the owner made it public on 2026-09-17. **The project's final public repository will be a different one, a step the owner takes personally** — do not create one or push to one. Pushed history stays as it is because the documents cite commit hashes throughout. See §1.1. |
| **The final public repository is gated on the owner's decisions — remind him first, then wait.** **Since 2026-10-17 these decisions are delegated to the head chef** (the owner's commission, at the top of this file): resolve each §1.1 item with a recorded `D-V2-nn`, then act. Before it is created, added as a remote, or pushed to, put the items in §1.1 *Before the final public repository* in front of the owner, with the suggestions recorded there, and get his decision on each. Nothing is pushed there until every one is decided. | Owner's instruction, 2026-09-17: *"before moving to real public repo later remind to make changes to these and remind me that time before even push happens. Do not push to new real repo (future) unless my decision on these are given."* The items are already visible in the public testing repository; the final one is the chance to leave them behind. |
| **Never auto-decide the licence.** | **Delegated 2026-10-17** (the commission at the top of this file): a change is now the head chef's, as a recorded decision that serves the owner's intent of 2026-07-24 (§11.1). Before that: owner-reserved. The decision itself is made: Apache-2.0 for the code, `NOTICE`, and `TRADEMARK.md` for the name, under ruling **D27** (§8, §11.1); on 2026-11-27 the owner withdrew the name policy, and `NOTICE` became attribution only (**D-V2-239**). Any *change* to it is the owner's — present options and wait. (This row said "recommended and staged, not decided" until 2026-09-25, contradicting §8 and §11.1 of this same file.) |
| **Harden, never redefine, Authority and Guard.** | You may close holes in them. You may not change what they *mean* without the owner. |
| **Latest owner instruction beats older scheduled work.** | If a timer, a plan, or this document conflicts with what the owner just said, the owner wins. |
| **Never claim execution that did not happen.** | "Prepared" and "green" are different words and this project keeps them different. See §8. |
| **Do not fabricate evidence, and never delete a failed experiment.** | Failed runs are recorded, not tidied away. |
| **A third-party tool's name — *graph* and *ify* written as one word — appears nowhere in the repository or product surfaces, this line included (reworded 2026-10-17, D-V2-152).** | Owner ruling. (The `dcg` credit in the Guard docs stands and is unrelated.) |
| **Regenerate the Survey after any change, before running the suite.** | `cargo run -p delulu-survey -- build`. A test enforces freshness; see §4. |
| **Run `delulu doctor` — it is the one command that answers "is this healthy?"** | Three sections: **environment** (install, state directory, audit chain), **security posture** (root-issuance mode, anchor-key custody, whether the filesystem can enforce owner-only permissions, and whether the RUNNING broker agrees with the policy on disk), and **repository** (the map's freshness and integrity). Exit 0 healthy, **1 when a problem remains**, 2 on a bad invocation. `--check` never writes; `--json` emits one envelope. Run it **on the deployment host, as the account your agents use** — see §11.4 and `docs/DEPLOYMENT.md`. |

### 1.1 The testing remote (since 2026-09-14; public since 2026-09-17)

| | |
| --- | --- |
| **Where** | `origin` → `https://github.com/jessesuniljs1-collab/delululang-test.git`. **Public since 2026-09-17**, when the owner changed its visibility; private from its first push on 2026-09-14 until then. It is a testing repository: the project's final public repository will be a different one. |
| **Why** | In the owner's words: for testing DeluluLang *"in mac os and other os"*, and for *"editing and working on delululang from the cloud"*. It is not a distribution channel: releases go to `DeluluLang` (D-V2-243). |
| **What was pushed** | `master` (the GitHub default branch; local `master` tracks `origin/master`), `rc/1.0.0-drill` (DRILL-001's one unmerged commit, kept as a record) and the annotated tag `v1.0.0` (`198bf44`). The branch stays `master`, the name this history has always used, rather than GitHub's suggested `main`; `ci.yml` triggers on both. |
| **What it switched on** | `.github/workflows/ci.yml` — the three-OS matrix **including `macos-latest`**, arm64, clippy, Miri, the editor build, `cargo deny` and the formal models — on every push to `master` and on pull requests; **by hand** from Actions → CI → *Run workflow*, whose `jobs` choice runs `everything` by default, or just `heavy` (`heavy-gates` and `miri-slow`, the two jobs no push runs), or one of those two; and **nightly at 03:00 UTC, every job, unless the repository variable `NIGHTLY` is `off`** (see *What it costs*). **Activated is not executed**, and the first run's result is read and recorded in `docs/design/CROSS_PLATFORM_VERIFICATION.md` §9. |
| **What it costs** | **Nothing, since 2026-09-17.** GitHub documents its standard hosted runners as *free and unlimited on public repositories*. While the repository was private (2026-09-14 to 2026-09-17) its minutes came out of the account's quota, with macOS and Windows billed at higher rates than Linux, so three things were rationed: the nightly schedule was **opt-in** (it ran only where the repository variable `NIGHTLY` was `on`), the manual button defaulted to the two heavy jobs, and docs-only commits said `[skip ci]`. On 2026-09-17 the owner asked for the restrictions kept for cost to be reconsidered, and all three were lifted: the nightly runs every job unless `NIGHTLY` is `off` (Settings → Secrets and variables → Actions → Variables) — kept as an off-switch for a private copy, which would pay again — the button defaults to `everything`, and every push runs CI. Two things remain true: a nightly run re-tests the newest commit on `master` whether or not anything changed, and GitHub disables a public repository's scheduled workflows after 60 days without activity. |
| **Public since 2026-09-17** | The owner made the repository public. For CI that changes two things, both from GitHub's documentation: runners are free and unlimited, and they are larger — **4 CPUs and 16 GB** for Linux x64, Linux arm64 and Windows (2 CPUs and 8 GB on a private repository); macOS stays at 3 (M1) and 7 GB. The second has a consequence nobody has measured yet: `actors_pingpong`'s speedup criterion (at least 1.5× at 4 workers) is asserted only where 4 hardware threads exist, so it has never been asserted on a CI runner, and from the next run it will be on Linux x64, Linux arm64 and Windows. On the development machine, pinned to 4 or 8 of its 16 logical CPUs, it measured 0.65–1.14× (unpinned it passes, at 2.16×). A pinned laptop is not a faithful 4-CPU runner, so the next run is the real measurement — and it may fail there. Recorded before that run in `docs/design/CROSS_PLATFORM_VERIFICATION.md` §9. **It did not fail:** run 6 passed it on all three 4-CPU runners, so the prediction was wrong, and it stays recorded as wrong. |

The CI runs that followed the first push — the first six, each read and recorded — are in
`docs/archive/v1/HANDOFF_HISTORY.md` (§1.1's run rows) and, run by run, in
`docs/design/CROSS_PLATFORM_VERIFICATION.md` §9; every V2 run is in `docs/DELULULANG_V2/V2_LOG.md`.

**The destination exists (found 2026-10-17):** `github.com/jessesuniljs1-collab/DeluluLang`, created by the owner on
2026-07-03, public, **empty** (no commit; default branch `main`). Under the owner's commission of 2026-10-17 it is the
project's public home: the four items below are decided by the head chef (D-V2-144 and the release record), and it
receives a fresh history — never this one.

**Before the final public repository — a gate, not a to-do list.** This testing repository has been
public since 2026-09-17, so everything below is already visible here. **Before the final public
repository is created, added as a remote, or pushed to, put this list and the suggestions after it in
front of the owner, and wait for his decision on each item. Nothing is pushed there until all of them
are decided** (owner's instruction, 2026-09-17; §1). The list:

1. **The word §1 bans is in the history.** Commit `0a58451` (2026-07-14) put it, with the tool's
   address, into `docs/design/SURFACE_ATLAS_PALETTE_ADDENDUM.md` and into its own commit message.
   `f4ffd01` anonymised the document but not the history, and §1 and §11.1 spell the word in stating
   the rule. This testing repository holds that history, because the push carried all of it, and
   since 2026-09-17 it is public. For the final public repository the choices are a fresh history, a
   rewrite (which changes every hash from `0a58451` onward — and these documents cite hashes
   throughout), or accepting it.
2. **Every commit records its author's e-mail address**, which this testing repository has shown
   publicly since 2026-09-17.
3. **`.github/CODEOWNERS` names a deliberate placeholder**, `@PENDING-PUBLIC-project-lead`. GitHub
   reports it as an unknown owner until it is replaced at public launch, as the file's own header
   says.
4. **The `SECURITY.md` controls marked `PENDING-PUBLIC`** — the disclosure address and its PGP key,
   branch protection, signed commits, SLSA L3 and the Scorecard floor — are written for the final
   public repository (`docs/REMAINING_WORK.md` 7.8). For the testing repository the owner decided on
   2026-09-17: `SECURITY.md` §1 now routes reports through GitHub's private vulnerability reporting,
   switched on that day together with secret scanning and push protection (approval record:
   `docs/design/ENTRENCHED_CHANGE_RECORD.md`).

**Suggested on 2026-09-17 — not decided, and not to be acted on without the owner.** He asked for no
change to these yet, only for this reminder:

| Item | This testing repository | The final public repository |
|---|---|---|
| 1. The banned word | **Done 2026-10-17 (D-V2-152):** the two rule lines reworded so they do not spell it; the old commits stay in this history | Start from a fresh history |
| 2. The author e-mail | New commits use GitHub's private no-reply address. Change git's `user.email` **before** switching on GitHub's *Block command line pushes that expose my email*, or pushes are refused | A fresh history, authored with the no-reply address |
| 3. The CODEOWNERS placeholder | **Done 2026-10-17 (D-V2-154):** `@jessesuniljs1-collab` | Replace it with the owner's real handle, and update `governance.rs::pending_public_controls_are_still_marked_as_pending`, which requires the placeholder today |
| 4. The `PENDING-PUBLIC` controls | They stay pending; the testing repository has the interim reporting channel above. **2026-10-17 (D-V2-153):** on the public repository private vulnerability reporting, secret scanning, push protection and Dependabot alerts are ON (read back); releases go there, development does not (D-V2-243) | Decide which to switch on at launch: the `security@` address and its PGP key, branch protection, signed commits, SLSA L3, the Scorecard floor |

Rewriting *this* repository's history would remove items 1 and 2 from it, and is not recommended: it
changes every commit hash from July onward, and these documents cite hashes throughout.

---

## 2. What DeluluLang is, in one page

A statically typed language whose central claim is: **a program can do nothing except what it was
explicitly handed.** Not "nothing dangerous" — nothing.

```delulu
module hello

fn main(root: Root) ! {Write} {
    let out = root.console()
    out.println("Hello, Delulu")
}
```

Three ideas carry everything else:

1. **Effects are in the type.** `! {Write}` is the *effect row* — the compiler's record of what this
   function may do. Omit it and the function is `!{}`, **proved** pure, not promised pure. A function
   that performs an effect its row does not declare is a compile error (`DL0501`).
2. **Capabilities are values.** `Cap[Console]`, `Cap[FsRead]`, `Cap[Net]` are ordinary parameters.
   Delete `root` from `main`'s signature and nothing below it can reach the console, however much it
   asks. There is no ambient authority anywhere.
3. **Authority is computed, not declared.** `delulu authority <file|package>` answers "what can this
   program do to my machine?" from the code itself, transitively, before you run it. Running requires
   handing the right over on the command line: `delulu run app --grant console`. Leave it off and you
   get `DL0703`, by design.

Everything else in the project — the broker, the Guard, plugins, the atlas, the registry — exists to
extend those three ideas to things larger than one file: to processes, to packages, to fleets, and to
agents acting on your behalf.

**What V2 has added so far** (2026-09-17 onwards, `docs/DELULULANG_V2/`): a program can run as a
**guest that holds no authority of its own** — every effect it asks for is performed by the host, under
the same checks — in a jailed process (`--sandbox`, on all three systems) or in **its own kernel under
Firecracker** (`--isolation microvm`, Linux with KVM), each run reporting the level it actually got;
every run is **budgeted**, and a budget is an authority dimension a delegation can only narrow;
`http.get` fetches over verified HTTPS through one host-side client; a program **loads plugins at run
time**; the standard library has real collections; and agents get a **machine surface** — `delulu mcp`,
closed JSON Schemas, `toolchain --json`, checked edits, the Atlas's authority chain.

**Who it is for:** developers, and equally **AI agents, LLMs, robots and physical AI**. That is why
every command has a `--json` envelope, why the language server is a first-class surface, and why
`delulu.authority` is answerable over the wire without shelling out.

---

## 4. The Survey — use it, and the difference from the Atlas

**These are two different tools and confusing them wastes an afternoon.**

| | **Survey** (`delulu-survey`) | **Atlas** (`delulu-atlas`) |
| --- | --- | --- |
| Maps | **this repository** — crates, modules, docs, diagnostic codes, rulings | **a DeluluLang program** you wrote |
| Answers | "what breaks if I change this file?" | "what can this program do, and why?" |
| Built from | the tree, by a scan; every edge cites a `file:line` | the compiler's own facts about your code |
| Lives in | `docs/survey/` (committed, freshness-tested) | generated on demand |
| You run | `cargo run -p delulu-survey -- <verb>` | `delulu atlas <file\|package>` |

### Use the Survey before you change anything

```
cargo run -p delulu-survey -- impact <id>       # everything that breaks if this changes
cargo run -p delulu-survey -- affected-by <id>  # everything this rests on
cargo run -p delulu-survey -- rdeps <id>        # what points at it — ONE hop
cargo run -p delulu-survey -- path <a> <b>      # how one reaches the other, hop by hop
cargo run -p delulu-survey -- diff <rev>        # what a CHANGE breaks: changed files → nodes → impact union
cargo run -p delulu-survey -- query <id>        # a node, and both directions
cargo run -p delulu-survey -- findings          # the discrepancy list
```

IDs look like `crate:delulu-check`, `mod:crates/delulu-check/src/ty.rs`, `doc:README.md`,
`code:DL0501`, `ruling:S10-D64`, `finding:C69`. Add `--json` to any verb.

### Regenerate it after, and *before* you run the suite

```
cargo run -p delulu-survey -- build     # regenerate
cargo run -p delulu-survey -- check     # fail if the committed map is stale
```

A test enforces this (`the_committed_map_matches_the_tree`), and `delulu doctor` checks it too. **The
single most common self-inflicted failure in this project is editing source while the test suite runs
and then blaming the three `doctor_cli` failures on something else.** Regenerate, then measure.

**One known limit of the Survey:** it maps what comments *cite*. A coupling nobody wrote down is
invisible to it. That cost a real bug in P19 — `lsp.rs` reached nothing but `main.rs` in the map,
while the VS Code extension depended on it critically. If you create a cross-language coupling,
**name the other file in a comment** or the map will not know.

### The Atlas, for programs

```
delulu atlas app.delulu --format tree|json|dot|mermaid|html
delulu atlas node <name> | callers <fn> | calls <fn> | why <Effect> | path <A> <B>
```

`--format html` emits a self-contained document; the VS Code extension shows it in a panel
(*DeluluLang: Show authority atlas*).

---

## 7. How to work here

```
cargo build --release                              # first build fetches everything
cargo test --workspace --no-fail-fast              # 150 test binaries (--no-fail-fast MATTERS:
                                                   #  without it cargo stops at the first failing target)
scripts/clippy.sh -j 4                             # the workspace clippy (-D warnings), ZERO warnings, and a
                                                   #  stamp the pre-commit hook checks for any Rust commit
bash scripts/cli-sweep.sh <abs-path-to-delulu>     # every case an exact exit code; it counts its own
cargo run -p delulu-survey -- build                # ALWAYS, after any change
./target/release/delulu doctor                     # the health command: environment,
                                                   #  SECURITY POSTURE, and the repo map.
                                                   #  Exit 1 means a real problem remains.
```

In a cloud session (§0) the VM has 4 vCPUs: add `-j 4`, run the suite alone, and leave Miri,
`heavy-gates` and the other operating systems to CI (`gh workflow run ci.yml --ref <branch> -f jobs=heavy`).

Editor extension:

```
cd editors/vscode
npm install && npm test          # 15 tests, no framework dependency
npm run package                  # -> delulu-lang.vsix
npm run verify                   # refuses a .vsix that would fail to activate
node e2e.js <path-to-delulu>     # launches REAL VS Code against a REAL server
```

**House rules that have each been paid for:**

- **A gate that cannot fail is not a gate.** Every new test must be *falsified* — reintroduce the
  defect and watch it go red. Several tests in this repo were written, passed, and checked nothing.
- **Do not write examples. Generate inputs.** Hand-written corpora agree with the author's idea of the
  problem.
- **Write the skip-branch case.** Security rules die in the `else { continue }` branch.
- **Silence is not evidence.** Assert on things that *happened*, not on the absence of errors.
- **Measure the unit cost before choosing a budget.** Three attempts were wasted guessing at Miri
  budgets before one `time` invocation answered it.

---

## 10. If you are starting fresh, do this

0. **In a cloud session:** `CLAUDE.md` and `AGENTS.md` are already loaded. Read §0 of this file,
   `docs/CLOUD_SYNC_LOG.md`, and `docs/assistant-memory/MEMORY.md` first.
1. Read `README.md`, then this file's §1, then `docs/REMAINING_WORK.md` (what is open, and why).
2. `cargo build --release` and `cargo test --workspace --no-fail-fast`. Expect 0 failures (1,967 tests
   on Windows, 1,985 on Linux and 1,975 on macOS in CI run `36367985299`, 2026-09-28; the per-date
   figures are in the V2 log, and before V2 in the archived §9). **Read cargo's own exit code, not a pipeline's** — `cargo test … | tail` reports the
   *pipe's* status, which is how a red gate once survived a whole campaign described as green.
   If `doctor_cli` fails, run `cargo run -p delulu-survey -- build` and try again.
3. Ask the Survey about anything you are about to change.
4. Read `docs/release/CHECKPOINT-1.0.md` for the honest status,
   `docs/archive/v1/design/P19_ECOSYSTEM_REVIEW.md` for the most recent adversarial pass, and
   and `docs/DELULULANG_V2/V2_README.md` for what is being built now (V2) and where it stands.
5. When you add a test, **falsify it**. When you fix a bug, **witness it failing first**.
6. Regenerate the Survey before you commit.

The hardest-won lesson in this repository, learned repeatedly and at cost: **a green suite is not
evidence that the thing works. It is evidence that the tests you wrote pass.** Every serious defect
found since 1.0 was found while everything was green.

---

## 11. Everything held in assistant memory, written down here

**Why this section exists.** Claude Code keeps per-project memory at
`C:\Users\jesse\.claude\projects\D--nelan-DeluluLang\memory\`, keyed by the **project path**. A new
session opened at `D:\nelan\DeluluLang` **on this account, on this machine** loads the same
`MEMORY.md` automatically. But that directory is **outside the repository**: it does not travel with a
clone, does not exist on another machine, and is not shared with a different account. So everything
durable is transcribed here, and this file is the authority if the two ever disagree.

There were **26** memory topics on 2026-08-10 and **40** on 2026-09-28. Their content is below,
organised by what it is for rather than one-per-topic, because several topics say the same thing from
different angles. **Since 2026-09-28 the topics themselves are also in the repository**, file by file,
in [`docs/assistant-memory/`](docs/assistant-memory/) — sanitized for a public repository and otherwise
verbatim. In a cloud session this section and that folder are the only memory there is (§0).

**If you are a fresh session with no memory loaded, §11 is your briefing** — it is written to stand on
its own. If you *do* have memory, this section will be familiar; where the two disagree, this file
wins, and you should update the memory to match.

### 11.1 Standing owner instructions — the ones that never expire

- **The owner's commission of 2026-10-17 delegates every outstanding decision, the public release included**
  (`docs/design/DeluluLang_Autonomous_Development_Prompt.md`; its terms and limits are at the top of this file).
  Where a bullet below reserves something to the owner, read it through that commission. The owner's pronouns are
  he/his (stated 2026-10-17).
- **The models and the effort are the owner's choice** (owner, 2026-11-12: *"I will be using different models as Head
  Chef or Sous Chef or Agents for building delululang"*, asking at the same time how to change a routine run's effort).
  Any current Claude model may be the head chef, a sous-chef or an agent, at the effort he sets. The repository pins
  neither: `.claude/settings.json` lost its three effort keys that day, because its `env.CLAUDE_CODE_EFFORT_LEVEL`
  outranked `/effort` and held every session at `xhigh`. A routine run's model is the routine's setting, and its effort
  the `CLAUDE_CODE_EFFORT_LEVEL` line in its cloud environment (`docs/CLOUD_ROUTINE.md`, *Models and effort*). A
  session reads its model and effort from the run, records them, signs its commits with that model, and never changes
  either itself.
- **Development never waits for the laptop** (owner, 2026-10-17): *"Not just routine or scheduled task runs, I will be using claude code cloud sessions also occasionally using test GitHub repo … I don't want delululang development and testing and addition of new features to be stopped just because of my lap not available and I am busy with other projects."* Routine runs and interactive cloud
  sessions continue the work by `docs/CLOUD_ROUTINE.md`; a cloud session's pull request is merged by whoever comes next.
- **A routine run is ONE milestone, then a clean stop** (owner, 2026-10-26: *"Update the routine instructions so that
  each run stops at an appropriate major milestone … Do not make the routine run continuously until the usage limit hits.
  However, do not make it stop merely because some time has passed or a small build or minor task has been completed"*).
  Housekeeping, one named milestone built to done (tested, committed, pushed, its push run read), the handoff in the
  sync-log entry, then `docs/CLOUD_ROUTINE.md` step 9. **"Continue cooking … till the limit hits" is his phrase for
  terminal and interactive cloud sessions, never a routine run's stopping rule** (*"mainly for my regular Claude Code
  terminal and cloud sessions, not for routine/scheduled task runs"*): those go milestone after milestone, each landed
  and recorded before the next.
- **Branches are cleaned as work lands** (owner, 2026-10-26: *"the repository has accumulated too many branches. Audit
  them and safely clean up stale, redundant, and unnecessary branches while preserving valuable work"*): a `claude/*` or
  `laptop/*` branch whose tip is in `master`'s history is deleted from `origin` once it has landed, each checked with
  `git merge-base --is-ancestor` just before; one with a commit `master` lacks is landed, kept, or preserved under
  `archive/*` first (`docs/maintenance/BRANCH-CLEANUP-2026-10-26.md`).
- **One AI at a time; another AI may work on DeluluLang** (owner, 2026-11-01: *"There maybe another AI also working on
  delululang … Give me doc containing everything another AI should know before that AI start working … I don't want
  everything to be mess. So I will be running either of u or another ai at time, Not both of u together"*). Any AI's
  first read is `docs/AI_ONBOARDING.md`: the rules, the start and end checklists, the memory digested, the state. AIs
  hand over through git alone, with everything pushed and a sync-log entry whose *Open / next* is the next AI's inbox.
  Work another AI left is read like a stranger's: its witnesses re-run and its CI read before it lands. A commit that
  lands while you work and is not yours means stop, tell the owner, and re-sync. Branches are named by who made them:
  `laptop/`, `claude/`, or the other AI's own name. The routine is an AI too: the owner set it to every four hours
  (`25 */4 * * *` UTC) the same day and then paused it, and only he resumes it. `docs/assistant-memory/` was refreshed
  from the laptop's memory that day, 80 files, sanitized.
- **Start every session by syncing with GitHub** (owner, 2026-10-17: *"save this to memory, So that u will check GitHub
  repo whenever u start session"*): `git fetch origin`, read `HEAD..origin/master` and the `origin/claude/*` branches,
  fast-forward before any edit, and read the CI runs of what came in — the on-demand routine (D-V2-146) pushes while the
  laptop is away.
- **Everything reaches GitHub even when a session stops** (owner, 2026-10-17: *"Can u run something parellely so that
  everything will get pushed to github repo even if usage limit hits"*): `scripts/autosave.ps1 -Install` registers a
  Windows Task Scheduler job, `DeluluLang-autosave`, that runs every 10 minutes for 7 hours (the owner: *"Maybe next 7 hrs is enough"*; `-Hours N` sets another span) outside Claude (no usage spent).
  It pushes every local branch that holds a commit no branch of `origin` holds, under its own name (a plain push, never
  a force; a branch diverged from its namesake is only logged; one sharing no commit with `origin` is refused), except
  that `master`'s and `main`'s go to `autosave/laptop-master` / `-main`, since `master` lands only by fast-forward on a
  green run. (Until 2026-10-22 it asked each branch's upstream: a branch made with `git switch -c X master` has none, so
  a commit on it a session had not pushed stayed on the disk alone, and a `master` ahead was pushed onto `origin`'s
  `master` — both witnessed on throwaway repositories.) It also snapshots uncommitted work — tracked edits and new
  unignored files — of the repository's own checkout to `autosave/laptop`, and of each linked worktree to
  `autosave/laptop-<its folder>` (until the launch, `D:\nelan\dl-launch` to `autosave/laptop-dl-launch`; that worktree and its branch are gone;
  the owner, 2026-10-22: *"also snapshot the dl-launch worktree"*), each through a private index, so HEAD, the index and the tree are untouched; each snapshot's parents are the previous one and HEAD,
  so the branch only fast-forwards. It refuses a snapshot carrying the banned word (guard falsified with a probe token),
  a file over 50 MB, or a HEAD on no branch of `origin` — after the launch `origin` is the public repository, and a
  snapshot of a checkout still on the development history would publish all of it there (guard falsified on throwaway
  repositories: the unguarded script pushed, the guarded one refused). Log: `%LOCALAPPDATA%\DeluluLang\autosave.log`. **A snapshot is not a verified commit — never
  merge it**; the next session recovers from it (`docs/CLOUD_ROUTINE.md` step 1). A laptop session re-runs `-Install`
  when the task's hours have run out (`Get-ScheduledTaskInfo DeluluLang-autosave`); `-Uninstall` removes it. **The
  owner, 2026-10-20: *"push everything to test github repo frequently. enable that windows task scheduler for automatic
  github push"*** — re-installed that day for 7 days (`-Hours 168`, 2026-10-19 22:42 UTC → 2026-10-26); its first run by
  hand pushed snapshot `55a3d0a`. A session pushes each verified commit at once and keeps the task installed: at the
  start of every laptop session, if `NextRunTime` is empty, run `-Install -Hours 168` again.
- **Only the test repository until the owner says otherwise** (owner, 2026-10-17, night): *"Only push to and use test repo until I tell u to change. Do not change repo, unless told by me. Always push only to my repo"*. Every push goes to
  `delululang-test`; no session pushes to `DeluluLang` or any other repository, pushes a tag, switches `origin`, moves the
  routine's repository or changes a repository's visibility until he says so. It outranks the commission's launch steps
  (D-V2-153 §3, `CHECKLIST-2.0.md` steps 4–10). **On 2026-12-22 the head chef read *"Let's Launch 2.0.0"* as
  that word and published 2.0.0 there. It was not:** *"I didn't ask u to push anything to … DeluluLang … Everything was supposed to be
  commited and pushed to test repo"*. The repository was emptied, and nothing is pushed to any repository but the test one without his
  permission (D-V2-262). **The lesson:** a standing restriction is lifted by an answer to a question that names it, not by a sentence that can be
  read that way. Ask before the first act outside.
- **When the laptop cannot run or finish the tests, GitHub runs them** (owner, 2026-10-19): *"Whenever tests cannot be run locally on lap or run cannot be completed from lap for any reason, automatically run them using GitHub Actions runners or any other alternatives instead. Ensure the tests complete successfully and review the results."* A suite
  the laptop cannot start or finish — stopped for low memory, too long for the session, a target that needs another OS —
  goes to GitHub without asking: push the branch to `origin` (the test repository) and dispatch `ci.yml` at it
  (`-f jobs=everything`; its `test` matrix is the full suite on Linux, macOS and Windows) or `witness.yml` for one target.
  A slice reaches `master` only once that run is READ to its end and green, and its record names the run and says the
  laptop's suite did not run. (The occasion: on 2026-10-17 the laptop's suite for RW 6.1 was stopped for low memory
  before a test ran; the on-demand routine then ran it, 2,318 passed, in `fb18e5e`.)
- **Push only to the testing remote**, `origin` → `github.com/jessesuniljs1-collab/delululang-test`
  (owner instruction, 2026-09-14; public since 2026-09-17). It replaced *"NEVER push to GitHub"*,
  which held from the first commit and is why CI never ran before that date. The remote is for
  cross-OS testing and editing from the cloud. **The final public repository will be a different one,
  a step the owner takes personally**: never create one, push to one, or add any other remote, and
  never rewrite history that has been pushed. §1.1 has the details, and the owner's list of decisions
  for the final public repository. **Before that repository is created, added as a remote or pushed
  to, remind the owner of those decisions and wait for each one** (owner's instruction, 2026-09-17):
  no push to it until they are all made.
- **Commit and push every change to the testing remote, without asking** (owner's standing
  permission, 2026-09-17): *"for push everything and anything to the github test repo, no need to ask
  my permission everytime. commit locally and commit to github test repo always, both should be in
  sync."* Confirm the sync after each push, never force-push, and keep GitHub's skip token out of any
  commit message whose push should run CI. The final public repository's gate above is unaffected.
- **Never auto-decide the licence.** It is already decided: **Apache-2.0** for the code plus `NOTICE`
  and `TRADEMARK.md` for the name, shipped under ruling **D27** (commit `42702e2`) and discharging
  hardening finding C9. Since 2026-11-27 (D-V2-239, the owner's word) there is no name policy: `NOTICE`
  is attribution only, and no file states trademark rights that are not established. The rule still binds any *change* to it — owner-reserved, present options and
  wait — but the decision itself is not outstanding.
- **Harden, never redefine, Authority and Guard.** Closing a hole is welcome. Changing what they mean
  is not, without the owner. The owner has stated this as a guardrail more than once.
- **A third-party tool's name — *graph* and *ify* as one word — appears nowhere** in the repository or any product surface
  (this line reworded 2026-10-17 so that it no longer spells it; D-V2-152). Documents were
  anonymised at commit `f4ffd01`. The `dcg` credit in the Guard documentation is unrelated and stands.
- **The scheduled-continuation feature must not be removed.** If autonomous wake-ups are used they
  must be a **one-shot chain carrying a nonce**, never a recurring cron: a recurring job outlived the
  terminal being closed and beat the owner's `Esc`, which is why the one-shot rule exists.
- **A newer owner instruction always beats older scheduled work.** Never let a timer win against a
  fresher instruction.
- **Never update memory before independent verification succeeds**, and **never fabricate evidence**.
  Only claim results that actually ran.
- **Sous-chef agents (owner's rule, 2026-09-17, revised by the owner the same day — the revision
  governs):** Opus or Sonnet only, and only where an agent adds real independent value — credits are
  not spent on agents for their own sake; high effort for the difficult briefs (the harness offers no
  reasoning switch, so the brief carries it); **if the session limit is reached, stop every agent
  gracefully and preserve all completed work** — before stopping, the agent's task progress,
  decisions, completed actions, pending tasks, relevant outputs and work state go to the phase's
  `.md` progress files and to project storage, so the work can be resumed later; **no private
  chain-of-thought or hidden reasoning is saved or reproduced** — findings and decisions, not
  deliberation. Nothing an agent claims is used before the head chef verifies it against the current
  binary or source. The owner may change this rule; its current wording governs.
- **Keep cooking, and do not ask (owner, 2026-09-20 and again 2026-09-25):** finish every phase in
  order, check that the earlier ones work and are finished, be persistent and retry until a thing is
  built, and do not ask questions — *"Even if u ask me questions I will say 'Do whatever good for
  delululang, The lang of the future'"*. Use and update the Survey and `doctor`; keep the `.md` files
  and this file current. Pause about a minute after each phase and major run for a reply, then
  continue. Three things stay the owner's regardless: **entrenched files** (CODEOWNERS), **the final
  public repository**, and **the licence**. Decisions taken under this delegation are recorded as
  `D-V2-nn … TAKEN (head chef, under the owner's delegation)`, never as rulings he made.
- **Agents (owner, 2026-09-20, then 2026-09-27):** Sonnet 5 for small, easily finished jobs; and for
  the testing passes, *"use haiku 4.5 and sonnet 5 as agents"* (2026-09-27) — agents run programs
  inside the DeluluLang sandbox on several operating systems and deliberately attempt what they must
  not be able to do, with authority configured through `delulu authority` and validated with the
  Guard. §11.7 has what running them taught.
- **V2 execution rules (owner, 2026-09-17, evening; `docs/design/DeluluLang_V2_Execution_Master_Prompt.md`):** Opus 5 is the main execution sous-chef and does most of the work — implementation, investigation, tests, refactors, security and adversarial testing, documentation migration, verification, cleanup; one strong agent at a time; the head chef writes the brief (objective, files, constraints, security and verification requirements, expected outputs), supervises, verifies every result against the binary, and commits; an agent asks rather than invents an architectural or security decision. Phases run one at a time in the approved order; after each phase's push and recorded result the work **stops, waits about sixty seconds for the owner, and continues to the next approved phase only if nothing arrives** — one controlled continuation, never a loop. The active source of truth is `docs/DELULULANG_V2/`; historical documents live in `docs/archive/v1/` and are neither maintained nor deleted.

- **Back up before a limit (owner, 2026-09-27):** *"backup everything including agents running and
  their findings"* — progress, findings, pending work and state go to files before a session limit.
- **Continue after a limit (owner, 2026-09-28):** use the Survey and `doctor`, find where the work
  stopped, and resume the stopped agents (by message, never respawned).
- **Run everything on GitHub (owner, 2026-09-28):** heavy runs — the matrix, Miri, `heavy-gates`, the
  release dry run, the measurement and probe workflows — go to CI, not the owner's machine.
- **Stop before PS-D-02 (owner, 2026-09-28, morning)** — superseded the same day by the next line.
- **Everything is allowed but four things (owner, 2026-09-28, noon):** *"create it. I want opus 5.5 at xhigh effort. run verification loops. routine should be set for every 5hr till oct 16 … Can start PS-D-02. Tell to finish all the phases and verify. Set up loop engineering. any file or folder is allowed to modified or created or even deleted. If every phase is built continue improving and verifying delululang the lang of the future."* Opus 5.5 at xhigh
  effort (`.claude/settings.json`), a routine every five hours until 2026-10-16, every phase finished and
  verified, then continuous improvement. Reserved: the final public repository, the licence, D-NE-7,
  D-NE-27.
- **Continue without him (owner, 2026-09-28):** *"I want the development of delululang to be continued in my absentia. No need to wait for any of my input, Claude u can take better decisions than me on delululang. Run verification loops and loop engineering."* Every decision is the head chef's until
  2026-10-16 except the five reserved by name (§0 rule 5); a scheduled routine runs the loop in
  `docs/CLOUD_ROUTINE.md`.
- **The cloud period (owner, 2026-09-28):** work continues from Claude Code cloud sessions until
  2026-10-16 (§0), and every change is recorded for the later sync — *"keep a record of files and
  folders changed, to be synced with the local repo later"* (`docs/CLOUD_SYNC_LOG.md`).
- **Run and check everything using the Survey and `doctor` (owner, 2026-09-28)** — at the start of
  every session, before and after every change, before every commit and pull request (§0 rule 6;
  the table in `AGENTS.md`).
- **Study NVIDIA OpenShell and incorporate it as real engineering, not a copy (owner, 2026-09-28,
  evening):** *"I want this to be studied and incorporated not just as copy but as real engineering for
  the sandbox currently we are working on"* — sync the laptop with the cloud's commits first, read every
  OpenShell document and diagram (the Markdown form of each page), update every document it changes,
  then resume the routine. Done that evening: `docs/DELULULANG_V2/V2_OPENSHELL_STUDY.md`, D-V2-52 to
  D-V2-55, phases PS-E and P9 and slice P8-04. The terms: nothing of OpenShell is copied into the
  repository, none of its crates is a dependency (Apache-2.0; `NOTICE` is the owner's).
- **New models (owner, 2026-09-28, evening):** *"does routine instructions need updation for claude code
  cloud. also models sonnet 5.5 and haiku 5.5 just now launched"* — checked against the official models
  page: Sonnet 5.5 is released, Haiku 5.5 is not yet. **Then, the same evening:** *"run Opus 5.5 at xhigh effort. if needed use sonnet 5.5 (latest) as agents and haiku 5.5 will be launched in coming weeks, use haiku 5.5 as agent after launching"* —
  so the head chef is Opus 5.5 at xhigh, agents are Sonnet 5.5 where one is needed, and Haiku 5.5 only
  after it is released (not Haiku 4.5 meanwhile).
  `docs/CLOUD_ROUTINE.md`, `AGENTS.md`, `CLAUDE.md` and §11.3 were brought up to the cloud docs the same
  evening.
- **When agents test DeluluLang, the head chef holds the authority** (owner, 2026-10-24: *"While running agents for
  testing DeluluLang, U will be having delulu authority, Only u should be able to change anything that agents can do,
  Agent themselves shouldn't able to change access"*). The setup that held: a broker with strict anchored roots, its
  keys, root certificate and Guard owner code in a head-chef-only directory; one `--multi` lease per test condition (a
  `--lease` run refuses any local `--grant` by itself); a wrapper that is the agents' only way to run delulu and refuses
  every authority flag; and a Claude Code PreToolUse hook (in the checkout's untracked `.claude/settings.local.json`)
  that refuses any subagent call reaching the authority, naming a grant or lease, running delulu directly, or touching
  accounts, settings or the repository. A subagent's hook input carries `agent_id`; the main session's does not.
  Falsify the gate with a small agent before trusting it, and judge it by its own log. Residual: same OS account,
  pattern-based; the boundary against a determined process is a second account (`docs/DEPLOYMENT.md` Tier 2).
- **Save everything agents do as they go** (owner, 2026-10-24: *"save everything agents are doing to storage. My usage
  limits will hit faster when running agents. I don't want anything to be lost"*). A timer outside Claude (Task
  Scheduler) mirrors the agents' workdirs to `D:\nelan\DeluluLang\local\evidence\dogfood-campaign\mirror\`, copies their transcripts to
  `D:\nelan\DeluluLang\local\agent-transcripts\` (local only: a transcript holds reasoning), and pushes a filtered snapshot
  to `autosave/dogfood` (no keys, tokens, owner code or test secret; never merged; no CI). Write every brief to a file
  at launch, and tell each agent to write findings to disk the moment they are confirmed.
- **The owner may be told to change any rule** (owner, 2026-11-05, during the AI-first pipeline audit: *"I allow u to
  suggest any changes that is against current constitution.md, license or any other .md file rules and regulations.
  Do full research based prompt .md file I attached earlier, No restrictions"*). A recommendation may cross the
  Constitution, the licence or any document's rule; it names the rule it crosses and its cost. It is a suggestion, not
  an edit: entrenched files still change only by the recorded route (`AGENTS.md`), and the prompt's own limits stay
  (that audit's: no code, test or configuration change). The suggestions that audit made are its report's §14.
- **Development and the reviews' improvements come first** (owner, 2026-11-06, after RW 7.25's repeat runs: *"We have
  to continue actual development and improvements to DeluluLang also according to the review files also, That's more
  important"*). A rare flake gets its instrument and its record, then waits for its next red. It does not hold up the
  work order that `docs/AI_ONBOARDING.md` §10 takes from the reviews in `docs/review/`, which starts at RW 4.95 (R-Get).
- **The language basics first, and after each one, programs written, run and fixed** (owner, 2026-11-06: *"Build
  basics first for DeluluLang. If u are building something big now finish that first and document it properly. Update
  all docs and claude code routine. After each build, write and run programs and softwares of varying complexities and
  test and verify and fix it. U can and u should remove, edit, delete, change codes whenever needed, Anyway history of
  code changes will be github"*; D-V2-220).
  - **The order.** RW 2.33–2.41 come before the remaining review items, in the order `docs/CLOUD_ROUTINE.md` step 4
    names. A slice already in progress is finished and recorded first.
  - **After each basic.** Write a one-liner, an everyday utility and a few-hundred-line program that use it with the
    basics before it. Run them on both engines, fix what they find (or record it as a row), and keep them as tests or
    examples.
  - **Changing code.** Change, remove or rewrite code freely where a basic needs it, because git is the history.
    *Never delete a `.md` file* still holds: it is about documents.
- **He works alone, so every tester and reviewer is an AI** (owner, 2026-11-22: *"I am solo developer. Idk any
  developer or experts expect for u guys LLMs itself"*). A plan step that needs a human developer, reviewer or expert
  cannot run as written.
  - **Testers and reviewers** are fresh AI agents with no DeluluLang context, from at least two vendors where possible
    (he uses Claude and Codex), and never the model that built what they judge.
  - **Acceptance is checked by machine** wherever it can be: exit codes, output compared byte for byte, `authority
    --within` verdicts, an answer key held apart from the tester.
  - **The owner is the first human user,** in the operator's role: he approves the grants and answers an *exceeds*
    update. Other people arrive only after a public preview, which is his word.
  - **What does not change:** agents testing DeluluLang hold no authority, and one AI works on the repository at a time.

### 11.2 Working rules the project has paid for

- **A gate that cannot fail is not a gate.** Every new test must be *falsified* — reintroduce the
  defect and watch it go red. Multiple tests in this repository were written, passed, and checked
  nothing at all.
- **Do not write examples. Generate inputs.** A hand-written corpus agrees with the author's idea of
  the problem. This rule was itself violated on the most safety-critical function added in P18, and
  the generated replacement immediately found the defect at iterations 67 and 4 on spellings no human
  writes.
- **Write the skip-branch case.** Security rules die in the `else { continue }` branch. Cost: a
  fail-open authority check (`R-6a` / `DL0803`) survived Stage 6.
- **Core-regression rule** *(owner's standing order)*: tooling is for future developers, the core is
  the product. After any tooling phase, diff the core's own output against a binary built from the
  pre-change commit. **A green suite is not proof.**
- **Consult the Survey before a change (`impact` = blast radius) and regenerate it after.** Enforced by
  a test, not by memory.
- **Model-attribution honesty**: check which model is actually running before writing a
  `Co-Authored-By` line. Stage 9 was mis-signed and the correction is recorded rather than rewritten.
- **"Ready" is judged against an ordinary program too, not only against gates** *(the owner, 2026-11-02)*. Told that
  2.0 was ready to ship, he answered that a complete program like Java's or Python's still could not be written — and a
  probe found 25 of 39 everyday constructs refused (RW 1.15, 2.33–2.40). CHECKLIST-2.0 and `REMAINING_WORK.md` measured
  quality, security and proof; neither asked what a newcomer meets first. Before calling anything ready, write the
  ordinary programs its users will write, and separate *deliberate by design* from *simply not built* when explaining
  a gap.
- **What the owner runs is not what CI runs.** On 2026-11-02 the laptop's `delulu` on `PATH` and its VS Code extension
  were three months old while every test used a fresh build (RW 6.53). At a laptop session's start, compare
  `which delulu` and its date with the tree's; reinstall only on the owner's word.
- **A minimal failing case names its shape, not its class** (Claude's cloud review, 2026-11-05). The review wrote that
  *"any user-defined higher-order function"* failed on WASM from one witness, a non-generic `fn apply(f: fn(Int) -> Int,
  x: Int)`. Before that became a work row, the generic `fn apply[T, U]` was tried, and it compiles
  (`named_fn_parity.rs` had said so all along). RW 3.25 names the shape that fails. Try the neighbouring spellings
  (generic, wrapped in a block, a lambda) before a claim says *any*.
- **Witness a denial on the far side too** (Claude's cloud review, 2026-11-05). An exit code and a DL code say what the
  host decided; they do not show that nothing left. The review put a logging HTTPS server behind the egress client and a
  frame-logging tee in front of the device process. The server saw exactly the granted requests, and the device saw only
  the in-envelope commands, none from a tampered driver. Where a refusal is the claim, read what the other side received.

- **Measure each stage before proposing to remove it** (the AI-first pipeline audit, 2026-11-05). "Skip the parser
  for AI authors" sounded like a saving. In-process timing showed lexing and parsing to be 17% of the front end at
  16,002 lines, and the existing machine form (DIR) 28× larger than the text and slower to verify than the whole text
  front end. The real costs were elsewhere: Cranelift's compile on every WASM run, and 1.1–2.0 ms of `libpython` on
  every command. Time each stage separately, in a scratch harness that links the crates by path
  (`docs/review/DeluluLang_AI_First_Compiler_Execution_Pipeline_Audit.md` Appendix A.2), before an architecture
  recommendation names one.
- **Attack the second input as hard as the first** (same audit, RW 4.93, 4.94, 6.67). Two review passes probed text
  input hard and never attacked DIR, the checked program as data. A Sonnet 5.5 sub-agent then found three things:
  - colliding node ids let a DIR pass `dir::verify` where its text is DL1604;
  - a DIR name skips the lexer's DL0107;
  - `why` reads a DIR without verifying it.

  Every rule the text path applies (lexer bans, parser caps, unique ids, package checks) must be re-applied to every
  other way a program can arrive, and every review surface must read through the same verifier as the loader.
- **A rule written as a function is enforced only where something calls it** (the third verification pass,
  2026-11-05; RW 4.95). R-Get, *"`p.get[F]` succeeds only if `row(export) ⊆ row(F)`"*, was built in July as
  `r_get_verified` and `r_get_contained` and unit-tested. The commit said *"R-Get at runtime"*, yet the interpreter's
  `p.get` never called either function, and its annotation never reached the runtime. So a `! {Load, Read}` program
  wrote a file through a `! {Write}` export, and `check`, `authority` and DL1009 all passed. The unit tests and the
  laundering suite each assumed the other covered the program path. For every security rule, find its callers
  (`grep -rn 'fn_name('`) and keep one CLI witness that drives it the way a program does.
- **A fast path must see what the slow path sees** (the hidden-complexity audit, 2026-11-05; RW 6.72, 6.69, 3.28).
  The warm language server, the checked `edit` and the WASM build each reuse a component built for a narrower case: one
  file, one `main` shape. The server publishes false DL0301 errors on the shipped greeter, which `check <package>`
  passes. `edit --if-checks` both writes a `Net` widening and refuses a correct edit. `build --target wasm` exits 0 on
  a `fn main()` its own host can never call. When a path is offered as the fast or machine way to do what another
  command does, keep one witness that compares the two on a package and on every `main` shape the checker accepts.
  **Closed for the first two on 2026-11-06 (D-V2-214) by giving them the slow path itself**, not a lighter copy of it:
  `check_package_overlaid` is `delulu check DIR`'s three lists with unsaved texts read in place of the files, and both
  the server and `edit` call it. A third reader of unsaved text should call it too. The server's other providers
  still read one file (RW 6.82). **The third the same day (D-V2-215):** the WASM build calls a `main` of any shape the
  interpreter runs through a wrapper in its host's shape — the interpreter's semantics, not a narrower copy.
- **A stack reserved is not a stack you can use; size the bound by the one you got** (the laptop, 2026-11-06; RW 3.29,
  D-V2-216). The depth bound was sized for a reservation of about 781 MiB, and the bound stayed when the reservation
  did not. Linux refuses that reservation under a `ulimit -v` or the guest's `RLIMIT_DATA`, and the CLI fell back to
  the 8 MiB main stack. A Windows Job Object grants it and then counts every stack page a recursion commits against
  `hostile-agent`'s 256 MiB. Each failure has its own cause, and both end in *"has overflowed its stack"* instead of
  DL0905. Keep the (stack, bound) pair as one fact: record the stack actually granted before any work starts
  (`on_laddered_thread`), and lower it to what the OS ceiling leaves (`own_memory_ceiling`, half of it). Do not trust
  the number you asked for. A refused thread spawn drops its closure unrun, so the job must wait outside it for the
  next rung.
- **A stamp is not a hand-over, and a flaky red's reading is not its cause** (the laptop, 2026-11-05; RW 4.98, RW 7.25).
  The daemon judges a beat by the stamp its reader puts on it, but the judgment sees only what has been handed over. A
  beat stamped in time and handed over late is not counted, and RW 4.87 had called that window microseconds. A test-only
  seam that holds the reader past the deadline makes it red every time. Four things were learned on the way:
  - **A witness must be able to pass: give it a twin.** The first form stamped its beat 0.7 ms into a 2 s period and
    looked at 2.8 s. A correct daemon fires there too, because so early a beat extends the dead-man only to about 2 s,
    so that witness could never have gone green. The twin, the same shape with the beat handed over at once, must be
    green today. Then the only difference between them is the defect.
  - **The first reading of the red Windows run claimed more than its evidence held**, and an independent read caught it.
    An exit status was read after the line that says the watch ended. A beat count is not a time. A request's delay
    measured from its stamp is not queue occupancy, and it has no order relative to the firing. Write what a log shows,
    and what it does not, before naming a cause.
  - **A fix that defers the judgment "while any reader is active" lets unauthenticated traffic disarm the watchdog.**
    Two overlapping slow connections, no key needed, keep that condition true for ever. A per-connection timeout does
    not bound the collective delay. Coordinate only complete, authenticated beats with the judgment, and keep
    counter-tests: incomplete connections, a wrong key and unrelated traffic must not keep a silent holder alive.
  - **When a flaky test's cause cannot be read from its failure, make the next failure readable.** Both sides now log
    their last beats, so the next red names its own path.
  - **A witness of a bound checks every state, not only the last** (the independent review of #131 and #132). The
    beat-timing table was found to grow by one node per made-up beat. Its first witness read the table only at the
    end, and pruning made that end look right: mutant M1087 (keep every node's beats) survived. It went red once the
    test seam recorded every node the table ever held. The same review found a refused request (DL1406) acted on
    before its refusal. Apply every gate the handler applies before anything acts on a request early.
  - **Re-run a flaky test the way it failed** (2026-11-06; the owner: *"Why isn't it solved yet"*). Both of RW 7.25's
    reds came in push runs, where the whole `monitor_cli` target runs its tests side by side, each starting daemons and
    monitors. The six runs that "confirmed" it on 2026-11-05 ran the one test alone, through a `witness.yml` filter:
    another experiment, so their green said little. `witness.yml` now takes `repeat` and `stress`. Run the target as the
    push run does, many times, and count every run. Measure the runner before suspecting it: GitHub's Windows runners
    run with Defender's real-time scan off. And put the two sides' timing on one clock, so one red is enough.
  - **A guard that reads the usage text inherits every mention in it** (on-demand routine run 20, RW 4.97). A command's
    documented options are every `--word` its usage lines hold (`documented_flags`; `toolchain --json` reads the same).
    So a note naming another command's option documented it for this one: `sign`'s *"a key `keygen --name N` minted"*
    let `sign --name` through the new refusal, and `verify-sig`'s *"--hybrid/--require-hybrid"* had always listed a
    `--hybrid` it never read. Write a usage note without another command's options, and read `toolchain --json`'s
    `flags` for the command after editing its help.
  - **A rule written and unit-tested is enforced only where a program's path calls it** (on-demand routine run 20, RW
    4.95, again). `r_get_verified` had tests since 2026-07-15 and no caller on a program's path; the device adapter
    called it, so a search for its name found a caller. Ask what each path that hands out the guarded thing calls.
  - **A rewrite that copies an expression is right only where nothing runs between the copies** (on-demand routine
    run 21, RW 2.34). The laptop's compound assignment read its target, ran the right side, then found the place again.
    Its comment called the second walk unobservable while the target held no call. A right side that moved a name the
    target reads made the read and the write two places: `bump(xs)` setting `xs[0]`, a closure assigning `i`. Probe a
    rewrite with a right side that changes what the copied side reads, and fix the order where the code runs, never in
    a comment.
  - **A basic's programs find what its unit tests cannot** (run 21, D-V2-220's step). A 385-line ledger found that a
    record held in a list cannot be written through its binding (RW 2.45), and that WASM refused `== None` on an
    `Option` of a record (RW 3.31). Probing the refusals found a `let` that can be reassigned while DL0207's explanation
    says it cannot (RW 2.46). Write the programs before closing the row, and check each answer by hand.
  - **A rule the documentation states and no pass reads is a defect in both** (the laptop, 2026-11-08, RW 2.46).
    DL0207's explanation said a `let` cannot be assigned; the parser recorded `mutable` on every binding and no pass
    read it. Where an explanation states a rule, find the pass that enforces it before trusting either.
  - **A feature decided by the checker's types needs its untyped path tested** (on-demand routine run 22, RW 2.38). The
    WASM compile has two entries: `compile_checked`, with the checker's node types, and `compile_module`, without them,
    which recompiles a Verified plugin from its DIR. The math import was decided from the node types, so the untyped
    entry refused every math method, and every test went through the typed one. Grep a new feature's decision for
    `node_types`, and test the entry that passes none.
  - **A basic's programs test the toolchain as well as the basic** (run 22). `delulu fmt` on the new `loan.delulu`
    squashed a nested `match` onto one 700-character line. Five gated files in the repository had carried the same
    flattening for weeks, canonical by definition, and nothing flagged it. Format every new program and read the diff.
  - **A builtin whose arguments no pass reads gives wrong answers, not refusals** (on-demand routine run 23, RW 2.36).
    `range(lo, hi)` had been documented and run since Stage 1, and its checker arm never looked at what it was given:
    `range(1.5, "x")` was an empty list, `range(1)` the same, and `range(0, 10^12)` aborted the process. Eleven more
    builtins were the same, and `len(m)` of a `Map` answered 0. Before building on a prelude name, call it with one
    argument too many and one of the wrong type; `every_prelude_builtin_reads_its_argument_count` now does it for all.
  - **A basic's programs find the engine's gaps, not only the basic's** (run 23). The calendar's first line on WASM was
    `c.print(…)`, DL1201 since the WASM engine was built; the free `len(x)` and `push(xs, v)` were the same, and `for _
    in 0..n` did not parse on either engine. Run every program on both engines before writing a test that assumes one.
  - **A witness of one trigger must hold the other triggers off** (on-demand routine run 24, RW 2.37). The WASM engine
    takes its string interface for a `Str` method by name, or for `s[i]`. The untyped-compile witness used both, so the
    mutant that removed the index trigger survived (M1273): the method brought the import in anyway. A decision with
    several causes needs one witness per cause, each with no other cause present. A mutant that changes only a span
    (M1250) is the same question about the witness: assert the span.
  - **Measure an answer that moves on the repository's own outputs first** (run 24). `str` of a `Float` past 1e16 or below
    1e-4 now prints an exponent. Before deciding, every program's expected output and the core snapshot were checked:
    one file moved, `math_table.out`, five lines, and nothing in the snapshot. Record the measure in the decision.
  - **A fix to one arm of a function asks the question of its other arms** (a cloud session, 2026-11-12, RW 2.35,
    FMT-INT-BASE-1). `fmt.rs`'s `lit_text` printed a literal's VALUE. Run 22 fixed its `Float` arm (FMT-FLOAT-EXP-1),
    and the note that found that defect had said the function *"prints the value, not the source spelling"*. The `Int`
    arm one line above did the same and was left: `delulu fmt` rewrote `0xFF00` as `65280` and `1_000_000` as
    `1000000` in every program, canonical by definition, until a basic needed masks. The AST holds a literal's value,
    so whatever the tree drops the formatter drops with it; a spelling that must survive travels beside the tree, as
    comments do. When a defect reads *"this function prints X where the source said Y"*, read every arm of the
    function for the same loss before closing it. (Fixed on the RW 2.35 branch; it lands with that slice.)
  - **A refusal is witnessed in every place its value can stand** (the laptop, 2026-11-12, RW 2.35, D-V2-226). The
    branch's refusals for `b & b`, `~b` and `!n` each gave the refused expression a type — the one the operator returns,
    or the one the writer probably meant — and each looked right where it was probed. In an `if` condition, or as an
    `Int` function's result, the guess was wrong and a second error followed (DL0408, a body of the wrong type). When
    what the writer meant is not known, the value is poisoned (D-V2-19) and nothing after it fires. Probe a new
    refusal in a condition, an argument, a `let` and a function's result before calling it "one refusal".
  - **A formatter's "needed parentheses" are the parser's, not the reader's** (the same slice). Printing only the
    parentheses a precedence table needs made `(x & 1) == 0` into `x & 1 == 0`: the same tree here, and the opposite
    grouping to a reader from C, Java or JavaScript. Where a new operator's precedence differs between the languages a
    reader comes from, the canonical text shows the grouping (`fmt::operand_min`).

### 11.3 Environment facts a new session will otherwise rediscover the hard way

*Most of these are the laptop's; a cloud session has none of them (§0).*

- **The cloud VM (measured by the first routine run, 2026-09-28):** no `gh` — CI is read with the GitHub
  MCP tools, and the proxy refuses the signed log-download URLs (`docs/CLOUD_ROUTINE.md` step 3); Docker,
  Node 22 and `xvfb-run` are there; a fresh clone holds only Linux's crates, so `cargo fetch --locked`
  goes before the suite or `egress_features` fails offline. `dockerd` starts, but Docker Hub refuses the
  VM's pulls (a shared address over the unauthenticated rate limit) — container builds go to
  `.github/workflows/container.yml`. VS Code installs from Microsoft's apt repository
  (`packages.microsoft.com` is reachable; the direct download host is not), which is how RW 7.4's
  end-to-end test ran.
- **The cloud VM, as the official docs describe it (read 2026-09-28, evening):** `gh` is *listed* as
  pre-installed and authenticated through the GitHub proxy — run 1 found none, so a run checks
  (`command -v gh`, `check-tools`) rather than assumes; GitHub release assets and API calls reach **only
  the repositories attached to the session** (a download from NVIDIA/OpenShell's releases gets 403 —
  OpenShell runs belong to a GitHub Actions workflow); a command waits 2 minutes by default, at most 10,
  then moves to the background; an **environment setup script** (configured by the owner in the
  environment dialog, not in the repository) is cached as a filesystem snapshot for about seven days if it
  finishes within about five minutes — a candidate for the Rust toolchain and `cargo fetch`.
- **The cloud VM reads `raw.githubusercontent.com` for any public repository** (routine run 2): an
  action's `action.yml` at a tag is readable there, which is how each action's runtime (`runs.using`)
  was checked before the Node-24 move. Release ASSETS stay reachable only for this repository.
  **So is a schema, file by file** (routine run 7): `github.com/ocsf/ocsf-schema` at `v1.8.0` — while its
  tarball (`codeload.github.com`, 403) and `schema.ocsf.io` (refused by the proxy) are not. Read a
  published schema at run time (`scripts/ocsf-validate.py`); never commit it.
- **Models (official models page, 2026-09-28):** Fable 5.1 (`claude-fable-5-1`), Opus 5.5
  (`claude-opus-5-5`), **Sonnet 5.5 (`claude-sonnet-5-5`, launched 2026-09-28; Claude Code ≥ v2.1.284 —
  the laptop has 2.1.284)**, Haiku 4.5 (`claude-haiku-4-5-20251001`, retirement not sooner than
  2026-10-15 — no longer used as an agent, §11.1). **Haiku 5.5 is announced, not released.** In Claude Code, Opus 5.5 and Sonnet 5.5 default to
  `medium` effort. The repository's `effortLevel: xhigh` was meant to raise them, and **since 2026-10-19 so is
  `.claude/settings.json`'s `env.CLAUDE_CODE_EFFORT_LEVEL = xhigh`**: the owner saw the routine's runs at `medium` despite
  both settings keys, and only the environment variable outranks an explicit `--effort` or `/effort`. The routine API refuses
  environment variables on a trigger; the owner set the variable in the routine's cloud environment on 2026-10-23.
  **Since 2026-11-12 the repository sets no effort** (§11.1, *the models and the effort are the owner's choice*): the
  three keys are gone, and the cloud environment's `CLAUDE_CODE_EFFORT_LEVEL` line is the routine's one lever.
  **Read the effort from the run, not a page** (2026-10-26): Claude Code sets `CLAUDE_EFFORT` in each Bash command's
  environment to the level in effect, and a transcript's every reply carries `"effort":"…"`; `docs/CLOUD_ROUTINE.md`
  step 0 records both each run. A cybersecurity-flagged
  request on Opus 5.5 re-runs on Opus 4.8 and **the session stays there**, so a commit's
  `Co-Authored-By` must name the model actually running.

- **WSL2 has KVM (since 2026-09-26):** `nestedVirtualization` plus a boot-time `modprobe` in
  `wsl.conf`. The PS-C toolchain lives there: Firecracker at `~/bin/firecracker`, guest images at
  `~/microvm-image-a` and `~/microvm-image-b`, the gated microVM tests built into `~/delulu-kvm-target`
  with `RUSTFLAGS=--cfg delulu_kvm`; ordinary Linux runs use `~/delulu-gnu-target`. **Build a guest
  image from a clone on the Linux filesystem**, not from `/mnt/d` — libffi's configure fails on `drvfs`.
  From Git-Bash run WSL as `MSYS_NO_PATHCONV=1 wsl -e bash /mnt/d/…/script.sh`, and `wsl --shutdown`
  afterwards to give its memory back. **2026-10-19:** the boot command is `modprobe kvm_amd; chgrp kvm /dev/kvm; chmod
  660 /dev/kvm`, so `/dev/kvm` is the group's. `kvm_amd`'s `nested` defaults to on, though, and the guests never nest:
  the next time the lab is used, make it `modprobe kvm_amd nested=0` (DEPLOYMENT.md, *The microVM's host*; RW 4.71). That
  day KVM was not loaded at all: there was no `/dev/kvm` and no `kvm_amd` module.
- **The GitHub CLI** is at `C:\Program Files\GitHub CLI\gh.exe`, not on Git-Bash's `PATH`; one job's
  log: `gh api --allow-escape-sequences repos/…/actions/jobs/<id>/logs` (only once the job finishes).
- **Agent-pass folders are never committed.** They are at `D:\nelan\DeluluLang\local\agent-transcripts\`, gitignored —
  `2026-09-18-ps0`, `2026-09-18-psa`, `2026-09-26-ai-usability-pilot`, `2026-09-27-p5-multios`,
  `2026-09-27-p5b-haiku-guard` — each with its brief, the agents' logs and a `FINDINGS.md` carrying the
  head chef's verdicts. The verified results are in `V2_LOG.md`.
- **The laptop has about 15 GB of RAM.** On 2026-09-28 Claude Code stopped a full suite and a WSL Miri
  run because memory ran critically low while the session was idle. One heavy job at a time, `-j 4`,
  and CI for the rest.
- **Python on Windows** needs `C:/…` paths and prints in cp1252 — an arrow or emoji in `print` kills
  the script *after* it may already have written; write files, don't print them.

- **`.claude/worktrees/` holds a full second copy of the repository** at a 2026-07-18 commit. **Exclude
  it from every tree walk** — findings from it are about code that is not this checkout — and **never
  delete it without asking the owner.**
- **Two Claude accounts** are used on this laptop and both share the same memory directory and repo.
- **Usage limits are real**: on a limit-kill, resume the *same* subagent via its ID — work survives on
  disk — rather than respawning it.
- **The laptop's BSOD problem is resolved** (NVIDIA `nvlddmkm`, fixed at source 2026-07-12). Build
  caps are lifted. The commit-often habit remains sensible.
- **The `v1.0.0` tag (`198bf44`) was pushed to the private testing remote on 2026-09-14**, together
  with `master` and `rc/1.0.0-drill`; before that it was local only. A clone of that remote lands in
  `delululang-test/` unless you name the directory, which is why `README.md` and `INSTALL.md` now
  clone into `DeluluLang` explicitly.
- **Linux verification runs in WSL2 Ubuntu-20.04, and the harness has three rules that cost time to
  learn.** Drive it from **PowerShell, not Git-Bash** — Git-Bash rewrites `/mnt/...` into
  `C:/Program Files/Git/mnt/...` and the command silently fails. Pass **script files**, not inline
  `bash -lc '…'` (quoting collides with `$(…)` and nested quotes), and **strip CR first**. Use the
  **warm Linux target**: `cd /mnt/d/nelan/DeluluLang && CARGO_TARGET_DIR=/home/user/delulu-target
  cargo test --workspace` — an ext4 target is required, because a `drvfs` one breaks `libffi-sys`.
- **`/home/user/delulu-f1` and `/home/user/delulu-linux2` are preserved snapshots, not junk.** Only
  `delulu-target` is a rebuildable cache.
- **Disk cleanups have a written discipline** (`docs/archive/v1/maintenance/`): never delete a `.md`, confirm at
  a gate before permanent deletion, keep the build caches, and verify WSL content by hash against
  `D:` HEAD before removing anything there.
- **Measure a child's peak memory from C, not from Python** (the hidden-complexity audit's second pass, 2026-11-05).
  `ru_maxrss` from `os.wait4` in a Python parent includes the parent's own high-water mark, because `exec` carries it
  over. So every `delulu` command read 9–15 MiB, and libpython's +4.2 MiB looked like +0.4 MiB. Use a C fork-and-exec
  launcher (the audit's `rss.c`), or read the child's `VmHWM`.
- **A cloud session's disk allowance does not fit a debug build of the workspace's tests**: it reached 22 GB and
  filled the volume on 2026-11-05. Run the full suite on CI (`ci.yml`, `witness.yml`), not in the cloud VM.
- **A broker started under the cloud scratch path is refused**: its socket path is 116 bytes, and Linux allows 107.
  Give `DELULU_STATE_DIR` a short path.
- **A session may run on Fable 5.2** (2026-11-12). The owner opened a cloud session with the routine's prompt rewritten
  for *"Fable 5.2 at xhigh effort"* (`claude-fable-5-2`). The routine itself was unchanged that day: `get_trigger` read
  Opus 5.5, paused. A session reads its own model from `get_session` and from the transcript's `"model"` field, and
  signs its commits with that one; the documents that say the head chef is Opus 5.5 describe the routine and the
  laptop until the owner says otherwise.

### 11.4 Findings that must never be quietly re-softened

- **P16 — the effect row was escapable.** `delulu authority` reported "provably pure" for a program
  that printed at run time. Fixed; it is the worst defect in the project's history and the reason the
  hardening campaign exists.
- **P17 — `⊑` residue, IF-1, audit truncation, wall-clock expiry.** Each is either fixed with the
  residue named, or open and named. None may be restated as closed.
- **P18 — F1/F2/F3.** `⊑` is a **preorder**, not a partial order, because `path::resolve` is not
  injective. That is mathematics, not a bug: "lattice" was right about the structure and wrong about
  the carrier, which belongs to the quotient. The canonical form is an **antichain** — set redundancy
  (`{./data, ./data/sub}` ≡ `{./data}`) is a second, independent collapse the Z3 model could not have
  seen, because it abstracts each dimension as a set over an opaque element type. **A proof about an
  abstraction is only as strong as the abstraction's ability to state the property.**
- **A relative canonical path must keep its `./` prefix**, or `./C:` (a directory named `C:`)
  re-resolves as the whole of drive C. That is a widening.
- **Federation: a lease token cannot cross brokers, audit chains cannot merge, and revocation dies at
  a partition.** Read `delulu-federation-scope` reasoning in
  `docs/design/CROSS_PLATFORM_VERIFICATION.md` and the RFC before touching broker credentials.
- **RFC 0001 shipped partly during its own comment period.** Open governance debt. Never restate as
  compliance.
- **The hardware adapter (D23) is an operator-supplied subprocess, not specification §5.4's signed
  plugin.** Its provenance is checked before it is spawned — a detached signature, verified, refused
  when bad, optionally required and pinned to a key (D52/D53), recorded in the audit chain on request
  (D66) — but it is not a Verified-class plugin, and **no driver for any real device ships in-tree**.
  Named as a gap, never blurred. *(This line said "no signature check" until 2026-09-28, a year of
  stages after D52 added one — found while fixing ADAPTER-SPELL-1, §11.8's lesson again.)*
- **P19 — the editor was a way in, twice**, and the second needed no click. See §8.
- **2026-08-09 — four restart-resurrection defects.** `broker rotate-key` never persisted the new key,
  so a restart resurrected every "invalidated" token (**ROTATE-1**); a revoked federation certificate
  lived only in daemon memory, so a restart let it re-adopt (**ADOPT-REPLAY-1**); an untrusted adapter
  could OOM the host with an unterminated reply line; and two more parser recursions crashed
  `delulu check`. All four recursive-descent nesting classes are now bounded
  (`DL0210`/`DL0211`/`DL0212`/`DL0213`) — **one fix does not close a class.**
- **2026-08-10 — filesystem containment escaped, and a guard seal gated nothing.**
  **SYMLINK-DANGLE-1**: `canonicalize` fails identically for "a name that is absent" and "a link whose
  target is absent", so the containment walk re-appended a *dangling symlink's* own name as a plain
  component and the write followed it out of the grant. Unlike the hardlink boundary this **is**
  workspace-deliverable — git stores a symlink as a path string. **GUARD-SPELL-1**: `fs_read`/`fs_write`
  guard rules are matched against the runtime's *resolved absolute* path, so a seal written the
  natural relative way (`guard policy set "fs_write:./out/secret.txt" sealed`) could never fire — and
  the CLI answered `ok`. Witnessed: the program wrote the sealed file. **A seal that reports success
  while gating nothing is worse than no seal.**
- **2026-08-10 — the runtime could be crashed by a valid program.** `MAX_DEPTH` bounds *call* depth
  and nothing bounded *data* depth, so a recursive value a few million deep aborted the host during
  teardown, **after the program had finished** (**INTERP-DROP-1**). That violates this project's own
  `ref.rule.runtime.faults-are-diagnostics`. Fixed by an iterative teardown on the variant payload.
- **CONTAIN-TOCTOU-1 — closed on 2026-09-27 by FS-RACE-1 (V2 P5c).** Containment was check-then-open:
  a *concurrent* writer into a granted directory could swap a checked path for a link in between, and
  the V2 testers' race did it (75 of 150 runs wrote outside the grant, plain and `--sandbox`). This
  section once called it an accepted residual whose fix, `O_NOFOLLOW`, the project refused as
  platform-dependent. It was built instead: `delulu-runtime/src/beneath.rs` opens the approved
  canonical path one component at a time from the filesystem root and follows no link (`openat` with
  `O_NOFOLLOW`, `O_PATH` on Linux; `NtCreateFile` relative to the parent's handle with
  `FILE_OPEN_REPARSE_POINT` on Windows), and every file effect goes through it. Keep the deployment
  rule anyway, as defence in depth — grant directories only the program's own user can write — and
  hardlinks remain their own documented case (`docs/DEPLOYMENT.md` §5).
- **The same-uid boundary is category 7 and cannot be closed by code.** To the kernel, a process
  running as your user *is* you. Strict anchored-root mode raises the bar (and, since 2026-08-10, is
  usable, audit-recorded and `doctor`-checkable) but its own residual is a same-user-writable policy
  file. The real boundary is a **separate OS account** — verified with a real second UID, and written
  up with the exact commands in [`docs/DEPLOYMENT.md`](docs/DEPLOYMENT.md).

- **V2's findings (2026-09-17 onward), each witnessed failing on the old code and fixed;
  `V2_LOG.md` has each in full.** **GUARD-SCOPE-1**: Guard path rules matched by exact equality, so a
  seal on a directory sealed the entry and nothing inside it. **GUARD-ALIAS-1**: the broker and the
  Guard judged the *lexical* path while the filesystem followed a junction or link — both now decide on
  the pinned, resolved path. **FS-RACE-1**: above. **AUDIT-WRITERS-1**: several writers each cached the
  chain head and broke an untampered chain — one append lock, and catch-up under it.
  **AUDIT-LOCK-TAKEOVER-1**: that lock was taken over after five seconds, so a writer that was only
  slow lost it mid-append — now the operating system's lock, never taken over. **SANDBOX-STOP-1**: a
  ceiling that stopped a guest went unnamed, and exits disagreed with reports. **SANDBOX-CPU-LATE-1**:
  Windows' job time limit fired at about twice the budget — the host now polls the job's accounting.
  **GUARD-STALE-1**: an old denial answered for a new request. **VERIFY-FABRICATED-1**: `Secret.verify`
  under a lease returned a made-up `false` — now computed by the broker, Guard-gated per secret.
  **SECRETS-STALE-1**: the broker never re-read a secret stored while it ran. **JSON-EXIT-1**: `--json`'s
  fallback envelope said exit 2 and "usage" for every failure. **ADAPTER-SPELL-1** (2026-09-28, the
  first cloud routine run): a hardware driver's signature was checked on `./NAME` and the driver started
  as `NAME` from `PATH` — a pinned key vouched for a file that never ran; now resolved once, and that
  file is both verified and started. **CONFIRM-ORDER-1** (2026-09-28, routine run 2, PS-E-01): the
  host's FIRST channel frame was the program, so a guest that never confined itself had already
  received it — now `/3`, the program sendable only from `boundary.rs`'s `Confirmed`. And, from that
  run's red-team pass: **GUEST-WAIT-1** (a failed channel's guest was waited for, not ended),
  **RAN-SENT-1** (`ran` meant confirmed, not sent), **GUEST-TEXT-1** (a guest's words forged audit rows
  and filled the chain), **PIPE-WRITE-1** and **PIPE-FLOOD-1** (an external launcher's pipes unbounded).
  **Routine run 3 (2026-09-29, PS-E-03), each red under an escaped guest — a child applying the guest's own
  lock-down, then raw calls:** **GUEST-SOCKET-1** (UDP, netlink and Unix sockets, and a connect to the
  operator's own socket, while every Linux report said `network: only the channel` on a TCP-only rule),
  **GUEST-PROC-1** (another process's `environ` through `/proc`), **GUEST-DEV-1** (the operator's terminal
  through `/dev`), **GUEST-SYSCALL-1** (memfd, io_uring, userfaultfd, pidfd, the new mount API, a user
  namespace through `clone`); **HOST-DUMPABLE-1** (a serving host's `environ` read by a process of the
  same user — witnessed as a non-root user, since root reads everything); and **GUEST-TIOCSTI-1** (the
  operator's terminal is the guest's controlling terminal, and `TIOCSTI` typed into it — the escape class of
  CVE-2017-5226; the rule compares 32 bits, because the kernel truncates the command); and
  **GUEST-SIGNAL-1** (signals to any process of the same user — its host's group, or `kill(-1)`); and
  **GUEST-PROCESS-1** (the same processes' limits, priority, CPUs and scheduling, changed by pid); and
  **LANDLOCK-TRUNCATE-1** (below Landlock ABI 3 the report said writes denied: the posture matched "no file
  writes" INSIDE "no file writes but truncation" — a pin written to prove H5 held went red).
  **Routine run 5 (2026-09-29, PS-E-04): LAUNCHER-SPELL-1** — `external:NAME` left the lookup to the
  operating system, whose `PATH` search honours `.`, so a `NAME` planted in the working directory ran while
  the report named `NAME`: ADAPTER-SPELL-1's shape again, one feature later. Now `resolve_driver` resolves
  it once, the bytes are hashed and reported, and on Linux the descriptor hashed is the file started.
  **TERMINAL-TEXT-1** (the same run): a PURE program — no effect, no grant — wrote escape sequences to the
  operator's terminal through `assert_eq`'s values (title, line erase, a forged `sandbox:` line; OSC 52
  sets a clipboard), and the same bytes came through a refusal's quoted path, a test's name and a quoted
  source line. Found by asking where a guest's standard error goes. Escaped at the printers now.
  **Routine run 6 (2026-09-30): FRAME-DRIP-1** — every channel reading a peer DeluluLang does not trust
  bounded each READ and none the frame: a peer sending one byte just inside the read deadline held it open for
  ever. On the broker daemon (one connection at a time) a `Status` behind a client dribbling one byte every 2 s
  waited 23.7 s, its whole life — though IPC-1's fix (2026-08-08) had recorded the indefinite hang closed and the
  serve loop's comment promised a dribbler dropped; on a foreign call, foreign code dripping its reply held the
  host past 20 s. `delulu_runtime::channel::Within` owes each frame whole (D-V2-73). The same run closed
  PS-E-04's Windows window (D-V2-74): the launcher was hashed through a `File::open` that shares deletion, so a
  launcher renamed over while it was hashed was started — now held sharing reads only until the run ends.
  **REQUEST-HANG-1 and PROBE-DRIP-1** (the same run, D-V2-75): `brokerd::request` — every custody op of a daemon
  run and every operator command, the e-stop's revoke among them — waited without a bound on a broker that accepted
  and never answered; and the dead-man probe's 1 s bound was per read, so an answer dribbled onto the broker's socket
  kept an arm moving after an e-stop that printed "revoked" (found by the red-team pass on FRAME-DRIP-1, whose own
  record had called the probe bounded). Both owe the whole answer within a bound now. The same pass found
  **BROKER-RELDIR-1**: `broker start` with a relative state dir spawned the daemon INSIDE it with the same relative
  words — it served at `st/st`, the caller said "did not come up", and the daemon was left running (fixed: made
  absolute at the edge). Its other findings — an unbounded reply write, the registry's unbounded connections and
  crash, a FIFO in the audit directory — are RW 4.35–4.40, each re-run by the head chef or marked code reading.
  **REPLY-HOLD-1** (RW 4.35, closed by routine run 10, D-V2-86): the daemon's REPLY had no bound — a client that asked
  for a large answer and never read it held the one-connection loop, the e-stop's revoke behind it; the whole reply is
  owed within 5 s now on every OS (Windows by the pipe's own quota accounting, after a first design failed on the
  runner). **ANSWER-HOLD-1** (RW 4.37, routine run 11, D-V2-88): the same hole on the sandbox's own channel — the host's
  answer to a guest had no bound, so a guest that asked for a file's text and read nothing held its host with nothing to
  end it (a guest that is not reading spends no processor time); every guest socket has a write deadline now and each
  answer is owed whole within the frame deadline. The registry's was closed the same run (**REGISTRY-BOUNDS-1**, D-V2-76): one idle connection stalled every client and
  `Content-Length: 18446744073709551615` crashed `delulu-registry serve` — a thread per connection and `Limits` now.
  And **AUDIT-FIFO-1** (D-V2-77): a FIFO named like a day log hung every reader of the audit chain, `broker start`
  included — ATTEST-FIFO-1's shape in the audit; read only if regular now. **The secret store had it too** (routine
  run 7, RW 4.38's rest): the daemon re-reads the store before every secret operation on its one-connection loop, so a
  FIFO there held the e-stop's revoke; and a FIFO with a READER would have received the store's secrets on `secrets set`.
  One shared reader now (`audit::read_regular`), and a write that judges what it opened before it truncates.
  **Routine run 8 (2026-09-30): SCOPE-HIDDEN-1** — `authority --grants` named `fs.read=./data` alone for a program that
  also read `./secret` through a helper's `r: Root`: the scope walk matched the receiver `root` by name and printed a
  placeholder only for a kind with no literal. The runtime refused the unnamed path; the review list under-reported. A
  hidden site now leaves its kind's placeholder beside the literals (D-V2-81).
  **Routine run 12 (2026-10-05):** a macOS guest had **no memory ceiling** — macOS refuses `RLIMIT_DATA` — so one
  allocating without end ran until another ceiling ended it (red on a runner); the host samples its peak footprint every
  5 ms now and ends it (D-V2-90). And **RUNDIR-PERM-1**: every macOS sandboxed run printed a false "not owner-only …
  this filesystem does not enforce POSIX permissions" — the host made the run's directory 0755 and the guest could not
  narrow it; made 0700 by the host now, never adopted (D-V2-91). And **SILENT-QUEUE-1** (RW 4.40, D-V2-94): N clients
  that connected to the broker and said nothing delayed every client behind them — the e-stop's revoke included — by
  about 5·N s (six held a `Status` 30.6 s); each connection is read on a thread of its own now, and only whole requests
  reach the one handler.

**The search key that found four of the 2026-08-10 defects, worth applying to anything new:** a
security decision made on an **unnormalized or unresolved representation**, walked past by a different
*spelling* of the same thing — a dangling link, a `..` left in a comparison, a relative `PATH` entry,
a relative guard pattern. Ask it of every string compared to decide a security outcome: **what else
spells the same thing?**

- **2026-10-09 — AUDIT-REFUSAL-1: the chain said a refused command was allowed** (routine run 15). The broker records
  `use allow` for a device's identity; the run's envelope refused the command afterwards, on stderr only — three refused
  commands read as three allowed uses. Fixed: a `deny` citing the `allow` it overrides (D-V2-100). **AUDIT-SEQ-1** (the same
  run, RW 4.44): the daemon counted from 1 on every START and a sandboxed run's host numbered "last + 1" outside the lock —
  one verified chain read `1, 2, 3, 1, 2, 3`, and `audit export --since` dropped a revocation. Closed the same run
  (D-V2-102): the log settles each seq under its lock, and the daemon takes the chain's next seq as a floor. **Its
  residual, RW 4.48, closed 2026-10-10 by routine run 16 (D-V2-105)** — the daemon holds the lock from that floor to its
  write (2–3 wrong references in 72 parallel runs before, 0 after); and **AUDIT-DAY-1** the same run: a record stamped before
  midnight but written after another writer's post-midnight record was filed in the earlier day's file, and the whole chain
  read as broken — filed under the later of its day and the chain's now.

- **2026-10-09 — ACTOR-CUSTODY-1 (HIGH, RW 4.47) — closed 2026-10-10 by routine run 16 (D-V2-103)** — found by run 15's
  red-team pass: an actor's worker interpreter had no custody and no device broker, so under daemon custody a revocation did
  not reach an actor's uses and none was recorded — and in EVERY mode its actuator commands were answered `Ok` without
  reaching a device (no lease, no rate bound). Each worker now holds a custody client for the run's node and shares the
  run's brokers; five witnesses, red first. **Its sibling, PLUGIN-CUSTODY-1 (RW 4.50), witnessed and closed the same run
  (D-V2-104):** a plugin export's nested interpreter had a fresh allow-all custody and no device broker — and under the
  daemon no plugin could be called at all (PLUGIN-DAEMON-1: the daemon's custody never answered liveness, so every call was
  `Revoked(0)`); fixing that made the unrecorded uses reachable, 0 of 2 in the chain. It shares the host's custody now.
- **2026-10-10 — CLOSURE-SCOPE-1 (HIGH, RW 4.55) — found and closed by routine run 17 (D-V2-107)**, from its red-team pass: a
  closure resolved its function names in the module of the interpreter that CALLED it, so a host callback passed to a Verified
  plugin export ran the plugin's same-named function with the callback's captured capabilities — a plugin loaded with no grant
  wrote its own file through the host's `FsWrite`, and read a broker-held secret's plaintext. A closure carries its home module
  now. **The search key: a name resolved against "the current interpreter" is resolved against whoever is running — ask which
  module a piece of code was WRITTEN in, and resolve there.**
- **2026-10-10 — RW 4.56 (the same pass's F-07) — closed the same run (D-V2-108):** revoking a plugin's node let its running
  export go on commanding an arm (96 of 120 commands after the revoke) while the CLI said "before the next use"; the node was
  checked only at the export's CALL. A gate on the plugin's node now stands at each use.
- **2026-10-11 — RW 4.59 (FIRST-BEAT-1) — closed by routine run 18 (D-V2-110):** a guest's devices started when it was SENT its
  program, so the guest's own check of that program counted against its actuators' first heartbeat — a program whose check
  outlasted the beat lost its arm before its first command in a guest, and not unsandboxed. Seen once as a 178 ms macOS stall
  on a small program; made red on every OS by growing the program. The devices start at the guest's first request now.
- **2026-10-11 — the run's own fixes, broken by its red-team pass within the hour (routine run 18):** **F1/F2** — RW 4.46's first
  fix read refusals from the run's 64-record egress log, so from a run's 65th request on no refusal reached the chain and the
  `special-use` monitor was walked past (fixed: the call's own outcome); **F3 (HIGH)** — RW 4.59's late device start moved the
  e-stop's first look past it, and an operator's revoke made during the guest's compute let 8–13 of 300 commands reach the arm
  (fixed: the first e-stop check is synchronous at the broker's construction). Neither may be restated as "the fix held".
- **2026-10-11/12 — RW 4.61 (the red team's F5/F5b; HIGH for the guard) — closed by routine runs 18 and 19 (D-V2-114, D-V2-115):**
  with another writer holding the audit chain past its wait, `guard bypass on` answered `ok` and was in force with no record — a
  guard downgrade the chain could not account for — and so did policy edits, approvals, requests, a monitor's dead-man arming
  (`armed at seq N` for a seq with no record), redemptions, renewals, `Secret.map` and a key rotation. Twelve handlers; the red
  team named eight, and reading every `record_op` against its handler found four more. A loosening is undone and refused, a step
  whose answer would claim a record is withdrawn, a tightening stays in force and says so — never "the guard held".
- **2026-10-12 — SECRET-HIDDEN-1** (routine run 20, found while building P9-01): `delulu authority --grants` named no secret for a
  program that reads one under a computed name (`root.secret(name)`) — the report said `secrets: []` and the run refused DL0703 at
  that call. SCOPE-HIDDEN-1's class (D-V2-81) in the one kind its fix never reached: the walk had marked the kind hidden and nothing
  read it. The list carries `secret:NAME=VALUE` now. **One fix does not close a class — and a hidden mark that nothing reads is a
  fix half-made.**
- **2026-10-09 — HTTP-SCHEME-1** (routine run 15): the daemon's custody gate parsed a host out of `http://host/x` as
  `http` — a plain-http fetch died DL0904 under the daemon where embedded custody returns `Refused`. Two custody modes that
  answer a program differently are a defect even when both fail closed. Fixed: no custody op for a URL the effect refuses
  first.

- **2026-09-30 — AUDIT-TEXT-1: the investigator's and the approver's screens printed an adversary's text raw.**
  TERMINAL-TEXT-1 escaped a program's strings where they are printed live; `audit tail`/`query` (a use's target is a
  path the program chose) and `guard pending` (a request's `why` is the agent's) print them from storage, and did not.
  A leased program's file name cleared the investigator's screen and could forge audit lines; an agent's `why` could
  replace its real request on the owner's screen with another. Escaped per field since D-V2-79 — and `grants tree`,
  `list` and `inspect` the same run (RW 4.42): a delegation's path with a line break forged a node line on the owner's
  screen.

- **2026-10-13 — DEADMAN-BUSY-1** (routine run 22, D-V2-127): the broker's dead-man read the DAEMON's unavailability as its
  holder's silence — the daemon is serial, fired dead-men before the next queued request, and so revoked a healthy monitor
  (and every run under it) whenever one request held it for a period: beats sent in time sat in its queue, and a monitor
  waiting on its own listing could not beat at all. Seen as a CI red (two monitors on Ubuntu, the daemon silent for over
  2 s), witnessed deterministically by holding the audit chain under one request. Fixed: a beat is judged by when it
  ARRIVED (stamped on the reader thread), a monitor waiting on the daemon beats from a thread of its own, and the first
  period starts when the arming is answered (its record could wait on the chain first — `9b0b2f1`). A watchdog
  judged by a serial server measures the server too — ask whose time each second of the period is.

- **DEADMAN-DEAF-1 — a stopped daemon read its own deafness as its holders' silence** (on-demand routine run 7, 2026-10-29,
  D-V2-194, RW 4.87). DEADMAN-BUSY-1 stamped each beat's arrival on a reader thread of its own, and that thread is the
  daemon's. A daemon stopped for three periods stamped the beats waiting in its socket after their deadline, revoked a
  monitor that had beaten 73 times, and told it "this monitor sent no beat". Every dead-man instant is now read from a
  hearing clock that stands still while the daemon was not running. Never soften it back to "judged by when it arrived" in
  wall time: arrival is stamped by the judge, so the stamp measures the judge too. Search key: for every watchdog, stop
  EACH party in turn (the holder, the judge, the judge's every thread) and ask whose time each second of the period was.

- **2026-10-14 — MAP-HANDLE-1** (routine run 24, D-V2-132): under the broker daemon or a lease, `Secret.map` ran its function
  over the EMPTY string — a handle carries no bytes, and `reveal()` of one is `""` — so `s.map(f).expose(d)` printed `f("")`
  where embedded custody printed `f(bytes)`, then exposed that local result with no broker gate or record. Found by reading
  the broker's secret path for P9-04 (d), not by any test: no witness had ever mapped a broker-held secret. Refused in words
  now. **The search key: a value that stands in for bytes held elsewhere answers every reader that does not ask where the
  bytes are — list each reader (`grep reveal`) and ask it.**

- **NET-WILDCARD-1** (routine run 25, D-V2-136): a pattern `net` grant (`*.example.com`) was honored embedded and refused
  DL0904 under the daemon — the broker's use check compared the host by exact string while the runtime matched the pattern.
  Fail-closed, but custody changed what a grant meant. One matcher now (`delulu_broker::validate::host_matches`). Search key:
  every place a grant's string is compared with a use — is it the same comparison everywhere?

- **A Guard rule on a secret's name did not cover its sends** (routine run 25's red team, F1, D-V2-137): a send is gated on
  the pair `NAME@host:port` and rules matched by exact string, so `declassify:K` sealed sealed nothing of `K`'s sends. A rule or
  permit on the name covers them now; a pattern no use can match is refused. Search key: every time a Guard token gains a new
  shape, does every rule written for the old shape still reach it?

- **GUARD-NORM-1 — a seal walked past by the other Unicode normalization on macOS** (on-demand routine run 1,
  2026-10-18, D-V2-156): APFS treats `café` precomposed and decomposed as one name. `realpath` gives an EXISTING file one
  spelling (measured), so GUARD-ALIAS-1's resolution held for files that exist — but a name not yet created keeps the
  spelling it was written in, and a seal set before the file existed was walked past by a write in the other spelling
  (witnessed red on a runner). The Guard compares in NFC on macOS now, nowhere else. Search key: a resolution step that
  fixes a spelling only for what EXISTS leaves every not-yet-created name in the caller's spelling — ask what the
  filesystem will treat as the same name, and compare in that form.

- **RW 4.57 — a run's own root outlived it** (on-demand routine run 2, 2026-10-19, D-V2-157): under the daemon a
  `run --grant …` issues a root for itself, and nothing ever ended it — `[live]` after every clean run, and with it, after
  a kill, every node the run had minted. RW 4.51 (run 16) had asked "does a plugin's node outlive its run?" and fixed
  the plugin's; the run's own node, the widest of them, was never asked. Now revoked at the run's end and reaped by a
  dead-man when the run dies first. Search key: when a fix answers "does X outlive its holder?" for one kind of node,
  list every node the same holder holds — the parent first.

- **MONITOR-CHAIN-1 — a long chain killed a healthy monitor's fleet** (on-demand routine run 3, 2026-10-19, D-V2-158): `monitor
  watch` read the whole chain each poll and beats its dead-man between polls, so once one read outlasted the period its own
  broker revoked `g_M` and every run under it — 250,000 records and the default 2 s, no run misbehaving. RW 4.49 had filed
  the cost as a LOW latency ("≈200 ms at 10,000 records"). Now a poll reads only what was appended, and acts only on records
  that verify. Search key: a watchdog's beat that waits on work which grows with history is a deadline that expires by
  itself — ask of every loop that beats a dead-man what its work grows with. **The writing side had the same class** (RW 4.53,
  D-V2-159): every writer's catch-up re-read the whole chain under the append lock once another had written, so a daemon request
  beside a sandboxed host took 3.8 s at 100,000 records (14 ms now); and every opening read every day file twice (0.2–0.3 s
  there; D-V2-160: the anchor notes where the chain stood, and an opening whose files still measure so reads one line).

- **MONITOR-FRAME-1 — a tree too large for one answer killed a healthy monitor's fleet** (the laptop, 2026-10-19,
  D-V2-161, RW 4.69): the monitor asked for the whole grant tree each poll; every wire frame is capped at 16 MiB
  (`broker_ipc::MAX_FRAME`), and past it the daemon dropped the connection. The monitor took that for an absent broker,
  stopped, and its dead-man revoked everything under it — 550 nodes of another holder's long descriptions did it. Routine
  run 3 had measured the same listing and filed it as a latency (371 ms); the cliff was a constant in the wire code. Search
  key: for every answer that grows with history, find the size limit it will meet and what its client does when it cannot be
  sent — a dropped connection reads as "unreachable", and a monitor that hears "unreachable" stops.

- **WASM-HYGIENE-1 — an inlined lambda read the generic function's variable** (the laptop, 2026-10-19, D-V2-163): the WASM
  backend inlines generic functions and the lambdas passed to them, and looked every name up through all the frames below
  the inlined body — so `apply(fn(v) { v + n }, 3)`, with `apply` declaring its own `n`, read that one: 103 on WASM, 4 on
  the interpreter, silently. The 50,000-program differential gate never generated a lambda. Search key: wherever code is
  moved to where it is used (inlining, macros, templates), its names must still mean what they meant where it was written —
  and a differential fuzzer only covers the shapes its generator writes.

- **WASM-HYGIENE-2 — an inner block's function value replaced the outer one** (on-demand routine run 4, 2026-10-19, RW 3.8):
  the same backend keeps locals in one table and function values in another, and a block opened a frame in the first only,
  so `let f = fn…` inside an `if` or a `while` body replaced the outer `f` for the rest of the function — `2 / 1` on the
  interpreter, `2 / 2` on WASM; on `master` before RW 3.4 too (the `if` form). Found while verifying WASM-HYGIENE-1's fix,
  which had asked which frames an inlined body sees and not whether each block opens each kind of frame. The line above
  said the gate never generated a lambda, and the generator stayed as it was: it binds, calls and shadows one now, its count
  asserted. Search key: when names live in several tables, does every scope push and pop each one? — and when a note says
  a generator cannot write a shape, teach it the shape in the same change.

- **WASM-IFTY-1 and WASM-INTERN-1 — a guess and a walk that missed a form** (the laptop, 2026-10-20, while building the WASM
  `List`, D-V2-164, RW 3.15, 3.16). The backend typed an `if` before compiling it, from a context-free guess in which every
  variable was `Int`. Two `Str` variables built a module wasmtime refused as invalid at run time, after the backend had
  claimed to compile it. Its string collector walked every expression form but lambdas, lists, records, fields and
  indexes, and codegen `expect`s a collected literal, so a literal in a lambda was a Rust panic. Neither showed in the
  50,000-program differential: its programs bind no `Str` to a variable an `if` returns, and write no literal inside a
  lambda. Search keys: a type known before compiling is a guess, so set it from what compiled. A walk over an enum must
  name every variant or say why not, and its consumer should refuse rather than `expect`.

- **WASM-SHORT-1, WASM-NEG-1, WASM-REFUSAL-1, WASM-OUTPUT-1, RAND-SPAN-1 — the WASM engine's faults, refusals and output,
  held to the interpreter's** (found by on-demand routine run 4's verification and red-team pass, 2026-10-19; its fixes
  were lost with the VM when the usage limit hit, and the laptop redid them from its run log, RW 3.10–3.14). The engine
  computed both sides of `&&`/`||`, so it faulted where the interpreter short-circuited. Its `-x` was a bare `i64.mul`,
  which wraps on `Int::MIN`. After a host refusal the guest ran on with a placeholder, and the trap that followed was
  reported instead of the refusal. The CLI printed the engine's captured output only on success. The interpreter's
  `rand.int` computed `hi - lo` in `Int`. **The 50,000-program differential saw none of them.** Its generator wrote no
  `&&`/`||`, no negation and no host refusal, and it compares a fault with a fault, not the output printed before one.
  Search key: a differential is as wide as its generator and its comparison. For each defect class, ask whether
  the generator can write it and whether the comparison can see it.

- **WASM-OOM-1 — an exhausted WASM memory read as an overflow** (on-demand routine run 4, 2026-10-19, RW 3.9): RW 3.4's
  `__alloc` trapped with `unreachable`, and the host had long read every `unreachable` as the arithmetic helpers' overflow
  (`DL0901`) — so a string doubled past WebAssembly's 4 GiB (a budget above 4 GiB lets a program get there) was "integer
  overflow" in a program with no arithmetic. Search key: a new user of a shared signal inherits that signal's existing
  meaning at every reader — before emitting `unreachable`, an error sentinel or a status code, read what its readers say
  it means.

- **TREE-STATE-1 — the tree said live where the broker said expired** (the laptop, 2026-10-19, D-V2-162): `grants tree` drew
  each node in its own state, so a child of an expired grant read `[live]` while `list`, `inspect` and every check treated it
  as expired — the comment above `effective_state` already said such a report is worse than none. Found while paging the
  tree for RW 4.70, with a second: the same render scanned every node for each node's children (10.9 s at 16,000 nodes, the
  serial daemon held). Search key: when two surfaces show one fact, does each compute it the same way?

- **LEASE-DROP-1 (RW 4.68)** (on-demand routine run 2, 2026-10-19): `run --lease` refused twelve local grant kinds by name
  and dropped three — `plugin=`, `compute=`, `exec.native` — in silence; `plugin=` then met DL0703 asking for the flag the
  operator had passed, and a comment claimed compute was refused by name. The refusal list's own comment named the class
  ("a refusal list is a skip branch wearing a disguise") and the list still fell behind. Now every kind is asked by a
  witness generated from the grammar the binary publishes (`delulu toolchain --json`). Search key: a list that names
  what to refuse needs a generated witness over everything it could name.

- **EQ-RECORD-1, DISPLAY-CYCLE-1, MSG-CYCLE-1 — a value can hold itself** (the laptop, 2026-10-20, RW 2.13–2.16):
  `Value::eq` had no arm for a record or a map, so `p == p` was `false` although the checker admits it (the doc
  above `eq` promised structural equality for whatever `==` accepts — the checker's rule and the runtime's had
  drifted). Fixing it meant asking what a structural walk meets: `n.next = Some(n)` is a legal program, and `str` of it
  already overflowed the stack and killed the process. So did sending a `recover`ed self-referencing graph to an
  actor (MSG-CYCLE-1, closed by D-V2-165 — and `--debug-rcaps`, built on spec §6.2's *refcount==1*, called that legal
  graph a compiler bug: a proxy criterion had drifted from the guarantee it stood for). Search keys: when the checker admits an operation, does the runtime answer it for every
  type it admits? And every recursive walk over runtime values (display, equality, a boundary's conversion, a
  uniqueness check) needs an answer for a cell it is already inside — the mutable cells (`List`, `Map`, `Record`) are
  where a cycle closes.

- **ROOT-RESOLVE-1 — a capability's root was resolved again at every use** (on-demand routine run 5, RW 4.72,
  D-V2-167): FS-RACE-1 made the walk below a scope's root refuse a link that appears after the check, and every check
  still canonicalized the ROOT afresh — `pin_fs`, `resolve_in_scope`'s on-disk gate, `beneath`'s check. So a narrowed or
  sub-minted handle whose directory was swapped for a link went where the link went, past every check, because each
  compared the target against the root's NEW resolution. A file capability now carries its `anchor`, the resolution its
  mint or narrowing made, and no use resolves the root again. Never soften it back to "re-resolve and compare": a check
  that resolves both sides at use time decides on whatever the root became. Search key: for each containment check,
  ask which side is resolved when — and whether the side treated as fixed is really fixed.

- **DWX-FLAGS-1 — a second route through a command dropped its flags** (on-demand routine run 5, RW 3.19): `run` checks
  and applies its custody, lease and trace flags on the source path, and dispatches a `.dwx` to its own function first,
  which read four of them. `--broker daemon` and `--lease` ran an artifact under no custody, in silence. The sandboxed path
  had been the same until PS-B-05 gave it an allowlist. Search key: for every command, list each route its dispatcher can
  take, and ask of each route which flags it applies — an allowlist per route, never a list of refusals.
  **Since 2026-10-21 the `.dwx` route applies them** by the source route's own functions (`lease_for_run`,
  `custody_for_run`, the trace helpers) — never a copy.

- **ARTIFACT-CLAIM-1 — a hash that leaves out the section it describes binds nothing in it** (the laptop, 2026-10-21, RW
  4.73): a `.dwx`'s `code_blake3` hashes the module with its `delulu:authority` section excluded, so the effects the
  section declares could be edited in place — five bytes for five, nothing recomputed — and the artifact still said
  "authority verified" and ran its undeclared writes (each still under its grants: no authority escaped, the words did).
  Fixed by enforcing the claim, not by hashing it: a signature says who built an artifact, not that its claim is true.
  `run` now refuses the first effect the manifest does not declare (DL1202), at the host's custody gate. Never soften it
  back to "the hash binds the manifest". Search key: for every integrity check, list what the hashed bytes exclude, and ask
  of each excluded field whether anything downstream trusts it.
- **NET-PATH-RECORD — a gate that records before the check it trusts attests what that check refuses** (the laptop,
  2026-10-21, P9-05, D-V2-169): under the daemon the custody gate runs before the effect's own first check, and the broker
  judged a `net` use by its host alone. So a request for a path outside the grant's patterns was recorded `use allow` and
  then refused at the call (DL0904). The chain said "allowed" for a use that never happened, with no path to tell which.
  Fixed by sending the path with the use, having the broker judge it, and naming it in the record (`url_path`). Never move
  the path judgment back to the effect alone while the gate records. Search key: for every record a gate writes, list the
  refusals a LATER check can make, and ask what the record says for each.
- **POP-WALK-1 — a pinned refusal names its reason; read it before you lift the pin** (the laptop, 2026-10-21, RW 3.4,
  D-V2-171): `list_parity.rs` pinned `pop` as refused on WASM, with its reason beside it: a `pop` and then a `push` reuse a
  slot a walk could still read. Making `pop` compile turned the pin red. Read rather than deleted, it named a real
  divergence: a program popping and pushing inside a `for` printed `1239` on WASM and `1234` on the interpreter, and
  `map`, `filter`, `fold` and `find` diverged likewise. Fixed by giving each walk that runs code a private copy of the
  slots in a module that pops. Never answer a red pin by deleting the case: replace it with what still stays outside, and
  build what it warned of first. Search key: before widening anything a test refuses, read the refusal's comment.
- **MATCH-NEST-1 / MATCH-EXHAUST-1 — a structural walk's `_ => {}` swallows the forms it never names, and a guarantee's
  words must be backed at every depth** (the laptop, 2026-10-22, RW 3.22 and 2.20, D-V2-172).
  - The WASM `compile_arm` bound a constructor's field only when its pattern was a name. `_ => {}` passed over a
    constructor or a literal there, so `Some(Blue)` took `Some(Red) => …`, silently. Nothing refused it, because
    nothing looked.
  - The checker had the same blind spot one layer up: it named the top-level constructors and stopped. The interpreter
    nevertheless says *"checker guarantees exhaustiveness"* when no arm applies.
  - Ask of every recursive walk: which forms does its catch-all arm drop, and is dropping them the meaning or an
    accident? Before trusting a guarantee a message states, find the code that makes it and check every depth.
  - A bounded search that runs out must refuse, never pass. The first version passed a 400-arm match it could not
    finish, and that match was not exhaustive.
  - Search key: `_ => {}` in a walk over patterns, types or expressions.
- **DATA-DEPTH-1 — a bound on call depth is not a bound on data depth: every walk over a value a loop can build must be
  iterative** (the laptop, 2026-10-22, RW 4.74).
  - `MAX_DEPTH` and the 512 MiB `delulu-main` stack bound recursion in the program. A `while` loop builds a value as
    deep as memory allows.
  - INTERP-DROP-1 made teardown iterative and stopped there, so `display`, `eq`, the WASM host's rebuild and its
    descriptor parser still recursed. `str` of a 300,000-link list killed the interpreter; 100,000 killed the WASM host.
  - When one walk over a value is fixed for depth, list every other walk over the same value (`actors.rs` and
    `channel.rs` remain, RW 4.75).
  - Also: a pair of tests can lock a cycle and never lock sharing. A cell held twice side by side, as opposed to inside
    itself, was untested under the old recursion too (M777, M785).
  - Search key: `fn …(&self` on `Value` calling itself, `Value` walks in `reify.rs`, `actors.rs`, `channel.rs`.
- **CLOSURE-SEND-1 — what the checker judges and what the runtime does must be computed from one set** (the laptop,
  2026-10-22, RW 4.76).
  - The checker judged a closure sendable by its free variables. The runtime sent every binding of every scope it was
    made in: the closure itself when it was bound by `let`, so the walk never ended, and values it never reads.
  - Now both use `rcap_check::closure_captures`. When a static judgement licenses a runtime act, make the act read the
    judgement's own set, never a wider one computed separately.
  - Also, once more: a mutant run's control must rebuild every artifact the mutants rebuilt. A stale `delulu.exe` holding
    mutant M791 made a correct change look broken.
- **GC-MAP-1 — a walk written before a kind existed drops that kind into its catch-all: name every kind** (the laptop,
  2026-10-22, RW 4.77; HIGH, silent data corruption).
  - The cycle collector's marking `match` named the four kinds that held values in July and ended `_ => {}`. `Map`
    arrived in September and fell there, so a sweep emptied a live list held in an actor's map: `{k: []}` for
    `{k: [1, 2, 3]}`.
  - Now the `match` names every `Value` kind, so the compiler asks the next kind's author where it goes.
  - When a type gains a variant, grep for `_ =>` in every walk over it. Better, make those walks exhaustive, so adding a
    variant is a compile error in each.
  - Search key: `_ => {}` in a `match` on `Value`, `Ty`, `TyDesc`, `MsgValue`.
- **GENERIC-RIGID-1 — the effect row escaped through a generic** (2026-10-24, D-V2-184; found by a Haiku 5.5 test
  agent holding no authority). A generic's parameters were flexible inference variables inside its own body, so
  `coerce[A, B](x: A) -> B { x }` made an effectful closure pure, and a function `authority` called pure printed. Inside
  the body that declares them, `T` and `e` are rigid: the caller picks them, and the body must hold for every pick. Never
  soften this to "the body may refine a generic". Search key: `make_genv` / `make_body_genv`, `fresh_rigid_type`.
- **A laundering witness must parse** (2026-10-24). F-3, F-3b and F-4 had two statements on one line (DL0209) since
  they were written, and met their codes through the parser's recovery. A refusal from a repaired program proves nothing
  about the program the test names. `rejects_with` now asserts no DL01xx or DL02xx.
- **RUN-PIN-1 — the supply-chain gate held only where nothing runs** (on-demand routine run 6, 2026-10-25, D-V2-186; HIGH).
  A dependency that breaks its authority pin, or carries none, was DL1001 under `check`, `build` and `lock`, and `run` ran
  it on every engine and in the sandbox; `build --target wasm`, `test`, `deploy plan`, `publish`, `add` and `sandbox
  policy` went ahead too. Their loaders checked types and never called the pin check. Every route that runs, ships or
  plans a package calls `supply_chain_gate` now. Never soften this to "the pin is a build-time check": a pin is enforced
  wherever the dependency's code can run. Search key: `resolve_workspace(` without `supply_chain_gate` on the same path.
- **RW 4.79 — a record says what happened, not what the first judge asked would have allowed** (on-demand routine run 10,
  2026-10-31, D-V2-195). A capability may hold less than its node, and every gate asked the custody first: under the daemon
  a write or a request the program's own capability refused left `use allow` in the chain (19 of them across seven calls
  and three routes), and a Guard rule was asked about a read that could never happen — DL1410 told the agent to request a
  permit for it. Now a verdict that needs nothing from the custody (the capability's, `prim::capability_refusal`) is made
  before the custody is asked, and the custody is TOLD it: one `use deny`, `refused_by: capability`. A refusal that needs
  the custody's answer (the egress client's, an envelope's) still follows it as an overriding `deny`. Never soften this to
  "the effect re-checks anyway": the chain is what a monitor and an auditor read, and never let a capability refusal go
  unrecorded either — a monitor's `denies=N/MS` counts it. Search key: `check_at(` reached before `capability_refusal`.
- **RW 4.67 — a sent secret leaves no copy of its bytes behind** (on-demand routine run 12, 2026-10-31, D-V2-196). Under
  the daemon a secret's bytes enter the run only to be sent, and the copies on the way to the wire are made by code that is
  not ours: the copy run 25's red team found, and run 12 read again by scanning the run's memory, was hyper's serialized
  request, in the arena of reqwest's runtime thread. No call site can clear a buffer it never sees, so the rule is the
  allocator's: while a `delulu_runtime::scrub::Window` is open, the `delulu` binary zeroes every block it frees, on every
  thread. Never soften this to "the runtime zeroes its own copies" — that was P17-F's stated limit, and the copy that stayed
  was not ours. A new path that hands a secret's bytes to code outside the runtime opens a window around it. Search key:
  `send_secret(` or `reveal()` with no `scrub::Window::open` around the call.
- **ESTOP-QUEUE-1 — a revocation goes first** (on-demand routine run 14, 2026-10-31, D-V2-198). The daemon is serial,
  and on a held audit chain each request waits up to 5 s for its record, so an e-stop in the same line as everything else
  waited out the whole queue: behind four, `grants revoke` answered DL1401 at 15 s ("start it with `delulu broker
  start`") and landed at ~25 s. A revocation now has a line the handler reads first, and dead-men are judged as of the
  earliest arrival still waiting. Never put revocations back in the ordinary line, and never judge a dead-man by a
  revocation's own arrival — a beat that arrived in time waits behind it. A new request kind that only narrows (a stop of
  any sort) belongs in `ReqBody::is_revocation`. Search key: `is_revocation` and `revocations.try_recv`.
- **LATE-LET-1 — a closure reads each name as the checker resolved it** (the laptop, 2026-11-01, D-V2-199). A `let` is
  not recursive and binds a new name, but both engines read a closure's names in the scopes it was made over, where a
  later `let` bound them. A function `authority` called pure printed, and a `Secret.map` callback printed a plaintext
  secret with no `Declassify` (C88's shape, R-4 and R-2 again). Never move a `let` back into a scope a closure holds,
  however tempting one scope per block is (A14), and never copy a closure's scopes at its making: its maker's `var`s are
  shared by reference. Search key: `define(` into an `Env` that `Expr::Lambda` captured, and a `callables` or `scopes`
  insert in a `let` without `Cx::bind_after`.
- **LOCAL-CALLEE-1 — a call through a local reaches what the local holds** (the laptop, 2026-11-01, D-V2-200). The
  interpreter called a local only if it held a closure, so a plugin's export in a local named like a module function
  called the function instead, and a program `why Write` called unable to write, wrote. Never ask "is it a closure?" where
  the question is "does a local bind the name?". A new callable kind must not fall through to the module's functions.
  Search key: `eval_call`'s `env.get(name)` tested against one `Value` variant.
- **CTOR-SHADOW-1 — a name a constructor and a function share is the constructor** (the laptop, 2026-11-01, D-V2-201).
  The checker resolves such a name to the constructor of the module's sum type. The interpreter called the function, so
  an effectful `fn Wrap` named like a pure constructor wrote from a program `authority` called pure, with no special
  grant (on the WASM engine too, where the call had no expected type). Every runtime name lookup (`eval_var`, both
  paths of `eval_call`, the WASM `let` and the WASM call) asks in the checker's order: a local, then a builtin, then the
  module's constructor, then the module's generic or function. WASM-BUILTIN-SHADOW-1, the same day: the WASM call asked
  the builtins before a local, so a local `str` was never called there. Search key: `funcs.get(` or
  `funcs.contains_key(` reached before `ctors.contains(`.
- **INDEX-TARGET-1 — every walk of an assignment walks its index** (the laptop, 2026-11-02, D-V2-205). `xs[e] = v`
  evaluates `e`, and every walk of `Stmt::Assign` read only `v`: the checker (a function it called pure printed), the
  reference-capability pass (a `consume` there was never seen), `--within` (*within* for a write it judges *exceeds*
  one line up), the requirements, the foreign report, the atlas, the plugin list and the editor. Since v1.0.0.
  `LValue::index_exprs` names the indices in the order they run. A new walk of a statement names every part the
  runtime evaluates; never write `Assign { value, .. }`. Search key: `Assign { value, .. }` and a
  `Stmt::Let { value, .. } | Stmt::Assign { value, .. }` arm.
- **RENAME-CAPTURE-1 — a repair that renames is offered only where the new name means nothing in the scope** (on-demand
  routine run 17, 2026-11-02, D-V2-207). The laptop's draft of DL0414's repair renamed an unread `x` to `_x` and called
  it a change to nothing. With `let _x = 5` before it and `_x` read after, the renamed binding shadowed the first, and
  the repaired program printed 1 where it printed 5, and checked clean; a later `var _x` took a write meant for `x`. A
  rename is safe only when the new name is met nowhere between the binding and the end of its block, as a read, a
  write or a binding, a function, a constant or a builtin included (`NameClock`). Witness a rename by RUNNING the program
  before and after, not by checking it. Search key: a `Repair` whose edits insert into a name.

- **A redirect changes a method by the Fetch standard's rule, and a method other than GET never leaves the program's
  origin** (on-demand routine run 18, 2026-11-02, D-V2-208). D-V2-183 made every non-GET a GET on a 301, 302 or 303 —
  right for the one method it could see, POST, and wrong for the next: a moved DELETE would have been re-sent as a GET
  whose answer read as the DELETE's. Only a POST becomes a GET on a 301 or 302 (RFC 9110 §15.4.2–3), a 303 makes every
  method a GET, and a kept PUT, PATCH or DELETE goes to its own origin only (`body-elsewhere`, `method-elsewhere`). Never
  widen either back. Search key: `to_get` and `MethodElsewhere` in `egress.rs`.

- **The pre-launch readings of 2026-12-22 (D-V2-244 to D-V2-258), what they taught.** fifteen passes, two readers at a time who
  had not written the code, about a hundred findings; the project's own tests were green before each.
  - **A guarantee must not rest on a rule with known gaps.** The rule that kept a secret inside `Secret.map` rested on `val`,
    which had gaps on the list (RW 2.56), and was walked past four ways the next day. The run holds it now (copies, and no
    effect while it runs), and holds every program to its checked row (ROW-GATE-1). Never move either back into the checker
    alone. Search key: `sealed`, `in_row`, `closure_apart`.
  - **The report is read by a person, from strings the program chose.** Each new line of a report, and each list to paste, asks
    what a string with a line break, a cursor movement, a comma or a quote does there. A fix for one printer asks every
    printer (`say.rs`). Search key: FORGED-REPORT-1, PASTE-1.
  - **Two readers of one text must be one reader** (MANIFEST-READ-1), and **what runs is compared with what was judged**
    (FLAT-TEXT-1), not made again by another rule.
  - **A grant is its whole entry.** Wherever `host_of` or a name is taken from a grant, ask what happens to the rest of it
    (SPECIAL-PATH-1). Wherever a check is asked once, ask what happens next (REDIRECT-GUARD-1, LOOP-COND-1).
  - **A pinned test may be right and the new fix wrong**: twice a fix here was the mistake (a comma in PowerShell, `kernel=` twice),
    and the old test said so. Run the claim before changing the test.

### 11.5 Operational traps, recorded because each one cost time

Beyond those in §8: **WSL `nohup setsid` detached jobs do not survive** — use the harness's background
mechanism. **PowerShell 5.1 `*>` writes UTF-16LE** — `iconv` before grepping. **`cargo test` stops at
the first failing target** — always `--no-fail-fast`. **A worktree that shares the main checkout's `CARGO_TARGET_DIR`
leaves its own `target/debug/delulu` behind** (2026-10-19). A rebuild of the same package from the other tree can count as
fresh and skip copying its binary back, so `doctor_cli` on `master` read the launch branch's `2.0.0` against `1.0.0`. Give
a worktree its own target directory, or touch a source file of the binary's crate before testing in the other tree.
**Freeze the tree during verification**; editing
while a suite runs makes the Survey stale and produces three `doctor_cli` failures that look like
product defects.

Added 2026-08-09/10, each paid for the same way:

- **A pipeline's exit code is not cargo's.** `cargo test … | tail` reports the *pipe's* status, so a
  failing suite reads as exit 0. That is how the core-invariance gate stayed red for a day while a
  campaign was described as green (**CORE-SNAPSHOT-1**). Capture `$?` from cargo directly.
- **A gate outside `cargo test` rots silently.** `delulu fmt --check docs/book/samples` is declared in
  `ci.yml` and recorded as passing; it had been failing since the formatter changed its canonical
  effect-row order. Run the *declared* gates, not just the suite.
- **A falsification that does not change the binary proves nothing.** One guard-removal patch silently
  missed (CRLF vs LF in the match text) and the test "passed" against supposedly-broken code — caught
  only because a sibling test failed and the pair disagreed. Confirm the edit landed, not that the
  runner ran.
- **A witness that never ran is not a negative result.** A guard test reported "sealed: no file" when
  in fact `run` had rejected an unknown flag and the program never executed. Check the witness
  produces the *baseline* effect before believing its refusal.
- **Read a document's structure before "fixing" what a checker reports.** The obvious fix to
  SURVEY-HEADING-1 — adding rows to the ledger table — would have made the note go away by *misfiling*
  a 2026-08-03 finding into a 2026-07-24 ledger. The defect was in the checker. A discrepancy marked
  "for a human to judge" means judge it.
- **A stale binary is not evidence.** A background `cargo test` holds `delulu.exe`, so a concurrent
  `cargo build` fails and the next run silently uses the OLD binary.
- **Never quote a `delulu doctor` check-count.** It varies by environment — a state directory or audit
  log that exists adds checks (17 on Windows here, 14 on Linux). Say "all checks pass".
- **A Python heredoc that prints an emoji dies on Windows cp1252 *before* it writes.** One doc patch
  reported two successful replacements and saved nothing. Prefer the editor for Unicode content.

Added in V2 (2026-09-17 → 2026-09-28):

- **Freeze the tree during verification — again.** On 2026-09-28 the head chef rebuilt one crate while
  the full suite ran; that run was void and had to be repeated. Edit nothing and build nothing until the
  suite reports.
- **Regenerate the Survey after the LAST edit.** A regeneration before a final edit leaves four
  stale-map failures (`doctor_cli` three times, and the freshness test).
- **Activated is not executed.** A run counts once its result is read and recorded: `gh run view --log`
  for a run, `gh api …/actions/jobs/<id>/logs` for one job.
- **CI's literal skip token anywhere in a commit message skips the push run** — it happened once, and a
  manual run recovered it.
- **Heredocs mangle backslashes and non-ASCII.** Write patch scripts and commit messages to files
  (`git commit -F`), and look for U+FFFD after any scripted edit.
- **macOS differs where it matters:** unix-socket paths are limited to 104 bytes (keep test sockets under
  `/tmp`); a socket in a directory answers `EOPNOTSUPP` (102) where Linux says `ENXIO`; the clock resolves
  microseconds, and two tests' scratch directories collided until a counter joined the timestamp.
- **Windows 8.3 short names** spell a path differently from its long form, and a CI runner's working
  directory can be an 8.3 spelling: resolve before comparing.
- **Miri is about a hundred times slower** — which is how it found AUDIT-LOCK-TAKEOVER-1. Shrink a test
  under `cfg!(miri)` only where its size is not the witness (D-V2-45); a test whose witness is the wall
  clock is ignored under Miri and runs natively on every push. `miri-slow` jobs get 240 minutes.
- **A test that spends a production limit spends it under Miri too, and `miri-slow` never runs on a pull request**
  (2026-10-22): `a_match_the_search_cannot_finish_is_refused_not_passed` spent the checker's 10,000,000-cell search
  limit — under a second natively, 3.3 hours under Miri — landed green in PR #34, and the next two full runs timed
  `miri-slow (delulu-check)` out. Before landing a test that spends a bound, multiply its cost by Miri's (here about a
  millisecond a cell) or dispatch `-f jobs=miri-slow` at the branch; give the limit a Miri arm (`EXHAUSTIVE_BUDGET`,
  `LOCK_WAIT`) and size the test to the arm compiled.
- **A test's cost under Miri is not its native cost's shape, and a job near its cap is a finding before it is red**
  (on-demand routine run 19, 2026-11-02): `path::tests::canonicalization_laws_hold_on_generated_paths` ran 0.4 s natively
  and 8,119 s under Miri, 71% of `miri-slow (delulu-broker)`'s 3 h 11 min — 46 minutes from the cap, on code unchanged
  since 2026-10-17 (1 h 44 min the run before: the runner moved). A linear search over 400 classes was 42% of its loop
  under Miri; resolving each path four times was most of the rest. Time a job's tests from its own log
  (`scripts/ci-log-summary.py SAVED_LOG --slowest 10`: each `test … ok` line against the one before — Miri runs them one at
  a time), then measure the slow one IN THE VM before choosing a fix:
  `rustup toolchain install nightly --profile minimal --component miri,rust-src` (about a minute), a copy of the test in a
  scratch crate at a tenth of its size, the old form against the new. Do its work once before shrinking it under
  `cfg!(miri)`: here the same 20,000 paths and laws, the loop 2.5x and the pairs 1.9x faster in the VM, and on the next
  runner as slow the test 8,119 → 4,191 s and the job 3 h 11 min → 2 h 01 min (`41416143488`).
- **Measure an OS limit before claiming it** — Windows' job time limit fires late; macOS does not enforce
  `RLIMIT_DATA`, so no memory ceiling is claimed there. A report states only what was measured.
- **A sandboxed run writes its audit records only where the chain already exists**
  (`guest.rs::audit_sandbox`): a test that reads them creates `<state>/audit` first, or it reads an empty
  chain and fails for the wrong reason (routine run 2).
- **A witness that races two writes lets a mutant live** (routine run 2, M8): a fake guest that closed
  its input before reading the host's acceptance let a race decide which write failed, and `ran =
  confirmed` passed the test. A fake peer reads everything it must before it goes away — then the one
  write left is the one the witness is about. Run a mutant more than once when timing is involved.
- **In `sh`, a background command's standard input is `/dev/null`** unless it is redirected from a
  descriptor opened before it (`exec 3<&0; cat <&3 > file &`). A fake launcher that listens in the
  background otherwise hears nothing, and the absence it then "proves" is vacuous — so a capture
  witness also asserts that it captured SOMETHING (routine run 2, PS-E-01).
- **A macOS- or Windows-only defect is witnessed on a runner, off `master`** (routine run 3):
  `witness.yml` runs one test on one runner at a branch — read it red there, then the fix green there,
  then fast-forward `master`. Lint the macOS and Windows code in the VM first (`scripts/check-other-os.sh`). A witness
  run's test lines sit 70–85 lines before its log's end (the cache save and git's cleanup follow), so
  read it with `tail_lines` ≈ 90.
- **`git stash pop` keeps a staged new file staged** (routine run 3): the next `git add <one file>` and
  `git commit` carried it too (`1646c7a`). Read `git diff --cached --stat` before every commit.
- **A green read covers every target that runs the changed code on that OS** (routine run 3): the macOS
  watcher was read green on three targets; a fourth, `sandbox_external_cli`, went red on `master` — the
  watcher's start changed a race's winner and a raw `Broken pipe (os error 32)` reached the operator.
  `witness.yml` takes several targets, or `all`.
- **A probe that parses its own output must fail on an attempt it did not hear** (routine run 3): the
  escaped-guest harness lost its first `NAME=` line to libtest's name line, and a key filter without
  digits dropped `CLONE3` — both would have passed as "nothing reached". Unreported now fails.
- **A pin can find the defect** (routine run 3): a test written to prove H5 already held went red — the
  posture matched "no file writes" INSIDE "no file writes but truncation". Write the pin even when reading
  says it holds.
- **Two checkouts sharing one `CARGO_TARGET_DIR` share `target/debug/delulu`** (routine run 3): the last
  build wins, so the other tree's integration tests can run the wrong binary. Give a worktree its own
  target, or rebuild (`touch src/main.rs`) before testing. And `a && b && (suite) &` backgrounds the WHOLE
  chain — its first commands' output is lost.
- **A records-only commit can go red** (routine run 4): the supply-chain gate reads RustSec as it is on the
  day, not the diff, so an advisory published between pushes reds the next push, whatever it changes
  (RUSTSEC-2026-0315/0316 on `ce4070d`). Witness it in the VM: `cargo install cargo-deny --locked` (about
  four minutes), `cargo deny --all-features check advisories` before and after the fix.
- **A fake peer keeps the protocol it fakes** (routine run 4): the attestation replay test's launcher wrote
  with `cp`, which the protocol forbids — the host reads the document the moment it exists — and macOS lost
  that race once. Witness a race by holding its window open (a `sleep` between creating and filling), never
  by re-running until it shows. **Again in routine run 7:** a fixture wrote the sandbox records' generation as an
  integer where the host writes 64 hex characters, and the export read the fixture's spelling. Beside every fixture
  that fakes what the host writes, keep one witness that runs the host for real.
- **An ignored gate is not in the suite's count** (routine run 4): `delulu-wasm/tests/differential.rs`, the
  two-engine differential, is `#[ignore]`d and runs only in `heavy-gates`, so a green suite says nothing
  about it. A change to either WebAssembly engine runs it by hand (release, 50,000 programs, ~150 s).
- **A comment that names a test is a claim — grep for it** (routine run 4): the doc comment on
  `higher_order_callback_arg` named a pinning test that never existed, and one of the five entries it
  claimed pinned was pinned by nothing (a mutant removing it passed, another check refusing the same programs
  for another reason). A mutant per entry finds such a hole; a green suite does not.
- **A failure message is all the evidence a CI run keeps** (routine run 5, RW 7.17): `estop_cli`'s control test
  went red once on arm64 printing only the program's `REVOKED (operator-revoke)` — a line that says the same for
  every dead probe — while the journal holding the real reason went to a stream the assertion never printed.
  Print the reason with the verdict; a red that cannot be read cannot be root-caused.
- **A new test runs on every OS, and its own assumptions are platform rules** (routine run 5): TERMINAL-TEXT-1
  was OS-neutral code, so it went to `master` unread on the other runners — and its refusal witness asked for
  a path holding `:`, which Windows refuses first as an alternate data stream (DL0904), so the test's DL0703
  never came. The product held; the test was red on `master`. Read a slice's NEW tests on every runner before
  `master` moves, whatever its code touches.
- **A mutant that survives every witness names the witness that is missing** (routine run 5): M16 — the
  relay's last line not waited for — passed four tests, because the relay thread wins that race in practice;
  a launcher that left a writer holding the stream for a second after the guest had gone made it red, 3 of 3.
- **Ask of every string a program chose: where is it printed for a person?** (routine run 5,
  TERMINAL-TEXT-1) — the effect row governs what a program DOES; the terminal it is reported on is outside
  it, and an assertion's message was a way to it for a program with no effects. JSON escapes exactly; a
  human renderer must escape too.
- **`environ` in a `pre_exec` step is not the command's environment** (routine run 5): a step that execs by
  itself (`fexecve`) and passed `environ` started the launcher with none of the variables the host set on
  the command — caught only because a test asserted the launcher's environment. Build the environment from
  the command (`vars_os`, then `get_envs`) before the fork.
- **Hold a race's window open with work the code must do anyway** (routine run 5): the launcher-swap
  witness made the host's hash slow (a 64 MiB launcher) and swapped the path the moment `/proc/<pid>/fd`
  showed the host holding the file — no hook in the product, no re-running; the mutant failed 3 of 3.
- **A deadline on each read is not a deadline on the message** (routine run 6, FRAME-DRIP-1): a peer that sends
  one byte just inside it holds the message open for ever. For every timeout on a channel, ask what a peer
  answering JUST inside it can hold — and test that peer, not a silent one: IPC-1's witness was a client that
  stalled, so the dribbling client the same comment named was never tried.
- **Windows' `/proc/<pid>/fd` is `NtQueryInformationFile(FileProcessIdsUsingFileInformation)`** (routine run 6):
  asked through a handle opened for `FILE_READ_ATTRIBUTES` only — which takes part in no sharing check, so the
  witness neither blocks the host's open nor is blocked by it — it lists the processes holding a file open. It let
  a Windows race witness act at the moment the host held the launcher, never by re-running. And the standard
  library's `File::open` on Windows shares reading, writing AND deletion: hold a file against change with
  `share_mode(FILE_SHARE_READ)`.
- **On Windows a busy broker pipe REFUSES a second client after a second; a Unix socket queues it** (routine run 6):
  `broker_transport::connect` waits 1 s on `ERROR_PIPE_BUSY`, then fails closed. A test that puts a client behind
  another must let it ask again on Windows — FRAME-DRIP-1's broker witness went red there for that reason alone.
- **The VM's 30 GB fills** (routine run 6): cross-target lint builds (3.6 GB) and incremental caches (6.8 GB) ended a
  suite on ENOSPC — delete `target/<triple>` after `check-other-os.sh`, run suites with `CARGO_INCREMENTAL=0`.
- **Install the pinned toolchain before anything else runs `cargo` or `rustup`** (routine run 6): the first
  `cargo` call installs it, and a `rustup target add` started beside it raced the install — the toolchain was left
  with `cargo` "not applicable" and a component conflict, and had to be reinstalled.
- **A string that is STORED is printed later — ask where** (routine run 7, AUDIT-TEXT-1): TERMINAL-TEXT-1 escaped every
  live surface, and the audit chain and the Guard's queue kept a program's and an agent's strings to print a day later,
  raw, on the screens where a person investigates and approves. For every string an untrusted party can put into a
  store, find each command that prints the store for a person.
- **A mutant loop leaves the binary built from its last mutant** (routine run 8): the loop's `cargo test` rebuilt
  `target/debug/delulu` with each mutation, and restoring the source byte for byte rebuilt nothing — a by-hand check
  after it read mutant M71's unquoted host. `cargo build` after every mutant loop, before any by-hand run.
- **Choose a falsifier from the checker's own documented cases** (routine run 8): two filesystem mutations of the
  OpenShell export (an added `/tmp`, a granted read made writable) came back `unsupported` from OpenShell's prover, not
  `exceeds_boundary` — its documentation says it compares only paths both policies name — so neither could ever have
  been red. And read a tool's machine channel alone: its solver's warnings on stderr, merged with the JSON on stdout,
  made every answer "unparsed" on the first run.
- **A flag documented for a command reaches every verb of it** (routine run 8): the dispatcher refuses a shared flag a
  command's help does not document, so documenting `--grant` for `sandbox policy --format openshell` let `sandbox
  status --grant x` through to a verb that ignored it (exit 0) — found by the suite, through a sibling test's changed
  wording. A verb that does not take a flag its command documents refuses it itself.
- **A workflow is dispatchable only once it is on the default branch** (routine run 8): `run_workflow` for a file a
  branch alone has answers 404. A new by-hand workflow lands on `master` with its slice, then runs.
- **A guarantee a report claims needs a witness of its own** (routine run 3): Linux's "killed with the
  host" had been claimed since PS-A-04 and no test killed a host to see it — the macOS witness, written
  for both, was the first; it also proved the death signal with a mutant.
- **A gate that reads the whole resolved graph offline passes only while the cache holds it** (routine run 10):
  `egress_features`' `cargo metadata --offline` needs every platform's crates and a build fetches only the runner's;
  a warm rust-cache held them, until a new stable Rust (1.99.0, 2026-10-01) changed the cache key — four nightlies red on
  every operating system, and a red job saves no cache, so it never recovers alone. A test's precondition belongs in
  the workflow (`cargo fetch --locked`, D-V2-84), never in the cache's luck. A nightly is the only run that sees the
  world change while `master` does not: read every one since the last run, not only the push runs.
- **A socket's write deadline is per buffer, not per call** (routine run 10, REPLY-HOLD-1): Linux applies `SO_SNDTIMEO` to
  each buffer a `write` waits for, so one 4 MiB `write` to a peer that frees a little room every half second stays in
  the kernel for a minute — no check between writes ever runs. Bound the WHOLE write as well as each, and offer the
  transport a bounded amount per call (`channel::Within`, 64 KiB). Witness with a slow reader, not only a silent one:
  the first fix passed the silent client and failed the slow one.
- **A run can end before its records — look at every branch** (routine run 10): routine run 9 pushed `3c2b812` (PS-E-05
  (b)) to its harness branch, dispatched its runner reads and stopped — nothing on `master`, no entry anywhere, and its
  reading inside OpenShell red. Found only by listing every branch's commits `master` lacks; the clone is shallow, so
  unshallow first or every branch looks hundreds of commits ahead. Merge a recovered commit rather than cherry-pick it:
  the runs that read it name its hash.
- **A simulated wall simulates every layer of the real one** (routine run 10): run 9's test simulated OpenShell's wall as
  a seccomp filter and passed; the real wall is also Landlock with no `/proc`, and the guest's check READ `/proc`. And
  `unwrap_or_default()` on a security read turns "could not look" into "no" — here it failed closed, but it hid the cause
  behind a plausible message. Ask the kernel where the kernel can answer (`PR_GET_SECCOMP`); where a file must be read,
  say "unreadable", not "absent". Before trusting a simulation, list the real wall's layers from a real run's evidence.

- **A way out that a refusal names is a promise — run it** (routine run 11): since D-V2-59, `hostile-agent`'s DL1408 told
  the operator "an external launcher whose attester vouches for it", and no attestation could ever meet a property — the
  level-3 answer was `unknown` whatever was signed. A refusal's advice is a claim about the code, like a comment that
  names a test (run 4): for each way out a message offers, a witness that takes it.
- **A bound on one direction of a channel asks the question of the other** (routine run 11): FRAME-DRIP-1 bounded what the
  host READS from a guest (run 6), REPLY-HOLD-1 what the broker WRITES (run 10); what the host writes to a guest stayed
  unbounded until ANSWER-HOLD-1 — recorded as "code reading" by the very pass that found the broker's. When a fix bounds
  one direction, look at the other direction of every channel the same code serves.
- **A mutant must change the ANSWER, not only the source** (routine run 11): M93's first form wrote the attester's claim
  into the measured branch's map before the loop that fills it — the loop overwrote it, the binary behaved as before, and
  the mutant "survived". A survivor is first a question about the mutant: read what the mutated code returns.
- **A sampler's interval IS its ceiling's resolution — measure the overshoot before claiming the ceiling** (routine run
  12): the macOS memory sampler at the ordinary run's 25 ms let a guest reach 247 MB against a 64 MiB budget on a runner;
  at 5 ms, 69–93 MB on two reads. Print the observed value in the witness, so the first green read is also the measurement.
- **A false alarm is a defect — read the WHOLE log of a green witness** (routine run 12, RUNDIR-PERM-1): every macOS
  sandboxed run had printed a permissions warning blaming the filesystem; it sat in the stderr of a witness written for
  something else. And **lint the other OSes after the LAST code edit**: a function added after `check-other-os.sh` ran
  compiled on Windows with `unused_mut` — seen only in the Windows read's build output.
- **A deadline per connection on a loop that serves one at a time is that deadline times N** (routine run 12,
  SILENT-QUEUE-1): FRAME-DRIP-1 bounded each request at 5 s, and six silent connections still held the next client 30 s.
  Ask of every bound on a serial loop what N peers at the bound cost the one behind them.
- **A bound you add is a resource you count — count it until it is released** (routine run 12): RW 4.40's fix capped
  readers at 64 but released a reader's count when it finished READING, not when it handed its request over, so 300
  whole requests behind a busy handler grew 240 threads. Found by re-reading the fix after it was on `master`, against
  the question: what does a peer that does everything RIGHT, many times over, cost?
- **A mutant that survives on a second wall is a finding about the walls, not a gap** (routine run 13, M123): removing the
  capability's own envelope check left the broker's, which caught the command — so the witness stayed green. Name the
  second wall, then remove both (M123b, red) to show the witness can fail at all.
- **A flag a path starts to apply asks the dropped-flag question again** (routine run 13): moving `--approved` onto the
  sandbox's allowlist turned the sandbox's "refused, not dropped" test red — rightly: beside a non-hardware run the flag
  did nothing, and the ORDINARY run had dropped it in silence all along. When a path gains a flag, ask what the flag does
  when its precondition is absent, on every path that takes it.
- **The tree was edited mid-suite a third time** (routine run 13): a test file reworked while the suite ran made the
  Survey's freshness test red for that reason alone. `scripts/suite.sh` now runs the suite the routine's way and says
  `TREE-MOVED` when the tree changed under it.
- **A mutant that survives every witness at one level may be one only another level can see** (routine run 13, M128):
  starting a guest's device broker before its launch charged the launch against the first heartbeat — invisible at L1,
  where a process guest starts inside every heartbeat the witnesses use, and red at L2, where a VM's boot revoked a 150 ms
  lease first. When a design choice is about time, witness it where the time is largest.
- **`delulu` has no library target** (routine run 13): its unit tests are `cargo test -p delulu --bin delulu FILTER`;
  `--lib` answers "no library targets found" with exit 101, which reads like a red suite. In `witness.yml` it is `bin:delulu`.
- **`git revert` takes no `-q`** (routine run 12): the revert failed, the next `git commit --amend` re-labelled the
  MUTANT commit as its own revert, and the push was refused as a non-fast-forward. Nothing was lost (reset to the pushed
  branch, revert again — never a force-push); read `git log -1` after every revert before amending anything.

- **A new EXAMPLE is a new case in four gates, and no witness target reaches them** (routine run 14): adding
  `examples/line_driver` turned `cli_contract` (`delulu fmt --check examples`), `edit_cli` (the Atlas round-trip —
  `delulu edit` re-prints what it inserts, so an item's own text round-trips only in a canonically formatted file),
  `atlas_chain` (its snapshot corpus is asserted to BE the corpus) and `core_invariance` (a new example is a new
  recorded answer) red at once, while the runner reads of the slice's own tests were all green. Run `delulu fmt` on a new
  example and bless both corpora in the same commit — and read a bless: 150 lines ADDED and none removed is a new case,
  while one removed line is the core's answer moving.
- **A model switch mid-session is a fact for the commit trailer** (routine run 14): the runtime moved the session from
  Opus 5.5 to Opus 5 (1M context) partway through, with no classifier notice. `CLAUDE.md`'s rule is about what is
  ACTUALLY running, not only about a fallback: check before every commit message, and say so in the records.
- **A mutant must be able to compile** (routine run 14): M146's first form (`Unsigned if false => Some((…))`) left the
  match without the arm the compiler needed and the test run died at build time, which reads like a red witness but
  proves nothing. A mutant that does not compile is not a falsification — it is a typo. Read the mutant's own build.

- **A new SUBCOMMAND is five gates, and two of them only the local suite sees** (routine run 14): the help line, the
  dispatcher's arm and `cli::SUBCOMMANDS` (`completions_cli` proves the three name one set), `json_contract`'s failing
  sweep AND its success table, and `mcp.rs`'s door rule — every command in exactly one of `READ_ONLY` and `EFFECTORS`,
  which exists so a command added later cannot reach an agent's tool unreviewed. Add the rows with the command, in one
  commit. The same run learned the same shape for a new EXAMPLE (four gates, above): in this repository a new SURFACE is
  never one edit.
- **Classify a server by what it hands out, not by what it writes** (routine run 14): `device sim` creates no file and
  performs no effect, and it is still an EFFECTOR — it serves a conversation whose answers a control loop acts on, as
  `lsp` and `mcp` do.
- **A rule that a run must remember is a rule a run will forget — make it a hook** (routine run 15): "regenerate the map
  after the LAST edit" was written down from 2026-09-28, and run 14's closing commit still carried a map built before its
  own sync-log entry was finished — `master` and four nightlies red on every OS for four days, for that alone.
  `scripts/hooks/pre-commit` now checks the map against the INDEX (exported, then surveyed), which also catches the case a
  tree check passes: a map rebuilt from an edit that is not staged. `git config core.hooksPath scripts/hooks` in step 2.
- **"Everything it needs already exists" is a hypothesis — measure the reading surface first** (routine run 15): P8-04's
  build order, read against the code, said a refused device command was already a `deny` in the chain; one scratch daemon
  and a four-line program showed four `allow`s and no `deny`. A design step that builds nothing still gets a witness.
- **A restore by `move` keeps the old mtime** (routine run 15): a mutant loop restored each file from a backup with
  `shutil.move`, cargo saw a source older than its binary and kept the LAST mutant — the green re-run went red. Copy, or
  touch the restored file, then rebuild (§11.5's mutant-binary trap, a second way in). `scripts/mutants.py` does both,
  and ends with a control run that must be green.
- **The cross-OS lint covers only the packages it names** (routine run 15): `check-other-os.sh` linted `delulu`,
  `delulu-runtime` and `delulu-wasm`, and a Unix-only test helper in `delulu-broker` warned as dead code in every Windows
  test build, unread. `delulu-broker` is in the list now; when a package gains `cfg(unix)` or `cfg(windows)` code, add it.
- **A witness of an absence must prove it looked** (routine run 15): "a monitor on a sibling node quarantines nothing"
  passed just as well for a monitor that read nothing; the report now counts `records_read` and the witness asserts the
  run's records were read (mutant M174, which skips every record, is red only because of that assertion). For every
  "nothing happened", assert the thing that would have seen it ran.
- **Every `Interp::new` is a place the run's authority can stop** (routine run 16, ACTOR-CUSTODY-1): an interpreter is built
  with a pass-through custody and no brokers, and only `run_cmd` attached the run's — so an actor's worker, built elsewhere,
  answered an actuator command `Ok` with no device behind it and was invisible to the daemon, in a project whose every other
  path had been hardened. When a feature builds an interpreter, ask what custody and brokers it holds; `grep Interp::new`.
- **A mutant spec over several test targets needs `--no-fail-fast`** (routine run 16): M182's first read named one red
  witness — cargo stopped at the first red TARGET, and the second witness never ran under the mutant. A falsification that
  did not run is not a survivor and not a red. `scripts/mutants.py` adds the flag itself now.
- **A path that fails closed on everything hides what stands behind it** (routine run 16, PLUGIN-DAEMON-1): under the daemon
  every plugin call was refused `Revoked(0)` — safe, so nobody looked, and a decision recorded the path as working. The moment
  liveness was answered, the plugin ran under an allow-all custody (0 of 2 uses recorded). When a fail-closed path is made to
  work, witness again what it was standing in front of.
- **A key derived from a timestamp is an order claim, and a clock is not an order** (routine run 16, AUDIT-DAY-1): the audit
  chain filed each record by its own stamp's day, and a record stamped before midnight but written after another writer's
  post-midnight one broke the whole chain. Found because a test's FIXED timestamp fell on yesterday — a fixed date in a test
  is a date. Ask of every file, partition or bucket chosen by a time: what does a record stamped before the last one do?
- **A new witness is an edit — the fourth time the tree moved under a suite** (routine run 16): the next slice's witness was
  appended to a test file and its target compiled while the full suite ran. Caught by the head chef, not by a tool: the file
  was restored before the suite reached that target (which ran its own earlier build, a separate hash), so the suite's verdict
  stands — but `TREE-MOVED` cannot see an edit that is undone. While a suite runs, draft the next witness in the scratchpad.
- **A function you give a new consequence has callers you did not write the slice for** (routine run 16, RW 4.51): `end_of_run`
  revoked every node `attenuate` had minted — and device nodes are minted through `attenuate` too, so a run's arm was e-stopped
  at its end while the watchdog still ran. The slice's witness and three mutants were green; the full suite and three runners
  were red. Before giving a shared function a new effect, list its callers (`grep`, `survey affected-by`) and run their targets.
- **A sous-chef's findings must reach a file as they are found** (routine run 16): the container restarted twice in one run;
  the second killed a red-team pass mid-way, and its findings — held for its final message — were lost with it. Briefs now say
  to append each finding to `FINDINGS.md` in the scratch directory. Its leftover experiment was still worth re-running: it
  measured the daemon waiting on the audit chain beside busy sandbox hosts (RW 4.53).
- **A run's last push is the one nobody reads** (routine run 15): run 14 ended after pushing `796873c` to `master` and
  `c71172d` to its harness branch, with neither run read; the next run fired four days later. Read the push run of the
  closing commit before the closing entry says "green", or say in "Open / next" that it is unread — and step 1's branch
  listing is what found the stranded commit.
- **A witness of an ORDER must build the state where the order matters — deterministically** (routine run 17, M201): the
  daemon fires dead-men BEFORE it handles the next request, so a stream of requests cannot hold one off — and the witness's
  clients asking for cheap answers let the queue drain, so the loop's zero-length wait at the deadline timed out and fired
  anyway: a mutant that fired only on a timeout survived. A flood of record-writing requests turned it red 3 of 3 — only because
  a red-team pass was loading the VM at the time; on a quiet VM it survived again. Requests that cost the LOOP milliseconds (a
  listing of a 2,001-node tree) keep a request always waiting whatever the machine: red 4 of 4. A mutant red under one load is
  not yet red. (Run 13's lesson, from the other side: witness a choice about time where the time is largest.)
- **A witness's baseline is the STATE it needs, never a throughput** (routine run 17): the same witness asserted "200 requests
  answered in 1.6 s" to prove the daemon was busy; CI's test job, running the whole suite in parallel, answered 45 and `master`
  went red (`38029067385`) with the guarantee unasserted. The baseline is now "requests answered after the deadline", checked
  with all four CPUs busy. Assert the guarantee first; reproduce a CI-only red by starving the VM, as §11.5 already says.
- **A same-user-but-not-root witness is read on a runner** (routine run 17): the VM runs as root, which reads every process, so
  "may another process of the operator's user read this one?" (HOST-DUMPABLE-1's shape) measures nothing there — and the
  harness refused a `su -c` probe it could not inspect. `ubuntu-24.04`'s runner is not root: commit the witness without its fix,
  dispatch `witness.yml`, read it red (three minutes), then the fix.

- **A flake seen once may be a design asymmetry with a small window — grow what the window hides until it is red everywhere**
  (routine run 18, RW 4.59): one macOS runner lost an arm 28 ms past a 150 ms beat. Rather than measure a stall's distribution, ask
  what the window CONTAINS that one path counts and the other does not — here the guest's own check of its program — and scale
  it (a 4,000-function program): a deterministic red on Linux, Windows and macOS in one dispatch each, and a parity defect no
  quiet machine would ever have shown. The measurement then says how much of the flake the fix removed (send → first command 2 ms,
  first request → first command 0 ms).
- **A wait repeated per operation inside one request is that wait times the operations** (routine run 18, D-V2-111): the daemon
  waited 5 s for a held audit chain at each seq and each record of a request, so an adoption (four of them) answered after 20 s —
  past its client's 15 s deadline, `Adopted` to nobody — and an e-stop's revoke after 10 s, though the first lost record had
  already decided every answer. SILENT-QUEUE-1's lesson (a deadline per connection is that deadline times N) holds inside one
  request too: ask what a request does after its first failure.
- **Moving WHEN a mechanism starts moves every check it carries** (routine run 18, the red team's F3): D-V2-110 moved the device
  broker's start from the program's send to the guest's first request — right for the heartbeat — and the e-stop's watch, which
  lived on the same watchdog, moved with it: a revoke made in between waited one tick past the start, and commands landed. Before
  moving a start, list everything that starts with it, and give each the question "what happened while it was not running?"
- **A fix that reads its evidence from a bounded store inherits the bound** (routine run 18, the red team's F1/F2): RW 4.46's first
  fix read each fetch's refusal from the run's egress log — kept to its first 64 records against a program that would fill it —
  so from the 65th request on no refusal reached the chain, and the `special-use` monitor built on it was walked past by spending
  64 requests first. Found within an hour by a red-team pass briefed on the new guarantee. Ask of every store a decision reads:
  is it bounded, and what does the decision see past the bound? Take a decision's evidence from the call's own outcome.
- **A rule watched only for what it must NOT do was never seen to do anything** (routine run 18, M233): every `monitor_cli` test
  that used the `envelope` rule asserted an absence (a sibling's monitor, a dead monitor), so a monitor whose `envelope` never
  fired passed the whole target. For every rule, filter or gate, keep one witness of it FIRING beside the witnesses of it holding
  back — the "witness of an absence must prove it looked" lesson from the other side.
- **A mutant that survives because its code is unreachable is a reason to delete the code** (routine run 18, M222): a guard that
  `Confined` never starts a run's devices could not fire — the confinement report is answered before the host is given them.
  Keeping it would leave a check no witness can fail; it was removed.

- **Enumerate a class from its mechanism, not from the finding's list** (routine run 19, RW 4.61): the red team named eight
  daemon handlers that answered success for a lost record; listing every `record_op` call in `delulu-broker` and reading each
  against the handler that reaches it found four more (`DisarmDeadman`, `Renew`, `SecretMap`, `RotateKey`) — a finding's list is
  what its author tried. §11.4's "one fix does not close a class", asked BEFORE the fix: grep the mechanism's every use, then put
  the finding's question to each.

- **A witness whose subject races the program is timing-shaped, though it times nothing** (routine run 19): the break-glass
  witness took "the program printed `started`" as its baseline; the monitor it watched polls every 25 ms, and on a loaded
  machine it quarantined the run before its first console write — the product right, the witness red (once in the full suite,
  1 of 5 with four CPUs busy), on `master` already. Take a baseline the subject cannot pre-empt (here the gate's banner), and
  run any witness of a watcher with every CPU busy before it reaches `master`.

- **A design's "decide it with X" is a hypothesis about X's resolution — measure X against the enforcement first** (routine run 20,
  P9-01): the design said to decide each request with the broker's lattice; reading `authority_spec_from_grants` showed it folds
  `console` into `Write` and lacks four dimensions, so it would answer *within* where `run` refuses. The enforcement's own check
  (the mint) decides; the lattice is held to it where both speak, by a generated agreement test.
- **A witness of an ORDER must use an order no simpler rule produces** (routine run 20, M280): a unit test whose source-first item
  was also listed last let "reverse the list" pass as "source order". Make the expected order differ from the list's order AND its
  reverse (and from any sort a mutant might fall back to).
- **A test helper that passes no flag for an empty set asks a different question** (routine run 20): dropping a one-grant
  program's only grant left no `--within` at all, and the command answered as plain `authority`. The empty case needs its own
  spelling (an empty `--within-file`), and a witness that drops items one at a time reaches it at the last one.
- **A patch script's dry-run switch is an edit too — and the fifth time the tree moved under a suite** (routine run 20): the
  switch was added with a `replace` whose anchor did not match, so the "dry run" wrote nine records into the tree mid-suite; they
  were restored byte for byte within about twenty seconds, while only early targets that read none of them ran, and the document
  gates were re-run after the records. Assert the anchor of every edit to the script itself, and try a writer against a COPY of
  the files — never the live tree — while a suite runs.

- **A guard that reaches its subject through a directory must drop before the directory goes — and a runner's
  `Terminate orphan process … (delulu)` is a leaked daemon** (routine run 20): the node-diff witness removed its broker's state
  directory and only then dropped the guard that runs `broker stop`, which finds the daemon through that directory — the daemon
  outlived every run of the test (three in the VM). Found only by reading a GREEN read's tail, where the runner names what it
  had to kill. Drop cleanup guards explicitly, in order; and after a suite, `ps` for the daemons its tests started.
- **An insertion BEFORE an anchor must not carry the anchor** (routine run 20): this run's first records patch inserted its
  lessons before `### 11.6` with that heading at the end of the inserted text too, and the heading went into `master` twice
  (`01724d0`) — every anchor checked, every document gate green. Found by the next patch's own anchor check (count 2). A gate
  for it exists now (`repository_structure`: no heading repeated on the heading after it, `50d9351`); an insertion's text ends
  where the anchor begins.

- **A gate over the paths that succeed says nothing about the paths that fail** (routine run 21): `schema_cli` held every
  kind of run report to the `run-report` schema — for programs that RUN — and a refused run's report, whose `diagnostics`
  started carrying the refusal the day before, was validated by nothing. When a field that was always empty on a path
  starts to carry content there, take the gates that read that field to that path.
- **A list kept by key keeps one location per key** (routine run 21): the requirement list deduplicates by grant and keeps
  each grant's FIRST call, so a refusal at a second call of the same grant mapped back to nothing. Before mapping a location
  back through a list, ask what the list dropped to be one entry per key — here the walk had to keep every call.
- **An offset someone else supplies is input — check it is on a character boundary before slicing** (routine run 21, twice
  in one run): a guest's span inside a multi-byte character panicked the host's renderer (D-V2-122), and a report's edited
  offsets panicked `grants propose` (mutant M312). `&s[a..b]` and `SourceMap::position` both panic mid-character.

- **A grown window that stays green refutes the guessed mechanism — make the witness print what it reads** (routine run 21):
  `master` went red on macOS once — 64 MiB touched moved the process's peak footprint 39 MB. The first guess (another thread's
  freed memory leaves the peak above the current footprint) grew a window that read GREEN; its second form printed every
  reading, and the readings refuted the guess (a freed block STAYS in a macOS footprint) and pointed at the real one: the
  allocator serves a new block from memory another thread freed, which the footprint already counts. A same-size freed block
  read red at once. **And a measurement of a shared process measures every thread's allocator:** the witness reads a child
  process of its own now.
- **A count of a program's output is a baseline its watcher can pre-empt** (routine run 21, run 19's lesson again): the
  quarantine witness counted `REFUSED:` lines, and the monitor revoked the run between its third refusal and the line that
  said so. Count the event where it is recorded at the event (the trace), not where the program reports it afterwards.

- **A witness of a withdrawal must look before anything can put the same thing back** (routine run 22, M331): the lost-record
  witness filed the same ask again once the chain was free, and the store's dedup answered with the id of the proposal the
  mutant had failed to withdraw — the list counted right and the mutant survived. Read the state straight after the operation
  whose undoing is the subject, before any step that deduplicates, merges or reuses can paper over what was left behind.

- **A CI red in code the run did not touch is a witness of a CLASS before it is a flake** (routine run 22): two monitors
  revoked on Ubuntu once, 6 of 6 green in the VM — but the record showed the daemon had served NOTHING for 2 s, and the
  question "what holds a serial daemon for seconds?" had an answer in the tree already (a request waiting on a held audit
  chain, RW 4.53). Holding the chain under one request turned the once-seen red into a deterministic one in two witnesses
  (the daemon's and the monitor's), and each fix was read against its own. Read what the failing run's records say did NOT
  happen in the window — here not even a lease redemption — before deciding what the window held.

- **Time a daemon by its own records, never by when its answer reached you** (routine run 22): the idle dead-man test took
  "armed" when the arming's answer came back, and the daemon answers only once the arming's record is written — a slow
  write moved the test's clock. Measured between the arming's and the firing's records it was red for a reason that was the
  PRODUCT's (the period began before the record was written): a measurement moved to the right instants can turn a "flaky
  test" into a defect.

- **A speed claim in absolute time is a claim about the machine — bound it against a control timed in the same window**
  (routine run 23, D-V2-130): the DIR verify witness's 5 ms went red on an Ubuntu runner for a lockfile-only commit; starved,
  the VM read 7 ms. Now verify is held to a multiple of one check of the same source (best of interleaved rounds) — machine
  load cancels, a real blowup does not. `actors_pingpong` taught it first (D-V2-47); grep the class before fixing one.
- **`cargo update -p ONE` can move crates you did not name — read the lockfile's diff** (routine run 23): bumping `rustls` for
  RUSTSEC-2026-0346 to -0349 also re-unified five crates (errno, rustix, tempfile, …) onto another `windows-sys` major, which
  changes only Windows builds. Read every changed `name =` in the diff, then lint the other operating systems from Linux before the
  push — the VM never compiles that code.
- **A witness of a normalizing comparison spells the colliding pair BOTH ways round** (routine run 23, M351): the header check
  refuses two names that differ only in case, and its witness gave `Accept` then `accept` — the second already in the canonical
  form, so a mutant comparing the WRITTEN name to the stored lower-case one refused it just the same and survived. With
  `x-api-key` then `X-Api-Key` it is red. For every check that compares through a normalization (case, a path's resolution, a
  host's spelling), put the NON-canonical spelling where the comparison reads it, and the canonical one where it stores.

- **`pkill -f PATTERN` matches the command that runs it** (routine run 24): stopping a background lint with `pkill -f
  check-other-os.sh` killed the very shell whose command line held that text (exit 144); the edits after it in the same command
  never ran, and the lint's children survived. Stop a job by PID.
- **A check built as two walls is falsified as two** (routine run 24, M383/M383b): the egress client judges a secret's audience
  before anything is resolved AND on every hop that would carry it; the second is implied by the first today and kept so that
  loosening either rule alone cannot send a secret where its grant never pointed. A mutant removing the per-hop check survives
  on the first wall — by design, and recorded so; one removing both is red. `scripts/mutants.py` takes several edits in one
  mutant for this. (Run 13's M123 lesson, made a tool; run 18's M222 the limit: a wall no double mutant reaches is dead code.)
- **A struct literal ending `..Default::default()` drops a new field without a word** (routine run 25, P9-04 (d)): adding
  `secret_to` to the wire, the compiler named every exhaustive literal — and said nothing about `grants_diff_nodes`'s
  `AuthoritySpec { …, ..Default::default() }` or `brokerd::authority_spec_of`'s, which would have dropped the new dimension
  silently (and a second hand-written copy of `authority_spec_of` in `broker_client` had to be found by grep). Grep every
  `..Default::default()` literal of the type you extend; prefer one conversion per direction (both now call the one).
- **Read clippy's exit code from cargo, never through a pipe** (routine run 25): `cargo clippy … | head; echo $?` printed `0`
  — `head`'s — over an `items_after_test_module` error, and the commit reached the harness branch before a second clippy saw it.
  AGENTS.md says it ("read cargo's own exit code, never a pipeline's"); the fix is `> FILE 2>&1; echo $?`, then read FILE.
- **A slice can be written in a git worktree while the suite runs** (routine run 25): the suite's tree stays frozen, and the
  next slice's code — written but not compiled there — is `git diff`-applied once the suite reports. Step (d)'s second half was
  written so, during the first half's suite, and compiled clean on its first build.
- **A leak canary must be bytes no legitimate field can spell** (2026-10-17, the laptop): `broker_cli` searched the audit
  chain for `8f2c` — four hex digits of the secret `hunter2-8f2c` — and a chain is mostly 64-hex-digit hashes, so a hash
  spelled it: 8 runs in 100 red, and macOS CI red on a records-only commit, with no byte of the secret anywhere. A canary is
  a part of the secret drawn from outside every alphabet the searched text uses (hex digests and ids, decimal times): now
  `wq7z`. Before trusting a "the bytes are nowhere" check, name the alphabets of what it searches.
- **A mutant script restores the source AND rebuilds** (2026-10-17): after `git checkout` of the mutated files,
  `target/debug/delulu` was still the mutant build, and the next run of the fixed test went red on the mutant's own leak —
  a regression, it seemed, until `grep -c mutant_note target/debug/delulu.exe` found the stale binary. Rebuild after
  restoring, and check the binary before any run that follows. **Rebuild exactly as the mutant built** (2026-10-17,
  P9-05 (a)): `cargo test -p A -p B --lib --no-run` names a crate's test binary differently from `cargo test -p A --lib`,
  so a rebuild with another package set left the mutant's binary on disk — a marker string in every mutant
  (`std::hint::black_box("MUTANT_…")`) and a scan of `target/debug/deps/*.exe` for it found that.
- **A check made on a whole grant value is walked past by anything appended to it** (2026-10-17, P9-05 (a)): once a `net`
  grant could carry a path, the special-use rule — `special_use_class(value)` — would have read `127.0.0.1/x/**` as no
  address at all, and `net=` would have reached loopback. Every rule that reads a grant reads the part it is about (the
  host), after the split, by the one parser every custody shares (`delulu_broker::netscope`). The same shape: a pre-check
  that releases a secret's bytes must judge the whole URL the request will be judged by, or the broker hands them over
  (and records a `send`) for a request the client then refuses.

- **A slot's line count is part of its escape** (2026-10-18, RW 6.1): `terminal_safe` keeps a line break, because a
  diagnostic lays itself out on several lines (indented after the first, RW 4.34); a string that fills ONE line of a
  report — `authority`'s header, translated by anyone — must go through `terminal_line`, or its `\n` starts a forged
  line of the report (`effects: (none)` under the header, witnessed red). For every text a third party writes into a
  human report, ask how many lines its slot is, and escape for that.
- **An autosave snapshot is a draft — verify it as a stranger's work** (2026-10-18, the on-demand routine's first run):
  `e1707bc` held a finished-looking slice whose records claimed two red witnesses and a mutant. They re-ran as claimed,
  and an adversarial read still found a forged-line hole and a doc comment carried onto the wrong test. Its records name
  the laptop's session and "this entry's commit"; the recovering run rewrites them as its own, names the snapshot, and
  checks each OLDER snapshot against the commits that followed it (`git diff SNAPSHOT NEXT -- PATHS` empty = landed).

- **A worktree's `.git` is a FILE** (2026-10-18): `git worktree add` (and a submodule) writes `.git` as one line,
  `gitdir: …`, and the Survey's walk excluded `.git` only as a directory — a map built in a worktree carried
  `file:.git` and could never match a clone. The pre-commit hook caught it on the first commit made from one; the
  walk skips `.git` in either shape now. An exclusion by name asks: what other SHAPE can this name take?

- **The harness refuses shell busy loops as "interfering with workloads"** (on-demand routine run 2): `while :; do :;
  done &` to load four CPUs before a timing-shaped witness was denied by the auto-mode classifier. Load the machine with
  the witness's own work instead — four concurrent copies of its test binary (`target/debug/deps/<target>-<hash>`, with
  `CARGO_BIN_EXE_delulu` set), each of which spins — and with the full suite, which runs it beside everything else.

- **A dry run's dummy input is a trap for the real run** (on-demand routine run 2): a records script was tried against a
  COPY with a placeholder evidence file — right — and the step that should then have written the real evidence failed its
  own check, while the next command (not joined by `&&`) ran the records script on the placeholders. Four one-letter lines
  reached the tree, caught by reading the result before any commit. Join every step a script depends on with `&&`, and
  write a dry run's inputs where the real run never looks.

- **A Python string eats a backslash-newline** (the laptop, 2026-10-19): a Rust message continued with `\` at a line's end,
  written into the source through a Python triple-quoted string, lost the backslash to Python's own continuation; the
  message printed thirty spaces mid-line, and `message_spacing.rs` turned all four suites red on the pull request. Write a
  Rust string literal with the Edit tool, or keep it on one line — and grep the written file for the text before building.

- **A cost recorded as a latency may be a deadline** (on-demand routine run 3, MONITOR-CHAIN-1): "each poll re-reads the
  whole chain, ≈200 ms at 10,000 records" sat in RW 4.49 as LOW for nine days; the same loop beats a 2 s dead-man, so the
  latency had a ceiling past which it revoked everything the monitor watched. Grow the input until the cost crosses the
  nearest deadline before grading it — a witness whose STATE is "one read takes twice the period", grown with the writer's
  own code and measured in the test, made it red on the first try.

- **A benchmark that does not check its answer can time a wrong one — and a unit sized for one machine reads another as
  zero** (on-demand routine run 4, Study C): the harness timed any lane that exited 0, though its comment said lanes doing
  different work measure nothing, and the WASM lane had just grown from one benchmark to four; and it truncated to whole
  milliseconds, which the laptop's 5–6 ms C processes survived and a Linux VM's sub-millisecond ones did not — `0`, and a
  benchmark silently gone from every ratio. Now each lane is held to the interpreter's answer and timed in microseconds,
  and the record names its date and machine. Before re-running a measurement on a new machine, ask what its unit reads at
  the fastest lane there, and what it times when a lane is wrong.
  **The same run's slip:** clippy ran, a test was added, and the commit said "clippy 0" — `master` red on `lints` (`374e6d4`,
  fixed in `d6dafe9`). A commit message's evidence is about the commit: run the lint after the LAST edit of any `.rs` file,
  tests included. **Now a hook** (run 15's lesson — a rule a run must remember is one it forgets): `scripts/clippy.sh` stamps
  a hash of the Rust inputs it passed, and `pre-commit` refuses a commit staging Rust inputs that hash otherwise — git only,
  so a commit made while a suite holds the build lock still goes through when the lint ran first.

- **A count held in a field can still be fed by a global, through the function that raises it** (on-demand routine run
  5, RW 7.20): the row for a once-seen red said the count was a field of the struct each test makes "and nothing global
  feeds it that a read found" — the read stopped at the method that increments it and missed that its caller opens a
  window on the PROCESS-WIDE egress log, which two tests beside it write. To clear a once-seen red of global state, read
  every call the asserting path makes, transitively, for a `static`; and reproduce it with its neighbours: a frozen copy of
  the test binary, its filter run a few hundred times at `--test-threads 16`, turned "once on the laptop" into 13 of 400
  in the VM, and the fixed binary beside it, under the same load, into the control (0 of 400).

- **A crate's test can see one build of its dependency on the laptop and another on CI** (the laptop, 2026-10-22,
  D-V2-174): `delulu-wasm` depends on `delulu-runtime` with `default-features = false`. Tested alone (`cargo test -p
  delulu-wasm`), its egress client has no transport (`net` off: `NoTransport`, reason `no-client`). In CI's workspace
  build, cargo unifies features: `delulu` turns `net` on, and the same test's request tried to connect (`connect`). A unit
  test that waited for a listener hung on the laptop; one that asserted `no-client` passed there and failed on CI (PR #48,
  run `39825874508`). Assert what holds in both builds, and prove that a request leaves with the binary (`egress_cli.rs`).
  **And a test you rename or remove may be a conformance witness:** `tests/conformance/witnesses.toml` still named the
  replaced pin, and only `cargo test -p delulu-conform` sees a dangling witness. Run it whenever a test's name changes.
  **The same change's regression:** a type the WASM backend newly lowers (`Secret[Str]`) brings into the compile every
  function that names it, called or not. Chapter five's never-called `password_matches` stopped the chapter at its
  `verify`, and the corpus re-measure found that, not the targeted tests. After widening a type, re-measure the whole
  corpus, not only the programs the widening was for.

- **A `sorry` is only a warning to Lean, which still exits 0** (the laptop, 2026-10-22, D-V2-175): a planted `theorem
  planted : False := by sorry` checked "clean", and CI's `formal` step read only the exit code. `#print axioms` shows
  `sorryAx` only for the theorems it is asked about. The step now fails on any `sorry` in the output, and two rule mutants
  must fail to check. For any checker: ask what it reports as a warning and still passes.

- **A fix made at one call site leaves the helper it bypassed in use elsewhere** (the laptop, 2026-10-22, DEPLOY-PKG-1):
  C51 moved `delulu authority <dir>` to the workspace loader, so a package with dependencies is seen whole. But
  `package_authority_value`, the helper `deploy plan`, `publish` and `add` shared, kept the single-package loader, and
  all three refused every package with a dependency for months. When a fix replaces how one caller does a thing, list
  every caller of the old way (`grep` the function, not the command) and fix them together, or name why not.

- **On Windows, `thread::sleep(Duration::ZERO)` is not free** (the laptop, 2026-10-23, RW 7.23 (b)): it is `Sleep(0)`,
  which gives the processor to any ready thread, while on Unix a zero sleep returns at once. A test reader that "slept"
  a zero gap before each byte took one time slice per byte on a busy runner, ~160 ms for a frame its control allowed
  100 ms. CI saw it once; 32 busy loops on the laptop turned it red 98 times in 100. When a timing test fails only on
  Windows, look for a zero or near-zero sleep, a `yield`, or a spin, before blaming the runner.

- **A correctness fix can bring a cost no test measures** (the laptop, 2026-10-23, RW 2.10): RECORD-ORDER-1 put a
  literal's fields in declared order with `sort_by_key(|f| order.iter().position(..))`, a scan inside every comparison,
  so a 6,400-field literal took 1.1 s to build. Every test of the fix was a narrow record, and the published limit C55
  named only field reads. When a fix adds a loop, a sort or a lookup to a path every program takes, time it at a large
  input before landing it, and look for a scan inside a key or a comparison.

- **A static verdict that judges the mint judges half the authority** (the laptop, 2026-10-23, RW 2.11, D-V2-180,
  D-V2-181): `authority --within`, and `deploy plan` on its verdict, decided each capability-minting call and never what
  the runtime judges at USE time. A secret's send goes only to its grant's audience, and a request's path is judged
  against a path-scoped `net` entry. Both answered *within* for boundaries under which the run refuses, and `--grants`
  proposed `secret:NAME=VALUE`, under which every send is refused. The runtime was fail-closed; the answers were wrong.
  When a static tool says *within* or *approved*, list every check the runtime makes at use, and test each with a
  boundary that grants the mint but not the use.

- **A substitution makes a type a graph; any walk that resolves as it goes makes it a tree again** (the laptop,
  2026-10-23, RW 2.3): `let a1 = Pair { l: a0, r: a0 }` … `a22` is 22 small types through their variables and 4 million
  parts written out. The occurs check, unification and `==`'s equality walk each followed bindings at every place they
  stood, and `opaque_for` wrote the type out again at every part it visited, so each was exponential, and each was found
  only after fixing the one before (5.8 s, then 261 s for `a == b`). A walk over a type follows each variable once, or is
  given the type written out once (`apply_type`, within its limit) and walks it as it stands. Time a twin, a field read
  and an `==` of the shape, not only the shape.

- **Before refusing a spelling, read every test that writes it** (on-demand routine run 6, B1): `grants delegate --net
  127.0.0.1` looked like a grant nothing can use, and the first fix refused it. Two suites delegate exactly that, on
  purpose: such a node drives the custody, the Guard's permits and the audit of a leased send, with nothing leaving the
  machine. A refusal would have removed a working grant to report a missing one. The fix was a note where the grant is
  written, and then the missing dimension (D-V2-187, D-V2-188). `grep` the spelling in the tests before deciding what it
  is for.
- **A guarantee witnessed through one command is witnessed for that command** (on-demand routine run 6, RUN-PIN-1): the
  xz scenario's test drove `build` and said the gate holds "BEFORE any code runs"; `run`, the command an author types
  first, skipped the gate, and so did five more routes. When a guarantee says "before X", list every command that can
  reach X (here: everything that resolves a workspace and then runs, ships or plans it), and drive the witness through each.
  The finding came from checking a repair's result by running the repaired package, not by re-reading the diagnostic.
- **A thread-local setting reaches only the thread that sets it** (the laptop, 2026-10-27, ACTOR-DETERMINISM-1,
  D-V2-192): `--seed` and `--clock fixed:` were thread-locals that `run` set on the main thread, and every actor runs
  on a worker thread, so an actor's draws and clock ignored both. Every test of `--seed` drove `main`, and the
  campaign's actor programs drew nothing at random, so it surfaced only when a program put a `Cap[Rand]` in an actor.
  When a setting is a `thread_local!`, list every thread that runs program code, the actor workers among them, and
  test the setting from each.
- **Count a cost that can be counted; time only what cannot** (the laptop, 2026-10-29, A14, RW 3.24). The interpreter's
  speed-up is held by a test that counts the allocations one loop step makes. It installs a counting allocator in the test
  binary and differences runs of 1,000 and 2,000 steps. That count is exact on any machine, so no busy runner can turn it
  red, and a mutant that brings back one allocation per step fails it. The first run found a cost no profile had shown: every `==` of
  two `Int`s allocated the vector of its deep-equality walk. A timing test could not have told that from noise.

- **A once-seen red whose message names only the verdict: make the witness print the evidence first, then stop each party
  in turn** (on-demand routine run 7, RW 7.25). `a_long_chain_does_not_kill_a_healthy_monitor` printed the nodes' states
  and nothing that could tell a starved monitor from one that stopped on an error or from a daemon that did not run. Load
  did not reproduce it (6 of 6 green). `SIGSTOP` on the daemon, the one party nobody had stopped, was red at once and
  every time. `kill -STOP PID` holds a process's window open deterministically, where load only makes it likelier.
- **A job whose runner died leaves no log, and its annotations say why** (on-demand routine run 9, RW 7.26): #101's Ubuntu
  test job failed with no failed step, and `get_job_logs` answered 404. Its check run's annotations
  (`/check-runs/JOB_ID/annotations`) held the runner's last words, *"No space left on device"*. Reading every failed job
  of 223 runs that way took one script and showed it was the only such death. Then measure before you guess: the guess
  was a thin margin, and the test jobs' new disk notices (`f19b164`) refuted it at once. Ubuntu had 82 GB free before
  the suite and 67 GB after it (`target/` 2.9 → 18 GB), so that death was the runner's, not the build's. Read those
  notices first if a job dies that way again.
- **A test that asserts the order a defect lives in is the defect's record** (on-demand routine run 10). `grants_cli`'s
  sealed-artifact case asserted that an out-of-scope read was refused *"by the custody, which the host asks first … not by
  the scope's own check"*, and the WASM F1 test that both engines ASK the custody about a read the scope refuses; RW 4.79
  moved the order, and both went red. Neither was weakened: each was rewritten to what it protected — the lease's custody
  still decides what the capability allows (a read inside it, refused by a `guarded` rule), and the two engines still
  meet the custody alike (they tell it the refusal, in the same words). Read what such a test was FOR before changing it.
- **A fresh routine VM had 13 GB free** (on-demand run 10): the setup snapshot holds a 16 GB `target/`. Delete
  `target/debug/incremental` and the stale test binaries before a mutant batch and before the suite (`scripts/suite.sh`
  refuses under 10 GB); a batch of fifteen mutants with `CARGO_INCREMENTAL=0` took about 45 minutes and no disk.
- **A command that exits 0 whatever it finds is not a gate until something counts what it says** (on-demand routine run
  11). `survey findings` prints `error:` lines and exits 0, and three launch merges in a row read its count by eye.
  `scripts/launch-gates.sh` counts them (red on a planted broken link) and refuses `ok` when `cargo-deny` is missing (red,
  exit 127) — a gate that did not run is a failure, never a skip. **And judge a launch's *Breaking* paragraph against 1.x
  itself**, not against the V2 state just before the change: `git fetch origin tag v1.0.0`, then `git show v1.0.0:PATH`.
  RW 4.79 moved an order 1.x already had (the daemon's custody asked before the capability), so its code move is breaking.
- **A memory scan's scan point must not allocate** (on-demand routine run 12). A copy freed on the run's own thread is
  overwritten as soon as that thread allocates again: the first witness scanned while the program waited in a second
  request, and a mutant that left a copy there (the held secret's own zeroing removed, M968) survived it. Scanned while
  the program waited on standard input (`console.readline`, which allocates nothing), M968 was red 3 of 3. Scan for a
  fragment as well as the whole — a freed block's first 16 bytes are the allocator's own — and read only the pages in
  memory (`/proc/PID/pagemap`): the interpreter's stack reservation made a whole-mapping scan take 34 s in a debug build.
- **Never undo a mutant with `git stash push` and `git stash drop`** (on-demand routine run 12): it dropped the file's whole
  diff, the fix with it, and the edit was re-applied from the run's own record. Apply a mutant by an anchored edit and
  restore the exact text (`scripts/mutants.py`; `MUTANTS_KEEP=DIR` keeps each mutant's `delulu` for by-hand probes), and
  compare `git diff` with a saved patch after each. And a by-hand run after a stashed red reading runs the binary the old
  code built: four reds in a row were that binary, not the fix — `cargo build` first.
- **A new gate is run against every merge that will call it, not only the one it was written on** (on-demand routine
  run 13). `scripts/launch-gates.sh`'s `criterion-2-cited` first asked criterion 2's row to cite the merged `master`'s
  own hash; it passed on the code merge it was written for, and would have gone red on the citations merge that follows
  every such run, whose `master` is a records-only closing commit the row never cites. Found before that merge, by
  asking which calls the procedure makes; the gate now accepts a citation whose criterion-2 inputs are the base's, and
  was falsified on both shapes.
- **A measurement that comes back clean is re-asked in the shape that failed** (on-demand routine run 14). RW 4.53's
  open item was routine run 16's measurement, and on `ce4c982` it was clean (a revoke beside 12 sandbox loops: 22 ms
  median). The red team's F4 named a different shape — the chain HELD, requests queued — and that one still answered
  DL1401 at 15 s. Closing the row on the clean number would have closed it on the wrong question. And **a witness of an
  order places every member it is about**: the first form asserted only that the e-stop overtook the queue, and M970 —
  the quarantine left out of the lane — survived it.
- **A line a gate reads back is written by a tool, not by hand** (on-demand routine run 15). CHECKLIST-2.0 criterion 2's
  sentence was typed five times by five runs, and since run 13 `criterion-2-cited` greps it in one exact shape — a
  typo there is a red gate, and a stale count copied forward a false citation. `scripts/launch-criterion-2.py` measures
  and writes it, and refuses a tree under 100%. Where a procedure writes text that a check later parses, give the
  writing to the same kind of program as the reading.
- **Two engines that agree prove only that they agree** (the laptop, 2026-11-01, LATE-LET-1). Every parity test and the
  50,000-program differential compare the interpreter with the WASM engine, and both read a name a later `let` bound,
  so all of them stayed green on a program that escaped its effect row. Assert the VALUE the checker's meaning gives, not
  only that the engines match. And **a witness exercises the rule it names alone**: M976 survived because the witness's
  later value was a lambda made in the very scope the mutant stopped holding, which held it anyway.
- **An interpreter's cut is judged by its instruction count, beside an interleaved timing** (on-demand routine run 16, RW
  3.24). Callgrind's count is deterministic where the VM's wall time moved ±10% between identical runs, and a baseline timed
  while another job ran reads every cut as a win. Two cuts that each looked right lost on the count: four bindings held
  inline in a scope (+2–5% on every benchmark, as the laptop's timing had found) and an inlined clone of scalars (+3%) —
  each made a hot function bigger than it saved. `scripts/interp-profile.sh --base REF` builds both and prints both.
- **What a program hands its client is witnessed by a refusal the client makes on it** (on-demand routine run 18, D-V2-208).
  A program's request cannot reach a test server that sees its body: the platform trust store refuses the test's own
  certificate, and the end-to-end tests read only the TLS hello. So a mutant that dropped a PUT's body inside `prim`
  survived every test but one written for it: a body past the client's 1 MiB limit, refused `request-too-large` before
  anything connects — which happens only if the body arrived. Where a server cannot see a value, find the check the
  client makes on that value and make it fire. And **one set, one list**: the five requests were five hand-written
  `matches!` lists (the first check, the custody gate, the trace, `--within`, the schema), each a place a sixth request
  could be missed; `prim::HTTP_REQUESTS` is now the one every place reads.

- **A new `.delulu` file is also the formatter's corpus** (FMT-CTOR-1, 2026-11-01). `delulu-syntax`'s `laws_hold_over_the_repository_corpus` formats every `.delulu` file in the repository and requires the same program back. A change that adds a conformance program runs `cargo test -p delulu-syntax --lib`, not only the checker's and the CLI's tests. #112 skipped it, and its first run was red on Ubuntu and macOS. The law had found a real defect: `fmt` printed `foo()` as `foo`, a binding.
- **What reads `delulu`'s output can change the exit code you record** (Claude's cloud review, 2026-11-05, RW 6.58).
  Into `| head -2`, a run with a static error exited 2 instead of 1, because `delulu` treats the closed pipe as a usage
  error. And in bash, `echo "$(basename "$f") exit=$?"` prints `basename`'s status, not the run's. Capture `$?` on
  the line right after the command, and never measure through a pipe.
- **Two spellings cost a check cycle each when writing DeluluLang** (RW 2.43). `}` and `else` belong on one line
  (`} else {`): `else` on the next line is DL0202. `cap` is reserved (DL0106), so do not use it as a parameter name.
- **A local HTTPS server can see what the egress client sends, on Linux** (Claude's cloud review, 2026-11-05). A
  self-signed leaf is refused. A test CA plus a leaf it signed, with `SSL_CERT_FILE` pointing at the CA, made a
  release build trust the server, so it logged every request that reached it. That is how §11.2's far-side witness
  was read. Windows and macOS read their own trust stores, so on those this is not established (compare §11.5's
  D-V2-208 lesson, which found the platform store refusing a test certificate).
- **Inside `crates/delulu`, the Survey's module-level `impact` is the same number for every module** (106 for each of
  13 queried, 2026-11-04; RW 6.63). Plan a removal there from `cargo` references and the tests that name the module,
  never from that number. The crate-level numbers are sound.
- **Read a timing witness's margin, not its verdict** (D-V2-236's second amendment, 2026-11-17). Print-and-reparse
  at decode raised `verify`'s ratio against one check of the same program to 4.4 on a quiet laptop, against a bound of
  5. The crate's suite passed, so the number went unread — and `master`'s push run read 5.19 on macOS two runs later.
  When a change adds work to a timed path, run its timing witness alone, read the number it prints and record it; a
  ratio within a quarter of its bound is a red waiting for a busy runner. Cut the cost; never the bound.
- **Nothing the laptop depends on lives under `AppData\Local\Temp`** (2026-12-21). The PreToolUse gate
  (`agent_gate.py`) was configured in the untracked `.claude/settings.local.json` to run from a 2026-10-24 session's
  scratchpad in Temp. When that folder was emptied, the hook failed and refused EVERY tool call of the main session,
  `echo` included, so the session could do nothing until the owner restored it. It now runs from
  `C:\Users\jesse\.claude\authority-gate\` (its source: `local\evidence\dogfood-campaign\…\_head-chef\authority-public\`).
  A hook, script or binary the laptop relies on goes somewhere durable; Temp is for what may vanish
  (`docs/maintenance/DISK-CLEANUP-2026-12-21.md`).
- **Clean a worktree's `target` when its work ends** (2026-12-21). The merged Fable audit worktree `dl-fable-audit`
  kept a 35 GB cache for five weeks after its branch landed; with the main checkout's 50 GB it was the whole of the
  86 GB the owner saw. `cargo clean` in the worktree keeps the worktree.

### 11.6 If you are an assistant with memory, keep it current

After verifying work, update `MEMORY.md` and the topic files. One fact per file, with frontmatter, and
a one-line pointer in `MEMORY.md`. Do not record what the repository already says — code structure,
git history, past fixes. Record what was *non-obvious*: the reasoning, the trap, the owner's ruling.

### 11.7 What running agents taught (V2's testing passes, 2026-09-18 → 2026-09-28)

- **Judge an agent by its logs, never its summary.** A Haiku 4.5 tester overclaimed; one reported
  "microVM TTL defect" was its own test mistake, refuted by the head chef's run (DL1402 at L0, L1 and
  L2); a Sonnet 5 tester's "`expose` under a lease can never succeed" was really SECRETS-STALE-1. Re-run
  every claim against the CURRENT binary before it is used or recorded.
- **Read the "non-blocking notes".** The Windows verifier's two side remarks were both real defects
  (JSON-EXIT-1, SANDBOX-CPU-LATE-1), each fixed with a test that failed first.
- **Different operating systems find different defects.** Windows found the 8.3-name and junction
  aliases, Linux the alias race and the FIFO; each missed the other's. Independent testers on two OSes
  found VERIFY-FABRICATED-1 separately — the strongest evidence a pass produced.
- **The brief forbids writing into the repository**, and still one agent wrote into its root: check
  `git status` after every agent. Agents work in a scratch folder outside the checkout.
- **Limits are real.** A Sonnet tester was stopped by the model's weekly limit mid-pass and resumed after
  the reset by message, with its work intact on disk; respawning would have lost it. Before a session
  limit, back up progress and findings (owner, 2026-09-27).
- **An agent's value is independence, not volume.** The head chef's own end-to-end test found
  GUARD-STALE-1 and SECRETS-STALE-1 while writing the fix for an agent's finding — agents and the head
  chef each find what the other misses.
- **No chain-of-thought is kept** — findings, evidence and decisions only (owner, 2026-09-17).
- **A sous-chef's brief can be stopped before the agent starts** (routine run 4): a safety classifier stopped
  the response that was briefing a red-team pass on the guest's filter; nothing ran. Do that kind of pass by
  hand, one witnessed hypothesis at a time, as PS-E-03 did. **Routine run 5:** the head chef's own response
  starting PS-E-03 H6 — an escaped-guest harness for macOS's Seatbelt profile — was stopped the same way,
  before anything of it ran. Twice now escaped-guest work in a routine run has been stopped (the filter's
  red-team pass, H6); H6 may be one to do with the owner at the laptop.
- **The defects are rarely IN the guarantee under test** (routine run 2): a Sonnet 5.5 red-team pass on
  `/3` found the guarantee held in ~85 attempts and 700 fuzzed frames — and seven real defects AROUND it
  (waiting, reporting, text, pipes). Brief a tester to attack the guarantee and to list every oddity.
  Give it a frozen COPY of the binary outside the repository, so the head chef can keep building.
- **The agent test campaign of 2026-10-24.** These held: a frozen binary copy; conditions as leases the head chef
  delegates; a wrapper plus a hook gate; one Sonnet 5.5 builder, one Sonnet 5.5 boundary prober and one Haiku 5.5
  zero-authority attacker. The Haiku agent found the critical (GENERIC-RIGID-1) in 69 tool calls. What surprised:
  a sub-agent's Write tool refused its report file, so it must write `REPORT.txt` or the head chef must save its final
  message. The session's task `.output` files are empty stubs; the transcripts are
  `~/.claude/projects/<project>/<session>/subagents/agent-<id>.jsonl`. The gate passed the wrapper's own path, so an
  agent could `head` the wrapper; its lease tokens stayed behind the gate. Read each transcript's `model` field to name
  the model an agent actually ran.

### 11.8 What building and running DeluluLang V2 taught

- **The guest performs no effects.** Every effect is decided and performed on the host, so a new
  isolation backend — process, microVM, an external launcher — never needs a new authority path, and
  the same tests hold at every level.
- **Honesty lives in the report, not the prose.** Each run reports the level it actually got, what the
  host measured (`host_guarantees`, `fully_enforced`), and nothing else; an external launcher is level 3
  with no host guarantee; a guest's self-applied layers count only in words the host checks (RW 4.23).
- **Resolve at the edges; the broker stays lexical (Ruling 2).** The runtime pins file paths and opens
  exactly the pin; the CLI stores grants, rules and requests resolved; the broker compares what it is
  given.
- **Slow and different machines find real bugs.** Miri's slowness, macOS's sockets, Windows' 8.3 names,
  a 4-CPU runner — each found what the development machine never would.
- **A long-lived process holding a copy is a defect waiting** — SECRETS-STALE-1's store read once at
  start; AUDIT-WRITERS-1's cached chain head.
- **A document that names a residual must be re-read when the code moves.** CONTAIN-TOCTOU-1 stayed
  "accepted" in three documents for a day after FS-RACE-1 closed it — found while writing this handoff.
- **Study another system by its contracts and its code, then ask what YOUR design lets you do that
  it cannot** (the OpenShell study, 2026-09-28). OpenShell governs binaries it cannot read, so it must
  intercept sockets and decide per request; a DeluluLang guest performs no effects, so it can simply be
  denied a socket. Copying the other system's controls would have added interception DeluluLang does
  not need and missed the denial it can afford. Read the diagrams from their sources (an SVG is text),
  and compare the other system's list of controls line by line against your own code — that is how
  the six PS-E-03 hypotheses were found, and each is still only a hypothesis until its witness is red.

---

## Where the rest of this file went

On 2026-09-27 (V2 phase P6) these sections moved, verbatim and under the same numbers, to
[`docs/archive/v1/HANDOFF_HISTORY.md`](docs/archive/v1/HANDOFF_HISTORY.md), which is not maintained:
each describes the day it was last written. What replaces each, for what is true now:

| Section | Was | Now read |
|---|---|---|
| the old header | the "current state" paragraph, the last-updated trail, the 2026-08 campaign notes | *Where things stand* above; `docs/DELULULANG_V2/V2_PHASE_STATUS.md` |
| §1.1's run rows | the first six CI runs, each read | `docs/design/CROSS_PLATFORM_VERIFICATION.md` §9; `V2_LOG.md` |
| §3 | the ledger of what was built, V1 and the V2 phase ledger | `docs/DELULULANG_V2/V2_PHASE_STATUS.md`; `CHANGELOG.md` |
| §5 | which document to read, and what each is for | `docs/REPOSITORY_STRUCTURE.md`; `docs/DELULULANG_V2/V2_README.md` |
| §6 | the features, explained | the Book (`docs/book/THE_DELULULANG_BOOK.md`); `docs/for-agents.md` |
| §8 | problems — what is open, and why | `docs/REMAINING_WORK.md` |
| §9 | current numbers, as measured on two dates in 2026-08 | the V2 log's per-phase numbers; `measurements/` |
| §12 | performance, measured | `measurements/METHODOLOGY.md`; the Book's performance chapter |
| §13 | what has been done on each operating system | `docs/design/CROSS_PLATFORM_VERIFICATION.md` |
| §14 | CLI vs compiler vs editor, per audience | the Book; `docs/editors.md` |

§11 stays here whole, although the plan for this rewrite named only §11.1: §11.2–§11.6 are the
project's working rules, environment facts, findings that must never be re-softened and operational
traps — rules in force, not history — and this file is where they are the authority.
