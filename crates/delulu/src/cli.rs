//! Command dispatch and the four Stage-1 commands (§9.5).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use delulu_atlas::{Atlas, BuildInput, ModuleView, PackageView};
use delulu_check::lockfile::api_row_hash;
use delulu_check::{
    authority_report, authority_widened, check_program, check_source, check_workspace, compute_lockfile, enforce_semver_law,
    load_package, program_authority, resolve_workspace, supply_chain_gate, verify_locked, Checked, Effect, Lockfile, Program,
    Row, Workspace,
};
use delulu_diag::{
    color_enabled, envelope_to_string, render_human_with, ColorChoice, Diagnostic, Palette, Role, SourceMap, Theme,
};
use delulu_runtime::value::RootVal;
use delulu_runtime::{parse_manifest, Grants, Interp, Value};
use delulu_syntax::ast::Item;
use serde_json::{json, Value as Json};

// ----- the Palette (Surface addendum §2.5) --------------------------------------------------------
//
// Global `--color`/`--theme` and the `DELULU_COLOR`/`DELULU_THEME`/`NO_COLOR` envs are resolved ONCE
// per process into `SURFACE`; each human-facing surface then asks for a `Palette` scoped to the
// stream it writes to (auto-detection is per-stream TTY). Every `delulu` invocation is a fresh
// process, so a process-global is exactly right here. Color is OFF for non-TTY by default, which is
// why every pre-existing test — all piped — stays byte-identical (criterion 10).

use std::io::IsTerminal;
use std::sync::OnceLock;

struct Surface {
    color_flag: Option<ColorChoice>,
    delulu_color: Option<String>,
    no_color: bool,
    theme: Theme,
}

static SURFACE: OnceLock<Surface> = OnceLock::new();

fn surface() -> &'static Surface {
    // If `init_surface` was never called (e.g. a unit test calling a helper directly), default to
    // "no forced color, default theme" — auto/TTY decides, so tests stay colorless.
    SURFACE.get_or_init(|| Surface { color_flag: None, delulu_color: None, no_color: false, theme: Theme::default_theme() })
}

fn palette_for(is_tty: bool) -> Palette {
    let s = surface();
    let on = color_enabled(s.color_flag, s.delulu_color.as_deref(), s.no_color, is_tty);
    Palette::new(on, s.theme.clone())
}

/// The palette for diagnostics / `ok:` lines / banners (all of which write to stderr).
pub(crate) fn palette_stderr() -> Palette {
    palette_for(std::io::stderr().is_terminal())
}

/// The palette for human report bodies written to stdout (grants tree/list, atlas tree).
fn palette_stdout() -> Palette {
    palette_for(std::io::stdout().is_terminal())
}

/// Paint an `ok:`/success line for stderr. A disabled palette returns the text unchanged.
fn ok(msg: impl Into<String>) -> String {
    palette_stderr().paint(Role::Success, &msg.into())
}

/// `ok_line!(fmt, args…)` — an `eprintln!` of a success line painted in the Palette `success` role.
/// Same format arguments as `eprintln!`; with color off it is byte-identical to the original
/// `eprintln!("ok: …")` (criterion 10). Defined before its first use (textual macro scoping).
macro_rules! ok_line {
    ($($arg:tt)*) => {
        eprintln!("{}", ok(format!($($arg)*)))
    };
}

/// Colorize the `g_…` node ids inside broker-rendered grants text (list/tree). Only the ids are
/// wrapped, so a disabled palette leaves the text byte-identical. Safe on any text.
fn colorize_node_ids(text: &str, palette: &Palette) -> String {
    if !palette.is_enabled() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'g' && i + 1 < bytes.len() && bytes[i + 1] == b'_' {
            // Only at a token boundary (start, or preceded by non-identifier char).
            let boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_';
            if boundary {
                let mut j = i + 2;
                while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                    j += 1;
                }
                out.push_str(&palette.paint(Role::Authority, &text[i..j]));
                i = j;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// Parse and strip the global `--color`/`--theme` flags, resolve the theme, and store `SURFACE`.
/// Returns the cleaned argv (globals removed so the per-command parsers never see them) plus any
/// DL1790 theme warnings to print. Envs (`DELULU_COLOR`/`DELULU_THEME`/`NO_COLOR`) are read here too.
fn init_surface(args: &[String]) -> (Vec<String>, Vec<Diagnostic>) {
    let mut color_flag: Option<ColorChoice> = None;
    let mut theme_flag: Option<String> = None;
    let mut cleaned: Vec<String> = Vec::with_capacity(args.len());
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--color" {
            if i + 1 < args.len() {
                color_flag = ColorChoice::parse(&args[i + 1]);
                i += 1;
            }
        } else if let Some(v) = a.strip_prefix("--color=") {
            color_flag = ColorChoice::parse(v);
        } else if a == "--theme" {
            if i + 1 < args.len() {
                theme_flag = Some(args[i + 1].clone());
                i += 1;
            }
        } else if let Some(v) = a.strip_prefix("--theme=") {
            theme_flag = Some(v.to_string());
        } else {
            cleaned.push(args[i].clone());
        }
        i += 1;
    }

    let delulu_color = std::env::var("DELULU_COLOR").ok();
    // NO_COLOR: present & non-empty ⇒ off (https://no-color.org).
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    let env_theme = std::env::var("DELULU_THEME").ok();
    let config_path = theme_config_path();
    let (theme, warn) = delulu_diag::resolve_theme(theme_flag.as_deref(), env_theme.as_deref(), config_path.as_deref());

    let _ = SURFACE.set(Surface { color_flag, delulu_color, no_color, theme });

    let warnings = warn.into_iter().map(|m| Diagnostic::warning("DL1790", m)).collect();
    (cleaned, warnings)
}

/// The theme file path: `$DELULU_THEME_FILE` if set (used by tests and power users), else
/// `~/.delulu/theme.toml` (HOME, then USERPROFILE on Windows — the same home resolution the broker
/// state dir uses).
fn theme_config_path() -> Option<std::path::PathBuf> {
    if let Some(explicit) = std::env::var_os("DELULU_THEME_FILE") {
        return Some(std::path::PathBuf::from(explicit));
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(std::path::PathBuf::from(home).join(".delulu").join("theme.toml"))
}

/// Enable Windows console VT processing so ANSI SGR renders instead of printing literally. Uses the
/// `windows-sys` already in this crate's tree (addendum §2.5 — no new dependency). No-op elsewhere
/// and harmless when the handle is a pipe.
#[cfg(windows)]
fn enable_vt() {
    use windows_sys::Win32::System::Console::{
        GetConsoleMode, GetStdHandle, SetConsoleMode, ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    };
    for which in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        unsafe {
            let handle = GetStdHandle(which);
            if handle.is_null() {
                continue;
            }
            let mut mode = 0u32;
            if GetConsoleMode(handle, &mut mode) != 0 {
                let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
            }
        }
    }
}

#[cfg(not(windows))]
fn enable_vt() {}

/// Parsed common options.
pub(crate) struct Opts {
    /// Every non-flag argument, in the order it was written.
    ///
    /// The parser used to keep the first and drop the rest in silence, so
    /// `delulu check a.delulu b.delulu` printed `ok: a.delulu checked clean` and exited 0 while
    /// `b.delulu` — never opened — held two errors. A shell glob or an agent got a green light on a
    /// program nothing had looked at. Keeping them all is what lets `check` do the work and every
    /// other command refuse rather than ignore.
    pub(crate) positionals: Vec<String>,
    /// Flags that require a value and were given none.
    ///
    /// **The same defect as `unknown_flags`, one position over.** Every value-taking arm read
    /// `if i + 1 < rest.len() { take it }` with no `else`, so a flag in final position simply
    /// vanished and the command ran on defaults. `delulu run app.delulu --grant console
    /// --isolation` executed with **no isolation at all** and exited 0 — a security-relevant
    /// setting, dropped in silence, reported as success.
    pub(crate) missing_values: Vec<String>,
    /// **And one step further in (RW 6.49):** a value given that the flag cannot read. Each was read as no value at all,
    /// so `--seed abc` ran unseeded, `--clock bogus` on the real clock and `--epoch-ms abc` on the default epoch, and
    /// each said nothing and exited 0. Refused with `missing_values` ([`refuse_unknown_flags`]).
    pub(crate) bad_values: Vec<String>,
    /// Flags the shared parser did not recognise, kept so a command can refuse them.
    ///
    /// The exact twin of `positionals` above, and it exists for the same reason one commit later:
    /// dropping an argument the user typed makes the tool report success for work it never did.
    /// See [`refuse_unknown_flags`].
    pub(crate) unknown_flags: Vec<String>,
    /// Flags the shared parser DID recognise, by name (`--out` for `-o`, `--grant` for `--grant=K`).
    /// The parser knows every command's options, so knowing a flag is not the same as the command
    /// owning it: [`refuse_unknown_flags`] refuses one the command's help does not document (P1-F3).
    pub(crate) seen_flags: Vec<String>,
    pub(crate) json: bool,
    pub(crate) grants: Vec<String>,
    pub(crate) grant_manifest: bool,
    pub(crate) no_prompt: bool,
    /// `run --preflight` (RW 6.73): refuse before `main` starts when the program's text asks for a grant the run lacks.
    pub(crate) preflight: bool,
    /// `--locked`: refuse any resolution not already pinned in delulu.lock.
    pub(crate) locked: bool,
    /// `--accept-authority <pkg>`: names packages whose authority widening is explicitly accepted.
    pub(crate) accept_authority: Vec<String>,
    /// `--diff <old.lock>`: for `authority`, the previous lockfile to diff against (§8).
    pub(crate) diff: Option<String>,
    /// `--within <grant>` (repeatable): for `authority`, one grant of a BOUNDARY in the `--grant`
    /// grammar — the program is checked against it, never run under it (P9-01).
    pub(crate) within: Vec<String>,
    /// `--within-file <file>`: the same boundary, one grant a line (blank lines and `#` comments skipped).
    pub(crate) within_file: Option<String>,
    /// `--grants`: for `authority`, print the exact `--grant` flags this program needs (NE-10).
    ///
    /// Deliberately NOT `grants`, which is the LIST OF GRANTS a caller passed with `--grant`. Two
    /// fields one letter apart would be a trap, and this one only asks a question.
    pub(crate) show_grants: bool,
    /// `--trace-effects`: emit one JSON trace record per effectful operation (spec §6.1).
    pub(crate) trace_effects: bool,
    /// `--trace-out <file>`: write the trace there instead of stderr.
    pub(crate) trace_out: Option<String>,
    /// `--report-out <file>` (D-V2-21, PS-0-02): the runtime writes the run report there — the
    /// `sandbox` object and the outcome — never on the program's own stdout, which it could forge.
    pub(crate) report_out: Option<String>,
    /// `--sandbox` / `--sandbox=off` (PS-A-07): run the program as a jailed guest that holds no
    /// authority of its own, or say plainly that you are not. `None` is "not asked for".
    pub(crate) sandbox: Option<String>,
    /// Every `--sandbox` request on the command line, in order (PS-A-10). The transition matrix of
    /// `V2_SECURITY_MODEL.md` §5 says a stronger level must never silently downgrade, so two
    /// contradictory requests are refused rather than resolved by whichever came last.
    pub(crate) sandbox_said: Vec<String>,
    /// `--sandbox-profile <dev|contained|hostile-agent>` (D-V2-25, the owner's names).
    pub(crate) sandbox_profile: Option<String>,
    /// `--sandbox-backend external:CMD` (PS-D-01, L3): the operator's launcher runs the guest in THEIR
    /// environment and carries the channel on its standard input and output.
    pub(crate) sandbox_backend: Option<String>,
    /// `--require-attestation HEX` (PS-D-02, L3 only): the ed25519 key the external launcher's attester
    /// must sign this run's statement with, before the program is sent.
    pub(crate) require_attestation: Option<String>,
    /// `--launcher-digest HEX` (PS-E-04, L3 only): the BLAKE3 digest the external launcher's file must
    /// have, or nothing is started.
    pub(crate) launcher_digest: Option<String>,
    /// `--limits mem=<bytes>,cpu=<seconds>`: narrow the profile's limits. Never widens past a
    /// profile that is already tighter — a flag may only ask for less.
    pub(crate) limits: Option<String>,
    /// `--mode strict|audit` (PS-A-10): AUDIT performs nothing and reports what a run would need.
    pub(crate) sandbox_mode: Option<String>,
    /// `--assert-trace`: verify trace ⊆ the checker's row of main; violations are DL1101, exit 3.
    pub(crate) assert_trace: bool,
    /// `--actors-threads N` (Stage 7): scheduler worker count; default = available parallelism.
    pub(crate) actors_threads: Option<usize>,
    /// `--on-quiesce report` (Stage 7): print surviving actor count at quiescence.
    pub(crate) on_quiesce_report: bool,
    pub(crate) trace_memory: bool,
    /// `--on-actor-death abort` (Stage 7 §6.6): whole-program abort on a behavior fault
    /// (default keeps the system live; sends to the dead actor drop and count).
    pub(crate) on_actor_death_abort: bool,
    /// `--debug-rcaps` (Stage 7 §6.4): verify statically-proven iso moves are unaliased at
    /// each actor boundary (DL1610 on violation — a compiler-bug detector).
    pub(crate) debug_rcaps: bool,
    /// `--seed <u64>`: deterministic Cap[Rand] (spec §6.2).
    pub(crate) seed: Option<u64>,
    /// `--clock fixed:<ms>`: deterministic Cap[Clock] (spec §6.2).
    pub(crate) clock_ms: Option<i64>,
    /// `--engine wasm|interp`: which execution engine `run` uses (default interp).
    pub(crate) engine: Option<String>,
    /// `--target wasm`: for `build`, emit a `.dwx` WebAssembly artifact from a single source file.
    pub(crate) target: Option<String>,
    /// `-o <path>` / `--out <path>`: output path for `build --target wasm`.
    pub(crate) out: Option<String>,
    /// `--foreign-max-ret <bytes>`: ceiling on a returned foreign string (invariant 21; default
    /// 64 MiB). A return exceeding it is `ForeignErr::BadReturn`, never a truncated silent success.
    pub(crate) foreign_max_ret: Option<usize>,
    /// `--broker embedded|daemon` (Stage 5 phase 5f): where authority lives for this run. Default
    /// embedded (Stage 1–4 behavior, byte-identical — criterion 11); `daemon` routes every effectful
    /// op through the broker daemon (fail closed DL1401 when unreachable, invariant 27).
    pub(crate) broker: Option<String>,
    /// `--epoch-ms <N>` (spec §4.1): the epoch-class snapshot refresh interval in daemon mode.
    /// Clamped to default 50 / ceiling 250 by `broker_client::clamp_epoch_ms`.
    pub(crate) epoch_ms: Option<u64>,
    /// `--foreign-isolation inproc|process` (spec §5 phase 5h): where a granted C library executes.
    /// `inproc` (dev) loads it in the host process (Stage-4 behavior). `process` runs each library in
    /// an isolated worker subprocess (blast-radius containment; a worker crash is DL1409, host
    /// survives). Default: `process` in `--broker daemon` mode, `inproc` otherwise.
    pub(crate) foreign_isolation: Option<String>,
    /// `--isolation none|process|microvm` (Stage 5 phase 5i, spec §6): the run's isolation profile.
    /// `none` (default) = in-process, language + custody enforcement only. `process` = the code
    /// outside the proof (foreign libs) runs in minimum-privilege worker subprocesses; labeled.
    /// `microvm` = Firecracker-class guest — Linux+KVM only; anywhere else it is DL1408 with the
    /// documented, explicitly-weaker fallback (never a silent approximation — playbook trap 8).
    /// The honest capability matrix is spec §6.1.
    pub(crate) isolation: Option<String>,
    /// `--lease <token>` (Stage 5 phase 5j, spec §3.2/§3.3): redeem a delegated lease token and run
    /// under EXACTLY that node's authority — the orchestration payoff: whoever holds a grant
    /// delegates a slice, hands the token over, and this run can acquire nothing outside it.
    pub(crate) lease: Option<String>,
    /// PS-B-06: `--break-glass TICKET` — an operator-signed ticket letting this one run go without
    /// the sandbox a host policy requires (`breakglass.rs`).
    pub(crate) break_glass: Option<String>,
    /// `--sign <keyfile>` (Stage 6 phase 6h, spec §2.2/§6): for `plugin build`, sign the artifact
    /// with the raw 32-byte ed25519 seed in `keyfile`. Signatures authenticate ORIGIN, not behavior
    /// (spec §10) — a signed plugin is not a safe plugin.
    pub(crate) sign: Option<String>,
    /// `--broker-profile sim|hw:<adapter>` (Stage 10 phase 10f, spec §5.4): which device backend
    /// this run's actuators and sensors are bound to. Absent = the null adapter (10e behavior:
    /// envelopes still refuse, sensors still read `NoDevice`).
    pub(crate) broker_profile: Option<String>,
    /// `--sim-step <ms>` (build-order D20): under `--broker-profile sim`, advance the dead-man
    /// lease clock by this many SIMULATED milliseconds per device interaction (command, read, or
    /// beat) instead of wall-clock time. Makes lease timing — loss-of-signal, heartbeat — a
    /// deterministic function of the command sequence, identical across debug/release/load. Only
    /// meaningful with `sim`; the wall clock (its real-time dead-man) is the default.
    /// `--adapter-cmd <command>`: the hardware driver to run under a `hw:` profile (RFC 0001 dish
    /// 3). Its absence under `hw:` is a REFUSAL at the first command, never a silent no-op.
    pub(crate) adapter_cmd: Option<String>,
    /// `--require-signed-adapter`: refuse a hardware driver that carries no signature (D52).
    pub(crate) require_signed_adapter: bool,
    /// `--adapter-artifact <path>`: WHICH bytes carry the driver's provenance (D53). Without it
    /// the first token of `--adapter-cmd` is used, and that token is the INTERPRETER for a
    /// script-hosted driver (`powershell -File drive.ps1`) — so the flag exists to make
    /// `--require-signed-adapter` usable for the commonest driver shape instead of unusable.
    pub(crate) adapter_artifact: Option<String>,
    /// `--adapter-signer <hex>`: the ed25519 public key whose signature this run will accept on the
    /// driver (D53). Without it, a verifying signature proves only that SOMEBODY signed these
    /// bytes — and the `.sig` sits beside the driver, so anyone who can replace one can replace
    /// both. Naming the key is what turns the check into a control. Implies the signature is
    /// required.
    pub(crate) adapter_signer: Option<String>,
    /// Directory for the hash-chained record of the driver-provenance decision (C60).
    pub(crate) adapter_record: Option<String>,
    /// `--adapter-dpx <file>` (P8-02): the hardware driver's LOGIC as a signed Verified plugin — read once,
    /// its signature pinned to `--adapter-signer`, re-proved, and interpreted from those same bytes.
    pub(crate) adapter_dpx: Option<String>,
    /// `--adapter-transport <command>` (P8-02): the process that carries a Verified driver's frames to the
    /// device and its replies back — the only part of such a driver that touches the machine.
    pub(crate) adapter_transport: Option<String>,
    /// `--adapter-startup-ms <ms>` (RW 4.19, D-V2-147): how long a hardware driver, or a Verified driver's transport, may
    /// take to print `READY` before the run is refused. Kept as typed so a value that is not a number is refused, not
    /// dropped; [`adapter_startup`] reads it. Absent = `STARTUP_DEFAULT` (10 s); at most `STARTUP_MAX` (120 s).
    pub(crate) adapter_startup_ms: Option<String>,
    pub(crate) sim_step: Option<u64>,
    /// `--signoff <path>`: on a successful `sim` run, write the artifact's content hash as the
    /// approved-for-hardware record (invariant 48).
    pub(crate) signoff: Option<String>,
    /// `--approved <path>`: the sign-off record a `hw:` run is checked against. Its absence is a
    /// refusal, never a pass — DL1905.
    pub(crate) approved: Option<String>,
    /// `--deny-advisories` (Stage 10 phase 10k, spec §4): for `build`, turn every advisory match
    /// into an error (the CI gate) instead of a DL1903 warning — AND refuse to pass at all if the
    /// advisory feed cannot be read, so a gate never opens because it could not find its evidence.
    pub(crate) deny_advisories: bool,
    /// `--advisory-feed <path>`: the advisory feed to consult (default `delulu.advisories.json`
    /// next to the package). Synced out-of-band from the registry; read offline at build time.
    pub(crate) advisory_feed: Option<String>,
}

/// RW 4.17: an `fs.read`, `fs.write` or `plugin` grant may name `\\server\share` — it is the operator's to make, where a
/// program's own path may not — but on Windows reaching it can send this user's credentials (NTLM) to `server`. Said when
/// the grant is read, every command alike, once (a command may read its arguments more than once); not refused.
fn warn_on_unc_grant(spec: &str) {
    static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    if !cfg!(windows) {
        return;
    }
    let Some((key, val)) = spec.split_once('=') else { return };
    if !matches!(key.trim(), "fs.read" | "fs.write" | "plugin") {
        return;
    }
    if let Some(server) = delulu_runtime::prim::unc_server(val.trim()) {
        let mut said = SAID.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if said.iter().any(|s| s == spec) {
            return;
        }
        said.push(spec.to_string());
        eprintln!(
            "warning: `--grant {spec}` names a network share on `{server}`: reaching it can send this Windows user's \
             credentials (NTLM) to `{server}` — grant a local path unless `{server}` is trusted"
        );
    }
}

pub(crate) fn parse_opts(rest: &[String]) -> (Option<String>, Opts) {
    let mut file = None;
    let mut opts = Opts {
        positionals: Vec::new(),
        unknown_flags: Vec::new(),
        missing_values: Vec::new(),
        bad_values: Vec::new(),
        seen_flags: Vec::new(),
        json: false,
        grants: Vec::new(),
        grant_manifest: false,
        no_prompt: false,
        preflight: false,
        locked: false,
        accept_authority: Vec::new(),
        diff: None,
        within: Vec::new(),
        within_file: None,
        show_grants: false,
        trace_effects: false,
        trace_out: None,
        report_out: None,
        sandbox: None,
        sandbox_said: Vec::new(),
        sandbox_profile: None,
        sandbox_backend: None,
        require_attestation: None,
        launcher_digest: None,
        limits: None,
        sandbox_mode: None,
        assert_trace: false,
        actors_threads: None,
        on_quiesce_report: false,
        trace_memory: false,
        on_actor_death_abort: false,
        debug_rcaps: false,
        seed: None,
        clock_ms: None,
        engine: None,
        target: None,
        out: None,
        foreign_max_ret: None,
        broker: None,
        epoch_ms: None,
        foreign_isolation: None,
        isolation: None,
        lease: None,
        break_glass: None,
        sign: None,
        broker_profile: None,
        adapter_cmd: None,
        require_signed_adapter: false,
        adapter_artifact: None,
        adapter_signer: None,
        adapter_record: None,
        adapter_dpx: None,
        adapter_transport: None,
        adapter_startup_ms: None,
        sim_step: None,
        signoff: None,
        approved: None,
        deny_advisories: false,
        advisory_feed: None,
    };
    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].clone();
        let unknown_before = opts.unknown_flags.len();
        match rest[i].as_str() {
            "--json" => opts.json = true,
            "--grant-manifest" => opts.grant_manifest = true,
            "--no-prompt" => opts.no_prompt = true,
            "--preflight" => opts.preflight = true,
            "--locked" => opts.locked = true,
            "--accept-authority" => {
                if i + 1 < rest.len() {
                    opts.accept_authority.push(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--accept-authority".to_string());
                }
            }
            s if s.starts_with("--accept-authority=") => opts.accept_authority.push(s["--accept-authority=".len()..].to_string()),
            "--diff" => {
                if i + 1 < rest.len() {
                    opts.diff = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--diff".to_string());
                }
            }
            s if s.starts_with("--diff=") => opts.diff = Some(s["--diff=".len()..].to_string()),
            "--within" => {
                if i + 1 < rest.len() {
                    opts.within.push(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--within".to_string());
                }
            }
            s if s.starts_with("--within=") => opts.within.push(s["--within=".len()..].to_string()),
            "--within-file" => {
                if i + 1 < rest.len() {
                    opts.within_file = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--within-file".to_string());
                }
            }
            s if s.starts_with("--within-file=") => opts.within_file = Some(s["--within-file=".len()..].to_string()),
            "--trace-effects" => opts.trace_effects = true,
            "--assert-trace" => opts.assert_trace = true,
            "--debug-rcaps" => opts.debug_rcaps = true,
            "--trace-out" => {
                if i + 1 < rest.len() {
                    opts.trace_out = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--trace-out".to_string());
                }
            }
            // PS-A-07. `--sandbox` on its own means on; the value form is how you say off, and
            // saying it explicitly is the point — a run that is not confined should be a sentence
            // someone wrote, not a default nobody noticed.
            "--sandbox" => {
                opts.sandbox = Some("on".to_string());
                opts.sandbox_said.push("on".to_string());
            }
            s if s.starts_with("--sandbox=") => {
                let v = s["--sandbox=".len()..].to_string();
                opts.sandbox = Some(v.clone());
                opts.sandbox_said.push(v);
            }
            "--sandbox-profile" => {
                if i + 1 < rest.len() {
                    opts.sandbox_profile = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--sandbox-profile".to_string());
                }
            }
            "--sandbox-backend" => {
                if i + 1 < rest.len() {
                    opts.sandbox_backend = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--sandbox-backend".to_string());
                }
            }
            s if s.starts_with("--sandbox-backend=") => opts.sandbox_backend = Some(s["--sandbox-backend=".len()..].to_string()),
            "--require-attestation" => {
                if i + 1 < rest.len() {
                    opts.require_attestation = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--require-attestation".to_string());
                }
            }
            s if s.starts_with("--require-attestation=") => {
                opts.require_attestation = Some(s["--require-attestation=".len()..].to_string())
            }
            "--launcher-digest" => {
                if i + 1 < rest.len() {
                    opts.launcher_digest = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--launcher-digest".to_string());
                }
            }
            s if s.starts_with("--launcher-digest=") => opts.launcher_digest = Some(s["--launcher-digest=".len()..].to_string()),
            s if s.starts_with("--sandbox-profile=") => opts.sandbox_profile = Some(s["--sandbox-profile=".len()..].to_string()),
            "--limits" => {
                if i + 1 < rest.len() {
                    opts.limits = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--limits".to_string());
                }
            }
            s if s.starts_with("--limits=") => opts.limits = Some(s["--limits=".len()..].to_string()),
            "--mode" => {
                if i + 1 < rest.len() {
                    opts.sandbox_mode = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--mode".to_string());
                }
            }
            s if s.starts_with("--mode=") => opts.sandbox_mode = Some(s["--mode=".len()..].to_string()),
            "--report-out" => {
                if i + 1 < rest.len() {
                    opts.report_out = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--report-out".to_string());
                }
            }
            s if s.starts_with("--report-out=") => opts.report_out = Some(s["--report-out=".len()..].to_string()),
            "--seed" => {
                if i + 1 < rest.len() {
                    opts.seed = read_value("--seed", &rest[i + 1], &mut opts.bad_values);
                    i += 1;
                } else {
                    opts.missing_values.push("--seed".to_string());
                }
            }
            // Stage 10 (10f, spec §5.4): the sim-to-real workflow's three flags.
            "--broker-profile" => {
                if i + 1 < rest.len() {
                    opts.broker_profile = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--broker-profile".to_string());
                }
            }
            "--require-signed-adapter" => opts.require_signed_adapter = true,

            "--adapter-cmd" => {
                if i + 1 < rest.len() {
                    opts.adapter_cmd = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--adapter-cmd".to_string());
                }
            }
            "--adapter-artifact" => {
                if i + 1 < rest.len() {
                    opts.adapter_artifact = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--adapter-artifact".to_string());
                }
            }
            "--adapter-signer" => {
                if i + 1 < rest.len() {
                    opts.adapter_signer = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--adapter-signer".to_string());
                }
            }
            "--adapter-record" => {
                if i + 1 < rest.len() {
                    opts.adapter_record = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--adapter-record".to_string());
                }
            }
            "--adapter-dpx" => {
                if i + 1 < rest.len() {
                    opts.adapter_dpx = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--adapter-dpx".to_string());
                }
            }
            "--adapter-transport" => {
                if i + 1 < rest.len() {
                    opts.adapter_transport = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--adapter-transport".to_string());
                }
            }
            "--adapter-startup-ms" => {
                if i + 1 < rest.len() {
                    opts.adapter_startup_ms = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--adapter-startup-ms".to_string());
                }
            }
            "--sim-step" => {
                if i + 1 < rest.len() {
                    opts.sim_step = read_value("--sim-step", &rest[i + 1], &mut opts.bad_values);
                    i += 1;
                } else {
                    opts.missing_values.push("--sim-step".to_string());
                }
            }
            "--signoff" => {
                if i + 1 < rest.len() {
                    opts.signoff = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--signoff".to_string());
                }
            }
            "--approved" => {
                if i + 1 < rest.len() {
                    opts.approved = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--approved".to_string());
                }
            }
            // Stage 10 (10k, spec §4): the advisory-feed gate.
            "--deny-advisories" => opts.deny_advisories = true,
            "--advisory-feed" => {
                if i + 1 < rest.len() {
                    opts.advisory_feed = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--advisory-feed".to_string());
                }
            }
            s if s.starts_with("--advisory-feed=") => opts.advisory_feed = Some(s["--advisory-feed=".len()..].to_string()),
            "--clock" => {
                if i + 1 < rest.len() {
                    opts.clock_ms = rest[i + 1].strip_prefix("fixed:").and_then(|s| s.parse().ok());
                    if opts.clock_ms.is_none() {
                        opts.bad_values.push(format!("--clock `{}` (it takes `fixed:MS`)", rest[i + 1]));
                    }
                    i += 1;
                } else {
                    opts.missing_values.push("--clock".to_string());
                }
            }
            "--engine" => {
                if i + 1 < rest.len() {
                    opts.engine = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--engine".to_string());
                }
            }
            s if s.starts_with("--engine=") => opts.engine = Some(s["--engine=".len()..].to_string()),
            // Stage 7 (spec §6.1): actor scheduler controls.
            "--actors-threads" => {
                if i + 1 < rest.len() {
                    opts.actors_threads = read_value("--actors-threads", &rest[i + 1], &mut opts.bad_values);
                    i += 1;
                } else {
                    opts.missing_values.push("--actors-threads".to_string());
                }
            }
            s if s.starts_with("--actors-threads=") => {
                opts.actors_threads = read_value("--actors-threads", &s["--actors-threads=".len()..], &mut opts.bad_values);
            }
            "--on-quiesce" => {
                if i + 1 < rest.len() {
                    opts.on_quiesce_report = rest[i + 1] == "report";
                    i += 1;
                } else {
                    opts.missing_values.push("--on-quiesce".to_string());
                }
            }
            // Stage 10 (10c, B3): per-actor mailbox telemetry at quiescence — peaks, drops,
            // bounds. Heap bytes and collection counts arrive with the 10d collector.
            "--trace-memory" => opts.trace_memory = true,
            s if s.starts_with("--on-quiesce=") => {
                opts.on_quiesce_report = &s["--on-quiesce=".len()..] == "report";
            }
            "--on-actor-death" => {
                if i + 1 < rest.len() {
                    opts.on_actor_death_abort = rest[i + 1] == "abort";
                    i += 1;
                } else {
                    opts.missing_values.push("--on-actor-death".to_string());
                }
            }
            s if s.starts_with("--on-actor-death=") => {
                opts.on_actor_death_abort = &s["--on-actor-death=".len()..] == "abort";
            }
            "--target" => {
                if i + 1 < rest.len() {
                    opts.target = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--target".to_string());
                }
            }
            s if s.starts_with("--target=") => opts.target = Some(s["--target=".len()..].to_string()),
            "-o" | "--out" => {
                if i + 1 < rest.len() {
                    opts.out = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--out".to_string());
                }
            }
            s if s.starts_with("--out=") => opts.out = Some(s["--out=".len()..].to_string()),
            "--foreign-max-ret" => {
                if i + 1 < rest.len() {
                    opts.foreign_max_ret = read_value("--foreign-max-ret", &rest[i + 1], &mut opts.bad_values);
                    i += 1;
                } else {
                    opts.missing_values.push("--foreign-max-ret".to_string());
                }
            }
            s if s.starts_with("--foreign-max-ret=") => {
                opts.foreign_max_ret = read_value("--foreign-max-ret", &s["--foreign-max-ret=".len()..], &mut opts.bad_values);
            }
            "--broker" => {
                if i + 1 < rest.len() {
                    opts.broker = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--broker".to_string());
                }
            }
            s if s.starts_with("--broker=") => opts.broker = Some(s["--broker=".len()..].to_string()),
            "--epoch-ms" => {
                if i + 1 < rest.len() {
                    opts.epoch_ms = read_value("--epoch-ms", &rest[i + 1], &mut opts.bad_values);
                    i += 1;
                } else {
                    opts.missing_values.push("--epoch-ms".to_string());
                }
            }
            s if s.starts_with("--epoch-ms=") => {
                opts.epoch_ms = read_value("--epoch-ms", &s["--epoch-ms=".len()..], &mut opts.bad_values)
            }
            "--foreign-isolation" => {
                if i + 1 < rest.len() {
                    opts.foreign_isolation = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--foreign-isolation".to_string());
                }
            }
            s if s.starts_with("--foreign-isolation=") => {
                opts.foreign_isolation = Some(s["--foreign-isolation=".len()..].to_string())
            }
            "--isolation" => {
                if i + 1 < rest.len() {
                    opts.isolation = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--isolation".to_string());
                }
            }
            s if s.starts_with("--isolation=") => opts.isolation = Some(s["--isolation=".len()..].to_string()),
            "--lease" => {
                if i + 1 < rest.len() {
                    opts.lease = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--lease".to_string());
                }
            }
            s if s.starts_with("--lease=") => opts.lease = Some(s["--lease=".len()..].to_string()),
            "--break-glass" => {
                if i + 1 < rest.len() {
                    opts.break_glass = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--break-glass".to_string());
                }
            }
            s if s.starts_with("--break-glass=") => opts.break_glass = Some(s["--break-glass=".len()..].to_string()),
            "--sign" => {
                if i + 1 < rest.len() {
                    opts.sign = Some(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--sign".to_string());
                }
            }
            s if s.starts_with("--sign=") => opts.sign = Some(s["--sign=".len()..].to_string()),
            "--grants" => opts.show_grants = true,
            "--grant" => {
                if i + 1 < rest.len() {
                    warn_on_unc_grant(&rest[i + 1]);
                    opts.grants.push(rest[i + 1].clone());
                    i += 1;
                } else {
                    opts.missing_values.push("--grant".to_string());
                }
            }
            s if s.starts_with("--grant=") => {
                warn_on_unc_grant(&s["--grant=".len()..]);
                opts.grants.push(s["--grant=".len()..].to_string())
            }
            s if !s.starts_with('-') => {
                if file.is_none() {
                    file = Some(s.to_string());
                }
                opts.positionals.push(s.to_string());
            }
            // **Collected, not discarded.** This arm used to be `_ => {}`, which meant every command
            // sharing this parser accepted any flag at all and exited 0 — a sweep found **12 of 22
            // subcommands** doing it, including `check`, `run` and `build`. `delulu check f.delulu
            // --strict` printed `checked clean` and succeeded while doing nothing of the sort.
            //
            // Collecting rather than refusing here is deliberate: a few commands (`locale`, `morph`,
            // `secrets`) parse their own subverb flags after this runs, so the *decision* belongs to
            // the command via [`refuse_unknown_flags`]. What must never happen again is the flag
            // vanishing without anyone holding it.
            other => opts.unknown_flags.push(other.to_string()),
        }
        if arg.starts_with('-') && opts.unknown_flags.len() == unknown_before {
            let name = arg.split('=').next().unwrap_or(&arg);
            let name = if name == "-o" { "--out" } else { name };
            if !opts.seen_flags.iter().any(|f| f == name) {
                opts.seen_flags.push(name.to_string());
            }
        }
        i += 1;
    }
    (file, opts)
}

/// Refuse the arguments a command was given but cannot act on.
///
/// Silently dropping an argument is the failure mode this exists to prevent: the tool reports
/// success about work it never did, and the reader has no way to tell. Commands that legitimately
/// take more than one path — `check` — do not call this.
pub(crate) fn refuse_extra_positionals(cmd: &str, opts: &Opts) -> Option<i32> {
    let extra = opts.positionals.get(1..)?;
    if extra.is_empty() {
        return None;
    }
    eprintln!("error: `{cmd}` takes one path, and was given {}: {}", opts.positionals.len(), opts.positionals.join(", "));
    eprintln!("  nothing was done — the extra path is refused rather than silently ignored");
    eprintln!("note: `delulu check` takes several files in one run; every other command takes one");
    Some(2)
}

/// Refuse a flag the command does not know, instead of doing the work without it.
///
/// **The twin of [`refuse_extra_positionals`], and it was missing for the whole of 1.0.** That
/// function fixed dropped *paths*; dropped *flags* went unexamined until a sweep gave every
/// subcommand an impossible option and counted the ones that exited 0. **Twelve of twenty-two did**
/// — `check`, `authority`, `why`, `atlas`, `explain`, `run`, `build`, `lock`, `test`, `secrets`,
/// `locale`, `morph`.
///
/// The failure is quiet and total: `delulu check app.delulu --strict` printed `checked clean` and
/// exited 0, having never heard of `--strict`. A person might notice. **An agent constructing a
/// command from a half-remembered flag name gets a green light for work that did not happen**, and
/// this language's stated primary users are agents. It is the same defect as `audit` reading the
/// wrong store (C75) — that one was merely the instance where the consequence was worst.
///
/// Called per command rather than inside the parser because a few commands (`locale`, `morph`,
/// `secrets`) consume their own subverb flags afterwards; the parser collects, the command decides.
/// The same rule for commands that scan `rest` themselves instead of using [`parse_opts`].
///
/// `secrets`, `locale` and `morph` look for the two or three flags they care about with
/// `iter().any()` and never examine the rest, so an unknown option was simply never seen. They pass
/// the flags they know and anything else is refused.
pub(crate) fn refuse_unlisted_flags(cmd: &str, rest: &[String], known: &[&str]) -> Option<i32> {
    let unknown: Vec<&str> = rest
        .iter()
        .map(String::as_str)
        .filter(|a| a.starts_with('-'))
        // `--flag=value` is the same flag as `--flag`.
        .filter(|a| !known.contains(&a.split('=').next().unwrap_or(a)))
        .collect();
    if unknown.is_empty() {
        return None;
    }
    eprintln!("error: `{cmd}` does not know: {}", unknown.join(", "));
    eprintln!("  nothing was done — an option nobody understood is refused, never ignored");
    eprintln!("note: this command accepts {}", known.join(", "));
    Some(2)
}

/// The lines of [`usage`] that document `cmd` — a command (`run`) or a command and its verb
/// (`plugin build`): each `delulu …` invocation line for it, plus every continuation line under it
/// up to the next invocation or a blank line. `--help` prints these, and [`documented_flags`] reads
/// the options a command accepts from these, so the two are one source (P1-F3).
pub(crate) fn usage_lines(cmd: &str) -> Vec<&'static str> {
    let want: Vec<&str> = cmd.split_whitespace().collect();
    let mut lines: Vec<&'static str> = Vec::new();
    let mut in_block = false;
    for line in usage().lines() {
        let t = line.trim_start();
        if t.is_empty() || t.starts_with("global:") || t.starts_with('`') {
            in_block = false;
            continue;
        }
        if let Some(inv) = t.strip_prefix("delulu ") {
            let words: Vec<&str> = inv.split_whitespace().collect();
            in_block = !want.is_empty() && words.len() >= want.len() && words[..want.len()] == want[..];
        }
        if in_block {
            lines.push(line);
        }
    }
    lines
}

/// The options `delulu <cmd> --help` documents for `cmd`, read from [`usage`] — the text the help
/// is cut from — so what a command accepts and what its help says cannot drift apart (P1-F3).
///
/// `cmd` is a command (`run`) or a command and its verb (`plugin build`). An invocation is its
/// `delulu …` line plus every continuation line under it, up to the next invocation or a blank
/// line. `-o` is the short spelling of `--out` and is returned as `--out`.
pub(crate) fn documented_flags(cmd: &str) -> Vec<String> {
    let mut flags: Vec<String> = Vec::new();
    for line in usage_lines(cmd) {
        let t = line.trim_start();
        for (i, _) in t.match_indices('-') {
            let prev = t[..i].chars().next_back();
            if prev.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-') {
                continue;
            }
            let tail = &t[i..];
            let name: String = if let Some(rest) = tail.strip_prefix("--") {
                let body: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
                if body.is_empty() || !body.starts_with(|c: char| c.is_ascii_lowercase()) {
                    continue;
                }
                format!("--{body}")
            } else if tail.starts_with("-o") && !tail[2..].starts_with(|c: char| c.is_ascii_alphanumeric()) {
                "--out".to_string()
            } else {
                continue;
            };
            if !flags.contains(&name) {
                flags.push(name);
            }
        }
    }
    flags
}

/// A flag's value as the flag reads it, or `None` with the flag and its value kept in `bad` to be refused (RW 6.49).
fn read_value<T: std::str::FromStr>(flag: &str, value: &str, bad: &mut Vec<String>) -> Option<T> {
    let read = value.parse().ok();
    if read.is_none() {
        bad.push(format!("{flag} `{value}`"));
    }
    read
}

pub(crate) fn refuse_unknown_flags(cmd: &str, opts: &Opts) -> Option<i32> {
    // A flag that needs a value and was given none is the same failure in a different position: the
    // setting the caller asked for is discarded and the command proceeds on its default.
    if !opts.missing_values.is_empty() {
        eprintln!(
            "error: `{cmd}` was given {} with no value: {}",
            if opts.missing_values.len() == 1 { "an option" } else { "options" },
            opts.missing_values.join(", ")
        );
        eprintln!("  nothing was done — running on the default instead would silently ignore what you asked for");
        return Some(2);
    }
    // RW 6.49: and a value the flag cannot read, which was read as no value, the default.
    if !opts.bad_values.is_empty() {
        eprintln!(
            "error: `{cmd}` was given {} it cannot read: {}",
            if opts.bad_values.len() == 1 { "a value" } else { "values" },
            opts.bad_values.join(", ")
        );
        eprintln!("  nothing was done — running on the default instead would silently ignore what you asked for");
        return Some(2);
    }
    // A flag the shared parser knows is still unknown TO THIS COMMAND unless its help documents it:
    // `check x.delulu --grants` and `check x --diff foo` exited 0 having ignored both (P1-F3).
    let documented = documented_flags(cmd);
    let mut refused: Vec<String> = opts.unknown_flags.clone();
    refused.extend(opts.seen_flags.iter().filter(|f| !documented.contains(f)).cloned());
    if refused.is_empty() {
        return None;
    }
    print_option_refusal(cmd, &refused);
    Some(2)
}

/// The dispatcher's half of [`refuse_unknown_flags`] (P1-F3): the shared parser's flags a command's
/// help does not document, refused for every command, whatever parser it uses afterwards.
fn refuse_undocumented_shared_flags(cmd: &str, rest: &[String]) -> Option<i32> {
    let (_, opts) = parse_opts(rest);
    let documented = documented_flags(cmd);
    let refused: Vec<String> = opts
        .seen_flags
        .iter()
        .filter(|f| !documented.contains(f))
        // `completions` refuses `--json` itself, saying why: a shell script has no JSON form.
        .filter(|f| !(cmd == "completions" && f.as_str() == "--json"))
        .cloned()
        .collect();
    if refused.is_empty() {
        return None;
    }
    print_option_refusal(cmd, &refused);
    Some(2)
}

/// The commands that read their options themselves (`signing.rs`), never through [`parse_opts`] (RW 4.97).
const OWN_OPTION_PARSERS: &[&str] = &["keygen", "sign", "verify-sig", "publish", "add", "login"];

/// Refuse, for a command with its own option parser, every `--option` (or `--option=value`) its usage does not
/// document (RW 4.97). An option nobody understood is refused, never ignored: a mistyped key pin must not turn
/// a verification into one with no pin.
fn refuse_undocumented_own_options(cmd: &str, rest: &[String]) -> Option<i32> {
    let documented = documented_flags(cmd);
    let mut refused: Vec<String> = Vec::new();
    for word in rest {
        let Some(body) = word.strip_prefix("--") else { continue };
        let name = format!("--{}", body.split('=').next().unwrap_or_default());
        if !documented.contains(&name) && !refused.contains(&name) {
            refused.push(name);
        }
    }
    if refused.is_empty() {
        return None;
    }
    print_option_refusal(cmd, &refused);
    Some(2)
}

fn print_option_refusal(cmd: &str, refused: &[String]) {
    eprintln!(
        "error: `{cmd}` does not know {}: {}",
        if refused.len() == 1 { "this option" } else { "these options" },
        refused.join(", ")
    );
    eprintln!("  nothing was done — an option nobody understood is refused, never ignored");
    eprintln!("note: `delulu {cmd} --help` lists what this command accepts");
}

/// The CLI entry point, and the one place that guarantees the `--json` contract.
///
/// `docs/for-agents.md` promises: *"Every `--json` command emits one object."* It did not. A usage or
/// I/O error — a missing subcommand argument, an unreadable path, a malformed flag — printed a human
/// sentence to stderr and exited 2 with **nothing at all on stdout**, across essentially every
/// subcommand (`HARDENING_CAMPAIGN.md` C2). Any programmatic caller, whether that is a shell script,
/// a CI job, or an agent, then has an exit code and no parseable answer.
///
/// The fix lives here rather than at the ~161 individual `return 2` sites for the reason that keeps
/// coming up in this campaign: a rule enforced at every site is a rule the next site will forget.
/// This wrapper cannot be bypassed by adding a subcommand.
///
/// Fires on any nonzero exit, gated on [`JSON_EMITTED`] so a path that already printed an envelope is
/// never double-reported. Exit 1 needs it as much as exit 2 does: `explain` on an unknown code and
/// `keygen` on a bad key path both failed with a bare stderr line. The invariant this enforces is
/// "exactly one object", not "at least one" — the sweep in
/// `crates/delulu/tests/json_contract.rs` parses stdout and counts, so a double-emit fails the build.
/// How many effect records `--trace-effects` retains before it stops recording and says so.
///
/// A diagnostic trace must not be able to exhaust memory on a long run: the buffer used to keep every
/// record until exit, so 100k effects took peak working set from 6.7 MB to 70.1 MB with no ceiling
/// (campaign C56, measured in `measurements/scale/RECORD.md`). 200,000 records is far past any run a
/// person reads by eye and still bounds the buffer at roughly 130 MB in the worst case.
///
/// `--assert-trace` is deliberately NOT capped — see `TraceSink`'s docs.
pub(crate) const TRACE_RECORD_CAP: usize = 200_000;

/// The words `delulu` itself reads: everything before a bare `--`. What follows it belongs to the
/// command a verb runs (`sandbox attest -- docker run -h HOST …`, PS-D-02) and is passed on untouched —
/// never read as `--help`, `--json`, `--color` or `--locale`, and never refused as an unknown flag.
pub(crate) fn own_words(args: &[String]) -> &[String] {
    &args[..args.iter().position(|a| a == "--").unwrap_or(args.len())]
}

pub fn run(args: &[String]) -> i32 {
    let wants_json = own_words(args).iter().any(|a| a == "--json");
    let command = args.iter().find(|a| !a.starts_with('-')).cloned().unwrap_or_default();
    let _ = INVOCATION.set((command, wants_json));
    let code = run_inner(args);
    if wants_json && code != 0 && !JSON_EMITTED.load(std::sync::atomic::Ordering::Relaxed) {
        // No DL code is invented here. The registry is a stable contract and a usage error is not a
        // language diagnostic, so `diagnostics` stays empty and the failure is reported in an
        // additive `error` object. `summary.errors = 1` keeps the documented pass test
        // (`summary.errors == 0`) correct for a caller that reads nothing else.
        //
        // `exit` is the process's own code and `kind` follows it: `2` and `1` are never collapsed
        // ([agents.exit-codes]). A run stopped by a ceiling ran, exits 1 and prints no envelope of its
        // own; this said `usage`/`2` for it until the Windows verifier caught it (JSON-EXIT-1).
        let command = args.iter().find(|a| !a.starts_with('-')).cloned().unwrap_or_default();
        let (kind, message) = if code == 2 {
            ("usage", "the command could not run; the human-readable reason is on stderr")
        } else {
            ("failed", "the command ran and failed; the human-readable reason is on stderr")
        };
        let envelope = json!({
            "command": command,
            "schema": 1,
            "delulu_version": env!("CARGO_PKG_VERSION"),
            "diagnostics": [],
            "summary": { "errors": 1, "warnings": 0 },
            "error": { "kind": kind, "exit": code, "message": message }
        });
        note_json_emitted();
        println!("{}", serde_json::to_string_pretty(&envelope).expect("the fallback envelope serializes"));
    }
    code
}

fn run_inner(args: &[String]) -> i32 {
    // Resolve the global color/theme surface once, and strip `--color`/`--theme` so the per-command
    // parsers never mistake their values for a positional. A malformed theme is a DL1790 warning
    // (never a hard failure — addendum §2.5).
    let passed_on = &args[own_words(args).len()..];
    let (args, surface_warnings) = init_surface(own_words(args));
    enable_vt();
    if !surface_warnings.is_empty() {
        let map = SourceMap::new();
        let palette = palette_stderr();
        for w in &surface_warnings {
            eprint!("{}", render_human_with(w, &map, &palette));
        }
    }
    // The locale surface (Stage 8, spec §6.2): strips `--locale`, runs the first-run
    // picker + welcome when — and only when — every machine channel is absent
    // (invariant 40), and pins the active catalog for human rendering.
    let (mut args, locale_warnings) = crate::locale::init_locale(&args);
    args.extend_from_slice(passed_on);
    for w in &locale_warnings {
        eprintln!("{w}");
    }
    let args = &args[..];
    let Some(cmd) = args.first() else {
        eprintln!("{}", usage());
        return 2;
    };
    let rest = &args[1..];

    // `--help` is answered by the dispatch, before any subcommand runs (Stage 9c, build-order
    // D11). Subcommands treat unrecognized flags as arguments, so `delulu keygen --help` used to
    // GENERATE A KEY, `delulu test --help` ran the suite, and `delulu repl --help` opened the
    // REPL. Asking a tool what it does must never make it do the thing. Answered here rather than
    // in each subcommand so no future subcommand can forget.
    if own_words(rest).iter().any(|a| a == "--help" || a == "-h") {
        println!("{}", subcommand_help(cmd));
        return 0;
    }

    // P1-F3: a flag the shared option parser knows is refused by a command whose help does not
    // document it, for every command, before it runs. Commands with their own parsers never looked
    // at such a flag, so `keygen --grants` minted a key and exited 0 having ignored it.
    if SUBCOMMANDS.contains(&cmd.as_str()) {
        if let Some(code) = refuse_undocumented_shared_flags(cmd, own_words(rest)) {
            return code;
        }
    }
    // RW 4.97: a command that parses its own options never meets the shared parser, so the guard above saw
    // only the flags that parser knows: `verify-sig art.dwx --kye K` dropped the key pin and said *valid*,
    // `sign --name second` signed with the default key, and `keygen --bogus` minted a key. Each such command
    // refuses every option its usage does not document, before it runs.
    if OWN_OPTION_PARSERS.contains(&cmd.as_str()) {
        if let Some(code) = refuse_undocumented_own_options(cmd, own_words(rest)) {
            return code;
        }
    }

    match cmd.as_str() {
        "new" => crate::new::cmd_new(rest),
        "check" => cmd_check(rest),
        "fix" => crate::fix::cmd_fix(rest),
        "edit" => crate::edit::cmd_edit(rest),
        "fmt" => cmd_fmt(rest),
        "test" => cmd_test(rest),
        // Machine-only by construction: the first-run flow is suppressed for `lsp` in
        // locale.rs (a stray prompt on stdout would corrupt the JSON-RPC stream).
        "lsp" => crate::lsp::run_lsp(rest),
        "mcp" => crate::mcp::run_mcp(rest),
        "keygen" => crate::signing::cmd_keygen(rest),
        "sign" => crate::signing::cmd_sign(rest),
        "verify-sig" => crate::signing::cmd_verify_sig(rest),
        "publish" => crate::signing::cmd_publish(rest, package_authority_value),
        "deploy" => crate::deploy::cmd_deploy(rest, checked_package),
        "add" => crate::signing::cmd_add(rest),
        "login" => crate::signing::cmd_login(rest),
        "build" => cmd_build(rest),
        "lock" => cmd_lock(rest),
        "run" => crate::run_cmd::cmd_run(rest),
        "plugin" => cmd_plugin(rest),
        "authority" => cmd_authority(rest),
        "why" => cmd_why(rest),
        "atlas" => cmd_atlas(rest),
        "repl" => repl_cmd(rest),
        "audit" => cmd_audit(rest),
        "grants" => cmd_grants(rest),
        "guard" => cmd_guard(rest),
        "broker" => crate::brokerd::cmd_broker(rest),
        "sandbox" => crate::sandbox::cmd_sandbox(rest),
        // Hidden: the process-isolation foreign worker (spec §5 phase 5h), spawned by the host, not a
        // user-facing command. Loads one granted C library and serves marshalled calls over its pipe.
        s if s == crate::foreign_worker::WORKER_SUBCOMMAND => crate::foreign_worker::run_worker(rest),
        "fleet" => crate::fleet::cmd_fleet(rest),
        "secrets" => cmd_secrets(rest),
        "locale" => cmd_locale(rest),
        "morph" => cmd_morph(rest),
        "explain" => cmd_explain(rest),
        "doctor" => crate::doctor::cmd_doctor(rest),
        // P4a (D-V2-28): print the Agent Skill. `skills/delulu/SKILL.md` is the file a harness
        // installs; this prints the same bytes so an agent that has the binary but not the checkout
        // can still read it. Embedded at compile time rather than read from disk: a skill that is
        // only correct when you happen to be standing in the repository is not shipped.
        "skill" => cmd_skill(rest),
        "toolchain" => crate::toolchain::cmd_toolchain(rest),
        "schema" => crate::schema::cmd_schema(rest),
        "examples" => crate::examples::cmd_examples(rest),
        "device" => crate::device_cmd::cmd_device(rest),
        "monitor" => crate::monitor_cmd::cmd_monitor(rest),
        // PS-A-03: the sandbox guest, spawned by the host with a hello frame on standard input and
        // never typed by a caller. Dispatched by constant through a guard arm, the shape the foreign
        // worker already uses for an internal subcommand: out of `--help`, out of completions, and
        // covered by `tests/guest_cli.rs` against the real binary.
        s if s == crate::guest::GUEST_SUBCOMMAND => crate::guest::run_guest(rest),
        s if s == crate::guest::SANDBOX_RUN_SUBCOMMAND => crate::guest::run_sandboxed_cli(rest),
        // PS-C-03b: ends a jailed microVM's VMM when its host is gone. Linux only, like the jailer.
        #[cfg(target_os = "linux")]
        s if s == crate::microvm::REAPER_SUBCOMMAND => crate::microvm::run_reaper(rest),
        // PS-E-02 (D-V2-60): ends a macOS guest when its host is gone, as Linux's death signal does.
        #[cfg(target_os = "macos")]
        s if s == crate::jail::HOST_WATCH_SUBCOMMAND => crate::jail::run_host_watch(rest),
        "completions" => crate::completions::cmd_completions(rest),
        // `delulu help <cmd>` is the same answer as `delulu <cmd> --help`, reached the way people
        // reach for it. It ignored its argument and printed the whole usage, which made the
        // suggestion printed for a mistyped command point at something that did not work.
        "--help" | "-h" | "help" => {
            match rest.first() {
                Some(topic) if SUBCOMMANDS.contains(&topic.as_str()) => {
                    println!("{}", subcommand_help(topic));
                }
                Some(topic) => match nearest_subcommand(topic) {
                    Some(hit) => {
                        eprintln!("error: no command `{topic}`\n\ndid you mean `delulu help {hit}`?");
                        return 2;
                    }
                    None => println!("{}", usage()),
                },
                None => println!("{}", usage()),
            }
            0
        }
        "--version" | "-V" => {
            // `--version --json` printed the human line and exited 0 (NE-05): a caller that asked
            // the machine channel for the toolchain version got prose. `delulu_version` is already
            // an envelope field, so the answer is the envelope itself.
            if rest.iter().any(|a| a == "--json") || args.iter().any(|a| a == "--json") {
                // P5-04: which build this is — the target it was compiled for, and the commit it was
                // built from when the builder said (`crates/delulu/build.rs`); `null` when it did not.
                print_success_envelope(
                    "version",
                    json!({
                        "target": env!("DELULU_BUILD_TARGET"),
                        "commit": option_env!("DELULU_BUILD_COMMIT"),
                    }),
                );
            } else {
                println!("delulu {}", env!("CARGO_PKG_VERSION"));
            }
            0
        }
        other => {
            // A typo used to print the name and then a hundred lines of usage. That answers "what
            // happened" and buries "how do I fix it" under everything the tool can do — the reader
            // has to scan the whole surface to find the word they nearly typed. When there is an
            // obvious intended command, say it and stop; the full list stays one flag away.
            match nearest_subcommand(other) {
                Some(hit) => {
                    eprintln!(
                        "error: unknown command `{other}`\n\ndid you mean `{hit}`?\n\n\
                         run `delulu --help` for every command, or `delulu help {hit}` for that one"
                    );
                }
                None => eprintln!("error: unknown command `{other}`\n\n{}", usage()),
            }
            2
        }
    }
}

/// Help for one subcommand: the usage lines that mention it, or the full usage when the name is
/// unknown. Derived from `usage()` rather than duplicated, so a subcommand's help cannot drift
/// from its documented invocation.
fn subcommand_help(cmd: &str) -> String {
    let lines = usage_lines(cmd);
    if lines.is_empty() {
        return usage().to_string();
    }
    format!("delulu {cmd}\n\nUSAGE:\n{}\n", lines.join("\n"))
}

/// Every subcommand a person types, in the order [`usage`] presents them.
///
/// **One list.** A shell-completion script is a copy of this by nature, and a copy is a thing that
/// drifts: `deploy` and `fleet` were both working commands that `--help` never mentioned, which is
/// how they escaped the first `--json` contract sweep entirely. `the_command_list_agrees_with_the
/// _dispatcher_and_the_usage_text` binds all three together so that shape of mistake fails the
/// build rather than hiding in a completion script nobody re-reads.
///
/// The foreign worker is deliberately absent: it is spawned by the host, never typed by a person,
/// and completing it would advertise an internal protocol as a command.
/// The subcommand a mistyped word most plausibly meant, or `None` when nothing is close enough.
///
/// Ordinary Levenshtein distance, with a threshold that scales with the length of what was typed:
/// one edit for a short word, two for a longer one. A fixed threshold is wrong in both directions —
/// at 2 it turns `add` into `and`-adjacent noise and would happily "correct" `run` to `new`
/// (distance 2 on a three-letter word is most of the word), and at 1 it misses `authorty` for
/// `authority`. Proportional is the honest middle.
///
/// Returning `None` matters as much as returning a name: guessing at something the reader did not
/// nearly type is worse than admitting there is no guess, because a confident wrong suggestion is
/// followed.
pub(crate) fn nearest_subcommand(typed: &str) -> Option<&'static str> {
    let typed = typed.trim_start_matches('-').to_lowercase();
    if typed.is_empty() {
        return None;
    }
    let budget = match typed.chars().count() {
        0..=3 => 1,
        4..=7 => 2,
        _ => 3,
    };
    SUBCOMMANDS
        .iter()
        .map(|c| (edit_distance(&typed, c), *c))
        // Ties go to the alphabetically-first name, so the same typo always gets the same answer.
        .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)))
        .filter(|(d, _)| *d <= budget)
        .map(|(_, c)| c)
}

/// Levenshtein distance over `char`s, two rows rather than a full matrix.
///
/// Counted in `char`s, not bytes: a mistyped command containing a multi-byte character would
/// otherwise be scored by its UTF-8 length and never match anything.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.chars().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(ca != *cb);
            cur[j + 1] = sub.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

pub(crate) const SUBCOMMANDS: &[&str] = &[
    "new",
    "check",
    "fix",
    "fmt",
    "test",
    "lsp",
    "keygen",
    "sign",
    "verify-sig",
    "publish",
    "deploy",
    "add",
    "login",
    "build",
    "lock",
    "run",
    "plugin",
    "authority",
    "why",
    "atlas",
    "repl",
    "audit",
    "grants",
    "guard",
    "broker",
    "sandbox",
    "fleet",
    "secrets",
    "locale",
    "morph",
    "explain",
    "doctor",
    "completions",
    "skill",
    "toolchain",
    "schema",
    "examples",
    "mcp",
    "edit",
    "device",
    "monitor",
];

fn usage() -> &'static str {
    "delulu — the DeluluLang compiler and runtime\n\
     \n\
     USAGE:\n\
     \x20 delulu new       <name> [--lib] [--json]   (a package that already checks, tests and runs;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 its declared ceiling is exactly what its code does — one effect for a bin, none for a lib)\n\
     \x20 delulu check     <file.delulu>... | <package-dir> [--locked] [--json]   (several files in ONE process:\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 the per-invocation floor dominates a small check — see measurements/agent-loop/RECORD.md)\n\
     \x20 delulu build     <package-dir> [--locked] [--deny-advisories] [--advisory-feed F] [--json]   (resolve deps + verify pins/authority)\n\
     \x20 delulu build     <file.delulu|package-dir> --target wasm [-o out.dwx]  (emit an authority-carrying .dwx)\n\
     \x20 delulu lock      [package-dir] [--accept-authority <pkg>]... [--json]\n\
     \x20 delulu run       <file.delulu | package-dir | file.dwx> [--json] [--grant K[=V]]... [--grant-manifest] [--no-prompt]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (a package-dir runs a MULTI-PACKAGE program: the graph is checked, then flattened\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 for execution; two modules declaring the same top-level name are refused, not guessed — D61)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--grant plugin=PATH]  (P2/D-V2-27: where a program may LOAD a plugin artifact from. Paths go\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 through the containment resolver, so `..`, a symlink or a case difference cannot widen it; a\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 package may narrow it further with `[plugins] allow = [\"<blake3>\"]` in delulu.toml)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--preflight]  (RW 6.73: refuse before `main` starts, nothing done, when the program's text asks for a\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 grant this run lacks, naming every one; a scope the program computes is still decided at its call.\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 Without it, a refusal for one grant names every grant the text shows the run lacks, as `missing_grants`)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--trace-effects] [--trace-out F] [--assert-trace] [--seed N] [--clock fixed:MS]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--sandbox | --sandbox=off] [--sandbox-profile dev|contained|hostile-agent] [--limits mem=N,cpu=S,wall=S]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--break-glass TICKET]  (PS-B-06: on a host whose operator requires the sandbox, a ticket they\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 signed lets this ONE program run once without it — loud, audited, and relaxing nothing else)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (every run is budgeted: 1 GiB of memory and 5 minutes of processor time unless --limits sets\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 others — never zero, never unlimited (D-V2-25); a run that spends one is stopped, and the\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 report's outcome.stopped_by says which)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--mode strict|audit]  (audit performs NOTHING: it reports the policy that would hold and the\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 grants the program would need — the dry run to read before letting unfamiliar code run)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (--sandbox runs the program as a jailed guest holding no authority of its own: the host\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 performs every effect under the same checks. A surface the channel does not carry yet is\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 REFUSED, never quietly run unconfined; --limits may narrow a profile, never widen it)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (PS-A-10: --mode and --sandbox-profile are REFUSED without --sandbox rather than\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 ignored, and a command line saying both --sandbox and --sandbox=off is refused in either order)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--report-out F]  (the runtime writes the run report there — sandbox level, mode, outcome —\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 in every outcome; never on stdout, which the program could forge; refused inside a writable grant,\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 and before the run — exit 2, nothing ran — if it cannot be written; lost after the run, exit 1)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--engine wasm]  (run `main` on the WebAssembly backend instead of the interpreter)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--broker embedded|daemon] [--epoch-ms N]  (custody: daemon routes ops through the broker)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--lease TOKEN]  (run under a delegated lease — the authority is the delegated node's)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--isolation none|process|microvm]  (process isolates FOREIGN code only — the program stays in-process;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 microvm runs the program as a guest in its own kernel: Linux+KVM+a guest image; elsewhere DL1408)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--sandbox-backend external:CMD]  (L3, with --sandbox: the operator's launcher — Docker + gVisor, Kata,\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 a cloud sandbox, ssh — runs `delulu __guest --stdio-pipes` in THEIR environment on its stdin/stdout;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 the level is labelled external and its guarantees unknown — DeluluLang measures none of them)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--require-attestation HEX]  (PS-D-02, with external: only: the launcher's attester must sign a statement\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 over this run's nonce with this pinned ed25519 key, or the program is never sent; its claims are\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 reported as the attester's, never as the host's — `delulu sandbox attest` is a software attester)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--launcher-digest HEX]  (PS-E-04, with external: only: the launcher's file must have this BLAKE3 digest —\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 the `launcher_blake3` every external run reports — or nothing is started)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--actors-threads N] [--on-quiesce report] [--on-actor-death abort] [--debug-rcaps]  (Stage 7 actors)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--foreign-isolation inproc|process] [--foreign-max-ret BYTES] [--trace-memory] [--adapter-record DIR]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--broker-profile sim|hw:ADAPTER] [--sim-step MS] [--signoff F] [--approved F]  (devices: sim is deterministic under --seed;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 hw needs the sign-off record of the artifact simulation approved — DL1905;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 --sim-step MS makes sim lease timing deterministic per interaction, independent of build speed — D20;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 --adapter-cmd CMD names the hw driver: a signature beside it that does NOT verify always refuses,\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 and --require-signed-adapter refuses an unsigned one — D52;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 --adapter-artifact PATH names WHICH bytes were signed (an interpreter-hosted driver\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 names the interpreter in --adapter-cmd, not the driver), and --adapter-signer HEX pins\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 the key: unpinned, a `.sig` beside the driver proves only that SOMEBODY signed it — D53;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 --adapter-dpx FILE --adapter-transport CMD --adapter-signer HEX: the driver's LOGIC as a signed\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 Verified plugin, read once, pinned, re-proved and interpreted by the host; CMD only carries its\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 frames to the device and the replies back — P8-02;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 a driver (or transport) prints READY before its first command, within --adapter-startup-ms MS\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (default 10000, at most 120000); silence or any other first line refuses the run — RW 4.19)\n\
     \x20 delulu device    sim [--seed N] [--actuator DEVICE:dim=lo..hi,heartbeat_ms=N,ttl_ms=N,fail=F]... [--sensor NAME]... [--json]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (P8-03: the reference SIMULATOR as a device on standard input/output, speaking the CMD/READ line\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 protocol a driver's transport writes — `--adapter-transport \'delulu device sim …\'`. The bounds given\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 here are the BENCH\'s own limits, not the run\'s grant: narrower ones simulate a hard stop. It models\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 no physics and nothing physical moves; --json describes the bench instead of serving it)\n\
     \x20 delulu monitor   watch --node g_ID --rule envelope|special-use|break-glass|denies=N/MS... [--poll MS] [--for MS]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--on-monitor-death quarantine|continue] [--death-after MS] [--state-dir DIR] [--json]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (P8-04: an out-of-band monitor. It reads the audit chain as it is appended and QUARANTINES a run under\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 g_ID — revokes it, acting as g_ID — when a rule fires: `envelope` (any envelope refusal), `special-use` (any\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 fetch refused for reaching a special-use address), `break-glass` (any run under a break-glass ticket) or\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 `denies=N/MS` (N refusals within MS ms). The broker lets it stop only runs UNDER g_ID: delegate each\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 run's lease with `grants delegate --parent g_ID`. A second, slower line beside each run's dead-man.\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 Its own death: by default (`quarantine`) it arms a dead-man on g_ID and beats it each poll — if\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 the beats stop for --death-after MS (default max(2000, 8 x poll)), the BROKER revokes g_ID and every\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 run under it; `continue` arms none. `--for` ends the watch cleanly and disarms it)\n\
     \x20 delulu authority <file.delulu | package-dir> [--grants] [--json]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--broker embedded|daemon] [--foreign-isolation inproc|process] [--isolation none|process|microvm]  (labels on the report)\n\
     \x20 delulu authority <file.delulu> --within <grant>... | --within-file <file> [--json]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (P9-01: is everything the program asks for inside this boundary? within (exit 0), or exceeds /\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 unsupported / inconclusive (exit 1) with each request named and the call that makes it. The\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 boundary is in the --grant grammar and is checked against, never granted)\n\
     \x20 delulu authority --diff <old.lock> <new.lock-or-package-dir> [--json]\n\
     \x20 delulu why       <Effect> <file.delulu | package-dir> [--json]\n\
     \x20 delulu atlas     <file.delulu | package-dir> [--format tree|digest|json|dot|mermaid|html]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (mermaid is a MODULE-LEVEL overview — no functions/effects; dot|json|tree show the whole graph)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--out DIR] [--budget N] [--gods N] [--custody] [--json]\n\
     \x20 delulu atlas     node <name-or-id> | callers <fn> | calls <fn> | why <Effect|resource> [target] [--json] [--budget N]\n\
     \x20 delulu atlas     path <A> <B> [target] [--json]   (a typed, deterministic code + authority graph)\n\
     \x20 delulu atlas     chain [target] [--sandbox-profile P] [--json]   (the V2 chain, one view: program →\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 authority → effects → capabilities → sandbox policy → resources → plugins →\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 actors → devices → execution boundary)\n\
     \x20 delulu plugin    build <package-dir> [-o out.dpx] [--sign keyfile] [--json]   (a `kind = \"plugin\"` package → .dpx)\n\
     \x20 delulu plugin    inspect <file.dpx> [--json]   (manifest, class, exports, section hashes, signature)\n\
     \x20 delulu plugin    verify  <file.dpx> [--json]   (load steps 1,2,5 — identical verdicts to a real load)\n\
     \x20 delulu repl      [--grant K[=V]]...\n\
     \x20 delulu audit     tail [N] | query [--node g_ID] [--action A] [--effect E] | verify\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--dir DIR] [--json]  (default DIR: $DELULU_STATE_DIR/audit, else ~/.delulu/audit)\n\
     \x20 delulu audit     bundle [--out F] | reconcile <bundle> [--expect-start HASH]  [--dir DIR] [--json]\n\
     \x20 delulu audit     export --format ocsf [--since SEQ] [--out F] [--device-name NAME]  [--dir DIR] [--json]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (the chain as OCSF 1.8.0 events, each carrying its record) | verify --ocsf F [--expect-start HASH]\n\
     \x20 delulu broker    start [--foreground] [--dangerously-bypass-guard] [--guard-policy F] [--require-anchored-roots ANCHOR [--holder-key FILE]] | status | stop | rotate-key\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--json]\n\
     \x20 delulu sandbox   status [--json]   (what this host can actually confine a guest with, from a real launch, and the\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 sandbox lifecycle records in this machine's audit chain — read-only, and it writes nothing)\n\
     \x20 delulu sandbox   probe [--json]   (which isolation levels this host can give a program, L0-L4, and for each\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 absent one the first missing prerequisite — every line an attempt, never a version string)\n\
     \x20 delulu sandbox   policy <file.delulu> [--sandbox-profile dev|contained|hostile-agent] [--json]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (what confinement a run WOULD have, without running: the limits, the mode, the policy hash,\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 and whether the channel can carry this program's surface at all)\n\
     \x20 delulu sandbox   policy <file.delulu> --format openshell [--grant K[=V]].. [--workdir DIR] [--binary PATH]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--run-as ID[:ID]] [--json]   (PS-E-05: the OpenShell policy for running `delulu run` in its sandbox,\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 derived from the program's authority and grants and never wider than both; every grant accounted for)\n\
     \x20 delulu sandbox   require (--break-glass-key HEX.. | --no-break-glass) | release --break-glass TICKET\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (PS-B-06: the operator requires the sandbox for every program `delulu` runs on this host;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 only a ticket signed by a pinned key lets one program past it, or takes the policy off)\n\
     \x20 delulu sandbox   ticket --key SEED (--program FILE | --release) --ttl 15m --reason TEXT [--out FILE]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (mint a break-glass ticket, wherever the private key is — not on the host it is for)\n\
     \x20 delulu sandbox   attest --key SEED --attester NAME --guarantee TEXT.. [--measure-launcher FILE] -- COMMAND..\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (PS-D-02: a SOFTWARE attester, run as an external launcher: signs the statement over the run's\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 nonce, writes it where the host asked, then becomes COMMAND — it says what its key's holder says;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 a `--guarantee PROPERTY:HOW` vouches for one of the five boundary properties, as hostile-agent needs;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 `--measure-launcher FILE` binds the statement to that file's BLAKE3, refused for any other launcher)\n\
     \x20 delulu grants    list | tree | inspect <g_ID> | revoke <g_ID>  [--json]\n\
     \x20 delulu grants    delegate [--parent g_ID] --effects E,.. [--fs-read P].. [--fs-write P]..\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--net H].. [--net-special H].. [--secret N].. [--secret-to N@HOST[:PORT]].. [--declassify N]..\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--device DEV:dim=lo..hi,..].. [--ttl 1h] [--budget mem=N,cpu=S] [--multi] [--owner CODE]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (prints a lease token; a budget left unnamed is the parent's, and a `run --lease` is held to it;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 a secret is sent only to the origins its `--secret-to` names — none is nowhere)\n\
     \x20 delulu grants    certify --subject HEX --effects E,.. [--fs-read ABS].. [--fs-write ABS].. [--net H].. [--net-special H]..\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--secret N].. [--secret-to N@HOST[:PORT]].. [--declassify N].. [--foreign-c L].. [--foreign-python P]..\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--device D].. [--budget mem=N,cpu=S] --ttl 20m [--key F] [--parent-cert F] [--out F]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (every dimension `delegate` names: under strict anchored roots a root enters only this way)\n\
     \x20 delulu grants    adopt <cert>.. [--anchor HEX].. | pubkey [--key F]   (federation: mint offline, adopt locally)\n\
     \x20 delulu grants    receipt --for FINGERPRINT --ttl 1h [--key F] [--out F] | renew <receipt> [--anchor HEX]..\n\
     \x20 delulu grants    diff <old.grants> <new.grants> | diff <g_OLD> <g_NEW>   (P9-02: what a change of authority ADDS —\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 effect, scope, special-use, device and budget reach; two grant files, one grant a line, or two\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 lease nodes through their broker; exit 1 when it adds any, 0 when none)\n\
     \x20 delulu grants    propose <report.json> [--node g_ID]   (P9-03: the narrowest grant for the call a refused run was\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 refused at, from its `run --report-out` report and the program's source — that call's own requirement;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 exit 1 when there is none to propose, and why; with `--node`, FILED with the broker as the request of\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 that node — the one the refused run held — and nothing is granted until it is approved)\n\
     \x20 delulu grants    proposals | approve <pp_ID> --parent g_ID [--ttl 1h] [--owner CODE] | reject <pp_ID> --reason \"..\"\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (an approval delegates, under the approver's own node, the proposer's authority and what it asked —\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 bounded by ⊑, so a node cannot approve its own widening — and prints a lease token for the re-run;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 a rejection's reason is kept for the proposer, in `grants proposals`)\n\
     \x20 delulu grants    auto-approve --parent g_ID [--ttl 1h]   (approves, under the standing node g_ID, every pending proposal\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 whose mint is within it, and leaves each other one pending with what it adds beyond the node; never\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 guarded authority — it takes no owner code; exit 1 when one is left pending)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--json]  (every grants verb)\n\
     \x20 delulu guard     status | policy [show | set <class:pattern> <tier> | unset <class:pattern>] | bypass on|off  [--owner CODE]\n\
     \x20 delulu guard     request <g_ID> --use <class:pattern>.. --why \"..\" | pending | permits [revoke <id> --owner CODE]\n\
     \x20 delulu guard     approve <req-id> --owner CODE [--ttl D] [--uses N] [--comment \"..\"] | deny <req-id> --owner CODE --comment \"..\"\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--json]  (every guard verb)\n\
     \x20 delulu secrets   set NAME VALUE | list [--state-dir DIR] [--json]  (broker-resident secrets)\n\
     \x20 delulu fix       <file.delulu> [--dry-run] [--json] [--accept-widening <repair-id>]...\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (applies the checker's own typed repairs; a repair that would WIDEN what the program\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 may do is never applied unless you name it, and there is no accept-all flag)\n\
     \x20 delulu edit      <file.delulu> --expect-hash H (--edits JSON|@F | --node ID --with TEXT|@F)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--dry-run] [--if-checks] [--json]   (a checked edit: refused unless the file's blake3 is\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 still H; byte ranges in the repair shape, or one fn/type replaced by its Atlas id and\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 formatted; the result is checked and the answer carries the new hash)\n\
     \x20 delulu fmt     <file-or-dir>... [--check] [--json] | --stdin | --migrate 0.7 <file-or-dir>...\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (one canonical style, zero options; --check exits 1 on unformatted; unparseable files are refused)\n\
     \x20 delulu test      [paths|patterns]... [--json] [--seed N]   (authority-isolated tests; each holds only its declared, ceiling-bounded row)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--test-authority 'effects = [\"Write\"]']..  (a ceiling in the manifest's [test-authority] syntax:\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 inside a package it may only narrow the package's; for a file outside one it is the only ceiling)\n\
     \x20 delulu lsp       (LSP 3.17 over stdio — one server for every editor and agent IDE; analysis only)\n\
     \x20 delulu mcp       (a Model Context Protocol server over stdio — the compiler, authority, Atlas, sandbox\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 preview and, in the source tree, the Survey, as tools; READ-ONLY: it never runs, grants or loads)\n\
     \x20 delulu locale    add <file.dpx> [--yes] | remove <name> | list [--json]   (catalog plugins: verified-class, ZERO authority, prose only)\n\
     \x20 delulu morph     list | info <id> | check <file.toml> | render <file> (--to <id> | --to-canonical) [--json]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (surface keyword skins: human languages or AI-compact profiles; the program is unchanged)\n\
     \x20 delulu keygen    [--name N] [--dangerously-allow-insecure-perms] [--json]   (mint an ed25519 signing key in ~/.delulu/keys)\n\
     \x20 delulu sign      <artifact> [--key-name N] [--hybrid] [--unstable] [--json]   (--key-name: the name a key was minted under)\n\
     \x20 delulu verify-sig <artifact> [--key HEX] [--require-hybrid] [--unstable] [--json]\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 (detached .sig over .dwx/.dpx/tarballs; a hybrid .sig and --require-hybrid touch post-quantum\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 ML-DSA-65 and need --unstable — unaudited, pre-KAT, refused as DL1910 without it)\n\
     \x20 delulu publish   --dry-run <pkg-dir> [--index DIR] [--registry URL] [--json]   (validate manifest + semver-authority + signature; no upload)\n\
     \x20 delulu add       <pkg> --index DIR                   (resolve + show authority from the index line, no download)\n\
     \x20 delulu add       --path <dir> [--accept-authority] [--json]   (declare a dependency on the package\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 beside yours; the pin is COMPUTED from it, and a dependency that needs an effect is\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 shown and refused until you accept it — granting authority stays a person's decision)\n\
     \x20 delulu login     --registry URL --token VALUE [--json] (store a scoped publish token; never echoed)\n\
     \x20 delulu deploy    plan --service NAME=PKG_DIR --env ENVFILE.toml [--json]   (check each service's effects and requests against the environment profile;\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 DL1909 when one exceeds it, naming the call — scopes decided as `authority --within` decides them)\n\
     \x20 delulu fleet     <verb>                              (fleet-level device/lease operations — see `delulu fleet` for the verb list)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 update <artifact> --members N --approved F --previous H [--fail-health-at I] [--json]\n\
     \x20 delulu explain   <DLxxxx | E-REVOKE | E-GUARD | E-ATLAS | E-PALETTE | E-PLUGIN | E-ACTOR | E-SANDBOX> [--json]\n\
     \x20 delulu doctor    [--check] [--json]  (is this machine healthy? inside the source tree, is\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 the repository map current and sound? regenerates it when behind; --check never writes)\n\
     \x20 delulu skill     [--json]   (the Agent Skill for this tool — the same bytes as\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 skills/delulu/SKILL.md, embedded, so it reads outside the checkout too)\n\
     \x20 delulu toolchain [--json]   (this toolchain as data: every command with the options its help\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 documents, the ten effects, the grant grammar, the primitive table, budgets, sandbox\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 levels and profiles, every diagnostic code — read from the binary's own tables)\n\
     \x20 delulu schema    [<name>] [--json] | validate <name> <file.json> [--json]   (the JSON Schema of an\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 output — envelope, diagnostic, repair, authority, atlas, sandbox, policy, run-report,\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 toolchain, edit, chain — closed, so every field is named; `validate` checks a file against one)\n\
     \x20 delulu examples  [--json]   (the shipped example programs — each checks, with the authority report\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 `authority` prints for it and the `run` line its grants spell; embedded, so it reads anywhere)\n\
     \x20 delulu completions <bash|zsh|fish|powershell>   (a completion script on stdout; the command\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 list it carries is generated from this help, so the two cannot disagree)\n\
     \x20 global:          [--color never|always|auto] [--theme default|bright|mono]  (envs DELULU_COLOR, DELULU_THEME, NO_COLOR)\n\
     \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20 [--locale en-US|delulu-slang]  (env DELULU_LOCALE; human prose only — codes & JSON never change)\n\
     \n\
     `delulu authority` prints the compiler-computed answer to \"what can this program do?\"\n\
     `delulu authority --grants` prints the exact `--grant` flags a program needs to run — a requirement, not a permission (an UPPERCASE word is a placeholder you fill in).\n\
     `delulu authority --diff` compares two lockfile states and reports authority widening.\n\
     `delulu why <Effect>` explains, at function granularity, why a program can perform an\n\
     effect — the shortest chain of calls from `main` down to the function that performs it.\n\
     `delulu audit` reads the broker's hash-chained audit log (observability, not enforcement);\n\
     `verify` recomputes the whole chain and reports DL1405 at the first broken record.\n\
     `delulu build` resolves path dependencies and verifies each dependency's authority against\n\
     its pin (DL1001); `delulu lock` writes delulu.lock and enforces the semver-authority law\n\
     (DL1003 — authority never widens silently across versions)."
}

/// `delulu fmt --migrate 0.7 <file-or-dir>… [--json]` — invariant 37 (Stage 7): `consume` and
/// `recover` became keywords in v0.7; this renames every pre-0.7 identifier use to `consume_` /
/// `recover_` (the exact repair DL1608 carries), corpus-wide and in place. Token-stream based:
/// strings and comments are untouched because they are not identifier tokens. v0.7 ships ONLY
/// this migration form — a general formatter is out of scope (build-order deviation 6).
/// Expand directories to their `.delulu` files, recursively, deterministically.
fn collect_delulu_files(p: &std::path::Path, out: &mut Vec<std::path::PathBuf>) -> std::io::Result<()> {
    if p.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(p)?.collect::<Result<Vec<_>, _>>()?.into_iter().map(|e| e.path()).collect();
        entries.sort();
        for e in entries {
            collect_delulu_files(&e, out)?;
        }
    } else if p.extension().and_then(|e| e.to_str()) == Some("delulu") {
        out.push(p.to_path_buf());
    }
    Ok(())
}

/// The two formatter laws, verified inline on EVERY run before any byte is written
/// (spec §4): identity (fingerprint + comment sequence) and idempotence. A violation is
/// DL1702 — compiler-bug class — and the file is NOT touched: fmt never corrupts code.
pub(crate) fn fmt_laws_ok(src: &str, out: &str) -> Result<(), &'static str> {
    use delulu_syntax::fmt::{ast_fingerprint, comment_sequence, format_source};
    let (m1, _) = delulu_syntax::parse_file(0, src);
    let (m2, d2) = delulu_syntax::parse_file(0, out);
    if d2.iter().any(|d| d.is_error()) {
        return Err("the formatted output no longer parses");
    }
    if ast_fingerprint(&m1) != ast_fingerprint(&m2) {
        return Err("the formatted output changed the program (identity law)");
    }
    if comment_sequence(src) != comment_sequence(out) {
        return Err("the formatted output moved or lost a comment");
    }
    match format_source(0, out) {
        Ok(again) if again == out => Ok(()),
        _ => Err("formatting is not idempotent on this file"),
    }
}

fn cmd_fmt(args: &[String]) -> i32 {
    let mut migrate: Option<String> = None;
    let mut json = false;
    let mut check = false;
    let mut stdin = false;
    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--migrate" => {
                i += 1;
                migrate = args.get(i).cloned();
            }
            "--json" => json = true,
            "--check" => check = true,
            "--stdin" => stdin = true,
            other => paths.push(std::path::PathBuf::from(other)),
        }
        i += 1;
    }

    match migrate.as_deref() {
        Some("0.7") => {
            if paths.is_empty() {
                eprintln!("delulu fmt --migrate 0.7 needs at least one file or directory");
                return 2;
            }
            let mut files = Vec::new();
            for p in &paths {
                if !p.exists() {
                    eprintln!("error: no such file or directory: {}", p.display());
                    return 2;
                }
                if let Err(e) = collect_delulu_files(p, &mut files) {
                    eprintln!("error: {}", crate::cli::unreadable(&p, &e));
                    return 2;
                }
            }
            return cmd_fmt_migrate(files, json);
        }
        Some(v) => {
            eprintln!("error: unknown migration `{v}` — the only migration is `0.7` (consume/recover keywords)");
            return 2;
        }
        None => {}
    }

    // `--stdin`: editor/agent integration — format stdin to stdout, diagnostics to stderr.
    if stdin {
        use std::io::Read as _;
        let mut src = String::new();
        if std::io::stdin().read_to_string(&mut src).is_err() {
            eprintln!("error: stdin is not valid UTF-8");
            return 2;
        }
        return match delulu_syntax::fmt::format_source(0, &src) {
            Err(diags) => {
                let mut map = SourceMap::new();
                map.add_file("<stdin>", src.clone());
                print_diagnostics("fmt", &diags, &map, None, json);
                1
            }
            Ok(out) => {
                if let Err(why) = fmt_laws_ok(&src, &out) {
                    // DL1702 is compiler-bug class; per spec §10 it carries no repair.
                    let map = SourceMap::new();
                    let d = Diagnostic::error("DL1702", format!("formatter law violation: {why}"));
                    print_diagnostics("fmt", &[d], &map, None, json);
                    return 2;
                }
                std::print!("{out}");
                0
            }
        };
    }

    if paths.is_empty() {
        eprintln!("delulu fmt needs files/directories, `--stdin`, or `--migrate 0.7` (see usage)");
        return 2;
    }
    let mut files = Vec::new();
    for p in &paths {
        if !p.exists() {
            eprintln!("error: no such file or directory: {}", p.display());
            return 2;
        }
        // A FILE named explicitly is a request about that file. `collect_delulu_files` keeps only
        // `*.delulu`, so `fmt notes.txt` and `fmt app.dwx` used to walk away with "reformatted 0
        // file(s)" and exit 0 — nothing done, success reported, on an argument the user chose
        // deliberately (campaign finding C66, the C26 class). A DIRECTORY is different: filtering is
        // the whole point of walking one, and a tree with no `.delulu` in it is not a mistake.
        if p.is_file() && p.extension().and_then(|e| e.to_str()) != Some("delulu") {
            eprintln!("error: `{}` is not a `.delulu` source file, so `fmt` has nothing to do with it", p.display());
            if looks_like_dwx(&p.display().to_string()) {
                eprintln!("note: that is a compiled `.dwx` artifact — format the source it was built from");
            }
            return 2;
        }
        if let Err(e) = collect_delulu_files(p, &mut files) {
            eprintln!("error: {}", crate::cli::unreadable(&p, &e));
            return 2;
        }
    }

    let mut changed: Vec<String> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    let mut unchanged = 0usize;
    for f in &files {
        let src = match std::fs::read_to_string(f) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: {}", crate::cli::unreadable(&f, &e));
                return 2;
            }
        };
        match delulu_syntax::fmt::format_source(0, &src) {
            Err(diags) => {
                // Unparseable input is never "formatted" — surface the real diagnostics.
                let mut map = SourceMap::new();
                map.add_file(f.display().to_string(), src.clone());
                print_diagnostics("fmt", &diags, &map, None, false);
                refused.push(f.display().to_string());
            }
            Ok(out) => {
                if let Err(why) = fmt_laws_ok(&src, &out) {
                    let map = SourceMap::new();
                    let d = Diagnostic::error("DL1702", format!("formatter law violation on {}: {why}", f.display()));
                    print_diagnostics("fmt", &[d], &map, None, json);
                    return 2; // compiler-bug class: stop, write nothing further
                }
                if out == src {
                    unchanged += 1;
                } else if check {
                    changed.push(f.display().to_string());
                } else {
                    if let Err(e) = std::fs::write(f, &out) {
                        eprintln!("error: cannot write {}: {e}", f.display());
                        return 2;
                    }
                    changed.push(f.display().to_string());
                }
            }
        }
    }

    if json {
        let report = serde_json::json!({
            "delulu_version": env!("CARGO_PKG_VERSION"),
            "schema": 1,
            "command": "fmt",
            "mode": if check { "check" } else { "write" },
            "changed": changed,
            "unchanged": unchanged,
            "refused": refused,
            // The exit below is 1 exactly when `--check` found a file that would change or a file
            // the parser refused, so `summary.errors` counts those and nothing else: a verdict and
            // an exit code that disagree is the defect DRILL-001 is on record for.
            "summary": {
                "errors": if check { changed.len() } else { 0 } + refused.len(),
            },
        });
        print_success_envelope("fmt", report);
    } else if check {
        for f in &changed {
            println!("would reformat: {f}");
        }
        println!("fmt --check: {} would change, {} clean, {} refused (parse errors)", changed.len(), unchanged, refused.len());
    } else {
        println!(
            "fmt: reformatted {} file(s), {} already canonical, {} refused (parse errors)",
            changed.len(),
            unchanged,
            refused.len()
        );
    }
    if (check && !changed.is_empty()) || !refused.is_empty() {
        1
    } else {
        0
    }
}

/// `delulu fmt --migrate 0.7`: the Stage-7 keyword migration (invariant 37) — lexical
/// renames of pre-0.7 `consume`/`recover` identifiers, splice-based, never a reformat.
fn cmd_fmt_migrate(files: Vec<std::path::PathBuf>, json: bool) -> i32 {
    let mut total_renames = 0usize;
    let mut changed: Vec<String> = Vec::new();
    for f in &files {
        let src = match std::fs::read_to_string(f) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: {}", crate::cli::unreadable(&f, &e));
                return 2;
            }
        };
        let (tokens, _lex_diags) = delulu_syntax::lexer::lex(0, &src);
        let mut spans: Vec<(u32, u32, &'static str)> = tokens
            .iter()
            .filter_map(|t| match t.kind {
                delulu_syntax::token::TokenKind::KwConsume => Some((t.span.start, t.span.end, "consume_")),
                delulu_syntax::token::TokenKind::KwRecover => Some((t.span.start, t.span.end, "recover_")),
                _ => None,
            })
            .collect();
        if spans.is_empty() {
            continue;
        }
        // Splice back-to-front so earlier byte offsets stay valid.
        spans.sort_by_key(|s| std::cmp::Reverse(s.0));
        let mut out = src.clone();
        for (start, end, insert) in &spans {
            out.replace_range(*start as usize..*end as usize, insert);
        }
        if let Err(e) = std::fs::write(f, &out) {
            eprintln!("error: cannot write {}: {e}", f.display());
            return 2;
        }
        total_renames += spans.len();
        changed.push(f.display().to_string());
    }

    if json {
        let report = serde_json::json!({
            "migration": "0.7",
            "files_scanned": files.len(),
            "files_changed": changed,
            "renames": total_renames,
        });
        print_success_envelope("fmt", report);
    } else if total_renames == 0 {
        println!("migrate 0.7: nothing to do ({} file(s) scanned)", files.len());
    } else {
        println!(
            "migrate 0.7: renamed {} identifier(s) in {} file(s) (of {} scanned)",
            total_renames,
            changed.len(),
            files.len()
        );
    }
    0
}

/// The `[test-authority]` package ceiling (spec §5.1): effects + fs.read scopes every
/// test's declared row must fit inside (DL1703 otherwise). Absent table = PURE — the
/// couldn't-tell default grants nothing (invariant 41).
#[derive(Clone)]
struct TestCeiling {
    effects: Vec<String>,
    fs_read: Vec<String>,
    /// Given with `--test-authority` (D-NE-17) rather than read from a manifest: a refusal names
    /// the ceiling that actually applied.
    from_flag: bool,
    /// No package encloses the file and no flag was given (A22): the ceiling is empty because nothing set one, and a
    /// refusal says that and names the flag, not a `delulu.toml` that does not exist.
    no_package: bool,
}

/// Why `row` is wider than `ceiling`, or `None` when it fits (D-NE-17). An effect must be one the
/// ceiling names; an `fs.read` scope must lie inside one of the ceiling's, decided on the
/// CANONICAL paths — a lexical comparison would let `./fixtures/../..` or a link walk out of it.
/// A scope that does not exist cannot be shown to lie inside anything, so it is refused.
fn test_ceiling_excess(row: &TestCeiling, ceiling: &TestCeiling) -> Option<String> {
    if let Some(e) = row.effects.iter().find(|e| !ceiling.effects.contains(e)) {
        return Some(format!("effect `{e}` is not in {:?}", ceiling.effects));
    }
    let roots: Vec<std::path::PathBuf> = ceiling.fs_read.iter().filter_map(|r| std::fs::canonicalize(r).ok()).collect();
    for p in &row.fs_read {
        let Ok(cp) = std::fs::canonicalize(p) else {
            return Some(format!("fs.read `{p}` does not exist, so it cannot be shown to lie inside {:?}", ceiling.fs_read));
        };
        if !roots.iter().any(|r| cp.starts_with(r)) {
            return Some(format!("fs.read `{p}` is not inside {:?}", ceiling.fs_read));
        }
    }
    None
}

fn test_ceiling(dir: &std::path::Path) -> TestCeiling {
    let read = std::fs::read_to_string(dir.join("delulu.toml")).ok();
    // A manifest that cannot be read, or that says something else than it means, permits a test nothing. A comment used to
    // widen this ceiling: it was read line by line, and split at each comma (MANIFEST-READ-1).
    let tests = read.and_then(|t| delulu_check::manifest::read_declared(&t).ok()).map(|d| d.tests).unwrap_or_default();
    TestCeiling { effects: tests.effects, fs_read: tests.fs_read, from_flag: false, no_package: false }
}

/// One `[test-authority]` line — `effects = ["Write"]` or `fs.read = ["./fixtures"]` — applied to
/// `ceiling`, for `delulu test --test-authority` (D-NE-17). `Err` names what was not understood.
fn test_authority_line(line: &str, ceiling: &mut TestCeiling) -> Result<(), String> {
    let Some((k, v)) = line.split_once('=') else {
        return Err(format!("`{line}` is not `effects = [..]` or `fs.read = [..]`"));
    };
    let items: Vec<String> = v
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .filter_map(|s| {
            let s = s.trim().trim_matches('"').to_string();
            (!s.is_empty()).then_some(s)
        })
        .collect();
    match k.trim() {
        "effects" => ceiling.effects = items,
        "fs.read" => ceiling.fs_read = items,
        other => return Err(format!("`{other}` is not a [test-authority] key (effects, fs.read)")),
    }
    Ok(())
}

/// The `[test-authority]` ceiling of a package reached by path (P1-F4): its `fs.read` entries are
/// relative to the PACKAGE, as they are when `delulu test` runs inside it, not to wherever the
/// command was typed.
fn package_test_ceiling(dir: &std::path::Path) -> TestCeiling {
    let mut c = test_ceiling(dir);
    if dir != std::path::Path::new(".") {
        c.fs_read = c
            .fs_read
            .iter()
            .map(|p| if std::path::Path::new(p).is_absolute() { p.clone() } else { dir.join(p).display().to_string() })
            .collect();
    }
    c
}

/// `ceiling` without the folders outside the package at `dir`. TEST-READ-1 (D-V2-252): a manifest is its author's word, and
/// `fs.read = ["/"]` in a downloaded package let its tests read the machine's files into the log with no grant from whoever
/// ran them, beside an `authority` that said *pure*. The person running them names such a folder, with `--test-authority`.
fn own_reads_only(dir: &std::path::Path, mut ceiling: TestCeiling) -> TestCeiling {
    let Ok(home) = std::fs::canonicalize(dir) else {
        ceiling.fs_read.clear();
        return ceiling;
    };
    ceiling.fs_read.retain(|p| {
        // Judged as the grant will be read: its `..` taken off by their spelling first, then resolved. `nothere/../../..` could
        // not be resolved as written, was left as harmless, and granted the root of the disk (D-V2-253). What cannot be told
        // is not given.
        let granted = delulu_runtime::prim::granted_root(p);
        let own = delulu_runtime::prim::resolve_for_decision(&granted).is_some_and(|p| p.starts_with(&home));
        if !own {
            eprintln!(
                "note: [test-authority] of `{}` asks to read `{}`, outside the package: its tests may not, unless you allow it \
                 with --test-authority 'fs.read = [\"…\"]'",
                delulu_diag::terminal_line(&dir.display().to_string()),
                delulu_diag::terminal_line(p)
            );
        }
        own
    });
    ceiling
}

/// The package whose `[test-authority]` ceiling governs `path`: the nearest directory at or above it
/// holding a `delulu.toml`, found on the RESOLVED path — the same `canonicalize` the containment
/// code trusts, so a link, a `..` spelling or another letter case cannot reach a file by a route
/// that skips its package. Each governing package enters `ceilings` once; the index is returned,
/// or `None` when no package encloses the file (then it is pure unless `--test-authority` says).
fn enclosing_test_ceiling(path: &std::path::Path, ceilings: &mut Vec<(std::path::PathBuf, TestCeiling)>) -> Option<usize> {
    let resolved = std::fs::canonicalize(path).ok()?;
    let dir = resolved.ancestors().skip(1).find(|d| d.join("delulu.toml").is_file())?;
    let is_here = std::env::current_dir().ok().and_then(|d| std::fs::canonicalize(d).ok()).is_some_and(|h| h == dir);
    // `canonicalize` spells a Windows path `\\?\D:\…`; the ceiling's scopes are joined onto it and
    // handed to the runtime, which expects the ordinary spelling of the same directory.
    let text = dir.to_string_lossy();
    let dir = match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => std::path::PathBuf::from(rest),
        _ => dir.to_path_buf(),
    };
    if let Some(i) = ceilings.iter().position(|(d, _)| *d == dir) {
        return Some(i);
    }
    // The package the command runs inside keeps its scopes exactly as written (`./fixtures`), as
    // before: the broker session is issued with those spellings, and a per-file child must match.
    let c = if is_here { package_test_ceiling(std::path::Path::new(".")) } else { package_test_ceiling(&dir) };
    ceilings.push((dir.clone(), c));
    Some(ceilings.len() - 1)
}

/// Where a test is written: its file label, its `FileId` in the run's source map, its name span.
type TestLocation = (String, delulu_diag::FileId, delulu_diag::Span);

/// Whether an argument of `delulu test` that is not on disk was meant as a path (RW 6.51): it has a path separator,
/// or a source file's extension, or is a directory's own name. Anything else is a filter on test names.
fn names_a_path(arg: &str) -> bool {
    let lower = arg.to_ascii_lowercase();
    arg.contains('/')
        || arg.contains('\\')
        || lower.ends_with(".delulu")
        || lower.ends_with(".solulu")
        || arg == "."
        || arg == ".."
}

/// One program `delulu test` was asked to run, after it was read and checked and before any test runs (RW 6.51):
/// the filters are held against every program's tests first, so a filter that matches none stops the run whole.
enum TestUnit {
    /// It did not check. Its report and its diagnostics, kept in the order the programs were named.
    Failed {
        report: Json,
        diags_json: Vec<Json>,
    },
    Ready(Box<ReadyTests>),
}

/// A checked program whose tests can run.
struct ReadyTests {
    map: SourceMap,
    module: delulu_syntax::ast::Module,
    ceiling: TestCeiling,
    /// What its broker node is called under a test session.
    holder: String,
    /// A package runs flattened: where each of its ROOT package's tests is written — its name, file, id and span. A
    /// dependency's tests are not this run's, are not in the list, and are skipped. `None` for a loose file, whose
    /// every test is its own.
    ///
    /// One entry for each test of the flattened program, in its order: two tests may share a name (TEST-NAME-1).
    written: Option<Vec<Option<TestLocation>>>,
    label: String,
    id: delulu_diag::FileId,
}

impl ReadyTests {
    /// Where `t` is written, or `None` for a test that is not this run's to run.
    fn locate(&self, at: usize, t: &delulu_syntax::ast::TestDecl) -> Option<TestLocation> {
        match &self.written {
            Some(written) => written.get(at).cloned().flatten(),
            None => Some((self.label.clone(), self.id, t.name_span)),
        }
    }

    /// The names of the tests this run would run from this program, before any filter.
    fn test_names(&self) -> impl Iterator<Item = &str> {
        tests_of(&self.module).enumerate().filter(|(at, t)| self.locate(*at, t).is_some()).map(|(_, t)| t.name.as_str())
    }
}

/// A module's `test` blocks, in its order.
fn tests_of(module: &delulu_syntax::ast::Module) -> impl Iterator<Item = &delulu_syntax::ast::TestDecl> {
    module.items.iter().filter_map(|item| match item {
        delulu_syntax::ast::Item::Test(t) => Some(t),
        _ => None,
    })
}

/// What one `delulu test` invocation accumulates across the programs it runs.
struct TestRunState {
    json: bool,
    patterns: Vec<String>,
    seed_base: u64,
    reports: Vec<Json>,
    diags_json: Vec<Json>,
    failed: usize,
    passed: usize,
}

/// Run the `test` items of one checked program. `locate` answers where each test is written (the
/// file label, its `FileId` in `map`, and its name span), or `None` to skip it. A loose file
/// locates to itself; a package (P1-F4) runs flattened and locates each test to its own module.
fn run_module_tests(
    st: &mut TestRunState,
    map: &SourceMap,
    module: &delulu_syntax::ast::Module,
    ceiling: &TestCeiling,
    locate: &dyn Fn(usize, &delulu_syntax::ast::TestDecl) -> Option<TestLocation>,
) {
    for (at, t) in tests_of(module).enumerate() {
        if !st.patterns.is_empty() && !st.patterns.iter().any(|p| t.name.contains(p.as_str())) {
            continue;
        }
        // Where the test is WRITTEN — its own file and span, even when it runs inside a flattened
        // package — or `None` for a test that is not this run's to run (a dependency's).
        let Some((file, id, name_span)) = locate(at, t) else { continue };
        let declared: Vec<String> =
            t.row.iter().flat_map(|r| r.effects.iter()).filter_map(|p| p.segs.last().map(|s| s.name.clone())).collect();

        // DL1703: the test's declared row must fit the package ceiling.
        if let Some(excess) = declared.iter().find(|e| !ceiling.effects.iter().any(|c| c == *e)) {
            // A22 (the agent test campaign): a file no package encloses has no `delulu.toml` to widen; its ceiling is the
            // flag's or none, and the refusal says so.
            let (whose, label) = if ceiling.from_flag {
                ("the --test-authority ceiling", "narrow the row, or widen --test-authority — a real review decision".to_string())
            } else if ceiling.no_package {
                (
                    "no package encloses this file, so its tests hold no effect unless --test-authority names one; the ceiling",
                    format!("narrow the row, or pass --test-authority 'effects = [\"{excess}\"]' — a real review decision"),
                )
            } else {
                (
                    "the package [test-authority] ceiling",
                    "narrow the row, or widen delulu.toml's [test-authority] — a real review decision".to_string(),
                )
            };
            let d = Diagnostic::error(
                "DL1703",
                format!("test \"{}\" declares effect `{excess}` but {whose} allows only {:?}", t.name, ceiling.effects),
            )
            .with_span(delulu_diag::Span::new(id, name_span.start, name_span.end), label);
            if st.json {
                st.diags_json.extend(diagnostics_json(std::slice::from_ref(&d), map));
            } else {
                print_diagnostics("test", std::slice::from_ref(&d), map, None, false);
            }
            st.reports.push(json!({
                "name": t.name, "file": file.clone(),
                "status": "fail",
                "failure": {
                    "code": "DL1703",
                    "message": format!("DL1703: effect `{excess}` exceeds the test ceiling"),
                },
                "effects_traced": [],
            }));
            st.failed += 1;
            continue;
        }
        // Actor tests are post-v0.8 (build-order §5): refuse clearly, never half-run.
        if declared.iter().any(|e| e == "Async") {
            st.reports.push(json!({
                "name": t.name, "file": file.clone(), "status": "fail",
                "failure": { "message": "actor (Async) tests are not supported by the v0.8 runner — build-order §5" },
                "effects_traced": [],
            }));
            st.failed += 1;
            continue;
        }

        // Deterministic by default: fixed clock; rand seeded by (--seed ⊕ name hash).
        let name_hash: u64 = t.name.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
        delulu_runtime::set_fixed_clock_ms(Some(0));
        delulu_runtime::set_rand_seed(st.seed_base ^ name_hash);

        // Grants derive from the DECLARED row bounded by the ceiling — a pure test
        // holds nothing at all (invariant 41).
        let mut g = Grants {
            console: declared.iter().any(|e| e == "Write"),
            clock: declared.iter().any(|e| e == "Clock"),
            rand: declared.iter().any(|e| e == "Rand"),
            ..Grants::default()
        };
        if declared.iter().any(|e| e == "Read") {
            g.fs_read.extend(ceiling.fs_read.iter().cloned());
        }

        let sink = delulu_runtime::TraceSink::new();
        let row = std::sync::Arc::new(declared.iter().cloned().collect());
        let interp = Interp::new(module).with_trace(sink.clone()).with_row(row);
        delulu_runtime::set_capture(true);
        let t0 = std::time::Instant::now();
        let outcome = interp.run_test_body(&t.body, Value::Root(std::rc::Rc::new(g.build_root())));
        let ms = t0.elapsed().as_millis() as u64;
        let output = delulu_runtime::take_capture().unwrap_or_default();

        let mut traced: Vec<String> = sink.records().iter().map(|r| r.effect.clone()).collect();
        traced.sort();
        traced.dedup();

        let (start_l, start_c) = map.position(id, name_span.start);
        let mut entry = json!({
            "name": t.name, "file": file.clone(),
            "span": { "line": start_l, "col": start_c },
            "ms": ms, "effects_traced": traced,
        });
        match outcome {
            Ok(_) => {
                entry["status"] = json!("pass");
                st.passed += 1;
                if !st.json {
                    ok_line!("ok: test \"{}\" ({} ms)", delulu_diag::terminal_line(&t.name), ms);
                }
            }
            Err(fault) => {
                let status = if fault.code == "DL1707" { "fail" } else { "panic" };
                entry["status"] = json!(status);
                // deviation 5: assert_eq's symmetric `a` != `b` maps to actual/expected.
                let mut failure = json!({ "code": fault.code, "message": fault.message });
                let ticks: Vec<&str> = fault.message.split('`').skip(1).step_by(2).collect();
                if fault.code == "DL1707" && ticks.len() == 2 {
                    failure["actual"] = json!(ticks[0]);
                    failure["expected"] = json!(ticks[1]);
                }
                entry["failure"] = failure;
                st.failed += 1;
                if !st.json {
                    // TERMINAL-TEXT-1: the name and the fault are the program's strings; one line each.
                    eprintln!(
                        "FAIL: test \"{}\" — {} ({} ms)",
                        delulu_diag::terminal_line(&t.name),
                        delulu_diag::terminal_line(&fault.message),
                        ms
                    );
                    if !output.is_empty() {
                        eprintln!("  captured output:\n{}", delulu_diag::terminal_safe(&output));
                    }
                }
            }
        }
        st.reports.push(entry);
    }
}

/// `delulu test [paths|patterns] [--json] [--seed N]` — the authority-isolated test
/// runner (Stage 8, phase 8g; spec §5). Deterministic by default (fixed clock, per-name
/// rand seed), `--trace-effects` semantics ALWAYS on: each test's actual effect list is
/// part of its report even when it passes. Under a reachable broker daemon, the run
/// executes inside a `test-session` broker node with per-file children, transitively
/// revoked at session end (build-order deviation 15 for the embedded fallback).
fn cmd_test(rest: &[String]) -> i32 {
    // PS-B-06: a test runs the program's code, so a host that requires the sandbox refuses it here,
    // before a line is read. There is no sandboxed `test` yet and a ticket opens one `run`.
    if let Err(code) = crate::breakglass::gate("test", false, None, None) {
        return code;
    }
    let mut json = false;
    let mut seed_flag: Option<u64> = None;
    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    let mut patterns: Vec<String> = Vec::new();
    // D-NE-17: `--test-authority <row>`, repeatable, one manifest `[test-authority]` line each.
    let mut authority_rows: Vec<String> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--json" => json = true,
            "--test-authority" => {
                i += 1;
                let Some(v) = rest.get(i) else {
                    eprintln!("error: `test` was given an option with no value: --test-authority");
                    eprintln!("  nothing was done — running on the default instead would silently ignore what you asked for");
                    return 2;
                };
                authority_rows.push(v.clone());
            }
            s if s.starts_with("--test-authority=") => authority_rows.push(s["--test-authority=".len()..].to_string()),
            "--seed" => {
                i += 1;
                // RW 6.49: a missing or unreadable seed ran the tests unseeded, as though none was asked for.
                let Some(v) = rest.get(i) else {
                    eprintln!("error: `test` was given an option with no value: --seed");
                    eprintln!("  nothing was done — running on the default instead would silently ignore what you asked for");
                    return 2;
                };
                let Ok(n) = v.parse() else {
                    eprintln!("error: `test` was given a value it cannot read: --seed `{v}`");
                    eprintln!("  nothing was done — running on the default instead would silently ignore what you asked for");
                    return 2;
                };
                seed_flag = Some(n);
            }
            // An unknown option is refused rather than dropped: a mistyped `--seed` or `--filter`
            // used to run the whole suite unfiltered and report success. One dash or two (RW 6.78, 3):
            // `test -v` was read as a filter on test names, matched none, and exited 0.
            other if other.starts_with('-') => {
                eprintln!("error: `test` does not know the option `{other}`");
                eprintln!("  nothing was done — an option nobody understood is refused, never ignored");
                eprintln!("note: `delulu test --help` lists what this command accepts");
                return 2;
            }
            other => {
                let p = std::path::PathBuf::from(other);
                if p.exists() {
                    paths.push(p);
                } else if names_a_path(other) {
                    // RW 6.51: a path that is not there was read as a filter on test names, matched none, and the
                    // run was green — `0 passed, 0 failed`, exit 0, for a mistyped file.
                    eprintln!("error: `test` was given a path that does not exist: `{other}`");
                    eprintln!("  nothing was run — a path that names nothing is refused, never read as a filter on test names");
                    return 2;
                } else {
                    patterns.push(other.to_string());
                }
            }
        }
        i += 1;
    }
    if paths.is_empty() {
        // Inside a package, bare `delulu test` means "test this package" (NE-09).
        //
        // `delulu new hello` scaffolds a package whose one test lives in `src/main.delulu`, prints
        // `delulu test .` in its own next steps — and bare `delulu test` then exited **2** with
        // "no ./tests directory here". The first command a new user runs after the scaffold said
        // the scaffold was wrong. `new_cli.rs` had recorded the trap and fixed the printed
        // instructions rather than the default, which left the tool disagreeing with every other
        // package tool a person arrives with.
        //
        // The package is the target because that is what `delulu test .` already collected: every
        // `.delulu` under it, `tests/` included, so a package that keeps its tests in `tests/` runs
        // at least what it ran before. Outside a package there is nothing to infer and the refusal
        // is unchanged — guessing a directory would be worse than asking.
        let here = std::path::Path::new(".");
        let tests_dir = std::path::PathBuf::from("tests");
        if here.join("delulu.toml").is_file() {
            paths.push(here.to_path_buf());
        } else if tests_dir.is_dir() {
            paths.push(tests_dir);
        } else {
            eprintln!("error: `delulu test` needs test files/directories (no `delulu.toml` and no ./tests directory here)");
            eprintln!("note: `delulu test <file|dir>`, or run it inside a package");
            return 2;
        }
    }
    // P1-F4: a package directory is tested as the PACKAGE — every module resolved and checked as
    // one program, then run flattened, exactly as `run <package-dir>` executes it. It used to be
    // walked as a folder of loose files, so a module calling a name another module exports was
    // `check-failed` (`delulu test examples/greeter`). Any other `.delulu` file under it (a
    // `tests/` folder) is still tested on its own, as before, under the package's ceiling.
    // Every test file is governed by its NEAREST ENCLOSING package's `[test-authority]` ceiling,
    // however it was reached — by the package folder, from inside, by its own path, or by a `..`
    // spelling (head-chef verification of P1-F: a file reached by its own path from outside escaped
    // its package's ceiling). `ceilings` holds each governing package once, by resolved directory;
    // a file or package names it by index, and `None` means no package encloses it (pure).
    let mut ceilings: Vec<(std::path::PathBuf, TestCeiling)> = Vec::new();
    let mut files: Vec<(std::path::PathBuf, Option<usize>)> = Vec::new();
    let mut packages: Vec<(std::path::PathBuf, delulu_check::deps::Workspace, Option<usize>)> = Vec::new();
    for p in &paths {
        let mut found = Vec::new();
        if let Err(e) = collect_delulu_files(p, &mut found) {
            eprintln!("error: {}", crate::cli::unreadable(&p, &e));
            return 2;
        }
        let mut modules: Vec<std::path::PathBuf> = Vec::new();
        if p.is_dir() && p.join("delulu.toml").is_file() {
            let ws = delulu_check::deps::resolve_workspace(p);
            modules = ws.modules.iter().filter_map(|m| std::fs::canonicalize(&m.unit.path).ok()).collect();
            let governs = enclosing_test_ceiling(&p.join("delulu.toml"), &mut ceilings);
            packages.push((p.clone(), ws, governs));
        }
        for f in found {
            if std::fs::canonicalize(&f).is_ok_and(|c| modules.contains(&c)) {
                continue;
            }
            let governs = enclosing_test_ceiling(&f, &mut ceilings);
            files.push((f, governs));
        }
    }
    let ceiling = test_ceiling(std::path::Path::new("."));
    let pure = TestCeiling { effects: Vec::new(), fs_read: Vec::new(), from_flag: false, no_package: true };

    // D-NE-17 (the owner, 2026-09-18): `--test-authority <row>` is a test ceiling given on the
    // command line, in the manifest's own `[test-authority]` syntax. Inside a package it may only
    // NARROW that package's ceiling — a wider row is refused, with DL1703, before any test runs.
    // For a file outside any package it is the only ceiling there is. Either way a test still holds
    // exactly its declared row, bounded by the ceiling (invariant 41): the flag is a ceiling, never
    // a grant.
    let flag_ceiling = if authority_rows.is_empty() {
        None
    } else {
        let mut c = TestCeiling { effects: Vec::new(), fs_read: Vec::new(), from_flag: true, no_package: false };
        for row in &authority_rows {
            if let Err(e) = test_authority_line(row, &mut c) {
                eprintln!("error: bad --test-authority: {e}");
                eprintln!("note: it takes a [test-authority] line, e.g. --test-authority 'effects = [\"Write\"]'");
                return 2;
            }
        }
        Some(c)
    };
    if let Some(fc) = &flag_ceiling {
        for (dir, pc) in &ceilings {
            if let Some(why) = test_ceiling_excess(fc, pc) {
                let d = Diagnostic::error(
                    "DL1703",
                    format!(
                        "--test-authority is wider than the [test-authority] ceiling of the package `{}`: {why} \
                         — on the command line a package's test ceiling may be narrowed, never widened",
                        dir.display()
                    ),
                );
                print_diagnostics("test", std::slice::from_ref(&d), &SourceMap::new(), None, json);
                return 1;
            }
        }
    }
    let ceiling = flag_ceiling.clone().unwrap_or(ceiling);
    // The ceiling that bounds a unit: the flag's when given (checked above to narrow every package
    // it applies to), else the enclosing package's, else none at all.
    let governing = |ix: Option<usize>| -> TestCeiling {
        match (&flag_ceiling, ix) {
            (Some(fc), _) => fc.clone(),
            (None, Some(i)) => own_reads_only(&ceilings[i].0, ceilings[i].1.clone()),
            (None, None) => pure.clone(),
        }
    };

    // NE-08: the envelope said `{"file": …, "status": "check-failed"}` and the DL render went to
    // **stderr**, so the machine channel named a failure and withheld its cause; a ceiling failure
    // carried a message string with the code spliced into prose and no span, code field or repair.
    // The diagnostics belong where the contract says diagnostics live, and under `--json` nothing
    // human-rendered goes to stderr at all.
    let mut st = TestRunState {
        json,
        patterns,
        seed_base: seed_flag.unwrap_or(0xDE1),
        reports: Vec::new(),
        diags_json: Vec::new(),
        failed: 0,
        passed: 0,
    };
    let t_all = std::time::Instant::now();

    // First every program is read and checked, and no test runs (RW 6.51): the filters are held against all of
    // them below, before the first test and before the broker is asked for a session.
    let mut units: Vec<TestUnit> = Vec::new();
    for (dir, ws, governs) in packages {
        let unit_ceiling = governing(governs);
        let label = dir.display().to_string();
        let mut diags: Vec<Diagnostic> = ws.diagnostics.clone();
        if !ws.modules.is_empty() {
            // A package's tests run its dependencies' code, so the supply-chain gate holds here as it does for `run`
            // (RUN-PIN-1).
            let program = delulu_check::deps::check_workspace(&ws);
            diags.extend(program.diagnostics.iter().cloned());
            diags.extend(delulu_check::deps::supply_chain_gate(&ws, &program));
        }
        if errors(&diags) > 0 {
            let mut diags_json = Vec::new();
            if st.json {
                diags_json.extend(diagnostics_json(&diags, &ws.source_map));
            } else {
                print_diagnostics("test", &diags, &ws.source_map, None, false);
            }
            let report = json!({ "file": label, "status": "check-failed", "errors": errors(&diags) });
            units.push(TestUnit::Failed { report, diags_json });
            continue;
        }
        let Some(first) = ws.modules.iter().find(|m| m.pkg == ws.root) else { continue };
        let entry = first.unit.name.clone();
        // Where each of the ROOT package's tests is written. A dependency's tests are not this
        // run's: they locate to nothing and are skipped.
        let written: Vec<Option<TestLocation>> = ws
            .modules
            .iter()
            .flat_map(|m| {
                tests_of(&m.unit.module)
                    .map(move |t| (m.pkg == ws.root).then(|| (m.unit.path.display().to_string(), m.unit.file, t.name_span)))
            })
            .collect();
        let modules: Vec<delulu_syntax::ast::Module> = ws.modules.iter().map(|m| m.unit.module.clone()).collect();
        let texts: Vec<_> = ws.modules.iter().map(|m| ws.source_map.file(m.unit.file).src.as_str()).zip(&modules).collect();
        let flat_src = delulu_check::flatten_sources(&entry, &texts);
        let module_count = ws.modules.len();
        let mut map = ws.source_map;
        let fid = map.add_file(format!("{label} (flattened for testing)"), flat_src.clone());
        let flat = delulu_check::check_flattened(fid, &flat_src, &modules.iter().collect::<Vec<_>>());
        if errors(&flat.diagnostics) > 0 {
            // The workspace accepted the program; flattening collided (the D61 limit `run` states).
            let mut diags_json = Vec::new();
            if st.json {
                diags_json.extend(diagnostics_json(&flat.diagnostics, &map));
            } else {
                print_diagnostics("test", &flat.diagnostics, &map, None, false);
                eprintln!(
                    "note: `{label}` checks clean as a {module_count}-module program, but two of its \
                     modules declare the same top-level name, and testing it flattens them into one \
                     scope (ruling D61) — rename one"
                );
            }
            let report = json!({ "file": label, "status": "check-failed", "errors": errors(&flat.diagnostics) });
            units.push(TestUnit::Failed { report, diags_json });
            continue;
        }
        units.push(TestUnit::Ready(Box::new(ReadyTests {
            map,
            module: flat.module,
            ceiling: unit_ceiling,
            holder: format!("test-package {label}"),
            written: Some(written),
            label,
            id: fid,
        })));
    }

    for (f, pkg) in &files {
        let (map, id, src) = match load(&f.display().to_string()) {
            Ok(x) => x,
            Err(c) => return c,
        };
        let checked = check_source(id, &src);
        if errors(&checked.diagnostics) > 0 {
            let mut diags_json = Vec::new();
            if st.json {
                diags_json.extend(diagnostics_json(&checked.diagnostics, &map));
            } else {
                print_diagnostics("test", &checked.diagnostics, &map, None, false);
            }
            let report = json!({
                "file": f.display().to_string(), "status": "check-failed",
                "errors": errors(&checked.diagnostics),
            });
            units.push(TestUnit::Failed { report, diags_json });
            continue;
        }
        units.push(TestUnit::Ready(Box::new(ReadyTests {
            map,
            module: checked.module,
            ceiling: governing(*pkg),
            holder: format!("test-file {}", f.display()),
            written: None,
            label: f.display().to_string(),
            id,
        })));
    }

    // RW 6.51: **every filter names a test, or nothing is run.** A filter that matched no test was a green run —
    // `0 passed, 0 failed`, exit 0, the same answer as a package with no tests — so a mistyped name read as success.
    // Held here, before the first test: a run of the half that matched would be a run nobody asked for. A program
    // that did not check cannot be searched for names; its own failure is that run's verdict, as before.
    if !st.patterns.is_empty() && !units.iter().any(|u| matches!(u, TestUnit::Failed { .. })) {
        let names: Vec<&str> = units
            .iter()
            .flat_map(|u| match u {
                TestUnit::Ready(ready) => Some(ready.test_names()),
                TestUnit::Failed { .. } => None,
            })
            .flatten()
            .collect();
        let unmatched: Vec<String> =
            st.patterns.iter().filter(|p| !names.iter().any(|n| n.contains(p.as_str()))).map(|p| format!("`{p}`")).collect();
        if !unmatched.is_empty() {
            let (what, verb) = if unmatched.len() == 1 { ("a filter", "matches") } else { ("filters", "match") };
            eprintln!("error: `test` was given {what} that {verb} no test: {}", unmatched.join(", "));
            eprintln!(
                "  nothing was run — {} test(s) were found, and none has {} in its name",
                names.len(),
                if unmatched.len() == 1 { "that" } else { "any of those" }
            );
            eprintln!("note: a filter selects the tests whose name contains it; with no filter every test under the paths runs");
            return 2;
        }
    }

    // The broker session lane: reachable daemon ⇒ the whole run lives under a freshly
    // ISSUED `test-session` principal node (the broker tree starts empty; a test run is
    // its own principal); unreachable ⇒ embedded grants (the Stage-5 default posture).
    let state_dir = crate::brokerd::resolve_state_dir(None);
    let session = state_dir.as_ref().and_then(|sd| {
        let spec = crate::broker_ipc::AuthoritySpec {
            effects: ceiling.effects.clone(),
            fs_read: ceiling.fs_read.clone(),
            holder_kind: "process".into(),
            holder_desc: "test-session".into(),
            ..Default::default()
        };
        match crate::brokerd::request(sd, crate::broker_ipc::ReqBody::Issue(spec)) {
            Ok(crate::broker_ipc::Response::Issued { node }) => Some(node),
            _ => None,
        }
    });
    // A per-unit broker child carrying exactly that unit's needs (session lane only).
    let attenuate = |c: &TestCeiling, desc: String| {
        session.as_ref().zip(state_dir.as_ref()).and_then(|(sess, sd)| {
            let spec = crate::broker_ipc::AuthoritySpec {
                effects: c.effects.clone(),
                fs_read: c.fs_read.clone(),
                holder_kind: "process".into(),
                holder_desc: desc,
                ..Default::default()
            };
            match crate::brokerd::request(
                sd,
                crate::broker_ipc::ReqBody::Attenuate { parent: sess.clone(), authority: spec, owner: None },
            ) {
                Ok(crate::broker_ipc::Response::Issued { node }) => Some(node),
                _ => None,
            }
        })
    };

    // Then the tests, program by program in the order they were named.
    for unit in units {
        match unit {
            TestUnit::Failed { report, diags_json } => {
                st.diags_json.extend(diags_json);
                st.reports.push(report);
                st.failed += 1;
            }
            TestUnit::Ready(ready) => {
                let _node = attenuate(&ready.ceiling, ready.holder.clone());
                run_module_tests(&mut st, &ready.map, &ready.module, &ready.ceiling, &|at, t| ready.locate(at, t));
            }
        }
    }
    let TestRunState { reports, diags_json, failed, passed, .. } = st;

    // Session end: transitive revocation — nothing a test leaked survives the run.
    let custody = match (&session, &state_dir) {
        (Some(sess), Some(sd)) => {
            let revoked = matches!(
                crate::brokerd::request(sd, crate::broker_ipc::ReqBody::Revoke { caller: sess.clone(), target: sess.clone() },),
                Ok(crate::broker_ipc::Response::Revoked { .. })
            );
            json!({ "mode": "daemon", "session": sess, "revoked_at_end": revoked })
        }
        _ => json!({ "mode": "embedded" }),
    };

    if json {
        print_success_envelope(
            "test",
            json!({
                "tests": reports,
                "diagnostics": diags_json,
                // `errors` is the field a caller branches on before reading anything else, and the
                // exit code below is 1 exactly when `failed > 0`, so the two agree by construction.
                "summary": {
                    "passed": passed, "failed": failed, "errors": failed,
                    "ms": t_all.elapsed().as_millis() as u64,
                },
                "custody": custody,
            }),
        );
    } else {
        println!("test result: {} passed, {} failed", passed, failed);
    }
    if failed > 0 {
        1
    } else {
        0
    }
}

/// `delulu locale add <file.dpx> | remove <name> | list` (Stage 8, phase 8f — spec §6.1).
/// A catalog plugin is the plugin machinery's first zero-authority dogfood: verified
/// class, EMPTY ceiling, one export `catalog() -> Str`. Catalogs are prose — the add
/// confirmation states the bound: they can never alter codes, repairs, JSON, exit codes.
fn cmd_locale(rest: &[String]) -> i32 {
    if let Some(code) = refuse_unlisted_flags("locale", rest, &["--json", "--yes"]) {
        return code;
    }
    let map = SourceMap::new();
    let refuse = |msg: String, json: bool| -> i32 {
        let d = Diagnostic::error("DL1704", msg);
        print_diagnostics("locale", &[d], &map, None, json);
        1
    };
    let json = rest.iter().any(|a| a == "--json");
    let yes = rest.iter().any(|a| a == "--yes");
    match rest.first().map(String::as_str) {
        Some("add") => {
            let Some(file) = rest.get(1).filter(|a| !a.starts_with("--")) else {
                eprintln!("error: `locale add` needs a `.dpx` catalog plugin");
                return 2;
            };
            let bytes = match std::fs::read(file) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("error: {}", crate::cli::unreadable(&file, &e));
                    return 2;
                }
            };
            use delulu_runtime::PluginEngine as _;
            let art = match delulu_wasm::WasmPluginEngine::new().read_artifact(&bytes) {
                Ok(a) => a,
                Err(e) => {
                    let d = Diagnostic::error(e.code, e.message);
                    print_diagnostics("locale", &[d], &map, None, json);
                    return 1;
                }
            };
            // Verified class, by rule — a Contained catalog has no typed export to trust.
            if art.class != "verified" {
                return refuse(
                    format!("catalog plugins are `verified`-class by rule — `{}` declares `{}`", art.name(), art.class),
                    json,
                );
            }
            // ZERO authority, by rule — the ceiling bounds the plugin to prose forever.
            let ceiling = art.ceiling();
            if !ceiling.effects.is_empty() {
                let names: Vec<String> = ceiling.effects.iter().map(|e| format!("{e:?}")).collect();
                return refuse(
                    format!(
                        "a catalog plugin must declare ZERO authority — `{}` declares effects [{}]",
                        art.name(),
                        names.join(", ")
                    ),
                    json,
                );
            }
            // The full Verified replay: the checker itself re-proves the code.
            let verified = match delulu_runtime::step5_verified(&art) {
                Ok(v) => v,
                Err(e) => {
                    let d = Diagnostic::error(e.code, e.message.clone());
                    print_diagnostics("locale", &[d], &map, None, json);
                    return 1;
                }
            };
            match art.exports().get("catalog").map(String::as_str) {
                Some("fn() -> Str") => {}
                Some(other) => return refuse(format!("the `catalog` export must be `fn() -> Str`, found `{other}`"), json),
                None => return refuse(format!("`{}` exports no `catalog() -> Str`", art.name()), json),
            }
            // Evaluate the export: pure by type, zero-authority by ceiling — the module
            // holds no capability and can perform no effect while producing its TOML.
            let interp = Interp::new(&verified.dir.module);
            let toml = match interp.call_with("catalog", vec![]) {
                Ok(delulu_runtime::Value::Str(s)) => s.to_string(),
                Ok(other) => return refuse(format!("`catalog()` produced a non-string value: {other:?}"), json),
                Err(e) => return refuse(format!("`catalog()` faulted: {}", e.message), json),
            };
            let (cat, cat_warnings) = delulu_diag::Catalog::parse(&toml);
            // Per-entry defects (unknown keys/placeholders, a welcome-override attempt)
            // warn-and-fall-back — shown HERE, at add time, where the human is looking.
            print_diagnostics("locale", &cat_warnings, &map, None, false);
            if cat.locale.is_empty() {
                return refuse("the catalog declares no `[meta] locale` name".to_string(), json);
            }
            if matches!(cat.locale.as_str(), "en-US" | "delulu-slang") {
                return refuse(format!("locale `{}` is a built-in and cannot be replaced", cat.locale), json);
            }
            if cat.is_empty() {
                return refuse(format!("the catalog for `{}` has no valid entries — nothing to install", cat.locale), json);
            }
            // The prose bound, stated where the spec says to state it.
            eprintln!(
                "note: a catalog changes HUMAN prose only — it can never alter codes, spans, \
                 repairs, JSON, or exit codes. A malicious catalog can mislead a reader; it \
                 cannot change what the compiler decides."
            );
            if crate::locale::interactive_tty() && !yes {
                use std::io::Write as _;
                let ask = delulu_diag::CLI_LOCALE_ADD_CONFIRM;
                eprint!("{}", delulu_diag::render_cli(ask, crate::locale::active_catalog(), &[("locale", &cat.locale)]));
                let _ = std::io::stderr().flush();
                let mut line = String::new();
                let _ = std::io::stdin().read_line(&mut line);
                if !line.trim().eq_ignore_ascii_case("y") {
                    eprintln!("note: not installed");
                    return 1;
                }
            }
            let Some(dir) = crate::locale::locales_dir() else {
                eprintln!("error: cannot resolve the locales directory (no HOME/USERPROFILE)");
                return 2;
            };
            if let Err(e) = std::fs::create_dir_all(&dir) {
                eprintln!("error: cannot create {}: {e}", dir.display());
                return 2;
            }
            let target = dir.join(format!("{}.toml", cat.locale));
            if let Err(e) = std::fs::write(&target, &toml) {
                eprintln!("error: cannot write {}: {e}", target.display());
                return 2;
            }
            if json {
                print_success_envelope(
                    "locale",
                    json!({
                        "command": "locale", "subcommand": "add", "locale": cat.locale,
                        "entries": cat.len(), "coverage": cat.coverage,
                        "warnings": cat_warnings.len(),
                    }),
                );
            } else {
                ok_line!(
                    "ok: installed locale `{}` ({} message(s){})",
                    cat.locale,
                    cat.len(),
                    cat.coverage.as_deref().map(|c| format!("; coverage: {c}")).unwrap_or_default()
                );
            }
            0
        }
        Some("remove") => {
            let Some(name) = rest.get(1).filter(|a| !a.starts_with("--")) else {
                eprintln!("error: `locale remove` needs a locale name");
                return 2;
            };
            if matches!(name.as_str(), "en-US" | "delulu-slang") {
                eprintln!("error: `{name}` is a built-in and cannot be removed");
                return 1;
            }
            let Some(dir) = crate::locale::locales_dir() else {
                eprintln!("error: cannot resolve the locales directory");
                return 2;
            };
            let target = dir.join(format!("{name}.toml"));
            if !target.exists() {
                eprintln!("error: locale `{name}` is not installed");
                return 1;
            }
            if let Err(e) = std::fs::remove_file(&target) {
                eprintln!("error: cannot remove {}: {e}", target.display());
                return 2;
            }
            ok_line!("ok: removed locale `{name}`");
            0
        }
        Some("list") | None => {
            let mut rows = vec![
                json!({ "locale": "en-US", "builtin": true, "coverage": "complete (the in-code prose)" }),
                json!({
                    "locale": "delulu-slang", "builtin": true,
                    "coverage": delulu_diag::Catalog::delulu_slang().coverage,
                }),
            ];
            if let Some(dir) = crate::locale::locales_dir() {
                let mut names: Vec<String> = std::fs::read_dir(&dir)
                    .map(|it| {
                        it.flatten()
                            .filter_map(|e| {
                                let p = e.path();
                                (p.extension().and_then(|x| x.to_str()) == Some("toml"))
                                    .then(|| p.file_stem().unwrap().to_string_lossy().to_string())
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                names.sort();
                for n in names {
                    if let Some(cat) = crate::locale::installed_catalog(&n) {
                        rows.push(json!({
                            "locale": cat.locale, "builtin": false,
                            "version": cat.version, "coverage": cat.coverage,
                            "entries": cat.len(),
                        }));
                    }
                }
            }
            if json {
                print_success_envelope("locale", json!({ "command": "locale", "subcommand": "list", "locales": rows }));
            } else {
                for r in &rows {
                    let b = if r["builtin"].as_bool().unwrap_or(false) { " (built-in)" } else { "" };
                    println!(
                        "{}{b} — {}",
                        r["locale"].as_str().unwrap_or("?"),
                        r["coverage"].as_str().unwrap_or("(no coverage declared)")
                    );
                }
            }
            0
        }
        Some(other) => {
            eprintln!("error: unknown `locale` subcommand `{other}` (add | remove | list)");
            2
        }
    }
}

/// `delulu morph list | info <id> | check <file.toml> | render <file.delulu> --to <id>|--to-canonical`
///
/// Morphs are surfaces, not dialects (Stage 8 §6.5). `render` is the whole feature made visible: it
/// converts a file between two surfaces of the same program, and `--to-canonical` is how anything
/// morphed re-enters the part of the toolchain that only speaks canonical.
fn cmd_morph(rest: &[String]) -> i32 {
    if let Some(code) = refuse_unlisted_flags("morph", rest, &["--json", "--to", "--to-canonical"]) {
        return code;
    }
    let map = SourceMap::new();
    let json = rest.iter().any(|a| a == "--json");
    let refuse = |diags: Vec<Diagnostic>| -> i32 {
        print_diagnostics("morph", &diags, &map, None, json);
        1
    };
    match rest.first().map(String::as_str) {
        Some("list") => {
            let found = crate::morph_file::installed();
            if json {
                let arr: Vec<Json> = found
                    .iter()
                    .map(|(id, path)| serde_json::json!({ "morph": id, "path": path.display().to_string() }))
                    .collect();
                print_success_envelope("morph", json!({ "subcommand": "list", "morphs": arr }));
                return 0;
            }
            if found.is_empty() {
                println!("no morphs installed — canonical DeluluLang is the only surface");
                println!(
                    "  searched: {}",
                    crate::morph_file::search_dirs().iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", ")
                );
                return 0;
            }
            println!("installed morphs:");
            for (id, path) in found {
                match crate::morph_file::load(&id) {
                    Ok(m) => println!("  {:<20} {:<8} {}  ({})", m.id, m.kind.name(), m.name, path.display()),
                    Err(e) => println!("  {id:<20} INVALID  {}", e.0.first().map(|d| d.message.clone()).unwrap_or_default()),
                }
            }
            0
        }
        Some("info") => {
            let Some(id) = rest.get(1).filter(|a| !a.starts_with("--")) else {
                eprintln!("error: `morph info` needs a morph id");
                return 2;
            };
            let m = match crate::morph_file::load(id) {
                Ok(m) => m,
                Err(e) => return refuse(e.0),
            };
            if json {
                let kw: Vec<Json> = m.entries().map(|(c, a)| serde_json::json!({ "canonical": c, "alias": a })).collect();
                print_success_envelope(
                    "morph",
                    json!({
                        "subcommand": "info",
                        "morph": m.id, "name": m.name, "version": m.version,
                        "kind": m.kind.name(), "keywords": kw
                    }),
                );
                return 0;
            }
            println!("morph {} ({}) — {}", m.id, m.kind.name(), m.name);
            println!("  version: {}", m.version);
            println!("  renames:");
            for (canon, alias) in m.entries() {
                println!("    {canon:<10} -> {alias}");
            }
            println!("  every other keyword keeps its canonical spelling; identifiers, strings, and");
            println!("  comments are never morphed, and every hash is computed on the canonical form");
            0
        }
        Some("check") => {
            let Some(file) = rest.get(1).filter(|a| !a.starts_with("--")) else {
                eprintln!("error: `morph check` needs a morph `.toml` file");
                return 2;
            };
            match crate::morph_file::load_path(std::path::Path::new(file)) {
                Ok(m) => {
                    ok_line!("ok: morph `{}` is valid ({} keyword(s) renamed)", m.id, m.entries().count());
                    0
                }
                Err(e) => refuse(e.0),
            }
        }
        Some("render") => {
            let Some(file) = rest.get(1).filter(|a| !a.starts_with("--")) else {
                eprintln!("error: `morph render` needs a `.delulu` file");
                return 2;
            };
            let to_canonical = rest.iter().any(|a| a == "--to-canonical");
            let to = rest.iter().position(|a| a == "--to").and_then(|i| rest.get(i + 1)).cloned();
            if to_canonical == to.is_some() {
                eprintln!("error: `morph render` needs exactly one of `--to <id>` or `--to-canonical`");
                return 2;
            }
            let Ok((smap, fid, src)) = load(file) else { return 2 };
            // Diagnostics raised *about this file* carry spans into it, so they must render against
            // the map that has it registered — not the empty `map` above. Until DL1715 every morph
            // diagnostic was spanless (they are about a morph `.toml`, not DeluluLang source), so
            // the empty map was harmless and nothing said so; the first spanned one panicked with
            // an out-of-bounds file id. Campaign finding C83.
            let refuse_in_src = |diags: Vec<Diagnostic>| -> i32 {
                print_diagnostics("morph", &diags, &smap, None, json);
                1
            };
            let out = if to_canonical {
                // The file's own pragma says which surface it is written in.
                let Some(id) = delulu_syntax::morph::pragma_of(&src) else {
                    eprintln!("error: `{file}` declares no `//! morph:` pragma — it is already canonical");
                    return 2;
                };
                let m = match crate::morph_file::load(id) {
                    Ok(m) => m,
                    Err(e) => return refuse(e.0),
                };
                match m.to_canonical(fid, &src) {
                    // Drop the pragma line: the output is canonical, and a stale pragma would make
                    // every later tool read it through a morph it is no longer written in.
                    Ok(text) => strip_morph_pragma(&text),
                    Err(diags) => return refuse_in_src(diags),
                }
            } else {
                let id = to.unwrap();
                let m = match crate::morph_file::load(&id) {
                    Ok(m) => m,
                    Err(e) => return refuse(e.0),
                };
                if delulu_syntax::morph::pragma_of(&src).is_some() {
                    eprintln!("error: `{file}` is already written in a morph — convert it to canonical first");
                    return 2;
                }
                match m.render(fid, &src) {
                    Ok(text) => format!("//! morph: {}\n{text}", m.id),
                    Err(diags) => return refuse_in_src(diags),
                }
            };
            std::print!("{out}");
            0
        }
        _ => {
            eprintln!(
                "usage: delulu morph list | info <id> | check <file.toml> | render <file.delulu> (--to <id> | --to-canonical)"
            );
            2
        }
    }
}

/// Remove a leading `//! morph:` pragma line, for output that is canonical again.
fn strip_morph_pragma(src: &str) -> String {
    if delulu_syntax::morph::pragma_of(src).is_none() {
        return src.to_string();
    }
    match src.find('\n') {
        Some(i) => src[i + 1..].to_string(),
        None => String::new(),
    }
}

/// Why a path named on the command line could not be read, in the same words on every OS — C27's rule
/// as ONE function instead of a fix per command. Reading a directory as a file is the case that
/// misleads: Windows says `Access is denied. (os error 5)`, which sends the reader hunting for an ACL
/// that was never involved, and Linux says `Is a directory (os error 21)` — two texts for one mistake.
/// C27 fixed `run`, `check` and `authority` one site at a time; `sign`, `verify-sig`, `fleet`, `edit`
/// and the rest kept printing the raw error until the 2026-09-27 multi-OS test pass found `sign <dir>`
/// doing it. A missing file and a refused one get plain words too; anything rarer keeps the OS's own
/// sentence, which is worth reading, without its number. `tests/unreadable_paths.rs` sweeps every
/// command so a new site cannot bring the raw text back.
/// An operator's filesystem path as the broker compares it (campaign finding GUARD-ALIAS-1):
/// absolute against this command's working directory, then resolved on disk — links followed,
/// Windows 8.3 names expanded, macOS `/var` read as `/private/var` — and spelled as a program's use
/// is spelled (`prim::disk_spelling`). A program's file effect reaches the broker as the path it
/// RESOLVES to; a grant, a Guard rule or a request spelled any other way would then fail to meet it —
/// a seal set as `…/RUNNER~1/…` would miss every use, which is GUARD-SPELL-1's failure again. The
/// broker stays purely lexical (ruling 2); what it compares is resolved here, at the edge that has a
/// filesystem. A path with a link that does not resolve keeps its absolute lexical spelling (and a
/// use through it is refused by the runtime).
pub(crate) fn broker_path(p: &str) -> String {
    let abs = delulu_runtime::prim::granted_root(p);
    delulu_runtime::prim::resolve_spelling(&abs).unwrap_or_else(|| abs.to_string_lossy().to_string())
}

/// A Guard `class:pattern` with an absolute filesystem pattern put through [`broker_path`]; any
/// other rule is returned as written (a relative path pattern is refused by the broker, by design).
pub(crate) fn guard_pattern_for_broker(class: &str, pattern: &str) -> String {
    let is_fs = matches!(class, "fs_read" | "fs_write");
    if is_fs && pattern != "*" && std::path::Path::new(pattern).is_absolute() {
        broker_path(pattern)
    } else {
        pattern.to_string()
    }
}

/// What an operator does about a broker that could not be reached, by what [`broker_unreachable_detail`] found
/// (ESTOP-QUEUE-1): one that ACCEPTED the request and did not answer in time is running — told to start a broker, the
/// operator of a busy daemon was sent after one that was never missing. Its `broker.log` names each answer that left
/// late and what it waited for (RW 7.17).
///
/// RW 4.100 (D-V2-231): and two more that are not a missing broker. One that **turned the request away unread** every
/// time it was asked is running and busy, and nothing was done. One that **accepted the connection and closed it
/// without an answer** was running a moment ago, and what it did with the request is not known — it is not said to
/// have done nothing. Neither is told to start a broker: 128 runs at once against one broker were (FABLE-039).
pub(crate) fn broker_unreachable_advice(detail: &str) -> &'static str {
    if broker_accepted_and_was_silent(detail) {
        "it is running but did not answer in time: `broker.log` in its state directory names each late answer and what \
         it waited for"
    } else if broker_turned_it_away(detail) {
        "nothing was done, so ask again; `broker.log` in its state directory names each connection it turned away"
    } else if broker_closed_without_answer(detail) {
        "whether it acted on the request is not known: `delulu broker status` says whether it is still running, and \
         `broker.log` in its state directory says why it dropped a connection"
    } else {
        "start it with `delulu broker start`"
    }
}

/// Whether [`broker_unreachable_detail`] found a broker that accepted the request and did not answer in time
/// ([`crate::brokerd::request_timed`]'s words) — one that is running, not one that is missing.
pub(crate) fn broker_accepted_and_was_silent(detail: &str) -> bool {
    detail.contains("accepted the request but did not answer within")
}

/// Whether [`broker_unreachable_detail`] found a broker that turned the request away unread at its bound for the
/// caller's whole deadline ([`crate::brokerd::request_timed`]'s words; RW 4.100) — running, and busy.
pub(crate) fn broker_turned_it_away(detail: &str) -> bool {
    detail.contains("turned this request away unread")
}

/// Whether [`broker_unreachable_detail`] found a broker that took the connection and closed it with no answer on it
/// ([`crate::brokerd::request_timed`]'s words; RW 4.100) — there was a broker; the request's outcome is unknown.
pub(crate) fn broker_closed_without_answer(detail: &str) -> bool {
    detail.contains("accepted the connection and closed it without an answer")
}

/// Whether what [`broker_unreachable_detail`] found is a broker that was THERE — late, busy, or gone without an
/// answer — and so is never described as one that is not running.
pub(crate) fn broker_was_there(detail: &str) -> bool {
    broker_accepted_and_was_silent(detail) || broker_turned_it_away(detail) || broker_closed_without_answer(detail)
}

/// Why the broker could not be reached, in words — never the OS's raw error text. `grants inspect`
/// with no broker printed `No such file or directory (os error 2)` on Linux and macOS (caught by
/// `tests/unreadable_paths.rs` on the first CI run after the raw-OS-error class was swept; Windows'
/// pipe error read differently, so the local run was green).
pub(crate) fn broker_unreachable_detail(e: &dyn std::fmt::Display) -> String {
    let mut raw = e.to_string();
    let lower = raw.to_lowercase();
    if lower.contains("no such file or directory") || lower.contains("cannot find the file") {
        return "no broker is running for this state directory (its socket does not exist)".to_string();
    }
    if lower.contains("connection refused") {
        return "a broker socket exists but nothing answers on it — a broker that stopped without cleaning up".to_string();
    }
    if lower.contains("permission denied") || lower.contains("access is denied") {
        return "the broker's socket is not this user's to open (permission denied)".to_string();
    }
    if let Some(i) = raw.find(" (os error ") {
        if let Some(j) = raw[i..].find(')') {
            raw.replace_range(i..i + j + 1, "");
        }
    }
    raw
}

pub(crate) fn unreadable(path: &dyn AsRef<std::path::Path>, e: &std::io::Error) -> String {
    let p = path.as_ref();
    let why = if p.is_dir() {
        "it is a directory, and a file was expected here".to_string()
    } else {
        match e.kind() {
            std::io::ErrorKind::NotFound => "no such file".to_string(),
            std::io::ErrorKind::PermissionDenied => "permission denied".to_string(),
            _ => {
                let text = e.to_string();
                match text.rfind(" (os error ") {
                    Some(i) => text[..i].to_string(),
                    None => text,
                }
            }
        }
    };
    format!("cannot read `{}`: {why}", p.display())
}

/// Read one `.delulu` source file named on the command line.
///
/// The directory case is handled explicitly (`HARDENING_CAMPAIGN.md` C27). Passing a package
/// directory to a file command is a natural mistake — `build` and `plugin build` take directories,
/// so `run`/`check`/`authority` look like they should — and the OS error for reading a directory as
/// a file is worse than useless: Windows reports `Access is denied. (os error 5)`, which reads as a
/// permissions problem and sends the user hunting for an ACL that was never involved. Linux says
/// `Is a directory`, so the misleading text was also platform-dependent. Name the real mistake and
/// the command that does what they meant.
/// Read a source file as the toolchain sees it: canonical text, its `SourceMap`, and its id.
///
/// `pub(crate)` for `delulu fix`, which must splice repair offsets into the same text the checker
/// computed them against — and which compares this result against the bytes on disk to prove the
/// two are identical before writing anything.
pub(crate) fn load(file: &str) -> Result<(SourceMap, u32, String), i32> {
    let mut map = SourceMap::new();
    let (id, src) = load_into(&mut map, file)?;
    Ok((map, id, src))
}

/// The same, adding to a map that may already hold other files.
///
/// One map across several files is what lets a single `check` render every span correctly and emit
/// **one** `--json` envelope, which the machine contract requires (`json_contract.rs`). Splitting
/// this out changes nothing about a single-file load; it only gives the multi-file caller somewhere
/// to accumulate.
pub(crate) fn load_into(map: &mut SourceMap, file: &str) -> Result<(u32, String), i32> {
    let path = std::path::Path::new(file);
    if path.is_dir() {
        eprintln!("error: `{file}` is a directory, and this command takes a single `.delulu` file");
        if path.join("delulu.toml").is_file() {
            eprintln!(
                "note: it looks like a package — try `delulu build {file}`, or name a file such as `{}`",
                path.join("src").join("main.delulu").display()
            );
        } else {
            eprintln!("note: name the file explicitly, e.g. `{}`", path.join("main.delulu").display());
        }
        return Err(2);
    }
    match std::fs::read_to_string(file) {
        Ok(src) => {
            // A `//! morph: <id>` pragma means this file is stored in a surface morph (Stage 8
            // §6.5). Convert it to canonical HERE, at the toolchain's edge, and hand the canonical
            // text to everything downstream — which is why no other command, checker, engine, or
            // hash needs to know morphs exist.
            //
            // The source map gets the CANONICAL text, so spans and the snippets rendered from them
            // agree with each other, and `--json` spans are canonical byte offsets exactly as the
            // spec requires. Morph rendering replaces keyword tokens in place and never adds or
            // removes a line, so line numbers are exact; a column inside a converted line can shift
            // by the difference in keyword length, and a diagnostic quotes the canonical spelling
            // rather than the alias the author typed. That is the documented trade, and it is the
            // one the spec asks for ("spans in canonical byte offsets").
            //
            // Deliberately NOT done in `delulu_syntax::parse_file`: resolving a pragma means reading
            // a morph file off disk, and a parser that acquires filesystem authority from a comment
            // in its input is ambient authority inside the compiler — the exact thing this language
            // exists to eliminate. The lookup belongs to the CLI, which already has that authority.
            let src = match delulu_syntax::morph::pragma_of(&src) {
                None => src,
                Some(id) => {
                    let m = match crate::morph_file::load(id) {
                        Ok(m) => m,
                        Err(e) => {
                            let map = SourceMap::new();
                            print_diagnostics("morph", &e.0, &map, None, false);
                            return Err(1);
                        }
                    };
                    // Lex the file in its own surface to find the keywords, then write canonical.
                    let mut probe = SourceMap::new();
                    let pid = probe.add_file(file, src.clone());
                    match m.to_canonical(pid, &src) {
                        Ok(canonical) => canonical,
                        Err(diags) => {
                            print_diagnostics("morph", &diags, &probe, None, false);
                            return Err(1);
                        }
                    }
                }
            };
            let id = map.add_file(file, src.clone());
            Ok((id, src))
        }
        Err(e) => {
            // A compiled artifact handed to a source command produced a raw
            // `stream did not contain valid UTF-8`, which tells the reader nothing about what they
            // did or what to do instead — the C27 class of surfacing an OS-level error where a
            // diagnostic belongs (campaign finding C65). The `.dwx` is the DISTRIBUTION format, so
            // this is the mistake a reviewer makes first.
            if looks_like_dwx(file) {
                eprintln!(
                    "error: `{file}` is a compiled `.dwx` artifact, not DeluluLang source, and this \
                     command reads source"
                );
                eprintln!(
                    "note: the artifact carries its own authority — `delulu authority {file}` reports \
                     what it declares, and `delulu run {file}` verifies and executes it"
                );
                return Err(2);
            }
            if e.kind() == std::io::ErrorKind::InvalidData {
                if let Some(code) = refuse_non_utf8(map, file) {
                    return Err(code);
                }
            }
            eprintln!("error: {}", crate::cli::unreadable(&file, &e));
            Err(2)
        }
    }
}

/// A source file that is not UTF-8 (C11 of the agent test campaign): DL0101 at its first byte that begins no UTF-8
/// character, exit 1, in the command's own channel (`--json` included). It was a usage error, exit 2, quoting the standard
/// library's *"stream did not contain valid UTF-8"*: no place, and an envelope with no diagnostic. The map holds the file
/// with each such byte shown as `�`, so the line renders; nothing is run or checked from it. `None` if the bytes cannot be
/// read again or turn out to be UTF-8 after all, and the caller says what it said before.
fn refuse_non_utf8(map: &mut SourceMap, file: &str) -> Option<i32> {
    let bytes = std::fs::read(file).ok()?;
    let bad = std::str::from_utf8(&bytes).err()?;
    let at = bad.valid_up_to();
    let len = bad.error_len().unwrap_or(bytes.len() - at);
    let shown: Vec<String> = bytes[at..at + len].iter().map(|b| format!("0x{b:02X}")).collect();
    let id = map.add_file(file.to_string(), String::from_utf8_lossy(&bytes).into_owned());
    // `from_utf8_lossy` keeps every byte before the first bad one and writes one U+FFFD (3 bytes) for it.
    let span = delulu_diag::Span::new(id, at as u32, at as u32 + 3);
    let d = Diagnostic::error(
        "DL0101",
        format!(
            "this file is not UTF-8: {} here begin{} no UTF-8 character — DeluluLang source is UTF-8; save the file as UTF-8",
            shown.join(" "),
            if len == 1 { "s" } else { "" }
        ),
    )
    .with_span(span, "not UTF-8");
    let (command, json) = invocation();
    print_diagnostics(&command, &[d], map, None, json);
    Some(1)
}

/// The command and whether `--json` was asked, as [`run`] read them: for a refusal made before a command has its options
/// in hand (a source file that is not UTF-8), so that it still answers in the command's own channel.
static INVOCATION: std::sync::OnceLock<(String, bool)> = std::sync::OnceLock::new();

fn invocation() -> (String, bool) {
    INVOCATION.get().cloned().unwrap_or_default()
}

/// Make the folder `at`, under the package's folder `home`, and hold it there: `target` shipped as a link to somewhere else is not
/// a place to build in (OUT-LINK-1).
fn make_inside(home: &std::path::Path, at: &std::path::Path) -> std::io::Result<()> {
    let home = std::fs::canonicalize(home)?;
    // The nearest part of it that is there, before anything is made through it.
    let there = at.ancestors().find_map(|p| std::fs::canonicalize(p).ok());
    if !there.is_some_and(|p| p.starts_with(&home)) {
        return Err(std::io::Error::other("a part of it is a link that leaves the package's folder"));
    }
    std::fs::create_dir_all(at)?;
    if std::fs::canonicalize(at)?.starts_with(&home) {
        Ok(())
    } else {
        Err(std::io::Error::other("it is a link that leaves the package's folder"))
    }
}

/// Write what a command makes. At a name of its own choosing, under the package's folder, a link is not followed: a package
/// shipped `target/<name>/interface.json` as a link, and `build` wrote to the file it named (OUT-LINK-1, D-V2-253). A path the
/// user typed is theirs, `/dev/stdout` too.
pub(crate) fn write_out(path: &str, typed: bool, bytes: &[u8]) -> std::io::Result<()> {
    if typed {
        std::fs::write(path, bytes)
    } else {
        crate::run_cmd::write_nofollow(path, bytes)
    }
}

/// `authority <file>.dwx`: report the artifact's own embedded `delulu:authority` manifest.
///
/// This goes through the SAME `read_and_verify` the runner uses, so the report cannot describe an
/// artifact the runner would reject: a tampered or missing section is DL1202 and a version mismatch
/// is DL1204, here exactly as at run time. A review surface that would vouch for bytes the runtime
/// refuses is worse than no review surface (finding C65, ruling D59).
///
/// What it reports is the artifact's DECLARATION, which is a different thing from a source report and
/// is labelled as such: there is no source in a `.dwx`, so there are no spans, no per-function purity
/// and no `why` chain — those need the code. What travels is the ceiling.
fn authority_artifact(file: &str, opts: &Opts) -> i32 {
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: {}", crate::cli::unreadable(&file, &e));
            return 2;
        }
    };
    let artifact = match delulu_wasm::read_and_verify(&bytes) {
        Ok(a) => a,
        Err(e) => {
            let d = Diagnostic::error(e.code(), format!("`{file}`: {}", e.message()));
            print_diagnostics("authority", &d_slice(&d), &SourceMap::new(), None, opts.json);
            return 1;
        }
    };
    let effects = artifact.authority.get("effects").map(strs).unwrap_or_default();
    let secrets = artifact.authority.get("secrets").map(strs).unwrap_or_default();
    if opts.json {
        let report = json!({
            "artifact": file,
            "kind": "dwx",
            "verified": true,
            "authority": artifact.authority,
            "summary": { "effects": effects.len(), "secrets": secrets.len(), "errors": 0 },
        });
        print_success_envelope("authority", report);
        return 0;
    }
    // Its builder wrote every string of it, and the code hash binds the code alone (FORGED-REPORT-1, D-V2-253).
    let said = for_a_person(&artifact.authority);
    let (effects, secrets) =
        (said.get("effects").map(strs).unwrap_or_default(), said.get("secrets").map(strs).unwrap_or_default());
    println!("Authority of `{file}` — a COMPILED ARTIFACT's own embedded manifest, re-verified:");
    println!("  effects:      {}", if effects.is_empty() { "(none — provably pure)".to_string() } else { effects.join(", ") });
    println!("  secrets:      {}", if secrets.is_empty() { "(none)".to_string() } else { secrets.join(", ") });
    for key in ["fs_read", "fs_write", "net", "declassify"] {
        let v = said.get(key).map(strs).unwrap_or_default();
        if !v.is_empty() {
            println!("  {key:<13} {}", v.join(", "));
        }
    }
    // Said plainly, because the source report says more and a reader comparing the two must know
    // why: this is the declaration that ships, not an analysis of code that is not here.
    println!(
        "  note:         a `.dwx` carries no source, so there is no per-function purity and no \
         `why` chain — run those against the `.delulu` it was built from"
    );
    // ARTIFACT-CLAIM-1: the code hash binds the code, not this claim, so the claim is the builder's word — true of what
    // runs because `run` enforces it, and said so, since a reader trusts this report to bound the artifact.
    println!(
        "  enforced:     these effects are its builder's claim (the code hash binds only the code), and `delulu run` holds \
         the artifact to them: an effect outside them is refused (DL1202)"
    );
    0
}

/// One diagnostic as a slice, for the `print_diagnostics` signature.
fn d_slice(d: &Diagnostic) -> [Diagnostic; 1] {
    [d.clone()]
}

/// Is `file` a compiled WebAssembly artifact rather than source?
///
/// Checked by CONTENT (the `\0asm` magic) and not only by extension: a `.dwx` renamed to `.delulu`
/// is the same mistake and deserves the same answer, and an extension is not evidence.
pub(crate) fn looks_like_dwx(file: &str) -> bool {
    if let Ok(bytes) = std::fs::read(file) {
        return bytes.starts_with(b"\0asm");
    }
    false
}

/// Whether a `--json` envelope has already reached stdout in this process.
///
/// Read by [`run`] to decide whether a nonzero exit needs a fallback envelope — see the comment
/// there for why an exit with no object at all is a contract break (`HARDENING_CAMPAIGN.md` C2).
static JSON_EMITTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn note_json_emitted() {
    JSON_EMITTED.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Build a **success** envelope: the five documented fields (`command`, `schema`,
/// `delulu_version`, `diagnostics`, `summary`) with the command's own report merged in beside
/// them.
///
/// `docs/for-agents.md` [agents.json-envelope] promises the same object on success as on failure,
/// and only the failure half was ever gated. Verification finding **NE-05** drove eight commands by
/// hand: `why` printed a bare `{effect, path, performs}`, `plugin inspect` printed `command` and
/// nothing else, `--version --json` printed text — so a caller could not read `summary.errors`,
/// which is the documented definition of "this passed", from any of them.
///
/// `report`'s keys are merged at the TOP level, which makes this strictly additive: every field an
/// existing caller reads stays exactly where it was and keeps its meaning, and the missing contract
/// fields appear beside it. A report that wants its own namespace passes a single-key object
/// (`explain`, `atlas`).
///
/// Three keys are handled rather than merged blindly:
/// - `command`, `schema` and `delulu_version` are the envelope's own and a report cannot change them;
/// - `diagnostics` from the report wins when it is an array, so a command that has diagnostics to
///   report (`test`) carries them where the contract says they live;
/// - `summary` is merged key by key with the report winning, so a command whose verdict is not
///   counted in errors and warnings (`test`'s `passed`/`failed`/`ms`) keeps its own fields and can
///   state `errors` itself. **A command whose exit code can be nonzero on this path must set
///   `summary.errors`**: a verdict string and an exit code that disagree is the defect on record in
///   `docs/security/DRILL-001.md`, and `summary.errors == 0` is the documented definition of "this
///   passed". `json_contract.rs` gates both directions.
///
/// The five-field guarantee lives in one helper rather than at each of the emitters for the reason
/// this campaign keeps relearning: a rule enforced at every site is a rule the next site forgets.
/// The gate is `every_json_success_emits_the_documented_envelope`, in
/// `crates/delulu/tests/json_contract.rs`.
pub(crate) fn success_envelope(command: &str, report: Json) -> Json {
    let map = SourceMap::new();
    let base = delulu_diag::envelope(command, &[], None, &map);
    let mut out = serde_json::Map::new();
    if let Some(src) = report.as_object() {
        for (k, v) in src {
            out.insert(k.clone(), v.clone());
        }
    }
    let mut summary = report.get("summary").cloned().unwrap_or_else(|| json!({}));
    if let Some(b) = base.as_object() {
        for (k, v) in b {
            match k.as_str() {
                "summary" => {
                    if let (Some(dst), Some(src)) = (summary.as_object_mut(), v.as_object()) {
                        for (sk, sv) in src {
                            dst.entry(sk.clone()).or_insert_with(|| sv.clone());
                        }
                    }
                }
                // The report's own diagnostics, where it has any, are the contract's array.
                "diagnostics" if report.get("diagnostics").is_some_and(Json::is_array) => {}
                _ => {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
    }
    out.insert("summary".into(), summary);
    Json::Object(out)
}

/// The already-positioned `diagnostics` array for a set of diagnostics under one source map.
///
/// `test` walks many files, each with its own `SourceMap`, so it cannot hand a single map to the
/// envelope builder; it serializes per file and concatenates. Spans stay byte-exact because each
/// batch is positioned against the map it came from.
pub(crate) fn diagnostics_json(diags: &[Diagnostic], map: &SourceMap) -> Vec<Json> {
    delulu_diag::envelope("", diags, None, map)["diagnostics"].as_array().cloned().unwrap_or_default()
}

/// Print [`success_envelope`] on stdout and record that an envelope was emitted, so the nonzero
/// fallback in [`run`] can never double-report.
pub(crate) fn print_success_envelope(command: &str, report: Json) {
    note_json_emitted();
    println!("{}", serde_json::to_string_pretty(&success_envelope(command, report)).expect("the success envelope serializes"));
}

pub(crate) fn print_diagnostics(command: &str, diags: &[Diagnostic], map: &SourceMap, authority: Option<Json>, json: bool) {
    // RW 6.83: what refuses a `run` is kept for its report, at the one printer every route passes through.
    if command == "run" && errors(diags) > 0 {
        crate::run_cmd::note_refusal(diags, map);
    }
    if json {
        // Machine channel: never colored (addendum §2.5 / criterion 8), never localized
        // (invariant 39 — the envelope API cannot even see a catalog).
        note_json_emitted();
        println!("{}", envelope_to_string(command, diags, authority, map));
    } else {
        let palette = palette_stderr();
        let catalog = crate::locale::active_catalog();
        // Cap the HUMAN render (`HARDENING_CAMPAIGN.md` C32). One malformed expression can produce
        // thousands of diagnostics — `x.a.a.a…` 5000 deep is 5000 unknown-field errors — and past the
        // first few dozen the list stops informing anyone: a human scrolls, an agent spends its
        // context. The count is reported honestly rather than the tail being dropped in silence, and
        // the FIRST diagnostics are kept because the later ones are usually consequences of them.
        //
        // The machine channel above is deliberately uncapped: `--json` is a contract to report every
        // diagnostic, and a consumer that asked for all of them can page through them itself.
        const MAX_HUMAN_DIAGNOSTICS: usize = 50;
        for d in diags.iter().take(MAX_HUMAN_DIAGNOSTICS) {
            eprint!("{}", delulu_diag::render_human_localized(d, map, &palette, catalog));
            eprintln!();
        }
        if let Some(hidden) = diags.len().checked_sub(MAX_HUMAN_DIAGNOSTICS).filter(|n| *n > 0) {
            eprintln!(
                "note: {hidden} more diagnostic(s) not shown ({MAX_HUMAN_DIAGNOSTICS} of {} displayed) \
                 — fix these first, or re-run with `--json` for the complete list",
                diags.len()
            );
        }
    }
}

pub(crate) fn errors(diags: &[Diagnostic]) -> usize {
    diags.iter().filter(|d| d.is_error()).count()
}

// ----- check ---------------------------------------------------------------

/// `check` takes **one or more** files, and that is a performance decision made from a measurement.
///
/// `measurements/agent-loop/RECORD.md`: on Windows a bare process spawn costs 27.2 ms and this
/// program's own work on a 35-line file costs 1.1 ms — so an agent checking twenty loose files paid
/// 654 ms for 22 ms of compiling. One process doing all twenty costs about 54 ms. Nothing was made
/// faster to get that; the loop just stopped paying the floor twenty times.
///
/// It is also a correctness fix. The parser kept the first non-flag argument and dropped the rest in
/// silence, so `delulu check a.delulu b.delulu` — or a shell glob — printed `ok: a.delulu checked
/// clean` and exited **0** while `b.delulu` was never opened. Reporting success about work you did
/// not do is the failure this toolchain exists to refuse.
fn cmd_check(rest: &[String]) -> i32 {
    let (first, opts) = parse_opts(rest);
    // Before anything else, and unconditionally. `check` takes MANY paths, so it is the one command
    // that does not refuse extra positionals — which is exactly why the flag guard has to sit out
    // here rather than inside the package branch below, where it only covered a directory argument.
    // `delulu check app.delulu --strict` printed `checked clean` and exited 0, never having heard of
    // `--strict`; on the most-used command in the toolchain, that is the worst place for it.
    if let Some(code) = refuse_unknown_flags("check", &opts) {
        return code;
    }
    let Some(first) = first else {
        eprintln!("error: `check` needs a file or package directory");
        return 2;
    };

    // A package is checked as a whole — that path resolves imports, merges module rows and applies
    // the manifest ceiling. Mixing one with loose files in a single report would blur which ceiling
    // applied to what, so it is refused rather than guessed at.
    if std::path::Path::new(&first).is_dir() {
        if let Some(code) = refuse_extra_positionals("check", &opts) {
            return code;
        }
        if let Some(code) = refuse_unknown_flags("check", &opts) {
            return code;
        }
        return build_workspace(&first, &opts, "check", opts.locked);
    }

    // One map, one diagnostic list: the human render keeps its single global cap (C32/D38) and the
    // machine channel keeps its one-object contract, whether this is one file or fifty.
    let mut map = SourceMap::new();
    let mut diags = Vec::new();
    let mut per_file: Vec<(&str, usize)> = Vec::new();
    for file in &opts.positionals {
        let (id, src) = match load_into(&mut map, file) {
            Ok(x) => x,
            Err(c) => return c,
        };
        let checked = check_source(id, &src);
        per_file.push((file.as_str(), errors(&checked.diagnostics)));
        diags.extend(checked.diagnostics);
    }

    let n = errors(&diags);
    print_diagnostics("check", &diags, &map, None, opts.json);
    if !opts.json {
        if per_file.len() == 1 {
            if n == 0 {
                ok_line!("ok: {} checked clean", first);
            } else {
                eprintln!("{n} error(s)");
            }
        } else {
            // Every file is named, including the clean ones. A summary that listed only failures
            // would leave a reader unable to tell a file that passed from one that was skipped —
            // which is the defect this multi-file form was written to remove.
            for (f, e) in &per_file {
                if *e == 0 {
                    ok_line!("ok: {f} checked clean");
                } else {
                    eprintln!("{f}: {e} error(s)");
                }
            }
            let clean = per_file.iter().filter(|(_, e)| *e == 0).count();
            let line = format!(
                "{} file(s) checked — {clean} clean, {} with errors, {n} error(s) total",
                per_file.len(),
                per_file.len() - clean
            );
            if n == 0 {
                ok_line!("{}", line);
            } else {
                eprintln!("{line}");
            }
        }
    }
    if n == 0 {
        0
    } else {
        1
    }
}

// ----- authority (the flagship) --------------------------------------------

fn cmd_authority(rest: &[String]) -> i32 {
    let (file, opts) = parse_opts(rest);
    if let Some(code) = refuse_extra_positionals("authority", &opts) {
        return code;
    }
    if let Some(code) = refuse_unknown_flags("authority", &opts) {
        return code;
    }
    if let Some(code) = refuse_unknown_modes(&opts) {
        return code;
    }
    // P9-01: `--within` is documented for `authority`, so the shared parser hands it to every form of
    // the command — and a form that does not answer it refuses it by name, never ignores it (§11.5: a
    // flag documented for a command reaches every verb of it).
    let asks_within = !opts.within.is_empty() || opts.within_file.is_some();
    if asks_within && opts.diff.is_some() {
        eprintln!("error: `authority --within` checks one program against a boundary; it cannot be combined with `--diff`");
        return 2;
    }
    if asks_within && opts.show_grants {
        eprintln!(
            "error: `--within` and `--grants` ask two different questions — what the program needs (`--grants`) \
             and whether a boundary holds it (`--within`); ask one at a time"
        );
        return 2;
    }
    if let Some(old_path) = opts.diff.clone() {
        let Some(new_arg) = file else {
            eprintln!("error: `authority --diff` needs <old.lock> and <new.lock-or-package-dir>");
            return 2;
        };
        return cmd_authority_diff(&old_path, &new_arg, &opts);
    }
    let Some(file) = file else {
        eprintln!("error: `authority` needs a file or package directory");
        return 2;
    };
    // A package directory is checked as `authority DIR` reads it (routine run 21); a `.dwx` carries a manifest, not the calls
    // a counterexample names.
    if asks_within && looks_like_dwx(&file) {
        eprintln!(
            "error: `authority --within` reads a source file or a package directory; a `.dwx` is not checked against a \
             boundary yet — name its source"
        );
        return 2;
    }
    if std::path::Path::new(&file).is_dir() {
        return authority_package(&file, &opts);
    }
    // A `.dwx` is the format you SHIP, and the Book's claim for it is "authority that travels with
    // the code". The review command could not read it (campaign finding C65): it fell through to
    // the source loader and died on invalid UTF-8, while `run` happily verified the same embedded
    // manifest and announced the effects. The manifest was always there; nothing asked it.
    if looks_like_dwx(&file) {
        return authority_artifact(&file, &opts);
    }
    let (map, id, src) = match load(&file) {
        Ok(x) => x,
        Err(c) => return c,
    };
    let checked = check_source(id, &src);
    if errors(&checked.diagnostics) > 0 {
        print_diagnostics("authority", &checked.diagnostics, &map, None, opts.json);
        return 1;
    }
    let report = source_authority_report(&file, &map, &checked, manifest_scopes(&file), &manifest_python_allowlist(&file), &opts);
    if asks_within {
        let uses = crate::within::use_sites(&checked.module, &checked.result.node_types);
        return authority_within(&map, &[&checked.module], uses, report, &opts);
    }
    if opts.show_grants && !opts.json {
        print!("{}", render_required_grants(&report));
        return 0;
    }
    if opts.json {
        note_json_emitted();
        println!("{}", envelope_to_string("authority", &[], Some(report), &map));
    } else {
        print!("{}", render_authority(&report));
    }
    0
}

/// P9-01: `delulu authority FILE --within BOUNDARY` — is everything the program asks for inside the
/// boundary? The boundary is parsed by `Grants::add`, the parser `run --grant` uses, and is only ever
/// checked against: nothing here grants it. The verdict is `within.rs`'s; exit 0 for *within* and 1 for
/// any other answer, which the report names (`--json` carries it under `authority.within`).
fn authority_within(
    map: &SourceMap,
    modules: &[&delulu_syntax::ast::Module],
    uses: crate::within::UseSites,
    mut report: Json,
    opts: &Opts,
) -> i32 {
    let mut lines: Vec<String> = opts.within.clone();
    if let Some(f) = &opts.within_file {
        if std::path::Path::new(f).is_dir() {
            eprintln!("error: `--within-file {f}` is a directory; it takes a file of grants, one a line");
            return 2;
        }
        match std::fs::read_to_string(f) {
            Ok(text) => {
                lines.extend(text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string))
            }
            Err(e) => {
                eprintln!("error: {}", unreadable(f, &e));
                return 2;
            }
        }
    }
    let mut boundary = Grants::default();
    for g in &lines {
        if let Err(e) = boundary.add(g) {
            eprintln!("error: bad --within grant: {e}");
            return 2;
        }
    }
    let mut walk = requested_scopes(modules);
    walk.requests = uses.requests;
    walk.files = uses.files;
    let (reqs, unsupported) = requirements(&report, &walk);
    let v = crate::within::verdict(&reqs, &unsupported, &boundary);
    let code = if v.outcome == crate::within::Outcome::Within { 0 } else { 1 };
    if opts.json {
        if let Some(obj) = report.as_object_mut() {
            obj.insert("within".into(), crate::within::verdict_json(&v, &lines, map));
        }
        note_json_emitted();
        println!("{}", envelope_to_string("authority", &[], Some(report), map));
    } else {
        print!("{}", crate::within::render_verdict(&v, report["program"].as_str().unwrap_or("?"), map));
    }
    code
}

/// RW 6.73: the requests in a program's text that a run's own grants do not cover — `authority --within` asked of the
/// grants the run holds, by the same requirement list and the same decision, so a run and `authority` can never
/// disagree about what is missing. A refusal for one grant then names every grant the text shows the run lacks,
/// instead of one run per grant. Only *exceeds*: a request whose scope the program computes, against a grant of its
/// kind, is decided when it runs, as before (`requested_computed`). `file` is the run's argument: a source file, or a
/// package directory whose flattened program `checked` is.
pub(crate) fn lacking_grants(
    file: &str,
    is_package: bool,
    map: &SourceMap,
    checked: &delulu_check::Checked,
    granted: &Grants,
) -> Vec<crate::within::Finding> {
    let dir = if is_package {
        std::path::PathBuf::from(file)
    } else {
        std::path::Path::new(file).parent().unwrap_or_else(|| std::path::Path::new(".")).to_path_buf()
    };
    let (_, opts) = parse_opts(&[]);
    let report = source_authority_report(file, map, checked, scopes_in_dir(&dir), &python_allowlist_in_dir(&dir), &opts);
    let uses = crate::within::use_sites(&checked.module, &checked.result.node_types);
    let mut walk = requested_scopes(&[&checked.module]);
    walk.requests = uses.requests;
    walk.files = uses.files;
    let (reqs, unsupported) = requirements(&report, &walk);
    let v = crate::within::verdict(&reqs, &unsupported, granted);
    v.findings.into_iter().filter(|f| f.outcome == crate::within::Outcome::Exceeds && !f.grant.is_empty()).collect()
}

/// The authority report of one checked source file, stamped in the one order `delulu authority`
/// stamps it. Shared with `delulu examples` (P4-10), whose programs are embedded in the binary, so
/// the report an example ships with is the report `authority` would print for it — not a second
/// derivation that could disagree.
fn source_authority_report(
    file: &str,
    map: &SourceMap,
    checked: &delulu_check::Checked,
    mut scopes: delulu_check::ScopeInfo,
    python_allowlist: &[String],
    opts: &Opts,
) -> Json {
    // Foreign blocks the program declares + its embedded-Python use → the `foreign_calls` array under
    // the "outside the proof" separator (spec §6). A program with no `foreign` blocks and no Python
    // use yields `[]`, keeping the report byte-identical to Stage 3 (criterion 7).
    scopes.foreign_calls = foreign_calls_json(&checked.module, map, python_allowlist);
    let program = checked.module.name.dotted();
    let mut report = authority_report(&program, &checked.result, &scopes);
    stamp_custody(&mut report, opts);
    stamp_foreign_isolation(&mut report, opts);
    stamp_isolation(&mut report, opts);
    stamp_plugins(&mut report, &[&checked.module], map, |_| std::path::PathBuf::from(file));
    stamp_native_emission(&mut report, &checked.module);
    stamp_grants(&mut report, &[&checked.module]);
    stamp_secret_destinations(&mut report, &[&checked.module], map);
    // P9-05 (c): the requests, by the checker's type at each call — only when the program makes one (criterion 11).
    let requests = crate::within::request_destinations(&checked.module, &checked.result.node_types, map);
    if let (false, Some(obj)) = (requests.is_empty(), report.as_object_mut()) {
        obj.insert("requests".into(), json!(requests));
    }
    report
}

/// P9-04 (e), D-V2-135: where the program sends a secret, as far as its source shows (`within::secret_destinations`). Added
/// only when it sends one, so every other report is byte-identical (criterion 11, the `plugins` rule).
fn stamp_secret_destinations(report: &mut Json, modules: &[&delulu_syntax::ast::Module], map: &SourceMap) {
    let sends = crate::within::secret_destinations(modules, map);
    if let (false, Some(obj)) = (sends.is_empty(), report.as_object_mut()) {
        obj.insert("secret_destinations".into(), json!(sends));
    }
}

/// The authority report of a program held as TEXT (an embedded example): checked as `label`, with no
/// manifest and default options. `Err` carries the number of errors when it does not check.
pub(crate) fn authority_of_text(label: &str, src: &str) -> Result<Json, usize> {
    let mut map = SourceMap::new();
    let id = map.add_file(label, src);
    let checked = check_source(id, src);
    let n = errors(&checked.diagnostics);
    if n > 0 {
        return Err(n);
    }
    let (_, opts) = parse_opts(&[]);
    Ok(source_authority_report(label, &map, &checked, delulu_check::ScopeInfo::default(), &[], &opts))
}

/// `delulu authority <file> --grants`: the exact `--grant` flags, one per line, ready to paste.
///
/// NE-10: the archive's `INSTALL.txt` said *"Run `delulu authority <file>` first and the required
/// grants are the list it prints"* and the report printed no such list — the grammar lived only in
/// `crates/delulu-runtime/src/broker.rs`, or could be discovered by provoking `DL0703` one flag at
/// a time. The lines below are the answer to "what do I type to run this?", and they are a
/// REQUIREMENT, never a permission: printing them grants nothing.
fn render_required_grants(report: &Json) -> String {
    let grants: Vec<&str> =
        report["required_grants"].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).collect()).unwrap_or_default();
    let mut out = String::new();
    if grants.is_empty() {
        out.push_str("(no grants needed — this program is provably pure)\n");
        return out;
    }
    out.push_str("Grants `");
    out.push_str(report["program"].as_str().unwrap_or("?"));
    out.push_str("` requires — what to type, not what it has been given:\n");
    // Each is a string of the program's, offered to be pasted into a shell (PASTE-1).
    let mut unsafe_to_paste = Vec::new();
    for g in &grants {
        match delulu_diag::pasteable(g) {
            Some(g) => {
                out.push_str("  --grant ");
                out.push_str(&g);
                out.push('\n');
            }
            None => unsafe_to_paste.push(delulu_diag::terminal_line(g)),
        }
    }
    if !unsafe_to_paste.is_empty() {
        out.push_str("\nThe program also asks for what no shell takes as it is written. Not offered to paste; read it first:\n");
        for g in &unsafe_to_paste {
            out.push_str("  ");
            out.push_str(g);
            out.push('\n');
        }
    }
    // An UPPERCASE placeholder is a shape to fill in, and saying so once is cheaper than a reader
    // pasting `fs.read=PATH` and watching it fail.
    const PLACEHOLDERS: [&str; 8] = ["PATH", "HOST", "VALUE", "DEVICE", "PATTERN", "LOGICAL", "DIM", "NAME"];
    if grants.iter().any(|g| PLACEHOLDERS.iter().any(|p| g.contains(p))) {
        out.push_str(
            "\nAn UPPERCASE word is a placeholder the program does not name in its source — you \
             choose the value. A scope shown as written is what the program ASKS for; what it \
             receives is your decision.\n",
        );
    }
    out
}

/// A read-only AST walk collecting the literal scope arguments a program writes at its
/// capability-minting sites, per resource kind (verification findings NE-10 and NE-14).
///
/// `delulu authority agent_tool.delulu` printed `FsRead  (scope granted at runtime)` and
/// `"scopes": []` for a program whose source says `root.fs_read("./config")` and
/// `root.http(["example.com"])` in as many words, and the Atlas dropped them the same way. The
/// information was never missing — nothing read it.
///
/// **These are REQUESTED scopes, never granted ones**, and the two are not the same claim: kind is
/// static and scope is runtime (`docs/for-agents.md` [agents.effects]). What a program asks for is
/// in its text; what it receives is the operator's decision, and only `scopes` — computed from the
/// manifest and the grant — may be read as the second. A computed argument (`root.fs_read(dir)`)
/// is simply absent here: this walk reports literals and never guesses.
///
/// **What it cannot see, it says it cannot see** (SCOPE-HIDDEN-1, routine run 8). A minting site
/// whose scope is computed, or whose receiver is a `Root` under another name (a helper's parameter
/// `r`, a `let` alias), is not a literal this walk can attribute — so its KIND goes into `hidden`,
/// and [`required_grants`] prints that kind's placeholder beside the literals it did see. Before,
/// one literal site of a kind silenced the placeholder for every other site of it, and
/// `authority --grants` named `fs.read=./data` alone for a program that also read `./secret`.
///
/// **And where** (P9-01, routine run 20): `authority --within` answers *exceeds* with the call that
/// asks for the scope, so the walk keeps the first call site of each literal, of each kind's first
/// hidden site, and of each kind's first minting call — the scopeless mints (`console`, `clock`, …)
/// included. The report's fields are unchanged by it.
///
/// **And every call** (P9-03, routine run 21): `grants propose` reads the requirement of the very call a run was refused at,
/// and the requirement list keeps each grant's FIRST call only — a refusal at a second call of the same grant matched no
/// `at`. So the walk also keeps every minting call, in source order, with what it asks for ([`MintSite`]).
pub(crate) struct ScopeWalk {
    pub(crate) found: BTreeMap<String, Vec<String>>,
    pub(crate) hidden: std::collections::BTreeSet<String>,
    pub(crate) lit_at: BTreeMap<(String, String), delulu_diag::Span>,
    pub(crate) hidden_at: BTreeMap<String, delulu_diag::Span>,
    pub(crate) mint_at: BTreeMap<String, delulu_diag::Span>,
    pub(crate) sites: Vec<MintSite>,
    /// Each `http.get_with_secret`, with its secret and destination as far as the source shows them (RW 2.11, D-V2-180).
    pub(crate) sends: Vec<crate::within::SecretSend>,
    /// Each request, by the checker's type at its call (`within::request_sites`), set only by a caller that decides a verdict
    /// and holds the types — empty for `--grants`, whose line for a request is its mint's (D-V2-181).
    pub(crate) requests: Vec<crate::within::RequestSite>,
    /// Each file use whose path the source writes (D-V2-185), set as `requests` is.
    pub(crate) files: Vec<crate::within::FileUseSite>,
}

/// One capability-minting call (P9-03): where it is, the kind it mints, the literal scopes it writes, and whether it asks for
/// a scope the source does not show (a computed argument, a `Root` under another name — `ScopeWalk::hide`'s sites).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MintSite {
    pub(crate) at: delulu_diag::Span,
    pub(crate) kind: &'static str,
    pub(crate) lits: Vec<String>,
    pub(crate) hidden: bool,
}

impl ScopeWalk {
    fn record(&mut self, kind: &str, lit: &str, at: delulu_diag::Span) {
        let slot = self.found.entry(kind.to_string()).or_default();
        if !slot.iter().any(|s| s == lit) {
            slot.push(lit.to_string());
        }
        self.note(kind, lit, at);
    }

    /// Where a literal is asked for, without reporting it as `root`'s own (a secret's name through a
    /// `Root` under another name: the checker reports the name, the walk keeps only its call).
    fn note(&mut self, kind: &str, lit: &str, at: delulu_diag::Span) {
        self.lit_at.entry((kind.to_string(), lit.to_string())).or_insert(at);
    }

    fn hide(&mut self, kind: &str, at: delulu_diag::Span) {
        self.hidden.insert(kind.to_string());
        self.hidden_at.entry(kind.to_string()).or_insert(at);
    }

    fn site(&mut self, kind: &'static str, lits: Vec<String>, hidden: bool, at: delulu_diag::Span) {
        self.sites.push(MintSite { at, kind, lits, hidden });
    }

    fn walk_block(&mut self, b: &delulu_syntax::ast::Block) {
        for s in &b.stmts {
            self.walk_stmt(s);
        }
    }

    fn walk_stmt(&mut self, s: &delulu_syntax::ast::Stmt) {
        use delulu_syntax::ast::Stmt::*;
        match s {
            Let { value, .. } => self.walk_expr(value),
            // INDEX-TARGET-1: what `xs[…]` holds is asked for as any other expression.
            Assign { target, value, .. } => {
                self.walk_expr(value);
                target.index_exprs().into_iter().for_each(|i| self.walk_expr(i));
            }
            While { cond, body, .. } => {
                self.walk_expr(cond);
                self.walk_block(body);
            }
            For { iter, body, .. } => {
                self.walk_expr(iter);
                self.walk_block(body);
            }
            Break { .. } | Continue { .. } => {}
            Return { value, .. } => {
                if let Some(e) = value {
                    self.walk_expr(e);
                }
            }
            Expr(e) => self.walk_expr(e),
        }
    }

    fn walk_expr(&mut self, e: &delulu_syntax::ast::Expr) {
        use delulu_syntax::ast::Expr::*;
        match e {
            Method { recv, name, args, span, .. } => {
                self.walk_expr(recv);
                for a in args {
                    self.walk_expr(a);
                }
                // The receiver is the `Root` slice by NAME, not by type: this walk runs on the
                // parsed module beside `stamp_plugins`, and the name is what the source shows. A
                // shadowed binding would over-report rather than under-report, which is the safe
                // direction for a field labelled *requested*. A minting method on ANY other receiver
                // is a `Root` under another name (only `Root` has these methods, per the primitive
                // table): its literal is not attributed, and its kind is marked hidden.
                let is_root = matches!(&**recv, Var { path, .. }
                    if path.segs.len() == 1 && path.segs[0].name == "root");
                // P9-01: `verify` and `expose` are a secret's only primitives, and each carries
                // `Declassify` — so where nothing calls `root.declassify()`, the first of them is the
                // call that needs `--grant declassify` (`05_secrets` reaches the effect that way alone).
                if matches!(name.name.as_str(), "verify" | "expose") {
                    self.mint_at.entry("Declassify".to_string()).or_insert(*span);
                    self.site("Declassify", Vec::new(), false, *span);
                    return;
                }
                let kind = match name.name.as_str() {
                    "fs_read" => "FsRead",
                    "fs_write" => "FsWrite",
                    "http" => "Http",
                    "sensor" => "Sensor",
                    "actuator" => "Actuator",
                    "compute" => "Compute",
                    "secret" => "Secret",
                    "python" => "Python",
                    "foreign" => "ForeignLoad",
                    // P9-01: the mints that take no scope. Their call is what a counterexample names;
                    // they have nothing to record and nothing to hide.
                    "console" => "Console",
                    "clock" => "Clock",
                    "rand" => "Rand",
                    "declassify" => "Declassify",
                    "plugin_host" => "PluginHost",
                    "foreign_load" => "ForeignLoad",
                    _ => return,
                };
                self.mint_at.entry(kind.to_string()).or_insert(*span);
                if matches!(name.name.as_str(), "console" | "clock" | "rand" | "declassify" | "plugin_host" | "foreign_load") {
                    self.site(kind, Vec::new(), false, *span);
                    return;
                }
                // SECRET-HIDDEN-1 (routine run 20): a secret's NAME is reported by the checker, which
                // reads the receiver's TYPE (`check_method` records a string-literal argument of any
                // `Root`) — so a literal through a `Root` under another name is already named, and only
                // a COMPUTED name is unseen. That, and only that, hides the kind; before, nothing read
                // the hidden secret at all, and `authority --grants` named no secret for a program that
                // reads one under a computed name.
                if name.name == "secret" {
                    match args.first().and_then(literal_str) {
                        Some(s) if is_root => {
                            self.record(kind, &s, *span);
                            self.site(kind, vec![s], false, *span);
                        }
                        Some(s) => {
                            self.note(kind, &s, *span);
                            self.site(kind, vec![s], false, *span);
                        }
                        None => {
                            self.hide(kind, *span);
                            self.site(kind, Vec::new(), true, *span);
                        }
                    }
                    return;
                }
                if !is_root {
                    self.hide(kind, *span);
                    self.site(kind, Vec::new(), true, *span);
                    return;
                }
                let Some(first) = args.first() else { return };
                let (mut lits, mut hidden) = (Vec::new(), false);
                let items: Vec<&delulu_syntax::ast::Expr> = match first {
                    List { items, .. } => items.iter().collect(),
                    other => vec![other],
                };
                for it in items {
                    match literal_str(it) {
                        Some(s) => {
                            self.record(kind, &s, *span);
                            lits.push(s);
                        }
                        None => {
                            self.hide(kind, *span);
                            hidden = true;
                        }
                    }
                }
                self.site(kind, lits, hidden, *span);
            }
            List { items, .. } => items.iter().for_each(|it| self.walk_expr(it)),
            Record { fields, .. } => fields.iter().for_each(|(_, v)| self.walk_expr(v)),
            Call { callee, args, .. } => {
                self.walk_expr(callee);
                args.iter().for_each(|a| self.walk_expr(a));
            }
            Field { recv, .. } => self.walk_expr(recv),
            Index { recv, index, .. } => {
                self.walk_expr(recv);
                self.walk_expr(index);
            }
            Unary { operand, .. } => self.walk_expr(operand),
            Binary { lhs, rhs, .. } => {
                self.walk_expr(lhs);
                self.walk_expr(rhs);
            }
            If { cond, then_, else_, .. } => {
                self.walk_expr(cond);
                self.walk_block(then_);
                if let Some(e) = else_ {
                    self.walk_expr(e);
                }
            }
            Match { scrutinee, arms, .. } => {
                self.walk_expr(scrutinee);
                arms.iter().for_each(|a| self.walk_expr(&a.body));
            }
            Lambda { body, .. } => self.walk_block(body),
            Try { inner, .. } => self.walk_expr(inner),
            Block(b) => self.walk_block(b),
            Spawn { args, .. } => args.iter().for_each(|a| self.walk_expr(a)),
            Recover { body, .. } => self.walk_block(body),
            Lit { .. } | Var { .. } | Consume { .. } => {}
        }
    }
}

/// The literal scopes per kind, and the kinds with a minting site whose scope the source does not
/// show (SCOPE-HIDDEN-1) — with where each was asked for (P9-01).
pub(crate) fn requested_scopes(modules: &[&delulu_syntax::ast::Module]) -> ScopeWalk {
    let mut w = ScopeWalk {
        found: BTreeMap::new(),
        hidden: Default::default(),
        lit_at: BTreeMap::new(),
        hidden_at: BTreeMap::new(),
        mint_at: BTreeMap::new(),
        sites: Vec::new(),
        sends: crate::within::secret_sends(modules),
        requests: Vec::new(),
        files: Vec::new(),
    };
    for m in modules {
        for item in &m.items {
            match item {
                Item::Fn(f) => w.walk_block(&f.body),
                Item::Test(t) => w.walk_block(&t.body),
                Item::Const(c) => w.walk_expr(&c.value),
                Item::Actor(a) => {
                    w.walk_block(&a.ctor.body);
                    for b in &a.behaviors {
                        w.walk_block(&b.body);
                    }
                    for f in &a.fns {
                        w.walk_block(&f.body);
                    }
                }
                _ => {}
            }
        }
    }
    for v in w.found.values_mut() {
        v.sort();
        v.dedup();
    }
    w
}

/// One `--grant` a program needs: the line to type, what it asks the runtime for, and where (P9-01).
///
/// `required_grants` prints these lines, and `authority --within` decides each against a boundary —
/// one list, so the flags an operator types and the verdict an agent reads can never disagree about
/// what a program asks for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Requirement {
    /// The `--grant` line, exactly as `required_grants` prints it.
    pub(crate) grant: String,
    pub(crate) ask: Ask,
    /// The first call in the source that asks for it, when one is attributable.
    pub(crate) at: Option<delulu_diag::Span>,
}

/// What a [`Requirement`] asks the runtime for, in the terms the runtime decides it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ask {
    /// A `root.<method>(…)` the runtime decides at the mint (`prim::call_root_method`): `console`,
    /// `clock`, `rand` and `declassify` take no argument; `fs_read`, `fs_write`, `http`, `secret`,
    /// `actuator`, `sensor` and `compute` take the literal the source writes (a secret's name, a
    /// device's name — the value and the envelope are the operator's grant data).
    Mint { method: &'static str, arg: Option<String> },
    /// A minting site whose scope the source does not show (SCOPE-HIDDEN-1, SECRET-HIDDEN-1).
    Hidden { method: &'static str },
    /// A foreign C library by its logical name; the binary's path is the operator's grant data.
    ForeignLib(String),
    /// A secret by its grant name, with the origin of every send of it the source shows (`None` for a computed URL):
    /// the mint decides the name, and each send is refused unless the grant's audience names its origin (P9-04 (c);
    /// RW 2.11, D-V2-180).
    Secret { name: String, to: Vec<Option<String>> },
    /// A send of a secret the source does not name (a parameter, a field), to the origin it shows (`None`: computed).
    SecretSend { to: Option<String> },
    /// A request, by its URL literal (`None`: computed), judged at its call against its capability's `net` entries, its
    /// path too where an entry names a pattern (P9-05 (a); D-V2-181). Decided by a verdict; the line an operator types for
    /// it is its mint's. By its HTTP `method` (P9-05 (d), D-V2-183: `post` a POST, every other request a GET).
    Request { url: Option<String>, method: &'static str },
    /// A file use whose path the source writes, judged at its call against its capability's directory (D-V2-185): through
    /// the capability's mint where the source shows it (`cap`), by the path alone where it does not. Decided by a verdict;
    /// the line an operator types for it is its mint's.
    FileUse { call: &'static str, path: String, cap: Option<crate::within::FsHeld> },
    /// A Python import: a module the program imports, or a pattern its manifest allows.
    PythonImport { name: String, pattern: bool },
    /// Python, with no import the source or the manifest names.
    PythonUnknown,
    /// Plugin loading: the artifact's path is checked at the load, against the roots and the manifest.
    PluginLoad,
}

/// The exact `--grant` flags this program needs, derived from its own authority report.
///
/// NE-10: the grant grammar was discoverable only by reading `crates/delulu-runtime/src/broker.rs`
/// or by provoking `DL0703` one flag at a time, while the shipped `INSTALL.txt` told an operator
/// *"Run `delulu authority <file>` first and the required grants are the list it prints."* It was
/// not. This is what makes that sentence true.
///
/// Where a scope is visible in the source the flag is spelled with it; where it is not, the flag
/// carries its placeholder (`fs.read=PATH`) — a shape to fill in, not a value to copy. A kind with
/// literals AND a site the source does not show carries both (SCOPE-HIDDEN-1). The list is
/// what the program **requires**, never what it has been granted: nothing here reports a decision
/// the operator has not made.
fn required_grants(report: &Json, walk: &ScopeWalk) -> Vec<String> {
    requirements(report, walk).0.into_iter().map(|r| r.grant).collect()
}

/// [`required_grants`], structured: each line with its [`Ask`] and its call site, and — second — the
/// capability kinds the program holds that no grant form bounds (`authority --within`'s
/// *unsupported*). Every kind the checker has today has a form, so the second list is empty on the
/// current language; it exists so a kind added later is NAMED rather than dropped by a skip branch.
pub(crate) fn requirements(report: &Json, walk: &ScopeWalk) -> (Vec<Requirement>, Vec<String>) {
    let requested = &walk.found;
    let hidden = &walk.hidden;
    let mut out: Vec<Requirement> = Vec::new();
    let mut unsupported: Vec<String> = Vec::new();
    fn push(out: &mut Vec<Requirement>, grant: String, ask: Ask, at: Option<delulu_diag::Span>) {
        if !out.iter().any(|r| r.grant == grant) {
            out.push(Requirement { grant, ask, at });
        }
    }
    // One scope a kind asks for: a literal the source writes (with its call), or the kind's
    // placeholder where the source does not show one (with the hidden site, else the first mint).
    enum Scope {
        Lit(String, Option<delulu_diag::Span>),
        Unseen(Option<delulu_diag::Span>),
    }
    let unseen_at = |kind: &str| walk.hidden_at.get(kind).or_else(|| walk.mint_at.get(kind)).copied();
    let lit_at = |kind: &str, s: &str| walk.lit_at.get(&(kind.to_string(), s.to_string())).copied();
    let scopes_for = |kind: &str| -> Vec<Scope> {
        let mut all: Vec<String> = report["capabilities"]
            .as_array()
            .map(|caps| {
                caps.iter()
                    .filter(|c| c["kind"] == kind)
                    .flat_map(|c| c["scopes"].as_array().cloned().unwrap_or_default())
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        for s in requested.get(kind).cloned().unwrap_or_default() {
            if !all.contains(&s) {
                all.push(s);
            }
        }
        let unseen = all.is_empty() || hidden.contains(kind);
        let mut scopes: Vec<Scope> = all
            .into_iter()
            .map(|s| {
                let at = lit_at(kind, &s);
                Scope::Lit(s, at)
            })
            .collect();
        if unseen {
            scopes.push(Scope::Unseen(unseen_at(kind)));
        }
        scopes
    };
    // The device kinds read the walk alone; a hidden site adds the placeholder the same way.
    let devices_for = |kind: &str| -> Vec<Scope> {
        let all = requested.get(kind).cloned().unwrap_or_default();
        let unseen = all.is_empty() || hidden.contains(kind);
        let mut scopes: Vec<Scope> = all
            .into_iter()
            .map(|s| {
                let at = lit_at(kind, &s);
                Scope::Lit(s, at)
            })
            .collect();
        if unseen {
            scopes.push(Scope::Unseen(unseen_at(kind)));
        }
        scopes
    };
    let mint_at = |kind: &str| walk.mint_at.get(kind).copied();

    let kinds: Vec<String> = report["capabilities"]
        .as_array()
        .map(|caps| caps.iter().filter_map(|c| c["kind"].as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let effects: Vec<String> = report["effects"]
        .as_array()
        .map(|es| es.iter().filter_map(|e| e.as_str().map(str::to_string)).collect())
        .unwrap_or_default();

    for k in &kinds {
        match k.as_str() {
            "Console" => push(&mut out, "console".into(), Ask::Mint { method: "console", arg: None }, mint_at("Console")),
            "Clock" => push(&mut out, "clock".into(), Ask::Mint { method: "clock", arg: None }, mint_at("Clock")),
            "Rand" => push(&mut out, "rand".into(), Ask::Mint { method: "rand", arg: None }, mint_at("Rand")),
            "FsRead" | "FsWrite" => {
                let (key, method) = if k == "FsRead" { ("fs.read", "fs_read") } else { ("fs.write", "fs_write") };
                for s in scopes_for(k) {
                    match s {
                        Scope::Lit(s, at) => push(&mut out, format!("{key}={s}"), Ask::Mint { method, arg: Some(s) }, at),
                        Scope::Unseen(at) => push(&mut out, format!("{key}=PATH"), Ask::Hidden { method }, at),
                    }
                }
            }
            "Http" => {
                for s in scopes_for("Http") {
                    match s {
                        Scope::Lit(s, at) => {
                            // D-NE-28: a special-use host is granted only by its explicit spelling, so the
                            // line to paste must be that spelling (a plain `net=` would be refused).
                            let line = if delulu_runtime::netclass::special_use_class(&s).is_some() {
                                format!("net.special={s}")
                            } else {
                                format!("net={s}")
                            };
                            push(&mut out, line, Ask::Mint { method: "http", arg: Some(s) }, at);
                        }
                        Scope::Unseen(at) => push(&mut out, "net=HOST".into(), Ask::Hidden { method: "http" }, at),
                    }
                }
            }
            "Actuator" | "Sensor" | "Compute" => {
                let method = match k.as_str() {
                    "Actuator" => "actuator",
                    "Sensor" => "sensor",
                    _ => "compute",
                };
                let line = |dev: &str| match method {
                    "actuator" => format!("actuator={dev}:DIM=lo..hi"),
                    "sensor" => format!("sensor={dev}"),
                    _ => format!("compute={dev}:memory_bytes=N"),
                };
                for s in devices_for(k) {
                    match s {
                        Scope::Lit(s, at) => push(&mut out, line(&s), Ask::Mint { method, arg: Some(s) }, at),
                        Scope::Unseen(at) => push(&mut out, line("DEVICE"), Ask::Hidden { method }, at),
                    }
                }
            }
            // P2 (D-V2-27): a program that reaches for `root.plugin_host()` needs somewhere to load
            // from. The placeholder is a PATH because the source cannot say which artifact an
            // operator will permit — that is the operator's half of the decision.
            "PluginHost" => push(&mut out, "plugin=PATH".into(), Ask::PluginLoad, mint_at("PluginHost")),
            // A capability kind no grant form bounds. Named — never dropped: a skip branch here is how a
            // verdict would answer *within* for authority it never looked at (§11.2).
            other => {
                if !unsupported.iter().any(|u| u == other) {
                    unsupported.push(other.to_string());
                }
            }
        }
    }
    // `Declassify` is reported as an effect, not as a capability line (spec §6), so it is read from
    // there — the one exception a reader would otherwise have to know.
    if effects.iter().any(|e| e == "Declassify") {
        push(&mut out, "declassify".into(), Ask::Mint { method: "declassify", arg: None }, mint_at("Declassify"));
    }
    // A secret the program sends carries the audience its sends need (RW 2.11, D-V2-180): a grant without one lets the
    // program hold the secret and refuses every send of it (P9-04 (c)), so the line names each origin the source shows, and
    // `HOST` for a send whose URL it computes.
    let secret_line = |name: &str, to: &[Option<String>]| {
        if to.is_empty() {
            format!("secret:{name}=VALUE")
        } else {
            let members: Vec<&str> = to.iter().map(|t| t.as_deref().unwrap_or("HOST")).collect();
            format!("secret:{name}@{}=VALUE", members.join(","))
        }
    };
    let sent_to = |secret: Option<&str>| {
        let mut to: Vec<Option<String>> = Vec::new();
        for send in walk.sends.iter().filter(|s| s.secret.as_deref() == secret) {
            if !to.contains(&send.to) {
                to.push(send.to.clone());
            }
        }
        to
    };
    for s in report["secrets"].as_array().cloned().unwrap_or_default() {
        if let Some(name) = s.as_str() {
            let to = sent_to(Some(name));
            push(&mut out, secret_line(name, &to), Ask::Secret { name: name.to_string(), to }, lit_at("Secret", name));
        }
    }
    // A send of a secret the source does not name: the line names the destination, and the operator the secret.
    for to in sent_to(None) {
        let at = walk.sends.iter().find(|s| s.secret.is_none() && s.to == to).map(|s| s.at);
        push(&mut out, secret_line("NAME", std::slice::from_ref(&to)), Ask::SecretSend { to }, at);
    }
    // Each request, when the caller set them (D-V2-181): named by the narrowest `net` line that takes it.
    for site in &walk.requests {
        // A POST is named with its method; a GET needs none (an entry naming no methods allows GET alone).
        let methods = if site.method == "GET" { String::new() } else { format!(":{}", site.method) };
        let grant = match site.url.as_deref() {
            Some(u) => {
                format!("net={}{methods}{}", delulu_runtime::prim::host_of(u), delulu_runtime::prim::request_path(u))
            }
            None => format!("net=HOST{methods}/PATH"),
        };
        out.push(Requirement { grant, ask: Ask::Request { url: site.url.clone(), method: site.method }, at: Some(site.at) });
    }
    // Each file use whose path the source writes, when the caller set them (D-V2-185): named by its capability's mint where
    // the source shows it — no grant lets a capability's own use leave its directory, so no wider line is proposed.
    for site in &walk.files {
        let key = if site.kind == "fs_read" { "fs.read" } else { "fs.write" };
        let grant = match &site.cap {
            Some(c) => format!("{key}={}", c.root),
            None => format!("{key}=PATH"),
        };
        let ask = Ask::FileUse { call: site.call, path: site.path.clone(), cap: site.cap.clone() };
        out.push(Requirement { grant, ask, at: Some(site.at) });
    }
    // SECRET-HIDDEN-1: a secret read under a name the source computes — the checker could not name it,
    // and the list named no secret at all.
    if hidden.contains("Secret") {
        push(&mut out, "secret:NAME=VALUE".into(), Ask::Hidden { method: "secret" }, unseen_at("Secret"));
    }
    // The two foreign flags come from the foreign section, because that is where a program's holes
    // in the proof are enumerated (spec §6) and nowhere else. The section carries three `abi`s —
    // `c`, `python` and `compute` — and only the first two are grants; `compute` already produced
    // its flag from the capability line above, so it must not also be read as a C library.
    for fc in report["foreign_calls"].as_array().cloned().unwrap_or_default() {
        match fc["abi"].as_str() {
            Some("python") => {
                let allow: Vec<String> = fc["allowlist"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                    .unwrap_or_default();
                // The manifest's allowlist is the authoritative answer; without one, the modules the
                // program statically imports are what it is asking for. `PATTERN` only when neither
                // is known, because a placeholder that could have been a real name is a worse
                // answer than the name.
                let seen: Vec<String> = fc["imports_seen"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                    .unwrap_or_default();
                let at = mint_at("Python");
                if !allow.is_empty() {
                    for p in allow {
                        push(&mut out, format!("foreign.python={p}"), Ask::PythonImport { name: p, pattern: true }, at);
                    }
                } else if !seen.is_empty() {
                    for p in seen {
                        push(&mut out, format!("foreign.python={p}"), Ask::PythonImport { name: p, pattern: false }, at);
                    }
                } else {
                    push(&mut out, "foreign.python=PATTERN".into(), Ask::PythonUnknown, at);
                }
            }
            Some("compute") => {}
            _ => {
                let at = mint_at("ForeignLoad");
                match fc["lib"].as_str() {
                    Some(lib) => push(&mut out, format!("foreign.c={lib}:PATH"), Ask::ForeignLib(lib.to_string()), at),
                    None => push(&mut out, "foreign.c=LOGICAL:PATH".into(), Ask::Hidden { method: "foreign" }, at),
                }
            }
        }
    }
    // `exec.native` is deliberately NOT here. A `@jit` hint does not make a program need the grant:
    // without it the program runs interpreted and says so with a DL1906 note (invariant 45 — a hint
    // may not change what a program may do, and `required_grants` is part of the authority report).
    // Claiming it as required would be an overstatement, and `attributes_cli.rs`'s twin test catches
    // exactly that. The request is already reported, as `native_emission.requested`, which is where
    // a caller reads it and where the grant grammar stays discoverable from the report.
    (out, unsupported)
}

/// Stamp `requested_scopes` (per capability and as a top-level map) and `required_grants` onto an
/// authority report. Strictly additive: no existing field changes type or meaning (NE-10, NE-14).
/// The `--grant` flags a program needs, for a caller that has only the source (PS-A-10's audit).
///
/// The same pipeline `authority` uses, not a second derivation of it: a dry run that disagreed with
/// `delulu authority` about what a program needs would be worse than no dry run.
pub(crate) fn required_grants_of(file: &str, checked: &delulu_check::Checked) -> Vec<String> {
    let scopes = manifest_scopes(file);
    let program = checked.module.name.dotted();
    let mut report = authority_report(&program, &checked.result, &scopes);
    stamp_grants(&mut report, &[&checked.module]);
    report["required_grants"]
        .as_array()
        .map(|a| a.iter().filter_map(|g| g.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

fn stamp_grants(report: &mut Json, modules: &[&delulu_syntax::ast::Module]) {
    let walk = requested_scopes(modules);
    if let Some(caps) = report["capabilities"].as_array_mut() {
        for c in caps.iter_mut() {
            let kind = c["kind"].as_str().unwrap_or("").to_string();
            let v = walk.found.get(&kind).cloned().unwrap_or_default();
            if let Some(obj) = c.as_object_mut() {
                obj.insert("requested_scopes".into(), json!(v));
                // A8: whether a minting site of this kind computes its scope, so a reader of the literals is told
                // they may not be all the program asks for (SCOPE-HIDDEN-1's kinds, per capability).
                obj.insert("requested_computed".into(), json!(walk.hidden.contains(&kind)));
            }
        }
    }
    let grants = required_grants(report, &walk);
    if let Some(obj) = report.as_object_mut() {
        obj.insert("requested_scopes".into(), json!(walk.found));
        obj.insert("required_grants".into(), json!(grants));
    }
}

/// Stamp the `plugins` array on an authority report (Stage 6 "Live", spec §6): the runtime plugins
/// this program **loads**, found by walking the checked AST for `load(host, "path", grant)` call
/// sites. Each entry carries the plugin's declared grant effects (from the `Grant { … }` literal),
/// its `loaded_at` source location, and — when the `.dpx` path resolves on disk — the artifact's
/// name, class, and signer identity (through the SAME `verify_signature` a load runs).
///
/// **Only added when the program actually loads a plugin** — a program with no `load` call gets no
/// `plugins` key, so every prior authority report is byte-identical (criterion 11). Grant/effects
/// extraction is best-effort over a literal `Grant { … }`; a computed grant reports what it can.
/// Whether any declaration in the module carries a `@jit` hint (Stage 10, invariant 46) — the
/// static form of "this program requests native-code emission".
pub(crate) fn module_requests_native(module: &delulu_syntax::ast::Module) -> bool {
    use delulu_syntax::ast::Item;
    let jit = |attrs: &[delulu_syntax::ast::Attribute]| attrs.iter().any(|a| a.name.name == "jit");
    jit(&module.attrs)
        || module.items.iter().any(|i| match i {
            Item::Fn(f) => jit(&f.attrs),
            Item::Actor(a) => jit(&a.attrs),
            // Every other `Item` has no `attrs` field at all, so none of them can carry a hint. That
            // is a fact about the AST, not a choice made here, and `jit_policy_cli.rs`'s
            // `every_ast_item_that_can_carry_an_attribute_is_one_the_native_hint_scan_looks_at`
            // reads `ast.rs` to keep it a fact — a `_ => false` that silently absorbs a new
            // attribute-carrying item is exactly how a hint would run unreported (C44).
            _ => false,
        })
}

/// Stamp `native_emission` on an authority report — ONLY when the program carries a `@jit` hint,
/// so every hint-free report stays byte-identical to 1.0 (the stamp_plugins pattern; house rule 4).
fn stamp_native_emission(report: &mut Json, module: &delulu_syntax::ast::Module) {
    if module_requests_native(module) {
        report["native_emission"] = serde_json::json!({ "requested": true, "via": "@jit" });
    }
}

/// The plugins the modules load, each from the folder of the file that names it (`path_of` a source's name).
fn stamp_plugins(
    report: &mut Json,
    modules: &[&delulu_syntax::ast::Module],
    map: &SourceMap,
    path_of: impl Fn(&str) -> std::path::PathBuf,
) {
    let mut entries: Vec<Json> = Vec::new();
    let mut loads = Vec::new();
    for item in modules.iter().flat_map(|m| &m.items) {
        match item {
            Item::Fn(f) => collect_plugin_loads(&f.body, &mut loads),
            Item::Actor(a) => {
                collect_plugin_loads(&a.ctor.body, &mut loads);
                a.behaviors.iter().for_each(|b| collect_plugin_loads(&b.body, &mut loads));
                a.fns.iter().for_each(|f| collect_plugin_loads(&f.body, &mut loads));
            }
            _ => {}
        }
    }
    for lc in &loads {
        let base = path_of(map.name(lc.span.file)).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let (line, _col) = map.position(lc.span.file, lc.span.start);
        let file_name = map.name(lc.span.file).to_string();
        let mut entry = json!({
            "path": lc.path,
            "grant": { "effects": lc.grant_effects },
            "loaded_at": [{ "file": file_name, "line": line }],
            "name": Json::Null,
            "class": Json::Null,
            "signed_by": Json::Null,
        });
        // Enrich from the artifact on disk when the path resolves (best-effort — a missing file is
        // not an error here; `authority` is a static report, not a loader).
        if let Some(p) = &lc.path {
            let full = base.join(p);
            if let Ok(bytes) = std::fs::read(&full) {
                if let Ok(dpx) = delulu_wasm::read_dpx(&bytes) {
                    let obj = entry.as_object_mut().unwrap();
                    obj.insert("name".into(), dpx.manifest.get("name").cloned().unwrap_or(Json::Null));
                    obj.insert("class".into(), json!(dpx.class));
                    let payload = if dpx.class == "verified" { dpx.dir.as_deref() } else { dpx.wasm.as_deref() };
                    if let delulu_runtime::SignatureStatus::Valid { signer } =
                        delulu_runtime::verify_signature(&dpx.manifest, payload, dpx.sig.as_deref())
                    {
                        obj.insert("signed_by".into(), json!(signer));
                    }
                }
            }
        }
        entries.push(entry);
    }
    if !entries.is_empty() {
        if let Some(obj) = report.as_object_mut() {
            obj.insert("plugins".to_string(), Json::Array(entries));
        }
    }
}

/// One `load(...)` call site found in the AST: the string-literal path (if literal), the grant's
/// declared effects (if a `Grant { effects: [...] }` literal), and the call span.
struct PluginLoad {
    path: Option<String>,
    grant_effects: Vec<String>,
    span: delulu_diag::Span,
}

/// Recursively collect `load(host, path, grant)` call sites in a block. `load` is the Stage-6
/// builtin (checker §3.1); we recognize it by callee name and read its literal arguments. The grant
/// argument resolves either from an inline `Grant { … }` literal or from a same-function
/// `let g = Grant { … }` binding (a single-level, best-effort resolution — a computed grant reports
/// what it can, honestly).
fn collect_plugin_loads(block: &delulu_syntax::ast::Block, out: &mut Vec<PluginLoad>) {
    use delulu_syntax::ast::{Expr, Stmt};
    type Grants = std::collections::HashMap<String, Vec<String>>;

    fn resolve_grant(arg: &Expr, grants: &Grants) -> Vec<String> {
        match arg {
            Expr::Record { .. } => grant_effects_of(arg),
            Expr::Var { path, .. } if path.segs.len() == 1 => grants.get(&path.segs[0].name).cloned().unwrap_or_default(),
            _ => Vec::new(),
        }
    }
    fn walk_expr(e: &Expr, out: &mut Vec<PluginLoad>, grants: &Grants) {
        match e {
            Expr::Call { callee, args, span, .. } => {
                if let Expr::Var { path, .. } = &**callee {
                    if path.segs.len() == 1 && path.segs[0].name == "load" {
                        out.push(PluginLoad {
                            path: args.get(1).and_then(literal_str),
                            grant_effects: args.get(2).map(|a| resolve_grant(a, grants)).unwrap_or_default(),
                            span: *span,
                        });
                    }
                }
                walk_expr(callee, out, grants);
                for a in args {
                    walk_expr(a, out, grants);
                }
            }
            Expr::Try { inner, .. } => walk_expr(inner, out, grants),
            Expr::Method { recv, args, .. } => {
                walk_expr(recv, out, grants);
                for a in args {
                    walk_expr(a, out, grants);
                }
            }
            Expr::List { items, .. } => items.iter().for_each(|i| walk_expr(i, out, grants)),
            Expr::Record { fields, .. } => fields.iter().for_each(|(_, fe)| walk_expr(fe, out, grants)),
            Expr::Field { recv, .. } => walk_expr(recv, out, grants),
            Expr::Index { recv, index, .. } => {
                walk_expr(recv, out, grants);
                walk_expr(index, out, grants);
            }
            Expr::Unary { operand, .. } => walk_expr(operand, out, grants),
            Expr::Binary { lhs, rhs, .. } => {
                walk_expr(lhs, out, grants);
                walk_expr(rhs, out, grants);
            }
            Expr::If { cond, then_, else_, .. } => {
                walk_expr(cond, out, grants);
                walk_block(then_, out, grants);
                if let Some(e) = else_ {
                    walk_expr(e, out, grants);
                }
            }
            Expr::Match { scrutinee, arms, .. } => {
                walk_expr(scrutinee, out, grants);
                arms.iter().for_each(|a| walk_expr(&a.body, out, grants));
            }
            Expr::Lambda { body, .. } => walk_block(body, out, grants),
            Expr::Block(b) => walk_block(b, out, grants),
            // Stage 7: a `load(…)` can sit inside spawn arguments or a recover block.
            Expr::Spawn { args, .. } => args.iter().for_each(|a| walk_expr(a, out, grants)),
            Expr::Recover { body, .. } => walk_block(body, out, grants),
            Expr::Lit { .. } | Expr::Var { .. } | Expr::Consume { .. } => {}
        }
    }
    fn walk_block(b: &delulu_syntax::ast::Block, out: &mut Vec<PluginLoad>, grants: &Grants) {
        // A block-local view of the grant bindings, so a `let g = Grant { … }` before a `load(…, g)`
        // resolves. Clone-on-extend keeps outer bindings visible without leaking inner ones out.
        let mut grants = grants.clone();
        for stmt in &b.stmts {
            match stmt {
                Stmt::Let { name, value, .. } => {
                    if let Expr::Record { path, .. } = value {
                        if path.segs.last().is_some_and(|s| s.name == "Grant") {
                            grants.insert(name.name.clone(), grant_effects_of(value));
                        }
                    }
                    walk_expr(value, out, &grants);
                }
                Stmt::Assign { target, value, .. } => {
                    walk_expr(value, out, &grants);
                    // INDEX-TARGET-1: a `load(…)` written in `xs[…]` loads as any other.
                    target.index_exprs().into_iter().for_each(|i| walk_expr(i, out, &grants));
                }
                Stmt::For { iter, body, .. } => {
                    walk_expr(iter, out, &grants);
                    walk_block(body, out, &grants);
                }
                Stmt::Break { .. } | Stmt::Continue { .. } => {}
                Stmt::While { cond, body, .. } => {
                    walk_expr(cond, out, &grants);
                    walk_block(body, out, &grants);
                }
                Stmt::Return { value, .. } => {
                    if let Some(e) = value {
                        walk_expr(e, out, &grants);
                    }
                }
                Stmt::Expr(e) => walk_expr(e, out, &grants),
            }
        }
    }
    walk_block(block, out, &std::collections::HashMap::new());
}

/// The string value of a string-literal expression (else `None` — a computed path is not extracted).
fn literal_str(e: &delulu_syntax::ast::Expr) -> Option<String> {
    use delulu_syntax::ast::{Expr, LitKind};
    match e {
        Expr::Lit { kind: LitKind::Str(s), .. } => Some(s.clone()),
        _ => None,
    }
}

/// The declared effect names of a literal `Grant { effects: ["Read", …], … }` expression (else
/// empty — a computed grant reports no static effects here).
fn grant_effects_of(e: &delulu_syntax::ast::Expr) -> Vec<String> {
    use delulu_syntax::ast::Expr;
    if let Expr::Record { fields, .. } = e {
        for (name, fe) in fields {
            if name.name == "effects" {
                if let Expr::List { items, .. } = fe {
                    return items.iter().filter_map(literal_str).collect();
                }
            }
        }
    }
    Vec::new()
}

/// RW 6.78 (1): the three options that label an authority report with the mode a run would have take the values
/// `run` takes, and nothing else. `authority --isolation bogus` was exit 0 with `isolation: "bogus"` written into the
/// report — a mistyped mode repeated back as a fact about the program — where `run --isolation bogus` is exit 2.
/// Refused in `run`'s own words, before the program is read, for every form of the command.
fn refuse_unknown_modes(opts: &Opts) -> Option<i32> {
    let refusal = match (opts.broker.as_deref(), opts.isolation.as_deref(), opts.foreign_isolation.as_deref()) {
        (Some(b), _, _) if !matches!(b, "embedded" | "daemon") => format!("unknown --broker mode `{b}` (embedded | daemon)"),
        (_, Some(i), _) if !matches!(i, "none" | "process" | "microvm") => {
            format!("unknown --isolation `{i}` (none | process | microvm)")
        }
        (_, _, Some(f)) if !matches!(f, "inproc" | "process") => format!("unknown --foreign-isolation `{f}` (inproc | process)"),
        _ => return None,
    };
    eprintln!("error: {refusal}");
    eprintln!("  nothing was done — a report labelled with a mode that does not exist would say what no run can have");
    Some(2)
}

/// Stamp the custody label on an authority report (Stage 5, playbook 5j): `embedded` unless the
/// caller passed `--broker daemon`. Additive JSON key; the human render prints it as a line.
fn stamp_custody(report: &mut Json, opts: &Opts) {
    let custody = if opts.broker.as_deref() == Some("daemon") { "daemon" } else { "embedded" };
    if let Some(obj) = report.as_object_mut() {
        obj.insert("custody".to_string(), json!(custody));
    }
}

/// Stamp the foreign-isolation label on an authority report (Stage 5 phase 5h, spec §5): the mode
/// that WOULD apply when this program runs — `process` if `--foreign-isolation process` (or daemon
/// mode's default), else `inproc`. Additive JSON key; the human render prints it only inside a
/// non-empty foreign section, so a no-foreign report stays byte-identical (criterion 7).
/// What an ORDINARY run's custody and foreign isolation are — the run-mode fields `delulu authority`
/// stamps with default options, which the Atlas deliberately leaves out of its embedded report
/// because they belong to a run, not to the program. The chain's execution boundary (P4-11) states
/// them from here, so the default is written in one place.
pub(crate) fn ordinary_run_mode() -> Json {
    let (_, opts) = parse_opts(&[]);
    let mut v = json!({});
    stamp_custody(&mut v, &opts);
    stamp_foreign_isolation(&mut v, &opts);
    v
}

fn stamp_foreign_isolation(report: &mut Json, opts: &Opts) {
    let daemon = opts.broker.as_deref() == Some("daemon");
    let mode = match opts.foreign_isolation.as_deref() {
        Some("process") => "process",
        Some("inproc") => "inproc",
        _ => {
            if daemon {
                "process"
            } else {
                "inproc"
            }
        }
    };
    if let Some(obj) = report.as_object_mut() {
        obj.insert("foreign_isolation".to_string(), json!(mode));
    }
}

/// Why `--isolation microvm` is unavailable here (`Err(detail)`), or `Ok(())` when this host can boot
/// one. On Linux every prerequisite is ATTEMPTED — `/dev/kvm` opened, the VMM asked its version, the
/// guest image's manifest read (PS-C; the boot then checks the bytes it boots against it) — and the
/// first that fails is the detail; everywhere else it is a platform refusal. Honest by construction
/// (trap 8): there is no code path that quietly substitutes weaker isolation.
#[cfg(target_os = "linux")]
pub(crate) fn microvm_unavailable() -> Result<(), String> {
    crate::microvm::prerequisites().map(|_| ())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn microvm_unavailable() -> Result<(), String> {
    Err(format!("`--isolation microvm` requires Linux x86_64/aarch64 with KVM; this platform is `{}`", std::env::consts::OS))
}

/// Stamp the requested isolation profile on an authority report (Stage 5 phase 5i, spec §6) —
/// only when `--isolation` was passed, so a default report stays byte-identical to prior stages
/// (criterion 11). An unattainable `microvm` request is labeled unavailable, never affirmed.
fn stamp_isolation(report: &mut Json, opts: &Opts) {
    let Some(iso) = &opts.isolation else { return };
    let label = if iso == "microvm" && microvm_unavailable().is_err() {
        "microvm (unavailable here — a run refuses with DL1408; see spec §6.1)".to_string()
    } else {
        iso.clone()
    };
    if let Some(obj) = report.as_object_mut() {
        obj.insert("isolation".to_string(), json!(label));
    }
}

pub(crate) fn strs(v: &Json) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// `report`, every string in it safe to print on a line of its own. FORGED-REPORT-1 (D-V2-252): the scopes, secrets, paths and
/// names in it are the program's own strings, and one with a cursor movement or a line break wrote the lines a person
/// decides by. `--json` carries them exactly.
pub(crate) fn for_a_person(report: &Json) -> Json {
    match report {
        Json::String(s) => Json::String(delulu_diag::terminal_line(s).into_owned()),
        Json::Array(a) => a.iter().map(for_a_person).collect(),
        Json::Object(o) => {
            Json::Object(o.iter().map(|(k, v)| (delulu_diag::terminal_line(k).into_owned(), for_a_person(v))).collect())
        }
        other => other.clone(),
    }
}

fn render_authority(report: &Json) -> String {
    use std::fmt::Write as _;
    let report = &for_a_person(report);
    let mut out = String::new();
    let name = report["program"].as_str().unwrap_or("?");
    let catalog = crate::locale::active_catalog();
    let _ = writeln!(out, "{}", delulu_diag::render_cli(delulu_diag::CLI_AUTHORITY_HEADER, catalog, &[("program", name)]));
    let modules = strs(&report["modules"]);
    if !modules.is_empty() {
        let _ = writeln!(out, "  modules:      {}", modules.join(", "));
    }
    let effects = strs(&report["effects"]);
    let _ = writeln!(
        out,
        "  effects:      {}",
        if effects.is_empty() { "(none — provably pure)".to_string() } else { effects.join(", ") }
    );
    let caps = report["capabilities"].as_array().cloned().unwrap_or_default();
    if caps.is_empty() {
        let _ = writeln!(out, "  capabilities: (none)");
    } else {
        let _ = writeln!(out, "  capabilities:");
        for c in &caps {
            let kind = c["kind"].as_str().unwrap_or("?");
            let scope_str = delulu_atlas::scope_words(c);
            let _ = writeln!(out, "    - {kind:<8} {scope_str}");
        }
    }
    let secrets = strs(&report["secrets"]);
    let _ = writeln!(out, "  secrets:      {}", if secrets.is_empty() { "(none)".to_string() } else { secrets.join(", ") });
    // The credential-exposure line (`HARDENING_CAMPAIGN.md` C25).
    //
    // Every fact needed to conclude "a credential can leave this program" was ALREADY in this
    // report — `Declassify` on the effects line, the names on the secrets line, the reach on the
    // foreign/effects lines — and the reader had to join three separate lines to see it. That is the
    // wrong division of labour: this report exists to be read by a human (or an agent) deciding
    // whether to type `--grant declassify`, and the decision turns precisely on the join. So the
    // report states the conclusion.
    //
    // It reports CAPABILITY, never behaviour: `Declassify` in the row means `expose` *can* be
    // called, not that it is. Nothing here changes what the language permits — no new refusal, no
    // change to any grant relation — it is strictly a sentence about facts already computed. The
    // machine channel is unchanged for the same reason: `--json` already carries `effects`,
    // `secrets`, and `foreign_calls`, so an agent could always derive this; only the human could not.
    if effects.iter().any(|e| e == "Declassify") && !secrets.is_empty() {
        let foreign_reach = report["foreign_calls"].as_array().is_some_and(|a| !a.is_empty());
        let mut reach: Vec<&str> = Vec::new();
        if foreign_reach {
            reach.push("foreign code (outside the proof)");
        }
        if effects.iter().any(|e| e == "Net") {
            reach.push("the network");
        }
        if effects.iter().any(|e| e == "Write") {
            reach.push("files/console");
        }
        if reach.is_empty() {
            let _ =
                writeln!(out, "  exposure:     {} declassifiable, but this program has no egress in its row", secrets.join(", "));
        } else {
            let _ = writeln!(out, "  exposure:     {} declassifiable -> {}", secrets.join(", "), reach.join(", "));
            let _ = writeln!(
                out,
                "                an exposed secret is an ordinary value; the language cannot follow it past `expose`"
            );
        }
    }
    let pure = strs(&report["pure_functions"]);
    // Bounded for the human, complete for the machine — D38's rule, which this line did not follow
    // (campaign finding C67). On a 24,600-line program the list is 2,536 names on ONE line of 28,242
    // characters, which buries the six lines a reviewer actually came for: the effects, the
    // capabilities, the secrets and the exposure verdict. `--json` carries every name in
    // `authority.pure_functions` and is deliberately uncapped, so nothing is lost — the count is what
    // carries the meaning here anyway ("2,536 of 2,539 functions cannot touch the world"), not the
    // roll-call.
    const MAX_HUMAN_PURE_FNS: usize = 40;
    let _ = writeln!(
        out,
        "  pure fns:     {}",
        if pure.is_empty() {
            "(none)".to_string()
        } else if pure.len() <= MAX_HUMAN_PURE_FNS {
            pure.join(", ")
        } else {
            format!(
                "{} total — showing {}: {}, … (`--json` lists every one under `authority.pure_functions`)",
                pure.len(),
                MAX_HUMAN_PURE_FNS,
                pure.iter().take(MAX_HUMAN_PURE_FNS).cloned().collect::<Vec<_>>().join(", ")
            )
        }
    );
    // Foreign code lives OUTSIDE the effect proof. With none declared, the report is byte-identical
    // to Stage 3 (criterion 7); with foreign blocks, they list under the mandated separator line.
    // The custody label (Stage 5): where authority lives when this program runs. The JSON report
    // always carries it (criterion 11: "custody label present in reports"); the HUMAN render shows
    // it only when custody is non-default (daemon), so the default embedded report stays
    // byte-identical to Stages 1–4 (criterion 11's no-regression half, matching the run path).
    if let Some(custody) = report["custody"].as_str() {
        if custody != "embedded" {
            let _ = writeln!(out, "  custody:      {custody}");
        }
    }
    // The isolation profile (Stage 5 phase 5i): present only when explicitly requested, so the
    // default report is byte-identical to prior stages (criterion 11).
    if let Some(iso) = report["isolation"].as_str() {
        if iso == "process" {
            // NE-16b/PS-0-01: `process` is a boundary around FOREIGN code, not around the program.
            let _ = writeln!(out, "  isolation:    process (foreign code only — the verified program stays in-process)");
        } else {
            let _ = writeln!(out, "  isolation:    {iso}");
        }
    }
    // Native-code emission (Stage 10, invariant 46): the line appears ONLY when the program
    // actually carries a `@jit` hint, so every hint-free report stays byte-identical to 1.0.
    // `authority` is static (kind, not grants — §5.3): it reports the REQUEST; whether the run
    // was granted `exec.native` is answered at run time (DL1906 when it was not).
    if report["native_emission"]["requested"].as_bool() == Some(true) {
        let _ = writeln!(
            out,
            "  native-emission: requested (`@jit`) — off by default; granted only by explicit `--grant exec.native` (no native tier exists in v1.x)"
        );
    }
    let foreign = report["foreign_calls"].as_array().cloned().unwrap_or_default();
    if foreign.is_empty() {
        let _ = writeln!(out, "  foreign:      (none — no code outside the guarantee)");
    } else {
        let _ = writeln!(out, "  foreign:");
        let _ = writeln!(out, "    {}", delulu_diag::render_cli(delulu_diag::CLI_AUTHORITY_FOREIGN_SEPARATOR, catalog, &[]));
        // Stage 5 phase 5h: which isolation profile bounds these foreign libraries' blast radius when
        // the program runs (spec §5). `process` = each library in an isolated worker subprocess (a
        // crash is DL1409, the host survives); `inproc` = Stage-4 in-process (a crash takes the host).
        let iso = report["foreign_isolation"].as_str().unwrap_or("inproc");
        let _ = writeln!(out, "    isolation: {iso}");
        for f in &foreign {
            let abi = f["abi"].as_str().unwrap_or("c");
            if abi == "python" {
                // The embedded-Python entry: the import allowlist (interface gate, §5.3) and the
                // statically-seen imports — no lib/symbols/binary.
                let allow = strs(&f["allowlist"]);
                let seen = strs(&f["imports_seen"]);
                let allow_str = if allow.is_empty() { "(none granted)".to_string() } else { allow.join(", ") };
                let seen_str = if seen.is_empty() { "(none seen statically)".to_string() } else { seen.join(", ") };
                let _ = writeln!(out, "    - python  allowlist: [{allow_str}]  imports seen: [{seen_str}]");
                continue;
            }
            if abi == "compute" {
                // `compute/<device> [kernels…]` — the shape spec §7.1 names. The kernels are the
                // names the program dispatches; which ARTIFACT each resolves to, and its hash, is
                // a grant-time human decision reported by the run, not by this static command.
                let devices = strs(&f["devices"]);
                let kernels = strs(&f["kernels"]);
                let ks = if kernels.is_empty() { "(none named statically)".to_string() } else { kernels.join(", ") };
                for d in &devices {
                    let _ = writeln!(
                        out,
                        "    - compute/{d} [{ks}]  (kernels are signed artifacts; what they compute is not proven)"
                    );
                }
                if devices.is_empty() {
                    let _ = writeln!(out, "    - compute/(device chosen at runtime) [{ks}]");
                }
                continue;
            }
            let lib = f["lib"].as_str().unwrap_or("?");
            let symbols = strs(&f["symbols"]);
            let binary = f["granted_path"].as_str().unwrap_or("(chosen by the human at grant time)");
            let _ = writeln!(out, "    - {abi} {lib} [{}]  binary: {binary}", symbols.join(", "));
        }
    }
    // The runtime plugins this program loads (Stage 6, spec §6). Present only when the program has a
    // `load(...)` call, so a plugin-free report is byte-identical to prior stages (criterion 11).
    if let Some(plugins) = report["plugins"].as_array() {
        if !plugins.is_empty() {
            let _ = writeln!(out, "  plugins:");
            for p in plugins {
                let name = p["name"].as_str().unwrap_or_else(|| p["path"].as_str().unwrap_or("?"));
                let class = p["class"].as_str().unwrap_or("?");
                let effects = strs(&p["grant"]["effects"]);
                let eff = if effects.is_empty() { "(none)".to_string() } else { effects.join(", ") };
                let signed = p["signed_by"].as_str().map(|s| format!("  signed-by {s}")).unwrap_or_default();
                let loc = p["loaded_at"].as_array().and_then(|a| a.first());
                let at = loc
                    .map(|l| format!("{}:{}", l["file"].as_str().unwrap_or("?"), l["line"].as_i64().unwrap_or(0)))
                    .unwrap_or_default();
                let _ = writeln!(out, "    - {name} [{class}]  grant.effects: [{eff}]  loaded at {at}{signed}");
            }
        }
    }
    out
}

fn manifest_scopes(file: &str) -> delulu_check::ScopeInfo {
    let dir = std::path::Path::new(file).parent().unwrap_or_else(|| std::path::Path::new("."));
    scopes_in_dir(dir)
}

fn scopes_in_dir(dir: &std::path::Path) -> delulu_check::ScopeInfo {
    match std::fs::read_to_string(dir.join("delulu.toml")) {
        Ok(src) => parse_manifest(&src).scope_info(),
        Err(_) => delulu_check::ScopeInfo::default(),
    }
}

/// The manifest's declared `foreign.python` import allowlist next to `file` (empty when no manifest).
fn manifest_python_allowlist(file: &str) -> Vec<String> {
    python_allowlist_in_dir(std::path::Path::new(file).parent().unwrap_or_else(|| std::path::Path::new(".")))
}

fn python_allowlist_in_dir(dir: &std::path::Path) -> Vec<String> {
    match std::fs::read_to_string(dir.join("delulu.toml")) {
        Ok(src) => parse_manifest(&src).foreign_python,
        Err(_) => Vec::new(),
    }
}

// ----- package mode (multi-module, Stage 2) --------------------------------

fn cmd_build(rest: &[String]) -> i32 {
    let (path, opts) = parse_opts(rest);
    if let Some(code) = refuse_extra_positionals("build", &opts) {
        return code;
    }
    if let Some(code) = refuse_unknown_flags("build", &opts) {
        return code;
    }
    let Some(path) = path else {
        eprintln!("error: `build` needs a source file (`--target wasm`) or a package directory");
        return 2;
    };
    // `build --target wasm <file.delulu>` emits a `.dwx` artifact (Stage 3 §5); so does a package directory, compiled as
    // the program `run <dir>` runs.
    if opts.target.as_deref() == Some("wasm") {
        if std::path::Path::new(&path).is_dir() {
            return build_wasm_package(&path, &opts);
        }
        return build_wasm_artifact(&path, &opts);
    }
    if let Some(t) = &opts.target {
        eprintln!("error: unknown --target `{t}` (only `wasm` is supported)");
        return 2;
    }
    if !std::path::Path::new(&path).is_dir() {
        eprintln!("error: `build` expects a package directory (with src/ and delulu.toml)");
        return 2;
    }
    build_workspace(&path, &opts, "build", opts.locked)
}

/// `build --target wasm <file.delulu>`: check the program, compile `main` to WebAssembly, and write
/// a `.dwx` artifact with the compiler-computed authority embedded as a `delulu:authority` custom
/// section (hash-bound to the code). This is the single, self-describing, authority-carrying
/// artifact: `delulu run <file>.dwx` re-verifies it before running.
fn build_wasm_artifact(file: &str, opts: &Opts) -> i32 {
    let (map, id, src) = match load(file) {
        Ok(x) => x,
        Err(c) => return c,
    };
    let checked = check_source(id, &src);
    if errors(&checked.diagnostics) > 0 {
        print_diagnostics("build", &checked.diagnostics, &map, None, opts.json);
        return 1;
    }
    let out = std::path::Path::new(file).with_extension("dwx").to_string_lossy().to_string();
    let dir = std::path::Path::new(file).parent().unwrap_or_else(|| std::path::Path::new("."));
    emit_dwx(file, &map, &checked, dir, out, opts)
}

/// `build --target wasm <package-dir>`: the package resolved, checked as a workspace and flattened exactly as `run <dir>`
/// does — the same program, so its `.dwx` runs what the run would — then compiled and written, by default, beside the
/// package's `interface.json` (`target/<name>/<name>.dwx`). Its authority's scopes are the package's manifest's. Until
/// 2026-10-22 a directory was refused with a note to try `delulu build .`, which was what had been typed.
fn build_wasm_package(dir: &str, opts: &Opts) -> i32 {
    let (map, checked, _) = match crate::run_cmd::load_package_flattened(dir, opts, "build") {
        Ok(x) => x,
        Err(c) => return c,
    };
    let name = std::fs::read_to_string(std::path::Path::new(dir).join("delulu.toml"))
        .ok()
        .and_then(|src| parse_manifest(&src).name)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| checked.module.name.dotted());
    let target = std::path::Path::new(dir).join("target").join(&name);
    if opts.out.is_none() {
        if let Err(e) = make_inside(std::path::Path::new(dir), &target) {
            eprintln!("error: could not create `{}`: {e}", target.display());
            return 2;
        }
    }
    let out = target.join(format!("{name}.dwx")).to_string_lossy().to_string();
    emit_dwx(dir, &map, &checked, std::path::Path::new(dir), out, opts)
}

/// The diagnostic for a program the WASM backend refuses: its code and message, what the command can do instead
/// (`then`), and the innermost expression or statement it refused (the campaign's A10: the refusal named no line).
pub(crate) fn wasm_refusal(e: &delulu_wasm::CompileError, then: &str) -> Diagnostic {
    let d = Diagnostic::error(e.code(), format!("{} — {then}", e.message()));
    match e.span() {
        Some(span) => d.with_span(span, "the WASM backend cannot compile this"),
        None => d,
    }
}

/// Compile a checked program's `main` and write its `.dwx` — to `--out`, or else `default_out` — with the authority
/// embedded: the checker's answer, the scopes and Python allowlist of the manifest in `manifest_dir`.
fn emit_dwx(
    file: &str,
    map: &SourceMap,
    checked: &delulu_check::Checked,
    manifest_dir: &std::path::Path,
    default_out: String,
    opts: &Opts,
) -> i32 {
    if !checked.result.main_present {
        let d = Diagnostic::error(
            "DL1201",
            format!("`{file}` has no `fn main(root: Root)` — a `.dwx` artifact needs an entry point to run"),
        );
        print_diagnostics("build", &[d], map, None, opts.json);
        return 1;
    }
    let wasm = match delulu_wasm::compile_checked(&checked.module, &checked.result) {
        Ok(w) => w,
        Err(e) => {
            let d = wasm_refusal(&e, "this program can't be built to a `.dwx` yet (run it on the interpreter)");
            print_diagnostics("build", &[d], map, None, opts.json);
            return 1;
        }
    };
    // Embed the same authority answer `delulu authority` reports (incl. the `foreign_calls` entries),
    // so the artifact carries its own truthful manifest of what it can do — a foreign-using program's
    // manifest lists its foreign entries under the "outside the proof" separator (Stage 4 phase 4g).
    let mut scopes = scopes_in_dir(manifest_dir);
    let python_allowlist = python_allowlist_in_dir(manifest_dir);
    scopes.foreign_calls = foreign_calls_json(&checked.module, map, &python_allowlist);
    let program = checked.module.name.dotted();
    let authority = authority_report(&program, &checked.result, &scopes);
    let dwx = delulu_wasm::embed_authority(&wasm, &authority);

    let out_path = opts.out.clone().unwrap_or(default_out);
    if let Err(e) = write_out(&out_path, opts.out.is_some(), &dwx) {
        eprintln!("error: could not write `{out_path}`: {e}");
        return 2;
    }
    if opts.json {
        let report = json!({ "artifact": out_path, "bytes": dwx.len(), "authority": authority });
        note_json_emitted();
        println!("{}", envelope_to_string("build", &[], Some(report), map));
    } else {
        ok_line!("ok: wrote `{out_path}` ({} bytes) with authority embedded as `{}`", dwx.len(), delulu_wasm::AUTHORITY_SECTION);
    }
    0
}

// ----- plugin (Stage 6 "Live": build | inspect) --------------------------------------------------

fn cmd_plugin(rest: &[String]) -> i32 {
    let Some(sub) = rest.first() else {
        eprintln!("error: `plugin` needs a subcommand: build <package-dir> | inspect <file.dpx> | verify <file.dpx>");
        return 2;
    };
    match sub.as_str() {
        "build" => cmd_plugin_build(&rest[1..]),
        "inspect" => cmd_plugin_inspect(&rest[1..]),
        "verify" => cmd_plugin_verify(&rest[1..]),
        other => {
            eprintln!("error: unknown `plugin` subcommand `{other}` (expected build | inspect | verify)");
            2
        }
    }
}

/// `delulu plugin verify <file.dpx> [--json]` — run load-sequence steps 1, 2, 5 (and the signature
/// check) WITHOUT instantiating (spec §6). It reads the container through the SAME engine path a
/// real load uses and calls the SAME verification functions, so it gives **identical verdicts to a
/// real load** (criterion 9 — no verify/load divergence).
fn cmd_plugin_verify(rest: &[String]) -> i32 {
    let (file, opts) = parse_opts(rest);
    if let Some(code) = refuse_extra_positionals("plugin verify", &opts) {
        return code;
    }
    if let Some(code) = refuse_unknown_flags("plugin verify", &opts) {
        return code;
    }
    let Some(file) = file else {
        eprintln!("error: `plugin verify` needs a `.dpx` file");
        return 2;
    };
    let bytes = match std::fs::read(&file) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: {}", crate::cli::unreadable(&file, &e));
            return 2;
        }
    };
    let map = SourceMap::new();
    // The container read is the SAME `read_artifact` the loader uses (spec §9.9), so a corrupt
    // artifact refuses here exactly as at load.
    use delulu_runtime::PluginEngine as _;
    let art = match delulu_wasm::WasmPluginEngine::new().read_artifact(&bytes) {
        Ok(a) => a,
        Err(e) => {
            let d = Diagnostic::error(e.code, e.message);
            print_diagnostics("plugin", &[d], &map, None, opts.json);
            return 1;
        }
    };
    match delulu_runtime::verify_plugin(&art) {
        Ok(report) => {
            let signed_by = match &report.signature {
                delulu_runtime::SignatureStatus::Valid { signer } => Some(signer.clone()),
                _ => None,
            };
            if opts.json {
                print_success_envelope(
                    "plugin",
                    json!({
                        "command": "plugin", "subcommand": "verify", "artifact": file,
                        "class": report.class.as_str(), "verdict": "ok",
                        "exports": report.exports, "signed_by": signed_by,
                    }),
                );
            } else {
                let sig_note = signed_by.as_deref().map(|s| format!(", signed by {s}")).unwrap_or_default();
                ok_line!(
                    "ok: `{file}` verifies — {} plugin, {} export(s){sig_note}",
                    report.class.as_str(),
                    report.exports.len()
                );
            }
            0
        }
        Err(e) => {
            let d = Diagnostic::error(e.code, e.message);
            print_diagnostics("plugin", &[d], &map, None, opts.json);
            1
        }
    }
}

/// `delulu plugin build <package-dir> [-o out.dpx] [--json]` — build a `kind = "plugin"` package
/// into a `.dpx` (spec §2). Refusal honesty (house rule 4): every check runs BEFORE any byte is
/// written — a refused build leaves no partial artifact and never touches an existing output file.
fn cmd_plugin_build(rest: &[String]) -> i32 {
    let (dir, opts) = parse_opts(rest);
    if let Some(code) = refuse_extra_positionals("plugin build", &opts) {
        return code;
    }
    if let Some(code) = refuse_unknown_flags("plugin build", &opts) {
        return code;
    }
    let Some(dir) = dir else {
        eprintln!("error: `plugin build` needs a package directory (with delulu.toml and src/)");
        return 2;
    };
    let root = std::path::Path::new(&dir);
    let manifest_path = root.join("delulu.toml");
    let manifest_src = match std::fs::read_to_string(&manifest_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {}", crate::cli::unreadable(&manifest_path, &e));
            return 2;
        }
    };
    let mut map = SourceMap::new();
    let mfile = map.add_file(manifest_path.to_string_lossy(), manifest_src.clone());

    // [package] — must be kind = "plugin".
    let mut diags: Vec<Diagnostic> = Vec::new();
    let (manifest, mdiags) = delulu_check::Manifest::parse(&manifest_src, mfile);
    diags.extend(mdiags);
    let kind_ok = manifest.as_ref().map(|m| m.kind == delulu_check::PackageKind::Plugin).unwrap_or(false);
    if manifest.is_some() && !kind_ok {
        diags.push(
            Diagnostic::error("DL1004", "`plugin build` needs a `kind = \"plugin\"` package (set `kind` under `[package]`)")
                .with_bare_span(delulu_diag::Span::new(mfile, 0, 0)),
        );
    }

    // [plugin] / [plugin.authority] / [plugin.exports].
    let (pm, pdiags) = delulu_check::PluginManifest::parse(&manifest_src, mfile);
    diags.extend(pdiags);
    if errors(&diags) > 0 || pm.is_none() || manifest.is_none() {
        print_diagnostics("plugin", &diags, &map, None, opts.json);
        return 1;
    }
    let pm = pm.expect("checked above");

    // The plugin's source: exactly one module in v0.6 (build-order deviation 3 — refused cleanly,
    // never built partially).
    let mut sources = Vec::new();
    collect_delulu_sources(&root.join("src"), &mut sources);
    sources.sort();
    if sources.len() != 1 {
        diags.push(Diagnostic::error(
            "DL1004",
            format!("plugin packages are single-module in v0.6 — found {} module file(s) under `src/`", sources.len()),
        ));
        print_diagnostics("plugin", &diags, &map, None, opts.json);
        return 1;
    }
    let src_path = &sources[0];
    let src = match std::fs::read_to_string(src_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {}", crate::cli::unreadable(&src_path, &e));
            return 2;
        }
    };
    let sfile = map.add_file(src_path.to_string_lossy(), src.clone());

    // Check the code, then run the manifest-vs-code fence (DL1501 — the manifest never overrides
    // the code). The fence only runs on a clean check: its comparisons need trustworthy fn_types.
    let checked = check_source(sfile, &src);
    diags.extend(checked.diagnostics.iter().cloned());
    if errors(&diags) == 0 {
        diags.extend(delulu_check::check_plugin_module(&pm, &checked.table, &checked.result, &manifest_src, mfile));
    }
    if errors(&diags) > 0 {
        print_diagnostics("plugin", &diags, &map, None, opts.json);
        return 1;
    }

    // Class-specific payload (spec §2.2 table). DIR for Verified; the compiled module for Contained.
    let (dir_bytes, wasm_bytes): (Option<Vec<u8>>, Option<Vec<u8>>) = match pm.class {
        delulu_check::PluginClass::Verified => (Some(delulu_check::dir_serialize(&checked.module, &checked.result)), None),
        delulu_check::PluginClass::Contained => match delulu_wasm::compile_checked(&checked.module, &checked.result) {
            Ok(w) => (None, Some(w)),
            Err(e) => {
                let d = wasm_refusal(&e, "this program can't be built into a contained plugin");
                print_diagnostics("plugin", &[d], &map, None, opts.json);
                return 1;
            }
        },
    };
    let lock_bytes = std::fs::read(root.join("delulu.lock")).ok();

    let manifest_json = plugin_manifest_json(&pm);

    // Phase 6h: optionally sign the artifact. The signature covers the EXACT canonical manifest bytes
    // the container will hold (`augmented_plugin_manifest`) followed by the class payload — DIR for
    // Verified, the module for Contained (spec §2.2). Signatures authenticate origin, not behavior.
    let sig_bytes: Option<Vec<u8>> = match &opts.sign {
        None => None,
        Some(keyfile) => {
            let seed = match read_ed25519_seed(keyfile) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("error: --sign: {e}");
                    return 2;
                }
            };
            let augmented = delulu_wasm::augmented_plugin_manifest(
                &manifest_json,
                dir_bytes.as_deref(),
                wasm_bytes.as_deref(),
                lock_bytes.as_deref(),
            );
            // The signed payload is the class's own bytes (spec §2.2): DIR (Verified) or module (Contained).
            let payload = dir_bytes.as_deref().or(wasm_bytes.as_deref());
            Some(delulu_runtime::sign_plugin(&seed, &augmented, payload))
        }
    };

    let dpx = delulu_wasm::write_dpx(
        &manifest_json,
        dir_bytes.as_deref(),
        wasm_bytes.as_deref(),
        sig_bytes.as_deref(),
        lock_bytes.as_deref(),
    );

    let out_path = opts.out.clone().unwrap_or_else(|| root.join(format!("{}.dpx", pm.name)).to_string_lossy().to_string());
    if let Err(e) = write_out(&out_path, opts.out.is_some(), &dpx) {
        eprintln!("error: could not write `{out_path}`: {e}");
        return 2;
    }
    if opts.json {
        // Machine channel: never styled; deterministic (BTreeMap-ordered exports, sorted keys).
        print_success_envelope(
            "plugin",
            json!({
                "command": "plugin", "subcommand": "build",
                "artifact": out_path, "bytes": dpx.len(),
                "name": pm.name, "version": pm.version,
                "api": pm.api, "class": pm.class.as_str(),
                "exports": pm.exports.keys().cloned().collect::<Vec<_>>(),
                "signed": sig_bytes.is_some(),
            }),
        );
    } else {
        let signed = if sig_bytes.is_some() { " (signed)" } else { "" };
        ok_line!(
            "ok: wrote `{out_path}` ({} bytes) — {} plugin `{}` v{}, {} export(s){signed}",
            dpx.len(),
            pm.class.as_str(),
            pm.name,
            pm.version,
            pm.exports.len()
        );
    }
    0
}

/// Read an ed25519 signing seed from a key file (phase 6h). Accepts a raw 32-byte seed or 64 hex
/// characters (whitespace ignored) — nothing is generated here; the human supplies the key.
pub(crate) fn read_ed25519_seed(path: &str) -> Result<[u8; 32], String> {
    let raw = std::fs::read(path).map_err(|e| format!("cannot read key file `{path}`: {e}"))?;
    if raw.len() == 32 {
        let mut s = [0u8; 32];
        s.copy_from_slice(&raw);
        return Ok(s);
    }
    let hex: String = String::from_utf8_lossy(&raw).chars().filter(|c| !c.is_whitespace()).collect();
    if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        let mut s = [0u8; 32];
        for (i, chunk) in hex.as_bytes().chunks(2).enumerate() {
            s[i] = u8::from_str_radix(std::str::from_utf8(chunk).expect("ascii hex"), 16)
                .map_err(|_| "key file is not valid hex".to_string())?;
        }
        return Ok(s);
    }
    Err(format!("key file must be a raw 32-byte ed25519 seed or 64 hex characters (found {} bytes)", raw.len()))
}

/// Build the `delulu:plugin` section JSON from the parsed manifest (spec §2.2). Fixed shape,
/// every key always present, exports BTreeMap-ordered — so identical inputs give byte-identical
/// artifacts (house rule 8). `write_dpx` adds `container` + the section hash bindings.
fn plugin_manifest_json(pm: &delulu_check::PluginManifest) -> Json {
    json!({
        "name": pm.name,
        "version": pm.version,
        "api": pm.api,
        "class": pm.class.as_str(),
        "authority": {
            "effects": pm.authority.effects,
            "requires": pm.authority.requires,
            "fs_read": pm.authority.fs_read,
            "fs_write": pm.authority.fs_write,
            "net": pm.authority.net,
            "secrets": pm.authority.secrets,
            "declassify": pm.authority.declassify,
        },
        "exports": pm.exports,
    })
}

/// `delulu plugin inspect <file.dpx> [--json]` — describe an artifact: manifest, class, exports,
/// section hashes, signature identity. Runs the same container read path as `verify`/`load`
/// (spec §9.9 — one code path), so a corrupt artifact refuses here exactly as it would at load.
fn cmd_plugin_inspect(rest: &[String]) -> i32 {
    let (file, opts) = parse_opts(rest);
    if let Some(code) = refuse_extra_positionals("plugin inspect", &opts) {
        return code;
    }
    if let Some(code) = refuse_unknown_flags("plugin inspect", &opts) {
        return code;
    }
    let Some(file) = file else {
        eprintln!("error: `plugin inspect` needs a `.dpx` file");
        return 2;
    };
    let bytes = match std::fs::read(&file) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: {}", crate::cli::unreadable(&file, &e));
            return 2;
        }
    };
    let map = SourceMap::new();
    let dpx = match delulu_wasm::read_dpx(&bytes) {
        Ok(d) => d,
        Err(e) => {
            let d = Diagnostic::error(e.code(), e.message());
            print_diagnostics("plugin", &[d], &map, None, opts.json);
            return 1;
        }
    };

    // The hashes shown are the manifest's content bindings — already verified against the actual
    // section bytes by `read_dpx` (class-aware; a Verified cache may be flagged invalid instead).
    // Phase 6h: the signature identity comes from the SAME `verify_signature` the loader runs (spec
    // §9.9), over the class payload (DIR for Verified, the module for Contained).
    let sig_payload = if dpx.class == "verified" { dpx.dir.as_deref() } else { dpx.wasm.as_deref() };
    let sig_status = delulu_runtime::verify_signature(&dpx.manifest, sig_payload, dpx.sig.as_deref());
    let (signed_by, sig_human): (Json, String) = match &sig_status {
        delulu_runtime::SignatureStatus::Unsigned => (Json::Null, "none".into()),
        delulu_runtime::SignatureStatus::Valid { signer } => (json!(signer), format!("valid — signed by {signer}")),
        delulu_runtime::SignatureStatus::Invalid { reason } => (Json::Null, format!("INVALID — {reason}")),
    };
    let null = Json::Null;
    let get = |k: &str| dpx.manifest.get(k).unwrap_or(&null).clone();
    if opts.json {
        print_success_envelope(
            "plugin",
            json!({
                "command": "plugin", "subcommand": "inspect",
                "artifact": file,
                "name": get("name"), "version": get("version"),
                "api": dpx.api, "class": dpx.class,
                "container": get("container"),
                "authority": get("authority"),
                "exports": get("exports"),
                "sections": {
                    "dir": get("dir_blake3"),
                    "wasm": get("wasm_blake3"),
                    "sig": dpx.sig.is_some(),
                    "lock": get("lock_blake3"),
                },
                "signed_by": signed_by,
                "wasm_cache_valid": dpx.wasm_cache_valid,
            }),
        );
    } else {
        let manifest = for_a_person(&dpx.manifest);
        let get = |k: &str| manifest.get(k).cloned().unwrap_or(Json::Null);
        let name = get("name");
        let version = get("version");
        println!(
            "plugin `{}` v{} — class {}, api {}",
            name.as_str().unwrap_or("?"),
            version.as_str().unwrap_or("?"),
            dpx.class,
            dpx.api
        );
        if let Some(a) = manifest.get("authority") {
            let effects: Vec<&str> = a
                .get("effects")
                .and_then(|v| v.as_array())
                .map(|xs| xs.iter().filter_map(|x| x.as_str()).collect())
                .unwrap_or_default();
            let requires: Vec<&str> = a
                .get("requires")
                .and_then(|v| v.as_array())
                .map(|xs| xs.iter().filter_map(|x| x.as_str()).collect())
                .unwrap_or_default();
            println!("  authority ceiling: effects [{}]; requires [{}]", effects.join(", "), requires.join(", "));
        }
        if let Some(exports) = manifest.get("exports").and_then(|v| v.as_object()) {
            println!("  exports:");
            for (k, v) in exports {
                println!("    {k}: {}", v.as_str().unwrap_or("?"));
            }
        }
        let hash8 = |v: Json| v.as_str().map(|s| s.chars().take(12).collect::<String>());
        println!("  sections:");
        println!("    delulu:plugin  present");
        if let Some(h) = hash8(get("dir_blake3")) {
            println!("    delulu:dir     blake3 {h}…");
        }
        if let Some(h) = hash8(get("wasm_blake3")) {
            let note = if dpx.wasm_cache_valid { "" } else { "  (cache INVALID — would be recompiled from DIR)" };
            println!("    delulu:wasm    blake3 {h}…{note}");
        }
        if dpx.sig.is_some() {
            println!("    delulu:sig     present");
        }
        if let Some(h) = hash8(get("lock_blake3")) {
            println!("    delulu:lock    blake3 {h}…");
        }
        println!("  signature: {sig_human}");
    }
    0
}

/// Recursively collect `.delulu` files under `dir` (the plugin-build module walk).
fn collect_delulu_sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                collect_delulu_sources(&p, out);
            } else if p.extension().and_then(|s| s.to_str()) == Some("delulu") {
                out.push(p);
            }
        }
    }
}

/// Resolve the workspace (root + path dependencies), check every package under one global type
/// registry, and verify the whole-graph authority story: DL1009 (package exceeds its own
/// manifest), DL1001 (a dependency exceeds its pin), and — under `--locked` — DL1010/DL1002/DL1011
/// against `delulu.lock`. This is the compile-time supply-chain gate: it runs BEFORE any code.
fn build_workspace(dir: &str, opts: &Opts, command: &str, locked: bool) -> i32 {
    let ws = resolve_workspace(dir);
    let program = check_workspace(&ws);

    let mut diags: Vec<Diagnostic> = Vec::new();
    diags.extend(ws.diagnostics.iter().cloned());
    diags.extend(program.diagnostics.iter().cloned());
    diags.extend(supply_chain_gate(&ws, &program));

    if locked {
        match std::fs::read_to_string(std::path::Path::new(dir).join("delulu.lock")) {
            Ok(text) => {
                let lock = Lockfile::parse(&text);
                diags.extend(verify_locked(&ws, &program, &lock));
            }
            Err(_) => {
                for pkg in &ws.packages {
                    diags.push(Diagnostic::error(
                        "DL1011",
                        format!(
                            "`--locked` build but delulu.lock is missing — package `{}` is unresolved; run `delulu lock`",
                            pkg.name
                        ),
                    ));
                }
            }
        }
    }

    // Stage 10 phase 10k (Track C, spec §4): the registry advisory feed. Scoped to `build` — the
    // supply-chain gate — because `check`'s output is byte-stable and does not run CI gates. A
    // resolved dependency on an advised version is DL1903 (a warning by default, an error under
    // `--deny-advisories`); the `gate_note` carries the skip-branch refusals where the feed itself
    // cannot be trusted to have been evaluated (see `advisory_diagnostics`).
    let mut advisory_gate_note: Option<String> = None;
    if command == "build" {
        let (adv_diags, gate_note) = advisory_diagnostics(dir, &ws, opts);
        diags.extend(adv_diags);
        advisory_gate_note = gate_note;
    }

    let n = errors(&diags);
    print_diagnostics(command, &diags, &ws.source_map, None, opts.json);
    // Git dependencies are parsed and rev/tag-validated, but fetching is deferred to a later stage.
    // We refuse rather than pretend a git dependency's authority was verified.
    let git_blocked = !ws.git_deferred.is_empty();
    if git_blocked && !opts.json {
        eprintln!(
            "note: git dependency resolution is deferred to a later stage; cannot verify authority for: {}",
            delulu_diag::terminal_line(&ws.git_deferred.join(", "))
        );
    }
    // The advisory gate refusing (feed missing/unreadable under `--deny-advisories`) forces a
    // non-zero exit exactly as `git_blocked` does — same posture, same reason: a supply-chain
    // check that could not run must not report success.
    if let Some(note) = &advisory_gate_note {
        if !opts.json {
            eprintln!("note: {note}");
        }
    }
    // A package with no modules used to report `built clean (1 package(s), 0 module(s))` and exit 0.
    // The toolchain had looked in `<root>/src`, found nothing, checked nothing, and called it
    // success — so a flat layout (sources beside `delulu.toml` instead of under `src/`) produced a
    // green build of an empty program. Same posture as `git_blocked` above, for the same reason: a
    // check that could not run must never report success. See `HARDENING_CAMPAIGN.md` C26.
    let no_modules = ws.modules.is_empty();
    // The note needs the root package's directory, and there may not BE a root package: an
    // unreadable manifest fails resolution before one is recorded, leaving zero packages and zero
    // modules. That case already has its own diagnostic (and `failed` below is still true, so the
    // exit stays non-zero) — what it must not do is panic while composing a courtesy note (C49).
    if no_modules && !opts.json {
        if let Some(root) = ws.root_pkg() {
            eprintln!(
                "note: no `.delulu` modules found under `{}` — a DeluluLang package keeps its \
                 sources in `src/`, so nothing was checked",
                root.dir.join("src").display()
            );
        }
    }
    let failed = n > 0 || git_blocked || advisory_gate_note.is_some() || no_modules;
    // §5.5: `interface.json` is a build artifact, not a check artifact — only `build` writes it,
    // and only after a clean whole-graph check (never on a failed/diagnostic-bearing build).
    if command == "build" && !failed {
        write_interfaces(&ws, &program);
    }
    if !opts.json {
        if !failed {
            // `check` and `build` share this path but do different things — §5.5 is explicit that
            // only `build` writes `interface.json`. Saying "built clean" for a `check` claimed an
            // artifact step that never ran.
            // Reachable only when nothing failed, which implies a root package was resolved — but
            // the name is taken defensively all the same, because a success line is the last place
            // that should be able to abort a run (C49).
            ok_line!(
                "ok: `{}` {} clean ({} package(s), {} module(s); authority within manifest and pins)",
                ws.root_pkg().map_or("<unnamed>", |p| p.name.as_str()),
                if command == "build" { "built" } else { "checked" },
                ws.packages.len(),
                ws.modules.len()
            );
        } else if n > 0 {
            eprintln!("{n} error(s)");
        } else {
            // Refused with no diagnostic: a required gate could not RUN (git deps deferred, the
            // advisory feed unreadable, or no modules found). The old closing line here was
            // `0 error(s)`, which reads as success next to a nonzero exit — the note above carries
            // the reason, so say that instead of counting errors that were never the problem.
            eprintln!("error: refused — the source produced no errors, but a required check could not run (see the note above)");
        }
    }
    if failed {
        1
    } else {
        0
    }
}

/// The advisory-feed scan for a `build` (Stage 10 phase 10k, Track C, spec §4).
///
/// Returns the DL1903 diagnostics (warnings by default, errors under `--deny-advisories`) and an
/// optional *gate-blocked note*: the skip-branch conditions under `--deny-advisories` where the
/// feed cannot be trusted to have been fully evaluated (absent, unreadable, or carrying a record
/// this toolchain cannot parse). Those are not DL1903 — DL1903 means specifically "this dependency
/// is on an advised version," and a gate that cannot read its feed has not found such a dependency;
/// it has found that it *cannot answer*, which under a CI gate must fail. The note + forced
/// non-zero exit mirrors the existing `git_deferred` refusal exactly: a condition about the
/// toolchain's evidence, not the program, so it takes a note rather than a code.
///
/// Skip-branch discipline (the reason this function is written the way it is): WITHOUT the gate an
/// absent feed is silence — there is genuinely nothing known to warn about — but WITH the gate an
/// absent, unreadable, or partly-unparseable feed is a refusal, because "I could not find the
/// evidence" must never render as "the scan was clean." This is the same rule DL1905 draws for a
/// missing hardware sign-off record.
fn advisory_diagnostics(dir: &str, ws: &Workspace, opts: &Opts) -> (Vec<Diagnostic>, Option<String>) {
    use crate::advisories::{load_feed, scan, FeedStatus};

    let feed_path = match &opts.advisory_feed {
        Some(p) => std::path::PathBuf::from(p),
        None => std::path::Path::new(dir).join("delulu.advisories.json"),
    };
    let deny = opts.deny_advisories;
    let mut diags = Vec::new();

    let advisories = match load_feed(&feed_path) {
        FeedStatus::Absent => {
            if deny {
                return (
                    diags,
                    Some(format!(
                        "`--deny-advisories` was set, but no advisory feed was found (looked for \
                         `{p}`). A gate with nothing to check passes nothing — refusing rather than \
                         reporting a clean scan against a feed that is not there. Point at one with \
                         `--advisory-feed <path>`, or sync one from the registry \
                         (`delulu-registry advisory export --out {p}`).",
                        p = feed_path.display()
                    )),
                );
            }
            // No feed and no gate: genuine silence. Nothing known, so nothing said.
            return (diags, None);
        }
        FeedStatus::Unreadable(why) => {
            if deny {
                return (
                    diags,
                    Some(format!(
                        "`--deny-advisories` was set, but the advisory feed could not be read: \
                         {why}. Refusing to pass a gate it cannot evaluate."
                    )),
                );
            }
            // A feed that exists but cannot be read is a visible warning, never a silent skip:
            // the file is there, so advisory checks were expected, and they did not run.
            diags.push(Diagnostic::warning(
                "DL1903",
                format!("advisory feed could not be read: {why} — building without advisory checks"),
            ));
            return (diags, None);
        }
        FeedStatus::Loaded { advisories, malformed } => {
            if malformed > 0 {
                if deny {
                    return (
                        diags,
                        Some(format!(
                            "`--deny-advisories` was set, but the advisory feed carries {malformed} \
                             record(s) this toolchain cannot parse. Refusing to enforce a feed it \
                             cannot fully read — an unreadable record is exactly where a gate would \
                             silently miss the advisory that mattered."
                        )),
                    );
                }
                diags.push(Diagnostic::warning(
                    "DL1903",
                    format!(
                        "advisory feed carries {malformed} unparseable record(s), skipped — the \
                         readable advisories were still checked"
                    ),
                ));
            }
            advisories
        }
    };

    // The resolved set is every workspace package name@version. The feed names none of the packages
    // that have no advisory, so scanning all of them is safe and needs no graph bookkeeping the
    // workspace does not already carry.
    let deps: Vec<(String, String)> = ws.packages.iter().map(|p| (p.name.clone(), p.manifest.version.clone())).collect();

    for hit in scan(&advisories, &deps) {
        let fix = match &hit.patched {
            Some(v) => format!(" — upgrade to {v} (`delulu add {}@{v}`, then `delulu lock`)", hit.package),
            None => String::new(),
        };
        let summary = if hit.summary.is_empty() { String::new() } else { format!(": {}", hit.summary) };
        let msg = format!(
            "dependency `{}` {} is affected by advisory {} ({}){}{}",
            hit.package, hit.version, hit.advisory_id, hit.severity, summary, fix
        );
        diags.push(if deny { Diagnostic::error("DL1903", msg) } else { Diagnostic::warning("DL1903", msg) });
    }

    (diags, None)
}

/// §5.5: write `<pkgdir>/target/<pkg>/interface.json` for every package in the workspace (root +
/// path dependencies) — its `pub` surface (name, full type, effect row) plus the same
/// `api_row_hash` the lockfile carries, so an agent can introspect a dependency without reading
/// its source. The spec text frames this as "per lib package"; this writes it for every package
/// regardless of `kind`, since a `bin` package's `pub` fns are equally legitimate machine surface
/// and the extra file is harmless when there are none (`exports: []`).
fn write_interfaces(ws: &Workspace, program: &Program) {
    for (idx, pkg) in ws.packages.iter().enumerate() {
        let mut exports: Vec<Json> = Vec::new();
        for wm in ws.modules.iter().filter(|m| m.pkg == idx) {
            for item in &wm.unit.module.items {
                if let Item::Fn(f) = item {
                    if !f.public {
                        continue;
                    }
                    let key = format!("{}::{}", wm.unit.name, f.name.name);
                    let ty = program.fn_types.get(&key).map(|t| t.show(&program.type_names).to_string()).unwrap_or_default();
                    let row = program
                        .facts
                        .get(&key)
                        .map(|f| Row::closed(f.effects.clone()).to_string())
                        .unwrap_or_else(|| Row::pure().to_string());
                    exports.push(json!({ "name": f.name.name, "type": ty, "row": row }));
                }
            }
        }
        exports.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        let doc = json!({
            "package": pkg.name,
            "version": pkg.manifest.version,
            "exports": exports,
            "api_row_hash": api_row_hash(ws, idx),
        });
        let out_dir = pkg.dir.join("target").join(&pkg.name);
        if let Err(e) = make_inside(&pkg.dir, &out_dir) {
            eprintln!("warning: cannot create `{}`: {e}", out_dir.display());
            continue;
        }
        match serde_json::to_string_pretty(&doc) {
            Ok(text) => {
                let out_file = out_dir.join("interface.json");
                if let Err(e) = write_out(&out_file.to_string_lossy(), false, text.as_bytes()) {
                    eprintln!("warning: cannot write `{}`: {e}", out_file.display());
                }
            }
            Err(e) => eprintln!("warning: cannot serialize interface.json for `{}`: {e}", pkg.name),
        }
    }
}

/// `delulu lock`: (re)compute delulu.lock next to the root manifest and enforce the
/// semver-authority law (DL1003) against the previous lock.
fn cmd_lock(rest: &[String]) -> i32 {
    let (path, opts) = parse_opts(rest);
    if let Some(code) = refuse_extra_positionals("lock", &opts) {
        return code;
    }
    if let Some(code) = refuse_unknown_flags("lock", &opts) {
        return code;
    }
    let dir = path.unwrap_or_else(|| ".".to_string());
    if !std::path::Path::new(&dir).is_dir() {
        eprintln!("error: `lock` expects a package directory (with src/ and delulu.toml)");
        return 2;
    }

    let ws = resolve_workspace(&dir);
    let program = check_workspace(&ws);
    let mut diags: Vec<Diagnostic> = Vec::new();
    diags.extend(ws.diagnostics.iter().cloned());
    diags.extend(program.diagnostics.iter().cloned());
    diags.extend(supply_chain_gate(&ws, &program));
    if !ws.git_deferred.is_empty() {
        diags.push(Diagnostic::error(
            "DL1007",
            format!("cannot lock: git dependency resolution is deferred ({})", ws.git_deferred.join(", ")),
        ));
    }
    if errors(&diags) > 0 {
        print_diagnostics("lock", &diags, &ws.source_map, None, opts.json);
        if !opts.json {
            eprintln!("{} error(s) — refusing to write delulu.lock", errors(&diags));
        }
        return 1;
    }

    let mut newlock = compute_lockfile(&ws, &program);
    let lock_path = std::path::Path::new(&dir).join("delulu.lock");
    if let Ok(text) = std::fs::read_to_string(&lock_path) {
        let old = Lockfile::parse(&text);
        let law = enforce_semver_law(&old, &mut newlock, &opts.accept_authority);
        if !law.is_empty() {
            print_diagnostics("lock", &law, &ws.source_map, None, opts.json);
            if !opts.json {
                eprintln!("error: semver-authority law violated — refusing to write delulu.lock");
            }
            return 1;
        }
    }
    if let Err(e) = write_out(&lock_path.to_string_lossy(), false, newlock.render().as_bytes()) {
        eprintln!("error: cannot write {}: {e}", lock_path.display());
        return 2;
    }
    if opts.json {
        note_json_emitted();
        println!("{}", envelope_to_string("lock", &[], None, &ws.source_map));
    } else {
        ok_line!("ok: wrote {} ({} package(s))", lock_path.display(), newlock.packages.len());
    }
    0
}

/// The authority report Value for a package directory (Stage 8, phase 8h: `publish
/// --dry-run` embeds this summary in the index line). `None` if the package does not
/// check clean — an unpublishable package has no honest authority to advertise.
pub(crate) fn package_authority_value(dir: &str) -> Option<Json> {
    checked_package(dir).map(|p| p.report)
}

/// A package checked as `delulu authority <dir>` checks it: its authority report, and what it asks for in the `--grant`
/// grammar with the calls that ask (`requirements`), which `within::verdict` decides against a boundary.
pub(crate) struct CheckedPackage {
    pub(crate) report: Json,
    pub(crate) requirements: Vec<Requirement>,
    pub(crate) unsupported: Vec<String>,
    pub(crate) map: SourceMap,
}

/// The package in `dir`, checked by the loader `delulu authority <dir>` uses: the workspace loader when the directory has a
/// `delulu.toml`, so a package with dependencies is seen whole (C51). DEPLOY-PKG-1 (2026-10-22): `deploy plan`, `publish`
/// and `add` kept the single-package loader after C51 moved `authority` off it, and refused every package with a
/// dependency as one that "does not check cleanly". `None` when the package does not check clean.
pub(crate) fn checked_package(dir: &str) -> Option<CheckedPackage> {
    let path = std::path::Path::new(dir);
    let (program, name, map, modules, units) = if path.join("delulu.toml").is_file() {
        let ws = resolve_workspace(dir);
        let program = check_workspace(&ws);
        // `deploy plan`, `publish` and `add` plan or advertise a package as it would run: the supply-chain gate too
        // (RUN-PIN-1).
        if errors(&ws.diagnostics) > 0 || errors(&program.diagnostics) > 0 || errors(&supply_chain_gate(&ws, &program)) > 0 {
            return None;
        }
        let name = program
            .entry_module
            .clone()
            .or_else(|| ws.root_pkg().map(|p| p.name.clone()))
            .unwrap_or_else(|| "package".to_string());
        let modules: Vec<delulu_syntax::ast::Module> = ws.modules.iter().map(|m| m.unit.module.clone()).collect();
        let units: Vec<String> = ws.modules.iter().map(|m| m.unit.name.clone()).collect();
        (program, name, ws.source_map, modules, units)
    } else {
        let pkg = load_package(dir);
        let program = check_program(&pkg);
        if errors(&program.diagnostics) > 0 {
            return None;
        }
        let name = program.entry_module.clone().unwrap_or_else(|| "package".to_string());
        let modules: Vec<delulu_syntax::ast::Module> = pkg.modules.iter().map(|m| m.module.clone()).collect();
        let units: Vec<String> = pkg.modules.iter().map(|m| m.name.clone()).collect();
        (program, name, pkg.source_map, modules, units)
    };
    let refs: Vec<&delulu_syntax::ast::Module> = modules.iter().collect();
    let report = program_authority(&program, &name, &package_scopes(path, &refs, &map));
    let unit_refs: Vec<&str> = units.iter().map(String::as_str).collect();
    let mut walk = requested_scopes(&refs);
    let uses = package_use_sites(&program, &refs, &unit_refs);
    walk.requests = uses.requests;
    walk.files = uses.files;
    let (requirements, unsupported) = requirements(&report, &walk);
    Some(CheckedPackage { report, requirements, unsupported, map })
}

/// `delulu authority <dir>`.
///
/// **A `delulu.toml` is what makes a directory a package, and that decides which loader runs.**
///
/// With a manifest, this resolves the whole dependency graph exactly as `build`, `check`, `lock` and
/// `authority --diff` do. It used to use the single-package loader instead, which cannot see a
/// dependency — so `authority` refused every package that had one with DL0303 ("unknown module")
/// while `build` on the same package succeeded (`HARDENING_CAMPAIGN.md` C51). In a monorepo that is
/// nearly every package, and "what does this dependency let my package do?" is the supply-chain
/// question this command exists to answer.
///
/// Without a manifest it stays on the single-package loader, deliberately: `resolve_workspace`
/// requires a manifest and reports DL1004 without one, so routing everything through it would have
/// refused a plain directory of modules — the case C26/D33 ruled legal and C50 explicitly preserved.
/// Trading C51 for that regression would have been no fix at all.
fn authority_package(dir: &str, opts: &Opts) -> i32 {
    if std::path::Path::new(dir).join("delulu.toml").is_file() {
        authority_workspace(dir, opts)
    } else {
        authority_loose_dir(dir, opts)
    }
}

/// The package path: resolve dependencies, check the whole graph, report the root's authority.
fn authority_workspace(dir: &str, opts: &Opts) -> i32 {
    let ws = resolve_workspace(dir);
    let program = check_workspace(&ws);
    // Both lists, for C50's reason: the workspace's own diagnostics carry an unreadable or
    // non-conforming manifest (DL1004/DL1001/…), and dropping them let the review surface assert
    // `summary.errors: 0` for a package `check` refuses.
    let mut diags: Vec<Diagnostic> = ws.diagnostics.clone();
    diags.extend(program.diagnostics.iter().cloned());
    if errors(&diags) > 0 {
        print_diagnostics("authority", &diags, &ws.source_map, None, opts.json);
        return 1;
    }
    // The entry module names the report when there is one. A library package has no `fn main`, and
    // the old fallback called it `package` — a placeholder that tells a reviewer nothing about what
    // they are reading. The root package's own name is right there once the graph is resolved.
    let name =
        program.entry_module.clone().or_else(|| ws.root_pkg().map(|p| p.name.clone())).unwrap_or_else(|| "package".to_string());
    let modules: Vec<&delulu_syntax::ast::Module> = ws.modules.iter().map(|m| &m.unit.module).collect();
    let units: Vec<&str> = ws.modules.iter().map(|m| m.unit.name.as_str()).collect();
    emit_authority(&program, &name, dir, &ws.source_map, (&modules, &units), opts)
}

/// The loose-directory path: no manifest, so no dependency graph and nothing to resolve.
fn authority_loose_dir(dir: &str, opts: &Opts) -> i32 {
    let pkg = load_package(dir);
    let program = check_program(&pkg);
    let mut diags: Vec<Diagnostic> = pkg.diagnostics.clone();
    diags.extend(program.diagnostics.iter().cloned());
    if errors(&diags) > 0 {
        print_diagnostics("authority", &diags, &pkg.source_map, None, opts.json);
        return 1;
    }
    let name = program.entry_module.clone().unwrap_or_else(|| "package".to_string());
    let modules: Vec<&delulu_syntax::ast::Module> = pkg.modules.iter().map(|m| &m.module).collect();
    let units: Vec<&str> = pkg.modules.iter().map(|m| m.name.as_str()).collect();
    emit_authority(&program, &name, dir, &pkg.source_map, (&modules, &units), opts)
}

/// A package's requests and file uses, each module's by its own node types, keyed by its unit as the check keyed them (node
/// ids are per module) — what `--within` and `deploy plan` decide each use by (D-V2-181, D-V2-185).
fn package_use_sites(
    program: &delulu_check::Program,
    modules: &[&delulu_syntax::ast::Module],
    units: &[&str],
) -> crate::within::UseSites {
    let mut all = crate::within::UseSites::default();
    for (m, unit) in modules.iter().zip(units) {
        if let Some(types) = program.node_types.get(*unit) {
            let uses = crate::within::use_sites(m, types);
            all.requests.extend(uses.requests);
            all.files.extend(uses.files);
        }
    }
    all
}

/// The shared tail: compute the report, stamp the run-time facts, emit it on the caller's surface.
/// One function so the two loaders above cannot drift into reporting different things.
fn emit_authority(
    program: &delulu_check::Program,
    name: &str,
    dir: &str,
    map: &SourceMap,
    (modules, units): (&[&delulu_syntax::ast::Module], &[&str]),
    opts: &Opts,
) -> i32 {
    let report = package_authority_report(program, name, dir, map, (modules, units), opts);
    // P9-01 for a package (routine run 21): the same verdict over every module, each call named in its own file.
    if !opts.within.is_empty() || opts.within_file.is_some() {
        return authority_within(map, modules, package_use_sites(program, modules, units), report, opts);
    }
    if opts.show_grants && !opts.json {
        print!("{}", render_required_grants(&report));
        return 0;
    }
    if opts.json {
        note_json_emitted();
        println!("{}", envelope_to_string("authority", &[], Some(report), map));
    } else {
        print!("{}", render_authority(&report));
    }
    0
}

/// The scopes a package's report is written from: its manifest's, and the foreign code its modules hold (AUTH-PKG-1,
/// D-V2-247: a package's report said *none, no code outside the guarantee* whatever `foreign` block or Python it held,
/// and `--within` answered from that).
fn package_scopes(dir: &std::path::Path, modules: &[&delulu_syntax::ast::Module], map: &SourceMap) -> delulu_check::ScopeInfo {
    let mut scopes = scopes_in_dir(dir);
    let allowlist = python_allowlist_in_dir(dir);
    scopes.foreign_calls = modules.iter().flat_map(|m| foreign_calls_json(m, map, &allowlist)).collect();
    scopes
}

/// The authority report of a checked package, stamped in the one order `delulu authority DIR` stamps it.
fn package_authority_report(
    program: &delulu_check::Program,
    name: &str,
    dir: &str,
    map: &SourceMap,
    (modules, units): (&[&delulu_syntax::ast::Module], &[&str]),
    opts: &Opts,
) -> Json {
    let scopes = package_scopes(std::path::Path::new(dir), modules, map);
    let mut report = program_authority(program, name, &scopes);
    stamp_custody(&mut report, opts);
    stamp_foreign_isolation(&mut report, opts);
    stamp_isolation(&mut report, opts);
    stamp_plugins(&mut report, modules, map, |file| std::path::Path::new(dir).join(file));
    modules.iter().for_each(|m| stamp_native_emission(&mut report, m));
    stamp_grants(&mut report, modules);
    stamp_secret_destinations(&mut report, modules, map);
    // P9-05 (c) for a package: each module's requests by its own node types — keyed by its unit, as the check keyed them
    // (node ids are per module, and a declared name need not be unique across a workspace).
    let requests: Vec<Json> = modules
        .iter()
        .zip(units)
        .flat_map(|(m, unit)| match program.node_types.get(*unit) {
            Some(types) => crate::within::request_destinations(m, types, map),
            None => Vec::new(),
        })
        .collect();
    if let (false, Some(obj)) = (requests.is_empty(), report.as_object_mut()) {
        obj.insert("requests".into(), json!(requests));
    }
    report
}

/// The authority report `delulu authority DIR` prints for the package at `root`, with `overlay`'s texts
/// in place of the files they name (RW 6.69: the before and after of an `edit` inside a package), under
/// default options. `Err` carries the number of errors when the package does not check, by the gate
/// `authority DIR` applies.
pub(crate) fn authority_of_package(root: &std::path::Path, overlay: &delulu_check::Overlay) -> Result<Json, usize> {
    let ws = delulu_check::resolve_workspace_overlaid(root, overlay);
    let program = check_workspace(&ws);
    let mut diags: Vec<Diagnostic> = ws.diagnostics.clone();
    diags.extend(program.diagnostics.iter().cloned());
    let n = errors(&diags);
    if n > 0 {
        return Err(n);
    }
    let name =
        program.entry_module.clone().or_else(|| ws.root_pkg().map(|p| p.name.clone())).unwrap_or_else(|| "package".to_string());
    let modules: Vec<&delulu_syntax::ast::Module> = ws.modules.iter().map(|m| &m.unit.module).collect();
    let units: Vec<&str> = ws.modules.iter().map(|m| m.unit.name.as_str()).collect();
    let (_, opts) = parse_opts(&[]);
    Ok(package_authority_report(&program, &name, &root.to_string_lossy(), &ws.source_map, (&modules, &units), &opts))
}

// ----- authority --diff (§8: the supply-chain review surface) --------------

/// `delulu authority --diff <old.lock> <new.lock-or-dir>`: compare two authority *states*.
/// `old_path` is always a `delulu.lock`; `new_arg` is either another lockfile or a package
/// directory to resolve+check+lock fresh (so a maintainer can diff "what's locked" against
/// "what HEAD would lock" without writing a file first).
fn cmd_authority_diff(old_path: &str, new_arg: &str, opts: &Opts) -> i32 {
    let old_text = match std::fs::read_to_string(old_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {}", crate::cli::unreadable(&old_path, &e));
            return 2;
        }
    };
    let old_lock = Lockfile::parse(&old_text);

    let new_lock = if std::path::Path::new(new_arg).is_dir() {
        let ws = resolve_workspace(new_arg);
        let program = check_workspace(&ws);
        let mut diags: Vec<Diagnostic> = ws.diagnostics.clone();
        diags.extend(program.diagnostics.iter().cloned());
        if errors(&diags) > 0 {
            print_diagnostics("authority", &diags, &ws.source_map, None, opts.json);
            return 1;
        }
        compute_lockfile(&ws, &program)
    } else {
        let text = match std::fs::read_to_string(new_arg) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: {}", crate::cli::unreadable(&new_arg, &e));
                return 2;
            }
        };
        Lockfile::parse(&text)
    };

    // Union of every package name mentioned on either side, so additions/removals surface too.
    let mut names: BTreeSet<String> = BTreeSet::new();
    names.extend(old_lock.packages.iter().map(|p| p.name.clone()));
    names.extend(new_lock.packages.iter().map(|p| p.name.clone()));

    let mut added_effects = serde_json::Map::new();
    let mut removed_effects = serde_json::Map::new();
    let mut added_scopes = serde_json::Map::new();
    let mut api_row_changes = serde_json::Map::new();
    let mut widened = false;

    for name in &names {
        // A package missing on one side diffs against an empty (`Default`) entry: a package
        // that disappeared loses authority (never a widening); a brand-new package's authority
        // is entirely "added".
        let old_e = old_lock.get(name).cloned().unwrap_or_default();
        let new_e = new_lock.get(name).cloned().unwrap_or_default();

        let old_fx: BTreeSet<&str> = old_e.effects.iter().map(String::as_str).collect();
        let new_fx: BTreeSet<&str> = new_e.effects.iter().map(String::as_str).collect();
        let added: Vec<&str> = new_fx.difference(&old_fx).copied().collect();
        let removed: Vec<&str> = old_fx.difference(&new_fx).copied().collect();
        if !added.is_empty() {
            added_effects.insert(name.clone(), json!(added));
        }
        if !removed.is_empty() {
            removed_effects.insert(name.clone(), json!(removed));
        }

        let mut scope_obj = serde_json::Map::new();
        added_scope_field(&mut scope_obj, "cap_kinds", &old_e.cap_kinds, &new_e.cap_kinds);
        added_scope_field(&mut scope_obj, "secrets", &old_e.secrets, &new_e.secrets);
        added_scope_field(&mut scope_obj, "net", &old_e.net, &new_e.net);
        added_scope_field(&mut scope_obj, "fs.read", &old_e.fs_read, &new_e.fs_read);
        added_scope_field(&mut scope_obj, "fs.write", &old_e.fs_write, &new_e.fs_write);
        if !scope_obj.is_empty() {
            added_scopes.insert(name.clone(), Json::Object(scope_obj));
        }

        if old_e.api_row_hash != new_e.api_row_hash {
            api_row_changes.insert(name.clone(), json!({ "old_hash": old_e.api_row_hash, "new_hash": new_e.api_row_hash }));
        }

        // Reuses the same subset check the semver-authority law enforces (lockfile.rs) — a
        // package missing from one side compares against a `Default` (empty-authority) entry.
        if authority_widened(&old_e, &new_e) {
            widened = true;
        }
    }

    let verdict = if widened { "WIDENING — requires major version + --accept-authority" } else { "OK" };

    let report = json!({
        "added_effects": added_effects,
        "removed": removed_effects,
        "added_scopes": added_scopes,
        "api_row_changes": api_row_changes,
        "verdict": verdict,
    });

    if opts.json {
        // Merged at the top level, not nested: `verdict` and the four change maps are where a
        // caller has always read them, and the five contract fields join them (NE-05).
        print_success_envelope("authority", report);
    } else {
        // A lock is a file a package ships: its names and scopes are that package's strings.
        let plain =
            |m: &serde_json::Map<String, Json>| for_a_person(&Json::Object(m.clone())).as_object().cloned().unwrap_or_default();
        let (added_effects, removed_effects) = (plain(&added_effects), plain(&removed_effects));
        let (added_scopes, api_row_changes) = (plain(&added_scopes), plain(&api_row_changes));
        println!("Authority diff: {old_path} -> {new_arg}");
        if added_effects.is_empty() && removed_effects.is_empty() && added_scopes.is_empty() && api_row_changes.is_empty() {
            println!("  (no authority or public-API changes)");
        } else {
            for (pkg, v) in &added_effects {
                println!("  {pkg}: + effects {}", strs(v).join(", "));
            }
            for (pkg, v) in &removed_effects {
                println!("  {pkg}: - effects {}", strs(v).join(", "));
            }
            for (pkg, v) in &added_scopes {
                println!("  {pkg}: + scopes {v}");
            }
            for (pkg, v) in &api_row_changes {
                println!(
                    "  {pkg}: api row changed ({} -> {})",
                    v["old_hash"].as_str().unwrap_or("?"),
                    v["new_hash"].as_str().unwrap_or("?")
                );
            }
        }
        println!("verdict: {verdict}");
    }

    0
}

fn added_scope_field(obj: &mut serde_json::Map<String, Json>, key: &str, old: &[String], new: &[String]) {
    let old_set: BTreeSet<&str> = old.iter().map(String::as_str).collect();
    let added: Vec<&str> = new.iter().map(String::as_str).filter(|s| !old_set.contains(s)).collect();
    if !added.is_empty() {
        obj.insert(key.to_string(), json!(added));
    }
}

// ----- why -------------------------------------------------------------------------------------

/// `delulu why <Effect> <file-or-dir>`: explain, at FUNCTION granularity, why a program can
/// perform an effect (§8). This is an honest approximation, not the spec's full "op with that
/// effect" story:
///
/// - It names the deepest *function* that originates the effect (the one where the effect is
///   introduced by a capability operation rather than by calling something else that has it),
///   not the specific call-site/operation within that function's body. `FnFacts` records a
///   function's row, not a per-statement trace, so finer granularity isn't available from these
///   facts without walking the body AST again.
/// - It reports exactly ONE origin path (the first one found, in `BTreeSet` — i.e. lexical —
///   callee order), not "all minimal paths, ≤ 10" as §8 literally asks for. A same-effect cycle
///   among callees is cut by the `visited` set so the walk always terminates.
///
/// Algorithm: resolve/check the program; if `main`'s declared row doesn't contain the effect,
/// report "cannot perform" (exit 0). Otherwise walk from `main`: at each step, look at the
/// current function's callees (resolved to their owning module via `call_owner`); descend into
/// the first one whose row still contains the effect; stop when none do — that function performs
/// it directly.
fn cmd_why(rest: &[String]) -> i32 {
    // `why` takes two positionals (`<Effect> <file-or-dir>`) where every other command takes one;
    // peel the effect name off the front and hand the rest to the shared `parse_opts`.
    let mut effect_name: Option<String> = None;
    let mut remainder: Vec<String> = Vec::new();
    for a in rest {
        if effect_name.is_none() && !a.starts_with('-') {
            effect_name = Some(a.clone());
        } else {
            remainder.push(a.clone());
        }
    }
    let Some(effect_name) = effect_name else {
        eprintln!("error: `why` needs an effect name and a file or package directory, e.g. `delulu why Net examples/greeter`");
        return 2;
    };
    let (path, opts) = parse_opts(&remainder);
    if let Some(code) = refuse_extra_positionals("why", &opts) {
        return code;
    }
    if let Some(code) = refuse_unknown_flags("why", &opts) {
        return code;
    }
    let Some(path) = path else {
        eprintln!("error: `why` needs a file or package directory");
        return 2;
    };

    // A `.dpx` plugin artifact: traverse the plugin's OWN authority chain (criterion 10, spec §6).
    // A Verified plugin's DIR carries real per-function facts, so `why` follows the chain to the
    // primitive op; a Contained plugin is an opaque boundary and is labeled as such.
    if std::path::Path::new(&path).extension().and_then(|e| e.to_str()) == Some("dpx") {
        return cmd_why_plugin(&effect_name, &path, &opts);
    }

    // Named so the four-member result reads: what went wrong, what was learned, where each name
    // lives, and the sources those spans point into.
    type WhyInputs = (Vec<Diagnostic>, Program, HashMap<String, (String, u32)>, SourceMap);
    let (diags, program, locations, map): WhyInputs = if std::path::Path::new(&path).is_dir() {
        let ws = resolve_workspace(&path);
        let program = check_workspace(&ws);
        let mut diags: Vec<Diagnostic> = ws.diagnostics.clone();
        diags.extend(program.diagnostics.iter().cloned());
        let locations = locations_workspace(&ws);
        (diags, program, locations, ws.source_map)
    } else {
        let (map, id, src) = match load(&path) {
            Ok(x) => x,
            Err(c) => return c,
        };
        let checked = check_source(id, &src);
        let locations = locations_single(&checked, &map);
        let diags = checked.diagnostics.clone();
        let program = synth_single_program(&checked);
        (diags, program, locations, map)
    };

    if errors(&diags) > 0 {
        print_diagnostics("why", &diags, &map, None, opts.json);
        return 1;
    }

    // A "known" effect is a core primitive, or a user-declared `effect` that appears anywhere in
    // this program's facts (reachable or not — a program can ask "why" about a dead branch too).
    let is_known = Effect::core_from_name(&effect_name).is_some()
        || program.facts.values().any(|f| f.effects.iter().any(|e| e.name() == effect_name));
    if !is_known {
        eprintln!(
            // Derived from CORE_EFFECT_NAMES, never restated. The hand-written list that stood
            // here named seven effects while the checker accepted ten, so a reader who mistyped
            // one was told a set omitting `Load`, `Async` and `Actuate` — and could not discover
            // them from the error that exists to teach them.
            "error: `{effect_name}` is not a known effect (core effects: {}; \
             or a user-declared `effect` visible in this program)",
            delulu_check::check::CORE_EFFECT_NAMES.join(", ")
        );
        return 2;
    }

    let Some(entry_mod) = program.entry_module.clone() else {
        eprintln!("error: `why` needs an executable entry point (`fn main`); none was found in `{path}`");
        return 2;
    };
    let main_key = format!("{entry_mod}::main");
    let Some(main_facts) = program.facts.get(&main_key) else {
        eprintln!("error: no `main` function found in `{path}`");
        return 2;
    };

    if !main_facts.effects.iter().any(|e| e.name() == effect_name) {
        if opts.json {
            print_success_envelope("why", json!({ "effect": effect_name, "performs": false, "path": [] }));
        } else {
            println!("program cannot perform `{effect_name}`");
        }
        return 0;
    }

    // ----- the origin walk ---------------------------------------------------------------------
    let mut path_nodes = vec![main_key.clone()];
    let mut visited: std::collections::HashSet<String> = std::iter::once(main_key.clone()).collect();
    let mut current = main_key;
    // Two independent exits before any work happens, so `while let` would only express one of them
    // and the other would still be a `break` in the body — a shape that reads as though the second
    // condition were incidental when it is equally a terminating case.
    #[allow(clippy::while_let_loop)]
    loop {
        let Some((cur_mod, _)) = current.split_once("::") else { break };
        let Some(facts) = program.facts.get(&current) else { break };
        let mut next = None;
        for callee in &facts.callees {
            let Some(owner) = program.call_owner.get(cur_mod).and_then(|o| o.get(callee)) else { continue };
            let key = format!("{owner}::{callee}");
            if visited.contains(&key) {
                continue;
            }
            if let Some(cf) = program.facts.get(&key) {
                if cf.effects.iter().any(|e| e.name() == effect_name) {
                    next = Some(key);
                    break;
                }
            }
        }
        match next {
            Some(k) => {
                visited.insert(k.clone());
                path_nodes.push(k.clone());
                current = k;
            }
            None => break,
        }
    }

    if opts.json {
        print_success_envelope("why", json!({ "effect": effect_name, "performs": true, "path": path_nodes }));
    } else {
        let mut out = String::new();
        for (i, key) in path_nodes.iter().enumerate() {
            let fname = key.split_once("::").map(|(_, f)| f).unwrap_or(key.as_str());
            if i > 0 {
                out.push_str(" -> ");
            }
            out.push_str(fname);
            if let Some((file, line)) = locations.get(key) {
                out.push_str(&format!(" ({}:{line})", delulu_diag::terminal_line(file)));
            }
        }
        out.push_str(&format!(" — {effect_name}"));
        println!("{out}");
    }
    0
}

/// `delulu why <Effect> <file.dpx>` (criterion 10, spec §6): traverse a plugin artifact's own
/// authority chain. A **Verified** plugin's DIR carries real per-function facts, so `why` follows
/// the chain from an export to the primitive op that performs the effect (a real chain). A
/// **Contained** plugin is opaque — `why` stops at the module boundary and labels the edge
/// `→ [contained plugin <name>] — <Effect>` (spec §6), because containment is module-granular and
/// the internals are not re-checkable.
fn cmd_why_plugin(effect_name: &str, path: &str, opts: &Opts) -> i32 {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: {}", crate::cli::unreadable(&path, &e));
            return 2;
        }
    };
    let map = SourceMap::new();
    let dpx = match delulu_wasm::read_dpx(&bytes) {
        Ok(d) => d,
        Err(e) => {
            print_diagnostics("why", &[Diagnostic::error(e.code(), e.message())], &map, None, opts.json);
            return 1;
        }
    };
    let name = dpx.manifest.get("name").and_then(|v| v.as_str()).unwrap_or("<unnamed>").to_string();

    if dpx.class == "contained" {
        // The opaque boundary. R-1: a Contained plugin's exports type at effects(grant); its ceiling
        // bounds what it may ever perform. We cannot see inside — we label the boundary honestly.
        let ceiling: Vec<String> = dpx
            .manifest
            .get("authority")
            .and_then(|a| a.get("effects"))
            .and_then(|v| v.as_array())
            .map(|xs| xs.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let declares = ceiling.iter().any(|e| e == effect_name);
        if opts.json {
            print_success_envelope(
                "why",
                json!({
                    "effect": effect_name, "plugin": name, "class": "contained",
                    "boundary": true, "declares": declares,
                    "edge": if declares { format!("→ [contained plugin {name}] — {effect_name}") } else { Json::Null.to_string() },
                }),
            );
        } else if declares {
            // The spec §6 labeled edge, verbatim shape.
            let name = delulu_diag::terminal_line(&name);
            println!("→ [contained plugin {name}] — {effect_name}");
            println!("  (opaque module: containment is module-granular; internals are not re-checkable)");
        } else {
            let name = delulu_diag::terminal_line(&name);
            println!("contained plugin `{name}` does not declare `{effect_name}` (its authority ceiling omits it)");
        }
        return 0;
    }

    // Verified: follow the real chain to the primitive op over the DIR's facts — **re-proved first**. RW 6.67: this
    // decoded the DIR and reported from its stored facts as they stood, so an artifact whose stored facts had been
    // rewritten was answered confidently and falsely, where `plugin verify` and a load refuse it (DL1504). The
    // answer is now given only for facts the replay recomputed and found equal.
    let Some(dir_bytes) = dpx.dir.as_deref() else {
        eprintln!("error: verified plugin `{name}` carries no DIR");
        return 1;
    };
    let dir = match delulu_check::dir_verify(dir_bytes) {
        Ok(d) => d,
        Err(e) => {
            print_diagnostics("why", &[Diagnostic::error(e.code(), e.message())], &map, None, opts.json);
            return 1;
        }
    };

    let is_known = delulu_check::Effect::core_from_name(effect_name).is_some()
        || dir.facts.values().any(|f| f.effects.iter().any(|e| e.name() == effect_name));
    if !is_known {
        eprintln!("error: `{effect_name}` is not a known effect visible in plugin `{name}`");
        return 2;
    }

    // Start from an EXPORT that performs the effect (the plugin's real entry points).
    let exports: Vec<String> =
        dpx.manifest.get("exports").and_then(|v| v.as_object()).map(|o| o.keys().cloned().collect()).unwrap_or_default();
    let start = exports.iter().find(|ex| dir.facts.get(*ex).is_some_and(|f| f.effects.iter().any(|e| e.name() == effect_name)));
    let Some(start) = start else {
        if opts.json {
            print_success_envelope(
                "why",
                json!({ "effect": effect_name, "plugin": name, "class": "verified", "performs": false, "path": [] }),
            );
        } else {
            println!("verified plugin `{name}` has no export that performs `{effect_name}`");
        }
        return 0;
    };

    let chain = plugin_why_chain(&dir.facts, start, effect_name);
    if opts.json {
        print_success_envelope(
            "why",
            json!({ "effect": effect_name, "plugin": name, "class": "verified", "performs": true, "path": chain }),
        );
    } else {
        println!("[verified plugin {name}] {} — {effect_name}", chain.join(" -> "));
    }
    0
}

/// Follow a Verified plugin's real call chain over its DIR facts from `start` to the primitive op:
/// at each step, descend into a callee that also performs the effect; when none does, the current
/// function is the origin (it performs the primitive itself). Cycle-safe via a visited set.
fn plugin_why_chain(facts: &std::collections::BTreeMap<String, delulu_check::FnFacts>, start: &str, effect: &str) -> Vec<String> {
    let mut chain = vec![start.to_string()];
    let mut visited: std::collections::HashSet<String> = std::iter::once(start.to_string()).collect();
    let mut current = start.to_string();
    while let Some(f) = facts.get(&current) {
        let mut next = None;
        for callee in &f.callees {
            if visited.contains(callee) {
                continue;
            }
            if facts.get(callee).is_some_and(|cf| cf.effects.iter().any(|e| e.name() == effect)) {
                next = Some(callee.clone());
                break;
            }
        }
        match next {
            Some(k) => {
                visited.insert(k.clone());
                chain.push(k.clone());
                current = k;
            }
            None => break,
        }
    }
    chain
}

/// Function-declaration locations (display file + 1-based line) across a whole workspace,
/// keyed `"module::fn"` — the same key shape as `Program::facts`.
fn locations_workspace(ws: &Workspace) -> HashMap<String, (String, u32)> {
    let mut out = HashMap::new();
    for wm in &ws.modules {
        for item in &wm.unit.module.items {
            if let Item::Fn(f) = item {
                let (line, _col) = ws.source_map.position(f.name.span.file, f.name.span.start);
                out.insert(
                    format!("{}::{}", wm.unit.name, f.name.name),
                    (ws.source_map.name(f.name.span.file).to_string(), line),
                );
            }
        }
    }
    out
}

/// Same as [`locations_workspace`], for a single checked file (one implicit module).
fn locations_single(checked: &Checked, map: &SourceMap) -> HashMap<String, (String, u32)> {
    let mod_name = checked.module.name.dotted();
    let mut out = HashMap::new();
    for item in &checked.module.items {
        match item {
            Item::Fn(f) => {
                let (line, _col) = map.position(f.name.span.file, f.name.span.start);
                out.insert(format!("{mod_name}::{}", f.name.name), (map.name(f.name.span.file).to_string(), line));
            }
            // Stage 7: actor members locate for the causal why-chain (criterion 5).
            Item::Actor(a) => {
                let aname = &a.name.name;
                let (cl, _) = map.position(a.ctor.span.file, a.ctor.span.start);
                out.insert(format!("{mod_name}::{aname}.new"), (map.name(a.ctor.span.file).to_string(), cl));
                for b in &a.behaviors {
                    let (line, _col) = map.position(b.name.span.file, b.name.span.start);
                    out.insert(format!("{mod_name}::{aname}.{}", b.name.name), (map.name(b.name.span.file).to_string(), line));
                }
                for f in &a.fns {
                    let (line, _col) = map.position(f.name.span.file, f.name.span.start);
                    out.insert(format!("{mod_name}::{aname}.{}", f.name.name), (map.name(f.name.span.file).to_string(), line));
                }
            }
            _ => {}
        }
    }
    out
}

/// Build a `Program`-shaped view of one checked file so `why` can walk it exactly like a
/// multi-module package. There is no cross-module structure for a lone file — the whole file is
/// treated as its own module (named by its `module` header), and `call_owner` maps every
/// declared top-level function back to that one module. `Program`'s fields are all `pub`, so this
/// is a plain struct literal — no new API surface needed in `delulu-check`.
fn synth_single_program(checked: &Checked) -> Program {
    let mod_name = checked.module.name.dotted();
    let mut facts = HashMap::new();
    let mut fn_types = HashMap::new();
    for (name, f) in &checked.result.facts {
        facts.insert(format!("{mod_name}::{name}"), f.clone());
    }
    for (name, t) in &checked.result.fn_types {
        fn_types.insert(format!("{mod_name}::{name}"), t.clone());
    }
    let mut owner = HashMap::new();
    for name in checked.table.fns.keys() {
        owner.insert(name.clone(), mod_name.clone());
    }
    // Stage 7: spawn/send callee edges (`Counter.new`, `Counter.add`) resolve to this module
    // too, so the why-chain crosses the actor boundary (criterion 5).
    for (aname, adef) in &checked.table.actors {
        owner.insert(format!("{aname}.new"), mod_name.clone());
        for b in &adef.behaviors {
            owner.insert(format!("{aname}.{}", b.name), mod_name.clone());
        }
        for f in &adef.fns {
            owner.insert(format!("{aname}.{}", f.name), mod_name.clone());
        }
    }
    let mut call_owner = HashMap::new();
    call_owner.insert(mod_name.clone(), owner);
    let node_types = HashMap::from([(mod_name.clone(), checked.result.node_types.clone())]);
    let entry_module = if checked.result.main_present { Some(mod_name) } else { None };
    Program {
        diagnostics: checked.diagnostics.clone(),
        facts,
        given: checked.result.given.iter().map(|(n, g)| (format!("{}::{n}", checked.module.name.dotted()), g.clone())).collect(),
        fn_types,
        call_owner,
        entry_module,
        type_names: checked.table.type_names(),
        node_types,
    }
}

// ----- run -----------------------------------------------------------------

/// Map a WASM host refusal message to the diagnostic code it carries. The host tags refusals with
/// their code inline (DL0703 denied root slice, DL0903 out-of-bounds memory access, DL140x custody
/// denials from the Stage-5 broker seam); anything else is a capability-scope violation (DL0904).
pub(crate) fn wasm_fault_code(msg: &str) -> &'static str {
    // The deterministic arithmetic/recursion traps (DL0901/0902/0903/0905) are mapped from the
    // structured wasmtime trap by `delulu_wasm::clean_trap` and embedded here, so the WASM engine
    // reports the SAME code as the interpreter for the same fault (parity, invariant 15; C20). The
    // host-side capability and custody denials carry their code too: a refusal is `CODE: message`.
    // The message's FIRST registered code is its own. A list of the codes it might carry (nine, until 2026-10-21) called
    // every other one DL0904 — a custody's guard refusal (DL1410), a seal (DL1413), an artifact's undeclared effect
    // (DL1202, ARTIFACT-CLAIM-1).
    msg.match_indices("DL")
        .filter_map(|(i, _)| msg.get(i..i + 6))
        .filter(|t| t[2..].bytes().all(|b| b.is_ascii_digit()))
        .find_map(delulu_diag::static_code)
        .unwrap_or("DL0904")
}

/// What a WASM run's error says, in the interpreter's words where it is the program's fault (B5 of the agent test
/// campaign): a trap's detail without the `WASM trap: ` around it, and without its own code where the diagnostic names
/// that code already — `error[DL0904]: path … escapes the granted scope`, not `error[DL0904]: WASM engine: WASM trap:
/// DL0904: path …`. An error of the engine itself (a module it could not load) still says it is the engine's.
pub(crate) fn wasm_fault_words(msg: &str, code: &str) -> String {
    match msg.strip_prefix("WASM trap: ") {
        Some(detail) => detail.strip_prefix(code).and_then(|d| d.strip_prefix(": ")).unwrap_or(detail).to_string(),
        None => format!("WASM engine: {msg}"),
    }
}

/// Map this run's grants to the root-node authority the daemon issues (Stage 5 phase 5f: the
/// `--grant` flags in daemon mode are sugar for issue-then-run at the root, spec §3.2). Paths are
/// the SAME absolute, lexically-normalized strings the embedded `RootVal` carries, so the broker's
/// path lattice sees exactly what the runtime resolves against.
/// Mint one grant node per actuator device, under this run's node, and return the e-stop probe
/// that watches them (10g, spec §5.2; addendum §2.4's "revoking one robot kills exactly its
/// subtree").
///
/// Each child carries `{Actuate}` and nothing else — strictly less than the parent, which is what
/// makes it an attenuation rather than a second grant. The device's envelope is NOT re-encoded
/// here: the envelope lives in the device broker, where it is enforced per command, and copying it
/// into the node would create a second authority of record that could drift from the first.
///
/// The probe asked once per watchdog tick, per device. **Every non-`live` answer is death,
/// including no answer at all.** A revoked node, an expired one, a daemon that stopped responding,
/// a reply in a shape we do not recognise — the run cannot distinguish "your authority was
/// withdrawn" from "you can no longer confirm you have any", and for a process holding a machine
/// those are the same situation. The consequence is deliberate and worth stating plainly: a broker
/// outage parks the arm. That is the direction to fail in.
pub(crate) fn mint_device_nodes(
    c: &mut crate::broker_client::BrokerClientCustody,
    actuators: &[delulu_runtime::value::ActuatorEnvelope],
) -> Result<(delulu_runtime::AuthorityProbe, Vec<String>), delulu_runtime::CustodyDenial> {
    use delulu_runtime::{AuthorityState, Custody};
    let dir = c.state_dir().to_path_buf();
    let mut nodes: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for env in actuators {
        let mut authority = delulu_broker::Authority::default();
        authority.effects.insert(delulu_check::Effect::Actuate);
        let holder = delulu_broker::Holder::new("device", &env.device, "");
        let child = c.attenuate(authority, holder)?;
        nodes.insert(env.device.clone(), child.as_str().to_string());
    }
    let ids: Vec<String> = nodes.values().cloned().collect();
    Ok((
        Box::new(move |device: &str| {
            // A device with no node of its own is not a device this run may command. Unknown is dead,
            // like every other unanswerable case.
            let Some(node) = nodes.get(device) else {
                return AuthorityState::Dead(format!("`{device}` has no grant node in this run"));
            };
            let req = crate::broker_ipc::ReqBody::NodeState { node: node.clone() };
            // DEADMAN-1: bound the probe so a hung/slow broker can NEVER stall the dead-man watchdog. A
            // broker that does not answer within 1 s surfaces as `Err` below → `AuthorityState::Dead` →
            // the device parks (fail closed). On Unix the unbounded `request` would otherwise block the
            // watchdog forever against a broker hung by IPC-1, disabling the heartbeat dead-man.
            match crate::brokerd::request_timed(&dir, req, std::time::Duration::from_secs(1)) {
                Ok(crate::broker_ipc::Response::NodeState { state, by_seq, .. }) => {
                    if state == "live" {
                        AuthorityState::Live
                    } else {
                        AuthorityState::Dead(match by_seq {
                            Some(seq) => format!("grant node `{node}` is {state} (by audit seq {seq})"),
                            None => format!("grant node `{node}` is {state}"),
                        })
                    }
                }
                Ok(other) => AuthorityState::Dead(format!(
                    "the broker answered the liveness of `{node}` with {other:?}, which is not an answer"
                )),
                Err(e) => AuthorityState::Dead(format!("the broker did not answer for `{node}`: {e}")),
            }
        }),
        ids,
    ))
}

/// Revoke this run's device nodes as it exits (10g). Best-effort and silent: the run is over and
/// the devices are already released; failing to tidy the tree must not change the run's verdict.
///
/// Why this exists at all — it was found by a measurement harness, not by reasoning. A run's device
/// nodes were staying `[live]` after the process was gone, so `delulu grants list` showed arms
/// nobody held. An operator aiming an e-stop at one of those ghosts gets `ok: revoked 1 node(s)`
/// and a machine that keeps moving. **An e-stop that reports success without stopping anything is
/// worse than no e-stop**, because it ends the search for the real one.
///
/// Note the residual, which this does not fix and does not hide: the run's OWN node still outlives
/// it (Stage 5 behaviour, shared with every other run and relied on by `run --lease`). So
/// `grants list` after a run still shows a `(process)` node — but no longer a `(device)` one, and
/// the device is what an e-stop is aimed at.
pub(crate) fn revoke_device_nodes(state_dir: &std::path::Path, ids: &[String]) {
    for id in ids {
        let req = crate::broker_ipc::ReqBody::Revoke { caller: id.clone(), target: id.clone() };
        let _ = crate::brokerd::request(state_dir, req);
    }
}

/// Render a runtime [`ActuatorEnvelope`] into the canonical device-grant string the broker parses
/// (RFC 0001 F1).
///
/// This string is the contract between two crates that cannot share a type: `delulu-broker` depends
/// only on `delulu-diag`/`delulu-check` (crate ruling 1), so it cannot see `ActuatorEnvelope`, and
/// the runtime does not depend on the broker's `DeviceScope`. Two parsers for one grammar is a
/// drift risk, and the mitigation is mechanical rather than cultural:
/// `device_grant_strings_round_trip` in `tests/actuate_cli.rs` renders every envelope this function
/// can produce, parses it back with `delulu_broker::device_scope::parse`, and compares field by
/// field. If the grammars ever diverge, that test fails rather than a device silently losing a
/// bound.
///
/// Dimensions are emitted in sorted order so the string is byte-canonical regardless of the order
/// the human wrote them at the prompt.
fn device_grant_string(env: &delulu_runtime::value::ActuatorEnvelope) -> String {
    let mut dims: Vec<(&str, f64, f64)> = env.dims.iter().map(|(d, lo, hi)| (d.as_str(), *lo, *hi)).collect();
    dims.sort_by(|a, b| a.0.cmp(b.0));
    let mut parts: Vec<String> = dims.iter().map(|(d, lo, hi)| format!("{d}={lo}..{hi}")).collect();
    if let Some(hz) = env.rate_hz {
        parts.push(format!("rate_hz={hz}"));
    }
    parts.push(format!("heartbeat_ms={}", env.heartbeat_ms));
    parts.push(format!("ttl_ms={}", env.ttl_ms));
    parts.push(format!("fail={}", env.fail_state.name()));
    format!("{}:{}", env.device, parts.join(","))
}

pub(crate) fn authority_spec_from_grants(grants: &Grants, program: &str) -> crate::broker_ipc::AuthoritySpec {
    let root = grants.build_root();
    let mut effects: BTreeSet<&'static str> = BTreeSet::new();
    if root.console || !root.fs_write.is_empty() {
        effects.insert("Write");
    }
    if !root.fs_read.is_empty() {
        effects.insert("Read");
    }
    if !root.net.is_empty() {
        effects.insert("Net");
    }
    if root.clock {
        effects.insert("Clock");
    }
    if root.rand {
        effects.insert("Rand");
    }
    if root.declassify {
        effects.insert("Declassify");
    }
    if root.foreign_load {
        effects.insert("ForeignCall");
    }
    // 10g: an actuator grant puts `Actuate` in the NODE's authority, which is what lets the grant
    // tree carry it — attenuate it to a child, show it in `delulu authority`, and above all revoke
    // it. Sensor grants deliberately add nothing: a sensor read is `Read` with a sensor scope
    // (spec §5.1), and minting `Read` here would hand the node a *file-reading* effect it was
    // never granted — the fs scope would still be empty, but an effect nobody asked for is exactly
    // the widening this line exists to avoid.
    if !grants.actuators.is_empty() {
        effects.insert("Actuate");
    }
    // RFC 0001 F1 (D12e): the envelope now travels WITH the effect. Before this, the node carried
    // `Actuate` and nothing else, so the broker could answer only "may this node command anything?"
    // — and `validate.rs` accepted whatever device path arrived. The grant tree can now say which
    // device, and how far.
    let mut device: Vec<String> = grants.actuators.iter().map(device_grant_string).collect();
    device.sort();
    let mut secret_names: Vec<String> = grants.secrets.keys().cloned().collect();
    secret_names.sort();
    // P9-04 (d), D-V2-133: each secret's audience travels with its name — `NAME@host:port`, the egress client's own
    // canonical spelling (`Audience`'s `Display`) — where it was dropped, leaving the node a name with no reach.
    let mut secret_to: Vec<String> =
        grants.secret_audiences.iter().flat_map(|(n, to)| to.iter().map(move |a| format!("{n}@{a}"))).collect();
    secret_to.sort();
    secret_to.dedup();
    crate::broker_ipc::AuthoritySpec {
        effects: effects.into_iter().map(str::to_string).collect(),
        // GUARD-ALIAS-1: resolved, as the runtime spells a use.
        fs_read: root.fs_read.iter().map(|p| broker_path(&p.to_string_lossy())).collect(),
        fs_write: root.fs_write.iter().map(|p| broker_path(&p.to_string_lossy())).collect(),
        net: root.net.clone(),
        secrets: secret_names,
        declassify: Vec::new(),
        foreign_c: {
            let mut libs: Vec<String> = grants.foreign_c.keys().cloned().collect();
            libs.sort();
            libs
        },
        foreign_python: grants.foreign_python.clone(),
        device,
        // PS-B-05: grants carry no budget. A `--broker daemon` run puts its own on the root it issues
        // (`run_cmd`), which is the only caller that knows what the run is held to.
        budget: None,
        secret_to,
        // RW 4.86 (D-V2-188): a `net.special=` grant's reach travels with its host, where it was dropped.
        net_special: {
            let mut v = grants.net_special.clone();
            v.sort();
            v.dedup();
            v
        },
        holder_kind: "process".to_string(),
        holder_desc: program.to_string(),
        ttl_millis: None,
    }
}

/// The inverse of [`authority_spec_from_grants`], for `--lease` runs (phase 5j): derive the run's
/// local `Grants` from the delegated node's authority, so the in-process Stage 1–4 scope checks see
/// exactly the leased slice (the broker's per-§4 checks enforce it regardless — this keeps the two
/// layers agreeing instead of the local layer being wider). `foreign_c` binary PATHS are grant data
/// a human supplies via `--grant foreign.c=LIB:PATH`; the lease's `foreign.c` scope bounds which
/// lib NAMES the broker will actually bind.
pub(crate) fn grants_from_lease(info: &crate::broker_ipc::NodeInfo, foreign_c: HashMap<String, String>) -> Grants {
    let has = |e: &str| info.effects.iter().any(|x| x == e);
    Grants {
        // Console is Write-effect-gated at the broker (spec §4.1: Console requires Write).
        console: has("Write"),
        fs_read: info.fs_read.clone(),
        fs_write: info.fs_write.clone(),
        net: info.net.clone(),
        // RW 4.86 (D-V2-188): the node's own special-use reach, which `grants delegate --net-special` writes. Until
        // 2026-10-25 a node had no such dimension, and a leased run reached no special-use address at all.
        net_special: info.net_special.clone(),
        clock: has("Clock"),
        rand: has("Rand"),
        declassify: has("Declassify"),
        // P2 (D-V2-27): a LEASE never confers plugin loading. A lease is a delegated slice, and
        // `Load` is a red-tier capability whose artifact path is grant data a human supplies at the
        // prompt — the same argument that keeps `exec.native` out of `--grant-manifest`. A leased run
        // that reaches for `root.plugin_host()` is refused with DL0703 naming the flag.
        plugins: Vec::new(),
        // Daemon mode strips local secret VALUES and keeps only broker-handle names (invariant 23);
        // the names come from the lease's `secrets` scope.
        secrets: info.secrets.iter().map(|n| (n.clone(), String::new())).collect(),
        // P9-04 (d), D-V2-133: the node's `secret_to` pairs, read back by the egress client's own parser. A pair that
        // does not parse, or names a secret the node does not hold, is DROPPED — the safe direction: that origin is then
        // outside the audience. (A leased run's secrets are still broker handles, which `get_with_secret` refuses in words
        // until the broker sends one itself — P9-04 (d)'s second half.)
        secret_audiences: secret_audiences_of(&info.secrets, &info.secret_to),
        foreign_c,
        foreign_python: info.foreign_python.clone(),
        // A lease can never confer native emission in v1.x: the broker has no `exec.native`
        // dimension yet (build-order D6 — the lattice dimension lands WITH the first native
        // tier in 10l, never after it), so the leased slice is always denied here. Fail closed.
        exec_native: false,
        // RFC 0001 F1 (D12e): a lease now DOES confer physical authority — but only the authority
        // the delegating side actually bounded. Each entry is a full envelope minted by whoever
        // delegated this node, `⊑`-checked at every hop of the tree on the way down, so a holder
        // receives a corridor rather than a licence. This is the mechanism the UAS lost-link pattern
        // needs (addendum §2.2): the mission grant and the lost-link grant are two delegations of
        // the same device, the second a strict attenuation of the first.
        //
        // Skip branch: an entry that does not parse is DROPPED, and dropping is the safe direction —
        // the actuator is then absent, so `root.actuator(…)` refuses at the mint (DL0703) before any
        // command is issued. A device this side cannot read the bounds of is a device it must not
        // drive.
        actuators: info.device.iter().filter_map(|s| delulu_runtime::value::ActuatorEnvelope::parse(s).ok()).collect(),
        // Sensors are NOT covered by F1 and the distinction is real, not an oversight: a sensor read
        // is `Read` under a sensor scope (spec §5.1), and `Scopes` has no sensor dimension. A lease
        // still confers no sensor, and `--lease` still refuses a local `--grant sensor=` by name.
        sensors: Vec::new(),
        // And the same for accelerators (10h). The reason is sharper here than the note above:
        // 10g established that a grant node cannot express a device ENVELOPE at all (D12e), so a
        // lease could only ever confer "some compute, bounds unknown" — which is not a bound.
        // Fail closed, and `--lease` refuses a local compute grant by name rather than dropping it (since RW 4.68 —
        // this line claimed it from 10h on, and `redeem_lease` dropped the grant in silence until 2026-10-19).
        computes: Vec::new(),
        // RW 6.15: so a refusal names the delegation, not a `--grant` this run refuses.
        lease: Some(info.id.clone()),
    }
}

/// P9-04 (d), D-V2-133: a node's `secret_to` pairs as the runtime's per-secret audiences — each pair split at its first
/// `@` (a secret's name holds none) and its origin read by the egress client's own parser. Dropped, never guessed: a pair
/// whose name `secrets` lacks, or whose origin does not parse — that origin is then outside the audience.
pub(crate) fn secret_audiences_of(
    secrets: &[String],
    pairs: &[String],
) -> HashMap<String, Vec<delulu_runtime::egress::Audience>> {
    let mut out: HashMap<String, Vec<delulu_runtime::egress::Audience>> = HashMap::new();
    for pair in pairs {
        let Some((name, member)) = pair.split_once('@') else { continue };
        if !secrets.iter().any(|s| s == name) {
            continue;
        }
        if let Ok(a) = delulu_runtime::egress::parse_audience(member) {
            let to = out.entry(name.to_string()).or_default();
            if !to.contains(&a) {
                to.push(a);
            }
        }
    }
    out
}

/// `delulu secrets set NAME VALUE | list [--state-dir DIR]` (Stage 5 phase 5g, minimal v0.5 form —
/// full CLI polish is a later chunk). Writes the broker's secret store directly; a daemon started
/// AFTER the write sees the secret (the daemon loads the store at startup — restart to pick up new
/// names; flagged as a v0.5 limitation).
fn cmd_secrets(rest: &[String]) -> i32 {
    if let Some(code) = refuse_unlisted_flags("secrets", rest, &["--state-dir", "--json"]) {
        return code;
    }
    let Some(sub) = rest.first().map(String::as_str) else {
        eprintln!("error: `secrets` needs a subcommand: set NAME VALUE | list [--state-dir DIR]");
        return 2;
    };
    // `--json` was on the accepted-flag list and read by nothing: `secrets list --json` printed
    // bare names and `secrets set --json` printed an `ok:` line, which is the "accepted and then
    // ignored" shape NE-06 found on `explain`. On a security surface a machine caller must be able
    // to learn what happened without parsing English.
    let json = rest.iter().any(|a| a == "--json");
    let state_flag = rest.iter().position(|a| a == "--state-dir").and_then(|i| rest.get(i + 1)).cloned();
    let Some(state_dir) = crate::brokerd::resolve_state_dir(state_flag.as_deref()) else {
        eprintln!("error: cannot resolve the broker state directory (no HOME/USERPROFILE) — pass --state-dir DIR");
        return 2;
    };
    let store = delulu_broker::SecretStore::load(state_dir.join("secrets.json"));
    match sub {
        "set" => {
            // Positionals = everything after `set` minus `--state-dir <DIR>` and other flags.
            let mut positionals: Vec<&String> = Vec::new();
            let mut i = 1;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--state-dir" => i += 1, // skip its value too
                    s if s.starts_with("--") => {}
                    _ => positionals.push(&rest[i]),
                }
                i += 1;
            }
            let (Some(name), Some(value)) = (positionals.first(), positionals.get(1)) else {
                eprintln!("error: `secrets set` needs NAME and VALUE");
                return 2;
            };
            match store.set(name.as_str(), value.as_str()) {
                Ok(()) => {
                    if json {
                        // `--json` was accepted and then ignored here, exactly as it was on
                        // `explain` (NE-06): the flag parsed, the human line printed, and a
                        // machine caller got prose. `secrets` is a security surface, so "what
                        // happened" must be answerable without reading English.
                        print_success_envelope(
                            "secrets",
                            json!({
                                "subcommand": "set", "name": name, "stored": true,
                                "store": state_dir.join("secrets.json").display().to_string(),
                            }),
                        );
                    } else {
                        ok_line!("ok: secret `{name}` stored (broker-resident; bytes enter a program only on `expose`)");
                        eprintln!("note: a running broker daemon loads the store at startup — restart it to pick up new names");
                    }
                    0
                }
                Err(e) => {
                    eprintln!("error: cannot write the secret store: {e}");
                    2
                }
            }
        }
        "list" => {
            let names = store.names();
            if json {
                print_success_envelope(
                    "secrets",
                    json!({
                        "subcommand": "list", "names": names,
                        "store": state_dir.join("secrets.json").display().to_string(),
                    }),
                );
                return 0;
            }
            if names.is_empty() {
                // Silence is ambiguous, and here it is ambiguous about a SECURITY store: a reader
                // cannot tell "there are no secrets" from "the store could not be read" from "the
                // command did nothing". `grants list` one command over already says
                // `(no grants — the tree is empty)`; this one printed nothing at all and exited 0,
                // which is the "nothing done, success claimed" shape of C26 and C66 (C74, D72).
                //
                // Written to stderr so the stdout list stays a clean, pipeable set of names.
                eprintln!("(no secrets in the store at `{}`)", state_dir.display());
            }
            for name in names {
                println!("{name}");
            }
            0
        }
        other => {
            eprintln!("error: unknown secrets subcommand `{other}` (set | list)");
            2
        }
    }
}

// ----- grants (Stage 5 phase 5j: the grant-tree CLI surface, spec §3.2) --------------------------
//
// Every verb talks to the RUNNING daemon over `broker/1` — there is no local fallback: with the
// daemon down each verb fails DL1401 carrying the exact start command (invariant 27, playbook trap
// 4). The CLI is the human at the top of the tree (spec §3.1): `delegate` with no `--parent` first
// issues a root node holding exactly the requested authority — the typed command line IS the human
// action (the same footing as the `--grant` issue-then-run sugar) — then delegates under it.

/// Parse a TTL duration like `500ms`, `90s`, `30m`, `1h`, `2d` into a millisecond count.
fn parse_ttl_millis(s: &str) -> Option<i64> {
    let (num, mult) = if let Some(n) = s.strip_suffix("ms") {
        (n, 1)
    } else if let Some(n) = s.strip_suffix('s') {
        (n, 1_000)
    } else if let Some(n) = s.strip_suffix('m') {
        (n, 60_000)
    } else if let Some(n) = s.strip_suffix('h') {
        (n, 3_600_000)
    } else if let Some(n) = s.strip_suffix('d') {
        (n, 86_400_000)
    } else {
        return None;
    };
    let v: i64 = num.parse().ok()?;
    if v <= 0 {
        return None;
    }
    v.checked_mul(mult)
}

/// Wall-clock "now" in epoch millis — the CLI side of an absolute TTL deadline (the broker's own
/// clock does the enforcement; spec §4.3).
fn now_millis() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// One daemon round-trip for a `grants` verb. Fail closed (invariant 27): an unreachable daemon
/// prints DL1401 with the exact start command and yields `Err(1)`; a daemon `Error` reply prints
/// its diagnostic (e.g. a DL0802 whose message carries the computed intersection) and yields
/// `Err(1)`.
fn grants_rpc(
    state_dir: &std::path::Path,
    body: crate::broker_ipc::ReqBody,
    json: bool,
) -> Result<crate::broker_ipc::Response, i32> {
    grants_answer(crate::brokerd::request(state_dir, body), json)
}

/// [`grants_rpc`]'s reading of an answer: a refusal or an unreachable broker printed, and its exit code.
fn grants_answer(answer: std::io::Result<crate::broker_ipc::Response>, json: bool) -> Result<crate::broker_ipc::Response, i32> {
    let map = SourceMap::new();
    match answer {
        Ok(crate::broker_ipc::Response::Error { code, message, .. }) => {
            let d = Diagnostic::error(crate::broker_client::static_code(&code), message);
            print_diagnostics("grants", &[d], &map, None, json);
            Err(1)
        }
        Ok(resp) => Ok(resp),
        Err(e) => {
            let detail = broker_unreachable_detail(&e);
            let d = Diagnostic::error(
                "DL1401",
                format!(
                    "broker unreachable: {detail} — {} (fail closed, invariant 27: `grants` verbs never fall back to local \
                     state)",
                    broker_unreachable_advice(&detail)
                ),
            );
            print_diagnostics("grants", &[d], &map, None, json);
            Err(1)
        }
    }
}

/// RW 4.70: every node of the tree, read page by page ([`crate::brokerd::list_all`]).
fn list_all_nodes(state_dir: &std::path::Path, json: bool) -> Result<Vec<crate::broker_ipc::NodeInfo>, i32> {
    match grants_answer(crate::brokerd::list_all(state_dir), json)? {
        crate::broker_ipc::Response::Listed { nodes } => Ok(nodes),
        other => {
            eprintln!("error: unexpected list response: {other:?}");
            Err(2)
        }
    }
}

/// RW 4.70: `grants tree` drawn from the paged listing — the text the daemon's `Tree` draws (`Broker::tree`; the test
/// `the_clis_tree_is_the_daemons_tree` holds them to one text), so a tree past one frame is drawn too. Each node in the
/// state the broker acts on. A node whose parent the listing does not hold — the tree changed between pages — is a root here.
pub(crate) fn render_tree(nodes: &[crate::broker_ipc::NodeInfo]) -> String {
    use delulu_diag::terminal_line;
    let ids: BTreeSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    let mut roots: Vec<&crate::broker_ipc::NodeInfo> = Vec::new();
    let mut children: HashMap<&str, Vec<&crate::broker_ipc::NodeInfo>> = HashMap::new();
    for n in nodes {
        match n.parent.as_deref().filter(|p| ids.contains(p)) {
            Some(p) => children.entry(p).or_default().push(n),
            None => roots.push(n),
        }
    }
    roots.sort_by(|a, b| a.id.cmp(&b.id));
    children.values_mut().for_each(|c| c.sort_by(|a, b| a.id.cmp(&b.id)));
    let mut out = String::new();
    let mut todo: Vec<(&crate::broker_ipc::NodeInfo, usize)> = roots.into_iter().rev().map(|r| (r, 0)).collect();
    while let Some((n, depth)) = todo.pop() {
        let state = match (n.state.as_str(), n.by_seq) {
            ("revoked", Some(seq)) => format!("revoked@{seq}"),
            (s, _) => s.to_string(),
        };
        let authority = crate::brokerd::spec_to_authority(&n.authority_spec()).render_compact();
        out.push_str(&format!(
            "{}{} [{}] {} ({}) — {}
",
            "  ".repeat(depth),
            terminal_line(&n.id),
            state,
            terminal_line(&authority),
            terminal_line(&n.holder_kind),
            terminal_line(&n.holder_desc),
        ));
        todo.extend(children.get(n.id.as_str()).into_iter().flatten().rev().map(|c| (*c, depth + 1)));
    }
    out
}

/// One wire node as a compact human line (`grants list`). Holder fields are display DATA — never a
/// decision input (criterion 9).
fn render_node_line(n: &crate::broker_ipc::NodeInfo) -> String {
    let authority = crate::brokerd::spec_to_authority(&n.authority_spec()).render_compact();
    let state = match (n.state.as_str(), n.by_seq) {
        ("revoked", Some(seq)) => format!("revoked@{seq}"),
        (s, _) => s.to_string(),
    };
    let parent = n.parent.as_deref().unwrap_or("-");
    // RW 4.42: the delegating party's strings, on the owner's terminal — one escaped line (TERMINAL-TEXT-1).
    use delulu_diag::terminal_line;
    format!(
        "{}  [{}]  parent={}  {}  ({}) {}",
        terminal_line(&n.id),
        terminal_line(&state),
        terminal_line(parent),
        terminal_line(&authority),
        terminal_line(&n.holder_kind),
        terminal_line(&n.holder_desc)
    )
}

fn cmd_grants(rest: &[String]) -> i32 {
    let Some(sub) = rest.first().map(String::as_str) else {
        eprintln!(
            "error: `grants` needs a subcommand: list | tree | inspect <g_ID> | revoke <g_ID> | \
             certify | adopt | pubkey | diff | propose | proposals | approve <pp_ID> | reject <pp_ID> | \
             delegate [--parent g_ID] --effects E,.. [--fs-read P].. [--device DEV:..] [--budget mem=N,cpu=S] [--ttl 1h] [--multi]"
        );
        return 2;
    };
    let args = &rest[1..];
    let json = args.iter().any(|a| a == "--json");
    let state_flag = args
        .iter()
        .position(|a| a == "--state-dir")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .or_else(|| args.iter().find_map(|a| a.strip_prefix("--state-dir=").map(str::to_string)));
    let Some(state_dir) = crate::brokerd::resolve_state_dir(state_flag.as_deref()) else {
        eprintln!("error: cannot resolve the broker state directory (no HOME/USERPROFILE) — pass --state-dir DIR");
        return 2;
    };
    // The first positional after the subcommand (`inspect`/`revoke` take a node id). `--state-dir`
    // is the only value-taking flag these verbs accept, so skip it and its value.
    let node_arg = {
        let mut found = None;
        let mut skip = false;
        for a in args {
            if skip {
                skip = false;
                continue;
            }
            if a == "--state-dir" {
                skip = true;
                continue;
            }
            if a.starts_with("--") {
                continue;
            }
            found = Some(a.clone());
            break;
        }
        found
    };

    match sub {
        "list" => {
            let nodes = match list_all_nodes(&state_dir, json) {
                Ok(n) => n,
                Err(c) => return c,
            };
            if json {
                let arr: Vec<Json> = nodes.iter().map(|n| serde_json::to_value(n).expect("node serializes")).collect();
                print_success_envelope("grants", json!({ "subcommand": "list", "count": nodes.len(), "nodes": arr }));
            } else if nodes.is_empty() {
                println!("(no grants — the tree is empty)");
            } else {
                let palette = palette_stdout();
                for n in &nodes {
                    println!("{}", colorize_node_ids(&render_node_line(n), &palette));
                }
            }
            0
        }
        "tree" => {
            let text = match list_all_nodes(&state_dir, json) {
                Ok(n) => render_tree(&n),
                Err(c) => return c,
            };
            if json {
                print_success_envelope("grants", json!({ "subcommand": "tree", "tree": text }));
            } else if text.is_empty() {
                println!("(no grants — the tree is empty)");
            } else {
                print!("{}", colorize_node_ids(&text, &palette_stdout()));
            }
            0
        }
        "inspect" => {
            let Some(id) = node_arg else {
                eprintln!("error: `grants inspect` needs a node id (g_…)");
                return 2;
            };
            let resp = match grants_rpc(&state_dir, crate::broker_ipc::ReqBody::Inspect { node: id }, json) {
                Ok(r) => r,
                Err(c) => return c,
            };
            let crate::broker_ipc::Response::Inspected { node: n } = resp else {
                eprintln!("error: unexpected inspect response: {resp:?}");
                return 2;
            };
            if json {
                print_success_envelope(
                    "grants",
                    json!({ "subcommand": "inspect", "node": serde_json::to_value(&n).expect("node serializes") }),
                );
            } else {
                // RW 4.42: every field the delegating party chose is shown escaped on its line.
                use delulu_diag::terminal_line;
                println!("id:        {}", terminal_line(&n.id));
                println!("parent:    {}", terminal_line(n.parent.as_deref().unwrap_or("(root)")));
                // Display only — the holder is data, never a decision input (criterion 9).
                println!(
                    "holder:    {} — {} [{}]",
                    terminal_line(&n.holder_kind),
                    terminal_line(&n.holder_desc),
                    terminal_line(&n.holder_peer)
                );
                match (n.state.as_str(), n.by_seq) {
                    ("revoked", Some(seq)) => println!("state:     revoked (by audit seq {seq})"),
                    (s, _) => println!("state:     {}", terminal_line(s)),
                }
                match n.ttl_millis {
                    Some(ttl) => println!("ttl:       {}", delulu_broker::render_ts_utc(ttl)),
                    None => println!("ttl:       (none)"),
                }
                println!("created:   {}", delulu_broker::render_ts_utc(n.created_millis));
                println!("audit_seq: {}", n.audit_seq);
                println!(
                    "authority: {}",
                    terminal_line(&crate::brokerd::spec_to_authority(&n.authority_spec()).render_compact())
                );
            }
            0
        }
        "revoke" => {
            let Some(id) = node_arg else {
                eprintln!("error: `grants revoke` needs a node id (g_…)");
                return 2;
            };
            // The CLI revokes AS the named node (self-or-descendant is always satisfied by
            // caller == target, spec §3.2); transitivity kills the whole subtree.
            let resp = match grants_rpc(&state_dir, crate::broker_ipc::ReqBody::Revoke { caller: id.clone(), target: id }, json) {
                Ok(r) => r,
                Err(c) => return c,
            };
            let crate::broker_ipc::Response::Revoked { by_seq, epoch, newly_revoked, unrecorded } = resp else {
                eprintln!("error: unexpected revoke response: {resp:?}");
                return 2;
            };
            // RW 4.58: the revocation is in force, and the chain does not hold it — said, and the exit says it too.
            if let Some(why) = &unrecorded {
                eprintln!("warning[DL1401]: {}", delulu_diag::terminal_line(why));
            }
            let code = i32::from(unrecorded.is_some());
            if json {
                print_success_envelope(
                    "grants",
                    json!({
                        "subcommand": "revoke",
                        "by_seq": by_seq, "epoch": epoch, "newly_revoked": newly_revoked,
                        "revocation_takes_effect": delulu_diag::REVOCATION_BOUND,
                        "unrecorded": unrecorded,
                    }),
                );
            } else {
                if newly_revoked.is_empty() {
                    ok_line!("ok: already revoked (idempotent; audit seq {by_seq}, epoch {epoch})");
                } else {
                    ok_line!(
                        "ok: revoked {} node(s) (audit seq {by_seq}, epoch {epoch}): {}",
                        newly_revoked.len(),
                        newly_revoked.join(", ")
                    );
                }
                // The honest §4.2 bound, stated at the point of revocation (playbook trap 3).
                eprintln!("takes effect: {}", delulu_diag::REVOCATION_BOUND);
            }
            code
        }
        "delegate" => cmd_grants_delegate(args, &state_dir, json),
        // RFC 0001 F3 — federation. `certify` and `pubkey` are the GROUND side (offline, no
        // daemon); `adopt` is the VEHICLE side.
        "certify" => cmd_grants_certify(args, json),
        "pubkey" => cmd_grants_pubkey(args, json),
        "adopt" => cmd_grants_adopt(args, &state_dir, json),
        "receipt" => cmd_grants_receipt(args, json),
        "renew" => cmd_grants_renew(args, &state_dir, json),
        // P9-02: offline, between two grant files — no broker is asked.
        "diff" => cmd_grants_diff(args, &state_dir, json),
        // P9-03: a run's report and the program's source; nothing is granted. With `--node`, filed with the broker.
        "propose" => cmd_grants_propose(args, &state_dir, json),
        // P9-03 step 3 (D-V2-125): the proposals, and their approval under the approver's node or their rejection.
        "proposals" => cmd_grants_proposals(args, &state_dir, json),
        "approve" => cmd_grants_approve(args, &state_dir, json),
        "reject" => cmd_grants_reject(args, &state_dir, json),
        // P9-03 step 4 (D-V2-126): the operator's standing delegation — a node — approves what it bounds.
        "auto-approve" => cmd_grants_auto_approve(args, &state_dir, json),
        other => {
            eprintln!(
                "error: unknown grants subcommand `{other}` (list | tree | inspect | revoke | delegate | certify | adopt | \
                 renew | receipt | pubkey | diff | propose | proposals | approve | reject | auto-approve)"
            );
            2
        }
    }
}

// ===================================================================================================
// RFC 0001 phase F3 — the federation verbs.
//
// The broker NEVER opens a network socket (RFC §1). These three commands read and write
// self-contained signed documents; carrying them across a link is the operator's existing
// business — a pass, a file drop, a store-and-forward queue. DeluluLang does not own the radio.
// ===================================================================================================

/// `--name value` or `--name=value` (both accepted, like the shared `parse_opts`). Shared by every
/// `grants` subcommand that parses its own flags.
fn flag_value(args: &[String], i: &mut usize, name: &str) -> Option<String> {
    let a = &args[*i];
    if let Some(v) = a.strip_prefix(name) {
        if let Some(v) = v.strip_prefix('=') {
            return Some(v.to_string());
        }
    }
    if a == name && *i + 1 < args.len() {
        *i += 1;
        return Some(args[*i].clone());
    }
    None
}

/// Resolve the grant signing-key path. The library never chooses a path (broker ruling 2); this is
/// the CLI's decision, alongside `~/.delulu/broker.key`.
fn grant_key_path(explicit: Option<&str>) -> Option<std::path::PathBuf> {
    match explicit {
        Some(p) => Some(std::path::PathBuf::from(p)),
        None => crate::brokerd::resolve_state_dir(None).map(|d| d.join("grant.key")),
    }
}

/// One grant a line — the `--within-file` format: blank lines and `#` comments skipped. A directory or an unreadable
/// file is the caller's error, in words (exit 2).
fn read_grant_lines(f: &str) -> Result<Vec<String>, i32> {
    if std::path::Path::new(f).is_dir() {
        eprintln!("error: `{f}` is a directory; a grant file holds one grant a line");
        return Err(2);
    }
    match std::fs::read_to_string(f) {
        Ok(text) => {
            Ok(text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect())
        }
        Err(e) => {
            eprintln!("error: {}", unreadable(&f, &e));
            Err(2)
        }
    }
}

/// `delulu grants diff OLD NEW [--json]` (P9-02, `V2_OPENSHELL_STUDY.md` §4.9): the categorical findings a change from
/// grant set OLD to grant set NEW introduces, each NEW line decided against OLD as `authority --within OLD` decides a
/// request (`within::diff`). No severity grade. Exit 1 when the change adds anything, 0 when it adds nothing, 2 on a
/// bad invocation. Two lease NODES (`g_…`) are diffed through the broker that holds them (`within::diff_nodes`) — a node's
/// authority is the broker's, budget included; a file beside a node is refused (two different domains).
fn cmd_grants_diff(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    if let Some(code) = refuse_unlisted_flags("grants diff", args, &["--json", "--state-dir"]) {
        return code;
    }
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let [old_f, new_f] = files.as_slice() else {
        eprintln!("error: `grants diff` takes two grant files: <old.grants> <new.grants>");
        return 2;
    };
    let is_node = |f: &str| f.starts_with("g_") && !std::path::Path::new(f).exists();
    match (is_node(old_f), is_node(new_f)) {
        (true, true) => return grants_diff_nodes(old_f, new_f, state_dir, json),
        (false, false) => {}
        _ => {
            eprintln!(
                "error: `grants diff` compares two grant files or two lease nodes — not a file with a node (a node carries a \
                 budget and no `console` flag; a grant file the reverse)"
            );
            return 2;
        }
    }
    let (old_lines, new_lines) = match (read_grant_lines(old_f), read_grant_lines(new_f)) {
        (Ok(o), Ok(n)) => (o, n),
        (Err(c), _) | (_, Err(c)) => return c,
    };
    let mut old = Grants::default();
    for g in &old_lines {
        if let Err(e) = old.add(g) {
            eprintln!("error: bad grant in OLD: {e}");
            return 2;
        }
    }
    let findings = match crate::within::diff(&old, &new_lines) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    let code = if findings.is_empty() { 0 } else { 1 };
    if json {
        let fj: Vec<Json> = findings
            .iter()
            .map(|f| json!({ "category": f.category, "dimension": f.dimension, "grant": f.grant, "detail": f.detail }))
            .collect();
        print_success_envelope(
            "grants",
            json!({ "subcommand": "diff", "old": old_lines, "new": new_lines, "adds": !findings.is_empty(), "findings": fj }),
        );
    } else if findings.is_empty() {
        println!("no finding: every grant in `{new_f}` is within `{old_f}` — the change adds nothing");
    } else {
        println!("{} finding(s) — what the change from `{old_f}` to `{new_f}` adds:", findings.len());
        for f in &findings {
            println!("  {:<23} {}", f.category, delulu_diag::terminal_line(&f.grant));
            println!("  {:<23} {}", "", delulu_diag::terminal_line(&f.detail));
        }
    }
    code
}

/// `delulu grants propose REPORT [--json]` (P9-03, `V2_OPENSHELL_STUDY.md` §4.10, `V2_P9_DESIGN.md`): the narrowest grant for the
/// call a refused run was refused at. The report (`run --report-out`) carries the refusal's code and the call's span (D-V2-121,
/// D-V2-122); the program is read as it is now, and the proposal is that call's static requirement as `authority --grants`
/// names it (`within::propose`) — never a grant line the runtime or the program worded. It proposes; it grants and stores
/// nothing. Exit 0 with a proposal, 1 when there is none to make (said why), 2 on a bad invocation or a file that is not a run
/// report.
fn cmd_grants_propose(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    if let Some(code) = refuse_unlisted_flags("grants propose", args, &["--json", "--node", "--state-dir"]) {
        return code;
    }
    // `--node g_ID` (D-V2-125): the node the refused run held — the proposal is filed with the broker as its request.
    let (mut files, mut node): (Vec<&String>, Option<String>) = (Vec::new(), None);
    let mut i = 0;
    while i < args.len() {
        if let Some(v) = flag_value(args, &mut i, "--node") {
            node = Some(v);
        } else if flag_value(args, &mut i, "--state-dir").is_some() || args[i].starts_with("--") {
        } else {
            files.push(&args[i]);
        }
        i += 1;
    }
    if node.as_deref().is_some_and(|n| n.is_empty() || n.starts_with("--")) || args.last().is_some_and(|a| a == "--node") {
        eprintln!("error: `--node` names the lease node the refused run held (g_…)");
        return 2;
    }
    let [report_f] = files.as_slice() else {
        eprintln!("error: `grants propose` takes one run report: <report.json> (`delulu run … --report-out <report.json>`)");
        return 2;
    };
    if std::path::Path::new(report_f.as_str()).is_dir() {
        eprintln!("error: `{report_f}` is a directory; `grants propose` reads one run report");
        return 2;
    }
    let report: Json = match std::fs::read_to_string(report_f.as_str()) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("error: `{report_f}` is not a run report — it is not JSON ({e})");
                return 2;
            }
        },
        Err(e) => {
            eprintln!("error: {}", unreadable(report_f, &e));
            return 2;
        }
    };
    if report["command"] != "run" {
        eprintln!(
            "error: `{report_f}` is not a run report — its `command` is not `run` (`delulu run … --report-out FILE` writes one)"
        );
        return 2;
    }
    // Every answer, a proposal or none, has one shape: what was refused, where, and what is proposed or why nothing is —
    // and, with `--node`, whether it was filed with the broker (D-V2-125). A broker's refusal to file is its diagnostic.
    let answer = |refusal: Json, program: Option<&str>, call: Option<String>, lines: &[String], reason: &str| -> i32 {
        let proposes = !lines.is_empty();
        let filed = match node.as_deref().filter(|_| proposes) {
            None => Filing::NotAsked,
            Some(n) => match file_proposal(n, lines, program, call.as_deref(), &refusal, state_dir, json) {
                Ok(f) => f,
                Err(code) => return code,
            },
        };
        let filed_json = match &filed {
            Filing::Filed { id, deduped } => json!({ "id": id, "node": node, "deduped": deduped }),
            _ => Json::Null,
        };
        if json {
            print_success_envelope(
                "grants",
                json!({
                    "subcommand": "propose",
                    "report": report_f,
                    "program": program,
                    "refusal": refusal,
                    "call": call,
                    "proposes": proposes,
                    "proposal": lines,
                    "reason": reason,
                    "filed": filed_json,
                    "not_filed": match &filed { Filing::NotFiled(why) => json!(why), _ => Json::Null },
                }),
            );
        } else if proposes {
            println!("proposal — {}:", delulu_diag::terminal_line(reason));
            for l in lines {
                println!("  --grant {}", delulu_diag::terminal_line(l));
            }
            match &filed {
                Filing::NotAsked => println!(
                    "It grants nothing: approving it is a delegation under the approver's own node, effective on the next run."
                ),
                Filing::Filed { id, deduped } => {
                    println!(
                        "{} `{id}` with the broker — nothing is granted until it is answered: `delulu grants approve {id} \
                         --parent <the approver's node>` (a new lease for the re-run) or `delulu grants reject {id} --reason \"..\"`",
                        if *deduped { "already filed as" } else { "filed as" }
                    );
                }
                Filing::NotFiled(why) => println!("NOT filed: {}", delulu_diag::terminal_line(why)),
            }
        } else {
            println!("no proposal: {}", delulu_diag::terminal_line(reason));
        }
        if proposes && !matches!(filed, Filing::NotFiled(_)) {
            0
        } else {
            1
        }
    };
    let d = &report["diagnostics"][0];
    // A19 (the agent test campaign, D-V2-188): a request the egress client refused for a special-use address is refused
    // with no diagnostic — the program is handed `Err` and may go on — and the report says so in `egress`. A grant answers
    // it (`net.special=`, which a node carries since RW 4.86), so it is proposed like a refused call's requirement.
    if d["code"].as_str().is_none() {
        let refused = report["egress"]["records"].as_array().and_then(|rs| {
            rs.iter().find(|r| r["delivered"] == false && r["reason"] == "special-use").and_then(|r| {
                let url = r["url"].as_str()?;
                delulu_runtime::egress::parse_target(url).ok().map(|t| (url.to_string(), t.host, r["explain"].clone()))
            })
        });
        if let Some((url, host, explain)) = refused {
            let lines = match special_use_asks(node.as_deref(), &host, state_dir, json) {
                Ok(l) => l,
                Err(code) => return code,
            };
            let refusal = json!({ "code": "special-use", "message": explain, "url": url, "at": Json::Null });
            let reason = format!(
                "the request to `{url}` was refused because `{host}` is a special-use address, which only a `net.special=` grant \
                 reaches"
            );
            return answer(refusal, None, None, &lines, &reason);
        }
    }
    let Some(code) = d["code"].as_str() else {
        return answer(Json::Null, None, None, &[], "the report records no refusal — the run was not refused at a call");
    };
    let refusal = |at: Json| json!({ "code": code, "message": d["message"], "at": at });
    if code != "DL0703" {
        return answer(
            refusal(Json::Null),
            None,
            None,
            &[],
            &format!("the run was refused `{code}`, which a grant does not answer — a proposal answers a missing grant (DL0703)"),
        );
    }
    let span = &d["spans"][0];
    let (Some(file), Some(start), Some(end)) =
        (span["file"].as_str(), span["start"]["byte"].as_u64(), span["end"]["byte"].as_u64())
    else {
        return answer(
            refusal(Json::Null),
            None,
            None,
            &[],
            "the report does not place the refusal at a call, so no call's requirement can be read",
        );
    };
    // A package's run names its calls in the flattened text it executed (`run_cmd::flattened_name`): the call is found, and its
    // requirement read, there (routine run 21).
    let package =
        file.strip_suffix(" (flattened for execution)").filter(|d| std::path::Path::new(d).join("delulu.toml").is_file());
    let (map, id, src) = match package {
        Some(dir) => match crate::run_cmd::flattened_package(dir) {
            Some(flat) => {
                let mut map = SourceMap::new();
                let id = map.add_file(file.to_string(), flat.clone());
                (map, id, flat)
            }
            None => {
                return answer(
                    refusal(Json::Null),
                    Some(file),
                    None,
                    &[],
                    "the package does not check, or would not run, as it is now",
                )
            }
        },
        None => match load(file) {
            Ok(x) => x,
            Err(c) => return c,
        },
    };
    // The report is input: its offsets are checked against the program as it is now before anything reads them.
    let changed =
        "the program changed since the run (or the report was edited): no capability-minting call is at the refused call's place";
    let (start, end) = (start as usize, end as usize);
    if start > end || !src.is_char_boundary(start) || !src.is_char_boundary(end) {
        return answer(refusal(Json::Null), Some(file), None, &[], changed);
    }
    let (line, column) = map.position(id, start as u32);
    let at = json!({ "line": line, "column": column });
    let checked = check_source(id, &src);
    if errors(&checked.diagnostics) > 0 {
        return answer(
            refusal(at),
            Some(file),
            None,
            &[],
            "the program does not check as it is now, so its requirements cannot be read",
        );
    }
    // A package's flattened text is the program the run executed; a proposal filters the requirements by the call's own kind
    // and literals, so a manifest's scopes — lines no call of the source writes — never change it.
    let (_, opts) = parse_opts(&[]);
    let authority = source_authority_report(file, &map, &checked, manifest_scopes(file), &manifest_python_allowlist(file), &opts);
    let walk = requested_scopes(&[&checked.module]);
    let (reqs, _) = requirements(&authority, &walk);
    let call = Some(src[start..end].to_string());
    match crate::within::propose(&reqs, &walk.sites, delulu_diag::Span::new(id, start as u32, end as u32)) {
        crate::within::Proposal::Lines(lines) => answer(
            refusal(at),
            Some(file),
            call,
            &lines,
            &format!("the narrowest grant for the refused call ({code} at {file}:{line}:{column}) — that call's own requirement, read from the source"),
        ),
        crate::within::Proposal::Nothing(why) if why.is_empty() => answer(refusal(at), Some(file), None, &[], changed),
        crate::within::Proposal::Nothing(why) => answer(refusal(at), Some(file), call, &[], &why),
    }
}

/// What became of a proposal `grants propose --node` was asked to file (D-V2-125).
enum Filing {
    NotAsked,
    Filed { id: String, deduped: bool },
    NotFiled(String),
}

/// A19 (D-V2-188): what a special-use egress refusal asks for — `net.special=` for each `net` entry the run's node grants
/// for that host, read from the broker (the entries the program's capability was minted within, now with the reach), or
/// the host alone where no node is named or the node names none for it.
fn special_use_asks(node: Option<&str>, host: &str, state_dir: &std::path::Path, json: bool) -> Result<Vec<String>, i32> {
    let mut lines = Vec::new();
    if let Some(n) = node {
        match grants_rpc(state_dir, crate::broker_ipc::ReqBody::Inspect { node: n.to_string() }, json)? {
            crate::broker_ipc::Response::Inspected { node: info } => {
                for e in info.net.iter().filter(|e| delulu_broker::netscope::host_of(e) == host) {
                    lines.push(format!("net.special={e}"));
                }
            }
            other => {
                eprintln!("error: unexpected inspect response for `{n}`: {other:?}");
                return Err(2);
            }
        }
    }
    if lines.is_empty() {
        lines.push(format!("net.special={host}"));
    }
    Ok(lines)
}

/// File `lines` with the broker as `node`'s proposal (P9-03 step 3, D-V2-125): each line is converted as a lease's grant is
/// (`authority_spec_from_grants`), and one with no form in a node — a sensor, a compute device, a plugin, a special-use
/// reach — is not filed, said, since an approval could not carry it. The claim (program, call, place, code) is data.
fn file_proposal(
    node: &str,
    lines: &[String],
    program: Option<&str>,
    call: Option<&str>,
    refusal: &Json,
    state_dir: &std::path::Path,
    json: bool,
) -> Result<Filing, i32> {
    let mut grants = Grants::default();
    for line in lines {
        let mut one = Grants::default();
        let carried = one.add(line).is_ok() && {
            let s = authority_spec_from_grants(&one, "");
            !(s.effects.is_empty()
                && s.fs_read.is_empty()
                && s.fs_write.is_empty()
                && s.net.is_empty()
                && s.secrets.is_empty()
                && s.foreign_c.is_empty()
                && s.foreign_python.is_empty()
                && s.device.is_empty())
        };
        if !carried {
            return Ok(Filing::NotFiled(format!(
                "`{line}` has no form in a lease node (a node carries no sensor, compute or plugin reach), so \
                 an approval could not carry it — the operator grants it on the run itself, `--grant {line}`"
            )));
        }
        let _ = grants.add(line);
    }
    let at = match (refusal["at"]["line"].as_u64(), refusal["at"]["column"].as_u64()) {
        (Some(l), Some(c)) => format!("{}:{l}:{c}", program.unwrap_or("")),
        _ => String::new(),
    };
    let body = crate::broker_ipc::ReqBody::Propose {
        node: node.to_string(),
        asks: authority_spec_from_grants(&grants, program.unwrap_or("")),
        program: program.unwrap_or("").to_string(),
        call: call.unwrap_or("").to_string(),
        at,
        code: refusal["code"].as_str().unwrap_or("").to_string(),
    };
    match grants_rpc(state_dir, body, json)? {
        crate::broker_ipc::Response::Proposed { id, deduped } => Ok(Filing::Filed { id, deduped }),
        other => {
            eprintln!("error: unexpected propose response: {other:?}");
            Err(2)
        }
    }
}

/// `delulu grants proposals [--json]` (P9-03 step 3, D-V2-125): every proposal the broker holds, pending and decided — what
/// each asks for, the proposer's own account of its refusal (data), and its answer: the approved node, or the reason.
fn cmd_grants_proposals(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    if let Some(code) = refuse_unlisted_flags("grants proposals", args, &["--json", "--state-dir"]) {
        return code;
    }
    let proposals = match grants_rpc(state_dir, crate::broker_ipc::ReqBody::Proposals, json) {
        Ok(crate::broker_ipc::Response::ProposalList { proposals }) => proposals,
        Ok(other) => {
            eprintln!("error: unexpected proposals response: {other:?}");
            return 2;
        }
        Err(code) => return code,
    };
    if json {
        let items: Vec<Json> = proposals
            .iter()
            .map(|p| {
                json!({
                    "id": p.id, "node": p.node, "status": p.status,
                    "asks": serde_json::to_value(&p.asks).expect("a spec serializes"),
                    "program": p.program, "call": p.call, "at": p.at, "code": p.code,
                    "created_millis": p.created_millis,
                    "approved": p.approved_node.as_ref().map(|n| json!({ "node": n, "under": p.under })),
                    "reason": p.reason,
                    "mints": p.mints.as_ref().map(|m| serde_json::to_value(m).expect("a spec serializes")),
                })
            })
            .collect();
        print_success_envelope("grants", json!({ "subcommand": "proposals", "count": items.len(), "proposals": items }));
    } else if proposals.is_empty() {
        println!("(no proposals)");
    } else {
        use delulu_diag::terminal_line;
        for p in &proposals {
            let asks = crate::brokerd::spec_to_authority(&p.asks).render_compact();
            println!(
                "{}  {}  for `{}`  asks {}",
                terminal_line(&p.id),
                terminal_line(&p.status),
                terminal_line(&p.node),
                terminal_line(&asks)
            );
            if !p.call.is_empty() {
                println!(
                    "    the proposer says: {} at {} ({})",
                    terminal_line(&p.call),
                    terminal_line(&p.at),
                    terminal_line(&p.code)
                );
            }
            if let Some(m) = &p.mints {
                let mints = crate::brokerd::spec_to_authority(m).render_compact();
                println!("    an approval mints: {}", terminal_line(&mints));
            }
            if let Some(n) = &p.approved_node {
                println!("    approved: `{}` under `{}`", terminal_line(n), terminal_line(p.under.as_deref().unwrap_or("")));
            }
            if let Some(r) = &p.reason {
                println!("    rejected: {}", terminal_line(r));
            }
        }
    }
    0
}

/// `delulu grants auto-approve --parent g_ID [--ttl 1h] [--json]` (P9-03 step 4, D-V2-126): the operator's standing
/// delegation is a NODE. Every pending proposal is offered to the broker for approval under it, as `grants approve` would
/// offer it — so the tree's own `⊑` decides, against the node, what each one would mint — and each one refused stays
/// pending, with its code and what `grants diff` finds its mint adds beyond the node. It takes no owner code, neither as a
/// flag nor from `DELULU_GUARD_OWNER`: guarded authority is approved by a person, one proposal at a time. Exit 0 when nothing
/// is left pending, 1 when something is, 2 on a bad invocation.
fn cmd_grants_auto_approve(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    use crate::broker_ipc::{ReqBody, Response};
    if args.iter().any(|a| a == "--owner" || a.starts_with("--owner=")) {
        eprintln!(
            "error: `grants auto-approve` takes no owner code: guarded authority is approved by a person, one proposal at a \
             time — `delulu grants approve pp_ID --parent g_ID --owner CODE`"
        );
        return 2;
    }
    if let Some(code) = refuse_unlisted_flags("grants auto-approve", args, &["--json", "--state-dir", "--parent", "--ttl"]) {
        return code;
    }
    let (mut parent, mut ttl) = (None, None);
    let mut i = 0;
    while i < args.len() {
        if let Some(v) = flag_value(args, &mut i, "--parent") {
            parent = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--ttl") {
            ttl = Some(v);
        }
        i += 1;
    }
    let Some(parent) = parent else {
        eprintln!("error: `grants auto-approve` takes the standing node it approves under: --parent g_ID");
        return 2;
    };
    let ttl_millis = match &ttl {
        None => None,
        Some(s) => match parse_ttl_millis(s) {
            Some(d) => Some(now_millis() + d),
            None => {
                eprintln!("error: bad --ttl `{s}` (use e.g. 500ms, 90s, 30m, 1h, 2d)");
                return 2;
            }
        },
    };
    // The standing node's authority, for what each refused proposal adds beyond it — the broker decides; this explains.
    let bound = match grants_rpc(state_dir, ReqBody::Inspect { node: parent.clone() }, json) {
        Ok(Response::Inspected { node }) => crate::brokerd::spec_to_authority(&node.authority_spec()),
        Ok(other) => {
            eprintln!("error: unexpected inspect response: {other:?}");
            return 2;
        }
        Err(code) => return code,
    };
    let proposals = match grants_rpc(state_dir, ReqBody::Proposals, json) {
        Ok(Response::ProposalList { proposals }) => proposals,
        Ok(other) => {
            eprintln!("error: unexpected proposals response: {other:?}");
            return 2;
        }
        Err(code) => return code,
    };
    let (mut approved, mut pending): (Vec<Json>, Vec<Json>) = (Vec::new(), Vec::new());
    for p in proposals.iter().filter(|p| p.status == "pending") {
        let body = ReqBody::ProposalApprove { id: p.id.clone(), under: parent.clone(), owner: None, ttl_millis };
        let findings = || -> Vec<Json> {
            p.mints
                .as_ref()
                .map(|m| crate::within::diff_nodes(&bound, &crate::brokerd::spec_to_authority(m)))
                .unwrap_or_default()
                .iter()
                .map(|f| json!({ "category": f.category, "dimension": f.dimension, "grant": f.grant, "detail": f.detail }))
                .collect()
        };
        match crate::brokerd::request(state_dir, body) {
            Ok(Response::Delegated { node, token }) => approved.push(json!({ "proposal": p.id, "node": node, "token": token })),
            Ok(Response::Error { code, message, .. }) => {
                pending.push(json!({ "proposal": p.id, "code": code, "message": message, "findings": findings() }))
            }
            Ok(other) => {
                eprintln!("error: unexpected approve response: {other:?}");
                return 2;
            }
            Err(e) => {
                let d = Diagnostic::error("DL1401", format!("broker unreachable: {}", broker_unreachable_detail(&e)));
                print_diagnostics("grants", &[d], &SourceMap::new(), None, json);
                return 1;
            }
        }
    }
    if json {
        print_success_envelope(
            "grants",
            json!({ "subcommand": "auto-approve", "parent": parent, "approved": approved, "pending": pending }),
        );
    } else {
        use delulu_diag::terminal_line;
        for a in &approved {
            let (id, node) = (a["proposal"].as_str().unwrap_or(""), a["node"].as_str().unwrap_or(""));
            ok_line!("ok: approved `{}` — delegated `{}` ⊑ `{}`", terminal_line(id), terminal_line(node), terminal_line(&parent));
            println!("{}", a["token"].as_str().unwrap_or(""));
        }
        for p in &pending {
            let (id, code) = (p["proposal"].as_str().unwrap_or(""), p["code"].as_str().unwrap_or(""));
            println!("pending: `{}` — {code}: {}", terminal_line(id), terminal_line(p["message"].as_str().unwrap_or("")));
            for f in p["findings"].as_array().into_iter().flatten() {
                println!("  {:<23} {}", f["category"].as_str().unwrap_or(""), terminal_line(f["grant"].as_str().unwrap_or("")));
            }
        }
        if approved.is_empty() && pending.is_empty() {
            println!("(no pending proposals)");
        }
    }
    i32::from(!pending.is_empty())
}

/// The one positional of a proposal verb — its id — beside its value flags.
fn proposal_id(args: &[String], value_flags: &[&str]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if value_flags.contains(&a) {
            i += 2;
            continue;
        }
        if !a.starts_with("--") {
            return Some(a.to_string());
        }
        i += 1;
    }
    None
}

/// `delulu grants approve pp_ID --parent g_ID [--ttl 1h] [--owner CODE] [--json]` (P9-03 step 3, D-V2-125): a delegation,
/// under the approver's own node, of the proposer's authority joined with what it asked — `⊑` and the Guard's mint gate
/// bound it as they bound `grants delegate`. Prints the new node and a lease token: the program is re-run under it.
fn cmd_grants_approve(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    if let Some(code) = refuse_unlisted_flags("grants approve", args, &["--json", "--state-dir", "--parent", "--ttl", "--owner"])
    {
        return code;
    }
    let value_flags = ["--state-dir", "--parent", "--ttl", "--owner"];
    let (mut parent, mut ttl) = (None, None);
    let mut owner: Option<String> = std::env::var("DELULU_GUARD_OWNER").ok();
    let mut i = 0;
    while i < args.len() {
        if let Some(v) = flag_value(args, &mut i, "--parent") {
            parent = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--ttl") {
            ttl = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--owner") {
            owner = Some(v);
        }
        i += 1;
    }
    let (Some(id), Some(parent)) = (proposal_id(args, &value_flags), parent) else {
        eprintln!("error: `grants approve` takes a proposal id and the approver's own node: <pp_ID> --parent g_ID");
        return 2;
    };
    let ttl_millis = match &ttl {
        None => None,
        Some(s) => match parse_ttl_millis(s) {
            Some(d) => Some(now_millis() + d),
            None => {
                eprintln!("error: bad --ttl `{s}` (use e.g. 500ms, 90s, 30m, 1h, 2d)");
                return 2;
            }
        },
    };
    let body = crate::broker_ipc::ReqBody::ProposalApprove { id: id.clone(), under: parent.clone(), owner, ttl_millis };
    match grants_rpc(state_dir, body, json) {
        Ok(crate::broker_ipc::Response::Delegated { node, token }) => {
            if json {
                print_success_envelope(
                    "grants",
                    json!({ "subcommand": "approve", "proposal": id, "parent": parent, "node": node, "token": token, "ttl_millis": ttl_millis }),
                );
            } else {
                ok_line!("ok: approved `{id}` — delegated `{node}` ⊑ `{parent}`, single-redemption");
                eprintln!("hand the token to the agent; it re-runs with: delulu run <file> --lease <token>");
                println!("{token}");
            }
            0
        }
        Ok(other) => {
            eprintln!("error: unexpected approve response: {other:?}");
            2
        }
        Err(code) => code,
    }
}

/// `delulu grants reject pp_ID --reason ".." [--json]` (P9-03 step 3, D-V2-125): the proposal answered no, its reason kept
/// for the proposer to read in `grants proposals` — it may propose narrower.
fn cmd_grants_reject(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    if let Some(code) = refuse_unlisted_flags("grants reject", args, &["--json", "--state-dir", "--reason"]) {
        return code;
    }
    let mut reason = None;
    let mut i = 0;
    while i < args.len() {
        if let Some(v) = flag_value(args, &mut i, "--reason") {
            reason = Some(v);
        }
        i += 1;
    }
    let (Some(id), Some(reason)) = (proposal_id(args, &["--state-dir", "--reason"]), reason.filter(|r| !r.trim().is_empty()))
    else {
        eprintln!("error: `grants reject` takes a proposal id and a reason for its proposer: <pp_ID> --reason \"..\"");
        return 2;
    };
    let body = crate::broker_ipc::ReqBody::ProposalReject { id: id.clone(), reason: reason.clone() };
    match grants_rpc(state_dir, body, json) {
        Ok(crate::broker_ipc::Response::Ok) => {
            if json {
                print_success_envelope("grants", json!({ "subcommand": "reject", "proposal": id, "reason": reason }));
            } else {
                ok_line!("ok: rejected `{id}` — its proposer reads the reason in `delulu grants proposals`");
            }
            0
        }
        Ok(other) => {
            eprintln!("error: unexpected reject response: {other:?}");
            2
        }
        Err(code) => code,
    }
}

/// `grants diff g_OLD g_NEW`: each node's authority from the broker that holds it, compared by the lattice.
fn grants_diff_nodes(old_id: &str, new_id: &str, state_dir: &std::path::Path, json: bool) -> i32 {
    let mut auth = Vec::new();
    for id in [old_id, new_id] {
        let resp = match grants_rpc(state_dir, crate::broker_ipc::ReqBody::Inspect { node: id.to_string() }, json) {
            Ok(r) => r,
            Err(c) => return c,
        };
        let crate::broker_ipc::Response::Inspected { node: n } = resp else {
            eprintln!("error: unexpected inspect response for `{id}`: {resp:?}");
            return 2;
        };
        // The node's own conversion, which names every dimension — a struct literal ending `..Default::default()`
        // here dropped one silently the day it was added (P9-04 (d): `secret_to`).
        auth.push(crate::brokerd::spec_to_authority(&n.authority_spec()));
    }
    let findings = crate::within::diff_nodes(&auth[0], &auth[1]);
    let code = if findings.is_empty() { 0 } else { 1 };
    if json {
        let fj: Vec<Json> = findings
            .iter()
            .map(|f| json!({ "category": f.category, "dimension": f.dimension, "grant": f.grant, "detail": f.detail }))
            .collect();
        print_success_envelope(
            "grants",
            json!({ "subcommand": "diff", "old": old_id, "new": new_id, "adds": !findings.is_empty(), "findings": fj }),
        );
    } else if findings.is_empty() {
        println!("no finding: `{new_id}`'s authority is within `{old_id}`'s — the change adds nothing");
    } else {
        println!("{} finding(s) — what `{new_id}` holds beyond `{old_id}`:", findings.len());
        for f in &findings {
            println!("  {:<23} {}", f.category, delulu_diag::terminal_line(&f.grant));
            println!("  {:<23} {}", "", delulu_diag::terminal_line(&f.detail));
        }
    }
    code
}

/// `delulu grants pubkey [--key FILE]` — print the public identity of a signing key.
///
/// This is the value that goes in a peer's trust-anchor list and in a certificate's `subject`. It
/// is deliberately its own command: an operator should be able to answer "what am I trusting?"
/// without minting anything.
fn cmd_grants_pubkey(args: &[String], json: bool) -> i32 {
    let mut key: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        if let Some(v) = flag_value(args, &mut i, "--key") {
            key = Some(v);
        }
        i += 1;
    }
    let Some(path) = grant_key_path(key.as_deref()) else {
        eprintln!("error: cannot resolve the key path (no HOME/USERPROFILE) — pass --key FILE");
        return 2;
    };
    let seed = match delulu_broker::load_or_create_key(&path) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("error: cannot load or create the grant key at {}: {e}", path.display());
            return 2;
        }
    };
    let hex = crate::cert_crypto::public_key_hex(&seed);
    if json {
        print_success_envelope("grants pubkey", serde_json::json!({ "pubkey": hex }));
    } else {
        println!("{hex}");
    }
    0
}

/// B1 (D-V2-187, D-V2-188): the note `grants delegate` and `grants certify` print for a `--net` entry whose host is a
/// special-use address or name. Plain `--net` gives a node no special-use reach, as plain `--grant net=` gives a run none
/// (D-NE-28): a run under it has its uses decided by the custody and the Guard, and the egress client then refuses the
/// connect. Such a node is made — it still drives every decision before the connect — and the operator is told so, and
/// given the spelling that reaches the host, here rather than at the first refused connect.
fn special_use_net_note(entry: &str, what: &str) -> Option<String> {
    let host = delulu_broker::netscope::host_of(entry);
    let class = delulu_runtime::netclass::special_use_class(host)?;
    Some(format!(
        "note: `{host}` (`--net {entry}`) is a special-use address ({class}), and plain `--net` gives {what} no \
         special-use reach, so a run under it is refused when it connects there (`special-use`). To reach it, name it \
         with `--net-special {entry}`, as a run is granted one with `--grant net.special={entry}`"
    ))
}

/// `--secret NAME` as `grants delegate` and `grants certify` read it: a grant NAMES a secret the broker holds and never
/// carries its value. `NAME=VALUE` was accepted once and stored as a name no program could ever mint (agent pass 2).
fn secret_name_flag(v: &str, who: &str) -> Result<(), String> {
    match v.split_once('=') {
        None => Ok(()),
        Some((name, _)) => Err(format!(
            "error: `--secret {v}`: {who} names a secret the broker already holds — `--secret {name}`. Store its value \
             first with `delulu secrets set {name} VALUE`."
        )),
    }
}

/// `--secret-to NAME@HOST[:PORT]` as `grants delegate` and `grants certify` read it (P9-04 (d), D-V2-133): each audience
/// member is read by the egress client's own parser (`parse_audience` — the spelling a request's origin is compared in at
/// send time) and kept in its canonical form, so the broker's exact-set `⊑` compares one spelling. A pair for a secret
/// `secrets` does not name would grant reach to nothing: refused in words, never dropped.
fn secret_audiences(secrets: &[String], pairs: &[String], who: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let Some((name, member)) = pair.split_once('@').filter(|(n, _)| !n.is_empty()) else {
            return Err(format!(
                "error: bad --secret-to `{pair}`: write NAME@HOST[:PORT] — the secret's name, then one origin it may be sent to"
            ));
        };
        if !secrets.iter().any(|s| s == name) {
            return Err(format!(
                "error: `--secret-to {pair}` names the secret `{name}`, which {who} does not — add `--secret {name}` (an \
                 audience is where a delegated secret may go)"
            ));
        }
        match delulu_runtime::egress::parse_audience(member) {
            Ok(a) => out.push(format!("{name}@{a}")),
            Err(e) => return Err(format!("error: bad --secret-to `{pair}`: {e}")),
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// `delulu grants certify --subject HEX --effects E,.. [--fs-read ABS].. [--fs-write ABS].. [--net H].. [--secret N]..
/// [--secret-to N@HOST[:PORT]].. [--declassify N].. [--foreign-c L].. [--foreign-python P].. [--device D]..
/// [--budget mem=N,cpu=S] --ttl 1h [--key F] [--parent-cert F] [--out F]`
///
/// Mint one grant certificate. **Offline by design** — no daemon, no tree, no network. The ground
/// segment can run this on an air-gapped machine and hand the result to a spacecraft over whatever
/// link exists.
///
/// It writes every dimension `grants delegate` can (CERT-SECRET-1, 2026-10-24): under strict anchored roots a root enters
/// only by adopting a certificate (DL1421), so a dimension `certify` could not write was one no lease on that broker could
/// ever hold — a broker-held secret among them.
fn cmd_grants_certify(args: &[String], json: bool) -> i32 {
    let mut effects: Vec<String> = Vec::new();
    let (mut fs_read, mut fs_write, mut net) = (Vec::new(), Vec::new(), Vec::new());
    let mut net_special: Vec<String> = Vec::new();
    let (mut secrets, mut secret_to, mut declassify) = (Vec::new(), Vec::new(), Vec::new());
    let (mut foreign_c, mut foreign_python) = (Vec::new(), Vec::new());
    let mut budget: Option<String> = None;
    let mut device: Vec<String> = Vec::new();
    let (mut subject, mut ttl, mut key, mut parent_cert, mut out) = (None, None, None, None, None);
    // RFC 0001 F4: how long the holder may run WITHOUT a contact receipt. Absent = the
    // certificate's own window is the only bound.
    let mut uplink_ttl: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--json" {
            // handled by the caller
        } else if let Some(v) = flag_value(args, &mut i, "--effects") {
            effects.extend(v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
        } else if let Some(v) = flag_value(args, &mut i, "--device") {
            device.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--fs-read") {
            fs_read.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--fs-write") {
            fs_write.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--net") {
            // P9-05 (b), D-V2-139: one grammar for every `net` entry — none stored that no check can read.
            if let Err(why) = delulu_broker::netscope::check_entry(&v) {
                eprintln!("error: `--net {v}` is refused: {why}");
                return 2;
            }
            if let Some(note) = special_use_net_note(&v, "this certificate") {
                eprintln!("{note}");
            }
            net.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--net-special") {
            // RW 4.86 (D-V2-188): `net.special=`'s reach for a certificate's root — the host in `net` too, as the run's
            // grant puts it in both.
            if let Err(why) = delulu_broker::netscope::check_entry(&v) {
                eprintln!("error: `--net-special {v}` is refused: {why}");
                return 2;
            }
            net.push(v.clone());
            net_special.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--secret") {
            if let Err(why) = secret_name_flag(&v, "a certificate") {
                eprintln!("{why}");
                return 2;
            }
            secrets.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--secret-to") {
            secret_to.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--declassify") {
            declassify.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--foreign-c") {
            foreign_c.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--foreign-python") {
            foreign_python.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--budget") {
            if budget.replace(v).is_some() {
                eprintln!("error: `--budget` is given twice; a certificate has one budget");
                return 2;
            }
        } else if let Some(v) = flag_value(args, &mut i, "--subject") {
            subject = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--ttl") {
            ttl = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--uplink-ttl") {
            uplink_ttl = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--key") {
            key = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--parent-cert") {
            parent_cert = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--out") {
            out = Some(v);
        } else {
            eprintln!("error: unknown `grants certify` argument `{a}`");
            return 2;
        }
        i += 1;
    }
    let Some(subject) = subject else {
        eprintln!(
            "error: `grants certify` needs --subject HEX (the holder's public key; get it with \
             `delulu grants pubkey` on that machine)"
        );
        return 2;
    };
    let Some(ttl_str) = ttl else {
        eprintln!(
            "error: `grants certify` needs --ttl (e.g. 20m for a contact window). A certificate \
             with no expiry cannot be revoked across a partition, and expiry is the ONLY bound that \
             survives one"
        );
        return 2;
    };
    let Some(ttl_ms) = parse_ttl_millis(&ttl_str) else {
        eprintln!("error: bad --ttl `{ttl_str}` (use e.g. 500ms, 90s, 30m, 1h, 2d)");
        return 2;
    };
    for e in &effects {
        if Effect::core_from_name(e).is_none() {
            eprintln!("error: unknown effect `{e}`");
            return 2;
        }
    }
    // Canonicalize device envelopes through the broker's parser, reporting its message verbatim —
    // the same discipline `grants delegate --device` uses.
    let mut device_canon = Vec::with_capacity(device.len());
    for d in &device {
        match delulu_broker::device_scope::parse(d) {
            Ok(p) => device_canon.push(p),
            Err(e) => {
                eprintln!("error: bad --device `{d}`: {e}");
                return 2;
            }
        }
    }
    let Some(path) = grant_key_path(key.as_deref()) else {
        eprintln!("error: cannot resolve the key path (no HOME/USERPROFILE) — pass --key FILE");
        return 2;
    };
    let seed = match delulu_broker::load_or_create_key(&path) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("error: cannot load or create the grant key at {}: {e}", path.display());
            return 2;
        }
    };
    // Chain onto a parent certificate, or anchor. When chaining, the parent is READ AND VERIFIED
    // structurally here so an operator finds out now — not on the vehicle — that they signed with
    // the wrong key or asked for more than they hold.
    let (parent_link, parent_authority) = match &parent_cert {
        None => (delulu_broker::cert::ANCHOR.to_string(), None),
        Some(f) => {
            let text = match std::fs::read_to_string(f) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("error: cannot read --parent-cert {f}: {e}");
                    return 2;
                }
            };
            match delulu_broker::cert::parse(&text) {
                Ok(p) => {
                    let me = crate::cert_crypto::public_key_hex(&seed);
                    if p.subject != me {
                        eprintln!(
                            "error: --parent-cert was delegated to `{}`, but this key is `{me}`. \
                             Only the holder may delegate onward, so the vehicle would refuse this \
                             chain (DL1415). Sign with the key the parent names as its subject.",
                            p.subject
                        );
                        return 2;
                    }
                    (p.fingerprint(), Some(p.authority))
                }
                Err(d) => {
                    eprintln!("error: --parent-cert does not parse: {}", d.to_diagnostic().message);
                    return 2;
                }
            }
        }
    };
    let uplink_ttl_ms = match &uplink_ttl {
        None => None,
        Some(s) => match parse_ttl_millis(s) {
            Some(d) => Some(d as u64),
            None => {
                eprintln!("error: bad --uplink-ttl `{s}` (use e.g. 500ms, 90s, 30m, 1h, 2d)");
                return 2;
            }
        },
    };
    // **Campaign finding CERT-SCOPE-REL-1.** A filesystem scope in a certificate is compared against
    // the paths the HOLDER resolves at use time, and every other surface resolves those to ABSOLUTE
    // (`prim::granted_root` joins the working directory). A relative scope therefore describes a
    // location only the ISSUER's working directory could name — which the holder does not share and
    // the issuer cannot know — so it matches nothing.
    //
    // It failed silently and late, which is the worst combination for a credential that travels: the
    // certificate signed, adopted cleanly, appeared correct in `grants list`, and then every
    // delegation from it was refused `DL0802` with an intersection that had quietly dropped the path
    // dimension. Refused here for the same reason the attenuation check above is: a certificate is
    // the thing that goes out of contact, so its mistakes must surface at MINT time, not on the
    // vehicle. (The same "one path, two spellings" class as GUARD-SPELL-1 — a security decision made
    // on an unresolved path.)
    for (flag, paths) in [("--fs-read", &fs_read), ("--fs-write", &fs_write)] {
        for p in paths.iter() {
            if !std::path::Path::new(p).is_absolute() {
                eprintln!(
                    "error: `{flag} {p}` is a relative path. A certificate's filesystem scope is \
                     matched against the path the HOLDER resolves at use time, which is absolute — a \
                     relative scope names a location only this machine's working directory could \
                     mean, so the credential would adopt cleanly and then refuse every delegation \
                     (DL0802). Use an absolute path, e.g. `{flag} {}`.",
                    delulu_runtime::prim::granted_root(p).display()
                );
                return 2;
            }
        }
    }
    let secret_to = match secret_audiences(&secrets, &secret_to, "this certificate") {
        Ok(v) => v,
        Err(why) => {
            eprintln!("{why}");
            return 2;
        }
    };
    let budget = match budget.as_deref().map(delulu_broker::BudgetScope::parse) {
        None => None,
        Some(Ok(b)) => Some(b),
        Some(Err(e)) => {
            eprintln!("error: bad --budget: {e}\n  form: mem=BYTES,cpu=SECONDS (both named, both above zero)");
            return 2;
        }
    };
    let now = now_millis();
    let authority = delulu_broker::Authority::new(
        effects.iter().filter_map(|e| Effect::core_from_name(e)),
        delulu_broker::Scopes {
            fs_read: fs_read.into_iter().collect(),
            fs_write: fs_write.into_iter().collect(),
            net: net.into_iter().collect(),
            secrets: secrets.into_iter().collect(),
            secret_to: secret_to.into_iter().collect(),
            declassify: declassify.into_iter().collect(),
            foreign_c: foreign_c.into_iter().collect(),
            foreign_python: foreign_python.into_iter().collect(),
            device: device_canon.into_iter().map(|d| (d.device.clone(), d)).collect(),
            budget,
            net_special: net_special.into_iter().collect(),
        },
    );
    // Catch a widening at MINT time rather than letting the holder discover it at use time. The
    // vehicle would refuse it anyway (DL1416) — but by then it is out of contact.
    if let Some(pa) = &parent_authority {
        if let Err(intersection) = delulu_broker::attenuation_check(&authority, pa) {
            eprintln!(
                "error: this certificate asks for more than --parent-cert holds, so the vehicle \
                 would refuse the chain (DL1416).\n  requested: {}\n  most it can carry: {}",
                authority.render_compact(),
                intersection.render_compact()
            );
            return 2;
        }
    }
    let mut c = delulu_broker::cert::Certificate {
        alg: crate::cert_crypto::ALG_ED25519.to_string(),
        issuer: crate::cert_crypto::public_key_hex(&seed),
        subject,
        parent: parent_link,
        not_before: now,
        not_after: now + ttl_ms,
        nonce: crate::cert_crypto::fresh_nonce(),
        uplink_ttl_ms,
        authority,
        sig: Vec::new(),
    };
    c.sig = crate::cert_crypto::sign(&seed, &c.signing_bytes());
    let wire = c.to_wire();
    if let Some(f) = &out {
        if let Err(e) = std::fs::write(f, &wire) {
            eprintln!("error: cannot write {f}: {e}");
            return 2;
        }
    }
    if json {
        let report = serde_json::json!({
            "command": "grants certify",
            "schema": 1,
            "issuer": c.issuer,
            "subject": c.subject,
            "fingerprint": c.fingerprint(),
            "not_after": c.not_after,
            "certificate": wire,
        });
        print_success_envelope("grants certify", report);
    } else if out.is_some() {
        eprintln!("wrote {} ({} bytes)", out.as_deref().unwrap_or(""), wire.len());
        eprintln!("fingerprint: {}", c.fingerprint());
        eprintln!("expires:     {}", delulu_broker::render_ts_utc(c.not_after));
    } else {
        print!("{wire}");
    }
    0
}

/// `delulu grants receipt --for FINGERPRINT --ttl 1h [--key F] [--out F]`
///
/// RFC 0001 F4 — the ground mints a **contact receipt**: proof it was in contact, and nothing more.
/// It grants no authority; it only lets an already-adopted credential keep running for another
/// uplink term. Offline, like `certify`.
fn cmd_grants_receipt(args: &[String], json: bool) -> i32 {
    let (mut for_fp, mut ttl, mut key, mut out) = (None, None, None, None);
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--json" {
        } else if let Some(v) = flag_value(args, &mut i, "--for") {
            for_fp = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--ttl") {
            ttl = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--key") {
            key = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--out") {
            out = Some(v);
        } else {
            eprintln!("error: unknown `grants receipt` argument `{a}`");
            return 2;
        }
        i += 1;
    }
    let Some(for_fp) = for_fp else {
        eprintln!(
            "error: `grants receipt` needs --for FINGERPRINT (the certificate being renewed; \
             `grants certify --json` prints it, and `grants adopt` echoes it)"
        );
        return 2;
    };
    let Some(ttl_str) = ttl else {
        eprintln!("error: `grants receipt` needs --ttl (how long until the next contact is due)");
        return 2;
    };
    let Some(ttl_ms) = parse_ttl_millis(&ttl_str) else {
        eprintln!("error: bad --ttl `{ttl_str}` (use e.g. 500ms, 90s, 30m, 1h, 2d)");
        return 2;
    };
    let Some(path) = grant_key_path(key.as_deref()) else {
        eprintln!("error: cannot resolve the key path (no HOME/USERPROFILE) — pass --key FILE");
        return 2;
    };
    let seed = match delulu_broker::load_or_create_key(&path) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("error: cannot load or create the grant key at {}: {e}", path.display());
            return 2;
        }
    };
    let mut r = delulu_broker::cert::Receipt {
        alg: crate::cert_crypto::ALG_ED25519.to_string(),
        issuer: crate::cert_crypto::public_key_hex(&seed),
        certificate: for_fp,
        not_after: now_millis() + ttl_ms,
        nonce: crate::cert_crypto::fresh_nonce(),
        sig: Vec::new(),
    };
    r.sig = crate::cert_crypto::sign(&seed, &r.signing_bytes());
    let wire = r.to_wire();
    if let Some(f) = &out {
        if let Err(e) = std::fs::write(f, &wire) {
            eprintln!("error: cannot write {f}: {e}");
            return 2;
        }
    }
    if json {
        let report = serde_json::json!({
            "command": "grants receipt", "schema": 1,
            "issuer": r.issuer, "certificate": r.certificate,
            "not_after": r.not_after, "receipt": wire,
        });
        print_success_envelope("grants receipt", report);
    } else if out.is_some() {
        eprintln!("wrote {} — next contact due by {}", out.as_deref().unwrap_or(""), delulu_broker::render_ts_utc(r.not_after));
    } else {
        print!("{wire}");
    }
    0
}

/// `delulu grants renew <receipt-file> [--anchor HEX]... [--anchors-file F]`
///
/// The vehicle applies a contact receipt. Extension is **monotone**: a receipt can push the uplink
/// lease forward and can never pull it back, so replaying a stale one is a harmless no-op rather
/// than a way to strip a vehicle of authority. Shortening is `grants revoke`'s job.
fn cmd_grants_renew(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    let mut file: Option<String> = None;
    let mut anchors: Vec<String> = Vec::new();
    let mut anchors_file: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--json" {
        } else if let Some(_v) = flag_value(args, &mut i, "--state-dir") {
        } else if let Some(v) = flag_value(args, &mut i, "--anchor") {
            anchors.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--anchors-file") {
            anchors_file = Some(v);
        } else if a.starts_with("--") {
            eprintln!("error: unknown `grants renew` argument `{a}`");
            return 2;
        } else {
            file = Some(a.to_string());
        }
        i += 1;
    }
    let Some(file) = file else {
        eprintln!("error: `grants renew` needs a receipt file");
        return 2;
    };
    let anchors_path = anchors_file.map(std::path::PathBuf::from).unwrap_or_else(|| state_dir.join("anchors"));
    if let Ok(text) = std::fs::read_to_string(&anchors_path) {
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if !line.is_empty() {
                anchors.push(line.to_string());
            }
        }
    }
    if anchors.is_empty() {
        eprintln!(
            "error: no trust anchors — a receipt must be signed by a key you configured.\n  \
             Pass --anchor <hex>, or list one key per line in {}",
            anchors_path.display()
        );
        return 2;
    }
    let receipt = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: {}", crate::cli::unreadable(&file, &e));
            return 2;
        }
    };
    match grants_rpc(state_dir, crate::broker_ipc::ReqBody::Renew { receipt, anchors }, json) {
        Ok(crate::broker_ipc::Response::Renewed { node, ttl_millis }) => {
            if json {
                let report = serde_json::json!({
                    "command": "grants renew", "schema": 1, "node": node, "ttl_millis": ttl_millis,
                });
                print_success_envelope("grants renew", report);
            } else {
                println!("{node}");
                eprintln!("uplink lease now runs to {}", delulu_broker::render_ts_utc(ttl_millis));
            }
            0
        }
        Ok(other) => {
            eprintln!("error: unexpected renew response: {other:?}");
            2
        }
        Err(code) => code,
    }
}

/// `delulu grants adopt <cert-file>... [--anchor HEX]... [--anchors-file F]`
///
/// The vehicle side: verify a chain and adopt it as a LOCAL ROOT. After this the on-vehicle broker
/// is a real broker — `Actuate` round-trips to it locally at full speed, `grants revoke` reaches
/// it, and no link sits in the command path.
fn cmd_grants_adopt(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    let mut files: Vec<String> = Vec::new();
    let mut anchors: Vec<String> = Vec::new();
    let mut anchors_file: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--json" {
        } else if let Some(_v) = flag_value(args, &mut i, "--state-dir") {
        } else if let Some(v) = flag_value(args, &mut i, "--anchor") {
            anchors.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--anchors-file") {
            anchors_file = Some(v);
        } else if a.starts_with("--") {
            eprintln!("error: unknown `grants adopt` argument `{a}`");
            return 2;
        } else {
            files.push(a.to_string());
        }
        i += 1;
    }
    if files.is_empty() {
        eprintln!(
            "error: `grants adopt` needs at least one certificate file, root-most FIRST \
             (delulu grants adopt ground.dlcert vehicle.dlcert --anchor <hex>)"
        );
        return 2;
    }
    // Anchors may also live in a file, one hex key per line, `#` comments allowed. The default is
    // `<state-dir>/anchors`; an absent file is NOT an error but an EMPTY anchor set, which trusts
    // nothing — the fail-closed reading.
    let anchors_path = anchors_file.map(std::path::PathBuf::from).unwrap_or_else(|| state_dir.join("anchors"));
    if let Ok(text) = std::fs::read_to_string(&anchors_path) {
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if !line.is_empty() {
                anchors.push(line.to_string());
            }
        }
    }
    if anchors.is_empty() {
        eprintln!(
            "error: no trust anchors. A chain must be rooted in a key you configured — an unknown \
             issuer is refused, never assumed trustworthy for being well-formed.\n  \
             Pass --anchor <hex>, or list one key per line in {}",
            anchors_path.display()
        );
        return 2;
    }
    let mut chain = Vec::with_capacity(files.len());
    for f in &files {
        match std::fs::read_to_string(f) {
            Ok(t) => chain.push(t),
            Err(e) => {
                eprintln!("error: {}", crate::cli::unreadable(&f, &e));
                return 2;
            }
        }
    }
    match grants_rpc(state_dir, crate::broker_ipc::ReqBody::Adopt { chain, anchors }, json) {
        Ok(crate::broker_ipc::Response::Adopted { node, fingerprint, ttl_millis }) => {
            if json {
                let report = serde_json::json!({
                    "command": "grants adopt",
                    "schema": 1,
                    "node": node,
                    "fingerprint": fingerprint,
                    "ttl_millis": ttl_millis,
                });
                print_success_envelope("grants adopt", report);
            } else {
                println!("{node}");
                eprintln!("adopted:  {fingerprint}");
                match ttl_millis {
                    Some(t) => eprintln!(
                        "expires:  {} (the shortest hop in the chain — and, across a partition, \
                         the ONLY bound left)",
                        delulu_broker::render_ts_utc(t)
                    ),
                    None => eprintln!("expires:  never"),
                }
            }
            0
        }
        Ok(other) => {
            eprintln!("error: unexpected adopt response: {other:?}");
            2
        }
        Err(code) => code,
    }
}

/// `delulu grants delegate` (spec §3.2): attenuate + mint a portable lease token, printed to
/// STDOUT so a script/orchestrator can capture it (`--json` for the structured form). With no
/// `--parent`, a root node holding exactly the requested authority is issued first — the typed
/// command line is the human action at the top of the tree (spec §3.1).
fn cmd_grants_delegate(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    use crate::broker_ipc::{AuthoritySpec, ReqBody, Response};

    let mut effects: Vec<String> = Vec::new();
    let (mut fs_read, mut fs_write, mut net) = (Vec::new(), Vec::new(), Vec::new());
    let (mut secrets, mut declassify) = (Vec::new(), Vec::new());
    let (mut foreign_c, mut foreign_python) = (Vec::new(), Vec::new());
    // RFC 0001 F1 (D12e): the dimension that lets a delegation say "you may fly this corridor only"
    // rather than merely "you may actuate".
    let mut device: Vec<String> = Vec::new();
    // PS-B-05: the resource budget the holder's runs are held to. Unnamed means "inherit the
    // parent's", never "unlimited" (the broker fills it in before the `⊑` check).
    let mut budget: Option<String> = None;
    // P9-04 (d), D-V2-133: where each delegated secret may be sent — `NAME@HOST[:PORT]`, canonicalized below.
    let mut secret_to: Vec<String> = Vec::new();
    let mut net_special: Vec<String> = Vec::new();
    let mut ttl: Option<String> = None;
    let mut parent: Option<String> = None;
    let mut multi = false;
    let mut holder_desc = "delegated lease".to_string();
    // The guard owner code (Stage 5 chunk 6): required to delegate GUARDED authority (declassify /
    // native code by default) — the principal signing off on handing a guarded slice to an agent.
    let mut owner: Option<String> = std::env::var("DELULU_GUARD_OWNER").ok();

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--multi" {
            multi = true;
        } else if a == "--json" {
            // handled by the caller
        } else if let Some(_v) = flag_value(args, &mut i, "--state-dir") {
            // handled by the caller
        } else if let Some(v) = flag_value(args, &mut i, "--effects") {
            effects.extend(v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
        } else if let Some(v) = flag_value(args, &mut i, "--fs-read") {
            fs_read.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--fs-write") {
            fs_write.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--net") {
            // P9-05 (b), D-V2-139: one grammar for every `net` entry — none stored that no check can read.
            if let Err(why) = delulu_broker::netscope::check_entry(&v) {
                eprintln!("error: `--net {v}` is refused: {why}");
                return 2;
            }
            if let Some(note) = special_use_net_note(&v, "this delegation") {
                eprintln!("{note}");
            }
            net.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--net-special") {
            // RW 4.86 (D-V2-188): the reach `--grant net.special=` gives a run, delegated — the host in `net` too.
            if let Err(why) = delulu_broker::netscope::check_entry(&v) {
                eprintln!("error: `--net-special {v}` is refused: {why}");
                return 2;
            }
            net.push(v.clone());
            net_special.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--secret") {
            if let Err(why) = secret_name_flag(&v, "a delegation") {
                eprintln!("{why}");
                return 2;
            }
            secrets.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--secret-to") {
            secret_to.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--declassify") {
            declassify.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--foreign-c") {
            foreign_c.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--foreign-python") {
            foreign_python.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--device") {
            device.push(v);
        } else if let Some(v) = flag_value(args, &mut i, "--budget") {
            if budget.replace(v).is_some() {
                eprintln!("error: `--budget` is given twice; a delegation has one budget");
                return 2;
            }
        } else if let Some(v) = flag_value(args, &mut i, "--ttl") {
            ttl = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--parent") {
            parent = Some(v);
        } else if let Some(v) = flag_value(args, &mut i, "--holder-desc") {
            holder_desc = v;
        } else if let Some(v) = flag_value(args, &mut i, "--owner") {
            owner = Some(v);
        } else {
            eprintln!("error: unknown `grants delegate` argument `{a}`");
            return 2;
        }
        i += 1;
    }

    // A typo'd effect name must not silently vanish (it would delegate LESS than asked — safe but
    // baffling). Validate up front.
    for e in &effects {
        if Effect::core_from_name(e).is_none() {
            eprintln!("error: unknown effect `{e}` (core effects: {})", delulu_check::check::CORE_EFFECT_NAMES.join(", "));
            return 2;
        }
    }
    // A malformed device envelope must not silently vanish either, and for a device the stakes are
    // higher than a typo'd effect: a dropped envelope is a bound nobody enforces. Parse each one
    // here, report the parser's own message, and re-render from the parsed value so what reaches
    // the broker is byte-canonical regardless of how the human ordered the dimensions.
    let device = {
        let mut out = Vec::with_capacity(device.len());
        for d in &device {
            match delulu_broker::device_scope::parse(d) {
                Ok(parsed) => out.push(parsed.to_grant_string()),
                Err(e) => {
                    eprintln!(
                        "error: bad --device `{d}`: {e}\n  \
                         form: DEVICE:dim=lo..hi[,...][,rate_hz=N],heartbeat_ms=N,ttl_ms=N,fail=hold|coast|safe-park"
                    );
                    return 2;
                }
            }
        }
        out.sort();
        out
    };
    // The budget is parsed here for the same reason as the envelope above: a spelling the broker
    // could not read would become the smallest budget there is (`spec_to_authority`), which is safe
    // and baffling. Say so now, and send the canonical form.
    let budget = match budget.as_deref().map(delulu_broker::BudgetScope::parse) {
        None => None,
        Some(Ok(b)) => Some(b.to_grant_string()),
        Some(Err(e)) => {
            eprintln!("error: bad --budget: {e}\n  form: mem=BYTES,cpu=SECONDS (both named, both above zero)");
            return 2;
        }
    };
    // P9-04 (d): each audience member is read by the egress client's own parser (`parse_audience` — the spelling a
    // request's origin is compared in at send time) and sent in its canonical form, so the broker's exact-set `⊑`
    // compares one spelling. A pair for a secret this delegation does not name would grant reach to nothing: refused
    // in words here, and dropped by the broker's canonicalization if it ever arrived.
    let secret_to = match secret_audiences(&secrets, &secret_to, "this delegation") {
        Ok(v) => v,
        Err(why) => {
            eprintln!("{why}");
            return 2;
        }
    };
    // fs scope paths are absolutized + lexically normalized against THIS command's cwd — the same
    // frame `--grant fs.*` uses (see `authority_spec_from_grants`: "the SAME absolute, lexically-
    // normalized strings the embedded RootVal carries") — so the broker's path lattice sees exactly
    // what an agent's runtime will resolve its file arguments against. Consequence for holders:
    // mint the delegation from the directory the paths are relative to.
    //
    // GUARD-ALIAS-1: and then resolved on disk (`broker_path`), because that is how a use reaches the
    // broker now — a lease minted as `…/RUNNER~1/…` or through a symlinked directory would otherwise
    // refuse every use of what it grants.
    let norm = |v: Vec<String>| -> Vec<String> { v.into_iter().map(|p| broker_path(&p)).collect() };
    let fs_read = norm(fs_read);
    let fs_write = norm(fs_write);
    let ttl_millis = match &ttl {
        None => None,
        Some(s) => match parse_ttl_millis(s) {
            Some(d) => Some(now_millis() + d),
            None => {
                eprintln!("error: bad --ttl `{s}` (use e.g. 500ms, 90s, 30m, 1h, 2d)");
                return 2;
            }
        },
    };

    let parent = match parent {
        Some(p) => p,
        None => {
            // No parent named: issue a root holding EXACTLY the requested authority (nothing
            // wider), then delegate under it.
            //
            // This comment used to end "root issuance stays a human action — this typed command
            // line — never a programmatic path (Constitution §5.16 law 4)". **DISC-1 falsified that
            // sentence against this very code**: nothing here checks for a human. This auto-root is
            // one of the paths a headless same-uid caller reaches, which is why the boundary now
            // lives at the broker (`Broker::issue_root`, `DL1421` under strict mode) rather than in
            // a claim about who is typing. See `ROOT_ISSUANCE_TRUST_BOUNDARY.md`.
            let root_spec = AuthoritySpec {
                effects: effects.clone(),
                fs_read: fs_read.clone(),
                fs_write: fs_write.clone(),
                net: net.clone(),
                secrets: secrets.clone(),
                declassify: declassify.clone(),
                foreign_c: foreign_c.clone(),
                foreign_python: foreign_python.clone(),
                device: device.clone(),
                budget: budget.clone(),
                secret_to: secret_to.clone(),
                net_special: net_special.clone(),
                // Provenance honesty (DISC-1): this root is minted by whatever process invoked the
                // CLI — the broker cannot verify a human typed it, so it must not be recorded as
                // `human`. `holder` is DATA (never switched on, KIND_IS_DATA); this only affects what
                // the audit trail and `grants list` claim about who created the root.
                holder_kind: "process".to_string(),
                holder_desc: "grants delegate auto-root (origin unverified — DISC-1)".to_string(),
                ttl_millis: None,
            };
            match grants_rpc(state_dir, ReqBody::Issue(root_spec), json) {
                Ok(Response::Issued { node }) => node,
                Ok(other) => {
                    eprintln!("error: unexpected issue response: {other:?}");
                    return 2;
                }
                Err(code) => return code,
            }
        }
    };

    let child_spec = AuthoritySpec {
        effects,
        fs_read,
        fs_write,
        net,
        secrets,
        declassify,
        foreign_c,
        foreign_python,
        device,
        budget,
        secret_to,
        net_special,
        holder_kind: "delegate".to_string(),
        holder_desc,
        ttl_millis,
    };
    match grants_rpc(state_dir, ReqBody::Delegate { parent: parent.clone(), authority: child_spec, multi, owner }, json) {
        Ok(Response::Delegated { node, token }) => {
            if json {
                print_success_envelope(
                    "grants",
                    json!({
                        "subcommand": "delegate",
                        "parent": parent, "node": node, "token": token,
                        "multi": multi, "ttl_millis": ttl_millis,
                    }),
                );
            } else {
                ok_line!(
                    "ok: delegated `{node}` ⊑ `{parent}`{}{}",
                    match ttl_millis {
                        Some(t) => format!(", expires {}", delulu_broker::render_ts_utc(t)),
                        None => String::new(),
                    },
                    if multi { ", multi-redemption" } else { ", single-redemption" }
                );
                eprintln!("hand the token to the agent; it runs with: delulu run <file> --lease <token>");
                println!("{token}");
            }
            0
        }
        Ok(other) => {
            eprintln!("error: unexpected delegate response: {other:?}");
            2
        }
        Err(code) => code,
    }
}

// ----- guard (Stage 5 chunk 6: the Guard CLI surface, addendum §3.1) -----------------------------
//
// Read verbs (`status`, `policy show`) need no owner code — awareness must be free (addendum §2.2).
// Admin verbs (`policy set|unset`) carry the owner code via `--owner <code>` or DELULU_GUARD_OWNER;
// a missing/wrong code is DL1414. Every verb fails closed (invariant 27): a daemon-down verb is
// DL1401 with the exact start command.

/// Resolve the guard owner code: `--owner <code>` (or `--owner=code`), else DELULU_GUARD_OWNER.
fn guard_owner(args: &[String]) -> Option<String> {
    args.iter()
        .position(|a| a == "--owner")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .or_else(|| args.iter().find_map(|a| a.strip_prefix("--owner=").map(str::to_string)))
        .or_else(|| std::env::var("DELULU_GUARD_OWNER").ok())
}

/// One daemon round-trip for a `guard` verb (fail closed, invariant 27; command label `guard`).
fn guard_rpc(
    state_dir: &std::path::Path,
    body: crate::broker_ipc::ReqBody,
    json: bool,
) -> Result<crate::broker_ipc::Response, i32> {
    let map = SourceMap::new();
    match crate::brokerd::request(state_dir, body) {
        Ok(crate::broker_ipc::Response::Error { code, message, .. }) => {
            let d = Diagnostic::error(crate::broker_client::static_code(&code), message);
            print_diagnostics("guard", &[d], &map, None, json);
            Err(1)
        }
        Ok(resp) => Ok(resp),
        Err(e) => {
            let detail = broker_unreachable_detail(&e);
            let d = Diagnostic::error(
                "DL1401",
                format!(
                    "broker unreachable: {detail} — {} (fail closed, invariant 27: `guard` verbs never fall back to local \
                     state)",
                    broker_unreachable_advice(&detail)
                ),
            );
            print_diagnostics("guard", &[d], &map, None, json);
            Err(1)
        }
    }
}

fn cmd_guard(rest: &[String]) -> i32 {
    let Some(sub) = rest.first().map(String::as_str) else {
        eprintln!(
            "error: `guard` needs a subcommand: status | policy [show | set <class:pattern> <tier> | \
             unset <class:pattern>]  [--owner CODE] [--json]"
        );
        return 2;
    };
    let args = &rest[1..];
    let json = args.iter().any(|a| a == "--json");
    let state_flag = args
        .iter()
        .position(|a| a == "--state-dir")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .or_else(|| args.iter().find_map(|a| a.strip_prefix("--state-dir=").map(str::to_string)));
    let Some(state_dir) = crate::brokerd::resolve_state_dir(state_flag.as_deref()) else {
        eprintln!("error: cannot resolve the broker state directory (no HOME/USERPROFILE) — pass --state-dir DIR");
        return 2;
    };

    match sub {
        "status" => {
            let resp = match guard_rpc(&state_dir, crate::broker_ipc::ReqBody::GuardStatus, json) {
                Ok(r) => r,
                Err(c) => return c,
            };
            print_guard_status(&resp, "status", json)
        }
        "policy" => cmd_guard_policy(args, &state_dir, json),
        "bypass" => cmd_guard_bypass(args, &state_dir, json),
        "request" => cmd_guard_request(args, &state_dir, json),
        "pending" => cmd_guard_pending(&state_dir, json),
        "approve" => cmd_guard_approve(args, &state_dir, json),
        "deny" => cmd_guard_deny(args, &state_dir, json),
        "permits" => cmd_guard_permits(args, &state_dir, json),
        other => {
            eprintln!(
                "error: unknown guard subcommand `{other}` (status | policy | bypass | request | \
                 pending | approve | deny | permits)"
            );
            2
        }
    }
}

/// `guard bypass on|off --owner <code>` (addendum §2.6): the runtime toggle. Enabling ALWAYS prints
/// the banner (spec-fixed exact text) — the principal must see what they just turned off.
fn cmd_guard_bypass(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    use crate::broker_ipc::ReqBody;
    let (positional, _uses, _vals) = guard_parse(args);
    let on = match positional.as_deref() {
        Some("on") => true,
        Some("off") => false,
        _ => {
            eprintln!("error: `guard bypass` needs `on` or `off` (plus --owner CODE)");
            return 2;
        }
    };
    let owner = guard_owner(args);
    match guard_rpc(state_dir, ReqBody::GuardBypass { owner, on }, json) {
        Ok(_) => {
            if on {
                // The banner is mandatory on every enable (addendum §2.6) — stderr, so `--json`
                // stdout stays machine-clean (the dcg robot-mode convention, §2.7). Painted in the
                // strongest error style (Palette `guard_banner` role) when color is on.
                eprintln!("{}", palette_stderr().paint(Role::GuardBanner, delulu_diag::GUARD_BYPASS_BANNER));
            }
            if json {
                print_success_envelope("guard", json!({ "subcommand": "bypass", "bypass": on }));
            } else if on {
                ok_line!("ok: guard bypass ENABLED");
            } else {
                ok_line!("ok: guard bypass disabled — guarded rules enforce again");
            }
            0
        }
        Err(c) => c,
    }
}

/// The one-line guard status a `run --lease` prints before user output (addendum §2.7, criterion 8).
/// `BYPASSED` shows prominently; the `on` form lists the guarded/sealed rules and names the request
/// command, so an agent knows the escalation path BEFORE it hits DL1410.
pub(crate) fn lease_guard_status_line(bypass: bool, poisoned: bool, rules: &[crate::broker_ipc::GuardRuleWire]) -> String {
    if bypass {
        return "guard: BYPASSED by the principal — guarded uses will proceed and be audited".to_string();
    }
    // Each rule with its tier: a `sealed` rule listed under "guarded" told the holder a request
    // could lift it, which is exactly what sealed means it cannot (found 2026-09-27).
    let guarded: Vec<String> =
        rules.iter().filter(|r| r.tier != "warn").map(|r| format!("{}:{} ({})", r.class, r.pattern, r.tier)).collect();
    let poisoned = if poisoned { " [policy store unreadable — fail closed]" } else { "" };
    if guarded.is_empty() {
        format!("guard: on — no guarded/sealed classes{poisoned}")
    } else {
        format!("guard: on — guarded: {}{poisoned} — to request access: delulu guard request", guarded.join(", "))
    }
}

/// A repeatable `--use class:pattern` collector + the first bare positional (node / request / permit
/// id). `--owner`/`--use`/`--why`/`--ttl`/`--uses`/`--comment`/`--state-dir` take a value.
fn guard_parse(args: &[String]) -> (Option<String>, Vec<String>, std::collections::HashMap<String, String>) {
    let value_flags = ["--owner", "--why", "--ttl", "--uses", "--comment", "--state-dir"];
    let mut positional = None;
    let mut uses: Vec<String> = Vec::new();
    let mut vals = std::collections::HashMap::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--use" {
            if i + 1 < args.len() {
                uses.push(args[i + 1].clone());
                i += 1;
            }
        } else if let Some(rest) = a.strip_prefix("--use=") {
            uses.push(rest.to_string());
        } else if let Some(flag) = value_flags.iter().find(|f| a == **f) {
            if i + 1 < args.len() {
                vals.insert((*flag).to_string(), args[i + 1].clone());
                i += 1;
            }
        } else if let Some((flag, v)) = value_flags.iter().find_map(|f| a.strip_prefix(&format!("{f}=")).map(|v| (*f, v))) {
            vals.insert(flag.to_string(), v.to_string());
        } else if a == "--json" {
            // handled by the caller
        } else if !a.starts_with("--") && positional.is_none() {
            positional = Some(a.to_string());
        }
        i += 1;
    }
    (positional, uses, vals)
}

/// `guard request <node> --use <class:pattern>… --why "<text>"` (addendum §2.5). `--why` is REQUIRED
/// — the agent must explain why it needs the authority. No owner (awareness/escalation is free).
fn cmd_guard_request(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    use crate::broker_ipc::{ReqBody, Response};
    let (node, uses, vals) = guard_parse(args);
    let Some(node) = node else {
        eprintln!("error: `guard request` needs a node id (g_…)");
        return 2;
    };
    if uses.is_empty() {
        eprintln!("error: `guard request` needs at least one `--use <class:pattern>` (e.g. --use declassify:*)");
        return 2;
    }
    let Some(why) = vals.get("--why").cloned() else {
        eprintln!("error: `guard request` requires `--why \"<justification>\"` — explain why you need the authority");
        return 2;
    };
    // GUARD-ALIAS-1: a requested path in the spelling the use will arrive in.
    let uses: Vec<String> = uses
        .into_iter()
        .map(|u| match u.split_once(':') {
            Some((class, pattern)) => format!("{class}:{}", guard_pattern_for_broker(class, pattern)),
            None => u,
        })
        .collect();
    match guard_rpc(state_dir, ReqBody::GuardRequest { node, uses, why }, json) {
        Ok(Response::GuardRequested { id, deduped }) => {
            if json {
                print_success_envelope("guard", json!({ "subcommand": "request", "id": id, "deduped": deduped }));
            } else {
                if deduped {
                    ok_line!("ok: a matching request was already pending — id {id}");
                } else {
                    ok_line!("ok: guard request recorded — id {id}");
                }
                eprintln!("the principal decides with `delulu guard approve {id}` / `deny {id}`; retry your op once approved");
                println!("{id}");
            }
            0
        }
        Ok(other) => {
            eprintln!("error: unexpected guard request response: {other:?}");
            2
        }
        Err(c) => c,
    }
}

/// `guard pending` — list pending/decided requests WITH their justifications (addendum §2.5).
fn cmd_guard_pending(state_dir: &std::path::Path, json: bool) -> i32 {
    use crate::broker_ipc::{ReqBody, Response};
    let resp = match guard_rpc(state_dir, ReqBody::GuardPending, json) {
        Ok(r) => r,
        Err(c) => return c,
    };
    let Response::GuardPendingList { requests } = resp else {
        eprintln!("error: unexpected guard pending response: {resp:?}");
        return 2;
    };
    if json {
        let arr: Vec<Json> = requests
            .iter()
            .map(|r| json!({ "id": r.id, "node": r.node, "uses": r.uses, "why": r.why, "created_millis": r.created_millis, "status": r.status }))
            .collect();
        print_success_envelope("guard", json!({ "subcommand": "pending", "count": requests.len(), "requests": arr }));
    } else if requests.is_empty() {
        println!("(no guard requests)");
    } else {
        // AUDIT-TEXT-1: this list is what the owner decides on, and `why` is the requesting agent's own
        // text — raw, it could erase the real request's line and print another. One escaped line each.
        use delulu_diag::terminal_line;
        for r in &requests {
            println!(
                "{}  [{}]  {}  use=[{}]  why: {}",
                terminal_line(&r.id),
                terminal_line(&r.status),
                terminal_line(&r.node),
                terminal_line(&r.uses.join(",")),
                terminal_line(&r.why)
            );
        }
    }
    0
}

/// `guard approve <req-id> --owner <code> [--ttl <dur>] [--uses <n>] [--comment "<text>"]` (§2.5).
fn cmd_guard_approve(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    use crate::broker_ipc::{ReqBody, Response};
    let (id, _uses, vals) = guard_parse(args);
    let Some(id) = id else {
        eprintln!("error: `guard approve` needs a request id (gr_…)");
        return 2;
    };
    let ttl_millis = match vals.get("--ttl") {
        None => None,
        Some(s) => match parse_ttl_millis(s) {
            Some(d) => Some(d), // a permit TTL is a DURATION; the broker adds it to its own clock
            None => {
                eprintln!("error: bad --ttl `{s}` (use e.g. 5m, 15m, 1h)");
                return 2;
            }
        },
    };
    let uses_n: Option<u64> = match vals.get("--uses") {
        None => None,
        Some(s) => match s.parse() {
            Ok(n) => Some(n),
            Err(_) => {
                eprintln!("error: bad --uses `{s}` (a positive integer)");
                return 2;
            }
        },
    };
    let comment = vals.get("--comment").cloned();
    let owner = guard_owner(args);
    match guard_rpc(state_dir, ReqBody::GuardApprove { owner, id: id.clone(), ttl_millis, uses: uses_n, comment }, json) {
        Ok(Response::GuardApproved { permit_id }) => {
            if json {
                print_success_envelope("guard", json!({ "subcommand": "approve", "request": id, "permit": permit_id }));
            } else {
                ok_line!("ok: approved request {id} — minted permit {permit_id}");
                println!("{permit_id}");
            }
            0
        }
        Ok(other) => {
            eprintln!("error: unexpected guard approve response: {other:?}");
            2
        }
        Err(c) => c,
    }
}

/// `guard deny <req-id> --owner <code> --comment "<text>"` (addendum §2.5). `--comment` is REQUIRED —
/// the agent must learn WHY (the comment rides DL1412 verbatim on the retried use).
fn cmd_guard_deny(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    use crate::broker_ipc::ReqBody;
    let (id, _uses, vals) = guard_parse(args);
    let Some(id) = id else {
        eprintln!("error: `guard deny` needs a request id (gr_…)");
        return 2;
    };
    let Some(comment) = vals.get("--comment").cloned() else {
        eprintln!("error: `guard deny` requires `--comment \"<text>\"` — the agent must learn why it was denied");
        return 2;
    };
    let owner = guard_owner(args);
    match guard_rpc(state_dir, ReqBody::GuardDeny { owner, id: id.clone(), comment }, json) {
        Ok(_) => {
            if json {
                print_success_envelope("guard", json!({ "subcommand": "deny", "request": id }));
            } else {
                ok_line!("ok: denied request {id} (the agent's retry will carry your comment)");
            }
            0
        }
        Err(c) => c,
    }
}

/// `guard permits [list | revoke <id> --owner <code>]` (addendum §2.5).
fn cmd_guard_permits(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    use crate::broker_ipc::{ReqBody, Response};
    let (positional, _uses, _vals) = guard_parse(args);
    // `revoke <id>` when the first positional is `revoke`; else (`list`/empty) list the permits.
    if positional.as_deref() == Some("revoke") {
        // The permit id is the SECOND positional; guard_parse only keeps the first, so re-scan.
        let Some(id) = args.iter().filter(|a| !a.starts_with("--")).nth(1).cloned() else {
            eprintln!("error: `guard permits revoke` needs a permit id (gp_…)");
            return 2;
        };
        let owner = guard_owner(args);
        return match guard_rpc(state_dir, ReqBody::GuardPermitRevoke { owner, id: id.clone() }, json) {
            Ok(_) => {
                if json {
                    print_success_envelope("guard", json!({ "subcommand": "permits revoke", "permit": id }));
                } else {
                    ok_line!("ok: revoked permit {id}");
                }
                0
            }
            Err(c) => c,
        };
    }
    let resp = match guard_rpc(state_dir, ReqBody::GuardPermits, json) {
        Ok(r) => r,
        Err(c) => return c,
    };
    let Response::GuardPermitList { permits } = resp else {
        eprintln!("error: unexpected guard permits response: {resp:?}");
        return 2;
    };
    if json {
        let arr: Vec<Json> = permits
            .iter()
            .map(|p| json!({ "id": p.id, "node": p.node, "uses": p.uses, "remaining_uses": p.remaining_uses, "expires_millis": p.expires_millis }))
            .collect();
        print_success_envelope("guard", json!({ "subcommand": "permits", "count": permits.len(), "permits": arr }));
    } else if permits.is_empty() {
        println!("(no permits)");
    } else {
        for p in &permits {
            let uses = p.remaining_uses.map(|n| n.to_string()).unwrap_or_else(|| "unlimited".to_string());
            println!("{}  {}  use=[{}]  remaining={}", p.id, p.node, p.uses.join(","), uses);
        }
    }
    0
}

/// Render a `Response::GuardStatus` for `guard status` / `guard policy show`.
fn print_guard_status(resp: &crate::broker_ipc::Response, subcommand: &str, json: bool) -> i32 {
    let crate::broker_ipc::Response::GuardStatus { bypass, poisoned, rules, pending, permits } = resp else {
        eprintln!("error: unexpected guard status response: {resp:?}");
        return 2;
    };
    if json {
        let rules_json: Vec<Json> =
            rules.iter().map(|r| json!({ "class": r.class, "pattern": r.pattern, "tier": r.tier })).collect();
        print_success_envelope(
            "guard",
            json!({
                "subcommand": subcommand,
                "mode": if *bypass { "bypassed" } else { "on" },
                "bypass": bypass, "poisoned": poisoned,
                "rules": rules_json, "pending": pending, "permits": permits,
            }),
        );
    } else {
        let mode = if *bypass {
            "BYPASSED (--dangerously-bypass-guard) — guarded uses proceed and are audited".to_string()
        } else if *poisoned {
            "on [policy store unreadable — fail closed]".to_string()
        } else {
            "on".to_string()
        };
        println!("guard: {mode}");
        if rules.is_empty() {
            println!("rules: (none)");
        } else {
            println!("rules:");
            for r in rules {
                println!("  {}:{} \u{2192} {}", r.class, r.pattern, r.tier);
            }
        }
        println!("pending requests: {pending}   permits: {permits}");
    }
    0
}

fn cmd_guard_policy(args: &[String], state_dir: &std::path::Path, json: bool) -> i32 {
    use crate::broker_ipc::ReqBody;
    // Positionals after `policy`: the action, then its operands. `--owner`/`--state-dir` values skip.
    // `args` here is everything after `guard policy` — args[0] is the action (`show`/`set`/`unset`),
    // then its operands. Collect positionals (skipping flags + their values).
    let mut positionals: Vec<&String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--owner" | "--state-dir" => i += 1, // skip the flag value too
            s if s.starts_with("--") => {}
            _ => positionals.push(&args[i]),
        }
        i += 1;
    }
    let action = positionals.first().map(|s| s.as_str()).unwrap_or("show");
    match action {
        "show" => {
            let resp = match guard_rpc(state_dir, ReqBody::GuardPolicyShow, json) {
                Ok(r) => r,
                Err(c) => return c,
            };
            print_guard_status(&resp, "policy", json)
        }
        "set" => {
            let (Some(rule), Some(tier)) = (positionals.get(1), positionals.get(2)) else {
                eprintln!("error: `guard policy set` needs <class:pattern> <tier> (e.g. `guard policy set net:* guarded`)");
                return 2;
            };
            let Some((class, pattern)) = rule.split_once(':') else {
                eprintln!("error: a rule is `class:pattern` (e.g. `declassify:*`, `fs_write:./out`)");
                return 2;
            };
            let owner = guard_owner(args);
            // GUARD-ALIAS-1: a path rule is stored as the path it resolves to, the spelling a use
            // arrives in; the confirmation below shows what was stored.
            let pattern = guard_pattern_for_broker(class, pattern);
            let pattern = pattern.as_str();
            match guard_rpc(
                state_dir,
                ReqBody::GuardPolicySet { owner, class: class.to_string(), pattern: pattern.to_string(), tier: tier.to_string() },
                json,
            ) {
                Ok(_) => {
                    if json {
                        print_success_envelope(
                            "guard",
                            json!({ "subcommand": "policy set", "rule": format!("{class}:{pattern}"), "tier": tier, "takes_effect": delulu_diag::GUARD_POLICY_BOUND }),
                        );
                    } else {
                        ok_line!("ok: guard policy set `{class}:{pattern}` \u{2192} {tier}");
                        // The honest bound, stated at the point of a policy edit (criterion 11).
                        eprintln!("{}", delulu_diag::GUARD_POLICY_BOUND);
                    }
                    0
                }
                Err(c) => c,
            }
        }
        "unset" => {
            let Some(rule) = positionals.get(1) else {
                eprintln!("error: `guard policy unset` needs <class:pattern>");
                return 2;
            };
            let Some((class, pattern)) = rule.split_once(':') else {
                eprintln!("error: a rule is `class:pattern`");
                return 2;
            };
            let owner = guard_owner(args);
            let pattern = guard_pattern_for_broker(class, pattern);
            let pattern = pattern.as_str();
            match guard_rpc(
                state_dir,
                ReqBody::GuardPolicyUnset { owner, class: class.to_string(), pattern: pattern.to_string() },
                json,
            ) {
                Ok(_) => {
                    if json {
                        print_success_envelope(
                            "guard",
                            json!({ "subcommand": "policy unset", "rule": format!("{class}:{pattern}"), "takes_effect": delulu_diag::GUARD_POLICY_BOUND }),
                        );
                    } else {
                        ok_line!("ok: guard policy unset `{class}:{pattern}`");
                        eprintln!("{}", delulu_diag::GUARD_POLICY_BOUND);
                    }
                    0
                }
                Err(c) => c,
            }
        }
        other => {
            eprintln!("error: unknown `guard policy` action `{other}` (show | set | unset)");
            2
        }
    }
}

/// The default simulator seed. Named rather than inlined so a run without `--seed` is still a
/// reproducible run — an unseeded simulator that quietly picked a fresh seed each time would make
/// "deterministic under `--seed`" true and useless.
const DEFAULT_SIM_SEED: u64 = 0xDE1;

/// Resolve `--broker-profile` and, for a hardware profile, run the artifact-hash gate
/// (spec §5.4, invariant 48, DL1905) before anything executes.
///
/// The gate has three outcomes and the middle one is the whole reason it exists:
///   - no sign-off record at all → REFUSED. "I could not tell" is the skip branch, and the skip
///     branch says no. A gate that opens when it cannot find its evidence is not a gate.
///   - a sign-off for different bytes → DL1905, `requires_human: true`.
///   - a matching sign-off → the gate PASSES, and the run proceeds only if a driver was actually
///     named with `--adapter-cmd` (RFC 0001 dish 3, build-order D23). Without one it stops, because
///     a `hw:` run that commanded nothing while reporting success would be a lie.
///
/// Note the distinction D23 introduced and every surface must keep: this tree ships the **adapter
/// mechanism** — a subprocess line protocol — and **no driver for any real device**. So a `hw:` run
/// can now reach code outside DeluluLang, and still nothing physical moves unless an operator
/// supplies a driver that touches hardware.
pub(crate) fn resolve_device_profile(file: &str, opts: &Opts) -> Result<delulu_runtime::Profile, i32> {
    let Some(spec) = opts.broker_profile.as_deref() else {
        return Ok(delulu_runtime::Profile::Null);
    };
    if spec == "sim" {
        return Ok(delulu_runtime::Profile::Sim { seed: opts.seed.unwrap_or(DEFAULT_SIM_SEED) });
    }
    let Some(adapter) = spec.strip_prefix("hw:") else {
        eprintln!("error: unknown --broker-profile `{spec}` (sim | hw:<adapter>)");
        return Err(2);
    };
    if adapter.is_empty() {
        eprintln!("error: --broker-profile hw: needs an adapter name");
        return Err(2);
    }
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: cannot read `{file}` to check it against its sign-off: {e}");
            return Err(2);
        }
    };
    let actual = delulu_broker::content_hash(&bytes);
    let Some(approval_path) = opts.approved.as_deref() else {
        let d = Diagnostic::error(
            "DL1905",
            format!(
                "`--broker-profile hw:{adapter}` was requested for `{file}` with no sign-off \
                 record — pass `--approved <record>` naming the simulation that approved these \
                 exact bytes (`--broker-profile sim --signoff <record>`). This artifact hashes to \
                 {actual} [a human must approve hardware actuation for this artifact; see \
                 `delulu explain DL1905` and spec §5.4]"
            ),
        );
        print_diagnostics("run", &[d], &SourceMap::new(), None, opts.json);
        return Err(1);
    };
    let src = match std::fs::read_to_string(approval_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read the sign-off record `{approval_path}`: {e}");
            return Err(2);
        }
    };
    let approval = match delulu_runtime::Approval::parse(&src) {
        Ok(a) => a,
        Err(e) => {
            // An unreadable approval is not an absent approval — it is a damaged one, and the
            // answer to damage at a physical boundary is no.
            eprintln!("error: the sign-off record `{approval_path}` is not readable as an approval: {e}");
            return Err(2);
        }
    };
    if approval.hash != actual {
        let d = Diagnostic::error(
            "DL1905",
            format!(
                "`{file}` does not match its sign-off: the simulator approved {} but these bytes \
                 hash to {actual} — re-run the simulation and re-approve, or restore the approved \
                 artifact. The code that moved something in simulation is the only code this \
                 grant covers [a human must re-approve; see `delulu explain DL1905` and spec §5.4]",
                approval.hash
            ),
        );
        print_diagnostics("run", &[d], &SourceMap::new(), None, opts.json);
        return Err(1);
    }
    eprintln!("device sign-off: OK — `{file}` matches the artifact approved under `{}` ({})", approval.profile, approval.hash);
    // Gate passed. What may run now depends on whether a driver was actually supplied.
    //
    // RFC 0001 dish 3 attached the FIRST real adapter: an operator-supplied subprocess speaking a
    // line protocol (`delulu_runtime::adapter`). That is deliberately NOT the mechanism spec §5.4
    // anticipated — §5.4 describes Verified-class Stage-6 plugins with `require_signed: true`, and
    // none of those ships in-tree either. The difference is worth stating rather than blurring,
    // because the two buy different things:
    //
    //   * A signed Verified plugin would give SUPPLY-CHAIN assurance — you would know who wrote the
    //     driver, and the loader would refuse an unsigned one.
    //   * `--adapter-cmd` gives ISOLATION and reach — the driver is a separate process, so it
    //     cannot corrupt the runtime, and it can be any program on the machine (a serial bridge, a
    //     CAN gateway, a vendor SDK shim). It carries NO signature check whatever.
    //
    // So: DL1905 approves the ARTIFACT — the DeluluLang program's exact bytes — and says nothing
    // about the driver. The operator chooses the driver by typing this flag, and the operator is
    // inside the trust boundary (spec §10). What still holds regardless of the driver is the part
    // that matters for custody: the envelope is enforced host-side BEFORE any byte reaches it, so
    // a driver can refuse more and can never permit more. What the driver then does with a
    // permitted command is below the boundary, exactly as invariant 52 says the hardware safety
    // chain must be — it has to work with DeluluLang absent.
    if opts.adapter_cmd.is_none() && opts.adapter_dpx.is_none() {
        eprintln!(
            "error: `--broker-profile hw:{adapter}` needs a driver — pass `--adapter-cmd <command>` \
             naming the process that speaks the device protocol (CMD/READ over stdio; see \
             `delulu_runtime::adapter`), or `--adapter-dpx <file>` naming a signed Verified driver. No driver ships in-tree for any hardware, and none is \
             invented here: a `hw:` run that commanded nothing while reporting success would be a \
             lie. To exercise the program without hardware, use `--broker-profile sim`."
        );
        return Err(2);
    }
    Ok(delulu_runtime::Profile::Hw { adapter: adapter.to_string() })
}

/// Write the sim sign-off record (spec §5.4).
/// Written as the run report is (RW 6.87): never through a link, and lost with exit 1, since the program ran.
pub(crate) fn write_signoff(file: &str, path: &str, profile: &delulu_runtime::Profile) -> Result<(), i32> {
    sign_off(file, path, profile).map_err(|e| {
        eprintln!("error: the program ran, and whatever it did stands, but it is not signed off: {e}");
        1
    })
}

fn sign_off(file: &str, path: &str, profile: &delulu_runtime::Profile) -> Result<(), String> {
    // Only a simulator run can approve an artifact for hardware. A null-adapter run commanded
    // nothing and observed nothing; letting it sign would make the gate a formality.
    let profile_name = match profile {
        delulu_runtime::Profile::Sim { seed } => format!("sim:seed={seed}"),
        _ => {
            return Err(format!(
                "--signoff needs `--broker-profile sim`: an artifact is approved for hardware by \
                 having been exercised in simulation, and this run bound no simulator, so \
                 `{path}` was not written"
            ))
        }
    };
    let bytes = std::fs::read(file).map_err(|e| format!("cannot read `{file}` to sign it off: {e}"))?;
    let approval =
        delulu_runtime::Approval { artifact: file.to_string(), hash: delulu_broker::content_hash(&bytes), profile: profile_name };
    crate::run_cmd::write_nofollow(path, approval.to_json().as_bytes())
        .map_err(|e| format!("cannot write the sign-off record `{path}`: {e}"))?;
    eprintln!("device sign-off: wrote `{path}` for {} ({})", approval.artifact, approval.hash);
    Ok(())
}

pub(crate) fn build_root(grants: &Grants) -> RootVal {
    grants.build_root()
}

// ----- foreign grant flow + authority (Stage 4, spec §4.1/§6) --------------

/// One `foreign` block, extracted from the AST for the grant prompt and the authority report.
struct ForeignBlock {
    abi: String,
    lib: String,
    symbols: Vec<String>,
    span: delulu_diag::Span,
}

fn foreign_blocks_of(module: &delulu_syntax::ast::Module) -> Vec<ForeignBlock> {
    module
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Foreign(fd) => Some(ForeignBlock {
                abi: fd.abi.clone(),
                lib: fd.name.name.clone(),
                symbols: fd.fns.iter().map(|f| f.name.name.clone()).collect(),
                span: fd.span,
            }),
            _ => None,
        })
        .collect()
}

/// Deny-by-default grant flow for the foreign libs a program binds (spec §4.1 / criterion 4).
/// Returns `Err(exit_code)` when a bound lib exceeds the manifest ceiling or has no grant; on success
/// `grants.foreign_c` holds a binary path for every bound lib. An interactive human is prompted with
/// the full symbol list; agents, `--json`, `--no-prompt`, and non-terminals are never prompted (they
/// get DL1303 and refuse). Everything happens BEFORE `main` runs — never mid-run.
pub(crate) fn foreign_grant_preflight(
    checked: &Checked,
    manifest: &Option<delulu_runtime::Manifest>,
    grants: &mut Grants,
    opts: &Opts,
    map: &SourceMap,
) -> Result<(), i32> {
    use std::io::IsTerminal;

    let mut diags: Vec<Diagnostic> = Vec::new();

    // ----- C libs (spec §4.1) ----------------------------------------------
    let bound: BTreeSet<&String> = checked.result.foreign_binds.values().collect();
    let blocks = foreign_blocks_of(&checked.module);
    let symbols_of =
        |lib: &str| -> Vec<String> { blocks.iter().find(|b| b.lib == lib).map(|b| b.symbols.clone()).unwrap_or_default() };
    for lib in bound {
        // Manifest ceiling: a bound lib must be listed in `[authority] foreign.c` when a manifest
        // exists. Exceeding it is the program reaching for authority it never declared (DL1303).
        if let Some(m) = manifest {
            if !m.foreign_c.iter().any(|l| l == lib) {
                diags.push(Diagnostic::error(
                    "DL1303",
                    format!("program uses foreign lib `{lib}` not permitted by the authority manifest (`[authority] foreign.c`)"),
                ));
                continue;
            }
        }
        if grants.foreign_c.contains_key(lib) {
            continue;
        }
        let interactive = !opts.json && !opts.no_prompt && std::io::stdin().is_terminal();
        if interactive {
            if let Some(path) = prompt_foreign_grant(lib, &symbols_of(lib)) {
                grants.foreign_c.insert(lib.clone(), path);
                continue;
            }
        }
        diags.push(Diagnostic::error(
            "DL1303",
            format!("foreign lib `{lib}` was not granted — pass `--grant foreign.c={lib}:PATH` (the human chooses which binary)"),
        ));
    }

    // ----- embedded Python (spec §5.1) -------------------------------------
    // A program that reaches `root.python` needs a granted `foreign.python` allowlist. Deny-by-
    // default at the grant flow (DL1303), before `main` runs — never mid-run. The runtime allowlist
    // check at `py.import` (DL1305) is a second, per-import gate on top of this.
    if python_usage(&checked.module).is_some() {
        if let Some(m) = manifest {
            if m.foreign_python.is_empty() {
                diags.push(Diagnostic::error(
                    "DL1303",
                    "program uses embedded Python not permitted by the authority manifest (`[authority] foreign.python`)"
                        .to_string(),
                ));
            } else {
                // Granted patterns must not exceed the manifest's declared allowlist (attenuation).
                for p in &grants.foreign_python {
                    if !m.foreign_python.iter().any(|d| d == p) {
                        diags.push(Diagnostic::error(
                            "DL1303",
                            format!("python import pattern `{p}` exceeds the authority manifest (`[authority] foreign.python`)"),
                        ));
                    }
                }
            }
        }
        if grants.foreign_python.is_empty() {
            diags.push(Diagnostic::error(
                "DL1303",
                "embedded Python was not granted — pass `--grant foreign.python=numpy` (an import allowlist pattern; the human chooses which modules)".to_string(),
            ));
        }
    }

    if diags.is_empty() {
        Ok(())
    } else {
        print_diagnostics("run", &diags, map, None, opts.json);
        Err(1)
    }
}

/// Prompt an interactive human for a foreign lib's binary path, showing the FULL symbol list first
/// (spec §4.1). Returns `None` on an empty line (deny) or EOF. Uses stderr so `--json`/piped stdout
/// stays clean — though this is only ever reached for a real terminal.
fn prompt_foreign_grant(lib: &str, symbols: &[String]) -> Option<String> {
    use std::io::Write as _;
    eprintln!("foreign lib `{lib}` (abi \"c\") requests these symbols:");
    if symbols.is_empty() {
        eprintln!("    (no symbols declared)");
    } else {
        for s in symbols {
            eprintln!("    - {s}");
        }
    }
    eprint!("grant a binary path for `{lib}` (empty line to deny): ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).ok()? == 0 {
        return None;
    }
    let p = line.trim().to_string();
    if p.is_empty() {
        None
    } else {
        Some(p)
    }
}

/// Build the `foreign_calls` JSON array (spec §6) from a program's `foreign` blocks AND its embedded
/// Python use. `granted_path` is null: `delulu authority` is a static command with no grants, and the
/// path is a runtime human decision, not program data. `used_at` reports the declaration/use site at
/// declaration granularity, the same altitude `delulu why` reports at. The `python_allowlist` is the
/// manifest's declared `foreign.python` (empty when there is no manifest).
fn foreign_calls_json(module: &delulu_syntax::ast::Module, map: &SourceMap, python_allowlist: &[String]) -> Vec<Json> {
    let mut out: Vec<Json> = foreign_blocks_of(module)
        .into_iter()
        .map(|b| {
            let (line, _col) = map.position(b.span.file, b.span.start);
            json!({
                "abi": b.abi,
                "lib": b.lib,
                "symbols": b.symbols,
                "granted_path": Json::Null,
                "used_at": [ { "file": map.name(b.span.file), "line": line } ],
            })
        })
        .collect();
    // The embedded-Python entry (spec §6): `{abi:"python", allowlist, imports_seen, used_at}`. Present
    // only when the program actually reaches for Python (`root.python`), so a non-Python program's
    // report is unchanged. `imports_seen` is the statically-known set of `py.import("literal")` names.
    // Stage 10 (10h, spec §7.1): compute devices ride the SAME separator as C and Python, because
    // they are the same kind of thing — code outside the proof. DeluluLang bounds a kernel's
    // reachability, resources and provenance; it says nothing about what the kernel computes, and
    // the report puts that fact where a reader meets it rather than in a footnote.
    if let Some(usage) = compute_usage(module) {
        let (line, _col) = map.position(usage.used_at.file, usage.used_at.start);
        out.push(json!({
            "abi": "compute",
            "devices": usage.devices,
            "kernels": usage.kernels,
            "used_at": [ { "file": map.name(usage.used_at.file), "line": line } ],
        }));
    }
    if let Some(usage) = python_usage(module) {
        let (line, _col) = map.position(usage.used_at.file, usage.used_at.start);
        out.push(json!({
            "abi": "python",
            "allowlist": python_allowlist,
            "imports_seen": usage.imports_seen,
            "used_at": [ { "file": map.name(usage.used_at.file), "line": line } ],
        }));
    }
    out
}

/// A program's embedded-Python use, discovered by an AST walk: where `root.python` is first reached
/// (`used_at`) and the statically-known `py.import("literal")` module names (`imports_seen`).
struct PythonUsage {
    used_at: delulu_diag::Span,
    imports_seen: Vec<String>,
}

fn python_usage(module: &delulu_syntax::ast::Module) -> Option<PythonUsage> {
    let mut w = PyWalk { python_call: None, imports: Vec::new(), compute_call: None, devices: Vec::new(), kernels: Vec::new() };
    w.walk_module(module);
    w.python_call.map(|used_at| PythonUsage { used_at, imports_seen: w.imports })
}

/// A program's compute use (Stage 10 phase 10h): where `root.compute` is first reached, the device
/// names it mints, and the kernel names it dispatches — all statically, from string literals.
struct ComputeUsage {
    used_at: delulu_diag::Span,
    devices: Vec<String>,
    kernels: Vec<String>,
}

fn compute_usage(module: &delulu_syntax::ast::Module) -> Option<ComputeUsage> {
    let mut w = PyWalk { python_call: None, imports: Vec::new(), compute_call: None, devices: Vec::new(), kernels: Vec::new() };
    w.walk_module(module);
    w.compute_call.map(|used_at| ComputeUsage { used_at, devices: w.devices, kernels: w.kernels })
}

/// A read-only AST walk collecting embedded-Python use: the first `root.python(...)` method call
/// (which is what mints a `Cap[Python]`) and every `py.import("literal")` module name.
struct PyWalk {
    python_call: Option<delulu_diag::Span>,
    imports: Vec<String>,
    /// Stage 10 (10h): `root.compute("dev")` sites and the kernel names dispatched, collected by
    /// the same walk. Compute belongs in the same report section as Python and C for the same
    /// reason — it is code outside the proof.
    compute_call: Option<delulu_diag::Span>,
    devices: Vec<String>,
    kernels: Vec<String>,
}

impl PyWalk {
    /// Every body a run can reach: an actor's constructor, behaviours and functions among them (AUTH-ACTOR-1, D-V2-246:
    /// they were passed over, so the modules, devices and kernels only an actor names were in no report).
    fn walk_module(&mut self, module: &delulu_syntax::ast::Module) {
        for item in &module.items {
            match item {
                Item::Fn(f) => self.walk_block(&f.body),
                Item::Const(c) => self.walk_expr(&c.value),
                Item::Actor(a) => {
                    self.walk_block(&a.ctor.body);
                    a.behaviors.iter().for_each(|b| self.walk_block(&b.body));
                    a.fns.iter().for_each(|f| self.walk_block(&f.body));
                }
                _ => {}
            }
        }
    }

    fn walk_block(&mut self, b: &delulu_syntax::ast::Block) {
        for s in &b.stmts {
            self.walk_stmt(s);
        }
    }

    fn walk_stmt(&mut self, s: &delulu_syntax::ast::Stmt) {
        use delulu_syntax::ast::Stmt::*;
        match s {
            Let { value, .. } => self.walk_expr(value),
            // INDEX-TARGET-1: what `xs[…]` holds is asked for as any other expression.
            Assign { target, value, .. } => {
                self.walk_expr(value);
                target.index_exprs().into_iter().for_each(|i| self.walk_expr(i));
            }
            While { cond, body, .. } => {
                self.walk_expr(cond);
                self.walk_block(body);
            }
            For { iter, body, .. } => {
                self.walk_expr(iter);
                self.walk_block(body);
            }
            Break { .. } | Continue { .. } => {}
            Return { value, .. } => {
                if let Some(e) = value {
                    self.walk_expr(e);
                }
            }
            Expr(e) => self.walk_expr(e),
        }
    }

    fn walk_expr(&mut self, e: &delulu_syntax::ast::Expr) {
        use delulu_syntax::ast::{Expr::*, LitKind};
        match e {
            Method { recv, name, args, span, .. } => {
                self.walk_expr(recv);
                for a in args {
                    self.walk_expr(a);
                }
                if name.name == "python" && self.python_call.is_none() {
                    self.python_call = Some(*span);
                }
                if name.name == "compute" {
                    if self.compute_call.is_none() {
                        self.compute_call = Some(*span);
                    }
                    if let Some(Lit { kind: LitKind::Str(d), .. }) = args.first() {
                        if !self.devices.contains(d) {
                            self.devices.push(d.clone());
                        }
                    }
                }
                if name.name == "dispatch" {
                    if let Some(Lit { kind: LitKind::Str(k), .. }) = args.first() {
                        if !self.kernels.contains(k) {
                            self.kernels.push(k.clone());
                        }
                    }
                }
                if name.name == "import" {
                    if let Some(Lit { kind: LitKind::Str(s), .. }) = args.first() {
                        if !self.imports.contains(s) {
                            self.imports.push(s.clone());
                        }
                    }
                }
            }
            List { items, .. } => items.iter().for_each(|it| self.walk_expr(it)),
            Record { fields, .. } => fields.iter().for_each(|(_, v)| self.walk_expr(v)),
            Call { callee, args, .. } => {
                self.walk_expr(callee);
                args.iter().for_each(|a| self.walk_expr(a));
            }
            Field { recv, .. } => self.walk_expr(recv),
            Index { recv, index, .. } => {
                self.walk_expr(recv);
                self.walk_expr(index);
            }
            Unary { operand, .. } => self.walk_expr(operand),
            Binary { lhs, rhs, .. } => {
                self.walk_expr(lhs);
                self.walk_expr(rhs);
            }
            If { cond, then_, else_, .. } => {
                self.walk_expr(cond);
                self.walk_block(then_);
                if let Some(e) = else_ {
                    self.walk_expr(e);
                }
            }
            Match { scrutinee, arms, .. } => {
                self.walk_expr(scrutinee);
                arms.iter().for_each(|a| self.walk_expr(&a.body));
            }
            Lambda { body, .. } => self.walk_block(body),
            Try { inner, .. } => self.walk_expr(inner),
            Block(b) => self.walk_block(b),
            // Stage 7: python reachability inside spawn arguments / recover blocks.
            Spawn { args, .. } => args.iter().for_each(|a| self.walk_expr(a)),
            Recover { body, .. } => self.walk_block(body),
            Lit { .. } | Var { .. } | Consume { .. } => {}
        }
    }
}

// ----- audit (Stage 5 phase 5d: the hash-chained log's read surface) --------
//
// `delulu audit tail|query|verify` reads the broker's log files DIRECTLY — no daemon involved (the
// daemon is chunk 3). The log is observability, not enforcement (spec §7): nothing here feeds any
// authority decision. Revocation latency honesty (spec §4.2): records observe that revocations take
// effect synchronously before the next use / within one epoch interval — never "immediately".

/// Default log dir, chosen to read the SAME chain the broker wrote. When `DELULU_STATE_DIR` is set the
/// operator is working with a specific broker, so the default follows it (`$DELULU_STATE_DIR/audit`) —
/// mirroring `brokerd::resolve_state_dir` + `audit_dir`. Only when no state dir is set does it fall
/// back to `~/.delulu/audit` (HOME, else USERPROFILE on Windows). Only the CLI knows this path — the
/// `delulu-broker` library takes injected paths only.
///
/// **F-CUSTODY-2.** This used to return `~/.delulu/audit` unconditionally, so an operator running an
/// isolated broker (custom `DELULU_STATE_DIR`) who forgot `--dir` verified a DIFFERENT, global log and
/// could get a confident `ok` for a chain unrelated to the incident under investigation — the same
/// "reads the wrong store" class as campaign finding C75 (the `--state-dir` typo note below). An
/// explicit `--dir` still overrides both (the caller tries `--dir` first).
fn default_audit_dir() -> Option<std::path::PathBuf> {
    audit_dir_from(std::env::var_os("DELULU_STATE_DIR"), std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")))
}

/// The pure resolution behind [`default_audit_dir`] (split out so it is testable without mutating
/// process-global env, which races under the parallel test harness): a set `DELULU_STATE_DIR` wins
/// with `<state>/audit`, else `<home>/.delulu/audit`, else `None` when neither is known.
fn audit_dir_from(state_dir: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    if let Some(state) = state_dir {
        return Some(std::path::PathBuf::from(state).join("audit"));
    }
    Some(std::path::PathBuf::from(home?).join(".delulu").join("audit"))
}

/// One human line per record: seq, UTC time (display-only ISO render of the stored epoch millis),
/// action, decision, then whichever of actor/target the record carries.
/// One record, one line, for a person. AUDIT-TEXT-1 (routine run 7): a record's target is often a string
/// the PROGRAM chose — the path of a use inside its grant — and it reached the investigator's terminal
/// raw: a leased program's file name set the window title and cleared the screen, and a line break in it
/// could forge whole records. Every field is escaped onto one line (TERMINAL-TEXT-1's `terminal_line`);
/// `--json` is exact without it.
fn render_audit_record(r: &delulu_broker::AuditRecord) -> String {
    use delulu_diag::terminal_line;
    // A value with a space in it is in quotes, or the program's file name `a  actor=root` was a field of the line's (D-V2-256).
    let field = |v: &str| {
        let v = terminal_line(v);
        if v.contains([' ', '"', '\t']) {
            format!("\"{}\"", v.replace('"', "\\\""))
        } else {
            v.into_owned()
        }
    };
    let mut s = format!(
        "seq {:>5}  {}  {:<10} {:<5}",
        r.seq,
        delulu_broker::render_ts_utc(r.ts),
        terminal_line(&r.action),
        terminal_line(&r.decision)
    );
    if let Some(a) = &r.actor_node {
        s.push_str(&format!("  actor={}", field(a)));
    }
    if let Some(t) = &r.target {
        s.push_str(&format!("  target={}", field(t)));
    }
    // P9-05, D-V2-169: the path a network use asked of its host — the program chose it, so it is escaped as the target is.
    if let Some(p) = r.authority.as_ref().and_then(|a| a.get("url_path")).and_then(|p| p.as_str()) {
        s.push_str(&format!("  path={}", field(p)));
    }
    // What was done, and why it was not: a DELETE printed as a GET did, and a write as a read.
    for key in ["op", "method", "refused_by", "reason"] {
        if let Some(v) = r.authority.as_ref().and_then(|a| a.get(key)).and_then(|v| v.as_str()) {
            s.push_str(&format!("  {key}={}", field(v)));
        }
    }
    s
}

fn audit_record_json(r: &delulu_broker::AuditRecord) -> Json {
    let mut m = serde_json::Map::new();
    m.insert("seq".into(), json!(r.seq));
    m.insert("ts".into(), json!(r.ts));
    m.insert("prev_hash".into(), json!(r.prev_hash));
    m.insert("hash".into(), json!(r.hash));
    if let Some(a) = &r.actor_node {
        m.insert("actor_node".into(), json!(a));
    }
    m.insert("action".into(), json!(r.action));
    if let Some(t) = &r.target {
        m.insert("target".into(), json!(t));
    }
    if let Some(a) = &r.authority {
        m.insert("authority".into(), a.clone());
    }
    if let Some(s) = &r.span {
        m.insert("span".into(), json!(s));
    }
    m.insert("decision".into(), json!(r.decision));
    Json::Object(m)
}

fn cmd_audit(rest: &[String]) -> i32 {
    let Some(sub) = rest.first().map(String::as_str) else {
        eprintln!("error: `audit` needs a subcommand: tail [N] | query [--node g_ID] [--action A] [--effect E] | verify [--ocsf F [--expect-start HASH]] | bundle [--out F] | reconcile <FILE> [--expect-start HASH] | export --format ocsf [--since SEQ] [--out F] [--device-name NAME]");
        return 2;
    };
    let args = &rest[1..];

    // The audit flag set (own small parser, like `why` peels its own positional).
    let mut json = false;
    let mut dir_flag: Option<String> = None;
    let mut filter = delulu_broker::QueryFilter::default();
    let mut tail_n: usize = 10;
    // RFC 0001 F5 — reconciliation.
    let mut bundle_out: Option<String> = None;
    let mut bundle_in: Option<String> = None;
    let mut expect_start: Option<String> = None;
    // PS-E-06: the OCSF export, and verifying one.
    let mut format: Option<String> = None;
    let mut since: Option<String> = None;
    let mut device_name: Option<String> = None;
    let mut ocsf_in: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json = true,
            flag @ ("--format" | "--since" | "--device-name" | "--ocsf") => {
                let Some(value) = args.get(i + 1) else {
                    eprintln!("error: `{flag}` needs a value");
                    return 2;
                };
                let slot = match flag {
                    "--format" => &mut format,
                    "--since" => &mut since,
                    "--device-name" => &mut device_name,
                    _ => &mut ocsf_in,
                };
                *slot = Some(value.clone());
                i += 1;
            }
            s if s.starts_with("--format=") => format = Some(s["--format=".len()..].to_string()),
            s if s.starts_with("--since=") => since = Some(s["--since=".len()..].to_string()),
            s if s.starts_with("--device-name=") => device_name = Some(s["--device-name=".len()..].to_string()),
            s if s.starts_with("--ocsf=") => ocsf_in = Some(s["--ocsf=".len()..].to_string()),
            "--dir" => {
                if i + 1 < args.len() {
                    dir_flag = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            s if s.starts_with("--dir=") => dir_flag = Some(s["--dir=".len()..].to_string()),
            "--out" => {
                if i + 1 < args.len() {
                    bundle_out = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            s if s.starts_with("--out=") => bundle_out = Some(s["--out=".len()..].to_string()),
            // The head the incoming segment must chain onto. Omitting it accepts any starting
            // point, which is only right for a FIRST contact: without it a dropped middle segment
            // would go unnoticed, and that is the property a sequence of bundles exists to have.
            "--expect-start" => {
                if i + 1 < args.len() {
                    expect_start = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            s if s.starts_with("--expect-start=") => expect_start = Some(s["--expect-start=".len()..].to_string()),
            "--node" => {
                if i + 1 < args.len() {
                    filter.node = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            s if s.starts_with("--node=") => filter.node = Some(s["--node=".len()..].to_string()),
            "--action" => {
                if i + 1 < args.len() {
                    filter.action = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            s if s.starts_with("--action=") => filter.action = Some(s["--action=".len()..].to_string()),
            "--effect" => {
                if i + 1 < args.len() {
                    filter.effect = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            s if s.starts_with("--effect=") => filter.effect = Some(s["--effect=".len()..].to_string()),
            s if !s.starts_with('-') && s.chars().all(|c| c.is_ascii_digit()) => {
                tail_n = s.parse().unwrap_or(10);
            }
            // A non-numeric positional is `reconcile`'s bundle file. Only the FIRST is taken:
            // reconciling two bundles in one command would need two cross-link records, and
            // silently using the last one would drop a segment.
            s if !s.starts_with('-') && bundle_in.is_none() => bundle_in = Some(s.to_string()),
            // **An audit tool may not silently ignore an argument.** This arm used to be `_ => {}`,
            // and the consequence was the worst available: every sibling custody command
            // (`grants`, `guard`, `secrets`) takes `--state-dir`, so an operator who typed the
            // habitual flag here had it dropped and got records from the DEFAULT store —
            // `~/.delulu/audit` — presented as the answer to a question about a different one.
            // Investigating an incident with evidence from somewhere else is not a lesser failure
            // than showing none (campaign finding C75, ruling D72). F-CUSTODY-2 then made the default
            // itself follow `DELULU_STATE_DIR`, so the drop no longer silently changes stores — but
            // the unknown flag is still an error, never ignored.
            other => {
                eprintln!("error: `audit` does not know the option `{other}`");
                if other.starts_with("--state-dir") {
                    eprintln!(
                        "note: `audit` reads a log directory, not the broker's state root — it is \
                         `--dir DIR`. It already defaults to `$DELULU_STATE_DIR/audit` when that \
                         variable is set, so with an isolated broker you usually need no flag at all; \
                         the other custody commands take `--state-dir` because they talk to the broker."
                    );
                }
                eprintln!(
                    "note: audit tail [N] | query [--node g_ID] [--action A] [--effect E] | \
                     verify [--ocsf F] | bundle [--out F] | reconcile <FILE> [--expect-start HASH] | \
                     export --format ocsf [--since SEQ] [--out F] [--device-name NAME] [--dir DIR] [--json]"
                );
                return 2;
            }
        }
        i += 1;
    }

    // PS-E-06: an export is verified from the file alone — no audit directory is read.
    if let Some(file) = &ocsf_in {
        if sub != "verify" {
            eprintln!("error: `--ocsf FILE` belongs to `audit verify` (verifying an export), not `audit {sub}`");
            return 2;
        }
        return audit_verify_ocsf(file, expect_start.as_deref(), json);
    }
    if sub != "export" && (format.is_some() || since.is_some() || device_name.is_some()) {
        eprintln!("error: `--format`, `--since` and `--device-name` belong to `audit export`, not `audit {sub}`");
        return 2;
    }

    let dir = match dir_flag.map(std::path::PathBuf::from).or_else(default_audit_dir) {
        Some(d) => d,
        None => {
            eprintln!("error: cannot resolve the audit directory (no HOME/USERPROFILE) — pass --dir DIR");
            return 2;
        }
    };
    let map = SourceMap::new(); // audit records carry no source text; diagnostics have no span

    match sub {
        "tail" | "query" => {
            let result = if sub == "tail" { delulu_broker::tail(&dir, tail_n) } else { delulu_broker::query(&dir, &filter) };
            let records = match result {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("error: cannot read audit log at `{}`: {e}", dir.display());
                    return 2;
                }
            };
            // Verify the chain before showing anything (`HARDENING_CAMPAIGN.md` C30).
            //
            // `tail` and `query` read records without checking a single hash, and this is the surface
            // an operator uses after an incident. Two demonstrated consequences: a record whose
            // `decision` was flipped from "allow" to "deny" was displayed with the forged value and
            // no warning, and a record corrupted into non-JSON simply VANISHED from the output —
            // records 1, 2, 4 shown, 3 gone, no gap marker, no error, no hint that the list was
            // shorter than the log.
            //
            // The chain verifier already caught both cases. Nothing called it here. So the fix is not
            // new machinery, it is using what exists: verify, then still SHOW the records — because
            // an operator investigating a tampered log is exactly the person who most needs to read
            // it — with a warning they cannot miss. The audit log remains "observability, not
            // enforcement"; the point is that the observation must be truthful about its own
            // integrity. Exit is nonzero so a script cannot treat a corrupt read as a clean one.
            let integrity = delulu_broker::verify(&dir).err().map(|e| e.to_string());
            if json {
                let arr: Vec<Json> = records.iter().map(audit_record_json).collect();
                let mut report = json!({ "command": "audit", "subcommand": sub, "records": arr, "count": records.len() });
                // Always present, so a machine consumer never has to infer integrity from absence.
                let obj = report.as_object_mut().expect("json! built an object");
                obj.insert("chain_verified".into(), json!(integrity.is_none()));
                if let Some(detail) = &integrity {
                    obj.insert("chain_error".into(), json!(detail));
                }
                print_success_envelope("audit", report);
            } else {
                if let Some(detail) = &integrity {
                    eprintln!(
                        "WARNING: the audit chain does NOT verify — {detail}\n\
                         \x20        the records below are shown as found on disk and MUST NOT be trusted;\n\
                         \x20        entries may have been altered, and any entry that was corrupted\n\
                         \x20        beyond parsing is MISSING from this listing entirely"
                    );
                }
                if records.is_empty() {
                    eprintln!("(no matching audit records under `{}`)", dir.display());
                }
                for r in &records {
                    println!("{}", render_audit_record(r));
                }
            }
            i32::from(integrity.is_some())
        }
        // ----- RFC 0001 F5: audit reconciliation ------------------------------------------------
        // `bundle` is the VEHICLE side (export a transcript); `reconcile` is the GROUND side
        // (verify it, and record the cross-link in its OWN chain). The two chains are never merged
        // — see `delulu_broker::audit::Bundle` for why that is impossible rather than merely
        // undesirable.
        "bundle" => match delulu_broker::audit::bundle(&dir) {
            Ok(b) => {
                let summary = match b.verify(Some(delulu_broker::GENESIS_HASH)) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("error: this broker's own chain does not verify: {e}");
                        return 1;
                    }
                };
                let wire = b.to_wire();
                if let Some(f) = &bundle_out {
                    if let Err(e) = std::fs::write(f, &wire) {
                        eprintln!("error: cannot write {f}: {e}");
                        return 2;
                    }
                }
                if json {
                    let report = json!({
                        "command": "audit", "subcommand": "bundle",
                        "digest": summary.digest, "records": summary.records,
                        "first_seq": summary.first_seq, "last_seq": summary.last_seq,
                        "head": summary.head,
                    });
                    print_success_envelope("audit", report);
                } else if bundle_out.is_some() {
                    eprintln!(
                        "wrote {} — {} record(s), seq {}..{}, digest {}",
                        bundle_out.as_deref().unwrap_or(""),
                        summary.records,
                        summary.first_seq,
                        summary.last_seq,
                        &summary.digest[..16]
                    );
                } else {
                    print!("{wire}");
                }
                0
            }
            Err(e) => {
                eprintln!("error: cannot read audit log at `{}`: {e}", dir.display());
                2
            }
        },
        "reconcile" => {
            let Some(path) = bundle_in else {
                eprintln!("error: `audit reconcile` needs a bundle file (from `audit bundle --out`)");
                return 2;
            };
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("error: {}", crate::cli::unreadable(&path, &e));
                    return 2;
                }
            };
            // A bundle that does not verify is an INCIDENT, not a denial. The log is observability,
            // not enforcement (spec §7, playbook trap 6): this reports and records, and nothing
            // here may ever gate a vehicle's ability to operate. Exit 1 says "look at this", not
            // "authority withdrawn".
            let (summary, problem) =
                match delulu_broker::audit::parse_bundle(&text).and_then(|b| b.verify(expect_start.as_deref())) {
                    Ok(s) => (Some(s), None),
                    Err(e) => (None, Some(e.to_string())),
                };
            let mut log = match delulu_broker::AuditLog::open(&dir) {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("error: cannot open this broker's audit log at `{}`: {e}", dir.display());
                    return 2;
                }
            };
            // The cross-link goes in THIS chain: one `reconcile` record naming the other chain's
            // digest and range. Exactly the mechanism a new day file already uses to link to the
            // previous day's head — generalized across brokers instead of days.
            let target = match &summary {
                Some(s) => format!("{} seq {}..{} head {}", s.digest, s.first_seq, s.last_seq, s.head),
                None => format!("UNVERIFIED bundle from {path}"),
            };
            // Continue THIS chain's numbering. `verify` checks hashes and prev-links rather than
            // seq monotonicity, so a fixed 0 would still verify — and two reconciliations would
            // then both claim seq 0, which is exactly the kind of quietly-wrong record an audit log
            // exists not to contain.
            let next_seq = delulu_broker::tail(&dir, 1).ok().and_then(|v| v.last().map(|r| r.seq + 1)).unwrap_or(1);
            let entry = delulu_broker::AuditEntry {
                seq: next_seq,
                ts: now_millis(),
                actor_node: None,
                action: "reconcile".to_string(),
                target: Some(target),
                authority: None,
                span: None,
                decision: if problem.is_some() { "deny" } else { "allow" }.to_string(),
            };
            use delulu_broker::AuditSink as _;
            if let Err(e) = log.append(entry) {
                eprintln!("error: cannot append the reconcile record: {e}");
                return 2;
            }
            match (&summary, &problem) {
                (Some(s), _) => {
                    if json {
                        let report = json!({
                            "command": "audit", "subcommand": "reconcile", "ok": true,
                            "digest": s.digest, "records": s.records,
                            "first_seq": s.first_seq, "last_seq": s.last_seq, "head": s.head,
                        });
                        print_success_envelope("audit", report);
                    } else {
                        ok_line!(
                            "ok: reconciled {} record(s), seq {}..{} — cross-linked in this chain \
                             (the two chains are NOT merged; `seq` is per-broker, so a combined \
                             timeline is not a global order)",
                            s.records,
                            s.first_seq,
                            s.last_seq
                        );
                    }
                    0
                }
                (None, Some(p)) => {
                    eprintln!(
                        "INCIDENT: the audit bundle did not verify: {p}\n  \
                         Recorded in this chain as a failed reconciliation. This does NOT withdraw \
                         any authority — the audit log is observability, not enforcement."
                    );
                    1
                }
                (None, None) => unreachable!("verify returns Ok or Err"),
            }
        }
        "verify" => match delulu_broker::verify(&dir) {
            Ok(stats) => {
                if json {
                    let report = json!({
                        "command": "audit",
                        "subcommand": "verify",
                        "ok": true,
                        "files": stats.files,
                        "records": stats.records,
                        "head": stats.head,
                    });
                    print_success_envelope("audit", report);
                } else {
                    ok_line!(
                        "ok: audit chain verified — {} record(s) across {} file(s), head {}",
                        stats.records,
                        stats.files,
                        &stats.head[..16.min(stats.head.len())]
                    );
                }
                0
            }
            Err(e) => {
                // A broken chain is DL1405 at the failing seq (requires_human, spec §8); an I/O
                // problem is a plain CLI error (exit 2), not a tamper verdict.
                match e.denial() {
                    Some(d) => {
                        print_diagnostics("audit", &[d.to_diagnostic()], &map, None, json);
                        1
                    }
                    None => {
                        eprintln!("error: cannot verify audit log at `{}`: {e}", dir.display());
                        2
                    }
                }
            }
        },
        "export" => audit_export_ocsf(&dir, format.as_deref(), since.as_deref(), device_name, bundle_out.as_deref(), json),
        other => {
            eprintln!(
                "error: unknown audit subcommand `{}` (tail | query | verify | bundle | reconcile | export)",
                delulu_diag::terminal_line(other)
            );
            2
        }
    }
}

/// `delulu audit export --format ocsf` (PS-E-06, D-V2-78): the chain as OCSF 1.8.0 events, one JSON line
/// per record, each carrying its record so the export still verifies (`delulu_broker::ocsf`).
fn audit_export_ocsf(
    dir: &std::path::Path,
    format: Option<&str>,
    since: Option<&str>,
    device_name: Option<String>,
    out: Option<&str>,
    json: bool,
) -> i32 {
    match format {
        Some("ocsf") => {}
        Some(other) => {
            eprintln!("error: `audit export` writes one format, `ocsf` — not `{}`", delulu_diag::terminal_line(other));
            return 2;
        }
        None => {
            eprintln!("error: `audit export` needs `--format ocsf` (the one format it writes)");
            return 2;
        }
    }
    let since = match since.map(str::parse::<u64>) {
        None => None,
        Some(Ok(n)) => Some(n),
        Some(Err(_)) => {
            eprintln!("error: `--since` takes a record's seq, a whole number");
            return 2;
        }
    };
    // An export is a transcript of the chain: one that does not verify would hand a reader records
    // nobody can vouch for, dressed as events. `audit tail` still shows such a chain, with its warning.
    if let Err(e) = delulu_broker::verify(dir) {
        return match e.denial() {
            Some(d) => {
                eprintln!("error: the audit chain does not verify, so nothing was exported");
                print_diagnostics("audit", &[d.to_diagnostic()], &SourceMap::new(), None, json);
                1
            }
            None => {
                eprintln!("error: cannot read audit log at `{}`: {e}", dir.display());
                2
            }
        };
    }
    let records: Vec<delulu_broker::AuditRecord> = match delulu_broker::audit::bundle(dir) {
        Ok(b) => b.records.into_iter().filter(|r| since.is_none_or(|s| r.seq >= s)).collect(),
        Err(e) => {
            eprintln!("error: cannot read audit log at `{}`: {e}", dir.display());
            return 2;
        }
    };
    let Some(device) = device_name.filter(|d| !d.trim().is_empty()).or_else(host_name) else {
        eprintln!("error: this machine's name is not known — pass `--device-name NAME` (each event's `device.hostname`)");
        return 2;
    };
    let labels = delulu_broker::ocsf::Labels { product_version: env!("CARGO_PKG_VERSION").to_string(), device };
    let text = delulu_broker::ocsf::export(&records, &labels);
    if let Some(f) = out {
        if let Err(e) = std::fs::write(f, &text) {
            eprintln!("error: cannot write {f}: {e}");
            return 2;
        }
    }
    let start = records.first().map(|r| r.prev_hash.clone());
    let head = records.last().map(|r| r.hash.clone());
    if json {
        let mut report = json!({
            "command": "audit", "subcommand": "export", "format": "ocsf",
            "ocsf_version": delulu_broker::ocsf::OCSF_VERSION,
            "events": records.len(),
            "first_seq": records.first().map(|r| r.seq),
            "last_seq": records.last().map(|r| r.seq),
            "start": start, "head": head,
            "device": labels.device,
        });
        // With no file named, stdout is the one JSON document, so the events travel inside it.
        if out.is_none() {
            let events: Vec<Json> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
            report.as_object_mut().expect("json! built an object").insert("lines".into(), json!(events));
        }
        print_success_envelope("audit", report);
    } else {
        if out.is_none() {
            print!("{text}");
        }
        match (records.first(), records.last()) {
            (Some(first), Some(last)) => {
                let from = if first.prev_hash == delulu_broker::GENESIS_HASH {
                    "the chain's beginning".to_string()
                } else {
                    format!("the record before seq {} (start {})", first.seq, first.prev_hash)
                };
                eprintln!(
                    "exported {} OCSF {} event(s), seq {}..{}, from {from}; head {} — `delulu audit verify --ocsf FILE` \
                     re-verifies the chain from the export alone",
                    records.len(),
                    delulu_broker::ocsf::OCSF_VERSION,
                    first.seq,
                    last.seq,
                    &last.hash[..16],
                );
            }
            _ => eprintln!(
                "(no audit records{} under `{}` — the export is empty)",
                since.map(|s| format!(" at or after seq {s}")).unwrap_or_default(),
                dir.display()
            ),
        }
    }
    0
}

/// `delulu audit verify --ocsf FILE [--expect-start HASH]` (PS-E-06): every line is the event its
/// embedded record maps to, and the records chain. The file may come from anywhere, so every string of
/// it that reaches the terminal is escaped (TERMINAL-TEXT-1).
fn audit_verify_ocsf(file: &str, expect_start: Option<&str>, json: bool) -> i32 {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: {}", crate::cli::unreadable(&file, &e));
            return 2;
        }
    };
    match delulu_broker::ocsf::verify(&text, expect_start) {
        Ok(v) => {
            let from_genesis = v.start == delulu_broker::GENESIS_HASH;
            if json {
                let classes: serde_json::Map<String, Json> =
                    v.classes.iter().map(|(uid, n)| (uid.to_string(), json!(n))).collect();
                let report = json!({
                    "command": "audit", "subcommand": "verify", "format": "ocsf", "ok": true,
                    "events": v.chain.records, "first_seq": v.chain.first_seq, "last_seq": v.chain.last_seq,
                    "start": v.start, "from_genesis": from_genesis, "expected_start": expect_start,
                    "head": v.chain.head, "classes": classes,
                    "product_version": v.labels.product_version, "device": v.labels.device,
                });
                print_success_envelope("audit", report);
            } else {
                let from = match (expect_start, from_genesis) {
                    (Some(_), _) => "from the start you named".to_string(),
                    (None, true) => "from the chain's beginning".to_string(),
                    (None, false) => format!(
                        "from seq {} (not the chain's beginning, and no `--expect-start` named where it must begin)",
                        v.chain.first_seq
                    ),
                };
                ok_line!(
                    "ok: the OCSF export verifies — {} event(s), seq {}..{}, {from}; each event is the one its record \
                     maps to (device `{}`, delulu {}); head {}",
                    v.chain.records,
                    v.chain.first_seq,
                    v.chain.last_seq,
                    delulu_diag::terminal_line(&v.labels.device),
                    delulu_diag::terminal_line(&v.labels.product_version),
                    delulu_diag::terminal_line(&v.chain.head[..16.min(v.chain.head.len())]),
                );
                eprintln!(
                    "note: a removed LAST event leaves every link intact — compare the head with the source's \
                     `delulu audit verify`"
                );
            }
            0
        }
        Err(e) => match e.denial() {
            Some(d) => {
                print_diagnostics("audit", &[d.to_diagnostic()], &SourceMap::new(), None, json);
                1
            }
            None => {
                eprintln!("error: cannot verify `{file}`: {e}");
                2
            }
        },
    }
}

/// This machine's name, for an OCSF export's `device.hostname`; `None` when the OS does not say.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn host_name() -> Option<String> {
    let mut buf = [0u8; 256];
    // SAFETY: `buf` is writable for the length passed, and `gethostname` writes at most that many bytes.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if rc != 0 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let name = String::from_utf8_lossy(&buf[..end]).trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// This machine's name, for an OCSF export's `device.hostname`; `None` when the OS does not say.
#[cfg(windows)]
fn host_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok().filter(|n| !n.trim().is_empty())
}

/// This machine's name — not asked of an OS this build has no call for; `--device-name` names it.
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn host_name() -> Option<String> {
    None
}

// ----- explain / repl ------------------------------------------------------

// ----- atlas (Surface addendum §2) ---------------------------------------------------------------

/// `delulu atlas` — the typed, deterministic code + authority graph. Either a graph command
/// (`delulu atlas <file|dir> [--format …]`) or a query verb (`node`/`path`/`callers`/`calls`/`why`).
fn cmd_atlas(rest: &[String]) -> i32 {
    match rest.first().map(String::as_str) {
        Some(v @ ("node" | "callers" | "calls" | "why" | "path")) => atlas_query_cmd(v, &rest[1..]),
        // P4-11: the V2 chain, a view over `atlas/1` (`atlas_chain.rs`).
        Some("chain") => crate::atlas_chain::cmd_chain(&rest[1..]),
        _ => atlas_graph_cmd(rest),
    }
}

/// Build the atlas for a target: a `.delulu` file, a package directory, or a persisted `atlas.json`.
/// On check errors it prints the diagnostics + DL1780 and refuses (no partial graph); returns the
/// exit code to propagate. `gods` is the god-node cap.
pub(crate) fn atlas_from_target(target: &str, gods: usize, json: bool) -> Result<Atlas, i32> {
    // A persisted graph: reuse it directly (agents can `atlas <pkg> --out .` then query atlas.json).
    //
    // Two spellings are accepted, and that is deliberate. `--out DIR` writes the BARE `atlas/1`
    // document, which is what this reader has always read; since P1-02 the `--format json` channel
    // wraps the same document in the `--json` envelope, so a caller who redirected stdout to a file
    // holds the enveloped spelling. Refusing that would turn a documented pipeline into a puzzle.
    if target.ends_with(".json") {
        return match std::fs::read_to_string(target) {
            Ok(s) => serde_json::from_str::<Atlas>(&s)
                .or_else(|_| {
                    serde_json::from_str::<Json>(&s)
                        .ok()
                        .and_then(|v| v.get("atlas").cloned())
                        .and_then(|a| serde_json::from_value::<Atlas>(a).ok())
                        .ok_or(())
                })
                .map_err(|_| {
                    eprintln!("error: `{target}` is not a valid atlas/1 file (bare or enveloped)");
                    2
                }),
            Err(e) => {
                eprintln!("error: {}", crate::cli::unreadable(&target, &e));
                Err(2)
            }
        };
    }

    if std::path::Path::new(target).is_dir() {
        let ws = resolve_workspace(target);
        let program = check_workspace(&ws);
        let mut diags: Vec<Diagnostic> = ws.diagnostics.clone();
        diags.extend(program.diagnostics.iter().cloned());
        let n = errors(&diags);
        if n > 0 {
            diags.push(atlas_refusal(n));
            print_diagnostics("atlas", &diags, &ws.source_map, None, json);
            return Err(1);
        }
        // Past the error gate above, so a root package exists; `?`-style handling rather than an
        // index keeps `atlas` from being the next command to abort on an unreadable manifest (C49).
        let Some(root) = ws.root_pkg().map(|p| p.name.clone()) else {
            diags.push(atlas_refusal(1));
            print_diagnostics("atlas", &diags, &ws.source_map, None, json);
            return Err(1);
        };
        let atlas_modules: Vec<&delulu_syntax::ast::Module> = ws.modules.iter().map(|m| &m.unit.module).collect();
        let scopes = package_scopes(std::path::Path::new(target), &atlas_modules, &ws.source_map);
        let mut authority = program_authority(&program, &root, &scopes);
        // NE-14: the Atlas dropped the requested scopes exactly as the authority report did. Same
        // walk, same labelling — a map that omits what the program asks for is not a map of it.
        stamp_grants(&mut authority, &atlas_modules);
        let modules: Vec<ModuleView> = ws
            .modules
            .iter()
            .map(|wm| ModuleView {
                package: ws.packages[wm.pkg].name.clone(),
                name: wm.unit.name.clone(),
                module: &wm.unit.module,
            })
            .collect();
        let packages: Vec<PackageView> = ws
            .packages
            .iter()
            .map(|p| PackageView {
                name: p.name.clone(),
                deps: p.dep_idxs.iter().map(|&i| ws.packages[i].name.clone()).collect(),
                is_root: p.is_root,
            })
            .collect();
        return Ok(Atlas::build(BuildInput {
            root,
            packages,
            modules,
            program: &program,
            source_map: &ws.source_map,
            authority,
            god_n: gods,
            custody: None,
        }));
    }

    // Single file.
    let (map, id, src) = load(target)?;
    let checked = check_source(id, &src);
    let n = errors(&checked.diagnostics);
    if n > 0 {
        let mut diags = checked.diagnostics.clone();
        diags.push(atlas_refusal(n));
        print_diagnostics("atlas", &diags, &map, None, json);
        return Err(1);
    }
    let program = synth_single_program(&checked);
    let root = checked.module.name.dotted();
    let mut scopes = manifest_scopes(target);
    let python_allowlist = manifest_python_allowlist(target);
    scopes.foreign_calls = foreign_calls_json(&checked.module, &map, &python_allowlist);
    let mut authority = authority_report(&root, &checked.result, &scopes);
    stamp_grants(&mut authority, &[&checked.module]);
    let modules = vec![ModuleView { package: root.clone(), name: root.clone(), module: &checked.module }];
    let packages = vec![PackageView { name: root.clone(), deps: vec![], is_root: true }];
    Ok(Atlas::build(BuildInput {
        root,
        packages,
        modules,
        program: &program,
        source_map: &map,
        authority,
        god_n: gods,
        custody: None,
    }))
}

/// DL1780 — the atlas refuses to build from a program with check errors (no partial graph).
fn atlas_refusal(n: usize) -> Diagnostic {
    Diagnostic::error("DL1780", format!("the atlas is built from checked facts — fix the {n} error(s) above first"))
}

/// Collect atlas flags shared by the graph + query commands.
struct AtlasFlags {
    positionals: Vec<String>,
    /// Value-taking flags given no value. `atlas` parses its own argv, so it carries its own copy
    /// of the rule: `--format` with nothing after it must refuse, not fall back to the default.
    missing_values: Vec<String>,
    /// Values a flag cannot read (RW 6.49): `--budget abc` built under the default budget, and `--gods abc` was ignored.
    bad_values: Vec<String>,
    /// Flags this parser did not recognise. `atlas` parses its own options, so it needs its own
    /// copy of the rule the shared parser now holds: an option nobody understood is refused.
    unknown_flags: Vec<String>,
    format: Option<String>,
    out: Option<String>,
    budget: Option<usize>,
    gods: usize,
    json: bool,
    custody: bool,
}

fn parse_atlas_flags(args: &[String]) -> AtlasFlags {
    let mut f = AtlasFlags {
        positionals: Vec::new(),
        unknown_flags: Vec::new(),
        missing_values: Vec::new(),
        bad_values: Vec::new(),
        format: None,
        // (field added below on AtlasFlags itself — atlas parses its own flags)
        out: None,
        budget: None,
        gods: 10,
        json: false,
        custody: false,
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--json" => f.json = true,
            "--custody" => f.custody = true,
            "--format" => {
                if i + 1 < args.len() {
                    f.format = Some(args[i + 1].clone());
                    i += 1;
                } else {
                    f.missing_values.push("--format".to_string());
                }
            }
            s if s.starts_with("--format=") => f.format = Some(s["--format=".len()..].to_string()),
            "--out" | "-o" => {
                if i + 1 < args.len() {
                    f.out = Some(args[i + 1].clone());
                    i += 1;
                } else {
                    // The alternation `"--out" | "-o"` is why the sweep's regex missed this one:
                    // worth noting, because the next value-taking flag written with an alias will
                    // be missed the same way if nobody checks the behaviour rather than the shape.
                    f.missing_values.push("--out".to_string());
                }
            }
            s if s.starts_with("--out=") => f.out = Some(s["--out=".len()..].to_string()),
            "--budget" => {
                if i + 1 < args.len() {
                    f.budget = read_value("--budget", &args[i + 1], &mut f.bad_values);
                    i += 1;
                } else {
                    f.missing_values.push("--budget".to_string());
                }
            }
            s if s.starts_with("--budget=") => f.budget = read_value("--budget", &s["--budget=".len()..], &mut f.bad_values),
            "--gods" => {
                if i + 1 < args.len() {
                    if let Some(n) = read_value("--gods", &args[i + 1], &mut f.bad_values) {
                        f.gods = n;
                    }
                    i += 1;
                } else {
                    f.missing_values.push("--gods".to_string());
                }
            }
            s if s.starts_with("--gods=") => {
                if let Some(n) = read_value("--gods", &s["--gods=".len()..], &mut f.bad_values) {
                    f.gods = n;
                }
            }
            s if !s.starts_with('-') => f.positionals.push(s.to_string()),
            other if other.starts_with('-') => f.unknown_flags.push(other.to_string()),
            _ => {}
        }
        i += 1;
    }
    f
}

/// Fetch the custody overlay from the broker (read-only `List` verb via the existing wire — no new
/// verbs, no owner code). Broker down ⇒ `Err(DL1781 note)`: the atlas is still emitted without the
/// overlay (graceful, never blocking — addendum §2.1 / criterion 6).
fn atlas_custody_overlay() -> Result<Json, Diagnostic> {
    let Some(state_dir) = crate::brokerd::resolve_state_dir(None) else {
        return Err(Diagnostic::warning(
            "DL1781",
            "custody overlay unavailable — cannot resolve the broker state directory; atlas emitted without it",
        ));
    };
    // RW 4.70: page by page, so a tree past one frame still gives its overlay.
    match crate::brokerd::list_all(&state_dir) {
        Ok(crate::broker_ipc::Response::Listed { nodes }) => {
            let grants: Vec<Json> = nodes
                .iter()
                .map(|n| {
                    json!({
                        "id": n.id,
                        "parent": n.parent,
                        "state": n.state,
                        "authority": crate::brokerd::spec_to_authority(&n.authority_spec()).render_compact(),
                    })
                })
                .collect();
            Ok(json!({ "grants": grants }))
        }
        Ok(other) => Err(Diagnostic::warning(
            "DL1781",
            format!("custody overlay unavailable — unexpected broker response {other:?}; atlas emitted without it"),
        )),
        Err(e) => Err(Diagnostic::warning(
            "DL1781",
            format!(
                "custody overlay unavailable — broker daemon not reachable ({e}); atlas emitted \
                 without it (start it with `delulu broker start`)"
            ),
        )),
    }
}

/// The rule `refuse_unknown_flags` holds for the shared parser, for `atlas`'s own: an option with no value, a value it
/// cannot read (RW 6.49), and an option nobody understood are each refused, never run on the default.
fn refuse_atlas_flags(cmd: &str, f: &AtlasFlags) -> Option<i32> {
    if !f.missing_values.is_empty() {
        eprintln!("error: `{cmd}` was given options with no value: {}", f.missing_values.join(", "));
        eprintln!("  nothing was done — falling back to the default would ignore what you asked for");
        return Some(2);
    }
    if !f.bad_values.is_empty() {
        eprintln!("error: `{cmd}` was given values it cannot read: {}", f.bad_values.join(", "));
        eprintln!("  nothing was done — falling back to the default would ignore what you asked for");
        return Some(2);
    }
    if !f.unknown_flags.is_empty() {
        eprintln!("error: `{cmd}` does not know these options: {}", f.unknown_flags.join(", "));
        eprintln!("  nothing was done — an option nobody understood is refused, never ignored");
        eprintln!("note: `delulu atlas --help` lists what this command accepts");
        return Some(2);
    }
    None
}

/// `delulu atlas <file|dir> [--format tree|digest|json|dot|mermaid|html] [--out DIR] [--budget N]
/// [--gods N] [--custody] [--json]`.
fn atlas_graph_cmd(args: &[String]) -> i32 {
    let f = parse_atlas_flags(args);
    if let Some(code) = refuse_atlas_flags("atlas", &f) {
        return code;
    }
    let Some(target) = f.positionals.first().cloned() else {
        eprintln!("error: `atlas` needs a file or package directory (e.g. `delulu atlas examples/demo.delulu`)");
        return 2;
    };
    let fmt = if f.json { "json".to_string() } else { f.format.clone().unwrap_or_else(|| "tree".to_string()) };
    let mut atlas = match atlas_from_target(&target, f.gods, f.json) {
        Ok(a) => a,
        Err(c) => return c,
    };
    let budget = f.budget.unwrap_or(delulu_atlas::DEFAULT_BUDGET);

    // `--custody`: overlay broker grant state (read-only awareness). Broker down degrades to a
    // DL1781 note on stderr — the atlas is still emitted without the overlay, never blocked.
    if f.custody {
        match atlas_custody_overlay() {
            Ok(overlay) => atlas.attach_custody(overlay, f.gods),
            Err(note) => {
                let map = SourceMap::new();
                // The note rides stderr even under --json: stdout stays the machine surface.
                eprint!("{}", render_human_with(&note, &map, &palette_stderr()));
            }
        }
    }

    // `--out DIR` writes the agent bundle: ATLAS.md (digest) + atlas.json (+ atlas.html for
    // `--format html`).
    if let Some(dir) = &f.out {
        if let Err(e) = std::fs::create_dir_all(dir) {
            eprintln!("error: cannot create `{dir}`: {e}");
            return 2;
        }
        let md = std::path::Path::new(dir).join("ATLAS.md");
        let js = std::path::Path::new(dir).join("atlas.json");
        if let Err(e) = std::fs::write(&md, atlas.render_digest(budget)) {
            eprintln!("error: cannot write `{}`: {e}", md.display());
            return 2;
        }
        if let Err(e) = std::fs::write(&js, atlas.to_json_string()) {
            eprintln!("error: cannot write `{}`: {e}", js.display());
            return 2;
        }
        let mut wrote = format!("ok: wrote {} and {}", md.display(), js.display());
        if fmt == "html" {
            let ht = std::path::Path::new(dir).join("atlas.html");
            if let Err(e) = std::fs::write(&ht, atlas.render_html()) {
                eprintln!("error: cannot write `{}`: {e}", ht.display());
                return 2;
            }
            wrote = format!("{wrote} and {}", ht.display());
        }
        eprintln!("{}", ok(wrote));
        return 0;
    }

    match fmt.as_str() {
        "tree" => {
            // Colored via the Palette when the stream is a TTY (plain otherwise). The graph body is
            // a stdout human surface.
            print!("{}", colorize_atlas_tree(&atlas.render_tree(), &palette_stdout()));
        }
        "digest" => print!("{}", atlas.render_digest(budget)),
        // The `atlas/1` document is carried INSIDE the envelope (NE-05): the five contract
        // fields come first for a caller that branches on them, and `atlas` is the versioned
        // document, unchanged, additive evolution only. The `--out DIR` bundle still writes the
        // bare `atlas/1` document to `atlas.json`, and `atlas_from_target` reads either spelling.
        "json" => print_success_envelope("atlas", json!({ "atlas": atlas.to_json() })),
        "dot" => print!("{}", atlas.render_dot()),
        "mermaid" => print!("{}", atlas.render_mermaid()),
        "html" => print!("{}", atlas.render_html()),
        other => {
            eprintln!("error: unknown --format `{other}` (tree | digest | json | dot | mermaid | html)");
            return 2;
        }
    }
    0
}

/// Query verbs: `node <name>`, `callers <fn>`, `calls <fn>`, `why <x>`, `path <A> <B>`. Each takes
/// an optional trailing target (file/dir/atlas.json); default is the current directory.
fn atlas_query_cmd(verb: &str, args: &[String]) -> i32 {
    let f = parse_atlas_flags(args);
    // RW 6.49: the query verbs refused nothing — an unknown option, a value-taking one with no value, and a value
    // nobody could read were all ignored, exit 0, though they share the graph command's parser and its rule.
    if let Some(code) = refuse_atlas_flags(&format!("atlas {verb}"), &f) {
        return code;
    }
    let n_query = if verb == "path" { 2 } else { 1 };
    if f.positionals.len() < n_query {
        eprintln!("error: `atlas {verb}` needs {} argument(s){}", n_query, if verb == "path" { " (<A> <B>)" } else { "" });
        return 2;
    }
    let target = f.positionals.get(n_query).cloned().unwrap_or_else(|| ".".to_string());
    let atlas = match atlas_from_target(&target, f.gods, f.json) {
        Ok(a) => a,
        Err(c) => return c,
    };
    let a = &f.positionals[0];
    let b = if verb == "path" { Some(f.positionals[1].as_str()) } else { None };
    if f.json {
        print_success_envelope("atlas", atlas.query_json(verb, a, b));
        return 0;
    }
    let text = match verb {
        "node" => atlas.query_node(a, f.budget),
        "callers" => atlas.query_callers(a, f.budget),
        "calls" => atlas.query_calls(a, f.budget),
        "why" => atlas.query_why(a, f.budget),
        "path" => atlas.query_path(a, b.unwrap_or(""), f.budget),
        // Unreachable today: the only caller matches `verb` against exactly these five literals.
        // It is one edit away from being reachable, though — add a verb at the dispatch site and
        // forget this arm, and the binary panics instead of answering. A crash is not a refusal
        // (P17-F5), so this reports and exits 2 like every other unknown-input path here.
        other => {
            eprintln!("error: unknown atlas query verb `{other}` (node | callers | calls | why | path)");
            return 2;
        }
    };
    print!("{text}");
    0
}

/// Colorize the plain atlas tree via the Palette (A2: node ids + effect rows). A disabled palette
/// returns the text unchanged, keeping non-TTY output byte-identical (determinism, criterion 1).
fn colorize_atlas_tree(text: &str, palette: &Palette) -> String {
    if !palette.is_enabled() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("package ") || trimmed.starts_with("module ") || trimmed.starts_with("fn ") {
            out.push_str(&palette.paint(Role::Heading, line));
        } else if trimmed.starts_with("- ") {
            out.push_str(&palette.paint(Role::Note, line));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// `delulu explain <CODE> [--json]`.
///
/// `--json` was **accepted and then ignored** (verification finding NE-06): the option parser
/// exempted it from the unknown-option refusal and nothing else ever read it, so
/// `delulu explain DL0501 --json` printed prose and exited 0. Two rules of this project's own
/// making were broken at once — "an option nobody understood is refused, never ignored" (it was
/// understood by no one and refused by no one), and "every `--json` command emits one object" —
/// and `explain` sat in `json_contract.rs`'s sweep the whole time, passing, because the sweep only
/// ever drove it to failure.
///
/// The machine channel carries `explain: {code, title, body, disposition, kind}`. `kind` says which
/// of the three registries answered — `"topic"` for a named `E-…` topic, `"code"` for an allocated
/// diagnostic, `"unallocated"` for a code with a recorded disposition — because those are three
/// genuinely different answers and a caller must not have to guess from the prose which it got.
/// `body` and `disposition` are **always present**, `null` where they do not apply: a missing field
/// cannot be told apart from "this tool did not answer" (`docs/for-agents.md` [agents.survey]).
/// `delulu skill [--json]` — print the Agent Skill (P4a, ruling D-V2-28).
///
/// The bytes are `skills/delulu/SKILL.md`, embedded at build time. A harness that vendors the skill
/// reads the file; an agent that has only the binary reads this. Both are the same text by
/// construction, which is the point — a second copy of agent instructions is a second thing to go
/// stale, and this project has watched that happen twice.
fn cmd_skill(rest: &[String]) -> i32 {
    if let Some(bad) = rest.iter().find(|a| a.starts_with('-') && a.as_str() != "--json") {
        eprintln!("error: `skill` does not know the option `{bad}`");
        eprintln!("  nothing was done — an option nobody understood is refused, never ignored");
        return 2;
    }
    if let Some(extra) = rest.iter().find(|a| !a.starts_with('-')) {
        eprintln!("error: `skill` takes no arguments (got `{extra}`)");
        return 2;
    }
    let body = SKILL_MD;
    if rest.iter().any(|a| a == "--json") {
        // The frontmatter split is the format's own: `---` on the first line, the next `---` ends it.
        let (front, md) = split_frontmatter(body);
        print_success_envelope(
            "skill",
            json!({ "skill": {
                "name": front_field(front, "name"),
                "description": front_field(front, "description"),
                "body": md,
                "lines": body.lines().count(),
            } }),
        );
    } else {
        print!("{body}");
    }
    0
}

/// The skill's own text, embedded so `delulu skill` works outside the checkout.
pub(crate) const SKILL_MD: &str = include_str!("../../../skills/delulu/SKILL.md");

/// Split an Agent-Skills document into its YAML frontmatter and its body. Returns `("", whole)` when
/// there is no frontmatter, because a caller must be able to tell "absent" from "empty".
pub(crate) fn split_frontmatter(doc: &str) -> (&str, &str) {
    let Some(rest) = doc.strip_prefix("---\n") else { return ("", doc) };
    match rest.find("\n---\n") {
        // The body is trimmed of the blank line the format puts after the closing marker: a
        // consumer rendering this wants the content, not that blank line.
        Some(i) => (&rest[..i], rest[i + 5..].trim_start_matches('\n')),
        None => ("", doc),
    }
}

/// One frontmatter field's value. Deliberately line-based rather than a YAML parser: the format's
/// required fields are single-line scalars, and pulling in a YAML dependency to read two of them
/// would be supply-chain surface for nothing.
pub(crate) fn front_field<'a>(front: &'a str, key: &str) -> &'a str {
    front.lines().find_map(|l| l.strip_prefix(&format!("{key}:"))).map(str::trim).unwrap_or("")
}

fn cmd_explain(rest: &[String]) -> i32 {
    // `explain` takes no options at all besides `--json`, so anything else flag-shaped is a mistake
    // worth naming rather than skipping past to the first bare word.
    if let Some(bad) = rest.iter().find(|a| a.starts_with('-') && a.as_str() != "--json") {
        eprintln!("error: `explain` does not know the option `{bad}`");
        eprintln!("  nothing was done — an option nobody understood is refused, never ignored");
        eprintln!("note: `delulu explain <CODE>` takes a diagnostic code, e.g. `delulu explain DL0501`");
        return 2;
    }
    let json = rest.iter().any(|a| a == "--json");
    let code = rest.iter().find(|a| !a.starts_with('-')).map(|s| s.trim_start_matches("E-").to_string());
    let Some(code) = code else {
        eprintln!("error: `explain` needs a code, e.g. `delulu explain DL0501`");
        return 2;
    };
    // Named topics (Stage 5 phase 5j): `delulu explain E-REVOKE` states the spec §4.2 revocation
    // latency bound VERBATIM (playbook trap 3 — never "immediate").
    if let Some((title, body)) = delulu_diag::topic_explain(&code) {
        if json {
            print_success_envelope(
                "explain",
                json!({ "explain": {
                    "code": format!("E-{code}"), "title": title, "body": body,
                    "disposition": Json::Null, "kind": "topic",
                } }),
            );
        } else {
            println!("E-{code}: {title}");
            println!("\n{body}");
        }
        return 0;
    }
    match delulu_diag::code_title(&code) {
        Some(title) => {
            if json {
                print_success_envelope(
                    "explain",
                    json!({ "explain": {
                        "code": code, "title": title,
                        "body": delulu_diag::code_explain(&code),
                        "disposition": Json::Null, "kind": "code",
                    } }),
                );
                return 0;
            }
            println!("{code}: {title}");
            // A longer explanation, where one exists (DL13xx foreign codes carry the spec §10
            // honesty caveats verbatim — reachability-not-behavior, link forward to Stage 5).
            if let Some(body) = delulu_diag::code_explain(&code) {
                println!("\n{body}");
            }
            0
        }
        // Not in the registry — but "not a code" and "a code that was deliberately not allocated"
        // are different answers, and only one of them means the reader made a mistake. A code with
        // a recorded disposition is explained; anything else is still an honest dead end.
        None => match delulu_diag::unallocated(&code).filter(|u| u.disposition.is_explainable()) {
            Some(u) => {
                if json {
                    print_success_envelope(
                        "explain",
                        json!({ "explain": {
                            "code": code,
                            "title": format!("{} — this compiler cannot emit it", u.disposition.word()),
                            "body": u.why,
                            "disposition": u.disposition.word(),
                            "kind": "unallocated",
                        } }),
                    );
                    return 0;
                }
                println!("{code}: {} — this compiler cannot emit it", u.disposition.word());
                println!("\n{}", u.why);
                0
            }
            None => {
                eprintln!("error: unknown code `{code}`");
                1
            }
        },
    }
}

fn repl_cmd(rest: &[String]) -> i32 {
    // PS-B-06: every line typed into a REPL is a program run in this process.
    if let Err(code) = crate::breakglass::gate("repl", false, None, None) {
        return code;
    }
    let (_file, opts) = parse_opts(rest);
    // `repl --grants` opened the REPL having ignored the flag (P1-F3); it takes `--grant` only.
    if let Some(code) = refuse_unknown_flags("repl", &opts) {
        return code;
    }
    let mut grants = Grants::default();
    for g in &opts.grants {
        let _ = grants.add(g);
    }
    crate::repl::run(grants)
}

// Silence an unused import in configurations where json! is not exercised.
#[allow(dead_code)]
fn _json_marker() -> Json {
    json!({})
}

/// What a run decided about its driver's provenance.
///
/// D53 made the decision correct and printed it to stderr; C60 was that it went nowhere else. A run
/// that commanded machinery left no durable, queryable evidence of WHICH KEY signed the driver that
/// moved it — the one question an incident actually asks.
pub(crate) struct AdapterProvenance {
    artifact: String,
    /// `verified-pinned` / `verified` / `unsigned` / `unverifiable` / `refused-*`.
    decision: &'static str,
    signer: Option<String>,
    pinned: Option<String>,
}

/// Record a provenance decision in the broker's hash-chained audit log.
///
/// **Deliberately not a new artifact.** The chain, its tamper-evidence, its day-file rotation and
/// its reader (`delulu audit verify|tail|query`) already exist and are already the place an operator
/// looks; C60's real gap was that nothing wrote the adapter decision INTO it. A second format would
/// have been a second thing to verify, and two records of one machine is how they disagree.
///
/// **Refusals are recorded too, and that is the point.** A run that was stopped because the driver
/// was signed by the wrong key is exactly the event worth keeping.
///
/// **There is deliberately NO default sink, and the reason is a property of hash chains.** A chain
/// has exactly one writer: `AuditLog::open` reads the head, then appends against it. The broker is a
/// single long-lived process and satisfies that. `delulu run` is short-lived and many can run at
/// once, so defaulting to the shared `~/.delulu/audit` made every concurrent run a second writer.
/// That is not theoretical — the first version of this function did default there, and the test
/// suite (which runs in parallel) produced a chain that failed `delulu audit verify` with a
/// `prev_hash` break plus two physically interleaved half-lines. An operator naming a sink is
/// choosing one they control; guessing one for them corrupts the log this feature exists to create.
///
/// Returns `Err` when the sink could not be written: asking for a record and silently not getting
/// one is the failure this project refuses everywhere else.
pub(crate) fn record_adapter_provenance(prov: &AdapterProvenance, explicit_dir: Option<&str>) -> Result<(), i32> {
    let Some(dir) = explicit_dir.map(std::path::PathBuf::from) else {
        eprintln!(
            "warning: this driver's provenance decision ({}) was printed but NOT recorded. Pass `--adapter-record <dir>` to keep durable evidence of which key signed the driver that moved the machine.",
            prov.decision
        );
        return Ok(());
    };
    let mut authority = serde_json::Map::new();
    authority.insert("decision".into(), serde_json::json!(prov.decision));
    if let Some(sig) = &prov.signer {
        authority.insert("signer".into(), serde_json::json!(sig));
    }
    if let Some(pin) = &prov.pinned {
        authority.insert("pinned_signer".into(), serde_json::json!(pin));
    }
    let entry = delulu_broker::AuditEntry {
        seq: 0,
        ts: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0),
        actor_node: None,
        action: "adapter.provenance".to_string(),
        target: Some(prov.artifact.clone()),
        authority: Some(serde_json::Value::Object(authority)),
        span: None,
        decision: prov.decision.to_string(),
    };
    let written = delulu_broker::AuditLog::open(&dir).and_then(|mut log| delulu_broker::AuditSink::append(&mut log, entry));
    match written {
        Ok(rec) => {
            eprintln!("adapter: provenance recorded in {} (seq {}, {})", dir.display(), rec.seq, rec.hash);
            Ok(())
        }
        Err(e) => {
            let d = Diagnostic::error(
                "DL1511",
                format!(
                    "this run was told to record its driver's provenance in `{}` and could not ({e}) — a record you asked for and did not get is worse than none, because you would believe you had it",
                    dir.display()
                ),
            );
            eprint!("{}", render_human_with(&d, &SourceMap::new(), &palette_stderr()));
            Err(1)
        }
    }
}

/// The ONE file a hardware driver's name means: the file both verified and started (ADAPTER-SPELL-1).
///
/// The provenance check used to read `--adapter-cmd`'s first word as a path from the working
/// directory, and the spawn gave the same word to the operating system, which looks a bare name up
/// on `PATH` (and, on Windows, in its own directories first). Two spellings of one driver named two
/// files: `--adapter-cmd drive --adapter-signer KEY` verified `./drive` under the pinned key and then
/// started whatever `drive` came first on `PATH`. So the name is resolved here, once — a path (it
/// holds a separator) is made absolute from the working directory; a bare name is looked up on `PATH`
/// by DeluluLang, in its ABSOLUTE directories only (an empty or relative entry means the working
/// directory to a shell, which is another spelling), first executable file wins, with `.exe`
/// appended on Windows where it has no extension — and the caller verifies and starts that absolute
/// file. Links are NOT resolved: a multi-call binary (`sh` → `busybox`) dispatches on the name it is
/// started as, and the read that verifies follows the same link the start does. `None` means nothing
/// resolves, and the caller must not hand the bare name to the OS's own search either.
///
/// What this does not close, named: the file can still be REPLACED between the check and the start
/// by anyone who can write to its directory. The deployment rule for a driver is the one for a
/// grant (`DEPLOYMENT.md` §5): only the operator can write where it lives.
pub(crate) fn resolve_driver(name: &str) -> Option<std::path::PathBuf> {
    let is_path = name.contains('/') || (cfg!(windows) && name.contains('\\'));
    let found = if is_path {
        std::path::absolute(name).ok()
    } else {
        let paths = std::env::var_os("PATH")?;
        std::env::split_paths(&paths).find_map(|dir| {
            if !dir.is_absolute() {
                // An empty or relative PATH entry is the working directory, or a path from it, to a
                // shell; to this lookup it is nothing, so a bare name never quietly means `./name`.
                return None;
            }
            let mut candidates = vec![dir.join(name)];
            if cfg!(windows) && std::path::Path::new(name).extension().is_none() {
                candidates.insert(0, dir.join(format!("{name}.exe")));
            }
            candidates.into_iter().find(|c| is_executable_file(c))
        })
    };
    found.filter(|p| p.is_file())
}

fn is_executable_file(p: &std::path::Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else { return false };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// Verify a hardware adapter's provenance before it is spawned (ruling D52, extended by D53).
///
/// D52 closed the gap D23 named — "an operator-supplied SUBPROCESS with NO signature check" — by
/// applying Stage 6's plugin rule to drivers. D53 closed the hole D52 left, which was that the rule
/// as written answered a weaker question than it appeared to.
///
/// **The rule.** The asymmetry between these is the point:
///
/// - **A signature that is PRESENT but does not verify refuses the run, unconditionally** — whatever
///   the policy flag says. This is the branch a "not required, so don't check" reading would skip,
///   and it is the branch that matters: a signature that fails to verify means these are not the
///   bytes someone signed, whether that is tampering, the wrong key, or a truncated file.
/// - **A signature that is ABSENT is a policy question**, because requiring one everywhere would
///   refuse every driver an operator builds locally. Absent is allowed by default and *disclosed
///   loudly*; `--require-signed-adapter` turns it into a refusal.
/// - **A signature that verifies under a key the operator did not name proves very little.** The
///   `.sig` sits beside the driver and carries its own public key, so anyone who can replace
///   `drive.exe` can replace `drive.exe.sig` with one they signed themselves, and an unpinned check
///   passes. `--adapter-signer <hex>` names the acceptable key; any other signer is DL1510, which
///   is the "wrong-key" case that code has always claimed to cover.
///
/// **What this does NOT do**, stated here so no surface reads more into it:
///
/// - This is still an operator-supplied **subprocess**, not spec §5.4's Verified-class signed
///   plugin loaded into the host.
/// - Signing buys **provenance**, not behaviour: "these are the bytes this key vouched for" says
///   nothing about what the driver does once running. The envelope bounds that, enforced host-side
///   before one byte reaches the driver, and it is unchanged.
/// - Without `--adapter-signer` there is **no trust policy** — the same limit spec §10 states for
///   plugins. Unpinned, `--require-signed-adapter` stops accidents and unsigned drivers; it does
///   not stop an adversary who can write files next to the driver.
/// - Without `--adapter-record <dir>` the verdict is printed and **not kept**, and the run says so.
///   With it, the decision (refusals included) is appended to the broker's hash-chained audit log —
///   ruling D66, closing campaign finding **C60**. There is no default sink: a hash chain has one
///   writer and a short-lived `delulu run` is not one (**C69**).
pub(crate) fn check_adapter_signature(
    prog: &str,
    artifact: Option<&str>,
    require_signed: bool,
    expect_signer: Option<&str>,
) -> (AdapterProvenance, Option<i32>) {
    // Pinning a key is itself a demand for a signature: an operator who names the acceptable signer
    // has not said "unsigned is fine".
    let require_signed = require_signed || expect_signer.is_some();

    // `--adapter-cmd` is a command line, and its first token is not always the driver: an
    // interpreter-hosted driver (`powershell -File drive.ps1`, `python drive.py`) names the
    // INTERPRETER, and verifying that would vouch for the wrong bytes entirely. `--adapter-artifact`
    // is how an operator says which bytes are actually the driver; without it, the first token is
    // the only candidate there is.
    //
    // When nothing resolves to a readable file this does not quietly pass — "the checker could not
    // tell" must never read as "yes".
    let prog = artifact.unwrap_or(prog);
    // Every exit below returns one of these, so no decision path can forget to be recordable.
    let rec = |decision: &'static str, signer: Option<String>| AdapterProvenance {
        artifact: prog.to_string(),
        decision,
        signer,
        pinned: expect_signer.map(str::to_string),
    };
    if !std::path::Path::new(prog).is_file() {
        if require_signed {
            let d = Diagnostic::error(
                "DL1511",
                format!(
                    "the driver's provenance was required, but `{prog}` is not a file this run can \
                     read, so there is nothing to verify — an interpreter-hosted driver names the \
                     interpreter in `--adapter-cmd`, not the driver. Pass `--adapter-artifact \
                     <path>` naming the bytes that were signed"
                ),
            );
            eprint!("{}", render_human_with(&d, &SourceMap::new(), &palette_stderr()));
            return (rec("refused-unverifiable", None), Some(1));
        }
        eprintln!(
            "warning: hardware adapter `{prog}` is not a readable file (an interpreter-hosted \
             driver names the interpreter, not the driver), so its provenance was NOT checked. \
             Pass `--adapter-artifact <path>` to name the driver, or `--require-signed-adapter` to \
             refuse this."
        );
        return (rec("unverifiable", None), None);
    }
    let sig_path = format!("{prog}.sig");
    // ADAPTER-SPELL-1: the first word now resolves to the file that is started, which for an
    // interpreter-hosted driver (`sh driver.sh`, `python drive.py`) is the INTERPRETER. It is almost
    // never signed, and the operator needs the way to name the driver's own bytes.
    let interpreter_hint = if artifact.is_none() {
        " (if it is an interpreter hosting the driver, name the driver's own signed bytes with \
         `--adapter-artifact <path>`)"
    } else {
        ""
    };
    let sig = match std::fs::read(&sig_path) {
        Ok(s) => s,
        Err(_) => {
            if require_signed {
                let d = Diagnostic::error(
                    "DL1511",
                    format!(
                        "hardware adapter `{prog}` has no signature at `{sig_path}`, and this run \
                         requires one — a driver commands physical machinery, so its provenance is \
                         not something this run will assume{interpreter_hint}"
                    ),
                );
                eprint!("{}", render_human_with(&d, &SourceMap::new(), &palette_stderr()));
                return (rec("refused-unsigned", None), Some(1));
            }
            eprintln!(
                "warning: hardware adapter `{prog}` is UNSIGNED (no `{sig_path}`) — its provenance is \
                 unknown{interpreter_hint}. Pass `--require-signed-adapter` to refuse this."
            );
            return (rec("unsigned", None), None);
        }
    };
    let data = match std::fs::read(prog) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: cannot read hardware adapter `{prog}` to verify its signature: {e}");
            return (rec("refused-unreadable", None), Some(2));
        }
    };
    match delulu_runtime::pqc::verify(&data, &sig, delulu_runtime::pqc::Policy::AcceptClassical, false) {
        delulu_runtime::pqc::Verdict::Valid { signer, .. } => match expect_signer {
            // DL1510 covers "tampered, wrong-key, or malformed" (Stage 6 deviation 8). A signature
            // that verifies under a key the operator did not name IS the wrong-key case: these
            // bytes are vouched for by somebody, and not by anybody this run accepts.
            Some(want) if !signer.eq_ignore_ascii_case(want) => {
                let d = Diagnostic::error(
                    "DL1510",
                    format!(
                        "hardware adapter `{prog}` is signed by `{signer}`, and this run accepts \
                         only `{want}` — the signature verifies, which means somebody vouched for \
                         these bytes; it does not mean anybody you named did"
                    ),
                );
                eprint!("{}", render_human_with(&d, &SourceMap::new(), &palette_stderr()));
                (rec("refused-wrong-signer", Some(signer.clone())), Some(1))
            }
            Some(want) => {
                eprintln!("adapter: `{prog}` signature verifies under the pinned key {want}");
                (rec("verified-pinned", Some(signer.clone())), None)
            }
            // Deliberately says what it does NOT mean. An unpinned "verifies" reads as an
            // assurance, and on a `.sig` that travels beside the file it is not one.
            None => {
                eprintln!(
                    "adapter: `{prog}` signature verifies (signer {signer}) — this proves these \
                     bytes were signed by that key, NOT that the key is trusted. Pass \
                     `--adapter-signer {signer}` to make this run refuse any other signer."
                );
                (rec("verified", Some(signer.clone())), None)
            }
        },
        // Present and bad: refused REGARDLESS of `require_signed`. Stage-6 deviation 8's rule.
        delulu_runtime::pqc::Verdict::Invalid { reason } => {
            let d = Diagnostic::error(
                "DL1510",
                format!(
                    "hardware adapter `{prog}` carries a signature that does not verify: {reason} — \
                     these are not the bytes that were signed, and the driver is not started"
                ),
            );
            eprint!("{}", render_human_with(&d, &SourceMap::new(), &palette_stderr()));
            (rec("refused-bad-signature", None), Some(1))
        }
        delulu_runtime::pqc::Verdict::Refused { code, reason } => {
            let d = Diagnostic::error(code, format!("hardware adapter `{prog}`: {reason}"));
            eprint!("{}", render_human_with(&d, &SourceMap::new(), &palette_stderr()));
            (rec("refused-policy", None), Some(1))
        }
    }
}

/// P8-02: a Verified driver's provenance and proof, from ONE read of its bytes. The `.dpx` is read once;
/// its embedded signature (over the manifest and the DIR) must verify under the key the operator pinned
/// (`--adapter-signer`: DL1510 for another key or a signature that does not verify, DL1511 for none);
/// it must be a Verified plugin of the supported API (DL1507, and a Contained one is refused — a driver
/// is code the host can read); and its DIR is replayed through the checker (`step5_verified`, DL1504).
/// The DIR returned is the one those checks were made on — interpreted from the bytes verified, so no
/// file is started by name and D-V2-50's check-then-start window does not exist for it. The decision
/// is recorded (C60) before a refusal is acted on, as a process driver's is.
pub(crate) fn load_dpx_driver(file: &str, pin: &str, record: Option<&str>) -> Result<delulu_check::Dir, i32> {
    let refuse = |code: &'static str, message: String| {
        let d = Diagnostic::error(code, message);
        eprint!("{}", render_human_with(&d, &SourceMap::new(), &palette_stderr()));
    };
    let rec = |decision: &'static str, signer: Option<String>| AdapterProvenance {
        artifact: file.to_string(),
        decision,
        signer,
        pinned: Some(pin.to_string()),
    };
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: {}", unreadable(&file, &e));
            record_adapter_provenance(&rec("refused-unreadable", None), record)?;
            return Err(2);
        }
    };
    use delulu_runtime::PluginEngine as _;
    let art = match delulu_wasm::WasmPluginEngine::new().read_artifact(&bytes) {
        Ok(a) => a,
        Err(e) => {
            record_adapter_provenance(&rec("refused-container", None), record)?;
            refuse(e.code, format!("hardware driver `{file}`: {}", e.message));
            return Err(1);
        }
    };
    // Provenance first: a driver nobody the operator named vouched for is not replayed at all.
    let status = delulu_runtime::verify_signature(&art.manifest, art.dir.as_deref(), art.sig.as_deref());
    let refusal = match &status {
        delulu_runtime::SignatureStatus::Valid { signer } if signer.eq_ignore_ascii_case(pin) => None,
        delulu_runtime::SignatureStatus::Valid { signer } => Some((
            "refused-wrong-signer",
            Some(signer.clone()),
            "DL1510",
            format!(
                "hardware driver `{file}` is signed by `{signer}`, and this run accepts only `{pin}` — the \
                 signature verifies, which means somebody vouched for these bytes; it does not mean anybody you named did"
            ),
        )),
        delulu_runtime::SignatureStatus::Invalid { reason } => Some((
            "refused-bad-signature",
            None,
            "DL1510",
            format!("hardware driver `{file}` carries a signature that does not verify: {reason} — it is not interpreted"),
        )),
        delulu_runtime::SignatureStatus::Unsigned => Some((
            "refused-unsigned",
            None,
            "DL1511",
            format!(
                "hardware driver `{file}` carries no signature, and a Verified driver is always pinned to its signer — \
                 sign it (`delulu plugin build --sign KEY`)"
            ),
        )),
    };
    if let Some((decision, signer, code, message)) = refusal {
        record_adapter_provenance(&rec(decision, signer), record)?;
        refuse(code, message);
        return Err(1);
    }
    let proved = delulu_runtime::plugin::step1_container_api(&art, delulu_runtime::PLUGIN_API_SUPPORTED).and_then(|class| {
        delulu_runtime::plugin::step2_class(class, delulu_runtime::PluginClass::Verified)?;
        delulu_runtime::step5_verified(&art)
    });
    match proved {
        Ok(v) => {
            record_adapter_provenance(&rec("verified-pinned", Some(pin.to_ascii_lowercase())), record)?;
            eprintln!("adapter: `{file}` is signed by the pinned key {pin} and re-proves as a Verified driver");
            Ok(v.dir)
        }
        Err(e) => {
            record_adapter_provenance(&rec("refused-proof", Some(pin.to_ascii_lowercase())), record)?;
            refuse(e.code, format!("hardware driver `{file}`: {}", e.message));
            Err(1)
        }
    }
}

#[cfg(test)]
mod suggestion_tests {
    use super::*;

    #[test]
    fn an_obvious_typo_gets_the_command_it_meant() {
        for (typed, want) in [
            ("chekc", "check"),
            ("cheeck", "check"),
            ("buidl", "build"),
            ("athority", "authority"),
            ("authorty", "authority"),
            ("fmtt", "fmt"),
            ("doctro", "doctor"),
            ("pluging", "plugin"),
            ("expalin", "explain"),
        ] {
            assert_eq!(nearest_subcommand(typed), Some(want), "`{typed}` should suggest `{want}`");
        }
    }

    /// Declining to guess is a feature, and it is the half that is easy to get wrong.
    ///
    /// A confident wrong suggestion is *followed*. `package` is a real word a person might type
    /// expecting it to exist, and the nearest real command is nothing like it — printing
    /// "did you mean `add`?" would send them somewhere unrelated with more confidence than the
    /// tool has any right to.
    #[test]
    fn a_word_that_is_not_nearly_a_command_gets_no_guess() {
        for typed in ["package", "install", "compile", "wibble", "xyzzy", "start", "publishh-all"] {
            assert_eq!(nearest_subcommand(typed), None, "`{typed}` should get no suggestion");
        }
    }

    /// A short word is mostly its own length, so two edits is most of it. Without a proportional
    /// budget, `run` → `new` (distance 2) would be offered as a correction of a command that is
    /// itself spelled correctly.
    #[test]
    fn the_budget_scales_with_length_so_short_words_are_not_over_corrected() {
        assert_eq!(nearest_subcommand("run"), Some("run"), "an exact short name is itself");
        assert_eq!(edit_distance("run", "new"), 3);
        assert_eq!(edit_distance("add", "and"), 1);
        // `rnu` is one transposition from `run`, which Levenshtein counts as two edits — over the
        // budget for a three-character word, and deliberately so.
        assert_eq!(nearest_subcommand("rnu"), None);
    }

    #[test]
    fn the_distance_is_counted_in_chars_not_bytes() {
        // Multi-byte input must not be scored by its UTF-8 length.
        assert_eq!(edit_distance("chëck", "check"), 1);
        assert_eq!(edit_distance("", "check"), 5);
        assert_eq!(edit_distance("check", "check"), 0);
    }

    #[test]
    fn every_real_subcommand_suggests_itself() {
        for c in SUBCOMMANDS {
            assert_eq!(nearest_subcommand(c), Some(*c), "`{c}` is a real command");
        }
    }
}

#[cfg(test)]
mod wasm_fault_code_tests {
    use super::wasm_fault_code;

    /// A WASM refusal is labelled with the code it carries, whichever registered one it is — the first in the message —
    /// and DL0904 when it carries none. A list of nine called a guard's DL1410, a seal's DL1413 and an artifact's DL1202
    /// (ARTIFACT-CLAIM-1) DL0904 (2026-10-21).
    #[test]
    fn a_wasm_refusal_is_labelled_with_the_code_it_carries() {
        for (msg, code) in [
            ("WASM trap: DL0703: `console` was not granted to this program — pass `--grant console`", "DL0703"),
            ("WASM trap: DL0901: integer overflow", "DL0901"),
            ("WASM trap: DL1403: lease `g_x` was revoked by audit seq 42", "DL1403"),
            ("WASM trap: DL1410: `declassify:K` is guarded — request access with `delulu guard request`", "DL1410"),
            ("WASM trap: DL1413: sealed by the owner", "DL1413"),
            ("WASM trap: DL1202: the artifact performed `Write`, an effect its manifest does not declare", "DL1202"),
            ("WASM trap: DL0904: path `../x` escapes the granted scope", "DL0904"),
            ("root handle 3 is not the root capability", "DL0904"),
            // Not a registered code, then a registered one: the registered one.
            ("WASM trap: DL9999 is no code; DL0903: out of bounds", "DL0903"),
        ] {
            assert_eq!(wasm_fault_code(msg), code, "{msg}");
        }
    }
}

#[cfg(test)]
mod audit_dir_tests {
    use super::*;
    use std::ffi::OsString;
    use std::path::PathBuf;

    /// F-CUSTODY-2: with `DELULU_STATE_DIR` set, `audit` defaults to THAT broker's `<state>/audit`,
    /// not the global `~/.delulu/audit`, so `audit verify` reads the same chain the broker wrote and
    /// cannot report a confident `ok` for an unrelated store. The pure resolver is exercised directly
    /// so no process-global env is mutated (which would race the parallel harness).
    #[test]
    fn a_set_state_dir_redirects_the_default_audit_log() {
        // State dir set → `<state>/audit` wins, whatever HOME is.
        assert_eq!(
            audit_dir_from(Some(OsString::from("/srv/sat0")), Some(OsString::from("/home/op"))),
            Some(PathBuf::from("/srv/sat0").join("audit"))
        );
    }

    #[test]
    fn no_state_dir_falls_back_to_the_home_default() {
        assert_eq!(
            audit_dir_from(None, Some(OsString::from("/home/op"))),
            Some(PathBuf::from("/home/op").join(".delulu").join("audit"))
        );
        // Neither known → no default; the caller then demands an explicit `--dir`.
        assert_eq!(audit_dir_from(None, None), None);
    }
}

#[cfg(test)]
mod plugin_why_tests {
    use super::*;

    #[test]
    fn criterion10_verified_why_traverses_the_real_chain_to_the_primitive_op() {
        // CRITERION 10 (Verified half): `why <Effect> <verified.dpx>` follows the plugin's OWN facts
        // from an export through its callees to the function that performs the primitive op.
        let src = "module reader\n\
            fn slurp(fs: Cap[FsRead], p: Str) -> Result[Str, IoErr] ! {Read} { fs.read_text(p) }\n\
            pub fn scan(fs: Cap[FsRead], p: Str) -> Result[Str, IoErr] ! {Read} { slurp(fs, p) }\n";
        let checked = check_source(0, src);
        assert!(!checked.has_errors(), "{:?}", checked.diagnostics);
        let facts: std::collections::BTreeMap<String, delulu_check::FnFacts> =
            checked.result.facts.iter().map(|(k, v)| (k.clone(), v.clone())).collect();

        let chain = plugin_why_chain(&facts, "scan", "Read");
        assert_eq!(chain, vec!["scan".to_string(), "slurp".to_string()], "export → helper → primitive");
        // The origin (last) performs Read but no callee of it performs Read — it IS the primitive op.
        let origin = chain.last().unwrap();
        assert!(facts[origin].effects.iter().any(|e| e.name() == "Read"), "the origin performs the effect");
        assert!(
            !facts[origin].callees.iter().any(|c| facts.get(c).is_some_and(|f| f.effects.iter().any(|e| e.name() == "Read"))),
            "the origin calls nothing that performs Read — it is the primitive site"
        );
    }

    #[test]
    fn plugin_why_chain_is_cycle_safe() {
        // The visited set makes a mutually-recursive chain terminate rather than loop forever.
        let src = "module m\n\
            fn a(fs: Cap[FsRead]) -> Result[Str, IoErr] ! {Read} { let _r = b(fs)\n fs.read_text(\"x\") }\n\
            fn b(fs: Cap[FsRead]) -> Result[Str, IoErr] ! {Read} { a(fs) }\n";
        let checked = check_source(0, src);
        assert!(!checked.has_errors(), "{:?}", checked.diagnostics);
        let facts: std::collections::BTreeMap<String, delulu_check::FnFacts> =
            checked.result.facts.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let chain = plugin_why_chain(&facts, "a", "Read"); // must terminate
        assert!(chain.first().map(String::as_str) == Some("a"));
        assert!(chain.len() <= facts.len() + 1, "a cycle never revisits a node");
    }

    #[test]
    fn authority_plugins_array_extracts_load_call_sites() {
        // The `plugins` array (spec §6) is built by walking the AST for `load(host, "path", grant)`
        // call sites. Parsing is enough (no type-check needed for the walk), so we exercise the
        // extraction directly: the literal path and the literal grant effects are pulled out.
        let src = "module host\n\
            fn main(root: Root) ! {Load, Read} { \
             let h = root.plugin_host()\n \
             let p = load(h, \"reader.dpx\", Grant { effects: [\"Read\", \"Net\"] })? }\n";
        let (module, _diags) = delulu_syntax::parse_file(0, src);
        let mut loads = Vec::new();
        for item in &module.items {
            if let delulu_syntax::ast::Item::Fn(f) = item {
                collect_plugin_loads(&f.body, &mut loads);
            }
        }
        assert_eq!(loads.len(), 1, "one load call site found");
        assert_eq!(loads[0].path.as_deref(), Some("reader.dpx"), "the literal path is extracted");
        assert_eq!(loads[0].grant_effects, vec!["Read".to_string(), "Net".to_string()], "the grant effects are extracted");
    }
}

#[cfg(test)]
mod secret_to_tests {
    use super::*;

    /// P9-04 (d), D-V2-133: a grant line's audience reaches the node as `NAME@host:port` pairs, and a lease's pairs come
    /// back as the same audiences — the round trip a `--broker daemon` run and a `run --lease` make. A pair that names a
    /// secret the node does not hold, or an origin the egress client would refuse, comes back as no reach at all.
    #[test]
    fn a_secrets_audience_survives_the_trip_through_a_node() {
        let mut g = Grants::default();
        for line in ["secret:K@api.example.com,b.example.com:8443=v", "secret:P=v", "net=api.example.com"] {
            g.add(line).unwrap();
        }
        let spec = authority_spec_from_grants(&g, "t");
        assert_eq!(spec.secret_to, ["K@api.example.com:443", "K@b.example.com:8443"], "sorted, canonical, P sent nowhere");
        assert_eq!(spec.secrets, ["K", "P"]);
        let back = secret_audiences_of(&spec.secrets, &spec.secret_to);
        assert_eq!(back.get("K"), g.secret_audiences.get("K"), "the same audience, in the egress client's own type");
        assert!(!back.contains_key("P"), "no pair, no audience: the bottom");
        let odd = ["J@api.example.com:443".to_string(), "K".to_string(), "K@API.example.com".to_string(), "K@x/y".to_string()];
        assert!(secret_audiences_of(&["K".to_string()], &odd).is_empty(), "an orphan, a bare name and refused spellings: none");
        // And the broker's own canonical form of that spec keeps every pair (each beside its name).
        let auth = crate::brokerd::spec_to_authority(&spec);
        assert_eq!(auth.scopes.secret_to.len(), 2);
        assert_eq!(crate::brokerd::authority_spec_of(&auth).secret_to, spec.secret_to, "authority -> wire keeps them");
        // A lease's node gives its run those audiences (beside broker-handle names, invariant 23).
        let info = crate::broker_ipc::NodeInfo {
            secrets: spec.secrets.clone(),
            secret_to: spec.secret_to.clone(),
            ..Default::default()
        };
        let leased = grants_from_lease(&info, HashMap::new());
        assert_eq!(
            leased.secret_audiences.get("K"),
            g.secret_audiences.get("K"),
            "a leased run's grants carry the node's audience"
        );
        assert_eq!(leased.secrets.get("K").map(String::as_str), Some(""), "a name, never a value");
    }
}
