# The everyday-program probe — what an ordinary program can say today

*Taken: 2026-12-22 (`results.json`), on the laptop (Windows 11), a debug build of the commit that adds this file. A
measurement without a date is a claim without a shelf life.*

**Why it exists.** A release gate that counts tests and proofs never asks whether a newcomer can write an ordinary program
(the owner, 2026-11-02 and 2026-11-17). This is that question as 53 small programs, each one construct a Java or Python
programmer reaches for, in the spelling they would try. It is the scoreboard of the roadmap's first milestone (D-V2-238,
M1 item 0). Claude Fable 5.2's audit wrote it in November; it lived in the owner's evidence folder until 2026-12-22.

**Reproduce:** `cargo build -p delulu`, then
`python -X utf8 -I measurements/everyday/probe.py target/debug/delulu <a scratch directory> <out.json>`.
Each program is checked, then run on the interpreter and with `--engine wasm`, and its output and exit code compared with
the expected ones.

## Result

| Group | Programs | Run on the interpreter | Run on WASM |
|---|---|---|---|
| Day one: variables, loops, strings, numbers, records, sums, lists, maps, files, errors | 35 | **33** | 32 |
| Next: what a program of a few hundred lines wants | 18 | **2** | 2 |

- **Refused on day one, by design, each message naming the DeluluLang form:** `const` (a module constant is `let`) and
  `let mut` (a variable is `var`).
- **WASM alone refuses** `readline` (DL1201; RW 3.25).
- **The two of the next group that run** are the methods of `Option` and of `Result` (D-V2-240, new in this record).
- **The sixteen that do not:** a function called as a method on your own type, `impl` blocks, interfaces, tuples, `Set`,
  `sort_by`, comprehensions, command-line arguments, the environment, an exit code of your own, `sleep`, JSON, a character
  from its code, `try`/`catch` (refused by design: errors are values), a record written through a list, and a line
  continued by an operator. `docs/REMAINING_WORK.md` §2 has a row for each.
- **`main_err` expects exit 1 since this record** (D-V2-241). In November it expected 0 and passed, which was the defect.

| Date | Day one | Next | What changed |
|---|---|---|---|
| 2026-11-17 | 33 of 35, with `main_err` passing at exit 0 | 0 of 18 | the first run (`docs/DELULULANG_V2/V2_LOG.md`) |
| 2026-12-22 | 33 of 35 | 2 of 18 | `Option` and `Result` methods; an `Err` from `main` is exit 1 |

## The rest of the folder

- `bench.py`: four programs in DeluluLang, Python, Node, Java and Rust, each answer checked against Python's.
- `broker_flow.py`: the broker end to end (start, delegate a narrowed lease, run with it, run past it, revoke, verify).
- `history.py REPO`: where the project's effort went, by kind of file and month.
- `update/`: the update scenario the roadmap's M3 is judged by. `v1.delulu` reads; `v2.delulu` adds a write its production
  grants (`production.grants`) lack; `optional.delulu` has a cache write it can do without.

The reviewer trial's fixtures and answer key (`S5-harness/m5*`) stay in the owner's local evidence folder: published, they
would be in the next reviewer's reach.
