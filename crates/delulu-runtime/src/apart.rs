//! A function run apart from everything it captured (SECRET-KEEP-1, D-V2-250).
//!
//! `Secret.map` hands its function the plaintext. An empty effect row says that the function performs no effect; it does not
//! say that it keeps no copy, and a copy kept in a captured list, a captured variable, a record's function or a constant was
//! printed by a program whose report named no `Declassify`. The checker refuses the functions it can see doing so (DL0603),
//! and what it sees rests on the `val` of a value, which has known gaps (RW 2.56). So the run does not rest on it: the
//! function works on a copy of everything it can reach that anything could write, and the copy is dropped with the call. All
//! that leaves is the function's answer, which is a `Secret`.
//!
//! What cannot be written is shared, not copied: numbers, strings, capabilities, handles, and constants that hold no
//! function with a captured value of its own.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::actors::captured_scopes;
use crate::interp::Home;
use crate::value::{Closure, Env, Scope, Value, VariantFields};

/// A cell of the copy still to be filled from the one it copies.
enum Fill {
    List(Rc<RefCell<Vec<Value>>>, Rc<RefCell<Vec<Value>>>),
    Map(MapCell, MapCell),
    Record(FieldCell, FieldCell),
    Scope(Vec<(String, Value)>, Env),
}
type MapCell = Rc<RefCell<std::collections::BTreeMap<crate::value::MapKey, Value>>>;
type FieldCell = Rc<RefCell<Vec<(String, Value)>>>;

enum Step {
    Copy(Value),
    /// The last `n` copied are this variant's fields.
    Variant(Rc<str>, usize),
}

#[derive(Default)]
struct Apart {
    /// Each cell and closure copied so far, by its address: one met twice is one in the copy too.
    met: HashMap<usize, Value>,
    /// Each module's names, with constants of their own where that matters.
    homes: Vec<(Rc<Home>, Rc<Home>)>,
    fill: Vec<Fill>,
}

fn addr<T: ?Sized>(rc: &Rc<T>) -> usize {
    Rc::as_ptr(rc) as *const () as usize
}

/// `clo`, sharing nothing that can be written. `here` is the module a closure that names none belongs to.
pub(crate) fn closure_apart(clo: &Rc<Closure>, here: &Rc<Home>) -> Rc<Closure> {
    let mut a = Apart::default();
    let Value::Closure(copy) = a.copy(&Value::Closure(Rc::clone(clo)), here) else { unreachable!("a closure's copy is one") };
    while let Some(next) = a.fill.pop() {
        match next {
            Fill::List(from, to) => {
                let parts: Vec<Value> = from.borrow().iter().map(|v| a.copy(v, here)).collect();
                *to.borrow_mut() = parts;
            }
            Fill::Map(from, to) => {
                let parts = from.borrow().iter().map(|(k, v)| (k.clone(), a.copy(v, here))).collect();
                *to.borrow_mut() = parts;
            }
            Fill::Record(from, to) => {
                let parts = from.borrow().iter().map(|(n, v)| (n.clone(), a.copy(v, here))).collect();
                *to.borrow_mut() = parts;
            }
            Fill::Scope(vars, to) => {
                for (n, v) in vars {
                    let v = a.copy(&v, here);
                    to.define(&n, v);
                }
            }
        }
    }
    copy
}

impl Apart {
    /// Copy `v`. A cell is made empty and filled later, so only variants, which cannot be, are built from the inside out, on
    /// a list of steps rather than the stack (DATA-DEPTH-2).
    fn copy(&mut self, v: &Value, here: &Rc<Home>) -> Value {
        let mut work = vec![Step::Copy(v.clone())];
        let mut done: Vec<Value> = Vec::new();
        while let Some(step) = work.pop() {
            let v = match step {
                Step::Copy(v) => v,
                Step::Variant(name, n) => {
                    let fields = done.split_off(done.len() - n);
                    done.push(Value::Variant { name, fields: VariantFields::new(fields) });
                    continue;
                }
            };
            let at = match &v {
                Value::List(c) => addr(c),
                Value::Map(c) => addr(c),
                Value::Record { fields, .. } => addr(fields),
                Value::Closure(c) => addr(c),
                Value::Variant { name, fields } => {
                    work.push(Step::Variant(name.clone(), fields.len()));
                    work.extend(fields.iter().rev().cloned().map(Step::Copy));
                    continue;
                }
                _ => {
                    done.push(v);
                    continue;
                }
            };
            if let Some(copy) = self.met.get(&at) {
                done.push(copy.clone());
                continue;
            }
            let copy = match &v {
                Value::List(from) => {
                    let to = Rc::new(RefCell::new(Vec::new()));
                    self.fill.push(Fill::List(from.clone(), to.clone()));
                    Value::List(to)
                }
                Value::Map(from) => {
                    let to = Rc::new(RefCell::new(Default::default()));
                    self.fill.push(Fill::Map(from.clone(), to.clone()));
                    Value::Map(to)
                }
                Value::Record { name, fields: from } => {
                    let to = Rc::new(RefCell::new(Vec::new()));
                    self.fill.push(Fill::Record(from.clone(), to.clone()));
                    Value::Record { name: name.clone(), fields: to }
                }
                Value::Closure(c) => {
                    let home = self.home(c.home.as_ref().unwrap_or(here));
                    let env = Scope::child(home.globals());
                    self.fill.push(Fill::Scope(captured_scopes(c).into_iter().flatten().collect(), env.clone()));
                    Value::Closure(Rc::new(Closure { params: c.params.clone(), body: c.body.clone(), env, home: Some(home) }))
                }
                _ => unreachable!("every value without a cell was copied above"),
            };
            self.met.insert(at, copy.clone());
            done.push(copy);
        }
        done.pop().expect("one value was copied")
    }

    /// The module `home`, its constants copied when one holds a function that could keep something.
    fn home(&mut self, home: &Rc<Home>) -> Rc<Home> {
        if let Some((_, copy)) = self.homes.iter().find(|(from, _)| Rc::ptr_eq(from, home)) {
            return Rc::clone(copy);
        }
        if !home.constants_can_keep() {
            self.homes.push((Rc::clone(home), Rc::clone(home)));
            return Rc::clone(home);
        }
        let globals = Scope::root();
        let copy = Rc::new(home.with_globals(globals.clone()));
        self.homes.push((Rc::clone(home), Rc::clone(&copy)));
        let vars = home.globals().names().into_iter().filter_map(|n| home.globals().get_here(&n).map(|v| (n, v))).collect();
        self.fill.push(Fill::Scope(vars, globals));
        copy
    }
}

/// Does `v` hold a function with a captured value of its own: one that could remember between calls?
pub(crate) fn holds_a_keeper(v: &Value) -> bool {
    let mut met = std::collections::HashSet::new();
    let mut work = vec![v.clone()];
    while let Some(v) = work.pop() {
        match &v {
            Value::List(c) if met.insert(addr(c)) => work.extend(c.borrow().iter().cloned()),
            Value::Map(c) if met.insert(addr(c)) => work.extend(c.borrow().values().cloned()),
            Value::Record { fields, .. } if met.insert(addr(fields)) => {
                work.extend(fields.borrow().iter().map(|(_, v)| v.clone()))
            }
            Value::Variant { fields, .. } => work.extend(fields.iter().cloned()),
            Value::Closure(c) if captured_scopes(c).iter().any(|s| !s.is_empty()) => return true,
            _ => {}
        }
    }
    false
}
