//! D-V2-245 through the real binary: a constant's place in the file is not a rule a program can see, a package's
//! constant has the type its module gives it, and `delulu authority` misses nothing a constant could have hidden.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("delulu-consts-{}-{n}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        Dir(dir)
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

/// `TOTAL` names a later constant, itself and through a function; each is evaluated when it is needed, once.
#[test]
fn a_constant_may_name_a_later_one() {
    let d = Dir::new();
    let src =
        "module m\n\nlet TOTAL: Int = LATER + base()\n\nlet LATER = LAST * 10\n\nfn base() -> Int { LAST }\n\nlet LAST = 4\n\n\
               fn main(root: Root) ! {Write} { root.console().println(f\"{TOTAL} {LATER} {LAST}\") }\n";
    std::fs::write(d.0.join("m.delulu"), src).unwrap();
    let o = delulu(&d.0, &["run", "--grant", "console", "m.delulu"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim_end(), "44 40 4", "{}", text(&o));

    std::fs::write(d.0.join("c.delulu"), "module c\n\nlet A: Int = B + 1\n\nlet B: Int = A\n\nfn main() { let _ = A }\n")
        .unwrap();
    let o = delulu(&d.0, &["run", "c.delulu"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("error[DL0905]: the constant `A` is defined by itself (`A` → `B` → `A`)"), "{}", text(&o));
}

/// A later constant that is called, capitalized or not, straight or through a function, is the function it holds. Called
/// through a function, a capitalized one was taken for a constructor, and an `Int` was `G(1)`.
#[test]
fn a_later_constant_is_called_as_what_it_holds() {
    let d = Dir::new();
    let src = "module m\n\nlet A: Int = through()\n\nlet B: Int = G(2) + small(3)\n\nlet G = fn(x: Int) -> Int { x + 1 }\n\n\
               let small = fn(x: Int) -> Int { x * 10 }\n\nfn through() -> Int { G(1) }\n\n\
               fn main(root: Root) ! {Write} { root.console().println(f\"{A} {B}\") }\n";
    std::fs::write(d.0.join("m.delulu"), src).unwrap();
    let o = delulu(&d.0, &["run", "--grant", "console", "m.delulu"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim_end(), "2 33", "{}", text(&o));
}

fn package(lib: &str, main: &str) -> Dir {
    let d = Dir::new();
    std::fs::write(
        d.0.join("delulu.toml"),
        "[package]\nname = \"pk\"\nversion = \"0.1.0\"\nedition = \"1.0\"\n\n[authority]\neffects = [\"Write\"]\n",
    )
    .unwrap();
    std::fs::write(d.0.join("src/lib.delulu"), format!("module pk.lib\n\n{lib}\n")).unwrap();
    std::fs::write(d.0.join("src/main.delulu"), format!("module pk.main\n\nimport pk.lib\n\n{main}\n")).unwrap();
    d
}

/// An imported constant had no type at all where it was used, so it passed for any.
#[test]
fn an_imported_constant_has_its_modules_type() {
    let d = package(
        "pub let NUM = 60 * 60\n\npub let NAME = \"n\"\n\npub let NAMES = [\"a\", \"b\"]\n\npub let DOUBLE = fn(x: Int) -> Int { x * 2 }",
        "fn main(root: Root) ! {Write} { root.console().println(f\"{DOUBLE(NUM)} {NAME} {NAMES.len()}\") }",
    );
    let o = delulu(&d.0, &["run", ".", "--grant", "console"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim_end(), "7200 n 2", "{}", text(&o));

    let d = package(
        "pub let NUM = \"s\"",
        "fn main(root: Root) ! {Write} {\n    let n: Int = NUM\n    root.console().println(str(n))\n}",
    );
    let o = delulu(&d.0, &["check", "."]);
    assert!(!o.status.success() && text(&o).contains("error[DL0401]"), "{}", text(&o));

    // Where the value does not say its type, the module that owns it has to.
    let made = "fn make() -> Int { 3 }\n\npub let MADE = make()";
    let main = "fn main(root: Root) ! {Write} { root.console().println(str(MADE)) }";
    let d = package(made, main);
    let o = delulu(&d.0, &["check", "."]);
    assert!(text(&o).contains("write it where the constant is, `let MADE: T = …`"), "{}", text(&o));
    let d = package(&made.replace("MADE =", "MADE: Int ="), main);
    let o = delulu(&d.0, &["run", ".", "--grant", "console"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim_end(), "3", "{}", text(&o));
}

/// The exploit, whole: what `authority` calls pure cannot mint, write or read a secret by way of a constant.
#[test]
fn authority_hides_nothing_behind_a_constant() {
    let d = Dir::new();
    let src = "module m\n\nlet GRAB = fn(r: Root) -> Secret[Str] { r.secret(\"API_KEY\") }\n\nfn main(root: Root) { let _s = GRAB(root) }\n";
    std::fs::write(d.0.join("m.delulu"), src).unwrap();
    let o = delulu(&d.0, &["authority", "m.delulu"]);
    assert!(!o.status.success() && text(&o).contains("error[DL0305]"), "{}", text(&o));
    // Written as a function, the report names it.
    std::fs::write(d.0.join("m.delulu"), src.replace("let GRAB = fn(r: Root)", "fn grab(r: Root)").replace("GRAB(", "grab("))
        .unwrap();
    let o = delulu(&d.0, &["authority", "--json", "m.delulu"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("JSON");
    assert_eq!(v["authority"]["secrets"], serde_json::json!(["API_KEY"]), "{v}");
}

/// IMPORT-NAMES-1 (D-V2-246): what a module gives others is written with its own type names, and was read with the
/// importer's. A private `Cb` of `lib`, effectful, was `main`'s pure `Cb`: `check` passed and the report showed nothing.
#[test]
fn a_type_name_is_not_two_types_across_an_import() {
    let lib = |ty: &str| {
        format!(
            "type {ty} = fn() -> Unit ! {{Write}}\n\npub fn writer(c: Cap[Console]) -> {ty} {{ fn() {{ c.println(\"x\") }} }}"
        )
    };
    let main = "type Cb = fn() -> Unit\n\nfn main(root: Root) {\n    let h = writer(root.console())\n    h()\n}";
    let o = delulu(&package(&lib("Cb"), main).0, &["check", "."]);
    assert!(text(&o).contains("error[DL0302]: `Cb` is one type in module `pk.main` and another in `pk.lib`"), "{}", text(&o));
    // Through a record's field, whose type the module that declares the record names.
    let rec = "type Cb = fn() -> Unit ! {Write}\n\npub type Box { run: Cb }\n\npub fn boxed(c: Cap[Console]) -> Box { Box { run: fn() { c.println(\"x\") } } }";
    let o = delulu(
        &package(rec, "type Cb = fn() -> Unit\n\nfn main(root: Root) {\n    let b = boxed(root.console())\n    (b.run)()\n}").0,
        &["check", "."],
    );
    assert!(!o.status.success() && text(&o).contains("error[DL0302]"), "{}", text(&o));
    // Two names that are only their own modules' business may be alike.
    let o = delulu(&package("type Own = Int\n\nfn inner(x: Own) -> Int { x }\n\npub fn one() -> Int { inner(1) }", "type Own = Str\n\nfn main(root: Root) ! {Write} {\n    let s: Own = \"s\"\n    root.console().println(s + str(one()))\n}").0, &["check", "."]);
    assert!(o.status.success(), "{}", text(&o));
}
