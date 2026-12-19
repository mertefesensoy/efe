//! The standard library's signatures, lowered once into call templates.
//!
//! `std/prelude.efe` (read by [`efe_resolve::library`]) declares most built-in
//! functions as signatures written in Efe. Its declarations live in the
//! library's own resolution, whose ids mean nothing in a user's file. So each
//! signature is lowered once into a [`LibFn`]:
//!
//! - its variables' ids get [`LIBRARY_BIT`] set, so no id of a user's file can
//!   ever equal one;
//! - it lists its own variables, with their sort and `where` bound, so a call
//!   never looks a library id up in the user's tables.
//!
//! A call renames every listed variable for that call (see `call_template`),
//! and the result is built from the renamed ones, so a library id never reaches
//! a user's type. The tests' invariant checker asserts that.

use std::collections::HashMap;
use std::sync::LazyLock;

use efe_parser::{BoundKind, ItemKind};
use efe_resolve::{DefId, DefKind, library};

use crate::checker::Checker;
use crate::dim::{Atom, Dim, Poly};
use crate::ty::{Dt, Rest, Shape, TensorTy, Ty};

/// Set in the id of every library variable inside a [`LibFn`].
pub(crate) const LIBRARY_BIT: u32 = 1 << 31;

/// What a library variable stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VarSort {
    /// A size.
    Dim,
    /// Any number of sizes (`..S`).
    Rank,
    /// An element type.
    Dtype,
    /// A type variable, `T` of `[type T]` (Stage G3b's list functions).
    Type,
}

/// One variable of a library signature.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LibVar {
    /// Its id, with [`LIBRARY_BIT`] set.
    pub(crate) def: DefId,
    pub(crate) sort: VarSort,
    /// Its `where` bound, for a dtype or type variable.
    pub(crate) bound: Option<BoundKind>,
    /// Its name, for messages about a type variable.
    pub(crate) name: &'static str,
}

/// A library function's signature, ready to instantiate.
#[derive(Debug)]
pub(crate) struct LibFn {
    pub(crate) name: &'static str,
    /// The parameters, each with its type (variables lifted).
    pub(crate) params: Vec<(&'static str, Ty)>,
    /// The return type (variables lifted).
    pub(crate) ret: Ty,
    /// Every variable the signature uses.
    pub(crate) vars: Vec<LibVar>,
}

impl LibFn {
    /// The kind of element type the function accepts, from its first dtype
    /// variable's bound: what an `axis:` call of a reduction checks.
    pub(crate) fn dtype_bound(&self) -> Option<BoundKind> {
        self.vars
            .iter()
            .find(|v| v.sort == VarSort::Dtype)
            .and_then(|v| v.bound)
    }
}

/// The library function `name`, if the library declares one.
pub(crate) fn library_fn(name: &str) -> Option<&'static LibFn> {
    static FNS: LazyLock<HashMap<&'static str, LibFn>> = LazyLock::new(lower_library);
    FNS.get(name)
}

/// Lowers every function of the library. A checker over the library's own
/// resolution turns each signature into types; the library is checked clean by
/// a test, and nothing here panics if it weren't.
fn lower_library() -> HashMap<&'static str, LibFn> {
    let lib = library::library();
    let mut checker = Checker::new(library::SOURCE, &lib.resolved);
    // The library's enums' type parameters first, so `Option[i64]` in a
    // signature keeps its argument (Stage G3b: `index_of`).
    for item in &lib.parsed.file.items {
        let ItemKind::Enum(decl) = &item.kind else {
            continue;
        };
        let Some(def) = checker.def_of(decl.name) else {
            continue;
        };
        let type_params = decl
            .type_params
            .iter()
            .filter_map(|t| checker.def_of(*t))
            .collect();
        checker.enums.insert(
            def,
            crate::enums::EnumInfo {
                name: decl.name.name,
                type_params,
                variants: Vec::new(),
            },
        );
    }
    let mut fns = HashMap::new();
    for item in &lib.parsed.file.items {
        let ItemKind::Fn(decl) = &item.kind else {
            continue;
        };
        let Some(def) = checker.def_of(decl.name) else {
            continue;
        };
        let sig = checker.fn_sig(decl, None);
        let mut vars: Vec<LibVar> = checker
            .vars_of(def)
            .into_iter()
            .filter_map(|v| {
                let sort = match lib.resolved.def(v).kind {
                    DefKind::DimVar { .. } => VarSort::Dim,
                    DefKind::RankVar { .. } => VarSort::Rank,
                    DefKind::DtypeVar { .. } => VarSort::Dtype,
                    _ => return None,
                };
                Some(LibVar {
                    def: lift(v),
                    sort,
                    bound: checker.bounds.get(&v).copied(),
                    name: lib.resolved.def(v).name,
                })
            })
            .collect();
        // Type variables, `[type T]` (Stage G3b), with their `eq` or `key`.
        for t in checker.type_params_of(def) {
            vars.push(LibVar {
                def: lift(t),
                sort: VarSort::Type,
                bound: checker.type_bounds.get(&t).copied(),
                name: lib.resolved.def(t).name,
            });
        }
        fns.insert(
            decl.name.name,
            LibFn {
                name: decl.name.name,
                params: sig.params.iter().map(|(n, t)| (*n, lower(t))).collect(),
                ret: lower(&sig.ret),
                vars,
            },
        );
    }
    fns
}

fn lift(d: DefId) -> DefId {
    DefId(d.0 | LIBRARY_BIT)
}

/// `ty` with every library id lifted.
fn lower(ty: &Ty) -> Ty {
    let dim = |d: &Dim| -> Dim {
        let Dim::Known(p) = d else {
            return Dim::Unknown;
        };
        p.substitute(&mut |a| match a {
            Atom::Name(n) => Some(Poly::atom(Atom::Name(lift(n)))),
            Atom::Fresh(_) => None,
        })
        .map_or(Dim::Unknown, Dim::Known)
    };
    match ty {
        Ty::Tensor(t) => Ty::from_tensor(TensorTy {
            dtype: match t.dtype {
                Dt::Param(d) => Dt::Param(lift(d)),
                other => other,
            },
            shape: Shape {
                prefix: t.shape.prefix.iter().map(dim).collect(),
                rest: t.shape.rest.map(|r| match r {
                    Rest::Param(d) => Rest::Param(lift(d)),
                    other => other,
                }),
                suffix: t.shape.suffix.iter().map(dim).collect(),
            },
            value: None,
        }),
        Ty::Param(d) => Ty::Param(lift(*d)),
        // A prelude enum (`index_of`'s `Option`): lifted too, and found by
        // name in each file at a call (`Checker::library_type`).
        Ty::Enum { def, args } => Ty::Enum {
            def: lift(*def),
            args: args.iter().map(lower).collect(),
        },
        Ty::Struct { .. } | Ty::List { .. } | Ty::Map { .. } => ty.map_type_args(lower),
        other => other.clone(),
    }
}
