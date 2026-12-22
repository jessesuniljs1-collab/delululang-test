//! Name resolution (spec §5): build the declaration table for a module, detect duplicates
//! (DL0302), and classify each function's generics as type- or row-kinded (DL0410). Type
//! lowering and the judgment live in `check.rs`; this pass is pure over the AST.

use std::collections::{HashMap, HashSet};

use delulu_diag::Diagnostic;
use delulu_syntax::ast::*;

use crate::ty::TypeDefId;

/// Kind of a generic parameter: a type variable or a row variable (§6.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GKind {
    Type,
    Row,
}

#[derive(Clone, Debug)]
pub enum TypeDefKind {
    Record(Vec<(String, TypeExpr)>),
    Sum(Vec<(String, Vec<TypeExpr>)>),
    Alias(TypeExpr),
}

#[derive(Clone, Debug)]
pub struct TypeDef {
    pub name: String,
    pub generics: Vec<String>,
    pub kind: TypeDefKind,
}

/// A function's signature, kept so call sites can re-lower it with fresh inference
/// variables (per-call-site instantiation, §5).
#[derive(Clone, Debug)]
pub struct FnSig {
    pub name: String,
    pub public: bool,
    pub generics: Vec<String>,
    pub gkinds: HashMap<String, GKind>,
    pub params: Vec<Param>,
    pub ret: Option<TypeExpr>,
    pub row: Option<RowExpr>,
}

#[derive(Clone, Debug)]
pub struct ConstSig {
    pub name: String,
    /// The type written for it, or the one its value makes evident ([`evident_type`]): what every module that uses it sees.
    pub ty: Option<TypeExpr>,
}

impl ConstSig {
    pub fn of(c: &delulu_syntax::ast::ConstDecl) -> ConstSig {
        ConstSig { name: c.name.name.clone(), ty: c.ty.clone().or_else(|| evident_type(&c.value)) }
    }
}

/// Every type name written in `t`.
fn names_in(t: &TypeExpr, out: &mut std::collections::BTreeSet<String>) {
    match t {
        TypeExpr::Named { path, args, .. } => {
            if let [seg] = path.segs.as_slice() {
                out.insert(seg.name.clone());
            }
            args.iter().for_each(|a| names_in(a, out));
        }
        TypeExpr::Fn { params, ret, .. } => {
            params.iter().for_each(|p| names_in(p, out));
            ret.iter().for_each(|r| names_in(r, out));
        }
        TypeExpr::Rcap { inner, .. } => names_in(inner, out),
    }
}

/// Every type name a module writes in what it gives others: its `pub fn`s' signatures, its constants' types, its `pub`
/// types, and the fields of any type of its own those name. A private type nothing gives away is its own affair, and a
/// generic's own parameter names no type.
pub(crate) fn names_given(m: &Module) -> std::collections::BTreeSet<String> {
    type Names = std::collections::BTreeSet<String>;
    let without = |mut names: Names, generics: &[Ident]| {
        generics.iter().for_each(|g| {
            names.remove(&g.name);
        });
        names
    };
    let fields = |d: &delulu_syntax::ast::TypeDecl| {
        let mut out = Names::new();
        match &d.kind {
            TypeDeclKind::Record(fs) => fs.iter().for_each(|f| names_in(&f.ty, &mut out)),
            TypeDeclKind::Sum(vs) => vs.iter().flat_map(|v| &v.fields).for_each(|t| names_in(t, &mut out)),
            TypeDeclKind::Alias(t) => names_in(t, &mut out),
        }
        without(out, &d.generics)
    };
    let mut out = Names::new();
    for item in &m.items {
        match item {
            Item::Fn(f) if f.public => {
                let mut names = Names::new();
                f.params.iter().for_each(|p| names_in(&p.ty, &mut names));
                f.ret.iter().for_each(|r| names_in(r, &mut names));
                out.extend(without(names, &f.generics));
            }
            Item::Const(c) => ConstSig::of(c).ty.iter().for_each(|t| names_in(t, &mut out)),
            Item::Type(d) if d.public => {
                out.insert(d.name.name.clone());
            }
            _ => {}
        }
    }
    let mut queue: Vec<String> = out.iter().cloned().collect();
    while let Some(name) = queue.pop() {
        for item in &m.items {
            if let Item::Type(d) = item {
                if d.name.name == name {
                    queue.extend(fields(d).into_iter().filter(|n| out.insert(n.clone())));
                }
            }
        }
    }
    out
}

/// IMPORT-NAMES-1 (D-V2-246): a type an imported module names, which here is another type.
///
/// What a module gives others is written with ITS type names, and the module that imports it reads them with its own. So
/// where `lib` says `type Cb = fn() -> Unit ! {Write}` and gives a `Cb` away, and `main` has a `type Cb = fn() -> Unit`,
/// `main` took the effectful function for a pure one: `check` passed and `authority` showed nothing. (Running it was
/// refused: `run` flattens the modules and will not hold two of one name.) `mine` is what each name is here, `theirs` what
/// it is in the module that wrote it, and `given` the names it wrote. An actor's name and a foreign library's are types too,
/// each its own module's ([`handles`]).
pub(crate) fn clashing_name(
    (mine, my_module): (&HashMap<String, TypeDefId>, &Module),
    (theirs, their_module): (&HashMap<String, TypeDefId>, &Module),
    given: &std::collections::BTreeSet<String>,
) -> Option<String> {
    let (my_handles, their_handles) = (handles(my_module), handles(their_module));
    given
        .iter()
        .find(|n| {
            let two = matches!((mine.get(*n), theirs.get(*n)), (Some(a), Some(b)) if a != b);
            let here = mine.contains_key(*n) || my_handles.contains(n.as_str());
            two || (their_handles.contains(n.as_str()) && here) || (theirs.contains_key(*n) && my_handles.contains(n.as_str()))
        })
        .cloned()
}

/// The actors and the foreign libraries a module declares.
fn handles(m: &Module) -> HashSet<&str> {
    m.items
        .iter()
        .filter_map(|i| match i {
            Item::Actor(a) => Some(a.name.name.as_str()),
            Item::Foreign(f) => Some(f.name.name.as_str()),
            _ => None,
        })
        .collect()
}

/// What each name written in the fields of the types `m` declares means there (`DeclTable::field_names`).
pub(crate) fn field_names_of(
    m: &Module,
    own: impl Fn(&str) -> Option<TypeDefId>,
    view: &HashMap<String, TypeDefId>,
    into: &mut HashMap<(TypeDefId, String), TypeDefId>,
) {
    for item in &m.items {
        let Item::Type(d) = item else { continue };
        let Some(id) = own(&d.name.name) else { continue };
        let mut names = std::collections::BTreeSet::new();
        match &d.kind {
            TypeDeclKind::Record(fs) => fs.iter().for_each(|f| names_in(&f.ty, &mut names)),
            TypeDeclKind::Sum(vs) => vs.iter().flat_map(|v| &v.fields).for_each(|t| names_in(t, &mut names)),
            TypeDeclKind::Alias(t) => names_in(t, &mut names),
        }
        for n in names.into_iter().filter(|n| !d.generics.iter().any(|g| g.name == *n)) {
            if let Some(&means) = view.get(&n) {
                into.insert((id, n), means);
            }
        }
    }
}

pub(crate) fn clash(module: &str, other: &str, name: &str, span: delulu_diag::Span) -> delulu_diag::Diagnostic {
    delulu_diag::Diagnostic::error(
        "DL0302",
        format!(
            "`{name}` is one type in module `{module}` and another in `{other}`, which writes it in what `{module}` takes from \
             it: rename one of them"
        ),
    )
    .with_span(span, format!("`{other}` comes in here"))
}

/// The type a constant's value says by its spelling alone, for a constant that writes none (CONST-TYPE-1, D-V2-245). A
/// module is checked without its neighbours' bodies, so an imported constant with neither has no type there, and a use of
/// it was once given a fresh one: any type at all, a `! {Write}` function taken for a pure one among them.
pub fn evident_type(value: &delulu_syntax::ast::Expr) -> Option<TypeExpr> {
    use delulu_syntax::ast::{BinOp, Expr, Ident, LitKind, Path, UnOp};
    let named = |name: &str, args: Vec<TypeExpr>, span| TypeExpr::Named {
        path: Path { segs: vec![Ident { name: name.to_string(), span }] },
        args,
        span,
    };
    match value {
        Expr::Lit { kind, span, .. } => {
            let name = match kind {
                LitKind::Int(_) => "Int",
                LitKind::Float(_) => "Float",
                LitKind::Str(_) => "Str",
                LitKind::Bool(_) => "Bool",
            };
            Some(named(name, Vec::new(), *span))
        }
        Expr::Unary { op: UnOp::Neg | UnOp::Not | UnOp::BitNot, operand, .. } => evident_type(operand),
        Expr::Binary { op: BinOp::Interp, span, .. } => Some(named("Str", Vec::new(), *span)),
        Expr::Binary {
            op: BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::And | BinOp::Or,
            span,
            ..
        } => Some(named("Bool", Vec::new(), *span)),
        // Both sides of any other operator have the answer's type; a range is a list of its bounds'.
        Expr::Binary { op: BinOp::Range | BinOp::RangeInclusive, span, .. } => {
            Some(named("List", vec![named("Int", Vec::new(), *span)], *span))
        }
        Expr::Binary { lhs, rhs, .. } => evident_type(lhs).or_else(|| evident_type(rhs)),
        Expr::List { items, span, .. } => items.iter().find_map(evident_type).map(|t| named("List", vec![t], *span)),
        // A function constant touches no authority (`Checker::check_const_authority`), so one that writes no row has none.
        Expr::Lambda { params, ret: Some(ret), row, span, .. } => Some(TypeExpr::Fn {
            params: params.iter().map(|p| p.ty.clone()).collect(),
            ret: Some(Box::new(ret.clone())),
            row: row.clone(),
            span: *span,
        }),
        _ => None,
    }
}

/// One function declared inside a `foreign` block (spec §2). Kept so T-ForeignCall can re-lower
/// the signature at each `m.method(..)` call site.
#[derive(Clone, Debug)]
pub struct ForeignFnDef {
    pub name: String,
    pub params: Vec<Param>,
    pub ret: Option<TypeExpr>,
    pub span: delulu_diag::Span,
}

/// A resolved `foreign <abi> lib <name> { … }` block. `name` is both the nominal opaque handle
/// type (`Type::Foreign(name)`) and the logical grant name.
#[derive(Clone, Debug)]
pub struct ForeignDef {
    pub abi: String,
    pub name: String,
    pub fns: Vec<ForeignFnDef>,
}

/// One `be` behavior of an actor (Stage 7, spec §2). Behaviors return `Unit` structurally;
/// the row is what the SEND site's row must contain (T-Send, `{Async} ∪ row(beh)`).
#[derive(Clone, Debug)]
pub struct ActorBehavior {
    pub name: String,
    pub params: Vec<Param>,
    pub row: Option<RowExpr>,
    pub span: delulu_diag::Span,
}

/// A resolved `actor A { … }` declaration (Stage 7, spec §2). Shares the type namespace
/// (an actor name is a type name — `Type::Actor`).
#[derive(Clone, Debug)]
pub struct ActorDef {
    pub name: String,
    pub generics: Vec<String>,
    /// (name, declared type, mutable) — fields are actor-internal state, assigned in `new`.
    pub fields: Vec<(String, TypeExpr, bool)>,
    pub ctor_params: Vec<Param>,
    pub ctor_row: Option<RowExpr>,
    pub behaviors: Vec<ActorBehavior>,
    /// Sync methods — callable only from `self` (T-SyncMethod; the rcap pass enforces it).
    pub fns: Vec<FnSig>,
}

impl ActorDef {
    pub fn behavior(&self, name: &str) -> Option<&ActorBehavior> {
        self.behaviors.iter().find(|b| b.name == name)
    }
    pub fn sync_fn(&self, name: &str) -> Option<&FnSig> {
        self.fns.iter().find(|f| f.name == name)
    }
}

#[derive(Debug)]
pub struct DeclTable {
    pub types: Vec<TypeDef>,
    pub type_ix: HashMap<String, TypeDefId>,
    pub user_effects: HashSet<String>,
    pub fns: HashMap<String, FnSig>,
    pub consts: HashMap<String, ConstSig>,
    /// `foreign` blocks by lib name (spec §2). Each name is also an opaque `Type::Foreign`.
    pub foreigns: HashMap<String, ForeignDef>,
    /// `actor` declarations by name (Stage 7, spec §2) — also type-namespace citizens.
    pub actors: HashMap<String, ActorDef>,
    /// What a name written in a declared type's fields means where that type is declared, for each a module of a package
    /// declares: `(the type, the name)`. A module holds a value of a type whose fields name a type it cannot
    /// (FIELD-SCOPE-1, D-V2-249), and what such a value carries is asked all the same. Empty for a single file.
    pub field_names: std::rc::Rc<HashMap<(TypeDefId, String), TypeDefId>>,
    /// Insertion order of functions, for deterministic checking and reporting.
    pub fn_order: Vec<String>,
}

/// Lets a diagnostic name a record or sum instead of printing its table index (C12).
///
/// Indexing is deliberately fallible here where [`DeclTable::type_def`] panics: this runs while a
/// diagnostic is being formatted, and a compiler that panics *reporting* an error tells the author
/// nothing about the error they actually have.
impl crate::ty::TypeNames for DeclTable {
    fn type_name(&self, id: TypeDefId) -> Option<&str> {
        self.types.get(id.0 as usize).map(|d| d.name.as_str())
    }
}

impl DeclTable {
    /// This table's names, detached from it, for a result that outlives the table.
    pub fn type_names(&self) -> crate::ty::TypeNameList {
        crate::ty::TypeNameList(self.types.iter().map(|d| d.name.clone()).collect())
    }

    pub fn type_def(&self, id: TypeDefId) -> &TypeDef {
        &self.types[id.0 as usize]
    }

    /// TypeDefIds of the prelude sum types, so the checker can name them.
    pub fn io_err(&self) -> TypeDefId {
        self.type_ix["IoErr"]
    }
    pub fn net_err(&self) -> TypeDefId {
        self.type_ix["NetErr"]
    }
    /// `std.foreign` error sum (Stage 4, spec §8).
    pub fn foreign_err(&self) -> TypeDefId {
        self.type_ix["ForeignErr"]
    }
    /// `std.py` error record (Stage 4, spec §5.2).
    pub fn py_err(&self) -> TypeDefId {
        self.type_ix["PyErr"]
    }
    /// The actuation error sum (Stage 10, 10e — spec §5.1).
    pub fn actuate_err(&self) -> TypeDefId {
        self.type_ix["ActuateErr"]
    }
    /// The compute-dispatch error sum (Stage 10, 10h — spec §7.1).
    pub fn compute_err(&self) -> TypeDefId {
        self.type_ix["ComputeErr"]
    }

    /// The type a name written in the fields of `owner` means.
    pub fn type_in(&self, owner: TypeDefId, name: &str) -> Option<TypeDefId> {
        self.field_names.get(&(owner, name.to_string())).or_else(|| self.type_ix.get(name)).copied()
    }

    /// Is `name` a constructor of a type the program declares, whether or not it is the only one of that name? The
    /// interpreter and the WASM engine build a constructor wherever the program has one so named, so a function or a
    /// constant that shares the name is never what a call of it means (CTOR-SHADOW-2, D-V2-247).
    pub fn declares_ctor(&self, name: &str) -> bool {
        self.ctors_named(name).next().is_some()
    }

    /// Every type in this module's scope that has a constructor `name`, with the constructor's fields.
    ///
    /// In scope, because `types` is the whole package's (VISIBLE-CTOR-1, D-V2-248): a dependency's PRIVATE `type T =
    /// Wrap(Int) | E` made the application's call of its own `fn Wrap` a constructor's, and two modules that each had a
    /// `Fail` could neither of them write it.
    fn ctors_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = (TypeDefId, &'a Vec<TypeExpr>)> + 'a {
        self.types.iter().enumerate().filter_map(move |(i, def)| {
            let TypeDefKind::Sum(variants) = &def.kind else { return None };
            let (_, fields) = variants.iter().find(|(n, _)| n == name)?;
            let id = TypeDefId(i as u32);
            (self.type_ix.get(&def.name) == Some(&id)).then_some((id, fields))
        })
    }

    /// Resolve a bare constructor name to the UNIQUE sum type that declares it, with the variant's
    /// declared field types. `None` if no sum type has the constructor, or if more than one does —
    /// e.g. `Other` is a variant of both `IoErr` and `NetErr`, so bare `Other(..)` is ambiguous and
    /// must be disambiguated by the expected type (a later refinement), not synthesised here.
    pub fn variant_ctor(&self, ctor: &str) -> Option<(TypeDefId, Vec<TypeExpr>)> {
        let mut found = self.ctors_named(ctor);
        let (id, fields) = found.next()?;
        found.next().is_none().then(|| (id, fields.clone())) // more than one: ambiguous
    }
}

/// Build the declaration table (with prelude types) and collect resolution diagnostics.
pub fn resolve(module: &Module) -> (DeclTable, Vec<Diagnostic>) {
    let mut diags = Vec::new();
    let mut table = DeclTable {
        types: Vec::new(),
        type_ix: HashMap::new(),
        user_effects: HashSet::new(),
        fns: HashMap::new(),
        consts: HashMap::new(),
        foreigns: HashMap::new(),
        actors: HashMap::new(),
        field_names: Default::default(),
        fn_order: Vec::new(),
    };

    // Prelude sum types (Stage-1 stdlib surface, §11): IoErr, NetErr.
    register_prelude_type(&mut table, "IoErr", &[("NotFound", &[]), ("Denied", &[]), ("Other", &["Str"])]);
    register_prelude_type(&mut table, "NetErr", &[("Refused", &[]), ("Timeout", &[]), ("Other", &["Str"])]);
    // Stage-4 foreign stdlib surface (spec §8): `std.foreign.ForeignErr` (sum) and
    // `std.py.PyErr` (record). `ForeignPtr`/`PyObj` and the per-block lib handle `M` are
    // opaque `Type` variants, registered by `check.rs`, not TypeDef entries.
    register_prelude_type(
        &mut table,
        "ForeignErr",
        &[("NotGranted", &[]), ("SymbolMissing", &["Str"]), ("BadReturn", &["Str"]), ("Unavailable", &["Str"])],
    );
    register_prelude_record(&mut table, "PyErr", &[("kind", "Str"), ("message", "Str")]);
    // Stage-6 `std.plugin` surface (spec §4). `Grant`/`Limits` are ORDINARY records and
    // `PluginErr` an ordinary sum: they *describe* authority, they do not confer it — conferral
    // happens only at `load`, under the holder check. Being ordinary is the point: a program can
    // build, inspect, and narrow a Grant with no special powers at all.
    register_plugin_prelude(&mut table);
    // Stage 10 (10e): `ActuateErr` — appended LAST, mirroring `program.rs` exactly (the
    // two-paths order law).
    register_prelude_type(&mut table, "ActuateErr", &[("Envelope", &["Str"]), ("LeaseRevoked", &["Str"]), ("NoDevice", &[])]);
    // Stage 10 (10h, Track F): `ComputeErr` — appended after `ActuateErr` in BOTH paths, because
    // the order law pins every prelude type's id by position.
    register_prelude_type(
        &mut table,
        "ComputeErr",
        &[("KernelEnvelope", &["Str"]), ("UnknownKernel", &["Str"]), ("NoAdapter", &[])],
    );

    // First pass: type names (so signatures can forward-reference them).
    for item in &module.items {
        if let Item::Type(td) = item {
            if table.type_ix.contains_key(&td.name.name) {
                diags.push(dup("type", &td.name));
                continue;
            }
            // C23: a builtin type name is intercepted by `lower_type` before user scope, so
            // registering this definition would leave it permanently unreachable.
            if let Some(d) = shadows_a_builtin_type("type", &td.name) {
                diags.push(d);
                continue;
            }
            let id = TypeDefId(table.types.len() as u32);
            let kind = match &td.kind {
                TypeDeclKind::Record(fields) => {
                    TypeDefKind::Record(fields.iter().map(|f| (f.name.name.clone(), f.ty.clone())).collect())
                }
                TypeDeclKind::Sum(variants) => {
                    TypeDefKind::Sum(variants.iter().map(|v| (v.name.name.clone(), v.fields.clone())).collect())
                }
                TypeDeclKind::Alias(t) => TypeDefKind::Alias(t.clone()),
            };
            table.types.push(TypeDef { name: td.name.name.clone(), generics: gen_names(&td.generics), kind });
            table.type_ix.insert(td.name.name.clone(), id);
        }
    }

    // Effects.
    for item in &module.items {
        if let Item::Effect(ed) = item {
            // C23: a core effect name is resolved by `lower_row` before `user_effects`, so this
            // declaration would be inert — and effects are the authority axis.
            if let Some(d) = shadows_a_core_effect(&ed.name) {
                diags.push(d);
                continue;
            }
            if !table.user_effects.insert(ed.name.name.clone()) {
                diags.push(dup("effect", &ed.name));
            }
        }
    }

    // Foreign blocks (Stage 4, spec §2): each introduces a nominal opaque lib type `M` — sharing
    // the type namespace — plus the block's foreign functions (for T-ForeignCall).
    for item in &module.items {
        if let Item::Foreign(fd) = item {
            let name = fd.name.name.clone();
            if table.type_ix.contains_key(&name) || table.foreigns.contains_key(&name) {
                diags.push(dup("type", &fd.name));
                continue;
            }
            // C23: the lib name joins the TYPE namespace, and `lower_type` matches builtins first —
            // `foreign "c" lib Int` would produce a handle type no signature could ever name.
            if let Some(d) = shadows_a_builtin_type("foreign lib", &fd.name) {
                diags.push(d);
                continue;
            }
            let fns = fd
                .fns
                .iter()
                .map(|f| ForeignFnDef { name: f.name.name.clone(), params: f.params.clone(), ret: f.ret.clone(), span: f.span })
                .collect();
            table.foreigns.insert(name.clone(), ForeignDef { abi: fd.abi.clone(), name, fns });
        }
    }

    table.actors = actors_of(module, &table.type_ix, &table.foreigns, &mut diags);

    // Functions and consts (shared value namespace).
    for item in &module.items {
        match item {
            Item::Fn(f) => {
                if let Some(d) = refused_value_name("function", &f.name) {
                    diags.push(d);
                    continue;
                }
                if table.fns.contains_key(&f.name.name) || table.consts.contains_key(&f.name.name) {
                    diags.push(dup("value", &f.name));
                    continue;
                }
                let generics = gen_names(&f.generics);
                let (gkinds, mut gdiags) = classify_generics(&generics, f);
                diags.append(&mut gdiags);
                table.fn_order.push(f.name.name.clone());
                table.fns.insert(
                    f.name.name.clone(),
                    FnSig {
                        name: f.name.name.clone(),
                        public: f.public,
                        generics,
                        gkinds,
                        params: f.params.clone(),
                        ret: f.ret.clone(),
                        row: f.row.clone(),
                    },
                );
            }
            Item::Const(c) => {
                if let Some(d) = refused_value_name("constant", &c.name) {
                    diags.push(d);
                    continue;
                }
                if table.fns.contains_key(&c.name.name) || table.consts.contains_key(&c.name.name) {
                    diags.push(dup("value", &c.name));
                    continue;
                }
                table.consts.insert(c.name.name.clone(), ConstSig::of(c));
            }
            _ => {}
        }
    }

    (table, diags)
}

fn register_prelude_type(table: &mut DeclTable, name: &str, variants: &[(&str, &[&str])]) {
    let id = TypeDefId(table.types.len() as u32);
    let vs = variants
        .iter()
        .map(|(vn, fields)| {
            let ftys = fields
                .iter()
                .map(|f| TypeExpr::Named {
                    path: Path { segs: vec![Ident { name: (*f).to_string(), span: dummy_span() }] },
                    args: vec![],
                    span: dummy_span(),
                })
                .collect();
            ((*vn).to_string(), ftys)
        })
        .collect();
    table.types.push(TypeDef { name: name.to_string(), generics: vec![], kind: TypeDefKind::Sum(vs) });
    table.type_ix.insert(name.to_string(), id);
}

/// Register the `std.plugin` prelude (spec §4): `Limits`, `Grant`, `PluginErr`. Shared by the
/// single-module (`resolve`) and whole-program (`program::push_prelude`) paths so a `TypeDefId`
/// means the same thing on both.
pub(crate) fn register_plugin_prelude(table: &mut DeclTable) {
    register_prelude_record(table, "Limits", &[("fuel", "Int"), ("mem_mb", "Int"), ("wall_ms", "Int")]);
    // `Grant` carries List[Str] scope dimensions plus a nested `Limits` and `require_signed`.
    let id = TypeDefId(table.types.len() as u32);
    table.types.push(TypeDef {
        name: "Grant".to_string(),
        generics: vec![],
        kind: TypeDefKind::Record(vec![
            ("effects".to_string(), list_of_str()),
            ("fs_read".to_string(), list_of_str()),
            ("fs_write".to_string(), list_of_str()),
            ("net".to_string(), list_of_str()),
            ("secrets".to_string(), list_of_str()),
            ("declassify".to_string(), list_of_str()),
            ("limits".to_string(), named("Limits")),
            ("require_signed".to_string(), named("Bool")),
        ]),
    });
    table.type_ix.insert("Grant".to_string(), id);
    register_prelude_type(
        table,
        "PluginErr",
        &[
            ("NotGranted", &["Str"]),
            ("VerifyFailed", &["Str"]),
            ("BadArtifact", &["Str"]),
            ("Revoked", &["Int"]),
            ("LimitExceeded", &["Str"]),
            ("ApiMismatch", &["Str"]),
        ],
    );
}

pub(crate) fn named(name: &str) -> TypeExpr {
    TypeExpr::Named {
        path: Path { segs: vec![Ident { name: name.to_string(), span: dummy_span() }] },
        args: vec![],
        span: dummy_span(),
    }
}

pub(crate) fn list_of_str() -> TypeExpr {
    TypeExpr::Named {
        path: Path { segs: vec![Ident { name: "List".to_string(), span: dummy_span() }] },
        args: vec![named("Str")],
        span: dummy_span(),
    }
}

fn register_prelude_record(table: &mut DeclTable, name: &str, fields: &[(&str, &str)]) {
    let id = TypeDefId(table.types.len() as u32);
    let fs = fields
        .iter()
        .map(|(fname, fty)| {
            (
                (*fname).to_string(),
                TypeExpr::Named {
                    path: Path { segs: vec![Ident { name: (*fty).to_string(), span: dummy_span() }] },
                    args: vec![],
                    span: dummy_span(),
                },
            )
        })
        .collect();
    table.types.push(TypeDef { name: name.to_string(), generics: vec![], kind: TypeDefKind::Record(fs) });
    table.type_ix.insert(name.to_string(), id);
}

fn dummy_span() -> delulu_diag::Span {
    delulu_diag::Span::new(u32::MAX, 0, 0)
}

fn gen_names(gs: &[Ident]) -> Vec<String> {
    gs.iter().map(|g| g.name.clone()).collect()
}

fn dup(what: &str, name: &Ident) -> Diagnostic {
    Diagnostic::error("DL0302", format!("duplicate {what} definition `{}`", name.name)).with_span(name.span, "already defined")
}

/// Refuse a declaration that reuses a prelude builtin's name (DL0302).
///
/// Builtins are resolved at the CALL site before user scope, so without this the declaration
/// was accepted and then never called: every call went to the builtin. The author saw a type
/// error at some *other* line, mentioning a type they never wrote (`Option` for a function they
/// declared as returning `Result`), with nothing anywhere naming the collision. That is the
/// worst shape a diagnostic can take — correct, distant, and about the wrong thing.
///
/// Refusing is the right resolution rather than letting the user's definition win: a call would
/// otherwise mean different things depending on which module it appears in. See
/// `HARDENING_CAMPAIGN.md` C11.
///
/// A constructor of the prelude's own types (`NotFound`, `Timeout`, …) is refused for the same reason (CTOR-SHADOW-2,
/// D-V2-247): the checker takes `Timeout()` for `NetErr`'s, whatever function has the name, and the interpreter ran the
/// function, so an actor was started from a program `authority` called pure.
pub(crate) fn refused_value_name(what: &str, name: &Ident) -> Option<Diagnostic> {
    if let Some(ty) = prelude_ctors().get(&name.name) {
        return Some(
            Diagnostic::error("DL0302", format!("`{}` is a constructor of `{ty}` and cannot be the name of a {what}", name.name))
                .with_span(name.span, "a use of this name means the constructor: rename it"),
        );
    }
    shadows_a_builtin(what, name)
}

/// How many types the prelude declares: the first numbers of every module's table (`TypeDefId`), the same types in each.
pub fn prelude_types() -> usize {
    static COUNT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *COUNT.get_or_init(|| {
        let mut prelude = Vec::new();
        crate::program::push_prelude(&mut prelude);
        prelude.len()
    })
}

/// Each constructor of the prelude's sum types, and one type that has it. Read from the prelude itself.
fn prelude_ctors() -> &'static HashMap<String, String> {
    static CTORS: std::sync::OnceLock<HashMap<String, String>> = std::sync::OnceLock::new();
    CTORS.get_or_init(|| {
        let mut prelude = Vec::new();
        crate::program::push_prelude(&mut prelude);
        let sums = prelude.iter().filter_map(|d| match &d.kind {
            TypeDefKind::Sum(variants) => Some((d, variants)),
            _ => None,
        });
        sums.flat_map(|(d, vs)| vs.iter().map(|(v, _)| (v.clone(), d.name.clone()))).collect()
    })
}

fn shadows_a_builtin(what: &str, name: &Ident) -> Option<Diagnostic> {
    if !crate::check::PRELUDE_BUILTINS.contains(&name.name.as_str()) {
        return None;
    }
    Some(
        Diagnostic::error("DL0302", format!("`{}` is a prelude builtin and cannot be redefined as a {what}", name.name))
            .with_span(
                name.span,
                "calls resolve to the builtin before user scope, so this definition would never be called — rename it",
            ),
    )
}

/// Refuse a type/actor/foreign-lib declaration that reuses a builtin TYPE name (DL0302, C23).
///
/// The type resolver matches `Int`, `Root`, `Cap`, `Secret`, … before it searches user scope, so
/// such a declaration is not merely shadowed — it is *inert*. Accepting it means a source file can
/// state `type Cap = Int` and be read, reasonably, as evidence that `Cap[FsRead]` denotes something
/// the author defined. The declaration must fail where it is written.
///
/// Sibling of [`shadows_a_builtin`] (C11, the value namespace); same code, same reasoning, same
/// resolution — refuse rather than pick a winner, because either winner makes one name mean two
/// things depending on where it is read.
pub(crate) fn shadows_a_builtin_type(what: &str, name: &Ident) -> Option<Diagnostic> {
    if !crate::check::PRELUDE_TYPES.contains(&name.name.as_str()) {
        return None;
    }
    Some(Diagnostic::error("DL0302", format!("`{}` is a builtin type and cannot be redefined as a {what}", name.name)).with_span(
        name.span,
        "types resolve to the builtin before user scope, so this definition would never take effect — rename it",
    ))
}

/// Refuse an `effect` declaration that reuses a CORE effect name (DL0302, C23).
///
/// `lower_row` resolves core effects before `user_effects`, so `effect Write` was inert in exactly
/// the way [`shadows_a_builtin_type`] describes — with the added hazard that effects are the
/// authority axis: the author believes they declared something private, while every `! {Write}` in
/// the module continues to mean the effect that reaches the filesystem and the console.
pub(crate) fn shadows_a_core_effect(name: &Ident) -> Option<Diagnostic> {
    if !crate::check::CORE_EFFECT_NAMES.contains(&name.name.as_str()) {
        return None;
    }
    Some(Diagnostic::error("DL0302", format!("`{}` is a core effect and cannot be redeclared", name.name)).with_span(
        name.span,
        "rows resolve core effects before user effects, so this declaration would never take effect — rename it",
    ))
}

/// Classify a function's generics (DL0410 if a name is used as both a type and a row).
pub fn classify_generics(generics: &[String], f: &FnDecl) -> (HashMap<String, GKind>, Vec<Diagnostic>) {
    let gset: HashSet<String> = generics.iter().cloned().collect();
    let mut type_used = HashSet::new();
    let mut row_used = HashSet::new();

    for p in &f.params {
        walk_type(&p.ty, &gset, &mut type_used, &mut row_used);
    }
    if let Some(ret) = &f.ret {
        walk_type(ret, &gset, &mut type_used, &mut row_used);
    }
    if let Some(row) = &f.row {
        walk_row(row, &gset, &mut row_used);
    }

    let mut kinds = HashMap::new();
    let mut diags = Vec::new();
    for g in generics {
        let as_type = type_used.contains(g);
        let as_row = row_used.contains(g);
        if as_type && as_row {
            diags.push(
                Diagnostic::error("DL0410", format!("generic `{g}` is used as both a type and an effect row"))
                    .with_span(f.name.span, "declared here"),
            );
            kinds.insert(g.clone(), GKind::Type);
        } else if as_row {
            kinds.insert(g.clone(), GKind::Row);
        } else {
            // Default to Type (unused generics are harmless).
            kinds.insert(g.clone(), GKind::Type);
        }
    }
    (kinds, diags)
}

fn walk_type(t: &TypeExpr, gset: &HashSet<String>, type_used: &mut HashSet<String>, row_used: &mut HashSet<String>) {
    match t {
        TypeExpr::Named { path, args, .. } => {
            if path.segs.len() == 1 && args.is_empty() && gset.contains(&path.segs[0].name) {
                type_used.insert(path.segs[0].name.clone());
            }
            for a in args {
                walk_type(a, gset, type_used, row_used);
            }
        }
        TypeExpr::Fn { params, ret, row, .. } => {
            for p in params {
                walk_type(p, gset, type_used, row_used);
            }
            if let Some(r) = ret {
                walk_type(r, gset, type_used, row_used);
            }
            if let Some(row) = row {
                walk_row(row, gset, row_used);
            }
        }
        TypeExpr::Rcap { inner, .. } => walk_type(inner, gset, type_used, row_used),
    }
}

fn walk_row(r: &RowExpr, gset: &HashSet<String>, row_used: &mut HashSet<String>) {
    if let Some(tail) = &r.tail {
        if gset.contains(&tail.name) {
            row_used.insert(tail.name.clone());
        }
    }
}

/// The `std.actors` stdlib source (Stage 7, spec §8): `Promise[T, e]` — a library ACTOR,
/// not a language feature. `T` must be sendable (`val`-carried, written at every use);
/// `e` is the row the stored callbacks may perform: it binds at `then` sites through the
/// callback argument (the R-4 law applied to a stdlib actor — the send site of `then`
/// carries `{Async} ∪ e`), while `fulfill` — which cannot constrain `e` from any argument
/// — contributes only `{Async}` at its send sites (the spec's own accounting: "row e joins
/// THEN's send row"). First fulfill wins; later ones are dropped and counted.
pub const STD_ACTORS_SRC: &str = "module std.actors
actor Promise[T, e] {
  var value: Option[T]
  var callbacks: List[fn(val T) -> Unit ! e]
  var dropped_fulfills: Int
  new() {
    self.value = None
    self.callbacks = []
    self.dropped_fulfills = 0
  }
  be fulfill(v: val T) ! e {
    match self.value {
      Some(old) => { self.dropped_fulfills = self.dropped_fulfills + 1 },
      None => {
        self.value = Some(v)
        var i = 0
        while i < self.callbacks.len() {
          match self.callbacks.get(i) {
            Some(f) => f(v),
            None => { }
          }
          i = i + 1
        }
        self.callbacks = []
      }
    }
  }
  be then(f: val fn(val T) -> Unit ! e) ! e {
    match self.value {
      Some(v2) => f(v2),
      None => { push(self.callbacks, f) }
    }
  }
}
";

/// The actors a module may name: its own and `std.actors`' `Promise`. A single file's and a package's alike: a package's
/// module had none, so its `spawn` was refused as unknown and an actor nobody spawned was never checked (PKG-ACTORS-1,
/// D-V2-249).
pub(crate) fn actors_of(
    module: &Module,
    type_ix: &HashMap<String, TypeDefId>,
    foreigns: &HashMap<String, ForeignDef>,
    diags: &mut Vec<Diagnostic>,
) -> HashMap<String, ActorDef> {
    let mut actors = HashMap::new();
    // `std.actors` (Stage 7 phase 7j, spec §8): the stdlib Promise actor, written in
    // DeluluLang and injected as a PRELUDE actor wherever actors exist (v0.7 actors are
    // single-module; a source-level `import std.actors` lands with multi-module actors,
    // build-order §5). Registered before user actors so a user `actor Promise` is a dup.
    {
        let (std_mod, std_diags) = delulu_syntax::parse_file(u32::MAX, STD_ACTORS_SRC);
        debug_assert!(!std_diags.iter().any(|d| d.is_error()), "std.actors must parse clean: {std_diags:?}");
        for item in &std_mod.items {
            if let Item::Actor(a) = item {
                actors.insert(a.name.name.clone(), actor_def_of(a));
            }
        }
    }

    // Actors (Stage 7, spec §2): the actor name joins the TYPE namespace (`Type::Actor`).
    for item in &module.items {
        if let Item::Actor(a) = item {
            let name = a.name.name.clone();
            if type_ix.contains_key(&name) || foreigns.contains_key(&name) || actors.contains_key(&name) {
                diags.push(dup("type", &a.name));
                continue;
            }
            // C23: the actor name joins the TYPE namespace too, and is matched after the builtins.
            if let Some(d) = shadows_a_builtin_type("actor", &a.name) {
                diags.push(d);
                continue;
            }
            actors.insert(name, actor_def_of(a));
        }
    }
    actors
}

/// The members of `actors` as callees, each owned by `module`, so a call chain crosses into them.
pub(crate) fn actor_members(actors: &HashMap<String, ActorDef>) -> Vec<String> {
    let mut out = Vec::new();
    for (name, a) in actors {
        out.push(format!("{name}.new"));
        out.extend(a.behaviors.iter().map(|b| format!("{name}.{}", b.name)));
        out.extend(a.fns.iter().map(|f| format!("{name}.{}", f.name)));
    }
    out
}

/// Build the resolved [`ActorDef`] for one `actor` declaration (shared by user actors and
/// the injected `std.actors` prelude).
fn actor_def_of(a: &ActorDecl) -> ActorDef {
    ActorDef {
        name: a.name.name.clone(),
        generics: gen_names(&a.generics),
        fields: a.fields.iter().map(|fd| (fd.name.name.clone(), fd.ty.clone(), fd.mutable)).collect(),
        ctor_params: a.ctor.params.clone(),
        ctor_row: a.ctor.row.clone(),
        behaviors: a
            .behaviors
            .iter()
            .map(|b| ActorBehavior { name: b.name.name.clone(), params: b.params.clone(), row: b.row.clone(), span: b.span })
            .collect(),
        fns: a
            .fns
            .iter()
            .map(|f| FnSig {
                name: f.name.name.clone(),
                public: false,
                generics: gen_names(&f.generics),
                gkinds: HashMap::new(),
                params: f.params.clone(),
                ret: f.ret.clone(),
                row: f.row.clone(),
            })
            .collect(),
    }
}
