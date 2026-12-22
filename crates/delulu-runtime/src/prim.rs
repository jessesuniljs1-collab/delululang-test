//! The runtime primitive table (spec §7.3): the execution half of the effect truth. Every
//! capability operation validates its scope host-side on every use (invariant 7 / §5.15.6),
//! independent of the compile-time check. Closure-taking methods (`map`) are handled in the
//! interpreter, which can call back into evaluation; everything else lives here.

use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use delulu_check::ResourceKind;
use delulu_diag::Span;

use crate::value::{CapScope, CapVal, Fault, RootVal, SecretVal, Value};

/// A granted filesystem root, resolved to an absolute normalized path (used by the broker).
pub fn granted_root(rel: &str) -> PathBuf {
    normalize(&std::env::current_dir().unwrap_or_default().join(rel))
}

/// Resolve `rel` inside `root` with the SAME lexical `.`/`..` normalization the interpreter and the
/// broker use — no filesystem access (Stage 5 phase 5f). Public so the custody gate can present the
/// broker the exact resolved-path string its node's fs scope was granted against.
pub fn resolve_norm(root: &Path, rel: &str) -> PathBuf {
    normalize(&root.join(rel))
}

/// Lexically normalize a path, resolving `.` and `..` without touching the filesystem.
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Canonicalize `p`, or — when it does not exist yet — its nearest existing ancestor with the
/// remaining components re-appended.
///
/// A write creates its file, and a granted directory may legitimately not exist until something
/// makes it, so refusing every path that is not already on disk would refuse ordinary programs.
/// Walking up to the deepest ancestor that *does* exist still resolves every link along the way,
/// which is the part that matters.
///
/// # Campaign finding SYMLINK-DANGLE-1 — why the walk checks `symlink_metadata`
///
/// The original walk re-appended the remaining components on the stated grounds that they "are
/// plain names the OS has not yet been asked to interpret". **That claim is false for exactly one
/// case, and it reopened C84.** A *dangling* symlink — one whose target does not exist — makes
/// `canonicalize` fail with `NotFound`, indistinguishable here from a name that is simply absent.
/// The walk therefore re-appended the link's own name as if it were a plain name, the prefix check
/// passed, and the caller then opened the path — at which point the OS *did* interpret it, followed
/// the link, and created the file wherever it pointed. Verified end-to-end: with a dangling
/// `<grant>/log.txt -> <outside>/pwned.txt`, `write_text("log.txt", …)` returned `Ok` and wrote
/// outside the grant, while the identical program against a link whose target *existed* was refused
/// `DL0904` — the same link, the same grant, opposite verdicts, decided only by whether the target
/// happened to exist.
///
/// Unlike the hardlink boundary below, this one **is workspace-deliverable**: git stores a symlink
/// as a path string (mode `120000`), so a cloned repository — or a project an agent was pointed at —
/// can carry the aimed link, which is what made C84 the urgent class.
///
/// The rule is therefore: a component that **exists as a symlink** but did not canonicalize cannot
/// be re-appended, because where it lands is precisely what could not be verified. Fail closed
/// (`None` → the caller refuses). Deliberately narrow: a component that exists and is *not* a
/// symlink is still re-appended (it is genuinely at that path — the hardlink disposition below is
/// unchanged), and a link whose target exists still resolves and is checked exactly as C84 fixed it,
/// so a link that stays inside the grant keeps working. A dangling link pointing *inside* the grant
/// is refused too: distinguishing it means resolving the link by hand, and narrowing is the safe
/// direction when the alternative is guessing.
fn canonical_existing(p: &Path) -> Option<PathBuf> {
    if let Ok(c) = std::fs::canonicalize(p) {
        return Some(c);
    }
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = p;
    loop {
        // SYMLINK-DANGLE-1. `cur` did not canonicalize. If it nonetheless EXISTS as a link, the OS
        // will interpret it at open time and we cannot say where it points — refuse rather than
        // hand back a path whose destination was never checked.
        if is_symlink(cur) {
            return None;
        }
        let name = cur.file_name()?;
        let parent = cur.parent()?;
        tail.push(name.to_owned());
        if let Ok(mut out) = std::fs::canonicalize(parent) {
            for n in tail.iter().rev() {
                out.push(n);
            }
            return Some(out);
        }
        cur = parent;
    }
}

/// The resolved form of `p` for a containment DECISION made outside the primitive table (the run
/// report and the trace file, PS-0-02): [`canonical_existing`], so both sides of a comparison go
/// through the one resolution the containment code trusts. `None` = cannot tell (refuse).
pub fn resolve_for_decision(p: &Path) -> Option<PathBuf> {
    canonical_existing(p)
}

/// The ONE resolved path a file effect is decided on and opened at (campaign finding GUARD-ALIAS-1).
///
/// # The finding (2026-09-27, found by the head chef writing the second agent brief)
///
/// The broker and the Guard were handed the LEXICAL path of a use (`root` joined with what the program
/// wrote, `.` and `..` folded, no filesystem access), while the filesystem follows links. With
/// `<data>/secretstuff` sealed and a junction `<data>/alias → secretstuff` inside the grant — a link
/// that stays inside the grant is allowed by containment, and git can carry one — the program's
/// `read_text("alias/key.txt")` was decided as `<data>/alias/key.txt`, matched no rule, and returned the
/// sealed key: under a lease, plain and sandboxed (the direct path was DL1413). It is GUARD-SPELL-1's
/// shape exactly: a security decision made on one spelling, and the object reached through another.
///
/// Now the path is resolved ONCE, here — every link on it followed, the result checked inside the
/// grant on disk (C84's rule) — and that resolved path is both what the broker and the Guard decide
/// on ([`disk_spelling`]) and what is opened, by [`crate::beneath`]'s `*_at` functions, which follow
/// no link at all. A link swapped in between is refused at the open (FS-RACE-1), so the decision and
/// the file cannot come apart. `None`: the path does not resolve inside the grant — the effect is then
/// refused by the ordinary check, with its ordinary message.
pub fn pin_fs(root: &Path, rel: &str) -> Option<PathBuf> {
    pin_fs_at(root, &canonical_existing(root)?, rel)
}

/// [`pin_fs`] for a capability: `anchor` is where `root` resolved when the capability was minted or narrowed, and the
/// use is pinned only inside THAT — `root` is never resolved again here, so a directory of the scope swapped for a link
/// since the mint pins nothing (RW 4.72).
pub fn pin_fs_at(root: &Path, anchor: &Path, rel: &str) -> Option<PathBuf> {
    if hostile_path(rel, false).is_some() {
        return None;
    }
    let joined = normalize(&root.join(rel));
    if !joined.starts_with(root) {
        return None;
    }
    let real = canonical_existing(&joined)?;
    real.starts_with(anchor).then_some(real)
}

/// RW 4.72: the path a capability's file effect opens — the caller's pin (GUARD-ALIAS-1) when it lies inside the
/// capability's anchor, else the pin made here against the anchor; `None` when the use does not resolve inside it, as
/// when a directory of the scope became a link after the check.
fn pinned_in(root: &Path, anchor: &Path, rel: &str, pin: Option<&Path>) -> Option<PathBuf> {
    match pin {
        Some(real) => real.starts_with(anchor).then(|| real.to_path_buf()),
        None => pin_fs_at(root, anchor, rel),
    }
}

/// RW 4.72: where `want` resolves on disk, if that lies inside one of `grants` — resolved ONCE, so the capability minted
/// from it (its anchor) and the containment decision about it are the same resolution: a directory swapped for a link
/// between a check and a second resolution could otherwise be decided on one and anchored on the other.
pub fn mint_anchor(grants: &[PathBuf], want: &Path) -> Option<PathBuf> {
    let anchor = canonical_existing(want)?;
    grants.iter().any(|g| canonical_existing(g).is_some_and(|r| anchor.starts_with(&r))).then_some(anchor)
}

/// A resolved path as the broker, the Guard and the operator spell it: the canonical path without
/// Windows' `\\?\` verbatim prefix (`\\?\C:\x` → `C:\x`, `\\?\UNC\srv\share` → `\\srv\share`),
/// which no grant, rule or person writes.
pub fn disk_spelling(p: &Path) -> String {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix("\\\\?\\UNC\\") {
        return format!("\\\\{rest}");
    }
    if let Some(rest) = s.strip_prefix("\\\\?\\") {
        if rest.as_bytes().get(1) == Some(&b':') {
            return rest.to_string();
        }
    }
    s.into_owned()
}

/// Where a path an OPERATOR wrote — a grant being delegated, a Guard rule, a Guard request — really
/// is, spelled as [`disk_spelling`] spells a program's use, so the broker compares one spelling with
/// one spelling (GUARD-ALIAS-1). `None` when a link on the path does not resolve (SYMLINK-DANGLE-1).
pub fn resolve_spelling(p: &Path) -> Option<String> {
    canonical_existing(p).map(|c| disk_spelling(&c))
}

/// Does `p` itself exist as a symbolic link (without following it)? `false` when `p` is absent or
/// cannot be stat'd — the callers treat "cannot tell" as "do not admit".
fn is_symlink(p: &Path) -> bool {
    std::fs::symlink_metadata(p).map(|m| m.file_type().is_symlink()).unwrap_or(false)
}

/// Is some component of `p` a symlink that does not resolve? Used only to explain a `DL0904`
/// refusal in the operator's terms — the containment decision itself is [`contains_on_disk`]'s.
fn unresolvable_link_on(p: &Path) -> bool {
    if std::fs::canonicalize(p).is_ok() {
        return false;
    }
    let mut cur = Some(p);
    while let Some(c) = cur {
        if is_symlink(c) {
            // The DEEPEST link on the path, and the only one that needs asking: `canonicalize`
            // resolves a whole chain, so if this one resolves, nothing above it dangles either.
            //
            // A link that resolves is NOT the dangling case — it was refused for the ordinary
            // reason that it lands outside the grant (C84), and saying "its target does not exist"
            // would be a false statement in a diagnostic. Caught by testing the fix against a
            // Windows junction aimed at a directory that did exist.
            return std::fs::canonicalize(c).is_err();
        }
        cur = c.parent().filter(|par| !par.as_os_str().is_empty());
    }
    false
}

/// Whether `candidate` really lives under `root` **on the filesystem**, not merely lexically.
///
/// Campaign finding C84. The lexical test pops `.` and `..` without touching the disk, so it cannot
/// see a symbolic link or a Windows directory junction *inside* the granted root. With a junction at
/// `<grant>/link` pointing at a sibling, `read_text("link/crown.txt")` returned a file outside the
/// grant and exited 0, while the lexically identical `../secret/crown.txt` was correctly refused —
/// same file, same grant, opposite verdicts, decided by a link the check never resolved.
///
/// This was never an undocumented extra: `STAGE3_SPECIFICATION.md` §4.3 has always stated, as
/// normative host-side law, "path canonicalization then prefix check (symlinks resolved host-side
/// **before** the check)". The rule was written; only the code was missing.
///
/// Both sides are canonicalized so the comparison is between two resolved paths — necessary on
/// Windows, where `canonicalize` returns a `\\?\` verbatim path that would never prefix-match a
/// path that had not been through it. **Fails closed:** if either side cannot be resolved at all,
/// the answer is `false` and the caller refuses.
pub fn contains_on_disk(root: &Path, candidate: &Path) -> bool {
    match (canonical_existing(root), canonical_existing(candidate)) {
        (Some(r), Some(c)) => c.starts_with(&r),
        _ => false,
    }
}

/// The machine a Windows UNC spelling (`\\server\share`, either slash) reaches, or `None` — for a local path, and for the
/// `\\?\` and `\\.\` prefixes, which [`hostile_path`] refuses. A string question on every platform; only on Windows is
/// such a spelling a network path (RW 4.17: reaching it can send the user's NTLM credentials to `server`).
pub fn unc_server(p: &str) -> Option<&str> {
    let sep = |c: char| c == '\\' || c == '/';
    let mut cs = p.chars();
    if !(cs.next().is_some_and(sep) && cs.next().is_some_and(sep)) {
        return None;
    }
    let server = p[2..].split(sep).next().unwrap_or("");
    if server.is_empty() || server == "?" || server == "." {
        return None;
    }
    Some(server)
}

/// Why a path SPELLING is refused before any containment decision (D-NE-29, NE-19/NE-20), or `None`.
///
/// Containment decides on a spelling; the OS then acts on what the spelling MEANS. On Windows those
/// differ for a whole family of names, and each difference walked past a check: `NUL` wrote to the
/// null device, `CON` became a real file through the `\\?\` path the containment walk produced,
/// `trail.txt.` created `trail.txt` while the trace and audit recorded the other name, `C:foo` means
/// "the current directory of drive C:", a `:` names an alternate data stream. They are refused, not
/// normalized: a refusal cannot be walked past by a spelling nobody anticipated. On every platform an
/// embedded NUL is refused (the OS would truncate the name at it).
///
/// `allow_unc`: an operator's `--grant` may name a `\\server\share`; a program's path may not.
/// A refused path as a refusal quotes it: as written, with each control or line-reordering character shown escaped
/// (`delulu_diag::terminal_line`). B6 (the agent test campaign): it was `escape_debug`, which also doubled every
/// backslash, so `\\?\C:\x` was quoted as `\\\\?\\C:\\x`. Shared by both engines.
pub fn shown_path(p: &str) -> String {
    delulu_diag::terminal_line(p).into_owned()
}

pub fn hostile_path(p: &str, allow_unc: bool) -> Option<String> {
    if p.contains('\0') {
        return Some("it contains an embedded NUL, at which the operating system would cut the name".into());
    }
    #[cfg(not(windows))]
    {
        let _ = allow_unc;
        None
    }
    #[cfg(windows)]
    {
        windows_hostile_path(p, allow_unc)
    }
}

#[cfg(any(windows, test))]
fn windows_hostile_path(p: &str, allow_unc: bool) -> Option<String> {
    let b = p.as_bytes();
    let sep = |c: u8| c == b'\\' || c == b'/';
    if b.len() >= 4 && sep(b[0]) && sep(b[1]) && (b[2] == b'?' || b[2] == b'.') && sep(b[3]) {
        return Some("a `\\\\?\\` or `\\\\.\\` prefix bypasses Windows path parsing and names devices".into());
    }
    if b.len() >= 2 && sep(b[0]) && sep(b[1]) && !allow_unc {
        return Some("a UNC path (`\\\\server\\share`) reaches another machine".into());
    }
    let drive = b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    if drive && (b.len() == 2 || !sep(b[2])) {
        return Some(format!(
            "`{}` is drive-relative — it means the current directory of drive {}:, whatever that is",
            p,
            (b[0] as char).to_ascii_uppercase()
        ));
    }
    let body = if drive { &p[2..] } else { p };
    for comp in body.split(['\\', '/']) {
        if comp.is_empty() || comp == "." || comp == ".." {
            continue;
        }
        if comp.contains(':') {
            return Some(format!("`{comp}` names an alternate data stream (`:`)"));
        }
        if comp.ends_with('.') || comp.ends_with(' ') {
            return Some(format!(
                "`{comp}` ends in a dot or a space, which Windows strips — the file written would not be the one named"
            ));
        }
        let stem = comp.split('.').next().unwrap_or(comp).trim_end_matches(' ').to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
            || ["COM", "LPT"].iter().any(|dev| {
                stem.strip_prefix(dev).is_some_and(|n| {
                    matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "\u{b9}" | "\u{b2}" | "\u{b3}")
                })
            });
        if reserved {
            return Some(format!("`{comp}` is a Windows reserved device name"));
        }
    }
    None
}

/// Resolve `rel` inside a capability's filesystem scope, refusing escapes (DL0904).
///
/// Two gates, and the second is the one a link cannot walk past: the lexical check rejects `..`,
/// then [`contains_on_disk`] rejects anything that *resolves* outside the root (C84). Public so the WASM engine's
/// `narrow` applies this rule itself rather than a copy of it.
pub fn resolve_in_scope(root: &Path, rel: &str, span: Span) -> Result<PathBuf, Fault> {
    let anchor = canonical_existing(root).unwrap_or_else(|| root.to_path_buf());
    resolve_in_anchor(root, &anchor, rel, span).map(|(joined, _)| joined)
}

/// [`resolve_in_scope`] for a capability (RW 4.72): the on-disk gate compares against `anchor`, where `root` resolved when
/// the capability was minted or narrowed, and never resolves `root` again. Returns the path as joined (for the trace and
/// the custody) and where it resolves (a narrowed capability's own anchor).
pub fn resolve_in_anchor(root: &Path, anchor: &Path, rel: &str, span: Span) -> Result<(PathBuf, PathBuf), Fault> {
    if let Some(why) = hostile_path(rel, false) {
        return Err(Fault::at("DL0904", format!("path `{}` is refused: {why}", shown_path(rel)), span));
    }
    let joined = normalize(&root.join(rel));
    let resolved = canonical_existing(&joined).filter(|c| joined.starts_with(root) && c.starts_with(anchor));
    if let Some(resolved) = resolved {
        Ok((joined, resolved))
    } else {
        // SYMLINK-DANGLE-1: name the cause when it is a link that does not resolve, so the refusal
        // reads as the deliberate decision it is rather than a puzzling scope error on a path that
        // "looks" inside the grant.
        let why = if unresolvable_link_on(&joined) {
            " — a component is a symbolic link whose target does not exist, so where a write would \
             land cannot be verified; refused rather than guessed"
        } else {
            ""
        };
        Err(Fault::at("DL0904", format!("path `{rel}` escapes the granted scope{why}"), span))
    }
}

/// The host component of an `https://` URL, per RFC 3986's authority grammar.
///
/// Campaign finding C86. The old extraction split the authority on `/` or `:` and took the first
/// field, so it never looked for `@` — and in RFC 3986 everything before the last `@` is *userinfo*,
/// not the host. `https://example.com:8080@evil.com/steal` therefore yielded `example.com`, so a
/// grant of `example.com` authorized a request whose real destination was `evil.com`, and the
/// hash-chained audit record attested the wrong host. The bytes never left (v1.x ships no HTTP
/// client), but the *decision* and the *record* were both wrong, which is the accountability the
/// system sells.
///
/// Public so the custody gate cannot drift from it: `interp.rs` used to re-implement this parse so
/// that "the broker's exact-set `net` check sees the same host string", which meant one bug in two
/// places (design rule 1 — the answer is one function referenced by both sides, not two lists kept
/// in step by hand).
pub fn host_of(url: &str) -> &str {
    let rest = url.strip_prefix("https://").unwrap_or(url);
    // The authority component ends at the first `/`, `?` or `#`.
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    // Userinfo is everything up to the LAST `@`; the host follows it.
    let hostport = match authority.rfind('@') {
        Some(i) => &authority[i + 1..],
        None => authority,
    };
    // An IPv6 literal is bracketed, and its colons are not port separators.
    if let Some(end) = hostport.strip_prefix('[').and_then(|r| r.find(']')) {
        return &hostport[..end + 2];
    }
    hostport.split(':').next().unwrap_or(hostport)
}

/// The path of `url` as the first check reads it — the text after the authority, up to a `?` or `#` (none: empty). The
/// egress client re-reads every hop on its own strict parse; this is only the early check, as [`host_of`] is.
pub fn path_of(url: &str) -> &str {
    let after = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let Some(start) = after.find(['/', '?', '#']) else { return "" };
    let rest = &after[start..];
    if !rest.starts_with('/') {
        return "";
    }
    &rest[..rest.find(['?', '#']).unwrap_or(rest.len())]
}

/// The path a request asks of its server: [`path_of`], or `/` when the URL names none (the two read alike — no segments).
/// What a network use carries to its custody, to be judged and named in the use's record (P9-05, D-V2-169); never the
/// query, which may carry a token.
pub fn request_path(url: &str) -> &str {
    match path_of(url) {
        "" => "/",
        p => p,
    }
}

/// P9-05 (a), D-V2-138: the capability's verdict on `url` — its host against each entry's host pattern, and where an entry
/// names a path pattern, the path against it (`delulu_broker::netscope`, the reading the egress client and the broker
/// share) — and the request's `method` against each entry's methods (P9-05 (d), D-V2-182/183).
pub(crate) fn url_verdict(url: &str, method: &str, allow: &[String]) -> delulu_broker::netscope::Verdict {
    delulu_broker::netscope::judge_all(allow, method, host_of(url), path_of(url))
}

/// RW 4.79: a use the program's OWN capability refuses, and why — judged before its custody is asked, so the custody's
/// chain never records `allow` for a call the capability then refuses (a capability may hold less than its node: a
/// narrowed directory, one host of the node's, a path or a method fewer).
pub struct CapabilityRefusal {
    /// The fault the effect refuses the call with, in its words: what the program is told.
    pub fault: Fault,
    /// Why, for the chain's record: `outside-scope`, `hostile-path`, `other-host`, `outside-path`, `other-method` or
    /// `ambiguous-path`. Never the request's own words — a URL's query is in no record (D-V2-169).
    pub reason: &'static str,
}

/// [`CapabilityRefusal`] for one call — `None` where the capability takes it, where the call is no file or network use, and
/// where the effect answers rather than refuses (a URL that is not `https://` is told `Refused`, a value: HTTP-SCHEME-1).
/// Decided by the rule the effect itself applies below ([`resolve_in_anchor`], [`net_scope_refusal`]) and nothing is
/// performed. One function for every gate that asks a custody: the interpreter's, a sandboxed guest's host's and the WASM
/// host's.
pub fn capability_refusal(capv: &CapVal, method: &str, args: &[Value], span: Span) -> Option<CapabilityRefusal> {
    let file_effect = matches!(
        (capv.kind, method),
        (ResourceKind::FsRead, "read_text" | "list_dir") | (ResourceKind::FsWrite, "write_text" | "append_text")
    );
    let net_use = capv.kind == ResourceKind::Http && is_http_request(method);
    match (&capv.scope, args.first()) {
        (CapScope::Fs { root, anchor, .. }, Some(Value::Str(rel))) if file_effect => fs_scope_refusal(root, anchor, rel, span),
        (CapScope::Net { allow, .. }, Some(Value::Str(url))) if net_use && url.starts_with("https://") => {
            net_scope_refusal(url, http_method_of(method), allow, span)
        }
        _ => None,
    }
}

/// A file capability's refusal of `rel` ([`resolve_in_anchor`]), in the words the effect refuses it. Public for the WASM
/// host, which holds a capability's directory and anchor rather than the capability.
pub fn fs_scope_refusal(root: &Path, anchor: &Path, rel: &str, span: Span) -> Option<CapabilityRefusal> {
    let fault = resolve_in_anchor(root, anchor, rel, span).err()?;
    let reason = if hostile_path(rel, false).is_some() { "hostile-path" } else { "outside-scope" };
    Some(CapabilityRefusal { fault, reason })
}

/// A network capability's refusal of a request by `verb` to `url` ([`url_verdict`]), in the words the effect refuses it.
/// Public for the WASM host, as [`fs_scope_refusal`] is.
pub fn net_scope_refusal(url: &str, verb: &str, allow: &[String], span: Span) -> Option<CapabilityRefusal> {
    use delulu_broker::netscope::Verdict;
    let (reason, message) = match url_verdict(url, verb, allow) {
        Verdict::Allow => return None,
        Verdict::OtherHost => ("other-host", format!("host of `{url}` is not in the granted allowlist")),
        Verdict::OutsidePath => {
            ("outside-path", format!("the path of `{url}` is outside every path the grant names for its host"))
        }
        Verdict::OtherMethod => ("other-method", format!("a `{verb}` to `{url}` is outside the methods the grant names for it")),
        Verdict::Ambiguous(why) => ("ambiguous-path", format!("`{url}` is refused under a path scope: {why}")),
    };
    Some(CapabilityRefusal { fault: Fault::at("DL0904", message, span), reason })
}

/// Every `Cap[Http]` method that makes a request (P9-04; P9-05 (d), D-V2-183 and D-V2-208), in one list for every place that
/// asks "is this a network use?" — the first check, the custody gate, the trace, `--within` and `authority --json`. Each is
/// judged by [`http_method_of`].
pub const HTTP_REQUESTS: [&str; 11] = [
    "get",
    "get_with",
    "get_with_secret",
    "post",
    "post_with_secret",
    "put",
    "put_with_secret",
    "patch",
    "patch_with_secret",
    "delete",
    "delete_with_secret",
];

/// Is `method` one of [`HTTP_REQUESTS`]?
pub fn is_http_request(method: &str) -> bool {
    HTTP_REQUESTS.contains(&method)
}

/// The HTTP method a `Cap[Http]` method makes its request by (P9-05 (d), D-V2-183, D-V2-208): `post` a POST, `put` a PUT,
/// `patch` a PATCH, `delete` a DELETE, each with its `_with_secret` form; every other one a GET.
pub fn http_method_of(method: &str) -> &'static str {
    match method.strip_suffix("_with_secret").unwrap_or(method) {
        "post" => "POST",
        "put" => "PUT",
        "patch" => "PATCH",
        "delete" => "DELETE",
        _ => "GET",
    }
}

/// Where a request's body is among its arguments (D-V2-208): last — after the URL and the headers, and after a secret's
/// header and value — for a POST, a PUT and a PATCH; nowhere for a GET and a DELETE, which carry none.
pub fn http_body_index(method: &str) -> Option<usize> {
    match method {
        "post" | "put" | "patch" => Some(2),
        "post_with_secret" | "put_with_secret" | "patch_with_secret" => Some(4),
        _ => None,
    }
}

/// Does the request carry one `Secret[Str]` in one header — its arguments 2 (the header) and 3 (the secret)?
pub fn http_carries_secret(method: &str) -> bool {
    is_http_request(method) && method.ends_with("_with_secret")
}

/// Does `host` fall under the allowlist pattern `pat` — exact, or `*.suffix` on a dot boundary?
///
/// Public because the egress client (PS-B-02) asks the same question of every redirect hop, and of
/// the `net.special=` subset, and two matchers kept in step by hand is how C85 happened.
pub fn host_matches(host: &str, pat: &str) -> bool {
    // NET-WILDCARD-1 (routine run 25): the broker's use check and this allowlist read a `net` pattern with ONE matcher
    // (C85's dot boundary, the apex not matched — `delulu_broker::validate::host_matches`), so a grant means the same thing
    // under embedded custody and under the daemon. Two matchers had already disagreed once (C85: two namespace matchers,
    // one correct); the broker's exact-string check was the third.
    delulu_broker::validate::host_matches(host, pat)
}

// ----- Root: mint capabilities (attenuation — no effect) -------------------

/// RW 6.15: what a DL0703 tells its reader to do about the missing `grant`. An ordinary run is told the `--grant` that
/// covers the use. A `--lease` run (`lease` is its delegated node) refuses every local `--grant` but a foreign library's
/// path — its authority is its delegation's alone — so it is told which delegation lacks the grant instead; before, both
/// engines told it to pass the flag the run refuses (found by on-demand routine run 5). Both engines word it here.
pub fn grant_remedy(lease: Option<&str>, grant: &str) -> String {
    match lease {
        None => match delulu_diag::pasteable(grant) {
            Some(grant) => format!("pass `--grant {grant}`"),
            None => "grant it with `--grant`, written by hand: no shell takes this one as it is".to_string(),
        },
        Some(node) => format!(
            "the lease this run redeemed (node `{node}`) does not carry `{grant}`, and a `--lease` run takes its authority \
             from its delegation alone (a local `--grant` is refused)"
        ),
    }
}

pub fn call_root_method(root: &RootVal, method: &str, args: &[Value], span: Span) -> Result<Value, Fault> {
    // DL0703 is the first error nearly every newcomer meets: zero ambient authority means the
    // very first program that prints anything fails until a human grants the console. The
    // refusal is correct and is the point of the language — but a refusal that does not say
    // what to type teaches nothing, so every message below names the exact grant. (Prose only:
    // the code, the span, and the `--json` envelope are unchanged, per `for-agents.md`.)
    let remedy = |grant: &str| grant_remedy(root.lease.as_deref(), grant);
    let refused = |what: &str, grant: &str| {
        Fault::at("DL0703", format!("`{what}` was not granted to this program — {}", remedy(grant)), span)
    };
    match method {
        "console" => {
            if root.console {
                Ok(cap(ResourceKind::Console, CapScope::Console))
            } else {
                Err(refused("console", "console"))
            }
        }
        "fs_read" => {
            let p = str_arg(args, 0, span)?;
            if let Some(why) = hostile_path(&p, false) {
                return Err(Fault::at("DL0904", format!("path `{}` is refused: {why}", shown_path(&p)), span));
            }
            let want = normalize(&std::env::current_dir().unwrap_or_default().join(&p));
            // Both gates, for the same reason as `resolve_in_scope`: minting the capability
            // *rooted at* a junction would otherwise put every later read lexically "inside" a
            // scope that resolves somewhere else entirely (C84, the second door).
            // Decided ON DISK only (GUARD-ALIAS-1's follow-up, found by the first CI run after it):
            // a lease's scope is now stored as the path it resolves to, while `want` is spelled from
            // this process's working directory — on a CI runner `C:\Users\RUNNER~1\…` against
            // `C:\Users\runneradmin\…`, one directory, and a lexical prefix test refused the
            // program DL0703. `contains_on_disk` resolves both sides, which is the containment the
            // lexical test was only ever an approximation of.
            // RW 4.72: decided on the resolution the capability is anchored at — one resolution, not two.
            match mint_anchor(&root.fs_read, &want) {
                Some(anchor) => Ok(cap(ResourceKind::FsRead, CapScope::Fs { root: want, write: false, anchor })),
                None => Err(Fault::at(
                    "DL0703",
                    format!("filesystem read of `{p}` was not granted — {}", remedy(&format!("fs.read={p}"))),
                    span,
                )),
            }
        }
        "fs_write" => {
            let p = str_arg(args, 0, span)?;
            if let Some(why) = hostile_path(&p, false) {
                return Err(Fault::at("DL0904", format!("path `{}` is refused: {why}", shown_path(&p)), span));
            }
            let want = normalize(&std::env::current_dir().unwrap_or_default().join(&p));
            // On disk only, as `fs_read` above.
            match mint_anchor(&root.fs_write, &want) {
                Some(anchor) => Ok(cap(ResourceKind::FsWrite, CapScope::Fs { root: want, write: true, anchor })),
                None => Err(Fault::at(
                    "DL0703",
                    format!("filesystem write of `{p}` was not granted — {}", remedy(&format!("fs.write={p}"))),
                    span,
                )),
            }
        }
        "http" => {
            let hosts = list_str_arg(args, 0, span)?;
            // P9-05 (b), D-V2-139: each requested entry within a granted one — the broker's own order
            // (`netscope::entry_within`: the same host string, a path pattern within the grant's), so a program may ask
            // for less than it was granted (`api.example.com/v1/**` under `api.example.com`) and never for more.
            if hosts.iter().all(|h| root.net.iter().any(|g| delulu_broker::netscope::entry_within(h, g))) {
                // PS-B-02: the capability carries which of its entries lie within a `net.special=` grant — by the
                // same order as the minting check above, so a program cannot name its way into special-use authority
                // it was not given.
                let special = hosts
                    .iter()
                    .filter(|h| root.net_special.iter().any(|g| delulu_broker::netscope::entry_within(h, g)))
                    .cloned()
                    .collect();
                Ok(cap(ResourceKind::Http, CapScope::Net { allow: hosts, special }))
            } else {
                // A20 (the agent test campaign): an entry whose host IS granted, with fewer methods or a narrower path, is
                // named with the grant it exceeds, rather than called a host that was not granted; and a special-use host's
                // remedy is `net.special=`, the only spelling that grants one (D-NE-28).
                let short = hosts.iter().find(|h| !root.net.iter().any(|g| delulu_broker::netscope::entry_within(h, g)));
                let Some(entry) = short else { return Err(refused("network host", "net=HOST")) };
                let host = delulu_broker::netscope::host_of(entry);
                let key = if crate::netclass::special_use_class(host).is_some() { "net.special" } else { "net" };
                let same: Vec<String> =
                    root.net.iter().filter(|g| delulu_broker::netscope::host_of(g) == host).map(|g| format!("`{g}`")).collect();
                if same.is_empty() {
                    // B4 (the agent test campaign): this said "`network host` was not granted" and `net=HOST`, a
                    // placeholder where the request belongs, so a lease run's refusal could not say which host was asked
                    // for. It names the entry, and the grant that covers it.
                    Err(Fault::at(
                        "DL0703",
                        format!(
                            "network access to `{entry}` was not granted to this program — {}",
                            remedy(&format!("{key}={entry}"))
                        ),
                        span,
                    ))
                } else {
                    Err(Fault::at(
                        "DL0703",
                        format!(
                            "`{entry}` asks for more of `{host}` than this program was granted ({}): a method or a path it names \
                             is outside the grant — {}",
                            same.join(", "),
                            remedy(&format!("{key}={entry}"))
                        ),
                        span,
                    ))
                }
            }
        }
        "clock" => {
            if root.clock {
                Ok(cap(ResourceKind::Clock, CapScope::Clock))
            } else {
                Err(refused("clock", "clock"))
            }
        }
        "rand" => {
            if root.rand {
                Ok(cap(ResourceKind::Rand, CapScope::Rand))
            } else {
                Err(refused("rand", "rand"))
            }
        }
        "declassify" => {
            if root.declassify {
                let names = root.secrets.keys().cloned().collect();
                Ok(cap(ResourceKind::Declassify, CapScope::Declassify { names }))
            } else {
                Err(refused("declassify", "declassify"))
            }
        }
        "secret" => {
            let name = str_arg(args, 0, span)?;
            // Daemon mode (Stage 5 phase 5g): a broker-held secret returns an opaque HANDLE — no
            // bytes cross into this process here (invariant 23); `expose` fetches them later.
            // P9-04 (d), D-V2-134: the handle carries its grant's audience, as a local secret does — the egress client judges
            // a request against it before the broker is asked for the bytes.
            let audience = |name: &str| {
                root.secret_audiences
                    .get(name)
                    .map(|to| Rc::new(crate::value::SecretAudience { name: name.to_string(), to: to.clone() }))
            };
            if root.broker_secrets.iter().any(|n| n == &name) {
                let to = audience(&name);
                return Ok(Value::Secret(Rc::new(SecretVal::handle_bound(name, to))));
            }
            match root.secrets.get(&name) {
                // P9-04 (c): the secret carries where its grant lets it be sent.
                Some(v) => Ok(Value::Secret(Rc::new(SecretVal::bound(v.clone(), audience(&name))))),
                None => Err(Fault::at(
                    "DL0703",
                    match root.lease {
                        None => format!(
                            "secret `{name}` was not granted — pass `--grant secret:{name}=VALUE` (or `secret:{name}=env:VAR`)"
                        ),
                        Some(_) => format!("secret `{name}` was not granted — {}", remedy(&format!("secret:{name}"))),
                    },
                    span,
                )),
            }
        }
        "foreign_load" => {
            if root.foreign_load {
                Ok(cap(ResourceKind::ForeignLoad, CapScope::ForeignLoad))
            } else {
                Err(Fault::at("DL0703", "foreign loading was not granted (grant a `foreign.c` lib or `foreign.python`)", span))
            }
        }
        // T-Py binding (spec §5.1): `root.python(load: Cap[ForeignLoad]) -> Result[Cap[Python],
        // ForeignErr]`, PURE like `root.foreign` — deriving the handle is not an effect; *using* it
        // is. An ungranted `foreign.python` is `Err(NotGranted)` (DL1303's runtime face, behind the
        // CLI startup refusal); an interpreter that will not start is `Err(Unavailable)` (DL1307).
        // The interpreter is prepared lazily HERE, on this first grant-checked call.
        "python" => {
            if root.python_allowlist.is_empty() {
                return Ok(Value::err(Value::variant("NotGranted", vec![])));
            }
            match crate::python::ensure_available() {
                Ok(()) => Ok(Value::ok(cap(ResourceKind::Python, CapScope::Python { allowlist: root.python_allowlist.clone() }))),
                Err(reason) => Ok(Value::err(Value::variant("Unavailable", vec![Value::str(reason)]))),
            }
        }
        // Stage 10 (10e): physical-device mints. Both are pure attenuation (deriving the handle is
        // not an effect; *using* it is), and both are deny-by-default: no matching grant, no cap —
        // the envelope/device list on `RootVal` is the whole authority story (spec §5.1).
        "actuator" => {
            let d = str_arg(args, 0, span)?;
            match root.actuators.iter().find(|e| e.device == d) {
                Some(e) => Ok(cap(ResourceKind::Actuator, CapScope::Actuator(e.clone()))),
                None => Err(Fault::at(
                    "DL0703",
                    match root.lease {
                        None => format!("actuator `{d}` was not granted — pass `--grant \"actuator={d}:DIM=LO..HI\"` with the envelope this machine may move in"),
                        Some(_) => format!("actuator `{d}` was not granted — {}", remedy(&format!("actuator={d}"))),
                    },
                    span,
                )),
            }
        }
        "sensor" => {
            let d = str_arg(args, 0, span)?;
            if root.sensors.iter().any(|s| s == &d) {
                Ok(cap(ResourceKind::Sensor, CapScope::Sensor { device: d }))
            } else {
                Err(Fault::at("DL0703", format!("sensor `{d}` was not granted — {}", remedy(&format!("sensor={d}"))), span))
            }
        }
        // Stage 10 (10h): the same shape for an accelerator. Deriving the handle is pure; the
        // `ForeignCall` effect is in dispatching through it.
        "compute" => {
            let d = str_arg(args, 0, span)?;
            match root.computes.iter().find(|e| e.device == d) {
                Some(e) => Ok(cap(ResourceKind::Compute, CapScope::Compute(e.clone()))),
                None => Err(Fault::at(
                    "DL0703",
                    match root.lease {
                        None => {
                            format!("compute device `{d}` was not granted — pass `--grant \"compute={d}:memory_bytes=N,...\"`")
                        }
                        Some(_) => format!("compute device `{d}` was not granted — {}", remedy(&format!("compute={d}"))),
                    },
                    span,
                )),
            }
        }
        // P2 (D-V2-27): `root.plugin_host()` mints the capability that gates loading. Before P2 this
        // arm refused unconditionally with "not available in the Stage-1 runtime" — true then, and the
        // whole of NE-01.
        "plugin_host" => {
            if root.plugins.is_empty() {
                Err(refused("plugin loading", "plugin=PATH"))
            } else {
                Ok(cap(
                    ResourceKind::PluginHost,
                    CapScope::PluginHost { roots: root.plugins.clone(), allow_hashes: root.plugins_allow.clone() },
                ))
            }
        }
        _ => Err(Fault::at("DL0907", format!("unknown Root method `{method}` (checker bug)"), span)),
    }
}

fn cap(kind: ResourceKind, scope: CapScope) -> Value {
    Value::Cap(Rc::new(CapVal { kind, scope }))
}

// ----- capability operations (the effects themselves) ----------------------

pub fn call_cap_method(capv: &CapVal, method: &str, args: &[Value], span: Span) -> Result<Value, Fault> {
    call_cap_method_pinned(capv, method, args, span, None)
}

/// [`call_cap_method`], with the file effect's path already PINNED by [`pin_fs`] — the path the
/// custody gate decided on, which is then opened exactly, with no link followed (GUARD-ALIAS-1).
/// `None` is the unpinned path: resolved and checked here, as before.
pub fn call_cap_method_pinned(
    capv: &CapVal,
    method: &str,
    args: &[Value],
    span: Span,
    pin: Option<&Path>,
) -> Result<Value, Fault> {
    // PS-A-02: a host-held capability carries no path, host or socket — only the number the host
    // minted. This process cannot perform it, and must not pretend to: a handle reaching the local
    // path means the guest was wired to the wrong sink, which is a failure, not a quiet no-op.
    if let CapScope::Handle(h) = capv.scope {
        return Err(Fault::at(
            "DL1401",
            format!("capability handle {h} belongs to the host: this process cannot perform it"),
            span,
        ));
    }
    match (capv.kind, method) {
        (ResourceKind::Console, "println") => {
            emit_console(&str_arg(args, 0, span)?, true);
            Ok(Value::Unit)
        }
        (ResourceKind::Console, "print") => {
            emit_console(&str_arg(args, 0, span)?, false);
            Ok(Value::Unit)
        }
        (ResourceKind::Console, "readline") => {
            let mut line = String::new();
            match std::io::stdin().read_line(&mut line) {
                Ok(0) => Ok(Value::err(io_err("NotFound"))),
                Ok(_) => Ok(Value::ok(Value::str(line.trim_end_matches(['\n', '\r']).to_string()))),
                Err(_) => Ok(Value::err(io_err("Other"))),
            }
        }
        // FS-RACE-1: every file effect opens the path the check approved through `beneath`, which
        // follows no link that appeared after the check (and opens only regular files).
        (ResourceKind::FsRead, "read_text") => {
            let CapScope::Fs { root, anchor, .. } = &capv.scope else { return Err(scope_bug(span)) };
            let rel = str_arg(args, 0, span)?;
            resolve_in_anchor(root, anchor, &rel, span)?;
            let read = match pinned_in(root, anchor, &rel, pin) {
                Some(real) => crate::beneath::read_text_at(&real),
                None => crate::beneath::Outcome::Escaped(crate::beneath::OUTSIDE),
            };
            match read {
                crate::beneath::Outcome::Done(s) => Ok(Value::ok(Value::str(s))),
                crate::beneath::Outcome::Io(e) => Ok(Value::err(io_err_for(&e))),
                crate::beneath::Outcome::Escaped(why) => Err(escaped_at_open(&rel, why, span)),
            }
        }
        (ResourceKind::FsRead, "list_dir") => {
            let CapScope::Fs { root, anchor, .. } = &capv.scope else { return Err(scope_bug(span)) };
            let rel = str_arg(args, 0, span)?;
            resolve_in_anchor(root, anchor, &rel, span)?;
            let listed = match pinned_in(root, anchor, &rel, pin) {
                Some(real) => crate::beneath::list_dir_at(&real),
                None => crate::beneath::Outcome::Escaped(crate::beneath::OUTSIDE),
            };
            match listed {
                crate::beneath::Outcome::Done(names) => {
                    let names: Vec<Value> = names.into_iter().map(Value::str).collect();
                    Ok(Value::ok(Value::List(Rc::new(std::cell::RefCell::new(names)))))
                }
                crate::beneath::Outcome::Io(e) => Ok(Value::err(io_err_for(&e))),
                crate::beneath::Outcome::Escaped(why) => Err(escaped_at_open(&rel, why, span)),
            }
        }
        (ResourceKind::FsRead, "narrow") => {
            let CapScope::Fs { root, write, anchor } = &capv.scope else { return Err(scope_bug(span)) };
            // RW 4.72: the narrower capability is anchored where its subtree resolves NOW, inside its parent's anchor.
            let (sub, anchor) = resolve_in_anchor(root, anchor, &str_arg(args, 0, span)?, span)?;
            Ok(cap(ResourceKind::FsRead, CapScope::Fs { root: sub, write: *write, anchor }))
        }
        (ResourceKind::FsWrite, "write_text") | (ResourceKind::FsWrite, "append_text") => {
            let CapScope::Fs { root, anchor, .. } = &capv.scope else { return Err(scope_bug(span)) };
            let rel = str_arg(args, 0, span)?;
            resolve_in_anchor(root, anchor, &rel, span)?;
            let body = str_arg(args, 1, span)?;
            let append = method == "append_text";
            let wrote = match pinned_in(root, anchor, &rel, pin) {
                Some(real) => crate::beneath::write_text_at(&real, &body, append),
                None => crate::beneath::Outcome::Escaped(crate::beneath::OUTSIDE),
            };
            match wrote {
                crate::beneath::Outcome::Done(()) => Ok(Value::ok(Value::Unit)),
                crate::beneath::Outcome::Io(e) => Ok(Value::err(io_err_for(&e))),
                crate::beneath::Outcome::Escaped(why) => Err(escaped_at_open(&rel, why, span)),
            }
        }
        (ResourceKind::Http, m) if is_http_request(m) => {
            let CapScope::Net { allow, special } = &capv.scope else { return Err(scope_bug(span)) };
            let url = str_arg(args, 0, span)?;
            let headers = headers_arg(args, method, span)?;
            // P9-05 (d), D-V2-183 and D-V2-208: a POST, a PUT and a PATCH carry the program's body, last; a GET and a
            // DELETE none. Each is made and judged by its own method.
            let verb = http_method_of(method);
            let body = match http_body_index(method) {
                Some(i) => Some(str_arg(args, i, span)?),
                None => None,
            };
            // P9-04 (b)/(c), D-V2-131: the secret and the header it rides in.
            let secret: Option<(String, Rc<SecretVal>)> = if http_carries_secret(method) {
                let header = str_arg(args, 2, span)?;
                let Some(Value::Secret(s)) = args.get(3) else {
                    return Err(Fault::at("DL0907", format!("http.{method} expects a Secret[Str] (checker bug)"), span));
                };
                Some((header, s.clone()))
            } else {
                None
            };
            if !url.starts_with("https://") {
                crate::egress::note_refusal(&url, crate::egress::Reason::Scheme);
                return Ok(Value::err(net_err("Refused")));
            }
            if let Some(refusal) = net_scope_refusal(&url, verb, allow, span) {
                return Err(refusal.fault);
            }
            // P9-04 (d), D-V2-134: a broker-held secret (a daemon or leased run's handle) carries no bytes here — the
            // interpreter asks the broker for them for one origin and hands this table a secret that holds them
            // (`Interp::send_broker_secret`). A handle that still arrives here was never judged by the broker: refused in
            // words, never sent unjudged, never silently dropped from the request.
            if secret.as_ref().is_some_and(|(_, s)| s.handle_name().is_some()) {
                return Err(Fault::at(
                    "DL0904",
                    format!(
                        "`http.{method}` of a broker-held secret reached the request without the broker's answer \
                         (internal wiring error) — nothing was sent"
                    ),
                    span,
                ));
            }
            // PS-B-02 (NE-17 closed): the egress client. It re-checks all of the above on its own
            // strict parse, resolves once, refuses special-use addresses unless `net.special=` named
            // the host, pins, and follows redirects through the same check. For a sandboxed guest this
            // line runs in the HOST — `HostChannel::decide` performs the request here — so one
            // implementation serves L0 and every guest.
            // RW 4.67: a request carrying a secret copies its bytes — `reveal`'s copy, each header, the serialized request —
            // into buffers that are not ours. While this window is open every one of them is zeroed as it is freed; the
            // request's client is dropped, and its runtime thread joined, before `request_for_program` returns.
            let _scrub = secret.as_ref().map(|_| crate::scrub::Window::open());
            let revealed = secret.as_ref().map(|(_, s)| s.reveal());
            let audience = secret.as_ref().and_then(|(_, s)| s.audience().cloned());
            let carried = match (&secret, &revealed) {
                (Some((header, _)), Some(value)) => Some(crate::egress::SecretHeader {
                    header,
                    name: audience.as_ref().map(|a| a.name.as_str()).unwrap_or(""),
                    value,
                    audience: audience.as_ref().map(|a| a.to.as_slice()).unwrap_or(&[]),
                }),
                _ => None,
            };
            Ok(answer_value(crate::egress::request_for_program(
                verb,
                &url,
                &headers,
                body.as_deref(),
                carried.as_ref(),
                allow,
                special,
            )))
        }
        (ResourceKind::Clock, "now_ms") => {
            let ms = FIXED_CLOCK
                .with(|c| c.get())
                .unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0));
            Ok(Value::Int(ms))
        }
        (ResourceKind::Rand, "int") => {
            let lo = int_arg(args, 0, span)?;
            let hi = int_arg(args, 1, span)?;
            if hi <= lo {
                // An argument outside what the operation accepts, not a scope violation (A15, D-V2-190). The WASM host
                // says the same words (`rand_int_range_fault`).
                return Err(Fault::at("DL0908", rand_int_range_fault(lo, hi), span));
            }
            // The span `hi - lo` is up to 2^64 - 1, past `Int`'s range: computed modulo 2^64 it is exact as a `u64`,
            // and the drawn offset added modulo 2^64 lands exactly in `lo..hi`. Plain `-` and `+` panicked a debug
            // build for a span past `Int::MAX` (RAND-SPAN-1); the WASM host has always computed it this way.
            let span = hi.wrapping_sub(lo) as u64;
            Ok(Value::Int(lo.wrapping_add((next_rand() % span) as i64)))
        }
        (ResourceKind::Rand, "float") => Ok(Value::Float((next_rand() as f64) / (u64::MAX as f64))),
        // Stage 10 (10e): the null sensor adapter — a read that cannot observe anything says so
        // honestly: `Err(NoDevice)`, never a fabricated measurement (invariant 50). 10f gave the
        // interpreter its own `Sensor` arm so a bound adapter can answer, and that arm returns
        // exactly this when no adapter is attached. This one stays as the floor for any caller
        // that reaches `call_cap_method` without a broker: the fallback for "no adapter" must be
        // absence in every path that can produce a reading, not just the one we remembered.
        (ResourceKind::Sensor, "read") => Ok(Value::err(Value::variant("NoDevice", vec![]))),
        _ => Err(Fault::at("DL0907", format!("unknown capability method `{method}` (checker bug)"), span)),
    }
}

pub fn call_secret_method(secret: &SecretVal, method: &str, args: &[Value], span: Span) -> Result<Value, Fault> {
    match method {
        "verify" => match args.first() {
            Some(Value::Secret(other)) => Ok(Value::Bool(secret.verify(other))),
            _ => Err(Fault::at("DL0907", "Secret.verify expects a Secret argument", span)),
        },
        // The only reader that hands the bytes to the PROGRAM (`get_with_secret` hands them to the egress client,
        // `map` to a pure function whose result stays a secret). Reaching here means the checker admitted Cap[Declassify].
        "expose" => Ok(Value::str(secret.reveal())),
        _ => Err(Fault::at("DL0907", format!("unknown Secret method `{method}` (checker bug)"), span)),
    }
}

pub fn call_str_method(s: &str, method: &str, args: &[Value], span: Span) -> Result<Value, Fault> {
    match method {
        "len" => Ok(Value::Int(s.chars().count() as i64)),
        "trim" => Ok(Value::str(s.trim().to_string())),
        "contains" => Ok(Value::Bool(s.contains(&str_arg(args, 0, span)?))),
        "starts_with" => Ok(Value::Bool(s.starts_with(&str_arg(args, 0, span)?))),
        "split" => {
            let sep = str_arg(args, 0, span)?;
            let parts: Vec<Value> = if sep.is_empty() {
                s.chars().map(|c| Value::str(c.to_string())).collect()
            } else {
                s.split(&sep).map(|p| Value::str(p.to_string())).collect()
            };
            Ok(Value::List(Rc::new(std::cell::RefCell::new(parts))))
        }
        "slice" => {
            let lo = int_arg(args, 0, span)?.max(0) as usize;
            let hi = int_arg(args, 1, span)?.max(0) as usize;
            let chars: Vec<char> = s.chars().collect();
            let lo = lo.min(chars.len());
            let hi = hi.min(chars.len()).max(lo);
            Ok(Value::str(chars[lo..hi].iter().collect::<String>()))
        }
        // P3 (D-V2-29). Full Unicode, locale-independent — and NOT a normalization a security
        // decision may rest on: these do not round-trip (German sharp s uppercases to two letters),
        // and four of the P22 campaign's defects were comparisons made on a different spelling of
        // the same string. The reference says so where a reader will see it.
        "to_upper" => Ok(Value::str(s.to_uppercase())),
        "to_lower" => Ok(Value::str(s.to_lowercase())),
        // An EMPTY pattern returns the receiver unchanged (D-V2-29 decision 6). Rust's `replace`
        // would insert `to` between every character, which is a surprise rather than a semantic;
        // unlike `split("")`, an empty replacement pattern has no natural reading.
        "replace" => {
            let from = str_arg(args, 0, span)?;
            let to = str_arg(args, 1, span)?;
            Ok(Value::str(if from.is_empty() { s.to_string() } else { s.replace(&from, &to) }))
        }
        // DEFINED as `split("")`, and `chars_agrees_with_split_on_the_empty_separator` pins it, so
        // the second spelling of one operation cannot drift from the first.
        "chars" => call_str_method(s, "split", &[Value::str(String::new())], span),
        // RW 2.37 (D-V2-225): the rest of an everyday string's table. Every position is a CHARACTER's (a Unicode scalar
        // value's), as `len`, `slice` and `s[i]` count — never a byte offset.
        "ends_with" => Ok(Value::Bool(s.ends_with(&str_arg(args, 0, span)?))),
        "is_empty" => Ok(Value::Bool(s.is_empty())),
        "trim_start" => Ok(Value::str(s.trim_start().to_string())),
        "trim_end" => Ok(Value::str(s.trim_end().to_string())),
        // The first (`find`) or last (`rfind`) place `sub` begins, as Python's `find` and `rfind` answer — `None` where
        // it does not occur. The empty `sub` occurs everywhere: at 0 for `find`, at `len` for `rfind`.
        "find" | "rfind" => {
            let sub = str_arg(args, 0, span)?;
            let at = if method == "find" { s.find(&sub) } else { s.rfind(&sub) };
            Ok(match at {
                Some(byte) => Value::variant("Some", vec![Value::Int(s[..byte].chars().count() as i64)]),
                None => Value::variant("None", vec![]),
            })
        }
        // How many times `sub` occurs, without overlapping, as Python's `count`: the empty `sub` occurs `len + 1` times.
        "count" => {
            let sub = str_arg(args, 0, span)?;
            Ok(Value::Int(if sub.is_empty() { s.chars().count() as i64 + 1 } else { s.matches(&sub).count() as i64 }))
        }
        "repeat" => {
            let n = int_arg(args, 0, span)?;
            if n < 0 {
                return Err(Fault::at("DL0908", format!("`repeat` takes a count of 0 or more, and this is {n}"), span));
            }
            let bytes = (s.len() as u128) * (n as u128);
            let mut out = new_str_of(bytes, "repeat", span)?;
            for _ in 0..n {
                out.push_str(s);
            }
            Ok(Value::str(out))
        }
        // `pad_left(width, fill)` puts copies of the one-character `fill` on the left until the text is `width`
        // characters (it right-aligns, as JavaScript's `padStart`); `pad_right` on the right. A text already that wide
        // is unchanged.
        "pad_left" | "pad_right" => {
            let width = int_arg(args, 0, span)?;
            let fill = str_arg(args, 1, span)?;
            let mut fills = fill.chars();
            let (Some(f), None) = (fills.next(), fills.next()) else {
                return Err(Fault::at(
                    "DL0908",
                    format!("`{method}` pads with one character, and its fill `{fill}` has {}", fill.chars().count()),
                    span,
                ));
            };
            let have = s.chars().count() as i128;
            let add = (i128::from(width) - have).max(0) as u128;
            let mut out = new_str_of(s.len() as u128 + add * f.len_utf8() as u128, method, span)?;
            if method == "pad_right" {
                out.push_str(s);
            }
            for _ in 0..add {
                out.push(f);
            }
            if method == "pad_left" {
                out.push_str(s);
            }
            Ok(Value::str(out))
        }
        // `s[i]`, the indexing the checker types as `Str`: no program can spell this name as a method.
        "[]" => str_index(s, int_arg(args, 0, span)?, span),
        _ => Err(Fault::at("DL0907", format!("unknown Str method `{method}`"), span)),
    }
}

/// RW 2.37: the most bytes a string `repeat` or a pad builds may hold, on both engines — 2^28, 256 MiB, as a range's
/// list holds 2^28 values. Past it the call is DL0908 before anything is allocated, never an abort: `"ab".repeat(10^12)`
/// would ask for 2 TB.
pub const STR_BUILD_MAX: u128 = 1 << 28;

/// An empty string with room for `bytes`, or DL0908 — past [`STR_BUILD_MAX`], or memory the process could not have.
fn new_str_of(bytes: u128, method: &str, span: Span) -> Result<String, Fault> {
    let too_big = || {
        Fault::at(
            "DL0908",
            format!("`{method}` would build a string of {bytes} bytes, more than one holds ({STR_BUILD_MAX})"),
            span,
        )
    };
    if bytes > STR_BUILD_MAX {
        return Err(too_big());
    }
    let mut out = String::new();
    out.try_reserve_exact(bytes as usize).map_err(|_| too_big())?;
    Ok(out)
}

/// RW 2.37: `s[i]`, the character at `i` as a one-character `Str` — a Unicode scalar value, counted as `len` and `slice`
/// count — or DL0903 past either end, in the words a list's index uses.
pub fn str_index(s: &str, n: i64, span: Span) -> Result<Value, Fault> {
    let at = usize::try_from(n).ok().and_then(|i| s.chars().nth(i));
    match at {
        Some(c) => Ok(Value::str(c.to_string())),
        None => Err(Fault::at("DL0903", format!("index {n} out of bounds (len {})", s.chars().count()), span)),
    }
}

/// RW 2.37: `x.to_fixed(digits)`, `x` written with exactly `digits` digits after the point, rounded to the nearest
/// (a tie to even, on `x`'s exact binary value — Python's `f"{x:.2f}"` and JavaScript's `toFixed` print the same digits).
/// A NaN and the infinities print as `str` prints them. `digits` runs 0 to 100, JavaScript's own range; past it, DL0908.
pub fn float_to_fixed(x: f64, digits: i64, span: Span) -> Result<String, Fault> {
    if !(0..=100).contains(&digits) {
        return Err(Fault::at("DL0908", format!("`to_fixed` takes 0 to 100 digits, and this is {digits}"), span));
    }
    if !x.is_finite() {
        return Ok(Value::Float(x).display());
    }
    Ok(format!("{x:.prec$}", prec = digits as usize))
}

/// The `Int` methods (RW 2.38, D-V2-223): pure, no effect row, on both engines — the WASM engine runs this same function
/// host-side (`delulu:math.int_method`), so the two cannot answer differently. Arithmetic is checked as the operators
/// are: `abs` and `pow` past the `Int` range fault DL0901, as `+` does. An argument the operation cannot take is
/// DL0908 (`pow` of a negative exponent, `clamp` with `lo > hi`). The `checked_` forms are the way to ask first: each
/// answers `None` where its operator would fault (DL0901 or DL0902) and `Some` of the operator's answer otherwise.
pub fn call_int_method(n: i64, method: &str, args: &[Value], span: Span) -> Result<Value, Fault> {
    let overflow = || Fault::at("DL0901", format!("integer overflow in `{method}`"), span);
    let opt = |v: Option<i64>| match v {
        Some(x) => Value::variant("Some", vec![Value::Int(x)]),
        None => Value::variant("None", vec![]),
    };
    Ok(match method {
        "abs" => Value::Int(n.checked_abs().ok_or_else(overflow)?),
        "min" => Value::Int(n.min(int_arg(args, 0, span)?)),
        "max" => Value::Int(n.max(int_arg(args, 0, span)?)),
        "clamp" => {
            let (lo, hi) = (int_arg(args, 0, span)?, int_arg(args, 1, span)?);
            if lo > hi {
                return Err(Fault::at(
                    "DL0908",
                    format!("`clamp({lo}, {hi})` names no value: the lower bound is above the upper"),
                    span,
                ));
            }
            Value::Int(n.clamp(lo, hi))
        }
        "pow" => {
            let e = int_arg(args, 0, span)?;
            if e < 0 {
                return Err(Fault::at(
                    "DL0908",
                    format!("`pow({e})`: an `Int` power takes an exponent of 0 or more (use `Float.pow` for a fraction)"),
                    span,
                ));
            }
            Value::Int(int_pow(n, e).ok_or_else(overflow)?)
        }
        "checked_add" => opt(n.checked_add(int_arg(args, 0, span)?)),
        "checked_sub" => opt(n.checked_sub(int_arg(args, 0, span)?)),
        "checked_mul" => opt(n.checked_mul(int_arg(args, 0, span)?)),
        // `None` for a zero divisor and for `Int::MIN / -1`, the two cases `/` and `%` fault on.
        "checked_div" => opt(n.checked_div(int_arg(args, 0, span)?)),
        "checked_rem" => opt(n.checked_rem(int_arg(args, 0, span)?)),
        _ => return Err(Fault::at("DL0907", format!("unknown Int method `{method}`"), span)),
    })
}

/// `n` to the power `e` (`e >= 0`), or `None` past the `Int` range. An exponent past `u32` overflows unless the base is
/// -1, 0 or 1, whose powers stay in range for every exponent.
fn int_pow(n: i64, e: i64) -> Option<i64> {
    match u32::try_from(e) {
        Ok(e) => n.checked_pow(e),
        Err(_) => match n {
            0 | 1 => Some(n),
            -1 => Some(if e % 2 == 0 { 1 } else { -1 }),
            _ => None,
        },
    }
}

/// The `Float` methods (RW 2.38, D-V2-223), run by the WASM engine host-side as `call_int_method` is. IEEE 754 binary64
/// throughout: a NaN or an infinity is a value, as `1.0 / 0.0` already is, never a fault. The transcendental functions
/// are the `libm` crate's (a port of musl's), not the platform's C library, so a program prints the same digits on
/// Linux, macOS and Windows; `sqrt`, `floor`, `ceil`, `trunc` and `abs` are exact or correctly rounded everywhere.
/// `round` rounds half away from zero (`2.5` → `3.0`, `-2.5` → `-3.0`). `min` and `max` are IEEE 754-2019's
/// `minimumNumber` and `maximumNumber`: a NaN loses to a number, and `-0.0` is below `0.0`, so the answer never depends
/// on the order of the operands. `clamp` with `lo > hi` or a NaN bound is DL0908; a NaN receiver stays NaN.
pub fn call_float_method(x: f64, method: &str, args: &[Value], span: Span) -> Result<Value, Fault> {
    let arg = |i: usize| match args.get(i) {
        Some(Value::Float(y)) => Ok(*y),
        _ => Err(Fault::at("DL0907", format!("expected a Float argument at position {i}"), span)),
    };
    let f = |y: f64| Ok(Value::Float(y));
    match method {
        "abs" => f(x.abs()),
        "min" => f(float_min(x, arg(0)?)),
        "max" => f(float_max(x, arg(0)?)),
        "clamp" => {
            let (lo, hi) = (arg(0)?, arg(1)?);
            if lo.is_nan() || hi.is_nan() || lo > hi {
                return Err(Fault::at(
                    "DL0908",
                    format!(
                        "`clamp({}, {})` names no value: the bounds must be numbers with the lower not above the upper",
                        Value::Float(lo).display(),
                        Value::Float(hi).display()
                    ),
                    span,
                ));
            }
            // A NaN stays a NaN: no bound is nearer to it than another.
            f(if x.is_nan() { x } else { float_max(lo, float_min(x, hi)) })
        }
        "sqrt" => f(x.sqrt()),
        "floor" => f(x.floor()),
        "ceil" => f(x.ceil()),
        "round" => f(x.round()),
        "trunc" => f(x.trunc()),
        "pow" => f(libm::pow(x, arg(0)?)),
        "sin" => f(libm::sin(x)),
        "cos" => f(libm::cos(x)),
        "tan" => f(libm::tan(x)),
        "asin" => f(libm::asin(x)),
        "acos" => f(libm::acos(x)),
        "atan" => f(libm::atan(x)),
        // `y.atan2(x)`: the angle of the point `(x, y)`, as C's `atan2(y, x)` — the receiver is the `y`.
        "atan2" => f(libm::atan2(x, arg(0)?)),
        "exp" => f(libm::exp(x)),
        "ln" => f(libm::log(x)),
        "log10" => f(libm::log10(x)),
        "is_nan" => Ok(Value::Bool(x.is_nan())),
        "is_finite" => Ok(Value::Bool(x.is_finite())),
        // The checked conversion: the builtin `int(x)` saturates (a NaN is 0, an infinity `Int`'s limit) and keeps that
        // meaning; `to_int` asks first, `None` where no `Int` is the truncated value.
        "to_int" => Ok(match float_to_int(x) {
            Some(n) => Value::variant("Some", vec![Value::Int(n)]),
            None => Value::variant("None", vec![]),
        }),
        // RW 2.37: the number formatting a report needs, `3.14159.to_fixed(2)` is `"3.14"`.
        "to_fixed" => Ok(Value::str(float_to_fixed(x, int_arg(args, 0, span)?, span)?)),
        _ => Err(Fault::at("DL0907", format!("unknown Float method `{method}`"), span)),
    }
}

/// `x` truncated toward zero, when that is an `Int`: `None` for a NaN, an infinity, and every value at or past
/// 2^63 in magnitude except -2^63 itself, which is `Int`'s minimum. Both bounds are exact in binary64, so the two
/// comparisons the range makes (`-2^63 <= x && x < 2^63`) decide it without rounding (a NaN fails both). The WASM engine
/// compiles the same two comparisons (`codegen.rs`, `compile_float_to_int`).
pub fn float_to_int(x: f64) -> Option<i64> {
    const TWO_63: f64 = 9_223_372_036_854_775_808.0;
    if (-TWO_63..TWO_63).contains(&x) {
        Some(x as i64)
    } else {
        None
    }
}

/// IEEE 754-2019 `minimumNumber`: a NaN loses to a number, and `-0.0` is below `0.0`.
fn float_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b < a || (b == a && b.is_sign_negative()) {
        b
    } else {
        a
    }
}

/// IEEE 754-2019 `maximumNumber`: a NaN loses to a number, and `0.0` is above `-0.0`.
fn float_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b > a || (b == a && a.is_sign_negative()) {
        b
    } else {
        a
    }
}

/// The ordered projection `List.sort` compares by. Deliberately NOT an `Ord` on `Value`: that would
/// define an order for every variant at once, including the opaque handles and `Float`, which is the
/// blanket answer D-V2-29 refused. `Bool` sorts false-before-true.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SortKey {
    Int(i64),
    Str(String),
}

/// The first-order methods of `Option` and `Result` (RW 2.50, D-V2-240): the receiver is the variant `variant` with
/// the payload `fields`. Every one is total: none faults on `None` or `Err`. The three that call a function (`map`,
/// `and_then`, `map_err`) are the interpreter's own, beside `List.map`, because they call back into evaluation.
///
/// A receiver is told apart by its constructor's name, which is all a value carries: the checker gives these methods
/// to `Option` and `Result` alone, so a variant of another type never reaches here from a checked program, and one
/// that does is refused as any unknown method is.
pub fn call_variant_method(variant: &str, fields: &[Value], method: &str, args: &[Value], span: Span) -> Result<Value, Fault> {
    let payload = || fields.first().cloned().unwrap_or(Value::Unit);
    let arg = |what: &str| {
        args.first().cloned().ok_or_else(|| Fault::at("DL0907", format!("`{method}` needs {what} (checker bug)"), span))
    };
    match (variant, method) {
        ("Some", "is_some") | ("None", "is_none") | ("Ok", "is_ok") | ("Err", "is_err") => Ok(Value::Bool(true)),
        ("None", "is_some") | ("Some", "is_none") | ("Err", "is_ok") | ("Ok", "is_err") => Ok(Value::Bool(false)),
        ("Some" | "Ok", "unwrap_or") => Ok(payload()),
        ("None" | "Err", "unwrap_or") => arg("a default"),
        ("Some", "ok_or") => Ok(Value::ok(payload())),
        ("None", "ok_or") => Ok(Value::err(arg("an error")?)),
        ("Ok", "ok") | ("Err", "err") => Ok(Value::variant("Some", vec![payload()])),
        ("Err", "ok") | ("Ok", "err") => Ok(Value::variant("None", vec![])),
        _ => Err(Fault::at("DL0907", format!("type has no method `{method}` on a `{variant}`"), span)),
    }
}

pub fn call_list_method(
    list: &Rc<std::cell::RefCell<Vec<Value>>>,
    method: &str,
    args: &[Value],
    span: Span,
) -> Result<Value, Fault> {
    match method {
        "len" => Ok(Value::Int(list.borrow().len() as i64)),
        "get" => {
            let i = int_arg(args, 0, span)?;
            match list.borrow().get(i as usize) {
                Some(v) => Ok(Value::variant("Some", vec![v.clone()])),
                None => Ok(Value::variant("None", vec![])),
            }
        }
        "push" => {
            if let Some(v) = args.first() {
                list.borrow_mut().push(v.clone());
            }
            Ok(Value::Unit)
        }
        // P3 (D-V2-29). `pop` MUTATES, like `push`, and is registered in `MUTATING_METHODS` so the
        // rcap pass refuses it through a `val` reference.
        "pop" => Ok(match list.borrow_mut().pop() {
            Some(v) => Value::variant("Some", vec![v]),
            None => Value::variant("None", vec![]),
        }),
        "is_empty" => Ok(Value::Bool(list.borrow().is_empty())),
        "reverse" => {
            let mut out = list.borrow().clone();
            out.reverse();
            Ok(Value::List(Rc::new(std::cell::RefCell::new(out))))
        }
        "concat" => {
            let mut out = list.borrow().clone();
            match args.first() {
                Some(Value::List(other)) => out.extend(other.borrow().iter().cloned()),
                _ => return Err(Fault::at("DL0907", "List.concat expects a List argument", span)),
            }
            Ok(Value::List(Rc::new(std::cell::RefCell::new(out))))
        }
        // The same clamping `Str.slice` uses, so the two agree: out-of-range is an empty slice, not
        // a fault, and `hi < lo` is empty rather than reversed.
        "slice" => {
            let lo = int_arg(args, 0, span)?.max(0) as usize;
            let hi = int_arg(args, 1, span)?.max(0) as usize;
            let items = list.borrow();
            let lo = lo.min(items.len());
            let hi = hi.min(items.len()).max(lo);
            Ok(Value::List(Rc::new(std::cell::RefCell::new(items[lo..hi].to_vec()))))
        }
        // RW 2.36: every `k`th element from the first; a step below 1 names no list (DL0908).
        "step_by" => {
            let k = int_arg(args, 0, span)?;
            if k < 1 {
                return Err(Fault::at("DL0908", step_by_fault(k), span));
            }
            let out: Vec<Value> = list.borrow().iter().step_by(usize::try_from(k).unwrap_or(usize::MAX)).cloned().collect();
            Ok(Value::List(Rc::new(std::cell::RefCell::new(out))))
        }
        // `Value::eq`, the same comparison `==` performs. The checker has already refused an opaque
        // element type with DL0605, which is what keeps `contains` and `==` from disagreeing.
        "contains" => {
            let needle = args.first().ok_or_else(|| Fault::at("DL0907", "List.contains expects an argument", span))?;
            Ok(Value::Bool(list.borrow().iter().any(|v| v.eq(needle))))
        }
        "join" => {
            let sep = str_arg(args, 0, span)?;
            let items = list.borrow();
            let mut parts: Vec<String> = Vec::with_capacity(items.len());
            for v in items.iter() {
                match v {
                    Value::Str(s) => parts.push(s.to_string()),
                    other => {
                        return Err(Fault::at(
                            "DL0907",
                            format!("List.join is defined on List[Str] (found `{}`) — checker bug", other.display()),
                            span,
                        ))
                    }
                }
            }
            Ok(Value::str(parts.join(&sep)))
        }
        // STABLE, and only over the three element types that have a total order — the checker has
        // refused the rest, `Float` by name (NaN). A stable sort means equal elements keep their
        // input order, so the answer is reproducible across runs and platforms; an unstable one
        // would make two green runs disagree for no visible reason.
        "sort" => {
            let mut out = list.borrow().clone();
            let key = |v: &Value| -> Option<SortKey> {
                match v {
                    Value::Int(i) => Some(SortKey::Int(*i)),
                    Value::Bool(b) => Some(SortKey::Int(i64::from(*b))),
                    Value::Str(s) => Some(SortKey::Str(s.to_string())),
                    _ => None,
                }
            };
            if let Some(bad) = out.iter().find(|v| key(v).is_none()) {
                return Err(Fault::at(
                    "DL0907",
                    format!("List.sort has no ordering for `{}` (checker bug)", bad.display()),
                    span,
                ));
            }
            // `sort_by_key` is Rust's STABLE sort, which is the property D-V2-29 promises: equal
            // elements keep their input order, so the answer is reproducible across runs.
            out.sort_by_key(&key);
            Ok(Value::List(Rc::new(std::cell::RefCell::new(out))))
        }
        _ => Err(Fault::at("DL0907", format!("unknown List method `{method}`"), span)),
    }
}

/// `Map[K, V]` (P3, D-V2-29). Every key arrives through [`MapKey::of`]; a `None` from it means the
/// checker admitted a key type it should have refused, which is why that path is a named checker-bug
/// fault rather than a silent skip. Iteration is the `BTreeMap`'s, which is ascending by key.
pub fn call_map_method(
    map: &Rc<std::cell::RefCell<std::collections::BTreeMap<crate::value::MapKey, Value>>>,
    method: &str,
    args: &[Value],
    span: Span,
) -> Result<Value, Fault> {
    use crate::value::MapKey;
    // The key argument, for the four methods that take one.
    let key = |args: &[Value]| -> Result<MapKey, Fault> {
        let v = args.first().ok_or_else(|| Fault::at("DL0907", format!("Map.{method} expects a key"), span))?;
        MapKey::of(v).ok_or_else(|| {
            Fault::at("DL0907", format!("`{}` cannot be a Map key — only Str, Int and Bool can (checker bug)", v.display()), span)
        })
    };
    match method {
        "len" => Ok(Value::Int(map.borrow().len() as i64)),
        "is_empty" => Ok(Value::Bool(map.borrow().is_empty())),
        "get" => Ok(match map.borrow().get(&key(args)?) {
            Some(v) => Value::variant("Some", vec![v.clone()]),
            None => Value::variant("None", vec![]),
        }),
        "contains_key" => Ok(Value::Bool(map.borrow().contains_key(&key(args)?))),
        // MUTATING — registered in `MUTATING_MAP_METHODS`, so a `val` receiver refuses it.
        "insert" => {
            let k = key(args)?;
            let v = args.get(1).cloned().unwrap_or(Value::Unit);
            map.borrow_mut().insert(k, v);
            Ok(Value::Unit)
        }
        "remove" => Ok(match map.borrow_mut().remove(&key(args)?) {
            Some(v) => Value::variant("Some", vec![v]),
            None => Value::variant("None", vec![]),
        }),
        // `keys` and `values` iterate the SAME map in the SAME order, so a caller may zip them. That
        // is a promise the reference makes, and `keys_and_values_are_in_the_same_order` pins it.
        "keys" => Ok(Value::List(Rc::new(std::cell::RefCell::new(map.borrow().keys().map(MapKey::to_value).collect())))),
        "values" => Ok(Value::List(Rc::new(std::cell::RefCell::new(map.borrow().values().cloned().collect())))),
        _ => Err(Fault::at("DL0907", format!("unknown Map method `{method}`"), span)),
    }
}

/// Free builtins (§11). Returns None when `name` is not a builtin.
pub fn call_builtin(name: &str, args: &[Value], span: Span) -> Option<Result<Value, Fault>> {
    Some(match name {
        // `Map()` — the empty map. A free builtin for the same reason `Some`/`None` are.
        "Map" => Ok(Value::Map(Rc::new(std::cell::RefCell::new(std::collections::BTreeMap::new())))),
        "Ok" => Ok(Value::ok(args.first().cloned().unwrap_or(Value::Unit))),
        "Err" => Ok(Value::err(args.first().cloned().unwrap_or(Value::Unit))),
        "Some" => Ok(Value::variant("Some", vec![args.first().cloned().unwrap_or(Value::Unit)])),
        "None" => Ok(Value::variant("None", vec![])),
        "str" => Ok(Value::str(args.first().map(|v| v.display()).unwrap_or_default())),
        "len" => Ok(match args.first() {
            Some(Value::Str(s)) => Value::Int(s.chars().count() as i64),
            Some(Value::List(l)) => Value::Int(l.borrow().len() as i64),
            // RW 2.36: a `Map`'s pairs — it answered 0 for every map, the checker letting `len(m)` through.
            Some(Value::Map(m)) => Value::Int(m.borrow().len() as i64),
            _ => return Some(Err(Fault::at("DL0907", "len expects a Str, a List or a Map", span))),
        }),
        "int" => Ok(match args.first() {
            Some(Value::Float(f)) => Value::Int(*f as i64),
            Some(Value::Int(i)) => Value::Int(*i),
            _ => Value::Int(0),
        }),
        "float" => Ok(match args.first() {
            Some(Value::Int(i)) => Value::Float(*i as f64),
            Some(Value::Float(f)) => Value::Float(*f),
            _ => Value::Float(0.0),
        }),
        "parse_int" => Ok(match args.first() {
            Some(Value::Str(s)) => match s.trim().parse::<i64>() {
                Ok(i) => Value::variant("Some", vec![Value::Int(i)]),
                Err(_) => Value::variant("None", vec![]),
            },
            _ => Value::variant("None", vec![]),
        }),
        // The float half of `parse_int`, and deliberately the SAME rule the lexer applies to a
        // literal (`delulu_syntax::num`) rather than a second one: text that names a magnitude
        // `Float` cannot hold is `None`, not a silent `inf` or `0.0`. That also closes the way in
        // for the non-finite words — without it, a data file containing `inf` could put infinity
        // into a program whose source is not allowed to write it.
        "parse_float" => Ok(match args.first() {
            Some(Value::Str(s)) => match delulu_syntax::num::float_from_text(s.trim()) {
                delulu_syntax::num::FloatText::Value(f) => Value::variant("Some", vec![Value::Float(f)]),
                _ => Value::variant("None", vec![]),
            },
            _ => Value::variant("None", vec![]),
        }),
        // RW 2.36: `range(lo, hi)` is `lo..hi` (the checker holds it to two `Int`s), built by the one bounded builder.
        "range" => match (args.first(), args.get(1)) {
            (Some(Value::Int(lo)), Some(Value::Int(hi))) => range_list(*lo, *hi, false, span),
            _ => Err(Fault::at("DL0907", "range expects (Int, Int)", span)),
        },
        "push" => {
            if let (Some(Value::List(l)), Some(v)) = (args.first(), args.get(1)) {
                l.borrow_mut().push(v.clone());
                Ok(Value::Unit)
            } else {
                Err(Fault::at("DL0907", "push expects (List, value)", span))
            }
        }
        // Stage 8 (phase 8a, spec §2): assertion failure is a PANIC — the fault message
        // carries the compared values, the span carries file/line (the 8g runner lifts both
        // into the structured JSON failure payload). Only non-opaque values reach here: the
        // checker refuses `assert_eq` on opaque types (DL0605, R-5) before anything runs.
        "assert" => match args.first() {
            Some(Value::Bool(true)) => Ok(Value::Unit),
            Some(Value::Bool(false)) => Err(Fault::at("DL1707", "assertion failed", span)),
            _ => Err(Fault::at("DL0907", "assert expects a Bool condition", span)),
        },
        "assert_eq" => match (args.first(), args.get(1)) {
            (Some(a), Some(b)) if a.eq(b) => Ok(Value::Unit),
            (Some(a), Some(b)) => {
                Err(Fault::at("DL1707", format!("assertion failed: `{}` != `{}`", a.display(), b.display()), span))
            }
            _ => Err(Fault::at("DL0907", "assert_eq expects two values", span)),
        },
        _ => return None,
    })
}

// ----- argument helpers ----------------------------------------------------

/// What the program is told for an egress answer: `Result[Str, NetErr]`.
pub(crate) fn answer_value(a: crate::egress::Answer) -> Value {
    match a {
        crate::egress::Answer::Body(b) => Value::ok(Value::str(b)),
        crate::egress::Answer::Refused => Value::err(net_err("Refused")),
        crate::egress::Answer::Timeout => Value::err(net_err("Timeout")),
        crate::egress::Answer::Other(m) => Value::err(Value::variant("Other", vec![Value::str(m)])),
    }
}

/// P9-04 (a), D-V2-128: an `http` method's headers, in the map's own order (ascending by name); none for `get`. The
/// checker admits only a `Map[Str, Str]`; anything else here is its bug, said as one.
pub(crate) fn headers_arg(args: &[Value], method: &str, span: Span) -> Result<Vec<(String, String)>, Fault> {
    if method == "get" {
        return Ok(Vec::new());
    }
    let bug = || Fault::at("DL0907", format!("http.{method} expects a Map[Str, Str] of headers (checker bug)"), span);
    let Some(Value::Map(m)) = args.get(1) else { return Err(bug()) };
    let mut hs = Vec::new();
    for (k, v) in m.borrow().iter() {
        match (k, v) {
            (crate::value::MapKey::Str(name), Value::Str(value)) => hs.push((name.clone(), value.to_string())),
            _ => return Err(bug()),
        }
    }
    Ok(hs)
}

pub(crate) fn str_arg(args: &[Value], i: usize, span: Span) -> Result<String, Fault> {
    match args.get(i) {
        Some(Value::Str(s)) => Ok(s.to_string()),
        _ => Err(Fault::at("DL0907", format!("expected a Str argument at position {i}"), span)),
    }
}
/// RW 2.36: the most values a range built as a list holds, on both engines: 2^28, a list of 2 GiB in the WASM engine's
/// memory (WebAssembly's is at most 4 GiB). A longer range is DL0908 before anything is allocated — iterated by `for`,
/// a range builds no list and has no such limit. Without it, `range(0, 1000000000000)` aborted the interpreter
/// (`memory allocation of 40000000000000 bytes failed`, SIGABRT) and `range(-9223372036854775807, 9223372036854775807)`
/// panicked (`capacity overflow`): a process ended without a code.
pub const RANGE_LIST_MAX: u64 = 1 << 28;

/// RW 2.36: how many `Int`s `lo..hi` (`inclusive`: `lo..=hi`) names, or the DL0908 text — the same on both engines —
/// for one longer than a list holds. Counted in `i128`, so no pair of bounds overflows.
pub fn range_len(lo: i64, hi: i64, inclusive: bool) -> Result<u64, String> {
    let n = i128::from(hi) - i128::from(lo) + i128::from(inclusive);
    let n = n.max(0) as u128;
    if n > u128::from(RANGE_LIST_MAX) {
        let op = if inclusive { "..=" } else { ".." };
        return Err(format!(
            "`{lo}{op}{hi}` names {n} values, more than a list holds ({RANGE_LIST_MAX}) — iterate it with `for`, which \
             builds no list"
        ));
    }
    Ok(n as u64)
}

/// RW 2.36: the list `lo..hi` (or `lo..=hi`) stands for, or DL0908 — for a range longer than a list holds, or one whose
/// memory the process could not have (a capped address space). Never an abort.
pub fn range_list(lo: i64, hi: i64, inclusive: bool, span: Span) -> Result<Value, Fault> {
    let n = range_len(lo, hi, inclusive).map_err(|m| Fault::at("DL0908", m, span))?;
    let mut items: Vec<Value> = Vec::new();
    if items.try_reserve_exact(n as usize).is_err() {
        let op = if inclusive { "..=" } else { ".." };
        return Err(Fault::at(
            "DL0908",
            format!("`{lo}{op}{hi}` names {n} values, and memory for them could not be had — iterate it with `for`, which builds no list"),
            span,
        ));
    }
    // `n` values from `lo`: the last is `lo + n - 1`, which is `hi - 1` or `hi` and so never overflows.
    items.extend((0..n as i64).map(|k| Value::Int(lo + k)));
    Ok(Value::List(Rc::new(std::cell::RefCell::new(items))))
}

/// RW 2.36: the text of `step_by`'s DL0908, the one both engines report for a step below 1.
pub fn step_by_fault(k: i64) -> String {
    format!("`step_by(k)` keeps every `k`th element, so it needs a step of 1 or more; it was given {k} — to count down, `reverse()` first")
}

/// RW 2.35: `a << n` (`left`) or `a >> n` — an `Int`'s 64 bits moved `n` places — or the DL0908 text, the same on both
/// engines, for a count outside 0 to 63. A left shift brings zeros in on the right and drops the bits moved past the
/// 64th: it moves bits and is not a checked multiplication, so `1 << 63` is `Int`'s smallest value, not a fault. A
/// right shift copies the sign bit in on the left (arithmetic: `-8 >> 1` is `-4`, and `-1 >> 63` is `-1`). A count
/// the 64 bits do not have is a fault, never a count taken modulo 64 (`1 << 64` is not `1`).
pub fn shift(left: bool, a: i64, n: i64) -> Result<i64, String> {
    if !(0..=63).contains(&n) {
        return Err(shift_count_fault(left, n));
    }
    Ok(if left { a.wrapping_shl(n as u32) } else { a.wrapping_shr(n as u32) })
}

/// RW 2.35: the text of a shift's DL0908, the one both engines report for a count outside 0 to 63.
pub fn shift_count_fault(left: bool, n: i64) -> String {
    let op = if left { "<<" } else { ">>" };
    format!("`{op}` moves an `Int`'s 64 bits by a count from 0 to 63; it was given a count of {n}")
}

/// The text of DL0909 (D-V2-241), the one both engines report when `main` returns `Err(error)`: the error as `str` gives
/// it, or — `None`, for an error whose type can hold a value `str` refuses — that there was one and why it is not shown.
pub fn main_error_words(error: Option<&Value>) -> String {
    match error {
        Some(e) => format!("`main` returned `Err`: {}", e.display()),
        None => "`main` returned `Err`; its error is not shown, because its type can hold a secret or a capability".to_string(),
    }
}

/// The text of `rand.int`'s DL0908, the one both engines report for a range with no value in it (A15, D-V2-190).
pub fn rand_int_range_fault(lo: i64, hi: i64) -> String {
    format!("rand.int(lo, hi) draws from lo up to but not including hi, so it needs lo < hi; it was given lo = {lo}, hi = {hi}")
}

fn int_arg(args: &[Value], i: usize, span: Span) -> Result<i64, Fault> {
    match args.get(i) {
        Some(Value::Int(n)) => Ok(*n),
        _ => Err(Fault::at("DL0907", format!("expected an Int argument at position {i}"), span)),
    }
}
fn list_str_arg(args: &[Value], i: usize, span: Span) -> Result<Vec<String>, Fault> {
    match args.get(i) {
        Some(Value::List(l)) => Ok(l.borrow().iter().map(|v| v.display()).collect()),
        _ => Err(Fault::at("DL0907", "expected a List[Str] argument", span)),
    }
}
fn io_err(variant: &str) -> Value {
    Value::variant(variant, if variant == "Other" { vec![Value::str("error")] } else { vec![] })
}
fn net_err(variant: &str) -> Value {
    Value::variant(variant, vec![])
}
fn io_err_for(e: &std::io::Error) -> Value {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => io_err("NotFound"),
        PermissionDenied => io_err("Denied"),
        _ => Value::variant("Other", vec![Value::str(io_other_text(e))]),
    }
}

/// What an `IoErr::Other` says: the kind of failure, in Rust's words (`invalid filename`, `is a directory`), the same on
/// every OS and both engines. B11 (the agent test campaign): it was the OS's own message, in the machine's language,
/// with its error number — text a program could branch on and that differed by machine.
pub fn io_other_text(e: &std::io::Error) -> String {
    e.kind().to_string()
}
/// DL0904 for a path that passed the scope check and then was not inside the grant when it was
/// opened (FS-RACE-1) — the same code as every other escape, with the reason in the text.
fn escaped_at_open(rel: &str, why: &str, span: Span) -> Fault {
    Fault::at("DL0904", format!("path `{rel}` escapes the granted scope — {why}"), span)
}

fn scope_bug(span: Span) -> Fault {
    Fault::at("DL0907", "capability scope mismatch (checker bug)", span)
}

// A small, non-cryptographic xorshift PRNG for `Cap[Rand]`. Deterministic replay (spec §6.2):
// `set_rand_seed` reseeds this thread-local generator so two runs with the same seed produce
// identical `Cap[Rand]` sequences (required by the fuzz harness and agent debugging loops).
use std::cell::Cell;
thread_local! {
    static RNG: Cell<u64> = Cell::new(seed());
    /// The key the next actor spawned from this thread derives its generator from, and how many it has derived so far
    /// ([`next_spawn_key`]; ACTOR-DETERMINISM-1, D-V2-192).
    static SPAWN: Cell<(u64, u64)> = Cell::new((wall_nanos(), 0));
    static FIXED_CLOCK: Cell<Option<i64>> = const { Cell::new(None) };
    /// When `Some`, `Cap[Console]` output is captured into this buffer instead of stdout — used by
    /// tests and by the WASM backend's two-engine parity harness (§9). Off by default.
    static CAPTURE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Turn Console output capture on (fresh empty buffer) or off (restore stdout).
pub fn set_capture(on: bool) {
    CAPTURE.with(|c| *c.borrow_mut() = if on { Some(String::new()) } else { None });
}

/// Take and clear the captured Console output, if capture is on.
pub fn take_capture() -> Option<String> {
    CAPTURE.with(|c| c.borrow_mut().take())
}

/// Emit a Console string: to the capture buffer if capturing, else to real stdout.
fn emit_console(s: &str, newline: bool) {
    let captured = CAPTURE.with(|c| {
        let mut b = c.borrow_mut();
        if let Some(buf) = b.as_mut() {
            buf.push_str(s);
            if newline {
                buf.push('\n');
            }
            true
        } else {
            false
        }
    });
    if !captured {
        if newline {
            println!("{s}");
        } else {
            print!("{s}");
        }
    }
}
fn wall_nanos() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0)
}
fn seed() -> u64 {
    rng_state_from_seed(wall_nanos())
}
fn next_rand() -> u64 {
    RNG.with(|r| {
        let mut x = r.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        r.set(x);
        x
    })
}

/// Deterministic replay (spec §6.2): reseed `Cap[Rand]`'s thread-local xorshift generator. Two
/// runs on the same thread that call `set_rand_seed` with the same value produce identical
/// `rand.int`/`rand.float` sequences; different seeds diverge, every seed but one pair starting from a state of its
/// own ([`rng_state_from_seed`], which `seed()` applies to the non-deterministic default too).
pub fn set_rand_seed(seed: u64) {
    RNG.with(|r| r.set(rng_state_from_seed(seed)));
    SPAWN.with(|s| s.set((seed, 0)));
}

/// An actor's own `Cap[Rand]` stream (ACTOR-DETERMINISM-1, D-V2-192). The generator is a thread-local and an actor runs
/// on a worker thread, which `--seed` never reached, so an actor's draws differed on every run. Each actor now carries
/// its stream between turns, installed for a turn by [`swap_rand_stream`]; its turns run one at a time, so its draws
/// depend on its key and its own messages, not on which worker runs it.
#[derive(Clone, Copy, Debug)]
pub struct RandStream {
    state: u64,
    key: u64,
    spawned: u64,
}

impl RandStream {
    /// The stream of an actor spawned with `key` ([`next_spawn_key`]).
    pub fn from_key(key: u64) -> RandStream {
        RandStream { state: rng_state_from_seed(key), key, spawned: 0 }
    }
}

/// The key for the next actor spawned from this thread's current stream: the stream's own key and how many actors it
/// has spawned, mixed. `main`'s key is the run's seed; an actor's is the one its spawner gave it.
pub fn next_spawn_key() -> u64 {
    SPAWN.with(|s| {
        let (key, n) = s.get();
        s.set((key, n + 1));
        rng_state_from_seed(key ^ rng_state_from_seed(n))
    })
}

/// Make `stream` this thread's generator for one actor turn; returns the one it replaces, to be put back after the turn.
pub fn swap_rand_stream(stream: RandStream) -> RandStream {
    let state = RNG.with(|r| r.replace(stream.state));
    let (key, spawned) = SPAWN.with(|s| s.replace((stream.key, stream.spawned)));
    RandStream { state, key, spawned }
}

/// The fixed clock this thread reads, if any — for an actor worker to adopt the run's (ACTOR-DETERMINISM-1).
pub fn fixed_clock_ms() -> Option<i64> {
    FIXED_CLOCK.with(|c| c.get())
}

/// The generator's starting state for a seed, the same on both engines: the seed mixed by splitmix64, a bijection on
/// `u64`, so every seed starts somewhere of its own (D-V2-191). It was `seed | 1`: every even seed drew its odd
/// neighbour's sequence, and a small seed started xorshift so near zero that its first draws were tiny (seed 1's first
/// `r.float()` was 5.9e-11). xorshift stays at zero forever, so the one seed that mixes to zero
/// (`2^64 - 0x9E37_79B9_7F4A_7C15`) starts at that constant instead, where `0xCD36_DA00_563C_5EF6` also starts: 2^64
/// seeds into 2^64 - 1 nonzero states share at least one, and this is the only pair.
pub fn rng_state_from_seed(seed: u64) -> u64 {
    const GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut z = seed.wrapping_add(GAMMA);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    match z ^ (z >> 31) {
        0 => GAMMA,
        state => state,
    }
}

/// Deterministic replay (spec §6.2): fix `Cap[Clock].now_ms()` to always return `ms` on this
/// thread. `None` restores the real wall clock.
pub fn set_fixed_clock_ms(ms: Option<i64>) {
    FIXED_CLOCK.with(|c| c.set(ms));
}

#[cfg(test)]
mod determinism_tests {
    use super::*;

    #[test]
    fn same_seed_reproduces_the_same_rand_sequence() {
        set_rand_seed(42);
        let a: Vec<u64> = (0..8).map(|_| next_rand()).collect();
        set_rand_seed(42);
        let b: Vec<u64> = (0..8).map(|_| next_rand()).collect();
        assert_eq!(a, b, "same seed must reproduce the same xorshift sequence");
    }

    #[test]
    fn different_seeds_diverge() {
        set_rand_seed(1);
        let a: Vec<u64> = (0..8).map(|_| next_rand()).collect();
        set_rand_seed(2);
        let b: Vec<u64> = (0..8).map(|_| next_rand()).collect();
        assert_ne!(a, b, "different seeds should (overwhelmingly likely) diverge");
    }

    /// Every seed its own sequence (D-V2-191). The state was `seed | 1`, so `--seed 2` and `--seed 3` drew one sequence,
    /// as did every even seed and the odd one after it, and seed 0 shared its sequence with `0x9E3779B8` and `0x9E3779B9`.
    #[test]
    fn neighbouring_seeds_draw_different_sequences() {
        let mut seen = std::collections::HashMap::new();
        for seed in (0..64u64).chain([0x9E37_79B8, 0x9E37_79B9, u64::MAX - 1, u64::MAX]) {
            set_rand_seed(seed);
            let draws: Vec<u64> = (0..4).map(|_| next_rand()).collect();
            if let Some(other) = seen.insert(draws, seed) {
                panic!("seeds {other} and {seed} draw the same sequence");
            }
        }
    }

    /// A small seed was a nearly empty xorshift state, so its first draws were tiny: seed 1's first `r.float()` was
    /// 5.9e-11, and every seed from 1 to 64 drew a first float below 0.01. Mixed, they spread over the range.
    #[test]
    fn a_small_seeds_first_draw_is_spread_over_the_range() {
        let firsts: Vec<f64> = (1..=64u64)
            .map(|s| {
                set_rand_seed(s);
                next_rand() as f64 / u64::MAX as f64
            })
            .collect();
        let mean = firsts.iter().sum::<f64>() / firsts.len() as f64;
        assert!((0.3..0.7).contains(&mean), "the first draws of seeds 1..=64 average {mean}: {firsts:?}");
        let tiny = firsts.iter().filter(|f| **f < 0.01).count();
        assert!(tiny <= 4, "{tiny} of 64 small seeds draw a first float below 0.01: {firsts:?}");
    }

    /// The one seed that splitmix64 mixes to zero, where xorshift would draw zeros forever, starts where
    /// `0xCD36_DA00_563C_5EF6` does. Both seeds come from inverting splitmix64: `0x61C8_8646_80B5_83EB` is
    /// `2^64 - 0x9E37_79B9_7F4A_7C15`, and the other mixes to `0x9E37_79B9_7F4A_7C15`.
    #[test]
    fn the_seed_that_mixes_to_zero_still_draws() {
        assert_eq!(rng_state_from_seed(0x61C8_8646_80B5_83EB), rng_state_from_seed(0xCD36_DA00_563C_5EF6));
        set_rand_seed(0x61C8_8646_80B5_83EB);
        assert!((0..4).map(|_| next_rand()).all(|x| x != 0), "a zero state draws zeros forever");
    }

    #[test]
    fn zero_seed_is_mapped_to_a_nonzero_deterministic_seed() {
        // The xorshift generator is a fixed point at zero (0 ^ ... == 0 forever); a literal
        // `--seed 0` must not silently produce an all-zero, non-random-looking sequence.
        set_rand_seed(0);
        let first = next_rand();
        assert_ne!(first, 0);
        set_rand_seed(0);
        let again = next_rand();
        assert_eq!(first, again, "seed 0 must still be deterministic");
    }

    #[test]
    fn fixed_clock_overrides_the_cap_clock_now_ms_primitive() {
        set_fixed_clock_ms(Some(1_700_000_000_123));
        let cap = CapVal { kind: ResourceKind::Clock, scope: CapScope::Clock };
        let span = Span::new(0, 0, 0);
        let v = call_cap_method(&cap, "now_ms", &[], span).expect("now_ms should not fault");
        set_fixed_clock_ms(None);
        match v {
            Value::Int(ms) => assert_eq!(ms, 1_700_000_000_123),
            other => panic!("expected Int, got {other:?}"),
        }
    }

    #[test]
    fn clearing_the_fixed_clock_restores_the_wall_clock() {
        set_fixed_clock_ms(Some(1));
        set_fixed_clock_ms(None);
        let cap = CapVal { kind: ResourceKind::Clock, scope: CapScope::Clock };
        let span = Span::new(0, 0, 0);
        let before = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
        let v = call_cap_method(&cap, "now_ms", &[], span).expect("now_ms should not fault");
        match v {
            Value::Int(ms) => assert!((ms - before).abs() < 60_000, "expected a real wall-clock value, got {ms}"),
            other => panic!("expected Int, got {other:?}"),
        }
    }
}

/// Filesystem containment — the boundary [`contains_on_disk`] draws, and the one it does NOT.
///
/// Found by the P20 red team, 2026-08-08. C84 closed the *reparse-point* escape: a symlink or
/// junction inside a granted directory, pointing outside it, is refused because
/// `std::fs::canonicalize` resolves it and the resolved path no longer prefixes the root. These
/// tests lock that (regression) **and** pin the boundary a hardlink sits on the far side of, so a
/// future reader meets it as an executed fact rather than discovering it the way the red team did.
///
/// **Why a hardlink is different, and why this is a documented boundary rather than a fixed bug.** A
/// hardlink is not a reparse point: it is a second *directory entry* for one file record, and the
/// file genuinely resides at both names. `canonicalize` correctly reports a hardlink inside the
/// grant as inside the grant, because it *is* — there is no "real location" elsewhere to resolve to.
/// Three things make this narrower than the C84 escape it superficially resembles, and all three are
/// verified rather than asserted in `docs/design/HARDENING_CAMPAIGN.md` (finding P20-R1):
///
/// 1. **Not workspace-deliverable.** A hardlink does not survive `git`/archive: content is stored,
///    the link relation is not, so a clone cannot carry a hardlink aimed at the victim's files. The
///    C84 symlink/junction — which stores a path string — can, which is why *it* was the urgent one.
/// 2. **Requires prior local access.** Creating the link needs the attacker to open the target, so
///    they already reach the secret; delulu grants them nothing new.
/// 3. **No cheap, cross-platform fix exists.** Deciding "does this file also have a name outside the
///    grant?" needs enumerating every hardlink of an inode. Windows can (`FindFirstFileNameW`);
///    POSIX has no such call short of walking the whole filesystem. A Windows-only defense would make
///    containment platform-dependent — the one thing this project refuses, because the same program
///    would then confine differently on Linux and Windows.
///
/// # The other boundary: this is a check-then-open, so there is a race (CONTAIN-TOCTOU-1)
///
/// Named here because this doc claims to state the boundary `contains_on_disk` draws *and the one it
/// does not*, and until 2026-08-10 it listed only the hardlink. The containment decision is made by
/// resolving the path, and the operation that follows re-opens it **by name**. Between those two
/// moments the filesystem can change: anything able to write into the granted directory can replace
/// a checked plain file with a symlink and have the subsequent write follow it out.
///
/// What this does and does not mean:
///
/// - **It is not reachable by the confined program itself through this API.** A DeluluLang program
///   holding only `Cap[FsWrite]` cannot create a symlink — the primitive table exposes no such
///   operation — so winning this race requires a *second*, concurrent writer.
/// - That second writer is a same-uid process (**category 7**, already outside the proof boundary and
///   documented in `ROOT_ISSUANCE_TRUST_BOUNDARY.md`), **or** any other party who can write into the
///   granted directory — which is the case worth stating, because a grant aimed at a shared location
///   such as `/tmp` hands that ability to everyone on the machine.
/// - **Closing it properly needs the OS, not more path logic.** The fix is to open first and check
///   the opened handle (`O_NOFOLLOW`/`openat2` on Linux, `FILE_FLAG_OPEN_REPARSE_POINT` on Windows),
///   which is exactly the platform-dependent containment fact 3 above refuses. So it is stated, with
///   its threat model, rather than papered over — the same disposition the hardlink gets.
///
/// **Deployment consequence, in one sentence:** grant filesystem scopes that point at directories
/// only the program's own user can write, never at a shared or world-writable one.
#[cfg(test)]
mod containment_tests {
    use super::contains_on_disk;
    use std::fs;
    use std::path::Path;

    fn unique_dir(tag: &str) -> std::path::PathBuf {
        let base = std::env::temp_dir().join(format!(
            "delulu-contain-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir_all(base.join("grant")).unwrap();
        fs::create_dir_all(base.join("outside")).unwrap();
        base
    }

    /// A plain file inside the grant is inside it; a plain file outside is outside. The floor.
    #[test]
    fn a_plain_file_is_contained_iff_it_is_under_the_root() {
        let base = unique_dir("plain");
        let grant = base.join("grant");
        let inside = grant.join("ok.txt");
        let outside = base.join("outside").join("secret.txt");
        fs::write(&inside, b"ok").unwrap();
        fs::write(&outside, b"secret").unwrap();
        assert!(contains_on_disk(&grant, &inside), "a file under the grant must be contained");
        assert!(!contains_on_disk(&grant, &outside), "a file outside the grant must not be");
        let _ = fs::remove_dir_all(&base);
    }

    /// **C84 regression lock.** A symlink inside the grant, pointing outside it, must resolve and be
    /// rejected. Symlink creation needs privilege on Windows (Developer Mode / admin); when it is not
    /// available the assertion is skipped rather than failing, since the mechanism under test —
    /// `canonicalize` resolving a reparse point — is identical to the junction path exercised
    /// end-to-end elsewhere, and a POSIX runner exercises it every time.
    #[test]
    fn a_symlink_escaping_the_grant_is_not_contained() {
        let base = unique_dir("symlink");
        let grant = base.join("grant");
        let secret = base.join("outside").join("secret.txt");
        fs::write(&secret, b"secret").unwrap();
        let link = grant.join("escape.txt");

        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&secret, &link).is_ok();
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&secret, &link).is_ok();

        if made {
            assert!(
                !contains_on_disk(&grant, &link),
                "C84: a symlink resolving outside the grant must not be reported contained"
            );
            // And the control: the same mechanism must still admit a link that stays inside.
            let inner = grant.join("inner.txt");
            fs::write(&inner, b"x").unwrap();
            let good = grant.join("good_link.txt");
            #[cfg(unix)]
            let good_made = std::os::unix::fs::symlink(&inner, &good).is_ok();
            #[cfg(windows)]
            let good_made = std::os::windows::fs::symlink_file(&inner, &good).is_ok();
            if good_made {
                assert!(contains_on_disk(&grant, &good), "a link that stays inside must be contained");
            }
        } else {
            eprintln!("skipped: symlink creation not permitted on this host (needs privilege)");
        }
        let _ = fs::remove_dir_all(&base);
    }

    /// **SYMLINK-DANGLE-1 regression lock.** A symlink inside the grant aimed OUTSIDE it, whose
    /// target does not exist yet, must not be reported contained. Before the fix this returned
    /// `true`: `canonicalize` fails on a dangling link exactly as it fails on an absent name, so the
    /// nearest-existing-ancestor walk re-appended the link's own name as a "plain name" and the
    /// prefix check passed — after which the caller opened the path, the OS followed the link, and
    /// the file was created outside the grant. Verified end-to-end before the fix (write returned
    /// `Ok`, file appeared outside); this is the unit-level lock.
    #[test]
    fn a_dangling_symlink_aimed_outside_the_grant_is_not_contained() {
        let base = unique_dir("dangling-out");
        let grant = base.join("grant");
        // Deliberately NOT created — the whole point is that the target does not exist.
        let victim = base.join("outside").join("pwned.txt");
        assert!(!victim.exists(), "the target must be absent for this to be the dangling case");
        let link = grant.join("log.txt");

        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&victim, &link).is_ok();
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&victim, &link).is_ok();

        if made {
            assert!(
                !contains_on_disk(&grant, &link),
                "SYMLINK-DANGLE-1: a dangling symlink aimed outside the grant must not be reported \
                 contained — opening it creates the file at the target, outside the grant"
            );
        } else {
            eprintln!("skipped: symlink creation not permitted on this host (needs privilege)");
        }
        let _ = fs::remove_dir_all(&base);
    }

    /// The deliberate narrowing, pinned so it is a decision and not a surprise: a dangling link that
    /// points back INSIDE the grant is refused too. Telling it apart from the escaping one means
    /// resolving the link by hand, and when the alternative is guessing where a write lands,
    /// narrowing is the safe direction. If this is ever relaxed it must be a conscious change.
    #[test]
    fn a_dangling_symlink_aimed_inside_the_grant_is_also_refused() {
        let base = unique_dir("dangling-in");
        let grant = base.join("grant");
        let inside_target = grant.join("not_yet.txt"); // absent on purpose
        let link = grant.join("alias.txt");

        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&inside_target, &link).is_ok();
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&inside_target, &link).is_ok();

        if made {
            assert!(
                !contains_on_disk(&grant, &link),
                "a dangling link is refused regardless of where it aims — narrowing is the safe \
                 direction (SYMLINK-DANGLE-1 disposition)"
            );
        } else {
            eprintln!("skipped: symlink creation not permitted on this host (needs privilege)");
        }
        let _ = fs::remove_dir_all(&base);
    }

    /// **The over-narrowing guard.** The SYMLINK-DANGLE-1 fix must not refuse ordinary programs: a
    /// file that simply does not exist yet — the common case for every `write_text` that creates its
    /// output — is still contained, and so is a not-yet-existing file in a not-yet-existing
    /// subdirectory. Without this, a fix aimed at the escape could quietly break every write.
    #[test]
    fn a_not_yet_existing_file_under_the_grant_is_still_contained() {
        let base = unique_dir("absent");
        let grant = base.join("grant");
        let fresh = grant.join("brand_new.txt");
        assert!(!fresh.exists());
        assert!(contains_on_disk(&grant, &fresh), "a write must still be able to create its own file inside the grant");
        let deeper = grant.join("sub").join("deeper").join("out.txt");
        assert!(
            contains_on_disk(&grant, &deeper),
            "a not-yet-existing path under the grant stays contained (the open itself may still \
             fail if the parent is missing — that is an IO error, not a containment decision)"
        );
        let _ = fs::remove_dir_all(&base);
    }

    /// RW 4.17 (a hypothesis, measured): a filesystem that ignores Unicode normalization (macOS's APFS)
    /// opens `café` written precomposed (NFC) and decomposed (NFD) as ONE file. The Guard and the broker
    /// decide on the resolved spelling (GUARD-ALIAS-1), so wherever both spellings reach one file they
    /// must resolve to one spelling, or a seal written in one is walked past in the other. Where the
    /// filesystem keeps them apart (ext4, NTFS) the second spelling names no file, and nothing is
    /// claimed. Prints what each resolves to, so the first runner read is also the measurement.
    #[test]
    fn two_normalizations_of_one_file_resolve_to_one_spelling() {
        use super::{pin_fs, resolve_spelling};
        let base = unique_dir("nfc");
        let grant = base.join("grant");
        fs::create_dir_all(grant.join("caf\u{e9}")).unwrap();
        fs::write(grant.join("caf\u{e9}").join("key.txt"), b"k").unwrap();
        let (nfc, nfd) = ("caf\u{e9}/key.txt", "cafe\u{301}/key.txt");
        let same_file = fs::read(grant.join(nfd)).is_ok();
        let (rc, rd) = (resolve_spelling(&grant.join(nfc)), resolve_spelling(&grant.join(nfd)));
        let (pc, pd) = (pin_fs(&grant, nfc), pin_fs(&grant, nfd));
        eprintln!("RW 4.17: one file under both spellings: {same_file}; resolved {rc:?} / {rd:?}; pinned {pc:?} / {pd:?}");
        assert!(rc.is_some() && pc.is_some(), "the precomposed spelling resolves at all");
        if same_file {
            assert_eq!(rc, rd, "one file, two spellings for the Guard to compare");
            assert_eq!(pc, pd, "one file, two pins");
        }
        // A name that does not exist yet keeps the spelling it was written in — the Guard's comparison folds it (D-V2-156).
        let absent = |n: &str| resolve_spelling(&grant.join(n)).map(|p| p.ends_with(n));
        eprintln!(
            "RW 4.17: an absent name keeps its spelling: NFC {:?}, NFD {:?}",
            absent("n\u{e9}.txt"),
            absent("ne\u{301}.txt")
        );
        let _ = fs::remove_dir_all(&base);
    }

    /// GUARD-ALIAS-1: the pin is the path a use RESOLVES to — a link inside the grant is followed to
    /// where it lands, so the Guard is asked about that, and a path that resolves outside is not pinned
    /// at all (the effect then refuses it with DL0904).
    #[test]
    fn the_pin_is_where_the_path_resolves_and_nothing_outside_is_pinned() {
        use super::{disk_spelling, pin_fs};
        let base = unique_dir("pin");
        let grant = base.join("grant");
        fs::create_dir_all(grant.join("secret")).unwrap();
        fs::write(grant.join("secret").join("key.txt"), b"k").unwrap();
        fs::write(base.join("outside").join("o.txt"), b"o").unwrap();
        let real_key = fs::canonicalize(grant.join("secret").join("key.txt")).unwrap();
        assert_eq!(pin_fs(&grant, "secret/key.txt").as_deref(), Some(real_key.as_path()));
        assert_eq!(pin_fs(&grant, "../outside/o.txt"), None, "a lexical escape is not pinned");
        assert_eq!(
            pin_fs(&grant, "secret/new.txt"),
            Some(real_key.parent().unwrap().join("new.txt")),
            "a file a write will create"
        );
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(grant.join("secret"), grant.join("alias")).is_ok()
            && std::os::unix::fs::symlink(base.join("outside"), grant.join("out")).is_ok();
        #[cfg(windows)]
        let linked = ["alias", "out"].iter().zip([grant.join("secret"), base.join("outside")]).all(|(l, t)| {
            std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(grant.join(l))
                .arg(t)
                .output()
                .is_ok_and(|o| o.status.success())
        });
        if linked {
            assert_eq!(
                pin_fs(&grant, "alias/key.txt").as_deref(),
                Some(real_key.as_path()),
                "the alias is pinned where it lands"
            );
            assert_eq!(pin_fs(&grant, "out/o.txt"), None, "a link out of the grant is not pinned");
        }
        let spelled = disk_spelling(&real_key);
        assert!(!spelled.starts_with(r"\\?\"), "no verbatim prefix reaches the broker: {spelled}");
        let _ = fs::remove_dir_all(&base);
    }

    /// The spelling rule itself, on strings (no filesystem): the verbatim prefixes go, nothing else.
    #[test]
    fn the_disk_spelling_drops_only_the_verbatim_prefix() {
        use super::disk_spelling;
        use std::path::Path;
        assert_eq!(disk_spelling(Path::new(r"\\?\C:\Users\x")), r"C:\Users\x");
        assert_eq!(disk_spelling(Path::new(r"\\?\UNC\srv\share\x")), r"\\srv\share\x");
        assert_eq!(disk_spelling(Path::new("/srv/app/x")), "/srv/app/x");
    }

    /// **The documented boundary, pinned as an executed fact.** A hardlink inside the grant whose
    /// content is shared with a file outside it IS reported contained — because the file genuinely
    /// has a name inside the grant. This is not a fix-required escape (see the module doc): it is not
    /// workspace-deliverable, it requires an attacker who already reaches the target, and no cheap
    /// cross-platform defense exists. If this behavior ever changes — in either direction — it must
    /// be a conscious decision that updates this test and the P20-R1 record, not a silent drift.
    #[test]
    fn a_hardlink_sharing_content_with_an_outside_file_is_still_contained() {
        let base = unique_dir("hardlink");
        let grant = base.join("grant");
        let outside = base.join("outside").join("secret.txt");
        fs::write(&outside, b"CROWN-JEWELS").unwrap();
        let link = grant.join("hl.txt");

        if fs::hard_link(&outside, &link).is_err() {
            // Cross-device or unsupported filesystem — nothing to characterize here.
            eprintln!("skipped: hard link creation not supported on this host/filesystem");
            let _ = fs::remove_dir_all(&base);
            return;
        }
        assert!(Path::new(&link).exists());
        assert!(
            contains_on_disk(&grant, &link),
            "a hardlink is a real member of the granted directory; canonicalize reports it inside \
             because it IS inside — this is the P20-R1 boundary, documented in HARDENING_CAMPAIGN.md, \
             not a containment escape in the C84 sense"
        );
        let _ = fs::remove_dir_all(&base);
    }

    /// RW 4.72 (the red-team pass of on-demand routine run 5, F2 and F3): a capability's directory is where it resolved
    /// when the capability was minted or narrowed. Every use resolved it again, so a directory of the scope swapped for a
    /// link to outside AFTER a narrowing, a mint of a sub-directory or a mint of the grant itself carried the handle with
    /// it: reads and writes landed outside the grant, with no refusal, on both engines. Now each use is decided against
    /// the resolution the mint made, and the swapped directory is refused (DL0904) — pinned, as the interpreter and the
    /// sandbox host call it, or not.
    #[test]
    fn a_capability_directory_swapped_for_a_link_after_its_mint_reaches_nothing_outside() {
        use crate::value::{CapVal, Value};
        let base = unique_dir("anchor");
        let grant = base.join("grant");
        let outside = base.join("outside");
        fs::create_dir_all(grant.join("sub")).unwrap();
        fs::create_dir_all(grant.join("sub2")).unwrap();
        fs::create_dir_all(grant.join("secret")).unwrap();
        fs::write(grant.join("sub").join("f.txt"), "inside").unwrap();
        fs::write(grant.join("secret").join("f.txt"), "SIBLING").unwrap();
        fs::write(outside.join("f.txt"), "OUTSIDE").unwrap();
        let dir_link = |target: &Path, link: &Path| -> bool {
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(target, link).is_ok()
            }
            #[cfg(windows)]
            {
                std::process::Command::new("cmd")
                    .args(["/C", "mklink", "/J"])
                    .arg(link)
                    .arg(target)
                    .output()
                    .is_ok_and(|o| o.status.success())
            }
        };
        let at = |p: &Path| p.to_string_lossy().to_string();
        let g = crate::Grants { fs_read: vec![at(&grant)], fs_write: vec![at(&grant)], ..Default::default() };
        let root = g.build_root();
        let span = delulu_diag::Span::new(0, 0, 0);
        let s = |x: &str| Value::str(x.to_string());
        let cap_of = |v: Result<Value, super::Fault>| match v {
            Ok(Value::Cap(c)) => c,
            other => panic!("a capability: {other:?}"),
        };
        let read = cap_of(super::call_root_method(&root, "fs_read", &[s(&at(&grant))], span));
        let narrowed = cap_of(super::call_cap_method(&read, "narrow", &[s("sub")], span));
        let narrowed2 = cap_of(super::call_cap_method(&read, "narrow", &[s("sub2")], span));
        let sub_write = cap_of(super::call_root_method(&root, "fs_write", &[s(&at(&grant.join("sub")))], span));
        let whole_write = cap_of(super::call_root_method(&root, "fs_write", &[s(&at(&grant))], span));
        // Each use twice: unpinned, and pinned as the interpreter and the sandbox host pin it (GUARD-ALIAS-1).
        let uses = |cap: &std::rc::Rc<CapVal>, method: &str, args: &[Value]| -> Vec<Result<Value, super::Fault>> {
            let pin = crate::interp::fs_pin_for(&Value::Cap(cap.clone()), method, args);
            vec![
                super::call_cap_method(cap, method, args, span),
                super::call_cap_method_pinned(cap, method, args, span, pin.as_deref()),
            ]
        };
        // The control, before any swap: the narrowed handle reads its own file.
        for r in uses(&narrowed, "read_text", &[s("f.txt")]) {
            assert!(r.as_ref().is_ok_and(|v| v.display().contains("inside")), "{r:?}");
        }
        fs::rename(grant.join("sub"), grant.join("sub_real")).unwrap();
        if !dir_link(&outside, &grant.join("sub")) {
            eprintln!("skipped: no directory link could be made here");
            let _ = fs::remove_dir_all(&base);
            return;
        }
        let refused = |r: &Result<Value, super::Fault>| matches!(r, Err(f) if f.code == "DL0904");
        for r in uses(&narrowed, "read_text", &[s("f.txt")]) {
            assert!(refused(&r), "a narrowed handle whose directory became a link out of the grant: {r:?}");
        }
        // Nor past its own subtree inside the grant: `sub2` swapped for a link to its sibling `secret`.
        fs::rename(grant.join("sub2"), grant.join("sub2_real")).unwrap();
        assert!(dir_link(&grant.join("secret"), &grant.join("sub2")));
        for r in uses(&narrowed2, "read_text", &[s("f.txt")]) {
            assert!(refused(&r), "a narrowed handle whose directory became a link to its sibling: {r:?}");
        }
        for r in uses(&sub_write, "write_text", &[s("w.txt"), s("PWN")]) {
            assert!(refused(&r), "a write capability minted on a sub-directory that became a link: {r:?}");
        }
        assert!(!outside.join("w.txt").exists(), "nothing was written outside the grant");
        // F3: the granted directory itself, swapped after the mint.
        fs::rename(&grant, base.join("grant_real")).unwrap();
        assert!(dir_link(&outside, &grant));
        for r in uses(&whole_write, "write_text", &[s("g.txt"), s("PWN")]) {
            assert!(refused(&r), "a capability whose granted directory became a link after its mint: {r:?}");
        }
        assert!(!outside.join("g.txt").exists(), "nothing was written outside the grant");
        let _ = fs::remove_dir_all(&base);
    }
}

/// D-NE-29 (PS-0-06): the path spellings the primitive table refuses. The Windows rules are
/// compiled everywhere under test, so a Linux CI run pins them too.
#[cfg(test)]
mod hostile_path_tests {
    use super::*;

    /// B6 (the agent test campaign): a refused path is quoted as written — a backslash once, as it was typed — and only a
    /// control character is shown escaped. It was `escape_debug`, which doubled every backslash.
    #[test]
    fn a_refused_path_is_quoted_as_written_with_its_controls_escaped() {
        let span = Span::new(0, 0, 0);
        let f = resolve_in_scope(Path::new("."), "a\\b\0c", span).expect_err("an embedded NUL is refused everywhere");
        assert_eq!(f.code, "DL0904");
        assert!(f.message.starts_with("path `a\\b\\u{0}c` is refused: "), "{}", f.message);
        assert_eq!(shown_path("C:\\x\u{1b}]0;t\u{7}\n"), "C:\\x\\u{1b}]0;t\\u{7}\\u{a}");
    }

    /// RW 4.17: the machine a UNC grant reaches, by either slash; none for a local path or a prefix `hostile_path` refuses.
    #[test]
    fn a_unc_spelling_names_the_machine_it_reaches() {
        for (p, server) in [
            (r"\\fileserver\share\data", Some("fileserver")),
            ("//fileserver/share", Some("fileserver")),
            (r"\/10.0.0.5\c$", Some("10.0.0.5")),
            (r"\\?\UNC\srv\share", None),
            (r"\\.\pipe\x", None),
            (r"\\", None),
            (r"C:\data", None),
            ("./data", None),
            ("/data", None),
            (r"\data", None),
        ] {
            assert_eq!(unc_server(p), server, "`{p}`");
        }
    }

    #[test]
    fn windows_spellings_that_mean_something_else_are_refused() {
        for p in [
            "CON",
            "con",
            "NUL",
            "nul.txt",
            "PRN",
            "AUX.log",
            "COM1",
            "com9.dat",
            "LPT1",
            "lpt3.txt",
            "COM\u{b9}",
            "LPT\u{b2}.x",
            "CONIN$",
            "CONOUT$",
            "a/b/CON",
            r"a\NUL\b",
            "CON .txt",
            "trail.",
            "space ",
            "dir./x",
            "x.txt:stream",
            "x.txt::$DATA",
            "C:foo",
            "c:",
            r"D:x\y",
            r"\\?\C:\x",
            "//?/C:/x",
            r"\\.\PhysicalDrive0",
            "//./pipe/x",
            r"\\server\share\x",
        ] {
            assert!(windows_hostile_path(p, false).is_some(), "`{p}` must be refused");
        }
    }

    #[test]
    fn ordinary_names_still_pass() {
        for p in [
            "a.txt",
            "sub/file.txt",
            "./x",
            "a/../b",
            "console.log",
            "nullable",
            "com10",
            "LPT0x",
            "conx",
            r"C:\abs\file.txt",
            "D:/abs/file",
            "..",
            "a.b.c",
            "COMPANY.txt",
        ] {
            assert!(windows_hostile_path(p, false).is_none(), "`{p}` must pass: {:?}", windows_hostile_path(p, false));
        }
        // An operator's grant may name a share; a program's path may not.
        assert!(windows_hostile_path(r"\\server\share", true).is_none());
    }

    #[test]
    fn an_embedded_nul_is_refused_everywhere() {
        assert!(hostile_path("a\0b", false).is_some());
        assert!(hostile_path("a\0b", true).is_some());
    }
}

#[cfg(test)]
mod remedy_tests {
    use super::*;
    use std::cell::RefCell;

    /// Every mint that can answer DL0703, with an argument it refuses on an empty root.
    fn refused_mints() -> Vec<(&'static str, Vec<Value>)> {
        let s = |v: &str| vec![Value::str(v)];
        vec![
            ("console", vec![]),
            ("fs_read", s("./nowhere")),
            ("fs_write", s("./nowhere")),
            ("http", vec![Value::List(Rc::new(RefCell::new(vec![Value::str("api.example.com")])))]),
            ("clock", vec![]),
            ("rand", vec![]),
            ("declassify", vec![]),
            ("secret", s("K")),
            ("actuator", s("arm0/elbow")),
            ("sensor", s("arm0/angle")),
            ("compute", s("gpu0")),
            ("plugin_host", vec![]),
        ]
    }

    /// RW 6.15: an ordinary run's DL0703 names the `--grant` that covers the use; a `--lease` run's names its delegation,
    /// never a `--grant` — a lease run refuses every local one but a foreign library's path, and every mint below told its
    /// holder to pass one before.
    #[test]
    fn a_lease_runs_refusal_names_its_delegation_and_never_a_grant_it_refuses() {
        for (method, args) in refused_mints() {
            let refusal = |root: RootVal| match call_root_method(&root, method, &args, Span::new(0, 0, 0)) {
                Err(f) if f.code == "DL0703" => f.message,
                other => {
                    panic!("`root.{method}` on an empty root must be DL0703, was {:?}", other.map(|_| ()).map_err(|f| f.code))
                }
            };
            let plain = refusal(RootVal::default());
            assert!(plain.contains("pass `--grant"), "an ordinary run is told what to grant (`{method}`): {plain}");
            let leased = refusal(RootVal { lease: Some("g_feed".to_string()), ..Default::default() });
            assert!(
                leased.contains("node `g_feed`") && leased.contains("a local `--grant` is refused"),
                "a lease run is told which delegation lacks it (`{method}`): {leased}"
            );
            assert!(!leased.contains("pass `--grant"), "a lease run is never told to pass a `--grant` (`{method}`): {leased}");
        }
    }
}

/// RW 2.38 (D-V2-223): the math methods' laws, at the edges where a hand-written answer goes wrong. The WASM engine runs
/// these same functions host-side, so these laws hold on both engines; `math_parity.rs` checks the two agree.
/// RW 2.36: the bounded range builder and `step_by`, which both engines' answers and faults come from.
#[cfg(test)]
mod range_tests {
    use super::*;

    fn ints(v: &Value) -> Vec<i64> {
        let Value::List(l) = v else { panic!("a list: {v:?}") };
        l.borrow().iter().map(|x| if let Value::Int(n) = x { *n } else { panic!("an Int: {x:?}") }).collect()
    }

    #[test]
    fn a_range_holds_exactly_its_values_and_never_overflows_counting_them() {
        let sp = Span::new(0, 0, 1);
        assert_eq!(ints(&range_list(0, 3, false, sp).unwrap()), [0, 1, 2]);
        assert_eq!(ints(&range_list(0, 3, true, sp).unwrap()), [0, 1, 2, 3]);
        assert_eq!(ints(&range_list(3, 3, false, sp).unwrap()), Vec::<i64>::new());
        assert_eq!(ints(&range_list(3, 3, true, sp).unwrap()), [3]);
        assert_eq!(ints(&range_list(5, 2, true, sp).unwrap()), Vec::<i64>::new());
        assert_eq!(ints(&range_list(i64::MAX - 1, i64::MAX, true, sp).unwrap()), [i64::MAX - 1, i64::MAX]);
        assert_eq!(ints(&range_list(i64::MIN, i64::MIN + 1, false, sp).unwrap()), [i64::MIN]);
        // The count of every extreme pair, in `i128`: none overflows, and each past the bound is refused by its length.
        assert_eq!(
            range_len(i64::MIN, i64::MAX, false).unwrap_err().split(" values").next().unwrap().rsplit(' ').next(),
            Some("18446744073709551615")
        );
        assert!(range_len(i64::MIN, i64::MAX, true).unwrap_err().contains("names 18446744073709551616 values"));
        assert!(range_len(i64::MAX, i64::MIN, true).is_ok_and(|n| n == 0));
        // The bound itself: exactly `RANGE_LIST_MAX` values are a list; one more is DL0908's words.
        assert_eq!(range_len(0, RANGE_LIST_MAX as i64, false), Ok(RANGE_LIST_MAX));
        assert_eq!(range_len(1, RANGE_LIST_MAX as i64, true), Ok(RANGE_LIST_MAX));
        let e = range_len(0, RANGE_LIST_MAX as i64, true).unwrap_err();
        assert!(e.contains("`0..=268435456` names 268435457 values, more than a list holds (268435456)"), "{e}");
        let f = range_list(0, RANGE_LIST_MAX as i64 + 1, false, sp).unwrap_err();
        assert_eq!(f.code, "DL0908");
    }

    #[test]
    fn step_by_keeps_every_kth_element_from_the_first_and_refuses_a_step_below_one() {
        let sp = Span::new(0, 0, 1);
        let list = |n: i64| Rc::new(std::cell::RefCell::new((0..n).map(Value::Int).collect::<Vec<_>>()));
        let step = |n: i64, k: i64| call_list_method(&list(n), "step_by", &[Value::Int(k)], sp);
        assert_eq!(ints(&step(10, 3).unwrap()), [0, 3, 6, 9]);
        assert_eq!(ints(&step(10, 1).unwrap()), (0..10).collect::<Vec<_>>());
        assert_eq!(ints(&step(3, i64::MAX).unwrap()), [0]);
        assert_eq!(ints(&step(0, 2).unwrap()), Vec::<i64>::new());
        for k in [0, -1, i64::MIN] {
            let f = step(5, k).unwrap_err();
            assert_eq!(f.code, "DL0908");
            assert!(f.message.contains(&format!("it was given {k}")), "{}", f.message);
        }
    }
}

#[cfg(test)]
mod math_tests {
    use super::*;

    fn sp() -> Span {
        Span::new(0, 0, 0)
    }

    fn int(n: i64, m: &str, args: &[i64]) -> Result<Value, Fault> {
        let args: Vec<Value> = args.iter().map(|a| Value::Int(*a)).collect();
        call_int_method(n, m, &args, sp())
    }

    fn float(x: f64, m: &str, args: &[f64]) -> f64 {
        let args: Vec<Value> = args.iter().map(|a| Value::Float(*a)).collect();
        match call_float_method(x, m, &args, sp()) {
            Ok(Value::Float(y)) => y,
            other => panic!("`{x}.{m}({args:?})` answered {other:?}"),
        }
    }

    fn some(v: &Value) -> Option<i64> {
        match v {
            Value::Variant { name, fields } if &**name == "Some" => match fields.first() {
                Some(Value::Int(n)) => Some(*n),
                _ => panic!("a `Some` of no `Int`: {v:?}"),
            },
            Value::Variant { name, .. } if &**name == "None" => None,
            other => panic!("not an `Option[Int]`: {other:?}"),
        }
    }

    const EDGES: [i64; 11] = [0, 1, -1, 2, -2, 7, -7, i64::MAX, i64::MIN, i64::MAX - 1, i64::MIN + 1];

    /// The law the checked forms exist for: `n.checked_op(m)` is `None` exactly where `n op m` faults (the
    /// interpreter's operators fault on Rust's `checked_` answering `None`), and otherwise the operator's answer.
    #[test]
    fn a_checked_form_is_none_exactly_where_its_operator_faults() {
        for &n in &EDGES {
            for &m in &EDGES {
                for (method, op) in [
                    ("checked_add", n.checked_add(m)),
                    ("checked_sub", n.checked_sub(m)),
                    ("checked_mul", n.checked_mul(m)),
                    ("checked_div", n.checked_div(m)),
                    ("checked_rem", n.checked_rem(m)),
                ] {
                    let got = some(&int(n, method, &[m]).expect("a checked form never faults"));
                    assert_eq!(got, op, "{n}.{method}({m})");
                }
            }
        }
    }

    #[test]
    fn abs_and_pow_fault_past_the_range_and_nowhere_else() {
        assert!(matches!(int(i64::MIN, "abs", &[]), Err(f) if f.code == "DL0901"));
        assert!(matches!(int(i64::MIN + 1, "abs", &[]), Ok(Value::Int(i64::MAX))));
        assert!(matches!(int(2, "pow", &[62]), Ok(Value::Int(4_611_686_018_427_387_904))));
        assert!(matches!(int(2, "pow", &[63]), Err(f) if f.code == "DL0901"));
        assert!(matches!(int(-2, "pow", &[63]), Ok(Value::Int(i64::MIN))));
        assert!(matches!(int(-2, "pow", &[64]), Err(f) if f.code == "DL0901"));
        assert!(matches!(int(0, "pow", &[0]), Ok(Value::Int(1))));
        // An exponent past `u32`: only -1, 0 and 1 stay in range.
        assert!(matches!(int(1, "pow", &[i64::MAX]), Ok(Value::Int(1))));
        assert!(matches!(int(0, "pow", &[i64::MAX]), Ok(Value::Int(0))));
        assert!(matches!(int(-1, "pow", &[i64::MAX]), Ok(Value::Int(-1))));
        assert!(matches!(int(-1, "pow", &[i64::MAX - 1]), Ok(Value::Int(1))));
        assert!(matches!(int(2, "pow", &[1 << 40]), Err(f) if f.code == "DL0901"));
        assert!(matches!(int(3, "pow", &[-1]), Err(f) if f.code == "DL0908"));
    }

    #[test]
    fn clamp_refuses_bounds_that_name_no_value() {
        assert!(matches!(int(9, "clamp", &[1, 5]), Ok(Value::Int(5))));
        assert!(matches!(int(-9, "clamp", &[1, 5]), Ok(Value::Int(1))));
        assert!(matches!(int(3, "clamp", &[3, 3]), Ok(Value::Int(3))));
        assert!(matches!(int(3, "clamp", &[4, 3]), Err(f) if f.code == "DL0908"));
        let nan = f64::NAN;
        assert_eq!(float(9.0, "clamp", &[1.0, 5.0]), 5.0);
        assert!(float(nan, "clamp", &[1.0, 5.0]).is_nan(), "a NaN receiver stays NaN");
        for (lo, hi) in [(2.0, 1.0), (nan, 1.0), (0.0, nan)] {
            let r = call_float_method(1.5, "clamp", &[Value::Float(lo), Value::Float(hi)], sp());
            assert!(matches!(r, Err(ref f) if f.code == "DL0908"), "clamp({lo}, {hi}) answered {r:?}");
        }
        // `-0.0` is below `0.0`, so a clamp to `[0.0, 1.0]` lifts it.
        assert!(float(-0.0, "clamp", &[0.0, 1.0]).is_sign_positive());
    }

    /// `min` and `max` are IEEE 754-2019's `minimumNumber` and `maximumNumber`: the answer never depends on the order of
    /// the operands, which Rust's `f64::min` does not promise for `0.0` and `-0.0`.
    #[test]
    fn min_and_max_are_symmetric_with_signed_zeros_and_nans() {
        let vals = [0.0, -0.0, 1.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.5];
        for &a in &vals {
            for &b in &vals {
                for m in ["min", "max"] {
                    let (ab, ba) = (float(a, m, &[b]), float(b, m, &[a]));
                    assert!(ab.to_bits() == ba.to_bits(), "{a}.{m}({b}) = {ab} but {b}.{m}({a}) = {ba}");
                    if a.is_nan() && !b.is_nan() {
                        assert_eq!(ab.to_bits(), b.to_bits(), "a NaN loses to a number: {a}.{m}({b})");
                    }
                }
            }
        }
        assert!(float(0.0, "min", &[-0.0]).is_sign_negative());
        assert!(float(-0.0, "max", &[0.0]).is_sign_positive());
    }

    #[test]
    fn round_is_half_away_from_zero() {
        for (x, want) in [(0.5, 1.0), (-0.5, -1.0), (1.5, 2.0), (2.5, 3.0), (-2.5, -3.0), (0.49999999999999994, 0.0)] {
            assert_eq!(float(x, "round", &[]), want, "{x}.round()");
        }
    }

    #[test]
    fn to_int_is_none_exactly_where_no_int_is_the_truncated_value() {
        let two63 = 9_223_372_036_854_775_808.0_f64;
        for (x, want) in [
            (0.0, Some(0)),
            (-0.0, Some(0)),
            (2.9, Some(2)),
            (-2.9, Some(-2)),
            (-two63, Some(i64::MIN)),
            (two63, None),
            // The largest binary64 below 2^63.
            (9_223_372_036_854_774_784.0, Some(9_223_372_036_854_774_784)),
            (-9_223_372_036_854_777_856.0, None),
            (f64::NAN, None),
            (f64::INFINITY, None),
            (f64::NEG_INFINITY, None),
            (1e300, None),
        ] {
            assert_eq!(float_to_int(x), want, "{x}.to_int()");
            let v = call_float_method(x, "to_int", &[], sp()).expect("to_int never faults");
            assert_eq!(some(&v), want, "{x}.to_int() through the method");
        }
    }

    /// The transcendental functions are `libm`'s, so these digits are the same on every OS; a platform `libm` would
    /// differ in the last place for some of them.
    #[test]
    fn transcendentals_answer_libm_digits() {
        assert_eq!(float(1.0, "exp", &[]).to_bits(), 2.718_281_828_459_045_5_f64.to_bits());
        assert_eq!(float(2.0, "pow", &[0.5]), std::f64::consts::SQRT_2);
        assert_eq!(float(1.0, "atan", &[]) * 4.0, std::f64::consts::PI);
        assert_eq!(float(100.0, "log10", &[]), 2.0);
        assert_eq!(float(1.0, "atan2", &[0.0]), std::f64::consts::FRAC_PI_2, "the receiver is the `y`");
        assert_eq!(float(0.0, "ln", &[]), f64::NEG_INFINITY);
        assert!(float(-1.0, "sqrt", &[]).is_nan());
    }
}

#[cfg(test)]
mod shift_tests {
    use super::*;

    /// Values whose bits make every shift visible: both ends of `Int`, the signs, a lone high bit, alternating patterns.
    const VALUES: [i64; 10] =
        [0, 1, -1, 2, -8, i64::MAX, i64::MIN, 0x5555_5555_5555_5555, -0x5555_5555_5555_5556, 0x0123_4567_89AB_CDEF];

    /// RW 2.35: `prim::shift` against arithmetic that does not shift. A left shift by `n` is the product with `2^n`,
    /// its low 64 bits kept; a right shift by `n` is the floor of the quotient by `2^n`, so the sign comes in on the left.
    #[test]
    fn every_count_from_0_to_63_moves_the_bits_as_the_arithmetic_says() {
        for a in VALUES {
            for n in 0..=63i64 {
                let pow = 1i128 << n;
                let left = (i128::from(a) * pow) as i64; // the product's low 64 bits
                let right = i128::from(a).div_euclid(pow) as i64; // the floor of the quotient
                assert_eq!(shift(true, a, n), Ok(left), "{a} << {n}");
                assert_eq!(shift(false, a, n), Ok(right), "{a} >> {n}");
            }
        }
        // The answers a reader checks first (Python: 1 << 63 wraps to -2**63 in 64 bits; -8 >> 1 == -4; -1 >> 63 == -1).
        assert_eq!(shift(true, 1, 63), Ok(i64::MIN));
        assert_eq!(shift(false, -8, 1), Ok(-4));
        assert_eq!(shift(false, -1, 63), Ok(-1));
        assert_eq!(shift(true, -1, 1), Ok(-2));
    }

    /// A count the 64 bits do not have is DL0908's text, naming the operator and the count, never a count taken modulo
    /// 64 (WebAssembly's and the hardware's rule: `1 << 64` would be `1`).
    #[test]
    fn a_count_outside_0_to_63_is_refused_in_words_never_taken_modulo_64() {
        for n in [64, 65, 127, 128, -1, -64, i64::MAX, i64::MIN] {
            for a in [1, -1, 0] {
                assert_eq!(
                    shift(true, a, n),
                    Err(format!("`<<` moves an `Int`'s 64 bits by a count from 0 to 63; it was given a count of {n}")),
                );
                assert_eq!(
                    shift(false, a, n),
                    Err(format!("`>>` moves an `Int`'s 64 bits by a count from 0 to 63; it was given a count of {n}")),
                );
            }
        }
        assert_eq!(
            shift_count_fault(true, 64),
            "`<<` moves an `Int`'s 64 bits by a count from 0 to 63; it was given a count of 64"
        );
    }
}
