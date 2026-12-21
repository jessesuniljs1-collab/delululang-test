# Disk cleanup — 2026-12-21

A record of what was deleted from `D:\nelan`, from `C:` and from WSL's disk, what was kept, and **how each deletion
was checked before it happened**. It repeats the method of [`DISK-CLEANUP-2026-11-10.md`](DISK-CLEANUP-2026-11-10.md)
and [`DISK-CLEANUP-2026-10-17.md`](DISK-CLEANUP-2026-10-17.md).

This is an operations record, not a product document. Nothing here changes DeluluLang's behaviour, and nothing
tracked by git was touched.

## Why it happened

The owner saw `D:\nelan` at about **86 GB** while the GitHub download of the test repository is an 8 MB zip (28 MB
unpacked), and asked: *"Disk cleanup again. Delete whatever things not needed by delululang. Record whatever deleted.
Check in WSL. Delete only things related to delululang. Refer earlier disk cleanup files and logs … Also delete
unwanted files in C drive. 2nd Remainder - Delete things related to delululang only. Please please double verify and
check before deleting anything"*; during the session, *"Use survey and doctor"* and *"Check delululang WSL"*.

**The answer, a third time: Rust's build cache.** The zip holds only what git tracks. `cargo` keeps every artifact it
ever built in `target\` until `cargo clean`. Measured with robocopy in list mode (nothing copied):

| Folder | Size | Files |
|---|---:|---:|
| `D:\nelan\DeluluLang\target` | 49.71 GB | 42,750 |
| `D:\nelan\dl-fable-audit\target` (the `laptop/fable-deep-verification` worktree's cache) | 35.43 GB | 47,447 |
| everything else in `D:\nelan` (source, `.git`, `dist`, `editors`, transcripts, evidence, the backup bundle, …) | about 1.2 GB | |

## Before anything was deleted

- **Session start.** `git fetch origin`: `master` = `origin/master` = `0ec0a30d`, the tree clean, two stashes (kept),
  three worktrees. `cargo run -p delulu-survey -- check`: *ok: the Survey matches the tree (1807 nodes, 21817 edges)*;
  `cargo run -p delulu -- doctor --check`: *ok: 29 check(s) passed*. No `cargo`, `rustc` or `delulu` process on Windows
  or in WSL.
- **The PreToolUse gate had to be restored first.** `.claude/settings.local.json` (untracked) ran `agent_gate.py`
  from a 2026-10-24 session's scratchpad under `AppData\Local\Temp\claude\…`; that folder no longer existed, so the
  hook failed and refused every tool call. Two byte-identical copies (`cmp`) were found in
  `D:\nelan\dogfood-campaign\{repo,mirror}\2026-10-24\_head-chef\authority-public\`. The owner copied that folder to
  `%USERPROFILE%\.claude\authority-gate\` and pointed the hook there (settings backed up to
  `~/settings.local.json.bak-2026-12-21`). The gate restricts sub-agents only; the main session passes it.

## How "safe to delete" was established

1. **Pure caches only by their tag.** Every `target` deleted held cargo's `CACHEDIR.TAG`
   (`Signature: 8a477f597d28d172789f06886806bc55`); the WSL script refused any that did not.
2. **`.md` files first** (never delete a `.md`). The two `D:` caches held none. The three WSL caches held four
   `libffi-build/README.md`, each **byte-identical** (`cmp`) to `libffi-sys-2.3.0/libffi/README.md` in the cargo
   registry, which keeps it; the script re-checked this and would have refused any other. WSL `/tmp`'s five `.md`
   (`/tmp/dl-downloader/…`) are blobs in this repository (`git hash-object` → `git cat-file --batch-check`), and that
   folder is root-owned, so it was outside the deletion anyway. The Windows scratch held no `.md`.
3. **The worktree `dl-fable-audit`:** clean (`git status --ignored` shows only `target/` and
   `examples/greeter/target/`), its HEAD `3e0f45a3` an ancestor of `origin/master` and on
   `origin/laptop/fable-deep-verification`. Only its cache was removed; **the worktree is kept**.
4. **The WSL clone `delulu-src-img`** (made 2026-11-10 to rebuild the microVM images): no changes, no stash, HEAD
   `e349208` an ancestor of `origin/master`, and all 1,160 commits reachable from its refs present in `D:`
   (`git cat-file --batch-check`: 0 missing). The script re-checked status, stash and HEAD just before deleting.
5. **Every test-scratch name was traced to the test or module that makes it**, stem by stem (`dlmon-` `monitor_cli.rs`,
   `dle` `broker_cli.rs`, `dlb` and `delulu_audit` `delulu-broker/src/audit.rs`, `delulu_brokerd` `brokerd.rs`,
   `delulu-egress-` `egress.rs`, `delulu-bg-` `breakglass.rs`, `delulu-budget-` `run_cmd.rs`, `delulu_sign_`
   `signing_cli.rs`, `delulu_prov_` `provenance.rs`, `delulu_testrun_` `test_runner_cli.rs`, `delulu-corpus-`
   `corpus_cli.rs`, `delulu_tooling_` `tooling.rs`, `delulu_locplug_` `locale_plugin_cli.rs`, `delulu_hw_`
   `hw_adapter_cli.rs`, `delulu_deps_test_` `delulu-check/src/deps.rs`, and 40 more). Every `dl*` name that is not
   `delulu*` was one of `dlmon`, `dle`, `dlb`. Nothing modified in the last hour was touched (newest: 2026-11-30).
6. **What is not DeluluLang's was left alone**, after checking: folders in WSL that are named nowhere in this
   repository, and in which a search for "delulu" found nothing.

## Deleted

| Where | Path | Size | How |
|---|---|---:|---|
| `D:` | `D:\nelan\DeluluLang\target` | 49.7 GiB, 42,750 files | `cargo clean` (11 s) |
| `D:` | `D:\nelan\dl-fable-audit\target` | 35.4 GiB, 47,447 files | `cargo clean` in the worktree — **the worktree kept** |
| `C:` | `%USERPROFILE%\AppData\Local\Temp\delulu*`, `dlmon*`, `dlb*`, `dle*` | 2,272 entries, 368 bytes of files (empty test-scratch folders, 2026-11-14 → 11-30) | a script with the guards above: 2,272 deleted, 0 failed, 0 refused, 0 left |
| WSL | `/home/user/delulu-kvm-target` | 3,359 MB, 5,480 files | pure cache (the `--cfg delulu_kvm` build) |
| WSL | `/home/user/delulu-gnu-target` | 3,288 MB, 5,084 files | pure cache |
| WSL | `/home/user/fable-audit-s1/dl/target` | 5,992 MB, 12,304 files | pure cache of the Fable audit's Linux clone — **the clone's source kept** (its working tree has local modifications) |
| WSL | `/home/user/delulu-src-img` | 437 MB, 9,527 files | clone at `e349208` — verified above |
| WSL | `/tmp/delulu*`, `/tmp/dl*` owned by `user`, older than an hour | 160 entries, 165 MB | spent test scratch (`delulu_brokerd_*` 50, `dlmon-*` 24, `delulu-cli-contract-*` 18, `delulu-fix-*` 15, `delulu-estop-*` 8, `delulu-mvm-*`, …) |

The WSL script logged each deletion and refused none.

## Kept deliberately

- **The repository, its `.git`, its two stashes and every branch**; the worktrees **`dl-launch`** (`launch/2.0.0`,
  on hold) and **`dl-fable-audit`** (only its cache removed); **`DeluluLang-history-2026-10-17.bundle`**;
  `DeluluLang-agent-transcripts`, `DeluluLang-private-prompts`, `dogfood-campaign` (it holds the gate's source),
  `fable-audit-evidence`, `recovery-research-20261113`, `worktree-notes-2026-09-17`, the owner's `github-zip`, and the
  loose review and logs in `D:\nelan`.
- **`DeluluLang\dist`**, **`editors\vscode\node_modules`**, and the tiny `target` folders of the tier-4 corpus and
  `examples/greeter`.
- **`%USERPROFILE%\.delulu`** (the broker's keys and audit chain), **`AppData\Local\DeluluLang`** (the autosave
  task), **`.cargo\bin\delulu.exe`** and the VS Code extension (updated only on the owner's word, RW 6.53), the
  toolchains (`.rustup`, `.elan`, the cargo registry), Claude Code's own folders (`Temp\claude`: the live sessions).
- **In Temp, not traced to DeluluLang, so kept:** `starve_channel_frozen.exe` and `starve_channel_frozen2.exe`
  (2026-10-23, 20 MB each; the name appears nowhere in this repository). Windows' and WSL's diagnostics
  (`DiagOutputDir` 3.4 GB, `wsl-crashes` 2.4 GB) are the operating system's, not DeluluLang's.
- **In WSL:** `fable-audit-s1`'s clone and evidence files, `delulu-f1`, `delulu-linux2`, `microvm-image-a`/`-b`,
  `bin` (Firecracker), `psc`, `agent-lab`, `agent-lab2`, `agent-lab3`, `delulu-dist`, `dl-psa-arch`, `dl-mac-harden`,
  `dl_lab`, `vg`, `.cache/delulu-microvm` (kernel and Firecracker tarballs, signing keys), `.cache/miri`, `~/.cargo`,
  `~/.rustup`, the eleven root-owned `/tmp/delulu*`/`dl*` entries (the as-root microVM test's, and four tiny logs and
  a program of 2026-08-08/09), and everything that is not DeluluLang's.
- **Docker Desktop's disk** (`docker_data.vhdx`, 24.0 GB) — not examined: whatever it holds is Docker's, and
  deleting images is not a DeluluLang-only operation.

## Afterwards

- `cargo build -p delulu -p delulu-survey` on Windows (154 s; `target` 4.17 GB), so everyday commands start warm.
  The Linux caches were **not** rebuilt this time; the first WSL or KVM test run rebuilds them.
- WSL: `fstrim -v /` as root (*974.4 GiB trimmed*), `wsl --shutdown`, then the compaction elevated — `diskpart /s`
  with `select vdisk file="…\ext4.vhdx"`, `attach vdisk readonly`, `compact vdisk`, `detach vdisk`: *"DiskPart
  successfully compacted the virtual disk file."* WSL started again with its files in place (
  `fable-audit-s1/dl`, `microvm-image-a`, `.cache/delulu-microvm` listed).
- The Survey regenerated and `doctor --check` run after the last edit; their results are in `docs/CLOUD_SYNC_LOG.md`.

## Result

| | Before | After |
|---|---:|---:|
| `D:\nelan` | about 86 GB (the owner's reading; robocopy: 85.1 GiB in the two caches alone) | **5.32 GB** (5,318,181,009 bytes, 31,173 files; `DeluluLang\target` 4.17 GB after the rebuild) |
| `D:` free | 45,735,333,888 bytes (42.6 GiB) | **128,274,849,792 bytes (119.5 GiB)** |
| WSL used (`df /`) | not captured (the output was garbled by a `.wslconfig` warning) | 32 GB |
| `ext4.vhdx` on `C:` | 53,880,029,184 bytes (50.2 GiB) | **37,691,064,320 bytes (35.1 GiB)** |
| `C:` free | 69,978,136,576 bytes (65.2 GiB) | **93,088,227,328 bytes (86.7 GiB)** |

**About 98 GiB more free space in all — 76.9 GiB on `D:`, 21.5 GiB on `C:`.** On `D:` the caches removed (85.1 GiB)
less the rebuild (3.9 GiB) would give 81.2 GiB; the 4.3 GiB difference was not traced (`D:` keeps restore points,
whose storage needs an administrator to read). On `C:` the compaction accounts for 15.1 GiB; the other 6.4 GiB was
not traced to anything this session did (the Temp scratch was 368 bytes) — Windows itself may have released space
between the two readings.

**The lesson for next time:** the cache grows back with use (85 GB in the six weeks since 2026-11-10, two checkouts
building). `cargo clean` is always safe in this repository and in its worktrees; a worktree that is merged and kept
only for reference needs its `target` cleaned when its work ends. And a hook, script or tool the laptop depends on
must never live under `AppData\Local\Temp` — Windows and cleanups empty it.

## Second pass, the same evening

The owner asked again (a new session, `https://claude.ai/code/session_01Deh6WAUNBzyR3svbNKHeiY`): *"Disk cleanup
again. Delete whatever things not needed by delululang. Record whatever deleted. Check in WSL. Delete only things
related to delululang. Refer earlier disk cleanup files and logs"*. Between the two passes the day's advisory patch
(`e3ff5a80`, `V2_LOG.md` of this date) had run clippy over the workspace and the tests of `delulu-runtime`,
`delulu-wasm`, `delulu-registry` and ten `delulu` CLI targets on Windows — **one afternoon of tests regrew the cache
from 4.17 GB to 28.4 GB.**

**Before anything was deleted.** `git fetch origin`: `master` = `origin/master` = `64ca9a97`, the tree clean, two
stashes (kept), the same three worktrees. `survey check`: *ok: the Survey matches the tree (1809 nodes, 21840 edges)*;
`doctor --check`: *ok: 29 check(s) passed*. No `cargo`, `rustc`, `delulu` or `rust-analyzer` process running.
Measured with robocopy in list mode: `D:\nelan` 29,510,672,674 bytes, of which `DeluluLang\target` 28,382,506,629;
the `dl-fable-audit` and `dl-launch` worktrees have no `target` at all.

**Checked, the same method as above.**
- `DeluluLang\target` holds cargo's `CACHEDIR.TAG` (`Signature: 8a477f597d28d172789f06886806bc55`) and **no `.md`**.
- The Windows Temp held 147 `delulu*` folders (no file at the top level), all written 2026-12-21 15:46 → 15:53 by the
  afternoon's tests: 458 files, 311,240 bytes. Every name stem traced to its source: `delulu-registry`
  (`delulu-registry/src/tests.rs`, 19), `delulu-pld` (`plugin_load_cli.rs`, 11), `delulu_plugin` (`plugin_cli.rs`,
  11), `delulu-c5` (`delulu-registry/tests/criterion5_e2e.rs`, 5), `delulu-egress-` (`egress_cli.rs`,
  `delulu-runtime/src/egress.rs`), `delulu-teststate-` (`egress_cli.rs`), `delulu_sign_` (`signing_cli.rs`),
  `delulu_locplug_` (`locale_plugin_cli.rs`), `delulu_json_contract` (`json_contract.rs`), `delulu-pkgrun-`
  (`package_run.rs`), `delulu-guest` (`guest_cli.rs`, `delulu/src/guest.rs`), `delulu_prov` (`provenance.rs`).
  **Three `.md`**, each `README.md` in a `delulu-pkgrun-*-23488` folder, all git blob `95705627e965…` — byte-identical
  to the tracked `tests/corpus/tier4-multimodule/README.md`, which `package_run.rs` copies.
- **WSL: nothing to delete.** `df /` 32 GB used, as after the morning; no `CACHEDIR.TAG` anywhere under the home
  folder's first four levels nor in any DeluluLang folder (`delulu-f1`, `delulu-linux2`, `delulu-dist`,
  `dl-mac-harden`, `dl-psa-arch`, `dl_lab`, `fable-audit-s1`, `agent-lab`…`3`, `psc`, `vg`); nothing in them changed
  since 06:00 except `fable-audit-s1/dl` (the morning's own deletion of its `target`); `/tmp` holds only the eleven
  root-owned entries kept deliberately above. Nothing that is not DeluluLang's was opened.

**Deleted.**

| Where | Path | Size | How |
|---|---|---:|---|
| `D:` | `D:\nelan\DeluluLang\target` | 26.4 GiB, 19,813 files (cargo's count) | `cargo clean` (5 s) |
| `C:` | `%USERPROFILE%\AppData\Local\Temp\delulu*` (the twelve stems above) | 147 folders, 458 files, 311,240 bytes | a script that refused any other stem, anything written in the last 15 minutes and any `.md` but the verified README: 147 deleted, 0 failed, 0 refused, 0 left |

**Afterwards.** `cargo build -p delulu -p delulu-survey` (119 s; `target` 4,898,932,190 bytes, 4,672 files).

| | Before | After the deletion | After the rebuild |
|---|---:|---:|---:|
| `D:\nelan` | 29,510,672,674 bytes | 1,128,166,045 bytes | **6,027,098,235 bytes** (29,959 files) |
| `D:` free | 105,076,129,792 bytes (97.9 GiB) | 132,444,536,832 bytes (123.3 GiB) | **128,264,421,376 bytes (119.5 GiB)** |
| `C:` free | 93,778,538,496 bytes | 93,734,748,160 bytes | 93,775,028,224 bytes (unchanged: the Temp scratch was 0.3 MB) |

**21.6 GiB more free on `D:`** after the rebuild (25.5 GiB before it). Nothing tracked by git, no worktree, stash,
branch, toolchain, WSL folder or file outside DeluluLang was touched.

**The lesson, sharpened:** the cache does not grow over weeks only — a single afternoon of workspace clippy and a few
crates' tests rebuilt 24 GB. `cargo clean` after a verified, landed change is always safe here.

**The WSL disk compacted again, at the owner's word** (*"Also compact the WSL disk"*). Both distributions were
stopped and nothing of the owner's ran in Ubuntu once started (`ps`: only `/init`, `plan9` and the KVM `modprobe`).
`fstrim -v /` as root: *974.4 GiB (1046192713728 bytes) trimmed* (from Git Bash the path needs `MSYS_NO_PATHCONV=1`,
or `/sbin/fstrim` becomes a Windows path); `wsl --shutdown`; then, elevated, `diskpart /s` with
`select vdisk file="…\ext4.vhdx"`, `attach vdisk readonly`, `compact vdisk`, `detach vdisk`: *"DiskPart successfully
compacted the virtual disk file."* `ext4.vhdx` 37,691,064,320 → **37,690,015,744 bytes (1 MB less)** — as expected,
since WSL had not changed since the morning's compaction (`df /` 32 GB used before and after). WSL started again with
its files in place ( `fable-audit-s1/dl`, `microvm-image-a`, `delulu-linux2`,
`.cache/delulu-microvm`).

**Then `C:`, at the owner's word** (*"Also delete unwanted DeluluLang files in C drive"*). A search of
`%USERPROFILE%` to depth 4 for `*delulu*`, `*DeluluLang*`, `*dlmon*` and `*starve*`, and of `CrashDumps`, found:

| Path | Size | What it is, and how that was established | Decision |
|---|---:|---|---|
| `AppData\Local\CrashDumps\delulu.exe.{17256,24764,6580}.dmp` | 1,644,475,151 bytes | Windows' crash dumps of `delulu.exe`, 2026-08-02 → 08-10; nothing in the repository names them; the builds they came from are long gone | **deleted** |
| `AppData\Local\Temp\starve_channel_frozen.exe`, `…2.exe` | 2 × 20,878,848 bytes | **now traced** (the morning had kept them as untraced): both embed `D:\nelan\DeluluLang\crates\delulu-runtime\src\actors.rs`, `adapter.rs`, `broker.rs` … — `delulu-runtime` test binaries frozen on 2026-10-23 for a timing investigation; the two differ (`cmp`) | **deleted** |
| `AppData\Local\DeluluLang\guest-runtime\{00c5017fe9ada00c, 0f58b260055c6e7e, 1db71e330cd48184}` | 239,190,640 bytes | the runtime copies `delulu` makes for a sandboxed guest (`crates/delulu/src/identity.rs`, `runtime_copy`), keyed by the executable's path, size and time; their executables were removed by the `cargo clean` above, so they can never be used again (`prune_unused_copies` would have removed each after a day idle) | **deleted** |
| `…\guest-runtime\3b315a422875808a` | 79,783,120 bytes | the copy of the current build (`target\debug\delulu.exe` 20:48, copy last used 21:00) | kept |
| `AppData\Local\DeluluLang\autosave.*` | 0.4 MB | the autosave task's script, log and indexes | kept |
| `.delulu`, `.cargo\bin\delulu.exe`, the VS Code extension | | the broker's keys and audit chain; the installed toolchain (RW 6.53) | kept |
| `.claude\projects\D--nelan-DeluluLang` | 75 MB | the session transcripts and the head chef's memory | kept |
| `AppData\Local\Temp\claude` | 382 MB in all | Claude Code's own working area (DeluluLang's part: 18 MB of old task output) | kept |
| rustup toolchains `1.96.1` (pinned), `nightly` (Miri, fuzz), `stable` (the default) | | needed | kept |

Deleted: **1,925,423,487 bytes** (8 items, 0 failed). `C:` free 93,657,919,488 → **95,583,375,360 bytes**. The other
programs' crash dumps are not DeluluLang's and were left.
