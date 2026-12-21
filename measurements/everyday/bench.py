# Same four programs in DeluluLang (interpreter, WASM), Python, Node, Java and Rust; every answer checked against
# Python's; wall time of a fresh process, median of N. Run: python -X utf8 -I bench.py <delulu.exe> <dir> [N]
import os
import statistics
import subprocess
import sys
import time

DELULU, D = sys.argv[1], sys.argv[2]
N = int(sys.argv[3]) if len(sys.argv) > 3 else 3
os.makedirs(D, exist_ok=True)
ENV = dict(os.environ, DELULU_STATE_DIR=os.path.join(D, "state"), DELULU_NO_FIRST_RUN="1")

PROGRAMS = {
    "fib(30)": {
        "delulu": "module p\nfn fib(n: Int) -> Int { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }\nfn main(root: Root) ! {Write} { root.console().println(str(fib(30))) }\n",
        "py": "def fib(n):\n    return n if n < 2 else fib(n - 1) + fib(n - 2)\nprint(fib(30))\n",
        "js": "function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }\nconsole.log(String(fib(30)));\n",
        "java": "public class B { static long fib(long n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }\n public static void main(String[] a) { System.out.println(fib(30)); } }\n",
        "rs": "fn fib(n: i64) -> i64 { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }\nfn main() { println!(\"{}\", fib(std::hint::black_box(30))); }\n",
    },
    "loop 10M": {
        "delulu": "module p\nfn main(root: Root) ! {Write} {\n    var s = 0\n    for i in 0..10000000 { s = (s + i * i) % 1000003 }\n    root.console().println(str(s))\n}\n",
        "py": "s = 0\nfor i in range(10000000):\n    s = (s + i * i) % 1000003\nprint(s)\n",
        "js": "let s = 0n;\nlet t = 0;\nfor (let i = 0; i < 10000000; i++) { t = (t + (i * i) % 1000003) % 1000003; }\nconsole.log(String(t));\n",
        "java": "public class B { public static void main(String[] a) { long s = 0; for (long i = 0; i < 10000000L; i++) { s = (s + i * i) % 1000003L; } System.out.println(s); } }\n",
        "rs": "fn main() { let n = std::hint::black_box(10_000_000i64); let mut s = 0i64; for i in 0..n { s = (s + i * i) % 1000003; } println!(\"{}\", s); }\n",
    },
    "lists 200k": {
        "delulu": "module p\nfn main(root: Root) ! {Write} {\n    let xs = (0..200000).map(fn(x: Int) -> Int { (x * 7919) % 100003 })\n    let ys = xs.filter(fn(x: Int) -> Bool { x % 2 == 0 }).sort()\n    let s = ys.fold(0, fn(a: Int, x: Int) -> Int { (a * 31 + x) % 1000000007 })\n    root.console().println(str(ys.len()) + \" \" + str(s))\n}\n",
        "py": "xs = [(x * 7919) % 100003 for x in range(200000)]\nys = sorted(x for x in xs if x % 2 == 0)\ns = 0\nfor x in ys:\n    s = (s * 31 + x) % 1000000007\nprint(len(ys), s)\n",
        "js": "const xs = Array.from({length: 200000}, (_, x) => (x * 7919) % 100003);\nconst ys = xs.filter(x => x % 2 === 0).sort((a, b) => a - b);\nlet s = 0n;\nfor (const x of ys) { s = (s * 31n + BigInt(x)) % 1000000007n; }\nconsole.log(ys.length + ' ' + s);\n",
        "java": "import java.util.*;\npublic class B { public static void main(String[] a) { long[] xs = new long[200000]; for (int x = 0; x < 200000; x++) xs[x] = ((long) x * 7919) % 100003;\n long[] ys = Arrays.stream(xs).filter(x -> x % 2 == 0).sorted().toArray(); long s = 0; for (long x : ys) s = (s * 31 + x) % 1000000007L;\n System.out.println(ys.length + \" \" + s); } }\n",
        "rs": "fn main() { let n = std::hint::black_box(200000i64); let xs: Vec<i64> = (0..n).map(|x| (x * 7919) % 100003).collect();\n let mut ys: Vec<i64> = xs.into_iter().filter(|x| x % 2 == 0).collect(); ys.sort(); let mut s = 0i64; for x in &ys { s = (s * 31 + x) % 1000000007; }\n println!(\"{} {}\", ys.len(), s); }\n",
    },
    "word count 200k": {
        "delulu": "module p\nfn main(root: Root) ! {Write} {\n    var m = Map()\n    for i in 0..200000 {\n        let k = \"w\" + str((i * 7) % 1000)\n        match m.get(k) {\n            Some(c) => m.insert(k, c + 1)\n            None => m.insert(k, 1)\n        }\n    }\n    match m.get(\"w7\") {\n        Some(c) => root.console().println(str(m.len()) + \" \" + str(c))\n        None => root.console().println(\"missing\")\n    }\n}\n",
        "py": "m = {}\nfor i in range(200000):\n    k = 'w' + str((i * 7) % 1000)\n    m[k] = m.get(k, 0) + 1\nprint(len(m), m['w7'])\n",
        "js": "const m = new Map();\nfor (let i = 0; i < 200000; i++) { const k = 'w' + String((i * 7) % 1000); m.set(k, (m.get(k) || 0) + 1); }\nconsole.log(m.size + ' ' + m.get('w7'));\n",
        "java": "import java.util.*;\npublic class B { public static void main(String[] a) { HashMap<String, Integer> m = new HashMap<>(); for (int i = 0; i < 200000; i++) { String k = \"w\" + ((i * 7) % 1000); m.merge(k, 1, Integer::sum); }\n System.out.println(m.size() + \" \" + m.get(\"w7\")); } }\n",
        "rs": "use std::collections::HashMap;\nfn main() { let n = std::hint::black_box(200000i64); let mut m: HashMap<String, i64> = HashMap::new(); for i in 0..n { let k = format!(\"w{}\", (i * 7) % 1000); *m.entry(k).or_insert(0) += 1; }\n println!(\"{} {}\", m.len(), m[\"w7\"]); }\n",
    },
}


def timed(cmd, cwd):
    best = []
    out = None
    for _ in range(N):
        t = time.perf_counter()
        r = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, encoding="utf-8", errors="replace", env=ENV, timeout=900)
        best.append(time.perf_counter() - t)
        out = (r.returncode, r.stdout.strip().replace("\r\n", "\n"), r.stderr.strip()[:200])
    return statistics.median(best), out


rows = []
for name, srcs in PROGRAMS.items():
    d = os.path.join(D, name.split()[0].replace("(", "").replace(")", ""))
    os.makedirs(d, exist_ok=True)
    open(os.path.join(d, "b.delulu"), "w", encoding="utf-8", newline="\n").write(srcs["delulu"])
    open(os.path.join(d, "b.py"), "w", encoding="utf-8", newline="\n").write(srcs["py"])
    open(os.path.join(d, "b.js"), "w", encoding="utf-8", newline="\n").write(srcs["js"])
    open(os.path.join(d, "B.java"), "w", encoding="utf-8", newline="\n").write(srcs["java"])
    open(os.path.join(d, "b.rs"), "w", encoding="utf-8", newline="\n").write(srcs["rs"])
    subprocess.run(["javac", "B.java"], cwd=d, check=True)
    subprocess.run(["rustc", "-O", "-o", "b_rs.exe", "b.rs"], cwd=d, check=True, capture_output=True)
    lanes = [
        ("Rust (rustc -O)", [os.path.join(d, "b_rs.exe")]),
        ("Java 21", ["java", "-cp", d, "B"]),
        ("Node 22", ["node", "b.js"]),
        ("Python 3.13", [sys.executable, "b.py"]),
        ("DeluluLang WASM", [DELULU, "run", "b.delulu", "--engine", "wasm", "--no-prompt", "--grant", "console"]),
        ("DeluluLang interpreter", [DELULU, "run", "b.delulu", "--no-prompt", "--grant", "console"]),
    ]
    ref = None
    for lane, cmd in lanes:
        secs, (code, out, err) = timed(cmd, d)
        if lane.startswith("Python"):
            ref = out
        rows.append((name, lane, secs, code, out, err))
    for i, r in enumerate(rows):
        if r[0] == name:
            ok = r[3] == 0 and r[4] == ref
            rows[i] = r + (ok,)

print(f"{'program':16} {'lane':24} {'seconds':>9} {'vs Python':>10}  answer")
for name in PROGRAMS:
    py = next(r[2] for r in rows if r[0] == name and r[1].startswith("Python"))
    for r in rows:
        if r[0] == name:
            mark = "ok" if r[6] else f"WRONG exit={r[3]} out={r[4][:40]!r} err={r[5][:80]}"
            print(f"{r[0]:16} {r[1]:24} {r[2]:9.3f} {r[2] / py:9.2f}x  {r[4][:24]} {mark}")
