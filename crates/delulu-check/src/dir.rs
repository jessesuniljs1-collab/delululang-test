//! DIR — the Delulu typed IR (Stage 6 "Live", spec §2.3).
//!
//! DIR is the **post-check typed AST**, canonically serialized (versioned CBOR): the source
//! module, every node's resolved type and effect row, the whole-module authority facts, and the
//! versions of the two contracts it was checked against (the DIR wire format and the primitive
//! table). It carries **no machine code** — a Verified plugin ships DIR and is *re-verified* at
//! load, then run by the host's own engine.
//!
//! Two operations live here:
//! - [`serialize`] turns a checked module into DIR bytes (Phase 6a).
//! - [`deserialize`] reads DIR bytes back, hostile-input hardened: malformed/truncated CBOR, an
//!   unsupported version, or a structurally impossible AST all refuse cleanly and **never panic**.
//! - [`verify`] (Phase 6b) replays the checking pass — reusing the *exact same rule code* as
//!   `check_source` — and refuses (DL1504) any DIR whose stored facts do not match what re-checking
//!   the code produces. That single-implementation rule is what guarantees `plugin verify` and a
//!   real load can never diverge (spec §9.9).
//!
//! **The security stance:** a DIR is untrusted bytes. Deserialized `DefId`s and `NodeId`s are only
//! ever *compared*, never used to index a table — so an out-of-range id can lie but cannot crash.
//! The reconstructed AST is structurally validated before it is ever re-checked, so a hostile
//! payload cannot reach a `panic!` inside the checker.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use delulu_syntax::ast::*;

use crate::check::{CheckResult, FnFacts};
use crate::ty::{Effect, Row, Type};

/// The DIR wire-format version. Bumped whenever the serialized shape changes; a DIR written by a
/// different version is refused with DL1503 (rebuild the plugin). Activates in Phase 6a.
pub const DIR_VERSION: u32 = 1;

/// The version of the checker's PRIMITIVE CONTRACT (spec §7.3) that a DIR was checked against:
/// the primitive table (`check::method_sig`) **and the prelude types those signatures mention**.
/// Re-verifying a DIR against a different contract would silently change what its capability
/// operations mean, so a mismatch is refused with DL1503 — same "rebuild the plugin" repair as a
/// wire-format bump. Bump this constant whenever either half changes.
///
/// History: 1 = Stages 6–9 table; 2 = Stage 10 phase 10e (actuator/sensor mints, `command`,
/// `read`); 3 = phase 10f (`ActuateErr` gains `LeaseRevoked`); 4 = phase 10h (`root.compute`,
/// `compute.dispatch`, and the new `ComputeErr` prelude sum). Rulings D10a, D11b and D13a: the
/// bump is the honest activation cost. 10f widened the scope of this constant on purpose — a DIR
/// whose `match` on `ActuateErr` was checked exhaustive against two variants is not exhaustive
/// against three, and a version that only watched the table would have let that through silently.
/// 10h is the case that widening was for: it adds BOTH table entries and a prelude type.
/// 5 = V2 phase **P3** (ruling D-V2-29): 15 new `Str`/`List` methods, the `Map[K, V]` type and its 8
/// methods, and `Map` as a prelude type and builtin name. Purely additive — every v4 primitive still
/// exists and still means the same thing — so a v4 DIR would re-check identically. It is bumped
/// anyway, because this constant's rule is "bump whenever either half changes" and a constant that
/// is only bumped when someone judges the change important is a constant nobody can trust. The cost
/// is the honest one the earlier bumps paid: an existing `.dpx` carrying a v4 DIR is refused with
/// DL1503, a clean version mismatch, and is rebuilt.
/// 6 = V2 phase **P9-04 (a)** (D-V2-128): `Cap[Http].get_with(url, headers: Map[Str, Str])`, a GET
/// carrying headers. Additive again, and bumped again for the same rule.
/// 7 = V2 phase **P9-04 (b)/(c)** (D-V2-131): `Cap[Http].get_with_secret(url, headers, header, secret)`,
/// a secret in one header, sent only to its grant's audience. Additive; bumped for the same rule.
/// 8 = V2 phase **P9-05 (d)** (D-V2-183): `Cap[Http].post(url, headers, body)`, the first request that is not a GET, and
/// `post_with_secret(url, headers, header, secret, body)`.
/// Additive; bumped for the same rule.
/// 9 = V2 phase **P9-05 (d)** (D-V2-208): `Cap[Http].put(url, headers, body)`, `patch(url, headers, body)` and
/// `delete(url, headers)`, and a `_with_secret` form of each. Additive; bumped for the same rule.
/// 10 = **RW 2.38** (D-V2-223): the math methods on `Int` (`abs`, `min`, `max`, `clamp`, `pow` and the five `checked_`
/// forms) and on `Float` (`abs` … `is_finite` and the checked `to_int`, twenty-three). Additive; bumped for the same rule.
/// 11 = **RW 2.36** (D-V2-224): `List.step_by(k)`, every `k`th element, a range's step. Additive; bumped for the same rule.
/// 12 = **RW 2.37** (D-V2-225): the `Str` methods `ends_with`, `is_empty`, `trim_start`, `trim_end`, `find`, `rfind`,
/// `count`, `repeat`, `pad_left` and `pad_right`, and `Float.to_fixed`. Additive; bumped for the same rule.
/// 13 = **RW 2.50** (D-V2-240): the total methods of `Option` (`is_some`, `is_none`, `unwrap_or`, `map`, `and_then`,
/// `ok_or`) and of `Result` (`is_ok`, `is_err`, `unwrap_or`, `ok`, `err`, `map`, `map_err`, `and_then`). Additive; bumped
/// for the same rule.
pub const PRIM_TABLE_VERSION: u32 = 13;

/// Why a DIR payload was refused. Everything that is not a clean version mismatch maps to DL1504
/// (the Verified re-check failed) — a corrupt or dishonest DIR is *unverifiable*, and per invariant
/// 29 it never falls back to Contained.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirError {
    /// The bytes are not decodable DIR: malformed/truncated CBOR, or a structurally impossible AST
    /// (e.g. an empty name path). Refused as DL1504 — it cannot be re-verified.
    Malformed(String),
    /// The DIR wire-format version is not the one this toolchain understands (DL1503).
    UnsupportedVersion { found: u32, supported: u32 },
    /// The DIR was checked against a different primitive-table version (DL1503).
    PrimTableMismatch { found: u32, supported: u32 },
    /// The DIR decoded, but replaying the checking pass refuted it (DL1504). Carries a short reason.
    VerifyFailed(String),
}

impl DirError {
    /// The diagnostic code the loader/CLI reports for this fault.
    pub fn code(&self) -> &'static str {
        match self {
            DirError::UnsupportedVersion { .. } | DirError::PrimTableMismatch { .. } => "DL1503",
            DirError::Malformed(_) | DirError::VerifyFailed(_) => "DL1504",
        }
    }

    /// A DL1504 refusal is `requires_human: true` (spec §7): corrupt or dishonest Verified code is
    /// never machine-repairable and never silently downgraded. A DL1503 mismatch has the exact
    /// "rebuild the plugin" repair instead.
    pub fn requires_human(&self) -> bool {
        matches!(self, DirError::Malformed(_) | DirError::VerifyFailed(_))
    }

    pub fn message(&self) -> String {
        match self {
            DirError::Malformed(w) => format!("DIR payload is not decodable: {w}"),
            DirError::UnsupportedVersion { found, supported } => {
                format!("DIR wire-format version {found} is not supported by this toolchain (v{supported}) — rebuild the plugin")
            }
            DirError::PrimTableMismatch { found, supported } => format!(
                "DIR was checked against primitive-table version {found}, but this toolchain is v{supported} — rebuild the plugin"
            ),
            DirError::VerifyFailed(w) => format!("DIR re-verification failed: {w}"),
        }
    }
}

/// The serialized DIR. Every collection is a `BTreeMap`/`BTreeSet`/`Vec` — never a `HashMap` — so
/// the CBOR encoding is **canonical**: identical inputs produce byte-identical DIR across runs
/// (house rule 8). `NodeId`s are stored as their raw `u32` for a compact, stable key order.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Dir {
    /// Wire-format version (checked against [`DIR_VERSION`] on decode).
    pub dir_version: u32,
    /// Primitive-table version this DIR was checked against (checked against [`PRIM_TABLE_VERSION`]).
    pub prim_table_version: u32,
    /// The plugin's source module — the post-resolve AST, replayed (not re-parsed) at verify time.
    pub module: Module,
    /// Per-function authority facts (effects, capability kinds, callees, secrets), by name.
    pub facts: BTreeMap<String, FnFacts>,
    /// Each function's static type (rows never erase — invariant 3), by name.
    pub fn_types: BTreeMap<String, Type>,
    /// Every expression/block node's resolved type, keyed by `NodeId` (spec §2.3).
    pub node_types: BTreeMap<u32, Type>,
    /// Every expression/block node's resolved effect row, keyed by `NodeId` (spec §2.3).
    pub node_rows: BTreeMap<u32, Row>,
    /// Whether the module declares `fn main` (a plugin package must not — enforced in Phase 6c).
    pub main_present: bool,
    /// `main`'s resolved effect set, if present.
    pub main_row: Option<BTreeSet<Effect>>,
    /// Which `foreign` lib each `root.foreign(load)` call site binds, by call-site `NodeId`.
    pub foreign_binds: BTreeMap<u32, String>,
}

impl Dir {
    /// Build a DIR from a checked module. The caller has already run `check_source`/`check_module`;
    /// this is a pure projection of that result plus the source module and the two contract
    /// versions. `HashMap`s are lowered to `BTreeMap`s so the encoding is canonical.
    pub fn from_checked(module: &Module, result: &CheckResult) -> Dir {
        Dir {
            dir_version: DIR_VERSION,
            prim_table_version: PRIM_TABLE_VERSION,
            module: module.clone(),
            facts: result.facts.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            fn_types: result.fn_types.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            node_types: result.node_types.iter().map(|(k, v)| (k.0, v.clone())).collect(),
            node_rows: result.node_rows.iter().map(|(k, v)| (k.0, v.clone())).collect(),
            main_present: result.main_present,
            main_row: result.main_row.clone(),
            foreign_binds: result.foreign_binds.iter().map(|(k, v)| (k.0, v.clone())).collect(),
        }
    }

    /// Encode to canonical DIR bytes. Serialization of a well-formed `Dir` is infallible (the sink
    /// is an in-memory `Vec`), so a failure here is a programming error, not a runtime condition.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        ciborium::into_writer(self, &mut buf).expect("DIR serialization to a Vec cannot fail");
        buf
    }

    /// Decode DIR bytes with full hostile-input hardening: bad CBOR, an unsupported version, or a
    /// structurally impossible AST all return an `Err` — never a panic.
    ///
    /// This is the one place bytes become a tree, so it is also where the tree is held to what the parser guarantees
    /// of every tree it makes ([`shape_of`]): a reader that never verifies — `delulu why` once was one — gets the same
    /// refusals as the loader.
    pub fn decode(bytes: &[u8]) -> Result<Dir, DirError> {
        let dir: Dir = ciborium::from_reader(bytes).map_err(|e| DirError::Malformed(e.to_string()))?;
        if dir.dir_version != DIR_VERSION {
            return Err(DirError::UnsupportedVersion { found: dir.dir_version, supported: DIR_VERSION });
        }
        if dir.prim_table_version != PRIM_TABLE_VERSION {
            return Err(DirError::PrimTableMismatch { found: dir.prim_table_version, supported: PRIM_TABLE_VERSION });
        }
        // Structural hardening: the checker relies on a handful of AST invariants (chiefly that
        // every name path has at least one segment — `Path::span`/`segs[0]` would otherwise panic).
        // A hostile CBOR payload can satisfy the *schema* while violating them, so we validate the
        // reconstructed module before any code path can touch it.
        validate_module(&dir.module)?;
        shape_of(&dir.module)?;
        parser_could_have_made(&dir.module)?;
        Ok(dir)
    }
}

/// Serialize a checked module to canonical DIR bytes (Phase 6a).
pub fn serialize(module: &Module, result: &CheckResult) -> Vec<u8> {
    // Tests are compiled out of every artifact (Stage 8, invariant 41). Strip them here and
    // re-derive the stored truth from the stripped module: `verify()` replays the check on
    // exactly what the artifact carries, so the truth must be computed on that same code —
    // stored node types for test bodies the replay never sees would refute an honest DIR.
    if module.items.iter().any(|it| matches!(it, Item::Test(_))) {
        let mut stripped = module.clone();
        stripped.items.retain(|it| !matches!(it, Item::Test(_)));
        let (table, _) = crate::resolve::resolve(&stripped);
        let result = crate::check::check_module(&stripped, &table);
        return Dir::from_checked(&stripped, &result).encode();
    }
    Dir::from_checked(module, result).encode()
}

/// Deserialize DIR bytes, hostile-input hardened (Phase 6a). See [`Dir::decode`].
pub fn deserialize(bytes: &[u8]) -> Result<Dir, DirError> {
    Dir::decode(bytes)
}

/// Re-verify DIR bytes — the Verified guarantee (Phase 6b, spec §3.1 step 5-Verified).
///
/// This **replays the checking pass by reusing the exact rule code of `check_source`**: it
/// reconstructs the module from DIR and re-runs the very same `resolve` + `check_module` the
/// compiler ran originally — never a second, drifting implementation (playbook trap 3; this is
/// what makes `plugin verify` and a real load provably identical, criterion 9). A DIR is accepted
/// only when **both**:
///
/// 1. Re-checking the code raises **no error** — so a body that performs an effect its declared row
///    omits (a narrowed row) is caught by the checker's own boundary rule (DL0501 → DL1504), and
/// 2. The DIR's **stored** facts/types/rows equal what re-checking produces — so a DIR that was
///    validly re-encoded but *lies* about its authority (a forged narrower row, a forged export
///    type) is refuted by the comparison.
///
/// Any failure is **DL1504** (`requires_human`), and per invariant 29 it **never** falls back to
/// Contained. Deserialized ids are only compared here, never used to index, and the module was
/// structurally validated at decode — so this runs the checker over hostile input without a panic
/// surface.
pub fn verify(bytes: &[u8]) -> Result<Dir, DirError> {
    verify_checked(bytes).map(|(dir, _)| dir)
}

/// [`verify`], also handing back the replay's own [`CheckResult`] — what a loader needs that the DIR
/// does not store: each `p.get` site's settled `F` (RW 4.95), derived from the re-proved code rather
/// than from bytes a hostile artifact could have written.
pub fn verify_checked(bytes: &[u8]) -> Result<(Dir, CheckResult), DirError> {
    let dir = deserialize(bytes)?;

    // Reuse `check_source`'s exact pipeline, minus the parse step (the AST is replayed, not
    // re-parsed): single-module resolve, then the T-* judgment. See build-order Deviation 1.
    let (table, rdiags) = crate::resolve::resolve(&dir.module);
    let result = crate::check::check_module(&dir.module, &table);

    // (1) Re-checking must be clean. Any error from resolve or check refutes the DIR — including the
    // row-subset boundary check (DL0501) that catches a row narrower than the code actually needs.
    if let Some(d) = rdiags.iter().chain(result.diags.iter()).find(|d| d.is_error()) {
        return Err(DirError::VerifyFailed(format!("re-checking the code raised {}: {}", d.code, d.message)));
    }

    // (2) The stored facts/types/rows must be exactly what honest re-checking produces. Comparing
    // the whole recomputed projection catches any forged authority claim.
    let recomputed = Dir::from_checked(&dir.module, &result);
    if recomputed.facts != dir.facts {
        return Err(DirError::VerifyFailed("stored authority facts disagree with the re-checked code".into()));
    }
    if recomputed.fn_types != dir.fn_types {
        return Err(DirError::VerifyFailed("stored function types disagree with the re-checked code".into()));
    }
    if recomputed.node_types != dir.node_types {
        return Err(DirError::VerifyFailed("a stored node type disagrees with the re-checked code".into()));
    }
    if recomputed.node_rows != dir.node_rows {
        return Err(DirError::VerifyFailed("a stored node effect row disagrees with the re-checked code".into()));
    }
    if recomputed.main_present != dir.main_present || recomputed.main_row != dir.main_row {
        return Err(DirError::VerifyFailed("stored `main` facts disagree with the re-checked code".into()));
    }
    if recomputed.foreign_binds != dir.foreign_binds {
        return Err(DirError::VerifyFailed("stored foreign bind sites disagree with the re-checked code".into()));
    }

    Ok((dir, result))
}

// ===== what the parser guarantees of a tree, re-established for a decoded one (RW 4.93, 4.94) =====

/// Hold a decoded tree to three things the parser guarantees of every tree it makes, and that what runs after it
/// relies on without asking. Returns how many nodes the tree holds.
///
/// 1. **Every node has its own id.** The parser numbers nodes as it makes them. The reference-capability rules look a
///    receiver's type up by its id, and the loader's per-site tables (`plugin_gets`, `plugin_loads`, `foreign_binds`)
///    are keyed by id — two nodes under one id and one of them is judged, or run, as the other.
/// 2. **`recovered` is empty.** It lists the placeholders the parser left where it reported an error; the checker
///    types each as unknown and says nothing, because the parse error already said. For a decoded tree none did.
/// 3. **Every name is one word to the lexer** ([`delulu_syntax::lexer::is_one_word`] — the lexer's own answer, not a
///    second copy of its rule): no other script, no bidirectional control, no space or dot, no parser placeholder.
///
/// The walk is driven by the tree's own serialization, so it reaches every id and every name of every node kind —
/// one added to the syntax tomorrow included — with no list of fields here to fall behind.
///
/// **What this does not re-establish**, and the text path does: which word may stand where (a keyword or a reserved
/// word as a declared name, DL0106 and DL1608), the shape of a compound assignment, a variable reference being one
/// segment, the parser's own nesting bound. [`parser_could_have_made`], which runs after this, holds all of them by
/// construction. These three stay because that comparison sets positions and node numbers aside, and because a name
/// is refused here in the lexer's own words.
/// Ask the parser itself whether it could have made this tree: print it as text, parse the text, and compare.
///
/// The text path holds a program to every rule the lexer and the parser have — which word may stand where (DL0106,
/// DL1608), how a literal is spelled, how deep a thing may nest, what a compound assignment's value is. A decoded tree
/// met none of them. Rather than keep a second copy of each rule here, to fall behind the first, the tree is printed
/// with no source beside it ([`delulu_syntax::fmt::print_module`]) and given to the parser: it is accepted only when
/// the text parses with no error **and** parses to the same tree, positions and node numbers aside
/// ([`delulu_syntax::fmt::ast_fingerprint`]'s equality, the formatter's own identity law — computed by
/// [`delulu_syntax::fmt::same_tree`] without building either tree as JSON, which cost more than checking the program
/// and broke `verify`'s timing bound on macOS: D-V2-236, second amendment). So every rule the parser has today, and
/// every one it gains, binds an artifact as it binds text — and a tree that would print as one program and run as
/// another is refused, because the printed program is not it.
fn parser_could_have_made(m: &Module) -> Result<(), DirError> {
    let text = delulu_syntax::fmt::print_module(m);
    let (again, diags) = delulu_syntax::parse_file(0, &text);
    if let Some(d) = diags.iter().find(|d| d.is_error()) {
        return Err(DirError::Malformed(format!(
            "printed as text, the tree is not a program the parser accepts — {}: {}",
            d.code, d.message
        )));
    }
    if !delulu_syntax::fmt::same_tree(&again, m) {
        return Err(DirError::Malformed(
            "printed as text and parsed again, the tree is a different tree — not one the parser makes".into(),
        ));
    }
    Ok(())
}

fn shape_of(m: &Module) -> Result<usize, DirError> {
    if !m.recovered.is_empty() {
        return Err(DirError::Malformed(format!(
            "the tree lists {} parser placeholder(s) — a tree the parser finished without an error lists none",
            m.recovered.len()
        )));
    }
    let mut walk = Walk::default();
    match m.serialize(&mut walk) {
        Ok(()) => Ok(walk.ids.len()),
        Err(Fault(why)) => Err(DirError::Malformed(why)),
    }
}

/// The walk's state. It is a `serde::Serializer` that writes nothing: serializing the tree into it visits every
/// value the tree holds, and the two it stops at are told apart by their TYPE's name — `NodeId` and `Ident` — which
/// the derive hands over, so no field of any node is listed here.
#[derive(Default)]
struct Walk {
    ids: std::collections::HashSet<u32>,
    /// The next integer is a `NodeId`'s.
    at_node_id: bool,
    /// The next string is an `Ident`'s name.
    at_ident_name: bool,
}

/// Why the walk stopped.
#[derive(Debug)]
struct Fault(String);

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Fault {}

impl serde::ser::Error for Fault {
    fn custom<T: std::fmt::Display>(msg: T) -> Self {
        Fault(msg.to_string())
    }
}

/// The fields of one struct or struct variant, being visited.
struct Fields<'a> {
    walk: &'a mut Walk,
    of_ident: bool,
}

impl Fields<'_> {
    fn field<T: ?Sized + Serialize>(&mut self, key: &'static str, value: &T) -> Result<(), Fault> {
        self.walk.at_ident_name = self.of_ident && key == "name";
        let visited = value.serialize(&mut *self.walk);
        self.walk.at_ident_name = false;
        visited
    }
}

impl serde::ser::SerializeStruct for Fields<'_> {
    type Ok = ();
    type Error = Fault;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, key: &'static str, value: &T) -> Result<(), Fault> {
        self.field(key, value)
    }
    fn end(self) -> Result<(), Fault> {
        Ok(())
    }
}

impl serde::ser::SerializeStructVariant for Fields<'_> {
    type Ok = ();
    type Error = Fault;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, key: &'static str, value: &T) -> Result<(), Fault> {
        self.field(key, value)
    }
    fn end(self) -> Result<(), Fault> {
        Ok(())
    }
}

impl serde::ser::SerializeSeq for &mut Walk {
    type Ok = ();
    type Error = Fault;
    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Fault> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Fault> {
        Ok(())
    }
}

impl serde::ser::SerializeTuple for &mut Walk {
    type Ok = ();
    type Error = Fault;
    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Fault> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Fault> {
        Ok(())
    }
}

impl serde::ser::SerializeTupleStruct for &mut Walk {
    type Ok = ();
    type Error = Fault;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Fault> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Fault> {
        Ok(())
    }
}

impl serde::ser::SerializeTupleVariant for &mut Walk {
    type Ok = ();
    type Error = Fault;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Fault> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Fault> {
        Ok(())
    }
}

impl serde::ser::SerializeMap for &mut Walk {
    type Ok = ();
    type Error = Fault;
    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Fault> {
        key.serialize(&mut **self)
    }
    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Fault> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Fault> {
        Ok(())
    }
}

impl<'a> serde::Serializer for &'a mut Walk {
    type Ok = ();
    type Error = Fault;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Fields<'a>;
    type SerializeStructVariant = Fields<'a>;

    fn serialize_u32(self, v: u32) -> Result<(), Fault> {
        if std::mem::take(&mut self.at_node_id) && !self.ids.insert(v) {
            return Err(Fault(format!("the id {v} is held by more than one node — the parser gives every node its own")));
        }
        Ok(())
    }

    fn serialize_str(self, v: &str) -> Result<(), Fault> {
        if std::mem::take(&mut self.at_ident_name) && !delulu_syntax::lexer::is_one_word(v) {
            return Err(Fault(format!("{v:?} is not a name: the lexer does not read it as one word")));
        }
        Ok(())
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, name: &'static str, value: &T) -> Result<(), Fault> {
        self.at_node_id = name == "NodeId";
        let visited = value.serialize(&mut *self);
        self.at_node_id = false;
        visited
    }

    fn serialize_struct(self, name: &'static str, _: usize) -> Result<Fields<'a>, Fault> {
        Ok(Fields { walk: self, of_ident: name == "Ident" })
    }

    fn serialize_struct_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Fields<'a>, Fault> {
        Ok(Fields { walk: self, of_ident: false })
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        value: &T,
    ) -> Result<(), Fault> {
        value.serialize(self)
    }

    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<(), Fault> {
        value.serialize(self)
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Self, Fault> {
        Ok(self)
    }
    fn serialize_tuple(self, _: usize) -> Result<Self, Fault> {
        Ok(self)
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self, Fault> {
        Ok(self)
    }
    fn serialize_tuple_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Self, Fault> {
        Ok(self)
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self, Fault> {
        Ok(self)
    }

    // Everything else holds neither an id nor a name.
    fn serialize_bool(self, _: bool) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_i8(self, _: i8) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_i16(self, _: i16) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_i32(self, _: i32) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_i64(self, _: i64) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_u8(self, _: u8) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_u16(self, _: u16) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_u64(self, _: u64) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_f32(self, _: f32) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_f64(self, _: f64) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_char(self, _: char) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_none(self) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_unit(self) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<(), Fault> {
        Ok(())
    }
    fn serialize_unit_variant(self, _: &'static str, _: u32, _: &'static str) -> Result<(), Fault> {
        Ok(())
    }
}

// ===== structural validation (panic-proofing the reconstructed AST) =========================

/// Reject a reconstructed module that violates an AST invariant the checker assumes. Today the one
/// load-bearing invariant is **every `Path` has at least one segment**; a zero-segment path would
/// panic `Path::span`/`Path::segs[0]` deep inside `resolve`/`check`. Walking the tree here keeps the
/// panic surface at zero for arbitrary CBOR input.
fn validate_module(m: &Module) -> Result<(), DirError> {
    check_path(&m.name)?;
    for imp in &m.imports {
        check_path(&imp.path)?;
    }
    for item in &m.items {
        validate_item(item)?;
    }
    Ok(())
}

fn check_path(p: &Path) -> Result<(), DirError> {
    if p.segs.is_empty() {
        return Err(DirError::Malformed("a name path has zero segments".into()));
    }
    Ok(())
}

fn validate_item(item: &Item) -> Result<(), DirError> {
    match item {
        Item::Fn(f) => {
            for p in &f.params {
                validate_type_expr(&p.ty)?;
            }
            if let Some(r) = &f.ret {
                validate_type_expr(r)?;
            }
            if let Some(row) = &f.row {
                validate_row(row)?;
            }
            validate_block(&f.body)
        }
        Item::Type(td) => match &td.kind {
            TypeDeclKind::Record(fields) => {
                for fd in fields {
                    validate_type_expr(&fd.ty)?;
                }
                Ok(())
            }
            TypeDeclKind::Sum(variants) => {
                for v in variants {
                    for t in &v.fields {
                        validate_type_expr(t)?;
                    }
                }
                Ok(())
            }
            TypeDeclKind::Alias(t) => validate_type_expr(t),
        },
        Item::Const(c) => {
            if let Some(t) = &c.ty {
                validate_type_expr(t)?;
            }
            validate_expr(&c.value)
        }
        Item::Foreign(fd) => {
            for f in &fd.fns {
                for p in &f.params {
                    validate_type_expr(&p.ty)?;
                }
                if let Some(r) = &f.ret {
                    validate_type_expr(r)?;
                }
            }
            Ok(())
        }
        Item::Effect(_) => Ok(()),
        // Actors inside plugin code are a post-0.7 RFC (build-order §5): a plugin that spawns
        // concurrent state machines needs its own scheduler story before it can be Verified.
        // Refused at build AND at load (this walk runs on both sides), never silently stripped.
        Item::Actor(a) => Err(DirError::Malformed(format!(
            "plugin code declares actor `{}` — actors in plugins are not supported in v0.7",
            a.name.name
        ))),
        // Tests are compiled out of every artifact (Stage 8, invariant 41): `plugin build`
        // strips them BEFORE lowering, so a DIR carrying one was not built by this compiler —
        // refused at build AND at load (this walk runs on both sides), never silently dropped.
        Item::Test(t) => Err(DirError::Malformed(format!(
            "plugin artifact carries test block \"{}\" — tests are compiled out of artifacts",
            t.name
        ))),
    }
}

fn validate_type_expr(t: &TypeExpr) -> Result<(), DirError> {
    match t {
        TypeExpr::Named { path, args, .. } => {
            check_path(path)?;
            for a in args {
                validate_type_expr(a)?;
            }
            Ok(())
        }
        TypeExpr::Fn { params, ret, row, .. } => {
            for p in params {
                validate_type_expr(p)?;
            }
            if let Some(r) = ret {
                validate_type_expr(r)?;
            }
            if let Some(row) = row {
                validate_row(row)?;
            }
            Ok(())
        }
        // Plugin exports are `val` by construction (spec §7); a written rcap in plugin code is
        // part of the actor feature set, refused with the same v0.7 fence as actor items.
        TypeExpr::Rcap { rcap, .. } => Err(DirError::Malformed(format!(
            "plugin code uses reference capability `{}` — rcaps in plugins are not supported in v0.7",
            rcap.name()
        ))),
    }
}

fn validate_row(r: &RowExpr) -> Result<(), DirError> {
    for e in &r.effects {
        check_path(e)?;
    }
    Ok(())
}

fn validate_block(b: &Block) -> Result<(), DirError> {
    for stmt in &b.stmts {
        match stmt {
            Stmt::Let { ty, value, .. } => {
                if let Some(t) = ty {
                    validate_type_expr(t)?;
                }
                validate_expr(value)?;
            }
            Stmt::Assign { target, value, .. } => {
                validate_lvalue(target)?;
                validate_expr(value)?;
            }
            Stmt::While { cond, body, .. } => {
                validate_expr(cond)?;
                validate_block(body)?;
            }
            Stmt::For { iter, body, .. } => {
                validate_expr(iter)?;
                validate_block(body)?;
            }
            Stmt::Break { .. } | Stmt::Continue { .. } => {}
            Stmt::Return { value, .. } => {
                if let Some(e) = value {
                    validate_expr(e)?;
                }
            }
            Stmt::Expr(e) => validate_expr(e)?,
        }
    }
    Ok(())
}

fn validate_lvalue(lv: &LValue) -> Result<(), DirError> {
    match lv {
        LValue::Var(_) => Ok(()),
        LValue::Field(base, _) => validate_lvalue(base),
        LValue::Index(base, idx) => {
            validate_lvalue(base)?;
            validate_expr(idx)
        }
    }
}

fn validate_expr(e: &Expr) -> Result<(), DirError> {
    match e {
        Expr::Lit { .. } => Ok(()),
        Expr::Var { path, .. } => check_path(path),
        Expr::List { items, .. } => {
            for it in items {
                validate_expr(it)?;
            }
            Ok(())
        }
        Expr::Record { path, fields, .. } => {
            check_path(path)?;
            for (_, fe) in fields {
                validate_expr(fe)?;
            }
            Ok(())
        }
        Expr::Call { callee, args, .. } => {
            validate_expr(callee)?;
            for a in args {
                validate_expr(a)?;
            }
            Ok(())
        }
        Expr::Method { recv, args, .. } => {
            validate_expr(recv)?;
            for a in args {
                validate_expr(a)?;
            }
            Ok(())
        }
        Expr::Field { recv, .. } => validate_expr(recv),
        Expr::Index { recv, index, .. } => {
            validate_expr(recv)?;
            validate_expr(index)
        }
        Expr::Unary { operand, .. } => validate_expr(operand),
        Expr::Binary { lhs, rhs, .. } => {
            validate_expr(lhs)?;
            validate_expr(rhs)
        }
        Expr::If { cond, then_, else_, .. } => {
            validate_expr(cond)?;
            validate_block(then_)?;
            if let Some(e) = else_ {
                validate_expr(e)?;
            }
            Ok(())
        }
        Expr::Match { scrutinee, arms, .. } => {
            validate_expr(scrutinee)?;
            for arm in arms {
                validate_pattern(&arm.pattern)?;
                validate_expr(&arm.body)?;
            }
            Ok(())
        }
        Expr::Lambda { params, ret, row, body, .. } => {
            for p in params {
                validate_type_expr(&p.ty)?;
            }
            if let Some(r) = ret {
                validate_type_expr(r)?;
            }
            if let Some(row) = row {
                validate_row(row)?;
            }
            validate_block(body)
        }
        Expr::Try { inner, .. } => validate_expr(inner),
        Expr::Block(b) => validate_block(b),
        // The same v0.7 fence as actor items: concurrency inside plugin code is a post-0.7 RFC.
        Expr::Spawn { .. } | Expr::Consume { .. } | Expr::Recover { .. } => Err(DirError::Malformed(
            "plugin code uses actor expressions (`spawn`/`consume`/`recover`) — not supported in v0.7".into(),
        )),
    }
}

fn validate_pattern(p: &Pattern) -> Result<(), DirError> {
    match p {
        Pattern::Wildcard(_) | Pattern::Lit(_, _) | Pattern::Bind(_) => Ok(()),
        Pattern::Variant { path, fields, .. } => {
            check_path(path)?;
            for f in fields {
                validate_pattern(f)?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check_source;

    /// A spread of programs that exercise the interesting corners of the typed AST: pure
    /// arithmetic, effect rows, capabilities, secrets, records/sums/match, generics/lambdas with
    /// row polymorphism, and the foreign surface. The DIR round-trip must be lossless for all.
    fn corpus() -> Vec<&'static str> {
        vec![
            "module m\nfn fib(n: Int) -> Int { if n < 2 { n } else { fib(n-1) + fib(n-2) } }\n",
            "module m\nfn greet(out: Cap[Console], n: Str) ! {Write} { out.println(n) }\n",
            "module m\nfn main(root: Root) ! {Write} { let out = root.console()\n out.println(\"hi\") }\n",
            "module m\nfn r(fs: Cap[FsRead]) -> Result[Str, IoErr] ! {Read} { fs.read_text(\"a.txt\") }\n",
            "module m\ntype Point { x: Int, y: Int }\nfn mk() -> Point { Point { x: 1, y: 2 } }\nfn gx(p: Point) -> Int { p.x }\n",
            "module m\ntype Color = Red | Green | Blue\nfn name(c: Color) -> Str { match c { Red => \"r\", Green => \"g\", Blue => \"b\" } }\n",
            "module m\nfn apply[T, U, e](f: fn(T) -> U ! e, x: T) -> U ! e { f(x) }\nfn g() -> Int { apply(fn(x: Int) -> Int { x * 2 }, 21) }\n",
            "module m\nfn f(s: Secret[Str]) -> Secret[Str] { s }\n",
            "module m\nforeign \"c\" lib mathlib { fn cos(x: Float) -> Float }\nfn leaf(m: mathlib) -> Float ! {ForeignCall} { m.cos(1.0) }\n",
            "module m\nfn poly() -> Int { let xs = [1, 2, 3]\n xs[0] }\n",
        ]
    }

    #[test]
    fn round_trip_is_lossless_and_byte_stable_for_the_corpus() {
        for src in corpus() {
            let c = check_source(0, src);
            assert!(!c.has_errors(), "corpus program must check clean: {src}\n{:?}", c.diagnostics);

            let bytes = serialize(&c.module, &c.result);
            let dir = deserialize(&bytes).unwrap_or_else(|e| panic!("decode `{src}`: {}", e.message()));

            // The CheckResult data survives the round-trip exactly.
            let want_facts: BTreeMap<String, FnFacts> = c.result.facts.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            let want_fn_types: BTreeMap<String, Type> = c.result.fn_types.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            let want_node_types: BTreeMap<u32, Type> = c.result.node_types.iter().map(|(k, v)| (k.0, v.clone())).collect();
            let want_node_rows: BTreeMap<u32, Row> = c.result.node_rows.iter().map(|(k, v)| (k.0, v.clone())).collect();
            assert_eq!(dir.facts, want_facts, "facts round-trip: {src}");
            assert_eq!(dir.fn_types, want_fn_types, "fn_types round-trip: {src}");
            assert_eq!(dir.node_types, want_node_types, "node_types round-trip: {src}");
            assert_eq!(dir.node_rows, want_node_rows, "node_rows round-trip: {src}");
            assert_eq!(dir.main_present, c.result.main_present, "main_present round-trip: {src}");
            assert_eq!(dir.main_row, c.result.main_row, "main_row round-trip: {src}");

            // Re-encoding the decoded DIR reproduces the exact bytes: canonical + lossless.
            assert_eq!(dir.encode(), bytes, "DIR is not byte-stable across a round-trip: {src}");
        }
    }

    #[test]
    fn node_tables_cover_every_expression_and_block() {
        // The DIR must carry a type/row for every node — an empty table would be a silent gap.
        let c = check_source(0, "module m\nfn f(n: Int) -> Int { let x = n + 1\n x * 2 }\n");
        assert!(!c.result.node_types.is_empty(), "node_types must be populated");
        assert!(!c.result.node_rows.is_empty(), "node_rows must be populated");
        // Every node with a recorded type also has a recorded row (they are captured together).
        for id in c.result.node_types.keys() {
            assert!(c.result.node_rows.contains_key(id), "node {id:?} has a type but no row");
        }
    }

    #[test]
    fn encoding_is_deterministic_across_independent_checks() {
        // Two independent checks of the same source must produce byte-identical DIR (house rule 8).
        let src = "module m\nfn f(out: Cap[Console]) ! {Write} { out.println(\"x\") }\n";
        let a = check_source(0, src);
        let b = check_source(0, src);
        assert_eq!(serialize(&a.module, &a.result), serialize(&b.module, &b.result));
    }

    #[test]
    fn wrong_dir_version_is_dl1503() {
        let c = check_source(0, "module m\nfn f() -> Int { 1 }\n");
        let mut dir = Dir::from_checked(&c.module, &c.result);
        dir.dir_version = DIR_VERSION + 1;
        let bytes = dir.encode();
        match deserialize(&bytes) {
            Err(e @ DirError::UnsupportedVersion { .. }) => assert_eq!(e.code(), "DL1503"),
            other => panic!("a version bump must be DL1503, got {other:?}"),
        }
    }

    #[test]
    fn wrong_prim_table_version_is_dl1503() {
        let c = check_source(0, "module m\nfn f() -> Int { 1 }\n");
        let mut dir = Dir::from_checked(&c.module, &c.result);
        dir.prim_table_version = PRIM_TABLE_VERSION + 7;
        let bytes = dir.encode();
        match deserialize(&bytes) {
            Err(e @ DirError::PrimTableMismatch { .. }) => assert_eq!(e.code(), "DL1503"),
            other => panic!("a primitive-table bump must be DL1503, got {other:?}"),
        }
    }

    #[test]
    fn malformed_cbor_refuses_cleanly() {
        // Random and truncated bytes must never panic, always refuse.
        assert!(deserialize(b"").is_err());
        assert!(deserialize(b"not cbor at all, just ascii").is_err());
        assert!(deserialize(&[0xff, 0xff, 0xff, 0xff, 0x00, 0x01]).is_err());

        let c = check_source(0, "module m\nfn f() -> Int { 1 }\n");
        let bytes = serialize(&c.module, &c.result);
        for cut in 0..bytes.len() {
            // Every truncation of a valid DIR must refuse cleanly (no panic, no accept).
            let _ = deserialize(&bytes[..cut]);
        }
    }

    #[test]
    fn every_single_byte_flip_refuses_or_reproduces_never_panics() {
        // The hostile-DIR witness for Phase 6a: flipping any one byte of a valid DIR must never
        // panic. It either fails to decode, or decodes to *some* structurally valid DIR — it is
        // Phase 6b (`verify`) that then refutes a decoded-but-dishonest DIR.
        let c = check_source(0, "module m\nfn f(out: Cap[Console]) ! {Write} { out.println(\"x\") }\n");
        let bytes = serialize(&c.module, &c.result);
        // RW 5.6 (V2 P7): exhaustive natively; under Miri every bit of ~32 evenly spaced bytes (the
        // `dir` cargo-fuzz target covers this decoder coverage-guided, under AddressSanitizer).
        let stride = if cfg!(miri) { (bytes.len() / 32).max(1) } else { 1 };
        for i in (0..bytes.len()).step_by(stride) {
            for bit in 0..8u32 {
                let mut t = bytes.clone();
                t[i] ^= 1 << bit;
                // Must return (Ok or Err) without panicking; correctness of Ok cases is 6b's job.
                let _ = deserialize(&t);
            }
        }
    }

    // ===== Phase 6b — DIR re-verification (the Verified guarantee) ===========================

    #[test]
    fn valid_dir_verifies_and_agrees_with_check_source() {
        // The reuse guarantee (playbook trap 3 / criterion 9 in miniature): `verify` reproduces
        // exactly what `check_source` computed, for every corpus program.
        for src in corpus() {
            let c = check_source(0, src);
            assert!(!c.has_errors(), "{src}");
            let bytes = serialize(&c.module, &c.result);
            let verified = verify(&bytes).unwrap_or_else(|e| panic!("verify `{src}`: {}", e.message()));

            let want_facts: BTreeMap<String, FnFacts> = c.result.facts.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            assert_eq!(verified.facts, want_facts, "verify must agree with check_source: {src}");
        }
    }

    // Not under Miri: this test's witness IS the wall clock, which Miri (a hundred times slower, and
    // looking for undefined behaviour) cannot judge — it measured 14.8 s a verify there and spent 49
    // minutes of `miri-slow`'s budget failing (run `36368020490`). The same `verify` runs under Miri in
    // every other test in this module; this bound runs natively on every push (D-V2-45).
    #[test]
    #[cfg_attr(miri, ignore = "a wall-clock bound; Miri examines undefined behaviour, not speed")]
    fn verify_is_comfortably_fast_for_per_load_use() {
        // Build-order deviation 1 condition (b): a rough timing witness that re-verification is fast
        // enough to run at EVERY load. Re-verification is a FULL same-code-path re-check (single-
        // module `resolve` + `check_module`) PLUS a stored-truth comparison — strictly stronger than
        // the §2.3 assert-replay description, and still linear and fast.
        let src = "module p\n\
            fn fib(n: Int) -> Int { if n < 2 { n } else { fib(n-1) + fib(n-2) } }\n\
            fn greet(out: Cap[Console], n: Str) ! {Write} { out.println(n) }\n\
            fn r(fs: Cap[FsRead]) -> Result[Str, IoErr] ! {Read} { fs.read_text(\"a.txt\") }\n\
            pub fn scan(fs: Cap[FsRead], p: Str) -> Result[Str, IoErr] ! {Read} { fs.read_text(p) }\n";
        let c = check_source(0, src);
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        let bytes = serialize(&c.module, &c.result);

        // D-V2-130 (routine run 23): the bound is RELATIVE to a control measured on the same machine in the same
        // window — checking the same source once, the work a verify repeats (resolve and check) plus a parse. The
        // first form asserted an absolute 5 ms, and that measured the RUNNER: `6637d5d`'s push run read 5.7 ms on
        // Ubuntu for a commit that changed only the lockfile, and in the VM it was 2.2 ms quiet and 6.8–7.4 ms with
        // every CPU busy (red 3 of 3) — the D-V2-47 lesson again. A pathological blowup in `verify` moves the ratio
        // on any machine; a busy machine slows both sides alike. Each side is the BEST of several interleaved rounds,
        // so a stall during one round is not read as the code's cost.
        let (rounds, n) = (7u32, 30u32);
        let mut best_verify = std::time::Duration::MAX;
        let mut best_check = std::time::Duration::MAX;
        for _ in 0..rounds {
            let start = std::time::Instant::now();
            for _ in 0..n {
                verify(&bytes).expect("verifies");
            }
            best_verify = best_verify.min(start.elapsed() / n);
            let start = std::time::Instant::now();
            for _ in 0..n {
                assert!(!check_source(0, src).has_errors());
            }
            best_check = best_check.min(start.elapsed() / n);
        }
        let ratio = best_verify.as_secs_f64() / best_check.as_secs_f64().max(1e-9);
        eprintln!(
            "dir::verify per-load ≈ {best_verify:?}, checking the source ≈ {best_check:?}, ratio {ratio:.2} (build-order deviation 1b timing witness)"
        );
        // Measured (routine run 23, debug build): 2.1 quiet and 2.4–2.5 with every CPU busy — a verify deserializes
        // the DIR, re-checks it and compares the projection, about twice one check. Five is more than twice that;
        // a verify that re-did the work several times, or grew with the facts it compares, is far past it.
        assert!(
            ratio < 5.0,
            "verify per-load must cost a small multiple of one check of the same code: {best_verify:?} against {best_check:?} (ratio {ratio:.2})"
        );
        // And an absolute ceiling that no machine excuses: a verify far past this is not per-load usable anywhere.
        assert!(best_verify < std::time::Duration::from_millis(250), "verify per-load: {best_verify:?}");
    }

    #[test]
    fn narrowed_declared_row_is_dl1504_via_the_boundary_rule() {
        // Tamper the code itself: drop the declared row from an effectful function. Re-checking the
        // body then performs Write with no declared effect — the checker's own T-Fn boundary rule
        // (DL0501) refutes it, surfaced as DL1504. This is the re-check catching a narrowed row.
        let c = check_source(0, "module m\nfn f(out: Cap[Console]) ! {Write} { out.println(\"x\") }\n");
        let mut dir = Dir::from_checked(&c.module, &c.result);
        for item in &mut dir.module.items {
            if let Item::Fn(f) = item {
                f.row = None; // now declares purity while the body still writes
            }
        }
        // Even a self-consistent forgery (also zero the stored facts) is caught, because the *body*
        // genuinely performs Write.
        if let Some(facts) = dir.facts.get_mut("f") {
            facts.effects.clear();
            facts.pure = true;
        }
        let bytes = dir.encode();
        match verify(&bytes) {
            Err(e @ DirError::VerifyFailed(_)) => {
                assert_eq!(e.code(), "DL1504");
                assert!(e.requires_human(), "DL1504 is requires_human and never falls back to Contained");
            }
            other => panic!("a narrowed row must be DL1504, got {other:?}"),
        }
    }

    #[test]
    fn forged_narrower_stored_facts_is_dl1504_via_comparison() {
        // Leave the code honest (so re-checking is clean) but forge the *stored* authority to claim
        // purity. The re-check recomputes {Write}; the comparison against the forged {} refutes it.
        let c = check_source(0, "module m\nfn f(out: Cap[Console]) ! {Write} { out.println(\"x\") }\n");
        let mut dir = Dir::from_checked(&c.module, &c.result);
        if let Some(facts) = dir.facts.get_mut("f") {
            facts.effects.clear();
            facts.pure = true;
        }
        let bytes = dir.encode();
        match verify(&bytes) {
            Err(DirError::VerifyFailed(_)) => {}
            other => panic!("forged narrower stored facts must be DL1504, got {other:?}"),
        }
    }

    #[test]
    fn forged_export_type_is_dl1504() {
        // Forge a function's stored static type. Re-checking recomputes the true type; the mismatch
        // is DL1504 — the foundation of the Verified per-function export check.
        let c = check_source(0, "module m\nfn f(n: Int) -> Int { n + 1 }\n");
        let mut dir = Dir::from_checked(&c.module, &c.result);
        if let Some(t) = dir.fn_types.get_mut("f") {
            *t = Type::Fn { params: vec![Type::Str], ret: Box::new(Type::Str), row: Row::pure() };
        }
        let bytes = dir.encode();
        assert!(matches!(verify(&bytes), Err(DirError::VerifyFailed(_))), "forged export type must be DL1504");
    }

    #[test]
    fn no_byte_flip_ever_verifies_with_altered_authority() {
        // The soundness fuzz witness for Phase 6b: over every single-byte, single-bit flip of a
        // valid DIR, `verify` either refuses or accepts — but an accepted flip's authority (facts,
        // types, node rows) is byte-identical to the original. A tamper can never escalate or alter
        // a *verifying* plugin's authority, and running the checker over thousands of mutated
        // modules never panics.
        let c = check_source(
            0,
            "module m\nfn f(out: Cap[Console], n: Str) ! {Write} { out.println(n) }\nfn g(x: Int) -> Int { x + 1 }\n",
        );
        let bytes = serialize(&c.module, &c.result);
        let orig = verify(&bytes).expect("the untampered DIR verifies");
        let (of, oft, ont, onr) = (orig.facts.clone(), orig.fn_types.clone(), orig.node_types.clone(), orig.node_rows.clone());

        // RW 5.6 (V2 P7): natively EVERY bit of every byte; under Miri — where each `verify` is a full
        // re-check, and this was the test in flight when the crate's 240-minute run was cancelled
        // (run 35147900141) — every bit of four evenly spaced bytes.
        let stride = if cfg!(miri) { (bytes.len() / 4).max(1) } else { 1 };
        for i in (0..bytes.len()).step_by(stride) {
            for bit in 0..8u32 {
                let mut t = bytes.clone();
                t[i] ^= 1 << bit;
                if let Ok(v) = verify(&t) {
                    assert_eq!(v.facts, of, "flip @{i}.{bit} verified with altered facts");
                    assert_eq!(v.fn_types, oft, "flip @{i}.{bit} verified with altered fn_types");
                    assert_eq!(v.node_types, ont, "flip @{i}.{bit} verified with altered node_types");
                    assert_eq!(v.node_rows, onr, "flip @{i}.{bit} verified with altered node_rows");
                }
            }
        }
    }

    #[test]
    fn a_malformed_dir_verifies_as_dl1504_never_falls_back() {
        // Truncated/garbage bytes are unverifiable Verified code: DL1504, requires_human, and by
        // invariant 29 there is no Contained fallback path to take.
        for bad in [&b""[..], &b"garbage"[..], &[0x9f, 0x9f, 0x00][..]] {
            match verify(bad) {
                Err(e) => assert_eq!(e.code(), "DL1504", "malformed DIR must verify as DL1504"),
                Ok(_) => panic!("malformed bytes must never verify"),
            }
        }
    }

    // ===== Stage 8, phase 8a: tests are stripped at build, refused at load =============

    #[test]
    fn serialize_strips_test_blocks_and_the_stripped_dir_verifies() {
        // Build-order deviation 6, build side: a plugin source with co-located tests produces
        // an artifact with NO test items, and the re-derived truth verifies cleanly.
        let c = check_source(
            0,
            "module m\npub fn double(n: Int) -> Int { n * 2 }\n\
             test \"doubles\" {\n  assert_eq(double(21), 42)\n}\n",
        );
        assert!(!c.has_errors(), "{:?}", c.diagnostics);
        let bytes = serialize(&c.module, &c.result);
        let dir = verify(&bytes).expect("a test-stripped DIR verifies");
        assert!(!dir.module.items.iter().any(|it| matches!(it, Item::Test(_))), "the artifact must carry no test blocks");
        assert!(dir.facts.contains_key("double"), "the real surface survives the strip");
    }

    #[test]
    fn a_dir_carrying_a_test_block_is_refused_at_load() {
        // Deviation 6, load side (the kitchen rule's couldn't-tell case): this compiler never
        // BUILDS such a DIR, so one that carries a test is hand-crafted/hostile — decode
        // refuses it as malformed, never silently strips it.
        let c = check_source(0, "module m\nfn f(n: Int) -> Int { n }\ntest \"t\" { assert(true) }\n");
        // Bypass serialize()'s strip to craft the artifact this compiler refuses to make.
        let bytes = Dir::from_checked(&c.module, &c.result).encode();
        match Dir::decode(&bytes) {
            Err(DirError::Malformed(msg)) => {
                assert!(msg.contains("test block"), "the refusal names the cause: {msg}")
            }
            other => panic!("a test-carrying DIR must be refused, got {other:?}"),
        }
    }

    // ===== RW 4.93, 4.94: a decoded tree is one the parser could have produced =================
    //
    // Every tree below is built here, in code, from a module the parser made: the test changes one thing the parser
    // guarantees and re-derives the stored tables from the changed tree, so the artifact is self-consistent and the
    // comparison in `verify` has nothing to object to. No artifact file is committed.

    /// Visit every `id` field of a serialized tree, in order — the same key `fmt::ast_fingerprint` strips.
    fn each_id(v: &mut serde_json::Value, n: &mut usize, f: &mut dyn FnMut(usize, &mut serde_json::Value)) {
        match v {
            serde_json::Value::Object(map) => {
                for (k, child) in map.iter_mut() {
                    if k == "id" && child.is_number() {
                        f(*n, child);
                        *n += 1;
                    } else {
                        each_id(child, n, f);
                    }
                }
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(|it| each_id(it, n, f)),
            _ => {}
        }
    }

    /// The module with its `k`th node given the id of its first.
    fn with_one_id_repeated(m: &Module, k: usize) -> Module {
        let mut v = serde_json::to_value(m).unwrap();
        let mut first = None;
        each_id(&mut v, &mut 0, &mut |i, id| {
            if i == 0 {
                first = Some(id.clone());
            } else if i == k {
                *id = first.clone().unwrap();
            }
        });
        serde_json::from_value(v).unwrap()
    }

    fn count_ids(m: &Module) -> usize {
        let mut n = 0;
        each_id(&mut serde_json::to_value(m).unwrap(), &mut n, &mut |_, _| {});
        n
    }

    /// The module with every name spelled `from` spelled `to` instead — declaration and uses alike.
    fn renamed(m: &Module, from: &str, to: &str) -> Module {
        fn walk(v: &mut serde_json::Value, from: &str, to: &str) {
            match v {
                serde_json::Value::Object(map) => {
                    if map.len() == 2 && map.contains_key("span") && map.get("name").and_then(|n| n.as_str()) == Some(from) {
                        map.insert("name".into(), serde_json::Value::String(to.into()));
                    }
                    map.values_mut().for_each(|c| walk(c, from, to));
                }
                serde_json::Value::Array(items) => items.iter_mut().for_each(|c| walk(c, from, to)),
                _ => {}
            }
        }
        let mut v = serde_json::to_value(m).unwrap();
        walk(&mut v, from, to);
        serde_json::from_value(v).unwrap()
    }

    /// The artifact a changed tree makes: its tables re-derived from it, so it is self-consistent.
    fn artifact_of(m: &Module) -> Vec<u8> {
        let (table, _) = crate::resolve::resolve(m);
        let result = crate::check::check_module(m, &table);
        Dir::from_checked(m, &result).encode()
    }

    fn refused_at_decode(bytes: &[u8], what: &str) -> String {
        match Dir::decode(bytes) {
            Err(e @ DirError::Malformed(_)) => {
                assert_eq!(e.code(), "DL1504");
                assert!(e.requires_human(), "{what}: never repaired by a machine, never a fallback to Contained");
                e.message()
            }
            other => panic!("{what}: must be refused where bytes become a tree, got {other:?}"),
        }
    }

    #[test]
    fn a_tree_in_which_two_nodes_share_an_id_is_refused_at_decode() {
        // The parser gives every node its own id, and what follows it keys tables by id: the reference-capability
        // rules, and the loader's per-site tables. Each node of each corpus program is given the first node's id in
        // turn, so every kind of id-bearing node the corpus holds is tried.
        // Under Miri (a hundred times slower, and looking for undefined behaviour, not for coverage) the first program
        // and one node in four: the walk is the same code.
        let (programs, nodes) = if cfg!(miri) { (usize::MAX, 4) } else { (1, 1) };
        let mut tried = 0;
        for src in corpus().into_iter().step_by(programs) {
            let c = check_source(0, src);
            for k in (1..count_ids(&c.module)).step_by(nodes) {
                let m = with_one_id_repeated(&c.module, k);
                let said = refused_at_decode(&artifact_of(&m), &format!("node {k} of `{src}`"));
                assert!(said.contains("more than one node"), "the refusal names the cause: {said}");
                tried += 1;
            }
        }
        assert!(tried > if cfg!(miri) { 2 } else { 50 }, "the corpus gives this test something to try: {tried}");
    }

    #[test]
    fn a_tree_that_lists_parser_placeholders_is_refused_at_decode() {
        // `recovered` lists the placeholders the parser left where it reported an error; the checker types each as
        // unknown and says nothing, "its parse error already said". No module that parsed has any — and for an
        // artifact no parse error ever said.
        let c = check_source(0, "module m\nfn f() -> Int { 1 }\n");
        let mut m = c.module.clone();
        let mut ids = Vec::new();
        each_id(&mut serde_json::to_value(&m).unwrap(), &mut 0, &mut |_, id| ids.push(NodeId(id.as_u64().unwrap() as u32)));
        m.recovered = ids;
        let said = refused_at_decode(&artifact_of(&m), "a non-empty `recovered`");
        assert!(said.contains("placeholder"), "the refusal names the cause: {said}");
    }

    #[test]
    fn a_name_the_lexer_does_not_read_as_one_word_is_refused_at_decode() {
        // RW 4.94. Each of these is refused in source text (DL0101 to DL0108) or cannot be written there at all.
        let c = check_source(0, "module m\nfn fib(n: Int) -> Int { if n < 2 { n } else { fib(n-1) + fib(n-2) } }\n");
        assert!(!c.has_errors());
        let bad = [
            "",
            " ",
            "fi b",
            "fib ",
            "fib\n",
            "1fib",
            "fib.x",
            "fib-x",
            "<error>",
            "<missing>",
            "fïb",
            "f\u{202E}ib", // a bidirectional control: DL0107 in text
            "f\u{200B}ib", // a zero-width space
            "fib\0",
            "\"fib\"",
            "fib//",
        ];
        // Under Miri one name in four (each is a whole check of the module there).
        for name in bad.into_iter().step_by(if cfg!(miri) { 4 } else { 1 }) {
            let m = renamed(&c.module, "fib", name);
            let said = refused_at_decode(&artifact_of(&m), &format!("the name {name:?}"));
            assert!(said.contains("is not a name"), "the refusal names the cause: {said}");
        }
        // The twin: a word the lexer does read is still an artifact that decodes and verifies.
        for name in ["fib2", "_fib", "F", "fib_of_n"] {
            let m = renamed(&c.module, "fib", name);
            verify(&artifact_of(&m)).unwrap_or_else(|e| panic!("the name {name:?} is a word: {}", e.message()));
        }
    }

    /// The first function's body, to change one thing in.
    fn first_body(m: &mut Module) -> &mut Block {
        match m.items.iter_mut().find_map(|it| if let Item::Fn(f) = it { Some(f) } else { None }) {
            Some(f) => &mut f.body,
            None => panic!("the module has a function"),
        }
    }

    fn refused_as_unparseable(m: &Module, what: &str) {
        let said = refused_at_decode(&artifact_of(m), what);
        assert!(said.contains("printed as text"), "{what}: the refusal names the cause: {said}");
    }

    #[test]
    fn a_keyword_standing_where_a_name_is_declared_is_refused_at_decode() {
        // RW 4.94: which word may stand where. Each of these is one word to the lexer, so the name check passes it;
        // as text each is DL0106 or a plain parse error.
        let c = check_source(0, "module m\nfn fib(n: Int) -> Int { if n < 2 { n } else { fib(n-1) + fib(n-2) } }\n");
        // `consume` and `recover` are the pair that needs the parse's own verdict: the parser reports DL1608 and then
        // carries on with the word as the name, so the tree it recovers to is this very tree.
        for word in ["consume", "if", "fn", "recover", "return", "module", "let", "match", "true"]
            .into_iter()
            .step_by(if cfg!(miri) { 3 } else { 1 })
        {
            refused_as_unparseable(&renamed(&c.module, "fib", word), &format!("a function named `{word}`"));
            refused_as_unparseable(&renamed(&c.module, "n", word), &format!("a parameter named `{word}`"));
        }
    }

    #[test]
    fn a_compound_assignment_whose_value_is_not_its_own_sum_is_refused_at_decode() {
        // RW 4.94. The parser writes `x += 2` as `x = x + 2` and marks it `compound: Add`; the formatter and `why`
        // print it from the mark. A tree marked `+=` whose value multiplies runs one thing and shows another.
        let c = check_source(0, "module m\nfn f() -> Int {\n    var x = 1\n    x += 2\n    x\n}\n");
        assert!(!c.has_errors(), "{:?}", c.result.diags);
        verify(&artifact_of(&c.module)).expect("the honest tree verifies");

        let mut lie = c.module.clone();
        let Stmt::Assign { value: Expr::Binary { op, .. }, compound: Some(_), .. } = &mut first_body(&mut lie).stmts[1] else {
            panic!("the second statement is the compound assignment")
        };
        *op = BinOp::Mul;
        refused_as_unparseable(&lie, "`x += 2` that multiplies");

        // … and one whose value reads another variable than the one it assigns.
        let mut lie = c.module.clone();
        let Stmt::Assign { value: Expr::Binary { lhs, rhs, .. }, .. } = &mut first_body(&mut lie).stmts[1] else { panic!() };
        std::mem::swap(lhs, rhs);
        refused_as_unparseable(&lie, "`x += 2` whose value is `2 + x`");
    }

    #[test]
    fn a_literal_no_source_text_spells_is_refused_at_decode() {
        // The parser makes `-1` as a negation of `1`, and has no spelling at all for a Float that is not a number.
        let c = check_source(0, "module m\nfn f() -> Int { 1 }\n");
        let mut m = c.module.clone();
        let Stmt::Expr(Expr::Lit { kind, .. }) = &mut first_body(&mut m).stmts[0] else { panic!("a literal") };
        *kind = LitKind::Int(-1);
        refused_as_unparseable(&m, "an Int literal below zero");

        let c = check_source(0, "module m\nfn f() -> Float { 1.5 }\n");
        assert!(!c.has_errors(), "{:?}", c.result.diags);
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.5] {
            let mut m = c.module.clone();
            let Stmt::Expr(Expr::Lit { kind, .. }) = &mut first_body(&mut m).stmts[0] else { panic!("a literal") };
            *kind = LitKind::Float(v);
            refused_as_unparseable(&m, &format!("the Float literal {v}"));
        }
    }

    #[test]
    fn a_tree_printed_and_parsed_again_is_the_same_tree_for_every_corpus_program() {
        // The twin of the three refusals above: what the parser made, printed with no source text beside it, parses
        // back to itself.
        for src in corpus() {
            let c = check_source(0, src);
            parser_could_have_made(&c.module).unwrap_or_else(|e| panic!("`{src}`: {}", e.message()));
        }
    }

    #[test]
    fn the_walk_at_decode_reaches_every_id_a_second_reading_of_the_tree_finds() {
        // The walk finds an id by its TYPE, wherever it is held. This reads the same trees another way — by the
        // field's name in the tree's JSON form — and the two must count the same nodes: a node kind either reading
        // missed would show as a difference. (The repository's programs are held to the same below.)
        for src in corpus() {
            let c = check_source(0, src);
            assert_eq!(shape_of(&c.module).unwrap(), count_ids(&c.module), "{src}");
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "the witness is the breadth of real programs read from disk; Miri runs the tests above")]
    fn every_program_in_the_repository_that_checks_clean_still_makes_an_artifact_that_verifies() {
        // The control for the refusals above, over every single-file program the repository keeps: none of them may
        // refuse a tree the parser made. (An artifact holds no actor and no written reference capability — those
        // refusals are older, and stay.)
        fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    sources(&p, out);
                } else if p.extension().is_some_and(|x| x == "delulu" || x == "solulu") {
                    out.push(p);
                }
            }
        }
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        for kept in ["tests", "examples", "docs/book", "measurements"] {
            sources(&repo.join(kept), &mut files);
        }
        files.sort();
        let (mut verified, mut older_refusal) = (0, 0);
        for f in &files {
            let Ok(src) = std::fs::read_to_string(f) else { continue };
            let c = check_source(0, &src);
            if c.has_errors() {
                continue;
            }
            match verify(&serialize(&c.module, &c.result)) {
                Ok(dir) => {
                    assert_eq!(shape_of(&dir.module).unwrap(), count_ids(&dir.module), "{}: the two readings", f.display());
                    verified += 1
                }
                Err(DirError::Malformed(said)) if said.contains("not supported in v0.7") => older_refusal += 1,
                Err(e) => {
                    panic!("{}: a program that checks clean made an artifact that is refused: {}", f.display(), e.message())
                }
            }
        }
        assert!(verified >= 60, "the sweep found its programs: {verified} verified, {older_refusal} older refusals");
    }
}
