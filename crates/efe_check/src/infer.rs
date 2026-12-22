//! Element-type inference.
//!
//! An unsuffixed literal's element type, a dimension read as a value, and a
//! callee's dtype variable at one call are inference variables ([`Dt::Var`]).
//! Unification solves them; whatever is still open when a `let` binds it, or
//! when checking ends, takes its default.
//!
//! # Kinds
//!
//! Each variable has a [`Kind`], what it may still become. A `where` bound
//! gives a callee's dtype variable its kind at each call (`float` is
//! [`Kind::Float`], `int` [`Kind::Int`], `number` [`Kind::Number`]).
//!
//! | Kind | Comes from | May become | Default |
//! |------|------------|------------|---------|
//! | [`Kind::Number`] | an integer literal, a size, `where E: number` | any number type | `i64` |
//! | [`Kind::Float`] | a float literal, `where E: float` | a float type | `f32` |
//! | [`Kind::Int`] | `where E: int`, a `for` variable | an integer type | `i64` |
//! | [`Kind::Any`] | an unbounded dtype variable | any element type | unknown |
//!
//! Joining two variables keeps the stricter kind: `Number` with `Float` is
//! `Float`, and `Any` with anything is the other. That is how `2 * 0.5` becomes
//! a float, and how `x * 2` takes `x`'s dtype. `Float` with `Int` is a clash.
//!
//! # The function's own dtype variables
//!
//! Inside a generic function, its dtype variable `E` is [`Dt::Param`]: one
//! fixed but unknown type. A variable may become `E` only if every type `E`
//! might be is one the variable allows, and that is what `E`'s bound promises
//! ([`Infer::bound_param`]). So in `fn half(x: tensor[E; N]) -> tensor[E; N]
//! where E: float { x * 0.5 }` the literal `0.5` may become `E`, and without
//! the bound it may not: `E` could be an integer or `bool`.
//!
//! The variables form a union-find forest; `find` compresses paths with a loop,
//! not recursion.

use std::collections::HashMap;

use efe_parser::{BoundKind, ElemType};
use efe_resolve::DefId;

use crate::ty::{Dt, f32_ty, i64_ty, is_float, is_int};

/// What an open variable may still become.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Any number type: an integer literal, a size, or `where E: number`.
    Number,
    /// A float type: a float literal, or `where E: float`.
    Float,
    /// An integer type: `where E: int`, or a `for` loop's variable.
    Int,
    /// Any element type: an unbounded dtype variable.
    Any,
}

impl Kind {
    /// The kind a `where` bound gives a dtype variable; [`Kind::Any`] without
    /// one.
    #[must_use]
    pub fn of_bound(bound: Option<BoundKind>) -> Self {
        match bound {
            Some(BoundKind::Float) => Self::Float,
            Some(BoundKind::Int) => Self::Int,
            Some(BoundKind::Number) => Self::Number,
            // `eq` and `key` bound type variables, not element types.
            Some(BoundKind::Eq | BoundKind::Key) | None => Self::Any,
        }
    }

    /// The bound that gives this kind, for a hint (`where E: float`).
    #[must_use]
    pub fn bound_name(self) -> Option<&'static str> {
        match self {
            Self::Number => Some("number"),
            Self::Float => Some("float"),
            Self::Int => Some("int"),
            Self::Any => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Var {
    parent: u32,
    kind: Kind,
    bound: Option<Dt>,
    /// A tensor literal has this variable's literals beside an item of
    /// unknown type (see [`Infer::loosen`]).
    loose: bool,
}

/// The inference variables of one check.
#[derive(Debug, Default)]
pub struct Infer {
    vars: Vec<Var>,
    /// What each dtype variable of a checked function is known to be, from
    /// its `where` bound. Missing means unbounded ([`Kind::Any`]).
    params: HashMap<DefId, Kind>,
}

/// Two element types that can't be the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clash;

impl Infer {
    /// A new open variable.
    pub fn fresh(&mut self, kind: Kind) -> Dt {
        let n = u32::try_from(self.vars.len()).unwrap_or(u32::MAX);
        self.vars.push(Var {
            parent: n,
            kind,
            bound: None,
            loose: false,
        });
        Dt::Var(n)
    }

    /// Notes that the open variable `dt` types a tensor literal that also has
    /// an item of unknown type. A context still settles it, and the literal
    /// then converts its items to that type; without one, only the untyped
    /// literals among them are known to be weak numbers.
    pub fn loosen(&mut self, dt: Dt) {
        if let Dt::Var(v) = self.resolve(dt) {
            self.vars[v as usize].loose = true;
        }
    }

    /// True if [`Infer::loosen`] was told of the open variable `dt`, or of one
    /// it was joined with.
    pub fn is_loose(&mut self, dt: Dt) -> bool {
        match self.resolve(dt) {
            Dt::Var(v) => self.vars[v as usize].loose,
            _ => false,
        }
    }

    /// Records the bound of a function's dtype variable `param`, which its
    /// body sees as [`Dt::Param`].
    pub fn bound_param(&mut self, param: DefId, kind: Kind) {
        self.params.insert(param, kind);
    }

    /// What the dtype variable `param` is known to be.
    #[must_use]
    pub fn param_kind(&self, param: DefId) -> Kind {
        self.params.get(&param).copied().unwrap_or(Kind::Any)
    }

    /// True if a variable of `kind` may become `e`.
    #[must_use]
    pub fn admits(kind: Kind, e: ElemType) -> bool {
        admits(kind, e)
    }

    /// True if `param`'s bound guarantees a type of kind `need`.
    #[must_use]
    pub fn param_within(&self, param: DefId, need: Kind) -> bool {
        within(self.param_kind(param), need)
    }

    fn find(&mut self, v: u32) -> u32 {
        let mut root = v;
        while let Some(var) = self.vars.get(root as usize) {
            if var.parent == root {
                break;
            }
            root = var.parent;
        }
        let mut cur = v;
        while cur != root {
            let Some(var) = self.vars.get_mut(cur as usize) else {
                break;
            };
            let next = var.parent;
            var.parent = root;
            cur = next;
        }
        root
    }

    /// `dt` with solved variables replaced, and an open one as its root.
    pub fn resolve(&mut self, dt: Dt) -> Dt {
        match dt {
            Dt::Var(v) => {
                let root = self.find(v);
                match self.vars.get(root as usize).and_then(|var| var.bound) {
                    Some(bound) => bound,
                    None => Dt::Var(root),
                }
            }
            other => other,
        }
    }

    /// The kind of an open variable.
    pub fn kind(&mut self, dt: Dt) -> Option<Kind> {
        match self.resolve(dt) {
            Dt::Var(v) => self.vars.get(v as usize).map(|var| var.kind),
            _ => None,
        }
    }

    /// Makes `a` and `b` the same element type, and returns it.
    ///
    /// Unknown agrees with anything and binds nothing. A known type agrees with
    /// itself, and with a variable whose kind allows it. A function's own
    /// dtype variable (`E`) agrees with itself, and with a variable whose kind
    /// allows every type `E`'s bound leaves open.
    ///
    /// # Errors
    ///
    /// [`Clash`] if they can't be the same; nothing is bound then.
    pub fn unify(&mut self, a: Dt, b: Dt) -> Result<Dt, Clash> {
        let (a, b) = (self.resolve(a), self.resolve(b));
        match (a, b) {
            _ if a == b => Ok(a),
            (Dt::Unknown, other) | (other, Dt::Unknown) => Ok(other),
            (Dt::Var(x), Dt::Var(y)) => {
                let kind =
                    meet(self.vars[x as usize].kind, self.vars[y as usize].kind).ok_or(Clash)?;
                self.vars[y as usize].parent = x;
                self.vars[x as usize].kind = kind;
                self.vars[x as usize].loose |= self.vars[y as usize].loose;
                Ok(Dt::Var(x))
            }
            (Dt::Var(x), fixed) | (fixed, Dt::Var(x)) => {
                let kind = self.vars[x as usize].kind;
                let allowed = match fixed {
                    Dt::Known(e) => admits(kind, e),
                    Dt::Param(p) => within(self.param_kind(p), kind),
                    Dt::Var(_) | Dt::Unknown | Dt::Weak(_) => false,
                };
                if allowed {
                    self.vars[x as usize].bound = Some(fixed);
                    Ok(fixed)
                } else {
                    Err(Clash)
                }
            }
            _ => Err(Clash),
        }
    }

    /// Gives an open variable its default (`i64`, `f32`, or unknown for an
    /// unbounded dtype variable), and returns the resolved element type.
    pub fn default_dt(&mut self, dt: Dt) -> Dt {
        match self.resolve(dt) {
            Dt::Var(v) => {
                let fixed = match self.vars[v as usize].kind {
                    Kind::Number | Kind::Int => Dt::Known(i64_ty()),
                    Kind::Float => Dt::Known(f32_ty()),
                    Kind::Any => Dt::Unknown,
                };
                self.vars[v as usize].bound = Some(fixed);
                fixed
            }
            other => other,
        }
    }
}

/// The stricter of two kinds, or `None` if no type is both.
fn meet(a: Kind, b: Kind) -> Option<Kind> {
    match (a, b) {
        (Kind::Any, k) | (k, Kind::Any) => Some(k),
        (Kind::Number, k) | (k, Kind::Number) => Some(k),
        (Kind::Float, Kind::Float) => Some(Kind::Float),
        (Kind::Int, Kind::Int) => Some(Kind::Int),
        (Kind::Float, Kind::Int) | (Kind::Int, Kind::Float) => None,
    }
}

/// True if a variable of `kind` may become `e`.
fn admits(kind: Kind, e: ElemType) -> bool {
    match kind {
        Kind::Number => is_int(e) || is_float(e),
        Kind::Float => is_float(e),
        Kind::Int => is_int(e),
        Kind::Any => true,
    }
}

/// True if every type of kind `narrow` is one of kind `wide`.
fn within(narrow: Kind, wide: Kind) -> bool {
    match wide {
        Kind::Any => true,
        Kind::Number => narrow != Kind::Any,
        Kind::Float => narrow == Kind::Float,
        Kind::Int => narrow == Kind::Int,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(name: &str) -> Dt {
        Dt::Known(ElemType::from_name(name).unwrap())
    }

    #[test]
    fn literals_adapt_and_default() {
        let mut inf = Infer::default();
        let two = inf.fresh(Kind::Number);
        assert_eq!(inf.unify(two, known("bf16")), Ok(known("bf16")));
        assert_eq!(inf.resolve(two), known("bf16"));
        let half = inf.fresh(Kind::Float);
        assert_eq!(inf.unify(half, known("i64")), Err(Clash));
        assert_eq!(inf.default_dt(half), known("f32"));
        let n = inf.fresh(Kind::Number);
        assert_eq!(inf.default_dt(n), known("i64"));
        assert_eq!(inf.unify(known("f32"), known("bf16")), Err(Clash));
        assert_eq!(inf.unify(Dt::Unknown, known("bf16")), Ok(known("bf16")));
    }

    #[test]
    fn joining_keeps_the_stricter_kind() {
        let mut inf = Infer::default();
        let two = inf.fresh(Kind::Number);
        let half = inf.fresh(Kind::Float);
        inf.unify(two, half).unwrap();
        assert_eq!(inf.kind(two), Some(Kind::Float));
        assert_eq!(inf.unify(two, known("i32")), Err(Clash));
        assert_eq!(inf.default_dt(two), known("f32"));
        let any = inf.fresh(Kind::Any);
        assert_eq!(inf.unify(any, known("bool")), Ok(known("bool")));
        let number = inf.fresh(Kind::Number);
        assert_eq!(inf.unify(number, known("bool")), Err(Clash));
    }

    #[test]
    fn an_integer_bound_clashes_with_floats() {
        let mut inf = Infer::default();
        let int = inf.fresh(Kind::Int);
        assert_eq!(inf.unify(int, known("f32")), Err(Clash));
        let half = inf.fresh(Kind::Float);
        assert_eq!(inf.unify(int, half), Err(Clash));
        let two = inf.fresh(Kind::Number);
        inf.unify(int, two).unwrap();
        assert_eq!(inf.kind(two), Some(Kind::Int));
        assert_eq!(inf.unify(two, known("u8")), Ok(known("u8")));
    }

    #[test]
    fn a_literal_becomes_a_dtype_variable_only_within_its_bound() {
        let mut inf = Infer::default();
        let (e, f, g) = (DefId(1), DefId(2), DefId(3));
        inf.bound_param(f, Kind::Float);
        inf.bound_param(g, Kind::Number);
        // Unbounded: `E` could be `bool`, so no literal fits it.
        let half = inf.fresh(Kind::Float);
        assert_eq!(inf.unify(half, Dt::Param(e)), Err(Clash));
        let two = inf.fresh(Kind::Number);
        assert_eq!(inf.unify(two, Dt::Param(e)), Err(Clash));
        // `where F: float`: a float literal and an integer literal both fit.
        assert_eq!(inf.unify(half, Dt::Param(f)), Ok(Dt::Param(f)));
        assert_eq!(inf.unify(two, Dt::Param(f)), Ok(Dt::Param(f)));
        // `where G: number`: an integer literal fits, a float literal doesn't
        // (`G` may be an integer type).
        let three = inf.fresh(Kind::Number);
        assert_eq!(inf.unify(three, Dt::Param(g)), Ok(Dt::Param(g)));
        let quarter = inf.fresh(Kind::Float);
        assert_eq!(inf.unify(quarter, Dt::Param(g)), Err(Clash));
        // A callee's unbounded variable takes any of them.
        let any = inf.fresh(Kind::Any);
        assert_eq!(inf.unify(any, Dt::Param(e)), Ok(Dt::Param(e)));
    }

    #[test]
    fn long_chains_resolve_without_recursion() {
        let mut inf = Infer::default();
        let first = inf.fresh(Kind::Number);
        let mut prev = first;
        for _ in 0..100_000 {
            let next = inf.fresh(Kind::Number);
            inf.unify(next, prev).unwrap();
            prev = next;
        }
        inf.unify(prev, known("i32")).unwrap();
        assert_eq!(inf.resolve(first), known("i32"));
    }
}
