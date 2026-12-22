# Branch clean-up and the move into `local/`, 2026-12-22

**The owner's word** (2026-12-22): *"Merge Fable Branches into main. Merge Fable made files and other things kept outside the main
delululang folder to the main delululang folder (Local Repo). Delete all other branches. Before deleting branches, Merge all
branches to main. Keep autosave branch and if any other branches are absolutely needed, U can keep it. Record Everything. Double
Verify and Check Before Deleting and Merging Anything."* Decided in D-V2-242 and D-V2-243.

## What was kept

`master`; `autosave/laptop`, `autosave/laptop-dl-launch` and `autosave/dogfood` (snapshots, never merged); both stashes.

## What was merged, and then deleted

A branch is deleted only when its tip is an ancestor of `master` (`git merge-base --is-ancestor`), on the laptop and on
`origin` alike, so every commit stays reachable from `master` under the hash the documents cite.

| Branch | On | Tip | Last commit | In `master` |
|---|---|---|---|---|
| `archive/superseded-2026-10-26` | origin | `bd72da2d` | 2026-10-26 | yes |
| `claude/relaxed-brown-2l78i1` | origin | `0e6a00d5` | 2026-11-13 | yes |
| `codex/research-recovery` | laptop | `70b569a1` | 2026-11-13 | yes |
| `laptop/fable-deep-verification` | laptop and origin | `c62d6d1d` | 2026-11-22 | yes |
| `laptop/fable-research-runner` | laptop and origin | `b04610d3` | 2026-11-14 | yes |
| `laptop/launch-2.0.0-consolidation` | laptop | `4781df60` | 2026-12-22 | yes |
| `laptop/launch-2.0.0-consolidation` | origin | `6a28c4ce` | 2026-12-22 | yes |
| `laptop/legal-d-v2-239` | laptop and origin | `3c120555` | 2026-11-27 | yes |
| `laptop/rustsec-2026-12-21` | laptop and origin | `7ca6cfbd` | 2026-12-21 | yes |
| `laptop/rustsec-wasmtime-48.0.9-url-2.5.9` | laptop and origin | `a7f9b660` | 2026-11-22 | yes |
| `laptop/stack-ladder-witness` | laptop and origin | `46e4da1d` | 2026-11-06 | yes |
| `launch/2.0.0` | laptop | the release's commit, where `master` is | 2026-12-22 | yes |
| `launch/2.0.0` | origin | the release's commit, where `master` is | 2026-12-22 | yes |
| `rc/1.0.0-drill` | laptop and origin | `acc6f11c` | 2026-07-19 | yes |

**A second copy:** a bundle of every ref and both stashes, made before anything was touched,
`local/backups/DeluluLang-all-refs-2026-12-22.bundle`, 22,346,124 bytes, SHA-256
`d8cf0bd73f81207d843d1295169ce7a2a07c405325d391f5ec3fbe2f63a55a97`, `git bundle verify` okay. To bring one back:
`git branch <name> <tip>`.

**Done 2026-12-22**, after `master` was pushed at `796d2a9f`: each tip checked again as an ancestor of `origin/master`, then
`git branch -d` for the 10 local ones and a plain delete for the 11 on `origin`, no force. Left: `master` here; `master` and the
three `autosave` branches on `origin`; both stashes.

**Then `autosave/dogfood`**, at the owner's word the same day (*"Can u delete or atleast rename dogfood branch"*). It held the agent test
campaign of October: 13 commits, 845 files, 5.2 MB, never merged. Tip `ba3f0f200df473a8f247c8b47548fa53fed48e3e`, restored from the bundle
below before it was deleted. The campaign's own files are in `local/evidence/dogfood-campaign`.

**And `autosave/laptop-dl-launch`** (*"What about autosave laptop-dl-launch branch"*): four snapshots of a worktree that is gone. Every file
they added is in `master`, and each of the 1,384 lines of code they added is in its history. Tip
`242ce0374de30a27a4b4fdaa13505e27084906d5`, in the bundle below. So `origin` keeps `master` and `autosave/laptop`.

**The history was rewritten later that day** (D-V2-261). The tips above are the commits as they are now, in `master`; the bundle holds them under
their former names.

**Two came back**, at the owner's word the same day (*"Can u restore 2 fable branches"*): `laptop/fable-deep-verification` at `c62d6d1d` and
`laptop/fable-research-runner` at `b04610d3`, their commits as rewritten, both already in `master`. Keep them; there is nothing to merge.

## What moved into `local/`

8,458 files, 855,154,887 bytes, from folders beside the checkout: Fable's audit evidence, Codex's recovery research, the agent
test campaign of October, the notes of two worktrees, the agents' transcripts, the logs of the launch worktree, and the
private prompts. Each move was checked file by file; `local/MOVED-2026-12-22.json` has, for each folder, its source, its
destination, its count of files and bytes, and one hash made of every file's hash.

`/local/` is ignored by git and stays on the laptop: it holds private text and the blind trial's answers. Never commit it, and
never run `git clean -x` in the checkout.
