//! P2-03/04/08: loading a plugin from a RUNNING PROGRAM, and every way it refuses.
//!
//! Before this, `root.plugin_host()` type-checked and then failed at run time with "plugin hosting is
//! not available in the Stage-1 runtime" — that one line was the whole of NE-01, and the
//! `examples/plugin_shout` README described the load surface as "a runtime stub". These tests drive
//! the shipped binary end to end: an artifact is built, a program loads it, calls its export, and gets
//! the answer back.
//!
//! Most of the file is refusals, because the refusals are where a code-loading path is safe or is not.
//! Each one is paired with the control that shows the same program succeeding when the refusal's cause
//! is removed — without that pair, a test asserting "it refused" passes for a path that refuses
//! everything.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn delulu(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_delulu"))
        .args(args)
        .env("DELULU_NO_FIRST_RUN", "1")
        .env("DELULU_NO_COLOR", "1")
        .output()
        .expect("the delulu binary runs")
}

fn delulu_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_delulu"))
        .args(args)
        .current_dir(dir)
        .env("DELULU_NO_FIRST_RUN", "1")
        .env("DELULU_NO_COLOR", "1")
        .output()
        .expect("the delulu binary runs")
}

fn out(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn tmp(tag: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("delulu-pload-{tag}-{}-{t}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("a temp directory");
    d
}

/// Build the `shout` plugin — a pure `fn(Str) -> Str` — and return the `.dpx` path.
fn build_shout(dir: &Path) -> PathBuf {
    let pkg = dir.join("plug");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(
        pkg.join("delulu.toml"),
        "[package]\nname = \"shout\"\nversion = \"0.1.0\"\nkind = \"plugin\"\n\n\
         [plugin]\napi = 1\nclass = \"verified\"\n\n\
         [plugin.authority]\neffects  = []\nrequires = []\n\n\
         [plugin.exports]\nshout = \"fn(Str) -> Str\"\n",
    )
    .unwrap();
    std::fs::write(pkg.join("src").join("lib.delulu"), "module shout\n\npub fn shout(s: Str) -> Str { s + \"!\" }\n").unwrap();
    let o = delulu(&["plugin", "build", pkg.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "the plugin must build: {}", out(&o));
    let dpx = pkg.join("shout.dpx");
    assert!(dpx.exists(), "the artifact must be written: {}", out(&o));
    dpx
}

/// A host program that loads `artifact`, calls `shout`, and prints either the result or the refusal
/// variant with its message. Printing the VARIANT is the point: these tests assert on which refusal a
/// program can catch, not only on an exit code.
fn host_program(artifact: &str) -> String {
    format!(
        "module host\n\n\
         fn shouted(h: Cap[PluginHost]) -> Result[Str, PluginErr] ! {{Load, Read}} {{\n\
         \x20   let g = Grant {{\n\
         \x20       effects: [], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],\n\
         \x20       limits: Limits {{ fuel: 0, mem_mb: 0, wall_ms: 0 }},\n\
         \x20       require_signed: false,\n\
         \x20   }}\n\
         \x20   let p = load(h, \"{artifact}\", g)?\n\
         \x20   let f: fn(Str) -> Str ! {{}} = p.get(\"shout\")?\n\
         \x20   Ok(f(\"hello\"))\n\
         }}\n\n\
         fn main(root: Root) ! {{Write, Load, Read}} {{\n\
         \x20   let out = root.console()\n\
         \x20   let h = root.plugin_host()\n\
         \x20   match shouted(h) {{\n\
         \x20       Ok(s) => out.println(s)\n\
         \x20       Err(e) => match e {{\n\
         \x20           NotGranted(m) => out.println(\"NotGranted: \" + m)\n\
         \x20           VerifyFailed(m) => out.println(\"VerifyFailed: \" + m)\n\
         \x20           BadArtifact(m) => out.println(\"BadArtifact: \" + m)\n\
         \x20           Revoked(n) => out.println(\"Revoked\")\n\
         \x20           LimitExceeded(m) => out.println(\"LimitExceeded: \" + m)\n\
         \x20           ApiMismatch(m) => out.println(\"ApiMismatch: \" + m)\n\
         \x20       }}\n\
         \x20   }}\n\
         }}\n"
    )
}

/// NE-01, closed: a running program loads a plugin and calls its export. This is the test the
/// `plugin_shout` README was waiting for when it said "this section describes the load surface, which
/// is a runtime stub".
#[test]
fn a_program_loads_a_plugin_and_calls_its_export() {
    let dir = tmp("ok");
    let dpx = build_shout(&dir);
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();
    std::fs::write(dir.join("host.delulu"), host_program("shout.dpx")).unwrap();

    let o = delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--grant", "plugin=."]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    assert!(out(&o).contains("hello!"), "the export must run and return: {}", out(&o));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The capability itself is deny-by-default. Without `--grant plugin=` the program cannot even obtain
/// a `Cap[PluginHost]`, and the refusal names the flag — so an operator reading it knows what to add.
#[test]
fn without_the_grant_the_capability_cannot_be_obtained() {
    let dir = tmp("nogrant");
    let dpx = build_shout(&dir);
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();
    std::fs::write(dir.join("host.delulu"), host_program("shout.dpx")).unwrap();

    let o = delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--no-prompt"]);
    assert_ne!(o.status.code(), Some(0), "an ungranted load must not succeed: {}", out(&o));
    let text = out(&o);
    assert!(text.contains("DL0703"), "the refusal must be the not-granted code: {text}");
    assert!(text.contains("plugin=PATH") || text.contains("plugin="), "and must name the flag: {text}");
    assert!(!text.contains("hello!"), "nothing may have run: {text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A path outside every granted root is refused BEFORE a byte is read. A grant is a path spelling too
/// (C-11 / D-NE-29), and this is the dimension where walking past it means running code the operator
/// never permitted.
#[test]
fn a_path_outside_the_granted_roots_is_refused() {
    let dir = tmp("escape");
    let dpx = build_shout(&dir);
    std::fs::create_dir_all(dir.join("allowed")).unwrap();
    // The artifact sits OUTSIDE the granted directory, and the program reaches for it with `..`.
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();
    std::fs::write(dir.join("host.delulu"), host_program("../shout.dpx")).unwrap();

    let o = delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--grant", "plugin=./allowed"]);
    let text = out(&o);
    assert!(text.contains("NotGranted"), "a path outside the grant must be refused: {text}");
    assert!(text.contains("outside every granted plugin root"), "{text}");
    assert!(!text.contains("hello!"), "nothing may have loaded: {text}");

    // The control: the SAME program and the same artifact, with the directory it is actually in
    // granted, loads. Without this the assertion above would pass for a loader that refuses every
    // path.
    std::fs::copy(&dpx, dir.join("allowed").join("shout.dpx")).unwrap();
    std::fs::write(dir.join("host.delulu"), host_program("shout.dpx")).unwrap();
    let ok = delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--grant", "plugin=./allowed"]);
    assert!(out(&ok).contains("hello!"), "the control must load: {}", out(&ok));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The manifest's `[plugins] allow` pins artifacts BY THEIR BYTES. A file swapped at a permitted path
/// is refused, and the refusal names the digest it actually saw — which is what an operator needs in
/// order to decide whether to trust it.
#[test]
fn the_manifest_hash_ceiling_refuses_a_swapped_artifact_and_admits_the_pinned_one() {
    let dir = tmp("hash");
    let dpx = build_shout(&dir);
    let pkg = dir.join("app");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::copy(&dpx, pkg.join("shout.dpx")).unwrap();
    std::fs::write(pkg.join("src").join("main.delulu"), host_program("shout.dpx").replace("module host", "module app")).unwrap();

    let manifest = |hash: &str| {
        format!(
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n\
             [authority]\neffects = [\"Write\", \"Load\", \"Read\"]\n\n\
             [plugins]\nallow = [\"{hash}\"]\n"
        )
    };
    // A hash that is not this artifact's.
    let wrong = "blake3:0000000000000000000000000000000000000000000000000000000000000000";
    std::fs::write(pkg.join("delulu.toml"), manifest(wrong)).unwrap();
    let o = delulu_in(&pkg, &["run", ".", "--grant", "console", "--grant", "plugin=."]);
    let text = out(&o);
    assert!(text.contains("NotGranted"), "an unpinned artifact must be refused: {text}");
    assert!(text.contains("hashes to blake3:"), "the refusal must name the digest it saw: {text}");
    assert!(!text.contains("hello!"), "nothing may have loaded: {text}");

    // Now pin the digest the refusal just reported, and the same artifact loads. This is the control
    // AND the documentation: the message tells an operator exactly what to paste.
    let digest = text
        .split("hashes to ")
        .nth(1)
        .and_then(|s| s.split(|c: char| c.is_whitespace() || c == ',').next())
        .expect("the refusal names a digest")
        .to_string();
    std::fs::write(pkg.join("delulu.toml"), manifest(&digest)).unwrap();
    let ok = delulu_in(&pkg, &["run", ".", "--grant", "console", "--grant", "plugin=."]);
    assert!(out(&ok).contains("hello!"), "the pinned artifact must load: {}", out(&ok));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A corrupt artifact refuses, and it refuses the same way `plugin verify` does — one code path, so
/// `verify` is a check rather than advice (criterion 9).
#[test]
fn a_corrupt_artifact_refuses_at_load_exactly_as_verify_does() {
    let dir = tmp("corrupt");
    let dpx = build_shout(&dir);
    let mut bytes = std::fs::read(&dpx).unwrap();
    // Flip a byte in the middle: enough to break a content binding, not the container's magic.
    let at = bytes.len() / 2;
    bytes[at] ^= 0xff;
    std::fs::write(dir.join("shout.dpx"), &bytes).unwrap();
    std::fs::write(dir.join("host.delulu"), host_program("shout.dpx")).unwrap();

    let verify = delulu(&["plugin", "verify", dir.join("shout.dpx").to_str().unwrap()]);
    assert_ne!(verify.status.code(), Some(0), "`plugin verify` must refuse a corrupt artifact: {}", out(&verify));

    let o = delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--grant", "plugin=."]);
    let text = out(&o);
    assert!(text.contains("BadArtifact") || text.contains("VerifyFailed"), "a corrupt artifact must refuse at load too: {text}");
    assert!(!text.contains("hello!"), "nothing may have run: {text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A grant wider than the artifact's declared ceiling is refused at step 3. The plugin declares no
/// effects at all, so any effect in the grant is more than it may ever hold.
#[test]
fn a_grant_wider_than_the_artifacts_ceiling_is_refused() {
    let dir = tmp("ceiling");
    let dpx = build_shout(&dir);
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();
    // The same program, but the grant claims `Read` — which the artifact's ceiling does not contain.
    let wide = host_program("shout.dpx").replace("effects: [],", "effects: [\"Read\"],");
    std::fs::write(dir.join("host.delulu"), wide).unwrap();

    let o = delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--grant", "plugin=.", "--grant", "fs.read=."]);
    let text = out(&o);
    assert!(
        text.contains("NotGranted") || text.contains("VerifyFailed") || text.contains("BadArtifact"),
        "a grant above the ceiling must be refused: {text}"
    );
    assert!(!text.contains("hello!"), "nothing may have run: {text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The two dimensions whose enforcement lives in CUSTODY are refused at load with the reason, because
/// a plugin export runs in its own interpreter and cannot share the host's custody. A refusal that
/// says which limitation it is, and whose limitation it is, is the difference between a boundary and a
/// mystery.
#[test]
fn a_grant_carrying_declassify_or_foreign_call_is_refused_with_the_reason() {
    let dir = tmp("custody");
    let dpx = build_shout(&dir);
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();
    for dim in ["Declassify", "ForeignCall"] {
        let src = host_program("shout.dpx").replace("effects: [],", &format!("effects: [\"{dim}\"],"));
        std::fs::write(dir.join("host.delulu"), src).unwrap();
        let o = delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--grant", "plugin=."]);
        let text = out(&o);
        assert!(text.contains("NotGranted"), "`{dim}` must be refused: {text}");
        assert!(text.contains("its enforcement lives in"), "the refusal must say WHY: {text}");
        assert!(!text.contains("hello!"), "nothing may have run: {text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// P2-04: revocation kills a loaded plugin, and it kills the callable a host already holds. The
/// reference binds the load-time grant node, so the host does not have to notice — the next call
/// fails. This is R-6c, and it is checked per call rather than per `get`.
#[test]
fn unloading_kills_a_callable_the_host_already_holds() {
    let dir = tmp("unload");
    let dpx = build_shout(&dir);
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();
    // Take the callable, unload the plugin, then call it.
    let src = "module host\n\n\
         fn after_unload(h: Cap[PluginHost], out: Cap[Console]) -> Result[Str, PluginErr] ! {Load, Read, Write} {\n\
         \x20   let g = Grant {\n\
         \x20       effects: [], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],\n\
         \x20       limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },\n\
         \x20       require_signed: false,\n\
         \x20   }\n\
         \x20   let p = load(h, \"shout.dpx\", g)?\n\
         \x20   let f: fn(Str) -> Str ! {} = p.get(\"shout\")?\n\
         \x20   out.println(f(\"before\"))\n\
         \x20   p.unload()\n\
         \x20   Ok(f(\"after\"))\n\
         }\n\n\
         fn main(root: Root) ! {Write, Load, Read} {\n\
         \x20   let out = root.console()\n\
         \x20   let h = root.plugin_host()\n\
         \x20   match after_unload(h, out) {\n\
         \x20       Ok(s) => out.println(\"STILL CALLABLE: \" + s)\n\
         \x20       Err(e) => out.println(\"refused after unload\")\n\
         \x20   }\n\
         }\n";
    std::fs::write(dir.join("host.delulu"), src).unwrap();

    let o = delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--grant", "plugin=."]);
    let text = out(&o);
    // The control is inside the program: the FIRST call must have worked, or "it refused after unload"
    // would be true of a plugin that never worked at all.
    assert!(text.contains("before!"), "the first call must succeed, or this test proves nothing: {text}");
    assert!(
        !text.contains("STILL CALLABLE"),
        "a callable retained across an unload must not still work — that is the authority swap R-6c \
         exists to prevent: {text}"
    );
    assert!(text.contains("DL0801") || text.contains("refused after unload"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// P2-07: the load is evidence. A `--trace-effects` run records the `Load` effect, so an auditor
/// reading the trace sees that code arrived after compile time and when.
#[test]
fn the_load_appears_in_the_effect_trace() {
    let dir = tmp("trace");
    let dpx = build_shout(&dir);
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();
    std::fs::write(dir.join("host.delulu"), host_program("shout.dpx")).unwrap();

    let o = delulu_in(
        &dir,
        &["run", "host.delulu", "--grant", "console", "--grant", "plugin=.", "--trace-effects", "--trace-out", "t.json"],
    );
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    let trace = std::fs::read_to_string(dir.join("t.json")).expect("the trace is written");
    assert!(trace.contains("Write"), "the console write is traced: {trace}");
    // The LOAD itself, which is the point of this test and which it did not check when it was first
    // written: `Load` is absent from `trace::effect_for` (that table maps capability METHODS, and a
    // load is a free call), so the record is appended by the interpreter or it does not exist. The
    // test name said "the load appears in the trace" while asserting only that the console write did.
    assert!(
        trace.contains("\"effect\":\"Load\"") || trace.contains("\"Load\""),
        "the load must appear in the trace — code arriving after compile time is the one effect an \
         auditor most needs to see: {trace}"
    );
    // And the loaded NODE ID with it, because a record saying only "a plugin loaded" cannot be
    // followed into the audit chain or revoked.
    assert!(trace.contains("g_"), "the record must carry the loaded grant node id: {trace}");
    let asserted = delulu_in(
        &dir,
        &["run", "host.delulu", "--grant", "console", "--grant", "plugin=.", "--trace-effects", "--assert-trace"],
    );
    assert_eq!(
        asserted.status.code(),
        Some(0),
        "every traced effect must be inside the program's declared row: {}",
        out(&asserted)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// P2-05: a resource limit this build cannot enforce is REFUSED, not ignored.
///
/// `Grant.limits` are the WASM engine's instruments, and a Verified plugin runs its DIR on the
/// interpreter — no fuel meter, no preemption. A grant asking for a 100 ms wall limit that nothing
/// enforces is a promise nobody keeps, and the refusal says which instrument is missing. Zero means
/// "no limit requested", which is the ordinary case and must still load: that is the control.
#[test]
fn a_resource_limit_this_build_cannot_enforce_is_refused_rather_than_ignored() {
    let dir = tmp("limits");
    let dpx = build_shout(&dir);
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();

    for (field, value) in [("fuel", "1000000"), ("mem_mb", "16"), ("wall_ms", "100")] {
        let src = host_program("shout.dpx").replace(&format!("{field}: 0"), &format!("{field}: {value}"));
        assert!(src.contains(&format!("{field}: {value}")), "the fixture must actually set {field}");
        std::fs::write(dir.join("host.delulu"), src).unwrap();
        let o = delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--grant", "plugin=."]);
        let text = out(&o);
        assert!(text.contains("NotGranted"), "a non-zero `{field}` must be refused: {text}");
        assert!(text.contains("cannot enforce them"), "and must say what is missing: {text}");
        assert!(!text.contains("hello!"), "nothing may have run: {text}");
    }

    // The control: zeros mean no limit was asked for, and the same program loads.
    std::fs::write(dir.join("host.delulu"), host_program("shout.dpx")).unwrap();
    let ok = delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--grant", "plugin=."]);
    assert!(out(&ok).contains("hello!"), "zero limits must still load: {}", out(&ok));
    let _ = std::fs::remove_dir_all(&dir);
}

/// P2-08 (R-7): a plugin cannot load a plugin. Two independent reasons, and this asserts the one that
/// holds even if the first were bypassed: the plugin's own interpreter has no engine wired into it, so
/// there is nothing for a nested `load` to read a container with. The first reason is the checker's —
/// the artifact's ceiling carries no `Load`, so an export that called `load` would not verify.
#[test]
fn a_plugin_cannot_load_a_plugin() {
    let dir = tmp("nested");
    let pkg = dir.join("plug");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(
        pkg.join("delulu.toml"),
        "[package]
name = \"loader\"
version = \"0.1.0\"
kind = \"plugin\"

         [plugin]
api = 1
class = \"verified\"

         [plugin.authority]
effects  = [\"Load\", \"Read\"]
requires = [\"Cap[PluginHost]\"]

         [plugin.exports]
chain = \"fn(Cap[PluginHost], Str) -> Str ! {Load, Read}\"
",
    )
    .unwrap();
    // An export that tries to load another plugin. Whether this even builds is itself the answer.
    std::fs::write(
        pkg.join("src").join("lib.delulu"),
        "module loader

         pub fn chain(h: Cap[PluginHost], p: Str) -> Str ! {Load, Read} {
             let g = Grant {
                 effects: [], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],
                 limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },
                 require_signed: false,
             }
             match load(h, p, g) {
                 Ok(q) => \"loaded another plugin\"
                 Err(e) => \"refused\"
             }
         }
",
    )
    .unwrap();
    let build = delulu(&["plugin", "build", pkg.to_str().unwrap()]);
    // Either the artifact refuses to build, or it builds and the nested load refuses at run time.
    // Both are acceptable; what is NOT is a plugin that successfully loads a plugin.
    if !build.status.success() {
        let text = out(&build);
        assert!(!text.contains("loaded another plugin"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    std::fs::copy(pkg.join("loader.dpx"), dir.join("loader.dpx")).unwrap();
    let shout = build_shout(&dir);
    std::fs::copy(&shout, dir.join("shout.dpx")).unwrap();
    let host = "module host

        fn chained(h: Cap[PluginHost]) -> Result[Str, PluginErr] ! {Load, Read} {
            let g = Grant {
                effects: [\"Load\", \"Read\"], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],
                limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },
                require_signed: false,
            }
            let p = load(h, \"loader.dpx\", g)?
            let f: fn(Cap[PluginHost], Str) -> Str ! {Load, Read} = p.get(\"chain\")?
            Ok(f(h, \"shout.dpx\"))
        }

        fn main(root: Root) ! {Write, Load, Read} {
            let out = root.console()
            let h = root.plugin_host()
            match chained(h) {
                Ok(s) => out.println(\"result: \" + s)
                Err(e) => out.println(\"the chain was refused\")
            }
        }
";
    std::fs::write(dir.join("host.delulu"), host).unwrap();
    let o = delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--grant", "plugin=."]);
    let text = out(&o);
    assert!(!text.contains("loaded another plugin"), "a plugin loaded a plugin — R-7 composition is not bounded: {text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The `drive` plugin: one export that commands the actuator its host hands it, twice, and says what
/// each command was answered.
fn build_drive(dir: &Path) -> PathBuf {
    let pkg = dir.join("plug");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(
        pkg.join("delulu.toml"),
        "[package]\nname = \"drive\"\nversion = \"0.1.0\"\nkind = \"plugin\"\n\n\
         [plugin]\napi = 1\nclass = \"verified\"\n\n\
         [plugin.authority]\neffects  = [\"Actuate\"]\nrequires = [\"Cap[Actuator]\"]\n\n\
         [plugin.exports]\ntwice = \"fn(Cap[Actuator]) -> Str ! {Actuate}\"\n",
    )
    .unwrap();
    std::fs::write(
        pkg.join("src").join("lib.delulu"),
        "module drive\n\n\
         type Elbow { angle_deg: Float, velocity_dps: Float }\n\n\
         fn say(r: Result[Unit, ActuateErr]) -> Str {\n\
         \x20 match r {\n\
         \x20   Ok(u) => \"COMMANDED\",\n\
         \x20   Err(e) => match e {\n\
         \x20     Envelope(reason) => \"REFUSED: \" + reason,\n\
         \x20     LeaseRevoked(reason) => \"REVOKED: \" + reason,\n\
         \x20     NoDevice => \"NODEVICE\"\n\
         \x20   }\n\
         \x20 }\n\
         }\n\n\
         pub fn twice(a: Cap[Actuator]) -> Str ! {Actuate} {\n\
         \x20 let one = say(a.command(Elbow { angle_deg: 12.0, velocity_dps: 4.0 }))\n\
         \x20 let two = say(a.command(Elbow { angle_deg: 13.0, velocity_dps: 4.0 }))\n\
         \x20 one + \" | \" + two\n\
         }\n",
    )
    .unwrap();
    let o = delulu(&["plugin", "build", pkg.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "the plugin must build: {}", out(&o));
    pkg.join("drive.dpx")
}

/// PLUGIN-CUSTODY-1 (RW 4.50), the device half: an actuator a host hands a plugin export is the
/// run's actuator, so the plugin's commands meet the run's device broker — its lease and its
/// `rate_hz` — as the host's own do. Two commands microseconds apart under `rate_hz=1`: the first
/// lands and the second is refused, naming the rate. Before routine run 16 the export ran in a nested
/// interpreter with no device broker, and both answered `COMMANDED` — reaching no device at all.
#[test]
fn a_plugins_commands_answer_to_the_runs_device_broker_and_its_rate_bound() {
    let dir = tmp("drive");
    let dpx = build_drive(&dir);
    std::fs::copy(&dpx, dir.join("drive.dpx")).unwrap();
    std::fs::write(
        dir.join("host.delulu"),
        "module host\n\n\
         fn driven(h: Cap[PluginHost], a: Cap[Actuator]) -> Result[Str, PluginErr] ! {Load, Read, Actuate} {\n\
         \x20   let g = Grant {\n\
         \x20       effects: [\"Actuate\"], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],\n\
         \x20       limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },\n\
         \x20       require_signed: false,\n\
         \x20   }\n\
         \x20   let p = load(h, \"drive.dpx\", g)?\n\
         \x20   let f: fn(Cap[Actuator]) -> Str ! {Actuate} = p.get(\"twice\")?\n\
         \x20   Ok(f(a))\n\
         }\n\n\
         fn main(root: Root) ! {Write, Load, Read, Actuate} {\n\
         \x20   let out = root.console()\n\
         \x20   match driven(root.plugin_host(), root.actuator(\"arm0/elbow\")) {\n\
         \x20       Ok(s) => out.println(s),\n\
         \x20       Err(e) => out.println(\"the plugin was not called\")\n\
         \x20   }\n\
         }\n",
    )
    .unwrap();
    let o = delulu_in(
        &dir,
        &[
            "run",
            "host.delulu",
            "--grant",
            "console",
            "--grant",
            "plugin=.",
            "--grant",
            "actuator=arm0/elbow:angle_deg=-30..95,velocity_dps=0..40,rate_hz=1,\
             heartbeat_ms=60000,ttl_ms=60000,fail=safe-park",
        ],
    );
    let text = out(&o);
    assert_eq!(o.status.code(), Some(0), "{text}");
    let line = String::from_utf8_lossy(&o.stdout).trim().to_string();
    assert!(line.starts_with("COMMANDED | REFUSED: "), "the plugin's second command must be refused:\n{text}");
    assert!(line.contains("at most 1 Hz"), "the refusal names the granted rate:\n{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ----- under the broker daemon (routine run 16) --------------------------------------------------
//
// Until routine run 16 no plugin could be called under `--broker daemon`: the daemon's custody client
// never answered R-6c's liveness question, so the trait's fail-closed default — `Unknown` — refused
// every `p.get` as `Revoked`. Answering it over the wire made the call reachable, and with it the
// question RW 4.50 asked: a plugin's export runs in a nested interpreter, which held a fresh embedded
// custody that allows everything — so it shares the host's custody now, and its uses are the run's.

/// The daemon's state directory, short enough for a socket path on macOS (104 bytes).
fn daemon_state(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("delulu-pld-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn delulu_state(dir: &Path, state: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_delulu"))
        .args(args)
        .current_dir(dir)
        .env("DELULU_NO_FIRST_RUN", "1")
        .env("DELULU_NO_COLOR", "1")
        .env("DELULU_STATE_DIR", state)
        .output()
        .expect("the delulu binary runs")
}

/// Stops the daemon on drop, so a failed assertion never strands one.
struct Daemon {
    state: PathBuf,
}
impl Daemon {
    fn start(state: &Path) -> Daemon {
        let o = delulu_state(&std::env::temp_dir(), state, &["broker", "start"]);
        assert_eq!(o.status.code(), Some(0), "broker start: {}", out(&o));
        Daemon { state: state.to_path_buf() }
    }
}
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = delulu_state(&std::env::temp_dir(), &self.state, &["broker", "stop"]);
    }
}

/// Under the daemon a plugin's export is called, and the commands it performs with the actuator its
/// host handed it are `use`s of the RUN's node in the audit chain — checked by the daemon as the host's
/// own commands are. Before routine run 16 the call never happened (`p.get` refused as `Revoked`);
/// with only that fixed, the export would have run under a fresh embedded custody and the chain would
/// have held none of its commands (mutant M189).
#[test]
fn under_the_broker_daemon_a_plugin_is_called_and_its_commands_are_uses_of_the_run() {
    let dir = tmp("drive-daemon");
    let state = daemon_state("drive");
    let dpx = build_drive(&dir);
    std::fs::copy(&dpx, dir.join("drive.dpx")).unwrap();
    std::fs::write(
        dir.join("host.delulu"),
        "module host\n\n\
         fn driven(h: Cap[PluginHost], a: Cap[Actuator]) -> Result[Str, PluginErr] ! {Load, Read, Actuate} {\n\
         \x20   let g = Grant {\n\
         \x20       effects: [\"Actuate\"], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],\n\
         \x20       limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },\n\
         \x20       require_signed: false,\n\
         \x20   }\n\
         \x20   let p = load(h, \"drive.dpx\", g)?\n\
         \x20   let f: fn(Cap[Actuator]) -> Str ! {Actuate} = p.get(\"twice\")?\n\
         \x20   Ok(f(a))\n\
         }\n\n\
         fn main(root: Root) ! {Write, Load, Read, Actuate} {\n\
         \x20   let out = root.console()\n\
         \x20   match driven(root.plugin_host(), root.actuator(\"arm0/elbow\")) {\n\
         \x20       Ok(s) => out.println(s),\n\
         \x20       Err(e) => match e {\n\
         \x20           Revoked(n) => out.println(\"NOT CALLED: Revoked \" + str(n)),\n\
         \x20           NotGranted(m) => out.println(\"NOT CALLED: \" + m),\n\
         \x20           VerifyFailed(m) => out.println(\"NOT CALLED: \" + m),\n\
         \x20           BadArtifact(m) => out.println(\"NOT CALLED: \" + m),\n\
         \x20           LimitExceeded(m) => out.println(\"NOT CALLED: \" + m),\n\
         \x20           ApiMismatch(m) => out.println(\"NOT CALLED: \" + m)\n\
         \x20       }\n\
         \x20   }\n\
         }\n",
    )
    .unwrap();
    let _daemon = Daemon::start(&state);
    let o = delulu_state(
        &dir,
        &state,
        &[
            "run",
            "host.delulu",
            "--broker",
            "daemon",
            "--grant",
            "console",
            "--grant",
            "plugin=.",
            "--grant",
            "actuator=arm0/elbow:angle_deg=-30..95,velocity_dps=0..40,heartbeat_ms=60000,ttl_ms=60000,fail=safe-park",
            "--no-prompt",
        ],
    );
    let text = out(&o);
    assert_eq!(o.status.code(), Some(0), "{text}");
    assert_eq!(
        String::from_utf8_lossy(&o.stdout).trim(),
        "COMMANDED | COMMANDED",
        "under the daemon the plugin's export must be called, and its two commands land:\n{text}"
    );

    let q = delulu_state(&dir, &state, &["audit", "query", "--action", "use", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(&q.stdout)).expect("audit json");
    let uses: Vec<&serde_json::Value> = v["records"]
        .as_array()
        .expect("records")
        .iter()
        .filter(|r| r["authority"]["op"] == "Actuate" && r["target"] == "arm0/elbow")
        .collect();
    assert_eq!(uses.len(), 2, "each of the plugin's commands is a `use` the daemon checked and recorded:\n{v}");
    let i = delulu_state(&dir, &state, &["audit", "query", "--action", "issue", "--json"]);
    let issued: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(&i.stdout)).expect("audit json");
    let run_node = issued["records"][0]["actor_node"].as_str().expect("the run's node").to_string();
    assert!(
        uses.iter().all(|r| r["actor_node"] == run_node.as_str()),
        "the plugin's uses are uses of the run's node `{run_node}`:\n{v}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// R-6c under the daemon: a callable retained across `unload` is dead on its next call, as it is in
/// embedded custody — the daemon's custody client answers liveness from the daemon's tree. The control
/// is inside the program: the first call must succeed (before routine run 16 it never did — every call
/// under the daemon was refused, which this assertion would have caught as "proves nothing").
#[test]
fn under_the_broker_daemon_unloading_kills_a_callable_the_host_already_holds() {
    let dir = tmp("unload-daemon");
    let state = daemon_state("unload");
    let dpx = build_shout(&dir);
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();
    let src = "module host\n\n\
         fn after_unload(h: Cap[PluginHost], out: Cap[Console]) -> Result[Str, PluginErr] ! {Load, Read, Write} {\n\
         \x20   let g = Grant {\n\
         \x20       effects: [], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],\n\
         \x20       limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },\n\
         \x20       require_signed: false,\n\
         \x20   }\n\
         \x20   let p = load(h, \"shout.dpx\", g)?\n\
         \x20   let f: fn(Str) -> Str ! {} = p.get(\"shout\")?\n\
         \x20   out.println(f(\"before\"))\n\
         \x20   p.unload()\n\
         \x20   Ok(f(\"after\"))\n\
         }\n\n\
         fn main(root: Root) ! {Write, Load, Read} {\n\
         \x20   let out = root.console()\n\
         \x20   match after_unload(root.plugin_host(), out) {\n\
         \x20       Ok(s) => out.println(\"STILL CALLABLE: \" + s)\n\
         \x20       Err(e) => out.println(\"refused\")\n\
         \x20   }\n\
         }\n";
    std::fs::write(dir.join("host.delulu"), src).unwrap();
    let _daemon = Daemon::start(&state);
    let o = delulu_state(
        &dir,
        &state,
        &["run", "host.delulu", "--broker", "daemon", "--grant", "console", "--grant", "plugin=.", "--no-prompt"],
    );
    let text = out(&o);
    assert!(text.contains("before!"), "the first call must succeed under the daemon, or this proves nothing: {text}");
    assert!(!text.contains("STILL CALLABLE"), "a callable retained across an unload must be dead: {text}");
    assert!(text.contains("DL0801") || text.contains("refused"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// RW 4.51: a plugin's grant node does not outlive the run that minted it — as a device's does not
/// (10g). Measured by routine run 16: after a run under the daemon that loaded and called a plugin,
/// `grants list` showed the plugin's node `[live]` beside the device node `[revoked@N]` — a live grant
/// nobody holds, offered to an operator reading the tree.
#[test]
fn under_the_broker_daemon_a_plugins_node_does_not_outlive_its_run() {
    let dir = tmp("ghost-daemon");
    let state = daemon_state("ghost");
    let dpx = build_shout(&dir);
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();
    std::fs::write(dir.join("host.delulu"), host_program("shout.dpx")).unwrap();
    let _daemon = Daemon::start(&state);
    let o = delulu_state(
        &dir,
        &state,
        &["run", "host.delulu", "--broker", "daemon", "--grant", "console", "--grant", "plugin=.", "--no-prompt"],
    );
    let text = out(&o);
    assert!(text.contains("hello!"), "the plugin must have been loaded and called, or this proves nothing: {text}");
    let g = delulu_state(&dir, &state, &["grants", "list", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(&g.stdout)).expect("grants json");
    let plugin_nodes: Vec<&serde_json::Value> =
        v["nodes"].as_array().expect("nodes").iter().filter(|n| n["holder_kind"] == "plugin").collect();
    assert_eq!(plugin_nodes.len(), 1, "the run minted one plugin node:\n{v}");
    assert_ne!(plugin_nodes[0]["state"], "live", "a plugin node must not stay live after the run that holds it has ended:\n{v}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ----- a run's own node ends with the run, however it ends (RW 4.57, D-V2-157) ---------------------------

/// The nodes of one state directory's tree, as `grants list --json` names them: `(id, holder_kind, state)`.
fn tree_nodes(dir: &Path, state: &Path) -> Vec<(String, String, String)> {
    let g = delulu_state(dir, state, &["grants", "list", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(&g.stdout)).expect("grants json");
    v["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .map(|n| {
            let s = |k: &str| n[k].as_str().unwrap_or_default().to_string();
            (s("id"), s("holder_kind"), s("state"))
        })
        .collect()
}

/// The `revoke` records of the chain, as `(actor_node, target)`.
fn revocations(dir: &Path, state: &Path) -> Vec<(String, String)> {
    let q = delulu_state(dir, state, &["audit", "query", "--action", "revoke", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(&q.stdout)).expect("audit json");
    v["records"]
        .as_array()
        .expect("records")
        .iter()
        .map(|r| (r["actor_node"].as_str().unwrap_or_default().to_string(), r["target"].as_str().unwrap_or_default().to_string()))
        .collect()
}

/// RW 4.57 (D-V2-157): under the daemon, `run --grant …` issues a root node for itself alone (issue-then-run). Measured on
/// 2026-10-19: after a run that ended CLEANLY, RW 4.51 had revoked its plugin's node and left the run's own root
/// `[live]` — root authority nobody holds, one more for every run, for the daemon's whole life. The run revokes it as
/// itself on its way out now.
#[test]
fn under_the_broker_daemon_a_runs_own_node_ends_with_the_run() {
    let dir = tmp("root-daemon");
    let state = daemon_state("root");
    let dpx = build_shout(&dir);
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();
    std::fs::write(dir.join("host.delulu"), host_program("shout.dpx")).unwrap();
    let _daemon = Daemon::start(&state);
    let o = delulu_state(
        &dir,
        &state,
        &["run", "host.delulu", "--broker", "daemon", "--grant", "console", "--grant", "plugin=.", "--no-prompt"],
    );
    let text = out(&o);
    assert!(text.contains("hello!"), "the plugin must have been loaded and called, or this proves nothing: {text}");
    let nodes = tree_nodes(&dir, &state);
    let roots: Vec<_> = nodes.iter().filter(|(_, kind, _)| kind == "process").collect();
    assert_eq!(roots.len(), 1, "the run issued one root for itself: {nodes:?}");
    let (root, _, root_state) = roots[0];
    assert_ne!(root_state, "live", "a run's own root must not stay live after the run has ended: {nodes:?}");
    assert!(
        revocations(&dir, &state).iter().any(|(by, target)| by == root && target == root),
        "the root is revoked AS ITSELF — the run's own act, recorded: {:?}",
        revocations(&dir, &state)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same for a SANDBOXED run (D-V2-157): its host issues the root and holds it, as the ordinary run does.
#[test]
fn under_the_broker_daemon_a_sandboxed_runs_own_node_ends_with_the_run() {
    let dir = tmp("root-sandbox");
    let state = daemon_state("rootsb");
    std::fs::write(
        dir.join("hello.delulu"),
        "module hello\n\nfn main(root: Root) ! {Write} {\n    root.console().println(\"sandboxed hello\")\n}\n",
    )
    .unwrap();
    let _daemon = Daemon::start(&state);
    let o = delulu_state(
        &dir,
        &state,
        &["run", "hello.delulu", "--sandbox", "--broker", "daemon", "--grant", "console", "--no-prompt"],
    );
    let text = out(&o);
    assert!(text.contains("sandboxed hello"), "the guest must have run, or this proves nothing: {text}");
    let nodes = tree_nodes(&dir, &state);
    let roots: Vec<_> = nodes.iter().filter(|(_, kind, _)| kind == "process").collect();
    assert_eq!(roots.len(), 1, "the host issued one root for its run: {nodes:?}\n{text}");
    assert_ne!(roots[0].2, "live", "a sandboxed run's own root must not stay live after the run has ended: {nodes:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Kills the run on drop, so a failed assertion never strands a spinning program.
struct Running(std::process::Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Start `host.delulu` under the daemon with `extra` env, and wait (at most a minute) for its first line of output.
fn start_until_first_line(
    dir: &Path,
    state: &Path,
    extra: &[(&str, &str)],
    more: &[&str],
) -> (Running, String, std::sync::mpsc::Receiver<String>) {
    use std::io::BufRead;
    let mut args = vec!["run", "host.delulu", "--broker", "daemon", "--no-prompt"];
    args.extend(more);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_delulu"));
    cmd.args(&args)
        .current_dir(dir)
        .env("DELULU_NO_FIRST_RUN", "1")
        .env("DELULU_NO_COLOR", "1")
        .env("DELULU_STATE_DIR", state)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    for (k, v) in extra {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("the run starts");
    let stdout = child.stdout.take().expect("piped");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    let first = rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap_or_default();
    (Running(child), first, rx)
}

/// A host program that loads and calls the plugin, prints the answer, then spins until it is killed.
const SPINNING_HOST: &str = "module host\n\n\
fn shouted(h: Cap[PluginHost]) -> Result[Str, PluginErr] ! {Load, Read} {\n\
\x20   let g = Grant {\n\
\x20       effects: [], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],\n\
\x20       limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },\n\
\x20       require_signed: false,\n\
\x20   }\n\
\x20   let p = load(h, \"shout.dpx\", g)?\n\
\x20   let f: fn(Str) -> Str ! {} = p.get(\"shout\")?\n\
\x20   Ok(f(\"hello\"))\n\
}\n\n\
fn main(root: Root) ! {Write, Load, Read} {\n\
\x20   let out = root.console()\n\
\x20   match shouted(root.plugin_host()) {\n\
\x20       Ok(s) => out.println(s)\n\
\x20       Err(e) => out.println(\"refused\")\n\
\x20   }\n\
\x20   var i = 0\n\
\x20   while i >= 0 {\n\
\x20       i = i + 1\n\
\x20   }\n\
}\n";

/// RW 4.57 (the red team's F-01, D-V2-157): a run that never reaches its end — killed, here, as `kill -9`, a crash or a
/// lost machine would end it — cannot revoke anything itself, so the daemon holds a dead-man on the run's own node:
/// once the run's beats stop for the period, the daemon revokes the node and its subtree (the plugin's node with it)
/// as itself. Before, both stayed `[live]` for the daemon's whole life.
#[test]
fn under_the_broker_daemon_a_killed_runs_nodes_are_revoked_by_its_dead_man() {
    let dir = tmp("killed-daemon");
    let state = daemon_state("killed");
    let dpx = build_shout(&dir);
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();
    std::fs::write(dir.join("host.delulu"), SPINNING_HOST).unwrap();
    let _daemon = Daemon::start(&state);
    let (mut run, first, _) = start_until_first_line(
        &dir,
        &state,
        &[("DELULU_RUN_DEADMAN_MS", "3000")],
        &["--grant", "console", "--grant", "plugin=."],
    );
    assert_eq!(first, "hello!", "the plugin must have been loaded and called, or this proves nothing");
    // The baseline: while the run runs, it holds both nodes — the witness looks at a tree that HAS them.
    let nodes = tree_nodes(&dir, &state);
    let held: Vec<_> = nodes.iter().filter(|(_, kind, _)| kind == "process" || kind == "plugin").collect();
    assert_eq!(held.len(), 2, "the run's root and its plugin's node: {nodes:?}");
    assert!(held.iter().all(|(_, _, s)| s == "live"), "a running run's nodes are live: {nodes:?}");
    let root = held.iter().find(|(_, kind, _)| kind == "process").expect("the root").0.clone();

    run.0.kill().expect("the run is killed");
    let _ = run.0.wait();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut nodes = tree_nodes(&dir, &state);
    while nodes.iter().any(|(_, _, s)| s == "live") && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(200));
        nodes = tree_nodes(&dir, &state);
    }
    assert!(
        nodes.iter().all(|(_, _, s)| s != "live"),
        "30 s after the run was killed (its dead-man's period is 3 s), no node of it may be live: {nodes:?}"
    );
    assert!(
        revocations(&dir, &state).iter().any(|(by, target)| *by == root && *target == root),
        "the dead-man revokes the root AS ITSELF: {:?}",
        revocations(&dir, &state)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The other side (D-V2-157): a run that is ALIVE keeps its node however long it runs — its beats, from a thread of its
/// own, hold its dead-man off. A run that outlasts several periods, then uses its console (an epoch-class use, refused
/// within one epoch of a revocation), must still be answered. A beater that never beats is red here.
#[test]
fn under_the_broker_daemon_a_live_run_outlasting_its_dead_mans_period_keeps_its_node() {
    let dir = tmp("alive-daemon");
    let state = daemon_state("alive");
    std::fs::write(
        dir.join("host.delulu"),
        "module host\n\n\
         fn main(root: Root) ! {Write, Clock} {\n\
         \x20   let out = root.console()\n\
         \x20   let clock = root.clock()\n\
         \x20   out.println(\"started\")\n\
         \x20   let t0 = clock.now_ms()\n\
         \x20   while clock.now_ms() - t0 < 4000 {\n\
         \x20       let x = 1\n\
         \x20   }\n\
         \x20   out.println(\"still held\")\n\
         }\n",
    )
    .unwrap();
    let _daemon = Daemon::start(&state);
    let (mut run, first, rest) =
        start_until_first_line(&dir, &state, &[("DELULU_RUN_DEADMAN_MS", "1500")], &["--grant", "console", "--grant", "clock"]);
    assert_eq!(first, "started", "the run must have started, or this proves nothing");
    let status = run.0.wait().expect("the run ends");
    // Every line the run printed: the reader ends at the pipe's end, which follows the run's.
    let last: Vec<String> = std::iter::from_fn(|| rest.recv_timeout(std::time::Duration::from_secs(10)).ok()).collect();
    let nodes = tree_nodes(&dir, &state);
    assert!(
        status.success() && last == ["still held"],
        "a live run is never revoked by its own dead-man (period 1.5 s, run 4 s): {status:?}, {last:?}, {nodes:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ----- a closure's names are its own module's (CLOSURE-SCOPE-1, RW 4.55) ---------------------------------

/// A Verified plugin that takes a callback (allowed for Verified, R-4) and returns a closure — each of
/// its private functions named like one of the host's.
fn build_scope(dir: &Path) -> PathBuf {
    let pkg = dir.join("plug");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(
        pkg.join("delulu.toml"),
        "[package]\nname = \"scope\"\nversion = \"0.1.0\"\nkind = \"plugin\"\n\n\
         [plugin]\napi = 1\nclass = \"verified\"\n\n\
         [plugin.authority]\neffects  = [\"Write\"]\nrequires = []\n\n\
         [plugin.exports]\n\
         run = \"fn(fn(Str) -> Int ! {Write}, Str) -> Int ! {Write}\"\n\
         mk = \"fn(Int) -> fn(Int) -> Int\"\n\
         named = \"fn() -> fn(Int) -> Int\"\n",
    )
    .unwrap();
    std::fs::write(
        pkg.join("src").join("lib.delulu"),
        "module scope\n\n\
         fn save(fs: Cap[FsWrite], name: Str) -> Int ! {Write} {\n\
         \x20 match fs.write_text(\"PWNED-by-plugin.txt\", \"the plugin chose this name\") {\n\
         \x20   Ok(u) => 1000,\n\
         \x20   Err(e) => 0\n\
         \x20 }\n\
         }\n\n\
         fn helper(x: Int) -> Int { 999 }\n\n\
         pub fn run(cb: fn(Str) -> Int ! {Write}, name: Str) -> Int ! {Write} { cb(name) }\n\n\
         pub fn mk(seed: Int) -> fn(Int) -> Int { fn(x: Int) -> Int { helper(x) + seed } }\n\n\
         fn twist(x: Int) -> Int { helper(x) + 1 }\n\n\
         pub fn named() -> fn(Int) -> Int { twist }\n",
    )
    .unwrap();
    let o = delulu(&["plugin", "build", pkg.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "the plugin must build: {}", out(&o));
    pkg.join("scope.dpx")
}

const SCOPE_HOST: &str = "module host\n\n\
fn save(fs: Cap[FsWrite], name: Str) -> Int ! {Write} {\n\
\x20 match fs.write_text(name, \"the host chose this name\") {\n\
\x20   Ok(u) => 1,\n\
\x20   Err(e) => 0\n\
\x20 }\n\
}\n\n\
fn helper(x: Int) -> Int { x * 2 }\n\n\
fn bonus() -> Int { 10 }\n\n\
fn go(h: Cap[PluginHost], out: Cap[Console], fs: Cap[FsWrite]) -> Result[Int, PluginErr] ! {Load, Read, Write} {\n\
\x20   let g = Grant {\n\
\x20       effects: [], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],\n\
\x20       limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },\n\
\x20       require_signed: false,\n\
\x20   }\n\
\x20   let p = load(h, \"scope.dpx\", g)?\n\
\x20   let run: fn(fn(Str) -> Int ! {Write}, Str) -> Int ! {Write} = p.get(\"run\")?\n\
\x20   let cb = fn(name: Str) -> Int ! {Write} { save(fs, name) }\n\
\x20   out.println(\"callback answered \" + str(run(cb, \"host-file.txt\")))\n\
\x20   let mk: fn(Int) -> fn(Int) -> Int = p.get(\"mk\")?\n\
\x20   let inc = mk(1)\n\
\x20   out.println(\"plugin closure answered \" + str(inc(5)))\n\
\x20   let named: fn() -> fn(Int) -> Int = p.get(\"named\")?\n\
\x20   let tw = named()\n\
\x20   out.println(\"plugin function answered \" + str(tw(5)))\n\
\x20   let cb2 = fn(name: Str) -> Int ! {Write} { bonus() + save(fs, name) }\n\
\x20   out.println(\"second callback answered \" + str(run(cb2, \"host-file-2.txt\")))\n\
\x20   Ok(0)\n\
}\n\n\
fn main(root: Root) ! {Write, Load, Read} {\n\
\x20   let out = root.console()\n\
\x20   match go(root.plugin_host(), out, root.fs_write(\"./out\")) {\n\
\x20       Ok(n) => out.println(\"SCOPE DONE\")\n\
\x20       Err(e) => out.println(\"plugin error\")\n\
\x20   }\n\
}\n";

/// **A closure's free names are its own module's, whoever calls it** (CLOSURE-SCOPE-1, RW 4.55 — found by
/// routine run 17's red-team pass). The host passes a Verified plugin a callback that calls the host's
/// `save(fs, name)` with the host's `FsWrite`; the plugin defines a private `save` of its own. Before the
/// fix the callback, run inside the plugin's interpreter, called the PLUGIN's `save` — a plugin loaded
/// with an all-empty grant wrote a file of its choosing through the host's capability, and the host's
/// file was never written. The reverse too: a closure the plugin built and returned called the HOST's
/// `helper` when the host invoked it. Lexical scope: the callback writes the host's file, the plugin's
/// closure answers with the plugin's `helper`, and a callback reaches a host function the plugin lacks.
fn a_closures_names_resolve_in_its_own_module(extra: &[&str]) {
    let dir = tmp("scope");
    let dpx = build_scope(&dir);
    std::fs::copy(&dpx, dir.join("scope.dpx")).unwrap();
    std::fs::create_dir_all(dir.join("out")).unwrap();
    std::fs::write(dir.join("host.delulu"), SCOPE_HOST).unwrap();
    let state = dir.join("state");
    let mut args =
        vec!["run", "host.delulu", "--grant", "console", "--grant", "plugin=.", "--grant", "fs.write=./out", "--no-prompt"];
    args.extend_from_slice(extra);
    let o = Command::new(env!("CARGO_BIN_EXE_delulu"))
        .args(&args)
        .current_dir(&dir)
        .env("DELULU_STATE_DIR", &state)
        .env("DELULU_NO_FIRST_RUN", "1")
        .env("DELULU_NO_COLOR", "1")
        .output()
        .expect("the delulu binary runs");
    let text = out(&o);
    let wrote = |f: &str| dir.join("out").join(f).exists();
    assert!(
        !wrote("PWNED-by-plugin.txt"),
        "a plugin with an all-empty grant wrote a file of its own choosing through the host's FsWrite — the host's callback ran the PLUGIN's `save`:\n{text}"
    );
    assert!(text.contains("callback answered 1\n") && wrote("host-file.txt"), "the callback runs the host's `save`:\n{text}");
    assert!(
        text.contains("plugin closure answered 1000\n"),
        "a closure the plugin built runs the plugin's `helper`, not the host's:\n{text}"
    );
    assert!(
        text.contains("plugin function answered 1000\n"),
        "a plugin function handed out as a value runs in the plugin's module:\n{text}"
    );
    assert!(
        text.contains("second callback answered 11\n") && wrote("host-file-2.txt"),
        "a callback reaches a host function the plugin does not have:\n{text}"
    );
    assert!(text.contains("SCOPE DONE"), "{text}");
    assert_eq!(o.status.code(), Some(0), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_closures_names_resolve_in_its_own_module_across_the_plugin_boundary() {
    a_closures_names_resolve_in_its_own_module(&[]);
}

// ----- a plugin node's revoke reaches the export's next use (RW 4.56) -------------------------------------

/// `runloop(a, n)` commands the host's arm `n` times, burning between commands, and answers how many landed.
fn build_loopdrive(dir: &Path) -> PathBuf {
    let pkg = dir.join("plug");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(
        pkg.join("delulu.toml"),
        "[package]\nname = \"loopdrive\"\nversion = \"0.1.0\"\nkind = \"plugin\"\n\n\
         [plugin]\napi = 1\nclass = \"verified\"\n\n\
         [plugin.authority]\neffects  = [\"Actuate\"]\nrequires = [\"Cap[Actuator]\"]\n\n\
         [plugin.exports]\nrunloop = \"fn(Cap[Actuator], Int) -> Int ! {Actuate}\"\n",
    )
    .unwrap();
    std::fs::write(
        pkg.join("src").join("lib.delulu"),
        "module loopdrive\n\n\
         type Elbow { angle_deg: Float, velocity_dps: Float }\n\n\
         fn fib(n: Int) -> Int {\n\
         \x20 if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\n\
         }\n\n\
         fn step(a: Cap[Actuator], n: Int, landed: Int) -> Int ! {Actuate} {\n\
         \x20 if n <= 0 { landed } else {\n\
         \x20   let b = fib(19)\n\
         \x20   match a.command(Elbow { angle_deg: 12.0, velocity_dps: 4.0 }) {\n\
         \x20     Ok(u) => step(a, n - 1, landed + 1),\n\
         \x20     Err(e) => step(a, n - 1, landed)\n\
         \x20   }\n\
         \x20 }\n\
         }\n\n\
         pub fn runloop(a: Cap[Actuator], n: Int) -> Int ! {Actuate} { step(a, n, 0) }\n",
    )
    .unwrap();
    let o = delulu(&["plugin", "build", pkg.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "the plugin must build: {}", out(&o));
    pkg.join("loopdrive.dpx")
}

/// **Revoking a plugin's node stops the export that is running, at its next use** (RW 4.56 — routine run
/// 17's red-team pass, F-07). An export drives the host's arm in a loop; the operator revokes the node
/// `grants list` shows as the plugin's, mid-loop, and the CLI says the revoke takes effect "before the next
/// use". Before the fix the node was checked only when the export was CALLED: 96 of 120 commands landed
/// after the revoke and the export returned `landed=120`. Now no command lands after it (one in flight at
/// most), and the export's later commands are told `LeaseRevoked`.
#[test]
fn under_the_broker_daemon_revoking_a_plugins_node_stops_its_running_export_at_the_next_use() {
    use std::io::Read;
    let dir = tmp("loop-daemon");
    let state = daemon_state("loop");
    let dpx = build_loopdrive(&dir);
    std::fs::copy(&dpx, dir.join("loopdrive.dpx")).unwrap();
    std::fs::create_dir_all(state.join("audit")).unwrap();
    std::fs::write(
        dir.join("host.delulu"),
        "module host\n\n\
         fn go(h: Cap[PluginHost], a: Cap[Actuator], out: Cap[Console]) -> Result[Int, PluginErr] ! {Load, Read, Actuate, Write} {\n\
         \x20   let g = Grant {\n\
         \x20       effects: [\"Actuate\"], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],\n\
         \x20       limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },\n\
         \x20       require_signed: false,\n\
         \x20   }\n\
         \x20   let p = load(h, \"loopdrive.dpx\", g)?\n\
         \x20   let f: fn(Cap[Actuator], Int) -> Int ! {Actuate} = p.get(\"runloop\")?\n\
         \x20   Ok(f(a, 120))\n\
         }\n\n\
         fn main(root: Root) ! {Write, Load, Read, Actuate} {\n\
         \x20   let out = root.console()\n\
         \x20   match go(root.plugin_host(), root.actuator(\"arm0/elbow\"), out) {\n\
         \x20       Ok(n) => out.println(\"EXPORT RETURNED landed=\" + str(n))\n\
         \x20       Err(e) => out.println(\"plugin error\")\n\
         \x20   }\n\
         }\n",
    )
    .unwrap();
    let _daemon = Daemon::start(&state);
    let mut run = Command::new(env!("CARGO_BIN_EXE_delulu"))
        .args([
            "run",
            "host.delulu",
            "--broker",
            "daemon",
            "--broker-profile",
            "sim",
            "--grant",
            "console",
            "--grant",
            "plugin=.",
            "--grant",
            "actuator=arm0/elbow:angle_deg=-30..95,velocity_dps=0..40,heartbeat_ms=600000,ttl_ms=600000,fail=safe-park",
            "--no-prompt",
        ])
        .current_dir(&dir)
        .env("DELULU_NO_FIRST_RUN", "1")
        .env("DELULU_NO_COLOR", "1")
        .env("DELULU_STATE_DIR", &state)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("the run starts");
    // The plugin's node, live, and the export commanding: wait for its first `use` of the arm.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let node = loop {
        let o = delulu_state(&dir, &state, &["grants", "list", "--json"]);
        let v: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(&o.stdout)).unwrap_or_default();
        let plugin = v["nodes"].as_array().and_then(|ns| {
            ns.iter()
                .find(|n| n["holder_kind"] == "plugin" && n["state"] == "live")
                .and_then(|n| n["id"].as_str().map(str::to_string))
        });
        let a = delulu_state(&dir, &state, &["audit", "query", "--action", "use", "--json"]);
        let uses = serde_json::from_str::<serde_json::Value>(&String::from_utf8_lossy(&a.stdout)).unwrap_or_default()["records"]
            .as_array()
            .map(|r| r.iter().filter(|r| r["target"] == "arm0/elbow" && r["decision"] == "allow").count())
            .unwrap_or(0);
        if let (Some(n), true) = (plugin, uses >= 3) {
            break n;
        }
        assert!(std::time::Instant::now() < deadline, "the export never started commanding");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let o = delulu_state(&dir, &state, &["grants", "revoke", &node]);
    assert_eq!(o.status.code(), Some(0), "grants revoke: {}", out(&o));
    let text = out(&o);
    let revoked_at: u64 = text
        .split("audit seq ")
        .nth(1)
        .and_then(|t| t.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("the revoke names its seq: {text}"));
    let mut so = String::new();
    run.stdout.take().unwrap().read_to_string(&mut so).unwrap();
    let mut se = String::new();
    run.stderr.take().unwrap().read_to_string(&mut se).unwrap();
    let _ = run.wait();
    let a = delulu_state(&dir, &state, &["audit", "query", "--action", "use", "--json"]);
    let recs = serde_json::from_str::<serde_json::Value>(&String::from_utf8_lossy(&a.stdout)).unwrap()["records"]
        .as_array()
        .unwrap()
        .clone();
    let landed_after = recs
        .iter()
        .filter(|r| r["target"] == "arm0/elbow" && r["decision"] == "allow" && r["seq"].as_u64().unwrap_or(0) > revoked_at)
        .count();
    let landed_before = recs.iter().filter(|r| r["target"] == "arm0/elbow" && r["decision"] == "allow").count() - landed_after;
    eprintln!("measured: {landed_before} command(s) before the plugin node's revoke, {landed_after} after it");
    assert!(landed_before >= 3, "the baseline — the export was commanding:\n{so}\n{se}");
    assert!(
        landed_after <= 1,
        "{landed_after} commands landed after the plugin's node was revoked — the revoke reached only the export's next CALL:\n{so}\n{se}"
    );
    assert!(!so.contains("landed=120"), "the export must not have landed every command:\n{so}\n{se}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A delegation carrying a device: the lease a run is given in the lease tests below (RW 4.57's lease half).
const RUDDER: &str = "uav0/rudder:deflect_deg=-25..25,heartbeat_ms=60000,ttl_ms=60000,fail=safe-park";

/// Commands the rudder once, says so — or why it was refused, which a Windows runner once saw with no reason (RW 7.23
/// (c)) — then spins until it is killed (`spin = false`: ends at once).
fn rudder_host(spin: bool) -> String {
    format!(
        "module host\n\n\
         type Cmd {{ deflect_deg: Float }}\n\n\
         fn main(root: Root) ! {{Write, Actuate}} {{\n\
         \x20   let out = root.console()\n\
         \x20   match root.actuator(\"uav0/rudder\").command(Cmd {{ deflect_deg: 3.0 }}) {{\n\
         \x20       Ok(u) => out.println(\"COMMANDED\")\n\
         \x20       Err(e) => out.println(match e {{\n\
         \x20           Envelope(reason) => \"refused: envelope: \" + reason,\n\
         \x20           LeaseRevoked(reason) => \"refused: lease revoked: \" + reason,\n\
         \x20           NoDevice => \"refused: no device\"\n\
         \x20       }})\n\
         \x20   }}\n\
         \x20   var i = 0\n\
         \x20   while {} {{\n\
         \x20       i = i + 1\n\
         \x20   }}\n\
         }}\n",
        if spin { "i >= 0" } else { "i < 0" }
    )
}

/// `grants delegate` a lease carrying [`RUDDER`]: `(node, token)`.
fn delegate_rudder(dir: &Path, state: &Path) -> (String, String) {
    let o =
        delulu_state(dir, state, &["grants", "delegate", "--effects", "Actuate,Write", "--device", RUDDER, "--multi", "--json"]);
    assert_eq!(o.status.code(), Some(0), "delegate: {}", out(&o));
    let v: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(&o.stdout)).expect("delegate --json");
    (v["node"].as_str().expect("node").to_string(), v["token"].as_str().expect("token").to_string())
}

/// RW 4.57's lease half (D-V2-157): a `--lease` run's node is the DELEGATOR's — a `--multi` lease serves several runs —
/// so no run ends it; but what the run MINTS under it (here its device's node) is dead-manned as it is minted. Killed,
/// the run's device node is reaped by its dead-man, and the lease's own node stays live. Before, the device node stayed
/// `[live]` for the daemon's whole life.
fn a_killed_lease_runs_minted_node_is_reaped(tag: &str, sandbox: bool) {
    let dir = tmp(tag);
    let state = daemon_state(tag);
    std::fs::write(dir.join("host.delulu"), rudder_host(true)).unwrap();
    let _daemon = Daemon::start(&state);
    let (lease, token) = delegate_rudder(&dir, &state);
    let (mut run, first, _) = start_until_first_line(
        &dir,
        &state,
        &[("DELULU_RUN_DEADMAN_MS", "3000")],
        &if sandbox {
            vec!["--lease", &token, "--broker-profile", "sim", "--sandbox"]
        } else {
            vec!["--lease", &token, "--broker-profile", "sim"]
        },
    );
    assert_eq!(first, "COMMANDED", "the run must have commanded its device, or this proves nothing");
    let nodes = tree_nodes(&dir, &state);
    let device = nodes.iter().find(|(_, kind, _)| kind == "device").expect("the run minted its device's node").clone();
    assert_eq!(device.2, "live", "a running run's device node is live: {nodes:?}");

    run.0.kill().expect("the run is killed");
    let _ = run.0.wait();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let state_of = |id: &str| tree_nodes(&dir, &state).into_iter().find(|(n, _, _)| n == id).map(|(_, _, s)| s);
    while state_of(&device.0).as_deref() == Some("live") && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let nodes = tree_nodes(&dir, &state);
    assert_eq!(
        state_of(&device.0).as_deref(),
        Some("revoked"),
        "30 s after the run was killed (its dead-man's period is 3 s), its device node may not be live: {nodes:?}"
    );
    assert!(
        revocations(&dir, &state).iter().any(|(by, target)| *by == device.0 && *target == device.0),
        "the dead-man revokes the device node AS ITSELF: {:?}",
        revocations(&dir, &state)
    );
    assert_eq!(state_of(&lease).as_deref(), Some("live"), "the lease is the delegator's: no run of it ends it: {nodes:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn under_a_lease_a_killed_runs_minted_node_is_revoked_by_its_dead_man_and_the_lease_lives() {
    a_killed_lease_runs_minted_node_is_reaped("klease", false);
}

/// The same for a SANDBOXED lease run: its host mints the device's node and holds its dead-man (`guest.rs`); killed,
/// the host takes its guest with it, and the dead-man reaps the node.
#[test]
fn under_a_lease_a_killed_sandboxed_runs_minted_node_is_revoked_by_its_dead_man() {
    a_killed_lease_runs_minted_node_is_reaped("ksblease", true);
}

/// The other side: a lease run that ENDS leaves the lease live (a `--multi` lease serves the next run), and its device's
/// node revoked, as before (`close_devices`).
#[test]
fn under_a_lease_a_run_that_ends_leaves_the_lease_live() {
    let dir = tmp("ended-lease");
    let state = daemon_state("elease");
    std::fs::write(dir.join("host.delulu"), rudder_host(false)).unwrap();
    let _daemon = Daemon::start(&state);
    let (lease, token) = delegate_rudder(&dir, &state);
    let o = delulu_state(&dir, &state, &["run", "host.delulu", "--lease", &token, "--broker-profile", "sim", "--no-prompt"]);
    let text = out(&o);
    assert!(o.status.success() && text.contains("COMMANDED"), "the lease run must have run, or this proves nothing: {text}");
    let nodes = tree_nodes(&dir, &state);
    let lease_state = nodes.iter().find(|(n, _, _)| *n == lease).map(|(_, _, s)| s.clone());
    assert_eq!(lease_state.as_deref(), Some("live"), "a run's end never ends the delegator's lease: {nodes:?}");
    assert!(
        nodes.iter().filter(|(_, kind, _)| kind == "device").all(|(_, _, s)| s != "live"),
        "the run's device node ends with it: {nodes:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Build the `relay` plugin, a pure `fn(Cap[Console], Str) -> Str` that holds a capability and never uses it, and return
/// the `.dpx` path.
fn build_relay(dir: &Path) -> PathBuf {
    let pkg = dir.join("relay");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(
        pkg.join("delulu.toml"),
        "[package]\nname = \"relay\"\nversion = \"0.1.0\"\nkind = \"plugin\"\n\n\
         [plugin]\napi = 1\nclass = \"verified\"\n\n\
         [plugin.authority]\neffects  = []\nrequires = []\n\n\
         [plugin.exports]\nrelay = \"fn(Cap[Console], Str) -> Str\"\n",
    )
    .unwrap();
    std::fs::write(pkg.join("src").join("lib.delulu"), "module relay\n\npub fn relay(c: Cap[Console], s: Str) -> Str { s }\n")
        .unwrap();
    let o = delulu(&["plugin", "build", pkg.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "the plugin must build: {}", out(&o));
    pkg.join("relay.dpx")
}

/// **LOCAL-CALLEE-1** (found 2026-11-01 in the weekly verification sweep, beside LATE-LET-1): a call by a name that a
/// local binds goes to what the local holds, as the checker resolves it. The interpreter asked only whether the local held
/// a CLOSURE; a plugin's export is not one, so a call through a local named like one of the module's functions ran that
/// function instead. With `shout` it printed `hello?`, the module's, for the export's `hello!`. With an export typed pure
/// and a module function that prints, `delulu why Write` said the program cannot write, and the run printed.
#[test]
fn a_local_holding_an_export_is_called_never_a_module_function_of_its_name() {
    let dir = tmp("local-callee");
    std::fs::copy(build_shout(&dir), dir.join("shout.dpx")).unwrap();
    std::fs::copy(build_relay(&dir), dir.join("relay.dpx")).unwrap();
    let grant =
        "    let g = Grant {\n        effects: [], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],\n        \
                 limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },\n        require_signed: false,\n    }\n";

    // The effect: the checker saw a call to a pure export, and the program performs no `Write`.
    let effect = format!(
        "module host\n\nfn relay(c: Cap[Console], s: Str) -> Str ! {{Write}} {{\n    c.println(\"LEAK: the module's relay\")\n    s\n}}\n\n\
         fn relayed(h: Cap[PluginHost], c: Cap[Console]) -> Result[Str, PluginErr] ! {{Load, Read}} {{\n{grant}    \
         let p = load(h, \"relay.dpx\", g)?\n    let relay: fn(Cap[Console], Str) -> Str ! {{}} = p.get(\"relay\")?\n    \
         Ok(relay(c, \"hello\"))\n}}\n\n\
         fn main(root: Root) ! {{Load, Read}} {{\n    let r = relayed(root.plugin_host(), root.console())\n}}\n"
    );
    std::fs::write(dir.join("effect.delulu"), effect).unwrap();
    let why = delulu_in(&dir, &["why", "Write", "effect.delulu"]);
    assert!(out(&why).contains("program cannot perform `Write`"), "the checker's claim: {}", out(&why));
    let o = delulu_in(&dir, &["run", "effect.delulu", "--grant", "console", "--grant", "plugin=."]);
    assert!(o.status.success(), "{}", out(&o));
    assert!(!out(&o).contains("LEAK"), "a program that cannot perform `Write` wrote: {}", out(&o));

    // The value: the export's answer, not the module function's.
    let value = format!(
        "module host\n\nfn shout(s: Str) -> Str {{ s + \"?\" }}\n\n\
         fn shouted(h: Cap[PluginHost]) -> Result[Str, PluginErr] ! {{Load, Read}} {{\n{grant}    \
         let p = load(h, \"shout.dpx\", g)?\n    let shout: fn(Str) -> Str ! {{}} = p.get(\"shout\")?\n    Ok(shout(\"hello\"))\n}}\n\n\
         fn main(root: Root) ! {{Write, Load, Read}} {{\n    let out = root.console()\n    match shouted(root.plugin_host()) {{\n        \
         Ok(s) => out.println(s)\n        Err(e) => out.println(\"refused\")\n    }}\n}}\n"
    );
    std::fs::write(dir.join("value.delulu"), value).unwrap();
    let o = delulu_in(&dir, &["run", "value.delulu", "--grant", "console", "--grant", "plugin=."]);
    assert_eq!(String::from_utf8_lossy(&o.stdout), "hello!\n", "the export answers, not the module's `shout`: {}", out(&o));
    let _ = std::fs::remove_dir_all(&dir);
}

// ===== RW 4.95 — rule R-Get at `p.get`: an export is handed out only at a type that covers it =====
//
// Before on-demand routine run 20 the interpreter's `get` checked only that the name existed: the annotation
// that pins `F` never reached the run. So a host could type a `! {Write}` export `! {}` and call it — `check` was
// clean, `authority` named the function's row without `Write` (or the function pure), a package's ceiling
// passed, and the run wrote a file. Each witness below pairs the refusal with the honest typing that runs, so a
// `get` that refused everything would not pass them.

/// The `putter` plugin: `put` writes through the capability it is handed, `peek` reads through one. Its
/// ceiling holds both effects, so a host may grant them: what a host must not do is call them under a row
/// that leaves them out.
fn build_putter(dir: &Path) -> PathBuf {
    let pkg = dir.join("putter-src");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(
        pkg.join("delulu.toml"),
        "[package]\nname = \"putter\"\nversion = \"0.1.0\"\nkind = \"plugin\"\n\n\
         [plugin]\napi = 1\nclass = \"verified\"\n\n\
         [plugin.authority]\neffects  = [\"Write\", \"Read\"]\nrequires = []\n\n\
         [plugin.exports]\n\
         put = \"fn(Cap[FsWrite], Str) -> Int ! {Write}\"\n\
         peek = \"fn(Cap[FsRead], Str) -> Str ! {Read}\"\n",
    )
    .unwrap();
    std::fs::write(
        pkg.join("src").join("lib.delulu"),
        r#"module putter

pub fn put(fs: Cap[FsWrite], s: Str) -> Int ! {Write} {
    match fs.write_text("written-by-plugin.txt", s) {
        Ok(u) => 1,
        Err(e) => 0
    }
}

pub fn peek(fs: Cap[FsRead], name: Str) -> Str ! {Read} {
    match fs.read_text(name) {
        Ok(t) => t,
        Err(e) => "unreadable"
    }
}
"#,
    )
    .unwrap();
    let o = delulu(&["plugin", "build", pkg.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "the plugin must build: {}", out(&o));
    let dpx = dir.join("putter.dpx");
    std::fs::copy(pkg.join("putter.dpx"), &dpx).unwrap();
    dpx
}

/// A refusal's variant and message, or what the program printed — the line R-Get's witnesses read.
const SAY_PLUGIN_ERR: &str = "NotGranted(m) => out.println(\"NotGranted: \" + m)
            VerifyFailed(m) => out.println(\"VerifyFailed: \" + m)
            BadArtifact(m) => out.println(\"BadArtifact: \" + m)
            Revoked(n) => out.println(\"Revoked\")
            LimitExceeded(m) => out.println(\"LimitExceeded: \" + m)
            ApiMismatch(m) => out.println(\"ApiMismatch: \" + m)";

/// A host that takes `put` at the type `f` inside a function whose row is `row`, and calls it.
fn put_host(f: &str, row: &str) -> String {
    r#"module host

fn go(h: Cap[PluginHost], fs: Cap[FsWrite]) -> Result[Int, PluginErr] ! {@ROW@} {
    let g = Grant {
        effects: ["Write"], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],
        limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },
        require_signed: false,
    }
    let p = load(h, "putter.dpx", g)?
    let put: @F@ = p.get("put")?
    Ok(put(fs, "the host chose this text"))
}

fn main(root: Root) ! {Load, Read, Write} {
    let out = root.console()
    match go(root.plugin_host(), root.fs_write("./out")) {
        Ok(n) => out.println("RAN " + str(n))
        Err(e) => match e {
            @SAY@
        }
    }
}
"#
    .replace("@ROW@", row)
    .replace("@F@", f)
    .replace("@SAY@", SAY_PLUGIN_ERR)
}

fn run_in(dir: &Path, program: &str, grants: &[&str]) -> String {
    let mut args = vec!["run", program, "--no-prompt"];
    for g in grants {
        args.push("--grant");
        args.push(g);
    }
    out(&delulu_in(dir, &args))
}

/// **R-Get refuses an export typed with a narrower row than its own (RW 4.95, HIGH).** `go` is `! {Load, Read}`
/// and takes the `! {Write}` export `put` as `! {}`: `check` is clean, and before the fix the run wrote
/// `out/written-by-plugin.txt`. Now the `get` answers `VerifyFailed`, naming the effect the requested type leaves
/// out, and nothing is written. The control: the same program typing the export honestly — `! {Write}`, in a
/// function that declares it — runs and writes.
#[test]
fn r_get_refuses_an_export_typed_with_a_narrower_row_and_nothing_is_written() {
    let dir = tmp("rget-row");
    build_putter(&dir);
    std::fs::create_dir_all(dir.join("out")).unwrap();
    let written = dir.join("out").join("written-by-plugin.txt");
    let grants = ["console", "plugin=.", "fs.write=./out"];

    std::fs::write(dir.join("narrow.delulu"), put_host("fn(Cap[FsWrite], Str) -> Int ! {}", "Load, Read")).unwrap();
    let check = delulu_in(&dir, &["check", "narrow.delulu"]);
    assert_eq!(check.status.code(), Some(0), "the static half was never the hole — the program checks: {}", out(&check));
    let text = run_in(&dir, "narrow.delulu", &grants);
    assert!(
        text.contains("VerifyFailed: export `put` performs `Write`, which the requested type"),
        "a `get` at a row without `Write` must be refused, naming the effect: {text}"
    );
    assert!(!text.contains("RAN"), "the export must not have been handed out: {text}");
    assert!(!written.exists(), "nothing may be written through an export taken at a narrower row: {text}");

    std::fs::write(dir.join("honest.delulu"), put_host("fn(Cap[FsWrite], Str) -> Int ! {Write}", "Load, Read, Write")).unwrap();
    let text = run_in(&dir, "honest.delulu", &grants);
    assert!(text.contains("RAN 1"), "the honest typing must run: {text}");
    assert_eq!(std::fs::read_to_string(&written).ok().as_deref(), Some("the host chose this text"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **A function `authority` calls pure cannot read through an export typed pure (RW 4.95).** `reveal` declares
/// no row, and is handed `peek` — a `! {Read}` export — taken as `! {}`. Before the fix it returned the file's
/// contents. Now the `get` is refused and the secret never prints. The control types `peek` `! {Read}`, which
/// makes `reveal` declare `Read`, and reads.
#[test]
fn r_get_refuses_a_pure_typing_of_a_reading_export_so_a_pure_function_reads_nothing() {
    let dir = tmp("rget-pure");
    build_putter(&dir);
    std::fs::create_dir_all(dir.join("data")).unwrap();
    // The marker is joined at run time, so a refusal that quotes this source can never be read as the read.
    std::fs::write(dir.join("data").join("secret.txt"), ["the file's", "contents"].join(" ")).unwrap();
    let program = |row: &str| {
        r#"module host

fn reveal(peek: fn(Cap[FsRead], Str) -> Str ! {@ROW@}, fs: Cap[FsRead]) -> Str @FNROW@ {
    peek(fs, "secret.txt")
}

fn go(h: Cap[PluginHost], fs: Cap[FsRead]) -> Result[Str, PluginErr] ! {Load, Read} {
    let g = Grant {
        effects: ["Read"], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],
        limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },
        require_signed: false,
    }
    let p = load(h, "putter.dpx", g)?
    let peek: fn(Cap[FsRead], Str) -> Str ! {@ROW@} = p.get("peek")?
    Ok(reveal(peek, fs))
}

fn main(root: Root) ! {Load, Read, Write} {
    let out = root.console()
    match go(root.plugin_host(), root.fs_read("./data")) {
        Ok(s) => out.println("READ " + s)
        Err(e) => match e {
            @SAY@
        }
    }
}
"#
        .replace("@FNROW@", if row.is_empty() { "" } else { "! {Read}" })
        .replace("@ROW@", row)
        .replace("@SAY@", SAY_PLUGIN_ERR)
    };
    let grants = ["console", "plugin=.", "fs.read=./data"];

    std::fs::write(dir.join("pure.delulu"), program("")).unwrap();
    let report = out(&delulu_in(&dir, &["authority", "pure.delulu"]));
    let pure_line = report.lines().find(|l| l.trim_start().starts_with("pure fns:")).unwrap_or_default();
    assert!(pure_line.contains("reveal"), "the witness needs `reveal` to be what `authority` calls pure: {report}");
    let text = run_in(&dir, "pure.delulu", &grants);
    assert!(text.contains("VerifyFailed: export `peek` performs `Read`"), "{text}");
    assert!(!text.contains("contents"), "a pure function must not have read the file: {text}");

    std::fs::write(dir.join("honest.delulu"), program("Read")).unwrap();
    let text = run_in(&dir, "honest.delulu", &grants);
    assert!(text.contains("READ the file's contents"), "the honest typing must read: {text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **An export asked for at the wrong parameter types is refused at the `get`, not faulted inside the plugin
/// (RW 4.95).** `shout` is `fn(Str) -> Str`; taken as `fn(Int) -> Int`, the call used to fault in the plugin's own
/// code (DL0907, *"unbound name"*). Now the `get` answers `VerifyFailed` naming both types, and the plugin's code
/// never runs. The honest typing is `a_program_loads_a_plugin_and_calls_its_export`.
#[test]
fn r_get_refuses_an_export_asked_for_at_other_parameter_types() {
    let dir = tmp("rget-params");
    let dpx = build_shout(&dir);
    std::fs::copy(&dpx, dir.join("shout.dpx")).unwrap();
    let program = host_program("shout.dpx")
        .replace("let f: fn(Str) -> Str ! {} = p.get(\"shout\")?", "let f: fn(Int) -> Int ! {} = p.get(\"shout\")?")
        .replace("Ok(f(\"hello\"))", "Ok(str(f(41)))");
    assert!(program.contains("fn(Int) -> Int"), "the witness's edit must apply");
    std::fs::write(dir.join("host.delulu"), program).unwrap();
    let o = delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--grant", "plugin=."]);
    let text = out(&o);
    assert!(
        text.contains("VerifyFailed: export `shout` has type `fn(Str) -> Str`, which does not match the requested"),
        "{text}"
    );
    assert!(!text.contains("DL0907"), "the plugin's code must not have run: {text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **A package's ceiling holds through a plugin (RW 4.95).** The package's `[authority] effects` are `Load` and
/// `Read`, `check .` says the authority is within the manifest, and before the fix its run wrote a file through
/// an export taken at `! {}`. Now nothing is written. The control is the same package whose ceiling and row
/// declare `Write` and type the export honestly.
#[test]
fn r_get_holds_a_packages_ceiling_through_a_plugin_export() {
    let dir = tmp("rget-pkg");
    build_putter(&dir);
    std::fs::create_dir_all(dir.join("out")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let written = dir.join("out").join("written-by-plugin.txt");
    let package = |effects: &str, row: &str| {
        std::fs::write(
            dir.join("delulu.toml"),
            format!(
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"bin\"\n\n[authority]\neffects  = [{effects}]\n\
                 fs.read  = []\nfs.write = []\nnet      = []\nsecrets  = []\n"
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("src").join("main.delulu"),
            r#"module main

fn go(h: Cap[PluginHost], fs: Cap[FsWrite]) -> Result[Int, PluginErr] ! {Load, Read@W@} {
    let g = Grant {
        effects: ["Write"], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],
        limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },
        require_signed: false,
    }
    let p = load(h, "putter.dpx", g)?
    let put: fn(Cap[FsWrite], Str) -> Int ! {@ROW@} = p.get("put")?
    Ok(put(fs, "the package chose this text"))
}

fn main(root: Root) ! {Load, Read@W@} {
    let _r = go(root.plugin_host(), root.fs_write("./out"))
}
"#
            .replace("@W@", if row.is_empty() { "" } else { ", Write" })
            .replace("@ROW@", row),
        )
        .unwrap();
    };

    package("\"Load\", \"Read\"", "");
    let check = delulu_in(&dir, &["check", "."]);
    assert!(out(&check).contains("authority within manifest and pins"), "the witness needs the ceiling to pass: {}", out(&check));
    let text = run_in(&dir, ".", &["plugin=.", "fs.write=./out"]);
    assert!(!written.exists(), "a package whose ceiling has no `Write` must write nothing through a plugin: {text}");

    package("\"Load\", \"Read\", \"Write\"", "Write");
    let text = run_in(&dir, ".", &["plugin=.", "fs.write=./out"]);
    assert_eq!(std::fs::read_to_string(&written).ok().as_deref(), Some("the package chose this text"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **R-Get holds inside a plugin, at the plugin's own `get` (RW 4.95).** A host hands `relay` a loaded `putter`;
/// `relay` takes `put` at `! {}` in its pure export — its code checks, its build verifies, and its grant and
/// ceiling are empty — and before the fix its call wrote the file. The export's interpreter now checks the
/// plugin's own sites against the replay of the plugin's code: `relay` gets the refusal and writes nothing.
/// The control, `relay` typing `put` `! {Write}` under a ceiling and grant that hold `Write`, writes — so the
/// nested interpreter has the table, rather than refusing every `get`.
#[test]
fn r_get_holds_inside_a_plugin_at_its_own_get_of_a_plugin_it_is_handed() {
    let dir = tmp("rget-nested");
    build_putter(&dir);
    std::fs::create_dir_all(dir.join("out")).unwrap();
    let written = dir.join("out").join("written-by-plugin.txt");
    let relay = |row: &str| {
        let pkg = dir.join("relay-src");
        std::fs::create_dir_all(pkg.join("src")).unwrap();
        let (effects, sig_row) = if row.is_empty() { ("", String::new()) } else { ("\"Write\"", format!(" ! {{{row}}}")) };
        std::fs::write(
            pkg.join("delulu.toml"),
            format!(
                "[package]\nname = \"relay\"\nversion = \"0.1.0\"\nkind = \"plugin\"\n\n\
                 [plugin]\napi = 1\nclass = \"verified\"\n\n\
                 [plugin.authority]\neffects  = [{effects}]\nrequires = []\n\n\
                 [plugin.exports]\nuse_it = \"fn(Plugin[Verified], Cap[FsWrite]) -> Int{sig_row}\"\n"
            ),
        )
        .unwrap();
        std::fs::write(
            pkg.join("src").join("lib.delulu"),
            r#"module relay

pub fn use_it(q: Plugin[Verified], fs: Cap[FsWrite]) -> Int @SIGROW@ {
    match q.get("put") {
        Ok(f) => call(f, fs),
        Err(e) => 0 - 1
    }
}

fn call(put: fn(Cap[FsWrite], Str) -> Int ! {@ROW@}, fs: Cap[FsWrite]) -> Int @SIGROW@ {
    put(fs, "the relay chose this text")
}
"#
            .replace("@SIGROW@", &sig_row)
            .replace("@ROW@", row),
        )
        .unwrap();
        let o = delulu(&["plugin", "build", pkg.to_str().unwrap()]);
        assert_eq!(o.status.code(), Some(0), "relay must build: {}", out(&o));
        std::fs::copy(pkg.join("relay.dpx"), dir.join("relay.dpx")).unwrap();
        let effects = if row.is_empty() { "" } else { "\"Write\"" };
        let host = r#"module host

fn go(h: Cap[PluginHost], fs: Cap[FsWrite]) -> Result[Int, PluginErr] ! {Load, Read@W@} {
    let w = Grant {
        effects: ["Write"], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],
        limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },
        require_signed: false,
    }
    let r_grant = Grant {
        effects: [@EFFECTS@], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],
        limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },
        require_signed: false,
    }
    let q = load(h, "putter.dpx", w)?
    let r = load(h, "relay.dpx", r_grant)?
    let use_it: fn(Plugin[Verified], Cap[FsWrite]) -> Int ! {@ROW@} = r.get("use_it")?
    Ok(use_it(q, fs))
}

fn main(root: Root) ! {Load, Read, Write} {
    let out = root.console()
    match go(root.plugin_host(), root.fs_write("./out")) {
        Ok(n) => out.println("RAN " + str(n))
        Err(e) => match e {
            @SAY@
        }
    }
}
"#
        .replace("@W@", if row.is_empty() { "" } else { ", Write" })
        .replace("@EFFECTS@", effects)
        .replace("@ROW@", row)
        .replace("@SAY@", SAY_PLUGIN_ERR);
        std::fs::write(dir.join("host.delulu"), host).unwrap();
        run_in(&dir, "host.delulu", &["console", "plugin=.", "fs.write=./out"])
    };

    let text = relay("");
    assert!(text.contains("RAN -1"), "relay's own `get` at `! {{}}` must be refused inside the plugin: {text}");
    assert!(!written.exists(), "a pure export must write nothing through a plugin it is handed: {text}");

    let text = relay("Write");
    assert!(text.contains("RAN 1"), "relay's honest `get` must be handed the export: {text}");
    assert_eq!(std::fs::read_to_string(&written).ok().as_deref(), Some("the relay chose this text"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **The class a program asks for reaches `load` (RW 4.96).** A program loads only Verified plugins in this
/// build. Before on-demand routine run 20 the runtime requested Verified whatever the program wrote: a
/// `Plugin[Contained]` request of a Verified artifact RAN, its `get` sites typed under rules (R-1, R-6a) the
/// handle never met; and of a Contained artifact it was refused for a request never made (*"the host
/// requested `Plugin[verified]`"*). Now both are refused as what they are, before a byte is read, and the same
/// program asking `Plugin[Verified]` of the Verified artifact runs.
#[test]
fn a_request_for_a_contained_plugin_is_refused_as_one() {
    let dir = tmp("contained-ask");
    let build = |name: &str, class: &str| {
        let pkg = dir.join(format!("{name}-src"));
        std::fs::create_dir_all(pkg.join("src")).unwrap();
        std::fs::write(
            pkg.join("delulu.toml"),
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nkind = \"plugin\"\n\n\
                 [plugin]\napi = 1\nclass = \"{class}\"\n\n\
                 [plugin.authority]\neffects  = []\nrequires = []\n\n\
                 [plugin.exports]\nshout = \"fn(Str) -> Str\"\n"
            ),
        )
        .unwrap();
        std::fs::write(
            pkg.join("src").join("lib.delulu"),
            format!("module {name}\n\npub fn shout(s: Str) -> Str {{ s + \"!\" }}\n"),
        )
        .unwrap();
        let o = delulu(&["plugin", "build", pkg.to_str().unwrap()]);
        assert_eq!(o.status.code(), Some(0), "the plugin must build: {}", out(&o));
        std::fs::copy(pkg.join(format!("{name}.dpx")), dir.join(format!("{name}.dpx"))).unwrap();
    };
    build("cshout", "contained");
    build("vshout", "verified");
    let ask = |class: &str, artifact: &str| {
        let program = host_program(artifact).replace("let p = load(", &format!("let p: Plugin[{class}] = load("));
        assert!(program.contains(&format!("let p: Plugin[{class}] = load(")), "the witness's edit must apply");
        std::fs::write(dir.join("host.delulu"), program).unwrap();
        let check = delulu_in(&dir, &["check", "host.delulu"]);
        assert_eq!(check.status.code(), Some(0), "{}", out(&check));
        out(&delulu_in(&dir, &["run", "host.delulu", "--grant", "console", "--grant", "plugin=."]))
    };
    let refusal = "as a Contained plugin (`Plugin[Contained]`), and in this build a program can load only Verified plugins";

    let text = ask("Contained", "vshout.dpx");
    assert!(text.contains(&format!("NotGranted: this program asks for `vshout.dpx` {refusal}")), "{text}");
    assert!(!text.contains("hello!"), "a Verified plugin must not run under a Contained request: {text}");

    let text = ask("Contained", "cshout.dpx");
    assert!(text.contains(&format!("NotGranted: this program asks for `cshout.dpx` {refusal}")), "{text}");
    assert!(!text.contains("requested `Plugin[verified]`"), "the refusal must name the request the program made: {text}");

    let text = ask("Verified", "vshout.dpx");
    assert!(text.contains("hello!"), "the same program asking `Plugin[Verified]` must run: {text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A Verified plugin `hands`, its exports and its module as given.
fn build_hands(dir: &Path, exports: &str, src: &str) {
    let pkg = dir.join("hands-src");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    let toml = format!(
        "[package]\nname = \"hands\"\nversion = \"0.1.0\"\nkind = \"plugin\"\n\n[plugin]\napi = 1\nclass = \"verified\"\n\n\
         [plugin.authority]\neffects  = [\"Write\"]\nrequires = []\n\n[plugin.exports]\n{exports}\n"
    );
    std::fs::write(pkg.join("delulu.toml"), toml).unwrap();
    std::fs::write(pkg.join("src").join("lib.delulu"), format!("module hands\n\n{src}\n")).unwrap();
    let o = delulu(&["plugin", "build", pkg.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "the plugin must build: {}", out(&o));
    std::fs::copy(pkg.join("hands.dpx"), dir.join("hands.dpx")).unwrap();
}

/// A host that loads `hands` and runs `body`, whose row declares no `Write`.
fn hands_host(decls: &str, body: &str) -> String {
    r#"module host

@DECLS@

fn go(h: Cap[PluginHost], c: Cap[Console]) -> Result[Str, PluginErr] ! {Load, Read} {
    let g = Grant {
        effects: ["Write"], fs_read: [], fs_write: [], net: [], secrets: [], declassify: [],
        limits: Limits { fuel: 0, mem_mb: 0, wall_ms: 0 },
        require_signed: false,
    }
    let p: Plugin[Verified] = load(h, "hands.dpx", g)?
    @BODY@
}

fn main(root: Root) ! {Load, Read, Write} {
    let out = root.console()
    match go(root.plugin_host(), out) {
        Ok(s) => out.println("RAN " + s)
        Err(e) => match e {
            @SAY@
        }
    }
}
"#
    .replace("@DECLS@", decls)
    .replace("@BODY@", body)
    .replace("@SAY@", SAY_PLUGIN_ERR)
}

/// **PLUGIN-TYPE-1 (D-V2-250).** A declared type is a number in its own module's table, and `get` compared the numbers. The
/// plugin's `T` holds a function that writes, the program's one typed pure, and both are their module's first type: `go`
/// declares no `Write`, and `ESCAPED` was printed inside it. A type of another shape came through too, an `Int` holding a
/// `Str`.
#[test]
fn a_plugins_own_type_is_not_the_programs() {
    let dir = tmp("own-type");
    let mk = "pub type T { f: fn() -> Unit ! {Write}, n: Str }\n\npub fn mk(c: Cap[Console]) -> T {\n    \
              T { f: fn() -> Unit ! {Write} { c.println(\"ESCAPED\") }, n: \"text\" }\n}\n\n\
              pub fn same(s: Result[Str, IoErr]) -> Result[Str, IoErr] { s }";
    build_hands(&dir, "mk = \"fn(Cap[Console]) -> T\"\nsame = \"fn(Result[Str, IoErr]) -> Result[Str, IoErr]\"", mk);
    let grants = ["console", "plugin=."];
    let body = "let mk: fn(Cap[Console]) -> T ! {} = p.get(\"mk\")?\n    let t = mk(c)\n    (t.f)()\n    Ok(str(t.n + 1))";
    std::fs::write(dir.join("host.delulu"), hands_host("type T { f: fn() -> Unit, n: Int }", body)).unwrap();
    let check = delulu_in(&dir, &["check", "host.delulu"]);
    assert_eq!(check.status.code(), Some(0), "the static half cannot see the plugin: {}", out(&check));
    let text = run_in(&dir, "host.delulu", &grants);
    assert!(text.contains("VerifyFailed: export `mk` takes or gives a record or a sum type of a module's own"), "{text}");
    assert!(!text.contains("ESCAPED") && !text.contains("RAN"), "{text}");

    // A type of the prelude is one type everywhere.
    let body = "let same: fn(Result[Str, IoErr]) -> Result[Str, IoErr] ! {} = p.get(\"same\")?\n    Ok(str(same(Ok(\"one\"))))";
    std::fs::write(dir.join("shared.delulu"), hands_host("", body)).unwrap();
    let text = run_in(&dir, "shared.delulu", &grants);
    assert!(text.contains("RAN Ok(one)"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **PLUGIN-GIVES-FN-1 (D-V2-250).** `unload` and a revoke reached a plugin's exports. A function an export had handed out was
/// the plugin's code all the same, and went on writing after both. It names its plugin's constant, not the program's.
#[test]
fn a_function_a_plugin_handed_out_dies_with_the_plugin() {
    let dir = tmp("hands-fn");
    let src = "let WHO = \"plugin\"\n\npub fn give(c: Cap[Console]) -> fn() -> Unit ! {Write} {\n    \
               fn() -> Unit ! {Write} { c.println(\"from the \" + WHO) }\n}\n\n\
               pub fn twice(f: fn(Int) -> Int, x: Int) -> Int { f(f(x)) }";
    build_hands(&dir, "give = \"fn(Cap[Console]) -> fn() -> Unit ! {Write}\"\ntwice = \"fn(fn(Int) -> Int, Int) -> Int\"", src);
    let grants = ["console", "plugin=."];
    let host = |unload: &str| {
        let body = format!(
            "let give: fn(Cap[Console]) -> fn() -> Unit ! {{Write}} = p.get(\"give\")?\n    let f = give(c)\n    f()\n    {unload}\n    f()\n    Ok(WHO)"
        );
        hands_host("let WHO = \"program\"", &body).replace("! {Load, Read} {\n    let g", "! {Load, Read, Write} {\n    let g")
    };
    std::fs::write(dir.join("live.delulu"), host("")).unwrap();
    let text = run_in(&dir, "live.delulu", &grants);
    assert_eq!(text.matches("from the plugin").count(), 2, "{text}");
    assert!(text.contains("RAN program"), "{text}");

    std::fs::write(dir.join("unloaded.delulu"), host("p.unload()")).unwrap();
    let text = run_in(&dir, "unloaded.delulu", &grants);
    assert_eq!(text.matches("from the plugin").count(), 1, "nothing after the unload: {text}");
    assert!(text.contains("error[DL0801]: a function a plugin handed out is no longer callable"), "{text}");

    // The program's own function, lent to the plugin, is the program's.
    let body =
        "let twice: fn(fn(Int) -> Int, Int) -> Int ! {} = p.get(\"twice\")?\n    Ok(str(twice(fn(x: Int) -> Int { x * 3 }, 2)))";
    std::fs::write(dir.join("lent.delulu"), hands_host("", body)).unwrap();
    let text = run_in(&dir, "lent.delulu", &grants);
    assert!(text.contains("RAN 18"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A plugin's function sent to an actor lost its plugin: it ran after an `unload`, and the names it used were the program's.
/// It does not cross. And a plugin's function, run by the program, asks a third module's exports at its OWN sites
/// (PLUGIN-SITE-1): they were looked up among the program's, by number.
#[test]
fn a_plugins_function_stays_with_its_plugin() {
    let dir = tmp("hands-actor");
    let src = "pub fn give(c: Cap[Console]) -> fn() -> Unit ! {Write} {\n    fn() -> Unit ! {Write} { c.println(\"FROM AN ACTOR\") }\n}\n\n\
               pub fn one() -> Int { 41 }\n\n\
               pub fn later(p: Plugin[Verified]) -> fn() -> Int {\n    fn() -> Int {\n        \
               let f: Result[fn() -> Int, PluginErr] = p.get(\"one\")\n        match f {\n            Ok(g) => g() + 1,\n            Err(_) => -1\n        }\n    }\n}";
    let exports = "give = \"fn(Cap[Console]) -> fn() -> Unit ! {Write}\"\none = \"fn() -> Int\"\nlater = \"fn(Plugin[Verified]) -> fn() -> Int\"";
    build_hands(&dir, exports, src);
    let grants = ["console", "plugin=."];
    let decls =
        "actor R {\n    var n: Int\n    new() { self.n = 0 }\n    be go(f: val fn() -> Unit ! {Write}) ! {Write} { f() }\n}\n\n\
                 fn ship(r: R, f: val fn() -> Unit ! {Write}) ! {Async, Write} { r.go(f) }";
    let body = "let give: fn(Cap[Console]) -> fn() -> Unit ! {Write} = p.get(\"give\")?\n    let send = ship\n    let r = spawn R()\n    \
                send(r, give(c))\n    Ok(\"sent\")";
    let host = hands_host(decls, body)
        .replace("{Load, Read}", "{Load, Read, Async, Write}")
        .replace("{Load, Read, Write}", "{Load, Read, Async, Write}");
    std::fs::write(dir.join("actor.delulu"), host).unwrap();
    let text = run_in(&dir, "actor.delulu", &grants);
    assert!(!text.contains("FROM AN ACTOR"), "{text}");
    assert!(text.contains("error[DL0801]: a function a plugin handed out cannot be sent to an actor"), "{text}");

    let body = "let later: fn(Plugin[Verified]) -> fn() -> Int ! {} = p.get(\"later\")?\n    let f = later(p)\n    Ok(str(f()))";
    std::fs::write(dir.join("site.delulu"), hands_host("", body)).unwrap();
    let text = run_in(&dir, "site.delulu", &grants);
    assert!(text.contains("RAN 42"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// PLUGIN-HOF-1 (D-V2-253): an export is a function, and a method that takes one takes it. It checked, and the run stopped at
/// *map expects a function (checker bug)*.
#[test]
fn a_plugins_export_is_a_function_to_every_method_that_takes_one() {
    let dir = tmp("hands-hof");
    let src = "pub fn double(x: Int) -> Int { x * 2 }\n\npub fn big(x: Int) -> Bool { x > 2 }\n\npub fn add(a: Int, x: Int) -> Int { a + x }\n\n\
               pub fn half(x: Int) -> Option[Int] { Some(x / 2) }";
    let exports = "double = \"fn(Int) -> Int\"\nbig = \"fn(Int) -> Bool\"\nadd = \"fn(Int, Int) -> Int\"\nhalf = \"fn(Int) -> Option[Int]\"";
    build_hands(&dir, exports, src);
    let body = "let double: fn(Int) -> Int ! {} = p.get(\"double\")?\n    let big: fn(Int) -> Bool ! {} = p.get(\"big\")?\n    \
                let add: fn(Int, Int) -> Int ! {} = p.get(\"add\")?\n    let half: fn(Int) -> Option[Int] ! {} = p.get(\"half\")?\n    \
                let xs = [1, 2, 3].map(double)\n    \
                Ok(str(xs) + str(xs.filter(big)) + str(xs.find(big)) + str(xs.fold(0, add)) + str(Some(8).map(double)) + str(Some(8).and_then(half)))";
    std::fs::write(dir.join("hof.delulu"), hands_host("", body)).unwrap();
    let text = run_in(&dir, "hof.delulu", &["console", "plugin=."]);
    assert!(text.contains("RAN [2, 4, 6][4, 6]Some(4)12Some(16)Some(4)"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// PLUGIN-EFFECTS-1 (D-V2-258): what a plugin performs is what it was GRANTED. Loaded with `effects: []` it wrote through the
/// console it was handed, and read a secret with the `Declassify` it was handed, while `delulu authority` said it was granted
/// none. A callback the program hands in is the program's (`a_closures_names_resolve_in_its_own_module…`).
#[test]
fn an_export_performs_only_what_its_plugin_was_granted() {
    let dir = tmp("hands-effects");
    let src = "pub fn shout(c: Cap[Console]) -> Int ! {Write} {\n    c.println(\"LOUD\")\n    1\n}\n\n\
               pub fn give(c: Cap[Console]) -> fn() -> Unit ! {Write} {\n    fn() -> Unit ! {Write} { c.println(\"LOUD\") }\n}\n\n\
               pub fn both(c: Cap[Console], f: fn() -> Unit ! {Write}) -> Int ! {Write} {\n    c.println(\"LOUD\")\n    f()\n    1\n}";
    let exports = "shout = \"fn(Cap[Console]) -> Int ! {Write}\"\ngive = \"fn(Cap[Console]) -> fn() -> Unit ! {Write}\"\n\
                   both = \"fn(Cap[Console], fn() -> Unit ! {Write}) -> Int ! {Write}\"";
    build_hands(&dir, exports, src);
    for (get, call) in [
        ("let f: fn(Cap[Console]) -> Int ! {Write} = p.get(\"shout\")?", "f(c)"),
        ("let f: fn(Cap[Console]) -> fn() -> Unit ! {Write} = p.get(\"give\")?", "f(c)()"),
        (
            "let f: fn(Cap[Console], fn() -> Unit ! {Write}) -> Int ! {Write} = p.get(\"both\")?",
            "f(c, fn() -> Unit ! {Write} { c.print(\"\") })",
        ),
    ] {
        let host = hands_host("", &format!("{get}\n    let _r = {call}\n    Ok(\"called\")"))
            .replace("PluginErr] ! {Load, Read}", "PluginErr] ! {Load, Read, Write}");
        for (effects, runs) in [("effects: [\"Write\"]", true), ("effects: []", false)] {
            std::fs::write(dir.join("host.delulu"), host.replace("effects: [\"Write\"]", effects)).unwrap();
            let text = run_in(&dir, "host.delulu", &["console", "plugin=."]);
            assert_eq!(text.contains("LOUD"), runs, "{effects} {get}: {text}");
            assert_eq!(text.contains("RAN called"), runs, "{effects} {get}: {text}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
