//! What a program's `main` says about how the run went (DL0909, D-V2-241).
//!
//! A `main` that returns `Result[T, E]` ends the run one of two ways. `Ok` is success. `Err(e)` is the program saying it
//! failed, and until D-V2-241 both engines dropped it: the run printed nothing and exited 0. Both engines, and the
//! sandbox's guest, now report it as DL0909 and exit 1.
//!
//! This is the one place that decides whether `main` answers a `Result` and whether its error may be shown, read from the
//! module alone, because the interpreter and the WASM code generator are each given the module and must say the same.

use std::collections::HashSet;

use delulu_syntax::ast::{Item, Module, TypeDeclKind, TypeExpr};

/// `None` when `main` does not answer a `Result` (or there is no `main`): nothing it returns is an error. Otherwise
/// whether the error's TYPE may be shown. An error that can hold a secret, a capability or any other value `str` refuses
/// is reported without its contents, whichever value it holds this time: the type decides, so the two engines agree.
pub fn main_error_shown(module: &Module) -> Option<bool> {
    let main = module.items.iter().find_map(|it| match it {
        Item::Fn(f) if f.name.name == "main" => Some(f),
        _ => None,
    })?;
    let error = result_error(main.ret.as_ref()?, module, &mut HashSet::new())?;
    Some(!holds_opaque(&error, module, &HashSet::new(), &mut HashSet::new()))
}

/// The one-segment name and arguments of a named type, under any reference capability.
fn named(t: &TypeExpr) -> Option<(&str, &[TypeExpr])> {
    match t.core() {
        TypeExpr::Named { path, args, .. } if path.segs.len() == 1 => Some((path.segs[0].name.as_str(), args)),
        _ => None,
    }
}

/// `E`, when `t` is `Result[T, E]` or an alias of one.
fn result_error(t: &TypeExpr, module: &Module, seen: &mut HashSet<String>) -> Option<TypeExpr> {
    let (name, args) = named(t)?;
    if name == "Result" {
        return args.get(1).cloned();
    }
    // An alias of itself is refused by the checker; `seen` keeps this walk finite on a module nobody checked.
    if !seen.insert(name.to_string()) {
        return None;
    }
    module.items.iter().find_map(|it| match it {
        Item::Type(d) if d.name.name == name && d.generics.len() == args.len() => match &d.kind {
            // `type Outcome[T] = Result[T, Str]`: its parameters stand for the arguments written.
            TypeDeclKind::Alias(inner) => {
                let given: Vec<(&str, &TypeExpr)> = d.generics.iter().map(|g| g.name.as_str()).zip(args).collect();
                result_error(&substitute(inner, &given), module, seen)
            }
            _ => None,
        },
        _ => None,
    })
}

/// `t` with each type parameter in `given` replaced by what was written for it.
fn substitute(t: &TypeExpr, given: &[(&str, &TypeExpr)]) -> TypeExpr {
    match t {
        TypeExpr::Named { path, args, span } => {
            if let ([seg], true) = (path.segs.as_slice(), args.is_empty()) {
                if let Some((_, arg)) = given.iter().find(|(name, _)| *name == seg.name) {
                    return (*arg).clone();
                }
            }
            TypeExpr::Named { path: path.clone(), args: args.iter().map(|a| substitute(a, given)).collect(), span: *span }
        }
        TypeExpr::Rcap { rcap, inner, span } => {
            TypeExpr::Rcap { rcap: *rcap, inner: Box::new(substitute(inner, given)), span: *span }
        }
        // A function is hidden wherever it stands (`holds_opaque`), so what it names does not matter.
        TypeExpr::Fn { .. } => t.clone(),
    }
}

/// Can a value of type `t` hold something `str` refuses? A name this walk does not know counts as one: the answer decides
/// what is printed, so not knowing is never a yes. `params` are the type parameters of the declaration being read, each
/// answered for by the argument written for it.
fn holds_opaque(t: &TypeExpr, module: &Module, params: &HashSet<&str>, seen: &mut HashSet<String>) -> bool {
    let Some((name, args)) = named(t) else { return true };
    if params.contains(name) {
        return false;
    }
    if args.iter().any(|a| holds_opaque(a, module, params, seen)) {
        return true;
    }
    if matches!(name, "Int" | "Float" | "Bool" | "Str" | "Unit" | "List" | "Option" | "Result" | "Map") {
        return false;
    }
    if PRELUDE_ERRORS.contains(&name) && !module.items.iter().any(|it| matches!(it, Item::Type(d) if d.name.name == name)) {
        return false;
    }
    if !seen.insert(name.to_string()) {
        return false; // already being read: a recursive type adds nothing new
    }
    let decl = module.items.iter().find_map(|it| match it {
        Item::Type(d) if d.name.name == name => Some(d),
        _ => None,
    });
    let Some(decl) = decl else { return true };
    let params: HashSet<&str> = decl.generics.iter().map(|g| g.name.as_str()).collect();
    match &decl.kind {
        TypeDeclKind::Record(fields) => fields.iter().any(|f| holds_opaque(&f.ty, module, &params, seen)),
        TypeDeclKind::Sum(variants) => variants.iter().any(|v| v.fields.iter().any(|f| holds_opaque(f, module, &params, seen))),
        TypeDeclKind::Alias(inner) => holds_opaque(inner, module, &params, seen),
    }
}

/// The error types the prelude declares, each a sum of plain data.
const PRELUDE_ERRORS: &[&str] = &["IoErr", "NetErr", "ForeignErr", "PyErr", "PluginErr", "ActuateErr", "ComputeErr"];
