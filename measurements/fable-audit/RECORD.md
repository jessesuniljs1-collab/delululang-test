# The audit's harness — two principals, and one job on four systems

*Taken: 2026-12-22 (the two-principal steps, on the laptop, Windows 11, a debug build). The November runs are in
`docs/review/DeluluLang_Fable_5_2_Deep_Verification_Audit.md`.*

Claude Fable 5.2 wrote these for its deep-verification audit (2026-11-13 to 17) on the branch
`laptop/fable-research-runner`, merged on 2026-12-22 at the owner's word. Each states what should happen before it runs.

## `t5.py` — two principals, separate keys, strict custody

One principal holds the anchor key. The other runs the broker in strict mode, adopts the first one's certificate, delegates
narrower leases and runs programs under them. The steps then try to widen a scope, replay a token, use a revoked or
expired lease, adopt a certificate issued to someone else, edit a certificate, and sign one with the wrong key.

| Broker | Steps that did what was written down | The others |
|---|---|---|
| strict, no `--holder-key` | 23 of 26 | `s17`, `s17b`, `s19c`: a certificate issued to another key is adopted and its authority used (FABLE-022, RW 4.102) — as in November |
| strict, with `--holder-key` (D-V2-237) | **25 of 25** | none: that certificate is refused (DL1415), so `s17b` has nothing to run |

**So a deployment that uses certificates starts its broker with `--holder-key`** (`docs/DEPLOYMENT.md`). Both rows are one OS
account with two keys and two homes. Two real OS accounts are the manual workflow `.github/workflows/two-accounts.yml`; its
runs are recorded in `docs/CLOUD_SYNC_LOG.md`.

**Reproduce:** `cargo build -p delulu`, then `FABLE_EXE=target/debug/delulu FABLE_T5_HOLDER_KEY=1 python -B
measurements/fable-audit/t5.py` (leave the second variable out for the first row).

## `run.py`, `oracle.py`, `jsontask.delulu` — the same benign fixtures on four systems

`run.py` runs a JSON task written in DeluluLang against `oracle.py`'s answers, on the interpreter, on WASM and under
`--sandbox`, with the timing, MCP and Unicode-name probes of the audit. It prints observations and asserts nothing about
the product. Its November runs on GitHub: `43506513620`, `43508697812`, `43509259836`.
