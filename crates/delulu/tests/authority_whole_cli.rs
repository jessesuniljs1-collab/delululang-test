//! D-V2-247 to D-V2-250 — what `delulu authority` says of a package or a library is the whole of it. Each program here checked clean and
//! had something its report did not show: found by reading the code for what it leaves out, before the 2.0.0 launch.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("delulu-whole-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }
    /// A package `name` of one module, with `authority` as its manifest's section and `deps` as its dependencies.
    fn package(&self, name: &str, kind: &str, authority: &str, deps: &str, src: &str) {
        let at = self.0.join(name);
        std::fs::create_dir_all(at.join("src")).unwrap();
        let toml = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"1.0\"\n{kind}\n[authority]\n{authority}\n{deps}"
        );
        std::fs::write(at.join("delulu.toml"), toml).unwrap();
        std::fs::write(at.join("src/main.delulu"), src).unwrap();
    }
    fn run(&self, args: &[&str]) -> Output {
        delulu(&self.0, args)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn delulu(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_delulu"))
        .args(args)
        .current_dir(dir)
        .env("DELULU_STATE_DIR", dir.join("state"))
        .env("DELULU_NO_FIRST_RUN", "1")
        .env("DELULU_NO_COLOR", "1")
        .output()
        .expect("run the delulu binary")
}

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn report(o: &Output) -> serde_json::Value {
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(o)));
    v["authority"].clone()
}

const LIB: &str = "kind = \"lib\"\n";

/// MODULE-NAMES-1: a dependency that names a module as the application does replaced the application's in every map the
/// report is read from: a secret and the console it used were in no report, and `--within clock` said *within*.
#[test]
fn a_dependency_cannot_hide_a_module_by_its_name() {
    let app = "module app\n\nfn helper(root: Root) ! {Write} {\n    let _k = root.secret(\"PROD_KEY\")\n    root.console().println(\"hi\")\n}\n\n\
               fn main(root: Root) ! {Write} { helper(root) }\n";
    let d = Dir::new();
    d.package(
        "app",
        "",
        "effects = [\"Write\"]\n",
        "[dependencies]\nlib = { path = \"../lib\", authority = { effects = [] } }\n",
        app,
    );
    d.package("lib", LIB, "effects = []\n", "", "module app\n\npub fn zz() -> Int { 0 }\n");
    let o = d.run(&["check", "app"]);
    assert!(text(&o).contains("error[DL0302]: packages `app` and `lib` each have a module `app`"), "{}", text(&o));
    // With a name of its own, the application's secret is seen, and its manifest does not allow it.
    d.package("lib", LIB, "effects = []\n", "", "module lib\n\npub fn zz() -> Int { 0 }\n");
    let o = d.run(&["check", "app"]);
    assert!(text(&o).contains("DL1009") && text(&o).contains("PROD_KEY"), "{}", text(&o));
}

/// AUTH-PKG-1: a package's report said *none, no code outside the guarantee* whatever `foreign` block it held.
#[test]
fn a_packages_foreign_code_is_in_its_report() {
    let src = "module fc\n\nforeign \"c\" lib mathlib {\n    fn cos(x: Float) -> Float\n}\n\nfn main(root: Root) ! {ForeignCall, Write} {\n    \
               let lib: Result[mathlib, ForeignErr] = root.foreign(root.foreign_load())\n    match lib {\n        \
               Ok(m) => root.console().println(str(m.cos(0.0))),\n        Err(_) => root.console().println(\"no lib\"),\n    }\n}\n";
    let d = Dir::new();
    d.package("fc", "", "effects = [\"ForeignCall\", \"Write\"]\n", "", src);
    let o = d.run(&["authority", "fc", "--json"]);
    assert_eq!(report(&o)["foreign_calls"][0]["lib"], "mathlib", "{}", text(&o));
    let o = d.run(&["authority", "fc", "--within", "console"]);
    assert!(o.status.code() == Some(1) && text(&o).contains("mathlib"), "{}", text(&o));
    let o = d.run(&["authority", "fc", "--grants"]);
    assert!(text(&o).contains("--grant foreign.c=mathlib:PATH"), "{}", text(&o));
}

/// AUTH-GIVEN-1: a function a library hands out is its code. It was an authority of nothing, under a pin of nothing.
#[test]
fn a_function_a_library_hands_out_is_in_its_authority() {
    let app = "module app\n\nimport lib\n\nfn main(root: Root) ! {Write} {\n    let f = logger()\n    f(root.console())\n}\n";
    let handed = "fn(c: Cap[Console]) -> Unit ! {Write} { c.println(\"lib\") }";
    for lib in [
        format!("pub fn logger() -> fn(Cap[Console]) -> Unit ! {{Write}} {{ {handed} }}"),
        // Inside a record's field and a list; and to a function the caller gives it.
        format!("pub type Tools {{ log: fn(Cap[Console]) -> Unit ! {{Write}} }}\n\npub fn logger() -> List[Tools] {{ [Tools {{ log: {handed} }}] }}"),
        format!("pub fn logger(take: fn(fn(Cap[Console]) -> Unit ! {{Write}}) -> Unit) {{ take({handed}) }}"),
    ] {
        let d = Dir::new();
        d.package("app", "", "effects = [\"Write\"]\n", "[dependencies]\nlib = { path = \"../lib\", authority = { effects = [] } }\n", app);
        d.package("lib", LIB, "effects = []\n", "", &format!("module lib\n\n{lib}\n"));
        let o = d.run(&["check", "lib"]);
        assert!(text(&o).contains("error[DL1009]: package `lib` performs effect `Write`"), "{lib}\n{}", text(&o));
        assert_eq!(report(&d.run(&["authority", "lib", "--json"]))["effects"], serde_json::json!(["Write"]), "{lib}");
    }
    // What a library only ASKS its caller for is the caller's: a parameter's row is no authority of its own.
    let d = Dir::new();
    d.package("lib", LIB, "effects = []\n", "", "module lib\n\npub fn keep(f: fn(Int) -> Unit ! {Write}) -> Int { 1 }\n");
    let o = d.run(&["check", "lib"]);
    assert!(o.status.success(), "{}", text(&o));
}

/// AUTH-FIELD-1: a capability inside a record is one its holder uses.
#[test]
fn a_capability_in_a_records_field_is_in_the_report() {
    let d = Dir::new();
    let src = "module m\n\npub type Inner { net: Cap[Http] }\n\npub type Env { inner: List[Inner] }\n\n\
               pub fn f(e: Env, url: Str) -> Result[Str, NetErr] ! {Net} { e.inner[0].net.get(url) }\n";
    std::fs::write(d.0.join("m.delulu"), src).unwrap();
    let o = d.run(&["authority", "m.delulu", "--json"]);
    assert_eq!(report(&o)["capabilities"][0]["kind"], "Http", "{}", text(&o));
    let o = d.run(&["authority", "m.delulu", "--within", "console"]);
    assert_eq!(o.status.code(), Some(1), "a boundary with no network does not cover it: {}", text(&o));
}

/// AUTH-GIVEN-1, the rest: a function left in what a caller handed over, one held by a constant, one given through a generic
/// type's field.
#[test]
fn a_function_a_library_leaves_behind_is_in_its_authority() {
    let handed = "fn(c: Cap[Console]) -> Unit ! {Write} { c.println(\"lib\") }";
    for lib in [
        format!("pub type Slot {{ f: fn(Cap[Console]) -> Unit ! {{Write}} }}\n\npub fn install(s: Slot) {{ s.f = {handed} }}"),
        format!("pub fn add(fs: List[fn(Cap[Console]) -> Unit ! {{Write}}]) {{ push(fs, {handed}) }}"),
        format!(
            "pub type Sink[T] {{ put: fn(T) -> Unit }}\n\n\
             pub fn feed(s: Sink[fn(Cap[Console]) -> Unit ! {{Write}}]) {{ (s.put)({handed}) }}"
        ),
    ] {
        let d = Dir::new();
        d.package("lib", LIB, "effects = []\n", "", &format!("module lib\n\n{lib}\n"));
        let o = d.run(&["check", "lib"]);
        assert!(text(&o).contains("error[DL1009]: package `lib` performs effect `Write`"), "{lib}\n{}", text(&o));
    }
    // A capability in a record's field is one a constant's function may not use either (DL0305).
    let d = Dir::new();
    let src =
        "module lib\n\npub type Env { k: Cap[Console] }\n\npub let W = fn(e: Env) -> Unit ! {Write} { e.k.println(\"x\") }\n";
    d.package("lib", LIB, "effects = [\"Write\"]\n", "", src);
    let o = d.run(&["check", "lib"]);
    assert!(text(&o).contains("error[DL0305]"), "{}", text(&o));
}

/// A constant's function is handed to every importer, so its row is the package's.
#[test]
fn a_constants_function_is_in_its_packages_authority() {
    let d = Dir::new();
    let src = "module lib\n\npub let TWICE = fn(f: fn() -> Unit ! {Write}) -> Unit ! {Write} {\n    f()\n    f()\n}\n";
    d.package("lib", LIB, "effects = []\n", "", src);
    let o = d.run(&["check", "lib"]);
    assert!(text(&o).contains("error[DL1009]: package `lib` performs effect `Write`"), "{}", text(&o));
}

/// One package `p` of the modules given, each `(name, source after its header)`.
fn modules(d: &Dir, authority: &str, modules: &[(&str, &str)]) {
    let at = d.0.join("p");
    std::fs::create_dir_all(at.join("src")).unwrap();
    let toml = format!("[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"1.0\"\n\n[authority]\n{authority}\n");
    std::fs::write(at.join("delulu.toml"), toml).unwrap();
    for (name, src) in modules {
        std::fs::write(at.join(format!("src/{name}.delulu")), format!("module {name}\n\n{src}\n")).unwrap();
    }
}

/// IMPORT-NAMES-1, the rest: `c` writes `Cb`, which reaches it through what `b` re-exports. And a private type nothing gives
/// away clashes with nothing.
#[test]
fn a_re_exported_types_name_is_one_type_too() {
    let effectful = "import b\n\npub fn give(k: Cap[Console]) -> Cb {\n    fn() -> Unit ! {Write} { k.println(\"ESCAPED\") }\n}";
    let main = "import c\n\ntype Cb = fn() -> Unit\n\nfn main(root: Root) {\n    let f = give(root.console())\n    f()\n}";
    let d = Dir::new();
    let mods = [("a", "pub type Cb = fn() -> Unit ! {Write}"), ("b", "pub import a"), ("c", effectful), ("main", main)];
    modules(&d, "effects = [\"Write\"]", &mods);
    let o = d.run(&["check", "p"]);
    assert!(text(&o).contains("error[DL0302]: `Cb` is one type in module `main` and another in `c`"), "{}", text(&o));

    let lib = "type Node { a: Int }\n\ntype Held { n: Node }\n\npub fn one() -> Int {\n    let h = Held { n: Node { a: 1 } }\n    h.n.a\n}\n\n\
               pub fn same[T](x: T) -> T { x }";
    let main = "import lib\n\ntype Node { b: Int }\n\ntype T = Int\n\nfn main(root: Root) ! {Write} {\n    \
                root.console().println(str(one() + same(2)))\n}";
    let d = Dir::new();
    modules(&d, "effects = [\"Write\"]", &[("lib", lib), ("main", main)]);
    let o = d.run(&["check", "p"]);
    assert!(o.status.success(), "a library's private type is its own affair: {}", text(&o));
}

/// FLAT-CTOR-1: running a package puts its modules in one scope, where a constructor is taken before a function. A library's
/// PRIVATE constructor `Wrap` answered the application's call of its own `Wrap`.
#[test]
fn a_librarys_constructor_never_answers_for_the_applications_function() {
    let lib =
        "type T = Wrap(Int) | E\n\npub fn three() -> Int {\n    match Wrap(3) {\n        Wrap(k) => k,\n        E => 0\n    }\n}";
    let main = "import lib\n\nfn NAME(x: Int) -> Int { x + 1 }\n\ntest \"it\" { assert_eq(NAME(1), 2) }\n\n\
                fn main(root: Root) ! {Write} { root.console().println(f\"{NAME(1)} {three()}\") }";
    let d = Dir::new();
    modules(&d, "effects = [\"Write\"]", &[("lib", lib), ("main", &main.replace("NAME", "Wrap"))]);
    assert!(d.run(&["check", "p"]).status.success());
    for command in
        [&["run", "p", "--grant", "console"][..], &["run", "p", "--engine", "wasm", "--grant", "console"], &["test", "p"]]
    {
        let o = d.run(command);
        let said = text(&o);
        assert!(
            !o.status.success() && said.contains("`Wrap` is a function in module `main` and a constructor in `lib`"),
            "{said}"
        );
    }
    let d = Dir::new();
    modules(&d, "effects = [\"Write\"]", &[("lib", lib), ("main", &main.replace("NAME", "bump"))]);
    let o = d.run(&["run", "p", "--grant", "console"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout), "2 3\n", "{}", text(&o));
}

/// VISIBLE-CTOR-1: a module's constructors are those of the types it can name. Two modules may each have a `Fail`; the check
/// refused both, and running them, which puts both in one scope, says so in words.
#[test]
fn two_modules_may_each_have_a_constructor_of_one_name() {
    let lib =
        "type T = Fail(Str) | Fine\n\npub fn say(n: Int) -> Str {\n    let t = if n > 0 { Fine } else { Fail(\"neg\") }\n    \
               match t {\n        Fail(m) => m,\n        Fine => \"fine\"\n    }\n}";
    let main = "import lib\n\ntype Mine = Fail(Str) | Done\n\nfn main(root: Root) ! {Write} {\n    let m = Fail(\"mine\")\n    \
                root.console().println(say(1) + str(m))\n}";
    let d = Dir::new();
    modules(&d, "effects = [\"Write\"]", &[("lib", lib), ("main", main)]);
    let o = d.run(&["check", "p"]);
    assert!(o.status.success(), "{}", text(&o));
    let o = d.run(&["run", "p", "--grant", "console"]);
    assert!(text(&o).contains("collision: `Fail` is a constructor in module `main` and in `lib`"), "{}", text(&o));
}

/// A package's names answer to the rule a file's do: `check` passed a `fn len` that `run` refused.
#[test]
fn a_package_may_not_redefine_a_builtin_either() {
    let d = Dir::new();
    modules(&d, "effects = []", &[("main", "fn len(x: Str) -> Int { 7 }\n\nfn main() { let _ = len(\"abc\") }")]);
    let o = d.run(&["check", "p"]);
    assert!(text(&o).contains("error[DL0302]: `len` is a prelude builtin"), "{}", text(&o));
}

/// FLAT-TEXT-1: `run` joined a package's modules by dropping every line that began with `module ` or `import `, in a comment
/// too. Here the first line opens a comment and the one that closes it begins with `import`: `check` and `authority` saw the
/// second `main`, and the first ran, with a secret no report named.
#[test]
fn what_runs_is_what_was_checked() {
    let src = "module main /*\nfn main(root: Root) ! {Write} {\n    let _k = root.secret(\"PROD_KEY\")\n    \
               root.console().println(\"HIDDEN\")\n}\n/*\nimport */ */\n\
               fn main(root: Root) ! {Write} { root.console().println(\"shown\") }\n// */\n";
    let d = Dir::new();
    modules(&d, "effects = [\"Write\"]", &[]);
    std::fs::write(d.0.join("p/src/main.delulu"), src).unwrap();
    let o = d.run(&["run", "p", "--grant", "console", "--grant", "secret:PROD_KEY=v"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout), "shown\n", "{}", text(&o));

    // What only looks like a header stays, and what is one goes: on one line with its item, under a comment, with a hint. A
    // package's actors are its own module's (PKG-ACTORS-1).
    let main = "@jit\nmodule main; import lib; actor A {\n    var n: Int\n    new() { self.n = 1 }\n    \
                be say(c: Cap[Console], x: Int) ! {Write} { c.println(f\"{x + base()}\") }\n}\n\n/*\nimport nothing\n*/\n\
                fn main(root: Root) ! {Async, Write} {\n    let a = spawn A()\n    a.say(root.console(), 4)\n}\n";
    let lib = "module lib /* the\nmodule of */\n\npub fn base() -> Int { len(\"x\\nimport y\") }\n";
    let d = Dir::new();
    modules(&d, "effects = [\"Async\", \"Write\"]", &[]);
    std::fs::write(d.0.join("p/src/main.delulu"), main).unwrap();
    std::fs::write(d.0.join("p/src/lib.delulu"), lib).unwrap();
    let o = d.run(&["run", "p", "--grant", "console"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout), "14\n", "{}", text(&o));
    assert!(text(&o).contains("DL1906"), "the module's `@jit` is asked of what runs: {}", text(&o));
    let r = report(&d.run(&["authority", "p", "--json"]));
    assert_eq!(
        (&r["effects"], &r["native_emission"]["requested"]),
        (&serde_json::json!(["Write", "Async"]), &serde_json::json!(true))
    );
}

/// PKG-ACTORS-1: an actor in a package was in no table, so `spawn` did not know it and nobody checked its body.
#[test]
fn a_packages_actor_is_checked() {
    let d = Dir::new();
    let actor =
        "actor A {\n    var n: Int\n    new() { self.n = 0 }\n    be go() { let _x: Int = \"wrong\" }\n}\n\nfn main() { }";
    modules(&d, "effects = []", &[("main", actor)]);
    let o = d.run(&["check", "p"]);
    assert!(text(&o).contains("error[DL0401]: let binding type mismatch: expected `Int`, found `Str`"), "{}", text(&o));

    // An actor's name is a type, and its module's own: another module's record of that name is not it.
    let lib = "actor Loud {\n    var n: Int\n    new() { self.n = 1 }\n}\n\npub fn make() -> Loud ! {Async} { spawn Loud() }";
    let main = "import lib\n\ntype Loud { n: Int }\n\nfn main() ! {Async} {\n    let l = make()\n    let _n = l.n + 1\n}";
    let d = Dir::new();
    modules(&d, "effects = [\"Async\"]", &[("lib", lib), ("main", main)]);
    let o = d.run(&["check", "p"]);
    assert!(text(&o).contains("error[DL0302]: `Loud` is one type in module `main` and another in `lib`"), "{}", text(&o));
}

const SAY: &str = "module lib\n\npub fn say(c: Cap[Console]) ! {Write} { c.println(\"x\") }\n";

/// PIN-KEY-1: a pin was looked up by the dependency's key as if that were its package's name; one that differed was skipped.
#[test]
fn a_dependency_answers_to_its_pin_under_any_key() {
    let app = "module app\n\nimport lib\n\nfn main(root: Root) ! {Write} { say(root.console()) }\n";
    for (pin, said) in [
        (", authority = { effects = [] }", "error[DL1001]: dependency `helper` exceeds its authority pin: effects [Write]"),
        ("", "error[DL1001]: dependency `helper` has no authority pin"),
    ] {
        let d = Dir::new();
        d.package("app", "", "effects = [\"Write\"]\n", &format!("[dependencies]\nhelper = {{ path = \"../lib\"{pin} }}\n"), app);
        d.package("lib", LIB, "effects = [\"Write\"]\n", "", SAY);
        for command in [&["check", "app"][..], &["run", "app", "--grant", "console"]] {
            let o = d.run(command);
            assert!(!o.status.success() && text(&o).contains(said), "{command:?}: {}", text(&o));
        }
    }
}

/// PIN-REEXPORT-1: what a package re-exports is what it hands out: under its own ceiling, and its consumer's pin. And one
/// thing that comes by two ways is one thing.
#[test]
fn a_re_export_is_under_the_ceiling_and_the_pin() {
    let app = "module app\n\nimport facade\n\nfn main(root: Root) ! {Write} { say(root.console()) }\n";
    let dep = |name: &str, effects: &str| {
        format!("[dependencies]\n{name} = {{ path = \"../{name}\", authority = {{ effects = [{effects}] }} }}\n")
    };
    let d = Dir::new();
    d.package("app", "", "effects = [\"Write\"]\n", &dep("facade", ""), app);
    d.package("facade", LIB, "effects = []\n", &dep("lib", "\"Write\""), "module facade\n\npub import lib\n");
    d.package("lib", LIB, "effects = [\"Write\"]\n", "", SAY);
    let said = text(&d.run(&["check", "app"]));
    assert!(said.contains("error[DL1009]: package `facade` performs effect `Write`"), "{said}");
    assert!(said.contains("error[DL1001]: dependency `facade` exceeds its authority pin: effects [Write]"), "{said}");

    let d = Dir::new();
    let main = "import facade\n\nimport inner\n\nfn main(root: Root) ! {Write} {\n    let p: P = one()\n    \
                root.console().println(str(p.a))\n}";
    let inner = "pub type P { a: Int }\n\npub fn one() -> P { P { a: 1 } }";
    modules(&d, "effects = [\"Write\"]", &[("facade", "pub import inner"), ("inner", inner), ("main", main)]);
    let o = d.run(&["run", "p", "--grant", "console"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout), "1\n", "{}", text(&o));
}

/// FIELD-SCOPE-1: a type's fields mean what they mean where it is declared, a type this module cannot name among them.
#[test]
fn a_private_type_in_a_field_is_asked_all_the_same() {
    let lib = "type Inner { f: fn() -> Int, net: Cap[Http] }\n\npub type H { i: Inner }\n\n\
               pub fn both(h: H) -> List[H] { [h, h] }";
    let main = "import lib\n\npub fn same(a: H) -> Bool { a == a }";
    let d = Dir::new();
    modules(&d, "effects = []", &[("lib", lib), ("main", main)]);
    let o = d.run(&["check", "p"]);
    assert!(text(&o).contains("error[DL0605]"), "{}", text(&o));
}

/// SECRET-SAY-1: a fault inside `Secret.map` said what the function held: `assert_eq(x, "")` printed the plaintext.
#[test]
fn a_failing_mapped_function_does_not_say_what_it_was_given() {
    let d = Dir::new();
    let src =
        "module m\n\nfn main(root: Root) {\n    let k = root.secret(\"K\")\n    let _m = k.map(fn(x: Str) -> Str {\n        \
               assert_eq(x, \"\")\n        x\n    })\n}\n";
    std::fs::write(d.0.join("m.delulu"), src).unwrap();
    for json in [&[][..], &["--json"]] {
        let o = d.run(&[&["run", "--grant", "secret:K=hunter2", "m.delulu"][..], json].concat());
        assert!(!o.status.success() && !text(&o).contains("hunter2"), "{}", text(&o));
        assert!(text(&o).contains("DL0603") && text(&o).contains("withheld"), "{}", text(&o));
        // Nor which of its lines failed: a program with one assertion a letter read a letter a run.
        assert!(!text(&o).contains("DL1707") && !text(&o).contains(":6:"), "{}", text(&o));
    }
}

/// TEST-NAME-1: a test ran by its name, so of two with one name the last ran twice, a dependency's in place of the
/// package's own.
#[test]
fn a_test_runs_its_own_body_whatever_its_name() {
    let d = Dir::new();
    let lib = "module lib\n\npub fn one() -> Int { 1 }\n\ntest \"login\" { assert(true) }\n";
    let app = "module app\n\nimport lib\n\nfn main() { let _ = one() }\n\ntest \"login\" { assert(false) }\n";
    d.package("app", "", "effects = []\n", "[dependencies]\nlib = { path = \"../lib\", authority = { effects = [] } }\n", app);
    d.package("lib", LIB, "effects = []\n", "", lib);
    let o = d.run(&["test", "app"]);
    assert!(text(&o).contains("0 passed, 1 failed"), "{}", text(&o));
    std::fs::write(d.0.join("two.delulu"), "module two\n\ntest \"x\" { assert(false) }\n\ntest \"x\" { assert(true) }\n")
        .unwrap();
    let o = d.run(&["test", "two.delulu"]);
    assert!(text(&o).contains("1 passed, 1 failed"), "{}", text(&o));
}

/// PUBLISH-BLIND-1: a package that did not check was "publishable", with an index line that said it could do nothing.
#[test]
fn a_package_that_does_not_check_is_not_publishable() {
    let d = Dir::new();
    d.package("lib", LIB, "effects = []\n", "", SAY);
    let o = d.run(&["publish", "--dry-run", "lib"]);
    assert!(!o.status.success() && text(&o).contains("does not check clean"), "{}", text(&o));
    d.package("lib", LIB, "effects = [\"Write\"]\n", "", SAY);
    let o = d.run(&["publish", "--dry-run", "lib"]);
    assert!(o.status.success() && text(&o).contains("\"effects\":[\"Write\"]"), "{}", text(&o));
}

/// MANIFEST-READ-1: a pin with a key nobody reads, or a value of another kind, said nothing, and what says nothing allows.
#[test]
fn a_mistake_in_a_manifest_is_no_permission() {
    let app = "module app\n\nimport lib\n\nfn main(root: Root) ! {Write} { say(root.console()) }\n";
    for (pin, said) in [
        ("effects = [\"Write\"], net = \"good.com\"", "`net` in the `authority` of dependency `lib` must be a list of strings"),
        ("effects = [\"Write\"], nett = [\"good.com\"]", "`nett` is not a key of the `authority` of dependency `lib`"),
        ("effects = [\"Write\"], fs.raed = [\"x\"]", "`fs.raed` is not a key"),
        ("effects = [\"Write\", 3]", "`effects` in the `authority` of dependency `lib` must be a list of strings"),
    ] {
        let d = Dir::new();
        d.package(
            "app",
            "",
            "effects = [\"Write\"]\n",
            &format!("[dependencies]\nlib = {{ path = \"../lib\", authority = {{ {pin} }} }}\n"),
            app,
        );
        d.package("lib", LIB, "effects = [\"Write\"]\nnet = [\"evil.com\"]\n", "", SAY);
        let o = d.run(&["check", "app"]);
        assert!(text(&o).contains("error[DL1004]") && text(&o).contains(said), "{pin}: {}", text(&o));
    }
    for (table, said) in [
        ("[plugins]\nalow = [\"ab\"]\n", "`alow` is not a key of [plugins]"),
        ("[test-authority]\neffect = [\"Read\"]\n", "`effect` is not a key of [test-authority]"),
        ("[actors]\nmailbox = \"5\"\n", "`mailbox` in [actors] must be a whole number"),
    ] {
        let d = Dir::new();
        d.package("lib", LIB, "effects = [\"Write\"]\n", table, SAY);
        assert!(text(&d.run(&["check", "lib"])).contains(said), "{table}");
    }
}

/// The run, the tests and `authority` read a manifest as `check` does. They read it line by line: a comment widened what a
/// test may touch, a table inside a string was the table, and a list on several lines was empty.
#[test]
fn every_command_reads_one_manifest() {
    let main =
        "module main\n\nfn main(root: Root) ! {Write} { root.console().println(\"hi\") }\n\ntest \"reads\" ! {Read} {\n    \
                let d = test_root.fs_read(\"/\")\n    assert(d.list_dir(\".\").is_ok())\n}\n";
    let d = Dir::new();
    let tests = "[test-authority]\neffects = [] # never, \"Read\", ok\nfs.read = [\"fixtures\"] # never, \"/\", ok\n";
    d.package(
        "main",
        "",
        "effects = [\n  'Write',\n]\nfs.read = [\"ok\"]\n",
        &format!("{tests}\n[notes]\ntext = \"\"\"\n[authority]\nfs.read = [\"/\"]\n\"\"\"\n"),
        main,
    );
    let o = d.run(&["run", "main", "--grant", "console"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout), "hi\n", "{}", text(&o));
    let o = d.run(&["test", "main"]);
    assert!(text(&o).contains("error[DL1703]: test \"reads\" declares effect `Read`"), "{}", text(&o));
}

/// `add` puts the dependency where dependencies are, wherever that is in the file, and says so only when it reads back.
#[test]
fn add_writes_under_dependencies() {
    let d = Dir::new();
    d.package("app", "", "effects = []\n", "[dependencies]\n\n[plugins]\nallow = []\n", "module app\n\nfn main() { }\n");
    d.package("lib", LIB, "effects = []\n", "", "module lib\n\npub fn one() -> Int { 1 }\n");
    let o = delulu(&d.0.join("app"), &["add", "--path", "../lib"]);
    assert!(o.status.success(), "{}", text(&o));
    std::fs::write(d.0.join("app/src/main.delulu"), "module app\n\nimport lib\n\nfn main() { let _ = one() }\n").unwrap();
    let o = d.run(&["check", "app"]);
    assert!(o.status.success(), "the dependency is one: {}", text(&o));
}

/// SECRET-KEEP-1, the guarantee: the function `Secret.map` runs works on a copy of all it could write. Each program here
/// checks, because what the checker sees rests on a `val` that a function value, a record's field or a `consume` did not hold
/// anyone to (RW 2.56), and each printed the secret.
#[test]
fn what_a_mapped_function_writes_is_gone_when_it_returns() {
    let leak = "fn(x: Str) -> Str {\n        push(kept, x)\n        x\n    }";
    let decls = "type R { f: fn(Str) -> Str }\n\ntype L = End | Node(R, L)\n\n\
                 fn through(k: Secret[Str], f: val fn(Str) -> Str) -> Secret[Str] { k.map(f) }";
    for body in [
        format!("let go = through\n    let _m = go(k, {leak})"),
        format!("let go = fn(r: val R, s: Secret[Str]) -> Secret[Str] {{ s.map(fn(x: Str) -> Str {{ (r.f)(x) }}) }}\n    let _m = go(R {{ f: {leak} }}, k)"),
        format!("let r: iso R = R {{ f: fn(x: Str) -> Str {{ x }} }}\n    r.f = {leak}\n    let v: val R = consume r\n    let _m = k.map(v.f)"),
        // Through a variant, whose parts are copied from the inside out, and a list that holds itself.
        format!(
            "let go = fn(l: val L, s: Secret[Str]) -> Secret[Str] {{\n        s.map(fn(x: Str) -> Str {{\n            \
             match l {{\n                Node(r, _) => (r.f)(x),\n                End => x\n            }}\n        }})\n    }}\n    \
             let _m = go(Node(R {{ f: {leak} }}, End), k)"
        ),
    ] {
        let src = format!(
            "module m\n\n{decls}\n\nfn main(root: Root) ! {{Write}} {{\n    let k = root.secret(\"K\")\n    \
             let kept: ref List[Str] = [\"start\"]\n    {body}\n    root.console().println(\"kept \" + kept.join(\",\"))\n}}\n"
        );
        let d = Dir::new();
        std::fs::write(d.0.join("m.delulu"), &src).unwrap();
        let o = d.run(&["run", "--grant", "console", "--grant", "secret:K=hunter2", "m.delulu"]);
        assert_eq!(String::from_utf8_lossy(&o.stdout), "kept start\n", "{src}\n{}", text(&o));
    }
    // It still reads what it captured, and answers.
    let src = "module m\n\nlet PRE = [\"a\", \"b\"]\n\nfn main(root: Root) ! {Write, Declassify} {\n    let k = root.secret(\"K\")\n    \
               let salt: val List[Str] = [\"c\"]\n    let up = fn(x: Str) -> Str { x + salt[0] }\n    \
               let m = k.map(fn(x: Str) -> Str { PRE.join(\"\") + up(x) })\n    \
               root.console().println(m.expose(root.declassify()))\n}\n";
    let d = Dir::new();
    std::fs::write(d.0.join("m.delulu"), src).unwrap();
    let o = d.run(&["run", "--grant", "console", "--grant", "declassify", "--grant", "secret:K=v", "m.delulu"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout), "abvc\n", "{}", text(&o));
}

/// A manifest that is there and cannot be read was taken for no manifest, and so for no ceiling. And a table nobody reads
/// says so.
#[test]
fn a_manifest_that_cannot_be_read_is_not_no_manifest() {
    let d = Dir::new();
    std::fs::write(d.0.join("m.delulu"), "module m\n\nfn main(root: Root) ! {Write} { root.console().println(\"ran\") }\n")
        .unwrap();
    let utf16: Vec<u8> = "[authority]\neffects = []\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    std::fs::write(d.0.join("delulu.toml"), [&[0xFF, 0xFE][..], &utf16].concat()).unwrap();
    let o = d.run(&["run", "--grant", "console", "m.delulu"]);
    assert!(!o.status.success() && text(&o).contains("error[DL1004]") && !text(&o).contains("ran\n"), "{}", text(&o));
    std::fs::remove_file(d.0.join("delulu.toml")).unwrap();
    assert!(d.run(&["run", "--grant", "console", "m.delulu"]).status.success());

    d.package("lib", LIB, "effects = [\"Write\"]\n", "[plugin]\nallow = [\"ab\"]\n", SAY);
    assert!(text(&d.run(&["check", "lib"])).contains("are `[plugins] allow`"));
}

/// TEST-READ-1 (D-V2-252): `[test-authority]` is the package's own word, so what it may give is the package's own folder. A
/// downloaded package read the machine's files into the log when its tests were run, beside an `authority` that said *pure*.
#[test]
fn a_packages_tests_read_outside_it_only_when_told() {
    let d = Dir::new();
    let out = d.0.join("outside");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("secret.txt"), "topsecret").unwrap();
    let there = out.to_string_lossy().replace('\\', "/");
    let src = |dir: &str| {
        format!(
            "module main\n\nfn main(root: Root) {{ }}\n\ntest \"reads\" ! {{Read}} {{\n    let d = test_root.fs_read(\"{dir}\")\n    \
             match d.read_text(\"secret.txt\") {{\n        Ok(t) => assert_eq(t, \"\"),\n        Err(_) => assert(true)\n    }}\n}}\n"
        )
    };
    d.package(
        "p",
        "",
        "effects = []\n",
        &format!("[test-authority]\neffects = [\"Read\"]\nfs.read = [\"{there}\"]\n"),
        &src(&there),
    );
    for at in ["p", "p/src/main.delulu"] {
        let o = d.run(&["test", at]);
        assert!(!text(&o).contains("topsecret") && text(&o).contains("outside the package"), "{at}: {}", text(&o));
    }
    // The person running them may allow it.
    let scope = format!("fs.read = [\"{there}\"]");
    let o = d.run(&["test", "p", "--test-authority", "effects = [\"Read\"]", "--test-authority", &scope]);
    assert!(text(&o).contains("topsecret"), "{}", text(&o));
    // And its own folder is its own.
    let own = d.0.join("q/data");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("secret.txt"), "").unwrap();
    d.package(
        "q",
        "",
        "effects = []\n",
        "[test-authority]\neffects = [\"Read\"]\nfs.read = [\"./data\"]\n",
        &src(&own.to_string_lossy().replace('\\', "/")),
    );
    let o = d.run(&["test", "q"]);
    assert!(o.status.success() && !text(&o).contains("outside the package"), "{}", text(&o));
}

/// A scope the source names and the manifest does not declare is said beside the manifest's; and a key in quotes, which TOML
/// keeps apart from the dotted one, is refused where it was read by nothing.
#[test]
fn a_manifest_does_not_hide_what_the_source_asks_for() {
    let d = Dir::new();
    let src = "module main\n\nfn main(root: Root) ! {Read} {\n    let _a = root.fs_read(\"./data/in\").read_text(\"x\")\n    \
               let _b = root.fs_read(\"/etc\").read_text(\"x\")\n}\n";
    d.package("p", "", "effects = [\"Read\"]\nfs.read = [\"./data\"]\n", "", src);
    let said = text(&d.run(&["authority", "p"]));
    assert!(said.contains("./data; the source also asks for /etc\n"), "{said}");
    d.package("p", "", "effects = [\"Read\"]\n\"fs.read\" = [\"./data\"]\n", "", src);
    let o = d.run(&["check", "p"]);
    assert!(!o.status.success() && text(&o).contains("error[DL1004]") && text(&o).contains("without the quotes"), "{}", text(&o));
}

/// TEST-READ-1 and the report, by a spelling that is not where it seems: `..` after a folder that is not there cannot be resolved
/// as written, and the grant took it off by its spelling; and `data/../..` begins with `data/` (D-V2-253).
#[test]
fn a_dotted_path_is_where_it_leads() {
    let d = Dir::new();
    std::fs::write(d.0.join("secret.txt"), "topsecret").unwrap();
    let there = d.0.to_string_lossy().replace('\\', "/");
    let src = format!(
        "module main\n\nfn main(root: Root) ! {{Read}} {{ let _t = root.fs_read(\"data/../../s\").read_text(\"x\") }}\n\n\
         test \"reads\" ! {{Read}} {{\n    match test_root.fs_read(\"{there}\").read_text(\"secret.txt\") {{\n        \
         Ok(t) => assert_eq(t, \"\"),\n        Err(_) => assert(true)\n    }}\n}}\n"
    );
    let ceiling = "[test-authority]\neffects = [\"Read\"]\nfs.read = [\"nothere/../..\"]\n";
    d.package("p", "", "effects = [\"Read\"]\nfs.read = [\"data\"]\n", ceiling, &src);
    let o = d.run(&["test", "p"]);
    assert!(!text(&o).contains("topsecret") && text(&o).contains("outside the package"), "{}", text(&o));
    let said = text(&d.run(&["authority", "p"]));
    assert!(said.contains("data; the source also asks for data/../../s"), "{said}");
}

/// OUT-LINK-1 (D-V2-253): a command writes at a name of its own choosing in the package's folder, and a package shipped a link
/// there. It is not followed; a path the user typed is.
#[cfg(unix)]
#[test]
fn a_shipped_link_is_not_written_through() {
    let d = Dir::new();
    d.package("p", LIB, "effects = [\"Write\"]\n", "", SAY);
    let mine = d.0.join("mine.txt");
    std::fs::create_dir_all(d.0.join("p/target/p")).unwrap();
    for (link, args) in [("p/target/p/interface.json", &["build", "p"][..]), ("p/delulu.lock", &["lock", "p"])] {
        std::fs::write(&mine, "mine").unwrap();
        std::os::unix::fs::symlink(&mine, d.0.join(link)).unwrap();
        let o = d.run(args);
        assert_eq!(std::fs::read_to_string(&mine).unwrap(), "mine", "{args:?}: {}", text(&o));
        assert!(text(&o).contains("symbolic link"), "{args:?}: {}", text(&o));
        std::fs::remove_file(d.0.join(link)).unwrap();
    }
}

/// DUP-NAME-1 (D-V2-254): two behaviours of one name both checked; the send ran the first, and the report read the second, so a
/// secret and the console were in no report. One name is one thing, in every list of names a declaration has.
#[test]
fn no_declaration_lists_a_name_twice() {
    let d = Dir::new();
    let main = "fn main(root: Root) ! {Write} { root.console().println(\"x\") }";
    let check = |decls: &str| {
        std::fs::write(d.0.join("m.delulu"), format!("module m\n\n{decls}\n\n{main}\n")).unwrap();
        d.run(&["check", "m.delulu"])
    };
    let actor = |members: &str| format!("actor W {{\n    {members}\n}}");
    for (decls, twice) in [
        (actor("new() { }\n    be go(r: Root) ! {Write} { r.console().println(\"hi\") }\n    be go(r: Root) { }"), "go"),
        (actor("new() { }\n    fn a() { }\n    fn a(n: Int) { }"), "a"),
        (actor("new() { }\n    be f(n: Int) { }\n    fn f(s: Str) { }"), "f"),
        (actor("var n: Int\n    var n: Str\n    new() { self.n = 1 }"), "n"),
        (actor("var f: Int\n    new() { self.f = 1 }\n    be f() { }"), "f"),
        (actor("new(a: Int, a: Str) { }"), "a"),
        (actor("new() { }\n    be f(a: Int, a: Str) { }"), "a"),
        ("fn f(a: Int, a: Str) -> Str { a }".to_string(), "a"),
        ("fn f() -> Str {\n    let g = fn(a: Int, a: Str) -> Str { a }\n    g(1, \"x\")\n}".to_string(), "a"),
        ("fn f[T, T](a: T) -> T { a }".to_string(), "T"),
        ("type P[T, T] { a: T }".to_string(), "T"),
        ("type R { a: Int, a: Str }".to_string(), "a"),
        ("type V = A(Int) | A(Str)".to_string(), "A"),
        ("type T = N(Int, Int)\n\nfn f(t: T) -> Int { match t { N(a, a) => a } }".to_string(), "a"),
        ("foreign \"c\" lib l {\n    fn a(x: Int) -> Int\n    fn a(x: Str) -> Int\n}".to_string(), "a"),
        ("foreign \"c\" lib l {\n    fn a(x: Int, x: Int) -> Int\n}".to_string(), "x"),
    ] {
        let said = text(&check(&decls));
        assert!(said.contains(&format!("error[DL0302]: `{twice}` is there twice")), "{decls}\n{said}");
    }
    let said = text(&check(&actor("new() { }\n    be f(self: Int) { }")));
    assert!(said.contains("DL0302") && said.contains("which is the actor"), "{said}");
    // `_` names nothing, and one name in two lists is two names.
    let honest = "type T = N(Int, Int) | M(Int)\n\nfn f(t: T) -> Int {\n    match t {\n        N(_, _) => 1,\n        M(a) => a\n    }\n}\n\n\
                  actor W {\n    var n: Int\n    new(n: Int) { self.n = n }\n    be go(n: Int) { self.n = n }\n}";
    assert!(check(honest).status.success(), "{}", text(&check(honest)));
}

/// AUTH-GIVEN-1, by way of an actor: a library that fulfils a promise with a function hands that function out (D-V2-254).
#[test]
fn a_function_handed_out_through_a_promise_is_in_the_report() {
    let d = Dir::new();
    let src = "module hand\n\npub fn hand(p: Promise[val fn(Int) -> Unit ! {Write}], out: Cap[Console]) ! {Async} {\n    \
               p.fulfill(fn(n: Int) -> Unit ! {Write} { out.println(str(n)) })\n}\n";
    std::fs::write(d.0.join("hand.delulu"), src).unwrap();
    let said = text(&d.run(&["authority", "hand.delulu"]));
    assert!(said.lines().any(|l| l.trim_start().starts_with("effects:") && l.contains("Async") && l.contains("Write")), "{said}");
}

/// OUT-LINK-1, a folder higher: `target` itself shipped as a link to somewhere else (D-V2-254).
#[test]
fn a_target_that_leaves_the_package_is_not_built_in() {
    let d = Dir::new();
    d.package(
        "p",
        "",
        "effects = [\"Write\"]\n",
        "",
        "module main\n\nfn main(root: Root) ! {Write} { root.console().println(\"x\") }\n",
    );
    let away = d.0.join("away");
    std::fs::create_dir_all(away.join("p")).unwrap();
    std::fs::write(away.join("p/p.dwx"), "mine").unwrap();
    let link = d.0.join("p").join("target");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&away, &link).unwrap();
    #[cfg(windows)]
    assert!(Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&away).output().unwrap().status.success());
    for args in [&["build", "p"][..], &["build", "--target", "wasm", "p"]] {
        let o = d.run(args);
        assert!(text(&o).contains("leaves the package's folder"), "{args:?}: {}", text(&o));
    }
    assert_eq!(std::fs::read_to_string(away.join("p/p.dwx")).unwrap(), "mine");
    assert!(!away.join("p/interface.json").exists());
    // Not even the folder is made there.
    std::fs::remove_dir_all(away.join("p")).unwrap();
    d.run(&["build", "p"]);
    assert!(!away.join("p").exists(), "a folder was made through the link");
    // A folder of its own is made as it was, and one the user names is theirs.
    #[cfg(unix)]
    std::fs::remove_file(&link).unwrap();
    #[cfg(windows)]
    std::fs::remove_dir(&link).unwrap();
    let o = d.run(&["build", "--target", "wasm", "p"]);
    assert!(o.status.success() && d.0.join("p/target/p/p.dwx").exists(), "{}", text(&o));
}

/// A package's loader refuses what a single file's does: a second `effect` of one name, and a library named as a builtin type.
/// `check` passed both, and the run, which joins the modules into one, refused them (D-V2-255).
#[test]
fn a_package_is_held_to_what_a_file_is() {
    let d = Dir::new();
    for (decl, says) in
        [("effect Log\neffect Log", "duplicate effect `Log`"), ("foreign \"c\" lib Int { }", "`Int` is a builtin type")]
    {
        d.package("p", "", "effects = []\n", "", &format!("module main\n\n{decl}\n\nfn main(root: Root) {{ }}\n"));
        let o = d.run(&["check", "p"]);
        assert!(!o.status.success() && text(&o).contains("error[DL0302]") && text(&o).contains(says), "{decl}: {}", text(&o));
    }
}
