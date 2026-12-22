//! Phase 5f — the `Custody` trait: the seam between the runtime and *where authority lives*.
//!
//! Stage 1–4 enforced capability scopes host-side, in-process, against the grant data carried by
//! `RootVal`/`CapScope` (still the reference semantics — playbook §1). Stage 5 moves that authority
//! decision behind a trait so the SAME interpreter and WASM host can run against either:
//!
//! - [`EmbeddedCustody`] — dev mode. `check`/`expose` are pass-throughs: the existing in-process
//!   scope checks in `prim.rs` remain the enforcement, so the entire prior conformance suite passes
//!   UNMODIFIED (criterion 11). Labelled `custody: embedded` (invariant 23 does not hold here).
//! - `BrokerClientCustody` (in the `delulu` CLI crate, over IPC) — daemon mode. Every effectful op is
//!   authorized by a broker in another process: synchronous-class ops (`FsWrite`/`Net`/`Declassify`/
//!   `ForeignBind`) round-trip per use; epoch-class ops (`FsRead`/`Clock`/`Rand`/`Console`) validate
//!   against a client-cached [`delulu_broker::Snapshot`] refreshed at most every `--epoch-ms`.
//!
//! The op classification and the epoch-snapshot validator are REUSED from `delulu-broker` — the two
//! custody impls duplicate no policy logic.

pub use delulu_broker::Op;

use delulu_broker::{Authority, Broker, GrantId, Holder};

/// A refusal from custody, ready to become a `Fault` (the interpreter) or a host refusal (WASM).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustodyDenial {
    /// The stable diagnostic code (e.g. `DL1401` broker-unreachable, `DL1403` revoked, `DL0904`
    /// out-of-scope). `&'static` so it drops straight into `Fault { code, .. }`.
    pub code: &'static str,
    pub message: String,
}

impl CustodyDenial {
    pub fn new(code: &'static str, message: impl Into<String>) -> CustodyDenial {
        CustodyDenial { code, message: message.into() }
    }
}

/// The outcome of a custody `check` (spec §4.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CustodyDecision {
    Allow,
    Deny(CustodyDenial),
}

/// The authority-decision seam (playbook §1). The interpreter and the WASM host call THIS instead of
/// reaching grant data directly.
pub trait Custody {
    /// Authorize one effectful op (spec §4.1 classes). The impl routes synchronous-class ops to a
    /// broker round-trip and epoch-class ops to the cached snapshot; the caller does not care which.
    fn check(&mut self, op: Op, arg: Option<&str>) -> CustodyDecision;

    /// [`Custody::check`] for a use that names its request path — a network use's URL path, without its query (P9-05,
    /// D-V2-169): a custody that records uses judges it and carries it in the record; one that records nothing (embedded,
    /// whose `prim` check judges the path) has nowhere to carry it, so the default asks `check`.
    /// `method` is a network use's HTTP method when it is not a GET (P9-05 (d), D-V2-183), judged and recorded beside the path.
    fn check_at(&mut self, op: Op, arg: Option<&str>, url_path: Option<&str>, method: Option<&str>) -> CustodyDecision {
        let _ = (url_path, method);
        self.check(op, arg)
    }

    /// A use of `effect` that is no [`Op`] of the custody's: a call into a bound C library or Python, a compute dispatch, a line
    /// read from the console. Is the run's node still live, and does a lease hold the effect? LEASE-FOREIGN-1 (D-V2-257): none
    /// of them asked, so a revocation or a lease's end stopped a program's next file or print and not its Python.
    fn check_held(&mut self, effect: delulu_check::Effect) -> CustodyDecision {
        let _ = effect;
        CustodyDecision::Allow
    }

    /// Reveal a broker-held secret's bytes — a synchronous declassification (spec §4.4), audit-logged
    /// with the calling `span`. Embedded custody never routes here (local secrets reveal in-process);
    /// this is the daemon path where the bytes cross for the first time on `expose`.
    fn expose(&mut self, name: &str, span: Option<&str>) -> Result<String, CustodyDenial>;

    /// `Secret.verify` of two broker-held secrets (VERIFY-FABRICATED-1): the broker computes the bit,
    /// the Guard decides, the chain records it. A custody that holds no broker secrets refuses — it
    /// must never answer, because an answer without the bytes can only be made up.
    fn verify(&mut self, a: &str, b: &str, span: Option<&str>) -> Result<bool, CustodyDenial> {
        let _ = (a, b, span);
        Err(CustodyDenial::new(
            "DL0904",
            "this custody holds no broker secrets, so it cannot compare two (internal wiring error)",
        ))
    }

    /// P9-04 (d), D-V2-134: a broker-held secret's bytes for ONE request to `origin` (`host:port`), handed to the run's
    /// egress client and never to the program — the broker checks the node's audience (`secret_to`), asks the Guard on the
    /// pair, and records a `send`. A custody that holds no broker secrets refuses: it has no bytes to give, and an answer
    /// without them can only be made up.
    fn send_secret(&mut self, name: &str, origin: &str, span: Option<&str>) -> Result<String, CustodyDenial> {
        let _ = (name, origin, span);
        Err(CustodyDenial::new("DL0904", "this custody holds no broker secrets, so it cannot send one (internal wiring error)"))
    }

    /// Refresh the cached revocation-epoch snapshot (no-op for embedded). The daemon client refreshes
    /// lazily on the next epoch-class check when the cache is older than `--epoch-ms`.
    fn refresh_epoch(&mut self);

    /// The custody label for `delulu authority`/`run` output: `"embedded"` or `"daemon"`.
    fn mode(&self) -> &'static str;

    // ----- the grant tree (Stage 6): where a plugin's node is born and dies --------------------
    //
    // A plugin's grant is a CHILD NODE of the loading holder's node (invariant 28, R-7). Both
    // custody modes must serve this — embedded keeps an in-process `Broker`, the daemon client
    // routes `Attenuate`/`Revoke` over IPC — so the loader (`plugin.rs`) is written once against
    // this seam and works identically in either. The default impls FAIL CLOSED: a custody with no
    // grant tree confers nothing rather than inventing an allow.

    /// This run's own node — the *holder* a plugin's grant attenuates under (spec §3.1 step 4).
    fn holder_node(&self) -> Option<GrantId> {
        None
    }

    /// Attenuate the holder's node into a child grant (spec §3.1 step 4). `authority ⊑ holder` is
    /// enforced by the broker's `⊑` lattice; a wider request is DL0802 carrying the intersection.
    /// Returns the child's **fresh** `GrantId` (the R-6c binding).
    fn attenuate(&mut self, authority: Authority, holder: Holder) -> Result<GrantId, CustodyDenial> {
        let _ = (authority, holder);
        Err(CustodyDenial::new(
            "DL1401",
            "this run has no grant tree — plugin grants need custody that holds a node (fail closed)",
        ))
    }

    /// Revoke a node, transitively over its subtree (spec §3.3). Returns the **revoking audit
    /// seq** — the number DL0801 carries when a retained plugin reference is later called.
    fn revoke_node(&mut self, target: &GrantId) -> Result<u64, CustodyDenial> {
        let _ = target;
        Err(CustodyDenial::new("DL1401", "this run has no grant tree — nothing to revoke (fail closed)"))
    }

    /// Is a node still live, and if not, which audit seq killed it? (R-6c.) **Fail-closed**: the
    /// default — and any custody that cannot answer — reports [`Liveness::Unknown`], which every
    /// caller must treat as dead. An unknown node confers nothing.
    fn liveness(&self, target: &GrantId) -> Liveness {
        let _ = target;
        Liveness::Unknown
    }

    /// Record a verified plugin signature's identity in the audit log (spec §3.1 step 6). Additive;
    /// the **default is a no-op** — a custody with no audit sink records nothing, and the identity
    /// still travels on the returned plugin handle. Embedded custody writes an audit record when its
    /// in-process broker has a sink. (Signatures authenticate origin, not behavior — spec §10.)
    fn note_plugin_signature(&mut self, node: &GrantId, signer: &str) {
        let _ = (node, signer);
    }

    /// Record a device command the ENVELOPE refused after this custody allowed the use (P8-04,
    /// routine run 15): the broker decided the device's identity and recorded `allow`; the device
    /// broker then refused the command's magnitudes, and the chain must say so, or it reads as an
    /// allowed use and an out-of-band monitor can never see a refusal. Additive; the **default is a
    /// no-op** — a custody with no chain has nothing to correct. Never a decision: the command is
    /// already refused when this is called.
    fn note_device_refusal(&mut self, device: &str, reason: &str) {
        let _ = (device, reason);
    }

    /// Record a fetch the EGRESS CLIENT refused after this custody allowed the use of its host (RW 4.46,
    /// D-V2-112) — [`Custody::note_device_refusal`]'s twin: `reason` is the egress client's machine-readable
    /// one. Additive, never a decision (the fetch is already refused); the **default is a no-op**.
    fn note_egress_refusal(&mut self, host: &str, reason: &str) {
        let _ = (host, reason);
    }

    /// Record a use the program's own CAPABILITY refused before this custody was asked (RW 4.79,
    /// `prim::capability_refusal`): `arg`, `url_path` and `method` are what [`Custody::check_at`] would
    /// have been asked, and `reason` the capability's machine-readable one. A custody whose chain records a
    /// use of this class records one `use` `deny` naming `refused_by: capability` — never the `allow` the
    /// node's grant would have given a call that then could not happen. Additive, never a decision (the
    /// call is already refused); the **default is a no-op**.
    fn note_capability_refusal(&mut self, op: Op, arg: Option<&str>, url_path: Option<&str>, method: Option<&str>, reason: &str) {
        let _ = (op, arg, url_path, method, reason);
    }

    /// The run is over (RW 4.51): revoke the grant nodes this custody minted for the run's plugins, so
    /// the tree never offers an operator a live grant nobody holds — as a run's device nodes are revoked
    /// when it ends (10g). Best-effort: the run is already over. The **default is a no-op** — a custody
    /// with no tree, or one whose tree ends with the process (embedded), leaves nothing behind.
    fn end_of_run(&mut self) {}
}

/// A node's liveness for the R-6c per-call re-check. `Unknown` is not "maybe fine" — callers treat
/// it exactly as dead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Liveness {
    Live,
    /// Revoked, carrying the revoking operation's audit seq — the number DL0801 reports, so an
    /// agent's error says *why and when* its authority died.
    Revoked(u64),
    /// The custody cannot answer. Treated as dead, always.
    Unknown,
}

/// RW 4.56: the custody a plugin export's nested interpreter holds — the HOST's (PLUGIN-CUSTODY-1: the
/// export's uses are checked against, and recorded on, the run's node, D-V2-104 item 4), behind a gate on
/// the PLUGIN's node: once that node is revoked (`grants revoke`, `p.unload()`), the export's next use is
/// refused — an actuator command is told `LeaseRevoked`, any other effect faults DL0801 — not only its next
/// call. Until routine run 17 the node was checked only when the export was called, so an export already
/// running (a control loop) kept commanding after the operator's revoke, which had promised "before the
/// next use". Pure computation between uses is not interrupted: the gate stands at the effects.
pub struct PluginUseCustody {
    host: std::rc::Rc<std::cell::RefCell<Box<dyn Custody>>>,
    node: GrantId,
}

impl PluginUseCustody {
    pub fn new(host: std::rc::Rc<std::cell::RefCell<Box<dyn Custody>>>, node: GrantId) -> PluginUseCustody {
        PluginUseCustody { host, node }
    }

    fn gate(&self) -> Result<(), CustodyDenial> {
        match self.host.borrow().liveness(&self.node) {
            Liveness::Live => Ok(()),
            Liveness::Revoked(seq) => Err(CustodyDenial::new(
                "DL0801",
                format!(
                    "the plugin's grant node `{}` was revoked by audit seq {seq} while its export ran — a plugin's revoke reaches the export's next use",
                    self.node.as_str()
                ),
            )),
            Liveness::Unknown => Err(CustodyDenial::new(
                "DL0801",
                format!("the plugin's grant node `{}` could not be confirmed live — refused (fail closed)", self.node.as_str()),
            )),
        }
    }
}

impl Custody for PluginUseCustody {
    fn check(&mut self, op: Op, arg: Option<&str>) -> CustodyDecision {
        if let Err(d) = self.gate() {
            return CustodyDecision::Deny(d);
        }
        self.host.borrow_mut().check(op, arg)
    }
    fn check_at(&mut self, op: Op, arg: Option<&str>, url_path: Option<&str>, method: Option<&str>) -> CustodyDecision {
        if let Err(d) = self.gate() {
            return CustodyDecision::Deny(d);
        }
        self.host.borrow_mut().check_at(op, arg, url_path, method)
    }
    fn check_held(&mut self, effect: delulu_check::Effect) -> CustodyDecision {
        if let Err(d) = self.gate() {
            return CustodyDecision::Deny(d);
        }
        self.host.borrow_mut().check_held(effect)
    }
    fn expose(&mut self, name: &str, span: Option<&str>) -> Result<String, CustodyDenial> {
        self.gate()?;
        self.host.borrow_mut().expose(name, span)
    }
    fn verify(&mut self, a: &str, b: &str, span: Option<&str>) -> Result<bool, CustodyDenial> {
        self.gate()?;
        self.host.borrow_mut().verify(a, b, span)
    }
    fn refresh_epoch(&mut self) {
        self.host.borrow_mut().refresh_epoch()
    }
    fn mode(&self) -> &'static str {
        self.host.borrow().mode()
    }
    fn holder_node(&self) -> Option<GrantId> {
        self.host.borrow().holder_node()
    }
    fn attenuate(&mut self, authority: Authority, holder: Holder) -> Result<GrantId, CustodyDenial> {
        self.gate()?;
        self.host.borrow_mut().attenuate(authority, holder)
    }
    fn revoke_node(&mut self, target: &GrantId) -> Result<u64, CustodyDenial> {
        self.host.borrow_mut().revoke_node(target)
    }
    fn liveness(&self, target: &GrantId) -> Liveness {
        self.host.borrow().liveness(target)
    }
    fn note_plugin_signature(&mut self, node: &GrantId, signer: &str) {
        self.host.borrow_mut().note_plugin_signature(node, signer)
    }
    fn note_device_refusal(&mut self, device: &str, reason: &str) {
        self.host.borrow_mut().note_device_refusal(device, reason)
    }
    fn note_egress_refusal(&mut self, host: &str, reason: &str) {
        self.host.borrow_mut().note_egress_refusal(host, reason)
    }
    fn note_capability_refusal(&mut self, op: Op, arg: Option<&str>, url_path: Option<&str>, method: Option<&str>, reason: &str) {
        self.host.borrow_mut().note_capability_refusal(op, arg, url_path, method, reason)
    }
    /// The run's end is the host's to announce, never an export's.
    fn end_of_run(&mut self) {}
}

/// Embedded/dev custody: a pure pass-through for effect checks. Every `check` allows (the
/// in-process `prim.rs` scope checks stay the enforcement — zero behavior change, criterion 11);
/// `expose` is never called (the interpreter reveals a local `SecretVal` directly). This is the
/// default in [`crate::Interp::new`].
///
/// **Stage 6:** embedded custody optionally carries an in-process grant **tree** so plugin loads
/// have a real holder node to attenuate under (invariant 28) — the same `delulu_broker::Broker` the
/// daemon owns, just in this process. [`EmbeddedCustody::new`] keeps `None` (byte-identical Stage
/// 1–5 behaviour); [`EmbeddedCustody::with_root`] issues the run's root node and enables the
/// plugin path.
#[derive(Default)]
pub struct EmbeddedCustody {
    /// The in-process grant tree, present only when this run may load plugins.
    tree: Option<Broker>,
    /// The run's own node in `tree` — the holder a plugin's grant attenuates under.
    node: Option<GrantId>,
}

impl EmbeddedCustody {
    /// Effect-check-only custody, with no grant tree (Stage 1–5 behaviour, unchanged).
    pub fn new() -> EmbeddedCustody {
        EmbeddedCustody { tree: None, node: None }
    }

    /// Embedded custody with an in-process grant tree rooted at `authority` — the run's own node.
    /// Plugin grants attenuate under it, so `⊑` (R-7) and transitive revocation are enforced by the
    /// real broker even in embedded mode.
    pub fn with_root(authority: Authority) -> EmbeddedCustody {
        let mut tree = Broker::new();
        // Go through the public gated `issue_root` (not the `pub(crate)` primitive) so no external
        // caller has an ungated root path (DISC-1). A fresh embedded `Broker` is never strict-mode —
        // embedded `run --grant` is a SEPARATE trust model where the command-line grant IS the
        // authority, with no daemon and no Guard to bypass, so it is not the broker's strict-mode
        // boundary. An operator relying on strict mode must still prevent untrusted/AI agents from
        // invoking `run --grant` with a hardware adapter — i.e. run them as a separate OS user (this is
        // documented in ROOT_ISSUANCE_TRUST_BOUNDARY.md, §embedded).
        let node = tree
            .issue_root(Holder::new("host", "embedded run", ""), authority, None)
            .expect("a fresh embedded broker is never in strict root-issuance mode");
        EmbeddedCustody { tree: Some(tree), node: Some(node) }
    }

    /// The in-process tree, for host-side inspection (`delulu grants tree` in embedded mode, tests).
    pub fn broker(&self) -> Option<&Broker> {
        self.tree.as_ref()
    }

    /// Re-root the holder: subsequent [`Custody::attenuate`] calls are checked against `node`'s
    /// authority instead of the run's own.
    ///
    /// This is how **R-7 composition** works: a plugin that loads a sub-plugin is itself the holder,
    /// so the sub-grant is checked against the *plugin's* node — never the host's. A plugin can
    /// therefore never hand its child more than it holds, at any depth (criterion 4).
    pub fn set_holder(&mut self, node: GrantId) {
        self.node = Some(node);
    }

    pub fn broker_mut(&mut self) -> Option<&mut Broker> {
        self.tree.as_mut()
    }
}

impl Custody for EmbeddedCustody {
    fn check(&mut self, _op: Op, _arg: Option<&str>) -> CustodyDecision {
        // Pass-through: embedded mode keeps the Stage 1–4 in-process enforcement in `prim.rs`.
        CustodyDecision::Allow
    }

    fn expose(&mut self, _name: &str, _span: Option<&str>) -> Result<String, CustodyDenial> {
        // Embedded secrets are local `SecretVal`s revealed in-process; the interpreter never routes
        // a local secret's `expose` through custody. Reaching here is a wiring bug, fail-closed.
        Err(CustodyDenial::new("DL0904", "embedded custody does not hold broker secrets (internal wiring error)"))
    }

    fn refresh_epoch(&mut self) {}

    fn mode(&self) -> &'static str {
        "embedded"
    }

    fn holder_node(&self) -> Option<GrantId> {
        self.node.clone()
    }

    fn attenuate(&mut self, authority: Authority, holder: Holder) -> Result<GrantId, CustodyDenial> {
        let (Some(tree), Some(node)) = (self.tree.as_mut(), self.node.clone()) else {
            return Err(CustodyDenial::new(
                "DL1401",
                "this embedded run has no grant tree — construct custody with `EmbeddedCustody::with_root` to load plugins (fail closed)",
            ));
        };
        // The SAME broker call the daemon makes: `⊑` is checked once, in one place (R-7).
        tree.attenuate(&node, authority, holder, None).map_err(denial_to_custody)
    }

    fn revoke_node(&mut self, target: &GrantId) -> Result<u64, CustodyDenial> {
        let (Some(tree), Some(node)) = (self.tree.as_mut(), self.node.clone()) else {
            return Err(CustodyDenial::new("DL1401", "this embedded run has no grant tree (fail closed)"));
        };
        tree.revoke(&node, target).map(|o| o.by_seq).map_err(denial_to_custody)
    }

    fn liveness(&self, target: &GrantId) -> Liveness {
        let Some(tree) = self.tree.as_ref() else { return Liveness::Unknown };
        match tree.effective_state(target) {
            Some(delulu_broker::EffState::Live) => Liveness::Live,
            Some(delulu_broker::EffState::Revoked { by_seq }) => Liveness::Revoked(by_seq),
            // An expired lease and an unknown node both confer nothing — dead, fail-closed.
            Some(delulu_broker::EffState::Expired { .. }) | None => Liveness::Unknown,
        }
    }

    fn note_plugin_signature(&mut self, node: &GrantId, signer: &str) {
        // Write the identity into the in-process audit log when a sink is attached (spec §3.1 step
        // 6). No-op with no tree/sink — observability, never enforcement (invariant 26 / trap 6).
        if let Some(tree) = self.tree.as_mut() {
            tree.record_plugin_signature(node, signer);
        }
    }
}

/// Map a broker [`delulu_broker::Denial`] to a [`CustodyDenial`], preserving its registered code.
/// The `&'static` code comes from the broker's own `code()` — no second code table.
fn denial_to_custody(d: delulu_broker::Denial) -> CustodyDenial {
    let diag = d.to_diagnostic();
    CustodyDenial { code: d.code(), message: diag.message }
}
