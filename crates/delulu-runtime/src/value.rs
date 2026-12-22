//! Runtime values, environments, and capability values (spec §7.1).
//!
//! Capabilities are unforgeable at runtime just as in the type system: `CapVal`/`RootVal`/
//! `SecretVal` are constructed only by the broker (`broker.rs`) and by attenuation, never from
//! user data. Secrets never render: `Display`/`Debug` print «secret», and the bytes are
//! best-effort zeroized on drop.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::path::PathBuf;
use std::rc::Rc;

use delulu_check::ResourceKind;
use delulu_diag::Span;
use delulu_syntax::ast::Block;

/// A runtime fault: a defined, non-UB failure that aborts with a DL09xx diagnostic (§7.1).
#[derive(Clone, Debug)]
pub struct Fault {
    pub code: &'static str,
    pub message: String,
    pub span: Option<Span>,
}

impl Fault {
    pub fn new(code: &'static str, message: impl Into<String>) -> Fault {
        Fault { code, message: message.into(), span: None }
    }
    pub fn at(code: &'static str, message: impl Into<String>, span: Span) -> Fault {
        Fault { code, message: message.into(), span: Some(span) }
    }
}

#[derive(Clone)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(Rc<str>),
    Unit,
    List(Rc<RefCell<Vec<Value>>>),
    /// A `Map[K, V]` (P3, ruling D-V2-29), stored as a `BTreeMap` keyed by [`MapKey`].
    ///
    /// A `BTreeMap` rather than a hash map, and that is the whole design: iteration is ascending by
    /// key, so `keys()` and `values()` are in the same order as each other and the same order on
    /// every run, on every platform, under every allocator. The hash-order nondeterminism that makes
    /// other languages' map output untestable simply does not exist here — which matters for a
    /// language whose tests compare printed output and whose plugin DIR must be byte-reproducible.
    Map(Rc<RefCell<std::collections::BTreeMap<MapKey, Value>>>),
    Record {
        name: Rc<str>,
        fields: Rc<RefCell<Vec<(String, Value)>>>,
    },
    /// A sum-type value: builtin (`Ok`/`Err`/`Some`/`None`) or a user variant, by name.
    ///
    /// The payload is [`VariantFields`] rather than a bare `Rc<Vec<Value>>` for one reason, and it is
    /// a safety reason: this is the **only** unbounded nesting vector in the value representation, so
    /// it is where the iterative teardown lives (campaign finding INTERP-DROP-1).
    Variant {
        name: Rc<str>,
        fields: VariantFields,
    },
    Closure(Rc<Closure>),
    Cap(Rc<CapVal>),
    Secret(Rc<SecretVal>),
    Root(Rc<RootVal>),
    /// A bound foreign-library handle, minted only by `root.foreign(load)` (Stage 4, spec §4). Opaque
    /// (R-5): it never stringifies or compares — the checker's `Type::Foreign` is opaque.
    Foreign(Rc<crate::foreign::ForeignHandle>),
    /// An opaque C pointer (`ForeignPtr`, spec §4.2), stored as an integer address so no raw pointer
    /// leaks into general evaluation. Opaque (R-5): never stringified or compared.
    ForeignPtr(usize),
    /// An opaque embedded-Python object (`PyObj`, Stage 4 phase 4f, spec §5), minted only by the
    /// `std.py` surface. Present only with the `python` feature. Opaque (R-5): the checker's
    /// `Type::PyObj` rejects `str`/`==`/serialize, so a well-typed program never displays or compares
    /// one. The GIL/ownership discipline lives in `python.rs`.
    #[cfg(feature = "python")]
    PyObj(crate::python::PyObjVal),
    /// An actor reference (Stage 7) — `tag`: opaque identity, sendable, no synchronous
    /// access (the checker enforces all three). Carries the process-wide address; the id is
    /// never reused, so a reference to a dead/unloaded actor stays dead forever.
    ActorRef {
        id: crate::actors::ActorId,
        actor: Rc<str>,
    },
    /// P2: a loaded plugin, minted only by `load(host, path, grant)` (Stage 6, spec §3.1). Opaque
    /// (R-5) exactly as `Foreign` is — the checker's `Type::Plugin` refuses `str`, `==` and
    /// serialization, so a well-typed program never displays or compares one.
    Plugin(Rc<crate::plugin::LoadedHandle>),
    /// P2: one export of a loaded plugin, as a callable. Minted only by `p.get(name)`, and opaque for
    /// the same reason: it is a function value over code that arrived after compile time.
    PluginFn(Rc<crate::plugin::PluginFn>),
}

/// A `Map` key: `Str`, `Int` or `Bool`, and nothing else (ruling D-V2-29 decision 4).
///
/// A closed enum rather than an `Ord` impl on [`Value`], for the same reason `List.sort` uses its own
/// key type: deriving `Ord` on `Value` would define an order for every variant at once — including
/// `Float`, whose NaN breaks the total-order law a `BTreeMap` depends on, and including the opaque
/// handles, whose identity must never be comparable. The checker refuses every other key type at the
/// call site that supplies it, so [`MapKey::of`] returning `None` is a checker bug and says so.
///
/// `Bool` sorts false-before-true. The variant ORDER here is the key order: booleans, then integers,
/// then strings. It is arbitrary but fixed, and a map has one key type anyway, so the cross-type
/// ordering is unobservable from a well-typed program.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MapKey {
    Bool(bool),
    Int(i64),
    Str(String),
}

impl MapKey {
    /// The key a value denotes, or `None` when it cannot be one.
    pub fn of(v: &Value) -> Option<MapKey> {
        match v {
            Value::Bool(b) => Some(MapKey::Bool(*b)),
            Value::Int(i) => Some(MapKey::Int(*i)),
            Value::Str(s) => Some(MapKey::Str(s.to_string())),
            _ => None,
        }
    }

    /// The key back as a value, for `keys()`.
    pub fn to_value(&self) -> Value {
        match self {
            MapKey::Bool(b) => Value::Bool(*b),
            MapKey::Int(i) => Value::Int(*i),
            MapKey::Str(s) => Value::str(s.clone()),
        }
    }
}

/// The payload of a [`Value::Variant`] — an `Rc<Vec<Value>>` that tears itself down **iteratively**.
///
/// # Campaign finding INTERP-DROP-1
///
/// `main.rs` states `ref.rule.runtime.faults-are-diagnostics`: *a runtime fault must be a diagnostic
/// (`DL0905`), never a host crash*. The 512 MiB `delulu-main` stack exists precisely so the
/// interpreter's `MAX_DEPTH` is the limit that fires. But `MAX_DEPTH` bounds **call** depth, and
/// nothing bounded **data** depth: the derived `Drop` for a nested value recurses once per level, so
/// a 5,000,000-deep `type Chain = Nil | Link(Chain)` aborted the host — on Windows with
/// `0xC00000FD STATUS_STACK_OVERFLOW`, on Linux with `exit 134, fatal runtime error: stack overflow`
/// — *after* the program had printed its output and finished. The crash was in the runtime's own
/// teardown, and a bigger stack only moves the threshold.
///
/// **Why the destructor lives here and not on `Value`.** The recursion runs
/// `Value → Rc<Vec<Value>> → Vec<Value> → Value`, so the payload is the right place to break it.
/// Putting `impl Drop` on `Value` itself would forbid moving out of a `Value` anywhere in the crate
/// (`E0509`, measured: 9 sites in this crate alone before its dependents are reached) — for no gain,
/// since the cycle can be cut at either link.
///
/// **Why `Variant` is the only place this is needed.** Unbounded nesting requires a *recursive type*,
/// and a recursive type requires a sum: a directly recursive record is uninhabited (you would need a
/// value to build the first one), and `List[List[…]]` is a static type whose depth is bounded by the
/// source text. Every unbounded chain therefore passes through a `Variant` — including one that nests
/// through `Option`. The walker below still descends into `List` and `Record` children, so a mixed
/// structure is dismantled whole once the first `Variant` triggers it.
#[derive(Clone)]
pub struct VariantFields(Rc<Vec<Value>>);

impl VariantFields {
    pub fn new(fields: Vec<Value>) -> Self {
        VariantFields(Rc::new(fields))
    }

    /// Identity of the shared payload, for cycle detection (`cycles.rs`). Not the values' identity —
    /// the allocation's.
    pub fn ptr_id(&self) -> usize {
        Rc::as_ptr(&self.0) as *const () as usize
    }
}

/// Reading a variant's fields is what almost every call site does, so they keep working unchanged.
impl std::ops::Deref for VariantFields {
    type Target = Vec<Value>;
    fn deref(&self) -> &Vec<Value> {
        &self.0
    }
}

impl Drop for VariantFields {
    fn drop(&mut self) {
        // Only the LAST owner dismantles; a shared payload is still reachable, so this is just a
        // refcount decrement and the work belongs to whoever holds the final reference.
        let Some(owned) = Rc::get_mut(&mut self.0) else { return };
        // Depth becomes breadth: children are moved onto an explicit worklist instead of being
        // dropped in place, so teardown costs heap, which is bounded by the structure that already
        // fit in memory — never native stack, which is not.
        let mut work: Vec<Value> = std::mem::take(owned);
        while let Some(v) = work.pop() {
            match v {
                Value::Variant { fields, .. } => {
                    let mut fields = fields;
                    if let Some(inner) = Rc::get_mut(&mut fields.0) {
                        work.append(&mut std::mem::take(inner));
                    }
                    // `fields` drops here holding an EMPTY vec (or a still-shared Rc), so this
                    // recursion is one level deep and stops.
                }
                Value::List(rc) => {
                    let mut rc = rc;
                    if let Some(cell) = Rc::get_mut(&mut rc) {
                        work.append(&mut std::mem::take(cell.get_mut()));
                    }
                }
                Value::Record { fields, .. } => {
                    let mut rc = fields;
                    if let Some(cell) = Rc::get_mut(&mut rc) {
                        work.extend(std::mem::take(cell.get_mut()).into_iter().map(|(_, v)| v));
                    }
                }
                // A `Map` owns its values, so it joins the iterative walk for the same reason a
                // `List` does — INTERP-DROP-1 was a stack overflow in `Drop`, and a map of maps is
                // the same shape as a list of lists.
                Value::Map(m) => {
                    let mut rc = m;
                    if let Some(cell) = Rc::get_mut(&mut rc) {
                        work.extend(std::mem::take(cell.get_mut()).into_values());
                    }
                }
                // Every other variant owns no `Value` children, so dropping it is O(1).
                _ => {}
            }
        }
    }
}

/// A variant's name. The prelude's four are made once per thread and shared (A14: every `xs.get(i)` allocated
/// `"Some"`).
fn variant_name(name: &str) -> Rc<str> {
    thread_local! {
        static PRELUDE: [Rc<str>; 4] = ["Some", "None", "Ok", "Err"].map(Rc::from);
    }
    let at = match name {
        "Some" => 0,
        "None" => 1,
        "Ok" => 2,
        "Err" => 3,
        _ => return Rc::from(name),
    };
    // A value made while the thread is being torn down gets a name of its own.
    PRELUDE.try_with(|p| Rc::clone(&p[at])).unwrap_or_else(|_| Rc::from(name))
}

impl Value {
    pub fn str(s: impl Into<String>) -> Value {
        Value::Str(Rc::from(s.into().as_str()))
    }
    pub fn variant(name: &str, fields: Vec<Value>) -> Value {
        Value::Variant { name: variant_name(name), fields: VariantFields::new(fields) }
    }
    pub fn ok(v: Value) -> Value {
        Value::variant("Ok", vec![v])
    }
    pub fn err(v: Value) -> Value {
        Value::variant("Err", vec![v])
    }

    /// Human display (used by `println`, `str`, and the REPL). Opaque values never reveal.
    ///
    /// A value can hold itself through a mutable cell — `n.next = Some(n)` — so the walk keeps the cells it is inside, and
    /// a cell met again inside itself renders as its own shape around `...`: `Node { ... }`, `[...]`, `{...}`, as Python
    /// renders a list that holds itself. Without that, `str` of such a value recursed until the stack overflowed and the
    /// process died (DISPLAY-CYCLE-1).
    pub fn display(&self) -> String {
        // DISPLAY-DEPTH-1: depth becomes breadth, as in `VariantFields`'s `Drop`. Rendered by recursion, a value nested
        // past the native stack — a linked list of 300,000 records built in a loop — overflowed it and killed the
        // process. The text is built from an explicit worklist instead, which costs heap, bounded by the value that
        // already fit in memory.
        let mut out = String::new();
        let mut inside: BTreeSet<usize> = BTreeSet::new();
        let mut work: Vec<Shown> = vec![Shown::Value(self.clone())];
        while let Some(step) = work.pop() {
            match step {
                Shown::Text(s) => out.push_str(s),
                Shown::Owned(s) => out.push_str(&s),
                Shown::Leave(addr) => {
                    inside.remove(&addr);
                }
                Shown::Value(v) => v.display_step(&mut out, &mut inside, &mut work),
            }
        }
        out
    }

    /// One value of `display`: a scalar's text, written; a compound's opening, written, and its parts, its closing and
    /// its leaving onto `work`, the last first. `inside` holds the cells being rendered (each a `List`, `Map` or `Record`
    /// cell's address), so one met again inside itself renders as its own shape around `...`.
    fn display_step(&self, out: &mut String, inside: &mut BTreeSet<usize>, work: &mut Vec<Shown>) {
        match self {
            Value::Int(i) => out.push_str(&i.to_string()),
            // RW 2.37: the formatter's text of a Float literal — the same digits as before from 1e-4 up to 1e16, and an
            // exponent outside it, where every digit was printed (`str(1.0e300)` was 301 of them, `str(100.0.exp())` 44).
            Value::Float(x) => out.push_str(&delulu_syntax::num::float_text(*x)),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Str(s) => out.push_str(s),
            Value::Unit => out.push_str("()"),
            // Ascending by key, which is the same order `keys()` and `values()` give — so what a
            // test compares and what a program iterates cannot disagree.
            Value::Map(m) => {
                if !inside.insert(cell_addr(m)) {
                    return out.push_str("{...}");
                }
                out.push('{');
                work.push(Shown::Leave(cell_addr(m)));
                work.push(Shown::Text("}"));
                push_parts(work, m.borrow().iter().map(|(k, v)| (Some(format!("{}: ", k.to_value().display())), v.clone())));
            }
            Value::List(items) => {
                if !inside.insert(cell_addr(items)) {
                    return out.push_str("[...]");
                }
                out.push('[');
                work.push(Shown::Leave(cell_addr(items)));
                work.push(Shown::Text("]"));
                push_parts(work, items.borrow().iter().map(|v| (None, v.clone())));
            }
            Value::Record { name, fields } => {
                if !inside.insert(cell_addr(fields)) {
                    return out.push_str(&format!("{name} {{ ... }}"));
                }
                out.push_str(&format!("{name} {{ "));
                work.push(Shown::Leave(cell_addr(fields)));
                work.push(Shown::Text(" }"));
                push_parts(work, fields.borrow().iter().map(|(n, v)| (Some(format!("{n}: ")), v.clone())));
            }
            Value::Variant { name, fields } => {
                out.push_str(name);
                if !fields.is_empty() {
                    out.push('(');
                    work.push(Shown::Text(")"));
                    push_parts(work, fields.iter().map(|v| (None, v.clone())));
                }
            }
            Value::Closure(_) => out.push_str("<fn>"),
            Value::Cap(c) => out.push_str(&format!("<cap {}>", c.kind.name())),
            Value::Secret(_) => out.push_str("«secret»"),
            Value::Root(_) => out.push_str("<root>"),
            // Opaque (R-5): the checker rejects `str`/`==`/serialize on these, so a well-typed
            // program never displays one; the runtime still refuses to reveal anything useful.
            Value::Foreign(h) => out.push_str(&format!("<foreign lib {}>", h.name)),
            Value::ForeignPtr(_) => out.push_str("<foreign ptr>"),
            #[cfg(feature = "python")]
            Value::PyObj(_) => out.push_str("<py obj>"),
            // Opaque (tag): identity never renders — the checker rejects `str`/`==` anyway.
            Value::ActorRef { actor, .. } => out.push_str(&format!("<actor {actor}>")),
            // Opaque (R-5), like `Foreign` above: a plugin is code that arrived after compile time,
            // and neither its identity nor its exports reveal anything through `str`.
            Value::Plugin(p) => out.push_str(&format!("<plugin {}>", p.name)),
            Value::PluginFn(f) => out.push_str(&format!("<plugin fn {}>", f.reference.export)),
        }
    }

    /// Structural equality for the value types `==` accepts (opaque types are rejected by the
    /// checker with DL0605, so they never reach here in a well-typed program).
    ///
    /// Deliberately **not** `PartialEq`. This is DeluluLang's `==`, not Rust's: it is partial by
    /// design — the checker refuses the cases it does not handle — and implementing `PartialEq`
    /// would advertise a total, reflexive, symmetric relation that this is not obliged to be
    /// (`Float` alone breaks reflexivity on NaN). Clippy's warning is that the name can be confused
    /// for the trait method; the answer is that the confusion runs the other way, and a trait impl
    /// would let Rust code call it in contexts the language's own rules never sanctioned.
    ///
    /// The pairs of cells already being compared are kept: a pair met again is taken as equal, since the two values then
    /// differ only if something else they hold does, and the walk of two values that hold themselves ends. A cell is never
    /// equal to itself just for being itself — `[nan] == [nan]` is `false`, as `nan == nan` is. The pairs still to compare
    /// wait on an explicit worklist, as `display`'s parts do (DISPLAY-DEPTH-1): the answer is the same in any order, since
    /// every reachable pair is compared once and any one that differs makes the whole differ.
    #[allow(clippy::should_implement_trait)]
    pub fn eq(&self, other: &Value) -> bool {
        // A14: two scalars are compared without the walk below, whose vector was an allocation for every `i % 2 == 0`.
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => return a == b,
            (Value::Float(a), Value::Float(b)) => return a == b,
            (Value::Bool(a), Value::Bool(b)) => return a == b,
            (Value::Str(a), Value::Str(b)) => return a == b,
            (Value::Unit, Value::Unit) => return true,
            _ => {}
        }
        let mut assumed: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut work: Vec<(Value, Value)> = vec![(self.clone(), other.clone())];
        while let Some((a, b)) = work.pop() {
            let same = match (&a, &b) {
                (Value::Int(a), Value::Int(b)) => a == b,
                (Value::Float(a), Value::Float(b)) => a == b,
                (Value::Bool(a), Value::Bool(b)) => a == b,
                (Value::Str(a), Value::Str(b)) => a == b,
                (Value::Unit, Value::Unit) => true,
                (Value::Variant { name: n1, fields: f1 }, Value::Variant { name: n2, fields: f2 }) => {
                    let same = n1 == n2 && f1.len() == f2.len();
                    if same {
                        work.extend(f1.iter().cloned().zip(f2.iter().cloned()));
                    }
                    same
                }
                (Value::List(a), Value::List(b)) => {
                    if !assumed.insert((cell_addr(a), cell_addr(b))) {
                        continue;
                    }
                    let (a, b) = (a.borrow(), b.borrow());
                    let same = a.len() == b.len();
                    if same {
                        work.extend(a.iter().cloned().zip(b.iter().cloned()));
                    }
                    same
                }
                // A record equals one of the same type whose fields are equal, field by field; a map, one with the same keys
                // holding equal values (both walk ascending by key, so the walks pair each key with itself). EQ-RECORD-1:
                // neither had an arm, so `p == p` was `false` and `p != p` `true` — for a record or a map whose contents the
                // checker admits to `==` — and `List.contains` and `assert_eq` answered the same wrong way.
                (Value::Record { name: n1, fields: f1 }, Value::Record { name: n2, fields: f2 }) => {
                    if !assumed.insert((cell_addr(f1), cell_addr(f2))) {
                        continue;
                    }
                    let (a, b) = (f1.borrow(), f2.borrow());
                    let same = n1 == n2 && a.len() == b.len() && a.iter().zip(b.iter()).all(|((k1, _), (k2, _))| k1 == k2);
                    if same {
                        work.extend(a.iter().map(|(_, x)| x.clone()).zip(b.iter().map(|(_, y)| y.clone())));
                    }
                    same
                }
                (Value::Map(a), Value::Map(b)) => {
                    if !assumed.insert((cell_addr(a), cell_addr(b))) {
                        continue;
                    }
                    let (a, b) = (a.borrow(), b.borrow());
                    let same = a.len() == b.len() && a.keys().zip(b.keys()).all(|(k1, k2)| k1 == k2);
                    if same {
                        work.extend(a.values().cloned().zip(b.values().cloned()));
                    }
                    same
                }
                _ => false,
            };
            if !same {
                return false;
            }
        }
        true
    }
}

/// A step of `Value::display`: text to write, a value to render, or a cell whose rendering has ended.
enum Shown {
    Text(&'static str),
    Owned(String),
    Value(Value),
    Leave(usize),
}

/// Put `parts` on `work` so they render in order with `, ` between them — each its label (`name: `), then its value.
fn push_parts(work: &mut Vec<Shown>, parts: impl DoubleEndedIterator<Item = (Option<String>, Value)> + ExactSizeIterator) {
    for (i, (label, v)) in parts.enumerate().rev() {
        work.push(Shown::Value(v));
        if let Some(label) = label {
            work.push(Shown::Owned(label));
        }
        if i > 0 {
            work.push(Shown::Text(", "));
        }
    }
}

/// A mutable cell's address — what tells one `List`, `Map` or `Record` cell from another while a value is walked.
fn cell_addr<T>(cell: &Rc<RefCell<T>>) -> usize {
    Rc::as_ptr(cell) as *const () as usize
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Secret(_) => f.write_str("«secret»"),
            other => f.write_str(&other.display()),
        }
    }
}

/// A user or lambda closure: parameter names, the AST body, and the captured environment.
pub struct Closure {
    pub params: Vec<String>,
    pub body: Block,
    pub env: Env,
    /// The module whose names the body resolves (CLOSURE-SCOPE-1, RW 4.55): set by the interpreter that
    /// builds the closure. `None` (a closure rebuilt from an actor message, or the cycle collector's
    /// probe) resolves in whichever interpreter calls it — an actor's worker runs the program's own module.
    pub home: Option<std::rc::Rc<crate::interp::Home>>,
}

/// A compute device's envelope (Stage 10 Track F, spec §7.1): the SCOPE of a `Cap[Compute]`.
///
/// Vendor neutrality (invariant 49) is why `class`, `adapter` and `formats` are plain data the
/// interface carries rather than switches anything inspects: **no adapter may have semantics the
/// interface cannot express.** The day one vendor needs a privileged hook is the day the authority
/// model has a second class of citizen. Nothing in the dispatch path branches on `adapter`.
#[derive(Clone, Debug)]
pub struct ComputeEnvelope {
    pub device: String,
    /// Descriptive taxonomy (`cpu`, `gpu`, `tpu`) — recorded and displayed, never a decision input.
    pub class: String,
    /// Which adapter backs this device. `cpu-reference` is the only one in-tree.
    pub adapter: String,
    /// The buffer ceiling, in bytes. A dispatch whose buffer exceeds it is refused (DL1907).
    pub memory_bytes: u64,
    /// Kernel wall-clock budget, milliseconds, inclusive: a kernel that overruns is refused.
    pub kernel_ms: (f64, f64),
    /// How many dispatches may be in flight. Carried and enforced as a per-run counter.
    pub queue_depth: u32,
    /// Power envelope, watts. Carried; the reference adapter draws no measurable power and
    /// **does not pretend to enforce it** — see `ComputeBroker::dispatch`.
    pub power_w: (f64, f64),
    /// The kernel artifact formats this device accepts (`ptx-8`, `spirv-1.6`, `refkernel-1`).
    pub formats: Vec<String>,
    /// Kernel names this grant carries, each with the PATH of its artifact. A dispatch naming
    /// anything else is `UnknownKernel` — kernels are DATA, enumerated at grant time (§7.1).
    /// The path is grant data, exactly like `foreign.c=LIB:PATH`: the manifest says which kernels
    /// a package may reach for, the human says which bytes those names resolve to.
    pub kernels: Vec<(String, String)>,
    /// Whether the adapter attested independent below-adapter envelope enforcement, and — if not —
    /// whether a human explicitly waived that requirement. See DL1911.
    pub attested: bool,
    pub waived: bool,
}

impl ComputeEnvelope {
    /// Parse the grant form
    /// `DEVICE:memory_bytes=N,kernel_ms=lo..hi,queue_depth=N,power_w=lo..hi,adapter=A,
    ///  format=F[,format=F2],kernel=NAME:PATH[,kernel=N2:P2][,class=C][,waive-attestation]`.
    ///
    /// Fail-closed, and every bounding term is MANDATORY and refused **by name** when absent. The
    /// rule is 10f's, applied to silicon: a resource the grant forgot to bound is a resource
    /// nothing bounds, and defaulting one would be the runtime quietly making a decision that
    /// belongs to whoever is paying for the hardware.
    ///
    /// `class` is the one optional term, because it is the one term nothing branches on — it is
    /// display-only taxonomy (invariant 49). Defaulting a *descriptive* field is fine; defaulting
    /// a *bounding* field is the sin.
    ///
    /// Note what cannot be written here at all: an attestation. A grant may `waive-attestation`,
    /// never claim one — see `compute::check_grant`.
    pub fn parse(spec: &str) -> Result<ComputeEnvelope, String> {
        let (device, rest) = spec.split_once(':').ok_or("missing `:` (use DEVICE:memory_bytes=N,...)")?;
        let device = device.trim();
        if device.is_empty() {
            return Err("empty device name".into());
        }
        let (mut memory_bytes, mut queue_depth) = (None, None);
        let (mut kernel_ms, mut power_w) = (None, None);
        let (mut adapter, mut class) = (None, None);
        let (mut formats, mut kernels) = (Vec::new(), Vec::new());
        let mut waived = false;

        let range = |k: &str, v: &str| -> Result<(f64, f64), String> {
            let (lo, hi) = v.split_once("..").ok_or_else(|| format!("bad `{k}` range `{v}` (use lo..hi)"))?;
            let lo: f64 = lo.trim().parse().map_err(|_| format!("bad `{k}` bound `{lo}`"))?;
            let hi: f64 = hi.trim().parse().map_err(|_| format!("bad `{k}` bound `{hi}`"))?;
            // Same refusal, same reason as `ActuatorEnvelope::parse` (C41), and here the term's own
            // mandatory-ness made the gap sharper: `kernel_ms` is required because "a kernel with no
            // time budget can occupy the device forever", and `kernel_ms=0..inf` satisfied the
            // requirement while being exactly the unbounded budget the requirement exists to prevent.
            if !lo.is_finite() || !hi.is_finite() {
                return Err(format!(
                    "non-finite bound in `{k}={v}` — an envelope must be a real interval, and an \
                     infinite one bounds nothing while looking like a bound"
                ));
            }
            if lo > hi {
                return Err(format!("inverted range `{k}={lo}..{hi}`"));
            }
            Ok((lo, hi))
        };

        // A term stated twice is refused, as an actuator's is: this parser kept the last of the two.
        let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for part in rest.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            // The one valueless term. Spelled as a word rather than `waive=true` so it reads like
            // what it is in a shell history someone audits later.
            if part == "waive-attestation" {
                waived = true;
                continue;
            }
            let (k, v) = part.split_once('=').ok_or_else(|| format!("bad compute grant part `{part}`"))?;
            let (k, v) = (k.trim(), v.trim());
            // `kernel` is the one term that is a list, stated once a kernel.
            if k != "kernel" && !seen.insert(k.to_string()) {
                return Err(format!("`{k}` appears twice in this grant — a term stated twice is an ambiguity; state `{k}` once"));
            }
            match k {
                "memory_bytes" => {
                    let n: u64 = v.parse().map_err(|_| format!("bad memory_bytes `{v}`"))?;
                    if n == 0 {
                        return Err("memory_bytes=0 would refuse every dispatch, including the empty one".into());
                    }
                    memory_bytes = Some(n);
                }
                "queue_depth" => {
                    let n: u32 = v.parse().map_err(|_| format!("bad queue_depth `{v}`"))?;
                    if n == 0 {
                        return Err("queue_depth=0 would refuse every dispatch".into());
                    }
                    queue_depth = Some(n);
                }
                "kernel_ms" => kernel_ms = Some(range("kernel_ms", v)?),
                "power_w" => power_w = Some(range("power_w", v)?),
                "adapter" => adapter = Some(v.to_string()),
                "class" => class = Some(v.to_string()),
                "format" => formats.push(v.to_string()),
                "kernel" => {
                    // `NAME:PATH` — the provenance half of "kernels are data", and deliberately the
                    // same shape as `foreign.c=LIB:PATH`. Split at the FIRST `:` so a Windows path
                    // (`C:\k\reduce.refkernel`) survives intact on the right.
                    let (name, path) = v
                        .split_once(':')
                        .ok_or_else(|| format!("bad kernel `{v}` — use kernel=NAME:PATH naming the artifact file"))?;
                    let (name, path) = (name.trim(), path.trim());
                    if name.is_empty() || path.is_empty() {
                        return Err(format!("bad kernel `{v}` — both the name and the artifact path must be present"));
                    }
                    kernels.push((name.to_string(), path.to_string()));
                }
                _ => return Err(format!("unknown compute grant term `{k}`")),
            }
        }

        // Each refusal names the term the operator left out. An operator who forgot one should be
        // told which, not handed a syntax summary to diff by eye (10f's rule, D11a).
        let memory_bytes =
            memory_bytes.ok_or("no `memory_bytes` — a device with no memory ceiling is a device with no ceiling")?;
        let kernel_ms = kernel_ms.ok_or("no `kernel_ms=lo..hi` — a kernel with no time budget can occupy the device forever")?;
        let queue_depth = queue_depth.ok_or("no `queue_depth` — unbounded in-flight work is unbounded resource use")?;
        let power_w = power_w.ok_or(
            "no `power_w=lo..hi` — power is a real envelope dimension even where this build \
             cannot measure it (see the honesty note on enforcement)",
        )?;
        let adapter = adapter.ok_or(
            "no `adapter=` — which adapter backs this device is not something the runtime may pick \
             for you",
        )?;
        if formats.is_empty() {
            return Err("no `format=` — a device that accepts any kernel format accepts kernels nobody \
                 vetted"
                .into());
        }
        if kernels.is_empty() {
            return Err("no `kernel=NAME:PATH` — a compute grant enumerates the kernels it carries, each \
                 pointing at the artifact file it resolves to; a grant that named none would \
                 either dispatch nothing or dispatch anything, and the second is how a kernel \
                 nobody signed gets to run"
                .into());
        }
        Ok(ComputeEnvelope {
            device: device.to_string(),
            class: class.unwrap_or_else(|| "unspecified".to_string()),
            adapter,
            memory_bytes,
            kernel_ms,
            queue_depth,
            power_w,
            formats,
            kernels,
            // Set by the pre-flight from the ADAPTER's own declaration, never from this string.
            attested: false,
            waived,
        })
    }
}

/// An actuator's envelope (Stage 10 Track D, spec §5.1): the SCOPE of a `Cap[Actuator]`,
/// constructed by the human at grant time and enforced on every command. Dimensions are named
/// data, not hardcoded fields — vendor-neutral by construction (invariant 49): a joint bounds
/// `torque_nm`/`angle_deg`, a battery bounds `charge_a`/`soc_pct`, and the mechanism is one.
#[derive(Clone, Debug)]
pub struct ActuatorEnvelope {
    pub device: String,
    /// `(dimension, lo, hi)` — inclusive bounds. A command field naming a dimension not listed
    /// here is REFUSED (fail-closed): the envelope cannot vouch for what it never bounded.
    pub dims: Vec<(String, f64, f64)>,
    pub rate_hz: Option<u32>,
    /// Stage 10 (10f, spec §5.2): the dead-man terms. All three are MANDATORY — a device grant
    /// that does not say how fast the holder must prove it is alive, when the loan ends, and what
    /// the machine does when either fails is not a grant this runtime will issue (build-order
    /// D11a). Defaulting them would be the runtime making an operator's safety decision quietly.
    pub heartbeat_ms: u64,
    pub ttl_ms: u64,
    pub fail_state: crate::device::FailState,
}

impl ActuatorEnvelope {
    /// Parse the grant form
    /// `DEVICE:dim=lo..hi[,dim=lo..hi...][,rate_hz=N],heartbeat_ms=N,ttl_ms=N,fail=STATE`.
    /// Fail-closed: any part that does not parse is an error, never a silently-unbounded
    /// dimension and never a defaulted dead-man.
    pub fn parse(spec: &str) -> Result<ActuatorEnvelope, String> {
        let (device, rest) = spec.split_once(':').ok_or("missing `:` (use DEVICE:dim=lo..hi,...)")?;
        let device = device.trim();
        if device.is_empty() {
            return Err("empty device name".into());
        }
        let mut dims = Vec::new();
        let mut rate_hz = None;
        let mut heartbeat_ms = None;
        let mut ttl_ms = None;
        let mut fail_state = None;
        // Every term seen so far. A repeated term is refused rather than resolved — the broker's
        // `device_scope::parse` states the full reasoning, and the two must agree because a grant and
        // the capability value minted from it are the same envelope read twice (C40). This side kept
        // the FIRST occurrence (`dims` is a `Vec` and `envelope_check` stops at the first match) while
        // the broker kept the LAST, so appending a tighter bound tightened the record and not the
        // machine.
        let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for part in rest.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let (k, v) = part.split_once('=').ok_or_else(|| format!("bad envelope part `{part}`"))?;
            let (k, v) = (k.trim(), v.trim());
            if seen.contains(k) {
                return Err(format!(
                    "`{k}` appears twice in this envelope — a term stated twice is an ambiguity, and \
                     an ambiguity about a physical bound is refused rather than resolved (state \
                     `{k}` once)"
                ));
            }
            seen.insert(k.to_string());
            match k {
                "rate_hz" => {
                    let n = v.parse::<u32>().map_err(|_| format!("bad rate_hz `{v}`"))?;
                    if n == 0 {
                        return Err("rate_hz=0 would allow no command — leave `rate_hz` out for no bound of its own".into());
                    }
                    rate_hz = Some(n);
                    continue;
                }
                "heartbeat_ms" => {
                    let n = v.parse::<u64>().map_err(|_| format!("bad heartbeat_ms `{v}`"))?;
                    if n == 0 {
                        return Err("heartbeat_ms=0 would revoke the lease before the first command".into());
                    }
                    heartbeat_ms = Some(n);
                    continue;
                }
                "ttl_ms" => {
                    let n = v.parse::<u64>().map_err(|_| format!("bad ttl_ms `{v}`"))?;
                    if n == 0 {
                        return Err("ttl_ms=0 would revoke the lease before the first command".into());
                    }
                    ttl_ms = Some(n);
                    continue;
                }
                "fail" => {
                    fail_state = Some(
                        crate::device::FailState::parse(v)
                            .ok_or_else(|| format!("unknown fail-state `{v}` (use hold, coast, or safe-park)"))?,
                    );
                    continue;
                }
                _ => {}
            }
            let (lo, hi) = v.split_once("..").ok_or_else(|| format!("bad range `{v}` (use lo..hi)"))?;
            let lo: f64 = lo.trim().parse().map_err(|_| format!("bad bound `{lo}`"))?;
            let hi: f64 = hi.trim().parse().map_err(|_| format!("bad bound `{hi}`"))?;
            // `"inf".parse::<f64>()` and `"NaN".parse::<f64>()` both succeed, so this branch is
            // reachable from any grant string. The broker has refused non-finite bounds since D12e
            // and documents the refusal as load-bearing; this side did not, which made
            // `angle_deg=-inf..inf` an envelope that passed every mandatory-term check while bounding
            // nothing (C41). An envelope that bounds nothing is not an envelope, and the machine is
            // moved from THIS side of the grammar.
            if !lo.is_finite() || !hi.is_finite() {
                return Err(format!(
                    "non-finite bound in `{k}={v}` — an envelope must be a real interval, and an \
                     infinite one bounds nothing while looking like a bound"
                ));
            }
            if lo > hi {
                return Err(format!("inverted range `{k}={lo}..{hi}`"));
            }
            dims.push((k.to_string(), lo, hi));
        }
        if dims.is_empty() {
            return Err("an envelope with no bounded dimension bounds nothing".into());
        }
        // The three dead-man terms are named individually in their refusals: an operator who
        // forgot one should be told which one, not handed a syntax summary to diff by eye.
        let heartbeat_ms =
            heartbeat_ms.ok_or("no `heartbeat_ms` — a device grant with no dead-man is not a grant (spec §5.2)")?;
        let ttl_ms = ttl_ms.ok_or("no `ttl_ms` — a lease with no end is a transfer of the device, not a loan")?;
        let fail_state = fail_state.ok_or(
            "no `fail=hold|coast|safe-park` — what this machine does when the software stops is \
             not a decision the runtime may make for you",
        )?;
        if ttl_ms < heartbeat_ms {
            return Err(format!(
                "ttl_ms={ttl_ms} is shorter than heartbeat_ms={heartbeat_ms} — the lease would \
                 expire before its first beat was ever due"
            ));
        }
        Ok(ActuatorEnvelope { device: device.to_string(), dims, rate_hz, heartbeat_ms, ttl_ms, fail_state })
    }
}

/// The runtime capability scope (§7.1) — enforced host-side on every use.
#[derive(Clone, Debug)]
pub enum CapScope {
    Fs {
        root: PathBuf,
        write: bool,
        /// RW 4.72: where `root` resolved on disk when this capability was minted or narrowed — every use is decided
        /// against THIS, never against `root` resolved again at the use. A directory of the scope, or the granted one,
        /// swapped for a link after the mint would otherwise carry the capability with it (the red-team pass of
        /// on-demand routine run 5, F2 and F3). `root` stays the path as spelled, for the trace and the custody.
        anchor: PathBuf,
    },
    /// `allow` is the program's host list, each entry granted exactly. `special` is the subset of it
    /// the operator granted with `net.special=` (PS-B-02) — the only hosts the egress client will
    /// connect to in a special-use range. It travels WITH the capability, so an actor handed this
    /// capability holds exactly the special-use authority its minter held, never more.
    Net {
        allow: Vec<String>,
        special: Vec<String>,
    },
    Console,
    Clock,
    Rand,
    Declassify {
        names: Vec<String>,
    },
    /// Gates binding a foreign C library (`Cap[ForeignLoad]`, spec §3 T-ForeignBind). Carries no
    /// scope of its own — the per-lib authority decision is the `foreign.c` grant checked at bind.
    ForeignLoad,
    /// Stage 10 (10e): the actuator's scope IS its envelope (spec §5.1).
    Actuator(ActuatorEnvelope),
    /// Stage 10 (10e): the sensor's scope is its device identity; reads are `Read` under it.
    Sensor {
        device: String,
    },
    /// Stage 10 (10h): the compute device's scope IS its envelope (spec §7.1, invariant 50).
    Compute(ComputeEnvelope),
    /// Gates embedded CPython (`Cap[Python]`, spec §5). Carries the granted import allowlist patterns
    /// (`foreign.python`); `py.import` is checked against them at runtime (DL1305).
    Python {
        allowlist: Vec<String>,
    },
    /// P2 (D-V2-27): gates loading a plugin artifact at run time (`Cap[PluginHost]`).
    ///
    /// The scope IS the two halves of the loading decision, and both are the OPERATOR's: `roots` are
    /// the resolved directories or files `--grant plugin=` named, and `allow_hashes` is the package
    /// manifest's `[plugins] allow` list. A program holding this capability can name a path; it cannot
    /// name a root it was not given, and it cannot add a hash to the list. Empty `allow_hashes` means
    /// the package pinned nothing, and then the roots alone decide — pinning is the honest form, not a
    /// mandatory one.
    PluginHost {
        roots: Vec<PathBuf>,
        allow_hashes: Vec<String>,
    },
    /// PS-A-02: a capability the HOST holds; this process has only the number the host minted for
    /// it. A guest's capabilities are all of this shape, which is what "the guest performs no
    /// effects" means concretely: there is no path, host or socket here to act on.
    ///
    /// The same shape as a daemon-mode `Secret` handle, and for the same reason. The primitive
    /// table refuses it (DL1401): an in-process performer cannot perform a host-held capability, so
    /// a handle that reaches the local path is a failure, never a silent no-op.
    Handle(u64),
}

/// An unforgeable capability value: a resource kind plus its scope.
pub struct CapVal {
    pub kind: ResourceKind,
    pub scope: CapScope,
}

/// A secret value. In EMBEDDED mode the bytes live here and only here until a lawful `expose`. In
/// DAEMON mode (Stage 5 phase 5g) a `Secret` is an opaque **handle** — the bytes live only in the
/// broker process (invariant 23) and cross into this process for the first time on `expose`, which
/// routes through `Custody::expose` (a broker round-trip). A handle carries NO secret bytes, so a
/// program-process memory scan finds nothing pre-`expose` (criterion 6).
pub struct SecretVal {
    inner: SecretInner,
    /// P9-04 (c), D-V2-131: where this secret may be SENT — its grant name and the audience its grant
    /// line names (`--grant secret:NAME@HOST[:PORT]=VALUE`). `None` for a secret granted with no
    /// audience, which `get_with_secret` sends nowhere. Carried through `Secret.map` (a value derived
    /// from the secret's bytes goes where they may go, and nowhere else) and across an actor boundary.
    audience: Option<Rc<SecretAudience>>,
}

/// A secret's grant name and the origins its grant lets it be sent to (P9-04 (c)). Authority data,
/// minted from the operator's grant and never from the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretAudience {
    pub name: String,
    pub to: Vec<crate::egress::Audience>,
}

enum SecretInner {
    /// Embedded: the bytes are in-process (Stage 1–4 behavior).
    Local(RefCell<String>),
    /// Daemon: only the broker secret NAME — an opaque reference; the bytes are broker-resident.
    Handle(String),
}

impl SecretVal {
    /// An in-process (embedded-mode) secret carrying its bytes.
    pub fn new(v: String) -> SecretVal {
        SecretVal { inner: SecretInner::Local(RefCell::new(v)), audience: None }
    }

    /// An in-process secret carrying its bytes and the audience its grant names (P9-04 (c)).
    pub fn bound(v: String, audience: Option<Rc<SecretAudience>>) -> SecretVal {
        SecretVal { inner: SecretInner::Local(RefCell::new(v)), audience }
    }

    /// A daemon-mode handle: an opaque reference to a broker-held secret `name` — NO bytes here.
    pub fn handle(name: impl Into<String>) -> SecretVal {
        SecretVal { inner: SecretInner::Handle(name.into()), audience: None }
    }

    /// A daemon-mode handle carrying the audience its grant names (P9-04 (d), D-V2-134): where the broker may be asked
    /// to send it. The bytes stay the broker's; the broker judges the same audience from the node's `secret_to`.
    pub fn handle_bound(name: impl Into<String>, audience: Option<Rc<SecretAudience>>) -> SecretVal {
        SecretVal { inner: SecretInner::Handle(name.into()), audience }
    }

    /// Where this secret may be sent (P9-04 (c)): `None` when its grant named no audience.
    pub fn audience(&self) -> Option<&Rc<SecretAudience>> {
        self.audience.as_ref()
    }

    /// The broker secret name, if this is a daemon-mode handle (else `None`). Used by the
    /// interpreter to route `expose` through `Custody::expose`.
    pub fn handle_name(&self) -> Option<&str> {
        match &self.inner {
            SecretInner::Handle(name) => Some(name),
            SecretInner::Local(_) => None,
        }
    }

    /// The in-process reader, in EMBEDDED mode, reached from exactly three places: `Secret.expose
    /// (Cap[Declassify])` (§6.4/R-2), the only one that hands the bytes to the PROGRAM; `Secret.map`,
    /// which hands them to a pure function whose result stays a secret; and `http.get_with_secret`
    /// (P9-04 (b)/(c), D-V2-131), which hands them to the egress client to send to the secret's
    /// audience only — never to the program. A daemon handle carries no bytes (they never entered this
    /// process), so `reveal` yields the empty string for a handle — and each of the three refuses or
    /// reroutes a handle BEFORE calling this (`expose` through `Custody::expose`; `map` and
    /// `get_with_secret` refused, MAP-HANDLE-1, D-V2-132). A fourth caller must do the same.
    pub fn reveal(&self) -> String {
        match &self.inner {
            SecretInner::Local(v) => v.borrow().clone(),
            SecretInner::Handle(_) => String::new(),
        }
    }

    /// Constant-time-ish comparison for `Secret.verify` of two LOCAL secrets (no early return on
    /// mismatch). A daemon handle carries no bytes, so it is never compared here: the interpreter
    /// routes two handles to the broker (`Custody::verify`) and refuses a mixed pair
    /// (VERIFY-FABRICATED-1 — this used to be where two handles got a made-up `false`).
    pub fn verify(&self, other: &SecretVal) -> bool {
        let (SecretInner::Local(a), SecretInner::Local(b)) = (&self.inner, &other.inner) else {
            return false;
        };
        let a = a.borrow();
        let b = b.borrow();
        if a.len() != b.len() {
            return false;
        }
        let mut acc = 0u8;
        for (x, y) in a.bytes().zip(b.bytes()) {
            acc |= x ^ y;
        }
        acc == 0
    }
}

impl Drop for SecretVal {
    fn drop(&mut self) {
        // Zeroization of any in-process bytes. A daemon handle holds none — the broker owns the
        // bytes (invariant 23).
        //
        // P17-F: this loop used to be a plain `*b = 0`, which the compiler is entitled to DELETE.
        // A non-volatile store to memory that is never read again is a dead store, and the
        // allocation is freed on the next line — so LLVM may remove the whole loop and the secret
        // stays in the freed heap block. "Best-effort" understated it: the effort could be zero,
        // and nothing in the build would say so. This is exactly why the `zeroize` crate exists.
        //
        // `write_volatile` may not be elided, and the fence stops the write being sunk past the
        // deallocation. `std` alone is enough here, so this adds no dependency (`zeroize` is
        // already in the tree via ml-dsa/ml-kem, but only for THEIR key material).
        //
        // Still honest about the limit: this zeroes the CURRENT allocation only. Any earlier
        // buffer left behind by a `String` reallocation, and any copy made by `reveal`, is not
        // reachable from here. RW 4.67 (D-V2-196) clears those where they matter most — while a
        // send's bytes are in the process, the `delulu` binary's allocator zeroes every block it
        // frees (`crate::scrub`) — but zeroization bounds exposure; it does not eliminate it.
        if let SecretInner::Local(v) = &self.inner {
            let mut v = v.borrow_mut();
            // SAFETY: writing 0 preserves the UTF-8 invariant (NUL is valid UTF-8), and the
            // `String` is dropped immediately afterwards regardless.
            let bytes = unsafe { v.as_bytes_mut() };
            for b in bytes.iter_mut() {
                // SAFETY: `b` is a valid, aligned, uniquely-borrowed `u8` from the slice above.
                unsafe { std::ptr::write_volatile(b, 0) };
            }
            std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
        }
    }
}

/// Root authority: exactly the slice the human/broker granted (§7.2). Constructed only by the
/// broker; `main` is the sole place it enters a program.
#[derive(Default)]
pub struct RootVal {
    pub console: bool,
    pub fs_read: Vec<PathBuf>,
    pub fs_write: Vec<PathBuf>,
    pub net: Vec<String>,
    /// PS-B-02: the subset of `net` granted with the explicit spelling `net.special=` (see
    /// `Grants::net_special`). A capability minted for one of these hosts may connect into a
    /// special-use range; one minted for any other host may not.
    pub net_special: Vec<String>,
    pub clock: bool,
    pub rand: bool,
    pub declassify: bool,
    pub secrets: HashMap<String, String>,
    /// P9-04 (c), D-V2-131: each secret's audience, by name, as the grant line named it — a secret
    /// absent here was granted with none, and is sent nowhere.
    pub secret_audiences: HashMap<String, Vec<crate::egress::Audience>>,
    /// Whether `root.foreign_load()` may mint a `Cap[ForeignLoad]` — true iff any `foreign.c` lib or
    /// `foreign.python` pattern was granted (spec §4.1/§5.1). The per-lib gate is enforced separately
    /// when `root.foreign(load)` binds; the per-import gate is the allowlist checked at `py.import`.
    pub foreign_load: bool,
    /// Granted `foreign.python` import allowlist patterns (spec §5.1). Non-empty iff Python is
    /// granted; `root.python(load)` mints `Cap[Python]` carrying these, and refuses `NotGranted`
    /// (DL1303) when empty.
    pub python_allowlist: Vec<String>,
    /// DAEMON mode (Stage 5 phase 5g): the NAMES of broker-held secrets available to this program.
    /// `root.secret(name)` for a name in this set returns an opaque **handle** (no bytes) — the bytes
    /// stay in the broker until `expose`. Empty in embedded mode, where `secrets` carries the bytes.
    pub broker_secrets: Vec<String>,
    /// Stage 10 (10e): granted actuator envelopes; `root.actuator(device)` mints the matching cap.
    pub actuators: Vec<ActuatorEnvelope>,
    /// Stage 10 (10e): granted sensor devices; `root.sensor(device)` mints the matching cap.
    pub sensors: Vec<String>,
    /// Stage 10 (10h): granted compute devices; `root.compute(device)` mints the matching cap.
    pub computes: Vec<ComputeEnvelope>,
    /// P2 (D-V2-27): resolved roots a plugin artifact may be loaded from (`--grant plugin=`).
    /// `root.plugin_host()` mints `Cap[PluginHost]` iff this is non-empty.
    pub plugins: Vec<PathBuf>,
    /// P2 (D-V2-27): the package manifest's `[plugins] allow` hash ceiling, carried into the
    /// capability. A ceiling, never a source of authority.
    pub plugins_allow: Vec<String>,
    /// RW 6.15: the delegated node a `--lease` run's authority came from (`Grants::lease`), so a refusal names the remedy
    /// that applies to this run. Never authority, and never consulted to decide a use.
    pub lease: Option<String>,
}

// ----- environments --------------------------------------------------------

/// The hasher of the interpreter's maps from a program's names — its functions, constructors and record fields, and a
/// wide scope's index (RW 3.24). The profile (callgrind, 2026-11-01) spent about a tenth of a call in SipHash, the
/// default, which is keyed per process to resist an adversary choosing colliding keys; these keys are the names the
/// program itself declares, so a program that collided them could only slow its own run, which its budget bounds.
/// This is the multiply-rotate hash of rustc's own name tables: a word at a time, no key, the same on every run.
#[derive(Default, Clone, Copy)]
pub(crate) struct NameHasher(u64);

impl NameHasher {
    #[inline]
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl std::hash::Hasher for NameHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut words = bytes.chunks_exact(8);
        for w in &mut words {
            self.add(u64::from_le_bytes([w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7]]));
        }
        let rest = words.remainder();
        if !rest.is_empty() {
            let mut w = 0u64;
            for (i, &b) in rest.iter().enumerate() {
                w |= u64::from(b) << (8 * i);
            }
            self.add(w);
        }
    }
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add(u64::from(i));
    }
    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add(i as u64);
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

/// A map from a program's names, hashed by [`NameHasher`].
pub(crate) type NameMap<V> = HashMap<String, V, std::hash::BuildHasherDefault<NameHasher>>;
/// A set of a program's names, hashed by [`NameHasher`].
pub(crate) type NameSet = std::collections::HashSet<String, std::hash::BuildHasherDefault<NameHasher>>;

pub type Env = Rc<Scope>;

pub struct Scope {
    vars: RefCell<Vars>,
    /// RW 3.24: which names this scope may bind — the [`Key::bit`] of each name it ever bound, set by
    /// [`Scope::define`]. A name whose bit is clear is not bound here, so a walk passes this scope without borrowing
    /// it or reading one name; a set bit says only *perhaps*, and the slots decide. The profile (callgrind, 2026-11-01)
    /// put a read of a variable at about 150 instructions, most of them comparing names in scopes that did not hold it.
    filter: Cell<u64>,
    parent: Option<Env>,
    /// LATE-LET-1: a closure was made over this scope, or over one inside it ([`Scope::hold`]).
    held: Cell<bool>,
}

/// How many bindings a scope finds by comparing names before it keeps an index (A14).
const SCAN_BINDINGS: usize = 16;

/// One scope's own bindings, in the order they were made.
///
/// A14: a scope was a `HashMap<String, Value>`, so every read of a variable hashed its name once per scope it
/// passed, and every assignment allocated the name again. Most scopes hold a handful of names, and comparing a
/// handful of short names costs less than hashing one; a scope that grows past [`SCAN_BINDINGS`] keeps an index
/// beside them, so a block of thousands of `let`s still finds each name in constant time.
#[derive(Default)]
struct Vars {
    slots: Vec<(Name, Value)>,
    /// Each name's place in `slots`, kept only once there are more than [`SCAN_BINDINGS`] of them.
    index: NameMap<usize>,
}

impl Vars {
    #[inline(always)]
    fn find(&self, key: &Key<'_>) -> Option<usize> {
        if self.slots.len() > SCAN_BINDINGS {
            self.index.get(key.name).copied()
        } else {
            self.slots.iter().position(|(n, _)| n.is(key))
        }
    }

    /// Bind `key`'s name, or rebind it here. `fresh` says the scope's filter has already shown it unbound here, so it
    /// is pushed without a search. Gives back the value it replaced, to be dropped once the scope is no longer borrowed.
    fn put(&mut self, key: &Key<'_>, fresh: bool, value: Value) -> Option<Value> {
        if !fresh {
            if let Some(i) = self.find(key) {
                return Some(std::mem::replace(&mut self.slots[i].1, value));
            }
        }
        self.slots.push((Name::new(key.name), value));
        let n = self.slots.len();
        if n > SCAN_BINDINGS {
            if self.index.is_empty() {
                self.index = self.slots.iter().enumerate().map(|(i, (k, _))| (k.to_string(), i)).collect();
            } else {
                self.index.insert(key.name.to_string(), n - 1);
            }
        }
        None
    }
}

/// How long a binding's name can be and still be held inline.
const SHORT_NAME: usize = 22;

/// A name as a lookup asks for it: computed once per lookup, then compared with each binding it passes (RW 3.24).
#[derive(Clone, Copy)]
struct Key<'a> {
    name: &'a str,
    /// The name's one bit in a scope's filter ([`Scope::filter`]), from its length and its first and last bytes — read
    /// without a loop, since the profile counted every instruction of a lookup.
    bit: u64,
}

impl<'a> Key<'a> {
    #[inline]
    fn new(name: &'a str) -> Key<'a> {
        let bytes = name.as_bytes();
        let (first, last) = match bytes {
            [] => (0, 0),
            [only] => (*only, *only),
            [first, .., last] => (*first, *last),
        };
        let mixed = (u64::from(first) | u64::from(last) << 8 | (bytes.len() as u64) << 16).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        Key { name, bit: 1 << (mixed >> 58) }
    }
}

/// A binding's name. A short one is held inline (A14: a call allocated each parameter's name, and nearly every name
/// is short).
#[derive(Clone)]
enum Name {
    Short { len: u8, bytes: [u8; SHORT_NAME] },
    Long(Box<str>),
}

impl Name {
    fn new(name: &str) -> Name {
        if name.len() <= SHORT_NAME {
            let mut bytes = [0; SHORT_NAME];
            bytes[..name.len()].copy_from_slice(name.as_bytes());
            Name::Short { len: name.len() as u8, bytes }
        } else {
            Name::Long(name.into())
        }
    }

    /// Is this `name`? As [`Name::is`], for a lookup that has no key.
    #[inline]
    fn is_name(&self, name: &str) -> bool {
        self.is(&Key { name, bit: 0 })
    }

    /// Is this `key`'s name? A short name is compared by its length, then byte by byte in this function (RW 3.24: the
    /// profile counted a `memcmp` call for each binding a lookup passed, though most names are a few bytes long).
    #[inline]
    fn is(&self, key: &Key<'_>) -> bool {
        match self {
            Name::Short { len, bytes } => {
                let want = key.name.as_bytes();
                let len = *len as usize;
                len == want.len() && (len == 0 || bytes[0] == want[0] && (len == 1 || bytes[1..len] == want[1..]))
            }
            Name::Long(s) => **s == *key.name,
        }
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // Built from a `str` and cut at its length, so always UTF-8.
            Name::Short { len, bytes } => f.write_str(std::str::from_utf8(&bytes[..*len as usize]).map_err(|_| fmt::Error)?),
            Name::Long(s) => f.write_str(s),
        }
    }
}

impl Scope {
    pub fn root() -> Env {
        Rc::new(Scope { vars: RefCell::new(Vars::default()), filter: Cell::new(0), parent: None, held: Cell::new(false) })
    }
    pub fn child(parent: &Env) -> Env {
        Scope::child_sized(parent, 0)
    }
    /// A child scope with room for `bindings` names, so that binding them reallocates nothing (RW 3.24: the profile of a
    /// merge sort spent a fifth of its instructions allocating and freeing, a scope's bindings growing among them).
    pub fn child_sized(parent: &Env, bindings: usize) -> Env {
        Rc::new(Scope {
            vars: RefCell::new(Vars { slots: Vec::with_capacity(bindings), index: NameMap::default() }),
            filter: Cell::new(0),
            parent: Some(parent.clone()),
            held: Cell::new(false),
        })
    }
    /// LATE-LET-1: a closure is being made over this scope. It reads its names here and in every scope above, for as long
    /// as it lives, and the checker resolved each of them where the closure was written — so a `let` made in any of these
    /// scopes from now on must bind in a scope of its own ([`Scope::is_held`]), or the closure would read it.
    pub fn hold(&self) {
        let mut scope = Some(self);
        // A scope already held had every scope above it held at the same time.
        while let Some(s) = scope.filter(|s| !s.held.replace(true)) {
            scope = s.parent.as_deref();
        }
    }
    /// Does a closure read this scope ([`Scope::hold`])?
    pub fn is_held(&self) -> bool {
        self.held.get()
    }
    pub fn define(&self, name: &str, value: Value) {
        let key = Key::new(name);
        let fresh = self.filter.get() & key.bit == 0;
        let old = self.vars.borrow_mut().put(&key, fresh, value);
        self.filter.set(self.filter.get() | key.bit);
        drop(old);
    }
    /// Visit every binding's value (Stage 10 cycle collector, `cycles.rs`).
    pub fn each_value(&self, mut f: impl FnMut(&Value)) {
        for (_, v) in &self.vars.borrow().slots {
            f(v);
        }
    }
    /// The names bound here.
    pub fn names(&self) -> Vec<String> {
        self.vars.borrow().slots.iter().map(|(n, _)| n.to_string()).collect()
    }
    /// Empty this scope's bindings — called by the cycle collector ONLY on scopes it has
    /// proven unreachable from every root; the drop cascade collapses the rest of the cycle.
    pub fn clear_for_collector(&self) {
        let old = std::mem::take(&mut *self.vars.borrow_mut());
        self.filter.set(0);
        drop(old);
    }
    /// This scope's own binding of `name`, not a parent's.
    pub fn get_here(&self, name: &str) -> Option<Value> {
        self.get_key_here(&Key::new(name))
    }
    /// This scope's own binding of `key`'s name — `None` at once when the filter shows it is not bound here.
    #[inline]
    fn get_key_here(&self, key: &Key<'_>) -> Option<Value> {
        if self.filter.get() & key.bit == 0 {
            return None;
        }
        let vars = self.vars.borrow();
        vars.find(key).map(|i| vars.slots[i].1.clone())
    }
    pub fn get(&self, name: &str) -> Option<Value> {
        let key = Key::new(name);
        let mut scope = self;
        loop {
            if let Some(v) = scope.get_key_here(&key) {
                return Some(v);
            }
            scope = scope.parent.as_deref()?;
        }
    }
    /// [`Scope::get`], asking this scope by name alone before it builds a key for the scopes above: most reads in a loop
    /// find their variable in the scope they run in, and there the key costs more than it saves (RW 3.24).
    #[inline]
    pub fn get_near(&self, name: &str) -> Option<Value> {
        {
            let vars = self.vars.borrow();
            if vars.slots.len() <= SCAN_BINDINGS {
                if let Some((_, v)) = vars.slots.iter().find(|(n, _)| n.is_name(name)) {
                    return Some(v.clone());
                }
                return self.parent.as_deref()?.get(name);
            }
        }
        self.get(name)
    }
    /// The parent scope, if any (Stage 7: the actor boundary flattens capture chains).
    pub fn parent(&self) -> Option<&Env> {
        self.parent.as_ref()
    }

    /// A snapshot of this scope's own bindings (Stage 7: closure conversion at the actor
    /// boundary — sendable closures capture only immutable values, so a snapshot is exact).
    pub fn vars_snapshot(&self) -> Vec<(String, Value)> {
        self.vars.borrow().slots.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    }

    /// Assign to an existing binding in the nearest enclosing scope. Returns false if unbound.
    ///
    /// This scope is asked by name alone first, as [`Scope::get_near`] asks it (RW 3.24).
    pub fn assign(&self, name: &str, value: Value) -> bool {
        let here = {
            let vars = self.vars.borrow();
            if vars.slots.len() <= SCAN_BINDINGS {
                match vars.slots.iter().position(|(n, _)| n.is_name(name)) {
                    Some(i) => Some(Some(i)),
                    None => Some(None),
                }
            } else {
                None
            }
        };
        match here {
            Some(Some(i)) => {
                let old = std::mem::replace(&mut self.vars.borrow_mut().slots[i].1, value);
                drop(old);
                return true;
            }
            Some(None) => return self.parent.as_deref().is_some_and(|p| p.assign_keyed(&Key::new(name), value)),
            None => {}
        }
        self.assign_keyed(&Key::new(name), value)
    }

    /// [`Scope::assign`] from this scope up, by `key`.
    fn assign_keyed(&self, key: &Key<'_>, value: Value) -> bool {
        let key = *key;
        let mut scope = self;
        loop {
            let found = if scope.filter.get() & key.bit == 0 { None } else { scope.vars.borrow().find(&key) };
            if let Some(i) = found {
                let old = std::mem::replace(&mut scope.vars.borrow_mut().slots[i].1, value);
                drop(old);
                return true;
            }
            match scope.parent.as_deref() {
                Some(p) => scope = p,
                None => return false,
            }
        }
    }
}

#[cfg(test)]
mod scope_tests {
    use super::*;

    fn int(v: Option<Value>) -> Option<i64> {
        match v {
            Some(Value::Int(i)) => Some(i),
            _ => None,
        }
    }

    /// A14: a scope finds every name it holds, and rebinds one in place, at every size — below the width it scans, at
    /// it, and past it, where its index takes over.
    #[test]
    fn a_scope_finds_and_rebinds_every_name_at_every_size() {
        let s = Scope::root();
        for n in 0..3 * SCAN_BINDINGS {
            s.define(&format!("v{n}"), Value::Int(n as i64));
            let held = n + 1;
            for k in 0..held {
                assert_eq!(int(s.get(&format!("v{k}"))), Some(k as i64), "v{k} among {held} names");
            }
            assert!(s.get("absent").is_none(), "a name never bound, among {held}");
            let mid = format!("v{}", n / 2);
            s.define(&mid, Value::Int(-1));
            assert_eq!(int(s.get(&mid)), Some(-1), "{mid} rebound among {held} names");
            assert!(s.assign(&mid, Value::Int((n / 2) as i64)));
            assert_eq!(s.vars.borrow().slots.len(), held, "a rebinding added a name");
        }
    }

    /// A name as long as an inline one, one byte longer, and a short one they both begin with, are three names — the
    /// longer bound first, so a scan that matched a prefix would find it.
    #[test]
    fn names_either_side_of_the_inline_length_are_distinct() {
        let s = Scope::root();
        let at = "x".repeat(SHORT_NAME);
        let past = "x".repeat(SHORT_NAME + 1);
        for (i, name) in [past.as_str(), at.as_str(), "x"].into_iter().enumerate() {
            s.define(name, Value::Int(i as i64));
        }
        assert_eq!(int(s.get(&past)), Some(0));
        assert_eq!(int(s.get(&at)), Some(1));
        assert_eq!(int(s.get("x")), Some(2));
        assert!(s.get("xx").is_none(), "a name only the longer ones begin with");
        let names: Vec<String> = s.vars_snapshot().into_iter().map(|(k, _)| k).collect();
        assert_eq!(names, [past, at, "x".to_string()]);
    }

    /// RW 3.24: two names that share a bit of a scope's filter are two bindings; and a name a child does not bind, whose
    /// bit another name set in the child's filter, is still found in the parent, read and assigned — a set bit says only
    /// *perhaps*.
    #[test]
    fn a_shared_filter_bit_hides_nothing() {
        let names: Vec<String> = (0..4096).map(|k| format!("n{k}")).collect();
        let bit = Key::new(&names[0]).bit;
        let same: Vec<&str> = names.iter().map(String::as_str).filter(|n| Key::new(n).bit == bit).take(3).collect();
        assert_eq!(same.len(), 3, "no three names share a bit among {}", names.len());
        let (a, b, c) = (same[0], same[1], same[2]);
        let parent = Scope::root();
        parent.define(a, Value::Int(1));
        let child = Scope::child(&parent);
        child.define(b, Value::Int(2));
        assert_ne!(child.filter.get() & Key::new(a).bit, 0, "the witness needs `a`'s bit set in the child");
        for read in [child.get(a), child.get_near(a)] {
            assert_eq!(int(read), Some(1), "`{a}` is the parent's");
        }
        assert!(child.get_here(a).is_none());
        assert!(child.assign(a, Value::Int(5)));
        assert_eq!(int(parent.get_here(a)), Some(5), "the assignment reached the parent");
        assert!(child.get_here(a).is_none(), "an assignment through made a binding here");
        assert!(child.get(c).is_none() && child.get_near(c).is_none() && !child.assign(c, Value::Unit));
        // In one scope: both found, and a rebinding replaces in place.
        child.define(c, Value::Int(3));
        child.define(b, Value::Int(20));
        assert_eq!((int(child.get(b)), int(child.get_near(c))), (Some(20), Some(3)));
        assert_eq!(child.vars.borrow().slots.len(), 2, "a rebinding added a name");
    }

    /// RW 3.24: [`Scope::get_near`] and [`Scope::assign`] ask the nearest scope by name before any key — at every size,
    /// below the width a scope scans and past it — and it answers before its parent: its own `v3` shadows the parent's.
    #[test]
    fn the_nearest_scope_answers_first_at_every_size() {
        let parent = Scope::root();
        parent.define("outer", Value::Int(-1));
        parent.define("v3", Value::Int(300));
        let child = Scope::child(&parent);
        for n in 0..3 * SCAN_BINDINGS {
            child.define(&format!("v{n}"), Value::Int(n as i64));
            for k in 0..=n {
                assert_eq!(int(child.get_near(&format!("v{k}"))), Some(k as i64), "v{k} among {} names", n + 1);
            }
            assert_eq!(int(child.get_near("outer")), Some(-(n as i64) - 1), "the parent's, among {} names", n + 1);
            assert!(child.assign("outer", Value::Int(-(n as i64) - 2)), "assigned through, among {} names", n + 1);
            assert!(child.get_near("absent").is_none() && !child.assign("absent", Value::Unit));
            assert!(child.assign(&format!("v{n}"), Value::Int(n as i64)));
            assert_eq!(child.vars.borrow().slots.len(), n + 1, "an assignment added a name");
        }
        assert_eq!(int(parent.get_here("v3")), Some(300), "the child's `v3` shadowed it");
        assert!(child.get_here("outer").is_none(), "an assignment through made a binding here");
    }

    /// The collector's clear empties a scope's filter with its bindings: nothing stays found, and a name bound again is
    /// bound once.
    #[test]
    fn a_cleared_scope_finds_nothing_and_binds_afresh() {
        let s = Scope::root();
        s.define("x", Value::Int(1));
        s.clear_for_collector();
        assert_eq!(s.filter.get(), 0);
        assert!(s.get("x").is_none() && s.get_near("x").is_none() && !s.assign("x", Value::Unit));
        s.define("x", Value::Int(2));
        assert_eq!(int(s.get_near("x")), Some(2));
        assert_eq!(s.vars.borrow().slots.len(), 1);
    }

    /// A child finds its parent's names and assigns through to them; its own `let` shadows only itself.
    #[test]
    fn a_child_reads_and_writes_through_and_shadows_only_itself() {
        let parent = Scope::root();
        parent.define("a", Value::Int(1));
        parent.define("b", Value::Int(2));
        let child = Scope::child(&parent);
        child.define("a", Value::Int(10));
        assert_eq!(int(child.get("a")), Some(10));
        assert_eq!(int(parent.get("a")), Some(1));
        assert!(child.assign("b", Value::Int(20)));
        assert_eq!(int(parent.get("b")), Some(20));
        assert!(child.get_here("b").is_none(), "an assignment through made a binding here");
        assert!(!child.assign("absent", Value::Unit));
    }
}

#[cfg(test)]
mod teardown_tests {
    use super::*;

    /// **INTERP-DROP-1 regression lock.** A deeply nested value must tear down without recursing the
    /// native stack.
    ///
    /// Before the fix this aborted the whole test binary — a stack overflow is not a catchable
    /// panic, so the falsification signal is the process dying, not an assertion failing. That is
    /// exactly the failure mode the rule `ref.rule.runtime.faults-are-diagnostics` forbids: a runtime
    /// fault must be a diagnostic (`DL0905`), never a host crash. `MAX_DEPTH` bounds *call* depth;
    /// this bounds nothing — it makes teardown cost heap instead of stack, so the only limit is the
    /// memory the structure already occupies.
    ///
    /// Depth is chosen to be decisive on a *test* thread's stack (far smaller than the 512 MiB
    /// `delulu-main` reserves), so the lock fires here without needing the CLI's reservation.
    #[test]
    fn a_deeply_nested_value_tears_down_without_recursing_the_native_stack() {
        let mut v = Value::variant("Nil", vec![]);
        for _ in 0..500_000 {
            v = Value::variant("Link", vec![v]);
        }
        drop(v); // the operation under test
    }

    /// The same for a chain that alternates variant and list levels, because the walker has to
    /// descend through `List`/`Record` children too — a structure that nests through a list between
    /// every variant must not find a recursive path back.
    #[test]
    fn a_mixed_variant_list_record_nesting_also_tears_down_iteratively() {
        let mut v = Value::variant("Nil", vec![]);
        for i in 0..200_000 {
            v = Value::List(Rc::new(RefCell::new(vec![v])));
            v = Value::Record { name: Rc::from("Box"), fields: Rc::new(RefCell::new(vec![(format!("f{i}"), v)])) };
            v = Value::variant("Link", vec![v]);
        }
        drop(v);
    }

    /// Teardown must not disturb a payload someone else still holds: the last owner does the work,
    /// and an earlier drop is only a refcount decrement.
    #[test]
    fn a_shared_variant_payload_survives_until_its_last_owner_drops() {
        let inner = Value::variant("Leaf", vec![Value::Int(7)]);
        let a = Value::variant("Holder", vec![inner.clone()]);
        let b = a.clone(); // shares the same Rc payload
        drop(a);
        // `b` must still be intact and readable after its sibling went away.
        match &b {
            Value::Variant { name, fields } => {
                assert_eq!(&**name, "Holder");
                assert_eq!(fields.len(), 1, "the shared payload must survive the first drop");
                assert!(matches!(&fields[0], Value::Variant { .. }), "and its child with it");
            }
            _ => panic!("expected a variant"),
        }
    }
}

/// **DISPLAY-DEPTH-1 regression lock.** `display` and `eq` of a value nested past the native stack — what `str`, `==`,
/// `contains` and `assert_eq` of a linked list built in a loop reach — must answer, not overflow it. Before, both
/// recursed once per level, and a 300,000-link list printed with `str` killed the process (`delulu-main`'s 512 MiB stack
/// included). As with the teardown locks above, the falsification signal is the test binary dying: the depth is chosen
/// to be decisive on a test thread's stack.
#[cfg(test)]
mod depth_tests {
    use super::*;
    use std::collections::BTreeMap;

    const DEPTH: usize = 200_000;

    /// A value `DEPTH` levels deep through each kind of cell in turn — a variant, a list, a record, a map — with `leaf` at
    /// the bottom.
    fn deep(leaf: i64) -> Value {
        let mut v = Value::Int(leaf);
        for i in 0..DEPTH {
            v = match i % 4 {
                0 => Value::variant("Link", vec![v]),
                1 => Value::List(Rc::new(RefCell::new(vec![v]))),
                2 => Value::Record { name: Rc::from("Box"), fields: Rc::new(RefCell::new(vec![("f".to_string(), v)])) },
                _ => Value::Map(Rc::new(RefCell::new(BTreeMap::from([(MapKey::Int(1), v)])))),
            };
        }
        v
    }

    #[test]
    fn a_value_nested_past_the_stack_displays_whole() {
        let shown = deep(7).display();
        // Each four levels, outermost first: `{1: `, `Box { f: `, `[`, `Link(`; then each closes in reverse.
        let open = "{1: Box { f: [Link(".repeat(DEPTH / 4);
        let close = ")] }}".repeat(DEPTH / 4);
        assert_eq!(shown.len(), open.len() + 1 + close.len());
        assert!(shown.starts_with(&open) && shown.ends_with(&close) && shown[open.len()..].starts_with('7'));
    }

    #[test]
    fn values_nested_past_the_stack_compare_whole() {
        assert!(deep(7).eq(&deep(7)), "two such values, built apart, are equal");
        assert!(!deep(7).eq(&deep(8)), "and differ when their deepest values do");
    }

    /// A cell held twice side by side — not inside itself — renders whole each time: only a cell met again *inside*
    /// itself renders as `...`, so a cell's rendering ends when its own does.
    #[test]
    fn a_cell_held_twice_side_by_side_renders_whole_each_time() {
        let x = Value::List(Rc::new(RefCell::new(vec![Value::Int(1)])));
        let r = Value::Record { name: Rc::from("R"), fields: Rc::new(RefCell::new(vec![("a".to_string(), x.clone())])) };
        let m = Value::Map(Rc::new(RefCell::new(BTreeMap::from([(MapKey::Int(1), x.clone())]))));
        let both = Value::List(Rc::new(RefCell::new(vec![x.clone(), x, r.clone(), r, m.clone(), m])));
        assert_eq!(both.display(), "[[1], [1], R { a: [1] }, R { a: [1] }, {1: [1]}, {1: [1]}]");
    }
}

#[cfg(test)]
mod cycle_tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A map holding, under `key`, a record `W` whose one field is that same map — a cycle through a `Map` cell, which no
    /// program in `value_semantics.rs` builds as directly.
    fn map_holding_itself(key: &str) -> Value {
        let m = Rc::new(RefCell::new(BTreeMap::new()));
        let w =
            Value::Record { name: Rc::from("W"), fields: Rc::new(RefCell::new(vec![("m".to_string(), Value::Map(m.clone()))])) };
        m.borrow_mut().insert(MapKey::Str(key.to_string()), w);
        Value::Map(m)
    }

    /// DISPLAY-CYCLE-1 and EQ-RECORD-1 through a `Map` cell: it renders `{...}` where it meets itself, equals itself and
    /// another built the same way, and not one under another key.
    #[test]
    fn a_map_that_holds_itself_renders_and_compares_in_finite_time() {
        let (a, b, c) = (map_holding_itself("k"), map_holding_itself("k"), map_holding_itself("j"));
        assert_eq!(a.display(), "{k: W { m: {...} }}");
        assert!(a.eq(&a) && a.eq(&b) && b.eq(&a), "equal to itself and to its twin");
        assert!(!a.eq(&c), "not to one under another key");
    }
}
