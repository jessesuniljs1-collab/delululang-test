# Where the effort went: per month, lines added by kind of file, and commits that touched no code.
import collections
import re
import subprocess
import sys

repo = sys.argv[1]
out = subprocess.run(
    ["git", "-C", repo, "log", "--no-merges", "--numstat", "--date=format:%Y-%m", "--format=@@%H|%ad|%s"],
    capture_output=True, text=True, encoding="utf-8", errors="replace", check=True,
).stdout


def kind(path):
    p = path.replace("\\", "/")
    if p.startswith("docs/survey/"):
        return "survey-map"
    if p.endswith(".md"):
        return "markdown"
    if p.endswith(".rs"):
        if "/tests/" in p or p.startswith("tests/"):
            return "rust-tests"
        if "/benches/" in p or "/examples/" in p:
            return "rust-other"
        return "rust-src"
    if p.endswith((".delulu", ".solulu")):
        return "delulu-programs"
    if p.endswith((".yml", ".yaml")):
        return "ci"
    return "other"


months = collections.OrderedDict()
commits = []
cur = None
for line in out.splitlines():
    if line.startswith("@@"):
        h, d, s = line[2:].split("|", 2)
        cur = {"h": h, "m": d, "s": s, "kinds": collections.Counter(), "files": 0}
        commits.append(cur)
        continue
    m = re.match(r"^(\d+|-)\t(\d+|-)\t(.+)$", line)
    if m and cur is not None:
        a = 0 if m.group(1) == "-" else int(m.group(1))
        path = m.group(3)
        if "=>" in path:
            path = re.sub(r"\{[^}]*=> ([^}]*)\}", r"\1", path).split(" => ")[-1]
        cur["kinds"][kind(path)] += a
        cur["files"] += 1

commits.reverse()
per = collections.OrderedDict()
for c in commits:
    p = per.setdefault(c["m"], {"commits": 0, "no_code": 0, "lines": collections.Counter()})
    p["commits"] += 1
    if c["kinds"]["rust-src"] == 0 and c["kinds"]["rust-tests"] == 0:
        p["no_code"] += 1
    p["lines"].update(c["kinds"])

kinds = ["rust-src", "rust-tests", "markdown", "survey-map", "delulu-programs", "ci", "other"]
print("first commit:", commits[0]["m"], "| commits (no merges):", len(commits))
print(f"{'month':8} {'commits':>7} {'no .rs':>7}  " + " ".join(f"{k:>12}" for k in kinds))
tot = collections.Counter()
for m, p in per.items():
    print(f"{m:8} {p['commits']:>7} {p['no_code']:>7}  " + " ".join(f"{p['lines'][k]:>12,}" for k in kinds))
    tot.update(p["lines"])
print(f"{'total':8} {len(commits):>7} {sum(p['no_code'] for p in per.values()):>7}  " + " ".join(f"{tot[k]:>12,}" for k in kinds))

# What the commit subjects are about.
topics = collections.Counter()
for c in commits:
    s = c["s"].lower()
    if s.startswith("records") or s.startswith("record "):
        topics["records-only titles"] += 1
    if re.search(r"\brw 2\.\d+", s):
        topics["language rows (RW 2.x)"] += 1
    if re.search(r"\brw 4\.\d+", s):
        topics["security rows (RW 4.x)"] += 1
    if re.search(r"\brw 7\.\d+", s) or "flak" in s or "timing" in s:
        topics["CI / flakes / timing"] += 1
    if "sandbox" in s or "microvm" in s or "jail" in s or "landlock" in s or "seatbelt" in s or "appcontainer" in s:
        topics["sandbox / microVM"] += 1
    if "broker" in s or "lease" in s or "guard" in s or "grant" in s or "certificate" in s:
        topics["broker / guard / leases"] += 1
    if "survey" in s or "atlas" in s or "doctor" in s:
        topics["survey / atlas / doctor"] += 1
    if "audit" in s or "review" in s or "research" in s or "proof" in s or "lean" in s or "tla" in s:
        topics["audits / reviews / proofs"] += 1
for k, v in topics.most_common():
    print(f"  {k}: {v}")

# The first commit that names each basic the owner asked for.
print("first commit naming each language basic:")
for label, pat in [
    ("compound assignment (RW 2.34)", r"rw 2\.34"),
    ("math (RW 2.38)", r"rw 2\.38"),
    ("ranges (RW 2.36)", r"rw 2\.36"),
    ("strings / f-strings (RW 2.37)", r"rw 2\.37"),
    ("bitwise (RW 2.35)", r"rw 2\.35"),
    ("methods on own types (RW 2.33)", r"rw 2\.33"),
    ("tuples / sets (RW 2.39)", r"rw 2\.39"),
    ("argv / env (RW 2.40)", r"rw 2\.40"),
    ("JSON (RW 2.41)", r"rw 2\.41"),
    ("basics first (owner, D-V2-220)", r"d-v2-220|basics first"),
    ("sandbox (first)", r"sandbox"),
    ("broker (first)", r"broker"),
]:
    first = next((c for c in commits if re.search(pat, c["s"].lower())), None)
    print(f"  {label}: {first['m'] + ' ' + first['h'][:7] + ' ' + first['s'][:90] if first else 'never in a subject'}")
