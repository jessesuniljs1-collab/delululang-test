//! Phase 5f — the broker daemon (`delulu broker start|status|stop|rotate-key`) and its serve loop.
//!
//! The daemon owns exactly ONE [`delulu_broker::Broker`], one [`delulu_broker::AuditLog`], the broker
//! key, and (phase 5g) a secret store — all for one OS user. It speaks the [`crate::broker_ipc`]
//! protocol over the [`crate::broker_transport`] pipe/socket, one request per connection, on a single
//! blocking thread (head-chef ruling 1: no async; single-connection serve loop is acceptable for v0.5).
//!
//! **Fail-stop on inability to record (head-chef ruling, invariant 26).** For a synchronous-class op
//! the broker MUST append one audit record; if the append fails, the op is REFUSED (DL1401 broker-
//! failure class). This is not "enforcement reading the log" — it is fail-stop on inability to
//! record. A [`TrackingSink`] flips a flag the serve loop reads after each synchronous `check`.
//!
//! **Paths are resolved HERE only (chunk-2 ruling 2).** The library takes injected paths; the state
//! dir is `~/.delulu` (override `DELULU_STATE_DIR` / `--state-dir`, internal, for tests).

use std::cell::{Cell, RefCell};
use std::io::{self};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use delulu_broker::{
    load_or_create_key, AuditEntry, AuditError, AuditLog, AuditRecord, AuditSink, Authority, Broker, Decision, GrantId, Holder,
    Op, Scopes, SecretStore,
};
use delulu_check::Effect;

use crate::broker_ipc::{read_frame, send_frame, write_frame, AuthoritySpec, NodeInfo, ReqBody, Request, Response, WIRE_VERSION};
use crate::broker_transport::{self, Connection, Listener};

/// `eprintln!` for the daemon: the same line, through [`log_line`], so a standard error nobody reads never stops a
/// thread that serves (FABLE-038; the reason is on [`DaemonLog`]). Every line the daemon says after it starts uses it.
macro_rules! blog {
    ($($arg:tt)*) => {
        log_line(format!($($arg)*))
    };
}

// ----- state-dir + file paths (the only place ~/.delulu is resolved) -----------------------------

/// Resolve the broker state directory: `--state-dir`/`DELULU_STATE_DIR` if set, else `~/.delulu`.
pub fn resolve_state_dir(explicit: Option<&str>) -> Option<PathBuf> {
    if let Some(d) = explicit {
        return Some(PathBuf::from(d));
    }
    if let Some(d) = std::env::var_os("DELULU_STATE_DIR") {
        return Some(PathBuf::from(d));
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".delulu"))
}

fn pid_path(state: &Path) -> PathBuf {
    state.join("broker.pid")
}
fn key_path(state: &Path) -> PathBuf {
    state.join("broker.key")
}

/// Persist a freshly-rotated broker key with owner-only perms, mirroring how `load_or_create_key`
/// writes it at startup (0600 on unix). `rotate-key` calls this BEFORE applying the key in memory so
/// a rotation that cannot be made durable does not happen at all (ROTATE-1).
#[cfg(unix)]
fn write_broker_key(path: &Path, key: &[u8; 32]) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    f.write_all(key)
}
#[cfg(not(unix))]
fn write_broker_key(path: &Path, key: &[u8; 32]) -> std::io::Result<()> {
    std::fs::write(path, key)
}
fn audit_dir(state: &Path) -> PathBuf {
    state.join("audit")
}
fn secrets_path(state: &Path) -> PathBuf {
    state.join("secrets.json")
}
fn guard_policy_path(state: &Path) -> PathBuf {
    state.join("guard.json")
}
pub(crate) fn root_policy_path(state: &Path) -> PathBuf {
    state.join("root_policy.json")
}

/// Load the persisted guard policy (Stage 5 chunk 6). Fail closed (addendum §2.4 / criterion 10):
/// an absent file uses the DEFAULT policy; a present-but-corrupt file returns the default policy
/// with `poisoned = true` (guarded classes refuse; permits are not consulted). Returns `(policy,
/// poisoned)`.
fn load_guard_policy(state: &Path) -> (delulu_broker::GuardPolicy, bool) {
    let path = guard_policy_path(state);
    match std::fs::read_to_string(&path) {
        Err(_) => (delulu_broker::GuardPolicy::default_policy(), false),
        Ok(text) => {
            match serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| delulu_broker::GuardPolicy::from_json(&v)) {
                Some(p) => (p, false),
                // Present but unreadable/corrupt → poisoned (fail closed).
                None => (delulu_broker::GuardPolicy::default_policy(), true),
            }
        }
    }
}

/// Persist the guard policy beside the broker state (best-effort; a failure is logged, the in-memory
/// edit still stands and was audited).
fn persist_guard_policy(state: &Path, policy: &delulu_broker::GuardPolicy) {
    let text = serde_json::to_string_pretty(&policy.to_json()).unwrap_or_default();
    if let Err(e) = std::fs::write(guard_policy_path(state), text) {
        blog!("delulu broker: could not persist guard policy (edit stands in memory, audited): {e}");
    }
}

fn revoked_certs_path(state: &Path) -> PathBuf {
    state.join("revoked_certs.json")
}

/// **ADOPT-REPLAY-1**: load the persisted revoked-certificate denylist. Fail closed, mirroring
/// `load_guard_policy`: an ABSENT file is an empty denylist (nothing revoked yet — not poisoned); a
/// present-but-corrupt file returns `poisoned = true`, and the daemon then refuses every adoption,
/// because a broker that cannot read which certificates it revoked must not risk re-adopting one.
/// Returns `(fingerprints, poisoned)`.
///
/// This is the ONE piece of grant-tree state the daemon carries across a restart. The tree is
/// otherwise ephemeral by design (a restart fails a bearer token closed — its node is gone), but a
/// certificate is a self-contained artifact that re-verifies against the anchor on its own, so the
/// only thing that keeps a *revoked* certificate out is this denylist. Losing it silently reverts a
/// revocation (ADOPT-REPLAY-1) — the ROTATE-1 shape one level up.
fn load_revoked_certs(state: &Path) -> (Vec<String>, bool) {
    match std::fs::read_to_string(revoked_certs_path(state)) {
        Err(_) => (Vec::new(), false),
        Ok(text) => match serde_json::from_str::<Vec<String>>(&text) {
            Ok(fps) => (fps, false),
            Err(_) => (Vec::new(), true),
        },
    }
}

/// **ADOPT-REPLAY-1**: persist the revoked-certificate denylist after a revoke that retired one.
/// Written atomically (temp + rename) so a crash mid-write can never leave a half-written file that
/// would poison the next start — the file is always either the old complete set or the new one.
/// `std::fs::rename` replaces the destination on both Unix and Windows. Unlike the guard policy this
/// is security-critical durability, so a failure is returned to the caller (which surfaces it), not
/// swallowed.
fn persist_revoked_certs(state: &Path, fps: &[String]) -> std::io::Result<()> {
    let path = revoked_certs_path(state);
    let text = serde_json::to_string_pretty(fps).unwrap_or_else(|_| "[]".to_string());
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)
}

/// A guard rule set as wire structs (for `GuardStatus`/`policy show`).
fn guard_rules_wire(broker: &Broker) -> Vec<crate::broker_ipc::GuardRuleWire> {
    broker
        .guard_rules()
        .iter()
        .map(|r| crate::broker_ipc::GuardRuleWire {
            class: r.class.wire_name().to_string(),
            pattern: r.pattern.clone(),
            tier: r.tier.wire_name().to_string(),
        })
        .collect()
}

/// A one-line human digest of the guard mode for the start banner / awareness (Stage 5 chunk 6).
pub(crate) fn guard_digest(broker: &Broker) -> String {
    if broker.guard_bypass() {
        return "BYPASSED (--dangerously-bypass-guard) — guarded uses proceed and are audited".to_string();
    }
    let guarded: Vec<String> = broker
        .guard_rules()
        .iter()
        .filter(|r| !matches!(r.tier, delulu_broker::GuardTier::Warn))
        .map(|r| format!("{}:{}", r.class.wire_name(), r.pattern))
        .collect();
    let poisoned = if broker.guard_poisoned() { " [policy store unreadable — fail closed]" } else { "" };
    if guarded.is_empty() {
        format!("on — no guarded/sealed classes{poisoned}")
    } else {
        format!("on — guarded/sealed: {}{poisoned}", guarded.join(", "))
    }
}

/// An authority → its wire form (the inverse of [`spec_to_authority`]; holder and TTL blank).
pub(crate) fn authority_spec_of(a: &Authority) -> AuthoritySpec {
    let names = |s: &std::collections::BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>();
    AuthoritySpec {
        effects: a.effects.iter().map(|e| e.name().to_string()).collect(),
        fs_read: names(&a.scopes.fs_read),
        fs_write: names(&a.scopes.fs_write),
        net: names(&a.scopes.net),
        secrets: names(&a.scopes.secrets),
        declassify: names(&a.scopes.declassify),
        foreign_c: names(&a.scopes.foreign_c),
        foreign_python: names(&a.scopes.foreign_python),
        device: a.scopes.device.values().map(|d| d.to_grant_string()).collect(),
        budget: a.scopes.budget.map(|b| b.to_grant_string()),
        secret_to: names(&a.scopes.secret_to),
        // Named by hand: this literal ends `..Default::default()`, which would drop a dimension without a word.
        net_special: names(&a.scopes.net_special),
        ..Default::default()
    }
}

/// One proposal → its wire form (P9-03, D-V2-125). The claim's fields are copied as DATA.
fn proposal_wire(broker: &Broker, p: &delulu_broker::Proposal) -> crate::broker_ipc::ProposalWire {
    use delulu_broker::ProposalStatus;
    let (status, approved_node, under, reason) = match &p.status {
        ProposalStatus::Pending => ("pending", None, None, None),
        ProposalStatus::Approved { node, under } => {
            ("approved", Some(node.as_str().to_string()), Some(under.as_str().to_string()), None)
        }
        ProposalStatus::Rejected { reason } => ("rejected", None, None, Some(reason.clone())),
    };
    crate::broker_ipc::ProposalWire {
        id: p.id.clone(),
        node: p.node.as_str().to_string(),
        asks: authority_spec_of(&p.asks),
        program: p.claim.program.clone(),
        call: p.claim.call.clone(),
        at: p.claim.at.clone(),
        code: p.claim.code.clone(),
        created_millis: p.created_millis,
        status: status.to_string(),
        approved_node,
        under,
        reason,
        mints: broker.proposal_mints(p).as_ref().map(authority_spec_of),
    }
}

fn guard_request_wire(r: &delulu_broker::GuardRequest) -> crate::broker_ipc::GuardRequestWire {
    let status = match &r.status {
        delulu_broker::ReqStatus::Pending => "pending".to_string(),
        delulu_broker::ReqStatus::Approved => "approved".to_string(),
        delulu_broker::ReqStatus::Denied { comment } => format!("denied: {comment}"),
    };
    crate::broker_ipc::GuardRequestWire {
        id: r.id.clone(),
        node: r.node.as_str().to_string(),
        uses: r.subset.labels(),
        why: r.why.clone(),
        created_millis: r.created_millis,
        status,
    }
}

fn guard_permit_wire(p: &delulu_broker::Permit) -> crate::broker_ipc::GuardPermitWire {
    crate::broker_ipc::GuardPermitWire {
        id: p.id.clone(),
        node: p.node.as_str().to_string(),
        uses: p.subset.labels(),
        remaining_uses: p.remaining_uses,
        expires_millis: p.expires_millis,
    }
}

fn guard_status_response(broker: &Broker) -> Response {
    Response::GuardStatus {
        bypass: broker.guard_bypass(),
        poisoned: broker.guard_poisoned(),
        rules: guard_rules_wire(broker),
        pending: broker.guard_pending_count(),
        permits: broker.guard_permit_count(),
    }
}

// ----- the fail-stop-on-record audit sink --------------------------------------------------------

/// Wraps the file-backed [`AuditLog`] and flips a shared flag when an append fails, so the serve
/// loop can REFUSE a synchronous-class op the broker could not record (invariant 26, head-chef
/// ruling). The log stays observability-not-enforcement: the flag never *reads* the log to decide,
/// it only signals "could not write."
///
/// **It also holds the chain's append lock across a request (RW 4.48).** The broker hands a seq out
/// BEFORE its record exists — it stamps it into a node (`revoked_by_seq`) and an answer (`audit_seq`)
/// — so between that floor and the write another writer (a sandboxed run's host) could take the seq,
/// the daemon's record was renumbered at the lock, and its references named the other writer's record
/// (72 parallel runs, 2 wrong references). The lock is taken at the request's first seq or record and
/// held until the serve loop releases it ([`release_audit_lock`]) — after `handle`, BEFORE the reply is
/// written, so a slow client never holds the chain; and once after the startup records.
struct TrackingSink {
    inner: AuditLog,
    failed: Rc<Cell<bool>>,
    held: Rc<RefCell<ChainLock>>,
}

/// The chain's append lock as one request has it (RW 4.48) — or, RW 4.58's rest, found not free within its wait, which
/// the rest of that request does not wait for again. Each seq and each record of a request used to ask afresh, so one
/// adoption (two seqs, two records) waited 20 s on a held chain, past its client's 15 s deadline, and an e-stop's revoke
/// 10 s; its first record was already lost, so the waits after it changed no answer — only how late it came.
#[derive(Default)]
enum ChainLock {
    #[default]
    Unasked,
    Held(delulu_broker::AppendLock),
    NotFree(String),
}

impl TrackingSink {
    fn new(inner: AuditLog, failed: Rc<Cell<bool>>) -> TrackingSink {
        TrackingSink { inner, failed, held: Rc::new(RefCell::new(ChainLock::Unasked)) }
    }

    /// The handle the serve loop releases the lock through.
    fn held(&self) -> Rc<RefCell<ChainLock>> {
        Rc::clone(&self.held)
    }

    /// Run `op` under the held lock, taking it first if this request has not asked for it yet — once: a lock this
    /// request found not free is not waited for again ([`ChainLock`]).
    fn under_lock<T>(
        &mut self,
        op: impl FnOnce(&mut AuditLog, &delulu_broker::AppendLock) -> Result<T, AuditError>,
    ) -> Result<T, AuditError> {
        let mut held = self.held.borrow_mut();
        if matches!(*held, ChainLock::Unasked) {
            *held = match self.inner.take_lock() {
                Ok(lock) => ChainLock::Held(lock),
                Err(AuditError::Io(why)) => ChainLock::NotFree(why),
                Err(e) => return Err(e),
            };
        }
        match &*held {
            ChainLock::Held(lock) => op(&mut self.inner, lock),
            ChainLock::NotFree(why) => Err(AuditError::Io(why.clone())),
            ChainLock::Unasked => unreachable!("asked above"),
        }
    }
}

/// Release the chain's append lock a request held (RW 4.48), and forget a lock it found not free — see
/// [`TrackingSink`].
fn release_audit_lock(held: &RefCell<ChainLock>) {
    *held.borrow_mut() = ChainLock::Unasked;
}

impl AuditSink for TrackingSink {
    fn append(&mut self, entry: AuditEntry) -> Result<AuditRecord, AuditError> {
        match self.under_lock(|log, lock| log.append_under(lock, entry)) {
            Ok(r) => Ok(r),
            Err(e) => {
                self.failed.set(true);
                Err(e)
            }
        }
    }

    fn next_seq(&mut self) -> Option<u64> {
        self.under_lock(|log, lock| log.next_seq_under(lock)).ok()
    }
}

// ----- wire <-> broker conversions ---------------------------------------------------------------

pub(crate) fn spec_to_authority(spec: &AuthoritySpec) -> Authority {
    let effects: Vec<Effect> = spec.effects.iter().filter_map(|e| Effect::core_from_name(e)).collect();
    Authority::new(
        effects,
        Scopes {
            fs_read: spec.fs_read.iter().cloned().collect(),
            fs_write: spec.fs_write.iter().cloned().collect(),
            net: spec.net.iter().cloned().collect(),
            secrets: spec.secrets.iter().cloned().collect(),
            declassify: spec.declassify.iter().cloned().collect(),
            foreign_c: spec.foreign_c.iter().cloned().collect(),
            foreign_python: spec.foreign_python.iter().cloned().collect(),
            // An unparseable device grant is DROPPED, exactly as `effects` above drops an
            // unrecognized effect name. Both drops go the same, safe way: a device that is not in
            // the map is not granted, so the first command against it is refused (DL0904). The
            // alternative — a fallible conversion — would put a `Result` on nine call sites,
            // several of which only render a node for display, to report a case the CLI cannot
            // produce (it builds these strings from an already-parsed envelope). Pinned by
            // `a_malformed_device_grant_string_refuses_rather_than_widening`.
            device: spec
                .device
                .iter()
                .filter_map(|s| delulu_broker::device_scope::parse(s).ok())
                .map(|d| (d.device.clone(), d))
                .collect(),
            // PS-B-05. NOT dropped the way a bad device string is dropped above, because on this
            // dimension "absent" is the TOP: an unreadable budget read as absent would be read as
            // UNBOUNDED, the one direction this dimension must never fail in. It becomes the
            // smallest budget there is instead, so whatever it was meant to allow, it now allows
            // less. The CLI cannot produce one (it writes these strings from parsed values); pinned
            // by `an_unreadable_budget_on_the_wire_becomes_the_smallest_budget_not_the_largest`.
            budget: spec
                .budget
                .as_deref()
                .map(|s| delulu_broker::BudgetScope::parse(s).unwrap_or(delulu_broker::BudgetScope::SMALLEST)),
            // P9-04 (d), D-V2-133: kept as written. `Authority::new` canonicalizes, dropping a pair whose name `secrets`
            // does not hold; a spelling no origin has matches no destination, so it is reach to nothing either way.
            secret_to: spec.secret_to.iter().cloned().collect(),
            // RW 4.86: kept as written; `Authority::new` canonicalizes, dropping an entry no `net` entry holds.
            net_special: spec.net_special.iter().cloned().collect(),
        },
    )
}

fn spec_holder(spec: &AuthoritySpec) -> Holder {
    let kind = if spec.holder_kind.is_empty() { "process" } else { spec.holder_kind.as_str() };
    Holder::new(kind, spec.holder_desc.clone(), "pending")
}

/// ADOPT-REPLAY-1: if a revoke retired an adopted certificate's fingerprints, persist the denylist so the
/// revocation survives a daemon restart. Monotonic and small; written only when non-empty (a local,
/// non-adopted revoke retires nothing). The revoke is already effective in memory; a persist failure does
/// not undo it, but it does mean the revocation might not survive a restart, so it is logged loudly. Every
/// path that revokes calls it: an operator's revoke, a monitor's quarantine, and a dead-man that fired.
fn persist_adoption_revocations(broker: &Broker, state_dir: &Path) {
    let fps = broker.revoked_adoption_fps_snapshot();
    if !fps.is_empty() {
        if let Err(e) = persist_revoked_certs(state_dir, &fps) {
            blog!(
                "delulu broker: WARNING (ADOPT-REPLAY-1) — a certificate revocation is \
                 effective now but could NOT be persisted to `{}` ({e}); it may not \
                 survive a daemon restart. Fix the state directory and re-run the revoke.",
                revoked_certs_path(state_dir).display()
            );
        }
    }
}

/// RW 4.58: a node whose `issue` record could not be written is authority the chain cannot account for — refused
/// (invariant 26's rule for a synchronous-class use, applied to a mint) and withdrawn from the tree at once, so no
/// holder can use it. `None` when the record was written.
fn unrecorded_mint(broker: &mut Broker, failed: &Rc<Cell<bool>>, id: &GrantId) -> Option<Response> {
    if !failed.get() {
        return None;
    }
    let withdrawn = broker.withdraw_unrecorded(id);
    Some(Response::Error {
        code: "DL1401".to_string(),
        message: format!(
            "broker could not append the audit record of the new node `{id}` (the chain's append lock was not free within \
             its wait) — refused{} (fail closed, invariant 26)",
            if withdrawn { ", and the node withdrawn" } else { "" }
        ),
        requires_human: true,
    })
}

/// RW 4.61's rest (D-V2-115): the answer to an operation whose record was lost and which was UNDONE — a downgrade the
/// chain cannot account for (a policy loosened, an approval, a disarm, a redemption, a renewal), or a step whose answer
/// would be a claim about the chain (a request, an arming, a `Secret.map`). Refused; `left` says what stands.
fn unrecorded_undone(what: &str, left: &str) -> Response {
    Response::Error {
        code: "DL1401".to_string(),
        message: format!(
            "broker could not append the audit record of {what} (the chain's append lock was not free within its wait) — \
             refused, and {left} (fail closed)"
        ),
        requires_human: true,
    }
}

/// RW 4.61's rest (D-V2-115): the answer to an operation whose record was lost and which STAYS in force — the safe
/// direction (a seal set, a denial, a permit revoked, the bypass off, a key rotated). Never refused for want of its record
/// (D-V2-109's rule for a revocation), never claimed recorded; `state` says what is in force.
fn unrecorded_in_force(what: &str, state: &str) -> Response {
    Response::Error {
        code: "DL1401".to_string(),
        message: format!(
            "broker could not append the audit record of {what} (the chain's append lock was not free within its wait) — \
             {state}, but the chain lacks this record"
        ),
        requires_human: false,
    }
}

/// How often the hearing clock's thread looks at the time while a dead-man is armed (DEADMAN-DEAF-1).
const HEARING_TICK: std::time::Duration = std::time::Duration::from_millis(10);
/// A gap between two looks longer than this is time the daemon could not hear; up to it is ordinary scheduling.
const HEARING_SLACK: std::time::Duration = std::time::Duration::from_millis(50);
/// A gap at least this long is named in `broker.log` — the shortest dead-man period (`deadman::MIN_PERIOD`).
const HEARING_LOGGED: std::time::Duration = delulu_broker::deadman::MIN_PERIOD;

/// **DEADMAN-DEAF-1: the daemon's hearing clock** — monotonic time that stands still while the daemon could not hear.
///
/// A dead-man judges its holder's silence, and a daemon that was not running — stopped (`SIGSTOP`, a debugger), swapped
/// out, or not scheduled on a busy host — heard nothing in that time, whatever its holder sent: the beats waited in its
/// socket and were stamped when it ran again, after their deadline. So a stopped daemon revoked a healthy monitor that had
/// beaten throughout, and told it "this monitor sent no beat" (witnessed: `monitor_cli`
/// `a_stopped_daemon_is_not_its_monitors_silence`). DEADMAN-BUSY-1 (D-V2-127) made the handler's unavailability never
/// count as a holder's silence; this is the same rule for the whole process. Every instant a dead-man is judged by — an
/// arming, a beat's arrival, a deadline, the loop's wait — is read from this clock.
///
/// While a dead-man is armed, a thread of its own looks at the time every [`HEARING_TICK`]; a gap between two looks past
/// [`HEARING_SLACK`] is deaf time, which the clock leaves out. Until that thread looks again, the time since its last look
/// past the slack is left out too, so a judgment made the moment the daemon resumes — before the thread has run — already
/// leaves the pause out. The clock is never fooled the other way: a holder that is itself stopped sends nothing, and its
/// dead-man fires one period of HEARING after its last beat. What it gives up: while the daemon cannot hear, no dead-man
/// fires — and no request is answered either, the uses a dead-man would end among them.
#[derive(Clone)]
struct HearingClock(std::sync::Arc<HearingInner>);

struct HearingInner {
    start: std::time::Instant,
    state: std::sync::Mutex<Hearing>,
    woken: std::sync::Condvar,
}

/// Times since the clock's start: the deaf time so far, and the hearing thread's last look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Hearing {
    deaf: std::time::Duration,
    last_look: std::time::Duration,
    /// A dead-man is armed: the thread looks, and a stale look counts. Otherwise nothing is judged, and the thread sleeps.
    listening: bool,
}

impl Hearing {
    /// The clock's reading at `t` (since its start): `t` less the deaf time — and, while listening, less the time since
    /// the last look past the slack, which the next look will find deaf.
    fn heard_at(&self, t: std::time::Duration) -> std::time::Duration {
        let stale =
            if self.listening { t.saturating_sub(self.last_look).saturating_sub(HEARING_SLACK) } else { Default::default() };
        t.saturating_sub(self.deaf).saturating_sub(stale)
    }

    /// The hearing thread's look at `t`: a gap past the slack since the last look is deaf. Returns the gap when it was.
    fn look_at(&mut self, t: std::time::Duration) -> Option<std::time::Duration> {
        if !self.listening {
            return None;
        }
        let gap = t.saturating_sub(self.last_look);
        self.last_look = t;
        let deaf = gap.saturating_sub(HEARING_SLACK);
        self.deaf += deaf;
        (!deaf.is_zero()).then_some(gap)
    }

    /// Start or stop listening at `t`. Starting counts nothing before `t` as deaf: the thread was asleep, not the daemon.
    /// Stopping settles the time since the last look first, as a look would, so the clock never jumps.
    fn listen_at(&mut self, on: bool, t: std::time::Duration) {
        match (self.listening, on) {
            (false, true) => self.last_look = t,
            (true, false) => drop(self.look_at(t)),
            _ => {}
        }
        self.listening = on;
    }
}

impl HearingClock {
    /// A clock, and its hearing thread — which ends once every copy of the clock is dropped.
    fn start() -> HearingClock {
        let clock = HearingClock(std::sync::Arc::new(HearingInner {
            start: std::time::Instant::now(),
            state: std::sync::Mutex::new(Hearing::default()),
            woken: std::sync::Condvar::new(),
        }));
        let weak = std::sync::Arc::downgrade(&clock.0);
        std::thread::spawn(move || loop {
            let Some(inner) = weak.upgrade() else { return };
            let state = inner.state.lock().unwrap_or_else(|p| p.into_inner());
            if !state.listening {
                // Woken by `listen`; the timeout only lets the thread see that the clock is gone.
                drop(inner.woken.wait_timeout_while(state, std::time::Duration::from_secs(1), |h| !h.listening));
                continue;
            }
            drop(state);
            drop(inner);
            std::thread::sleep(HEARING_TICK);
            let Some(inner) = weak.upgrade() else { return };
            let mut state = inner.state.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(gap) = state.look_at(inner.start.elapsed()) {
                if gap >= HEARING_LOGGED {
                    blog!(
                        "delulu broker: this daemon did not run for {} ms (stopped, or not scheduled) — its dead-men do not \
                         count that time as their holders' silence (DEADMAN-DEAF-1)",
                        gap.as_millis()
                    );
                }
            }
        });
        clock
    }

    /// Now, on the hearing clock.
    fn now(&self) -> std::time::Instant {
        let state = self.0.state.lock().unwrap_or_else(|p| p.into_inner());
        // Read under the lock, so no look can fall between the time and the state it is judged by.
        let t = self.0.start.elapsed();
        self.0.start + state.heard_at(t)
    }

    /// Listen while a dead-man is armed, and sleep otherwise.
    fn listen(&self, on: bool) {
        let mut state = self.0.state.lock().unwrap_or_else(|p| p.into_inner());
        let t = self.0.start.elapsed();
        state.listen_at(on, t);
        self.0.woken.notify_all();
    }
}

#[cfg(test)]
mod hearing_tests {
    use super::{Hearing, HEARING_SLACK, HEARING_TICK};
    use std::time::Duration;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn listening_at(t: Duration) -> Hearing {
        let mut h = Hearing::default();
        h.listen_at(true, t);
        h
    }

    /// A stop between two looks is left out once the thread has looked — and the look names the gap.
    #[test]
    fn a_gap_past_the_slack_is_deaf_time_the_clock_leaves_out() {
        let mut h = listening_at(ms(0));
        assert_eq!(h.look_at(ms(10)), None, "an ordinary tick is no gap");
        assert_eq!(h.look_at(ms(1510)), Some(ms(1500)), "a 1.5 s stop is named whole");
        assert_eq!(h.heard_at(ms(1510)), ms(10) + HEARING_SLACK, "and left out past the slack");
        assert_eq!(h.heard_at(ms(1520)), ms(20) + HEARING_SLACK, "then the clock runs again");
    }

    /// The moment the daemon resumes, before its hearing thread has looked, the stop is already left out: a judgment made
    /// then — the loop's timeout firing first — reads the time the stop began (plus the slack), not the time it ended.
    #[test]
    fn before_the_thread_looks_the_stop_is_already_left_out() {
        let mut h = listening_at(ms(0));
        h.look_at(ms(10));
        let resumed = h.heard_at(ms(1510));
        assert_eq!(resumed, ms(10) + HEARING_SLACK, "the clock stood still from the last look past the slack");
        h.look_at(ms(1510));
        assert_eq!(h.heard_at(ms(1510)), resumed, "and the look that finds the gap moves it neither way");
    }

    /// Asleep (no dead-man armed), the thread looks at nothing and nothing is deaf; starting to listen counts nothing before
    /// it — the thread was asleep, not the daemon.
    #[test]
    fn a_clock_that_was_not_listening_counts_nothing_as_deaf() {
        let mut h = Hearing::default();
        assert_eq!(h.look_at(ms(5000)), None);
        assert_eq!(h.heard_at(ms(5000)), ms(5000), "not listening, the clock is the wall clock");
        h.listen_at(true, ms(9000));
        assert_eq!(h.heard_at(ms(9010)), ms(9010), "nothing before listening began is deaf");
        assert_eq!(h.look_at(ms(9010)), None);
        h.listen_at(false, ms(9020));
        assert_eq!(h.heard_at(ms(20_000)), ms(20_000), "and nothing after it stopped");
    }

    /// Over generated histories — looks at ticks and after stops of every size, reads between them, listening switched on
    /// and off — the clock never runs backward, never faster than the wall clock, and stands still for exactly the deaf
    /// time it reports once every gap has been looked at.
    #[test]
    fn over_generated_histories_the_clock_is_monotone_and_never_faster_than_the_wall() {
        let mut seed: u64 = 0x5EED_DEAF;
        let mut next = move || {
            seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = seed;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let (mut stops, mut reads) = (0usize, 0usize);
        for _ in 0..200 {
            let mut h = Hearing::default();
            let (mut t, mut last_read) = (Duration::ZERO, Duration::ZERO);
            let mut last_heard = Duration::ZERO;
            for _ in 0..400 {
                t += match next() % 10 {
                    0 => {
                        stops += 1;
                        ms(60 + next() % 3000) // a stop
                    }
                    1..=3 => Duration::from_micros(next() % 2000), // a read soon after
                    _ => HEARING_TICK + Duration::from_micros(next() % 30_000), // a tick, late by up to 30 ms
                };
                match next() % 7 {
                    0 => h.listen_at(next() % 4 != 0, t),
                    1..=3 => drop(h.look_at(t)),
                    _ => {}
                }
                let heard = h.heard_at(t);
                reads += 1;
                assert!(heard >= last_heard, "the clock ran backward: {last_heard:?} -> {heard:?} at {t:?}, {h:?}");
                assert!(
                    heard - last_heard <= t - last_read,
                    "the clock ran faster than the wall: {:?} in {:?}, {h:?}",
                    heard - last_heard,
                    t - last_read
                );
                (last_heard, last_read) = (heard, t);
            }
            h.look_at(t);
            assert_eq!(h.heard_at(t), t.saturating_sub(h.deaf), "looked at, the clock is the wall less the deaf time: {h:?}");
        }
        assert!(stops > 1000 && reads == 80_000, "the histories held stops ({stops}) and reads ({reads})");
    }
}

/// P8-04 step 5: fire every dead-man past its deadline — each revokes its node as itself, the cause in the
/// record — then free the chain, as a request does (RW 4.48), and say so in `broker.log`. Returns the nodes it fired.
fn fire_deadmen(
    broker: &mut Broker,
    state_dir: &Path,
    audit_lock: &RefCell<ChainLock>,
    failed: &Rc<Cell<bool>>,
    as_of: std::time::Instant,
) -> Vec<String> {
    failed.set(false);
    let fired = broker.fire_expired_deadmen(as_of);
    if !fired.is_empty() {
        persist_adoption_revocations(broker, state_dir);
    }
    release_audit_lock(audit_lock);
    for f in &fired {
        log_fired(f);
    }
    // RW 4.58: the revocations are in force either way; the log says when the chain does not hold them.
    if !fired.is_empty() && failed.get() {
        blog!("delulu broker: WARNING (RW 4.58) — a dead-man's revocation is in force but its audit record could not be written");
    }
    fired.iter().map(|f| f.node.as_str().to_string()).collect()
}

/// RW 4.98 (D-V2-209): the beats readers have read whole and stamped since the serve loop last judged — node, key and the
/// time on the hearing clock — behind the one lock both the stamping and the judgment take. What is noted proves nothing
/// by being noted: the loop counts a note only through [`Broker::deadman_heard`], which checks its key and that it arrived in
/// time. Bounded: past [`HEARD_NOTED`] notes a beat goes un-noted, and is judged when it is handled, as before.
#[derive(Clone, Default)]
struct HeardBeats(std::sync::Arc<std::sync::Mutex<Vec<(String, String, std::time::Instant)>>>);

/// The most beats noted between two judgments. A flood of beats with wrong keys can fill it; it cannot hold a dead-man off.
const HEARD_NOTED: usize = 1024;

/// Stamp a beat that was read whole, and note it, under [`HeardBeats`]'s lock: its wall-clock stamp (for the timing
/// lines) and its time on the hearing clock (what it is judged by).
fn note_beat(heard: &HeardBeats, node: &str, key: &str, clock: &HearingClock) -> (std::time::Instant, std::time::Instant) {
    let mut noted = heard.0.lock().unwrap_or_else(|p| p.into_inner());
    let stamp = (std::time::Instant::now(), clock.now());
    if noted.len() < HEARD_NOTED {
        noted.push((node.to_string(), key.to_string(), stamp.1));
    }
    stamp
}

/// A reader's own delay worth naming: the shortest dead-man period, so a delay that could have cost a beat its dead-man is
/// in `broker.log` (RW 4.98).
const READER_NOTED: std::time::Duration = delulu_broker::deadman::MIN_PERIOD;

/// RW 4.98's timing, from a reader: how long a request took to be stamped after its connection was accepted (its read),
/// and how long its reader then held it before the handler could see it (its hand-over). A beat is judged by its stamp, and
/// a stamped beat the handler cannot yet see does not count, so each delay is named once it reaches [`READER_NOTED`].
/// Neither covers a connection's wait to be accepted: the monitor's own beat times say when it sent.
fn reader_delays(kind: &str, read: std::time::Duration, hand_over: std::time::Duration) -> Option<String> {
    let (read_ms, hand_ms) = (read.as_millis(), hand_over.as_millis());
    match (read >= READER_NOTED, hand_over >= READER_NOTED) {
        (false, false) => None,
        (true, false) => Some(format!(
            "delulu broker: a {kind} request was stamped {read_ms} ms after its connection was accepted (RW 4.98)"
        )),
        (false, true) => Some(format!(
            "delulu broker: a {kind} request's reader held it {hand_ms} ms between stamping it and handing it to the handler (RW 4.98)"
        )),
        (true, true) => Some(format!(
            "delulu broker: a {kind} request was stamped {read_ms} ms after its connection was accepted, and its reader held it \
             {hand_ms} ms more before handing it to the handler (RW 4.98)"
        )),
    }
}

/// RW 7.25's timing: one moment on both of this host's clocks — the monotonic one every interval here is measured on, and
/// the wall clock as milliseconds since the Unix epoch. The daemon times its beats from when it began serving and a monitor
/// times its own from when its dead-man was armed; each names its moment's wall-clock time, so the two lines can be put on
/// one time line and a beat followed from its sending to its stamping.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moment {
    pub(crate) instant: std::time::Instant,
    pub(crate) unix_ms: u128,
}

impl Moment {
    pub(crate) fn now() -> Moment {
        let unix_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis());
        Moment { instant: std::time::Instant::now(), unix_ms }
    }
}

/// One beat as the serve loop saw it: stamped by its reader, taken by the loop, handled, and its answer written (or not,
/// with why), refused (with its code) or kept. Handling and writing are apart because a reply can be slow or fail after the
/// handler is done (the independent review's finding 3).
#[derive(Clone, Debug)]
struct BeatTime {
    stamped: std::time::Instant,
    taken: std::time::Instant,
    handled: std::time::Instant,
    written: Result<std::time::Instant, String>,
    refused: Option<String>,
}

/// How many of a node's beats a firing names.
const BEATS_NAMED: usize = 4;

/// How many nodes' beats the loop keeps at most. Only armed dead-men's beats are kept, so this is a bound, not a working
/// size: past it a new node's beat is not kept (the independent review's finding 1).
const BEAT_NODES_KEPT: usize = 256;

/// RW 4.98's timing, from the serve loop: the last [`BEATS_NAMED`] beats of each node with an armed dead-man. Named in
/// `broker.log` when its dead-man fires, with what was waiting then, and forgotten when it fires, is armed again or is
/// disarmed. Bounded: a beat is kept only for a node whose dead-man is armed (or that the beat itself fired), the nodes
/// no longer armed are dropped whenever a new one is kept, and never more than [`BEAT_NODES_KEPT`] nodes.
#[derive(Clone, Default)]
struct BeatTimes(std::collections::HashMap<String, std::collections::VecDeque<BeatTime>>);

impl BeatTimes {
    /// Keep `beat` for `node`, which the caller has found armed (or fired by this beat). `armed` says, for any other node
    /// kept, whether its dead-man is still armed: a new node's first beat drops every one that is not.
    fn record(&mut self, node: &str, beat: BeatTime, armed: impl Fn(&str) -> bool) {
        if !self.0.contains_key(node) {
            self.0.retain(|kept, _| armed(kept));
            if self.0.len() >= BEAT_NODES_KEPT {
                return;
            }
        }
        let beats = self.0.entry(node.to_string()).or_default();
        if beats.len() == BEATS_NAMED {
            beats.pop_front();
        }
        beats.push_back(beat);
    }

    fn forget(&mut self, node: &str) {
        self.0.remove(node);
    }

    /// The line naming a fired dead-man's last beats, every time in milliseconds since `serving` (when the loop began, named
    /// on the wall clock too — RW 7.25), and what was waiting at `judged`: requests already handed over to the loop, and
    /// connections a reader still held — being read, or read and not yet handed over. Forgets the node's beats.
    fn judged(&mut self, node: &str, serving: Moment, judged: std::time::Instant, handed_over: usize, readers: usize) -> String {
        let at = |t: std::time::Instant| t.saturating_duration_since(serving.instant).as_millis();
        let beats = self.0.remove(node).unwrap_or_default();
        let named = if beats.is_empty() {
            "none since it was armed".to_string()
        } else {
            beats
                .iter()
                .map(|b| {
                    let outcome = b.refused.as_deref().map_or_else(|| "kept".to_string(), |code| format!("refused {code}"));
                    let written = match &b.written {
                        Ok(t) => format!("written +{}", at(*t)),
                        Err(why) => format!("not written: {}", delulu_diag::terminal_line(why)),
                    };
                    format!(
                        "stamped +{}, taken +{}, handled +{}, {written} ({outcome})",
                        at(b.stamped),
                        at(b.taken),
                        at(b.handled)
                    )
                })
                .collect::<Vec<_>>()
                .join("; ")
        };
        format!(
            "delulu broker: the dead-man on `{}` was judged at +{} ms; its last beats, in ms since this daemon began serving \
             (unix time {} ms): {named}; then {handed_over} request(s) were handed over and waiting, and {readers} \
             connection(s) were being read or handed over (RW 4.98, RW 7.25)",
            delulu_diag::terminal_line(node),
            at(judged),
            serving.unix_ms
        )
    }
}

/// The independent review's findings 1 and 3: a copy of the serve loop's [`BeatTimes`] after each beat it records, per state
/// directory, so a test can read what the loop keeps — how many nodes, and each node's last beats. Test builds only.
#[cfg(test)]
mod beat_times_seam {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, OnceLock};

    /// Per state directory: the table after the loop's last recorded beat, and every node it ever kept.
    type View = (super::BeatTimes, std::collections::BTreeSet<String>);

    fn views() -> &'static Mutex<HashMap<PathBuf, View>> {
        static VIEWS: OnceLock<Mutex<HashMap<PathBuf, View>>> = OnceLock::new();
        VIEWS.get_or_init(Default::default)
    }

    pub(super) fn observe(state: &Path, times: &super::BeatTimes) {
        let mut views = views().lock().unwrap();
        let view = views.entry(state.to_path_buf()).or_default();
        view.1.extend(times.0.keys().cloned());
        view.0 = times.clone();
    }

    /// The loop's table as it stood after its last recorded beat, and every node it ever kept, if it recorded any.
    pub(super) fn view(state: &Path) -> Option<View> {
        views().lock().unwrap().get(state).cloned()
    }
}

/// The independent review's finding 3: delay the answer to the next beat, before it is written, for one state directory —
/// so a test can tell a beat's write time from its handling time. Test builds only.
#[cfg(test)]
mod answer_seam {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    fn holds() -> &'static Mutex<HashMap<PathBuf, Duration>> {
        static HOLDS: OnceLock<Mutex<HashMap<PathBuf, Duration>>> = OnceLock::new();
        HOLDS.get_or_init(Default::default)
    }

    /// Delay the answer to the next beat the daemon on `state` handles by `by`.
    pub(super) fn hold_next_beat_answer(state: &Path, by: Duration) {
        holds().lock().unwrap().insert(state.to_path_buf(), by);
    }

    /// Called by the serve loop before it writes an answer to a request of `kind`.
    pub(super) fn before_write(state: &Path, kind: &str) {
        if kind != "Beat" {
            return;
        }
        let hold = holds().lock().unwrap().remove(state);
        if let Some(by) = hold {
            std::thread::sleep(by);
        }
    }
}

/// RW 4.98's witness: hold a beat between its reader's stamp and its hand-over to the serve loop — the window in which a
/// beat that arrived in time is not yet counted. For one state directory at a time, so tests running beside it are not
/// held. Test builds only: the daemon a user runs has no such hook.
#[cfg(test)]
mod handover_seam {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{Receiver, Sender};
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    struct Hold {
        stamped: Sender<Instant>,
        release: Receiver<()>,
    }

    fn holds() -> &'static Mutex<HashMap<PathBuf, Hold>> {
        static HOLDS: OnceLock<Mutex<HashMap<PathBuf, Hold>>> = OnceLock::new();
        HOLDS.get_or_init(Default::default)
    }

    /// Hold the next beat the daemon on `state` reads: the first channel hears when its reader has stamped it, and is
    /// told the stamp itself — the reader's, not the moment the listener was next given the processor (RW 7.30: a
    /// runner held a listener 646 ms, and the listener's own clock read that as the beat's lateness). Sending on the
    /// second lets the reader hand it over.
    pub(super) fn hold_next_beat(state: &Path) -> (Receiver<Instant>, Sender<()>) {
        let (stamped_tx, stamped_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        holds().lock().unwrap().insert(state.to_path_buf(), Hold { stamped: stamped_tx, release: release_rx });
        (stamped_rx, release_tx)
    }

    /// Called by a reader after it stamped `req` at `stamped` and before it hands it over.
    pub(super) fn before_hand_over(state: &Path, req: &super::Request, stamped: Instant) {
        if !matches!(req.body, super::ReqBody::Beat { .. }) {
            return;
        }
        let hold = holds().lock().unwrap().remove(state);
        if let Some(hold) = hold {
            let _ = hold.stamped.send(stamped);
            let _ = hold.release.recv();
        }
    }
}

/// A refused dead-man operation (P8-04 step 5): the tree's own refusal keeps its code (DL1403 for a node
/// whose dead-man already fired, with the seq that revoked it); the protocol's misuses — nothing armed, a
/// second arming, a wrong key, a period out of bounds — are DL1401's "broker-protocol failure". A late beat
/// fired the dead-man; the answer is that revocation, logged as the timer's own firing is.
fn deadman_refused(node: &GrantId, r: &delulu_broker::DeadmanRefusal) -> Response {
    use delulu_broker::DeadmanRefusal;
    match r {
        DeadmanRefusal::Tree(d) => deny_response(d),
        DeadmanRefusal::Fired(f) => {
            log_fired(f);
            Response::Error { code: "DL1403".to_string(), message: r.message(node), requires_human: false }
        }
        _ => Response::Error { code: "DL1401".to_string(), message: r.message(node), requires_human: false },
    }
}

/// One line in `broker.log` for each dead-man that fired — the chain holds the record; the log says it happened.
fn log_fired(f: &delulu_broker::Fired) {
    blog!(
        "delulu broker: the dead-man on `{}` fired — no beat within {} ms (armed at seq {}, {} beat(s)); revoked {} node(s) by audit seq {}",
        delulu_diag::terminal_line(f.node.as_str()),
        f.period.as_millis(),
        f.armed_seq,
        f.beats,
        f.newly_revoked.len(),
        f.by_seq
    );
}

fn deny_response(d: &delulu_broker::Denial) -> Response {
    let diag = d.to_diagnostic();
    Response::Error { code: diag.code.to_string(), message: diag.message, requires_human: d.requires_human() }
}

/// An effective state's wire name, and the seq that revoked it.
fn state_name(eff: &delulu_broker::EffState) -> (&'static str, Option<u64>) {
    match eff {
        delulu_broker::EffState::Live => ("live", None),
        delulu_broker::EffState::Revoked { by_seq } => ("revoked", Some(*by_seq)),
        delulu_broker::EffState::Expired { .. } => ("expired", None),
    }
}

/// One grant-tree node → its wire form (phase 5j `grants list|inspect`). `eff` is the node's
/// effective state (revocation + TTL folded against the broker clock). Holder fields are copied as
/// DATA — displayed by the CLI, never switched on (criterion 9).
fn node_info(n: &delulu_broker::Node, eff: delulu_broker::EffState) -> NodeInfo {
    let (state, by_seq) = state_name(&eff);
    let names = |s: &std::collections::BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>();
    NodeInfo {
        id: n.id.as_str().to_string(),
        parent: n.parent.as_ref().map(|p| p.as_str().to_string()),
        holder_kind: n.holder.kind.clone(), // KIND_IS_DATA: displayed, never switched on
        holder_desc: n.holder.desc.clone(),
        holder_peer: n.holder.peer.clone(),
        state: state.to_string(),
        by_seq,
        ttl_millis: n.ttl_millis,
        created_millis: n.created_millis,
        audit_seq: n.audit_seq,
        effects: n.authority.effects.iter().map(|e| e.name().to_string()).collect(),
        fs_read: names(&n.authority.scopes.fs_read),
        fs_write: names(&n.authority.scopes.fs_write),
        net: names(&n.authority.scopes.net),
        secrets: names(&n.authority.scopes.secrets),
        declassify: names(&n.authority.scopes.declassify),
        foreign_c: names(&n.authority.scopes.foreign_c),
        foreign_python: names(&n.authority.scopes.foreign_python),
        device: n.authority.scopes.device.values().map(|d| d.to_grant_string()).collect(),
        budget: n.authority.scopes.budget.map(|b| b.to_grant_string()),
        secret_to: names(&n.authority.scopes.secret_to),
        net_special: names(&n.authority.scopes.net_special),
    }
}

// ----- the request handler -----------------------------------------------------------------------

/// Handle one request against the broker. Returns the response and whether the daemon should stop. `arrived` is when the
/// request arrived whole, on the hearing `clock` — the clock every dead-man is judged by (DEADMAN-DEAF-1).
#[allow(clippy::too_many_arguments)]
fn handle(
    broker: &mut Broker,
    secrets: &SecretStore,
    failed: &Rc<Cell<bool>>,
    pid: u32,
    state_dir: &Path,
    req: Request,
    arrived: std::time::Instant,
    clock: &HearingClock,
) -> (Response, bool) {
    // Version gate (spec §8, DL1406). Any mismatch is answered, never acted on.
    if req.version != WIRE_VERSION {
        return (
            Response::Error {
                code: "DL1406".to_string(),
                message: format!(
                    "broker protocol version mismatch: server speaks `{WIRE_VERSION}`, client sent `{}` — upgrade",
                    req.version
                ),
                requires_human: true,
            },
            false,
        );
    }

    // A monitor's quarantine is a revoke that says why (P8-04); its text rides into the record.
    let mut quarantine_why = match &req.body {
        ReqBody::Quarantine { why, .. } => Some(why.clone()),
        _ => None,
    };
    match req.body {
        ReqBody::Status => (Response::Status { pid, nodes: broker.len(), epoch: broker.epoch() }, false),
        ReqBody::Shutdown => (Response::Ok, true),
        ReqBody::RotateKey => {
            // Persist the new key to disk BEFORE applying it in memory, so a rotation that cannot be
            // made durable does not happen at all. Otherwise the rotation would live only in this
            // process, and a restart reloads the OLD key from `broker.key` — re-validating every
            // token the rotation was meant to kill (ROTATE-1). getrandom here; `rotate_key_to`
            // applies the persisted key in memory and emits the audit record.
            let mut new_key = [0u8; 32];
            getrandom::fill(&mut new_key).expect("OS randomness (getrandom) unavailable");
            match write_broker_key(&key_path(state_dir), &new_key) {
                Ok(()) => {
                    failed.set(false);
                    broker.rotate_key_to(new_key);
                    // RW 4.61's rest: a rotation only kills tokens — the safe direction stays in force and says so.
                    if failed.get() {
                        return (
                            unrecorded_in_force("a key rotation", "the key IS rotated (every token minted before it is dead)"),
                            false,
                        );
                    }
                    (Response::Ok, false)
                }
                Err(e) => (
                    Response::Error {
                        code: "DL1401".to_string(),
                        message: format!(
                            "broker key rotation aborted: the new key could not be persisted to `{}` \
                             ({e}); the rotation was NOT applied and the current key is unchanged",
                            key_path(state_dir).display()
                        ),
                        requires_human: true,
                    },
                    false,
                ),
            }
        }
        ReqBody::Issue(spec) => {
            // Root issuance goes through the gated `issue_root`, so a same-uid IPC client is refused
            // DL1421 in strict mode (DISC-1) — this is the single broker boundary that also covers
            // `grants delegate` auto-root and `run --grant`, since both mint their root via this path.
            failed.set(false);
            match broker.issue_root(spec_holder(&spec), spec_to_authority(&spec), spec.ttl_millis) {
                Ok(id) => match unrecorded_mint(broker, failed, &id) {
                    Some(refused) => (refused, false),
                    None => (Response::Issued { node: id.to_string() }, false),
                },
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::Attenuate { parent, authority, owner } => {
            let parent = GrantId::from_trusted(parent);
            let child_auth = spec_to_authority(&authority);
            // Guard mint gate (addendum §2.4.3): minting guarded/sealed authority needs the owner
            // code or a covering permit; a refusal records `guard_block` and carries minting context.
            if let Err(d) = broker.guard_check_mint(&child_auth, &parent, owner.as_deref()) {
                return (deny_response(&d), false);
            }
            failed.set(false);
            match broker.attenuate(&parent, child_auth, spec_holder(&authority), authority.ttl_millis) {
                Ok(id) => match unrecorded_mint(broker, failed, &id) {
                    Some(refused) => (refused, false),
                    None => (Response::Issued { node: id.to_string() }, false),
                },
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::Delegate { parent, authority, multi, owner } => {
            let parent = GrantId::from_trusted(parent);
            let child_auth = spec_to_authority(&authority);
            if let Err(d) = broker.guard_check_mint(&child_auth, &parent, owner.as_deref()) {
                return (deny_response(&d), false);
            }
            failed.set(false);
            match broker.delegate(&parent, child_auth, spec_holder(&authority), authority.ttl_millis, multi) {
                Ok((id, token)) => match unrecorded_mint(broker, failed, &id) {
                    Some(refused) => (refused, false),
                    None => (Response::Delegated { node: id.to_string(), token: token.into_string() }, false),
                },
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::Redeem { token, peer } => {
            let token = delulu_broker::Token::from_wire(token);
            failed.set(false);
            match broker.redeem_undoable(&token, peer) {
                // RW 4.61's rest (D-V2-115): the moment authority passes to a holder is not one the chain may lack.
                Ok((_, undo)) if failed.get() => {
                    broker.withdraw_unrecorded_redemption(undo);
                    (unrecorded_undone("a redemption", "the token left unspent and its node unbound"), false)
                }
                Ok((id, _)) => (Response::Redeemed { node: id.to_string() }, false),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::Adopt { chain, anchors } => {
            // Parse first: a malformed certificate is DL1418 and never reaches the tree.
            let mut certs = Vec::with_capacity(chain.len());
            let mut parse_err = None;
            for text in &chain {
                match delulu_broker::cert::parse(text) {
                    Ok(c) => certs.push(c),
                    Err(d) => {
                        parse_err = Some(d);
                        break;
                    }
                }
            }
            match parse_err {
                Some(d) => (deny_response(&d), false),
                None => {
                    let anchors: std::collections::BTreeSet<String> = anchors.iter().cloned().collect();
                    let fingerprint = certs.last().map(|c| c.fingerprint()).unwrap_or_default();
                    // The fingerprint rides in `holder.peer` — descriptive metadata, displayed and
                    // never switched on (criterion 9). Without it a vehicle could not answer "which
                    // credential is this authority?", and an operator with a contact receipt would
                    // have no way to find the node it renews. `grants inspect` shows it.
                    let holder = delulu_broker::Holder::new("federated", "adopted grant certificate", &fingerprint);
                    failed.set(false);
                    match broker.adopt(&certs, &anchors, &crate::cert_crypto::Ed25519Verifier, holder) {
                        // RW 4.58's rest: an adoption is a mint across a broker boundary (D-V2-109, D-V2-111).
                        Ok(id) => match unrecorded_mint(broker, failed, &id) {
                            Some(refused) => (refused, false),
                            None => {
                                let ttl_millis = broker.inspect(&id).and_then(|n| n.ttl_millis);
                                (Response::Adopted { node: id.to_string(), fingerprint, ttl_millis }, false)
                            }
                        },
                        Err(d) => (deny_response(&d), false),
                    }
                }
            }
        }
        ReqBody::Renew { receipt, anchors } => match delulu_broker::cert::parse_receipt(&receipt) {
            Err(d) => (deny_response(&d), false),
            Ok(r) => {
                let anchors: std::collections::BTreeSet<String> = anchors.iter().cloned().collect();
                let cert = r.certificate.clone();
                failed.set(false);
                match broker.renew_undoable(&r, &anchors, &crate::cert_crypto::Ed25519Verifier) {
                    // RW 4.61's rest (D-V2-115): a receipt widens the one revocation bound that survives a partition.
                    Ok((_, undo)) if failed.get() => {
                        broker.withdraw_unrecorded_renewal(undo);
                        (unrecorded_undone("a renewal", "the adopted node's deadline left where it was"), false)
                    }
                    Ok((ttl_millis, _)) => {
                        let node = broker.adopted_node_public(&cert).map(|id| id.to_string()).unwrap_or_default();
                        (Response::Renewed { node, ttl_millis }, false)
                    }
                    Err(d) => (deny_response(&d), false),
                }
            }
        },
        ReqBody::Revoke { caller, target } | ReqBody::Quarantine { caller, target, .. } => {
            let why = quarantine_why.take();
            let caller = GrantId::from_trusted(caller);
            let target = GrantId::from_trusted(target);
            failed.set(false);
            match broker.revoke_saying(&caller, &target, why.as_deref()) {
                Ok(out) => {
                    persist_adoption_revocations(broker, state_dir);
                    // RW 4.58: a revocation is never refused for want of its record — it is the e-stop, and refusing
                    // it would be the unsafe direction — but its answer says the chain does not hold it.
                    let unrecorded = failed.get().then(|| {
                        format!(
                            "the broker could not append this revocation's audit record (the chain's append lock was not \
                             free within its wait) — the revocation IS in force, but audit seq {} names no record",
                            out.by_seq
                        )
                    });
                    (
                        Response::Revoked {
                            by_seq: out.by_seq,
                            epoch: out.epoch,
                            newly_revoked: out.newly_revoked.iter().map(|g| g.to_string()).collect(),
                            unrecorded,
                        },
                        false,
                    )
                }
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::ArmDeadman { node, period_ms } => {
            let node = GrantId::from_trusted(node);
            let period = std::time::Duration::from_millis(period_ms);
            failed.set(false);
            // DEADMAN-DEAF-1: listening before the dead-man exists, so no moment of its first period goes unheard.
            clock.listen(true);
            match broker.arm_deadman(&node, period, clock.now()) {
                // RW 4.61's rest (D-V2-115, the red team's F5b): `armed at seq N` named no record. Withdrawn and refused: the
                // monitor stops before its watch begins, and nothing that was in force is lost.
                Ok(_) if failed.get() => {
                    broker.withdraw_unrecorded_arming(&node);
                    (unrecorded_undone("the dead-man's arming", "the dead-man not armed"), false)
                }
                // DEADMAN-BUSY-1 (D-V2-127): its first period from now — the record written, the answer about to go.
                Ok((seq, key)) => {
                    broker.start_deadman_period(&node, clock.now());
                    (Response::DeadmanArmed { seq, period_ms, key }, false)
                }
                Err(r) => (deadman_refused(&node, &r), false),
            }
        }
        ReqBody::Beat { node, key } => {
            let node = GrantId::from_trusted(node);
            // DEADMAN-BUSY-1 (D-V2-127): judged by when it arrived, not when this loop got to it — on the hearing clock
            // (DEADMAN-DEAF-1), so a beat that waited in the socket while the daemon was stopped arrived in time.
            match broker.beat_deadman_arrived(&node, &key, arrived, clock.now()) {
                Ok(_) => (Response::Ok, false),
                Err(r) => {
                    if matches!(r, delulu_broker::DeadmanRefusal::Fired(_)) {
                        persist_adoption_revocations(broker, state_dir);
                    }
                    (deadman_refused(&node, &r), false)
                }
            }
        }
        ReqBody::DisarmDeadman { node, key } => {
            let node = GrantId::from_trusted(node);
            failed.set(false);
            match broker.disarm_deadman_undoable(&node, &key, arrived) {
                // RW 4.61's rest (D-V2-115): from a disarm on the runs below outlive their monitor, and the chain must say when
                // that began — undone, the dead-man armed as it stood.
                Ok((_, undo)) if failed.get() => {
                    broker.rearm_unrecorded_disarm(undo);
                    let left = format!(
                        "the dead-man stays armed — unless it is beaten or disarmed within its period it revokes `{}` and \
                         every run under it",
                        delulu_diag::terminal_line(node.as_str())
                    );
                    (unrecorded_undone("the dead-man's disarming", &left), false)
                }
                Ok((seq, _)) => (Response::Recorded { seq }, false),
                Err(r) => {
                    if matches!(r, delulu_broker::DeadmanRefusal::Fired(_)) {
                        persist_adoption_revocations(broker, state_dir);
                    }
                    (deadman_refused(&node, &r), false)
                }
            }
        }
        ReqBody::DeviceRefused { node, device, reason, overrides_seq } => {
            let node = GrantId::from_trusted(node);
            failed.set(false);
            match broker.record_device_refusal(&node, &device, &reason, overrides_seq) {
                // RW 4.58's rest (D-V2-111): `Recorded` is a claim about the chain. A refusal whose record was lost is
                // said as one, and the client says once on stderr that the chain lacks it — the command stays refused.
                Ok(seq) if failed.get() => (
                    Response::Error {
                        code: "DL1401".to_string(),
                        message: format!(
                            "broker could not append the audit record of a refused command of `{}` (the chain's append \
                             lock was not free within its wait) — audit seq {seq} names no record",
                            delulu_diag::terminal_line(&device)
                        ),
                        requires_human: false,
                    },
                    false,
                ),
                Ok(seq) => (Response::Recorded { seq }, false),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::EgressRefused { node, host, reason, overrides_seq } => {
            let node = GrantId::from_trusted(node);
            failed.set(false);
            match broker.record_egress_refusal(&node, &host, &reason, overrides_seq) {
                Ok(seq) if failed.get() => (
                    Response::Error {
                        code: "DL1401".to_string(),
                        message: format!(
                            "broker could not append the audit record of a refused fetch of `{}` (the chain's append \
                             lock was not free within its wait) — audit seq {seq} names no record",
                            delulu_diag::terminal_line(&host)
                        ),
                        requires_human: false,
                    },
                    false,
                ),
                Ok(seq) => (Response::Recorded { seq }, false),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::CapabilityRefused { node, op, target, url_path, method, reason } => {
            let Some(op) = Op::from_wire_name(&op) else {
                return (
                    Response::Error {
                        code: "DL0904".to_string(),
                        message: format!("unknown op `{}` (nothing recorded)", delulu_diag::terminal_line(&op)),
                        requires_human: false,
                    },
                    false,
                );
            };
            let node = GrantId::from_trusted(node);
            failed.set(false);
            match broker.record_capability_refusal(&node, op, target.as_deref(), url_path.as_deref(), method.as_deref(), &reason)
            {
                // RW 4.61's rule: `Recorded` is a claim about the chain. A refusal whose record was lost is said as one, and
                // the client says once on stderr that the chain lacks it — the call stays refused.
                Ok(seq) if failed.get() => (
                    Response::Error {
                        code: "DL1401".to_string(),
                        message: format!(
                            "broker could not append the audit record of a use its capability refused (the chain's append \
                             lock was not free within its wait) — audit seq {seq} names no record"
                        ),
                        requires_human: false,
                    },
                    false,
                ),
                Ok(seq) => (Response::Recorded { seq }, false),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::BreakGlassRun { node, ticket, relax } => {
            let node = GrantId::from_trusted(node);
            failed.set(false);
            match broker.record_break_glass_run(&node, &ticket, &relax) {
                // PS-B-06: a break-glass use that is not recorded does not happen — the run refuses itself on this answer.
                Ok(_) if failed.get() => (unrecorded_undone("a break-glass run's use", "the run does not run"), false),
                Ok(seq) => (Response::Recorded { seq }, false),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::Check { node, op, arg, url_path, method } => {
            let Some(op) = Op::from_wire_name(&op) else {
                return (
                    Response::Error {
                        code: "DL0904".to_string(),
                        message: format!("unknown op `{op}` (fail closed)"),
                        requires_human: false,
                    },
                    false,
                );
            };
            let node = GrantId::from_trusted(node);
            failed.set(false);
            // Guard-aware check (Stage 5 chunk 6): a guarded op validates synchronously and may carry
            // an agent-side `warn` note (warn-tier / bypassed-guarded).
            let guarded = broker.check_use_by(&node, op, arg.as_deref(), url_path.as_deref(), method.as_deref());
            // Fail-stop on inability to record a synchronous-class use (invariant 26).
            if failed.get() {
                return (
                    Response::Error {
                        code: "DL1401".to_string(),
                        message: "broker could not append the audit record for a synchronous-class op — refused (fail closed, invariant 26)".to_string(),
                        requires_human: true,
                    },
                    false,
                );
            }
            let resp = match guarded.decision {
                Decision::Allow { audit_seq } => {
                    Response::Decision { allow: true, code: None, message: None, audit_seq, warn: guarded.warn }
                }
                Decision::Deny(d) => {
                    let diag = d.to_diagnostic();
                    Response::Decision {
                        allow: false,
                        code: Some(diag.code.to_string()),
                        message: Some(diag.message),
                        audit_seq: None,
                        warn: None,
                    }
                }
            };
            (resp, false)
        }
        ReqBody::NodeState { node } => {
            let node = GrantId::from_trusted(node);
            match broker.effective_state(&node) {
                Some(eff) => {
                    let (state, by_seq, ttl_millis, now_millis) = match eff {
                        delulu_broker::EffState::Live => ("live", None, None, None),
                        delulu_broker::EffState::Revoked { by_seq } => ("revoked", Some(by_seq), None, None),
                        delulu_broker::EffState::Expired { ttl_millis, now_millis } => {
                            ("expired", None, Some(ttl_millis), Some(now_millis))
                        }
                    };
                    (
                        Response::NodeState {
                            epoch: broker.epoch(),
                            state: state.to_string(),
                            by_seq,
                            ttl_millis,
                            now_millis,
                            guarded_classes: broker.guard_guarded_classes(),
                            guard_bypass: broker.guard_bypass(),
                        },
                        false,
                    )
                }
                None => (
                    Response::Error {
                        code: "DL0904".to_string(),
                        message: format!("no such lease `{node}` (fail closed)"),
                        requires_human: false,
                    },
                    false,
                ),
            }
        }
        ReqBody::Expose { node, name, span } => {
            let node = GrantId::from_trusted(node);
            // SECRETS-STALE-1: a secret stored by `delulu secrets set` while the daemon runs.
            secrets.refresh();
            failed.set(false);
            // Guard-aware expose (Stage 5 chunk 6): declassify is guarded by default, so a delegated
            // node's expose is gated (DL1410 without a permit). The agent-side warn note (bypass /
            // warn tier) rides the `run --lease` status line, not each expose, in v0.5 (deviation §7).
            let (result, _warn) = broker.expose_guarded(&node, &name, secrets, span);
            match result {
                Ok(bytes) => {
                    if failed.get() {
                        return (
                            Response::Error {
                                code: "DL1401".to_string(),
                                message: "broker could not append the expose audit record — refused (fail closed, invariant 26)"
                                    .to_string(),
                                requires_human: true,
                            },
                            false,
                        );
                    }
                    (Response::Exposed { bytes }, false)
                }
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::Verify { node, a, b, span } => {
            let node = GrantId::from_trusted(node);
            // SECRETS-STALE-1: a secret stored by `delulu secrets set` while the daemon runs.
            secrets.refresh();
            failed.set(false);
            let (result, _warn) = broker.verify_guarded(&node, &a, &b, secrets, span);
            match result {
                Ok(equal) => {
                    if failed.get() {
                        return (
                            Response::Error {
                                code: "DL1401".to_string(),
                                message: "broker could not append the verify audit record — refused (fail closed, invariant 26)"
                                    .to_string(),
                                requires_human: true,
                            },
                            false,
                        );
                    }
                    (Response::Verified { equal }, false)
                }
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::SendSecret { node, name, origin, span } => {
            let node = GrantId::from_trusted(node);
            // SECRETS-STALE-1: a secret stored by `delulu secrets set` while the daemon runs.
            secrets.refresh();
            failed.set(false);
            let (result, _warn) = broker.send_secret_guarded(&node, &name, &origin, secrets, span);
            match result {
                // The lost-record rule (D-V2-109/111): a `send` whose record was lost hands over no bytes.
                Ok(_) if failed.get() => (
                    Response::Error {
                        code: "DL1401".to_string(),
                        message:
                            "broker could not append the send audit record — refused, nothing sent (fail closed, invariant 26)"
                                .to_string(),
                        requires_human: true,
                    },
                    false,
                ),
                Ok(bytes) => (Response::SecretBytes { bytes }, false),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::SecretMap { node, name, op, arg } => {
            let node = GrantId::from_trusted(node);
            // SECRETS-STALE-1: a secret stored by `delulu secrets set` while the daemon runs.
            secrets.refresh();
            failed.set(false);
            match broker.secret_map(&node, &name, &op, arg.as_deref(), secrets) {
                // RW 4.61's rest (D-V2-115): a synchronous-class use, refused as an expose is (invariant 26) — and its
                // derivative, named by a counter, does not outlive the refusal.
                Ok(new_name) if failed.get() => {
                    secrets.remove_derived(&new_name);
                    (unrecorded_undone("a `Secret.map`", "no derivative kept"), false)
                }
                Ok(new_name) => (Response::Mapped { name: new_name }, false),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::Tree => (Response::Tree { text: broker.tree() }, false),
        ReqBody::List => {
            // A CLI/human read surface (phase 5j). Effective states are folded against the clock
            // so `grants list` shows what `check` would actually see right now.
            let nodes: Vec<NodeInfo> = broker
                .nodes()
                .iter()
                .map(|n| {
                    let eff = broker.effective_state(&n.id).unwrap_or(delulu_broker::EffState::Live);
                    node_info(n, eff)
                })
                .collect();
            (Response::Listed { nodes }, false)
        }
        ReqBody::ListPage { after } => {
            let mut nodes: Vec<NodeInfo> = Vec::new();
            let (mut bytes, mut next) = (0usize, None);
            for n in broker.nodes().into_iter().filter(|n| after.as_deref().is_none_or(|a| n.id.as_str() > a)) {
                let info = node_info(n, broker.effective_state(&n.id).unwrap_or(delulu_broker::EffState::Live));
                let size = crate::broker_ipc::encoded_len(&info);
                if !nodes.is_empty() && bytes.saturating_add(size) > crate::broker_ipc::LIST_PAGE_BYTES {
                    next = nodes.last().map(|l| l.id.clone());
                    break;
                }
                bytes = bytes.saturating_add(size);
                nodes.push(info);
            }
            (Response::ListedPage { nodes, next }, false)
        }
        ReqBody::RunsUnder { root, nodes } if nodes.len() > crate::broker_ipc::MAX_RUNS_ASKED => (
            Response::Error {
                code: "DL1401".to_string(),
                message: format!(
                    "a question about the runs under `{root}` names {} nodes, and one asks after at most {} — ask in parts",
                    nodes.len(),
                    crate::broker_ipc::MAX_RUNS_ASKED
                ),
                requires_human: false,
            },
            false,
        ),
        ReqBody::RunsUnder { root, nodes } => {
            // RW 4.69: a monitor's per-poll question, answered from the nodes it names — never from a walk of the tree.
            let root = GrantId::from_trusted(root);
            let state = broker.effective_state(&root).map(|e| state_name(&e).0.to_string());
            let runs = nodes
                .into_iter()
                .filter_map(|n| {
                    broker.run_under(&root, &GrantId::from_trusted(n.clone())).map(|run| (n, run.as_str().to_string()))
                })
                .collect();
            (Response::Runs { state, runs }, false)
        }
        ReqBody::Inspect { node } => {
            let node = GrantId::from_trusted(node);
            match (broker.inspect(&node), broker.effective_state(&node)) {
                (Some(n), Some(eff)) => (Response::Inspected { node: Box::new(node_info(n, eff)) }, false),
                _ => (
                    Response::Error {
                        code: "DL0904".to_string(),
                        message: format!("no such lease `{node}` (fail closed)"),
                        requires_human: false,
                    },
                    false,
                ),
            }
        }

        // ----- The Guard (Stage 5 chunk 6). Read verbs answer freely; admin verbs are owner-gated
        // in the broker (DL1414). A policy edit is persisted after the audited in-memory edit. ----
        ReqBody::GuardStatus | ReqBody::GuardPolicyShow => (guard_status_response(broker), false),
        ReqBody::GuardPolicySet { owner, class, pattern, tier } => {
            let (Some(class), Some(tier)) =
                (delulu_broker::GuardClass::from_wire(&class), delulu_broker::GuardTier::from_wire(&tier))
            else {
                return (
                    Response::Error {
                        code: "DL0904".to_string(),
                        message: format!("unknown guard class/tier `{class}`/`{tier}` (fail closed)"),
                        requires_human: false,
                    },
                    false,
                );
            };
            let before = broker.guard_policy_snapshot();
            let what =
                format!("`guard policy set {}:{} {}`", class.wire_name(), delulu_diag::terminal_line(&pattern), tier.wire_name());
            failed.set(false);
            match broker.guard_policy_set(owner.as_deref(), class, pattern, tier) {
                Ok(()) => (guard_policy_edited(broker, failed, state_dir, before, &what), false),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::GuardPolicyUnset { owner, class, pattern } => {
            let Some(class) = delulu_broker::GuardClass::from_wire(&class) else {
                return (
                    Response::Error {
                        code: "DL0904".to_string(),
                        message: format!("unknown guard class `{class}` (fail closed)"),
                        requires_human: false,
                    },
                    false,
                );
            };
            let before = broker.guard_policy_snapshot();
            let what = format!("`guard policy unset {}:{}`", class.wire_name(), delulu_diag::terminal_line(&pattern));
            failed.set(false);
            match broker.guard_policy_unset(owner.as_deref(), class, &pattern) {
                Ok(_removed) => (guard_policy_edited(broker, failed, state_dir, before, &what), false),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::GuardBypass { owner, on } => {
            failed.set(false);
            match broker.guard_set_bypass(owner.as_deref(), on) {
                // RW 4.61 (D-V2-114): a bypass turned ON whose record was lost is a downgrade the chain cannot account for —
                // turned back off, unrecorded (the chain that refused the first record would refuse a second), and refused.
                Ok(()) if failed.get() && on => {
                    broker.withdraw_unrecorded_bypass();
                    (unrecorded_undone("`guard bypass on`", "the guard left in force"), false)
                }
                // Turned OFF it stays off — the safe direction — and says the chain lacks the record.
                Ok(()) if failed.get() => (unrecorded_in_force("`guard bypass off`", "the guard bypass IS off"), false),
                Ok(()) => (Response::Ok, false),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::GuardRequest { node, uses, why } => {
            let Some(subset) = delulu_broker::GuardSubset::parse(&uses) else {
                return (
                    Response::Error {
                        code: "DL0904".to_string(),
                        message: "a guard request `--use` must be `class:pattern` items".to_string(),
                        requires_human: false,
                    },
                    false,
                );
            };
            let node = GrantId::from_trusted(node);
            failed.set(false);
            match broker.guard_request(&node, subset, why) {
                // RW 4.61's rest (D-V2-115): an approval of it would approve something the chain never saw asked.
                Ok((id, _)) if failed.get() => {
                    broker.withdraw_unrecorded_request(&id);
                    (unrecorded_undone("the guard request", "nothing queued — ask again once the chain is free"), false)
                }
                Ok((id, deduped)) => (Response::GuardRequested { id, deduped }, false),
                // A sealed subset is refused DL1413 at request time (F-CUSTODY-1), surfaced through
                // the same `deny_response` path as `guard_approve`'s refusals.
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::GuardPending => {
            let requests = broker.guard_pending().iter().map(guard_request_wire).collect();
            (Response::GuardPendingList { requests }, false)
        }
        ReqBody::GuardApprove { owner, id, ttl_millis, uses, comment } => {
            failed.set(false);
            match broker.guard_approve(owner.as_deref(), &id, ttl_millis, uses, comment) {
                // RW 4.61's rest (D-V2-115): a permit lifts a gate — a downgrade the chain cannot account for.
                Ok(Some(permit_id)) if failed.get() => {
                    broker.withdraw_unrecorded_approval(&id, &permit_id);
                    let what = format!("the approval of `{}`", delulu_diag::terminal_line(&id));
                    (unrecorded_undone(&what, "no permit minted — the request is pending again"), false)
                }
                Ok(Some(permit_id)) => (Response::GuardApproved { permit_id }, false),
                Ok(None) => (
                    Response::Error {
                        code: "DL0904".to_string(),
                        message: format!("no such pending guard request `{id}`"),
                        requires_human: false,
                    },
                    false,
                ),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::GuardDeny { owner, id, comment } => {
            failed.set(false);
            match broker.guard_deny(owner.as_deref(), &id, comment) {
                // RW 4.61's rest (D-V2-115): a denial is the safe direction — in force, and said.
                Ok(true) if failed.get() => {
                    let what = format!("the denial of `{}`", delulu_diag::terminal_line(&id));
                    (unrecorded_in_force(&what, "the request IS denied"), false)
                }
                Ok(true) => (Response::Ok, false),
                Ok(false) => (
                    Response::Error {
                        code: "DL0904".to_string(),
                        message: format!("no such pending guard request `{id}`"),
                        requires_human: false,
                    },
                    false,
                ),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::GuardPermits => {
            let permits = broker.guard_permits().iter().map(guard_permit_wire).collect();
            (Response::GuardPermitList { permits }, false)
        }
        // P9-03 step 3 (D-V2-125): a proposal is filed, approved as a delegation under the approver's node, or rejected.
        ReqBody::Propose { node, asks, program, call, at, code } => {
            let node = GrantId::from_trusted(node);
            let claim = delulu_broker::Claim { program, call, at, code };
            failed.set(false);
            match broker.propose(&node, spec_to_authority(&asks), claim) {
                // RW 4.61's rule: an approval of it would approve something the chain never saw asked.
                Ok((id, _)) if failed.get() => {
                    broker.withdraw_unrecorded_proposal(&id);
                    (unrecorded_undone("the proposal", "nothing filed — propose again once the chain is free"), false)
                }
                Ok((id, deduped)) => (Response::Proposed { id, deduped }, false),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::Proposals => {
            let proposals = broker.proposals().iter().map(|p| proposal_wire(broker, p)).collect();
            (Response::ProposalList { proposals }, false)
        }
        ReqBody::ProposalApprove { id, under, owner, ttl_millis } => {
            let under = GrantId::from_trusted(under);
            failed.set(false);
            match broker.approve_proposal(&id, &under, owner.as_deref(), ttl_millis) {
                // RW 4.61's rule: a node the chain did not see approved is withdrawn, and the proposal is pending again.
                Ok(Some((node, _))) if failed.get() => {
                    broker.withdraw_unrecorded_proposal_approval(&id, &node);
                    let what = format!("the approval of `{}`", delulu_diag::terminal_line(&id));
                    (unrecorded_undone(&what, "no node minted — the proposal is pending again"), false)
                }
                Ok(Some((node, token))) => (Response::Delegated { node: node.to_string(), token: token.into_string() }, false),
                Ok(None) => (
                    Response::Error {
                        code: "DL0904".to_string(),
                        message: format!("no such pending proposal `{}`", delulu_diag::terminal_line(&id)),
                        requires_human: false,
                    },
                    false,
                ),
                Err(d) => (deny_response(&d), false),
            }
        }
        ReqBody::ProposalReject { id, reason } => {
            failed.set(false);
            if !broker.reject_proposal(&id, &reason) {
                return (
                    Response::Error {
                        code: "DL0904".to_string(),
                        message: format!("no such pending proposal `{}`", delulu_diag::terminal_line(&id)),
                        requires_human: false,
                    },
                    false,
                );
            }
            // A rejection is the safe direction — in force, and said.
            if failed.get() {
                let what = format!("the rejection of `{}`", delulu_diag::terminal_line(&id));
                return (unrecorded_in_force(&what, "the proposal IS rejected"), false);
            }
            (Response::Ok, false)
        }
        ReqBody::GuardPermitRevoke { owner, id } => {
            failed.set(false);
            match broker.guard_permit_revoke(owner.as_deref(), &id) {
                Ok(true) if failed.get() => {
                    let what = format!("the revocation of permit `{}`", delulu_diag::terminal_line(&id));
                    (unrecorded_in_force(&what, "the permit IS revoked"), false)
                }
                Ok(true) => (Response::Ok, false),
                Ok(false) => (
                    Response::Error {
                        code: "DL0904".to_string(),
                        message: format!("no such permit `{id}`"),
                        requires_human: false,
                    },
                    false,
                ),
                Err(d) => (deny_response(&d), false),
            }
        }
    }
}

/// A guard policy edit made (RW 4.61's rest, D-V2-115): recorded, it is persisted and answered `Ok`. Its record lost, an
/// edit that LOOSENS the guard is undone — in memory, and never persisted — and refused; one that tightens it or changes
/// nothing stays, is persisted, and says the chain lacks its record.
fn guard_policy_edited(
    broker: &mut Broker,
    failed: &Rc<Cell<bool>>,
    state_dir: &Path,
    before: delulu_broker::GuardPolicy,
    what: &str,
) -> Response {
    let after = broker.guard_policy_snapshot();
    if !failed.get() {
        persist_guard_policy(state_dir, &after);
        return Response::Ok;
    }
    if before.loosened_by(&after) {
        broker.withdraw_unrecorded_policy_edit(before);
        return unrecorded_undone(what, "the guard left as it was");
    }
    let state = if before == after { "the policy is unchanged" } else { "the rule IS in force" };
    persist_guard_policy(state_dir, &after);
    unrecorded_in_force(what, state)
}

// ----- the guard owner-code / bypass handoff (parent → detached child, never on disk) ------------

/// The internal env channel by which a detached parent hands the print-once owner code to the child
/// (in the child's ENVIRONMENT — memory, never disk). The parent prints it to the user's terminal;
/// the child's serve does NOT reprint it (so `<state>/broker.log` never contains it — criterion 9).
const OWNER_ENV: &str = "DELULU_BROKER_OWNER_CODE_INTERNAL";

// ----- the daemon's own words: never a reason to stop serving (FABLE-038) ------------------------

/// How long one line may hold the thread that says it. A file, a terminal and a pipe that is being read take a line in
/// microseconds, and the thread waits for exactly that — so the log is in order and complete before the next step,
/// as it always was. A reader that has stopped reading costs one such wait, once; after it the daemon does not wait.
const LOG_WAIT: std::time::Duration = std::time::Duration::from_millis(50);
/// Lines kept for a reader that has fallen behind; past this they are counted and dropped, never waited for.
const LOG_KEPT: usize = 256;

/// The daemon's standard error, written by a thread of its own.
///
/// FABLE-038 (2026-11-14): every line the daemon said was a blocking `eprintln!` on the thread that said it — the
/// serve loop, the accept loop, a reader. A foreground daemon whose standard error is a pipe nobody reads (a
/// supervisor, an agent's harness, a script that starts the broker and ignores its output) therefore stopped for good
/// the moment the pipe filled: on Windows after 4 KB, about 19 of the lines it writes when it is busy. Witnessed with
/// 64 runs at once: 3 of 64 and 31 of 64 succeeded, `broker status` got no answer, `broker stop` hung, and every
/// client failed closed with DL1401 after 15 s — an e-stop's revocation among the requests it would never read. With
/// the same daemon's standard error in a file: 64 of 64, twice. Being busy is exactly when it writes most, so the
/// load itself pulled the trigger.
///
/// Now a line is handed to one writer thread and waited for at most [`LOG_WAIT`]. When the writer does not finish in
/// that time the log is *behind*: lines queue up to [`LOG_KEPT`] and are then counted and dropped, and no thread
/// waits for them. When the reader returns, the writer says how many lines were lost and carries on. Custody never
/// depended on this log — every decision is in the audit chain, whose append is the fail-stop (invariant 26) — so a
/// lost line loses a diagnostic, never a record.
struct DaemonLog {
    lines: std::sync::mpsc::SyncSender<(u64, String)>,
    /// The sequence of the last line handed over; held while handing one over, so the queue is in sequence order.
    handed: std::sync::Mutex<u64>,
    /// The sequence of the last line the writer finished.
    written: std::sync::Mutex<u64>,
    wrote: std::sync::Condvar,
    behind: std::sync::atomic::AtomicBool,
    dropped: std::sync::atomic::AtomicU64,
    /// No writer thread could be started: every line is printed by the thread that says it, as before.
    direct: std::sync::atomic::AtomicBool,
}

static DAEMON_LOG: std::sync::OnceLock<DaemonLog> = std::sync::OnceLock::new();

/// Start the writer. Called once, by the daemon ([`serve`]); every other process that runs code in this file — the
/// `broker` commands, a unit test driving [`serve_inner`] — has no writer, and [`log_line`] prints directly.
fn install_daemon_log() {
    use std::sync::atomic::Ordering::SeqCst;
    let (lines, queue) = std::sync::mpsc::sync_channel::<(u64, String)>(LOG_KEPT);
    let log = DaemonLog {
        lines,
        handed: std::sync::Mutex::new(0),
        written: std::sync::Mutex::new(0),
        wrote: std::sync::Condvar::new(),
        behind: std::sync::atomic::AtomicBool::new(false),
        dropped: std::sync::atomic::AtomicU64::new(0),
        direct: std::sync::atomic::AtomicBool::new(false),
    };
    if DAEMON_LOG.set(log).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new().name("delulu-broker-log".into()).spawn(move || {
        let Some(log) = DAEMON_LOG.get() else { return };
        for (seq, line) in queue {
            let lost = log.dropped.swap(0, SeqCst);
            if lost > 0 {
                eprintln!(
                    "delulu broker: {lost} line(s) of this log were dropped — standard error was not being read, and the \
                     broker does not stop serving to wait for it (the audit chain is complete; `delulu audit verify`)"
                );
            }
            eprintln!("{line}");
            *log.written.lock().unwrap_or_else(|e| e.into_inner()) = seq;
            log.behind.store(false, SeqCst);
            log.wrote.notify_all();
        }
    });
    // No writer thread: say so the old way, once, and let every later line print directly — never silently nowhere.
    if spawned.is_err() {
        eprintln!("delulu broker: could not start the log writer; lines are written by the thread that says them");
        if let Some(log) = DAEMON_LOG.get() {
            log.direct.store(true, SeqCst);
        }
    }
}

/// Say one line on the daemon's standard error without ever stopping for it ([`DaemonLog`]).
pub(crate) fn log_line(line: String) {
    use std::sync::atomic::Ordering::SeqCst;
    let Some(log) = DAEMON_LOG.get().filter(|l| !l.direct.load(SeqCst)) else {
        eprintln!("{line}");
        return;
    };
    let seq = {
        let mut handed = log.handed.lock().unwrap_or_else(|e| e.into_inner());
        match log.lines.try_send((*handed + 1, line)) {
            Ok(()) => {
                *handed += 1;
                *handed
            }
            // The queue is full (the reader is far behind) or the writer is gone: counted, never waited for.
            Err(_) => {
                log.dropped.fetch_add(1, SeqCst);
                return;
            }
        }
    };
    if log.behind.load(SeqCst) {
        return;
    }
    let written = log.written.lock().unwrap_or_else(|e| e.into_inner());
    let (_written, waited) = log.wrote.wait_timeout_while(written, LOG_WAIT, |w| *w < seq).unwrap_or_else(|e| e.into_inner());
    if waited.timed_out() {
        log.behind.store(true, SeqCst);
    }
}

// ----- the serve loop ----------------------------------------------------------------------------

/// Run the broker daemon serve loop. Resolves the guard owner code (inherited from a detached parent
/// via [`OWNER_ENV`], or generated + printed here for a foreground/direct start), then serves.
pub fn serve(state_dir: &Path, bypass: bool) -> io::Result<()> {
    // FABLE-038: from here on the daemon's lines never hold a thread that serves.
    install_daemon_log();
    let (owner, print_owner) = match std::env::var(OWNER_ENV) {
        Ok(c) => (c, false), // the parent already minted + printed it (detached child)
        Err(_) => (delulu_broker::generate_owner_code(), true),
    };
    serve_inner(state_dir, owner, print_owner, bypass)
}

/// A whole request as a reader thread hands it to the serve loop: its connection, the request, and the instant it
/// arrived — by the wall clock, for `broker.log`, and by the hearing clock, which every dead-man is judged by.
type Whole = (Connection, Request, std::time::Instant, std::time::Instant);

/// The serve loop with an explicit owner code (so tests can drive a KNOWN code without racing on a
/// process-global env var). Owns the single `Broker` for this OS user. Blocking, single-connection.
pub(crate) fn serve_inner(state_dir: &Path, owner_code: String, print_owner: bool, bypass: bool) -> io::Result<()> {
    std::fs::create_dir_all(state_dir)?;
    // P21: refuse to start if the state directory's filesystem cannot enforce owner-only permissions —
    // broker.key, secrets.json and the audit log would otherwise be readable by other local users.
    // Probed BEFORE broker.key is written, so nothing leaks. No override: a custody daemon must not run
    // with world-readable secrets, and the filesystems this catches (9p/DrvFs) cannot bind the socket
    // anyway — fix the mount, not the daemon.
    if let Some(msg) =
        crate::signing::perms_unenforced_refusal(state_dir, "refusing to start: the broker state directory", false, "")
    {
        return Err(io::Error::other(msg));
    }
    let key = load_or_create_key(key_path(state_dir)).map_err(|e| io::Error::other(format!("broker key: {e}")))?;
    let log = AuditLog::open(audit_dir(state_dir)).map_err(|e| io::Error::other(format!("audit log: {e}")))?;
    let failed = Rc::new(Cell::new(false));
    let sink = TrackingSink::new(log, Rc::clone(&failed));
    let audit_lock = sink.held();
    let secrets = SecretStore::load(secrets_path(state_dir));
    // The Guard (Stage 5 chunk 6): load the persisted policy (fail closed → poisoned if corrupt),
    // and inject the owner code + bypass flag — all daemon-memory only.
    let (policy, poisoned) = load_guard_policy(state_dir);
    let mut broker = Broker::new()
        .with_key(key)
        .with_sink(Box::new(sink))
        .with_guard_policy(policy, poisoned)
        .with_owner_code(owner_code.clone())
        .with_bypass(bypass);
    // DISC-1 strict root-issuance mode: if persisted, a root may enter ONLY by adopting a certificate
    // that verifies against this pinned anchor; unsigned `Issue` (and thus `grants delegate` auto-root
    // and `run --grant` against this daemon) is refused DL1421. Reported at start so the mode — and any
    // silent downgrade from config tampering — is visible.
    let policy = read_root_policy(state_dir);
    let (strict, root_policy_poisoned) = (policy.anchor.clone(), policy.poisoned);
    if let Some(anchor) = &strict {
        broker.require_anchored_roots(anchor.clone());
    } else if root_policy_poisoned {
        // ROOTPOLICY-1 fail-closed: a policy file we cannot read must not read as "no policy".
        // Pin an anchor that cannot verify anything and poison adoptions, so neither door — unsigned
        // `Issue` nor `Adopt` — can admit a root until an operator repairs or removes the file.
        broker.require_anchored_roots(UNREADABLE_ROOT_POLICY_ANCHOR.to_string());
        broker.poison_adoptions();
    }
    // FABLE-022 (D-V2-237): the holder pin. The key file is read again at every start and must still hold the key the
    // policy was written for, so this broker holds the private half of whom it adopts for. A file gone, unreadable or
    // swapped refuses every adoption (fail closed) rather than dropping the pin.
    let holder_state: Option<Result<String, String>> = policy.holder.as_ref().map(|h| match holder_key_of(&h.file) {
        Ok(now) if now.public.eq_ignore_ascii_case(&h.public) => Ok(now.public),
        Ok(now) => Err(format!(
            "the key file `{}` now holds the key `{}`, not the `{}` this policy was written for",
            h.file.display(),
            now.public,
            h.public
        )),
        Err(e) => Err(e),
    });
    match &holder_state {
        Some(Ok(public)) => broker.require_holder(public.clone()),
        Some(Err(why)) => broker.holder_unavailable(why.clone()),
        None => {}
    }
    // ADOPT-REPLAY-1: reload the revoked-certificate denylist so a revocation made in a PREVIOUS
    // daemon lifetime still refuses re-adoption. The rest of the tree is intentionally ephemeral (a
    // restart fails bearer tokens closed); this denylist is the one exception, because a certificate
    // re-verifies against the anchor on its own and would otherwise walk back in. A corrupt file
    // poisons adoptions (fail closed) rather than silently forgetting revocations.
    // Category-7 detection: write the effective mode into the hash-chained log, so a same-uid
    // downgrade leaves evidence rather than only a banner. See `Broker::record_root_policy_mode`.
    match (&strict, root_policy_poisoned) {
        (Some(a), _) => broker.record_root_policy_mode(
            "strict",
            Some(a),
            holder_state.as_ref().map(|h| h.as_deref().unwrap_or("unavailable")),
        ),
        (None, true) => broker.record_root_policy_mode("unreadable-policy", None, None),
        (None, false) => broker.record_root_policy_mode("legacy", None, None),
    }
    // RW 4.48: the startup record held the chain's append lock; no request holds it yet.
    release_audit_lock(&audit_lock);
    let (revoked_fps, adopt_poisoned) = load_revoked_certs(state_dir);
    let revoked_count = revoked_fps.len();
    broker.restore_revoked_adoption_fps(revoked_fps);
    if adopt_poisoned {
        broker.poison_adoptions();
    }

    let listener = Listener::bind(state_dir)?;
    let pid = std::process::id();
    std::fs::write(pid_path(state_dir), pid.to_string())?;
    blog!("delulu broker: serving on `{}` (pid {pid}, state `{}`)", listener.address(), state_dir.display());
    // The guard digest (mode + rules) goes to broker.log always; the owner code prints ONLY when
    // this process is the one the user is watching (foreground/direct start) — never in the detached
    // child (the parent printed it; broker.log must not contain it — criterion 9).
    blog!("delulu guard: {}", guard_digest(&broker));
    if adopt_poisoned {
        blog!(
            "delulu broker: revoked-certificate memory `{}` is UNREADABLE — adoptions are refused \
             (fail closed) until it is repaired or removed (ADOPT-REPLAY-1).",
            revoked_certs_path(state_dir).display()
        );
    } else if revoked_count > 0 {
        blog!(
            "delulu broker: {revoked_count} revoked certificate fingerprint(s) reloaded — re-adoption \
             of a revoked credential stays refused across this restart (ADOPT-REPLAY-1)."
        );
    }
    // ROOTPOLICY-1: report the effective root-issuance mode on EVERY start, in all three states. The
    // old code printed only in the strict case, while the loader's doc claimed "the banner reports
    // the effective mode, so an unexpected legacy state is visible rather than silent" — but the
    // absence of a line is not a report, least of all in a detached start whose operator reads
    // `broker.log`. A downgrade is exactly the event worth seeing, so it now says so out loud.
    if let Some(anchor) = &strict {
        blog!(
            "delulu broker: STRICT root-issuance mode ON (DISC-1) — roots require an anchored \
             certificate verifying against `{anchor}`; unsigned issuance is refused DL1421. Residual: \
             protect the anchor PRIVATE key and `{}` from same-uid access (category 7).",
            root_policy_path(state_dir).display()
        );
        match &holder_state {
            Some(Ok(public)) => blog!(
                "delulu broker: adoption pinned to the holder `{public}` (FABLE-022, D-V2-237) — a certificate \
                 issued to any other key is refused; the key file is read again at every start."
            ),
            Some(Err(why)) => blog!(
                "delulu broker: the pinned holder key could not be established ({why}) — EVERY adoption is \
                 refused until it is restored (FABLE-022, fail closed)."
            ),
            None => blog!(
                "delulu broker: no holder pinned — a certificate is a bearer credential here: any broker pinned \
                 to this anchor that obtains the file can adopt it (FABLE-022). Pin this broker's holder with \
                 `broker start --require-anchored-roots <anchor> --holder-key <file>`."
            ),
        }
    } else if root_policy_poisoned {
        blog!(
            "delulu broker: root policy `{}` EXISTS but is UNREADABLE — refusing to create root \
             authority by ANY path (unsigned issuance DL1421, adoptions poisoned) until it is \
             repaired or removed. A policy that cannot be read is not a missing policy (ROOTPOLICY-1).",
            root_policy_path(state_dir).display()
        );
    } else {
        blog!(
            "delulu broker: root-issuance mode LEGACY — unsigned `Issue` may create root authority \
             (DISC-1). Turn on the gate with `broker start --require-anchored-roots <anchor-pubkey>`."
        );
    }
    if print_owner {
        blog!("delulu guard owner code (admin verbs need it; printed once, never written to disk): {owner_code}");
    }
    // Enabling bypass ALWAYS prints the banner (addendum §2.6). Foreground: the user's terminal.
    // Detached: this lands in broker.log AND the parent prints it to the terminal (`start_detached`).
    if bypass {
        blog!("{}", delulu_diag::GUARD_BYPASS_BANNER);
    }

    // The serve loop never propagates an error via `?` (transient accept/frame errors `continue`;
    // a `Shutdown` request `break`s), so no IIFE is needed to guarantee the pid-file cleanup below.
    // IPC-1: a client's whole request is owed within this of its connection being accepted. Generous
    // for local IPC (a legit client sends its whole frame immediately after connecting); a client that
    // connects and stalls, or dribbles a partial frame, is dropped so it cannot hang the
    // single-connection serve loop — and thus deny every other custody op, INCLUDING the operator's
    // e-stop revoke — indefinitely. It bounds each read AND the whole frame: until RW 4.32 it bounded
    // only each read, and a client sending one byte every two seconds was never dropped (FRAME-DRIP-1).
    const SERVE_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
    // RW 4.35: and its whole ANSWER is owed to the client within this — a client that asks for a large
    // answer and never reads it (or reads it slowly) held the loop in its reply write. Each write is bounded
    // by `SERVE_WRITE_EACH`, the whole reply by `Within`; a legitimate client reads at once. On Windows the
    // pipe's `WriteFile` and the `FlushFileBuffers` a reply ends with are bounded the same way
    // (`broker_transport`: written only where the buffer has room, flushed only once it has drained).
    const SERVE_WRITE_WITHIN: std::time::Duration = std::time::Duration::from_secs(5);
    const SERVE_WRITE_EACH: std::time::Duration = std::time::Duration::from_secs(1);
    // RW 7.17: an answer that leaves later than this after its request arrived is named in `broker.log` — half the 1 s a
    // device's authority probe waits (DEADMAN-1) before it parks the device. The run's line says `operator-revoke` for a
    // daemon too slow to answer as for a revoke; the log says which answers were late, and whether each waited behind
    // the requests ahead of it or took that long itself.
    const SLOW_ANSWER: std::time::Duration = std::time::Duration::from_millis(500);
    // RW 4.40: connections are accepted, and their requests read, on threads of their own; only WHOLE
    // requests reach the one handler below, which alone touches custody, in the order they arrive whole.
    // Until then the loop read one connection at a time, so N clients that connected and said nothing
    // delayed every client behind them — the e-stop's revoke among them — by about 5·N s (red: six held a
    // `Status` 30.6 s). Each reader still owes its request within `SERVE_READ_TIMEOUT`; at most
    // `MAX_READERS` are reading or waiting to hand a request over at once, and a connection past that is
    // turned away at once, so a flood costs threads it cannot grow without bound.
    const MAX_READERS: usize = 64;
    // RW 4.100 (D-V2-231): a connection turned away at that bound is told so. Its request was never read, so nothing
    // was decided or recorded, and `Response::Busy` says exactly that: its sender asks again (`request_timed`). Until
    // this, such a connection was dropped unanswered, and the run that sent it failed with *"start it with `delulu
    // broker start`"* while the broker was running (FABLE-039: 101 of 128 runs at once succeeded). One thread tells
    // them. It writes the answer at once and waits on nobody: each connection told is kept until its sender has taken
    // the answer — a disconnect discards what is unread on a Windows pipe — or for `SHED_WITHIN`, all of them at once,
    // looked at every `SHED_TICK`. At most `SHED_LINE` are kept and `SHED_LINE` more wait to be told; past that a
    // connection is dropped unanswered, as every one was before. So the flood's bound holds — one more thread and
    // twice `SHED_LINE` connections, whatever arrives — and the thread that accepts neither writes nor logs.
    const SHED_LINE: usize = 64;
    const SHED_WITHIN: std::time::Duration = std::time::Duration::from_millis(250);
    const SHED_TICK: std::time::Duration = std::time::Duration::from_millis(2);
    // What was turned away is said in `broker.log` once a second at most, with its count: one line each was 3,835
    // lines in twelve seconds under 256 runs at once.
    const SHED_SAID_EVERY: std::time::Duration = std::time::Duration::from_secs(1);
    // DEADMAN-BUSY-1 (D-V2-127): each whole request carries the instant it arrived — read on its own thread, which the
    // handler being held on one request does not delay — by the wall clock, for `broker.log`, and by the hearing clock,
    // which every dead-man is judged by: it stands still while the whole daemon was not running (DEADMAN-DEAF-1).
    let clock = HearingClock::start();
    // ESTOP-QUEUE-1 (RW 4.53, routine run 18's red team F4): a REVOCATION — the operator's e-stop, a monitor's quarantine —
    // has a line of its own, which the handler reads before the other. The handler is serial, and a request that records
    // waits up to 5 s for the chain's append lock while another writer holds it, so in one line the e-stop waited out
    // every request ahead of it: behind four on a held chain `grants revoke` answered "did not answer within 15s" and the
    // revocation landed about 25 s after it was pulled. Now it waits for the request being handled, and no other. A
    // revocation only narrows: a request it overtakes is decided against less authority, never more. In `requests`,
    // `None` is a wake — a revocation was handed over while the handler may be waiting on an empty line.
    let (whole, requests) = std::sync::mpsc::sync_channel::<Option<Whole>>(MAX_READERS);
    let (revocation, revocations) = std::sync::mpsc::sync_channel::<Whole>(MAX_READERS);
    let stopping = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    // The readers reading or handing over a request: the loop names how many when a dead-man fires (RW 4.98).
    let reading = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    // RW 4.98 (D-V2-209): the beats read whole and stamped since the loop last judged, for it to count.
    let heard_beats = HeardBeats::default();
    #[cfg(test)]
    let seam_dir = state_dir.to_path_buf();
    // RW 4.100: the one thread that answers the connections turned away at the bound. It ends when the accepting
    // thread does (the line's only sender is there).
    let (shed, shed_line) = std::sync::mpsc::sync_channel::<broker_transport::Connection>(SHED_LINE);
    // The connections dropped unanswered because that line was full, for the same thread to say.
    let unanswered = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    {
        let unanswered = unanswered.clone();
        std::thread::spawn(move || {
            use std::sync::mpsc::RecvTimeoutError;
            let busy = Response::Busy { reading: MAX_READERS as u32 };
            // Told, and not yet seen to have taken it: each with the moment it is left whatever it has taken.
            let mut told: Vec<(broker_transport::Connection, std::time::Instant)> = Vec::new();
            // Turned away since the last line about it.
            let (mut counted, mut said) = (0usize, std::time::Instant::now());
            loop {
                let next = if told.is_empty() && counted == 0 {
                    match shed_line.recv() {
                        Ok(conn) => Some(conn),
                        Err(_) => break,
                    }
                } else if told.len() >= SHED_LINE {
                    std::thread::sleep(SHED_TICK);
                    None
                } else {
                    match shed_line.recv_timeout(SHED_TICK) {
                        Ok(conn) => Some(conn),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                };
                if let Some(mut conn) = next {
                    counted += 1;
                    // Written at once — the answer is smaller than any pipe's or socket's buffer — and not flushed:
                    // a flush would wait for this one sender, and the others with it.
                    if conn.set_write_timeout(Some(SHED_TICK)).is_ok() && send_frame(&mut conn, &busy).is_ok() {
                        told.push((conn, std::time::Instant::now() + SHED_WITHIN));
                    }
                }
                let now = std::time::Instant::now();
                told.retain(|(conn, until)| !conn.reply_taken() && now < *until);
                if counted > 0 && said.elapsed() >= SHED_SAID_EVERY {
                    let dropped = unanswered.swap(0, std::sync::atomic::Ordering::SeqCst);
                    let and_dropped = match dropped {
                        0 => String::new(),
                        n => format!("; {n} more dropped unanswered, with {SHED_LINE} already waiting to be told"),
                    };
                    blog!(
                        "delulu broker: {MAX_READERS} connections already reading: {counted} more turned away unread and \
                         told to ask again{and_dropped}"
                    );
                    (counted, said) = (0, std::time::Instant::now());
                }
            }
        });
    }
    {
        let stopping = stopping.clone();
        let reading = reading.clone();
        let heard_beats = heard_beats.clone();
        let clock = clock.clone();
        std::thread::spawn(move || loop {
            let mut conn = match listener.accept() {
                Ok(c) => c,
                Err(e) => {
                    if stopping.load(std::sync::atomic::Ordering::SeqCst) {
                        return;
                    }
                    // A transient accept error (e.g. a peer that vanished) should not kill the daemon.
                    blog!("delulu broker: accept error (continuing): {e}");
                    continue;
                }
            };
            let accepted = std::time::Instant::now();
            if stopping.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            if reading.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= MAX_READERS {
                reading.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                // RW 4.100: not a byte of it is read here or anywhere, so `Busy` can promise that. Said by the thread
                // that tells it, not here.
                if shed.try_send(conn).is_err() {
                    unanswered.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
                continue;
            }
            let (whole, revocation, reading, clock) = (whole.clone(), revocation.clone(), reading.clone(), clock.clone());
            let heard_beats = heard_beats.clone();
            #[cfg(test)]
            let seam_dir = seam_dir.clone();
            std::thread::spawn(move || {
                let read: Result<Request, String> = (|| {
                    // If a bound cannot be set, drop the connection rather than risk an unbounded read.
                    conn.set_read_timeout(Some(SERVE_READ_TIMEOUT)).map_err(|e| format!("could not bound read: {e}"))?;
                    conn.set_write_timeout(Some(SERVE_WRITE_EACH)).map_err(|e| format!("could not bound write: {e}"))?;
                    // Exactly one request; a malformed, short or slow frame closes this connection
                    // (fail closed) without taking down the daemon.
                    read_frame(&mut delulu_runtime::channel::Within::from_now(&mut conn, SERVE_READ_TIMEOUT))
                        .map_err(|e| dropped_because(&e))
                })();
                match read {
                    // ESTOP-QUEUE-1: into its own line, then a wake for a handler waiting on an empty one. A full line
                    // needs no wake — the handler is not waiting, and reads the revocation before its next request.
                    Ok(req) if req.body.is_revocation() => {
                        let kind = req.body.kind();
                        let stamped = std::time::Instant::now();
                        if revocation.send((conn, req, stamped, clock.now())).is_ok() {
                            let _ = whole.try_send(None);
                        }
                        if let Some(line) = reader_delays(kind, stamped.saturating_duration_since(accepted), stamped.elapsed()) {
                            blog!("{line}");
                        }
                    }
                    // The handler gone (the daemon stopping) drops the connection: the client fails closed.
                    Ok(req) => {
                        let kind = req.body.kind();
                        // RW 4.98 (D-V2-209): a beat read whole is stamped and noted under one lock, the one the loop
                        // judges under, so a beat stamped before a judgment is counted by it however late its hand-over.
                        // Only a beat the handler will act on: one of another protocol version is refused DL1406
                        // and acts on nothing, so it is never noted either (the independent review's finding 2).
                        let (stamped, heard) = match &req.body {
                            ReqBody::Beat { node, key } if req.version == WIRE_VERSION => {
                                note_beat(&heard_beats, node, key, &clock)
                            }
                            _ => (std::time::Instant::now(), clock.now()),
                        };
                        let stamped_request = (conn, req, stamped, heard);
                        // RW 4.98's witness holds a beat here, stamped and not yet handed over. Test builds only.
                        #[cfg(test)]
                        handover_seam::before_hand_over(&seam_dir, &stamped_request.1, stamped_request.2);
                        drop(whole.send(Some(stamped_request)));
                        if let Some(line) = reader_delays(kind, stamped.saturating_duration_since(accepted), stamped.elapsed()) {
                            blog!("{line}");
                        }
                    }
                    Err(why) => blog!("delulu broker: {why} (dropping connection)"),
                }
                // Counted until its request is handed over, not only while it reads: a reader waiting on a busy
                // handler is a thread too, and a flood of whole requests grew one per connection (240 threads
                // for 300 requests behind an answer being written, until this line moved here).
                reading.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            });
        });
    }
    // The receiving ends are never closed while this loop runs: the accept thread holds a sender of each for as long
    // as it lives, so `recv` waits for the next whole request rather than ending.
    // ESTOP-QUEUE-1: the requests already handed over, in the order they were, so that the dead-men are judged as of the
    // earliest of them while a revocation goes first. Bounded as the line is: what does not fit waits in `requests`.
    let mut waiting: std::collections::VecDeque<Whole> = std::collections::VecDeque::new();
    // RW 4.98's timing: each dead-man's last beats as this loop saw them, named in `broker.log` when it fires, on one time
    // line — milliseconds since the daemon began serving, a moment named on the wall clock too (RW 7.25).
    let mut beat_times = BeatTimes::default();
    let serving = Moment::now();
    loop {
        // P8-04 step 5 (D-V2-106): wait for the next whole request — or, while a dead-man is armed, no longer
        // than its deadline. Dead-men are fired BEFORE the next request is handled, whichever woke the loop, so
        // a stream of requests cannot hold one off and a beat that arrives after its deadline rescues nothing. The deadline
        // is on the hearing clock, which listens only while one is armed (DEADMAN-DEAF-1).
        let deadline = broker.next_deadman_deadline();
        clock.listen(deadline.is_some());
        let urgent = revocations.try_recv().ok();
        while waiting.len() < MAX_READERS {
            match requests.try_recv() {
                Ok(Some(w)) => waiting.push_back(w),
                Ok(None) => {}
                Err(_) => break,
            }
        }
        if urgent.is_none() && waiting.is_empty() {
            let next = match deadline {
                None => requests.recv().map_err(|_| std::sync::mpsc::RecvTimeoutError::Disconnected),
                Some(at) => requests.recv_timeout(at.saturating_duration_since(clock.now())),
            };
            match next {
                Ok(Some(w)) => waiting.push_back(w),
                // A wake: a revocation was handed over — read first, at the top of the loop.
                Ok(None) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let taken = std::time::Instant::now();
        // DEADMAN-BUSY-1 (D-V2-127): as of the EARLIEST arrival still waiting — a beat queued behind a request the daemon
        // was held on arrived in time, and is handled after this; on a wake with nothing waiting, as of now. ESTOP-QUEUE-1:
        // not as of a revocation's own arrival when it goes first, or a beat that arrived in time and waits behind it would
        // lose its dead-man to the e-stop's place in the line. An unbeaten dead-man still fires at the first request that
        // arrived after its deadline, so a stream of requests cannot hold one off. All on the hearing clock: a daemon woken
        // from a stop judges nothing by the time it was stopped (DEADMAN-DEAF-1).
        // RW 4.98 (D-V2-209): the judgment's time is fixed under the lock readers note beats under, and the beats noted
        // by then are counted before it: one stamped earlier is counted however late its hand-over, and one stamped
        // later was stamped at or after `as_of`, so it is late to this judgment by its own stamp. Each counts only if
        // its key proves it and it arrived in time (`Broker::deadman_heard`).
        let (as_of, heard) = {
            let mut noted = heard_beats.0.lock().unwrap_or_else(|p| p.into_inner());
            let as_of = urgent.iter().chain(waiting.iter()).map(|(_, _, _, heard)| *heard).min().unwrap_or_else(|| clock.now());
            (as_of, std::mem::take(&mut *noted))
        };
        for (node, key, at) in heard {
            broker.deadman_heard(&GrantId::from_trusted(node), &key, at);
        }
        for node in fire_deadmen(&mut broker, state_dir, &audit_lock, &failed, as_of) {
            let handed_over = waiting.len() + usize::from(urgent.is_some());
            let readers = reading.load(std::sync::atomic::Ordering::SeqCst);
            blog!("{}", beat_times.judged(&node, serving, taken, handed_over, readers));
        }
        let Some((mut conn, req, arrived, heard)) = urgent.or_else(|| waiting.pop_front()) else { continue };
        let kind = req.body.kind();
        let beat_of = match &req.body {
            ReqBody::Beat { node, .. } => Some(node.clone()),
            ReqBody::DisarmDeadman { node, .. } | ReqBody::ArmDeadman { node, .. } => {
                beat_times.forget(node);
                None
            }
            _ => None,
        };
        let (resp, stop) = handle(&mut broker, &secrets, &failed, pid, state_dir, req, heard, &clock);
        let handled = std::time::Instant::now();
        // A beat's outcome, for its timing below, once its answer has been written.
        let beat_outcome = beat_of.map(|node| {
            let (refused, fired_it) = match &resp {
                Response::Ok => (None, false),
                Response::Error { code, message, .. } => (Some(code.clone()), message.contains("fired: no beat within")),
                other => (Some(format!("{other:?}")), false),
            };
            (node, refused, fired_it)
        });
        // RW 4.48: the request's seqs are written; the chain is free BEFORE the reply goes out, so a client
        // that reads its answer slowly never holds another writer's record.
        release_audit_lock(&audit_lock);
        // A test may hold a beat's answer here, so that a write timed before the write shows. Test builds only.
        #[cfg(test)]
        answer_seam::before_write(state_dir, kind);
        let written = write_frame(&mut delulu_runtime::channel::Within::from_now(&mut conn, SERVE_WRITE_WITHIN), &resp);
        if let Err(e) = &written {
            match e.get_ref().and_then(|i| i.downcast_ref::<crate::broker_ipc::FrameTooLarge>()) {
                // RW 4.69: nothing of the answer was written. Say so — a dropped connection reads as a broker that is not
                // there, and a monitor that hears that stops watching and lets its dead-man revoke everything it watched.
                Some(big) => {
                    let refusal = Response::Error {
                        code: "DL1401".to_string(),
                        message: format!(
                            "the broker's answer to this request is {} bytes, larger than one protocol frame ({} bytes), and was not sent",
                            big.len,
                            crate::broker_ipc::MAX_FRAME
                        ),
                        requires_human: false,
                    };
                    if let Err(e) =
                        write_frame(&mut delulu_runtime::channel::Within::from_now(&mut conn, SERVE_WRITE_WITHIN), &refusal)
                    {
                        blog!("delulu broker: response write failed (dropping connection): {e}");
                    }
                }
                None => blog!("delulu broker: response write failed (dropping connection): {e}"),
            }
        }
        drop(conn);
        // RW 4.98's timing, kept only for a node whose dead-man is armed, or that this beat fired (the independent review's
        // finding 1): a beat naming any other node leaves nothing behind. Its answer's writing is timed apart from its
        // handling, and a reply that failed says so (finding 3).
        if let Some((node, refused, fired_it)) = beat_outcome {
            let id = GrantId::from_trusted(node.clone());
            if fired_it || broker.deadman_armed(&id) {
                let written = match &written {
                    Ok(()) => Ok(std::time::Instant::now()),
                    Err(e) => Err(e.to_string()),
                };
                let beat = BeatTime { stamped: arrived, taken, handled, written, refused };
                beat_times.record(&node, beat, |kept| broker.deadman_armed(&GrantId::from_trusted(kept.to_string())));
                #[cfg(test)]
                beat_times_seam::observe(state_dir, &beat_times);
                // A beat that came after its deadline fired the dead-man itself: name the beats before it as well.
                if fired_it {
                    let readers = reading.load(std::sync::atomic::Ordering::SeqCst);
                    blog!("{}", beat_times.judged(&node, serving, taken, waiting.len(), readers));
                }
            }
        }
        // An answer that was not written already has its line above.
        let late = arrived.elapsed();
        if written.is_ok() && late >= SLOW_ANSWER {
            blog!(
                "delulu broker: a {kind} request was answered {} ms after it arrived: {} ms waiting for the requests ahead of \
                 it, {} ms handling and answering it (a device's authority probe waits 1000 ms)",
                late.as_millis(),
                taken.saturating_duration_since(arrived).as_millis(),
                taken.elapsed().as_millis()
            );
        }
        if stop {
            break;
        }
    }
    // Wake the accept thread so it ends rather than serving a daemon that has stopped: it sees the flag on
    // the next connection, this one.
    stopping.store(true, std::sync::atomic::Ordering::SeqCst);
    drop(waiting);
    drop(requests);
    drop(revocations);
    let _ = broker_transport::connect(state_dir);

    let _ = std::fs::remove_file(pid_path(state_dir));
    Ok(())
}

/// ESTOP-QUEUE-1: a broker that accepted a request and did not answer it in time is RUNNING — busy, or stuck — and is said
/// so, never "not running": an operator told that starts a second broker, or believes there is nothing left to stop.
/// `absent` is what the command says when no broker answered at all. RW 4.100: one that turned the request away at
/// its bound, or took the connection and closed it without an answer, was there too.
fn not_answered(state_dir: &Path, e: &io::Error, absent: String) -> String {
    let detail = crate::cli::broker_unreachable_detail(e);
    if !crate::cli::broker_was_there(&detail) {
        return absent;
    }
    format!(
        "broker did not answer (state `{}`): {detail} — {}",
        state_dir.display(),
        crate::cli::broker_unreachable_advice(&detail)
    )
}

/// Why a connection's request was not taken, in the broker log's words (RW 4.39): one class of drop had been
/// logged three ways — the frame deadline's words, the OS's "Resource temporarily unavailable (os error 11)"
/// and the standard library's "failed to fill whole buffer". What a client sent is quoted escaped and bounded:
/// the log is read by a person.
fn dropped_because(e: &io::Error) -> String {
    use delulu_runtime::channel::{shown, FrameTooSlow};
    if FrameTooSlow::is(e) {
        let within = e.get_ref().and_then(|x| x.downcast_ref::<FrameTooSlow>()).map(|f| f.within);
        return match within {
            Some(w) => format!("the client did not send its whole request within {} s", w.as_secs_f64()),
            None => "the client did not send its whole request within the frame deadline".to_string(),
        };
    }
    match e.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => {
            "the client sent nothing for a read deadline, its request not whole".to_string()
        }
        io::ErrorKind::UnexpectedEof => "the client closed the connection before its request was whole".to_string(),
        io::ErrorKind::InvalidData => {
            format!("what the client sent was not a request this broker reads ({})", shown(&e.to_string(), 200))
        }
        _ => format!("the client's connection failed ({})", shown(&e.to_string(), 200)),
    }
}

// ----- the `delulu broker` subcommands -----------------------------------------------------------

/// How long [`request`] waits for the daemon's whole answer. Invariant 27 asks that an unreachable
/// broker fail every effectful op "fast (bounded, never a hang)"; a broker that accepted the connection
/// and never answered was waited for without end — every daemon-mode custody op and every operator
/// command, the e-stop's revoke among them. Generous: the daemon answers in milliseconds. A request waits for
/// every request handed over ahead of it — up to 5 s each while another writer holds the audit chain — and a
/// revocation for the one being handled alone, its own line read first (ESTOP-QUEUE-1).
pub const REQUEST_DEADLINE: std::time::Duration = std::time::Duration::from_secs(15);

/// One quick request/response round-trip to a running daemon (each op is its own short connection,
/// so a `run` in progress and a concurrent `revoke` interleave at request granularity). Bounded by
/// [`REQUEST_DEADLINE`]: a daemon that does not answer is an error in words, never a hang.
pub fn request(state_dir: &Path, body: ReqBody) -> io::Result<Response> {
    request_timed(state_dir, body, REQUEST_DEADLINE)
}

/// RW 4.70: the whole tree, read page by page (`ListPage`) and answered as one `Listed` — or the first answer that is not a
/// page (a refusal), or the transport's error. Each page is its own request, so a tree past one frame is listed whole and the
/// daemon serves other requests between pages; a paged listing is not a snapshot (the tree may change between pages).
pub fn list_all(state_dir: &Path) -> io::Result<Response> {
    let mut all: Vec<NodeInfo> = Vec::new();
    let mut after: Option<String> = None;
    loop {
        match request(state_dir, ReqBody::ListPage { after: after.clone() })? {
            Response::ListedPage { nodes, next } => {
                all.extend(nodes);
                match next {
                    // A page's `next` is past the `after` it answered, or the daemon is not paging.
                    Some(n) if after.as_deref().is_none_or(|a| n.as_str() > a) => after = Some(n),
                    Some(n) => {
                        return Ok(Response::Error {
                            code: "DL1401".to_string(),
                            message: format!("the broker's listing did not advance past `{n}`"),
                            requires_human: false,
                        })
                    }
                    None => return Ok(Response::Listed { nodes: all }),
                }
            }
            other => return Ok(other),
        }
    }
}

/// [`request`] with the caller's own bound on the whole answer, so a hung or slow broker cannot block the
/// caller (DEADMAN-1). Used with 1 s by the device dead-man watchdog's authority probe: a broker that does not answer
/// within `read_timeout` surfaces as `Err`, which the probe maps to `AuthorityState::Dead` → the device
/// PARKS (fail closed). Without this the probe's `read_frame` blocks forever on Unix against a broker
/// that accepted the connection but never replied (e.g. one hung by IPC-1), stalling the watchdog and
/// disabling the heartbeat dead-man for every device — a safety fail-open. On Windows the connect
/// already bounded this; the timeout makes both platforms fail closed at the same bound.
pub fn request_timed(state_dir: &Path, body: ReqBody, read_timeout: std::time::Duration) -> io::Result<Response> {
    request_counting(state_dir, body, read_timeout).map(|(resp, _)| resp)
}

/// RW 4.100: how long a client waits before it asks again. The `n`th wait doubles from `BUSY_FIRST` up to
/// `BUSY_MOST`; half of it is fixed and half drawn at random (`random`), so the requests a full daemon turned away
/// together do not all come back together and be turned away together again.
const BUSY_FIRST: std::time::Duration = std::time::Duration::from_millis(16);
const BUSY_MOST: std::time::Duration = std::time::Duration::from_millis(400);

fn busy_wait(n: u32, random: u64) -> std::time::Duration {
    let whole = BUSY_FIRST.saturating_mul(1 << n.saturating_sub(1).min(16)).min(BUSY_MOST);
    let half = whole / 2;
    half + std::time::Duration::from_nanos(random % (half.as_nanos() as u64 + 1))
}

/// Whether a request turned away for the `n`th time, `elapsed` into an exchange the caller bounded at `bound`, is
/// asked again — and after how long. `None` once the wait would end at or past the bound: the caller's bound is on the
/// whole exchange, every asking-again included, so a device's authority probe still fails closed inside its second.
fn ask_again_after(n: u32, elapsed: std::time::Duration, bound: std::time::Duration, random: u64) -> Option<std::time::Duration> {
    let wait = busy_wait(n, random);
    (elapsed + wait < bound).then_some(wait)
}

/// How long a client whose request could not be written still listens for what the daemon said before it closed
/// (RW 4.100): a daemon that turned the connection away wrote its `Busy` before closing, so it is there or it is not.
/// Also the least an attempt is given for its answer, however little of the caller's bound a slow connect left.
const BUSY_HEARD_WITHIN: std::time::Duration = std::time::Duration::from_millis(100);

/// [`request_timed`], and how many times the daemon turned the request away unread before answering it.
///
/// **RW 4.100 (D-V2-231): a request the daemon did not read is asked again.** The daemon reads at most 64 connections
/// at once and, past that, answers `Busy` without reading a byte (`serve_inner`). `Busy` therefore promises that
/// nothing was decided and nothing recorded, and the request is sent again — any request, an `Issue` or a `Revoke`
/// as well as a `Status` — after a wait that grows and is partly random. Three things count as turned away:
/// - the daemon answered `Busy`;
/// - the daemon closed the connection **before the request could be sent**, and left no word. No whole request
///   reached it, and it acts on nothing less than a whole one;
/// - the connection could not be given its read deadline, which is asked for **before anything is sent** (on macOS:
///   the daemon had already closed it). Nothing was sent, and nothing is read without a bound.
///
/// A connection that closes with no answer **after** the request was sent is NOT asked again: the daemon may have
/// read it and acted on it, and the error says the outcome is not known. A daemon that turns the request away for
/// the caller's whole bound is an error that says it is running and that nothing was done.
fn request_counting(state_dir: &Path, body: ReqBody, read_timeout: std::time::Duration) -> io::Result<(Response, u32)> {
    use std::hash::{BuildHasher, Hasher};
    let request = Request::new(body);
    let began = std::time::Instant::now();
    let mut turned_away = 0u32;
    // The bound the daemon named when it last said `Busy`, for the error's words.
    let mut named: Option<u32> = None;
    // The last connection that could not be given a read deadline before anything was sent on it, and why.
    let mut no_deadline: Option<io::Error> = None;
    let busy = |turned_away: u32, named: Option<u32>, began: std::time::Instant, no_deadline: Option<&io::Error>| {
        let reading = named.map(|r| format!(" ({r} connections already being read)")).unwrap_or_default();
        let unbounded = no_deadline
            .map(|e| format!("; the last connection could not be given a deadline before anything was sent on it ({e})"))
            .unwrap_or_default();
        io::Error::new(
            io::ErrorKind::ResourceBusy,
            format!(
                "the broker is running but busy: it turned this request away unread {turned_away} time(s) in {} \
                 ms{reading}{unbounded}",
                began.elapsed().as_millis()
            ),
        )
    };
    loop {
        // A wait that overran (a machine that did not run this thread) may have used up the bound: nothing is sent late.
        if turned_away > 0 && began.elapsed() >= read_timeout {
            return Err(busy(turned_away, named, began, no_deadline.as_ref()));
        }
        let mut conn = broker_transport::connect(state_dir)?;
        let left = read_timeout.saturating_sub(began.elapsed()).max(BUSY_HEARD_WITHIN);
        // **The read's deadline is set before a byte is sent.** macOS refuses to set one on a socket whose other end
        // has closed (`EINVAL`), and a daemon that has answered has closed it. This function first set it AFTER the
        // send, so on macOS a request the daemon had read, decided and answered came back as *"broker unreachable:
        // Invalid argument"* — a run's own beats among them, and the run revoked for it (CI run 43788300598: five
        // tests red on macOS, none on Linux or Windows, where the call cannot fail that way).
        //
        // A connection that cannot be given a deadline HERE has had nothing sent on it, so nothing was decided: on
        // macOS it is one the daemon closed at its bound before this client reached this line. It is never read
        // without a bound; it is asked again, and the reason is kept for the error if the bound runs out.
        if let Err(e) = conn.set_read_timeout(Some(left)) {
            no_deadline = Some(e);
        } else {
            // Sent without a flush: this client stays to read, and a flush would wait for a daemon that turns the
            // connection away to read what it never reads (`send_frame`).
            let sent = send_frame(&mut conn, &request);
            // A request that could not be sent because the daemon had already closed may have been turned away: what
            // the daemon wrote before closing is read at once or not at all. Any other failure to send is the answer.
            let within = match &sent {
                Ok(()) => left,
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::BrokenPipe
                            | io::ErrorKind::ConnectionReset
                            | io::ErrorKind::ConnectionAborted
                            | io::ErrorKind::NotConnected
                            | io::ErrorKind::UnexpectedEof
                            | io::ErrorKind::WriteZero
                    ) =>
                {
                    // The shorter wait is asked of the socket too, and not insisted on: the other end has closed, so
                    // a read returns at once whatever the socket's own deadline is, and `Within` holds the bound.
                    let _ = conn.set_read_timeout(Some(BUSY_HEARD_WITHIN));
                    BUSY_HEARD_WITHIN
                }
                Err(_) => return Err(sent.unwrap_err()),
            };
            // The WHOLE answer within the bound, not each read of it (the red-team pass on FRAME-DRIP-1, F1):
            // whatever answers on the socket, one byte at a time inside the bound, kept the dead-man's probe
            // waiting — and the arm moving after an e-stop that said "revoked".
            let answer: io::Result<Response> = read_frame(&mut delulu_runtime::channel::Within::from_now(&mut conn, within));
            drop(conn);
            match (sent, answer) {
                (_, Ok(Response::Busy { reading })) => named = Some(reading),
                (Ok(()), Ok(resp)) => return Ok((resp, turned_away)),
                (Ok(()), Err(e)) => {
                    return Err(match e.kind() {
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => io::Error::new(
                            io::ErrorKind::TimedOut,
                            format!("the broker accepted the request but did not answer within {read_timeout:?}"),
                        ),
                        // The request was sent, and the connection then closed with no answer on it. Not asked again:
                        // the daemon may have read the request and acted on it before it went.
                        io::ErrorKind::UnexpectedEof
                        | io::ErrorKind::BrokenPipe
                        | io::ErrorKind::ConnectionReset
                        | io::ErrorKind::ConnectionAborted => {
                            io::Error::new(e.kind(), "the broker accepted the connection and closed it without an answer")
                        }
                        _ => e,
                    });
                }
                // Closed before the request could be sent, and no word left behind: turned away, unread.
                (Err(_), _) => {}
            }
        }
        turned_away += 1;
        let random = std::collections::hash_map::RandomState::new().build_hasher().finish();
        match ask_again_after(turned_away, began.elapsed(), read_timeout, random) {
            Some(wait) => std::thread::sleep(wait),
            None => return Err(busy(turned_away, named, began, no_deadline.as_ref())),
        }
    }
}

fn parse_state_dir(rest: &[String]) -> Option<String> {
    flag_value(rest, "--state-dir")
}

/// `--name value` or `--name=value` from an argv slice.
fn flag_value(args: &[String], name: &str) -> Option<String> {
    let eq = format!("{name}=");
    let mut i = 0;
    while i < args.len() {
        if args[i] == name && i + 1 < args.len() {
            return Some(args[i + 1].clone());
        }
        if let Some(v) = args[i].strip_prefix(&eq) {
            return Some(v.to_string());
        }
        i += 1;
    }
    None
}

/// `broker start --guard-policy <file>`: seed the persisted guard policy from a JSON file. A parse
/// error refuses (exit 2) rather than silently falling back — the principal asked for a specific
/// policy. Written to `<state>/guard.json` before the daemon loads it (Stage 5 chunk 6).
fn seed_guard_policy(state_dir: &Path, file: &str) -> Result<(), i32> {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read --guard-policy `{file}`: {e}");
            return Err(2);
        }
    };
    // GUARD-ALIAS-1: a path rule in the file is stored as the path it resolves to, as `guard policy
    // set` stores it, so the file and the command cannot mean two different things.
    let policy = serde_json::from_str::<serde_json::Value>(&text).ok().map(|mut v| {
        if let Some(rules) = v.get_mut("rules").and_then(|r| r.as_array_mut()) {
            for rule in rules.iter_mut() {
                let class = rule.get("class").and_then(|c| c.as_str()).unwrap_or_default().to_string();
                if let Some(pattern) = rule.get("pattern").and_then(|p| p.as_str()).map(str::to_string) {
                    rule["pattern"] = serde_json::Value::String(crate::cli::guard_pattern_for_broker(&class, &pattern));
                }
            }
        }
        v
    });
    let policy = policy.and_then(|v| delulu_broker::GuardPolicy::from_json(&v));
    match policy {
        Some(p) => {
            if let Err(e) = std::fs::create_dir_all(state_dir) {
                eprintln!("error: cannot create state dir: {e}");
                return Err(2);
            }
            persist_guard_policy(state_dir, &p);
            Ok(())
        }
        None => {
            eprintln!("error: --guard-policy `{file}` is not a valid guard policy JSON");
            Err(2)
        }
    }
}

/// `broker start --require-anchored-roots <anchor-pubkey-hex>`: persist STRICT root-issuance mode
/// (DISC-1) to `<state>/root_policy.json` before the daemon loads it — so it survives the detached
/// re-spawn and a restart. Only the PUBLIC anchor is stored, never a private key. **Honest residual:**
/// this file is same-user-writable, so a same-uid adversary that edits/deletes it, or restarts the
/// daemon without the mode, is not contained by code alone — a deployment property (category 7, see
/// `docs/design/ROOT_ISSUANCE_TRUST_BOUNDARY.md`). The startup banner reports the mode so a downgrade
/// is at least visible. The anchor is not validated here (it is the operator's trust decision); a
/// bogus anchor simply means no chain ever verifies (fail closed).
fn seed_root_policy(state_dir: &Path, anchor: &str, holder: Option<&HolderKey>) -> Result<(), i32> {
    if anchor.trim().is_empty() {
        eprintln!("error: --require-anchored-roots needs an anchor public key (hex)");
        return Err(2);
    }
    if let Err(e) = std::fs::create_dir_all(state_dir) {
        eprintln!("error: cannot create state dir: {e}");
        return Err(2);
    }
    let mut doc = serde_json::json!({ "version": 1, "require_anchored_roots": true, "anchor": anchor });
    if let Some(h) = holder {
        // FABLE-022 (D-V2-237): where the holder key is and what its public half is — never the private half.
        doc["holder"] = serde_json::json!({ "key_file": h.file.to_string_lossy(), "public": h.public });
    }
    // **ROOTPOLICY-1**: written atomically (temp + rename), exactly as the revoked-certificate
    // denylist is. A crash or a full disk part-way through a plain `write` used to be able to leave a
    // truncated file — and a truncated root policy is not a broken feature, it is a SILENTLY WEAKER
    // broker, because an unparsable policy used to read as "legacy: unsigned roots allowed". The file
    // is now always either the old complete policy or the new one.
    let path = root_policy_path(state_dir);
    let tmp = path.with_extension("json.tmp");
    if let Err(e) = std::fs::write(&tmp, format!("{doc}\n")).and_then(|()| std::fs::rename(&tmp, &path)) {
        eprintln!("error: cannot write root policy `{}`: {e}", path.display());
        return Err(2);
    }
    Ok(())
}

/// Load the persisted strict root-issuance anchor. Returns `(anchor, poisoned)`.
///
/// A **missing** file is the legacy default (`(None, false)`): unsigned roots allowed, exactly as
/// before strict mode existed.
///
/// # Campaign finding ROOTPOLICY-1 — why a present-but-unusable file poisons
///
/// This loader used to swallow every error with `.ok()?` and return `None`, which the caller reads
/// as *legacy: unsigned roots allowed*. So an unreadable or truncated `root_policy.json` did not
/// disable a feature — it silently turned the **DISC-1 root-issuance gate off** and started serving.
/// That made it the one persisted security file in this directory that failed OPEN, while its two
/// siblings loaded three lines away both fail CLOSED: a corrupt `guard_policy.json` poisons the
/// Guard, and a corrupt `revoked_certs.json` poisons adoptions (ADOPT-REPLAY-1). Uncertainty must
/// not become authority.
///
/// `seed_root_policy` only ever writes `require_anchored_roots: true` with a non-empty anchor, and
/// the documented way back to legacy is to REMOVE the file. So a file that exists but does not parse
/// into exactly that shape is not a legacy marker — it is a policy we cannot read, and the safe
/// reading of "the operator created this file" is that strict mode was intended. It poisons.
pub(crate) fn load_root_policy(state_dir: &Path) -> (Option<String>, bool) {
    let p = read_root_policy(state_dir);
    (p.anchor, p.poisoned)
}

/// What `<state>/root_policy.json` says, whole: the pinned anchor, the pinned holder (FABLE-022, D-V2-237), and
/// whether the file exists but cannot be read. [`load_root_policy`] is its first and last parts.
pub(crate) struct RootPolicy {
    pub(crate) anchor: Option<String>,
    pub(crate) holder: Option<HolderKey>,
    pub(crate) poisoned: bool,
}

/// The holder named by `broker start --holder-key FILE`, as the policy keeps it: the key file's absolute path and the
/// public half it held when the policy was written. Only the PUBLIC half is ever written down. The file is read again
/// at every start ([`holder_key_of`]), so a broker pinned this way holds the private half of the key every certificate
/// it adopts must name — the binding the audit's option (A) asked for, without making the broker's own token key an
/// identity that `rotate-key` would change.
pub(crate) struct HolderKey {
    pub(crate) file: PathBuf,
    pub(crate) public: String,
}

/// Read a holder key file and derive its public half. Never creates a key: a key made here would pin a holder that no
/// certificate names, and would write a private key the operator never asked for.
pub(crate) fn holder_key_of(file: &Path) -> Result<HolderKey, String> {
    let file = std::path::absolute(file).map_err(|e| format!("cannot resolve `{}`: {e}", file.display()))?;
    let seed = crate::cli::read_ed25519_seed(&file.to_string_lossy())?;
    Ok(HolderKey { public: crate::cert_crypto::public_key_hex(&seed), file })
}

pub(crate) fn read_root_policy(state_dir: &Path) -> RootPolicy {
    let poisoned = || RootPolicy { anchor: None, holder: None, poisoned: true };
    let path = root_policy_path(state_dir);
    let Ok(text) = std::fs::read_to_string(&path) else {
        // Truly absent → legacy. Present but unreadable (permissions, IO error) → cannot tell, so
        // distinguish the two rather than treating both as "no policy".
        return if path.exists() { poisoned() } else { RootPolicy { anchor: None, holder: None, poisoned: false } };
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return poisoned();
    };
    if v.get("require_anchored_roots").and_then(serde_json::Value::as_bool) != Some(true) {
        return poisoned();
    }
    let Some(anchor) = v.get("anchor").and_then(serde_json::Value::as_str).filter(|s| !s.is_empty()) else {
        return poisoned();
    };
    // FABLE-022 (D-V2-237): absent is no pin. Present, it must be whole — a pin that cannot be read is not "no pin",
    // for the same reason the policy itself poisons (ROOTPOLICY-1): uncertainty must not become authority.
    let holder = match v.get("holder") {
        None => None,
        Some(h) => {
            let field = |k: &str| h.get(k).and_then(serde_json::Value::as_str).filter(|s| !s.is_empty());
            match (field("key_file"), field("public")) {
                (Some(f), Some(p)) => Some(HolderKey { file: PathBuf::from(f), public: p.to_string() }),
                _ => return poisoned(),
            }
        }
    };
    RootPolicy { anchor: Some(anchor.to_string()), holder, poisoned: false }
}

/// The anchor pinned when a root policy is unreadable (ROOTPOLICY-1). It is not a key and can never
/// verify a chain — that is the point: `issue_root` refuses `DL1421` and no adoption can match, so
/// **no new root authority can enter** while the policy cannot be read. The daemon deliberately keeps
/// serving so revocation and the operator's e-stop still work; refusing to start would trade a
/// confidentiality fail-open for an availability one, which IPC-1/DEADMAN-1 already taught is its own
/// safety failure.
const UNREADABLE_ROOT_POLICY_ANCHOR: &str = "<unreadable-root-policy>";

/// `delulu broker start|status|stop|rotate-key` (spec §2). `start --foreground` runs the serve loop
/// in this process (tests + the detached child); bare `start` spawns a detached child.
pub fn cmd_broker(rest: &[String]) -> i32 {
    let Some(sub) = rest.first().map(String::as_str) else {
        eprintln!("error: `broker` needs a subcommand: start [--foreground] | status | stop | rotate-key [--state-dir DIR]");
        return 2;
    };
    let args = &rest[1..];
    let state_flag = parse_state_dir(args);
    let Some(state_dir) = resolve_state_dir(state_flag.as_deref()) else {
        eprintln!("error: cannot resolve the broker state directory (no HOME/USERPROFILE) — pass --state-dir DIR");
        return 2;
    };
    let json = args.iter().any(|a| a == "--json");

    match sub {
        "start" => {
            let foreground = args.iter().any(|a| a == "--foreground");
            // The Guard (Stage 5 chunk 6): `--dangerously-bypass-guard` (the name says why) and
            // `--guard-policy <file>` seed the daemon's guard mode at start.
            let bypass = args.iter().any(|a| a == "--dangerously-bypass-guard");
            let guard_policy_file = flag_value(args, "--guard-policy");
            if let Some(file) = &guard_policy_file {
                if let Err(code) = seed_guard_policy(&state_dir, file) {
                    return code;
                }
            }
            // DISC-1: `--require-anchored-roots <anchor>` persists strict root-issuance mode before the
            // daemon (or its detached child) loads it. Sticky once set: a later `broker start` without
            // the flag keeps it, because the persisted file governs. To return to legacy, remove
            // `<state>/root_policy.json` (an owner action — see the residual note on the function).
            // FABLE-022 (D-V2-237): `--holder-key FILE` pins whom this broker adopts for. It is written with the anchor
            // or not at all — a holder pin means something only where roots need an anchored certificate — and the
            // flags of a start write the whole policy, so a start that names the anchor and no holder unpins (and says
            // so in its banner and in the audit log).
            let holder_key = flag_value(args, "--holder-key");
            let anchor = flag_value(args, "--require-anchored-roots");
            if holder_key.is_some() && anchor.is_none() {
                eprintln!(
                    "error: `--holder-key` pins whose certificates this broker adopts, which means something only \
                     beside a pinned anchor: pass it with `--require-anchored-roots <anchor-pubkey>` (FABLE-022)"
                );
                return 2;
            }
            if let Some(anchor) = anchor {
                let holder = match holder_key.as_deref().map(|f| holder_key_of(Path::new(f))).transpose() {
                    Ok(h) => h,
                    Err(e) => {
                        eprintln!("error: --holder-key: {e}");
                        return 2;
                    }
                };
                if let Err(code) = seed_root_policy(&state_dir, &anchor, holder.as_ref()) {
                    return code;
                }
            }
            if foreground {
                match serve(&state_dir, bypass) {
                    Ok(()) => 0,
                    Err(e) => {
                        eprintln!("error: broker serve loop failed: {e}");
                        2
                    }
                }
            } else {
                start_detached(&state_dir, json, bypass)
            }
        }
        "status" => match request(&state_dir, ReqBody::Status) {
            Ok(Response::Status { pid, nodes, epoch }) => {
                if json {
                    crate::cli::note_json_emitted();
                    println!(
                        "{}",
                        serde_json::json!({ "running": true, "pid": pid, "nodes": nodes, "epoch": epoch, "custody": "daemon" })
                    );
                } else {
                    println!("broker running — pid {pid}, {nodes} node(s), epoch {epoch}, custody: daemon");
                }
                0
            }
            Ok(other) => {
                eprintln!("error: unexpected status response: {other:?}");
                2
            }
            Err(e) => {
                if json {
                    crate::cli::note_json_emitted();
                    println!("{}", serde_json::json!({ "running": false }));
                } else {
                    let absent =
                        format!("broker not running (state `{}`) — start it with `delulu broker start`", state_dir.display());
                    println!("{}", not_answered(&state_dir, &e, absent));
                }
                1
            }
        },
        "stop" => {
            // RW 7.19: the daemon's pid, so `stop` returns once it is gone — it answers `Shutdown` before it exits, and on
            // Windows a running daemon holds its working directory, the state directory, against deletion.
            let pid = match request(&state_dir, ReqBody::Status) {
                Ok(Response::Status { pid, .. }) => Some(pid),
                _ => None,
            };
            match request(&state_dir, ReqBody::Shutdown) {
                Ok(_) => {
                    let gone = pid.is_none_or(|p| wait_gone(p, std::time::Duration::from_secs(5)));
                    if !json {
                        match pid {
                            Some(p) if !gone => {
                                eprintln!("ok: broker shutdown requested; the daemon (pid {p}) had not exited within 5s")
                            }
                            _ => eprintln!("ok: broker stopped"),
                        }
                    }
                    0
                }
                Err(e) => {
                    eprintln!("{}", not_answered(&state_dir, &e, "broker not running (nothing to stop)".to_string()));
                    1
                }
            }
        }
        "rotate-key" => match request(&state_dir, ReqBody::RotateKey) {
            Ok(Response::Ok) => {
                if !json {
                    eprintln!("ok: broker key rotated — outstanding lease tokens are now invalid (DL1407)");
                }
                0
            }
            Ok(other) => {
                eprintln!("error: unexpected rotate-key response: {other:?}");
                2
            }
            Err(e) => {
                eprintln!(
                    "{}",
                    not_answered(&state_dir, &e, "broker not running — start it with `delulu broker start`".to_string())
                );
                1
            }
        },
        other => {
            eprintln!("error: unknown broker subcommand `{other}` (start | status | stop | rotate-key)");
            2
        }
    }
}

/// Wait until process `pid` has exited, up to `within`; whether it had.
fn wait_gone(pid: u32, within: std::time::Duration) -> bool {
    let t = std::time::Instant::now();
    loop {
        if process_gone(pid) {
            return true;
        }
        if t.elapsed() >= within {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn process_gone(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else { return true };
    // SAFETY: signal 0 only asks whether the process exists.
    unsafe { libc::kill(pid, 0) != 0 && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) }
}

#[cfg(windows)]
fn process_gone(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: the handle, when there is one, is closed before return; the call writes one u32.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return true;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        // STILL_ACTIVE (259) while it runs; a process that has exited has closed every handle it held, its working
        // directory's among them.
        !(ok != 0 && code == 259)
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn process_gone(_pid: u32) -> bool {
    true
}

/// Spawn a detached child running the serve loop, then wait until it answers `Status`.
fn start_detached(state_dir: &Path, json: bool, bypass: bool) -> i32 {
    // If one is already running, do nothing (idempotent).
    if request(state_dir, ReqBody::Status).is_ok() {
        if !json {
            eprintln!("ok: broker already running (state `{}`)", state_dir.display());
        }
        return 0;
    }
    // Create a missing state directory HERE, not in the daemon: the daemon is spawned WITH it as its
    // working directory, so a missing one failed the spawn itself — "cannot spawn the broker daemon"
    // plus the OS's word for a missing directory — for any fresh DELULU_STATE_DIR, unless
    // `--guard-policy` or `--require-anchored-roots` happened to create it first. The daemon still
    // applies the owner-only mode and the P21 filesystem check at startup, before any secret exists.
    if let Err(e) = std::fs::create_dir_all(state_dir) {
        eprintln!("error: cannot create state dir `{}`: {e}", state_dir.display());
        return 2;
    }
    // Resolved at the edge (Ruling 2). The daemon is spawned with the state dir as its working directory
    // (below), so a RELATIVE state dir handed on as given named a directory inside itself: the daemon
    // served at `st/st` while this process waited at `st`, said "did not come up", and left it running
    // (found by the red-team pass on FRAME-DRIP-1, 2026-09-30). From here on, the absolute path.
    let absolute = match std::path::absolute(state_dir) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: cannot resolve the state dir `{}`: {e}", state_dir.display());
            return 2;
        }
    };
    let state_dir = absolute.as_path();
    // The daemon refuses a socket path the kernel cannot hold, by name — but it is detached and its
    // output goes to `broker.log`, so on the first real Mac (CI, 2026-09-14) that refusal reached the
    // user as a five-second wait and "did not come up". The same check, here, where the user is.
    if let Err(e) = crate::broker_transport::check_state_dir(state_dir) {
        eprintln!("error: {e}");
        return 2;
    }
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("error: cannot locate the delulu executable to spawn the daemon: {e}");
            return 2;
        }
    };
    // Mint the guard owner code HERE (the parent) so it prints to the USER'S terminal below and is
    // handed to the detached child via its environment (memory) — never written to disk, so
    // `<state>/broker.log` cannot leak it (addendum §2.2 / criterion 9).
    let owner_code = delulu_broker::generate_owner_code();
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["broker", "start", "--foreground", "--state-dir"]).arg(state_dir);
    if bypass {
        cmd.arg("--dangerously-bypass-guard");
    }
    cmd.env(OWNER_ENV, &owner_code);
    // Give the long-lived daemon a STABLE working directory (the state dir it owns) rather than
    // inheriting the caller's cwd — a process holds a lock on its working directory on Windows, so
    // inheriting the caller's cwd would prevent that directory from being deleted for as long as the
    // broker runs. The daemon needs no relative paths of its own (programs perform their own file
    // effects in their own process after the broker authorizes).
    cmd.current_dir(state_dir);
    // The detached daemon must NOT inherit our stdin/stdout/stderr. A caller that captures our
    // output — `Command::output()`, a shell pipe, CI — reads the inherited pipe until EOF, and EOF
    // never arrives while the long-lived daemon holds the write handle open: the caller hangs
    // forever. Send the daemon's own diagnostics to `<state>/broker.log`; null on any open failure.
    cmd.stdin(std::process::Stdio::null());
    match std::fs::OpenOptions::new().create(true).append(true).open(state_dir.join("broker.log")) {
        Ok(log) => match log.try_clone() {
            Ok(log2) => {
                cmd.stdout(std::process::Stdio::from(log)).stderr(std::process::Stdio::from(log2));
            }
            Err(_) => {
                cmd.stdout(std::process::Stdio::from(log)).stderr(std::process::Stdio::null());
            }
        },
        Err(_) => {
            cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        }
    }
    detach(&mut cmd);
    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: cannot spawn the broker daemon: {e}");
            return 2;
        }
    };
    // Wait (bounded) for the daemon to come up.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        if request(state_dir, ReqBody::Status).is_ok() {
            // The guard banner — mode + rule digest + the print-once owner code — prints from the
            // PARENT to the user's terminal (never to broker.log, so the code stays off disk).
            let digest = parent_guard_digest(state_dir, bypass);
            if json {
                crate::cli::note_json_emitted();
                println!(
                    "{}",
                    serde_json::json!({
                        "running": true, "pid": child.id(), "custody": "daemon",
                        "guard": digest, "guard_owner_code": owner_code,
                    })
                );
            } else {
                eprintln!("ok: broker started (pid {}, state `{}`)", child.id(), state_dir.display());
                eprintln!("delulu guard: {digest}");
                eprintln!("delulu guard owner code (admin verbs need it; printed once, never written to disk): {owner_code}");
            }
            // Enabling bypass ALWAYS prints the banner to the principal's terminal (addendum §2.6)
            // — in `--json` mode too, on stderr (stdout stays machine-clean, §2.7).
            if bypass {
                eprintln!("{}", delulu_diag::GUARD_BYPASS_BANNER);
            }
            return 0;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    eprintln!("error: broker daemon did not come up within 5s");
    2
}

/// The parent-side guard digest for the start banner (reads the just-seeded policy from disk +
/// the bypass flag it forwarded). Mirrors [`guard_digest`] without a running-broker handle.
fn parent_guard_digest(state_dir: &Path, bypass: bool) -> String {
    if bypass {
        return "BYPASSED (--dangerously-bypass-guard) — guarded uses proceed and are audited".to_string();
    }
    let (policy, poisoned) = load_guard_policy(state_dir);
    let guarded: Vec<String> = policy
        .rules()
        .iter()
        .filter(|r| !matches!(r.tier, delulu_broker::GuardTier::Warn))
        .map(|r| format!("{}:{}", r.class.wire_name(), r.pattern))
        .collect();
    let poisoned = if poisoned { " [policy store unreadable — fail closed]" } else { "" };
    if guarded.is_empty() {
        format!("on — no guarded/sealed classes{poisoned}")
    } else {
        format!("on — guarded/sealed: {}{poisoned}", guarded.join(", "))
    }
}

#[cfg(windows)]
fn detach(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt as _;
    // Mark THIS process's own std handles non-inheritable before the detached child spawns. Rust
    // spawns with `bInheritHandles = TRUE` (it must, to pass the child's redirected stdio), which
    // would otherwise hand the long-lived daemon copies of OUR stdin/stdout/stderr — including the
    // pipe a caller uses to capture our output (`Command::output()`, a shell pipe, CI). The daemon
    // holding that pipe's write-end open means the caller waits for an EOF that never comes and
    // hangs. (The child's OWN stdio is set explicitly to the log file / null in `start_detached`;
    // those handles are passed independently and are unaffected by this.)
    unsafe { clear_std_handle_inheritance() };
    // DETACHED_PROCESS (0x8) | CREATE_NEW_PROCESS_GROUP (0x200): no inherited console, survives the
    // launching shell.
    cmd.creation_flags(0x0000_0008 | 0x0000_0200);
}

/// Clear the `HANDLE_FLAG_INHERIT` bit on this process's std handles so a subsequently-spawned
/// detached child cannot inherit them (see [`detach`]). Best-effort: a NUL/redirected/invalid std
/// handle simply has nothing to clear.
#[cfg(windows)]
pub(crate) unsafe fn clear_std_handle_inheritance() {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        let h = GetStdHandle(id);
        if !h.is_null() && h != INVALID_HANDLE_VALUE {
            SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
        }
    }
}

#[cfg(unix)]
fn detach(_cmd: &mut std::process::Command) {
    // v0.5: the child is a separate process and outlives the parent. Full session detachment
    // (setsid) is a documented post-chunk-3 nicety (no libc dependency pulled in).
}

// ==================================================================================================
// In-process daemon tests: a REAL serve loop on the real transport (pipe/socket), driven from
// another thread of the same process — no spawned process (the one process-spawning test lives in
// tests/broker_cli.rs, playbook 5f). Same-user by construction, so the peer-SID check passes.
// ==================================================================================================
#[cfg(test)]
mod tests {
    use super::*;
    use crate::broker_client::BrokerClientCustody;
    use crate::broker_transport;
    use delulu_broker::Authority;
    use delulu_runtime::{Custody, CustodyDecision};

    /// RW 4.48 (AUDIT-SEQ-1's residual, red team F2): the seq the daemon RESERVED is the seq its record
    /// is written under — even when another writer (a sandboxed run's host) appends in the window between
    /// the daemon's floor and its write. The daemon stamps that seq into a node (`revoked_by_seq`) and an
    /// answer (`audit_seq`) before the record exists; a record renumbered at the lock left both naming
    /// another writer's record (72 parallel runs, 2 wrong references). The other writer is started inside
    /// the window and given 300 ms to land — it lands at once unless the daemon holds the chain.
    #[test]
    fn a_seq_the_daemon_reserved_is_the_seq_its_record_is_written_under() {
        let state = temp_state("seqhold");
        let dir = audit_dir(&state);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock").as_millis() as i64;
        let entry = |seq: u64, action: &str| AuditEntry {
            seq,
            ts: now,
            actor_node: None,
            action: action.to_string(),
            target: None,
            authority: None,
            span: None,
            decision: "allow".to_string(),
        };
        let mut sink = TrackingSink::new(AuditLog::open(&dir).expect("open"), Rc::new(Cell::new(false)));
        sink.append(entry(1, "issue")).expect("a first record");
        let floor = sink.next_seq().expect("the chain's next seq");
        let other_dir = dir.clone();
        let other = std::thread::spawn(move || {
            let mut log = AuditLog::open(&other_dir).expect("the other writer opens the chain");
            log.append(AuditEntry {
                seq: 0,
                ts: now + 1,
                actor_node: None,
                action: "sandbox-launch".to_string(),
                target: None,
                authority: None,
                span: None,
                decision: "allow".to_string(),
            })
            .expect("the other writer appends")
            .seq
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mine = sink.append(entry(floor, "revoke")).expect("the daemon's record").seq;
        drop(sink);
        let theirs = other.join().expect("the other writer");
        assert_eq!(mine, floor, "the daemon's record must carry the seq it reserved (its references name it)");
        assert_eq!(theirs, floor + 1, "the other writer's record follows the daemon's, never takes its seq");
        let verified = delulu_broker::verify(&dir);
        assert!(verified.is_ok(), "the chain verifies: {verified:?}");
    }

    fn temp_state(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("delulu_brokerd_{}_{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Start a real serve loop on its own thread; wait (bounded) until it answers Status.
    fn start_daemon(state: &Path) -> std::thread::JoinHandle<()> {
        let dir = state.to_path_buf();
        let handle = std::thread::spawn(move || {
            // A fixed owner code so guard admin tests over the wire know it (no env-var race across
            // parallel tests). `print_owner=false` keeps the test's stderr quiet.
            let _ = serve_inner(&dir, "gow1_testowner000".to_string(), false, false);
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            if request(state, ReqBody::Status).is_ok() {
                return handle;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("in-process daemon did not come up within 10s");
    }

    fn stop_daemon(state: &Path, handle: std::thread::JoinHandle<()>) {
        let _ = request(state, ReqBody::Shutdown);
        let _ = handle.join();
    }

    /// RW 4.48's other half: the daemon holds the chain only WITHIN a request. Once it serves, and
    /// after a request that wrote a record, another writer (a sandboxed run's host) appends at once —
    /// were the lock kept after the startup record or after a request, every other writer would wait
    /// out its 5 s bound and fail, its record lost.
    #[test]
    fn the_daemon_leaves_the_chain_free_between_requests() {
        let state = temp_state("seqfree");
        let dir = state.clone();
        let handle = std::thread::spawn(move || {
            let _ = serve_inner(&dir, "gow1_testowner000".to_string(), false, false);
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !pid_path(&state).exists() {
            assert!(std::time::Instant::now() < deadline, "the daemon never began serving");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let other_writes = |action: &str| {
            let started = std::time::Instant::now();
            let mut log = AuditLog::open(audit_dir(&state)).expect("another writer opens the chain");
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock");
            log.append(AuditEntry {
                seq: 0,
                ts: now.as_millis() as i64,
                actor_node: None,
                action: action.to_string(),
                target: None,
                authority: None,
                span: None,
                decision: "allow".to_string(),
            })
            .expect("another writer appends");
            started.elapsed()
        };
        let after_start = other_writes("sandbox-launch");
        let resp = request(&state, ReqBody::Issue(spec(&["Write"]))).expect("issue");
        assert!(matches!(resp, Response::Issued { .. }), "{resp:?}");
        let after_request = other_writes("sandbox-death");
        stop_daemon(&state, handle);
        let bound = std::time::Duration::from_secs(2);
        assert!(after_start < bound, "the startup record left the chain locked: another writer waited {after_start:?}");
        assert!(after_request < bound, "a request left the chain locked: another writer waited {after_request:?}");
        delulu_broker::verify(audit_dir(&state)).expect("the chain verifies");
    }

    /// RW 4.51, and the regression its first form caused: when a run ends, its custody revokes the
    /// PLUGIN nodes it minted — and not its DEVICE nodes, which `close_devices` revokes only after the
    /// device broker stops. The first form remembered every node `attenuate` minted, device nodes
    /// included, and revoked them while the device watchdog still ran: `estop_cli`'s control run lost its
    /// arm to an "operator-revoke" nobody made (routine run 16's suite, by timing). This asks the tree.
    #[test]
    fn at_the_end_of_a_run_its_plugin_nodes_are_revoked_and_its_device_nodes_left_to_the_device_close() {
        let state = temp_state("endofrun");
        let handle = start_daemon(&state);
        let mut c = BrokerClientCustody::issue_root(state.clone(), spec(&["Write"]), None).expect("a root");
        let device =
            c.attenuate(Authority::default(), delulu_broker::Holder::new("device", "arm0/elbow", "")).expect("a device node");
        let plugin = c.attenuate(Authority::default(), delulu_broker::Holder::new("plugin", "shout", "")).expect("a plugin node");
        c.end_of_run();
        let state_of = |node: &GrantId| match request(&state, ReqBody::NodeState { node: node.as_str().to_string() }) {
            Ok(Response::NodeState { state, .. }) => state,
            other => panic!("node state: {other:?}"),
        };
        let (device_state, plugin_state) = (state_of(&device), state_of(&plugin));
        stop_daemon(&state, handle);
        assert_eq!(plugin_state, "revoked", "the run's plugin node ends with the run");
        assert_eq!(device_state, "live", "a device node is the device close's to revoke, after its watchdog stops");
    }

    /// LEASE-FOREIGN-1 (D-V2-257): a use that is no `Op` of the broker's asks that its node is live, within one epoch interval of a
    /// revocation, and under a lease that it holds the effect. An actor's client of the same node answers as its run's does.
    #[test]
    fn a_use_the_broker_has_no_op_for_ends_with_its_node() {
        use delulu_check::Effect;
        use delulu_runtime::CustodyDecision;
        let state = temp_state("held");
        let handle = start_daemon(&state);
        let code = |d: CustodyDecision| match d {
            CustodyDecision::Allow => "allow",
            CustodyDecision::Deny(d) => d.code,
        };
        let mut own = BrokerClientCustody::issue_root(state.clone(), spec(&["Write"]), Some(1)).expect("a root");
        let (node, authority) = (own.node().clone(), spec_to_authority(&spec(&["Write"])));
        let mut lease = BrokerClientCustody::for_node(state.clone(), node.clone(), authority, Some(1));
        let mut actors = own.same_node_clients()();
        let before = [&mut own, &mut actors, &mut lease].map(|c| code(c.check_held(Effect::ForeignCall)));
        let of_its_effects = code(lease.check_held(Effect::Write));
        let revoked = request(&state, ReqBody::Revoke { caller: node.as_str().to_string(), target: node.as_str().to_string() });
        std::thread::sleep(std::time::Duration::from_millis(300));
        let after = [&mut own, &mut actors, &mut lease].map(|c| code(c.check_held(Effect::Write)));
        stop_daemon(&state, handle);
        assert_eq!(before, ["allow", "allow", "DL0904"], "a run's own root is asked if it is live; a lease, its effects too");
        assert_eq!(of_its_effects, "allow");
        assert!(revoked.is_ok(), "{revoked:?}");
        assert_eq!(after, ["DL1403"; 3], "the node is revoked");
    }

    /// A root node minted over the wire, and the revocation records the daemon wrote, read from DISK — not
    /// through the daemon, so reading them sends it no request.
    fn issue(state: &Path) -> String {
        match request(state, ReqBody::Issue(spec(&["Write"]))) {
            Ok(Response::Issued { node }) => node,
            other => panic!("issue: {other:?}"),
        }
    }
    fn deadman_revocations(state: &Path, node: &str) -> Vec<delulu_broker::audit::AuditRecord> {
        delulu_broker::audit::query(audit_dir(state), &delulu_broker::audit::QueryFilter::default())
            .unwrap()
            .into_iter()
            .filter(|r| {
                r.action == "revoke"
                    && r.target.as_deref() == Some(node)
                    && r.authority
                        .as_ref()
                        .and_then(|a| a.get("why"))
                        .and_then(|w| w.as_str())
                        .is_some_and(|w| w.starts_with("dead-man:"))
            })
            .collect()
    }
    fn arm(state: &Path, node: &str, period_ms: u64) -> String {
        match request(state, ReqBody::ArmDeadman { node: node.to_string(), period_ms }) {
            Ok(Response::DeadmanArmed { key, period_ms: p, .. }) => {
                assert_eq!(p, period_ms);
                key
            }
            other => panic!("arm: {other:?}"),
        }
    }

    /// **DEADMAN-DEAF-1: an arming is answered with the hearing clock already listening** — so no moment of the first
    /// period goes unheard, a stop between the arming and the serve loop's next turn included. The loop's own `listen` would
    /// start the clock only after the answer is written, counting nothing before it as deaf; no process-level witness can
    /// hold that window (mutant M914 survived `monitor_cli`), so the handler is asked directly.
    #[test]
    fn an_arming_is_answered_with_the_hearing_clock_listening() {
        let state = temp_state("armlisten");
        let mut broker = Broker::new();
        let root = broker
            .issue_root(delulu_broker::Holder::new("process", "t", "pid:1"), spec_to_authority(&spec(&["Write"])), None)
            .expect("a root");
        let (secrets, failed, clock) =
            (SecretStore::load(secrets_path(&state)), Rc::new(Cell::new(false)), HearingClock::start());
        let listening = |clock: &HearingClock| clock.0.state.lock().unwrap().listening;
        assert!(!listening(&clock), "the baseline — a clock with no dead-man to judge sleeps");
        let arm = Request::new(ReqBody::ArmDeadman { node: root.as_str().to_string(), period_ms: 500 });
        let (resp, _) = handle(&mut broker, &secrets, &failed, 1, &state, arm, clock.now(), &clock);
        assert!(matches!(resp, Response::DeadmanArmed { .. }), "{resp:?}");
        assert!(listening(&clock), "the arming was answered with the hearing clock asleep");
        let _ = std::fs::remove_dir_all(&state);
    }

    /// **P8-04 step 5: an idle daemon fires a dead-man on its own.** Nothing is sent to it after the arming
    /// — the loop waits on its next request only as long as the nearest deadline — and the revocation is on
    /// disk within the period and a little more, read without asking the daemon anything.
    #[test]
    fn an_idle_daemon_fires_an_unbeaten_dead_man_without_any_request() {
        let state = temp_state("dmidle");
        let handle = start_daemon(&state);
        let node = issue(&state);
        // The arming's record written slowly — the chain held 200 ms, as a slow disk held it on a runner (`9b0b2f1`).
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let arming = {
            let (state, node) = (state.clone(), node.clone());
            std::thread::spawn(move || arm(&state, &node, 300))
        };
        std::thread::sleep(std::time::Duration::from_millis(200));
        drop(held);
        let _key = arming.join().unwrap();
        let armed = std::time::Instant::now();
        let mut fired = Vec::new();
        while armed.elapsed() < std::time::Duration::from_secs(10) {
            fired = deadman_revocations(&state, &node);
            if !fired.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let took = armed.elapsed();
        stop_daemon(&state, handle);
        assert_eq!(fired.len(), 1, "an idle daemon must fire the dead-man by itself — no request arrived after the arming");
        // "Never before its period" is measured between the daemon's own records — the arming's and the firing's — never
        // from when the test got the arming's answer: the daemon answers once the arming's record is written, so a slow
        // write moved the test's clock and not the dead-man's (routine run 22: `9b0b2f1`'s Ubuntu run read 201 ms). Whole
        // milliseconds of the wall clock: the firing is at least the period after the arming, less one for the truncation.
        let arming = delulu_broker::audit::query(audit_dir(&state), &delulu_broker::audit::QueryFilter::default())
            .unwrap()
            .into_iter()
            .find(|r| r.action == "deadman-arm" && r.target.as_deref() == Some(node.as_str()))
            .expect("the arming is in the chain");
        let gap = fired[0].ts - arming.ts;
        assert!(
            gap >= 299,
            "never before its period: fired {gap} ms after the arming (the test saw it {took:?} after the answer)"
        );
        eprintln!(
            "measured: an idle daemon fired a 300 ms dead-man {gap} ms after it was armed ({} ms after the answer)",
            took.as_millis()
        );
    }

    /// **A beat sent in time keeps its dead-man, though the daemon answers it late** (routine run 22: `905104b`'s push run
    /// read `monitor_cli` red on Ubuntu — two healthy monitors revoked by their own dead-men, the daemon having served
    /// nothing for over 2 s). The daemon is serial: one request held — here waiting on an audit chain another writer holds,
    /// as RW 4.53 measured — holds every request queued behind it, and a holder's beats among them. Sent every 100 ms
    /// against a 1,000 ms dead-man, they reached the daemon in time; the dead-man must not count against its holder the
    /// time the daemon itself could not answer. An unbeaten dead-man still fires (the tests above), however busy the loop.
    #[test]
    fn a_beat_sent_in_time_keeps_its_dead_man_though_a_held_request_delays_its_answer() {
        let state = temp_state("dmheld");
        let handle = start_daemon(&state);
        let node = issue(&state);
        let key = arm(&state, &node, 1000);
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        // A request that records waits on the held chain — the daemon serves nothing else meanwhile.
        let waiting = {
            let state = state.clone();
            std::thread::spawn(move || request(&state, ReqBody::Issue(spec(&["Write"]))))
        };
        std::thread::sleep(std::time::Duration::from_millis(100));
        // The holder beats every 100 ms throughout, each beat on its own connection, as a monitor would.
        let beats: Vec<_> = (0..25)
            .map(|i| {
                let (state, node, key) = (state.clone(), node.clone(), key.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(100 * i));
                    request(&state, ReqBody::Beat { node, key })
                })
            })
            .collect();
        std::thread::sleep(std::time::Duration::from_millis(2000));
        drop(held);
        let answers: Vec<_> = beats.into_iter().map(|b| b.join().unwrap()).collect();
        let _ = waiting.join();
        let fired = deadman_revocations(&state, &node);
        let after = request(&state, ReqBody::NodeState { node: node.clone() });
        stop_daemon(&state, handle);
        assert!(fired.is_empty(), "a holder that beat every 100 ms was revoked by its own dead-man: {fired:?}\n{answers:?}");
        assert!(answers.iter().all(|a| matches!(a, Ok(Response::Ok))), "every beat kept it: {answers:?}");
        assert!(matches!(after, Ok(Response::NodeState { .. })), "{after:?}");
    }

    /// **A busy daemon fires it too.** Eight clients ask for the whole tree back to back over a tree of 2,000
    /// nodes: each answer costs the loop milliseconds to build and write, so whole requests are always waiting
    /// and the loop never times out — and the unbeaten dead-man still fires, because dead-men are fired before
    /// the next request is handled, whichever woke the loop. Mutant M201 (fire only on a timeout) survived two
    /// cheaper floods on a quiet machine: when the clients' requests cost the loop less than the clients take to
    /// send the next, the queue drains, the zero-length wait at a past deadline times out, and it fires anyway.
    /// It went red only while another load shared the VM — a witness of an ORDER must build the state where the
    /// order matters, deterministically (`HANDOFF.md` §11.5).
    #[test]
    fn a_busy_daemon_still_fires_an_unbeaten_dead_man() {
        let state = temp_state("dmbusy");
        let handle = start_daemon(&state);
        let node = issue(&state);
        for _ in 0..2000 {
            issue(&state);
        }
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flood: Vec<_> = (0..8)
            .map(|_| {
                let (state, stop) = (state.clone(), stop.clone());
                std::thread::spawn(move || {
                    let mut answered = Vec::new();
                    while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                        if matches!(request(&state, ReqBody::List), Ok(Response::Listed { .. })) {
                            answered.push(std::time::Instant::now());
                        }
                    }
                    answered
                })
            })
            .collect();
        std::thread::sleep(std::time::Duration::from_millis(200));
        let _key = arm(&state, &node, 300);
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(300);
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let fired = deadman_revocations(&state, &node);
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let answered: Vec<std::time::Instant> = flood.into_iter().flat_map(|t| t.join().unwrap()).collect();
        let (served, past) = (answered.len(), answered.iter().filter(|t| **t > deadline).count());
        stop_daemon(&state, handle);
        assert_eq!(fired.len(), 1, "a stream of requests must not hold a dead-man off ({served} requests)");
        // The baseline is that the loop was BUSY across the deadline — requests answered after it — never a
        // throughput: CI's test job, running the suite in parallel, answered 45 requests in 1.6 s where a quiet
        // machine answers thousands (push run 38029067385 went red on a floor of 200). A slower handler only keeps
        // the queue fuller, which is the state this witness needs.
        assert!(
            past >= 1,
            "the baseline — the loop was answering requests past the deadline ({served} answered, {past} after it)"
        );
        eprintln!("measured: {served} listings of a 2,001-node tree answered ({past} after the deadline), and the dead-man fired among them");
    }

    /// Polls the chain for `node`'s dead-man revocation while `traffic` runs, for `span`: when it fired, if it did, and
    /// whether the traffic was still running then.
    fn fired_during(
        state: &Path,
        node: &str,
        span: std::time::Duration,
        mut traffic: impl FnMut(),
    ) -> Option<std::time::Duration> {
        let start = std::time::Instant::now();
        let mut fired = None;
        while start.elapsed() < span {
            traffic();
            if fired.is_none() && !deadman_revocations(state, node).is_empty() {
                fired = Some(start.elapsed());
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        fired
    }

    /// **RW 4.98's counter-test: connections that never finish a request cannot hold a silent dead-man off.** D-V2-209
    /// counts a beat only once its reader has read it whole and its key proves it, never "while any reader is active":
    /// that rule would let overlapping connections, each sending part of a frame and nothing more, hold a dead-man off for
    /// as long as they keep coming (each reader waits out its 5 s read bound). Here a new one opens every 100 ms for 2 s,
    /// so several readers are always mid-read, and the dead-man (300 ms) must fire while they are.
    #[test]
    fn incomplete_connections_do_not_hold_a_silent_dead_man_off() {
        let state = temp_state("dmhalf");
        let handle = start_daemon(&state);
        let node = issue(&state);
        let _key = arm(&state, &node, 300);
        let mut held = Vec::new();
        let mut opened = std::time::Instant::now() - std::time::Duration::from_secs(1);
        let fired = fired_during(&state, &node, std::time::Duration::from_millis(2000), || {
            if opened.elapsed() >= std::time::Duration::from_millis(100) {
                if let Ok(mut c) = broker_transport::connect(&state) {
                    // Two bytes of a four-byte length: the reader waits for the rest.
                    let _ = std::io::Write::write_all(&mut c, &[7, 0]);
                    held.push(c);
                }
                opened = std::time::Instant::now();
            }
        });
        let opened_count = held.len();
        drop(held);
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
        assert!(opened_count >= 10, "the baseline — connections were opened and held: {opened_count}");
        let at = fired.unwrap_or_else(|| {
            panic!("{opened_count} incomplete connections held a 300 ms dead-man off for 2 s: it never fired while they came")
        });
        assert!(at < std::time::Duration::from_millis(1500), "it fired only {at:?} in, with connections still coming");
    }

    /// **RW 4.98's counter-test: beats with a wrong key cannot hold a silent dead-man off.** D-V2-209 notes every beat read
    /// whole, so these are noted too — and counted by none: `deadman_heard` checks the key. Each is refused DL1401, and the
    /// dead-man (300 ms) fires while they keep coming.
    #[test]
    fn beats_with_a_wrong_key_do_not_hold_a_silent_dead_man_off() {
        let state = temp_state("dmwrong");
        let handle = start_daemon(&state);
        let node = issue(&state);
        let _key = arm(&state, &node, 300);
        let mut codes = Vec::new();
        let fired = fired_during(&state, &node, std::time::Duration::from_millis(2000), || {
            let wrong = ReqBody::Beat { node: node.clone(), key: "0".repeat(32) };
            if let Ok(Response::Error { code, .. }) = request(&state, wrong) {
                codes.push(code);
            }
        });
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
        assert!(codes.iter().any(|c| c == "DL1401"), "the baseline — wrong-key beats were sent and refused: {codes:?}");
        let at = fired.unwrap_or_else(|| panic!("{} wrong-key beats held a 300 ms dead-man off for 2 s", codes.len()));
        assert!(at < std::time::Duration::from_millis(1500), "it fired only {at:?} in, with wrong-key beats still coming");
    }

    /// **The independent review's third finding: a beat's answer is timed when it is written, not when it was handled.**
    /// The test-only seam holds the answer 300 ms between handling and writing it; what the loop keeps of the beat must
    /// show that gap. A write time taken before the write would show none.
    #[test]
    fn a_beats_answer_is_timed_when_it_is_written() {
        let state = temp_state("dmwrite");
        let handle = start_daemon(&state);
        let node = issue(&state);
        let key = arm(&state, &node, 60_000);
        answer_seam::hold_next_beat_answer(&state, std::time::Duration::from_millis(300));
        assert!(matches!(request(&state, ReqBody::Beat { node: node.clone(), key }), Ok(Response::Ok)));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let view = loop {
            match beat_times_seam::view(&state) {
                Some(v) if v.0 .0.contains_key(&node) => break Some(v),
                _ if std::time::Instant::now() > deadline => break None,
                _ => std::thread::sleep(std::time::Duration::from_millis(10)),
            }
        };
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
        let (table, _) = view.expect("the loop recorded the beat");
        let beat = table.0[&node].back().expect("its beat").clone();
        let written = *beat.written.as_ref().expect("the answer was written");
        let gap = written.saturating_duration_since(beat.handled);
        assert!(
            gap >= std::time::Duration::from_millis(250),
            "handled and written {gap:?} apart, where the answer was held 300 ms"
        );
    }

    /// **The independent review's first finding: beats naming no armed dead-man leave no timing behind.** The serve loop
    /// keeps each dead-man's last beats for `broker.log`, and kept them for every node a beat named, real or not: a peer that
    /// can reach the socket, with no key, grew that table by one node per beat for as long as the daemon ran. Here 300 beats
    /// name nodes that do not exist, and one more beats a real dead-man: the table holds that one node, and what it holds of
    /// its beat says when the answer was written (the review's third finding).
    #[test]
    fn beats_naming_no_armed_dead_man_leave_no_timing_behind() {
        let state = temp_state("dmtable");
        let handle = start_daemon(&state);
        let node = issue(&state);
        let key = arm(&state, &node, 60_000);
        for i in 0..300 {
            let made_up = ReqBody::Beat { node: format!("g_made_up_{i:04}"), key: format!("{i:032}") };
            assert!(matches!(request(&state, made_up), Ok(Response::Error { .. })), "a beat naming no node is refused");
        }
        assert!(matches!(request(&state, ReqBody::Beat { node: node.clone(), key }), Ok(Response::Ok)));
        // The loop records a beat once its answer is written, so the client can read the answer first: wait for it.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let view = loop {
            match beat_times_seam::view(&state) {
                Some(v) if v.0 .0.contains_key(&node) => break Some(v),
                _ if std::time::Instant::now() > deadline => break beat_times_seam::view(&state),
                _ => std::thread::sleep(std::time::Duration::from_millis(10)),
            }
        };
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
        let (table, ever) = view.expect("the loop recorded the real beat");
        let nodes: Vec<&String> = table.0.keys().collect();
        assert_eq!(nodes, vec![&node], "the loop kept timing for {} node(s), not only the armed one", table.0.len());
        assert_eq!(ever.len(), 1, "the loop kept timing, for a while, for {} node(s) that have no dead-man", ever.len() - 1);
        let beat = table.0[&node].back().expect("its beat").clone();
        let written = beat.written.as_ref().expect("the answer was written");
        assert!(*written >= beat.handled && beat.handled >= beat.taken, "handled, then written: {beat:?}");
    }

    /// **RW 4.98's counter-test (the independent review's second finding): a beat in another protocol version cannot hold a
    /// silent dead-man off, even with the right key.** The handler refuses such a request DL1406 and acts on nothing in it
    /// (spec §8); a reader that noted it before that gate let the refused beat extend the dead-man. These carry the arming
    /// key under `broker/0`, are each answered DL1406, and the dead-man (300 ms) fires while they keep coming.
    #[test]
    fn beats_of_another_protocol_version_do_not_hold_a_silent_dead_man_off() {
        let state = temp_state("dmversion");
        let handle = start_daemon(&state);
        let node = issue(&state);
        let key = arm(&state, &node, 300);
        let mut codes = Vec::new();
        let fired = fired_during(&state, &node, std::time::Duration::from_millis(2000), || {
            let Ok(mut conn) = broker_transport::connect(&state) else { return };
            let beat = Request { version: "broker/0".to_string(), body: ReqBody::Beat { node: node.clone(), key: key.clone() } };
            if write_frame(&mut conn, &beat).is_ok() {
                if let Ok(Response::Error { code, .. }) = read_frame::<_, Response>(&mut conn) {
                    codes.push(code);
                }
            }
        });
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
        assert!(codes.iter().any(|c| c == "DL1406"), "the baseline — beats of another version were sent and refused: {codes:?}");
        let at = fired.unwrap_or_else(|| {
            panic!("{} beats refused DL1406, each with the arming key, held a 300 ms dead-man off for 2 s", codes.len())
        });
        assert!(at < std::time::Duration::from_millis(1500), "it fired only {at:?} in, with refused beats still coming");
    }

    /// RW 4.98 (D-V2-209): the notes between two judgments are bounded; past the bound a beat goes un-noted (and is judged
    /// when it is handled, as before), and its stamp is still taken.
    #[test]
    fn the_beats_noted_between_judgments_are_bounded() {
        let (heard, clock) = (HeardBeats::default(), HearingClock::start());
        for i in 0..HEARD_NOTED + 5 {
            let (stamped, _) = note_beat(&heard, &format!("g_{i}"), "k", &clock);
            assert!(stamped <= std::time::Instant::now());
        }
        let noted = heard.0.lock().unwrap();
        assert_eq!(noted.len(), HEARD_NOTED);
        assert_eq!(noted[0].0, "g_0", "the first are kept; the overflow is not noted");
    }

    /// **A beat is a proof of possession, over the wire.** A beat or a disarm with another key, and a second
    /// arming, are each refused DL1401 and change nothing: the dead-man fires on time. And the next beat is
    /// told why it is too late — DL1403, its node revoked.
    #[test]
    fn over_the_wire_only_the_arming_key_beats_and_a_second_arming_is_refused() {
        let state = temp_state("dmkey");
        let handle = start_daemon(&state);
        let node = issue(&state);
        // A period long enough that the three refusals below land inside it on a loaded runner, too.
        let key = arm(&state, &node, 1500);
        let code = |r: io::Result<Response>| match r {
            Ok(Response::Error { code, .. }) => code,
            other => format!("{other:?}"),
        };
        let wrong = "f".repeat(32);
        let beat = code(request(&state, ReqBody::Beat { node: node.clone(), key: wrong.clone() }));
        let disarm = code(request(&state, ReqBody::DisarmDeadman { node: node.clone(), key: wrong }));
        let rearm = code(request(&state, ReqBody::ArmDeadman { node: node.clone(), period_ms: 3_600_000 }));
        std::thread::sleep(std::time::Duration::from_millis(2500));
        let fired = deadman_revocations(&state, &node);
        let late = code(request(&state, ReqBody::Beat { node: node.clone(), key }));
        stop_daemon(&state, handle);
        assert_eq!((beat.as_str(), disarm.as_str(), rearm.as_str()), ("DL1401", "DL1401", "DL1401"));
        assert_eq!(fired.len(), 1, "none of them moved the deadline");
        assert_eq!(late, "DL1403", "a beat after the dead-man fired is told its node is revoked");
    }

    /// **RW 4.58 (routine run 17's red team, F-06): an operation whose audit record could not be written must not
    /// answer as if it had been.** The test holds the chain's append lock past the daemon's 5 s wait. A revoke still
    /// TAKES EFFECT — it is the e-stop, and refusing it would be the unsafe direction — but its answer says the record
    /// was lost, so the operator knows the chain does not hold it. A mint whose `issue` record was lost is refused and
    /// its node revoked: authority with no record of its creation is what invariant 26 refuses. Before the fix the
    /// revoke answered a plain `ok … (audit seq N)` for a seq that was never written, and the mint answered `Issued`.
    #[test]
    fn a_revoke_whose_record_was_lost_says_so_and_a_mint_whose_record_was_lost_is_refused() {
        let state = temp_state("lostrec");
        let handle = start_daemon(&state);
        let root = issue(&state);
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let revoked = request(&state, ReqBody::Revoke { caller: root.clone(), target: root.clone() });
        let minted = request(&state, ReqBody::Issue(spec(&["Write"])));
        drop(held);
        let root_state = match request(&state, ReqBody::NodeState { node: root.clone() }) {
            Ok(Response::NodeState { state, .. }) => state,
            other => panic!("node state: {other:?}"),
        };
        let listed = match request(&state, ReqBody::List) {
            Ok(Response::Listed { nodes }) => nodes,
            other => panic!("list: {other:?}"),
        };
        stop_daemon(&state, handle);
        assert_eq!(root_state, "revoked", "the revoke is in force whatever became of its record");
        let shown = format!("{revoked:?}");
        assert!(
            shown.contains("Revoked") && shown.contains("unrecorded: Some("),
            "a revoke whose record was lost must say so, not answer a plain success: {shown}"
        );
        match minted {
            Ok(Response::Error { code, message, .. }) => {
                assert_eq!(code, "DL1401", "{message}");
                assert!(message.contains("could not append"), "{message}");
            }
            other => panic!("a mint whose issue record was lost must be refused: {other:?}"),
        }
        let live: Vec<&str> = listed.iter().filter(|n| n.state == "live").map(|n| n.id.as_str()).collect();
        assert!(live.is_empty(), "no node lives that the chain does not record: {live:?}");
    }

    /// **ESTOP-QUEUE-1 (RW 4.53, routine run 18's red team F4): the operator's e-stop and a monitor's quarantine are
    /// handled before the requests queued ahead of them.** The daemon is serial, and a request that records waits up to
    /// 5 s for the chain's append lock while another writer holds it — so before this the e-stop waited out every
    /// request ahead of it: behind four on a held chain `grants revoke` answered `did not answer within 15s` (DL1401,
    /// exit 1, "start it with `delulu broker start`") and the revocation landed about 25 s after it was pulled. Here the
    /// test holds the chain while four mints queue, then a revoke and a quarantine arrive; once the chain is free, the
    /// chain's own order says which the daemon handled first. Red before: all three waiting mints were recorded before
    /// the revoke.
    #[test]
    fn an_e_stop_and_a_quarantine_are_handled_before_the_requests_queued_ahead_of_them() {
        let state = temp_state("estopq");
        let handle = start_daemon(&state);
        let target = issue(&state);
        let watched = issue(&state);
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        // The first mint is taken at once and waits on the held chain; the other three queue behind it, in order.
        let mints: Vec<_> = (0..4u64)
            .map(|i| {
                let state = state.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(60 * i));
                    request(&state, ReqBody::Issue(spec(&["Write"])))
                })
            })
            .collect();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let estop = {
            let (state, target) = (state.clone(), target.clone());
            std::thread::spawn(move || request(&state, ReqBody::Revoke { caller: target.clone(), target }))
        };
        std::thread::sleep(std::time::Duration::from_millis(100));
        let quarantine = {
            let (state, watched) = (state.clone(), watched.clone());
            std::thread::spawn(move || {
                request(&state, ReqBody::Quarantine { caller: watched.clone(), target: watched, why: "a test".to_string() })
            })
        };
        // Every request read whole and handed to the daemon before the chain is free — well inside the first mint's 5 s.
        std::thread::sleep(std::time::Duration::from_millis(1000));
        drop(held);
        let minted: Vec<_> = mints.into_iter().map(|m| m.join().unwrap()).collect();
        let (estop, quarantine) = (estop.join().unwrap(), quarantine.join().unwrap());
        let records = delulu_broker::audit::query(audit_dir(&state), &delulu_broker::audit::QueryFilter::default()).unwrap();
        stop_daemon(&state, handle);
        assert!(minted.iter().all(|m| matches!(m, Ok(Response::Issued { .. }))), "{minted:?}");
        assert!(matches!(estop, Ok(Response::Revoked { unrecorded: None, .. })), "{estop:?}");
        assert!(matches!(quarantine, Ok(Response::Revoked { unrecorded: None, .. })), "{quarantine:?}");
        let seq_of = |action: &str, target: &str| {
            records.iter().find(|r| r.action == action && r.target.as_deref() == Some(target)).map(|r| r.seq)
        };
        let (revoked_at, quarantined_at) =
            (seq_of("revoke", &target).expect("the revoke's record"), seq_of("revoke", &watched).expect("the quarantine's"));
        let watched_at = records.iter().find(|r| r.action == "issue" && r.actor_node.as_deref() == Some(&watched)).unwrap().seq;
        let mints_at: Vec<u64> = records.iter().filter(|r| r.action == "issue" && r.seq > watched_at).map(|r| r.seq).collect();
        assert_eq!(mints_at.len(), 4, "{records:?}");
        assert!(revoked_at < quarantined_at, "the two in the order they arrived: {revoked_at}, {quarantined_at}");
        for (what, at) in [("e-stop", revoked_at), ("quarantine", quarantined_at)] {
            let ahead: Vec<u64> = mints_at.iter().copied().filter(|m| *m < at).collect();
            assert_eq!(
                ahead.len(),
                1,
                "only the mint the daemon was already handling goes before the {what} — mints at {mints_at:?}, the revoke \
                 at {revoked_at}, the quarantine at {quarantined_at}"
            );
        }
        let _ = std::fs::remove_dir_all(&state);
    }

    /// **A revocation taken ahead of the queue judges no dead-man by its own arrival** (ESTOP-QUEUE-1's rule, kept with
    /// DEADMAN-BUSY-1's): dead-men are judged as of the EARLIEST arrival still waiting, so a beat that arrived in time and
    /// waits behind a held request still keeps its dead-man when an e-stop that arrived after the deadline is handled
    /// first. Judged as of the e-stop's arrival, the healthy holder's dead-man fired and quarantined its runs.
    #[test]
    fn a_revocation_taken_ahead_of_a_waiting_beat_does_not_fire_that_beats_dead_man() {
        let state = temp_state("estopbeat");
        let handle = start_daemon(&state);
        let watched = issue(&state);
        let other = issue(&state);
        let key = arm(&state, &watched, 2000);
        let armed = std::time::Instant::now();
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let first = {
            let state = state.clone();
            std::thread::spawn(move || request(&state, ReqBody::Issue(spec(&["Write"]))))
        };
        std::thread::sleep(std::time::Duration::from_millis(300));
        // In time: the beat arrives 0.3 s into a 2 s period, and waits behind the held mint.
        let beat = {
            let (state, node) = (state.clone(), watched.clone());
            std::thread::spawn(move || request(&state, ReqBody::Beat { node, key }))
        };
        // The e-stop arrives after the dead-man's deadline, and is handled before the beat.
        std::thread::sleep((armed + std::time::Duration::from_millis(2600)).saturating_duration_since(std::time::Instant::now()));
        let estop = {
            let (state, other) = (state.clone(), other.clone());
            std::thread::spawn(move || request(&state, ReqBody::Revoke { caller: other.clone(), target: other }))
        };
        std::thread::sleep(std::time::Duration::from_millis(500));
        drop(held);
        let (first, beat, estop) = (first.join().unwrap(), beat.join().unwrap(), estop.join().unwrap());
        let fired = deadman_revocations(&state, &watched);
        let after = request(&state, ReqBody::NodeState { node: watched.clone() });
        stop_daemon(&state, handle);
        assert!(matches!(first, Ok(Response::Issued { .. })), "{first:?}");
        assert!(matches!(estop, Ok(Response::Revoked { .. })), "{estop:?}");
        assert!(fired.is_empty(), "a beat that arrived in time was overtaken by its dead-man: {fired:?}\nthe beat: {beat:?}");
        assert!(matches!(beat, Ok(Response::Ok)), "the beat kept it: {beat:?}");
        assert!(matches!(&after, Ok(Response::NodeState { state, .. }) if state == "live"), "{after:?}");
        let _ = std::fs::remove_dir_all(&state);
    }

    /// What one attempt at RW 4.98's shape measured: when the beat was stamped, the dead-man's revocations as the chain
    /// held them when it was read, and the beat's answer.
    type BeatLate = (std::time::Duration, Vec<delulu_broker::audit::AuditRecord>, io::Result<Response>);

    /// Whether one attempt held RW 4.98's shape, by its own measurements — or why not. `stamped` is the reader's stamp,
    /// counted from just before the test asked for the dead-man to be armed: the daemon armed no earlier, so a beat
    /// stamped under 1.9 s was in time wherever inside that request the arming fell. `read` is when the test had the
    /// chain in hand, counted from the stamp: the beat set a new deadline 2 s after it, and a chain read that late shows
    /// that deadline's firing as well as the first one's.
    fn shape_held(stamped: std::time::Duration, read: std::time::Duration) -> Result<(), String> {
        let ms = std::time::Duration::from_millis;
        if !(ms(1300)..ms(1900)).contains(&stamped) {
            return Err(format!("the beat was stamped {stamped:?} into its 2 s period, outside 1.3 s to 1.9 s"));
        }
        if read >= ms(1900) {
            return Err(format!("the chain was read {read:?} after the beat's stamp, at or past the deadline the beat set"));
        }
        Ok(())
    }

    /// RW 4.98's shape, shared by its witness and its twin. A dead-man armed with a 2 s period is beaten once, about 1.5 s in:
    /// a beat that extends it to about 3.5 s. Its reader is held (`hold`) or not past the first deadline, 2 s, and the chain is
    /// read at 2.4 s — after that deadline, before the one the beat set. Returns when the beat was stamped, the dead-man's
    /// revocations read at 2.4 s, and the beat's answer.
    ///
    /// **Measured again when the runner, not the daemon, broke the shape** (RW 7.30). `master`'s scheduled run
    /// `43582084749` failed here on a Windows runner that left two threads without the processor for over half a second:
    /// one beat really was late, and the other was stamped on time and timed late, because the test read its own clock
    /// when it heard of the stamp. So the stamp is the reader's own, and an attempt counts only if `shape_held` says its
    /// measurements show the shape. **An attempt that counts is the verdict, red or green, and is never measured again**;
    /// one that does not is named and measured again, up to `ATTEMPTS` in all; if none counts the test fails and says
    /// so. Nothing here can turn a daemon that fires early into a pass: only a counted attempt returns.
    fn beat_late_in_its_period(name: &str, hold: bool) -> BeatLate {
        const ATTEMPTS: usize = 3;
        let mut not_counted = Vec::new();
        for attempt in 1..=ATTEMPTS {
            match beat_late_in_its_period_once(&format!("{name}{attempt}"), hold) {
                Ok(measured) => return measured,
                Err(why) => {
                    eprintln!("attempt {attempt} of {ATTEMPTS} did not hold the shape and is not counted: {why}");
                    not_counted.push(format!("attempt {attempt}: {why}"));
                }
            }
        }
        panic!("inconclusive, not red: in {ATTEMPTS} attempts this runner never held the shape — {}", not_counted.join("; "));
    }

    /// One attempt: its measurements if they show the shape, or why they do not.
    fn beat_late_in_its_period_once(name: &str, hold: bool) -> Result<BeatLate, String> {
        let ms = std::time::Duration::from_millis;
        let state = temp_state(name);
        let handle = start_daemon(&state);
        let watched = issue(&state);
        // The daemon arms somewhere inside this request: no earlier than `asked`, no later than `armed`.
        let asked = std::time::Instant::now();
        let key = arm(&state, &watched, 2000);
        let armed = std::time::Instant::now();
        std::thread::sleep((asked + ms(1500)).saturating_duration_since(std::time::Instant::now()));
        let (stamped, release) = handover_seam::hold_next_beat(&state);
        let beat = {
            let (state, node) = (state.clone(), watched.clone());
            std::thread::spawn(move || request(&state, ReqBody::Beat { node, key }))
        };
        let stamp = stamped.recv_timeout(std::time::Duration::from_secs(10)).expect("the beat's reader stamped it");
        if !hold {
            release.send(()).expect("the reader waits to be let go");
        }
        // After the first deadline wherever the arming fell: 400 ms past the latest it can be.
        std::thread::sleep((armed + ms(2400)).saturating_duration_since(std::time::Instant::now()));
        let fired = deadman_revocations(&state, &watched);
        let read = stamp.elapsed();
        if hold {
            release.send(()).expect("the reader still waits");
        }
        let beat = beat.join().unwrap();
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
        let stamped_at = stamp.saturating_duration_since(asked);
        shape_held(stamped_at, read).map(|()| (stamped_at, fired, beat))
    }

    /// The shape's own judge, on the numbers of the run that found the old one wanting (`master`'s scheduled run
    /// `43582084749`, Windows). The witness's beat was stamped 2.2995 s in: late, and that attempt does not count. The
    /// twin's reader stamped about 1.5 s in and the test heard of it 646 ms later: timed at the stamp, that attempt
    /// counts. And a chain read at or past the deadline the beat set does not count, whatever it shows.
    #[test]
    fn an_attempt_counts_only_when_its_own_measurements_show_the_shape() {
        let ms = std::time::Duration::from_millis;
        assert!(shape_held(ms(1501), ms(900)).is_ok(), "stamped late in its period and in time, read before the next deadline");
        assert!(shape_held(ms(1300), ms(1899)).is_ok(), "both edges count");
        let late = shape_held(ms(2299), ms(100)).unwrap_err();
        assert!(late.contains("2.299s") && late.contains("outside 1.3 s to 1.9 s"), "{late}");
        assert!(shape_held(ms(1900), ms(100)).is_err(), "within 100 ms of the first deadline is not surely in time");
        assert!(shape_held(ms(1299), ms(100)).is_err(), "not late in its period");
        let read_late = shape_held(ms(1501), ms(1900)).unwrap_err();
        assert!(read_late.contains("1.9s") && read_late.contains("the deadline the beat set"), "{read_late}");
    }

    /// **RW 4.98 (D-V2-209): a beat stamped in time and handed over late keeps its dead-man.** A reader stamps a beat and
    /// then hands it to the serve loop, and the loop judges each dead-man as of the earliest request already handed over,
    /// or as of now. The beat here is stamped about 1.5 s into a 2 s period, and its reader is held (by the test-only seam)
    /// past the first deadline. Before D-V2-209 the loop, seeing nothing handed over, judged as of now and fired, and the
    /// beat that arrived in time was answered with the revocation (DL1403): red 10 of 10. Now a beat read whole is stamped
    /// and noted under the lock the loop judges under, and counted. Its twin below, the same beat handed over at once, keeps
    /// the dead-man the same way, so the hold is the only difference. A runner that starves one reader thread did the same
    /// without a seam; whether RW 7.25's flaky monitor test was that is not known.
    #[test]
    fn a_beat_stamped_in_time_but_handed_over_late_keeps_its_dead_man() {
        let (stamped_at, fired_while_held, beat) = beat_late_in_its_period("handover", true);
        assert!(
            fired_while_held.is_empty(),
            "the dead-man fired while a beat its reader had stamped {stamped_at:?} into a 2 s period waited to be handed over: \
             {fired_while_held:?}\nthe beat: {beat:?}"
        );
        assert!(matches!(beat, Ok(Response::Ok)), "a beat stamped in time keeps its dead-man: {beat:?}");
    }

    /// **RW 4.98's twin, green today: the same beat, handed over at once, keeps its dead-man past the first deadline.** It
    /// proves the witness asks only what a beat handed over in time already gets — so the witness can pass, and its red is
    /// the hold's doing, not its timing's.
    #[test]
    fn a_beat_late_in_its_period_handed_over_at_once_keeps_its_dead_man_past_the_first_deadline() {
        let (stamped_at, fired, beat) = beat_late_in_its_period("handtwin", false);
        assert!(
            fired.is_empty(),
            "a beat stamped {stamped_at:?} in and handed over at once lost its dead-man: {fired:?}\n{beat:?}"
        );
        assert!(matches!(beat, Ok(Response::Ok)), "{beat:?}");
    }

    /// The witness's control: the seam holds only a beat, only on its own daemon's state directory, and only once — a
    /// beat it does not hold is answered at once, and the dead-man it beat stays live.
    #[test]
    fn the_hand_over_seam_holds_one_beat_of_one_daemon() {
        let (state, other) = (temp_state("seamone"), temp_state("seamother"));
        let handle = start_daemon(&state);
        let watched = issue(&state);
        let key = arm(&state, &watched, 2000);
        // A hold registered for another daemon's state directory holds nothing here.
        let (other_stamped, _other_release) = handover_seam::hold_next_beat(&other);
        let beat = request(&state, ReqBody::Beat { node: watched.clone(), key: key.clone() });
        assert!(matches!(beat, Ok(Response::Ok)), "{beat:?}");
        assert!(other_stamped.try_recv().is_err(), "another daemon's hold caught this daemon's beat");
        // A held beat, released at once, is kept; the next is not held.
        let (stamped, release) = handover_seam::hold_next_beat(&state);
        let held = {
            let (state, node, key) = (state.clone(), watched.clone(), key.clone());
            std::thread::spawn(move || request(&state, ReqBody::Beat { node, key }))
        };
        stamped.recv_timeout(std::time::Duration::from_secs(10)).expect("held");
        release.send(()).unwrap();
        assert!(matches!(held.join().unwrap(), Ok(Response::Ok)));
        assert!(matches!(request(&state, ReqBody::Beat { node: watched.clone(), key }), Ok(Response::Ok)));
        assert!(deadman_revocations(&state, &watched).is_empty());
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// RW 4.98's timing lines: a reader's delays are named from the shortest dead-man period up, each on its own or both
    /// together, and a firing names the node's last beats on one time line with what was waiting.
    #[test]
    fn a_readers_delays_and_a_firings_beats_are_named() {
        let ms = std::time::Duration::from_millis;
        assert_eq!(reader_delays("Beat", ms(99), ms(99)), None, "below the shortest period: ordinary scheduling");
        let read = reader_delays("Beat", ms(100), ms(0)).unwrap();
        assert!(read.contains("stamped 100 ms after its connection was accepted") && read.contains("RW 4.98"), "{read}");
        let held = reader_delays("Beat", ms(0), ms(640)).unwrap();
        assert!(held.contains("held it 640 ms between stamping it and handing it to the handler"), "{held}");
        let both = reader_delays("Revoke", ms(150), ms(300)).unwrap();
        assert!(both.contains("a Revoke request was stamped 150 ms") && both.contains("held it 300 ms more"), "{both}");

        let serving = Moment { instant: std::time::Instant::now(), unix_ms: 1_762_000_000_000 };
        let at = |n: u64| serving.instant + ms(n);
        let mut times = BeatTimes::default();
        let all = |_: &str| true;
        let beat = |s: u64, t: u64, h: u64, w: Result<u64, &str>, refused: Option<&str>| BeatTime {
            stamped: at(s),
            taken: at(t),
            handled: at(h),
            written: w.map(at).map_err(str::to_string),
            refused: refused.map(str::to_string),
        };
        assert!(times.judged("g_none", serving, at(500), 0, 0).contains("none since it was armed"));
        for i in 0..6u64 {
            times.record("g_m", beat(10 * i, 10 * i + 1, 10 * i + 2, Ok(10 * i + 3), None), all);
        }
        times.record("g_m", beat(70, 900, 901, Err("Broken pipe (os error 32)"), Some("DL1403")), all);
        let line = times.judged("g_m", serving, at(905), 2, 3);
        assert!(line.contains("judged at +905 ms"), "{line}");
        // RW 7.25: the time line's start on the wall clock, so a monitor's beats can be put on it.
        assert!(line.contains("since this daemon began serving (unix time 1762000000000 ms): "), "{line}");
        assert!(
            !line.contains("stamped +20,") && line.contains("stamped +30, taken +31, handled +32, written +33 (kept)"),
            "the last four only, handled and written apart: {line}"
        );
        assert!(
            line.contains("stamped +70, taken +900, handled +901, not written: Broken pipe (os error 32) (refused DL1403)"),
            "a reply that failed says so: {line}"
        );
        assert!(line.contains("2 request(s) were handed over and waiting, and 3 connection(s)"), "{line}");
        assert!(times.judged("g_m", serving, at(906), 0, 0).contains("none since it was armed"), "a firing forgets its beats");
        times.record("g_x", beat(1, 1, 1, Ok(1), None), all);
        times.forget("g_x");
        assert!(times.judged("g_x", serving, at(2), 0, 0).contains("none since it was armed"), "an arming or disarming forgets");

        // The independent review's finding 1: bounded. A new node's first beat drops every node no longer armed...
        let mut times = BeatTimes::default();
        times.record("g_gone", beat(1, 1, 1, Ok(1), None), all);
        times.record("g_live", beat(2, 2, 2, Ok(2), None), |kept| kept != "g_gone");
        assert_eq!(times.0.len(), 1, "a node no longer armed is dropped when another is kept");
        assert!(times.0.contains_key("g_live"));
        // ...and never more than BEAT_NODES_KEPT nodes, even all armed; an armed node already kept still records.
        for i in 0..BEAT_NODES_KEPT * 2 {
            times.record(&format!("g_{i:04}"), beat(3, 3, 3, Ok(3), None), all);
        }
        assert_eq!(times.0.len(), BEAT_NODES_KEPT, "bounded");
        times.record("g_live", beat(9, 9, 9, Ok(9), None), all);
        assert_eq!(times.0["g_live"].len(), 2, "a node already kept still records at the bound");
    }

    /// RW 4.58's rest: a device command the run's envelope refused is recorded as a `deny` citing the `allow` it overrides
    /// (P8-04, D-V2-100) — the record a monitor reads. When that record could not be written, the answer must not be
    /// `Recorded { seq }` for a seq that names nothing: the client then says once that the chain lacks the refusal.
    #[test]
    fn a_device_refusal_whose_record_was_lost_is_not_answered_as_recorded() {
        let state = temp_state("lostref");
        let handle = start_daemon(&state);
        let root = issue(&state);
        let refusal = |node: &str| ReqBody::DeviceRefused {
            node: node.to_string(),
            device: "arm0/elbow".to_string(),
            reason: "angle_deg=999 is outside the envelope".to_string(),
            overrides_seq: None,
        };
        // The baseline: with the chain free, the refusal is recorded.
        let free = request(&state, refusal(&root));
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let lost = request(&state, refusal(&root));
        drop(held);
        stop_daemon(&state, handle);
        assert!(matches!(free, Ok(Response::Recorded { .. })), "the refusal is recorded when the chain is free: {free:?}");
        match lost {
            Ok(Response::Error { code, message, .. }) => {
                assert_eq!(code, "DL1401", "{message}");
                assert!(message.contains("could not append"), "{message}");
            }
            other => panic!("a refusal whose record was lost must not be answered as recorded: {other:?}"),
        }
    }

    /// P9-04 (d), D-V2-134, the lost-record rule (D-V2-109/111) for a send: the bytes leave the broker only with their `send`
    /// record. With the chain free the node's secret is handed over for its audience's origin; with the chain held past the
    /// daemon's wait, the same request is refused DL1401 and carries no byte.
    #[test]
    fn a_send_whose_record_was_lost_hands_over_no_bytes() {
        let state = temp_state("lostsend");
        SecretStore::load(state.join("secrets.json")).set("K", "hunter2-wq7z").unwrap();
        let handle = start_daemon(&state);
        let spec = AuthoritySpec {
            effects: vec!["Net".to_string()],
            net: vec!["a.com".to_string()],
            secrets: vec!["K".to_string()],
            secret_to: vec!["K@a.com:443".to_string()],
            holder_kind: "process".to_string(),
            holder_desc: "send".to_string(),
            ..Default::default()
        };
        let Ok(Response::Issued { node }) = request(&state, ReqBody::Issue(spec)) else { panic!("issue") };
        let send = || ReqBody::SendSecret { node: node.clone(), name: "K".into(), origin: "a.com:443".into(), span: None };
        let free = request(&state, send());
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let lost = request(&state, send());
        drop(held);
        stop_daemon(&state, handle);
        assert!(matches!(&free, Ok(Response::SecretBytes { bytes }) if bytes == "hunter2-wq7z"), "with the chain free: {free:?}");
        match lost {
            Ok(Response::Error { code, message, .. }) => {
                assert_eq!(code, "DL1401", "{message}");
                assert!(message.contains("could not append") && !message.contains("wq7z"), "{message}");
            }
            other => panic!("a send whose record was lost must hand over nothing: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&state);
    }

    /// RW 4.46's record keeps D-V2-111's rule: an egress refusal whose record was lost is not answered as recorded.
    #[test]
    fn an_egress_refusal_whose_record_was_lost_is_not_answered_as_recorded() {
        let state = temp_state("lostegr");
        let handle = start_daemon(&state);
        let root = issue(&state);
        let refusal = |node: &str| ReqBody::EgressRefused {
            node: node.to_string(),
            host: "example.com".to_string(),
            reason: "special-use".to_string(),
            overrides_seq: None,
        };
        let free = request(&state, refusal(&root));
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let lost = request(&state, refusal(&root));
        drop(held);
        stop_daemon(&state, handle);
        assert!(matches!(free, Ok(Response::Recorded { .. })), "the refusal is recorded when the chain is free: {free:?}");
        match lost {
            Ok(Response::Error { code, message, .. }) => {
                assert_eq!(code, "DL1401", "{message}");
                assert!(message.contains("could not append"), "{message}");
            }
            other => panic!("a refusal whose record was lost must not be answered as recorded: {other:?}"),
        }
    }

    /// RW 4.79, under RW 4.61's rule: a use its capability refused whose record was lost is not answered `Recorded`; one the
    /// tree's chain took is, and an op the broker does not know is refused in words, nothing recorded.
    #[test]
    fn a_capability_refusal_whose_record_was_lost_is_not_answered_as_recorded() {
        let state = temp_state("lostcap");
        let handle = start_daemon(&state);
        let root = issue(&state);
        let refusal = |op: &str| ReqBody::CapabilityRefused {
            node: root.clone(),
            op: op.to_string(),
            target: Some("example.com".to_string()),
            url_path: Some("/v2".to_string()),
            method: None,
            reason: "outside-path".to_string(),
        };
        let free = request(&state, refusal("Net"));
        let unknown = request(&state, refusal("Teleport"));
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let lost = request(&state, refusal("Net"));
        drop(held);
        stop_daemon(&state, handle);
        assert!(matches!(free, Ok(Response::Recorded { .. })), "the refusal is recorded when the chain is free: {free:?}");
        assert!(
            matches!(&unknown, Ok(Response::Error { code, message, .. }) if code == "DL0904" && message.contains("unknown op")),
            "{unknown:?}"
        );
        match lost {
            Ok(Response::Error { code, message, .. }) => {
                assert_eq!(code, "DL1401", "{message}");
                assert!(message.contains("could not append") && message.contains("capability"), "{message}");
            }
            other => panic!("a refusal whose record was lost must not be answered as recorded: {other:?}"),
        }
    }

    /// RW 4.58's rest: an adopted certificate is a new node, a mint across a broker boundary — and one whose `adopt` record
    /// was lost is authority the chain cannot account for, refused and withdrawn like any other mint (D-V2-109). The
    /// credential is not burned by it: once the chain is free, the same certificate adopts.
    #[test]
    fn an_adoption_whose_record_was_lost_is_refused_and_the_certificate_still_adopts_later() {
        let state = temp_state("lostadopt");
        let handle = start_daemon(&state);
        let ground = [7u8; 32];
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let mut c = delulu_broker::cert::Certificate {
            alg: crate::cert_crypto::ALG_ED25519.to_string(),
            issuer: crate::cert_crypto::public_key_hex(&ground),
            subject: crate::cert_crypto::public_key_hex(&[9u8; 32]),
            parent: delulu_broker::cert::ANCHOR.to_string(),
            not_before: now - 60_000,
            not_after: now + 3_600_000,
            nonce: crate::cert_crypto::fresh_nonce(),
            uplink_ttl_ms: None,
            authority: Authority::new([Effect::Write], delulu_broker::Scopes::default()),
            sig: Vec::new(),
        };
        c.sig = crate::cert_crypto::sign(&ground, &c.signing_bytes());
        let adopt = || ReqBody::Adopt { chain: vec![c.to_wire()], anchors: vec![crate::cert_crypto::public_key_hex(&ground)] };
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let lost = request(&state, adopt());
        drop(held);
        let listed = match request(&state, ReqBody::List) {
            Ok(Response::Listed { nodes }) => nodes,
            other => panic!("list: {other:?}"),
        };
        let again = request(&state, adopt());
        stop_daemon(&state, handle);
        match lost {
            Ok(Response::Error { code, message, .. }) => {
                assert_eq!(code, "DL1401", "{message}");
                assert!(message.contains("could not append"), "{message}");
            }
            other => panic!("an adoption whose record was lost must be refused: {other:?}"),
        }
        let live: Vec<&str> = listed.iter().filter(|n| n.state == "live").map(|n| n.id.as_str()).collect();
        assert!(live.is_empty(), "no adopted node lives that the chain does not record: {live:?}");
        assert!(matches!(again, Ok(Response::Adopted { .. })), "the certificate adopts once the chain is free: {again:?}");
    }

    fn spec(effects: &[&str]) -> AuthoritySpec {
        AuthoritySpec {
            effects: effects.iter().map(|s| s.to_string()).collect(),
            fs_write: vec!["./out".to_string()],
            secrets: vec!["API_KEY".to_string()],
            holder_kind: "process".to_string(),
            holder_desc: "brokerd-test".to_string(),
            ..Default::default()
        }
    }

    /// PS-B-05. The device dimension drops a string it cannot read, and that is safe there because
    /// an absent device is not granted. On the budget dimension absent is the TOP, so the same drop
    /// would turn a budget nobody could read into no budget at all — unbounded. It becomes the
    /// smallest budget instead, and the consequence is shown, not assumed: a node carrying it cannot
    /// delegate even a modest budget below it.
    #[test]
    fn an_unreadable_budget_on_the_wire_becomes_the_smallest_budget_not_the_largest() {
        use delulu_broker::BudgetScope;
        for bad in ["", "lots", "mem=1", "mem=0,cpu=1", "mem=1,cpu=1,wall=5", "mem=99999999999999999999,cpu=1"] {
            assert!(BudgetScope::parse(bad).is_err(), "`{bad}` must not parse, or this test guards nothing");
            let a = spec_to_authority(&AuthoritySpec { budget: Some(bad.to_string()), ..spec(&["Write"]) });
            assert_eq!(a.scopes.budget, Some(BudgetScope::SMALLEST), "`{bad}` became {:?}", a.scopes.budget);

            let mut b = delulu_broker::Broker::new();
            let root = b
                .issue_root(delulu_broker::Holder::new("process", "t", "pid:1"), a, None)
                .expect("a non-strict broker issues a root");
            let modest = spec_to_authority(&AuthoritySpec { budget: Some("mem=1024,cpu=1".into()), ..spec(&["Write"]) });
            assert!(
                b.attenuate(&root, modest, delulu_broker::Holder::new("process", "c", "pid:2"), None).is_err(),
                "`{bad}`: a node whose budget could not be read must not hand one down"
            );
        }
        // A readable budget arrives exactly, and an absent one stays absent: the top, as before.
        let a = spec_to_authority(&AuthoritySpec { budget: Some("mem=1024,cpu=2".into()), ..spec(&["Write"]) });
        assert_eq!(a.scopes.budget, Some(BudgetScope { memory_bytes: 1024, cpu_seconds: 2 }));
        assert_eq!(spec_to_authority(&spec(&["Write"])).scopes.budget, None);
        // Absent is not written, so an unbudgeted request is what it was before the field existed.
        let wire = serde_json::to_value(spec(&["Write"])).unwrap();
        assert!(wire.get("budget").is_none(), "{wire}");
    }

    /// The wire protocol version gate (spec §8): a mismatched version string is answered DL1406 and
    /// never acted on.
    #[test]
    fn version_mismatch_is_dl1406() {
        let state = temp_state("dl1406");
        let handle = start_daemon(&state);

        // Hand-rolled frame with a DELIBERATELY wrong version (`request()` always sends broker/1).
        let mut conn = broker_transport::connect(&state).unwrap();
        let bad = Request { version: "broker/0".to_string(), body: ReqBody::Status };
        write_frame(&mut conn, &bad).unwrap();
        let resp: Response = read_frame(&mut conn).unwrap();
        drop(conn);
        match resp {
            Response::Error { code, message, requires_human } => {
                assert_eq!(code, "DL1406");
                assert!(message.contains("broker/1") && message.contains("broker/0"), "{message}");
                assert!(requires_human);
            }
            other => panic!("expected DL1406, got {other:?}"),
        }

        // The correct version still works on the next connection.
        assert!(matches!(request(&state, ReqBody::Status), Ok(Response::Status { .. })));
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// The full daemon-mode custody story in one process: issue → synchronous allow → revoke (as a
    /// concurrent revoker would) → the NEXT synchronous op is DL1403 with the revoking seq; the
    /// epoch class follows within one refresh; after daemon shutdown the next op is DL1401 — fast,
    /// and NEVER an embedded fallback (invariant 27, playbook trap 4).
    #[test]
    fn revoke_mid_run_then_daemon_death_fail_closed() {
        let state = temp_state("midrun");
        let handle = start_daemon(&state);

        let mut custody = BrokerClientCustody::issue_root(
            state.clone(),
            spec(&["Write", "Read"]),
            Some(1), // 1 ms epoch so the refresh window closes immediately in-test (no sleeps > 1ms)
        )
        .expect("issue against the live daemon");

        // Synchronous class allowed while live.
        assert!(matches!(custody.check(Op::FsWrite, Some("./out/a.txt")), CustodyDecision::Allow));

        // A concurrent human/orchestrator revokes the node (spec §3.2: a caller may revoke itself).
        let node = custody.node().as_str().to_string();
        let resp = request(&state, ReqBody::Revoke { caller: node.clone(), target: node.clone() }).unwrap();
        let Response::Revoked { by_seq, .. } = resp else { panic!("expected Revoked, got {resp:?}") };

        // The VERY NEXT synchronous op fails DL1403 carrying the revoking audit seq (spec §4.3).
        match custody.check(Op::FsWrite, Some("./out/a.txt")) {
            CustodyDecision::Deny(d) => {
                assert_eq!(d.code, "DL1403");
                assert!(d.message.contains(&by_seq.to_string()), "DL1403 carries the revoking seq: {}", d.message);
            }
            CustodyDecision::Allow => panic!("a revoked lease must not allow"),
        }
        // The epoch class observes the revocation within ≤ one interval (1 ms here — honest §4.2
        // bound; the refresh happens on the next check, no sleeps needed).
        std::thread::sleep(std::time::Duration::from_millis(3));
        assert!(matches!(custody.check(Op::FsRead, Some("./data")), CustodyDecision::Deny(_)));

        // Kill the daemon mid-run: the next effectful op is DL1401 — fast, never a hang, and there
        // is no embedded path to fall back to.
        stop_daemon(&state, handle);
        // "Dead" is this test's premise, and in a test the daemon is a thread of this process: its accepting thread
        // can outlive `serve_inner` by one connection, which it takes and drops. Since D-V2-231 a connection taken and
        // dropped is said to be exactly that — truthfully, and without the start command — so the premise is waited
        // for: no connection is taken any more (CI run 44012764481, macOS, was red here on that one connection).
        let gone = std::time::Instant::now();
        while broker_transport::connect(&state).is_ok() {
            assert!(gone.elapsed() < std::time::Duration::from_secs(5), "the stopped daemon still takes connections");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let started = std::time::Instant::now();
        match custody.check(Op::FsWrite, Some("./out/a.txt")) {
            CustodyDecision::Deny(d) => {
                assert_eq!(d.code, "DL1401");
                assert!(d.message.contains("delulu broker start"), "exact start command: {}", d.message);
            }
            CustodyDecision::Allow => panic!("invariant 27: a dead broker must never allow"),
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "DL1401 must be fast, not a hang");
        assert_eq!(custody.mode(), "daemon", "mode never silently becomes embedded");
        let _ = std::fs::remove_dir_all(&state);
    }

    /// Delegate → redeem → the redeemed node checks; plus expose through the daemon (phase 5g):
    /// bytes come back ONLY from the broker store, and denied secrets stay denied.
    #[test]
    fn delegate_redeem_and_expose_over_the_wire() {
        let state = temp_state("delegate_expose");
        // Seed the broker-resident secret store BEFORE the daemon starts (it loads at startup).
        SecretStore::load(state.join("secrets.json")).set("API_KEY", "hunter2").unwrap();
        let handle = start_daemon(&state);

        // Issue an orchestrator with Declassify over API_KEY.
        let resp = request(&state, ReqBody::Issue(spec(&["Write", "Declassify"]))).unwrap();
        let Response::Issued { node: orch } = resp else { panic!("expected Issued, got {resp:?}") };

        // Delegate a slice + redeem the token (the orchestration primitive, spec §3.3).
        let child_spec = AuthoritySpec {
            effects: vec!["Write".to_string()],
            fs_write: vec!["./out".to_string()],
            holder_kind: "delegate".to_string(),
            holder_desc: "agent-1".to_string(),
            ..Default::default()
        };
        let resp = request(&state, ReqBody::Delegate { parent: orch.clone(), authority: child_spec, multi: false, owner: None })
            .unwrap();
        let Response::Delegated { node: child, token } = resp else { panic!("expected Delegated, got {resp:?}") };
        let resp = request(&state, ReqBody::Redeem { token: token.clone(), peer: "pid:9".to_string() }).unwrap();
        assert!(matches!(&resp, Response::Redeemed { node } if node == &child), "redeem binds the delegated node: {resp:?}");
        // Second redemption of the single-use token → DL1407 over the wire.
        let resp = request(&state, ReqBody::Redeem { token, peer: "pid:10".to_string() }).unwrap();
        assert!(matches!(&resp, Response::Error { code, .. } if code == "DL1407"), "{resp:?}");

        // The redeemed child's synchronous op validates against live tree state.
        let resp = request(
            &state,
            ReqBody::Check {
                node: child.clone(),
                op: "FsWrite".to_string(),
                arg: Some("./out/x".to_string()),
                url_path: None,
                method: None,
            },
        )
        .unwrap();
        assert!(matches!(resp, Response::Decision { allow: true, .. }));

        // Expose through the daemon: the orchestrator (Declassify + API_KEY scope) gets the bytes;
        // the child (no Declassify) is denied — bytes never cross for it.
        let resp = request(
            &state,
            ReqBody::Expose { node: orch.clone(), name: "API_KEY".to_string(), span: Some("t.delulu:1:2".to_string()) },
        )
        .unwrap();
        assert!(matches!(&resp, Response::Exposed { bytes } if bytes == "hunter2"), "{resp:?}");
        let resp = request(&state, ReqBody::Expose { node: child, name: "API_KEY".to_string(), span: None }).unwrap();
        assert!(matches!(&resp, Response::Error { .. }), "a node without Declassify+scope must not expose: {resp:?}");

        // SecretMap runs broker-side and the derivative exposes for the authorized node.
        let resp = request(
            &state,
            ReqBody::SecretMap { node: orch.clone(), name: "API_KEY".to_string(), op: "upper".to_string(), arg: None },
        )
        .unwrap();
        let Response::Mapped { name: derived } = resp else { panic!("expected Mapped, got {resp:?}") };
        let resp = request(&state, ReqBody::Expose { node: orch, name: derived, span: None }).unwrap();
        assert!(matches!(&resp, Response::Exposed { bytes } if bytes == "HUNTER2"), "{resp:?}");

        stop_daemon(&state, handle);
        // The audit chain the daemon wrote verifies end-to-end, and the expose records carry spans.
        let stats = delulu_broker::verify(state.join("audit")).expect("daemon audit chain verifies");
        assert!(stats.records >= 8, "issue+delegate+redeems+check+exposes+map all recorded: {stats:?}");
        let exposes = delulu_broker::query(
            state.join("audit"),
            &delulu_broker::QueryFilter { action: Some("expose".to_string()), ..Default::default() },
        )
        .unwrap();
        assert!(exposes.iter().any(|r| r.span.as_deref() == Some("t.delulu:1:2")), "expose audited with the calling span");
        let _ = std::fs::remove_dir_all(&state);
    }

    /// The epoch snapshot path over the wire: NodeState reconstructs a snapshot the client checks
    /// locally (spec §4.1); `for_node` binds custody to an existing node.
    ///
    /// Within the window the cached snapshot answers with no round trip — a revocation made after the refresh is not seen
    /// yet (the honest ≤ one-interval bound, spec §4.2) — and once the window lapses the refresh sees it; a stale cache with
    /// a dead broker is DL1401 (fail closed). The window is a wall clock, so the "not seen yet" half counts only where the
    /// test reached it inside the window, measured from before the refresh (the cache is stamped after it); an attempt that
    /// did not is retried with a fresh node. Until 2026-10-21 the daemon's whole SHUTDOWN stood inside the window, and a
    /// Windows runner outlasted it (push run `39569868995`): the stale cache failed closed, as designed, and the test called
    /// that a failure.
    #[test]
    fn epoch_class_over_the_wire_uses_the_cached_snapshot() {
        use std::time::{Duration, Instant};
        const WINDOW_MS: u64 = 250; // the longest window `clamp_epoch_ms` allows
        let state = temp_state("epoch");
        let handle = start_daemon(&state);
        let authority = || {
            Authority::new(
                ["Read"].iter().map(|n| delulu_check::Effect::core_from_name(n).unwrap()),
                delulu_broker::Scopes { fs_read: ["./data".to_string()].into_iter().collect(), ..Default::default() },
            )
        };
        let bind = |node: &str| {
            BrokerClientCustody::for_node(
                state.clone(),
                delulu_broker::GrantId::from_trusted(node.to_string()),
                authority(),
                Some(WINDOW_MS),
            )
        };
        let issue = || match request(&state, ReqBody::Issue(spec(&["Read"]))).unwrap() {
            Response::Issued { node } => node,
            other => panic!("expected Issued, got {other:?}"),
        };

        let (mut witnessed, mut slowest) = (false, Duration::ZERO);
        for _ in 0..5 {
            let node = issue();
            let mut custody = bind(&node);
            let before_refresh = Instant::now();
            assert!(matches!(custody.check(Op::FsRead, Some("./data/x")), CustodyDecision::Allow));
            // Out-of-scope epoch arg denied LOCALLY by the same Snapshot::check the broker uses.
            assert!(matches!(custody.check(Op::FsRead, Some("./elsewhere")), CustodyDecision::Deny(_)));
            let resp = request(&state, ReqBody::Revoke { caller: node.clone(), target: node.clone() }).unwrap();
            assert!(matches!(resp, Response::Revoked { .. }), "{resp:?}");
            let took = before_refresh.elapsed();
            if took >= Duration::from_millis(WINDOW_MS - 50) {
                slowest = slowest.max(took);
                continue; // the window had (nearly) lapsed: this attempt proves nothing either way
            }
            assert!(
                matches!(custody.check(Op::FsRead, Some("./data/x")), CustodyDecision::Allow),
                "within the window the cached snapshot answers — a round trip would have seen the revocation"
            );
            std::thread::sleep(Duration::from_millis(WINDOW_MS + 50)); // let the window lapse
            match custody.check(Op::FsRead, Some("./data/x")) {
                CustodyDecision::Deny(d) => assert_eq!(d.code, "DL1403", "{}", d.message),
                CustodyDecision::Allow => panic!("once the window lapsed, the refresh must see the revocation"),
            }
            witnessed = true;
            break;
        }
        assert!(
            witnessed,
            "no attempt reached its cached check within the {WINDOW_MS} ms window (the slowest took {slowest:?}): the \
             runner was too slow to witness the cache, which says nothing about the custody"
        );

        // A stale cache with a dead broker fails closed.
        let mut custody = bind(&issue());
        assert!(matches!(custody.check(Op::FsRead, Some("./data/x")), CustodyDecision::Allow));
        stop_daemon(&state, handle);
        std::thread::sleep(Duration::from_millis(WINDOW_MS + 50)); // let the window lapse
        match custody.check(Op::FsRead, Some("./data/x")) {
            CustodyDecision::Deny(d) => assert_eq!(d.code, "DL1401"),
            CustodyDecision::Allow => panic!("a stale cache with a dead broker must fail closed"),
        }
        let _ = std::fs::remove_dir_all(&state);
    }

    /// **Acceptance criterion 2 (spec §9), measured.** Epoch class at the spec-default 50 ms
    /// interval: after a revocation, a tight epoch-class check loop observes the denial within one
    /// epoch interval — asserted with the spec-mandated ×3 CI-jitter tolerance (≤ 150 ms). The
    /// deterministic mechanism twin (no clocks) is `delulu-broker`'s
    /// `epoch_op_passes_on_stale_snapshot_then_fails_after_refresh`; this test adds the real-time
    /// measurement over the real transport. The loop is hard-bounded so a regression is a clean
    /// failure, never a hang.
    #[test]
    fn criterion_2_epoch_revocation_latency_within_one_interval_x3() {
        let state = temp_state("criterion2");
        let handle = start_daemon(&state);

        let mut custody = BrokerClientCustody::issue_root(
            state.clone(),
            AuthoritySpec {
                effects: vec!["Read".to_string()],
                fs_read: vec!["./data".to_string()],
                holder_kind: "process".to_string(),
                holder_desc: "criterion2".to_string(),
                ..Default::default()
            },
            None, // the spec DEFAULT epoch interval (50 ms) — the bound under test
        )
        .expect("issue against the live daemon");

        // Prime the epoch cache so the worst case (a snapshot taken the instant before the revoke)
        // is in play — the honest bound is "within one interval," not "immediately."
        assert!(matches!(custody.check(Op::FsRead, Some("./data/x")), CustodyDecision::Allow));

        // Revoke from "another terminal" (a separate connection), then time the tight loop.
        let node = custody.node().as_str().to_string();
        let resp = request(&state, ReqBody::Revoke { caller: node.clone(), target: node }).unwrap();
        assert!(matches!(resp, Response::Revoked { .. }), "{resp:?}");
        let revoked_at = std::time::Instant::now();

        let deadline = revoked_at + std::time::Duration::from_secs(5); // hard bound: fail, don't hang
        let denial = loop {
            match custody.check(Op::FsRead, Some("./data/x")) {
                CustodyDecision::Deny(d) => break d,
                CustodyDecision::Allow => {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "epoch-class op still allowed 5 s after revocation — the epoch refresh is broken"
                    );
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
            }
        };
        let elapsed = revoked_at.elapsed();
        assert_eq!(denial.code, "DL1403", "the denial is the revocation, not a transport error: {}", denial.message);
        assert!(
            elapsed <= std::time::Duration::from_millis(150),
            "criterion 2: revocation must reach the epoch class within one 50 ms interval (×3 CI \
             jitter tolerance = 150 ms); took {elapsed:?}"
        );

        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// RW 4.69: a monitor's question over the wire — its node's state, and the run of each asked node under it, with nothing
    /// about any other node; a revoked node still names its run; more than `MAX_RUNS_ASKED` names are refused in words. And an
    /// answer too large for one frame — a listing whose two descriptions together pass 16 MiB — is refused in words, never a
    /// dropped connection, and the daemon serves on.
    #[test]
    fn a_monitors_question_is_answered_from_the_nodes_it_names() {
        let state = temp_state("runsunder");
        let handle = start_daemon(&state);
        let child = |parent: &str, desc: String| -> String {
            let authority = AuthoritySpec { effects: vec!["Write".to_string()], holder_desc: desc, ..Default::default() };
            match request(&state, ReqBody::Attenuate { parent: parent.to_string(), authority, owner: None }).unwrap() {
                Response::Issued { node } => node,
                other => panic!("attenuate: {other:?}"),
            }
        };
        let Response::Issued { node: top } = request(&state, ReqBody::Issue(spec(&["Write"]))).unwrap() else { panic!("issue") };
        let m = child(&top, "monitor".into());
        let run = child(&m, "a run".into());
        let dev = child(&run, "its device".into());
        let other = child(&top, "someone else".into());
        let ask = |root: &str, nodes: &[&str]| {
            let nodes = nodes.iter().map(|n| n.to_string()).collect();
            match request(&state, ReqBody::RunsUnder { root: root.to_string(), nodes }).unwrap() {
                Response::Runs { state, runs } => {
                    (state, runs.into_iter().collect::<std::collections::HashMap<String, String>>())
                }
                other => panic!("runs under: {other:?}"),
            }
        };
        let (s, runs) = ask(&m, &[&dev, &run, &other, &m, &top, "g_0000000000000000000000000000dead"]);
        assert_eq!(s.as_deref(), Some("live"));
        let want: std::collections::HashMap<String, String> =
            [(dev.clone(), run.clone()), (run.clone(), run.clone()), (m.clone(), m.clone())].into_iter().collect();
        assert_eq!(runs, want, "only the asked nodes under the root, each with its run");
        assert_eq!(ask("g_0000000000000000000000000000dead", &[&run]), (None, std::collections::HashMap::new()), "no such root");
        let Response::Revoked { .. } = request(&state, ReqBody::Revoke { caller: m.clone(), target: run.clone() }).unwrap()
        else {
            panic!("revoke")
        };
        assert_eq!(ask(&run, &[&dev]), (Some("revoked".to_string()), [(dev.clone(), dev.clone())].into_iter().collect()));
        let many = (0..=crate::broker_ipc::MAX_RUNS_ASKED).map(|i| format!("g_{i}")).collect();
        let resp = request(&state, ReqBody::RunsUnder { root: m.clone(), nodes: many }).unwrap();
        assert!(
            matches!(&resp, Response::Error { code, message, .. } if code == "DL1401" && message.contains("ask in parts")),
            "{resp:?}"
        );

        let _ = child(&top, "x".repeat(9 << 20));
        let _ = child(&top, "y".repeat(9 << 20));
        let resp = request(&state, ReqBody::List).unwrap();
        assert!(
            matches!(&resp, Response::Error { code, message, .. } if code == "DL1401" && message.contains("larger than one protocol frame")),
            "an answer past one frame is refused in words: {}",
            format!("{resp:?}").chars().take(300).collect::<String>()
        );
        assert!(matches!(request(&state, ReqBody::Status).unwrap(), Response::Status { .. }), "and the daemon serves on");
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// RW 4.70: the listing in pages. Every page after the first starts past the one before, carries at most
    /// `LIST_PAGE_BYTES` of entries (one entry alone may be larger), and the pages together are `List`'s answer, node for
    /// node — for a tree whose whole listing, here, passes one frame (`List` refused in words). And the CLI's tree, drawn
    /// from the pages, is the daemon's `Tree` text byte for byte: nested nodes, a revoked one, a child of an expired parent,
    /// an authority with scopes, and a description a terminal would act on.
    #[test]
    fn the_listing_comes_in_pages_and_the_clis_tree_is_the_daemons_tree() {
        let state = temp_state("listpage");
        let handle = start_daemon(&state);
        let child = |parent: &str, desc: String, ttl_millis: Option<i64>| -> String {
            let authority = AuthoritySpec {
                effects: vec!["Write".to_string()],
                fs_write: vec!["./out".to_string()],
                holder_kind: "delegate".to_string(),
                holder_desc: desc,
                ttl_millis,
                ..Default::default()
            };
            match request(&state, ReqBody::Attenuate { parent: parent.to_string(), authority, owner: None }).unwrap() {
                Response::Issued { node } => node,
                other => panic!("attenuate: {other:?}"),
            }
        };
        let Response::Issued { node: top } = request(&state, ReqBody::Issue(spec(&["Write"]))).unwrap() else { panic!("issue") };
        let mid = child(&top, "a run".into(), None);
        let _ = child(&mid, "its device\nforged: line \u{1b}[2J".into(), None);
        let gone = child(&top, "revoked".into(), None);
        let _ = child(&gone, "under the revoked".into(), None);
        let Response::Revoked { .. } = request(&state, ReqBody::Revoke { caller: gone.clone(), target: gone }).unwrap() else {
            panic!("revoke")
        };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let short = child(&top, "short-lived".into(), Some(now + 500));
        let _ = child(&short, "a child of the short-lived".into(), None);
        std::thread::sleep(std::time::Duration::from_millis(700));
        let Response::Tree { text } = request(&state, ReqBody::Tree).unwrap() else { panic!("tree") };
        let Response::Listed { nodes } = list_all(&state).unwrap() else { panic!("list_all") };
        assert_eq!(crate::cli::render_tree(&nodes), text, "the CLI draws the daemon's tree");
        assert!(text.contains("[expired]") && text.contains("[revoked@"), "{text}");

        // Past one frame: four 5 MiB descriptions.
        for i in 0..4 {
            let _ = child(&top, format!("{i}").repeat(5 << 20), None);
        }
        let resp = request(&state, ReqBody::List).unwrap();
        assert!(matches!(&resp, Response::Error { code, .. } if code == "DL1401"), "the whole listing is more than one frame");
        let (mut after, mut paged, mut pages) = (None::<String>, Vec::new(), 0);
        loop {
            let Response::ListedPage { nodes, next } = request(&state, ReqBody::ListPage { after: after.clone() }).unwrap()
            else {
                panic!("a page")
            };
            pages += 1;
            assert!(!nodes.is_empty(), "a page carries at least one node");
            assert!(nodes.windows(2).all(|w| w[0].id < w[1].id), "in id order");
            assert!(after.as_deref().is_none_or(|a| nodes[0].id.as_str() > a), "each page starts past the one before");
            let bytes: usize = nodes.iter().map(crate::broker_ipc::encoded_len).sum();
            assert!(nodes.len() == 1 || bytes <= crate::broker_ipc::LIST_PAGE_BYTES, "{} bytes in {} nodes", bytes, nodes.len());
            assert_eq!(next.as_ref(), next.as_ref().and(nodes.last().map(|l| &l.id)), "`next` is the page's last id");
            paged.extend(nodes);
            match next {
                Some(n) => after = Some(n),
                None => break,
            }
        }
        assert!(pages >= 4, "{pages} pages");
        let Response::Listed { nodes: all } = list_all(&state).unwrap() else { panic!("list_all") };
        assert_eq!(paged, all);
        assert_eq!(all.len(), 11, "every node, once");
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// Phase 5j: the `grants list`/`inspect` read surface over the wire — node detail round-trips,
    /// unknown ids fail closed, and revocation state is folded in.
    #[test]
    fn list_and_inspect_over_the_wire() {
        let state = temp_state("list_inspect");
        let handle = start_daemon(&state);

        let resp = request(&state, ReqBody::Issue(spec(&["Write"]))).unwrap();
        let Response::Issued { node: root } = resp else { panic!("expected Issued, got {resp:?}") };
        let child_spec = AuthoritySpec {
            effects: vec!["Write".to_string()],
            fs_write: vec!["./out".to_string()],
            holder_kind: "delegate".to_string(),
            holder_desc: "agent-7".to_string(),
            ..Default::default()
        };
        let resp = request(&state, ReqBody::Attenuate { parent: root.clone(), authority: child_spec, owner: None }).unwrap();
        let Response::Issued { node: child } = resp else { panic!("expected Issued, got {resp:?}") };

        // List: both nodes, sorted by id, with parent linkage.
        let resp = request(&state, ReqBody::List).unwrap();
        let Response::Listed { nodes } = resp else { panic!("expected Listed, got {resp:?}") };
        assert_eq!(nodes.len(), 2);
        assert!(nodes.windows(2).all(|w| w[0].id <= w[1].id), "sorted by id");
        let c = nodes.iter().find(|n| n.id == child).unwrap();
        assert_eq!(c.parent.as_deref(), Some(root.as_str()));
        assert_eq!(c.state, "live");
        assert_eq!(c.holder_desc, "agent-7");
        assert_eq!(c.fs_write, vec!["./out".to_string()]);

        // Inspect an unknown id → fail closed (DL0904), never an empty success.
        let resp = request(&state, ReqBody::Inspect { node: "g_0000000000000000000000000000dead".into() }).unwrap();
        assert!(matches!(&resp, Response::Error { code, .. } if code == "DL0904"), "{resp:?}");

        // Revoke the child; inspect folds the effective state + the revoking seq.
        let resp = request(&state, ReqBody::Revoke { caller: child.clone(), target: child.clone() }).unwrap();
        let Response::Revoked { by_seq, .. } = resp else { panic!("expected Revoked, got {resp:?}") };
        let resp = request(&state, ReqBody::Inspect { node: child }).unwrap();
        let Response::Inspected { node } = resp else { panic!("expected Inspected, got {resp:?}") };
        assert_eq!(node.state, "revoked");
        assert_eq!(node.by_seq, Some(by_seq), "inspect carries the revoking audit seq (spec §4.3)");

        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    // ============================================================================================
    // The Guard (Stage 5 chunk 6, phase 5k) — over-the-wire criteria 1, 2, 3, 9, 10, 11. The
    // in-process daemon uses the fixed test owner code `gow1_testowner000` (see `start_daemon`).
    // ============================================================================================

    const TEST_OWNER: &str = "gow1_testowner000";

    /// RW 4.61 (routine run 18's red team, F5 — reproduced by the head chef): with the chain held by another writer,
    /// `guard bypass on` answered `Ok` and the bypass was in force with no `guard_bypass_on` record — a security
    /// downgrade the chain could not account for. Now it is turned back off and refused DL1401; turning the bypass OFF
    /// (the safe direction) stays in force and says its record was lost.
    #[test]
    fn a_guard_bypass_whose_record_was_lost_does_not_happen() {
        let state = temp_state("lostbypass");
        let handle = start_daemon(&state);
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let on = request(&state, ReqBody::GuardBypass { owner: Some(TEST_OWNER.into()), on: true });
        drop(held);
        let status_after_on = request(&state, ReqBody::GuardStatus);
        // The baseline: with the chain free the bypass turns on, and then off again under a held chain.
        let on_free = request(&state, ReqBody::GuardBypass { owner: Some(TEST_OWNER.into()), on: true });
        let held = log.take_lock().expect("the test holds the chain again");
        let off = request(&state, ReqBody::GuardBypass { owner: Some(TEST_OWNER.into()), on: false });
        drop(held);
        let status_after_off = request(&state, ReqBody::GuardStatus);
        stop_daemon(&state, handle);
        match on {
            Ok(Response::Error { code, message, .. }) => {
                assert_eq!(code, "DL1401", "{message}");
                assert!(message.contains("could not append"), "{message}");
            }
            other => panic!("a bypass whose record was lost must be refused: {other:?}"),
        }
        assert!(
            matches!(status_after_on, Ok(Response::GuardStatus { bypass: false, .. })),
            "and it must not be in force: {status_after_on:?}"
        );
        assert!(matches!(on_free, Ok(Response::Ok)), "the baseline: with the chain free the bypass turns on: {on_free:?}");
        match off {
            Ok(Response::Error { code, message, .. }) => {
                assert_eq!(code, "DL1401", "{message}");
                assert!(message.contains("IS off"), "turning it off stays in force and says the record was lost: {message}");
            }
            other => panic!("a bypass-off whose record was lost must say so: {other:?}"),
        }
        assert!(matches!(status_after_off, Ok(Response::GuardStatus { bypass: false, .. })), "{status_after_off:?}");
    }

    /// RW 4.61's rest (D-V2-115): an answer to an operation whose record was lost — DL1401, saying `says`.
    fn assert_unrecorded(what: &str, answer: &io::Result<Response>, says: &str) {
        match answer {
            Ok(Response::Error { code, message, .. }) => {
                assert_eq!(code, "DL1401", "{what}: {message}");
                assert!(message.contains("could not append"), "{what}: {message}");
                assert!(message.contains(says), "{what} must say `{says}`: {message}");
            }
            other => panic!("{what} whose record was lost must not be answered as done and recorded: {other:?}"),
        }
    }

    /// RW 4.61's rest (D-V2-115): a guard policy edit whose record was lost. One that LOOSENS the guard — a rule's tier
    /// lowered, a rule removed — is undone, in memory and on disk, and refused; one that tightens it — a new rule, a tier
    /// raised — stays in force and says the chain lacks its record.
    #[test]
    fn a_guard_policy_edit_whose_record_was_lost_is_undone_when_it_loosens() {
        let state = temp_state("lostpolicy");
        let handle = start_daemon(&state);
        let set = |pattern: &str, tier: &str| ReqBody::GuardPolicySet {
            owner: Some(TEST_OWNER.into()),
            class: "net".into(),
            pattern: pattern.into(),
            tier: tier.into(),
        };
        // The baseline: with the chain free, two rules are set and recorded.
        let sealed = request(&state, set("api.example.com", "sealed"));
        let warned = request(&state, set("cache.example.com", "warn"));
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        // The tightenings first: each persists the whole policy, so the loosenings, last, are the ones the disk shows.
        let added = request(&state, set("db.example.com", "guarded"));
        let raised = request(&state, set("cache.example.com", "guarded"));
        let lowered = request(&state, set("api.example.com", "warn"));
        let removed = request(
            &state,
            ReqBody::GuardPolicyUnset { owner: Some(TEST_OWNER.into()), class: "net".into(), pattern: "api.example.com".into() },
        );
        drop(held);
        let status = request(&state, ReqBody::GuardStatus);
        stop_daemon(&state, handle);
        assert!(matches!(sealed, Ok(Response::Ok)) && matches!(warned, Ok(Response::Ok)), "the baseline: {sealed:?} {warned:?}");
        assert_unrecorded("a lowered tier", &lowered, "refused");
        assert_unrecorded("a removed rule", &removed, "refused");
        assert_unrecorded("a new rule", &added, "IS in force");
        assert_unrecorded("a raised tier", &raised, "IS in force");
        let Ok(Response::GuardStatus { rules, .. }) = status else { panic!("status: {status:?}") };
        let tier_of = |p: &str| rules.iter().find(|r| r.class == "net" && r.pattern == p).map(|r| r.tier.clone());
        assert_eq!(tier_of("api.example.com").as_deref(), Some("sealed"), "the seal stands: {rules:?}");
        assert_eq!(tier_of("db.example.com").as_deref(), Some("guarded"), "the new rule is in force: {rules:?}");
        assert_eq!(tier_of("cache.example.com").as_deref(), Some("guarded"), "the raised tier is in force: {rules:?}");
        // On disk the same — a restart neither brings back a loosening nor loses a tightening.
        let (on_disk, poisoned) = load_guard_policy(&state);
        assert!(!poisoned);
        let disk_tier = |p: &str| {
            on_disk.rules().iter().find(|r| r.class == delulu_broker::GuardClass::Net && r.pattern == p).map(|r| r.tier)
        };
        assert_eq!(disk_tier("api.example.com"), Some(delulu_broker::GuardTier::Sealed));
        assert_eq!(disk_tier("db.example.com"), Some(delulu_broker::GuardTier::Guarded));
        assert_eq!(disk_tier("cache.example.com"), Some(delulu_broker::GuardTier::Guarded));
    }

    /// RW 4.61's rest (D-V2-115): the approval flow under a lost record. An approval whose record was lost mints no permit
    /// (the request is pending again) and a request is not queued — the chain would hold an approval of nothing it ever
    /// saw asked; a denial and a permit's revocation stay in force and say the chain lacks their records.
    #[test]
    fn a_guard_approval_or_request_whose_record_was_lost_does_not_happen() {
        let state = temp_state("lostapprove");
        let handle = start_daemon(&state);
        let (_r1, asked) = guarded_child(&state);
        let (_r2, late) = guarded_child(&state);
        let (_r3, permitted) = guarded_child(&state);
        let ask = |node: &str| ReqBody::GuardRequest {
            node: node.to_string(),
            uses: vec!["declassify:*".into()],
            why: "call home once".into(),
        };
        let approve = |id: &str| ReqBody::GuardApprove {
            owner: Some(TEST_OWNER.into()),
            id: id.to_string(),
            ttl_millis: None,
            uses: None,
            comment: Some("ok".into()),
        };
        let use_of = |node: &str| ReqBody::Check {
            node: node.to_string(),
            op: "Declassify".into(),
            arg: Some("S".into()),
            url_path: None,
            method: None,
        };
        // The baseline, with the chain free: two requests queued, one approved, its node's use passing.
        let Ok(Response::GuardRequested { id: asked_id, .. }) = request(&state, ask(&asked)) else { panic!("ask") };
        let Ok(Response::GuardRequested { id: permitted_id, .. }) = request(&state, ask(&permitted)) else { panic!("ask") };
        let Ok(Response::GuardApproved { permit_id }) = request(&state, approve(&permitted_id)) else { panic!("approve") };
        let baseline = request(&state, use_of(&permitted));
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let approved = request(&state, approve(&asked_id));
        let late_ask = request(&state, ask(&late));
        let denied =
            request(&state, ReqBody::GuardDeny { owner: Some(TEST_OWNER.into()), id: asked_id.clone(), comment: "no".into() });
        let unpermitted = request(&state, ReqBody::GuardPermitRevoke { owner: Some(TEST_OWNER.into()), id: permit_id.clone() });
        drop(held);
        let pending = request(&state, ReqBody::GuardPending);
        let permits = request(&state, ReqBody::GuardPermits);
        let asked_use = request(&state, use_of(&asked));
        let permitted_use = request(&state, use_of(&permitted));
        stop_daemon(&state, handle);
        assert!(
            matches!(baseline, Ok(Response::Decision { allow: true, .. })),
            "the baseline: an approved use passes: {baseline:?}"
        );
        assert_unrecorded("an approval", &approved, "refused");
        assert_unrecorded("a request", &late_ask, "refused");
        assert_unrecorded("a denial", &denied, "IS denied");
        assert_unrecorded("a permit's revocation", &unpermitted, "IS revoked");
        let Ok(Response::GuardPendingList { requests }) = pending else { panic!("pending: {pending:?}") };
        assert!(requests.iter().all(|r| r.node != late), "no request is queued that the chain lacks: {requests:?}");
        let asked_status = requests.iter().find(|r| r.id == asked_id).map(|r| r.status.clone());
        assert_eq!(asked_status.as_deref(), Some("denied: no"), "the approval undone, the denial in force: {requests:?}");
        assert!(matches!(&permits, Ok(Response::GuardPermitList { permits }) if permits.is_empty()), "no permit: {permits:?}");
        assert!(matches!(asked_use, Ok(Response::Decision { allow: false, .. })), "{asked_use:?}");
        assert!(matches!(permitted_use, Ok(Response::Decision { allow: false, .. })), "{permitted_use:?}");
    }

    /// P9-03 step 3 (D-V2-125) under RW 4.61's rule: with the chain held, a proposal is not filed (an approval of it would
    /// approve something the chain never saw asked) and an approval mints no node — the node withdrawn, the proposal pending
    /// again — while a rejection, the safe direction, stays in force and says the chain lacks its record.
    #[test]
    fn a_proposal_or_its_approval_whose_record_was_lost_does_not_happen() {
        let state = temp_state("lostproposal");
        let handle = start_daemon(&state);
        let wide = |e: &[&str], read: &[&str]| AuthoritySpec {
            effects: e.iter().map(|s| s.to_string()).collect(),
            fs_read: read.iter().map(|s| s.to_string()).collect(),
            holder_kind: "process".into(),
            ..Default::default()
        };
        let Ok(Response::Issued { node: root }) = request(&state, ReqBody::Issue(wide(&["Read", "Write"], &["/a", "/b", "/c"])))
        else {
            panic!("issue")
        };
        let Ok(Response::Issued { node: agent }) =
            request(&state, ReqBody::Attenuate { parent: root.clone(), authority: wide(&["Write"], &[]), owner: None })
        else {
            panic!("attenuate")
        };
        let propose = |path: &str| ReqBody::Propose {
            node: agent.clone(),
            asks: wide(&["Read"], &[path]),
            program: "p.delulu".into(),
            call: "root.fs_read(..)".into(),
            at: "p.delulu:3:5".into(),
            code: "DL0703".into(),
        };
        let approve =
            |id: &str| ReqBody::ProposalApprove { id: id.to_string(), under: root.clone(), owner: None, ttl_millis: None };
        // The baseline, with the chain free: two proposals filed, one of them approved.
        let Ok(Response::Proposed { id: kept, .. }) = request(&state, propose("/a")) else { panic!("propose") };
        let Ok(Response::Proposed { id: other, .. }) = request(&state, propose("/b")) else { panic!("propose") };
        let baseline = request(&state, approve(&other));
        let Ok(Response::Listed { nodes }) = request(&state, ReqBody::List) else { panic!("list") };
        let count = nodes.len();
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let approved = request(&state, approve(&kept));
        let filed = request(&state, propose("/c"));
        drop(held);
        // Read before anything else is filed: a later filing of the same ask would be answered with a leftover's id.
        let after_filing = request(&state, ReqBody::Proposals);
        let Ok(Response::Proposed { id: rejected_id, .. }) = request(&state, propose("/c")) else { panic!("propose") };
        let held = log.take_lock().expect("the test holds the chain again");
        let rejected = request(&state, ReqBody::ProposalReject { id: rejected_id.clone(), reason: "not /c".into() });
        drop(held);
        let list = request(&state, ReqBody::Proposals);
        let Ok(Response::Listed { nodes }) = request(&state, ReqBody::List) else { panic!("list") };
        stop_daemon(&state, handle);
        assert!(matches!(baseline, Ok(Response::Delegated { .. })), "the baseline: an approval delegates: {baseline:?}");
        assert_unrecorded("an approval", &approved, "pending again");
        assert_eq!(nodes.len(), count, "no node is left that the chain did not see approved");
        assert_unrecorded("a proposal", &filed, "nothing filed");
        let Ok(Response::ProposalList { proposals: listed }) = after_filing else { panic!("{after_filing:?}") };
        assert!(listed.iter().all(|p| p.asks.fs_read != ["/c"]), "a proposal the chain never saw asked is not filed: {listed:?}");
        let Ok(Response::ProposalList { proposals }) = list else { panic!("{list:?}") };
        let status = |id: &str| proposals.iter().find(|p| p.id == id).map(|p| (p.status.clone(), p.reason.clone()));
        assert_eq!(status(&kept), Some(("pending".to_string(), None)), "the approval undone: {proposals:?}");
        assert_eq!(status(&rejected_id), Some(("rejected".to_string(), Some("not /c".to_string()))), "{proposals:?}");
        assert_unrecorded("a rejection", &rejected, "IS rejected");
        assert_eq!(proposals.len(), 3, "the proposal filed under a held chain is not on the list: {proposals:?}");
    }

    /// RW 4.61's rest (D-V2-115), F5b: a dead-man's arming whose record was lost is not armed — `armed at seq N` named no
    /// record; and a disarming whose record was lost leaves it armed, since from a disarm on the runs below outlive their
    /// monitor and the chain must say when that began.
    #[test]
    fn a_dead_mans_arming_or_disarming_whose_record_was_lost_does_not_happen() {
        let state = temp_state("lostarm");
        let handle = start_daemon(&state);
        let node = issue(&state);
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let armed = request(&state, ReqBody::ArmDeadman { node: node.clone(), period_ms: 3_600_000 });
        drop(held);
        // The baseline, with the chain free: it arms — which it could not, were the first arming in force.
        let key = arm(&state, &node, 3_600_000);
        let held = log.take_lock().expect("the test holds the chain again");
        let disarmed = request(&state, ReqBody::DisarmDeadman { node: node.clone(), key: key.clone() });
        drop(held);
        let beat = request(&state, ReqBody::Beat { node: node.clone(), key });
        stop_daemon(&state, handle);
        assert_unrecorded("an arming", &armed, "not armed");
        assert_unrecorded("a disarming", &disarmed, "stays armed");
        assert!(matches!(beat, Ok(Response::Ok)), "still armed, it takes a beat: {beat:?}");
    }

    /// RW 4.61's rest (D-V2-115): a redemption whose record was lost neither binds the node nor spends a single-use token;
    /// the same token redeems once the chain is free.
    #[test]
    fn a_redemption_whose_record_was_lost_neither_binds_nor_spends_its_token() {
        let state = temp_state("lostredeem");
        let handle = start_daemon(&state);
        let root = issue(&state);
        let child_spec = AuthoritySpec {
            effects: vec!["Write".to_string()],
            fs_write: vec!["./out".to_string()],
            holder_kind: "delegate".to_string(),
            holder_desc: "agent-1".to_string(),
            ..Default::default()
        };
        let delegated = request(&state, ReqBody::Delegate { parent: root, authority: child_spec, multi: false, owner: None });
        let Ok(Response::Delegated { node: child, token }) = delegated else { panic!("delegate: {delegated:?}") };
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let lost = request(&state, ReqBody::Redeem { token: token.clone(), peer: "pid:held".into() });
        drop(held);
        let inspected = request(&state, ReqBody::Inspect { node: child.clone() });
        let again = request(&state, ReqBody::Redeem { token, peer: "pid:free".into() });
        stop_daemon(&state, handle);
        assert_unrecorded("a redemption", &lost, "refused");
        let Ok(Response::Inspected { node }) = inspected else { panic!("inspect: {inspected:?}") };
        assert_ne!(node.holder_peer, "pid:held", "a refused redemption binds nothing");
        assert!(matches!(&again, Ok(Response::Redeemed { node }) if node == &child), "the token is unspent: {again:?}");
    }

    /// RW 4.61's rest (D-V2-115): a contact receipt whose record was lost does not extend the adopted node's deadline.
    #[test]
    fn a_renewal_whose_record_was_lost_does_not_extend_the_deadline() {
        let state = temp_state("lostrenew");
        let handle = start_daemon(&state);
        let ground = [7u8; 32];
        let anchors = vec![crate::cert_crypto::public_key_hex(&ground)];
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let mut c = delulu_broker::cert::Certificate {
            alg: crate::cert_crypto::ALG_ED25519.to_string(),
            issuer: crate::cert_crypto::public_key_hex(&ground),
            subject: crate::cert_crypto::public_key_hex(&[9u8; 32]),
            parent: delulu_broker::cert::ANCHOR.to_string(),
            not_before: now - 60_000,
            not_after: now + 3_600_000,
            nonce: crate::cert_crypto::fresh_nonce(),
            uplink_ttl_ms: Some(60_000),
            authority: Authority::new([Effect::Write], delulu_broker::Scopes::default()),
            sig: Vec::new(),
        };
        c.sig = crate::cert_crypto::sign(&ground, &c.signing_bytes());
        let adopted = request(&state, ReqBody::Adopt { chain: vec![c.to_wire()], anchors: anchors.clone() });
        let Ok(Response::Adopted { node, ttl_millis: Some(first), .. }) = adopted else { panic!("adopt: {adopted:?}") };
        let mut r = delulu_broker::cert::Receipt {
            alg: crate::cert_crypto::ALG_ED25519.to_string(),
            issuer: crate::cert_crypto::public_key_hex(&ground),
            certificate: c.fingerprint(),
            not_after: now + 600_000,
            nonce: crate::cert_crypto::fresh_nonce(),
            sig: Vec::new(),
        };
        r.sig = crate::cert_crypto::sign(&ground, &r.signing_bytes());
        let renew = || ReqBody::Renew { receipt: r.to_wire(), anchors: anchors.clone() };
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let lost = request(&state, renew());
        drop(held);
        let inspected = request(&state, ReqBody::Inspect { node: node.clone() });
        let again = request(&state, renew());
        stop_daemon(&state, handle);
        assert_unrecorded("a renewal", &lost, "refused");
        let Ok(Response::Inspected { node: info }) = inspected else { panic!("inspect: {inspected:?}") };
        assert_eq!(info.ttl_millis, Some(first), "the deadline stands where adoption put it");
        assert!(matches!(again, Ok(Response::Renewed { ttl_millis, .. }) if ttl_millis == now + 600_000), "{again:?}");
    }

    /// RW 4.61's rest (D-V2-115): a `Secret.map` whose record was lost is refused as an expose is (invariant 26), and its
    /// derivative — named by a counter, so guessable — does not outlive the refusal.
    #[test]
    fn a_secret_map_whose_record_was_lost_leaves_no_derivative() {
        let state = temp_state("lostmap");
        SecretStore::load(state.join("secrets.json")).set("API_KEY", "hunter2").unwrap();
        let handle = start_daemon(&state);
        let resp = request(&state, ReqBody::Issue(spec(&["Write", "Declassify"]))).unwrap();
        let Response::Issued { node } = resp else { panic!("issue: {resp:?}") };
        let map = || ReqBody::SecretMap { node: node.clone(), name: "API_KEY".into(), op: "upper".into(), arg: None };
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let lost = request(&state, map());
        drop(held);
        let guessed = request(&state, ReqBody::Expose { node: node.clone(), name: "s_derived_00000000".into(), span: None });
        let free = request(&state, map());
        stop_daemon(&state, handle);
        assert_unrecorded("a secret map", &lost, "refused");
        assert!(matches!(guessed, Ok(Response::Error { .. })), "the lost map's derivative must not expose: {guessed:?}");
        // The guess was the lost map's own name: the next derivative is the store's second.
        assert!(matches!(&free, Ok(Response::Mapped { name }) if name == "s_derived_00000001"), "{free:?}");
    }

    /// P8-04 step 7's last witness, over the wire: a monitor's quarantine reaches only its own subtree. The broker refuses a
    /// `Quarantine` of a node that is not the caller's own or a descendant — across to a sibling root, or upward from a child
    /// — with `NotRevocable` (DL0904), and both stay live; the same request on the caller's own child is the baseline.
    #[test]
    fn a_quarantine_outside_the_callers_subtree_is_refused() {
        let state = temp_state("qreach");
        let handle = start_daemon(&state);
        let monitor = issue(&state);
        let sibling = issue(&state);
        let child =
            match request(&state, ReqBody::Attenuate { parent: monitor.clone(), authority: spec(&["Write"]), owner: None }) {
                Ok(Response::Issued { node }) => node,
                other => panic!("attenuate: {other:?}"),
            };
        let quarantine = |caller: &str, target: &str| ReqBody::Quarantine {
            caller: caller.into(),
            target: target.into(),
            why: "rule `envelope`".into(),
        };
        let across = request(&state, quarantine(&monitor, &sibling));
        let upward = request(&state, quarantine(&child, &monitor));
        let states = |state: &Path| match request(state, ReqBody::List) {
            Ok(Response::Listed { nodes }) => {
                nodes.into_iter().map(|n| (n.id, n.state)).collect::<std::collections::HashMap<_, _>>()
            }
            other => panic!("list: {other:?}"),
        };
        let before = states(&state);
        let down = request(&state, quarantine(&monitor, &child));
        stop_daemon(&state, handle);
        for (what, answer) in [("across", &across), ("upward", &upward)] {
            assert!(matches!(answer, Ok(Response::Error { code, .. }) if code == "DL0904"), "{what}: {answer:?}");
        }
        assert_eq!(before.get(&sibling).map(String::as_str), Some("live"), "{before:?}");
        assert_eq!(before.get(&monitor).map(String::as_str), Some("live"), "{before:?}");
        assert!(
            matches!(&down, Ok(Response::Revoked { newly_revoked, .. }) if newly_revoked == &vec![child.clone()]),
            "the baseline: its own child: {down:?}"
        );
    }

    /// P8-04's `break-glass` rule (D-V2-116): a break-glass run's use whose record was lost is refused — a break-glass use
    /// that is not recorded does not happen (PS-B-06), and the run refuses itself on this answer.
    #[test]
    fn a_break_glass_run_whose_record_was_lost_is_refused() {
        let state = temp_state("lostbg");
        let handle = start_daemon(&state);
        let node = issue(&state);
        let used = || ReqBody::BreakGlassRun { node: node.clone(), ticket: "ab".repeat(32), relax: "sandbox".into() };
        let free = request(&state, used());
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let lost = request(&state, used());
        drop(held);
        stop_daemon(&state, handle);
        assert!(matches!(free, Ok(Response::Recorded { .. })), "the baseline: recorded when the chain is free: {free:?}");
        assert_unrecorded("a break-glass run's use", &lost, "does not run");
    }

    /// RW 4.61's rest (D-V2-115): a key rotation whose record was lost stays in force — it only kills tokens — and says so.
    #[test]
    fn a_key_rotation_whose_record_was_lost_stays_in_force_and_says_so() {
        let state = temp_state("lostrotate");
        let handle = start_daemon(&state);
        let before = std::fs::read(key_path(&state)).expect("broker.key exists after start");
        let log = delulu_broker::AuditLog::open(audit_dir(&state)).unwrap();
        let held = log.take_lock().expect("the test holds the chain");
        let lost = request(&state, ReqBody::RotateKey);
        drop(held);
        let after = std::fs::read(key_path(&state)).expect("broker.key exists after rotate");
        stop_daemon(&state, handle);
        assert_unrecorded("a key rotation", &lost, "IS rotated");
        assert_ne!(before, after, "the rotation is in force");
    }

    fn declassify_spec(kind: &str) -> AuthoritySpec {
        AuthoritySpec {
            effects: vec!["Declassify".to_string()],
            declassify: vec!["S".to_string()],
            holder_kind: kind.to_string(),
            holder_desc: "guard-test".to_string(),
            ..Default::default()
        }
    }

    /// Criterion 1: a delegated node using guarded authority (declassify) without a permit is DL1410
    /// naming the exact request command. Criterion 2: the ROOT using the same authority passes with
    /// no guard interaction. Criterion 3: the owner code lets the principal mint the guarded slice.
    #[test]
    fn guard_c1_c2_c3_delegated_blocks_root_passes_owner_mints() {
        let state = temp_state("guard_c123");
        let handle = start_daemon(&state);

        // Root with Declassify over `S` (issued directly — root, never gated).
        let resp = request(&state, ReqBody::Issue(declassify_spec("process"))).unwrap();
        let Response::Issued { node: root } = resp else { panic!("issue root: {resp:?}") };

        // Criterion 3 (refusal): delegating the guarded slice WITHOUT the owner code is DL1410.
        let resp = request(
            &state,
            ReqBody::Delegate { parent: root.clone(), authority: declassify_spec("delegate"), multi: false, owner: None },
        )
        .unwrap();
        assert!(matches!(&resp, Response::Error { code, .. } if code == "DL1410"), "mint without owner is DL1410: {resp:?}");

        // Criterion 3 (allow): WITH the owner code the principal mints the slice.
        let resp = request(
            &state,
            ReqBody::Delegate {
                parent: root.clone(),
                authority: declassify_spec("delegate"),
                multi: false,
                owner: Some(TEST_OWNER.to_string()),
            },
        )
        .unwrap();
        let Response::Delegated { node: child, token } = resp else { panic!("owner mint: {resp:?}") };
        let _ = request(&state, ReqBody::Redeem { token, peer: "pid:1".into() }).unwrap();

        // Criterion 1: the delegated child using declassify WITHOUT a permit is DL1410 naming the cmd.
        let resp = request(
            &state,
            ReqBody::Check { node: child.clone(), op: "Declassify".into(), arg: Some("S".into()), url_path: None, method: None },
        )
        .unwrap();
        match resp {
            Response::Decision { allow: false, code, message, .. } => {
                assert_eq!(code.as_deref(), Some("DL1410"));
                let m = message.unwrap();
                // RW 4.65: the narrowest permit for this use is asked for; the rule is named beside it.
                assert!(m.contains(&format!("delulu guard request {child} --use declassify:S --why")), "{m}");
                assert!(m.contains("(rule `declassify:*`: guarded"), "{m}");
            }
            other => panic!("criterion 1: delegated guarded use must be DL1410, got {other:?}"),
        }

        // Criterion 2: the ROOT using the same authority passes with no guard interaction.
        let resp = request(
            &state,
            ReqBody::Check { node: root, op: "Declassify".into(), arg: Some("S".into()), url_path: None, method: None },
        )
        .unwrap();
        assert!(matches!(resp, Response::Decision { allow: true, .. }), "root declassify passes ungated: {resp:?}");

        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// Criterion 9 (over the wire): admin verbs without a valid owner code refuse DL1414; a valid
    /// code succeeds and the edit is reflected in `guard status`.
    #[test]
    fn guard_c9_admin_verbs_need_the_owner_code() {
        let state = temp_state("guard_c9");
        let handle = start_daemon(&state);

        // Wrong owner → DL1414.
        let resp = request(
            &state,
            ReqBody::GuardPolicySet {
                owner: Some("wrong".into()),
                class: "net".into(),
                pattern: "*".into(),
                tier: "guarded".into(),
            },
        )
        .unwrap();
        assert!(matches!(&resp, Response::Error { code, .. } if code == "DL1414"), "{resp:?}");
        // Missing owner → DL1414.
        let resp = request(&state, ReqBody::GuardBypass { owner: None, on: true }).unwrap();
        assert!(matches!(&resp, Response::Error { code, .. } if code == "DL1414"), "{resp:?}");

        // Right owner → Ok, and the rule shows up in status (a read verb, no owner).
        let resp = request(
            &state,
            ReqBody::GuardPolicySet {
                owner: Some(TEST_OWNER.into()),
                class: "net".into(),
                pattern: "*".into(),
                tier: "guarded".into(),
            },
        )
        .unwrap();
        assert!(matches!(resp, Response::Ok), "{resp:?}");
        let resp = request(&state, ReqBody::GuardStatus).unwrap();
        let Response::GuardStatus { rules, .. } = resp else { panic!("status: {resp:?}") };
        assert!(rules.iter().any(|r| r.class == "net" && r.pattern == "*" && r.tier == "guarded"), "{rules:?}");

        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// Criterion 10 (over the wire): a corrupt guard policy store poisons the guard — guarded classes
    /// refuse; ungated authority is unaffected.
    #[test]
    fn guard_c10_corrupt_store_is_fail_closed() {
        let state = temp_state("guard_c10");
        // Corrupt the store BEFORE the daemon loads it (the daemon loads at startup, like secrets).
        std::fs::write(state.join("guard.json"), "{ not valid json at all ]").unwrap();
        let handle = start_daemon(&state);

        // A root holding Declassify + Write; delegate a child (owner mints the guarded declassify).
        let mut spec = declassify_spec("process");
        spec.effects.push("Write".to_string());
        spec.fs_write = vec!["./out".to_string()];
        let resp = request(&state, ReqBody::Issue(spec.clone())).unwrap();
        let Response::Issued { node: root } = resp else { panic!("issue: {resp:?}") };
        let mut child_spec = spec.clone();
        child_spec.holder_kind = "delegate".into();
        let resp = request(
            &state,
            ReqBody::Delegate { parent: root, authority: child_spec, multi: false, owner: Some(TEST_OWNER.into()) },
        )
        .unwrap();
        let Response::Delegated { node: child, token } = resp else { panic!("delegate: {resp:?}") };
        let _ = request(&state, ReqBody::Redeem { token, peer: "pid:1".into() }).unwrap();

        // Guarded (declassify) refuses even when poisoned; ungated (fs_write) is unaffected.
        let resp = request(
            &state,
            ReqBody::Check { node: child.clone(), op: "Declassify".into(), arg: Some("S".into()), url_path: None, method: None },
        )
        .unwrap();
        assert!(
            matches!(&resp, Response::Decision { allow: false, code, .. } if code.as_deref() == Some("DL1410")),
            "poisoned guarded refuses: {resp:?}"
        );
        let resp = request(
            &state,
            ReqBody::Check { node: child, op: "FsWrite".into(), arg: Some("./out/x".into()), url_path: None, method: None },
        )
        .unwrap();
        assert!(matches!(resp, Response::Decision { allow: true, .. }), "ungated unaffected: {resp:?}");
        // `guard status` reports the poison.
        let resp = request(&state, ReqBody::GuardStatus).unwrap();
        assert!(matches!(resp, Response::GuardStatus { poisoned: true, .. }), "{resp:?}");

        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// Criterion 11 (over the wire, client routing): a GUARDED epoch-class op (fs_read set guarded)
    /// validates SYNCHRONOUSLY through the client — a refused delegated FsRead is DL1410, proving it
    /// did not ride the cached snapshot (which cannot consult permits). Ungated fs_read still uses
    /// the epoch cache (the existing epoch tests are unchanged).
    #[test]
    fn guard_c11_guarded_epoch_op_validates_synchronously() {
        use crate::broker_client::BrokerClientCustody;
        let state = temp_state("guard_c11");
        let handle = start_daemon(&state);

        // Guard fs_read (an epoch-class axis) — owner-gated policy edit.
        let resp = request(
            &state,
            ReqBody::GuardPolicySet {
                owner: Some(TEST_OWNER.into()),
                class: "fs_read".into(),
                pattern: "*".into(),
                tier: "guarded".into(),
            },
        )
        .unwrap();
        assert!(matches!(resp, Response::Ok));

        // Root with Read/fs_read; delegate a child (owner mints the now-guarded fs_read slice).
        let root_spec = AuthoritySpec {
            effects: vec!["Read".to_string()],
            fs_read: vec!["./data".to_string()],
            holder_kind: "process".into(),
            holder_desc: "c11".into(),
            ..Default::default()
        };
        let resp = request(&state, ReqBody::Issue(root_spec.clone())).unwrap();
        let Response::Issued { node: root } = resp else { panic!("issue: {resp:?}") };
        let mut child_spec = root_spec.clone();
        child_spec.holder_kind = "delegate".into();
        let resp = request(
            &state,
            ReqBody::Delegate { parent: root, authority: child_spec, multi: false, owner: Some(TEST_OWNER.into()) },
        )
        .unwrap();
        let Response::Delegated { node: child, token } = resp else { panic!("delegate: {resp:?}") };
        let _ = request(&state, ReqBody::Redeem { token, peer: "pid:1".into() }).unwrap();

        // The client binds to the delegated node; a FsRead (epoch class) is routed synchronously
        // because fs_read is guarded, so it is refused DL1410 (never a stale snapshot allow).
        let authority = Authority::new(
            ["Read"].iter().map(|n| delulu_check::Effect::core_from_name(n).unwrap()),
            delulu_broker::Scopes { fs_read: ["./data".to_string()].into_iter().collect(), ..Default::default() },
        );
        let mut custody =
            BrokerClientCustody::for_node(state.clone(), delulu_broker::GrantId::from_trusted(child), authority, Some(250));
        match custody.check(Op::FsRead, Some("./data/x")) {
            CustodyDecision::Deny(d) => {
                assert_eq!(d.code, "DL1410", "guarded epoch op routed synchronously and blocked: {}", d.message)
            }
            CustodyDecision::Allow => panic!("criterion 11: a guarded epoch op must not ride the snapshot"),
        }

        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    // ============================================================================================
    // The Guard — phase 5l approvals: criteria 4, 5, 6 over the wire + audit verify + restart.
    // ============================================================================================

    /// Set up a root with Declassify over `S` and a delegated child minted with the owner code.
    fn guarded_child(state: &Path) -> (String, String) {
        let resp = request(state, ReqBody::Issue(declassify_spec("process"))).unwrap();
        let Response::Issued { node: root } = resp else { panic!("issue: {resp:?}") };
        let resp = request(
            state,
            ReqBody::Delegate {
                parent: root.clone(),
                authority: declassify_spec("delegate"),
                multi: false,
                owner: Some(TEST_OWNER.to_string()),
            },
        )
        .unwrap();
        let Response::Delegated { node: child, token } = resp else { panic!("delegate: {resp:?}") };
        let _ = request(state, ReqBody::Redeem { token, peer: "pid:1".into() }).unwrap();
        (root, child)
    }

    /// Criterion 4: block → request (with why) → approve (with comment) → the retried use succeeds;
    /// the audit chain shows the whole sequence and `audit verify` stays green. Criterion 5: a second
    /// request → deny → the retried use is DL1412 carrying the comment VERBATIM.
    #[test]
    fn guard_c4_c5_request_approve_deny_and_audit_verifies() {
        let state = temp_state("guard_c45");
        let handle = start_daemon(&state);
        let (_root, child) = guarded_child(&state);

        // Block.
        let resp = request(
            &state,
            ReqBody::Check { node: child.clone(), op: "Declassify".into(), arg: Some("S".into()), url_path: None, method: None },
        )
        .unwrap();
        assert!(matches!(&resp, Response::Decision { allow: false, code, .. } if code.as_deref() == Some("DL1410")));

        // Request (with why).
        let resp = request(
            &state,
            ReqBody::GuardRequest { node: child.clone(), uses: vec!["declassify:*".into()], why: "call home once".into() },
        )
        .unwrap();
        let Response::GuardRequested { id, .. } = resp else { panic!("request: {resp:?}") };
        // A retried use is DL1411 carrying the id.
        let resp = request(
            &state,
            ReqBody::Check { node: child.clone(), op: "Declassify".into(), arg: Some("S".into()), url_path: None, method: None },
        )
        .unwrap();
        assert!(
            matches!(&resp, Response::Decision { allow: false, code, message, .. } if code.as_deref() == Some("DL1411") && message.as_ref().unwrap().contains(&id))
        );

        // Approve (with comment) → the retried use succeeds.
        let resp = request(
            &state,
            ReqBody::GuardApprove {
                owner: Some(TEST_OWNER.into()),
                id: id.clone(),
                ttl_millis: None,
                uses: None,
                comment: Some("ok, once".into()),
            },
        )
        .unwrap();
        assert!(matches!(resp, Response::GuardApproved { .. }), "{resp:?}");
        let resp = request(
            &state,
            ReqBody::Check { node: child.clone(), op: "Declassify".into(), arg: Some("S".into()), url_path: None, method: None },
        )
        .unwrap();
        assert!(matches!(resp, Response::Decision { allow: true, .. }), "approved use succeeds: {resp:?}");

        // Criterion 5: deny path — a SECOND request, denied, then the retried use is DL1412 verbatim.
        // (Use a fresh delegated node so the existing permit does not honor it.)
        let (_r2, child2) = guarded_child(&state);
        let resp = request(
            &state,
            ReqBody::GuardRequest { node: child2.clone(), uses: vec!["declassify:*".into()], why: "please".into() },
        )
        .unwrap();
        let Response::GuardRequested { id: id2, .. } = resp else { panic!("request2: {resp:?}") };
        let resp = request(
            &state,
            ReqBody::GuardDeny { owner: Some(TEST_OWNER.into()), id: id2, comment: "denied: too broad for an agent".into() },
        )
        .unwrap();
        assert!(matches!(resp, Response::Ok), "{resp:?}");
        let resp = request(
            &state,
            ReqBody::Check { node: child2, op: "Declassify".into(), arg: Some("S".into()), url_path: None, method: None },
        )
        .unwrap();
        match resp {
            Response::Decision { allow: false, code, message, .. } => {
                assert_eq!(code.as_deref(), Some("DL1412"));
                assert!(message.unwrap().contains("denied: too broad for an agent"), "DL1412 carries the comment verbatim");
            }
            other => panic!("denied use must be DL1412: {other:?}"),
        }

        stop_daemon(&state, handle);
        // The whole daemon-written audit chain verifies, and it shows the guard event kinds.
        let stats = delulu_broker::verify(state.join("audit")).expect("guard audit chain verifies");
        assert!(stats.records >= 8, "block+request+approve+use+deny recorded: {stats:?}");
        let actions: std::collections::BTreeSet<String> =
            delulu_broker::tail(state.join("audit"), 100).unwrap().into_iter().map(|r| r.action).collect();
        for a in ["guard_block", "guard_request", "guard_approve", "guard_permit_use", "guard_deny"] {
            assert!(actions.contains(a), "audit shows `{a}`: {actions:?}");
        }
        let _ = std::fs::remove_dir_all(&state);
    }

    /// Criterion 6 (over the wire): a `sealed` rule refuses DL1413 even with a pre-existing approved
    /// permit, and under bypass. The permit is minted the only way one can now exist for a
    /// later-sealed class — while it was still `guarded` (F-CUSTODY-1 closed the approve-while-sealed
    /// route); this is the realistic inert-permit case where an approval predates the seal.
    #[test]
    fn guard_c6_sealed_refuses_with_permit_and_under_bypass() {
        let state = temp_state("guard_c6");
        let handle = start_daemon(&state);
        // Start GUARDED so a permit can be minted through the normal request/approve flow.
        request(
            &state,
            ReqBody::GuardPolicySet {
                owner: Some(TEST_OWNER.into()),
                class: "fs_write".into(),
                pattern: "*".into(),
                tier: "guarded".into(),
            },
        )
        .unwrap();
        // Root + delegated child.
        let root_spec = AuthoritySpec {
            effects: vec!["Write".into()],
            fs_write: vec!["./out".into()],
            holder_kind: "process".into(),
            holder_desc: "c6".into(),
            ..Default::default()
        };
        let Response::Issued { node: root } = request(&state, ReqBody::Issue(root_spec.clone())).unwrap() else { panic!() };
        let mut child_spec = root_spec.clone();
        child_spec.holder_kind = "delegate".into();
        let Response::Delegated { node: child, token } = request(
            &state,
            ReqBody::Delegate { parent: root, authority: child_spec, multi: false, owner: Some(TEST_OWNER.into()) },
        )
        .unwrap() else {
            panic!()
        };
        let _ = request(&state, ReqBody::Redeem { token, peer: "pid:1".into() }).unwrap();

        // Mint a permit for fs_write:* while guarded…
        let Response::GuardRequested { id, .. } = request(
            &state,
            ReqBody::GuardRequest { node: child.clone(), uses: vec!["fs_write:*".into()], why: "want it".into() },
        )
        .unwrap() else {
            panic!("a guarded request is accepted")
        };
        request(
            &state,
            ReqBody::GuardApprove { owner: Some(TEST_OWNER.into()), id, ttl_millis: None, uses: None, comment: None },
        )
        .unwrap();
        // …the permit works while guarded…
        let resp = request(
            &state,
            ReqBody::Check {
                node: child.clone(),
                op: "FsWrite".into(),
                arg: Some("./out/x".into()),
                url_path: None,
                method: None,
            },
        )
        .unwrap();
        assert!(matches!(&resp, Response::Decision { allow: true, .. }), "permit works while guarded: {resp:?}");

        // …now SEAL it: the pre-existing permit is inert, sealed refuses DL1413…
        request(
            &state,
            ReqBody::GuardPolicySet {
                owner: Some(TEST_OWNER.into()),
                class: "fs_write".into(),
                pattern: "*".into(),
                tier: "sealed".into(),
            },
        )
        .unwrap();
        let resp = request(
            &state,
            ReqBody::Check {
                node: child.clone(),
                op: "FsWrite".into(),
                arg: Some("./out/x".into()),
                url_path: None,
                method: None,
            },
        )
        .unwrap();
        assert!(
            matches!(&resp, Response::Decision { allow: false, code, .. } if code.as_deref() == Some("DL1413")),
            "sealed with permit: {resp:?}"
        );
        // …and under bypass.
        request(&state, ReqBody::GuardBypass { owner: Some(TEST_OWNER.into()), on: true }).unwrap();
        let resp = request(
            &state,
            ReqBody::Check { node: child, op: "FsWrite".into(), arg: Some("./out/x".into()), url_path: None, method: None },
        )
        .unwrap();
        assert!(
            matches!(&resp, Response::Decision { allow: false, code, .. } if code.as_deref() == Some("DL1413")),
            "sealed under bypass: {resp:?}"
        );

        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// DEADMAN-1 (Unix): the dead-man watchdog's authority probe must FAIL CLOSED, not block, against
    /// a broker that accepted the connection but never answered (one hung by IPC-1). `request_timed`
    /// bounds the read, so it returns `Err` within ~the timeout — the probe then maps that to
    /// `AuthorityState::Dead` and the device parks. Self-falsifying: with the unbounded `request` the
    /// read would block until the hung acceptor closes (~2 s here), busting the `< 1 s` bound below;
    /// this platform is where the fail-open actually lived (Windows already bounded it at connect time).
    #[cfg(unix)]
    #[test]
    fn request_timed_fails_closed_on_a_broker_that_accepts_but_never_answers() {
        use std::os::unix::net::UnixListener;
        let state = temp_state("hung_broker");
        std::fs::create_dir_all(&state).unwrap();
        // A raw listener on the broker socket path that ACCEPTS one connection and then just sits —
        // models a broker wedged by IPC-1 (it accepted the probe but is blocked elsewhere).
        let listener = UnixListener::bind(state.join("broker.sock")).unwrap();
        let acceptor = std::thread::spawn(move || {
            if let Ok((_s, _)) = listener.accept() {
                std::thread::sleep(std::time::Duration::from_secs(2)); // hold it "hung"
            }
        });
        let start = std::time::Instant::now();
        let r = request_timed(&state, ReqBody::Status, std::time::Duration::from_millis(300));
        let elapsed = start.elapsed();
        assert!(r.is_err(), "a broker that never answers must fail closed (Err), not block");
        assert!(
            elapsed < std::time::Duration::from_secs(1),
            "request_timed must return within ~its bound, not block on the hung broker: {elapsed:?}"
        );
        let _ = acceptor.join();
        let _ = std::fs::remove_dir_all(&state);
    }

    /// **ESTOP-QUEUE-1's words: a broker that accepted the request and did not answer in time is RUNNING.** Before,
    /// every DL1401 told its operator to "start it with `delulu broker start`", and `broker status` said "broker not
    /// running" — F4's e-stop, queued behind a held chain, sent its operator after a broker that was never missing.
    /// Such a one is pointed at its `broker.log`, which names each late answer; a missing broker is still told to start.
    #[cfg(unix)]
    #[test]
    fn a_silent_broker_is_said_to_be_running_and_a_missing_one_to_be_started() {
        use std::os::unix::net::UnixListener;
        let state = temp_state("silent_words");
        let listener = UnixListener::bind(state.join("broker.sock")).unwrap();
        let acceptor = std::thread::spawn(move || {
            if let Ok((_s, _)) = listener.accept() {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        });
        let silent = request_timed(&state, ReqBody::Status, std::time::Duration::from_millis(300)).expect_err("silent");
        let _ = acceptor.join();
        let none = temp_state("missing_words");
        let missing = request_timed(&none, ReqBody::Status, std::time::Duration::from_millis(300)).expect_err("missing");
        let said = |e: &io::Error| {
            let detail = crate::cli::broker_unreachable_detail(e);
            format!("{detail} — {}", crate::cli::broker_unreachable_advice(&detail))
        };
        let (silent_said, missing_said) = (said(&silent), said(&missing));
        assert!(silent_said.contains("broker.log") && !silent_said.contains("broker start"), "{silent_said}");
        assert!(
            missing_said.contains("start it with `delulu broker start`") && !missing_said.contains("broker.log"),
            "{missing_said}"
        );
        let absent = "broker not running (nothing to stop)".to_string();
        let silent_verb = not_answered(&state, &silent, absent.clone());
        assert!(silent_verb.starts_with("broker did not answer") && silent_verb.contains("broker.log"), "{silent_verb}");
        assert_eq!(not_answered(&none, &missing, absent.clone()), absent);
        let _ = std::fs::remove_dir_all(&state);
        let _ = std::fs::remove_dir_all(&none);
    }

    /// FRAME-DRIP-1 (RW 4.32's per-frame deadline): the serve loop is one connection at a time, and its
    /// comment promised that a client which "dribbles a partial frame is dropped" after five seconds, so
    /// it cannot deny every other custody operation — the operator's e-stop revoke among them. The bound
    /// was on each READ, so a client sending one byte every two seconds was never dropped: red on
    /// `ccc5d77`, a `Status` behind the dribbler answered only when the dribbler stopped (~24 s) — on
    /// Windows, where a busy pipe refuses a second client, it was refused for as long (`witness.yml`
    /// `36651089599`). The whole request is now owed within the bound of its connection's acceptance.
    #[test]
    fn a_client_that_dribbles_its_request_cannot_hold_the_serve_loop() {
        use std::io::Write as _;
        let state = temp_state("dribble");
        let handle = start_daemon(&state);
        let (sent, began) = std::sync::mpsc::channel();
        let dribbler = std::thread::spawn({
            let state = state.clone();
            move || {
                let mut conn = broker_transport::connect(&state).expect("the dribbler connects");
                // A frame that claims 1,000 bytes, then its body one byte at a time — each well inside
                // the five-second read bound — for up to 24 s, or until the broker hangs up.
                let dropped = conn.write_all(&1000u32.to_le_bytes()).and_then(|_| conn.flush()).is_err();
                sent.send(()).unwrap();
                let t = std::time::Instant::now();
                if dropped {
                    return t.elapsed();
                }
                while t.elapsed() < std::time::Duration::from_secs(24) {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    if conn.write_all(&[0xa0]).and_then(|_| conn.flush()).is_err() {
                        break;
                    }
                }
                t.elapsed()
            }
        });
        began.recv().unwrap();
        // Let the serve loop accept the dribbler and start reading it before the operator asks.
        std::thread::sleep(std::time::Duration::from_millis(300));
        let t = std::time::Instant::now();
        // On Unix a second client waits in the socket's backlog; on Windows a busy pipe refuses it
        // after a second (`broker_transport::connect`), so the operator asks again. Either way it is
        // answered only once the serve loop is free of the dribbler (red on Windows too: refused
        // until this loop gave up).
        let answered = loop {
            match request(&state, ReqBody::Status) {
                Err(_) if t.elapsed() < std::time::Duration::from_secs(14) => {
                    std::thread::sleep(std::time::Duration::from_millis(100))
                }
                other => break other,
            }
        };
        let waited = t.elapsed();
        assert!(matches!(answered, Ok(Response::Status { .. })), "{answered:?} after {waited:?}");
        assert!(
            waited < std::time::Duration::from_secs(14),
            "a request behind a dribbling client waited {waited:?}: the dribbler held the serve loop"
        );
        let _ = dribbler.join();
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// RW 4.40 (the red-team pass on FRAME-DRIP-1, F4): the serve loop read one connection at a time, each
    /// owed its request within five seconds — so N clients that connected and said nothing delayed every
    /// client behind them by about 5·N s (twelve held `broker status` 61.5 s; the e-stop's revoke waits
    /// behind them the same way). A silent connection must cost the clients behind it nothing.
    #[test]
    fn silent_connections_do_not_queue_the_clients_behind_them() {
        let state = temp_state("silent_queue");
        let handle = start_daemon(&state);
        // Six silent clients: connected, never a byte. Held open until the end of the test.
        let silent: Vec<_> = (0..6).filter_map(|_| broker_transport::connect(&state).ok()).collect();
        assert_eq!(silent.len(), 6, "every silent client connected");
        std::thread::sleep(std::time::Duration::from_millis(300));
        let t = std::time::Instant::now();
        // On Windows a busy pipe refuses a client after a second (`broker_transport::connect`): ask again.
        let answered = loop {
            match request(&state, ReqBody::Status) {
                Err(_) if t.elapsed() < std::time::Duration::from_secs(40) => {
                    std::thread::sleep(std::time::Duration::from_millis(100))
                }
                other => break other,
            }
        };
        let waited = t.elapsed();
        assert!(matches!(answered, Ok(Response::Status { .. })), "{answered:?} after {waited:?}");
        assert!(
            waited < std::time::Duration::from_secs(3),
            "a request behind six silent connections waited {waited:?}: they queued it"
        );
        drop(silent);
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// RW 4.39: one class of drop — a client whose request never arrived whole — was logged three ways: the
    /// frame deadline's words, the OS's "Resource temporarily unavailable (os error 11)" for a read deadline,
    /// and the standard library's "failed to fill whole buffer" for a client that hung up mid-request. The log
    /// is read by a person after the fact: each way a request fails to arrive is said once, in its own words.
    #[test]
    fn a_dropped_request_is_logged_in_words_that_say_what_the_client_did() {
        let slow = io::Error::new(
            io::ErrorKind::TimedOut,
            delulu_runtime::channel::FrameTooSlow { within: std::time::Duration::from_secs(5) },
        );
        #[cfg(unix)]
        let silent = io::Error::from_raw_os_error(libc::EAGAIN);
        #[cfg(not(unix))]
        let silent = io::Error::from(io::ErrorKind::TimedOut);
        let gone = io::Error::from(io::ErrorKind::UnexpectedEof);
        let bad = io::Error::new(io::ErrorKind::InvalidData, "the frame carries 70 byte(s) after its value");
        let said: Vec<String> = [&slow, &silent, &gone, &bad].iter().map(|e| dropped_because(e)).collect();
        for (s, words) in said.iter().zip([
            "did not send its whole request within",
            "sent nothing for",
            "closed the connection before its request was whole",
            "was not a request this broker reads",
        ]) {
            assert!(s.contains(words), "`{s}` should say `{words}`");
            assert!(!s.contains("os error") && !s.contains("failed to fill"), "the OS's or the library's words: `{s}`");
        }
    }

    /// RW 4.40's own bound (the head chef's re-read of `8754e40`): a reader counted only while it READ, not
    /// while it waited to hand its whole request to a busy handler — so a flood of complete requests behind
    /// one the handler is still answering grew a thread per connection, without bound. Every reader is
    /// counted until its request is handed over, and a connection past the bound is dropped at once.
    /// Measured on Linux, by the process's own thread count.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_flood_of_whole_requests_behind_a_busy_handler_grows_no_thread_past_the_bound() {
        let threads = || {
            std::fs::read_to_string("/proc/self/status")
                .ok()
                .and_then(|s| s.lines().find_map(|l| l.strip_prefix("Threads:").map(|n| n.trim().parse::<usize>().ok())))
                .flatten()
                .expect("the kernel says how many threads this process has")
        };
        let state = temp_state("flood");
        let handle = start_daemon(&state);
        // Hold the one handler: a large answer its client never reads, written within REPLY-HOLD-1's bound.
        let (_root, child) = guarded_child(&state);
        let why = "w".repeat(4 * 1024 * 1024);
        let resp = request(&state, ReqBody::GuardRequest { node: child, uses: vec!["declassify:*".into()], why }).unwrap();
        assert!(matches!(resp, Response::GuardRequested { .. }), "{resp:?}");
        let mut holder = broker_transport::connect(&state).expect("the holder connects");
        write_frame(&mut holder, &Request::new(ReqBody::GuardPending)).expect("the holder asks");
        std::thread::sleep(std::time::Duration::from_millis(300));
        let before = threads();
        // Three hundred clients, each a whole `Status`, none reading its answer.
        let mut flood = Vec::new();
        for _ in 0..300 {
            if let Ok(mut c) = broker_transport::connect(&state) {
                if write_frame(&mut c, &Request::new(ReqBody::Status)).is_ok() {
                    flood.push(c);
                }
            }
        }
        let mut peak = before;
        for _ in 0..20 {
            peak = peak.max(threads());
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            peak <= before + 64 + 4,
            "{} whole requests behind a busy handler grew this process from {before} to {peak} threads",
            flood.len()
        );
        drop(flood);
        drop(holder);
        // The flood's readers hand their requests over and end; until they have, a new connection past the
        // bound is dropped (fail closed) — so the daemon is asked until it answers, then stopped.
        let t = std::time::Instant::now();
        while request(&state, ReqBody::Status).is_err() && t.elapsed() < std::time::Duration::from_secs(30) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// RW 4.35 (the red-team pass on FRAME-DRIP-1, F2): a client that asks for an answer larger than the
    /// transport holds and never reads it held the single-connection serve loop in its reply write — the
    /// e-stop's revoke behind it. `GuardRequest` needs no credential and takes any `why`, so any same-user
    /// client can make `GuardPending`'s answer large. The reply, like the request, is owed within a bound.
    #[test]
    fn a_client_that_never_reads_its_answer_cannot_hold_the_serve_loop() {
        reply_unread_by(&temp_state("unread"), None);
    }

    /// The same, for a client that reads its answer slowly — 32 KiB every half second, so every write
    /// makes progress within its own deadline and the whole answer would take about a minute: a deadline on
    /// each write alone would let it hold the loop, so the whole reply is bounded.
    #[test]
    fn a_client_that_reads_its_answer_slowly_cannot_hold_the_serve_loop() {
        reply_unread_by(&temp_state("slow"), Some(std::time::Duration::from_millis(500)));
    }

    /// A pending request whose `why` makes `GuardPending`'s answer far larger than any socket's or pipe's
    /// buffer; a client asks for it and then reads 32 KiB of it every `pace` (never, if `None`); the
    /// operator's `Status` behind it must be answered.
    fn reply_unread_by(state: &Path, pace: Option<std::time::Duration>) {
        use std::io::Read as _;
        let handle = start_daemon(state);
        let (_root, child) = guarded_child(state);
        let why = "w".repeat(4 * 1024 * 1024);
        let resp = request(state, ReqBody::GuardRequest { node: child, uses: vec!["declassify:*".into()], why }).unwrap();
        assert!(matches!(resp, Response::GuardRequested { .. }), "{resp:?}");
        let (asked, began) = std::sync::mpsc::channel();
        let reader = std::thread::spawn({
            let state = state.to_path_buf();
            move || {
                let mut conn = broker_transport::connect(&state).expect("the client connects");
                write_frame(&mut conn, &Request::new(ReqBody::GuardPending)).expect("the client asks");
                asked.send(()).unwrap();
                let t = std::time::Instant::now();
                let mut chunk = vec![0u8; 32 * 1024];
                while t.elapsed() < std::time::Duration::from_secs(24) {
                    match pace {
                        None => std::thread::sleep(std::time::Duration::from_millis(500)),
                        Some(p) => {
                            std::thread::sleep(p);
                            if !matches!(conn.read(&mut chunk), Ok(n) if n > 0) {
                                break;
                            }
                        }
                    }
                }
            }
        });
        began.recv().unwrap();
        // Let the serve loop take the request and start writing its answer before the operator asks.
        std::thread::sleep(std::time::Duration::from_millis(500));
        let t = std::time::Instant::now();
        // On Windows a busy pipe refuses a second client after a second, so the operator asks again.
        let answered = loop {
            match request(state, ReqBody::Status) {
                Err(_) if t.elapsed() < std::time::Duration::from_secs(14) => {
                    std::thread::sleep(std::time::Duration::from_millis(100))
                }
                other => break other,
            }
        };
        let waited = t.elapsed();
        assert!(matches!(answered, Ok(Response::Status { .. })), "{answered:?} after {waited:?}");
        assert!(
            waited < std::time::Duration::from_secs(14),
            "a request behind a client that does not read its answer waited {waited:?}: it held the serve loop"
        );
        let _ = reader.join();
        stop_daemon(state, handle);
        let _ = std::fs::remove_dir_all(state);
    }

    /// Invariant 27 — an unreachable broker makes every effectful op DL1401, "fast (bounded, never a
    /// hang)" — for a broker that accepted and never answered. Only the dead-man's probe
    /// (`request_timed`, DEADMAN-1) bounded its read; `request`, which every daemon-mode custody op and
    /// every operator command uses, waited for as long as the broker held the connection: red on
    /// `66d7a34`, 40 s — the acceptor's whole hold. Now it answers in words within its bound.
    #[cfg(unix)]
    #[test]
    fn request_fails_closed_in_words_on_a_broker_that_accepts_but_never_answers() {
        use std::os::unix::net::UnixListener;
        let state = temp_state("mute_broker");
        let listener = UnixListener::bind(state.join("broker.sock")).unwrap();
        let (release, held) = std::sync::mpsc::channel::<()>();
        let acceptor = std::thread::spawn(move || {
            if let Ok((_s, _)) = listener.accept() {
                let _ = held.recv_timeout(std::time::Duration::from_secs(40));
            }
        });
        let start = std::time::Instant::now();
        let r = request(&state, ReqBody::Status);
        let waited = start.elapsed();
        let _ = release.send(());
        let _ = acceptor.join();
        let e = r.expect_err("a broker that never answers is an error, not an answer");
        assert!(waited < std::time::Duration::from_secs(25), "request waited {waited:?} on a broker that never answered");
        assert!(e.to_string().contains("did not answer within"), "in words, not the OS's: {e}");
        let _ = std::fs::remove_dir_all(&state);
    }

    /// The red-team pass on FRAME-DRIP-1 (F1): `request_timed` bounded each READ, so whatever answers on
    /// the broker's socket, sending its reply one byte at a time inside the dead-man probe's bound, kept
    /// the probe waiting — the pass's e-stop printed "revoked" while the arm kept moving. Red on
    /// `66d7a34`: 6 s of dribble against a 1 s bound. The whole answer is now owed within the bound.
    #[cfg(unix)]
    #[test]
    fn request_timed_bounds_the_whole_answer_not_each_read() {
        use std::io::Write as _;
        use std::os::unix::net::UnixListener;
        let state = temp_state("dribbled_answer");
        let listener = UnixListener::bind(state.join("broker.sock")).unwrap();
        let answerer = std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let _ = read_frame::<_, Request>(&mut s);
                // An answer that claims 1,000 bytes, then its body a byte every 250 ms, for up to 6 s.
                let t = std::time::Instant::now();
                let mut out = 1000u32.to_le_bytes().to_vec();
                out.extend([0xa0; 996]);
                for b in out {
                    if t.elapsed() > std::time::Duration::from_secs(6) || s.write_all(&[b]).and_then(|_| s.flush()).is_err() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
            }
        });
        let start = std::time::Instant::now();
        let r = request_timed(&state, ReqBody::Status, std::time::Duration::from_millis(1000));
        let waited = start.elapsed();
        let _ = answerer.join();
        assert!(r.is_err(), "a dribbled answer is not an answer: {r:?}");
        assert!(waited < std::time::Duration::from_secs(3), "the probe waited {waited:?} against a 1 s bound");
        let _ = std::fs::remove_dir_all(&state);
    }

    /// DISC-1 strict mode over the wire (race-free, in-process daemon): a persisted
    /// `require_anchored_roots` makes the daemon refuse `ReqBody::Issue` with DL1421 — so a same-uid
    /// IPC client, and thus `grants delegate` auto-root and `run --grant` against this daemon, cannot
    /// manufacture a root. The adopt-pin half is covered by the broker-crate unit tests (a self-anchored
    /// chain → DL1415) and a live end-to-end run; here we pin the unsigned-Issue refusal deterministically.
    #[test]
    fn strict_mode_refuses_unsigned_issue_over_the_wire() {
        let state = temp_state("strict_issue");
        // Persist strict mode BEFORE the daemon loads it (serve_inner reads root_policy.json at start).
        seed_root_policy(&state, "an_anchor_pubkey_that_no_chain_here_matches", None).unwrap();
        let handle = start_daemon(&state);

        // The DISC-1 hole — an unsigned root issuance — is refused DL1421, not served.
        let resp = request(&state, ReqBody::Issue(spec(&["Write"]))).unwrap();
        assert!(
            matches!(&resp, Response::Error { code, .. } if code == "DL1421"),
            "strict mode must refuse unsigned Issue over the wire: {resp:?}"
        );
        // …and the refusal mutated nothing: no node exists.
        let Response::Status { nodes, .. } = request(&state, ReqBody::Status).unwrap() else { panic!() };
        assert_eq!(nodes, 0, "a refused Issue creates no node");

        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// ROTATE-1: `rotate-key` must PERSIST the new key, not only rotate it in daemon memory. If it
    /// rotated in memory alone, `broker.key` on disk would be unchanged and a daemon restart would
    /// reload the OLD key from disk — re-validating every lease token the rotation was supposed to
    /// invalidate (the CLI even tells the operator they are "now invalid"). Witnessed as a bypass
    /// against the pre-fix code, where the two on-disk keys were byte-identical. Together with the
    /// broker-crate unit test that a rotated-away key rejects an old token (DL1407) and the fact that
    /// `serve_inner` loads the key from this file at startup, persisting it here is what makes a
    /// rotation survive a restart.
    #[test]
    fn rotate_key_is_persisted_so_a_restart_cannot_resurrect_old_tokens() {
        let state = temp_state("rotate_persist");
        let handle = start_daemon(&state);
        let before = std::fs::read(key_path(&state)).expect("broker.key exists after start");
        let resp = request(&state, ReqBody::RotateKey).unwrap();
        assert!(matches!(resp, Response::Ok), "rotate-key should succeed: {resp:?}");
        let after = std::fs::read(key_path(&state)).expect("broker.key exists after rotate");
        assert_ne!(
            before, after,
            "rotate-key MUST rewrite broker.key on disk — otherwise a restart reloads the old key and \
             the rotation is silently undone (ROTATE-1)"
        );
        assert_eq!(after.len(), 32, "the persisted key is a 32-byte MAC key");

        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// F-CUSTODY-1 over the wire: the daemon refuses a request for a sealed class (DL1413), and
    /// refuses approval of a request queued while `guarded` and then sealed — no permit is minted
    /// either way. Exercises the full dispatch → `deny_response` → `Response::Error` chain that the
    /// CLI renders as DL1413.
    #[test]
    fn guard_sealed_subset_refused_at_request_and_approve_over_the_wire() {
        let state = temp_state("guard_sealed_wire");
        let handle = start_daemon(&state);
        let (_root, child) = guarded_child(&state); // declassify:* is guarded by default

        // (A) Seal declassify, then a request is refused DL1413 at REQUEST time.
        request(
            &state,
            ReqBody::GuardPolicySet {
                owner: Some(TEST_OWNER.into()),
                class: "declassify".into(),
                pattern: "*".into(),
                tier: "sealed".into(),
            },
        )
        .unwrap();
        let resp = request(
            &state,
            ReqBody::GuardRequest { node: child.clone(), uses: vec!["declassify:*".into()], why: "want it".into() },
        )
        .unwrap();
        assert!(matches!(&resp, Response::Error { code, .. } if code == "DL1413"), "sealed request refused: {resp:?}");

        // (B) The race: unseal, request while guarded, RE-seal, then APPROVE is refused DL1413.
        request(
            &state,
            ReqBody::GuardPolicySet {
                owner: Some(TEST_OWNER.into()),
                class: "declassify".into(),
                pattern: "*".into(),
                tier: "guarded".into(),
            },
        )
        .unwrap();
        let Response::GuardRequested { id, .. } = request(
            &state,
            ReqBody::GuardRequest { node: child.clone(), uses: vec!["declassify:*".into()], why: "want it".into() },
        )
        .unwrap() else {
            panic!("a guarded request is accepted")
        };
        request(
            &state,
            ReqBody::GuardPolicySet {
                owner: Some(TEST_OWNER.into()),
                class: "declassify".into(),
                pattern: "*".into(),
                tier: "sealed".into(),
            },
        )
        .unwrap();
        let resp = request(
            &state,
            ReqBody::GuardApprove { owner: Some(TEST_OWNER.into()), id, ttl_millis: None, uses: None, comment: None },
        )
        .unwrap();
        assert!(matches!(&resp, Response::Error { code, .. } if code == "DL1413"), "sealed approve refused: {resp:?}");
        // No permit was minted for the sealed subset.
        let Response::GuardPermitList { permits } = request(&state, ReqBody::GuardPermits).unwrap() else { panic!() };
        assert!(permits.is_empty(), "no permit for a sealed subset: {permits:?}");

        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// Permits + pending requests are daemon-memory only: a daemon restart clears them (approvals are
    /// deliberately session-scoped, addendum §2.5 / ruling 3). Tested at the node-independent
    /// `GuardPermits`/`GuardPending` surface — the grant tree itself is also session-memory, so a
    /// restart clears everything; here we witness the guard queues specifically.
    #[test]
    fn guard_permits_cleared_on_daemon_restart() {
        let state = temp_state("guard_restart");
        let handle = start_daemon(&state);
        let (_root, child) = guarded_child(&state);
        let Response::GuardRequested { id, .. } =
            request(&state, ReqBody::GuardRequest { node: child.clone(), uses: vec!["declassify:*".into()], why: "w".into() })
                .unwrap()
        else {
            panic!()
        };
        request(
            &state,
            ReqBody::GuardApprove { owner: Some(TEST_OWNER.into()), id, ttl_millis: None, uses: None, comment: None },
        )
        .unwrap();
        // The permit + request exist in this session.
        let Response::GuardPermitList { permits } = request(&state, ReqBody::GuardPermits).unwrap() else { panic!() };
        assert_eq!(permits.len(), 1, "one live permit in-session");
        let Response::GuardPendingList { requests } = request(&state, ReqBody::GuardPending).unwrap() else { panic!() };
        assert_eq!(requests.len(), 1, "one request in-session");

        // Restart the daemon on the SAME state dir.
        stop_daemon(&state, handle);
        let handle = start_daemon(&state);
        // The permits + requests are gone (daemon-memory only) — a fresh session starts empty.
        let Response::GuardPermitList { permits } = request(&state, ReqBody::GuardPermits).unwrap() else { panic!() };
        assert!(permits.is_empty(), "permits cleared on restart");
        let Response::GuardPendingList { requests } = request(&state, ReqBody::GuardPending).unwrap() else { panic!() };
        assert!(requests.is_empty(), "pending requests cleared on restart");
        // But the persisted audit chain still verifies across the restart.
        stop_daemon(&state, handle);
        assert!(delulu_broker::verify(state.join("audit")).is_ok(), "audit verifies across the restart");
        let _ = std::fs::remove_dir_all(&state);
    }

    /// **ROOTPOLICY-1 (classification).** A missing policy is the legacy default; a policy that
    /// exists but cannot be read back as "strict with an anchor" POISONS. The old loader mapped every
    /// one of the poisoning cases to the same `None` the missing file produces — which the caller
    /// reads as *legacy: unsigned roots allowed* — so a truncated or tampered file silently turned the
    /// DISC-1 gate off. Each case below returned `(None, false)` before the fix.
    /// FABLE-022 (D-V2-237): the holder pin in the root policy. Written whole, it reads back whole; present and not
    /// whole, it poisons like any other policy that cannot be read — it is never read as "no pin".
    #[test]
    fn a_holder_pin_reads_back_whole_or_poisons() {
        let state = temp_state("holder_policy");
        let key = state.join("holder.key");
        std::fs::write(&key, [7u8; 32]).unwrap();
        let h = holder_key_of(&key).unwrap();
        assert_eq!(h.public, crate::cert_crypto::public_key_hex(&[7u8; 32]), "the public half of the file's key");
        assert!(h.file.is_absolute());
        assert!(holder_key_of(&state.join("absent.key")).is_err(), "a missing key is refused, never created");
        assert!(!state.join("absent.key").exists());

        seed_root_policy(&state, "abc123", Some(&h)).unwrap();
        let text = std::fs::read_to_string(root_policy_path(&state)).unwrap();
        assert!(!text.contains(&"07".repeat(32)), "the private half is never written: {text}");
        let p = read_root_policy(&state);
        assert_eq!((p.anchor.as_deref(), p.poisoned), (Some("abc123"), false));
        let got = p.holder.expect("the pin reads back");
        assert_eq!((got.file, got.public), (h.file.clone(), h.public.clone()));

        // Without `--holder-key` the same anchor is written with no pin.
        seed_root_policy(&state, "abc123", None).unwrap();
        assert!(read_root_policy(&state).holder.is_none());

        for (tag, holder) in [
            ("null", "null"),
            ("a string", "\"abc\""),
            ("no key file", "{\"public\":\"ab\"}"),
            ("no public half", "{\"key_file\":\"/k\"}"),
            ("an empty public half", "{\"key_file\":\"/k\",\"public\":\"\"}"),
        ] {
            let body = format!("{{\"version\":1,\"require_anchored_roots\":true,\"anchor\":\"abc123\",\"holder\":{holder}}}");
            std::fs::write(root_policy_path(&state), body).unwrap();
            let p = read_root_policy(&state);
            assert!(p.poisoned && p.anchor.is_none() && p.holder.is_none(), "a holder pin that is `{tag}` must poison");
            assert_eq!(load_root_policy(&state), (None, true), "`{tag}`");
        }
        let _ = std::fs::remove_dir_all(&state);
    }

    #[test]
    fn a_root_policy_that_cannot_be_read_poisons_rather_than_reading_as_legacy() {
        let state = temp_state("rootpolicy_class");
        let path = root_policy_path(&state);

        // Absent → legacy, and deliberately so: this is the pre-strict default.
        assert_eq!(load_root_policy(&state), (None, false), "a missing policy is the legacy default");

        // The real shape, written by `seed_root_policy` → strict with that anchor.
        seed_root_policy(&state, "abc123", None).unwrap();
        assert_eq!(load_root_policy(&state), (Some("abc123".to_string()), false));

        // Every unreadable shape must poison. Truncation is the one a crash or a full disk produces
        // on its own, with no adversary anywhere near the machine.
        for (tag, body) in [
            ("truncated", "{\"version\":1,\"require_anchored_roots\":tr"),
            ("not json", "\0\0\0garbage"),
            ("empty file", ""),
            ("flag flipped off", "{\"version\":1,\"require_anchored_roots\":false,\"anchor\":\"abc123\"}"),
            ("anchor removed", "{\"version\":1,\"require_anchored_roots\":true}"),
            ("anchor emptied", "{\"version\":1,\"require_anchored_roots\":true,\"anchor\":\"\"}"),
            ("wrong type", "[]"),
        ] {
            std::fs::write(&path, body).unwrap();
            assert_eq!(
                load_root_policy(&state),
                (None, true),
                "a `{tag}` root policy must poison, not read as legacy — uncertainty must not become authority"
            );
        }
        let _ = std::fs::remove_dir_all(&state);
    }

    /// **ROOTPOLICY-1 (over the wire — the witness that matters).** A daemon whose root policy exists
    /// but is corrupt must refuse to create root authority by ANY path. Before the fix this test
    /// failed at the first assertion: the corrupt file read as "no policy", the daemon started in
    /// legacy mode, and `ReqBody::Issue` — the same door DISC-1 is about, reachable from `grants
    /// delegate` auto-root and `run --grant` — happily minted a root.
    ///
    /// The daemon still SERVES (Status answers): refusing to start would deny the operator's e-stop
    /// and revoke, trading this fail-open for the availability fail-open IPC-1/DEADMAN-1 closed.
    #[test]
    fn a_corrupt_root_policy_refuses_root_issuance_over_the_wire() {
        let state = temp_state("rootpolicy_wire");
        // A policy file that exists and is unreadable — exactly what a crash mid-write leaves behind.
        std::fs::write(root_policy_path(&state), "{\"require_anchored_roots\":tr").unwrap();
        let handle = start_daemon(&state);

        // The daemon is alive and serving — the fail-closed is on root creation, not on availability.
        assert!(matches!(request(&state, ReqBody::Status).unwrap(), Response::Status { .. }));

        // Door 1: unsigned issuance is refused DL1421.
        let resp = request(&state, ReqBody::Issue(spec(&["Write"]))).unwrap();
        assert!(
            matches!(&resp, Response::Error { code, .. } if code == "DL1421"),
            "a corrupt root policy must refuse unsigned root issuance, not fall back to legacy: {resp:?}"
        );

        // Door 2: adoption is poisoned too, so a certificate cannot walk a root in the other way.
        let resp = request(&state, ReqBody::Adopt { chain: vec!["not-a-cert".into()], anchors: vec!["abc123".into()] }).unwrap();
        assert!(
            matches!(&resp, Response::Error { .. }),
            "a corrupt root policy must refuse adoption as well — both doors, or the gate is not a gate: {resp:?}"
        );

        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    // ----- RW 4.100 (D-V2-231): a connection turned away at the bound is told so, and its sender asks again -----

    /// One request on one connection, never asked again: what every client did before RW 4.100.
    ///
    /// **The answer is read whatever became of the send.** A connection past the bound is answered without being
    /// read, and on a Unix socket it is closed as soon as the answer is written — so a client the scheduler held for
    /// a moment after connecting finds its write refused (`EPIPE`) with the answer already there to read. Returning
    /// the write's error made this helper report a daemon that had answered as one that had not: CI runs
    /// `43965132089` (macOS) and `43966124449` (Ubuntu, ARM64), and 1 of 60 on Linux beside six busy loops. With no
    /// answer to read, the error is the send's if it failed, else the read's.
    fn ask_once(state: &Path, body: ReqBody) -> io::Result<Response> {
        let within = std::time::Duration::from_secs(5);
        let mut conn = broker_transport::connect(state)?;
        conn.set_read_timeout(Some(within))?;
        let sent = send_frame(&mut conn, &Request::new(body));
        match read_frame(&mut delulu_runtime::channel::Within::from_now(&mut conn, within)) {
            Ok(answer) => Ok(answer),
            Err(unread) => Err(sent.err().unwrap_or(unread)),
        }
    }

    /// [`ask_once`] for a connection that is expected to be turned away. macOS will not give a read deadline to a
    /// connection the other end has already closed (`EINVAL`: D-V2-231's amendment), and such a try read nothing and
    /// sent nothing; it is made again. Every try is one more connection past the bound.
    fn ask_past_the_bound(state: &Path, body: impl Fn() -> ReqBody) -> io::Result<Response> {
        let mut answer = ask_once(state, body());
        for _ in 0..16 {
            match &answer {
                Err(e) if e.kind() == io::ErrorKind::InvalidInput => answer = ask_once(state, body()),
                _ => break,
            }
        }
        answer
    }

    /// Whether the daemon has answered or closed this silent connection — turned it away — rather than holding it.
    /// One it holds has nothing to read, so the read waits out its few milliseconds; one it turned away has a `Busy`
    /// to read, or is closed.
    fn was_turned_away(conn: &mut broker_transport::Connection) -> bool {
        use std::io::Read as _;
        if conn.set_read_timeout(Some(std::time::Duration::from_millis(5))).is_err() {
            return true; // macOS: no deadline for a connection the other end has closed
        }
        let mut byte = [0u8; 1];
        !matches!(conn.read(&mut byte), Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
    }

    /// Sixty-four connections that say nothing, **each one seen to be held** — so the daemon is reading as many as it
    /// reads at once and every one of its readers is one of these. Each holds its reader until it is dropped, or
    /// until the daemon's own five seconds for a request run out. Returns them and the bound the daemon named.
    ///
    /// Until 2026-11-17 this opened connections until one more was answered `Busy`, and took that for the bound being
    /// held. It was not always: the reader of a request served a moment earlier (this helper's own probe, or a
    /// test's `Status`) still counts until its thread ends, so `Busy` could mean sixty-three silent connections and
    /// one reader about to leave — and the next connection was then read and served (1 of 60 on Linux beside six
    /// busy loops: an `Issue` meant to be turned away came back `Issued`). Now each connection is looked at: the
    /// daemon takes connections in the order they arrive and one thread answers those it turns away, in that order,
    /// so once a later connection has been answered `Busy` every earlier one has either been answered too — it was
    /// turned away, and has that to read — or is held.
    fn hold_the_bound(state: &Path) -> (Vec<broker_transport::Connection>, u32) {
        let mut held: Vec<broker_transport::Connection> = Vec::new();
        let mut unseen: Vec<broker_transport::Connection> = Vec::new();
        let began = std::time::Instant::now();
        // The first of them is held for five seconds; what is built on this needs some of that left.
        while began.elapsed() < std::time::Duration::from_millis(2_500) {
            while held.len() + unseen.len() < 64 {
                match broker_transport::connect(state) {
                    Ok(c) => unseen.push(c),
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(2)),
                }
            }
            let answer = ask_once(state, ReqBody::Status);
            if !matches!(answer, Ok(Response::Busy { .. })) {
                // Served, or cut off: a reader was free. Those turned away so far may not have been told yet; give
                // the thread that tells them a moment, and the next `Busy` settles it.
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            for mut conn in std::mem::take(&mut unseen) {
                if !was_turned_away(&mut conn) {
                    match answer {
                        Ok(Response::Busy { .. }) => held.push(conn),
                        _ => unseen.push(conn),
                    }
                }
            }
            if let (Ok(Response::Busy { reading }), 64) = (&answer, held.len()) {
                return (held, *reading);
            }
        }
        panic!(
            "this machine did not hold the daemon's bound within 2.5 s ({} connections seen held, {} not yet seen): the \
             test measured nothing about the daemon",
            held.len(),
            unseen.len()
        );
    }

    /// The tree's nodes and the chain's `issue` records: what an `Issue` that was read leaves behind.
    fn nodes_and_issues(state: &Path) -> (usize, usize) {
        let nodes = match request(state, ReqBody::Status) {
            Ok(Response::Status { nodes, .. }) => nodes,
            other => panic!("status: {other:?}"),
        };
        let issues = delulu_broker::audit::query(audit_dir(state), &delulu_broker::audit::QueryFilter::default())
            .unwrap()
            .iter()
            .filter(|r| r.action == "issue")
            .count();
        (nodes, issues)
    }

    /// **RW 4.100: a connection past the bound is told so, and its request is not read.** Sixty-four connections that
    /// say nothing hold every reader. One more, carrying an `Issue`, was dropped unanswered until D-V2-231: its sender
    /// saw a closed connection and was told to start a broker that was running (FABLE-039). Now it is answered `Busy`,
    /// and `Busy` keeps its promise — no node was issued and the chain holds no record of one.
    #[test]
    fn a_connection_past_the_bound_is_told_so_and_its_request_is_not_read() {
        let state = temp_state("busytold");
        let handle = start_daemon(&state);
        let before = nodes_and_issues(&state);
        let (held, reading) = hold_the_bound(&state);
        assert_eq!(reading, 64, "the bound the daemon names");
        let turned_away = ask_past_the_bound(&state, || ReqBody::Issue(spec(&["Write"])));
        assert!(
            matches!(turned_away, Ok(Response::Busy { reading: 64 })),
            "a connection past the bound is answered, and the answer is `Busy`: {turned_away:?}"
        );
        drop(held);
        assert_eq!(nodes_and_issues(&state), before, "a request answered `Busy` was not read: nothing issued or recorded");
        // The same request from the client that asks again is done, once.
        let issued = request(&state, ReqBody::Issue(spec(&["Write"])));
        assert!(matches!(issued, Ok(Response::Issued { .. })), "{issued:?}");
        assert_eq!(nodes_and_issues(&state), (before.0 + 1, before.1 + 1));
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// **A request turned away is asked again, and done once.** Twenty-four clients each ask for a node while every
    /// reader is held. Each is turned away, waits, and asks again; when the readers are free every one is answered.
    /// The tree and the chain then hold exactly twenty-four more, each client's node its own, and the chain
    /// verifies: a request that was turned away and sent again was not done twice, and none was lost. The number of
    /// turnings-away is the test's own baseline — with none it would pass while checking nothing.
    #[test]
    fn a_request_turned_away_is_asked_again_and_done_once() {
        let state = temp_state("busyonce");
        let handle = start_daemon(&state);
        let before = nodes_and_issues(&state);
        let (held, _) = hold_the_bound(&state);
        let clients: Vec<_> = (0..24)
            .map(|_| {
                let state = state.clone();
                std::thread::spawn(move || request_counting(&state, ReqBody::Issue(spec(&["Write"])), REQUEST_DEADLINE))
            })
            .collect();
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(held);
        let (mut nodes, mut turned_away) = (std::collections::BTreeSet::new(), 0u32);
        for client in clients {
            match client.join().unwrap() {
                Ok((Response::Issued { node }, times)) => {
                    nodes.insert(node);
                    turned_away += times;
                }
                other => panic!("a client turned away at the bound was not answered in the end: {other:?}"),
            }
        }
        assert!(turned_away >= 1, "no client was turned away: the bound was not held when they asked");
        assert_eq!(nodes.len(), 24, "each client's node is its own");
        assert_eq!(
            nodes_and_issues(&state),
            (before.0 + 24, before.1 + 24),
            "24 requests, turned away {turned_away} times between them, issued exactly 24 nodes"
        );
        stop_daemon(&state, handle);
        let verified = delulu_broker::audit::verify(audit_dir(&state));
        assert!(verified.is_ok(), "the chain after the storm: {verified:?}");
        let _ = std::fs::remove_dir_all(&state);
    }

    /// **A broker that turns a request away for the caller's whole bound is said to be running and busy — and the
    /// bound holds.** The readers are held for five seconds; the caller allows 700 ms. A client that ignored its bound
    /// would ask until the readers were free and be answered, so an error here is the bound holding; and it asked
    /// again first (a wait is at most 400 ms, so giving up means 300 ms had passed). The words never send the
    /// operator to start a broker that is running, and say that nothing was done.
    #[test]
    fn a_broker_busy_for_the_whole_bound_is_said_to_be_running_and_the_bound_holds() {
        let state = temp_state("busywords");
        let handle = start_daemon(&state);
        let (held, _) = hold_the_bound(&state);
        let began = std::time::Instant::now();
        let e = request_timed(&state, ReqBody::Status, std::time::Duration::from_millis(700))
            .expect_err("turned away for its whole bound, the request is an error — not an answer after the bound");
        let took = began.elapsed();
        assert!(took >= std::time::Duration::from_millis(300), "it asked again before giving up: {took:?}");
        assert_eq!(e.kind(), io::ErrorKind::ResourceBusy, "{e}");
        let detail = crate::cli::broker_unreachable_detail(&e);
        assert!(
            detail.contains("running but busy")
                && detail.contains("turned this request away unread")
                && detail.contains("64 connections already being read"),
            "{detail}"
        );
        let advice = crate::cli::broker_unreachable_advice(&detail);
        assert!(advice.contains("nothing was done") && advice.contains("ask again") && !advice.contains("start"), "{advice}");
        let verb = not_answered(&state, &e, "broker not running (nothing to stop)".to_string());
        assert!(verb.starts_with("broker did not answer") && !verb.contains("not running"), "{verb}");
        drop(held);
        stop_daemon(&state, handle);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// **A connection that closes with no answer after the request was sent is not asked again, and is not called a
    /// missing broker.** Something here takes a connection, reads the request whole, and closes it without a word —
    /// a daemon that died after reading, for all the client can tell. Asking again could do the request twice, so the
    /// request is sent once; and the words say the outcome is not known, never *"nothing was done"* and never
    /// *"start it"*.
    #[test]
    fn a_connection_closed_without_an_answer_is_not_asked_again_and_is_not_a_missing_broker() {
        let state = temp_state("closedwords");
        let listener = broker_transport::Listener::bind(&state).expect("the stand-in binds");
        let (heard, hearing) = std::sync::mpsc::channel();
        let stand_in = std::thread::spawn(move || {
            // Two connections at most: the client's, and the one this test makes to let the thread end.
            for _ in 0..2 {
                let Ok(mut conn) = listener.accept() else { return };
                let _ = conn.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                let whole: io::Result<Request> = read_frame(&mut conn);
                let _ = heard.send(whole.is_ok());
            }
        });
        let e = request_timed(&state, ReqBody::Issue(spec(&["Write"])), std::time::Duration::from_secs(3))
            .expect_err("no answer came");
        // Let the stand-in's second `accept` return (a connection that says nothing), and count the whole requests it
        // read. If that connection cannot be made the thread is left waiting rather than joined.
        if broker_transport::connect(&state).is_ok() {
            let _ = stand_in.join();
        }
        let whole_requests = hearing.try_iter().filter(|whole| *whole).count();
        assert_eq!(whole_requests, 1, "a request that may have been read is sent once");
        let detail = crate::cli::broker_unreachable_detail(&e);
        assert!(crate::cli::broker_closed_without_answer(&detail), "{detail}");
        assert!(!detail.contains("os error") && !detail.contains("win32") && !detail.contains("failed to fill"), "{detail}");
        let advice = crate::cli::broker_unreachable_advice(&detail);
        assert!(
            advice.contains("not known") && !advice.contains("nothing was done") && !advice.contains("broker start"),
            "{advice}"
        );
        let verb = not_answered(&state, &e, "broker not running (nothing to stop)".to_string());
        assert!(verb.starts_with("broker did not answer") && !verb.contains("not running"), "{verb}");
        let _ = std::fs::remove_dir_all(&state);
    }

    /// The waits between askings: they grow, they stay under their most, at least half of each is fixed (so a wait is
    /// never nothing), and the caller's bound ends the asking — whatever the random half drew.
    #[test]
    fn the_wait_before_asking_again_grows_is_bounded_and_ends_at_the_callers_bound() {
        let ms = std::time::Duration::from_millis;
        for random in [0, 1, 12_345_678_901, u64::MAX] {
            let mut last_least = ms(0);
            for n in 1..=40 {
                let wait = busy_wait(n, random);
                let whole = BUSY_FIRST.saturating_mul(1 << (n - 1).min(16)).min(BUSY_MOST);
                assert!(wait >= whole / 2 && wait <= whole, "the {n}th wait is {wait:?}, outside {:?} to {whole:?}", whole / 2);
                assert!(whole / 2 >= last_least, "the least a wait can be never shrinks");
                last_least = whole / 2;
            }
            assert_eq!(busy_wait(1, random).max(ms(8)).min(ms(16)), busy_wait(1, random), "the first: 8 to 16 ms");
            assert!(busy_wait(40, random) >= ms(200) && busy_wait(40, random) <= BUSY_MOST, "the most: 200 to 400 ms");
            // Inside the bound it is asked again; a wait that would end at or past the bound is not begun.
            assert!(ask_again_after(1, ms(0), ms(700), random).is_some());
            assert!(ask_again_after(9, ms(299), ms(700), random).is_some(), "299 ms + at most 400 ms is inside 700 ms");
            assert!(ask_again_after(9, ms(500), ms(700), random).is_none(), "500 ms + at least 200 ms is not");
            assert!(ask_again_after(1, ms(700), ms(700), random).is_none());
        }
        // The random half is used: two draws differ somewhere.
        assert_ne!(busy_wait(9, 3), busy_wait(9, 100_000_007));
    }
}
