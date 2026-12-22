# The DeluluLang Survey

**Generated — do not edit by hand.** Regenerate with `cargo run -p delulu-survey -- build`.

This is the map of the *repository*: what the parts are, how they actually depend on one
another, and where a given kind of question is answered. It is derived only from the
repository's own text.

> **The provenance law.** Every edge in this map names the file and line it was read from,
> and every edge whose target is a path was checked to exist. Nothing here is inferred from
> name similarity, embeddings, or proximity. A relation that cannot be pointed at in the
> text is not in the map — it is a [discrepancy](DISCREPANCIES.md) instead.
>
> **Read, or guessed.** An edge is the construct on its line (a dependency, a `mod` item, a
> link, an arm of the dispatch) unless it says **inferred**. One kind is: *a test suite drives
> a command*, read from a string at the head of an argument list. Those edges are counted
> below, and no renderer prints one without the word.

Not to be confused with the **Atlas** (`crates/delulu-atlas`), which maps a checked Delulu
*program* from compiler facts. The Atlas needs the compiler to work; the Survey reads
files, so it still opens when the tree does not build.

## Measured facts

| | |
|---|---:|
| Workspace members | 13 |
| … plus crates that are their OWN workspace (not members) | 1 — `delulu-fuzz-targets` |
| … shipped language crates | 9 |
| … repository tooling (`publish = false`) | 4 |
| Rust files | 365 |
| Rust lines | 220463 |
| Rust files outside `src/` (test/bench targets) | 190 |
| Markdown documents | 337 |
| Markdown lines | 121038 |
| DeluluLang programs | 344 |
| Registered diagnostic codes | 158 |
| Recorded rulings | 144 |
| Recorded campaign findings | 92 |
| CLI verbs, read from the dispatch | 47 |
| Nodes / edges in this map | 1857 / 22426 |
| … edges that are **inferred**, not read (each says so) | 423 |
| Open discrepancies | 49 |

Lines are counted as text lines. Test *counts* are not here: the number of passing tests
is produced by `cargo test`, not by reading files, and the Survey does not restate numbers
it did not measure.

## How the crates depend on each other

Read from the `path = "../…"` entries in each `Cargo.toml`.

```mermaid
graph TD
  delulu["delulu"] --> delulu_atlas["delulu-atlas"]
  delulu["delulu"] --> delulu_broker["delulu-broker"]
  delulu["delulu"] --> delulu_check["delulu-check"]
  delulu["delulu"] --> delulu_diag["delulu-diag"]
  delulu["delulu"] --> delulu_measure["delulu-measure"]
  delulu["delulu"] --> delulu_runtime["delulu-runtime"]
  delulu["delulu"] --> delulu_survey["delulu-survey"]
  delulu["delulu"] --> delulu_syntax["delulu-syntax"]
  delulu["delulu"] --> delulu_wasm["delulu-wasm"]
  delulu_atlas["delulu-atlas"] --> delulu_check["delulu-check"]
  delulu_atlas["delulu-atlas"] --> delulu_diag["delulu-diag"]
  delulu_atlas["delulu-atlas"] --> delulu_syntax["delulu-syntax"]
  delulu_broker["delulu-broker"] --> delulu_check["delulu-check"]
  delulu_broker["delulu-broker"] --> delulu_diag["delulu-diag"]
  delulu_check["delulu-check"] --> delulu_diag["delulu-diag"]
  delulu_check["delulu-check"] --> delulu_syntax["delulu-syntax"]
  delulu_conform["delulu-conform"] --> delulu_check["delulu-check"]
  delulu_conform["delulu-conform"] --> delulu_diag["delulu-diag"]
  delulu_conform["delulu-conform"] --> delulu_syntax["delulu-syntax"]
  delulu_fuzz["delulu-fuzz"] --> delulu_check["delulu-check"]
  delulu_fuzz["delulu-fuzz"] --> delulu_diag["delulu-diag"]
  delulu_fuzz["delulu-fuzz"] --> delulu_runtime["delulu-runtime"]
  delulu_fuzz_targets["delulu-fuzz-targets"] --> delulu_broker["delulu-broker"]
  delulu_fuzz_targets["delulu-fuzz-targets"] --> delulu_check["delulu-check"]
  delulu_fuzz_targets["delulu-fuzz-targets"] --> delulu_runtime["delulu-runtime"]
  delulu_registry["delulu-registry"] --> delulu_runtime["delulu-runtime"]
  delulu_runtime["delulu-runtime"] --> delulu_broker["delulu-broker"]
  delulu_runtime["delulu-runtime"] --> delulu_check["delulu-check"]
  delulu_runtime["delulu-runtime"] --> delulu_diag["delulu-diag"]
  delulu_runtime["delulu-runtime"] --> delulu_syntax["delulu-syntax"]
  delulu_syntax["delulu-syntax"] --> delulu_diag["delulu-diag"]
  delulu_wasm["delulu-wasm"] --> delulu_check["delulu-check"]
  delulu_wasm["delulu-wasm"] --> delulu_diag["delulu-diag"]
  delulu_wasm["delulu-wasm"] --> delulu_runtime["delulu-runtime"]
  delulu_wasm["delulu-wasm"] --> delulu_syntax["delulu-syntax"]
```

## The crates

### `delulu`

The DeluluLang CLI: check | run | repl | authority

- **Depends on:** `delulu-atlas`, `delulu-broker`, `delulu-check`, `delulu-diag`, `delulu-measure`, `delulu-runtime`, `delulu-survey`, `delulu-syntax`, `delulu-wasm`
- **Depended on by:** —  ← change this crate, and these must be re-checked
- **Modules:** 45 files, 51674 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/advisories.rs` | 214 | The advisory-feed detector (Stage 10 phase 10k, Track C, spec §4). |
| `src/atlas_chain.rs` | 363 | P4-11: `delulu atlas chain` — the Atlas's V2 chain, one ordered view an auditor can read top to |
| `src/attest.rs` | 819 | PS-D-02: the attestation seam (D-V2-48) — an external launcher's attester vouches for the guest's |
| `src/boundary.rs` | 790 | PS-E-01 (`docs/DELULULANG_V2/V2_OPENSHELL_STUDY.md` §4.1): a guest's boundary is confirmed before |
| `src/breakglass.rs` | 875 | PS-B-06: BREAK-GLASS — the one way past an operator's restriction, and it is not the program's. |
| `src/broker_client.rs` | 806 | Phase 5f — `BrokerClientCustody`: the daemon-mode [`Custody`] impl (spec §4). |
| `src/broker_ipc.rs` | 756 | Phase 5f — the broker IPC wire protocol (spec §2, head-chef ruling 2). |
| `src/broker_transport.rs` | 700 | Phase 5f — the local IPC transport (spec §2): Windows named pipe / Unix domain socket, one |
| `src/brokerd.rs` | 6862 | Phase 5f — the broker daemon (`delulu broker start\|status\|stop\|rotate-key`) and its serve loop. |
| `src/budget.rs` | 397 | PS-B-01: resource budgets on the main program — the owner's ruling D-V2-25, answering D-NE-31: |
| `src/ceiling.rs` | 181 | The guest's end of a memory ceiling (campaign finding SANDBOX-STOP-1). |
| `src/cert_crypto.rs` | 189 | RFC 0001 phase F2 — the real signature backend for grant certificates. |
| `src/cli.rs` | 12280 | Command dispatch and the four Stage-1 commands (§9.5). |
| `src/completions.rs` | 163 | `delulu completions` — a shell completion script, generated rather than kept. |
| `src/deploy.rs` | 394 | `delulu deploy plan` — the whole-deployment authority answer, computed and checked BEFORE |
| `src/device_cmd.rs` | 141 | P8-03: `delulu device sim` — the in-tree simulator run as a **device**, on a line. |
| `src/doctor.rs` | 1043 | `delulu doctor` — one command that says whether this machine, and this checkout, are healthy. |
| `src/edit.rs` | 628 | P4-04 and P4-05: `delulu edit` — checked edits for an agent that is not the only writer. |
| `src/examples.rs` | 171 | P4-10: `delulu examples [--json]` — the shipped example programs, each with its authority and the |
| `src/fix.rs` | 450 | `delulu fix` — apply the repairs the checker already computed. |
| `src/fleet.rs` | 513 | Stage 10 phase 10j — Track H, §9.3: fleet/OTA updates (spec §9.3, criterion 9's fleet-update |
| `src/foreign_worker.rs` | 762 | Phase 5h — foreign workers (process isolation), redeeming Stage 4's honesty note. |
| `src/guest.rs` | 3323 | The sandbox guest (PS-A-03): `delulu __guest`, the child that runs a program while holding no |
| `src/identity.rs` | 1223 | PS-B-03: identity separation — a sandbox guest that runs as a principal other than the operator. |
| `src/jail.rs` | 1737 | PS-A-04: the OS jail around a sandbox guest. |
| `src/launcher.rs` | 184 | PS-E-04 (`V2_OPENSHELL_STUDY.md` §4.4): an external launcher, resolved once, hashed, pinnable — and, |
| `src/locale.rs` | 304 | Locale selection + the first-run experience (Stage 8, spec §6.2–§6.3). |
| `src/lsp.rs` | 2191 | `delulu lsp` — the language server (Stage 8, spec §3). Stdio, LSP 3.17, one instance |
| `src/main.rs` | 114 | The `delulu` CLI (spec §9.5). Terminal-first: everything the language can do is reachable |
| `src/mcp.rs` | 858 | P4-03: `delulu mcp` — a Model Context Protocol server over stdio, READ-ONLY by construction |
| `src/microvm.rs` | 1476 | PS-C — L2, the microVM on Linux + KVM (V2 security model §6–§7). |
| `src/monitor_cmd.rs` | 1118 | P8-04: `delulu monitor watch` — an out-of-band monitor that quarantines a run by revoking it. |
| `src/morph_file.rs` | 244 | Loading surface morphs from disk (Stage 8 §6.5; `docs/design/SYNTAX_MORPH_SPEC.md`). |
| `src/new.rs` | 304 | `delulu new` — start a package that already works. |
| `src/openshell.rs` | 692 | PS-E-05 (a), D-V2-82: `delulu sandbox policy <file> --format openshell` — the wall an OpenShell |
| `src/pipe_channel.rs` | 582 | PS-B-03: the sandbox channel of a Windows guest started under a separate identity. |
| `src/policy.rs` | 526 | PS-A-06: `SandboxPolicy` — what a run's confinement IS, as one value. |
| `src/repl.rs` | 161 | A pragmatic Stage-1 REPL (§9.5, acceptance criterion 1). Declarations accumulate; an |
| `src/run_cmd.rs` | 2577 | `delulu run` — the command that actually executes a program. |
| `src/sandbox.rs` | 689 | `delulu sandbox probe [--json]` (PS-0-04): which isolation levels this host can give a program |
| `src/say.rs` | 99 | What this binary says to a person, held to one rule: only the toolchain moves the cursor (SAY-1, D-V2-253). |
| `src/schema.rs` | 1075 | P4-09: `delulu schema` — the JSON the toolchain emits, described as JSON Schema, and checked. |
| `src/signing.rs` | 898 | Signing + the registry client groundwork (Stage 8, phase 8h; spec §7). |
| `src/toolchain.rs` | 167 | P4-02: `delulu toolchain --json` — what this toolchain IS, as data. |
| `src/within.rs` | 1635 | P9-01 — `delulu authority FILE --within BOUNDARY` (`V2_OPENSHELL_STUDY.md` §4.8, `V2_P9_DESIGN.md`). |

### `delulu-atlas`

The Atlas: a typed, deterministic code + authority graph derived only from Delulu compiler facts

- **Depends on:** `delulu-check`, `delulu-diag`, `delulu-syntax`
- **Depended on by:** `delulu`  ← change this crate, and these must be re-checked
- **Modules:** 6 files, 2325 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/build.rs` | 538 | Build an [`Atlas`] from compiler facts — and *only* from compiler facts. |
| `src/formats.rs` | 444 | Tool + browser formats: `dot` (Graphviz), `mermaid` (module-level), and a self-contained |
| `src/lib.rs` | 265 | The Atlas — a typed, deterministic graph of a checked Delulu program, derived ONLY from |
| `src/model.rs` | 303 | The Atlas data model: typed nodes and edges, stable ids, and the versioned `atlas/1` envelope. |
| `src/query.rs` | 450 | Agent-side query verbs: `node`, `path`, `callers`, `calls`, `why`. Each answers a small |
| `src/render.rs` | 325 | Human/agent text formats for the atlas: the `tree` overview and the token-budgeted `digest`. |

### `delulu-broker`

DeluluLang custody core (Stage 5): the ⊑ attenuation lattice, the in-memory grant tree, the two validation classes with revocation epochs, the hash-chained audit log, and MAC-signed lease tokens. Transport-free — no sockets, no daemon, no runtime wiring.

- **Depends on:** `delulu-check`, `delulu-diag`
- **Depended on by:** `delulu`, `delulu-fuzz-targets`, `delulu-runtime`  ← change this crate, and these must be re-checked
- **Modules:** 19 files, 14830 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/audit.rs` | 2169 | Phase 5d — the append-only, hash-chained audit log (spec §7, invariant 26). |
| `src/authority.rs` | 648 | Phase 5a — the `⊑` attenuation lattice (spec §A.3, R-7; Constitution §5.16 law 1). |
| `src/budget_scope.rs` | 187 | PS-B-05: the resource-budget dimension of authority. |
| `src/cert.rs` | 1821 | RFC 0001 phase F2 — the **grant certificate**: an offline, self-describing, chain-verifiable |
| `src/deadman.rs` | 500 | P8-04 step 5 — a dead-man FOR A NODE, held by the broker: what happens when a monitor dies |
| `src/device_scope.rs` | 506 | RFC 0001 phase F1 — the **device** scope dimension and its lattice (build-order D12e). |
| `src/diag.rs` | 503 | Broker denials and their mapping to `delulu_diag::Diagnostic`. |
| `src/guard.rs` | 2065 | Stage 5 chunk 6 (phases 5k–5m) — **the Guard**: a dcg-inspired principal-approval layer. |
| `src/ids.rs` | 80 | GrantId sources (ruling 3: determinism injection). |
| `src/lease.rs` | 837 | Phase 5e — portable lease tokens: `delegate` / `redeem` / `rotate_key` (spec §2, §3.2). |
| `src/lib.rs` | 85 | `delulu-broker` — DeluluLang custody core (Stage 5, "Custody"). |
| `src/netscope.rs` | 753 | P9-05 (a), D-V2-138 — a `net` scope entry is `HOST` or `HOST/PATTERN`, and this is the one reading of it: the … |
| `src/ocsf.rs` | 358 | PS-E-06 — the audit chain, exported as OCSF 1.8.0 events, and still verifiable |
| `src/path.rs` | 627 | Pure-lexical path descendant semantics for the `⊑` lattice (Stage 5, spec §A.3 "path is a |
| `src/proposal.rs` | 408 | P9-03 step 3 (D-V2-125): proposals — a refused run asks for authority, and an approver answers it. |
| `src/secrets.rs` | 908 | Phase 5g — the broker-resident secret store (spec §4.4, invariant 23). |
| `src/time.rs` | 53 | The pluggable TTL clock (ruling 3: determinism injection). |
| `src/tree.rs` | 1301 | Phase 5b — the in-memory grant tree (spec §3): issue / attenuate / revoke / inspect / tree. |
| `src/validate.rs` | 1021 | Phase 5c — the two validation classes + revocation epochs (spec §4). |

### `delulu-check`

DeluluLang name resolution, type & effect/authority checker — the soundness core

- **Depends on:** `delulu-diag`, `delulu-syntax`
- **Depended on by:** `delulu`, `delulu-atlas`, `delulu-broker`, `delulu-conform`, `delulu-fuzz`, `delulu-fuzz-targets`, `delulu-runtime`, `delulu-wasm`  ← change this crate, and these must be re-checked
- **Modules:** 19 files, 20625 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/authority.rs` | 124 | The whole-program authority report (spec §10.5) — the data behind `delulu authority`, |
| `src/check.rs` | 5894 | The type & effect/authority judgment (spec §6.2–§6.5). THE HEART. |
| `src/deprecation.rs` | 169 | The deprecation registry and DL1801 (Stage 9c, spec §2.2). |
| `src/deps.rs` | 1772 | Cross-package dependency resolution and whole-workspace checking (Stage 2 §3–§4). |
| `src/dir.rs` | 1482 | DIR — the Delulu typed IR (Stage 6 "Live", spec §2.3). |
| `src/fuzz.rs` | 133 | The fuzz properties for the checker's parsers of untrusted bytes (RW 5.4, V2 P7). |
| `src/lib.rs` | 2869 | DeluluLang name resolution, type & effect/authority checking — the soundness core. |
| `src/lockfile.rs` | 573 | The authority lockfile (`delulu.lock`), Stage 2 §4.4. |
| `src/main_outcome.rs` | 110 | What a program's `main` says about how the run went (DL0909, D-V2-241). |
| `src/manifest.rs` | 530 | The canonical compile-time package manifest (`delulu.toml`), Stage 2 §3.2. |
| `src/package.rs` | 297 | Package loading and module-graph discovery (Stage 2, §3). A package is a directory with a |
| `src/plugin.rs` | 580 | `kind = "plugin"` packages: the plugin manifest tables and the manifest-vs-code fence |
| `src/prim_table.rs` | 522 | The declarative primitive-table index (Stage 9, invariant 42 — the coverage law). |
| `src/program.rs` | 662 | Whole-program (multi-module) checking (Stage 2, §5). Stage 1's `check_source` handles one |
| `src/rcap_check.rs` | 2199 | The reference-capability checking PASS (Stage 7, phases 7c–7f) — the second checking axis. |
| `src/rcaps.rs` | 737 | Reference-capability core (Stage 7, spec §3) — Pony's production-proven system, adopted |
| `src/resolve.rs` | 949 | Name resolution (spec §5): build the declaration table for a module, detect duplicates |
| `src/ty.rs` | 497 | The representation of authority in the type system (spec §6.1). |
| `src/unify.rs` | 526 | Inference context and unification (spec §6.2, audit R-3/R-3b). |

### `delulu-conform`

The DeluluLang conformance coverage law (invariant 42): delulu-conform --coverage

- **Depends on:** `delulu-check`, `delulu-diag`, `delulu-syntax`
- **Depended on by:** —  ← change this crate, and these must be re-checked
- **Modules:** 5 files, 2171 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/lib.rs` | 677 | The conformance coverage law (Stage 9, invariant 42), mechanized. |
| `src/main.rs` | 109 | `delulu-conform` — the conformance coverage tool (Stage 9, invariant 42). |
| `src/reference.rs` | 355 | The generated half of the language reference (Stage 9b, spec §2.1). |
| `src/rules.rs` | 574 | The normative rule index (Stage 9b, spec §2.1) — one entry per normative statement of |
| `src/tests.rs` | 456 | Tests for the coverage tool itself (Stage 9a, house rule 3 — every check has its skip-branch |

### `delulu-diag`

DeluluLang diagnostics: spans, source map, code registry, JSON envelope, typed repairs, human renderer

- **Depends on:** —
- **Depended on by:** `delulu`, `delulu-atlas`, `delulu-broker`, `delulu-check`, `delulu-conform`, `delulu-fuzz`, `delulu-runtime`, `delulu-syntax`, `delulu-wasm`  ← change this crate, and these must be re-checked
- **Modules:** 9 files, 4102 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/catalog.rs` | 445 | The message-catalog layer (Stage 8, spec §6.1) — the localization foundation. |
| `src/codes.rs` | 2222 | The Stage-1 diagnostic code registry (spec §10.3). |
| `src/diagnostic.rs` | 192 |  |
| `src/json.rs` | 173 | The machine-facing JSON envelope (spec §10.1–§10.2). Field names and shapes are |
| `src/lib.rs` | 30 | DeluluLang diagnostics. |
| `src/palette.rs` | 592 | The Palette — a role-based color system for every human-facing CLI surface (Surface addendum |
| `src/render.rs` | 329 | Human-facing rendering. This text is presentation, not contract: it may change |
| `src/source.rs` | 92 |  |
| `src/span.rs` | 27 |  |

### `delulu-fuzz`

DeluluLang differential fuzz harness: generate programs, check them, and assert the runtime trace is a subset of the statically computed row (the Effect-Soundness theorem, fuzzed)

- **Depends on:** `delulu-check`, `delulu-diag`, `delulu-runtime`
- **Depended on by:** —  ← change this crate, and these must be re-checked
- **Modules:** 3 files, 853 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/danger.rs` | 390 | The danger-zone generator (campaign P17-D). |
| `src/lib.rs` | 416 | The DeluluLang differential fuzz harness (Stage 2, §7.2). |
| `src/main.rs` | 47 | `delulu-fuzz [iterations] [seed]` — run a differential fuzz campaign (spec §7.2). Default is |

### `delulu-measure`

The DeluluLang measurement program (Stage 9): the published, reproducible evidence

- **Depends on:** —
- **Depended on by:** `delulu`  ← change this crate, and these must be re-checked
- **Modules:** 7 files, 2982 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/ai_usability.rs` | 810 | The V2 AI usability benchmark (P4-08, `docs/DELULULANG_V2/V2_AI_NATIVE_DESIGN.md` §4). |
| `src/corpus.rs` | 223 | Study A's corpus: real-shaped packages with real dependency graphs (Stage 9d, spec §3.1). |
| `src/lib.rs` | 26 | The DeluluLang measurement program (Stage 9, spec §3) — the published, reproducible evidence |
| `src/main.rs` | 262 | `delulu-measure` — runs the Stage 9 measurement studies and writes their raw data. |
| `src/study_a.rs` | 460 | Study A — whole-program authority verification at scale (Stage 9d, spec §3.1). |
| `src/study_b.rs` | 444 | Study B — agent task success and repair loops (Stage 9e, spec §3.2). |
| `src/study_c.rs` | 757 | Study C — the performance honesty baseline (Stage 9e, spec §3.3). |

### `delulu-registry`

The DeluluLang package registry (Stage 9): sparse index, publish API, server-side authority recomputation

- **Depends on:** `delulu-runtime`
- **Depended on by:** —  ← change this crate, and these must be re-checked
- **Modules:** 4 files, 1579 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/lib.rs` | 673 | The DeluluLang package registry (Stage 9g, spec §5). |
| `src/main.rs` | 259 | `delulu-registry` — run the package registry (Stage 9g, spec §5). |
| `src/tests.rs` | 518 | The registry's policies, tested (Stage 9g — release criterion 5). |
| `src/token.rs` | 129 | Scoped, revocable publish tokens (Stage 9g, spec §5). |

### `delulu-runtime`

DeluluLang runtime: values, capability table, Stage-1 grant broker, tree-walking interpreter

- **Depends on:** `delulu-broker`, `delulu-check`, `delulu-diag`, `delulu-syntax`
- **Depended on by:** `delulu`, `delulu-fuzz`, `delulu-fuzz-targets`, `delulu-registry`, `delulu-wasm`  ← change this crate, and these must be re-checked
- **Modules:** 26 files, 26655 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/actors.rs` | 1786 | The native actor runtime (Stage 7 phase 7g, spec §6). |
| `src/adapter.rs` | 767 | The first real hardware adapter: a **line-protocol subprocess** (`Profile::Hw`). |
| `src/apart.rs` | 163 | A function run apart from everything it captured (SECRET-KEEP-1, D-V2-250). |
| `src/beneath.rs` | 776 | Opening a checked path so that what is opened is what was checked (campaign finding FS-RACE-1). |
| `src/broker.rs` | 827 | The Stage-1 capability broker (spec §7.2). In Stage 1 the CLI *is* the human-controlled |
| `src/channel.rs` | 2220 | `delulu-sandbox-channel/3` (PS-A-02; `/2` since RW 4.23 added [`ReqBody::Confined`]; `/3` since |
| `src/compute.rs` | 626 | Stage 10 phase 10h — heterogeneous compute (Track F, spec §7, invariants 49 and 50). |
| `src/custody.rs` | 416 | Phase 5f — the `Custody` trait: the seam between the runtime and *where authority lives*. |
| `src/cycles.rs` | 288 | The per-worker cycle collector (Stage 10 phase 10d, Track B1, spec §3). |
| `src/device.rs` | 1436 | Stage 10 phase 10f — the device broker: dead-man leases, the reference simulator, and the |
| `src/egress.rs` | 1473 | The egress client (PS-B-02, owner ruling D-V2-30): the first code in DeluluLang that sends a byte |
| `src/egress/tests.rs` | 1584 | The egress client's tests. Most of the policy is tested OFFLINE, with a resolver and a transport |
| `src/foreign.rs` | 456 | Stage 4 C FFI runtime (spec §4). **Every native-dependency line in the interpreter lives here** |
| `src/interp.rs` | 3588 | The Stage-1 tree-walking interpreter (spec §7). It runs the *checked* AST, so it assumes |
| `src/lib.rs` | 494 | DeluluLang runtime: values, the capability table, the Stage-1 grant broker, and the |
| `src/netclass.rs` | 334 | Special-use network addresses (NE-18, owner ruling D-NE-28, PS-0-09). |
| `src/plugin.rs` | 2303 | The plugin loader (Stage 6 "Live", spec §3.1) — steps 1–4 land in phase 6d. |
| `src/pqc.rs` | 484 | Stage 10 phase 10i — post-quantum signatures (Track G, spec §8, invariant 51). |
| `src/prim.rs` | 2816 | The runtime primitive table (spec §7.3): the execution half of the effect truth. Every |
| `src/python.rs` | 328 | Stage 4 embedded-CPython runtime (spec §5). **Every PyO3 line in the interpreter lives here**, |
| `src/scrub.rs` | 108 | RW 4.67: a secret's bytes leave no copy behind in this process once a send is done. |
| `src/sim.rs` | 399 | The reference device simulator, and the device PROCESS it can be run as (P8-03). |
| `src/sink.rs` | 104 | The effect seam (PS-A-01): the ONE trait every capability operation passes through. |
| `src/trace.rs` | 576 | Effect tracing (spec §6.1): the executable soundness witness. Every EFFECTFUL primitive |
| `src/value.rs` | 1670 | Runtime values, environments, and capability values (spec §7.1). |
| `src/verified_adapter.rs` | 633 | P8-02: a device driver whose **logic is a Verified-class plugin** (`V2_P8_DESIGN.md`). |

### `delulu-survey`

The Survey: a measured, provenance-carrying map of the DeluluLang REPOSITORY — every edge cites the file and line it was read from

- **Depends on:** —
- **Depended on by:** `delulu`  ← change this crate, and these must be re-checked
- **Modules:** 14 files, 4988 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/answers.rs` | 144 | The machine answers to the questions asked of the map: `query`/`rdeps` (one hop) and |
| `src/codeowners.rs` | 190 | `.github/CODEOWNERS` — which paths are **entrenched**. |
| `src/diff.rs` | 197 | `delulu-survey diff <git-ref>` (P4-06): what a change touched, and everything that breaks because |
| `src/health.rs` | 277 | Repository health — the single place that knows what a healthy map looks like. |
| `src/lib.rs` | 720 | The Survey — a measured map of the DeluluLang **repository**. |
| `src/main.rs` | 498 | `delulu-survey` — build, query, and staleness-check the repository map. |
| `src/manifest.rs` | 266 | Cargo manifests — the ground truth for "which crate depends on which". |
| `src/mdown.rs` | 528 | Reading Markdown. |
| `src/paths.rs` | 342 | Resolving a path someone wrote in prose or a comment to a file that is actually there. |
| `src/render.rs` | 338 | The three channels the Survey publishes on. |
| `src/rust.rs` | 482 | Reading Rust source as text. |
| `src/scan.rs` | 214 | Walking the tree and deciding what each file *is*. |
| `src/verbs.rs` | 152 | The CLI's verbs, read from the one `match` that dispatches them — and the tests that drive each. |
| `src/verify.rs` | 640 | Cross-checking — the pass that decides whether an extracted relation is trustworthy. |

### `delulu-syntax`

DeluluLang lexer, token model, AST, and error-recovering recursive-descent parser

- **Depends on:** `delulu-diag`
- **Depended on by:** `delulu`, `delulu-atlas`, `delulu-check`, `delulu-conform`, `delulu-runtime`, `delulu-wasm`  ← change this crate, and these must be re-checked
- **Modules:** 9 files, 10072 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/ast.rs` | 697 | The Stage-1 AST (spec §4). Every node that can carry a diagnostic has a `Span`; |
| `src/fmt.rs` | 2354 | `delulu fmt` — the canonical formatter (Stage 8, spec §4). One style, zero options. |
| `src/grammar.rs` | 115 | The declarative grammar-production index (Stage 9, invariant 42 — the coverage law). |
| `src/lexer.rs` | 1522 | The Stage-1 lexer (spec §2), including Go-style automatic statement |
| `src/lib.rs` | 38 | DeluluLang syntax: tokens, lexer, AST, parser (Stage-1 spec §2–§4). |
| `src/morph.rs` | 700 | Surface-syntax morphs (Stage 8 §6.5; `docs/design/SYNTAX_MORPH_SPEC.md`). |
| `src/num.rs` | 186 | The language's one rule for turning written decimal text into a `Float`. |
| `src/parser.rs` | 3893 | The Stage-1 parser (spec §3): error-recovering recursive descent with a Pratt |
| `src/token.rs` | 567 | The Stage-1 token model (spec §2). |

### `delulu-wasm`

DeluluLang WASM backend (Stage 3): compile checked programs to WebAssembly and run them under an embedded, deny-by-default Wasmtime host

- **Depends on:** `delulu-check`, `delulu-diag`, `delulu-runtime`, `delulu-syntax`
- **Depended on by:** `delulu`  ← change this crate, and these must be re-checked
- **Modules:** 9 files, 15720 lines

| Module | Lines | What it is |
|---|---:|---|
| `src/actors.rs` | 265 | Stage 7 phase 7h — the WASM engine's cooperative single-threaded actor scheduler (spec §6.5). |
| `src/artifact.rs` | 344 | The `.dwx` artifact (spec §5): a WebAssembly module that carries its compiler-computed authority |
| `src/codegen.rs` | 7801 | Phase 3a/3b code generation: DeluluLang → core WebAssembly. |
| `src/dpx.rs` | 846 | The `.dpx` plugin artifact container (Stage 6 "Live", spec §2.2). |
| `src/gen.rs` | 520 | A tiny generator of random *pure* DeluluLang programs, used to differentially test the WASM |
| `src/host.rs` | 3661 | The embedded Wasmtime host (Phase 3a/3b). |
| `src/lib.rs` | 1196 | DeluluLang WASM backend (Stage 3, "Containment"). Compiles checked programs to WebAssembly |
| `src/limits.rs` | 638 | Contained plugin execution limits and **honest trap attribution** (Stage 6 §5.1, trap 5). |
| `src/reify.rs` | 449 | `str` and `==` of a list, an option, a result, a sum or a record on the WASM engine, answered by the … |

## The commands

Every `delulu` command, read from the one `match` that dispatches them. **Handled in** is read from
the arm on the cited line. **Test suites that drive it** is *inferred*: a suite is counted when its
text holds the command as the first string of an argument list, which is how the suites call the
binary — a guess good enough to choose which tests to run, never evidence that a path is covered.
Ask for the list with `delulu-survey query verb:<name>`, and for a module's commands and their
suites with `delulu-survey impact mod:<path> --depth 2`.

| Command | Handled in | Arm | Test suites that drive it (inferred) |
|---|---|---|---:|
| `add` | `crates/delulu/src/signing.rs` | `crates/delulu/src/cli.rs:1257` | 4 |
| `atlas` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1265` | 11 |
| `audit` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1267` | 19 |
| `authority` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1263` | 44 |
| `broker` | `crates/delulu/src/brokerd.rs` | `crates/delulu/src/cli.rs:1270` | 19 |
| `build` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1259` | 18 |
| `check` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1243` | 43 |
| `completions` | `crates/delulu/src/completions.rs` | `crates/delulu/src/cli.rs:1303` | 2 |
| `deploy` | `crates/delulu/src/deploy.rs` | `crates/delulu/src/cli.rs:1256` | 4 |
| `device` | `crates/delulu/src/device_cmd.rs` | `crates/delulu/src/cli.rs:1289` | 4 |
| `doctor` | `crates/delulu/src/doctor.rs` | `crates/delulu/src/cli.rs:1280` | 5 |
| `edit` | `crates/delulu/src/edit.rs` | `crates/delulu/src/cli.rs:1245` | 3 |
| `examples` | `crates/delulu/src/examples.rs` | `crates/delulu/src/cli.rs:1288` | 4 |
| `explain` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1279` | 8 |
| `fix` | `crates/delulu/src/fix.rs` | `crates/delulu/src/cli.rs:1244` | 3 |
| `fleet` | `crates/delulu/src/fleet.rs` | `crates/delulu/src/cli.rs:1275` | 1 |
| `fmt` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1246` | 10 |
| `grants` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1268` | 18 |
| `guard` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1269` | 8 |
| `help` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1307` | 0 |
| `keygen` | `crates/delulu/src/signing.rs` | `crates/delulu/src/cli.rs:1252` | 11 |
| `locale` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1277` | 3 |
| `lock` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1260` | 5 |
| `login` | `crates/delulu/src/signing.rs` | `crates/delulu/src/cli.rs:1258` | 3 |
| `lsp` | `crates/delulu/src/lsp.rs` | `crates/delulu/src/cli.rs:1250` | 1 |
| `mcp` | `crates/delulu/src/mcp.rs` | `crates/delulu/src/cli.rs:1251` | 0 |
| `monitor` | `crates/delulu/src/monitor_cmd.rs` | `crates/delulu/src/cli.rs:1290` | 2 |
| `morph` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1278` | 5 |
| `new` | `crates/delulu/src/new.rs` | `crates/delulu/src/cli.rs:1242` | 4 |
| `plugin` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1262` | 8 |
| `publish` | `crates/delulu/src/signing.rs` | `crates/delulu/src/cli.rs:1255` | 3 |
| `repl` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1266` | 1 |
| `run` | `crates/delulu/src/run_cmd.rs` | `crates/delulu/src/cli.rs:1261` | 65 |
| `sandbox` | `crates/delulu/src/sandbox.rs` | `crates/delulu/src/cli.rs:1271` | 19 |
| `schema` | `crates/delulu/src/schema.rs` | `crates/delulu/src/cli.rs:1287` | 16 |
| `secrets` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1276` | 10 |
| `sign` | `crates/delulu/src/signing.rs` | `crates/delulu/src/cli.rs:1253` | 5 |
| `skill` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1285` | 2 |
| `test` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1247` | 8 |
| `toolchain` | `crates/delulu/src/toolchain.rs` | `crates/delulu/src/cli.rs:1286` | 6 |
| `verify-sig` | `crates/delulu/src/signing.rs` | `crates/delulu/src/cli.rs:1254` | 4 |
| `why` | `crates/delulu/src/cli.rs` | `crates/delulu/src/cli.rs:1264` | 14 |

Internal subcommands — spawned by the host, never typed. Each is dispatched through a constant, so
its spelling is **not read here** (`DYNAMIC`): the map names the constant and does not guess its value.

- `foreign_worker::WORKER_SUBCOMMAND` → `crates/delulu/src/foreign_worker.rs` (`crates/delulu/src/cli.rs:1274`)
- `guest::GUEST_SUBCOMMAND` → `crates/delulu/src/guest.rs` (`crates/delulu/src/cli.rs:1295`)
- `guest::SANDBOX_RUN_SUBCOMMAND` → `crates/delulu/src/guest.rs` (`crates/delulu/src/cli.rs:1296`)
- `jail::HOST_WATCH_SUBCOMMAND` → `crates/delulu/src/jail.rs` (`crates/delulu/src/cli.rs:1302`)
- `microvm::REAPER_SUBCOMMAND` → `crates/delulu/src/microvm.rs` (`crates/delulu/src/cli.rs:1299`)

## Diagnostic codes

Allocated in `crates/delulu-diag/src/codes.rs` and never reused. Below, each code's
**range** is mapped to the crates whose source raises it — read from the source, so it is
where the code is *produced*, not where someone wrote its number in a comment.

| Range | Codes | Raised in |
|---|---:|---|
| `DL00xx` | 2 | `delulu` |
| `DL01xx` | 8 | `delulu`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-syntax` |
| `DL02xx` | 13 | `delulu`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-fuzz`, `delulu-measure`, `delulu-syntax` |
| `DL03xx` | 7 | `delulu`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-measure`, `delulu-runtime`, `delulu-survey`, `delulu-syntax`, `delulu-wasm` |
| `DL04xx` | 14 | `delulu`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-fuzz`, `delulu-measure`, `delulu-runtime`, `delulu-survey`, `delulu-syntax`, `delulu-wasm` |
| `DL05xx` | 4 | `delulu`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-fuzz`, `delulu-measure`, `delulu-survey` |
| `DL06xx` | 5 | `delulu`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-fuzz`, `delulu-runtime`, `delulu-syntax`, `delulu-wasm` |
| `DL07xx` | 3 | `delulu`, `delulu-broker`, `delulu-conform`, `delulu-diag`, `delulu-measure`, `delulu-runtime`, `delulu-wasm` |
| `DL08xx` | 3 | `delulu`, `delulu-broker`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-runtime` |
| `DL09xx` | 9 | `delulu`, `delulu-broker`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-measure`, `delulu-runtime`, `delulu-syntax`, `delulu-wasm` |
| `DL10xx` | 12 | `delulu`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-measure`, `delulu-registry` |
| `DL11xx` | 2 | `delulu`, `delulu-conform`, `delulu-diag`, `delulu-runtime`, `delulu-wasm` |
| `DL12xx` | 6 | `delulu`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-measure`, `delulu-wasm` |
| `DL13xx` | 8 | `delulu`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-runtime`, `delulu-syntax`, `delulu-wasm` |
| `DL14xx` | 21 | `delulu`, `delulu-broker`, `delulu-conform`, `delulu-diag`, `delulu-runtime`, `delulu-wasm` |
| `DL15xx` | 11 | `delulu`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-runtime`, `delulu-syntax`, `delulu-wasm` |
| `DL16xx` | 10 | `delulu`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-runtime`, `delulu-syntax`, `delulu-wasm` |
| `DL17xx` | 20 | `delulu`, `delulu-conform`, `delulu-diag`, `delulu-registry`, `delulu-runtime`, `delulu-syntax` |
| `DL18xx` | 2 | `delulu`, `delulu-check`, `delulu-diag` |
| `DL19xx` | 13 | `delulu`, `delulu-broker`, `delulu-check`, `delulu-conform`, `delulu-diag`, `delulu-registry`, `delulu-runtime`, `delulu-syntax` |
| `DL99xx` | 1 | `delulu`, `delulu-conform`, `delulu-diag` |

## Where the decisions live

Rulings are allocated **one namespace per stage**, so `D21` alone is ambiguous — the Stage-9
`D21` and the Stage-10 `D21` are different decisions. The Survey namespaces them `S<stage>-D<n>`.

| Namespace | Rulings | Allocated in |
|---|---:|---|
| `S10` | 88 | `docs/design/STAGE10_BUILD_ORDER.md` |
| `S6` | 8 | `docs/design/STAGE6_BUILD_ORDER.md` |
| `S7` | 11 | `docs/design/STAGE7_BUILD_ORDER.md` |
| `S8` | 15 | `docs/design/STAGE8_BUILD_ORDER.md` |
| `S9` | 22 | `docs/design/STAGE9_BUILD_ORDER.md` |

## Where to start

| If you want to… | Read |
|---|---|
| understand the promise | `docs/design/CONSTITUTION.md` |
| use the language | `docs/GETTING_STARTED.md` |
| drive it from a program | `docs/for-agents.md` |
| change the type or effect system | `crates/delulu-check/` |
| change what a grant means | `crates/delulu-broker/` — and read the campaign first |
| know why something is the way it is | the ruling namespaces above |
| know what is still wrong | [DISCREPANCIES.md](DISCREPANCIES.md) |

### Querying this map

```
cargo run -p delulu-survey -- query crate:delulu-check   # neighbourhood of a node
cargo run -p delulu-survey -- rdeps crate:delulu-diag    # what breaks if I change it
cargo run -p delulu-survey -- findings                   # the discrepancy list
cargo run -p delulu-survey -- check                      # is this map current?
```
