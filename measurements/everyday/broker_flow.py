# The broker end to end on a scratch state directory: start, delegate a narrowed lease, run with it, run past it,
# revoke, run again, verify the audit chain, stop. Run: python -X utf8 -I broker_flow.py <delulu.exe> <dir>
import os
import re
import shutil
import subprocess
import sys

D, W = sys.argv[1], sys.argv[2]
shutil.rmtree(W, ignore_errors=True)
os.makedirs(os.path.join(W, "out"))
os.makedirs(os.path.join(W, "other"))
env = dict(os.environ, DELULU_STATE_DIR=os.path.join(W, "state"), DELULU_NO_FIRST_RUN="1")
open(os.path.join(W, "app.delulu"), "w", newline="\n").write(
    "module p\nfn main(root: Root) ! {Write} {\n    let w = root.fs_write(\"./out\")\n"
    "    match w.write_text(\"a.txt\", \"hi\") {\n        Ok(_) => root.console().println(\"wrote\")\n"
    "        Err(e) => root.console().println(\"refused\")\n    }\n}\n"
)
open(os.path.join(W, "wider.delulu"), "w", newline="\n").write(
    "module p\nfn main(root: Root) ! {Write} {\n    let w = root.fs_write(\"./other\")\n"
    "    match w.write_text(\"b.txt\", \"hi\") {\n        Ok(_) => root.console().println(\"wrote\")\n"
    "        Err(e) => root.console().println(\"refused\")\n    }\n}\n"
)


def sh(*args):
    r = subprocess.run([D] + list(args), cwd=W, capture_output=True, text=True, encoding="utf-8", errors="replace", env=env, timeout=120)
    return r.returncode, r.stdout.strip(), r.stderr.strip()


def show(label, r):
    code, out, err = r
    print(f"{label:58} exit {code}  {out[:70]!r} {err.splitlines()[0][:110] if err else ''}")
    return r


try:
    show("broker start", sh("broker", "start"))
    r = show("grants delegate --effects Write --fs-write ./out (single use)", sh("grants", "delegate", "--effects", "Write", "--fs-write", "./out", "--ttl", "10m"))
    token = (r[1].split() or [""])[-1]
    r2 = show("grants delegate (multi-use, for the revocation step)", sh("grants", "delegate", "--effects", "Write", "--fs-write", "./out", "--ttl", "10m", "--multi"))
    token2 = (r2[1].split() or [""])[-1]
    show("run app with the lease (inside its scope)", sh("run", "app.delulu", "--no-prompt", "--lease", token))
    show("run app with the SAME single-use lease again (replay)", sh("run", "app.delulu", "--no-prompt", "--lease", token))
    show("run wider (./other) with the multi-use lease", sh("run", "wider.delulu", "--no-prompt", "--lease", token2))
    show("run app with the multi-use lease", sh("run", "app.delulu", "--no-prompt", "--lease", token2))
    lst = sh("grants", "list", "--json")
    nodes = sorted(set(re.findall(r'"(g_[0-9a-f]{8,})"', lst[1])))
    print(f"{'grants list':58} {len(nodes)} node id(s) seen")
    for n in nodes:
        sh("grants", "revoke", n)
    print(f"{'grants revoke (every node)':58} done")
    show("run app with the multi-use lease after revocation", sh("run", "app.delulu", "--no-prompt", "--lease", token2))
    show("audit verify", sh("audit", "verify"))
finally:
    show("broker stop", sh("broker", "stop"))
print("files written:", sorted(os.listdir(os.path.join(W, "out"))), "| ./other:", sorted(os.listdir(os.path.join(W, "other"))))
