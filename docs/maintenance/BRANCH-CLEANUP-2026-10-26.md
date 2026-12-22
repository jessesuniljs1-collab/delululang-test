# Branch cleanup — 2026-10-26

An operations record, in the discipline of [`DISK-CLEANUP-2026-10-17.md`](DISK-CLEANUP-2026-10-17.md) and
[`WORKTREE-CLEANUP-2026-10-21.md`](WORKTREE-CLEANUP-2026-10-21.md): what was removed, how each removal was checked
first, and what was kept. No commit was lost, and nothing in DeluluLang changed.

## Why

The owner, 2026-10-26: *"the repository has accumulated too many branches. Audit them and safely clean up stale,
redundant, and unnecessary branches while preserving valuable work and avoiding the loss of unmerged changes."*
`origin` held 91 branches. The last cleanup (2026-10-17, `docs/CLOUD_SYNC_LOG.md`) removed 23. Since then every
laptop pull request left its `laptop/…` branch behind, and every cloud session left its `claude/…` one.

## What was checked first

For every branch on `origin`, after `git fetch --prune`: `git merge-base --is-ancestor origin/BRANCH origin/master`.
If that failed, the same against `origin/launch/2.0.0`. If both failed, `git cherry origin/master BRANCH` and the
branch's own commits were read. A branch was removed only when its tip is in `master`'s or `launch/2.0.0`'s history,
or when its commits are reachable from the archive branch below. `master`, `launch/*`, `rc/*`, `archive/*` and
`autosave/*` were never candidates. The same check ran again immediately before the deletion.

## What was done

**81 branches removed from `origin`, each one already in a kept branch's history.** To restore one:
`git push origin <tip>:refs/heads/<name>`. Every tip below is a commit of `master`, except `launch-merge-1020`'s,
which is in `launch/2.0.0`.

| Branch | Tip | Last commit | Contained in |
|---|---|---|---|
| `claude/estop-observed-baseline` | `7d1a354` | 2026-10-18 | `master` |
| `claude/rw-4-17-normalization` | `7f10dad` | 2026-10-18 | `master` |
| `claude/monitor-chain-follower` | `5c342a8` | 2026-10-19 | `master` |
| `claude/rw-4-57-run-node` | `7e31a9a` | 2026-10-19 | `master` |
| `claude/study-c-remeasure` | `374e6d4` | 2026-10-19 | `master` |
| `claude/wasm-hygiene-2` | `f8ebb5c` | 2026-10-19 | `master` |
| `claude/wasm-oom-1` | `da550dd` | 2026-10-19 | `master` |
| `laptop/rw-4-69` | `f8ad487` | 2026-10-19 | `master` |
| `laptop/vm-posture` | `57f03dc` | 2026-10-19 | `master` |
| `laptop/wasm-loops` | `22f111b` | 2026-10-19 | `master` |
| `laptop/wasm-short` | `8365fe3` | 2026-10-19 | `master` |
| `claude/dwx-flags` | `5100c20` | 2026-10-20 | `master` |
| `claude/rw-7-20-egress-window` | `d5c53b3` | 2026-10-20 | `master` |
| `claude/wasm-read-scope` | `d3d30cb` | 2026-10-20 | `master` |
| `laptop/eq-fn` | `61859b4` | 2026-10-20 | `master` |
| `laptop/msg-cycles` | `4a16f66` | 2026-10-20 | `master` |
| `laptop/value-cycles` | `49f72d1` | 2026-10-20 | `master` |
| `laptop/wasm-emptylist` | `65b2329` | 2026-10-20 | `master` |
| `laptop/wasm-fields` | `dfcc69c` | 2026-10-20 | `master` |
| `laptop/wasm-float` | `1070b28` | 2026-10-20 | `master` |
| `laptop/wasm-fnref` | `5901dbb` | 2026-10-20 | `master` |
| `laptop/wasm-fswrite` | `2402b09` | 2026-10-20 | `master` |
| `laptop/wasm-list` | `9c6bf65` | 2026-10-20 | `master` |
| `laptop/wasm-narrow` | `9107f32` | 2026-10-20 | `master` |
| `laptop/wasm-parse` | `6ef7b12` | 2026-10-20 | `master` |
| `laptop/wasm-records` | `11979e3` | 2026-10-20 | `master` |
| `laptop/wasm-show` | `ef62b1d` | 2026-10-20 | `master` |
| `laptop/wasm-streq` | `c0628a2` | 2026-10-20 | `master` |
| `laptop/wasm-strmethods` | `c45790f` | 2026-10-20 | `master` |
| `laptop/dwx-actors` | `63b62f9` | 2026-10-21 | `master` |
| `laptop/dwx-actors-run` | `08732f8` | 2026-10-21 | `master` |
| `laptop/dwx-custody` | `3db9040` | 2026-10-21 | `master` |
| `laptop/epoch-window` | `5c93086` | 2026-10-21 | `master` |
| `laptop/launcher-witness` | `512b3d5` | 2026-10-21 | `master` |
| `laptop/lease-remedy` | `533124d` | 2026-10-21 | `master` |
| `laptop/net-path-record` | `82e6800` | 2026-10-21 | `master` |
| `laptop/p9-05-packages` | `d6634b0` | 2026-10-21 | `master` |
| `laptop/p9-05-requests` | `af50d28` | 2026-10-21 | `master` |
| `laptop/records-1021` | `92d07e2` | 2026-10-21 | `master` |
| `laptop/wasm-contains-compound` | `3f08f77` | 2026-10-21 | `master` |
| `laptop/wasm-http` | `8f098c5` | 2026-10-21 | `master` |
| `laptop/wasm-list-methods` | `320fc36` | 2026-10-21 | `master` |
| `laptop/wasm-maps` | `8791e81` | 2026-10-21 | `master` |
| `launch-merge-1020` | `1ad0160` | 2026-10-21 | `launch/2.0.0` |
| `laptop/autosave-push` | `20c44a8` | 2026-10-22 | `master` |
| `laptop/broker-slow-answer` | `39ba277` | 2026-10-22 | `master` |
| `laptop/broker-stop-waits` | `47b6e5b` | 2026-10-22 | `master` |
| `laptop/core-mechanized` | `36062f5` | 2026-10-22 | `master` |
| `laptop/deep-messages` | `cedc4e0` | 2026-10-22 | `master` |
| `laptop/deep-values` | `42cccd0` | 2026-10-22 | `master` |
| `laptop/gc-map` | `06d0808` | 2026-10-22 | `master` |
| `laptop/gc-map-cycles` | `c992f4a` | 2026-10-22 | `master` |
| `laptop/match-nested` | `665e9f6` | 2026-10-22 | `master` |
| `laptop/miri-exhaust-budget` | `6545c0f` | 2026-10-22 | `master` |
| `laptop/rcaps-depth` | `318c11c` | 2026-10-22 | `master` |
| `laptop/records-1022` | `04c88fa` | 2026-10-22 | `master` |
| `laptop/unc-grant-warning` | `a01b0ea` | 2026-10-22 | `master` |
| `laptop/wasm-nested-values` | `ecae085` | 2026-10-22 | `master` |
| `laptop/wasm-package-build` | `919941d` | 2026-10-22 | `master` |
| `laptop/wasm-secret-handle` | `8db031c` | 2026-10-22 | `master` |
| `laptop/channel-control-busy-runner` | `5cb7000` | 2026-10-23 | `master` |
| `laptop/ctutils-0385` | `96cdacb` | 2026-10-23 | `master` |
| `laptop/deploy-plan-scopes` | `a480cf0` | 2026-10-23 | `master` |
| `laptop/http-post` | `9086cb3` | 2026-10-23 | `master` |
| `laptop/launch-records` | `d6e8daf` | 2026-10-23 | `master` |
| `laptop/monitor-witness-says-why` | `3c637fe` | 2026-10-23 | `master` |
| `laptop/net-methods` | `173f718` | 2026-10-23 | `master` |
| `laptop/record-width` | `fce7052` | 2026-10-23 | `master` |
| `laptop/records-1023` | `c015942` | 2026-10-23 | `master` |
| `laptop/secret-audience` | `528663a` | 2026-10-23 | `master` |
| `laptop/send-rebind` | `1d87329` | 2026-10-23 | `master` |
| `laptop/send-url-let` | `78abf96` | 2026-10-23 | `master` |
| `laptop/type-size` | `d57a17c` | 2026-10-23 | `master` |
| `laptop/wasm-handles` | `c6d2b5d` | 2026-10-23 | `master` |
| `laptop/wasm-post` | `ef5c8ce` | 2026-10-23 | `master` |
| `laptop/cert-secret` | `03817c1` | 2026-10-24 | `master` |
| `laptop/const-check` | `230a2c0` | 2026-10-24 | `master` |
| `laptop/generic-rigid` | `7d117d1` | 2026-10-24 | `master` |
| `laptop/wasm-rem` | `0978cc3` | 2026-10-24 | `master` |
| `laptop/miri-methods` | `ee2d38c` | 2026-10-25 | `master` |
| `laptop/within-file-use` | `4838d64` | 2026-10-25 | `master` |

**Three branches with a commit `master` lacks were archived, then removed.** Each was recorded as superseded long
before. Their tips are parents of one commit with no files, `545bd3c`, on the new branch
**`archive/superseded-2026-10-26`**. Its message names each one. Before the removal, `git merge-base --is-ancestor TIP
545bd3c` held for all three. Restore one the same way. Never merge the archive branch.

| Branch | Tip | Last commit | What it was |
|---|---|---|---|
| `claude/wonderful-hamilton-bo8k53` | `0a438ad` | 2026-09-29 | a PS-E-02 witness of routine run 3, landed in revised form (superseded since run 10) |
| `claude/friendly-thompson-vz6m23` | `6c75524` | 2026-09-29 | RW 4.32's first form, from routine run 6, landed in revised form (superseded since run 10) |
| `laptop/wasm-handles-in-slots` | `e9124ea` | 2026-10-23 | parked WIP, finished and folded into `laptop/wasm-handles` (V2_LOG, 2026-10-23), not merged itself |

## What was kept (8 branches)

| Branch | Tip | Why |
|---|---|---|
| `master` | `69c054d` | the development line |
| `launch/2.0.0` | `07f90c0` | the prepared 2.0.0 release (launch steps 4–10 wait for the owner's word) |
| `rc/1.0.0-drill` | `acc6f11` | DRILL-001's one unmerged commit, the 1.0.0 drill's record (`HANDOFF.md`, *What was pushed*) |
| `archive/superseded-2026-10-26` | `545bd3c` | the three archived branches above |
| `autosave/laptop`, `autosave/laptop-dl-launch` | `f261890`, `ccb3241` | the laptop's autosave snapshots (`scripts/autosave.ps1`) — never merged, read at a session's start |
| `autosave/dogfood` | `ba3f0f2` | the 2026-10-24 agent campaign's workdirs and ledger (`docs/CLOUD_ROUTINE.md` cites its `VERIFIED.md`) |
| `claude/peaceful-carson-crfvfa` | `ee3c39a` | on-demand run 6's A10 fix (an empty list filled later with a sum or a record on WASM): committed, unrecorded, not landed when the weekly limit ended the run. The next item, not stale |

**Later the same day.** The A10 fix landed on `master` as `389b2d6`, a cherry-pick with the same code (#72). The branch
was then removed. `ee3c39a` is kept reachable by a second archive commit, `bd72da2`, a fast-forward of
`archive/superseded-2026-10-26` whose parents are `545bd3c` and `ee3c39a`. All four tips are in its history, and run 6's
witness runs (`40191526037`, `40191528017`) still name a commit anyone can fetch. #71's and #72's own branches
(`laptop/routine-milestones`, `laptop/a10-wasm`) were removed once each had landed, under the rule above.

## On the laptop

Every local branch whose tip is in `master`'s history was deleted with `git branch -d`, which refuses a branch that is
not merged. `laptop/wasm-handles-in-slots` was deleted with `-D` after the archive held it. The worktree
`D:\nelan\dl-launch` was switched from `launch-merge-1020` to `launch/2.0.0`. It was clean, and 0 commits ahead of
its upstream. `launch-merge-1020` was then deleted locally. Local `launch/2.0.0` was fast-forwarded to `origin`'s. The
two stashes were left as they were.

## So it does not pile up again

`docs/CLOUD_ROUTINE.md`, *Branches*, and `HANDOFF.md` §11.1. A session deletes from `origin` each `claude/*` and
`laptop/*` branch whose tip is in `master`'s history once it has landed, its own included, with the same check
immediately before.
