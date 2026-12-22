//! Phase 5f — `BrokerClientCustody`: the daemon-mode [`Custody`] impl (spec §4).
//!
//! Every effectful op is authorized by the broker in ANOTHER process:
//! - **Synchronous class** (`FsWrite`/`Net`/`Declassify`/`ForeignBind`) — one IPC round-trip per use
//!   against live tree state.
//! - **Epoch class** (`FsRead`/`Clock`/`Rand`/`Console`) — validated locally against a cached
//!   [`Snapshot`] refreshed at most every `--epoch-ms` (default **50 ms**, ceiling **250 ms** —
//!   clamped in [`clamp_epoch_ms`], spec §4.1). The client caches its OWN node's authority (known
//!   from its `issue`) and refreshes only the effective state + epoch, then validates through the
//!   exact same `Snapshot::check` the broker uses — no duplicated policy logic (playbook §1).
//!
//! **FAIL CLOSED (invariant 27, playbook trap 4).** A broker that cannot be reached — daemon down,
//! pipe gone mid-run, malformed frame — makes every effectful op fail **DL1401** with the exact
//! start command in the message. There is NO fallback to embedded custody, silent or otherwise:
//! this type has no embedded path to fall back TO, and `mode()` is always `"daemon"`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use delulu_broker::{Authority, EffState, GrantId, Op, OpClass, Snapshot};
use delulu_runtime::{Custody, CustodyDecision, CustodyDenial};

use crate::broker_ipc::{AuthoritySpec, ReqBody, Response};
use crate::brokerd;

/// The exact fail-closed message every unreachable-broker denial carries (invariant 27).
fn dl1401(detail: &str) -> CustodyDenial {
    let detail = crate::cli::broker_unreachable_detail(&detail);
    CustodyDenial::new(
        "DL1401",
        format!(
            "broker unreachable: {detail} — {} (fail closed, invariant 27: effectful ops never fall back to embedded \
             custody)",
            crate::cli::broker_unreachable_advice(&detail)
        ),
    )
}

/// Map a wire diagnostic code to its `&'static` registry form. An UNKNOWN code maps to DL1401 (a
/// protocol-level surprise is a broker failure — fail closed, never invent an allow).
///
/// **Campaign finding DL1421-RENDER-1.** This used to be a hand-written `match` naming every code
/// the daemon could answer with — a second copy of a fact `delulu-diag` already owns, kept in step
/// by hand. It drifted: `DL1421`, the DISC-1 strict-root refusal, was never added, so the flagship
/// diagnostic of that entire mitigation reached the operator as `error[DL1401]` while
/// `delulu explain E-DL1421` described something they had not been shown. The registry decides now,
/// so the list cannot fall behind the codes again (design rule 1).
pub(crate) fn static_code(code: &str) -> &'static str {
    delulu_diag::static_code(code).unwrap_or("DL1401")
}

/// Clamp `--epoch-ms` to spec §4.1: default **50**, floor 1, ceiling **250**. Documented bound: a
/// larger value would stretch the honest revocation latency window beyond what §4.2 states.
pub fn clamp_epoch_ms(requested: Option<u64>) -> u64 {
    requested.unwrap_or(50).clamp(1, 250)
}

/// Daemon-mode custody: one node's lease, checked over IPC. See the module docs.
pub struct BrokerClientCustody {
    state_dir: PathBuf,
    node: GrantId,
    /// The node's authority, known client-side from our own `issue` — used to reconstruct the epoch
    /// snapshot without shipping the whole authority every refresh.
    authority: Authority,
    epoch_ms: u64,
    /// Whether the node is a lease's, whose effects are its delegator's words. A root this run issued for its own grants names
    /// the effects its broker judges by, and leaves out what the grants give besides (a console's `Read`).
    leased: bool,
    /// The cached epoch snapshot + when it was taken. `None` until the first epoch-class check.
    cache: Option<(Instant, Snapshot)>,
    /// Guard classes with any guarded/sealed rule (Stage 5 chunk 6), refreshed with the epoch. An
    /// epoch-class op in this set MUST round-trip synchronously — a snapshot cannot consult permits
    /// (addendum §2.4.2 / criterion 11).
    guarded_classes: Vec<String>,
    /// Guard warn notes already surfaced this run (dedup: one line per rule per run, §2.6/§2.7).
    warned: std::collections::HashSet<String>,
    /// The audit seq of the last synchronous `use` the broker ALLOWED for an actuator command — the
    /// record a refusal by the device's envelope overrides (P8-04). Taken once, by that refusal.
    last_actuate_allow: Option<u64>,
    /// The same for a fetch (RW 4.46): the `use allow` of the last host the broker allowed, which a refusal
    /// by the egress client overrides. Taken once, by that refusal.
    last_net_allow: Option<u64>,
    /// Whether a refusal record has already failed to reach the broker this run (said once).
    refusal_unrecorded_said: bool,
    /// The plugin nodes this client minted (RW 4.51), revoked when the run ends (`end_of_run`).
    minted: Vec<GrantId>,
    /// Under a lease, the run's beater (RW 4.57, D-V2-157): every node this client mints is dead-manned with it. Only the
    /// run's own client carries it: under a lease nothing mints from another thread (its devices' nodes are minted before
    /// `main`, and a lease carries no plugin authority).
    reaper: Option<Reaper>,
}

impl BrokerClientCustody {
    /// Issue a root node for this run (the daemon-mode `--grant` sugar: issue-then-run) and return
    /// the custody client bound to it. Fails DL1401 when the broker is unreachable.
    pub fn issue_root(
        state_dir: PathBuf,
        spec: AuthoritySpec,
        epoch_ms: Option<u64>,
    ) -> Result<BrokerClientCustody, CustodyDenial> {
        let authority = crate::brokerd::spec_to_authority(&spec);
        let resp = rpc(&state_dir, ReqBody::Issue(spec))?;
        match resp {
            Response::Issued { node } => Ok(BrokerClientCustody {
                state_dir,
                node: GrantId::from_trusted(node),
                authority,
                epoch_ms: clamp_epoch_ms(epoch_ms),
                leased: false,
                cache: None,
                guarded_classes: Vec::new(),
                warned: std::collections::HashSet::new(),
                last_actuate_allow: None,
                last_net_allow: None,
                refusal_unrecorded_said: false,
                minted: Vec::new(),
                reaper: None,
            }),
            Response::Error { code, message, .. } => Err(CustodyDenial::new(static_code(&code), message)),
            other => Err(dl1401(&format!("unexpected issue response: {other:?}"))),
        }
    }

    /// Bind to an EXISTING node (a redeemed lease / tests). No issue round-trip; the authority is
    /// the client-side copy used for epoch snapshot reconstruction. This is how `delulu run
    /// --lease <token>` runs under exactly the delegated node (phase 5j — the orchestration
    /// payoff, spec §3.3).
    pub fn for_node(state_dir: PathBuf, node: GrantId, authority: Authority, epoch_ms: Option<u64>) -> BrokerClientCustody {
        BrokerClientCustody {
            state_dir,
            node,
            authority,
            epoch_ms: clamp_epoch_ms(epoch_ms),
            leased: true,
            cache: None,
            guarded_classes: Vec::new(),
            warned: std::collections::HashSet::new(),
            last_actuate_allow: None,
            last_net_allow: None,
            refusal_unrecorded_said: false,
            minted: Vec::new(),
            reaper: None,
        }
    }

    /// Builds further clients for THIS client's node, one per thread of the same run — an actor's
    /// worker (ACTOR-CUSTODY-1). Each starts with an empty epoch cache, so it asks the daemon before
    /// its first use: a revocation that already happened is seen there, never served from a copy.
    pub fn same_node_clients(&self) -> impl Fn() -> BrokerClientCustody + Send + Sync + 'static {
        let (state_dir, node, authority, epoch_ms, leased) =
            (self.state_dir.clone(), self.node.clone(), self.authority.clone(), self.epoch_ms, self.leased);
        move || BrokerClientCustody {
            leased,
            ..BrokerClientCustody::for_node(state_dir.clone(), node.clone(), authority.clone(), Some(epoch_ms))
        }
    }

    /// The node this custody client holds (displayed by `run --lease`; revoked in tests).
    pub fn node(&self) -> &GrantId {
        &self.node
    }

    /// The broker state directory this client talks to. Exposed for 10g's e-stop: the device
    /// watchdog runs on its own thread and cannot borrow the custody client, so it is handed a
    /// probe built from this pair (`state_dir`, `node`) instead.
    pub fn state_dir(&self) -> &std::path::Path {
        &self.state_dir
    }

    /// Refresh the epoch cache from the daemon (one `NodeState` round-trip). Fail closed: an
    /// unreachable broker is an `Err`, and the STALE CACHE IS DISCARDED — a dead broker must not
    /// keep serving allows from an old snapshot beyond this refresh point.
    fn refresh_cache(&mut self) -> Result<(), CustodyDenial> {
        self.cache = None;
        let resp = rpc(&self.state_dir, ReqBody::NodeState { node: self.node.as_str().to_string() })?;
        match resp {
            Response::NodeState { epoch, state, by_seq, ttl_millis, now_millis, guarded_classes, guard_bypass: _ } => {
                let eff = match state.as_str() {
                    "live" => EffState::Live,
                    "revoked" => EffState::Revoked { by_seq: by_seq.unwrap_or(0) },
                    "expired" => EffState::Expired { ttl_millis: ttl_millis.unwrap_or(0), now_millis: now_millis.unwrap_or(0) },
                    other => return Err(dl1401(&format!("unknown node state `{other}`"))),
                };
                let snap = Snapshot::from_entries(epoch, vec![(self.node.clone(), eff, self.authority.clone())]);
                self.guarded_classes = guarded_classes;
                self.cache = Some((Instant::now(), snap));
                Ok(())
            }
            Response::Error { code, message, .. } => Err(CustodyDenial::new(static_code(&code), message)),
            other => Err(dl1401(&format!("unexpected node-state response: {other:?}"))),
        }
    }

    fn cache_is_fresh(&self) -> bool {
        matches!(&self.cache, Some((at, _)) if at.elapsed() < Duration::from_millis(self.epoch_ms))
    }

    /// One broker round-trip per use, against LIVE tree state + the Guard (spec §4.1, addendum §2.4).
    /// A `warn`-tier / bypassed-guarded allow carries an agent-side note, surfaced once per rule per
    /// run (addendum §2.6/§2.7).
    fn synchronous_check(&mut self, op: Op, arg: Option<&str>, url_path: Option<&str>, method: Option<&str>) -> CustodyDecision {
        let resp = match rpc(
            &self.state_dir,
            ReqBody::Check {
                node: self.node.as_str().to_string(),
                op: op.wire_name().to_string(),
                arg: arg.map(str::to_string),
                url_path: url_path.map(str::to_string),
                method: method.map(str::to_string),
            },
        ) {
            Ok(r) => r,
            Err(d) => return CustodyDecision::Deny(d),
        };
        match resp {
            Response::Decision { allow: true, warn, audit_seq, .. } => {
                if let Some(note) = warn {
                    self.surface_warn(note);
                }
                self.last_actuate_allow = if op == Op::Actuate { audit_seq } else { None };
                self.last_net_allow = if op == Op::Net { audit_seq } else { None };
                CustodyDecision::Allow
            }
            Response::Decision { allow: false, code, message, .. } => CustodyDecision::Deny(CustodyDenial::new(
                static_code(code.as_deref().unwrap_or("DL1401")),
                message.unwrap_or_else(|| "broker denied the operation".to_string()),
            )),
            Response::Error { code, message, .. } => CustodyDecision::Deny(CustodyDenial::new(static_code(&code), message)),
            other => CustodyDecision::Deny(dl1401(&format!("unexpected check response: {other:?}"))),
        }
    }

    /// Is this op guarded per the last-refreshed guarded-class set (client epoch-routing, §2.4.2)?
    fn op_is_guarded(&self, op: Op) -> bool {
        let axis = match op {
            Op::FsRead => Some("fs_read"),
            Op::FsWrite => Some("fs_write"),
            Op::Net => Some("net"),
            Op::Declassify => Some("declassify"),
            Op::ForeignBind => Some("foreign_c"),
            _ => None,
        };
        // An `effect`-class guard gates every op (conservative — route synchronously).
        self.guarded_classes.iter().any(|c| c == "effect")
            || axis.map(|n| self.guarded_classes.iter().any(|c| c == n)).unwrap_or(false)
    }

    /// Print a guard warn note to stderr once per distinct note per run (addendum §2.6/§2.7).
    fn surface_warn(&mut self, note: String) {
        if self.warned.insert(note.clone()) {
            eprintln!("{note}");
        }
    }
}

/// One request/response round-trip; any transport failure is DL1401 (fail closed, invariant 27).
fn rpc(state_dir: &std::path::Path, body: ReqBody) -> Result<Response, CustodyDenial> {
    brokerd::request(state_dir, body).map_err(|e| dl1401(&e.to_string()))
}

// ----- a run's own node ends with the run (RW 4.57, D-V2-157) ----------------------------------------

/// How long a run's own node outlives its run's last beat (RW 4.57, D-V2-157). Generous on purpose: the dead-man is there
/// to reap a KILLED run's authority, and a run whose beats a loaded machine delayed past it would lose its node mid-run.
pub const RUN_DEADMAN_PERIOD: Duration = Duration::from_secs(10);

/// The period in force: [`RUN_DEADMAN_PERIOD`], or a SHORTER one from `DELULU_RUN_DEADMAN_MS` (tests; an operator who
/// wants a killed run's node gone sooner). It can only shorten: a longer, unparseable or sub-minimum value is ignored, so
/// the knob can neither keep a dead run's node longer nor make the broker refuse the arming.
pub fn run_deadman_period(requested: Option<&str>) -> Duration {
    requested
        .and_then(|v| v.parse::<u64>().ok())
        .map(Duration::from_millis)
        .filter(|d| *d >= delulu_broker::deadman::MIN_PERIOD && *d < RUN_DEADMAN_PERIOD)
        .unwrap_or(RUN_DEADMAN_PERIOD)
}

/// The nodes one run's beater keeps alive (RW 4.57, D-V2-157): each `(node, key)` a dead-man was armed with on the
/// daemon, beaten every fifth of `period`. Shared between the run's [`RunNode`] and, under a lease, its custody client,
/// which adds a node as it mints it.
#[derive(Clone)]
pub struct Reaper {
    held: std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>,
    period: Duration,
}

impl Reaper {
    fn new() -> Reaper {
        Reaper { held: Default::default(), period: run_deadman_period(std::env::var("DELULU_RUN_DEADMAN_MS").ok().as_deref()) }
    }

    /// Arm a dead-man on `node` and keep it beaten from now on. The daemon's own refusal comes back unchanged.
    fn arm(&self, state_dir: &std::path::Path, node: &GrantId) -> Result<(), CustodyDenial> {
        let asked = ReqBody::ArmDeadman { node: node.as_str().to_string(), period_ms: self.period.as_millis() as u64 };
        let key = match rpc(state_dir, asked)? {
            Response::DeadmanArmed { key, .. } => key,
            Response::Error { code, message, .. } => return Err(CustodyDenial::new(static_code(&code), message)),
            other => return Err(dl1401(&format!("unexpected dead-man response: {other:?}"))),
        };
        self.held.lock().unwrap_or_else(|p| p.into_inner()).push((node.as_str().to_string(), key));
        Ok(())
    }

    /// The beater: every fifth of the period, one beat per held node. A node whose beat is refused (revoked by an operator
    /// or an e-stop, ended by its run, its dead-man already fired) is dropped from the set — nothing is left to keep alive.
    /// Never joined, so a run's end never waits on a wedged daemon.
    fn start(&self, state_dir: PathBuf) -> Result<std::sync::mpsc::Sender<()>, CustodyDenial> {
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let reaper = self.clone();
        std::thread::Builder::new()
            .name("delulu-run-beat".into())
            .spawn(move || loop {
                match stopped.recv_timeout(reaper.period / 5) {
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    _ => return,
                }
                let held = reaper.held.lock().unwrap_or_else(|p| p.into_inner()).clone();
                for (node, key) in held {
                    match rpc(&state_dir, ReqBody::Beat { node: node.clone(), key }) {
                        Ok(Response::Ok) => {}
                        Ok(_) => reaper.held.lock().unwrap_or_else(|p| p.into_inner()).retain(|(n, _)| *n != node),
                        // Unreachable for a moment: the next beat may still arrive within the period.
                        Err(_) => {}
                    }
                }
            })
            .map_err(|e| dl1401(&format!("the run's beat thread could not start: {e}")))?;
        Ok(stop)
    }
}

/// What a run holds for exactly as long as it runs (RW 4.57, D-V2-157). Before, a run's nodes outlived it: the root a
/// `run --broker daemon --grant …` issued for itself alone (issue-then-run, spec §3.2) stayed `[live]` after every run,
/// and a KILLED run left every node it had minted (a plugin's, a device's) live too — authority nobody holds, for the
/// daemon's whole life.
///
/// Two halves, because a run cannot always reach its own end. **A run that ends** revokes its own root as itself when this
/// is dropped — after its devices are closed, so the device nodes' order (`close_devices`) is unchanged, and transitively,
/// so anything still live below goes with it. **A run that never reaches its end** (killed, crashed, its machine lost) is
/// reaped by the broker's dead-man (D-V2-106): armed on the root here, beaten by a thread of the run's own, and when the
/// beats stop the daemon revokes the node and its subtree as itself, the cause in the record. **A lease run's node is the
/// delegator's** — a `--multi` lease serves several runs — so it is neither revoked nor dead-manned; instead each node the
/// run MINTS under it is dead-manned as it is minted ([`RunNode::for_lease`]), and its usual end (`end_of_run`,
/// `close_devices`) revokes it. Nothing here adds authority: a node may always revoke itself.
pub struct RunNode {
    state_dir: PathBuf,
    /// The run's own root, revoked at its end — `None` under a lease.
    node: Option<GrantId>,
    /// Dropped to stop the beater.
    stop: Option<std::sync::mpsc::Sender<()>>,
}

impl RunNode {
    /// Arm the dead-man on the root `custody` issued for this run and start beating it. A refused arming is the run's
    /// refusal: the node is revoked at once (a run that cannot be reaped does not start) and the daemon's own code and
    /// words are returned.
    pub fn hold(custody: &BrokerClientCustody) -> Result<RunNode, CustodyDenial> {
        let (state_dir, node) = (custody.state_dir.clone(), custody.node.clone());
        let reaper = Reaper::new();
        match reaper.arm(&state_dir, &node).and_then(|()| reaper.start(state_dir.clone())) {
            Ok(stop) => Ok(RunNode { state_dir, node: Some(node), stop: Some(stop) }),
            Err(d) => {
                let _ = rpc(&state_dir, ReqBody::Revoke { caller: node.as_str().to_string(), target: node.as_str().to_string() });
                Err(d)
            }
        }
    }

    /// Under a lease: from now on every node `custody` mints is dead-manned as it is minted, and beaten here. The lease's own
    /// node is left as it is.
    pub fn for_lease(custody: &mut BrokerClientCustody) -> Result<RunNode, CustodyDenial> {
        let reaper = Reaper::new();
        let stop = reaper.start(custody.state_dir.clone())?;
        custody.reaper = Some(reaper);
        Ok(RunNode { state_dir: custody.state_dir.clone(), node: None, stop: Some(stop) })
    }
}

impl Drop for RunNode {
    fn drop(&mut self) {
        drop(self.stop.take());
        // Best effort: a broker that cannot be reached now has the dead-man to fall back on.
        if let Some(node) = &self.node {
            let _ =
                rpc(&self.state_dir, ReqBody::Revoke { caller: node.as_str().to_string(), target: node.as_str().to_string() });
        }
    }
}

impl Custody for BrokerClientCustody {
    fn check(&mut self, op: Op, arg: Option<&str>) -> CustodyDecision {
        self.check_at(op, arg, None, None)
    }

    /// P9-05, D-V2-169: a network use is synchronous, so its path rides its round-trip — the daemon judges it against the
    /// node's grant and names it in the use's record. An epoch-class op names none.
    fn check_at(&mut self, op: Op, arg: Option<&str>, url_path: Option<&str>, method: Option<&str>) -> CustodyDecision {
        match op.class() {
            OpClass::Synchronous => self.synchronous_check(op, arg, url_path, method),
            OpClass::Epoch => {
                // Validate against the cached snapshot, refreshed at most every epoch_ms (spec §4.1).
                // Revocation reaches epoch-class ops within ≤ one interval — the honest §4.2 bound,
                // never "immediate". An unreachable broker at refresh time is DL1401 (fail closed).
                if !self.cache_is_fresh() {
                    if let Err(d) = self.refresh_cache() {
                        return CustodyDecision::Deny(d);
                    }
                }
                // A GUARDED epoch-class op must round-trip synchronously — a cached snapshot cannot
                // consult permits (addendum §2.4.2 / criterion 11). The guarded-class set was just
                // refreshed above, so the routing decision is at most one epoch stale (the stated
                // policy-change bound). Ungated epoch ops keep local snapshot validation.
                if self.op_is_guarded(op) {
                    return self.synchronous_check(op, arg, url_path, method);
                }
                let Some((_, snap)) = &self.cache else {
                    return CustodyDecision::Deny(dl1401("epoch snapshot unavailable"));
                };
                match snap.check(&self.node, op, arg) {
                    delulu_broker::Decision::Allow { .. } => CustodyDecision::Allow,
                    delulu_broker::Decision::Deny(denial) => {
                        let diag = denial.to_diagnostic();
                        CustodyDecision::Deny(CustodyDenial::new(static_code(diag.code), diag.message))
                    }
                }
            }
        }
    }

    /// Against the snapshot an epoch-class op is judged by, and so within one interval of a revocation.
    fn check_held(&mut self, effect: delulu_check::Effect) -> CustodyDecision {
        if !self.cache_is_fresh() {
            if let Err(d) = self.refresh_cache() {
                return CustodyDecision::Deny(d);
            }
        }
        let Some((_, snap)) = &self.cache else {
            return CustodyDecision::Deny(dl1401("epoch snapshot unavailable"));
        };
        match snap.held(&self.node, self.leased.then_some(effect)) {
            delulu_broker::Decision::Allow { .. } => CustodyDecision::Allow,
            delulu_broker::Decision::Deny(denial) => {
                let diag = denial.to_diagnostic();
                CustodyDecision::Deny(CustodyDenial::new(static_code(diag.code), diag.message))
            }
        }
    }

    fn expose(&mut self, name: &str, span: Option<&str>) -> Result<String, CustodyDenial> {
        // Synchronous declassification through the broker (phase 5g): the bytes cross HERE, for the
        // first time, audited daemon-side with the calling span.
        let resp = rpc(
            &self.state_dir,
            ReqBody::Expose { node: self.node.as_str().to_string(), name: name.to_string(), span: span.map(str::to_string) },
        )?;
        match resp {
            Response::Exposed { bytes } => Ok(bytes),
            Response::Error { code, message, .. } => Err(CustodyDenial::new(static_code(&code), message)),
            other => Err(dl1401(&format!("unexpected expose response: {other:?}"))),
        }
    }

    fn verify(&mut self, a: &str, b: &str, span: Option<&str>) -> Result<bool, CustodyDenial> {
        let resp = rpc(
            &self.state_dir,
            ReqBody::Verify {
                node: self.node.as_str().to_string(),
                a: a.to_string(),
                b: b.to_string(),
                span: span.map(str::to_string),
            },
        )?;
        match resp {
            Response::Verified { equal } => Ok(equal),
            Response::Error { code, message, .. } => Err(CustodyDenial::new(static_code(&code), message)),
            other => Err(dl1401(&format!("unexpected verify response: {other:?}"))),
        }
    }

    fn send_secret(&mut self, name: &str, origin: &str, span: Option<&str>) -> Result<String, CustodyDenial> {
        // P9-04 (d), D-V2-134: the bytes cross HERE, to the egress client, for one origin — judged, Guard-gated and
        // recorded daemon-side.
        let resp = rpc(
            &self.state_dir,
            ReqBody::SendSecret {
                node: self.node.as_str().to_string(),
                name: name.to_string(),
                origin: origin.to_string(),
                span: span.map(str::to_string),
            },
        )?;
        match resp {
            Response::SecretBytes { bytes } => Ok(bytes),
            Response::Error { code, message, .. } => Err(CustodyDenial::new(static_code(&code), message)),
            other => Err(dl1401(&format!("unexpected send response: {other:?}"))),
        }
    }

    fn refresh_epoch(&mut self) {
        let _ = self.refresh_cache();
    }

    fn mode(&self) -> &'static str {
        "daemon"
    }

    // ----- the grant tree (Stage 6): a plugin's node is born and dies in the DAEMON's tree ------
    //
    // The loader (`delulu_runtime::plugin`) is written once against the `Custody` seam, so the same
    // step-4 code path serves embedded and daemon custody. Here it is an IPC round-trip against the
    // daemon's live tree: `⊑` (R-7) is enforced daemon-side by the same broker core, and revocation
    // is transitive there too. Unreachable broker → DL1401, fail closed (invariant 27).

    fn holder_node(&self) -> Option<GrantId> {
        Some(self.node.clone())
    }

    fn attenuate(&mut self, authority: Authority, holder: delulu_broker::Holder) -> Result<GrantId, CustodyDenial> {
        let mut spec = authority_to_spec(&authority);
        spec.holder_kind = holder.kind.clone();
        spec.holder_desc = holder.desc.clone();
        let for_a_plugin = holder.kind == "plugin";
        // `owner: None` — a plugin grant is minted from THIS run's node, under the ordinary
        // attenuation law. If the grant reaches guarded authority the daemon's guard answers
        // (DL1410/DL1413) exactly as it does for any other mint; the loader never bypasses it.
        let resp =
            rpc(&self.state_dir, ReqBody::Attenuate { parent: self.node.as_str().to_string(), authority: spec, owner: None })?;
        match resp {
            Response::Issued { node } => {
                let node = GrantId::from_trusted(node);
                // RW 4.57 (D-V2-157): under a lease, a node this run mints is dead-manned as it is minted, so a run killed
                // before its end leaves none of them live. One that cannot be armed is not handed out.
                if let Some(reaper) = &self.reaper {
                    if let Err(d) = reaper.arm(&self.state_dir, &node) {
                        let _ = rpc(
                            &self.state_dir,
                            ReqBody::Revoke { caller: node.as_str().to_string(), target: node.as_str().to_string() },
                        );
                        return Err(d);
                    }
                }
                // RW 4.51: only a PLUGIN's node is remembered for `end_of_run`. A device's node is revoked
                // by `close_devices` AFTER the device broker stops — revoked earlier, the watchdog reads it
                // as an operator's e-stop (routine run 16's suite caught exactly that in `estop_cli`).
                if for_a_plugin {
                    self.minted.push(node.clone());
                }
                Ok(node)
            }
            Response::Error { code, message, .. } => Err(CustodyDenial::new(static_code(&code), message)),
            other => Err(dl1401(&format!("unexpected attenuate response: {other:?}"))),
        }
    }

    /// R-6c over the wire: one `NodeState` round-trip for a plugin's node, asked on every call. Live is
    /// live; revoked carries the revoking seq (DL0801's number); anything else — expired, unknown, a
    /// broker that cannot be reached — is `Unknown`, which every caller treats as dead. Until routine
    /// run 16 this was the trait's fail-closed default, so every plugin call under the daemon was
    /// refused as `Revoked(0)`.
    fn liveness(&self, target: &GrantId) -> delulu_runtime::Liveness {
        use delulu_runtime::Liveness;
        match rpc(&self.state_dir, ReqBody::NodeState { node: target.as_str().to_string() }) {
            Ok(Response::NodeState { state, by_seq, .. }) => match state.as_str() {
                "live" => Liveness::Live,
                "revoked" => Liveness::Revoked(by_seq.unwrap_or(0)),
                _ => Liveness::Unknown,
            },
            _ => Liveness::Unknown,
        }
    }

    fn revoke_node(&mut self, target: &GrantId) -> Result<u64, CustodyDenial> {
        let resp = rpc(
            &self.state_dir,
            ReqBody::Revoke { caller: self.node.as_str().to_string(), target: target.as_str().to_string() },
        )?;
        match resp {
            Response::Revoked { by_seq, .. } => Ok(by_seq),
            Response::Error { code, message, .. } => Err(CustodyDenial::new(static_code(&code), message)),
            other => Err(dl1401(&format!("unexpected revoke response: {other:?}"))),
        }
    }

    /// RW 4.51: each plugin node this run minted revokes itself (a node may always revoke itself), as
    /// `revoke_device_nodes` does for its device nodes. Idempotent — an `unload` already revoked one.
    fn end_of_run(&mut self) {
        for node in std::mem::take(&mut self.minted) {
            let _ =
                rpc(&self.state_dir, ReqBody::Revoke { caller: node.as_str().to_string(), target: node.as_str().to_string() });
        }
    }

    /// The egress client's refusal into the chain (RW 4.46): one `EgressRefused` round-trip citing the `use
    /// allow` this fetch was given — best-effort, and said once on standard error when the broker could not
    /// record it, as a device refusal is.
    fn note_egress_refusal(&mut self, host: &str, reason: &str) {
        let overrides_seq = self.last_net_allow.take();
        let resp = rpc(
            &self.state_dir,
            ReqBody::EgressRefused {
                node: self.node.as_str().to_string(),
                host: host.to_string(),
                reason: reason.to_string(),
                overrides_seq,
            },
        );
        let failure = match resp {
            Ok(Response::Recorded { .. }) => return,
            Ok(Response::Error { code, message, .. }) => format!("{code}: {message}"),
            Ok(other) => format!("unexpected answer {other:?}"),
            Err(d) => format!("{}: {}", d.code, d.message),
        };
        if !std::mem::replace(&mut self.refusal_unrecorded_said, true) {
            eprintln!(
                "warning: the broker did not record a refused fetch of `{}` ({}) — the fetch was refused all the \
                 same; the audit chain lacks this refusal",
                delulu_diag::terminal_line(host),
                delulu_diag::terminal_line(&failure)
            );
        }
    }

    /// The envelope's refusal into the chain (P8-04): one `DeviceRefused` round-trip citing the
    /// `use allow` this command was given. Best-effort by design — the command is already refused and
    /// the device already safe — but never silent: a refusal the broker could not record is said once
    /// on standard error, because a chain missing it is what a monitor reads.
    fn note_device_refusal(&mut self, device: &str, reason: &str) {
        let overrides_seq = self.last_actuate_allow.take();
        let resp = rpc(
            &self.state_dir,
            ReqBody::DeviceRefused {
                node: self.node.as_str().to_string(),
                device: device.to_string(),
                reason: reason.to_string(),
                overrides_seq,
            },
        );
        let failure = match resp {
            Ok(Response::Recorded { .. }) => return,
            Ok(Response::Error { code, message, .. }) => format!("{code}: {message}"),
            Ok(other) => format!("unexpected answer {other:?}"),
            Err(d) => format!("{}: {}", d.code, d.message),
        };
        if !std::mem::replace(&mut self.refusal_unrecorded_said, true) {
            eprintln!(
                "warning: the broker did not record a refused command of `{}` ({}) — the command was \
                 refused all the same; the audit chain lacks this refusal",
                delulu_diag::terminal_line(device),
                delulu_diag::terminal_line(&failure)
            );
        }
    }

    /// RW 4.79: the program's own capability refused this use before the broker was asked — one `CapabilityRefused`
    /// round-trip, where a use of this class is recorded and nowhere else: every synchronous-class use, and an epoch-class
    /// one only where a Guard rule makes it round-trip (`check_at`); an ungated read is decided on the cached snapshot and
    /// recorded by no one. Best-effort, and said once on standard error when the broker could not record it.
    fn note_capability_refusal(&mut self, op: Op, arg: Option<&str>, url_path: Option<&str>, method: Option<&str>, reason: &str) {
        if op.class() == OpClass::Epoch {
            if !self.cache_is_fresh() && self.refresh_cache().is_err() {
                return;
            }
            if !self.op_is_guarded(op) {
                return;
            }
        }
        let resp = rpc(
            &self.state_dir,
            ReqBody::CapabilityRefused {
                node: self.node.as_str().to_string(),
                op: op.wire_name().to_string(),
                target: arg.map(str::to_string),
                url_path: url_path.map(str::to_string),
                method: method.map(str::to_string),
                reason: reason.to_string(),
            },
        );
        let failure = match resp {
            Ok(Response::Recorded { .. }) => return,
            Ok(Response::Error { code, message, .. }) => format!("{code}: {message}"),
            Ok(other) => format!("unexpected answer {other:?}"),
            Err(d) => format!("{}: {}", d.code, d.message),
        };
        if !std::mem::replace(&mut self.refusal_unrecorded_said, true) {
            eprintln!(
                "warning: the broker did not record a use its capability refused ({}) — the use was refused all the \
                 same; the audit chain lacks this refusal",
                delulu_diag::terminal_line(&failure)
            );
        }
    }
}

/// Project a broker `Authority` onto the wire `AuthoritySpec` (holder fields filled by the caller) — the daemon's own
/// conversion, so one function names every dimension (this was a second copy of it, which a new dimension must have
/// found by hand: P9-04 (d)'s `secret_to`).
fn authority_to_spec(a: &Authority) -> AuthoritySpec {
    brokerd::authority_spec_of(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_ms_clamps_to_spec_bounds() {
        assert_eq!(clamp_epoch_ms(None), 50, "default 50 ms (spec §4.1)");
        assert_eq!(clamp_epoch_ms(Some(10)), 10);
        assert_eq!(clamp_epoch_ms(Some(0)), 1, "floor 1 ms");
        assert_eq!(clamp_epoch_ms(Some(1000)), 250, "ceiling 250 ms (spec §4.1)");
    }

    /// RW 4.57 (D-V2-157): `DELULU_RUN_DEADMAN_MS` can only SHORTEN a run's dead-man — a longer, unparseable, zero or
    /// sub-minimum value leaves the default, so the knob can neither keep a killed run's node longer nor make the arming
    /// fail.
    #[test]
    fn the_run_dead_man_period_can_only_be_shortened() {
        assert_eq!(run_deadman_period(None), RUN_DEADMAN_PERIOD);
        assert_eq!(run_deadman_period(Some("3000")), Duration::from_millis(3000));
        assert_eq!(run_deadman_period(Some("100")), Duration::from_millis(100), "the broker's own minimum is allowed");
        for ignored in ["99", "0", "10000", "60000", "-5", "3s", ""] {
            assert_eq!(run_deadman_period(Some(ignored)), RUN_DEADMAN_PERIOD, "`{ignored}` must leave the default");
        }
    }

    #[test]
    fn unknown_wire_code_maps_to_dl1401_fail_closed() {
        assert_eq!(static_code("DL1403"), "DL1403");
        assert_eq!(static_code("DL9999"), "DL1401", "an unknown code is a broker failure, fail closed");
    }

    /// Invariant 27 / playbook trap 4: with NO daemon on this state dir, an effectful op fails
    /// DL1401 — fast (no hang), with the exact start command in the message, and with NO fallback
    /// to embedded custody (the decision is Deny; mode stays "daemon").
    #[test]
    fn broker_unreachable_is_dl1401_fast_never_embedded_fallback() {
        let dir = std::env::temp_dir().join(format!("delulu_no_daemon_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut custody = BrokerClientCustody::for_node(
            dir.clone(),
            GrantId::from_trusted("g_00000000000000000000000000000000"),
            Authority::default(),
            None,
        );

        let started = Instant::now();
        // Synchronous class: the round-trip itself fails.
        let d = custody.check(Op::FsWrite, Some("./out/x"));
        let CustodyDecision::Deny(denial) = d else { panic!("must deny when the broker is unreachable") };
        assert_eq!(denial.code, "DL1401");
        assert!(denial.message.contains("delulu broker start"), "message carries the exact start command: {}", denial.message);

        // Epoch class: the cache refresh fails — also DL1401, not a stale allow.
        let d2 = custody.check(Op::FsRead, Some("./data/x"));
        assert!(matches!(d2, CustodyDecision::Deny(ref dd) if dd.code == "DL1401"));

        // expose fails closed the same way (no bytes from nowhere).
        assert_eq!(custody.expose("API_KEY", None).unwrap_err().code, "DL1401");

        // Not a hang: both classes + expose failed well under the connect deadline.
        assert!(started.elapsed() < Duration::from_secs(10), "fail-closed must be fast, not a hang");
        // And there is no embedded fallback to observe: the mode is daemon, the decision was Deny.
        assert_eq!(custody.mode(), "daemon");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod code_mapping_tests {
    use super::static_code;

    /// **DL1421-RENDER-1 regression lock.** Every code this repository allocates must render as
    /// ITSELF over the wire. The old hand-written allowlist had drifted by exactly one entry —
    /// `DL1421`, the DISC-1 strict-root refusal — so the flagship diagnostic of that whole
    /// mitigation reached the operator as `error[DL1401]`, and `delulu explain E-DL1421` described
    /// something they had never been shown. Deriving from the registry makes the drift unrepresentable;
    /// this test makes it un-shippable.
    #[test]
    fn every_registered_code_renders_as_itself() {
        for c in delulu_diag::REGISTRY {
            assert_eq!(static_code(c.code), c.code, "`{}` must not be rewritten on its way to the operator", c.code);
        }
    }

    /// The specific regression, named so a future reader meets the finding and not just the rule.
    #[test]
    fn the_strict_root_refusal_is_not_reported_as_a_dead_broker() {
        assert_eq!(static_code("DL1421"), "DL1421", "DISC-1's refusal must say DL1421");
        assert_ne!(
            static_code("DL1421"),
            "DL1401",
            "reporting it as `broker unreachable` sends the operator to look for a dead daemon"
        );
    }

    /// The fail-closed fallback is preserved: a code this build does not know is a protocol-level
    /// surprise, and a surprise is a broker failure — never an invented allow.
    #[test]
    fn an_unknown_code_still_falls_back_to_the_broker_failure() {
        assert_eq!(static_code("DL9999"), "DL1401");
        assert_eq!(static_code(""), "DL1401");
        assert_eq!(static_code("not-a-code"), "DL1401");
    }
}
