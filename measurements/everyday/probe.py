# The everyday-program probe (RECORD.md), rebuilt 2026-11-17 (the 2026-11-02 harness is gone): one construct per program, the
# spelling a Java/Python programmer reaches for, checked, then run on the interpreter and on WASM, output compared.
# Run: python -X utf8 -I probe.py <delulu.exe> <scratch dir> <out.json>
import json
import os
import shutil
import subprocess
import sys

EXE, SCRATCH, OUT = sys.argv[1], sys.argv[2], sys.argv[3]
M = "module p\n"


def main_w(body, row="Write"):
    return M + "fn main(root: Root) ! {" + row + "} {\n    let out = root.console()\n" + body + "\n}\n"


P = []  # (id, category, what a programmer wants, source, expected stdout, extra grants, stdin)


def add(i, cat, want, src, exp, grants=(), stdin=None, exit=0):
    P.append(dict(id=i, cat=cat, want=want, src=src, exp=exp, grants=list(grants), stdin=stdin, exit=exit))


# ---- A. basics a programmer expects on day one ---------------------------------------------------
add("arith", "basics", "variables and arithmetic", main_w('    let a = 7\n    let b = 2\n    out.println(str(a + b) + " " + str(a - b) + " " + str(a * b) + " " + str(a / b) + " " + str(a % b))'), "9 5 14 3 1")
add("if_else", "basics", "if / else if / else", M + 'fn sign(n: Int) -> Str {\n    if n < 0 { "neg" } else if n == 0 { "zero" } else { "pos" }\n}\nfn main(root: Root) ! {Write} {\n    root.console().println(sign(-3) + sign(0) + sign(5))\n}\n', "negzeropos")
add("while", "basics", "while with break and continue", main_w('    var i = 0\n    var s = 0\n    while i < 10 {\n        i += 1\n        if i % 2 == 0 { continue }\n        if i > 7 { break }\n        s += i\n    }\n    out.println(str(s))'), "16")
add("for_list", "basics", "for over a list", main_w('    var t = 0\n    for x in [3, 1, 4] { t += x }\n    out.println(str(t))'), "8")
add("for_range", "basics", "for over a range", main_w('    var a = 0\n    for i in 0..5 { a += i }\n    var b = 0\n    for i in 1..=3 { b += i }\n    out.println(str(a) + " " + str(b))'), "10 6")
add("recursion", "basics", "functions and recursion", M + 'fn fib(n: Int) -> Int { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }\nfn main(root: Root) ! {Write} {\n    root.console().println(str(fib(20)))\n}\n', "6765")
add("compound", "basics", "compound assignment", main_w('    var x = 5\n    x *= 3\n    x -= 1\n    x /= 2\n    out.println(str(x))'), "7")
add("concat", "strings", "string concatenation and str()", main_w('    out.println("n=" + str(42) + " f=" + str(1.5) + " b=" + str(true))'), "n=42 f=1.5 b=true")
add("fstring", "strings", "string interpolation", main_w('    let name = "Ada"\n    out.println(f"hi {name}, {1 + 2}")'), "hi Ada, 3")
add("str_index", "strings", "indexing a string", main_w('    let s = "hello"\n    out.println(s[1] + str(len(s)))'), "e5")
add("str_ops", "strings", "split, trim, upper, replace", main_w('    let t = "  a,b,c  ".trim()\n    let parts = t.split(",")\n    out.println(str(parts.len()) + " " + t.to_upper() + " " + t.replace(",", ";"))'), "3 A,B,C a;b;c")
add("str_find", "strings", "find a substring", main_w('    match "hello".find("ll") {\n        Some(i) => out.println(str(i))\n        None => out.println("none")\n    }'), "2")
add("str_fmt", "strings", "join, padding, fixed decimals", main_w('    let x = 3.14159\n    out.println(["a", "b"].join("-") + " " + "7".pad_left(3, "0") + " " + x.to_fixed(2))'), "a-b 007 3.14")
add("parse_int", "strings", "parse an int from text", main_w('    match parse_int("42") {\n        Some(n) => out.println(str(n + 1))\n        None => out.println("bad")\n    }'), "43")
add("int_math", "numbers", "abs, min, max, pow", main_w('    let a = -5\n    let b = 3\n    out.println(str(a.abs()) + " " + str(b.max(9)) + " " + str(b.min(9)) + " " + str(b.pow(4)))'), "5 9 3 81")
add("float_math", "numbers", "sqrt, pow, round", main_w('    let x = 2.0\n    out.println(str(x.sqrt().round()) + " " + str(x.pow(3.0)))'), "1.0 8.0")
add("bitwise", "numbers", "bitwise operators", main_w('    let a = 0b1100\n    out.println(str(a & 0b1010) + " " + str(a | 1) + " " + str(a ^ 0b0110) + " " + str(1 << 4) + " " + str(a >> 2))'), "8 13 10 16 3")
add("record", "types", "a struct with fields, updated", M + 'type Point { x: Int, y: Int }\nfn main(root: Root) ! {Write} {\n    var p = Point { x: 1, y: 2 }\n    p.x = 10\n    root.console().println(str(p.x + p.y))\n}\n', "12")
add("enum_match", "types", "an enum / sum type with match", M + 'type Op = Add(Int, Int) | Neg(Int)\nfn eval(o: Op) -> Int {\n    match o {\n        Add(a, b) => a + b\n        Neg(a) => 0 - a\n    }\n}\nfn main(root: Root) ! {Write} {\n    root.console().println(str(eval(Add(3, 4))) + " " + str(eval(Neg(3))))\n}\n', "7 -3")
add("option", "errors", "an optional value, matched", main_w('    match [1, 2].get(5) {\n        Some(v) => out.println(str(v))\n        None => out.println("none")\n    }'), "none")
add("result_q", "errors", "errors as values with ?", M + 'fn half(n: Int) -> Result[Int, Str] { if n % 2 == 0 { Ok(n / 2) } else { Err("odd") } }\nfn quarter(n: Int) -> Result[Int, Str] {\n    let h = half(n)?\n    half(h)\n}\nfn show(r: Result[Int, Str]) -> Str {\n    match r {\n        Ok(v) => str(v)\n        Err(e) => e\n    }\n}\nfn main(root: Root) ! {Write} {\n    root.console().println(show(quarter(8)) + " " + show(quarter(6)))\n}\n', "2 odd")
add("lambdas", "collections", "map / filter / fold with lambdas", main_w('    let ys = [1, 2, 3, 4].map(fn(x: Int) -> Int { x * x }).filter(fn(x: Int) -> Bool { x > 4 })\n    let s = ys.fold(0, fn(a: Int, x: Int) -> Int { a + x })\n    out.println(str(s))'), "25")
add("sort", "collections", "sort a list", main_w('    let xs = [3, 1, 2].sort()\n    out.println(xs.map(fn(x: Int) -> Str { str(x) }).join(","))'), "1,2,3")
add("map", "collections", "a hash map: insert, get, keys", main_w('    var m = Map()\n    m.insert("b", 2)\n    m.insert("a", 1)\n    match m.get("b") {\n        Some(v) => out.println(str(v) + " " + m.keys().join(","))\n        None => out.println("missing")\n    }'), "2 a,b")
add("generics", "types", "a generic function", M + 'fn first[T](xs: List[T], d: T) -> T {\n    match xs.get(0) {\n        Some(v) => v\n        None => d\n    }\n}\nfn main(root: Root) ! {Write} {\n    root.console().println(str(first([5, 6], 0)) + " " + first(["a"], "z"))\n}\n', "5 a")
add("closure", "collections", "a closure capturing a variable", main_w('    let k = 3\n    let addk = fn(x: Int) -> Int { x + k }\n    out.println(str(addk(4)))'), "7")
add("records_list", "types", "a list of records", M + 'type Item { name: Str, qty: Int }\nfn main(root: Root) ! {Write} {\n    let items = [Item { name: "a", qty: 2 }, Item { name: "b", qty: 5 }]\n    var t = 0\n    for it in items { t += it.qty }\n    root.console().println(str(t))\n}\n', "7")
add("const", "basics", "a named constant", M + 'const LIMIT: Int = 3\nfn main(root: Root) ! {Write} {\n    root.console().println(str(LIMIT * 2))\n}\n', "6")
add("file_io", "io", "write a file, read it back", M + 'fn main(root: Root) ! {Read, Write} {\n    let out = root.console()\n    let w = root.fs_write("./data")\n    match w.write_text("a.txt", "hi") {\n        Ok(_) => {}\n        Err(e) => out.println("write failed")\n    }\n    let r = root.fs_read("./data")\n    match r.read_text("a.txt") {\n        Ok(s) => out.println(s)\n        Err(e) => out.println("read failed")\n    }\n}\n', "hi", grants=["fs.write=./data", "fs.read=./data"])
add("stdin", "io", "read a line from standard input", M + 'fn main(root: Root) ! {Read, Write} {\n    let out = root.console()\n    match out.readline() {\n        Ok(l) => out.println("got " + l)\n        Err(e) => out.println("eof")\n    }\n}\n', "got abc", stdin="abc\n")
add("clock", "io", "read the clock", M + 'fn main(root: Root) ! {Clock, Write} {\n    let t = root.clock().now_ms()\n    root.console().println(if t > 0 { "ok" } else { "zero" })\n}\n', "ok", grants=["clock"])
add("random", "io", "a random number", M + 'fn main(root: Root) ! {Rand, Write} {\n    let n = root.rand().int(1, 6)\n    root.console().println(if n >= 1 && n <= 6 { "ok" } else { "out of range" })\n}\n', "ok", grants=["rand"])
add("let_mut", "basics", "let mut (Rust spelling; DeluluLang says var)", main_w('    let mut x = 1\n    x += 1\n    out.println(str(x))'), "2")
# ---- B. what a Java/Python programmer reaches for next ------------------------------------------
add("method_call", "missing?", "call a function as a method on your own type (p.norm2())", M + 'type Point { x: Int, y: Int }\nfn norm2(p: Point) -> Int { p.x * p.x + p.y * p.y }\nfn main(root: Root) ! {Write} {\n    let p = Point { x: 3, y: 4 }\n    root.console().println(str(p.norm2()))\n}\n', "25")
add("impl_block", "missing?", "methods declared on a type (impl / class)", M + 'type Point { x: Int, y: Int }\nimpl Point {\n    fn norm2(self) -> Int { self.x * self.x + self.y * self.y }\n}\nfn main(root: Root) ! {Write} {\n    root.console().println(str(Point { x: 3, y: 4 }.norm2()))\n}\n', "25")
add("interface", "missing?", "an interface / trait", M + 'trait HasArea {\n    fn area(self) -> Int\n}\nfn main(root: Root) ! {Write} {\n    root.console().println("ok")\n}\n', "ok")
add("tuple", "missing?", "a tuple", main_w('    let t = (1, "a")\n    out.println("ok")'), "ok")
add("set", "missing?", "a set", main_w('    var s = Set()\n    s.insert(1)\n    out.println(str(s.len()))'), "1")
add("sort_by", "missing?", "sort by a key", main_w('    let xs = ["ccc", "a", "bb"].sort_by(fn(s: Str) -> Int { len(s) })\n    out.println(xs.join(","))'), "a,bb,ccc")
add("comprehension", "missing?", "a list comprehension", main_w('    let ys = [x * 2 for x in [1, 2, 3]]\n    out.println(str(ys.len()))'), "3")
add("opt_methods", "missing?", "Option methods (unwrap_or, is_some)", main_w('    let v = [1, 2].get(9).unwrap_or(0)\n    out.println(str(v))'), "0")
add("res_methods", "missing?", "Result methods (map, is_ok)", M + 'fn half(n: Int) -> Result[Int, Str] { if n % 2 == 0 { Ok(n / 2) } else { Err("odd") } }\nfn main(root: Root) ! {Write} {\n    root.console().println(str(half(4).is_ok()))\n}\n', "true")
add("args", "missing?", "command-line arguments", main_w('    let a = root.args()\n    out.println(str(a.len()))'), "0")
add("env", "missing?", "an environment variable", main_w('    match root.env("HOME") {\n        Some(h) => out.println("set")\n        None => out.println("unset")\n    }'), "set")
add("exit_code", "missing?", "set the process exit code", main_w('    out.println("bye")\n    root.exit(3)'), "bye")
add("sleep", "missing?", "sleep", M + 'fn main(root: Root) ! {Clock, Write} {\n    root.clock().sleep_ms(10)\n    root.console().println("ok")\n}\n', "ok", grants=["clock"])
add("json", "missing?", "parse JSON", main_w('    match parse_json("{\\"a\\": 1}") {\n        Ok(v) => out.println("parsed")\n        Err(e) => out.println("bad")\n    }'), "parsed")
add("chr_ord", "missing?", "a character from its code, and back", main_w('    out.println(chr(65) + str("A".ord()))'), "A65")
add("try_catch", "missing?", "exceptions (try / catch)", main_w('    try {\n        out.println("x")\n    } catch e {\n        out.println("y")\n    }'), "x")
add("write_in_list", "missing?", "update a record held in a list", M + 'type Acct { bal: Int }\nfn main(root: Root) ! {Write} {\n    var accts = [Acct { bal: 1 }, Acct { bal: 2 }]\n    for a in accts { a.bal += 10 }\n    root.console().println(str(accts.fold(0, fn(t: Int, a: Acct) -> Int { t + a.bal })))\n}\n', "23")
add("op_continuation", "missing?", "an expression continued on the next line by an operator", main_w('    let total = (1\n        + 2)\n    out.println(str(total))'), "3")
add("string_builder", "strings", "build a string in a loop", main_w('    var s = ""\n    for i in 0..3 { s = s + str(i) }\n    out.println(s)'), "012")
add("main_err", "errors", "main returns an error (exit code should be non-zero)", M + 'fn main(root: Root) -> Result[Unit, Str] ! {Write} {\n    root.console().println("start")\n    Err("boom")\n}\n', "start", exit=1)


def run(args, cwd, stdin=None, timeout=60):
    env = dict(os.environ, DELULU_STATE_DIR=os.path.join(SCRATCH, "state"), DELULU_NO_FIRST_RUN="1")
    r = subprocess.run([EXE] + args, cwd=cwd, input=stdin, capture_output=True, text=True, encoding="utf-8",
                       errors="replace", timeout=timeout, env=env)
    return r.returncode, r.stdout, r.stderr


results = []
for p in P:
    d = os.path.join(SCRATCH, "cases", p["id"])
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    f = os.path.join(d, "main.delulu")
    io_ok = open(f, "w", encoding="utf-8", newline="\n").write(p["src"])
    code, so, se = run(["check", "main.delulu", "--json"], d)
    res = dict(id=p["id"], cat=p["cat"], want=p["want"], check_exit=code)
    try:
        env = json.loads(so)
        errs = env.get("summary", {}).get("errors", 0)
        diags = [x for x in env.get("diagnostics", []) if x.get("severity") == "error"]
        res["check_errors"] = errs
        res["first_error"] = (diags[0]["code"] + ": " + diags[0]["message"][:150]) if diags else ""
    except Exception as e:
        res["check_errors"] = -1
        res["first_error"] = "unparseable check output: " + (so + se)[:150]
    if res["check_errors"] == 0:
        grants = ["--grant", "console"] + sum((["--grant", g] for g in p["grants"]), [])
        for eng, extra in (("interp", []), ("wasm", ["--engine", "wasm"])):
            if p["grants"]:
                os.makedirs(os.path.join(d, "data"), exist_ok=True)
            c, o, e = run(["run", "main.delulu", "--no-prompt"] + extra + grants, d, stdin=p["stdin"])
            got = o.replace("\r\n", "\n").rstrip("\n")
            res[eng] = dict(exit=c, ok=(got == p["exp"] and c == p["exit"]), out=got[:120], err=e.strip()[:200])
    results.append(res)

json.dump(results, open(OUT, "w", encoding="utf-8"), indent=1, ensure_ascii=False)
for r in results:
    if r["check_errors"] != 0:
        v = "REFUSED  " + r["first_error"][:110]
    else:
        i, w = r["interp"], r["wasm"]
        v = ("ok" if i["ok"] else f"WRONG/FAIL(exit {i['exit']}: {i['out'][:40]!r} {i['err'][:60]})") + " | wasm " + (
            "ok" if w["ok"] else f"no (exit {w['exit']}: {w['err'][:70]})")
    print(f"{r['id']:16} {r['cat']:11} {v}")
