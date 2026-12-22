//! DL0909 (D-V2-241) through the real binary: a `main` that returns `Err` exits 1 and says why, on the interpreter, on
//! `--engine wasm`, as a built `.dwx` and under `--sandbox`; the report, the envelope and the sign-off hear it. Until
//! then every one of them exited 0 with nothing said, so a script, a CI job or an agent read a failed run as done.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A directory of its own, removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("delulu-mainerr-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }
    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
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

/// Reads one file, writes what it read to another: each step's failure is `main`'s, through `?`.
const COPY: &str = "module copy\n\nfn main(root: Root) -> Result[Unit, IoErr] ! {Read, Write} {\n    \
    let text = root.fs_read(\"in\").read_text(\"orders.txt\")?\n    \
    root.console().println(\"read it\")\n    \
    root.fs_write(\"out\").write_text(\"report.txt\", text)\n}\n";

const GRANTS: &[&str] = &["--grant", "console", "--grant", "fs.read=in", "--grant", "fs.write=out"];

fn run(dir: &Path, flags: &[&str], target: &str) -> Output {
    let mut args = vec!["run"];
    args.extend_from_slice(flags);
    args.extend_from_slice(GRANTS);
    args.push(target);
    delulu(dir, &args)
}

/// The everyday job, on every way a program runs: done is exit 0, a missing input is exit 1 with its reason, and the
/// report file exists only when the job was done.
#[test]
fn a_failed_job_exits_1_and_says_why_on_every_route() {
    let built = Dir::new();
    built.write("copy.delulu", COPY);
    let o = delulu(&built.0, &["build", "--target", "wasm", "copy.delulu"]);
    assert!(o.status.success(), "{}", text(&o));
    let dwx = std::fs::read(built.0.join("copy.dwx")).unwrap();

    for (flags, target) in [
        (&[][..], "copy.delulu"),
        (&["--engine", "wasm"][..], "copy.delulu"),
        (&["--sandbox"][..], "copy.delulu"),
        (&[][..], "copy.dwx"),
    ] {
        let d = Dir::new();
        d.write("copy.delulu", COPY);
        std::fs::write(d.0.join("copy.dwx"), &dwx).unwrap();
        for sub in ["in", "out"] {
            std::fs::create_dir_all(d.0.join(sub)).unwrap();
        }
        let o = run(&d.0, flags, target);
        assert_eq!(o.status.code(), Some(1), "{flags:?} {target}: a missing input fails the run:\n{}", text(&o));
        let said = String::from_utf8_lossy(&o.stderr).into_owned();
        assert!(
            said.contains("error[DL0909]") && said.contains("`main` returned `Err`: NotFound"),
            "{flags:?} {target}:\n{said}"
        );
        assert!(!d.0.join("out/report.txt").exists());

        // The control: the same command with the input in place.
        d.write("in/orders.txt", "3 widgets");
        let o = run(&d.0, flags, target);
        assert_eq!(o.status.code(), Some(0), "{flags:?} {target}:\n{}", text(&o));
        assert!(!text(&o).contains("DL0909"), "{}", text(&o));
        assert_eq!(std::fs::read_to_string(d.0.join("out/report.txt")).unwrap(), "3 widgets");
    }
}

/// Under `--json` one envelope carries it, and the run's report has the same diagnostic beside `ran: true, exit: 1` — on
/// both engines.
#[test]
fn the_envelope_and_the_report_carry_the_failure() {
    for flags in [&["--json", "--report-out", "rep.json"][..], &["--json", "--report-out", "rep.json", "--engine", "wasm"][..]] {
        let d = Dir::new();
        d.write("copy.delulu", COPY);
        std::fs::create_dir_all(d.0.join("in")).unwrap();
        std::fs::create_dir_all(d.0.join("out")).unwrap();
        let o = run(&d.0, flags, "copy.delulu");
        assert_eq!(o.status.code(), Some(1), "{}", text(&o));
        let env: serde_json::Value = serde_json::from_slice(&o.stdout).expect("one JSON object");
        assert_eq!(env["diagnostics"][0]["code"], "DL0909", "{env}");
        assert_eq!(env["summary"]["errors"], 1, "{env}");
        let rep: serde_json::Value = serde_json::from_slice(&std::fs::read(d.0.join("rep.json")).unwrap()).expect("a report");
        assert_eq!(rep["outcome"], serde_json::json!({ "ran": true, "exit": 1 }), "{rep}");
        assert_eq!(rep["diagnostics"][0]["code"], "DL0909", "{rep}");
    }
}

/// Simulation signs off only a run that did its work: a control program whose `main` says it failed gets no sign-off,
/// where the dropped `Err` had let one be written (invariant 48).
#[test]
fn a_failed_main_gets_no_sign_off() {
    let arm = |end: &str| {
        format!(
            "module arm\n\nfn main(root: Root) -> Result[Int, Str] ! {{Actuate}} {{\n    let a = root.actuator(\"arm0/elbow\")\n    {end}\n}}\n"
        )
    };
    let d = Dir::new();
    let signed = |name: &str, end: &str| {
        d.write(&format!("{name}.delulu"), &arm(end));
        let (file, record) = (format!("{name}.delulu"), format!("{name}.json"));
        let grant = "actuator=arm0/elbow:angle_deg=-30..95,velocity_dps=0..40,heartbeat_ms=60000,ttl_ms=600000,fail=safe-park";
        let o = delulu(&d.0, &["run", "--broker-profile", "sim", "--grant", grant, "--signoff", &record, &file]);
        (o.status.code(), text(&o), d.0.join(record).exists())
    };
    let (code, said, written) = signed("good", "Ok(1)");
    assert_eq!((code, written), (Some(0), true), "{said}");
    let (code, said, written) = signed("failed", "Err(\"not calibrated\")");
    assert_eq!((code, written), (Some(1), false), "{said}");
    assert!(said.contains("sign-off withheld") && said.contains("not calibrated"), "{said}");
}

/// A program's own text in its error cannot forge a second diagnostic line or drive the terminal, and `explain` answers.
#[test]
fn an_error_is_printed_as_text_and_explained() {
    let d = Dir::new();
    d.write("e.delulu", "module e\n\nfn main() -> Result[Int, Str] {\n    Err(\"a\\u{1b}[31mred\\nerror[DL0001]: forged\")\n}\n");
    for flags in [&[][..], &["--engine", "wasm"][..], &["--sandbox"][..]] {
        let mut args = vec!["run"];
        args.extend_from_slice(flags);
        args.push("e.delulu");
        let o = delulu(&d.0, &args);
        let said = text(&o);
        assert_eq!(o.status.code(), Some(1), "{said}");
        assert!(!said.contains('\u{1b}'), "no control byte reaches the terminal: {said:?}");
        assert!(!said.lines().any(|l| l.starts_with("error[DL0001]")), "no forged line: {said}");
    }
    let o = delulu(&d.0, &["explain", "E-DL0909"]);
    assert!(o.status.success() && text(&o).contains("`main` returned `Err`"), "{}", text(&o));
}
