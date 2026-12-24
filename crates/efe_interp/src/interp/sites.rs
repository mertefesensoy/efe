//! Per-operation type decisions. One entry per result, shared by lists,
//! enums and maps. Resolve closed types when loading a module, including
//! the known arguments of partially inferred generic enums.
use std::cell::RefCell;
use std::rc::Rc;

use efe_check::dim::Dim;
use efe_check::ty::Ty;
use efe_ir::{Builtin, FuncId, Function, Op, OpKind, ValueId};

use super::Interp;
use crate::carried::{RtTy, UNKNOWN, WEAK};
use crate::value::{EnumVal, Fields, ListVal, Value};

/// One of these replaces the old map-only entry at the same index.
/// A partial enum records only the bindings known before seeing its fields.
#[derive(Clone, Default)]
pub(super) enum Site {
    #[default]
    Dynamic,
    List(Rc<RtTy>),
    Enum(Rc<RtTy>),
    Nullary(Rc<EnumVal>),
    /// The mask has the parameters whose types the checker knew: two fields of
    /// different sizes are `_` there, as in typed code.
    Partial(Box<[Option<Rc<RtTy>>]>, u128),
    /// As `Partial`, for a type open only in its sizes: the last type an enum
    /// was built with here too, since a loop mostly builds one size.
    Sized(Box<[Option<Rc<RtTy>>]>, RefCell<Option<Rc<RtTy>>>),
    Push(Rc<RtTy>),
    Map(Rc<RtTy>, Rc<RtTy>),
    /// A struct or layer built or written where it has no type arguments, or
    /// closed ones: its fields agree on them already.
    Settled,
    Insert(Rc<RtTy>, Rc<RtTy>),
    /// A lookup in a map with a key of the static type that the map's keys have: the
    /// checker has compared them (decision 305).
    Lookup,
}

impl Site {
    /// The actual list might have come from generic or untyped code.
    /// Only a list carrying the exact closed type can skip the join.
    pub(super) fn can_push(&self, list: &ListVal, x: &Value) -> bool {
        matches!(self, Self::Push(elem) if Rc::ptr_eq(elem, &list.elem)
            && elem.flags & (UNKNOWN | WEAK) == 0 && !crate::misfits::holds_weak(x))
    }

    /// Whether an insert can skip the join: the map carries exactly the types
    /// the key and the value have here. A static type that leaves a rank or a
    /// variable open is never closed, and one that says `_` for a size is
    /// another type than one that names it.
    pub(super) fn can_insert(&self, map: &crate::map::MapVal) -> bool {
        matches!(self, Self::Insert(key, val)
            if Rc::ptr_eq(key, &map.key) && Rc::ptr_eq(val, &map.val)
                && (key.flags | val.flags) & (UNKNOWN | WEAK) == 0)
    }
}

/// True if `ty` says `_` for the size of a tensor or a struct in it.
fn open_size(ty: &Ty) -> bool {
    match ty {
        Ty::Tensor(t) => t.shape.prefix.contains(&Dim::Unknown),
        Ty::Struct { dims, args, .. } => dims.contains(&Dim::Unknown) || args.iter().any(open_size),
        Ty::Enum { args, .. } | Ty::List { args } | Ty::Map { args } => args.iter().any(open_size),
        _ => false,
    }
}

/// A lookup of a `key` in a `map` whose keys have its static type.
fn same_key(map: &Ty, key: &Ty) -> Option<Site> {
    let Ty::Map { args } = map else {
        return None;
    };
    (args.first()? == key && crate::carried::known_key(key, 0)).then_some(Site::Lookup)
}

impl Interp<'_, '_> {
    pub(super) fn sites_of(&self, f: &Function) -> Vec<Site> {
        let mut out = vec![Site::Dynamic; f.values.len()];
        let mut work: Vec<&Op> = f.body.ops.iter().collect();
        while let Some(op) = work.pop() {
            for r in op.kind.regions() {
                work.extend(r.ops.iter());
            }
            if let Some(slot) = out.get_mut(op.result.0 as usize) {
                *slot = self.resolve_site(f, op).unwrap_or_default();
            }
        }
        out
    }

    fn resolve_site(&self, f: &Function, op: &Op) -> Option<Site> {
        let ty = |v: &ValueId| f.values.get(v.0 as usize);
        match (&op.kind, &op.ty) {
            (OpKind::ListNew(_), Ty::List { args }) => {
                self.types.closed(args.first()?).map(Site::List)
            }
            // A fieldless variant with a fixed type is a constant. Reuse
            // it across evaluations, including the terminator of a chain.
            (
                OpKind::EnumNew {
                    def,
                    variant,
                    fields,
                },
                _,
            ) if fields.is_empty() && self.m.enum_of(*def)?.type_params.is_empty() => {
                Some(Site::Nullary(Rc::new(EnumVal {
                    def: *def,
                    variant: *variant,
                    fields: Fields::Empty,
                    ty: None,
                })))
            }
            (OpKind::EnumNew { def, .. }, Ty::Enum { args, .. })
                if !self.m.enum_of(*def)?.type_params.is_empty() =>
            {
                // An enum holds what it was built from for good, so where its
                // type leaves a size open it carries the values' own: an
                // annotation that names the size can then tell.
                let closed = |t: &Ty| (!open_size(t)).then(|| self.types.closed(t))?;
                Some(match closed(&op.ty) {
                    Some(t) => Site::Enum(t),
                    None if self.types.closed(&op.ty).is_some() => {
                        Site::Sized(args.iter().map(closed).collect(), RefCell::new(None))
                    }
                    None => Site::Partial(
                        args.iter().map(closed).collect(),
                        args.iter().enumerate().fold(0, |m, (k, a)| {
                            if *a == Ty::Unknown {
                                m
                            } else {
                                m | 1 << (k % 128)
                            }
                        }),
                    ),
                })
            }
            (
                OpKind::Builtin {
                    func: Builtin::Push,
                    args,
                    ..
                },
                _,
            ) => {
                let [base, item] = args.as_slice() else {
                    return None;
                };
                let Ty::List { args } = ty(base)? else {
                    return None;
                };
                let elem = args.first()?;
                if elem != ty(item)? {
                    return None;
                }
                self.types.closed(elem).map(Site::Push)
            }
            (OpKind::StructNew { .. } | OpKind::FieldSet { .. }, Ty::Struct { def, args, .. })
                if !args.is_empty() || self.m.struct_of(*def)?.type_params.is_empty() =>
            {
                args.iter()
                    .all(|a| self.types.closed(a).is_some())
                    .then_some(Site::Settled)
            }
            (OpKind::LayerNew { .. } | OpKind::FieldSet { .. }, Ty::Layer { .. }) => {
                Some(Site::Settled)
            }
            (OpKind::MapNew(_), Ty::Map { args }) => Some(Site::Map(
                self.types.closed(args.first()?)?,
                self.types.closed(args.get(1)?)?,
            )),
            // A key and a value of closed types, into a map that carries the
            // same two: joining them would change nothing.
            (
                OpKind::IndexSet {
                    base,
                    indices,
                    value,
                },
                _,
            ) if matches!(ty(base)?, Ty::Map { .. }) => {
                let [key] = indices.as_slice() else {
                    return None;
                };
                Some(Site::Insert(
                    self.types.closed(ty(key)?)?,
                    self.types.closed(ty(value)?)?,
                ))
            }
            (OpKind::Index { base, indices }, _) => {
                let [key] = indices.as_slice() else {
                    return None;
                };
                same_key(ty(base)?, ty(key)?)
            }
            // A call of `get_or` that reads its map in place is such a lookup.
            (
                OpKind::Builtin {
                    func: Builtin::Get | Builtin::Has | Builtin::Remove,
                    args,
                    ..
                }
                | OpKind::Call { args, .. },
                _,
            ) => {
                let [base, key, ..] = args.as_slice() else {
                    return None;
                };
                same_key(ty(base)?, ty(key)?)
            }
            _ => None,
        }
    }

    /// Whether this op looks up a key in a map with keys of the very same type.
    pub(super) fn typed_lookup(&self, func: FuncId, result: ValueId) -> bool {
        let site = self
            .sites
            .get(func.0 as usize)
            .and_then(|s| s.get(result.0 as usize));
        matches!(site, Some(Site::Lookup))
    }

    pub(super) fn site(&self, func: FuncId, op: &Op) -> &Site {
        self.sites
            .get(func.0 as usize)
            .and_then(|s| s.get(op.result.0 as usize))
            .unwrap_or(&Site::Dynamic)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;

    #[test]
    fn push_and_both_constructors_share_one_type_before_execution() {
        let src = "fn main() {
            let mut xs: list[Option[i64]] = [];
            for i in 0..3 {
                xs = push(xs, Option.Some(v: i));
            }
            print(xs);
        }";
        let m = efe_ir::lower_source(src).unwrap();
        let mut out = std::io::sink();
        let it = Interp::new(&m, &mut out, &Options::default());
        let sites = &it.sites[m.main.unwrap().0 as usize];
        let mut found = Vec::new();
        for s in sites {
            match s {
                Site::List(t) | Site::Enum(t) | Site::Push(t) => found.push(t),
                _ => {}
            }
        }
        assert_eq!(found.len(), 3);
        assert!(found.iter().all(|t| Rc::ptr_eq(t, found[0])));
    }
}
