//! The canonical compile-time package manifest (`delulu.toml`), Stage 2 §3.2.
//!
//! This is the *checker's* view of a manifest, and [`read_declared`] is what a run, a test and a deployment read of it: one
//! TOML parse behind both, so the two never disagree about what a package may do (MANIFEST-READ-1). It models
//! `[package]`, `[authority]`, `[dependencies]`, and per-dependency authority pins, and it is a
//! **pure** function of source text (no code runs at resolution time — spec §3.3). Malformed input
//! becomes diagnostics (DL1004), never a panic.

use delulu_diag::{Diagnostic, FileId, Span};

/// A package is an executable (`bin`, has `fn main`), a library (`lib`), or — Stage 6 — a
/// runtime-loadable plugin (`plugin`, must expose **no** `fn main`; spec §2.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageKind {
    Bin,
    Lib,
    Plugin,
}

impl PackageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PackageKind::Bin => "bin",
            PackageKind::Lib => "lib",
            PackageKind::Plugin => "plugin",
        }
    }
}

/// A declared authority ceiling: effects plus per-kind scope lists. Used both for a package's own
/// `[authority]` and for a dependency's authority *pin* (`[dependencies.<name>.authority]`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthoritySpec {
    pub effects: Vec<String>,
    pub fs_read: Vec<String>,
    pub fs_write: Vec<String>,
    pub net: Vec<String>,
    pub secrets: Vec<String>,
}

/// Where a dependency's source lives. `git` fetching is out of scope this round (see §11); a git
/// source is parsed and validated (rev/tag presence, DL1007) but resolution is deferred.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DepSource {
    Path(String),
    Git { url: String, rev: Option<String>, tag: Option<String> },
}

/// One `[dependencies]` entry: a name, a source, and (per §3.2) an authority pin — the consumer's
/// declared ceiling for this dependency. A missing pin is itself DL1001, enforced at resolution.
#[derive(Clone, Debug)]
pub struct Dependency {
    pub name: String,
    pub source: DepSource,
    pub pin: Option<AuthoritySpec>,
}

/// A parsed `delulu.toml`.
#[derive(Clone, Debug)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub kind: PackageKind,
    /// The language edition the package is written against (`[package] language = "1.x"`, spec
    /// §2.2). `None` means the package pins nothing and is read at the toolchain's own edition —
    /// the back-compatible default for every manifest written before 1.0.
    pub language: Option<String>,
    pub authority: AuthoritySpec,
    /// Dependencies, sorted by name for deterministic resolution and hashing.
    pub dependencies: Vec<Dependency>,
    /// Original manifest bytes, retained for `content_hash` (lockfile §4.4).
    pub raw: String,
    /// The file id in the caller's source map (for diagnostic spans).
    pub file: FileId,
}

impl Manifest {
    /// Parse a manifest. Structural/semantic problems become DL1004 diagnostics with a coarse span.
    /// Returns `Some(manifest)` when the required `[package]` fields are present, together with any
    /// diagnostics (which may be non-empty even on success, e.g. an unknown `kind`).
    pub fn parse(src: &str, file: FileId) -> (Option<Manifest>, Vec<Diagnostic>) {
        let mut diags = Vec::new();
        let table: toml::Table = match src.parse() {
            Ok(t) => t,
            Err(e) => {
                let span = e.span().map(|r| Span::new(file, r.start as u32, r.end as u32)).unwrap_or(Span::new(file, 0, 0));
                diags.push(
                    Diagnostic::error("DL1004", format!("could not parse `delulu.toml`: {}", e.message()))
                        .with_span(span, "TOML syntax error here"),
                );
                return (None, diags);
            }
        };

        let pkg = table.get("package").and_then(|v| v.as_table());
        let name = pkg.and_then(|p| p.get("name")).and_then(|v| v.as_str()).map(str::to_string);
        let version = pkg.and_then(|p| p.get("version")).and_then(|v| v.as_str()).map(str::to_string);
        let kind_str = pkg.and_then(|p| p.get("kind")).and_then(|v| v.as_str());

        let (Some(name), Some(version)) = (name, version) else {
            diags.push(
                Diagnostic::error("DL1004", "`delulu.toml` is missing required `[package] name`/`version`")
                    .with_span(section_span(src, file, "package"), "expected `[package]` with `name` and `version`"),
            );
            return (None, diags);
        };

        // It is printed in every report and written into locks, grants and paths.
        let word = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c));
        for (key, s) in [("name", &name), ("version", &version)] {
            if !word(s) {
                diags.push(
                    Diagnostic::error(
                        "DL1004",
                        format!("`[package] {key}` must be letters, digits, `-`, `_`, `.` or `+`, found {s:?}"),
                    )
                    .with_span(key_span(src, file, key), "here"),
                );
            }
        }

        // `kind` is honored when present; a missing kind defaults to `bin` (back-compat with
        // Stage-1 manifests that predate the field) rather than failing the build.
        let kind = match kind_str {
            Some("lib") => PackageKind::Lib,
            Some("plugin") => PackageKind::Plugin,
            Some("bin") | None => PackageKind::Bin,
            Some(other) => {
                diags.push(
                    Diagnostic::error("DL1004", format!("unknown package kind `{other}` (expected `bin`, `lib`, or `plugin`)"))
                        .with_span(key_span(src, file, "kind"), "here"),
                );
                PackageKind::Bin
            }
        };

        for (key, wrong) in mistakes(&table) {
            diags.push(Diagnostic::error("DL1004", wrong).with_span(key_span(src, file, &key), "here"));
        }
        let authority = parse_authority(table.get("authority").and_then(|v| v.as_table()));

        let mut dependencies = Vec::new();
        if let Some(deps) = table.get("dependencies").and_then(|v| v.as_table()) {
            for (dep_name, val) in deps {
                match parse_dependency(dep_name, val) {
                    Ok(dep) => dependencies.push(dep),
                    Err(msg) => diags.push(
                        Diagnostic::error("DL1004", msg).with_span(key_span(src, file, dep_name), "in this dependency entry"),
                    ),
                }
            }
        }
        dependencies.sort_by(|a, b| a.name.cmp(&b.name));

        let language = pkg.and_then(|p| p.get("language")).and_then(|v| v.as_str()).map(str::to_string);
        if let Some(edition) = &language {
            if let Err(msg) = validate_edition(edition) {
                diags.push(Diagnostic::error("DL1004", msg).with_span(key_span(src, file, "language"), "here"));
            }
        }

        let manifest = Manifest { name, version, kind, language, authority, dependencies, raw: src.to_string(), file };
        (Some(manifest), diags)
    }

    /// Byte span of the `effects` line under `[authority]` (for DL1009), or the file start.
    pub fn effects_span(&self) -> Span {
        key_span(&self.raw, self.file, "effects")
    }

    /// Byte span of the `secrets` line under `[authority]` (for DL1009's secret half), or the file
    /// start. A package that declares no `secrets` at all has no such line, and the span falls back
    /// to the file start — which is the right place to point when the fix is to *add* the key.
    pub fn secrets_span(&self) -> Span {
        key_span(&self.raw, self.file, "secrets")
    }

    /// Byte span of the `[package] language` line (for DL1802), or the file start.
    pub fn language_span(&self) -> Span {
        key_span(&self.raw, self.file, "language")
    }

    /// DL1802 (spec §2.2): a package declaring a NEWER language edition than the toolchain speaks
    /// is refused. The repair is exact — upgrade the toolchain — because the alternative (compiling
    /// it anyway at the older edition) would silently reinterpret code written for newer rules.
    ///
    /// An OLDER edition is fine: minors are strictly additive (invariant 43), so a 1.0 package
    /// still means what it said under a 1.4 toolchain. Only the future is refused.
    pub fn edition_check(&self, toolchain: &str) -> Option<Diagnostic> {
        let declared = self.language.as_deref()?;
        let (dmaj, dmin) = parse_edition(declared)?;
        let (tmaj, tmin) = parse_edition(toolchain)?;
        if (dmaj, dmin) <= (tmaj, tmin) {
            return None;
        }
        Some(
            Diagnostic::error(
                "DL1802",
                format!(
                    "package `{}` declares language edition `{declared}`, but this toolchain speaks \
                     `{toolchain}`",
                    self.name
                ),
            )
            .with_span(self.language_span(), "this edition is newer than the toolchain")
            .with_arg("declared", declared.to_string())
            .with_arg("toolchain", toolchain.to_string()),
        )
    }

    /// Byte span of a dependency's `[dependencies.<name>` header, or `[dependencies]`.
    pub fn dep_span(&self, dep: &str) -> Span {
        let needle = format!("dependencies.{dep}");
        if let Some(off) = self.raw.find(&needle) {
            return line_span_at(&self.raw, self.file, off);
        }
        if let Some(off) = self.raw.find(dep) {
            return line_span_at(&self.raw, self.file, off);
        }
        section_span(&self.raw, self.file, "dependencies")
    }
}

/// What a key of a manifest's table holds.
#[derive(Clone, Copy)]
enum Holds {
    Strings,
    Text,
    Flag,
    Count,
}

/// The tables this toolchain reads for what a package may do, and every key of each. A key nobody reads, or one that holds
/// another kind of value, is refused (MANIFEST-READ-1, D-V2-250): `nett = ["good.com"]` or `net = "good.com"` in a pin read as a
/// pin that says nothing about hosts, and one that says nothing allows any.
const AUTHORITY_KEYS: &[(&str, Holds)] = &[
    ("effects", Holds::Strings),
    ("net", Holds::Strings),
    ("secrets", Holds::Strings),
    ("fs.read", Holds::Strings),
    ("fs.write", Holds::Strings),
    ("foreign.c", Holds::Strings),
    ("foreign.python", Holds::Strings),
    ("exec.native", Holds::Flag),
];
const PIN_KEYS: &[(&str, Holds)] = &[
    ("effects", Holds::Strings),
    ("net", Holds::Strings),
    ("secrets", Holds::Strings),
    ("fs.read", Holds::Strings),
    ("fs.write", Holds::Strings),
];
const TEST_KEYS: &[(&str, Holds)] = &[("effects", Holds::Strings), ("fs.read", Holds::Strings)];
const PLUGIN_KEYS: &[(&str, Holds)] = &[("allow", Holds::Strings)];
const ACTOR_KEYS: &[(&str, Holds)] = &[("mailbox", Holds::Count), ("overflow", Holds::Text)];

/// What is wrong with the keys of `value`, the table named `at`: each `(the key, in words)`.
fn misread(at: &str, value: &toml::Value, keys: &[(&str, Holds)], out: &mut Vec<(String, String)>) {
    fn walk(at: &str, prefix: &str, t: &toml::Table, keys: &[(&str, Holds)], out: &mut Vec<(String, String)>) {
        for (k, v) in t {
            let name = format!("{prefix}{k}");
            // `"fs.read"` in quotes is another key than `fs.read` to TOML, and nothing reads it: in a pin it limited nothing.
            if k.contains('.') && keys.iter().any(|(n, _)| *n == name) {
                out.push((k.clone(), format!("`\"{k}\"` in {at} is read by nothing: write it without the quotes, `{k} = …`")));
                continue;
            }
            if let Some((_, holds)) = keys.iter().find(|(n, _)| *n == name) {
                let (right, kind) = match holds {
                    Holds::Strings => {
                        (v.as_array().is_some_and(|a| a.iter().all(|x| x.is_str())), "a list of strings, `[\"…\"]`")
                    }
                    Holds::Text => (v.is_str(), "a string"),
                    Holds::Flag => (v.is_bool(), "`true` or `false`"),
                    Holds::Count => (v.as_integer().is_some_and(|n| n >= 0), "a whole number"),
                };
                if !right {
                    out.push((k.clone(), format!("`{name}` in {at} must be {kind}")));
                }
            } else if let Some(inner) = v.as_table().filter(|_| keys.iter().any(|(n, _)| n.starts_with(&format!("{name}.")))) {
                walk(at, &format!("{name}."), inner, keys, out);
            } else {
                let known = keys.iter().map(|(n, _)| format!("`{n}`")).collect::<Vec<_>>().join(", ");
                out.push((k.clone(), format!("`{name}` is not a key of {at}, which has {known}")));
            }
        }
    }
    match value.as_table() {
        Some(t) => walk(at, "", t, keys, out),
        None => out.push((at.trim_matches(['[', ']']).to_string(), format!("{at} must be a table"))),
    }
}

/// Every mistake in the tables that say what a package may do ([`misread`]).
fn mistakes(table: &toml::Table) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (name, keys) in
        [("authority", AUTHORITY_KEYS), ("test-authority", TEST_KEYS), ("plugins", PLUGIN_KEYS), ("actors", ACTOR_KEYS)]
    {
        if let Some(v) = table.get(name) {
            misread(&format!("[{name}]"), v, keys, &mut out);
        }
    }
    // `[plugin]` is a plugin package's own table. In any other it was read by nobody, and `allow` under it pinned nothing.
    let kind = table.get("package").and_then(|p| p.get("kind")).and_then(|k| k.as_str());
    if table.contains_key("plugin") && kind != Some("plugin") {
        let words =
            "[plugin] is the table of a package of `kind = \"plugin\"`; the artifacts a program may load are `[plugins] allow`";
        out.push(("plugin".to_string(), words.to_string()));
    }
    for (dep, v) in table.get("dependencies").and_then(|d| d.as_table()).into_iter().flatten() {
        if let Some(pin) = v.as_table().and_then(|t| t.get("authority")) {
            misread(&format!("the `authority` of dependency `{dep}`"), pin, PIN_KEYS, &mut out);
        }
    }
    out
}

/// What the commands that run, test and deploy read of a `delulu.toml` or an environment profile. ONE reader, TOML's own: a
/// run read its manifest line by line, so it took a table written inside a string for the table, a comment for a scope, and
/// an array on several lines for nothing (MANIFEST-READ-1).
#[derive(Clone, Debug, Default)]
pub struct Declared {
    pub name: Option<String>,
    pub authority: AuthoritySpec,
    pub foreign_c: Vec<String>,
    pub foreign_python: Vec<String>,
    pub exec_native: bool,
    pub mailbox: Option<u64>,
    pub overflow: Option<String>,
    pub plugins_allow: Vec<String>,
    /// `[test-authority]`: the effects a test may declare, and the folders it may read.
    pub tests: AuthoritySpec,
}

/// Read `src`, or say in words why it cannot be read. Nothing is permitted by a manifest that is wrong.
pub fn read_declared(src: &str) -> Result<Declared, String> {
    let table: toml::Table = src.parse().map_err(|e: toml::de::Error| e.message().to_string())?;
    if let Some((_, wrong)) = mistakes(&table).into_iter().next() {
        return Err(wrong);
    }
    let of = |name: &str| table.get(name).and_then(|v| v.as_table());
    let foreign = of("authority").and_then(|a| a.get("foreign")).and_then(|v| v.as_table());
    let exec = of("authority").and_then(|a| a.get("exec")).and_then(|v| v.as_table());
    Ok(Declared {
        name: of("package").and_then(|p| p.get("name")).and_then(|v| v.as_str()).map(str::to_string),
        authority: parse_authority(of("authority")),
        foreign_c: arr_of_str(foreign.and_then(|f| f.get("c"))),
        foreign_python: arr_of_str(foreign.and_then(|f| f.get("python"))),
        exec_native: exec.and_then(|e| e.get("native")).and_then(|v| v.as_bool()).unwrap_or(false),
        mailbox: of("actors").and_then(|a| a.get("mailbox")).and_then(|v| v.as_integer()).and_then(|n| u64::try_from(n).ok()),
        overflow: of("actors").and_then(|a| a.get("overflow")).and_then(|v| v.as_str()).map(str::to_string),
        plugins_allow: arr_of_str(of("plugins").and_then(|p| p.get("allow"))),
        tests: parse_authority(of("test-authority")),
    })
}

fn parse_authority(table: Option<&toml::Table>) -> AuthoritySpec {
    let mut a = AuthoritySpec::default();
    let Some(t) = table else { return a };
    a.effects = arr_of_str(t.get("effects"));
    a.net = arr_of_str(t.get("net"));
    a.secrets = arr_of_str(t.get("secrets"));
    // `fs.read` / `fs.write` arrive as a nested `fs` table (dotted keys) in TOML.
    if let Some(fs) = t.get("fs").and_then(|v| v.as_table()) {
        a.fs_read = arr_of_str(fs.get("read"));
        a.fs_write = arr_of_str(fs.get("write"));
    }
    a
}

fn parse_dependency(name: &str, val: &toml::Value) -> Result<Dependency, String> {
    let t = val.as_table().ok_or_else(|| format!("dependency `{name}` must be a table (e.g. `{{ path = \"...\" }}`)"))?;
    let source = if let Some(p) = t.get("path").and_then(|v| v.as_str()) {
        DepSource::Path(p.to_string())
    } else if let Some(url) = t.get("git").and_then(|v| v.as_str()) {
        DepSource::Git {
            url: url.to_string(),
            rev: t.get("rev").and_then(|v| v.as_str()).map(str::to_string),
            tag: t.get("tag").and_then(|v| v.as_str()).map(str::to_string),
        }
    } else {
        return Err(format!("dependency `{name}` needs a `path` or `git` source"));
    };
    let pin = t.get("authority").and_then(|v| v.as_table()).map(|a| parse_authority(Some(a)));
    Ok(Dependency { name: name.to_string(), source, pin })
}

fn arr_of_str(v: Option<&toml::Value>) -> Vec<String> {
    v.and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

// ----- coarse span helpers (manifest diagnostics are line-granular by design) --------------------

fn line_span_at(src: &str, file: FileId, off: usize) -> Span {
    let start = src[..off].rfind('\n').map(|n| n + 1).unwrap_or(0);
    let end = src[off..].find('\n').map(|n| off + n).unwrap_or(src.len());
    Span::new(file, start as u32, end as u32)
}

/// A language edition is `MAJOR.MINOR` (spec §2.2). Returns `None` for anything else, which the
/// caller treats as "cannot compare" rather than as satisfied.
fn parse_edition(s: &str) -> Option<(u32, u32)> {
    let (maj, min) = s.split_once('.')?;
    Some((maj.trim().parse().ok()?, min.trim().parse().ok()?))
}

/// A declared edition must be well-formed. A malformed one is DL1004 at parse time: silently
/// ignoring it would leave the package unpinned while its author believed it was pinned.
fn validate_edition(s: &str) -> Result<(), String> {
    match parse_edition(s) {
        Some(_) => Ok(()),
        None => Err(format!("`[package] language` must be a `MAJOR.MINOR` edition such as \"1.0\", found \"{s}\"")),
    }
}

fn key_span(src: &str, file: FileId, key: &str) -> Span {
    match src.find(key) {
        Some(off) => line_span_at(src, file, off),
        None => Span::new(file, 0, 0),
    }
}

fn section_span(src: &str, file: FileId, section: &str) -> Span {
    let header = format!("[{section}]");
    match src.find(&header) {
        Some(off) => line_span_at(src, file, off),
        None => Span::new(file, 0, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Phase Q — the config parsers must never panic on an untrusted file.** `delulu.toml`, the
    /// lockfile, and a plugin manifest all come from a cloned repo or a dependency — bytes a human on
    /// this machine never typed. All three parse through the `toml` crate (which has its own recursion
    /// limit, so a nesting bomb is an `Err`, not a stack overflow) and then extract fields with
    /// `Option`, so every malformed / truncated / duplicate-key / oversized / deeply-nested / non-UTF-8
    /// input must be a diagnostic or a defaulted value — never a panic. Reaching the end proves it.
    #[test]
    fn adversarial_config_inputs_are_errors_never_panics() {
        let deep = format!("x = {}{}", "[".repeat(2000), "]".repeat(2000));
        let mut cases: Vec<String> = vec![
            String::new(),
            "not toml = = =".into(),
            "[[[".into(),
            "\u{0}\u{1}\u{2}".into(),
            "[package]\nname=\"a\"\nname=\"b\"\nversion=\"0.1.0\"".into(), // duplicate key
            "[package]\nname=1\nversion=true".into(),                      // wrong value types
            // oversized — 200,000 natively; under Miri (RW 5.6) 2,000, still larger than any real name
            format!("[package]\nname=\"{}\"\nversion=\"0.1.0\"", "x".repeat(if cfg!(miri) { 2_000 } else { 200_000 })),
        ];
        cases.push(deep);
        for src in &cases {
            // Each must return, not panic. Results are intentionally discarded.
            let _ = Manifest::parse(src, 0);
            let _ = crate::lockfile::Lockfile::parse(src);
            let _ = crate::plugin::PluginManifest::parse(src, 0);
        }
    }

    #[test]
    fn parses_full_manifest() {
        let src = r#"
[package]
name = "mypkg"
version = "0.2.1"
kind = "bin"

[authority]
effects = ["Read", "Write"]
fs.read = ["./config"]
net = []

[dependencies]
mathkit = { path = "../mathkit", authority = { effects = [] } }

[dependencies.webby]
git = "https://github.com/x/webby"
rev = "9f2c41d"

[dependencies.webby.authority]
effects = ["Net"]
net = ["api.example.com"]
"#;
        let (m, diags) = Manifest::parse(src, 0);
        assert!(diags.is_empty(), "{diags:?}");
        let m = m.unwrap();
        assert_eq!(m.name, "mypkg");
        assert_eq!(m.version, "0.2.1");
        assert_eq!(m.kind, PackageKind::Bin);
        assert_eq!(m.authority.effects, vec!["Read", "Write"]);
        assert_eq!(m.authority.fs_read, vec!["./config"]);
        assert_eq!(m.dependencies.len(), 2);
        // sorted by name: mathkit, webby
        assert_eq!(m.dependencies[0].name, "mathkit");
        assert!(matches!(m.dependencies[0].source, DepSource::Path(_)));
        assert_eq!(m.dependencies[0].pin.as_ref().unwrap().effects, Vec::<String>::new());
        assert_eq!(m.dependencies[1].name, "webby");
        match &m.dependencies[1].source {
            DepSource::Git { rev, .. } => assert_eq!(rev.as_deref(), Some("9f2c41d")),
            _ => panic!("expected git source"),
        }
        assert_eq!(m.dependencies[1].pin.as_ref().unwrap().net, vec!["api.example.com"]);
    }

    #[test]
    fn missing_pin_parses_as_none() {
        let src = "[package]\nname=\"p\"\nversion=\"0.1.0\"\nkind=\"lib\"\n[dependencies]\nfoo = { path = \"../foo\" }\n";
        let (m, diags) = Manifest::parse(src, 0);
        assert!(diags.is_empty(), "{diags:?}");
        let m = m.unwrap();
        assert!(m.dependencies[0].pin.is_none());
    }

    #[test]
    fn malformed_toml_is_dl1004_not_panic() {
        let (m, diags) = Manifest::parse("this is not = = toml", 0);
        assert!(m.is_none());
        assert_eq!(diags[0].code, "DL1004");
    }

    #[test]
    fn missing_package_fields_is_dl1004() {
        let (m, diags) = Manifest::parse("[authority]\neffects = []\n", 0);
        assert!(m.is_none());
        assert!(diags.iter().any(|d| d.code == "DL1004"));
    }
}
