//! The Stage-1 diagnostic code registry (spec §10.3).
//!
//! Codes are allocated within domain ranges and NEVER reused. Every diagnostic the compiler
//! produces must carry a code registered here — the conformance suite's meta-test asserts it.

pub struct CodeInfo {
    pub code: &'static str,
    pub title: &'static str,
}

macro_rules! registry {
    ( $( $code:literal => $title:literal ),* $(,)? ) => {
        pub const REGISTRY: &[CodeInfo] = &[
            $( CodeInfo { code: $code, title: $title } ),*
        ];
    };
}

registry! {
    // DL01xx — lexical
    "DL0101" => "unexpected character",
    "DL0102" => "unterminated string literal",
    "DL0103" => "invalid escape sequence",
    "DL0104" => "invalid numeric literal",
    "DL0105" => "unterminated block comment",
    "DL0106" => "reserved word used as a declared name",
    "DL0107" => "bidirectional control character in source",
    "DL0108" => "line-break-like character in source (renders as a new line, does not act as one)",

    // DL02xx — parse
    "DL0201" => "expected a different token",
    "DL0202" => "expected an expression",
    "DL0203" => "expected a type",
    "DL0204" => "file must begin with a `module` declaration",
    "DL0205" => "expected a pattern",
    "DL0206" => "comparison operators are non-associative",
    "DL0207" => "invalid assignment target",
    "DL0208" => "expected an item",
    "DL0209" => "expected a statement terminator",
    "DL0210" => "expression nests too deeply",
    "DL0211" => "type nests too deeply",
    "DL0212" => "pattern nests too deeply",
    "DL0213" => "block nests too deeply",

    // DL03xx — names / modules
    "DL0301" => "unknown name",
    "DL0302" => "duplicate definition",
    "DL0303" => "unknown module in import",
    "DL0304" => "a cycle in the declaration graph (imports, or type aliases)",
    "DL0305" => "module-level mutable state is forbidden",
    "DL0306" => "unknown effect name",
    "DL0307" => "not a capability resource kind",

    // DL04xx — types
    "DL0401" => "type mismatch",
    "DL0402" => "mixed numeric types (no implicit coercion)",
    "DL0403" => "wrong number of arguments",
    "DL0404" => "not callable",
    "DL0405" => "unknown field or method",
    "DL0406" => "wrong number of type arguments",
    "DL0407" => "non-exhaustive match",
    "DL0408" => "condition must be Bool",
    "DL0409" => "`?` requires Result in a Result-returning function",
    "DL0410" => "generic variable used as both type and effect row",
    "DL0411" => "`for` iterates something that is not a list",
    "DL0412" => "`break` or `continue` outside a loop",
    "DL0413" => "unreachable match arm",
    "DL0414" => "a `let` or `var` binding never read",

    // DL05xx — effects
    "DL0501" => "function performs an effect not declared in its row",
    "DL0502" => "declared effect never performed",
    // DL0503 was retired pre-1.0 (Stage 9 release, ruling D22): it described an arity rule
    // ("at most one row variable per signature") the checker does not have — a benign
    // multi-row-variable signature is legal, and row honesty is enforced independently
    // (DL0501/DL0306, laundering probe on record). Codes are add-only from 1.0; a code that
    // cannot fire must not freeze. The number is never reused.
    "DL0504" => "conflicting bindings for row variable (rows never union-merge)",

    // DL06xx — capabilities & secrets
    "DL0601" => "capability type cannot be constructed or forged",
    "DL0602" => "secret value cannot flow here (Secret[T] is not T)",
    "DL0603" => "Secret.map requires a pure function",
    "DL0604" => "opaque type cannot be stringified or serialized",
    "DL0605" => "opaque type has no structural equality",

    // DL07xx — manifest / authority
    "DL0701" => "main's effect row exceeds the authority manifest",
    // DL0702 was retired pre-1.0 (ruling D22): "grant refused at startup" is a flow the CLI
    // never had — deny-by-default happens at derivation (DL0703), on both engines, which is
    // strictly better (a program is never refused for a capability it never exercises).
    // The number is never reused.
    "DL0703" => "root slice not granted",

    // DL08xx — plugins & grants (types reserved in Stage 1; runtime lands Stage 6)
    "DL0801" => "call through revoked plugin reference",
    "DL0802" => "grant exceeds holder's grant (attenuation violation)",
    "DL0803" => "function-typed argument to Contained plugin export",

    // DL10xx — packages / authority versioning (Stage 2)
    "DL1001" => "dependency authority exceeds its pin",
    "DL1002" => "locked authority hash mismatch (same version, different authority)",
    "DL1003" => "semver-authority violation: authority widened without a major version bump",
    "DL1004" => "malformed package manifest",
    "DL1005" => "package or re-export cycle",
    "DL1006" => "import is ambiguous between a local module and a dependency",
    "DL1007" => "git dependency without a pinned rev or tag",
    "DL1008" => "version conflict for one package name in the graph",
    "DL1009" => "package performs an effect not permitted by its own authority manifest",
    "DL1010" => "content hash mismatch (source changed under a locked version)",
    "DL1011" => "locked build requires resolution not present in delulu.lock",

    // DL11xx — trace / fuzz harness (Stage 2)
    "DL1101" => "effect-trace assertion violation (a runtime effect not in the static row)",
    "DL1102" => "repair did not produce an accepting program (fuzz harness)",

    // DL12xx — WASM backend / .dwx artifact (Stage 3)
    "DL1201" => "construct not supported by the WASM backend (runs on the interpreter instead)",
    "DL1202" => "artifact missing or invalid `delulu:authority` section",
    "DL1204" => "delulu:cap interface version unsupported by this toolchain",
    "DL1205" => "secret contents cannot enter the WASM guest (`--target wasm`)",
    "DL1206" => "engine parity self-check failure (compiler-bug class)",

    // DL13xx — foreign (C FFI + embedded Python) (Stage 4)
    "DL1301" => "unmarshallable type in a foreign signature (incl. Secret/opaque)",
    "DL1302" => "function-typed value crossing the foreign boundary (no callbacks — rule R-6a)",
    "DL1303" => "foreign lib used without a manifest entry or runtime grant",
    "DL1304" => "foreign symbol not found at bind time",
    "DL1305" => "python import not in the granted allowlist",
    "DL1306" => "foreign return failed shape validation (encoding or size)",
    "DL1307" => "python runtime unavailable",
    "DL1308" => "unsupported ABI string in a `foreign` block",

    // DL14xx — custody / broker (Stage 5). DL0802 (Stage-1 registry) activates from this stage.
    // NOTE: there is deliberately NO DL1404 — the range skips it (spec §8). Do not invent one.
    "DL1401" => "broker unreachable / protocol failure (fail closed)",
    "DL1402" => "lease expired (TTL)",
    "DL1403" => "lease revoked (carries the revoking audit seq)",
    "DL1405" => "audit chain verification failure",
    "DL1406" => "broker protocol version mismatch",
    "DL1407" => "delegation token invalid or already redeemed",
    "DL1408" => "isolation profile unavailable on this platform",
    "DL1409" => "foreign worker died (process isolation) — the isolated worker crashed; the host survived",
    // The Guard (Stage 5 chunk 6, phases 5k–5m): a dcg-inspired principal-approval layer in the
    // custody broker. Contiguous from DL1410 (the no-DL1404 gap above is untouched).
    "DL1410" => "guard refusal: guarded authority, no permit (names the exact guard request command)",
    "DL1411" => "guard request pending (carries the request id)",
    "DL1412" => "guard request denied (carries the principal's comment verbatim)",
    "DL1413" => "guard sealed refusal — not runtime-approvable; bypass does not lift it",
    "DL1414" => "guard owner code missing or invalid — admin verb refused",
    // Grant certificates (RFC 0001 phase F2, broker federation). Contiguous from DL1415.
    "DL1415" => "grant certificate chain does not verify to a configured trust anchor",
    "DL1416" => "grant certificate hop is not an attenuation of its issuer (carries the intersection)",
    "DL1417" => "grant certificate is outside its validity window",
    "DL1418" => "grant certificate refused: unsupported algorithm/dimension, or malformed",
    "DL1421" => "root issuance refused: strict mode requires an anchor-verified certificate (DISC-1)",

    // DL15xx — runtime plugins (Stage 6 "Live", spec §7). DL0801/DL0803 (reserved in Stage 1)
    // activate alongside these. DL1508 is a build-order-recorded addition (deviation 2): the spec
    // table has no container-corruption code, but a corrupt `.dpx` needs one, exactly as Stage 3
    // allocated DL1202 for the `.dwx`.
    "DL1501" => "manifest export signature does not match the plugin code (the manifest never overrides the code)",
    "DL1502" => "requested grant exceeds the plugin's declared ceiling",
    "DL1503" => "DIR version unsupported (rebuild the plugin)",
    "DL1504" => "Verified re-check failed (plugin code unsound or stale) — never falls back to Contained",
    "DL1505" => "Contained module imports outside its grant slice",
    "DL1506" => "plugin resource limit exceeded (plugin terminated and its grant node revoked)",
    "DL1507" => "plugin API version mismatch (rebuild the plugin)",
    "DL1508" => "malformed or tampered `.dpx` container (not a valid plugin artifact)",
    // The fail-closed side of R-6a (deviation 5). DL0803 refuses a function-typed argument that is
    // CONCRETELY present; this refuses the case where the signature is underdetermined, so R-6a
    // cannot be decided at all. A security rule must never be skippable because inference was
    // underdetermined — the two codes have different remedies, so they are different codes.
    "DL1509" => "a Contained plugin export's signature must be concrete at the `get` site (R-6a is otherwise undecidable)",
    // ed25519 plugin signatures (phase 6h, build-order deviation 8). A present-but-invalid signature
    // and an unsigned-but-required plugin are DIFFERENT faults with different remedies, so they get
    // different codes: DL1510 says "the signature does not verify"; DL1511 says "this grant requires
    // a signature and none is present". Reusing one code would make a message a lie (kitchen rule).
    "DL1510" => "plugin signature present but invalid (tampered content, wrong key, or malformed signature)",
    "DL1511" => "artifact is unsigned — it carries no signature at all (a DIFFERENT fault from one that fails to verify, DL1510/DL1705)",

    // DL16xx — actors and reference capabilities (Stage 7 "Concurrent", spec §10).
    // NOTE: there is deliberately NO DL1609 — the spec's table skips it (house rule mirroring
    // DL1404/DL1784). Do not invent one.
    "DL1601" => "non-sendable value crossing an actor boundary (incl. unconsumed iso; incl. PyObj pinning)",
    "DL1602" => "use of a binding after `consume`",
    "DL1603" => "alias violates a reference-capability deny property (incl. a `val` closure over a `ref` capture)",
    "DL1604" => "access denied by viewpoint/receiver capability (write via box; field via tag; sync call on tag)",
    "DL1605" => "recover block references a non-sendable outer binding",
    "DL1606" => "a behavior declares a return type (behaviors yield Unit at the send site)",
    "DL1607" => "reference capability invalid for this type (e.g. non-tag on an actor type)",
    "DL1608" => "identifier collides with a v0.7 keyword (`consume`/`recover`)",
    "DL1610" => "debug race-checker violation (compiler-bug class — file a bug)",

    // DL17xx — Surface (Stage 8). Spec §10 defines DL1701–DL1706 (tooling); DL1707 is the
    // assertion-failure panic (build-order deviation 5 — a Stage-8 construct faults under a
    // Stage-8 code; the Stage-1 09xx family stays frozen). The Atlas (DL1780/DL1781) and the
    // Palette (DL1790) — Surface addendum §3.2. DL1784 is deliberately never allocated
    // (house rule mirroring DL1404).
    "DL1701" => "LSP/workspace configuration error",
    "DL1702" => "formatter identity/idempotence violation (compiler-bug class — file a bug)",
    "DL1703" => "test authority exceeds the package test ceiling",
    "DL1704" => "catalog invalid: unknown key/placeholder, bad meta, or a welcome-override attempt — entry falls back to en-US",
    "DL1705" => "signature verification failed",
    "DL1706" => "registry index line invalid / semver-authority conflict at publish",
    "DL1707" => "assertion failed (a `test` assertion did not hold at runtime)",
    // Surface morphs (DL1710–DL1715) — Stage 8 §6.5, SYNTAX_MORPH_SPEC.md. A sub-block rather
    // than DL1708/1709 so a reader seeing DL171x knows it is the morph loader.
    "DL1710" => "morph is not bijective (a keyword renamed twice, or two keywords sharing one alias)",
    "DL1711" => "morph alias is another keyword's canonical spelling (the surface would mislead)",
    "DL1712" => "morph alias is not a single valid token",
    "DL1713" => "morph renames something that is not a renameable keyword",
    "DL1714" => "the requested morph is not available",
    "DL1715" => "the program uses one of the target morph's aliases as a name",
    "DL1780" => "atlas refused: the program has check errors — fix them first (no partial graph)",
    "DL1781" => "custody overlay unavailable — the broker daemon is not reachable; atlas emitted without it",
    "DL1790" => "invalid theme name or malformed theme.toml — using the `default` theme",

    // DL18xx — Delulu (Stage 9). Stability and deprecation ONLY: Stage 9 adds no language
    // features by definition, so this range can never grow a semantic code.
    "DL1801" => "use of a deprecated feature (RFC-linked)",
    "DL1802" => "package declares a newer language edition than this toolchain",

    // DL19xx — Industrial (Stage 10). Budget fixed in the spec §10: DL1901–DL1911 only;
    // anything further needs a build-order ruling.
    "DL1901" => "unknown attribute",
    "DL1902" => "mailbox overflow dropped a message under `drop-new` in abort mode",
    "DL1903" => "dependency version has a published security advisory",
    "DL1904" => "actuator command refused by its envelope",
    "DL1905" => "hardware actuation requested for an artifact that no simulation approved",
    "DL1906" => "native-code emission requested without the `exec.native` grant",
    "DL1907" => "compute dispatch refused by the device envelope",
    "DL1908" => "signature policy requires hybrid; artifact is classical-only or names an unknown algorithm",
    "DL1909" => "deploy plan authority exceeds environment profile",
    "DL1910" => "unvalidated (pre-KAT, unaudited) cryptography invoked without `--unstable`",
    "DL1911" => "compute adapter cannot attest independent below-adapter envelope enforcement",
    // Kernel artifacts (10h). Unsigned and invalid are DIFFERENT faults with different remedies,
    // exactly as DL1510/DL1511 are for plugins: "sign this" is not the same instruction as "these
    // bytes are not what they claim". Reusing one code would make one of the messages a lie.
    "DL1912" => "kernel artifact is malformed, unreadable, or its signature does not verify",
    "DL1913" => "kernel artifact is unsigned (kernels are always signed — spec §7.1)",

    // DL09xx — runtime
    "DL0901" => "integer overflow",
    "DL0902" => "division by zero",
    "DL0903" => "index out of bounds",
    "DL0904" => "capability scope violation",
    "DL0905" => "recursion depth exceeded",
    // DL0906 ("explicit panic") was retired pre-1.0 (ruling D22): no `panic` builtin exists in
    // the language (§5.8 — divergence is abort-class, results are values), so the code could
    // never fire. Freezing a code for a feature that does not exist strands agents keying off
    // it. The number is never reused; if a panic construct ever lands by RFC, it gets a new code.
    "DL0907" => "an internal invariant the checker should have guaranteed was violated (compiler-bug class)",
    "DL0908" => "an argument outside what the operation accepts",
    "DL0909" => "`main` returned an error: the program says it failed",
}

pub fn is_registered(code: &str) -> bool {
    REGISTRY.iter().any(|c| c.code == code)
}

/// The interned `&'static` form of a registered code, or `None` if this repository does not
/// allocate it.
///
/// # Why this exists (campaign finding DL1421-RENDER-1)
///
/// A wire protocol carries codes as owned strings, but a `Diagnostic` holds `&'static str`. The
/// broker client bridged that with a **hand-written allowlist** — a `match` naming every code the
/// daemon could answer with, falling back to `DL1401` for anything unrecognised. That list is a
/// second copy of a fact this registry already owns, and it drifted exactly as the project's design
/// rule 1 predicts ("the answer is one function referenced by both sides, not two lists kept in step
/// by hand"): `DL1421` — the DISC-1 strict-root refusal, the flagship diagnostic of that whole
/// mitigation — was never added, so an operator who hit it was shown `error[DL1401]` and
/// `delulu explain E-DL1421` described something they had not seen.
///
/// Deriving the mapping from the registry makes that class of drift impossible: a code this
/// repository allocates renders as itself, and only a genuinely unknown code falls back.
pub fn static_code(code: &str) -> Option<&'static str> {
    REGISTRY.iter().find(|c| c.code == code).map(|c| c.code)
}

/// Why a `DLxxxx` that looks like a code is not in [`REGISTRY`].
///
/// Four different facts wear the same costume — a code you cannot look up — and until this table
/// existed, telling them apart meant finding the right comment in the right file. That is no use
/// to the population this language is built for: an agent that reads `DL1012` in a specification
/// and asks the toolchain what it means was told `unknown code`, which is exactly what it is told
/// for a typo. A dead end and a decision are not the same answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Disposition {
    /// Allocated once, then withdrawn — the rule it named no longer exists. Never reissued.
    Retired,
    /// A number the ranges skip on purpose. It was never a code and never will be.
    NeverAllocated,
    /// Held open deliberately, so the range's next code does not have to move later.
    Reserved,
    /// A specification names it and the implementation does not have it. **This is a real gap**,
    /// kept visible rather than closed by quietly inventing the code or editing the spec.
    SpecifiedNotImplemented,
    /// Not a code at all — a number tests use *because* it is guaranteed absent, to prove a
    /// membership check can fail and that `explain` refuses what it does not know.
    ///
    /// Recorded here so the Survey stops calling it an unexplained absence, but deliberately NOT
    /// explainable: `delulu explain` must keep refusing it, or the canary stops being a canary.
    Sentinel,
}

impl Disposition {
    /// The stable lowercase name, for machine channels and for the Survey.
    pub fn word(self) -> &'static str {
        match self {
            Disposition::Retired => "retired",
            Disposition::NeverAllocated => "never-allocated",
            Disposition::Reserved => "reserved",
            Disposition::SpecifiedNotImplemented => "specified-not-implemented",
            Disposition::Sentinel => "sentinel",
        }
    }

    /// Whether `delulu explain` should answer for a code with this disposition.
    ///
    /// Every disposition is explainable except [`Disposition::Sentinel`], whose entire purpose is
    /// to be a code the toolchain does not recognise.
    pub fn is_explainable(self) -> bool {
        self != Disposition::Sentinel
    }
}

pub struct UnallocatedCode {
    pub code: &'static str,
    pub disposition: Disposition,
    /// What it was, and why it is not here — written for someone who found the code somewhere in
    /// the tree and needs to know whether they are looking at a defect.
    pub why: &'static str,
}

/// Every `DLxxxx` named somewhere in this repository that [`REGISTRY`] does not allocate.
///
/// The Survey reads this table (lexically — it depends on no crate here) so that a code with a
/// recorded disposition stops being reported as an unexplained absence, and `delulu explain`
/// answers from it instead of saying `unknown code`. **Adding a row is how you close that loop:**
/// a code left out of both the registry and this table is, correctly, still reported as a typo.
pub const UNALLOCATED: &[UnallocatedCode] = &[
    UnallocatedCode {
        code: "DL0503",
        disposition: Disposition::Retired,
        why: "It named an arity rule the checker does not have: a multi-row-variable signature is \
              legal, row honesty is enforced per variable by DL0501, and a multi-variable row term \
              is refused at resolution by DL0306. Retired rather than frozen unreachable, so the \
              coverage law never has to carry a code nothing can emit (ruling D22).",
    },
    UnallocatedCode {
        code: "DL0702",
        disposition: Disposition::Retired,
        why: "One of three codes that could never fire, retired at the 1.0 coverage gate rather \
              than frozen unreachable (ruling D22). See `crates/delulu-conform/src/tests.rs`.",
    },
    UnallocatedCode {
        code: "DL0906",
        disposition: Disposition::Retired,
        why: "One of three codes that could never fire, retired at the 1.0 coverage gate rather \
              than frozen unreachable (ruling D22). See `crates/delulu-conform/src/tests.rs`.",
    },
    UnallocatedCode {
        code: "DL1012",
        disposition: Disposition::SpecifiedNotImplemented,
        why: "`docs/design/STAGE2_SPECIFICATION.md` rule VIS-1 says that referencing an item which \
              is not cross-package-visible is DL1012. No such code is allocated and nothing emits \
              it. Recorded as an open gap rather than closed by inventing a code the checker does \
              not raise or by editing the specification to match the implementation.",
    },
    UnallocatedCode {
        code: "DL1203",
        disposition: Disposition::SpecifiedNotImplemented,
        why: "`docs/design/STAGE3_SPECIFICATION.md` tabulates DL1203 for an artifact hash/receipt \
              conflict (a receipt exists but the hash differs) with `requires_human: true`. No \
              such code is allocated. Recorded as an open gap; a tamper-shaped condition is worth \
              keeping visible rather than silently dropping from the specification.",
    },
    UnallocatedCode {
        code: "DL1404",
        disposition: Disposition::NeverAllocated,
        why: "The DL14xx custody range skips it deliberately (spec §8), and the comment above the \
              range in this file says so. It is the original of the house rule the others below \
              mirror. Do not invent one.",
    },
    UnallocatedCode {
        code: "DL1419",
        disposition: Disposition::NeverAllocated,
        why: "RFC 0001 penciled DL1419/DL1420 in for uplink-lease expiry. Not adding them was the \
              better answer: an expired uplink is the ordinary DL1402 and a bad bundle the \
              existing DL1405, so a parallel expiry path would have been a second place for \
              liveness to be wrong (`docs/design/STAGE10_BUILD_ORDER.md`).",
    },
    UnallocatedCode {
        code: "DL1420",
        disposition: Disposition::NeverAllocated,
        why: "The other half of the DL1419/DL1420 pair RFC 0001 penciled in and this project \
              deliberately did not allocate (`docs/design/STAGE10_BUILD_ORDER.md`).",
    },
    UnallocatedCode {
        code: "DL1609",
        disposition: Disposition::NeverAllocated,
        why: "The Stage-7 actor table skips it, mirroring the DL1404 house rule. The comment above \
              the DL16xx range in this file says so. Do not invent one.",
    },
    UnallocatedCode {
        code: "DL1708",
        disposition: Disposition::NeverAllocated,
        why: "The morph loader was given its own DL1710–DL1714 sub-block instead of continuing the \
              DL170x run, so that a reader seeing a DL171x knows immediately which subsystem \
              raised it. This code and the one after it were both left unallocated.",
    },
    UnallocatedCode {
        code: "DL1709",
        disposition: Disposition::NeverAllocated,
        why: "The other half of the pair skipped when the morph loader was given its own \
              DL1710–DL1714 sub-block. See DL1708.",
    },
    UnallocatedCode {
        code: "DL1784",
        disposition: Disposition::NeverAllocated,
        why: "Never allocated in the Surface addendum's DL178x block, mirroring the DL1404 house \
              rule. The comment above the DL17xx range in this file says so.",
    },
    UnallocatedCode {
        code: "DL9999",
        disposition: Disposition::Sentinel,
        why: "Not a diagnostic at all. It is the deliberately-invalid code the registry guard's own \
              test asserts is absent (`crates/delulu-conform/src/rules.rs`), and the one \
              `cli_contract` hands to `delulu explain` to prove it refuses what it does not know. \
              Both uses depend on it staying unrecognised, so it is recorded here and deliberately \
              left unexplainable.",
    },
];

/// The recorded disposition of a code the registry does not allocate, if there is one.
pub fn unallocated(code: &str) -> Option<&'static UnallocatedCode> {
    UNALLOCATED.iter().find(|u| u.code == code)
}

/// The minimum length that counts as a real explanation rather than a restated title. Chosen so
/// that a one-sentence paraphrase does not pass: `delulu explain` exists to say what happened, why
/// the rule is there, and what to do — three things do not fit in a sentence.
pub const MIN_EXPLAIN_BODY: usize = 160;

pub fn code_title(code: &str) -> Option<&'static str> {
    REGISTRY.iter().find(|c| c.code == code).map(|c| c.title)
}

/// The reachability-not-behavior honesty caveat carried, verbatim from spec §10, by EVERY DL13xx
/// explain text (Stage 4 trap 1). The word "sandbox" is deliberately absent: Stage 4 bounds
/// reachability, not behavior, and every foreign diagnostic links forward to Stage 5 for actual
/// containment.
const FOREIGN_CAVEAT: &str = "Honesty (spec §10): Foreign code is outside the effect guarantee; the language bounds \
     reachability (grant + capability + ForeignCall in every row), not behavior. Containment of \
     behavior is process-level until Stage 5's foreign workers, and microVM-level after.";

/// The Stage-5 revocation latency bound, VERBATIM from spec §4.2 (normative — playbook trap 3:
/// never claim "immediate"). This exact wording appears in `delulu explain E-REVOKE` and in the
/// audit record of every revocation; no stronger claim is made anywhere.
pub const REVOCATION_BOUND: &str = "synchronous class — before the next use; epoch class — within \
     one epoch interval (≤ 50 ms default)";

/// The Stage-5 guard policy-change latency bound (addendum ruling 4 / criterion 11). It reuses the
/// §4.2 revocation sentence PATTERN **verbatim**: everything after the leading subject is
/// byte-identical to [`REVOCATION_BOUND`] (the `guard_policy_bound_reuses_the_revocation_pattern`
/// test enforces it). Emitted at every guard policy edit, exactly as `REVOCATION_BOUND` rides in
/// every revocation.
pub const GUARD_POLICY_BOUND: &str = "guard policy changes take effect: synchronous class — before \
     the next use; epoch class — within one epoch interval (≤ 50 ms default)";

/// The Guard honesty caveat (addendum §2.8, spec §10 tradition), carried VERBATIM by every guard
/// explain body and the `E-GUARD` topic. `warn` tier and bypass are awareness, not enforcement.
pub const GUARD_CAVEAT: &str = "Honesty (addendum §2.8, spec §10): The guard supervises what DeluluLang programs holding \
     DELEGATED grants can do. It does not defend against a malicious same-OS-user process that never \
     speaks Delulu — the same honesty as DL1401's \"not against the OS user\". The owner code raises \
     the bar only while the principal keeps it out of agent-visible context. The `warn` tier and \
     bypass mode are awareness mechanisms, not enforcement. This is never claimed otherwise.";

/// The exact banner printed whenever guard bypass is ENABLED (`--dangerously-bypass-guard` or
/// `delulu guard bypass on`), echoing Claude Code's `--dangerously-skip-permissions` shape
/// (addendum §2.6, spec-fixed text).
pub const GUARD_BYPASS_BANNER: &str = "!! GUARD BYPASSED — --dangerously-bypass-guard !!\n\
     The guard is the approval checkpoint between delegated agents and the classes where a mistake \
     is catastrophic or the type system's guarantees end: declassification of secrets, and native \
     (foreign) code. Bypassing it means any agent holding any lease uses those classes WITHOUT YOUR \
     KNOWLEDGE until you read the audit log. Sealed rules still hold; every bypassed use is still \
     audited. Turn the guard back on with `delulu guard bypass off`.";

/// Every explanation topic [`topic_explain`] answers, as `delulu explain E-<TOPIC>` takes it. One
/// list, read by `delulu toolchain` (P4-02); a test proves each resolves and that no other does.
pub const TOPICS: &[&str] = &["ACTOR", "GUARD", "ATLAS", "PALETTE", "REVOKE", "PLUGIN", "SANDBOX"];

/// A named explanation topic (not a diagnostic code): `delulu explain E-REVOKE` / `E-GUARD`. Returns
/// `(title, body)`. Topics carry normative honesty text the spec mandates verbatim (Stage 5
/// playbook 5j); unlike codes they explain a *semantics*, not a single failure.
pub fn topic_explain(topic: &str) -> Option<(&'static str, String)> {
    match topic {
        "ACTOR" => Some((
            "actors and reference capabilities: compile-time data-race freedom (Stage 7)",
            String::from(
                "DeluluLang's concurrency is the actor model with Pony-style reference \
                 capabilities. Every value has an rcap — iso (unique), trn (sole writer), ref \
                 (shared mutable within one actor), val (deeply immutable), box (read-only \
                 view), tag (opaque identity) — checked as a SECOND axis beside effect rows: a \
                 `val` closure can still be `!{Write}`; both axes are checked at send sites.\n\n\
                 Everything crossing an actor boundary must be sendable: `iso` (consumed — \
                 uniqueness proven; DL1601 with an exact `consume` repair otherwise), `val`, or \
                 `tag`. Behaviors are atomic turns; `fn` methods run only in the actor's own \
                 turn (a sync call on an actor reference is DL1604 — outsiders hold tag, and \
                 messages are the only cross-actor interface). Asynchrony is the `Async` \
                 EFFECT in the same rows — no futures runtime, no await, no colored functions; \
                 `Promise[T]` is a library actor. Every send site's row contains the target \
                 behavior's row (`{Async} ∪ row(beh)`), so whole-program authority remains \
                 row(main) across the actor boundary — `delulu why <Effect>` walks the chain, \
                 and `--assert-trace` replays it on the runtime witness with causal \
                 actor/turn/cause attribution.\n\n\
                 Honesty and threat-model caveats (spec §11, carried verbatim):\n\
                 - Compile-time data-race freedom covers DeluluLang code; foreign code and \
                 Contained plugins are bounded by their Stage-4/5/6 layers, not by rcaps.\n\
                 - Deadlock, livelock, starvation, and mailbox exhaustion are not prevented — \
                 the guarantee is race freedom, not liveness. Unbounded mailboxes can exhaust \
                 memory; backpressure is post-1.0.\n\
                 - The rcap tables are adopted from Pony's proven design; our own property-test \
                 validation (criterion 8) is a ship-gate, and mechanized proof remains Delulu \
                 Core future work.\n\
                 - WASM-engine concurrency is cooperative single-threaded in v0.7 — semantics \
                 identical, parallelism absent, labeled in output.\n\
                 - Message ordering is per-sender-pair FIFO only; no global order, no \
                 delivery-time bounds.\n\n\
                 The native scheduler pins each actor to one worker at spawn (build-order \
                 deviation 3 — worker-owned actors, zero unsafe); an iso send MOVES by rebuild \
                 (deviation 7 — observationally the spec's pointer handoff, verified unaliased \
                 under `--debug-rcaps`, DL1610 on a violated proof). `--debug-rcaps` is a \
                 compiler-bug detector, never the guarantee: race freedom is static.",
            ),
        )),
        "GUARD" => Some((
            "the Guard: a principal-approval layer over delegated custody (Stage 5 addendum)",
            format!(
                "The Guard supervises what DELEGATED (non-root) grants may do with the classes where \
                 the type system's guarantees end or a mistake is catastrophic — declassification of \
                 secrets, and native (foreign) code. Enforcement keys on TREE POSITION, never holder \
                 identity: root nodes are principal-held by construction and pass without guard \
                 interaction; delegated nodes are agent-held and are gated.\n\n\
                 A policy is a set of rules `class:pattern -> tier`:\n\
                 - warn    — the use proceeds; the agent is warned and a `guard_warn` event is audited.\n\
                 - guarded — refused (DL1410) unless a matching PERMIT exists. An agent escalates with \
                 `delulu guard request <node> --use <class:pattern> --why \"...\"`; the principal \
                 approves (`delulu guard approve <id>`) or denies (`deny <id> --comment \"...\"`, \
                 carried back to the agent as DL1412). While a request is pending a retried use is \
                 DL1411.\n\
                 - sealed  — refused (DL1413) ALWAYS; not runtime-approvable and bypass does not lift \
                 it. Only a principal policy edit unseals it.\n\n\
                 Permits are broker-held, never bearer tokens; daemon-memory only (a restart clears \
                 them). Guard ADMIN verbs (approve/deny/policy/bypass) need the owner code the daemon \
                 prints once at `broker start`. Bypass (`--dangerously-bypass-guard` / `guard bypass \
                 on`) lifts every guarded rule to audited-and-warned; it never touches sealed rules \
                 and never touches auditing. {GUARD_POLICY_BOUND}.\n\n\
                 {GUARD_CAVEAT}"
            ),
        )),
        "ATLAS" => Some((
            "the Atlas: a typed, deterministic code + authority graph (Surface addendum §2)",
            String::from(
                "`delulu atlas` builds a typed graph of a CHECKED program from compiler facts only — \
                 resolved names, typed effect rows, checked authority. There are no confidence tags: \
                 an edge either is a checked fact (and appears) or it is not (and does not).\n\n\
                 Node kinds: package, module, function, type, effect, resource (an fs path class, a \
                 net host, a secret name), foreign (a C symbol or Python module). Edge kinds: \
                 contains, depends_on, imports, calls, uses_type, performs (function→effect, from \
                 the checked row), requires (function/package→resource, from the authority report), \
                 foreign, declassifies, and delegates (the custody overlay only).\n\n\
                 Formats per consumer: `--format tree` (the default terminal overview), `--format \
                 digest` (token-budgeted Markdown for an LLM, self-describing, ending in a \
                 \"Querying further\" footer that teaches the query verbs), `--format json` (the \
                 versioned `atlas/1` machine channel — additive-only, NEVER colored), and \
                 `--format dot`/`mermaid`/`html`. Query verbs answer small questions without loading \
                 the whole graph: `delulu atlas node <name>`, `callers <fn>`, `calls <fn>`, `path \
                 <A> <B>` (typed hops), and `why <Effect|resource>` (a graph-shaped sibling of \
                 `delulu why`). `--budget <N>` caps any textual answer at ~N tokens (a chars/4 \
                 heuristic); truncation is always explicit.\n\n\
                 Refusals are honest: if `delulu check` reports errors the atlas refuses with DL1780 \
                 and builds no partial graph; if `--custody` is asked for but the broker daemon is \
                 unreachable the overlay degrades to a DL1781 note and the atlas is still emitted \
                 without it.\n\n\
                 Honesty: the atlas is a static map of checked facts, not a runtime trace; calls \
                 through function values may be under-approximated. The custody overlay reflects \
                 broker state at the moment of the query and is awareness, not enforcement (the \
                 Guard enforces). No claim of a \"complete call graph\" or \"always up to date\" is \
                 ever made.",
            ),
        )),
        "PALETTE" => Some((
            "the Palette: role-based color for human CLI output (Surface addendum §2.5)",
            String::from(
                "The Palette gives every human-facing surface one color vocabulary. Renderers name a \
                 semantic ROLE — error, warning, note, code, span_primary, span_secondary, effect, \
                 authority, guard_banner, success, path, repair, heading — and the active THEME maps \
                 the role to a color. Renderers never hardcode a color, so themes and accessibility \
                 stay in one place.\n\n\
                 Whether color is emitted (first match wins): the `--color never|always|auto` flag, \
                 then `DELULU_COLOR`, then `NO_COLOR` (any value ⇒ off; https://no-color.org), then \
                 auto (on iff the stream is a TTY). `NO_COLOR` beats `DELULU_COLOR=always`, but the \
                 explicit `--color always` flag beats `NO_COLOR` — a per-invocation flag is the user \
                 speaking now. Piped (non-TTY) output is colorless by default.\n\n\
                 Themes: `default` (colorblind-safe — never distinguishes by red/green alone; the \
                 severity WORD is the primary signal), `bright` (higher contrast), and `mono` \
                 (bold/underline only, zero color SGR). Select with `--theme <name>`, then \
                 `DELULU_THEME`, then a theme file (`$DELULU_THEME_FILE` if set, else \
                 `~/.delulu/theme.toml`) whose `theme = \"name\"` key plus an optional `[roles]` \
                 table overrides individual roles with named 16-color values. A bad theme name, an \
                 oversized/unreadable/non-UTF-8 file, or a malformed one is DL1790 (a warning) and \
                 falls back to `default` — never a hard failure.\n\n\
                 Machine channels are NEVER colored: `--json` output and the `atlas/1` graph carry \
                 zero SGR bytes regardless of any of the above, so an agent parsing them never has to \
                 strip escapes. Full syntax highlighting of source snippets is deferred to Stage 8 \
                 proper."
            ),
        )),
        "REVOKE" => Some((
            "revocation semantics and the stated latency bound (spec §4.2, normative)",
            format!(
                "Revocation takes effect: {REVOCATION_BOUND}. This bound appears in `delulu \
                 explain E-REVOKE` and in the audit record of every revocation. No stronger claim \
                 is made anywhere.\n\n\
                 Synchronous class — validated by a broker round-trip per use: Declassify \
                 (expose), FsWrite ops, Net ops, foreign bind, plugin load (Stage 6), and later \
                 Actuate (Stage 10). Epoch class — validated locally against cached scope data + \
                 a revocation epoch the runtime refreshes at most every 50 ms (config \
                 `--epoch-ms`, ceiling 250): Read ops, Clock, Rand, Console.\n\n\
                 Honesty (spec §10): Revocation bounds are those of §4.2 — \"immediate\" is never \
                 claimed."
            ),
        )),
        "PLUGIN" => Some((
            "runtime plugins: Verified and Contained, the load sequence, and the honesty caveats (Stage 6 \"Live\")",
            String::from(
                "A plugin is code that arrives AFTER compile time and still cannot exceed its grant. \
                 Two classes ship, and the class is DECLARED, never inferred (a `.dpx` claiming \
                 Verified whose DIR fails any check is refused — DL1504 — and NEVER falls back to \
                 Contained):\n\
                 - Plugin[Verified] ships DIR (the Delulu typed IR) and is RE-CHECKED at load: the \
                 loader replays the compiler's own resolve + check over the shipped module, so a \
                 Verified export carries its re-verified per-function row. Verified plugins run on the \
                 host's own engine.\n\
                 - Plugin[Contained] ships opaque WASM and is confined at the MODULE boundary: its \
                 imports must fit the grant-derived slice (DL1505), and — rule R-1 — every export \
                 types at `effects(grant)`, whatever its manifest claims.\n\n\
                 The load sequence is an ORDER (spec §3.1): (1) container + `plugin.api` (DL1507); (2) \
                 class check; (3) manifest ceiling `grant ⊑ plugin.authority` (DL1502, intersection = \
                 exact narrowing repair); (4) holder check `grant ⊑ holder` at the broker (DL0802) → a \
                 child grant node; (5) class-specific verification; (6) signature policy; (7) \
                 instantiate. `delulu plugin verify` runs steps 1, 2, 5 without instantiating and gives \
                 identical verdicts to a real load.\n\n\
                 NOTATION (build-order deviation 4): the spec writes `load[C](…)` and `p.get[F](…)`, \
                 but the grammar has no turbofish (Stage-1 §6). These are inference-from-context: \
                 `let p: Plugin[Contained] = load(host, path, grant)?` and \
                 `let f: fn(Str) -> Str ! {} = p.get(\"shout\")?`. Do NOT copy the bracket form out of \
                 the spec — it will not parse. R-6a still fires at the `get` site: a function-typed \
                 parameter in a Contained `F` is DL0803, and an underdetermined `F` is DL1509.\n\n\
                 R-GET AT RUN TIME (RW 4.95): the annotation is what a running `get` checks the export against — \
                 exact parameter and return types, and the export's row inside `F`'s. A `get` at a narrower row \
                 or other types answers `VerifyFailed` and hands out nothing, so copy an export's real signature \
                 (`delulu plugin inspect FILE.dpx --json`, `exports`). A program loads only Verified plugins in \
                 this build: `Plugin[Contained]` is refused at `load` (RW 4.96).\n\n\
                 SINGLE-MODULE (build-order deviation 3): a plugin package is exactly one module in \
                 v0.6. A multi-module package is refused cleanly at build with DL1004 (\"plugin \
                 packages are single-module in v0.6\") — no partial artifact, no fake repair. \
                 Multi-module packages are on the post-v0.6 RFC ledger.\n\n\
                 DIAGNOSTICS (spec §7 + build-order deviations 2 and 8): DL1501 manifest/export string \
                 disagrees with the code; DL1502 grant exceeds the ceiling; DL1503 DIR version \
                 unsupported; DL1504 Verified re-check failed (never a Contained fallback); DL1505 \
                 Contained imports outside the grant slice; DL1506 resource limit exceeded (terminated \
                 + node revoked); DL1507 API mismatch; DL1508 a malformed or tampered `.dpx` container \
                 (deviation 2 — the container-corruption code the spec table lacked, mirroring Stage \
                 3's DL1202); DL1509 an underdetermined Contained `get` signature (R-6a undecidable); \
                 DL1510 a present-but-invalid signature; DL1511 an unsigned plugin under a \
                 `require_signed` grant. DL1510 and DL1511 are DIFFERENT faults with different \
                 remedies (deviation 8): a badly-signed artifact is not the same as an unsigned one.\n\n\
                 WINDOWS (build-order deviation 7): in-process CPU/wall enforcement for a Contained (or \
                 Verified-on-WASM) plugin uses host-initiated wasm traps, whose unwind fastfails the \
                 host process on Windows with wasmtime 27. So on Windows, contained execution is \
                 REFUSED up front with an honest `EnforcementUnsupported` — before any store exists — \
                 rather than risk an uncatchable host crash: not a limit hit (never DL1506, never an \
                 authority-widening repair), not a plugin fault. The enforcement-grade platform for \
                 hostile Contained code is the WASM engine on Linux (spec §5.4); Verified plugins run \
                 on all platforms via the interpreter. Verified platforms are Windows (with the caveat \
                 above) and Linux; macOS compiles the full enforcement path by construction (the gate \
                 is `cfg(not(windows))`, and wasmtime treats macOS as a first-class Unix signal-path \
                 platform) and is EXPECTED to work but is UNVERIFIED in this kitchen — no witness has \
                 run on a Mac, and nothing is claimed passing where unrun. Out-of-process enforcement \
                 is RFC-deferred.\n\n\
                 HONESTY AND THREAT-MODEL CAVEATS (spec §10, verbatim):\n\
                 - The Verified/Contained split is a TRUST STATEMENT, NOT A QUALITY RANKING: Verified = \
                 re-proved per-function at load; Contained = confined at module boundary. The type \
                 system keeps them honest by construction (R-1) — a Contained plugin's \"read-only\" \
                 export TYPES AS everything its module was granted.\n\
                 - Signatures authenticate ORIGIN, not behavior; a signed plugin is not a safe plugin.\n\
                 - Resource limits bound CPU/memory/wall-clock, NOT I/O volume within granted scopes \
                 (an I/O-quota grant dimension is a post-1.0 RFC).\n\
                 - Interpreter-engine limits are best-effort (§5.4); hostile code belongs on the WASM \
                 engine.\n\
                 - Plugins share the host's microVM in v1.0; per-plugin VMs are future work.\n\n\
                 Stage 6 is the promise kept: code that arrives at runtime and still cannot exceed its \
                 grant.",
            ),
        )),
        "SANDBOX" => Some((
            "the sandbox: a guest that holds no authority, and an OS jail under it (PS-A)",
            String::from(
                "`delulu run app.delulu --sandbox` runs the program as a GUEST PROCESS that holds no \
                 authority of its own. Its `root` grants nothing; every capability it obtains is an \
                 opaque handle the host minted, and every effect is one frame on \
                 `delulu-sandbox-channel/3` that the HOST performs — under exactly the checks an \
                 ordinary run makes. There is nothing for the guest to widen: a handle means whatever \
                 the host's table says it means, and it means nothing anywhere else.\n\n\
                 Under that, the operating system refuses what the guest was never given, so a guest \
                 that escapes the interpreter — foreign code, a bug, a deliberate exploit — still \
                 cannot act. Each platform enforces what it actually has, and the run report says \
                 which:\n\
                 - Windows: a Job Object applied to a SUSPENDED child, before its first instruction — \
                 one process, a memory ceiling, a processor-time ceiling, killed with the host, no \
                 desktop, clipboard or global atoms.\n\
                 - Linux: no-new-privs, PDEATHSIG, heap and processor-time ceilings, no core dump; \
                 then, installed by the guest on itself, a Landlock ruleset — nothing writable \
                 anywhere, reads only from the system paths and its own /proc entry, no TCP bind or \
                 connect — and a seccomp filter: no new programs, no debugger, no namespace, mount or \
                 kernel-module calls, no new sockets.\n\
                 - macOS: a processor-time ceiling and no core dump, plus a deny-default Seatbelt \
                 profile permitting only reads, one sysctl class, the guest's own exec and its channel \
                 socket.\n\n\
                 Profiles (`--sandbox-profile dev|contained|hostile-agent`) differ in what a guest may \
                 CONSUME, never in who performs its effects. `--limits mem=N,cpu=S` may narrow a \
                 profile and never widen it. `--mode audit` performs nothing and reports the policy \
                 and the authority a run would need. `sandbox policy <file> --json` reports the same \
                 without running, and `sandbox status` reports what this host can confine, from a real \
                 launch, plus the sandbox records in its audit chain.\n\n\
                 Read the REPORT (`--report-out F`), not the program's output, which the program writes \
                 to and could forge. Its `sandbox` object names the requested and actual level, the \
                 guarantees the host ACTUALLY applied, `posture` (the same questions answered from \
                 those guarantees), `limitations` (every question nothing is enforcing), \
                 `fully_enforced`, `denied` (what the program tried and was refused, with codes) and a \
                 `policy_hash`.\n\n\
                 The network is the host's too (PS-B-02). A guest's `http.get` is one more request the \
                 host performs, with the same egress client an ordinary run uses: hosts by grant \
                 allowlist, each name resolved once host-side and pinned, special-use addresses refused \
                 unless the host was granted with `net.special=`, redirects re-checked, the response \
                 bounded, TLS verified against the platform's trust store. The guest has no resolver, \
                 and what crosses back is a body or a `NetErr` — never an address. The report's `egress` \
                 object says what became of each request, and a refused one is in `denied`.\n\n\
                 Honesty and threat-model caveats, carried because the shape of this feature invites \
                 the opposite assumption:\n\
                 - It is NOT a substitute for the separate OS account of `DEPLOYMENT.md` Tier 2. On \
                 macOS the guest runs as the SAME OS user, so this is a second wall under the account \
                 boundary, not instead of it, and `limitations` says `identity_separation` there. On \
                 Windows the guest runs as a per-run AppContainer with no capabilities (PS-B-03): no \
                 network and none of the operator's files. On Linux, where the host allows user \
                 namespaces, it runs as a subordinate uid with no groups or capabilities (PS-B-03b): \
                 none of the files only the operator's account may read, though what EVERY account may \
                 read stays readable; where the host forbids them (Ubuntu's default) it is the SAME OS \
                 user and the report says so. The broker, the CLI and every run without `--sandbox` are \
                 still the operator, so the account boundary is still the one that covers them.\n\
                 - It does not carry every program yet. Actors, foreign C, Python, plugins, accelerators \
                 (`Compute`) and secrets are REFUSED rather than run unconfined (actuators and sensors are \
                 carried: the host performs each command against the run's device broker), because a sandbox that quietly did not \
                 apply is the failure this design exists to prevent. That is also why `--sandbox` is \
                 not yet the default it is meant to become.\n\
                 - Reads are confined on Linux (Landlock, to the system paths) and on Windows (the \
                 AppContainer reaches none of the operator's files). On macOS a guest can still read the \
                 filesystem except the state directory, which its profile refuses; what stops it acting \
                 on what it read is the other layers.\n\
                 - Landlock mediates TCP, not UDP or raw sockets, so the guarantee says `TCP`.\n\
                 - A boundary that was not applied is never reported as applied, and a host that cannot \
                 apply one says so. If you are deciding whether to run unfamiliar code, `limitations` \
                 is the field to read, not `host_guarantees`.\n\
                 - `--sandbox=off` is the explicit opposite, and saying it is the point: an unconfined \
                 run should be a sentence someone wrote, not a default nobody noticed.\n\
                 - An operator may REQUIRE the sandbox on a host (`delulu sandbox require`, PS-B-06). \
                 Then `run` without `--sandbox`, `test` and `repl` are refused, and the only way past \
                 it is BREAK-GLASS: a ticket signed by a key the policy pins, naming one program, valid \
                 for at most a day, spent on first use, announced on standard error, in the run report \
                 and in the audit chain. It relaxes the sandbox and nothing else, and no program can \
                 reach it: it is a flag an operator types.",
            ),
        )),
        _ => None,
    }
}

/// A longer, human-facing explanation for a diagnostic code, printed by `delulu explain <code>`
/// beneath the title. Only codes whose behavior carries a normative caveat define one; the rest
/// return `None` and `explain` prints the title alone. Every DL13xx (foreign) explanation appends
/// [`FOREIGN_CAVEAT`] verbatim (README honesty clause 4 / Stage-4 trap 1).
pub fn code_explain(code: &str) -> Option<String> {
    let body = match code {
        // ===== DL01xx — lexing =============================================
        "DL0101" => "The lexer met a character that cannot begin any token. Usually a stray \
             non-ASCII character pasted from a document, a smart quote where a straight one was \
             meant, or a control character. Delete it, or replace it with the ASCII it stands for. \
             A word written in another script (`café`, `计算`) is refused once, as a whole: an \
             identifier is ASCII letters, digits and `_`, so that every name reads one way to every \
             reviewer. Spell it in ASCII. A file that is not UTF-8 is refused here too, at its first \
             byte that begins no UTF-8 character: source is UTF-8, so save the file as UTF-8.",
        "DL0102" => "A string literal opened and the file ended before it closed. Add the closing \
             quote. If the string was meant to span lines, note that a string literal does not: \
             break it into pieces or use an escape.",
        "DL0103" => "A backslash in a string was followed by a character that is not an escape. The \
             recognized escapes are `\\n`, `\\t`, `\\r`, `\\0`, `\\\\`, `\\\"`. To write a literal \
             backslash, double it.",
        "DL0104" => "A numeric literal is not a valid number: an integer too large for `Int`, a \
             float too large or too small for `Float`, a float with a malformed exponent, or digits \
             in a base that does not have them. Integer literals must fit in a signed 64-bit `Int` — \
             there is no automatic promotion, because a silent widening is a silent change of \
             meaning. Float literals must name a value `Float` (f64) can actually hold: `1.0e400` \
             would become `inf` and `1.0e-400` would become `0.0`, and a literal whose value is not \
             the value you wrote is refused on the same reasoning. Infinity is still reachable by \
             computing it (`1.0 / 0.0`); what you cannot do is spell it as a finite number. An `Int` \
             is written in decimal, hexadecimal (`0xFF`), octal (`0o755`) or binary (`0b1010`), its \
             digits grouped by `_` if you like (`1_000_000`, `0b1111_0000`), and a digit its base \
             lacks is refused by name (`0b102`, `0o8`). A literal is a value, never a bit pattern \
             read as a negative number: `0xFFFF_FFFF_FFFF_FFFF` is past `Int`'s largest, so write a \
             pattern with the top bit set as `1 << 63`, or as `~` of the bits it leaves clear (`~0` \
             is every bit). (The `0b` and `0o` bases: RW 2.35, D-V2-226.)",
        "DL0105" => "A block comment opened with `/*` and the file ended before `*/`. Block \
             comments NEST, so an inner `/*` needs its own close — count them from the top of the \
             comment. Nesting is deliberate: it lets you comment out a region that already contains \
             comments, which is the one time you actually need to.",
        "DL0106" => "This name is RESERVED and cannot be declared. Six reserved words are the reference \
             capabilities a type can carry (`iso`, `trn`, `ref`, `val`, `box`, `tag`). Three keep a \
             declaration from posing as an authority-bearing type (`plugin`, `secret`, `cap`). The rest \
             are kept for a future stage (`async`, `await`, `trait`, `impl`, `where`, `pure`). The word is \
             still legal as a member name after `.`, which is how `root.secret(…)` coexists with \
             `secret` being reserved. Reserving a word early is a promise that adding it later will not \
             break your code — the alternative is a breaking change dressed as a feature.",
        "DL0107" => "A Unicode bidirectional control character was found in the raw source. These \
             characters reorder how text RENDERS without changing how it LEXES, so a reviewer can \
             be shown one program while the compiler reads another — the 'Trojan Source' attack \
             (CVE-2021-42574). For a language whose purpose includes reviewing code an AI wrote, \
             that is an attack on the reviewer, so it is refused rather than warned about. \
             Identifiers are ASCII-only, so the character can only have come from a comment or a \
             string. If a string genuinely needs the code point, write it as an escape (`\\u{202e}`), \
             which is visible in review and accepted.",
        "DL0108" => "A character that RENDERS as a line break but does not ACT as one was found in \
             the raw source: vertical tab (U+000B), form feed (U+000C), NEXT LINE (U+0085), LINE \
             SEPARATOR (U+2028), PARAGRAPH SEPARATOR (U+2029), or a lone carriage return. Editors, \
             terminals, diff viewers, GitHub and Unicode's own line-splitting all show a new line; \
             this lexer ends a `//` comment only at `\\n` and inserts a statement terminator only at \
             `\\n`. Two consequences were observed, both checking clean. First, and the reason this \
             is refused rather than warned about: a comment SWALLOWS the next rendered line, so a \
             reviewer sees a line of code — a guard clause, a bounds check — that the compiler never \
             compiles. That is Trojan Source inverted, and worse, because the reviewer is looking \
             directly at the protection that is not there. Second, two statements the reviewer sees \
             on separate lines are silently JOINED. `\\r\\n` is a normal Windows line ending and is \
             always fine; only a STRAY `\\r` is refused. If a string genuinely needs one of these \
             code points, write the escape (`\\u{2028}`) — plain ASCII in source, visible in review.",

        // ===== DL02xx — parsing ============================================
        "DL0201" => "The parser expected one specific token and found another. The message names \
             both. This is the general parse error; where a more specific one exists (a type \
             position, an expression position, a pattern) you will get that instead, because a \
             precise code is something tooling can act on.",
        "DL0202" => "An expression was required here and the parser found something that cannot \
             start one. Common causes: a trailing comma, an operator with no right-hand side, or a \
             `{` where a value was expected — remember that a record literal needs its type name in \
             front of the brace.",
        "DL0203" => "A TYPE was required here. Types appear after `:` in a parameter or binding, \
             after `->` in a return, and inside `[ ]` type arguments. A literal or an operator in a \
             type position produces this.",
        "DL0204" => "Every file begins with a `module` declaration naming the module it defines. \
             This is not ceremony: a module is the unit of authority (§5.5), and a file that did \
             not say which module it belongs to could not be reasoned about as one.",
        "DL0205" => "A PATTERN was required — the left of `=>` in a `match` arm, or a binding \
             position. Patterns are variant names, record shapes, literals, an identifier, or `_`. \
             An arbitrary expression is not a pattern.",
        "DL0206" => "Comparison operators are NON-ASSOCIATIVE: `a < b < c` is refused rather than \
             silently meaning `(a < b) < c`, which in most languages compares a boolean against a \
             number. Write `a < b && b < c` and say what you meant.",
        "DL0207" => "The left of `=` must be something that can be assigned to: a `var` binding, or \
             a field or an index reached through a binding (`p.x = 1`, `xs[0] = 1`; whether that \
             write is allowed is the value's reference capability, DL1604, not the binding's). A \
             literal or a call result cannot be assigned, and neither can a `let` binding, a \
             parameter, a `for` loop's variable or a pattern's binding: each names one value for \
             its whole scope. `let` is a binding, not a variable; write `var x = …` to reassign \
             `x` (the `let-to-var` repair does exactly that). A compound assignment \
             (`x += 1`, `-=`, `*=`, `/=`, `%=`) reads its target and then writes it, so its target \
             may not hold a call, which would run twice: bind the index first (`let i = xs.len() - \
             1`, then `xs[i] += 1`).",
        "DL0208" => "An ITEM was required at the top level of a module: `fn`, `type`, `effect`, \
             `actor`, `let` (a module constant), `foreign`, `test`, or `pub` in front of one. \
             Statements do not float at module level, because module-level mutable state is \
             forbidden (DL0305).",
        "DL0209" => "Two statements ran together where one had to end. Statements are separated by \
             a newline or a `;`. This usually means a missing newline, or an expression that \
             consumed less than you expected.",
        "DL0210" => "An expression nested deeper than the parser will follow (128 levels). \
             Parsing is recursive, so unbounded nesting is unbounded stack use: before this limit \
             existed, a valid module whose body was 100,000 nested parentheses did not produce an \
             error at all — it overflowed the stack and killed the process, with no code, no span, \
             and nothing a caller could catch (campaign finding P17-F5). A refusal you can read is \
             strictly better than a crash you cannot. No hand-written program approaches this \
             depth; if generated code does, emit a `let` binding per level instead of one nested \
             expression.",
        "DL0211" => "A type nested deeper than the compiler will follow (128 levels) — for \
             example `List[List[List[…]]]` thousands deep. Unlike an over-nested expression this \
             one did not crash: it checked clean, but the checker's type lowering is superlinear in \
             nesting depth, so a ~96 KB signature made `delulu check` — the loop an agent runs on \
             every edit — unresponsive for a minute, and a deeper one hung (red-team finding \
             P20-R3). No real type nests past a handful of levels; if generated code needs more, \
             name the inner type with a `type` alias. The checker also refuses, with this code, a \
             type it INFERS that is too large to write out: more than 100,000 parts, or more than \
             2,000,000 for the module's large types in all (RW 2.3, D-V2-179). A value built from \
             itself at every step — `let a1 = Pair { l: a0, r: a0 }`, then `a2` from `a1` — doubles \
             its type each time: 22 such lines took 5.8 s to check, and each line doubled it. Give \
             such a value a recursive type (`type Tree = Leaf | Node(Tree, Tree)`), \
             whose size does not grow with the value.",
        "DL0212" => "A pattern nested deeper than the parser will follow (128 levels) — for example \
             `Some(Some(…Some(y)…))` thousands deep. Pattern parsing is recursive like expression \
             parsing, so unbounded nesting is unbounded stack use; the expression guard (DL0210) does \
             not cover it, because a variant pattern's fields recurse through the pattern grammar's own \
             path, which counts neither the expression nor the type depth. On the CLI's large stack a \
             deep pattern merely wasted time, but on the smaller main/LSP/tooling stacks it aborts the \
             process with no diagnostic (overnight red-team, 2026-08-09). No real pattern nests past a \
             handful of levels; if generated code needs more, match one layer at a time.",
        "DL0213" => "A block nested deeper than the parser will follow (128 levels) — most often a stack \
             of `while`/`for` loops, `while c { while c { … } }` thousands deep. A block-EXPRESSION is \
             already bounded by DL0210, but a loop body is a STATEMENT block whose parsing recurses \
             through its own path; before this limit it overflowed the stack and aborted the process on \
             the small main/LSP/tooling stacks, with no diagnostic (overnight red-team, 2026-08-09). No \
             real code nests blocks this far; if generated code does, extract an inner function.",

        // ===== DL03xx — resolution =========================================
        "DL0301" => "This name is not defined in any scope reachable from here. Check the spelling, \
             whether it needs an `import`, and — if it comes from another module — whether it is \
             declared `pub` there. An import brings a module's public names into scope UNQUALIFIED.",
        "DL0302" => "This name is already defined in this module. Two definitions with one name \
             would make every use of it ambiguous, so the second is refused rather than shadowing \
             the first. The same holds in a `match`: a lowercase name in a pattern is a new binding \
             that matches any value, so one spelled like a constructor of the type being matched \
             would shadow that constructor, take every value, and leave the later arms dead. It is \
             refused. Write the constructor's call form to match it, `foo()` or `cell(_)`, or rename \
             the binding.",
        "DL0303" => "The imported module does not exist in this package or in any declared \
             dependency. Check the module name, and check that the package providing it is in \
             `[dependencies]` — access is not authority (§5.7), but you still need access.",
        "DL0304" => "A declaration graph that must be acyclic contains a cycle. Two graphs are \
             covered here, because the reason is the same for both: resolution has to terminate. \
             IMPORTS are acyclic so that initialization order and re-export resolution are \
             well-defined — break the cycle by moving the shared declarations into a module both \
             sides import. TYPE ALIASES are acyclic because an alias is expanded by substitution, so \
             `type A = A`, `type A = B` with `type B = A`, and `type A = List[A]` all name a type \
             whose expansion never finishes. Give the alias a target that eventually names a real \
             type — or declare a record or a sum, which MAY be recursive, because those are nominal \
             and are never expanded. This is an error at the declaration rather than a warning \
             because a cyclic alias that was actually used overflowed the compiler's own stack \
             (hardening C54): the crash arrived instead of a diagnostic, and it did so at whatever \
             use site happened to be first.",
        "DL0305" => "Module-level MUTABLE state is forbidden. A `let` constant is fine; a `var` is \
             not. Shared mutable module state is ambient authority in disguise — it lets two \
             functions communicate through a channel that appears in neither of their signatures, \
             which is exactly what the effect system exists to make impossible. A constant that holds \
             a function is held to the same: one that touches a capability, a secret or the root is \
             refused, because the authority report reads functions, and so is one that may keep \
             something from one call to the next.",
        "DL0306" => "This effect name is not one the language knows. The core effects are `Read`, \
             `Write`, `Net`, `Clock`, `Rand`, `Declassify`, and `ForeignCall`; a module may declare \
             more with `effect`. A row variable is written bare (`! e`), not in braces.",
        "DL0307" => "This is not a capability resource kind. The kinds are `Console`, `FsRead`, \
             `FsWrite`, `Http`, `Clock`, `Rand`, `Declassify`, `ForeignLoad`, `PluginHost`, and \
             `Python`. Capability kinds are fixed by the language, because each one corresponds to \
             a primitive the runtime actually implements.",

        // ===== DL04xx — typing =============================================
        "DL0401" => "The type found does not match the type required. There are no implicit \
             conversions anywhere in the language — not between numeric types, not to string, not \
             to bool — because an implicit conversion is a place where the program means something \
             other than what it says.",
        "DL0402" => "Numeric types do not mix. `Int` and `Float` are distinct and there is no \
             promotion: write the conversion you want. Silent numeric promotion is a classic source \
             of precision bugs that only appear at scale.",
        "DL0403" => "The call passes the wrong NUMBER of arguments. For a primitive, the expected \
             count is the arity column in `docs/reference/primitives.md`, and it is normative: a \
             call with surplus arguments is refused rather than having them ignored.",
        "DL0404" => "This value is not a function and cannot be called. Check for a stray `(` after \
             a value, or a local binding that shadows the function you meant. Note that there is no \
             implicit call: a function referred to by name is a value, and calling it always takes \
             an explicit argument list.",
        "DL0405" => "This type has no such field or method. For a capability or builtin, the \
             complete set is the primitive table (`docs/reference/primitives.md`) — it is the \
             checker's single source of truth, so anything missing from it does not exist.",
        "DL0406" => "A generic type was given the wrong number of type arguments — `Box[Int, Str]` \
             where `Box[T]` takes one. The declaration's parameter list is the authority. There is \
             no partial application of type arguments and no inference of the missing ones at a use \
             site: a type is written completely or not at all.",
        "DL0407" => "This `match` does not cover every case. Exhaustiveness is what makes adding a \
             variant a COMPILE error at every place that handles it, instead of a silent \
             fallthrough discovered in production. Add the missing arms, or `_` if you genuinely \
             mean everything else. Every depth counts: `Some(Red)` and `None` leave `Some(Blue)` \
             uncovered, and literal arms on an `Int`, `Str` or `Bool` leave every value they do not \
             name. The message names the first missing case (`_` for any other value of a type with \
             no finite set of constructors). A match whose proof outruns the checker's search limit \
             is refused too; a `_` arm satisfies it.",
        "DL0408" => "The condition of an `if` or `while` must be `Bool`. There is no truthiness: a \
             non-empty string, a non-zero number, and a present value are not `true`. Write the \
             comparison you mean.",
        "DL0409" => "`?` propagates a `Result` error, so it is only valid on a `Result` inside a \
             function that itself returns `Result`. In a function that does not, handle the error \
             with `match` — there is no exception to fall back on, by design (§5.8).",
        "DL0410" => "A generic variable is either a TYPE variable or a ROW variable, never both. \
             Using `e` as `fn(e) -> e` and as `! e` in one signature is ambiguous; give them \
             separate names.",
        "DL0411" => "`for x in xs` iterates a `List`, binding `x` to each element in turn, so `xs` \
             must have a `List[T]` type. The expression here does not — check that you are iterating \
             a list rather than, say, an `Int` or an `Option`. To go over the elements of an \
             `Option`, `match` on it instead.",
        "DL0412" => "`break` and `continue` only mean something inside a `while` or `for` loop — \
             `break` ends the loop, `continue` skips to the next iteration. This one is not inside a \
             loop, so there is nothing for it to act on. Remove it, or move it into a loop body.",
        "DL0413" => "A warning: no value can reach this `match` arm. Arms are tried in order and the \
             first that matches wins, so an arm whose every value an earlier arm already matches \
             never runs — a name or `_` above it, the same constructor or literal twice, `Some(_)` \
             above `Some(Red)`, a `_` after every constructor. The program still checks and does \
             what its arms say; the arm is dead. Remove it, or move it above the arm that takes its \
             values. The checker reports an arm only when it has proved it unreachable.",
        "DL0414" => "A warning: this `let` or `var` binding is never read before its block ends. \
             A write is not a read, so a `var` that is only ever assigned is named too. A write \
             through it to a field or an element is a read: the record or list it names may be \
             shared. The program still checks and runs. Remove the binding, or begin its name \
             with `_` to say it is meant to go unread. The repair `prefix-underscore` makes that \
             rename at the binding and at every assignment to it, which changes nothing the program \
             does; a person decides, because the binding may be a mistake the rename would hide. It \
             is not offered where `_x` already means something inside the binding's scope, since \
             there the rename would change what the program does.",

        // ===== DL05xx — effects ============================================
        "DL0501" => "This function performs an effect its row does not declare. This is the \
             language's central rule: a function may do only what its type says it may. Either add \
             the effect to the row — and accept that every caller now carries it too — or stop \
             performing it. The repair that adds it is flagged `authority_widening`, so automated \
             tooling will not apply it for you: widening authority to silence a diagnostic removes \
             the objection rather than fixing the program.",
        "DL0502" => "This function DECLARES an effect it never performs. A warning, not an error: \
             over-declaring is safe — it never lets the program do more than it says — but it is \
             dishonest about what the code actually does, and it makes the authority report less \
             useful to everyone reading it.",
        "DL0504" => "One row variable was bound to two conflicting effect sets. Rows never \
             union-merge to resolve a conflict — merging is precisely how an effect would enter a \
             row nobody wrote (audit rule R-3). Make the two uses agree, or separate them.",

        // ===== DL06xx — capabilities and secrets ===========================
        "DL0601" => "A capability cannot be constructed, forged, cast, or deserialized into being. \
             Every capability is DERIVED from the `Root` handed to `main` — that is the whole \
             object-capability model in one sentence (§5.1). If a function needs a capability, it \
             takes one as a parameter; there is no other way to obtain one.",
        "DL0602" => "A `Secret[T]` cannot flow where a plain `T` is expected. Secrets never coerce. \
             The only unwrap is `expose`, which requires `Cap[Declassify]` and carries the \
             `Declassify` effect — so declassification is visible in the authority report rather \
             than happening quietly.",
        "DL0603" => "`Secret.map` requires a PURE function. An effectful mapper could exfiltrate \
             the plaintext without ever calling `expose`, which would make the secret machinery \
             decorative. The result stays `Secret`. The function may not write to anything outside \
             itself either: a copy kept in a captured list is the plaintext, out. What it captures it \
             may read, and a parameter passed on is written `val fn(Str) -> Str`. When it runs it \
             works on copies, so nothing it writes outlives the call, and when it fails this code is \
             all that is said, because its own words were made from the secret.",
        "DL0604" => "An opaque type has no string form and no serialization. This is not an \
             oversight: a secret that can be printed is a secret in every log file (audit rule \
             R-5). To reveal it deliberately, use `expose` and hold `Cap[Declassify]`.",
        "DL0605" => "An opaque type has no structural equality. `==` on a secret would leak its \
             contents a byte at a time through timing. Use `verify`, which compares in constant \
             time and returns only a `Bool`. The same holds wherever an opaque value sits: inside a \
             list, an option, a map or a record field.\n\n\
             A function has no structural equality either: two closures cannot be compared by what \
             they would compute, and comparing them by identity is not a promise the language makes. \
             Compare what the functions return instead.",

        // ===== DL07xx — authority ==========================================
        "DL0701" => "`main`'s effect row exceeds what the package's `[authority]` manifest permits. \
             The manifest is a CEILING the code is checked against, not a claim taken on trust. \
             Either narrow what the program does, or widen the manifest — the second is a real \
             review decision, because the manifest is what a reader trusts.",
        "DL0703" => "The program tried to use a root slice it was not granted. The slice — a path \
             prefix, a host list — is runtime scope carried by the capability, checked when the \
             operation runs (§5.3). The static row proves what KIND of thing the program can do; \
             the scope decides which resource.\n\n\
             PATHS ARE RELATIVE TO THE CAPABILITY, NOT TO THE WORKING DIRECTORY. This is the rule \
             that costs the most time to discover, because getting it wrong produces no diagnostic \
             at all — only an `Err(IoErr)` the program then reports as \"file not found\":\n\n\
             \x20   let reader = root.fs_read(\"./config\")\n\
             \x20   reader.read_text(\"app.txt\")            // reads ./config/app.txt      — OK\n\
             \x20   reader.read_text(\"./config/app.txt\")   // looks for ./config/./config/app.txt\n\n\
             The capability's scope IS the root of the paths you pass through it. That is what makes \
             it an attenuation: a `Cap[FsRead]` for `./config` cannot name anything outside \
             `./config`, and the containment resolver refuses `..`, a symlink out, and a spelling \
             that normalizes elsewhere. So pass the path relative to what you asked for, and if you \
             need two subtrees, mint two capabilities. The same holds for `fs_write`: \
             `root.fs_write(\"./out\")` then `write_text(\"tool.log\")`, not `\"./out/tool.log\"`.",

        // ===== DL08xx — custody ============================================
        "DL0801" => "This reference was revoked and cannot be called through. Revocation is \
             immediate and final: a reloaded plugin gets a FRESH node, never the old one, so a \
             retained reference can never come back to life. The diagnostic carries the audit \
             sequence that revoked it. A function a plugin handed out is the plugin's too: it dies \
             with it, and cannot be sent to an actor, where the plugin's node could not be asked.",
        "DL0802" => "A grant may never exceed the authority its grantor holds — at any depth of \
             delegation (audit rule R-7). Attenuation is monotone: derivation only ever narrows. \
             The repair is the intersection of what was asked for and what may be given.",
        "DL0803" => "A function-typed argument cannot be passed to a Contained plugin export (rule \
             R-6a). Unverifiable code holding a re-entry point into verified code cannot be bounded \
             by any effect row. This is refused at COMPILE time, at the call site.",

        // ===== DL09xx — runtime faults =====================================
        "DL0901" => "An integer operation overflowed. Arithmetic is checked, not wrapping: a silent \
             wrap turns a bug into wrong data that flows onward. Use a wider computation or check \
             the operands.",
        "DL0902" => "Division (or remainder) by zero. Reported as a diagnostic with a code, never \
             as a host crash — a runtime fault must always be something a caller can distinguish \
             and handle.",
        "DL0903" => "An index was outside the bounds of the collection. Bounds are ALWAYS checked — \
             there is no unchecked indexing anywhere in the language, and no flag to turn the check \
             off, because a program that reads past the end of a buffer is the oldest security bug \
             there is. Use `get`, which returns an `Option`, when the index may be out of range.",
        "DL0904" => "An operation reached outside its capability's SCOPE — a path outside the \
             granted prefix, a host not on the granted list. The static row said the program may \
             read; the capability decides what it may read. Refused at the moment of use.",
        "DL0905" => "Recursion exceeded the interpreter's depth bound. Reported as a diagnostic \
             rather than crashing the host: a raw stack-overflow abort gives a caller no code and \
             no way to tell what happened. If the recursion is legitimate, restructure it \
             iteratively — the bound exists so that a runaway program fails in a way you can act \
             on.",
        "DL0907" => "The runtime reached a state the checker was supposed to have made impossible. This is a COMPILER BUG, not your code's fault — please report it with the program that produced it. The canonical case is a `match` that reached no arm: exhaustiveness is proved statically (DL0407), so a fallthrough at run time means the checker let something through. But this code covers the whole CLASS of checker-should-have-caught-it conditions, and it is raised for several others: an unbound name or an assignment to one, a field assignment on a non-record, an index assignment on a non-list, `?` applied to a non-Result, a call to an unknown function, an unknown test name, an actor turn with no actor address, and a foreign value reaching an actor boundary. Each is likewise a broken static guarantee rather than a program error. The message text always names the specific condition; this code names the class. (Campaign finding C14: this entry used to describe only the `match` case, so a reader who hit it for an unbound name was told something false about their own program.)",
        "DL0908" => "An operation was given an argument it does not accept, so it could not run. These \
             operations can fault this way. `a << n` and `a >> n` move an `Int`'s 64 bits by a count \
             from 0 to 63: `1 << 64` names a bit the 64 do not have, and the count is never taken \
             modulo 64 as the hardware takes it (where `1 << 64` would quietly be `1`), so hold a \
             count from data in range first (`1 << (n & 63)`, or `if n < 64 { … }`). \
             `s.repeat(n)`, `s.pad_left(w, fill)` and `s.pad_right(w, fill)` take a count of 0 or \
             more and a fill of one character, and build a string of at most 268435456 bytes; \
             `x.to_fixed(d)` takes 0 to 100 digits. `r.int(lo, hi)` draws from `lo` up to but not \
             including `hi`, so it needs `lo < hi`, and `r.int(5, 5)` or `r.int(6, 5)` names no \
             value to draw: write the bounds so the range holds at least one value (`r.int(1, 7)` \
             rolls a die). `n.pow(e)` on an `Int` takes an exponent of 0 or more: `2.pow(-1)` is \
             no `Int`, so write `2.0.pow(-1.0)` for a fraction. `x.clamp(lo, hi)`, on an `Int` or \
             a `Float`, needs `lo <= hi` (and, for a `Float`, bounds that are numbers, not NaN): \
             `5.clamp(3, 1)` names no value to clamp to. A range used as a list, `lo..hi`, `lo..=hi` or \
             `range(lo, hi)`, holds at most 268435456 values (2^28), and `0..1000000000000` names more: \
             iterate it with `for i in 0..n`, which counts without building a list and has no such limit. \
             `xs.step_by(k)` keeps every `k`th element, so it needs `k` of 1 or more; to count down, \
             `reverse()` first (`(0..10).reverse().step_by(2)`). This is a fault in the program's values, \
             not an authority event: nothing outside the run was asked for, and every grant still \
             holds. (Found 2026-10-24 by the agent test campaign, A15: it was reported as DL0904, \
             a capability scope violation, which sent the reader looking for a path or host outside \
             a grant. D-V2-190. `pow` and `clamp` joined it with the math methods, RW 2.38, \
             D-V2-223; ranges and `step_by` with RW 2.36, D-V2-224; the string methods with RW 2.37, \
             D-V2-225; the shifts with RW 2.35, D-V2-226.)",
        "DL0909" => "`main` returned `Err`, so the run failed and exits 1. This is your program's own \
             verdict, not a fault of the language: a `main` that answers `Result[T, E]` ends in \
             `Ok` when its work is done and in `Err` when it is not, and `?` passes an `Err` up to \
             it. The message shows the error as `str` does, unless its type can hold a secret or a \
             capability, and then it says only that there was one. What the program did before \
             it returned (what it printed and wrote) stands. To handle the failure instead, `match` \
             on the `Result` before `main` returns it. Until 2.0.0 the error was dropped and the \
             run exited 0. D-V2-241.",

        // ===== DL10xx — packages and provenance ============================
        "DL1001" => "A dependency's authority exceeds what the lockfile pinned for it. This is the \
             xz scenario refused mechanically: a patch release that quietly gained an effect \
             anywhere in the graph fails the build BEFORE it runs. Review what changed, then either \
             re-pin deliberately or do not upgrade.",
        "DL1002" => "The locked authority hash does not match: the same version now carries a \
             different authority. A version's authority is part of what was pinned, so a change to \
             it under an unchanged version number is refused rather than absorbed.",
        "DL1003" => "Authority widened without a MAJOR version bump. Authority is part of the \
             public interface and obeys semver like any other part of it. Under `0.x` the minor is \
             the compatibility axis (cargo's rule).",
        "DL1004" => "`delulu.toml` is malformed or missing a required field. The manifest is parsed \
             as a pure function of its text — no code runs at resolution time — so every problem \
             here is a text problem with a span.",
        "DL1005" => "The package or re-export graph contains a cycle. Both are acyclic so that \
             resolution terminates and authority composes in one direction only. A cycle would also \
             make the authority of each package in it depend on itself, which has no least \
             solution. Break it by extracting what both sides need into a package they both depend \
             on.",
        "DL1006" => "An import is ambiguous between a local module and a dependency of the same \
             name. Rename one, or qualify the import — resolving it silently either way would make \
             the program's meaning depend on a coincidence.",
        "DL1007" => "A git dependency must pin a `rev` or `tag`. A moving branch is not a \
             dependency, it is a subscription: the same lockfile would produce different code on \
             different days, which defeats the point of having one.",
        "DL1008" => "Two different sources claim the same package name in one graph. One name \
             resolves to one source, always — otherwise the authority report would describe code \
             that is not the code being built.",
        "DL1009" => "This package performs an effect its own `[authority]` manifest does not \
             permit. The manifest is checked against the code, never the other way round: a \
             package cannot describe itself into having permission.",
        "DL1010" => "A dependency's source content hash does not match the lockfile. The bytes \
             changed under a locked version. This is tampering, a mutated cache, or an upstream \
             that rewrote a tag — none of which should be absorbed silently.",
        "DL1011" => "A `--locked` build requires a resolution that `delulu.lock` does not contain. \
             `--locked` means exactly that: resolve nothing new. Run `delulu lock` deliberately, \
             review the diff, and commit it.",

        // ===== DL11xx — harnesses ==========================================
        "DL1101" => "A runtime effect was performed that is NOT in the statically declared row. \
             This is the soundness claim being checked against reality by `--assert-trace`, and a \
             violation is compiler-bug class: the type system promised something the runtime did \
             not honor. Please report it with the program.",
        "DL1102" => "A repair the compiler offered did not produce an accepting program. Emitted by \
             the fuzz harness, which applies repairs mechanically and re-checks. A repair that does \
             not fix what it claims to fix is a bug in the repair, not in your code.",

        // ===== DL12xx — the WASM backend ===================================
        "DL1201" => "This construct is not supported by the WASM backend, so the program runs on \
             the interpreter instead. Reported rather than silently degraded — you should always \
             know which engine executed your code, because that is the difference between a \
             measured number and a guess.",
        "DL1202" => "The artifact's `delulu:authority` section is missing or invalid. An artifact \
             carries its own authority; one that cannot produce it is refused rather than run, \
             because running it would mean running code whose authority nobody can state.\n\n\
             It is also the refusal of an effect the section does not declare. The code hash binds \
             only the code, so the declared effects are the word of whoever built the artifact; \
             `delulu run` holds the artifact to them, refusing the first effect outside them before \
             it happens. Rebuild the artifact from its source, or run the source.",
        "DL1204" => "The artifact declares a `delulu:cap` interface version this toolchain does not \
             support. Upgrade the toolchain. Refusing is the honest answer: interpreting an unknown \
             interface version by guessing would be a silent compatibility break.",
        "DL1205" => "Secret contents cannot enter the WASM guest. The guest's memory is a different \
             trust domain, and a secret that crosses into it is no longer protected by the rules \
             that made it a secret. A WASM program may hold a secret as a handle: the host keeps \
             it, `get_with_secret` sends it from there and `verify` compares two there. What would \
             hand its bytes to the program (`root.declassify()`, `Secret.expose`) or run the \
             program's own code on them (`Secret.map`) is refused with this code, and such a \
             program runs on the interpreter.",
        "DL1206" => "The two engines disagreed on the same program in a parity self-check. \
             Compiler-bug class: the interpreter and the WASM backend must produce the same \
             observable behavior for any program both support. Please report it.",

        // ===== DL15xx — plugins ============================================
        "DL1501" => "The plugin manifest's export signature does not match the plugin's actual \
             code. The manifest NEVER overrides the code — it is checked against it. A mismatch is \
             refused at build so a plugin cannot be described into having a shape it does not have.",
        "DL1502" => "The requested grant exceeds the plugin's declared ceiling. The ceiling is the \
             most a plugin may ever receive, decided when the plugin was built; the grant is what \
             it receives today. The repair is the intersection.",
        "DL1503" => "The plugin's DIR version is not supported by this toolchain. Rebuild the \
             plugin. A DIR is a verified intermediate representation, and accepting an unknown \
             version would mean trusting a structure this toolchain cannot check.",
        "DL1504" => "A Verified plugin failed re-verification: its code no longer checks as \
             shipped. It is REFUSED — never silently downgraded to Contained. Falling back would \
             turn a broken proof into a quiet loss of guarantee, which is worse than a failure \
             because nobody would notice.",
        "DL1505" => "A Contained module imports something outside its grant slice. Contained code \
             may reach only what its grant covers; an import beyond it is refused at load, not at \
             first use.",
        "DL1506" => "The plugin exceeded a resource limit and was TERMINATED, and its grant node \
             revoked. Dead, not wounded: a plugin that hit a limit does not get to continue with \
             reduced capacity, because a partially-running plugin is a plugin in an unexamined \
             state.",
        "DL1507" => "The plugin was built against a different plugin API version. Rebuild it. The \
             API version gates the host/plugin contract, and a mismatch there is not something to \
             paper over.",
        "DL1508" => "The `.dpx` container is malformed or tampered. It is refused cleanly — never \
             partially loaded — because a partially loaded plugin is code running from a file the \
             host could not fully parse.",
        "DL1509" => "A Contained plugin export's signature must be CONCRETE at the `get` site. With \
             an unresolved type variable, rule R-6a (no function-typed parameters into Contained \
             code) is undecidable — and an undecidable security rule must REFUSE, never skip. \
             Annotate the binding with the export's exact type.",
        "DL1510" => "The plugin has a signature and it does not verify: tampered content, the wrong \
             key, or a malformed signature. This is a DIFFERENT and louder failure than being \
             unsigned (DL1511) — they call for different responses, so they get different codes.",
        "DL1511" => "The artifact carries NO signature. This is deliberately a different code from DL1510/DL1705, which mean a signature was PRESENT and did not verify — and the distinction is the one that matters most on a release-integrity surface. An unsigned artifact is a POLICY question (do you require signing here?) and is often benign; a signature that fails to verify is an ATTACK INDICATOR: tampered content, or the wrong key. A caller given one code for both cannot tell them apart, and the code is the contract while the message is not. For a plugin this fires when the grant sets `require_signed` — sign it (`plugin build --sign`) or clear the flag. For any other artifact, `delulu verify-sig` reports it when no `<artifact>.sig` accompanies the file. (Campaign finding C38 generalized this entry from plugins to every artifact kind: the detached path had been reporting DL1705 for an unsigned artifact, which claims a verification that never happened, and contradicted the project's own ruled deviation 8 that badly-signed and unsigned are different faults.)",

        // ===== DL16xx — actors and reference capabilities ==================
        "DL1601" => "A non-sendable value cannot cross an actor boundary — an unconsumed `iso`, an \
             aliased mutable reference, or a pinned foreign object. This is data-race freedom by \
             TYPING rather than by lock discipline: what cannot be shared cannot be raced.",
        "DL1602" => "This binding was `consume`d and is now dead. Consumption transfers ownership, \
             so the original name must not be usable afterwards — that is what makes the transfer \
             exclusive rather than a copy.",
        "DL1603" => "This alias violates a reference capability's deny property — for example a \
             `val` (immutable, shareable) closure capturing a `ref` (mutable, local). The deny \
             properties are what let the compiler conclude that a shared value cannot change under \
             another actor's feet.\n\n\
             THE CASE PEOPLE MEET FIRST: a `val` container built from `ref` contents.\n\n\
             \x20   let a: ref List[Int] = [1, 2]\n\
             \x20   let rows: val List[List[Int]] = [a]      // DL1603\n\n\
             `val` means DEEPLY immutable and freely shareable — that is what lets a `val` cross to \
             another actor. So every element has to be able to live under deep immutability, and \
             `a` cannot: it is `ref`, which means mutable and aliasable, and the program could \
             write through `a` after the container was shared. The container's own freshness is not \
             the question; its contents are.\n\n\
             Three ways forward, and which one is right depends on what you meant:\n\n\
             \x20 1. You only ever READ the list. Drop the annotation (`let rows = [a]`) and let \
             the binding take the value's own capability. This is the `drop-val-annotation` repair, \
             offered as `safe` rather than `exact` — a tool will not delete an annotation you wrote, \
             because the annotation may have been the point.\n\
             \x20 2. You meant to SHARE it (send it to an actor, keep it after the call). Then build \
             `val` contents: drop `ref` from the element's own annotation, or construct the elements \
             inline in the literal, where a fresh literal lifts on its own.\n\
             \x20 3. You meant the container mutable. Annotate it `ref List[List[Int]]` and say so.\n\n\
             Note the asymmetry that surprises people: `let xs: val List[Int] = [1, 2, 3]` is fine, \
             because `Int` is immutable data. It is containers of containers — and records or sums \
             holding a mutable field — where the rule bites. Removing the keyword alone usually does \
             NOT help: an annotated `List[List[Int]]` still defaults to `val` under the spec §2 rule, \
             so the repair removes the whole annotation.\n\n\
             THE SECOND CASE: a `ref` list, filled by a helper, handed to a parameter whose type names no \
             capability keyword. That parameter is `val`, and the callee may keep what it is given. If \
             the function only reads it, declare the parameter `box`, which reads a `ref` as well as a \
             `val` and keeps nothing; or hand over a copy, `xs.concat([])`. The error names both. (A13, \
             the agent test campaign of 2026-10-24.)",
        "DL1604" => "The access is denied by the receiver's capability: no write through `box` or \
             `val`, no field read through `tag`, no synchronous call on `tag`. A `tag` is an identity \
             you may send messages to, not a window into another actor's state. A `let`-bound literal \
             you did not annotate becomes `val` when it is passed to a `val` parameter (a parameter \
             with no capability keyword is one), because the callee may keep it; a later write \
             through it is this error, and it names that call. If the callee only reads, declare its \
             parameter `box`, which reads a `ref` without keeping it; otherwise write before the \
             call. (A1, the agent test campaign of 2026-10-24.) A `let` whose written type names no \
             capability keyword is `val` too (`let b: List[Int] = []`), and the error points at that \
             type: write `let b: ref List[Int] = []` to keep the write, or leave the type out. (C6.)",
        "DL1605" => "A `recover` block cannot reference a non-sendable binding from outside it. \
             `recover` produces a value with a stronger capability than its parts; that is only \
             sound if nothing outside can still reach into it.",
        "DL1606" => "A behavior cannot declare a return type: behaviors are ASYNCHRONOUS and yield \
             `Unit` at the send site. A return value would require a hidden await, and hidden \
             awaits are how concurrency becomes unpredictable.",
        "DL1607" => "This reference capability is not valid for this type — most often a non-`tag` \
             capability on an actor type. An actor reference is `tag`: you may send to it, and you \
             may not read it.",
        "DL1608" => "This identifier collides with a v0.7 keyword (`consume` or `recover`). Rename \
             it, or run `delulu fmt --migrate 0.7`, which performs the rename mechanically across a \
             whole tree. The collision is reported as its own code rather than as a confusing \
             cascade of parse errors, so the fix is obvious from the first line you read.",
        "DL1610" => "The debug race-checker found a uniqueness violation under `--debug-rcaps`. \
             Compiler-bug class: the reference-capability system is supposed to make this \
             impossible statically. The checker is a detector, never the guarantee. Please report \
             it.",

        // ===== DL17xx — tooling ============================================
        "DL1701" => "The LSP could not read its workspace configuration, or was given a workspace \
             root it cannot use. The language server is analysis-only — it never constructs an \
             interpreter, a broker, or a plugin host — so this is always a configuration problem \
             rather than a program problem.",
        "DL1780" => "`delulu atlas` refuses to draw a graph for a program with check errors. A \
             partial graph of a program that does not compile would show relationships that are not \
             real. Fix the errors first; the atlas will then describe something that exists.",
        "DL1781" => "The custody overlay is unavailable because the broker daemon is not reachable, \
             so the atlas was emitted WITHOUT it. Said out loud rather than drawn as though the \
             overlay were empty — an absent overlay and an empty one mean very different things.",

        "DL1301" => "A `foreign` signature may only marshal `Int`, `Float`, `Bool`, `Str`, `Unit`, \
             and `ForeignPtr`. `Secret[T]`, `Cap[R]`, `Root`, `Plugin[_]`, `PyObj`, and every other \
             opaque type are refused: a secret must never cross to foreign code (invariant 20), and \
             the repair list never suggests `expose` — laundering a secret across the FFI is exactly \
             what the language exists to prevent.",
        "DL1302" => "A function-typed value cannot cross the foreign boundary in either direction — \
             no callbacks, by rule R-6a (soundness audit F-6): unverifiable code holding a re-entry \
             point into verified code cannot be bounded by any effect row. This is a permanent rule, \
             not a deferred feature. The escape valve is inverted control: DeluluLang drives the \
             loop and passes data, not code.",
        "DL1303" => "This program reaches a `foreign` lib with no matching `[authority] foreign.c` \
             manifest entry or no `--grant foreign.c=LOGICAL:PATH`. The program names *what* it \
             wants (a logical lib and its symbols); the human/broker decides *which binary* — the \
             path is grant data, never program data. Deny-by-default: an ungranted lib is refused at \
             the grant flow, before the program runs, never mid-run.",
        "DL1304" => "A symbol the `foreign` block declares was not found in the granted library at \
             bind time. All declared symbols resolve up front, fail-fast — a program that binds \
             successfully never surprises you with a missing symbol during a later call. Check the \
             symbol name and that the granted binary actually exports it.",
        "DL1305" => "This program's `py.import(name)` names a module not permitted by the granted \
             `foreign.python` allowlist. Add the pattern to `[authority] foreign.python` and grant it \
             (`--grant foreign.python=numpy` or `--grant \"foreign.python=numpy.*\"`; a pattern is an \
             exact name or a `prefix.*` wildcard). The import allowlist gates the interface — what \
             the DeluluLang program may reach for by name. It does not bound what Python code \
             transitively imports or does once running: embedded Python has full process authority at \
             the OS level. The real bounds are (a) the reachability gate (no Cap[Python], no Python at \
             all) and (b) the process/worker/microVM layer (Stage 5). This is the Constitution §5.12 \
             degradation, stated where users will actually read it.",
        "DL1307" => "The embedded CPython interpreter is unavailable: this build of delulu was made \
             without the `python` feature, or the interpreter failed to initialize on the host. This \
             surfaces as a `ForeignErr::Unavailable` value from `root.python(load)` — a `Result` \
             error, never a crash. Install a compatible CPython (or use a delulu built with the \
             `python` feature) and try again.",
        "DL1306" => "A value returned from foreign code failed shape validation at the boundary: a \
             returned string was not valid UTF-8, or exceeded `--foreign-max-ret` (default 64 MiB) \
             with no terminator. Returned foreign data is validated for *shape*, not *meaning* — it \
             is untrusted input and programs should treat it accordingly. A C library can corrupt or \
             crash the process; memory safety across the FFI is not claimed — validation covers \
             returned data, not the callee's memory safety.",
        "DL1308" => "The only ABI string supported in v0.4 is `\"c\"`. Other ABIs (C++, structs by \
             value, varargs) are post-1.0 RFCs.",
        // ----- DL14xx custody/broker (Stage 5). The §10 honesty caveats appear word-for-word
        // in the relevant bodies below (playbook 5j: "Copy spec §10 caveats into docs and
        // explain-text word-for-word").
        "DL1401" => "The broker daemon could not be reached (or a broker-protocol failure \
             occurred) while this run's custody lives in the daemon. Effectful operations FAIL \
             CLOSED (invariant 27): they never fall back to embedded custody, silently or \
             otherwise. Start the broker with `delulu broker start` and re-run. A broker that \
             ACCEPTED the request and did not answer within its deadline is running, not missing \
             — busy (a writer holding the audit chain makes each request wait up to 5 s for it) \
             or stuck: its `broker.log`, in the state directory, names each answer that left late \
             and what it waited for, and the operator's revocations are answered before every \
             other waiting request. Honesty (spec \
             §10): The broker defends against the program and its delegates, not against the OS \
             user: any process running as the same user with default OS permissions could read \
             the broker key. The boundary is process compromise and code-behavior, per the threat \
             model — not local-user malware, not root, not the kernel, not the hypervisor, not \
             microarchitectural channels (Constitution §5.14 unchanged).",
        "DL1402" => "The lease's TTL deadline has passed; the node no longer authorizes anything. \
             Re-delegate a fresh lease (`delulu grants delegate …`) — a human/orchestrator \
             decision, never automatic. Honesty (spec §10): TTLs bound duration of compromise, \
             not its existence.",
        "DL1403" => "The lease was revoked; the denial carries the revoking operation's audit \
             sequence number, so the JSON error states why and when your authority died (spec \
             §4.3 — feedback quality for agents is a feature). Revocation takes effect: \
             synchronous class — before the next use; epoch class — within one epoch interval \
             (≤ 50 ms default) — see `delulu explain E-REVOKE`. Honesty (spec §10): Revocation \
             bounds are those of §4.2 — \"immediate\" is never claimed.",
        "DL1405" => "The hash-chained audit log failed verification at the reported sequence \
             number: a recomputed record hash or a cross-record `prev_hash` link did not match. \
             The log may have been tampered with — a human must inspect it. Honesty (spec §10): \
             The audit log detects tampering after the fact; it does not prevent it. The log is \
             observability, not enforcement: no authority decision ever reads it.",
        "DL1406" => "The client and the broker daemon speak different wire-protocol versions \
             (`broker/N`). The daemon answers the mismatch and never acts on the request. \
             Upgrade so both ends are the same `delulu` build, then retry.",
        "DL1407" => "The delegation lease token failed to redeem: a bad or tampered MAC, a token \
             signed by a rotated-away broker key, a malformed token, a token bound to an unknown \
             node, or a second redemption of a single-use token (mint with `--multi` for \
             multi-redemption). Re-mint via `delulu grants delegate …` — a human/orchestrator \
             decision. Note that `delulu broker rotate-key` deliberately invalidates ALL \
             outstanding tokens.",
        "DL1408" => "The requested isolation profile is not available here. `--isolation microvm` \
             runs the program in a microVM (PS-C): the interpreter as PID 1 of its own kernel under \
             Firecracker, with no network device, no filesystem device and one vsock channel to the \
             host, which performs every effect. It needs Linux x86_64 with a `/dev/kvm` this user can \
             open, a Firecracker binary (`DELULU_FIRECRACKER`, or `firecracker` on PATH; \
             `scripts/microvm/fetch-firecracker.sh` fetches the tested one) and a guest image \
             (`DELULU_MICROVM_IMAGE`, or `~/.delulu/microvm-image`; built from source by \
             `scripts/microvm/build-image.sh`). The message names the first of these that is \
             missing. Everywhere else it is refused — never silently approximated. The fallbacks \
             are explicitly weaker and a human chooses: `--sandbox`, a jailed guest process that \
             holds no authority of its own (one OS account, no guest kernel); and `--isolation \
             process`, which confines FOREIGN code only. `delulu sandbox probe` shows what this host \
             can give, attempt by attempt. Honesty (spec §10): Foreign workers bound blast radius, \
             not foreign behavior; the microVM profile is the strong container and it is \
             Linux-first — the fallback matrix is honest about weaker platforms. The same rule \
             holds for a profile's required boundary (D-V2-59): `--sandbox-profile hostile-agent` \
             requires all five properties a run reports (`sandbox.properties`) and refuses before \
             the program is sent where one is not established by this host — or, with an external \
             launcher (level 3, which DeluluLang measures none of), vouched for by name by the \
             attester the run pinned: a claim `PROPERTY: how` under `--require-attestation` \
             (D-V2-87). `contained`, the default, requires three of them — egress_confinement, \
             resource_ceiling and host_loss_ends_guest, which every operating system gives a guest it \
             starts — and refuses one this host measured as absent; an external launcher's wall, \
             unknown throughout, is reported and not refused by it (D-V2-92). `--sandbox-profile dev` \
             requires none: a person's choice, never made for you.",
        "DL1409" => "Under `--foreign-isolation process` a granted C library runs in an isolated \
             worker subprocess. This worker died mid-call — a segfault, an abort, a hard crash in the \
             native code. That is exactly the blast-radius containment the process-isolation profile \
             exists to provide: the crash was confined to the worker, and the host process survived \
             and turned the worker's death into this clean fault instead of dying alongside it. Re-run \
             with `--foreign-isolation inproc` to reproduce the crash in-process for debugging (Stage \
             4 behaviour — a crash there takes the whole process down). Foreign workers bound blast \
             radius, not foreign behaviour (spec §10).",
        // ----- DL141x — the Guard (Stage 5 addendum). Every body carries GUARD_CAVEAT verbatim
        // (appended below, like the DL13xx FOREIGN_CAVEAT). DL1410's body carries the request-command
        // remediation; DL1412's states the comment is the principal's words (addendum §3.3).
        "DL1410" => {
            return Some(format!(
                "A DELEGATED grant tried to use (or mint into a child) authority a guard rule marks \
                 `guarded`, and no permit covers it. The guard is the approval checkpoint between \
                 delegated agents and the classes where a mistake is catastrophic or the type \
                 system's guarantees end — by default: declassification of secrets, and native \
                 (foreign) code. Escalate with the exact command the refusal names: `delulu guard \
                 request <node> --use <class:pattern> --why \"<justification>\"` — the `--why` is \
                 mandatory (the principal reads it in `delulu guard pending`). Once the principal \
                 approves (`delulu guard approve <id>`), simply retry: the broker holds the permit; \
                 no token is handed to you. Root (principal-held) grants are never gated — the guard \
                 keys on tree position, not identity. See `delulu explain E-GUARD`.\n\n{GUARD_CAVEAT}"
            ))
        }
        "DL1411" => {
            return Some(format!(
                "Your guard request for this access is PENDING — the refusal carries the request id. \
                 The principal sees it (with your `--why`) in `delulu guard pending` and decides with \
                 `delulu guard approve <id>` or `delulu guard deny <id> --comment \"...\"`. Retry \
                 after the decision; pending requests expire after 30 minutes. See `delulu explain \
                 E-GUARD`.\n\n{GUARD_CAVEAT}"
            ))
        }
        "DL1412" => {
            return Some(format!(
                "The principal DENIED your guard request; the message carries the principal's \
                 comment VERBATIM — those are the principal's words, stating why. Do not retry the \
                 same access expecting a different outcome; adjust your approach per the comment, or \
                 make a NEW request with a different `--use`/`--why` if the comment invites one. See \
                 `delulu explain E-GUARD`.\n\n{GUARD_CAVEAT}"
            ))
        }
        "DL1413" => {
            return Some(format!(
                "The matched guard rule is `sealed`: this authority is NOT runtime-approvable — no \
                 request/approve flow can lift it, and bypass mode does not lift it either. Only a \
                 principal policy edit (owner-coded) can: `delulu guard policy unset <class:pattern> \
                 --owner <code>`, or set a weaker tier (`guarded`/`warn`). Sealing is the principal's \
                 opt-in hardening for classes that must never be granted mid-session. See `delulu \
                 explain E-GUARD`.\n\n{GUARD_CAVEAT}"
            ))
        }
        "DL1414" => {
            return Some(format!(
                "A guard ADMIN verb (approve, deny, policy set/unset, bypass, permits revoke) was \
                 refused: the owner code is missing or wrong. The daemon prints the code exactly \
                 once at `delulu broker start` (`gow1_…`); it lives only in daemon memory, never on \
                 disk, and rotates on every daemon restart. Pass it with `--owner <code>` or the \
                 DELULU_GUARD_OWNER environment variable. If you lost it, restart the broker and \
                 capture the fresh one. See `delulu explain E-GUARD`.\n\n{GUARD_CAVEAT}"
            ))
        }
        "DL1415" => {
            return Some(
                "A grant certificate chain did not verify to a configured trust anchor. One \
                 question, several ways to fail it: the first certificate's issuer is not an \
                 anchor this verifier was configured with; a signature does not verify over the \
                 certificate's own bytes; a signature is valid but was made by a key OTHER than \
                 the one the certificate names as issuer (a valid signature by the wrong key is a \
                 forgery, not an authorization); the chain does not link (a `parent` that is not \
                 the preceding certificate's fingerprint); or a party that does not hold the \
                 delegation tried to issue onward. The message says which.\n\nAn unknown issuer is \
                 refused, never assumed trustworthy because it is well-formed."
                    .to_string(),
            )
        }
        "DL1416" => {
            return Some(
                "A hop in a grant certificate chain is not an attenuation (`⊑`) of the \
                 certificate that issued it — it asked for authority its issuer does not hold. \
                 Like DL0802 for a local delegation, the refusal carries the never-widening \
                 INTERSECTION: the most that hop could legitimately carry. Re-issue the \
                 certificate with at most that authority.\n\nFederation introduces no new \
                 authority mathematics: this is the same `⊑` lattice a local `delulu grants \
                 delegate` is checked against, run once per hop of the chain."
                    .to_string(),
            )
        }
        "DL1417" => {
            return Some(
                "A grant certificate was presented outside its `not_before`/`not_after` window. \
                 The window is checked at EVERY hop of a chain, so a chain is only as live as its \
                 shortest link — a long-lived root does not extend a short-lived leaf.\n\nIf your \
                 clock is the thing that is wrong, note the deliberate asymmetry: authority may \
                 SHRINK under clock uncertainty and may never be extended by it. A vehicle whose \
                 clock is wrong loses authority early rather than late."
                    .to_string(),
            )
        }
        "DL1418" => {
            return Some(
                "A grant certificate was refused because this build cannot fully understand it: \
                 an unimplemented signature algorithm, an unknown effect name, an unknown scope \
                 dimension, or bytes that are not a well-formed certificate.\n\nThe certificate is \
                 refused WHOLE rather than honored in part, and that is the important half. \
                 `docs/for-agents.md` tells consumers to ignore unknown fields — correct for a \
                 reporting surface, catastrophic for an authority: a dimension a verifier cannot \
                 see is a dimension it cannot enforce, so ignoring it would silently WIDEN the \
                 grant. Likewise an algorithm this build cannot verify is refused rather than \
                 treated as unsigned; verifying is a trust decision, so refusing to verify must \
                 refuse the trust."
                    .to_string(),
            )
        }
        "DL1421" => "Root issuance was refused because the broker is in STRICT root-issuance mode \
             (DISC-1). Normally any client of a broker can create a root node from an unsigned \
             `Issue` — the Guard gates delegated grants but never root creation, so a same-OS-user \
             process (a compromised or autonomous AI agent) could mint a root holding any authority \
             and command a Guard-sealed resource with it. Strict mode closes the unsigned path: a \
             root may enter ONLY by adopting a certificate chain that verifies against the broker's \
             configured trust anchor (`delulu grants adopt`), and the pinned anchor overrides any \
             caller-supplied one so a client cannot substitute its own.\n\nWhat this does and does \
             NOT guarantee, stated honestly: the broker enforces `no root without an anchor-verified \
             certificate`. The SECURITY of that reduces to keeping the anchor PRIVATE key — and the \
             strict-mode configuration — outside the adversary's reach (a separate OS account, \
             hardware token, or offline signer). A same-uid adversary that can read the anchor \
             private key, or restart the daemon without strict mode, is not contained by the code \
             alone — that residual is a deployment property (MATHEMATICS.md category 7). See \
             `docs/design/ROOT_ISSUANCE_TRUST_BOUNDARY.md`.",
        "DL1902" => "A bounded mailbox was full and the `drop-new` overflow policy dropped the \
             message — and because the program runs in abort mode, the drop is an error rather \
             than telemetry: abort mode is the statement that losing work is worse than stopping, \
             and a silently dropped message IS lost work. Outside abort mode the same drop is \
             counted per actor and reported at exit (`--trace-memory` shows peaks and drops). \
             The alternatives: raise the bound (`actor A(mailbox = N)` or `[actors] mailbox`), \
             or use the default `block` policy, which suspends the SENDING turn at the send site \
             until space frees — bounding memory instead of losing messages. Honesty note: \
             backpressure bounds memory, never liveness — a cycle of full `block` mailboxes can \
             deadlock, and same-worker sends bypass the bound (a worker cannot wait on a mailbox \
             only it can drain).",
        "DL1903" => "A resolved dependency is on a version named in a published security advisory \
             (the registry's advisory feed, spec §4). By default this is a WARNING and the build \
             proceeds: an advisory is information, and a toolchain that turned every advisory into \
             a hard wall would only teach people to reach for `--ignore`. In CI, pass \
             `--deny-advisories` and every match becomes an error — a build that uses a \
             known-vulnerable version stops. The repair is exact when the advisory names a patched \
             version: upgrade to it and re-lock (`delulu add <pkg>@<patched>`, then `delulu lock`). \
             The feed is read from a local file (default `delulu.advisories.json` next to the \
             package, or `--advisory-feed <path>`), synced from the registry — so an offline build \
             still sees the advisories it last fetched, and the registry being down never silences \
             a warning you already hold. Skip-branch honesty: under `--deny-advisories`, a feed \
             that is missing, unreadable, or carries a record this toolchain cannot parse is itself \
             a build failure, not a silent pass — a CI gate that opens because it could not find \
             its evidence is the gate opening on damage (the same rule DL1905 draws for a missing \
             sign-off record). WITHOUT `--deny-advisories`, an absent feed is simply silence: there \
             is genuinely nothing known to warn about, so nothing is said.",
        "DL1904" => "An actuator command asked for something its envelope does not vouch for, and \
             the envelope refused it — the COMMAND dies, never the process (spec §5.1): the \
             program receives `Err(Envelope(reason))` and keeps running, free to clamp, retry, \
             or degrade gracefully. The envelope is fail-closed on every branch: a field naming \
             a dimension the envelope never bounded, a non-numeric field, a NaN, and a value \
             outside the inclusive `lo..hi` are all refused alike, because the envelope cannot \
             vouch for what it never bounded. This code is TELEMETRY, not a fault: each refusal \
             appends a trace record (op `command.refused`, the reason in `detail`) so an auditor \
             sees both the attempt and the refusal. Honesty note: the envelope is the runtime's \
             own last line, and it is DOUBLE enforcement, not the only enforcement — a physical \
             deployment still needs hardware interlocks; software bounds are necessary, never \
             sufficient. The repair is on the sender: clamp the command to the envelope, or \
             renegotiate the grant with the human who wrote it.",
        "DL1905" => "A run asked to bind REAL hardware (`--broker-profile hw:<adapter>`) for an \
             artifact that no simulation has approved (spec §5.4, invariant 48). The rule is that \
             the bytes exercised in simulation are the bytes a hardware grant covers: sign off a \
             sim run with `--broker-profile sim --signoff <record>`, then pass that record as \
             `--approved <record>`. Two situations produce this code and both are refusals. The \
             artifact's content hash differs from the approved one — an edit after sign-off, even \
             a comment, is a different program at the end of a wire that moves something. Or \
             there is no sign-off record at all, which is the more important case: when the gate \
             cannot tell whether these bytes were ever simulated, it says NO. A gate that opens \
             when it cannot find its evidence is not a gate. Re-approving is a HUMAN act \
             (`requires_human: true`) because the question it answers — has anyone watched this \
             exact program drive this exact machine in simulation — is not one a toolchain can \
             answer for itself. Honesty note: this gate governs which artifact may be bound to an \
             adapter. It is not a safety case, it does not inspect what the program does, and it \
             does not replace the hardware interlocks the deployment needs anyway. The same rule \
             generalizes past hardware (spec §9.3): `delulu fleet update` reuses this exact code \
             for a fleet member's staged rollout, where the artifact is an OTA payload rather \
             than a program bound to an adapter, and the sign-off is a human's approval of that \
             payload's bytes rather than of a simulation run. There too a missing or unreadable \
             approval record is refused exactly like a mismatched hash — never read as nothing to \
             check — and re-approval is still a human act.",
        "DL1912" => "A kernel artifact named in a compute grant could not be accepted: the file \
             is unreadable, its bytes are not a kernel artifact this build understands, or its \
             detached signature does not verify over them (spec §7.1). The last case is the \
             serious one and it is a refusal regardless of policy — a signature that does not \
             verify means the artifact is not what it claims to be, whether that is tampering, the \
             wrong key, or a truncated file. This is a separate code from DL1913 on purpose: an \
             unsigned artifact needs signing, a badly-signed one needs investigating, and one \
             message cannot honestly say both. Note the order this check runs in: the signature is \
             verified BEFORE the artifact is parsed, because reading structure out of bytes you \
             have not authenticated is how a malformed-input bug becomes a supply-chain one.",
        "DL1913" => "A kernel artifact has no detached signature (expected beside it as \
             `<artifact>.sig`), and kernels are always signed (spec §7.1, criterion 7). A kernel is \
             foreign code that runs on hardware the program cannot otherwise reach; DeluluLang \
             bounds its reachability, its resources and its PROVENANCE, and provenance is the only \
             one of the three that says anything at all about what the kernel will do. An unsigned \
             kernel has none. There is deliberately no policy switch to accept one: unlike a \
             plugin, where `require_signed` is a grant-level decision, a kernel with no provenance \
             is refused everywhere, always.",
        "DL1907" => "A kernel dispatch asked for more than the compute device's granted envelope \
             allows (spec §7.1, invariant 50) — a buffer past `memory_bytes`, a kernel past its \
             `kernel_ms` budget, or more work in flight than `queue_depth` permits. The refusal is \
             a VALUE, not a fault: `ComputeErr::KernelEnvelope` kills the dispatch and leaves the \
             program running, for the same reason an over-envelope actuator command does — a host \
             that dies mid-pipeline is worse than one that is told no and carries on. The envelope \
             is not in the program: it is in the grant a human wrote, and no code on this side of \
             the boundary can widen it. Honesty note, and it is the important part: DeluluLang \
             bounds a kernel's REACHABILITY, RESOURCES and PROVENANCE. It says nothing whatsoever \
             about what the kernel computes — that is foreign code, outside the proof, and \
             `delulu authority` prints it under the outside-the-proof separator so the boundary is \
             visible before anyone runs anything.",
        "DL1908" => "A signature was refused by POLICY rather than by mathematics (spec §8.2, \
             invariant 51). Two situations produce it. The artifact carries a classical-only \
             signature — either a v1.0 detached ed25519 signature or a `dlsig1` envelope naming \
             only classical algorithms — while the verifier was told to require hybrid. Or the \
             envelope names an algorithm this build cannot evaluate. The second case is refused \
             under EVERY policy, not just hybrid-required, and the reason is the house rule: a \
             verifier that shrugs at a claim it cannot check is the 'when the checker cannot tell, \
             it says yes' failure wearing a crypto-agility costume. The cost is real and stated \
             rather than discovered — adding a new algorithm means updating verifiers BEFORE \
             signers start using it (announce, then adopt), which is the safe rollout order \
             anyway. Note what hybrid means here: never PQ-only. An envelope carrying a \
             post-quantum signature and no classical one is also refused, because the guarantee \
             must never be weaker than what v1.0 already ships.",
        "DL1909" => "A `delulu deploy plan` computed the whole-deployment authority answer for \
             every named service — the effects `delulu authority` reports for one package, and \
             every request it makes in the `--grant` grammar — and at least one service goes beyond \
             the environment profile: an effect its ceiling does not list, or a request outside the \
             paths, hosts, secrets and foreign libraries it names, decided as `delulu authority \
             --within` decides it, or a request whose scope the source computes and no reading can \
             bound (spec §9.2, invariant 53: no plan, no launch). The \
             refusal covers the WHOLE plan, never a partial approval: passing every service except \
             the one that widened would still deploy something nobody checked against the profile, \
             which defeats the reason to compute an authority answer before anything runs. The \
             message names the exceeding service, its exceeding effect(s) and each request outside \
             the profile with the call that makes it — never a generic 'authority exceeded' — \
             because the repair is either narrowing the plan or widening the environment profile, and \
             only a human should choose which. This is a policy refusal in the shape of DL1905's \
             hardware sign-off gate, not a text edit: there is no byte-offset span in a `.delulu` \
             source file that would make a TOML environment profile wider, so this diagnostic \
             carries no machine-applicable repair. Honesty note: it compares what a service ASKS \
             for — its effects and its requests' scopes, read from the source — and says nothing \
             about what a service does once running. A profile has no spelling for `net.special`, \
             plugin roots or devices, so a service needing one is refused. It is the \
             authority-widening gate for infrastructure, not a safety case for it.",
        "DL1910" => "A post-quantum operation was attempted without `--unstable`. This build's \
             ML-DSA/ML-KEM implementations are adopted from RustCrypto — cryptography is never \
             hand-rolled — and they are not yet stable HERE for two independent reasons, both \
             published (build-order D14b): the official NIST known-answer vectors have not been \
             validated against byte-exactly, and the implementations state they have never been \
             independently audited. Either alone is disqualifying. The ruling that matters: **KAT \
             validation is necessary, not sufficient** — a known-answer test proves an \
             implementation computes the standard's answers and says nothing about constant-time \
             behaviour or conduct under adversarial input, which is what an audit finds. Both \
             signing AND verifying are gated, and the verify side is the more important of the \
             two: verifying is invoking unvalidated cryptography to make a TRUST DECISION. \
             `--unstable` is available and is a deliberate decision to use unvalidated \
             cryptography, not a formality.",
        "DL1911" => "A compute grant named an adapter that cannot attest INDEPENDENT \
             BELOW-ADAPTER envelope enforcement — a layer beneath the adapter that would refuse an \
             over-envelope submission even if the adapter itself were wrong, absent, or lying. \
             Spec §7.1 claims the envelope is checked host-side AND adapter-side; this code exists \
             so that claim is never silently single. Three situations produce it: the adapter \
             attests nothing, the adapter is one this build has never heard of (an unknown adapter \
             cannot attest anything about itself, and `unknown` is not a reason to proceed), or it \
             does not accept a kernel format the grant lists. Note what a grant CANNOT do: assert \
             an attestation. Attestation is a property of the adapter's code, because a grant \
             string that could claim it would make this gate a checkbox. What a human CAN do is \
             waive the requirement deliberately, with `waive-attestation` in the grant — a \
             policy-explicit, `requires_human: true` decision to accept single enforcement, \
             recorded in the authority report rather than hidden. The in-tree `cpu-reference` \
             adapter attests false and always will: it runs in this process, so there is no layer \
             below it, and its envelope checks are the same code in the same address space as the \
             thing being bounded.",
        "DL1906" => "The program carries a `@jit` hint, but native-code emission was not granted, \
             so the hint was IGNORED and the program ran under the interpreter — correctly, with \
             the sandbox intact. This is a warning, never an error: a hint may not change what a \
             program does (invariant 45), including whether it runs. Getting the grant is two \
             separate, deliberate acts: the package declares its request in the manifest \
             (`[authority] exec.native = true`, a reviewable statement of intent), and the human \
             grants it at the prompt (`--grant exec.native`) — `--grant-manifest` deliberately \
             does not confer it, because emitting native code enlarges the attack surface, and \
             widening an attack surface is an AUTHORITY-WIDENING decision no tool should make for \
             you. Honesty note: v1.x ships no native tier at all — today the grant changes nothing \
             but this note. The gate exists before the engine so that no engine ever exists \
             ungated.",
        "DL1901" => "This attribute is not one v1.x defines. The full set is `@aot`, \
             `@interpret`, `@jit`, and `@inline(\"never\"|\"always\")`, and they may sit on `fn` \
             and `actor` declarations and the module header. All of them are HINTS: the \
             scheduler may ignore any of them, and none changes what a program means or may do \
             (invariant 45 — the conformance suite passes identically with and without every \
             hint). Unknown names are refused rather than skipped because a silently tolerated \
             attribute becomes a vendor extension space nobody ruled on — new attributes arrive \
             through the RFC process or not at all. The repair removes the attribute; removing \
             a hint never changes behavior, which is exactly the point of hints.",
        "DL1801" => "This program uses a feature that has been DEPRECATED. It still works — a \
             deprecation is a warning, never a break — but it will be removed in a future MAJOR \
             version, and never before then. The deprecation policy (spec §2.2) binds the project: \
             every deprecation is RFC-gated, lives at least two minor versions before any removal, \
             and removals happen only on a major bump. Where the migration is mechanical, \
             `delulu fmt --migrate <version>` rewrites it for you and the diagnostic carries the \
             exact replacement; where it is not, the RFC named here explains what to do instead and \
             why the change was worth making. Nothing about your build changes today.",
        "DL1802" => "This package declares a language edition NEWER than the toolchain you are \
             running: `[package] language = \"1.5\"` under a 1.3 toolchain, for example. The build is \
             refused rather than attempted, because compiling code written for newer rules under \
             older ones would not fail loudly — it would silently reinterpret the program. Upgrade \
             the toolchain (the repair is exact). The reverse is always fine: an OLDER edition needs \
             no action, because minor versions are strictly additive (invariant 43), so a 1.0 \
             package still means exactly what it said under a later toolchain. A package that \
             declares no edition is read at the toolchain's own — that is the default and it is \
             back-compatible with every manifest written before 1.0.",
        "DL1702" => "The formatter produced output that is not equivalent to its input, or is not \
             idempotent — a COMPILER BUG, never your code's fault. `delulu fmt` verifies both laws \
             inline before writing any byte: identity (the reprinted program parses to the same AST, \
             comments preserved) and idempotence (formatting the output again is a no-op). On a \
             violation the file is left UNTOUCHED — the formatter never corrupts code — and this is \
             reported so you can file a bug with the offending source.",
        "DL1703" => "A `test` block's declared effect row exceeds the package's `[test-authority]` \
             ceiling in `delulu.toml`. Tests hold no ambient authority (invariant 41): each gets \
             exactly its declared row, and that row must be ⊑ the package ceiling. Either narrow the \
             test's row to what it truly needs, or widen `[test-authority]` in `delulu.toml` — the \
             latter is a real review decision (the ceiling is the most any test in this package may \
             ever do). An absent `[test-authority]` table means the ceiling is PURE.",
        "DL1705" => "A signature did not verify. `delulu verify-sig` checks a detached \
             `<artifact>.sig` (a 32-byte ed25519 public key ‖ a 64-byte signature) over the \
             artifact's raw bytes. This fault means the bytes changed since signing, the `.sig` is \
             malformed, the key is not a valid ed25519 key, or (`--key HEX`) the signer is not the \
             pinned identity. Signing authenticates ORIGIN, not behavior: a valid signature says who \
             produced the artifact, never that it is safe to run.",
        "DL1706" => "A registry index line is invalid, or `delulu publish --dry-run` found a \
             semver-authority conflict against the package's prior index line (see also DL1003: \
             widening authority is a semver-MAJOR change — a minor/patch bump may not add effects, \
             capabilities, or scopes). The index line carries the authority summary so `delulu add` \
             can show the authority diff before downloading anything. v0.8 validates against a local \
             `--index <dir>` fixture; hosted registry operations are Stage 9.",
        "DL1704" => "A message catalog had a defect: a key that is not a registered diagnostic \
             code or named CLI string, a placeholder the key does not declare, a malformed \
             line — or an attempt to override the first-run welcome, which no catalog may \
             touch. This is only a warning: the affected entry FALLS BACK to the built-in \
             en-US text and everything keeps working. Catalogs are prose — they can never \
             change codes, spans, repairs, JSON, or exit codes (the machine interface is \
             locale-invariant by construction).",
        "DL1707" => "An `assert` or `assert_eq` did not hold at runtime. This is a PANIC, like \
             integer overflow: the program (or, under `delulu test`, the failing test) stops at \
             the assertion's span, and `assert_eq` reports both compared values in the message. \
             Assertions are pure prelude builtins — they add no effects to a row — and \
             `assert_eq` on an opaque type (Secret/Cap/Root…) is refused at check time (DL0605, \
             rule R-5): comparing secrets in tests is refused like everywhere else.",
        "DL1710" => "A morph must be BIJECTIVE: each keyword has at most one alias, and no two \
             keywords share an alias. Without that, rendering a morphed file back to canonical \
             would have to guess which keyword an alias meant — and every hash, artifact, and \
             diagnostic in this toolchain is computed on the canonical form, so guessing is not an \
             option. The message names the exact colliding pair. See `SYNTAX_MORPH_SPEC.md` §1.",
        "DL1711" => "A morph alias may not be another keyword's canonical spelling. `let = \"fn\"` \
             is bijective and every alias is a single token, yet a file written in that morph uses \
             the word `fn` to mean `let` — it renders correctly, round-trips correctly, and \
             misleads every human who reads it. Since a first-class use of this language is a \
             human or an AI REVIEWING code another AI wrote, a surface that lies to the reviewer is \
             an attack on the guarantee, exactly like the bidi controls DL0107 refuses. Choose an \
             alias that is not already a keyword.",
        "DL1712" => "Every morph alias must lex as exactly ONE token. An alias containing \
             whitespace, a comment delimiter, a quote, a statement separator, an escape, or a \
             control character could END the keyword it stands for and begin something else — that \
             is a morph restructuring a program rather than renaming its keywords, which the \
             canonical-form law forbids. A leading digit is refused because it would lex as a \
             number before any alias could match. Scripts and emoji are NOT restricted: the point \
             of morphs is that the surface belongs to whoever reads it.",
        "DL1713" => "A morph may only rename the language's active KEYWORDS. Contextual keywords \
             (`foreign`, `lib`) are lexed as identifiers and recognized positionally, so renaming \
             them would be renaming an identifier — and identifiers, string literals, and comments \
             are never morphed (they are prose; the CATALOG system localizes prose). The message \
             lists every renameable keyword. A typo here would otherwise leave you believing a \
             rename took effect when nothing happened.",
        "DL1714" => "The morph named by this file's `//! morph:` pragma, or by `--morph`, is not \
             installed. Tools refuse rather than fall back to canonical: reading a morphed file as \
             though it were canonical would produce a wall of unrelated syntax errors, and \
             silently succeeding on the subset that happens to lex would be worse. Install the \
             morph (`delulu morph add`) or convert the file (`delulu fmt --to-canonical`).",
        "DL1715" => "This program uses one of the target morph's ALIASES as a name. Under a morph \
             the aliases ARE the keywords, so they are reserved in that surface for exactly the \
             reason `if` is reserved in the canonical one: a program that names a variable `T` \
             cannot be written in a morph where `T` means `type`, any more than it could name one \
             `if`. This is a refusal, not a warning, because the alternative is silent corruption — \
             `render` copies names through byte-for-byte, so the name would be emitted unchanged \
             and then read back as the KEYWORD, rewriting `let T = 41` into `let type = 41` while \
             both commands reported success. Rename the identifier, or render to a morph whose \
             aliases it does not collide with. Note that a human-language morph (Chinese, Hindi, \
             emoji) can never raise this: identifiers are ASCII-only, so a non-ASCII alias cannot \
             collide with one. It is the short-ASCII compact profiles — the ones aimed at agents — \
             where single letters like `T`, `E`, `R` and `M` are both plausible aliases and \
             extremely plausible variable names.",
        "DL1790" => "The requested color theme could not be used: either the theme NAME (from \
             `--theme`, `DELULU_THEME`, or `~/.delulu/theme.toml`) is not a built-in \
             (`default`/`bright`/`mono`), or the `theme.toml` file was malformed, or a `[roles]` \
             override named an unknown role or color. This is only a warning — the `default` theme \
             is used and the command runs normally. Fix the name or the file, or run with \
             `--color never` to sidestep theming entirely. See `delulu explain E-PALETTE`.",
        _ => return None,
    };
    // Every foreign (DL13xx) explanation carries the reachability-not-behavior caveat verbatim.
    if code.starts_with("DL13") {
        Some(format!("{body}\n\n{FOREIGN_CAVEAT}"))
    } else {
        Some(body.to_string())
    }
}

#[cfg(test)]
mod unallocated_tests {
    use super::*;

    /// **A code cannot be both allocated and unallocated.**
    ///
    /// The load-bearing guard. If a future change reissues a retired number, this table quietly
    /// becomes a lie that `delulu explain` then repeats — telling a reader a live diagnostic was
    /// withdrawn. Codes are never reused (the header of this file says so); this is what enforces it.
    #[test]
    fn no_unallocated_code_is_also_registered() {
        for u in UNALLOCATED {
            assert!(
                !is_registered(u.code),
                "{} is in UNALLOCATED and in REGISTRY — one of them is wrong, and a code is never reused",
                u.code
            );
        }
    }

    /// Every entry says something. A disposition with no reason is a shrug on the record.
    #[test]
    fn every_unallocated_code_gives_a_real_reason() {
        for u in UNALLOCATED {
            assert_eq!(u.code.len(), 6, "{} is not a DLxxxx code", u.code);
            assert!(u.code.starts_with("DL"), "{} is not a DLxxxx code", u.code);
            assert!(u.code[2..].chars().all(|c| c.is_ascii_digit()), "{} is not a DLxxxx code", u.code);
            // Shorter than a registry title would be; long enough that "retired" alone cannot pass.
            assert!(u.why.len() >= 80, "{} has a {}-char reason — say what it was and why it is not here", u.code, u.why.len());
        }
    }

    /// No duplicates: two rows for one code means two answers to one question.
    #[test]
    fn each_code_is_listed_once() {
        let mut seen: Vec<&str> = UNALLOCATED.iter().map(|u| u.code).collect();
        let before = seen.len();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), before, "a code is listed twice in UNALLOCATED");
    }

    /// The sentinel must stay unexplainable, or the tests that rely on it lose their meaning.
    #[test]
    fn the_sentinel_is_recorded_but_never_explained() {
        let s = unallocated("DL9999").expect("the sentinel is recorded, so the Survey can see it");
        assert_eq!(s.disposition, Disposition::Sentinel);
        assert!(!s.disposition.is_explainable(), "explaining it would defeat every use of it");
        for u in UNALLOCATED.iter().filter(|u| u.code != "DL9999") {
            assert!(u.disposition.is_explainable(), "{} should be explainable", u.code);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`TOPICS`] is exactly the set of arms [`topic_explain`] answers — read from that function's own
    /// source, so a topic added there without being listed here (and so missing from `delulu
    /// toolchain`) fails the build.
    #[test]
    fn the_topic_list_is_exactly_what_topic_explain_answers() {
        for t in TOPICS {
            assert!(topic_explain(t).is_some(), "`{t}` is listed but does not resolve");
        }
        let src = include_str!("codes.rs");
        let start = src.find("pub fn topic_explain(").expect("topic_explain is here");
        let end = start + src[start..].find("\n}\n").expect("its end");
        let arms: Vec<&str> = src[start..end]
            .lines()
            .filter_map(|l| l.trim_start().strip_prefix('"'))
            .filter_map(|l| l.split_once("\" => Some((").map(|(name, _)| name))
            .collect();
        let mut listed: Vec<&str> = TOPICS.to_vec();
        let mut found = arms.clone();
        listed.sort_unstable();
        found.sort_unstable();
        assert_eq!(listed, found, "TOPICS and topic_explain's arms disagree");
        assert!(topic_explain("NOT-A-TOPIC").is_none());
    }

    #[test]
    fn codes_are_unique_and_well_formed() {
        for (i, a) in REGISTRY.iter().enumerate() {
            assert!(a.code.starts_with("DL") && a.code.len() == 6, "bad code {}", a.code);
            assert!(a.code[2..].chars().all(|c| c.is_ascii_digit()));
            for b in &REGISTRY[i + 1..] {
                assert_ne!(a.code, b.code, "duplicate code {}", a.code);
            }
        }
    }

    #[test]
    fn lookup_works() {
        assert!(is_registered("DL0501"));
        assert!(!is_registered("DL9999"));
        assert_eq!(code_title("DL0305"), Some("module-level mutable state is forbidden"));
    }

    /// Stage 5 playbook trap 3: `explain E-REVOKE` states the spec §4.2 latency bound VERBATIM —
    /// and never claims "immediate" (the word appears only inside the §10 quote denying the claim).
    #[test]
    fn e_revoke_topic_states_the_4_2_bound_verbatim() {
        let (title, body) = topic_explain("REVOKE").expect("E-REVOKE topic exists");
        assert!(title.contains("§4.2"));
        assert!(
            body.contains(
                "Revocation takes effect: synchronous class — before the next use; epoch class — \
                 within one epoch interval (≤ 50 ms default)."
            ),
            "the §4.2 bound must appear verbatim: {body}"
        );
        assert!(body.contains("No stronger claim is made anywhere."), "{body}");
        assert!(body.contains("\"immediate\" is never claimed"), "the §10 caveat, word-for-word: {body}");
        assert!(topic_explain("NOPE").is_none());
    }

    /// Addendum ruling 4 / criterion 11: the guard policy-change bound reuses the §4.2 revocation
    /// sentence PATTERN verbatim — the clause after the subject is byte-identical.
    #[test]
    fn guard_policy_bound_reuses_the_revocation_pattern() {
        assert!(
            GUARD_POLICY_BOUND.ends_with(REVOCATION_BOUND),
            "the guard bound must reuse the revocation sentence verbatim: {GUARD_POLICY_BOUND}"
        );
        assert!(GUARD_POLICY_BOUND.starts_with("guard policy changes take effect: "));
    }

    /// The five guard codes (DL1410–DL1414) are registered; the no-DL1404 gap is preserved.
    #[test]
    fn guard_codes_registered_and_no_dl1404() {
        for code in ["DL1410", "DL1411", "DL1412", "DL1413", "DL1414"] {
            assert!(is_registered(code), "{code} must be registered");
        }
        assert!(!is_registered("DL1404"), "DL1404 is deliberately absent (spec §8)");
    }

    /// Phase 5m: the `E-GUARD` topic exists, states the model + the policy-change bound, and every
    /// guard code has a full explain body carrying the §2.8 honesty caveat verbatim. DL1410's body
    /// carries the request-command remediation; DL1412's says the comment is the principal's words.
    #[test]
    fn e_guard_topic_and_guard_explain_bodies() {
        let (title, body) = topic_explain("GUARD").expect("E-GUARD topic exists");
        assert!(title.contains("Guard"));
        assert!(body.contains(GUARD_POLICY_BOUND), "the policy-change bound, verbatim: {body}");
        assert!(body.contains(GUARD_CAVEAT), "the honesty caveat, verbatim");
        assert!(body.contains("TREE POSITION"), "position-not-identity stated");
        for code in ["DL1410", "DL1411", "DL1412", "DL1413", "DL1414"] {
            let b = code_explain(code).unwrap_or_else(|| panic!("{code} needs an explain body"));
            assert!(b.contains(GUARD_CAVEAT), "{code} carries the guard caveat verbatim");
        }
        assert!(code_explain("DL1410").unwrap().contains("delulu guard request"), "DL1410 names the request command");
        assert!(code_explain("DL1412").unwrap().contains("the principal's words"), "DL1412 says whose words the comment is");
        assert!(code_explain("DL1413").unwrap().contains("bypass mode does not lift it"), "DL1413: bypass never lifts a seal");
        // The bypass banner states the addendum-mandated content (agent-drafted, spec-fixed).
        assert!(GUARD_BYPASS_BANNER.contains("approval checkpoint"));
        assert!(GUARD_BYPASS_BANNER.contains("WITHOUT YOUR KNOWLEDGE until you read the audit log"));
        assert!(GUARD_BYPASS_BANNER.contains("Sealed rules still hold"));
        // Never claim "immediate" anywhere in the guard texts.
        for text in [body.as_str(), GUARD_BYPASS_BANNER, GUARD_CAVEAT] {
            assert!(!text.to_lowercase().contains("immediate"), "never claim immediate: {text}");
        }
    }

    /// Stage 6 "Live": the plugin codes DL1501–DL1511 are registered, and the `E-PLUGIN` topic
    /// exists and carries the spec §10 honesty caveats VERBATIM plus the ruled-deviation conditions
    /// (2 = DL1508, 3 = single-module, 4 = annotation form, 7 = Windows, 8 = DL1510/DL1511).
    #[test]
    fn plugin_codes_and_e_plugin_topic() {
        for code in ["DL1501", "DL1502", "DL1503", "DL1504", "DL1505", "DL1506", "DL1507", "DL1508", "DL1509", "DL1510", "DL1511"]
        {
            assert!(is_registered(code), "{code} must be registered");
        }
        let (title, body) = topic_explain("PLUGIN").expect("E-PLUGIN topic exists");
        assert!(title.contains("Verified") && title.contains("Contained"), "the two classes named");
        // Spec §10 caveats, verbatim.
        assert!(body.contains("TRUST STATEMENT, NOT A QUALITY RANKING"), "§10: trust not quality");
        assert!(body.contains("Signatures authenticate ORIGIN, not behavior"), "§10: origin not behavior");
        assert!(body.contains("NOT I/O volume within granted scopes"), "§10: limits are CPU/mem/wall");
        assert!(body.contains("Interpreter-engine limits are best-effort"), "§10: interpreter best-effort");
        assert!(body.contains("share the host's microVM"), "§10: shared microVM in v1.0");
        // Ruled-deviation conditions.
        assert!(body.contains("DL1508"), "deviation 2: DL1508 in the diagnostics story");
        assert!(body.contains("single-module") && body.contains("DL1004"), "deviation 3: single-module + DL1004");
        assert!(body.contains("no turbofish") || body.contains("inference-from-context"), "deviation 4: annotation form");
        assert!(body.contains("will not parse"), "deviation 4: warns not to copy bracket syntax");
        assert!(body.contains("EnforcementUnsupported") && body.contains("Windows"), "deviation 7: Windows caveat, plain");
        assert!(body.contains("DL1510") && body.contains("DL1511"), "deviation 8: the two signature codes");
        assert!(body.contains("DIFFERENT faults"), "deviation 8: badly-signed vs unsigned are different faults");
        // Never claim "immediate" anywhere in the plugin text.
        assert!(!body.to_lowercase().contains("immediate"), "never claim immediate: {body}");
    }

    /// Stage 7 "Concurrent": the actor codes DL1601–DL1608 + DL1610 are registered (DL1609 is
    /// deliberately absent — house rule mirroring DL1404/DL1784), and the `E-ACTOR` topic
    /// exists and carries the spec §11 honesty caveats VERBATIM plus the load-bearing
    /// deviation notes (3 = worker-owned, 7 = move-by-rebuild).
    #[test]
    fn actor_codes_and_e_actor_topic() {
        for code in ["DL1601", "DL1602", "DL1603", "DL1604", "DL1605", "DL1606", "DL1607", "DL1608", "DL1610"] {
            assert!(is_registered(code), "{code} must be registered");
        }
        assert!(!is_registered("DL1609"), "DL1609 is deliberately absent (spec §10 table skips it)");
        let (title, body) = topic_explain("ACTOR").expect("E-ACTOR topic exists");
        assert!(title.contains("data-race freedom"), "the guarantee named in the title");
        // Spec §11 caveats, verbatim.
        assert!(body.contains("bounded by their Stage-4/5/6 layers, not by rcaps"), "§11: scope of the guarantee");
        assert!(
            body.contains("Deadlock, livelock, starvation, and mailbox exhaustion are not prevented"),
            "§11: liveness never claimed"
        );
        assert!(body.contains("the guarantee is race freedom, not liveness"), "§11: race freedom, full stop");
        assert!(body.contains("Unbounded mailboxes can exhaust memory; backpressure is post-1.0"), "§11: OOM honesty");
        assert!(body.contains("adopted from Pony's proven design"), "§11: provenance");
        assert!(body.contains("mechanized proof remains Delulu Core future work"), "§11: proof honesty");
        assert!(body.contains("cooperative single-threaded in v0.7"), "§11: WASM honesty");
        assert!(body.contains("semantics identical, parallelism absent, labeled in output"), "§11: WASM labeling");
        assert!(body.contains("per-sender-pair FIFO only; no global order, no delivery-time bounds"), "§11: ordering honesty");
        // The two axes never bleed; the rules' shape is stated.
        assert!(body.contains("SECOND axis"), "rcaps beside rows");
        assert!(body.contains("`val` closure can still be `!{Write}`"), "orthogonality example");
        // Ruled-deviation notes.
        assert!(body.contains("worker-owned") && body.contains("zero unsafe"), "deviation 3");
        assert!(body.contains("MOVES by rebuild"), "deviation 7");
        assert!(body.contains("never the guarantee"), "trap 3: the debug checker's honest framing");
    }

    /// Stage 8 (phase 8a): DL1707 — assertion failure — is a registered runtime-panic code
    /// whose explain body carries the check-time cross-reference (DL0605/R-5: opaque values
    /// never reach a runtime comparison), and the never-DL1784 house rule still holds.
    #[test]
    fn assertion_failure_code_dl1707() {
        assert!(is_registered("DL1707"), "DL1707 (assertion failed) must be registered");
        let body = code_explain("DL1707").expect("DL1707 has an explain body");
        assert!(body.contains("DL0605"), "explain links the check-time opacity refusal");
        assert!(body.contains("assert_eq"), "explain names both assertion forms");
        assert!(!is_registered("DL1784"), "DL1784 is deliberately never allocated (house rule)");
    }

    /// RELEASE CRITERION 7: **every** registered code has a long-form en-US explanation.
    ///
    /// `delulu explain <code>` is the machine surface's escape hatch and the human's first stop.
    /// A code whose explanation is only its title tells a reader nothing they did not already have
    /// on the diagnostic line. Measured at the start of Stage 9h: 95 of 150 codes were title-only.
    #[test]
    fn criterion7_every_code_has_a_long_form_explanation() {
        let mut thin: Vec<(&str, usize)> = Vec::new();
        for c in REGISTRY {
            match code_explain(c.code) {
                Some(body) if body.trim().len() >= MIN_EXPLAIN_BODY => {}
                Some(body) => thin.push((c.code, body.trim().len())),
                None => thin.push((c.code, 0)),
            }
        }
        assert!(thin.is_empty(), "these codes have no long-form explanation (criterion 7 requires 100%): {thin:?}");
    }

    /// THE SKIP-BRANCH CASE (house rule 3): the coverage check must be able to FAIL. If
    /// `code_explain` returned a long string for anything at all, the test above would pass
    /// without measuring anything.
    #[test]
    fn the_explain_coverage_check_can_detect_a_missing_body() {
        assert!(
            code_explain("DL9999").is_none(),
            "an unregistered code must have no explanation, or the coverage test is vacuous"
        );
        // `const` block: this is knowable at compile time, so it should fail the BUILD rather than
        // wait for someone to run the test. A threshold low enough to admit a restated title would
        // make the coverage check above vacuous, and that is not a thing to discover at test time.
        const { assert!(MIN_EXPLAIN_BODY > 100, "the threshold must exclude a restated title") };
    }

    /// Stage 8: the full tooling DL range (DL1701–DL1707) is registered with explain bodies,
    /// and DL1706 links the semver-authority law (DL1003) it enforces at publish.
    #[test]
    fn stage8_tooling_codes_registered_with_explanations() {
        for code in ["DL1701", "DL1702", "DL1703", "DL1704", "DL1705", "DL1706", "DL1707"] {
            assert!(is_registered(code), "{code} must be registered");
        }
        // The load-bearing ones carry real explain bodies (house rule 6).
        for code in ["DL1702", "DL1703", "DL1704", "DL1705", "DL1706", "DL1707"] {
            assert!(code_explain(code).is_some(), "{code} needs an explain body");
        }
        assert!(code_explain("DL1706").unwrap().contains("DL1003"), "DL1706 links the semver-authority law it enforces");
        assert!(
            code_explain("DL1703").unwrap().contains("invariant 41"),
            "DL1703 cites the tests-hold-no-ambient-authority invariant"
        );
    }

    /// Surface addendum §3.2: the Palette code DL1790 is registered, the `E-PALETTE` topic exists
    /// and states the resolution order + NO_COLOR compliance + why JSON is never colored, and the
    /// never-DL1784 house rule holds.
    #[test]
    fn palette_code_and_e_palette_topic() {
        assert!(is_registered("DL1790"), "DL1790 (invalid theme) must be registered");
        assert!(!is_registered("DL1784"), "DL1784 is deliberately never allocated (house rule)");
        let (title, body) = topic_explain("PALETTE").expect("E-PALETTE topic exists");
        assert!(title.contains("Palette"));
        assert!(body.contains("NO_COLOR"), "NO_COLOR compliance stated");
        assert!(body.contains("--color always` flag beats `NO_COLOR"), "the flag exception stated");
        assert!(body.contains("NEVER colored"), "machine channels never colored");
        assert!(body.contains("mono"), "the mono theme is named");
        assert!(code_explain("DL1790").unwrap().contains("E-PALETTE"), "DL1790 links to E-PALETTE");
    }

    /// The Atlas codes (DL1780 = refuse on check errors, DL1781 = broker down note) are registered
    /// in the Surface range.
    #[test]
    fn atlas_codes_and_e_atlas_topic() {
        assert!(is_registered("DL1780"), "DL1780 (atlas refused) must be registered");
        assert!(is_registered("DL1781"), "DL1781 (custody overlay unavailable) must be registered");
        let (title, body) = topic_explain("ATLAS").expect("E-ATLAS topic exists");
        assert!(title.contains("Atlas"));
        // The verbatim static caveat (addendum §2.6) ships in the explain body.
        assert!(
            body.contains(
                "static map of checked facts, not a runtime trace; calls through function \
                 values may be under-approximated"
            ),
            "the verbatim caveat must appear: {body}"
        );
        assert!(body.contains("DL1780") && body.contains("DL1781"), "refusal codes documented");
        assert!(body.contains("Querying further"), "the digest footer is named");
        assert!(body.contains("atlas/1"), "the JSON schema is named");
        // Honesty: never claim a complete/always-current graph.
        assert!(body.contains("not a runtime trace"));
    }

    /// Every DL14xx custody code has a longer explain body, and the §10 caveats it must carry
    /// appear word-for-word (playbook 5j).
    #[test]
    fn dl14xx_explains_carry_the_spec_10_caveats() {
        for code in ["DL1401", "DL1402", "DL1403", "DL1405", "DL1406", "DL1407", "DL1408", "DL1409"] {
            assert!(code_explain(code).is_some(), "{code} needs an explain body");
        }
        assert!(code_explain("DL1401").unwrap().contains("not against the OS user"));
        assert!(code_explain("DL1402").unwrap().contains("TTLs bound duration of compromise, not its existence"));
        assert!(code_explain("DL1403").unwrap().contains("\"immediate\" is never claimed"));
        assert!(code_explain("DL1405").unwrap().contains("detects tampering after the fact; it does not prevent it"));
        assert!(code_explain("DL1408").unwrap().contains("Foreign workers bound blast radius, not foreign behavior"));
        assert!(code_explain("DL1408").unwrap().contains("--isolation process"), "the fallback command is shown");
    }
}
