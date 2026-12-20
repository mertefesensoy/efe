//! Maps when the program runs (Stage G3c, decisions 163, 164, 200–207):
//! building one, reading and writing a key, and the map functions.

use std::rc::Rc;

use efe_check::ty::Ty;
use efe_ir::{Builtin, FuncId, Function, Op, OpKind, ValueId};
use efe_parser::Span;

use super::checks::{Spot, holds_weak};
use super::{Frame, Interp, R};
use crate::carried::{Clash, HAS_DT, RtTy, UNKNOWN, WEAK};
use crate::error::Fail;
use crate::map::MapVal;
use crate::value::{EnumVal, ListVal, Value};

/// What a map site needs, resolved once when the program is loaded
/// (decision 204): a `map.new`'s carried key and value types when its
/// static type is closed; an `index.set` into a map whose static types are
/// all fully known, so it skips the comparison.
#[derive(Clone, Default)]
pub(crate) struct MapSite {
    pub(crate) carried: Option<(Rc<RtTy>, Rc<RtTy>)>,
    pub(crate) typed: bool,
}

/// True if `ty` has nothing unknown or variable in it, so the checker has
/// checked every value that reaches a site of it.
fn fully_known(ty: &Ty) -> bool {
    let mut work = vec![ty];
    while let Some(t) = work.pop() {
        match t {
            Ty::Unknown | Ty::Error | Ty::Hole(_) | Ty::Param(_) | Ty::Never => return false,
            Ty::Tensor(tt) if !matches!(tt.dtype, efe_check::ty::Dt::Known(_)) => return false,
            Ty::List { args }
            | Ty::Map { args }
            | Ty::Enum { args, .. }
            | Ty::Struct { args, .. } => {
                work.extend(args);
            }
            _ => {}
        }
    }
    true
}

impl<'m> Interp<'m, '_> {
    /// The map sites of every function, one entry per value (decision
    /// 204): `self.map_sites[func][op]`, looked up by index, never by
    /// hashing.
    pub(super) fn map_sites(&self) -> Vec<Vec<MapSite>> {
        self.m.functions.iter().map(|f| self.sites_of(f)).collect()
    }

    fn sites_of(&self, f: &'m Function) -> Vec<MapSite> {
        let mut out = vec![MapSite::default(); f.values.len()];
        let mut work: Vec<&'m Op> = f.body.ops.iter().collect();
        while let Some(op) = work.pop() {
            for r in op.kind.regions() {
                work.extend(r.ops.iter());
            }
            let site = match &op.kind {
                OpKind::MapNew(_) => match &op.ty {
                    Ty::Map { args } => match (
                        args.first().and_then(|a| self.types.closed(a)),
                        args.get(1).and_then(|a| self.types.closed(a)),
                    ) {
                        (Some(k), Some(v)) => MapSite {
                            carried: Some((k, v)),
                            typed: true,
                        },
                        _ => continue,
                    },
                    _ => continue,
                },
                OpKind::IndexSet {
                    base,
                    indices,
                    value,
                } => {
                    let ty = |v: &ValueId| f.values.get(v.0 as usize);
                    let base_ty = ty(base);
                    let typed = matches!(base_ty, Some(Ty::Map { .. }))
                        && base_ty.is_some_and(fully_known)
                        && indices.iter().all(|i| ty(i).is_some_and(fully_known))
                        && ty(value).is_some_and(fully_known);
                    if !typed {
                        continue;
                    }
                    MapSite {
                        carried: None,
                        typed,
                    }
                }
                _ => continue,
            };
            if let Some(slot) = out.get_mut(op.result.0 as usize) {
                *slot = site;
            }
        }
        out
    }

    /// The site entry of `op` in function `func`.
    fn site(&self, func: FuncId, op: &Op) -> Option<&MapSite> {
        self.map_sites
            .get(func.0 as usize)
            .and_then(|s| s.get(op.result.0 as usize))
    }

    /// `[k: v, …]`: the map its site's closed type carries, or one whose
    /// types come from its entries, joined as a list's items are. A key
    /// given again replaces the earlier value at its place (decision 203).
    pub(super) fn map_new(&self, func: FuncId, op: &Op, vals: Vec<Value>) -> Result<Value, Fail> {
        if let Some((k, v)) = self.site(func, op).and_then(|s| s.carried.clone()) {
            let mut map = MapVal::new(k, v);
            let mut it = vals.into_iter();
            while let (Some(key), Some(val)) = (it.next(), it.next()) {
                map.insert(key, val);
            }
            return Ok(Value::Map(Rc::new(map)));
        }
        let mut map = MapVal::new(self.types.unknown(), self.types.unknown());
        let mut it = vals.into_iter();
        let mut i = 0;
        while let (Some(key), Some(val)) = (it.next(), it.next()) {
            let (key, val) = self.map_add(&mut map, key, val, i, "a map literal")?;
            map.insert(key, val);
            i += 1;
        }
        Ok(Value::Map(Rc::new(map)))
    }

    /// The carried key and value types after `key` and `val` join `map`:
    /// a weak number takes a known type (decision 197), a clash is an error
    /// naming what did it, and a map whose types turn known converts its
    /// earlier weak entries once.
    pub(super) fn map_add(
        &self,
        map: &mut MapVal,
        key: Value,
        val: Value,
        at: usize,
        what: &str,
    ) -> Result<(Value, Value), Fail> {
        let key = if map.key.flags & HAS_DT != 0 && holds_weak(&key) {
            self.convert(key, &map.key, Spot::Key(at))?
        } else {
            key
        };
        let val = if map.val.flags & HAS_DT != 0 && holds_weak(&val) {
            self.convert(val, &map.val, Spot::Value(at))?
        } else {
            val
        };
        let clash = |this: &Self, part: &str, t: &Rc<RtTy>, v: &Value| {
            let got = this.types.of_value(v);
            Fail::new(format!(
                "{what} can't put a {part} of type `{}` in a `map[{}, {}]`",
                this.types.show(&got),
                this.types.show(&map.key),
                this.types.show(&map.val)
            ))
            .hint(format!(
                "a map's keys have one type, and its values one type; this one's {part}s are `{}`",
                this.types.show(t)
            ))
        };
        let k = self
            .types
            .add(&map.key, &key)
            .map_err(|Clash| clash(self, "key", &map.key, &key))?;
        let v = self
            .types
            .add(&map.val, &val)
            .map_err(|Clash| clash(self, "value", &map.val, &val))?;
        // A key with a float inside can be stored but never found again
        // (decision 163): untyped code finds out here, typed code while
        // compiling.
        if let Some(t) = &k {
            if t.flags & crate::carried::FLOAT != 0 && t.flags & UNKNOWN == 0 {
                let shown = self.types.show(t);
                return Err(Fail::new(format!(
                    "a map's key can't have a float inside, and this one is `{shown}`"
                ))
                .hint("a key is compared with `==`, and a `NaN` key could be stored but never found (decision 163)"));
            }
            if t.flags & crate::carried::NOT_KEY != 0 || t.flags & crate::carried::NOT_EQ != 0 {
                let shown = self.types.show(t);
                return Err(Fail::new(format!("`{shown}` can't be a map's key"))
                    .hint("a key is a number, `bool`, `str`, or an enum, struct or list of them"));
            }
        }
        // A side whose weak type just turned known converts its earlier
        // entries, once (decision 197); a side that didn't change doesn't.
        let keys_retyped =
            matches!(&k, Some(t) if map.key.flags & WEAK != 0 && t.flags & HAS_DT != 0);
        let vals_retyped =
            matches!(&v, Some(t) if map.val.flags & WEAK != 0 && t.flags & HAS_DT != 0);
        if let Some(t) = k {
            map.key = t;
        }
        if let Some(t) = v {
            map.val = t;
        }
        if keys_retyped || vals_retyped {
            let old: Vec<(Value, Value)> =
                map.iter().map(|(a, b)| (a.clone(), b.clone())).collect();
            let (kt, vt) = (Rc::clone(&map.key), Rc::clone(&map.val));
            let mut fresh = MapVal::new(kt, vt);
            for (i, (a, b)) in old.into_iter().enumerate() {
                let a = if keys_retyped && holds_weak(&a) {
                    self.convert(a, &fresh.key, Spot::Key(i))?
                } else {
                    a
                };
                let b = if vals_retyped && holds_weak(&b) {
                    self.convert(b, &fresh.val, Spot::Value(i))?
                } else {
                    b
                };
                fresh.insert(a, b);
            }
            *map = fresh;
        }
        Ok((key, val))
    }

    /// `m[k]`: the value, or an error naming the missing key (decision 164).
    pub(super) fn map_index(
        &mut self,
        fr: &mut Frame,
        base: ValueId,
        indices: &[ValueId],
        at: Span,
    ) -> R<Value> {
        let Value::Map(map) = self.get(fr, base, at)? else {
            return Err(self.internal("a map index without a map", at));
        };
        let [k] = indices else {
            return Err(self.fail(Fail::new("a map takes one key"), at));
        };
        let key = self.get(fr, *k, at)?;
        match map.get(&key) {
            Some(Value::Moved) => Err(self.internal("a map value read after it was moved", at)),
            Some(v) => Ok(v.clone()),
            None => Err(self.fail(self.missed(&map, &key), at)),
        }
    }

    /// After a lookup missed: a key no entry of this map could have, which
    /// typed code refuses while compiling (decision 196): a range, a key of
    /// another kind than the map's, or a key with a float inside. Only on
    /// a miss, so a lookup that finds its key pays nothing.
    pub(super) fn key_misfit(&self, map: &MapVal, key: &Value) -> Option<Fail> {
        if matches!(key, Value::Range(..)) {
            return Some(
                Fail::new("a map is read by a key, not sliced")
                    .hint("read one key, as in `m[k]`, or walk `keys(m)`"),
            );
        }
        match self.types.add(&map.key, key) {
            Err(Clash) => {
                let got = self.types.of_value(key);
                Some(
                    Fail::new(format!(
                        "this map's keys are `{}`, not `{}`",
                        self.types.show(&map.key),
                        self.types.show(&got)
                    ))
                    .hint("a map's keys have one type"),
                )
            }
            Ok(t) => {
                let t = t.unwrap_or_else(|| Rc::clone(&map.key));
                (t.flags & crate::carried::FLOAT != 0 && t.flags & UNKNOWN == 0).then(|| {
                    Fail::new(format!(
                        "a map's key can't have a float inside, and this one is `{}`",
                        self.types.show(&t)
                    ))
                    .hint("a key is compared with `==`, and a `NaN` key could be stored but never found (decision 163)")
                })
            }
        }
    }

    /// A lookup that missed: the key's misfit if it has one, else the
    /// missing-key error.
    fn missed(&self, map: &MapVal, key: &Value) -> Fail {
        self.key_misfit(map, key)
            .unwrap_or_else(|| self.missing_key(key))
    }

    /// The error for a key a map doesn't hold, naming it (decision 164).
    pub(super) fn missing_key(&self, key: &Value) -> Fail {
        let shown = crate::format::nested_text(key, self.m);
        Fail::new(format!("the key {shown} isn't in this map"))
            .hint("test it with `has(m, k)`, or read it with `get(m, k)` or `get_or(m, k, d)`")
    }

    /// `m[k] = v`: inserts or replaces, in place when the map is held once.
    pub(super) fn map_index_set(
        &mut self,
        fr: &mut Frame,
        op: &Op,
        mut map: Rc<MapVal>,
        indices: &[ValueId],
        value: ValueId,
        at: Span,
    ) -> R<Value> {
        let [k] = indices else {
            return Err(self.fail(Fail::new("a map takes one key"), at));
        };
        let key = self.get(fr, *k, at)?;
        let val = self.get(fr, value, at)?;
        if Rc::strong_count(&map) > 1 {
            self.stats.copies += 1;
        }
        if !self.map_types {
            // Measuring decision 204: the insert alone.
            Rc::make_mut(&mut map).insert(key, val);
            return Ok(Value::Map(map));
        }
        let typed = self.site(fr.func, op).is_some_and(|s| s.typed);
        let m = Rc::make_mut(&mut map);
        m.changed();
        // A typed site skips the bookkeeping only once the map carries its
        // types: one built by generic code carries unknown ones, which this
        // insert fixes, so untyped code can't add another kind later.
        let settled = (m.key.flags | m.val.flags) & (UNKNOWN | WEAK) == 0;
        let (key, val) = if typed && settled {
            // Every value here was checked while compiling (decision 204).
            (key, val)
        } else {
            self.map_add(m, key, val, m.len(), "`m[k] = …`")
                .map_err(|e| self.fail(e, at))?
        };
        m.insert(key, val);
        Ok(Value::Map(map))
    }

    /// `get`, `has`, `keys`, `values` and `remove` of a map.
    pub(super) fn map_builtin(&mut self, b: Builtin, args: Vec<Value>, at: Span) -> R<Value> {
        let mut args = args.into_iter();
        let Some(Value::Map(mut map)) = args.next() else {
            return Err(self.internal(&format!("`{}` without a map", b.name()), at));
        };
        match b {
            Builtin::Get => {
                let key = args.next().unwrap_or(Value::Unit);
                let found = map.get(&key).cloned();
                if found.is_none() {
                    if let Some(f) = self.key_misfit(&map, &key) {
                        return Err(self.fail(f, at));
                    }
                }
                self.option(found, &map.val, at)
            }
            Builtin::Has => {
                let key = args.next().unwrap_or(Value::Unit);
                let found = map.get(&key).is_some();
                if !found {
                    if let Some(f) = self.key_misfit(&map, &key) {
                        return Err(self.fail(f, at));
                    }
                }
                Ok(Value::Tensor(crate::value::Tensor::scalar(
                    crate::value::Data::Bool(vec![found]),
                )))
            }
            Builtin::Keys => {
                let items = map.iter().map(|(k, _)| k.clone()).collect();
                Ok(Value::List(Rc::new(ListVal::new(
                    items,
                    Rc::clone(&map.key),
                ))))
            }
            Builtin::Values => {
                let items = map.iter().map(|(_, v)| v.clone()).collect();
                Ok(Value::List(Rc::new(ListVal::new(
                    items,
                    Rc::clone(&map.val),
                ))))
            }
            Builtin::Remove => {
                let key = args.next().unwrap_or(Value::Unit);
                if map.get(&key).is_none() {
                    return Err(self.fail(self.missed(&map, &key), at));
                }
                if Rc::strong_count(&map) > 1 {
                    self.stats.copies += 1;
                }
                let m = Rc::make_mut(&mut map);
                m.changed();
                m.remove(&key);
                Ok(Value::Map(map))
            }
            _ => Err(self.internal(&format!("`{}` isn't a map function", b.name()), at)),
        }
    }

    /// The prelude's `Option.Some(v: v)`, or `Option.None`, carrying `val`.
    fn option(&self, found: Option<Value>, val: &Rc<RtTy>, at: Span) -> R<Value> {
        let Some(layout) = self
            .m
            .enums
            .iter()
            .find(|e| e.prelude && e.variants.iter().any(|v| v.name == "Some"))
        else {
            return Err(self.internal("`get` without the prelude's `Option`", at));
        };
        let variant = |name: &str| {
            layout
                .variants
                .iter()
                .position(|v| v.name == name)
                .and_then(|i| u32::try_from(i).ok())
        };
        let ty = Some(
            self.types
                .enum_node(layout.def, Box::new([Rc::clone(val)]), false),
        );
        let (v, fields) = match found {
            Some(x) => (variant("Some"), vec![x]),
            None => (variant("None"), Vec::new()),
        };
        Ok(Value::Enum(Rc::new(EnumVal {
            def: layout.def,
            variant: v.unwrap_or(0),
            fields,
            ty,
        })))
    }

    /// A [`crate::moves::PLACE_OUT`] read of a map's value (decisions 190
    /// and 201): the value at `key` moves out, leaving a placeholder the
    /// assignment after it refills, so `m[k] = push(m[k], v)` changes it in
    /// place. With a default (`get_or`), a missing key gives the default;
    /// without, it is the error a plain read gives.
    pub(super) fn map_place_out(
        &mut self,
        map: &mut Rc<MapVal>,
        key: &Value,
        default: Option<Value>,
        at: Span,
    ) -> R<Value> {
        if map.get(key).is_none() {
            if let Some(f) = self.key_misfit(map, key) {
                return Err(self.fail(f, at));
            }
            return match default {
                Some(d) => Ok(d),
                None => Err(self.fail(self.missing_key(key), at)),
            };
        }
        if Rc::strong_count(map) > 1 {
            self.stats.copies += 1;
        }
        let m = Rc::make_mut(map);
        m.changed();
        match m.get_mut(key).map(|v| std::mem::replace(v, Value::Moved)) {
            Some(Value::Moved) | None => {
                Err(self.internal("a map value read after it was moved", at))
            }
            Some(v) => Ok(v),
        }
    }

    /// A [`crate::moves::PLACE_OUT`] call of the prelude's `get_or(m, k,
    /// d)` (decision 201): the value at `k` moves out of the map in the
    /// path's slot, or `d` when `k` is missing, and the assignment after it
    /// refills the key, so `m[k] = push(get_or(m, k, []), v)` changes the
    /// value in place.
    #[inline(never)]
    pub(super) fn place_out_get_or(
        &mut self,
        fr: &mut Frame,
        op: &Op,
        args: &[ValueId],
    ) -> R<Value> {
        let at = op.span;
        let [base, key, default] = args else {
            return Err(self.internal("a moved `get_or` without three arguments", at));
        };
        let key = self.get(fr, *key, at)?;
        let default = self.get(fr, *default, at)?;
        // The map read so far: dropped first, so the slot's is unshared.
        drop(self.take(fr, *base, at)?);
        let moves = Rc::clone(&fr.moves);
        let Some((s, path)) = moves.place(op.result) else {
            return Err(self.internal("a moved value without its path", at));
        };
        let down = path.split_last().map_or(&[][..], |(_, d)| d);
        let Some(Value::Map(map)) = Self::walk_place(fr, *s, down) else {
            return Err(self.internal("a moved `get_or` outside a map", at));
        };
        let mut map = std::mem::take(map);
        let out = self.map_place_out(&mut map, &key, Some(default), at);
        if let Some(Value::Map(slot)) = Self::walk_place(fr, *s, down) {
            *slot = map;
        }
        out
    }

    /// True if `v` holds a map now.
    pub(super) fn is_map(fr: &Frame, v: ValueId) -> bool {
        matches!(fr.values.get(v.0 as usize), Some(Some(Value::Map(_))))
    }
}
