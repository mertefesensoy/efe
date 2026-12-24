//! Maps when the program runs (Stage G3c, decisions 163, 164, 200–207):
//! building one, reading and writing a key, and the map functions.

use std::rc::Rc;

use super::sites::Site;
use efe_ir::{Builtin, FuncId, Op, ValueId};
use efe_parser::Span;

use super::checks::Spot;
use super::reads::Kept;
use super::{Frame, Interp, R};
use crate::carried::{Clash, HAS_DT, OPEN, RtTy, UNKNOWN, WEAK};
use crate::error::Fail;
use crate::map::MapVal;
use crate::misfits::holds_weak;
use crate::value::{EnumVal, ListVal, Value, Was};

impl Interp<'_, '_> {
    /// `[k: v, …]`: the map its site's closed type carries, or one whose
    /// types come from its entries, joined as a list's items are. A key
    /// given again replaces the earlier value at its place (decision 203).
    pub(super) fn map_new(&self, func: FuncId, op: &Op, vals: Vec<Value>) -> Result<Value, Fail> {
        if let Site::Map(k, v) = self.site(func, op) {
            let mut map = MapVal::new(Rc::clone(k), Rc::clone(v));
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
        id: ValueId,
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
            Some(Value::Moved(_)) => Err(self.internal("a map value read after it was moved", at)),
            Some(v) => self.read_item(fr, id, map.val.flags, v.clone(), at, |this| {
                this.item_of(&Kept::Map(Rc::clone(&map.key), Rc::clone(&map.val)))
            }),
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
        let m = Rc::make_mut(&mut map);
        m.changed();
        // A typed site skips the bookkeeping only once the map carries its
        // types: one built by generic code carries unknown ones, which this
        // insert fixes, so untyped code can't add another kind later.
        let (key, val) = if self.site(fr.func, op).can_insert(m) {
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
            fields: fields.into(),
            ty,
        })))
    }

    /// A [`crate::moves::PLACE_OUT`] read of a map's value (decisions 190
    /// and 201): the value at `key` moves out, leaving a placeholder the
    /// assignment after it refills, so `m[k] = push(m[k], v)` changes it in
    /// place. With a default (`get_or`), a missing key gives the default;
    /// without, it is the error a plain read gives. With `checked`, a check may
    /// still convert the map's untyped numbers, this value's too.
    pub(super) fn map_place_out(
        &mut self,
        map: &mut Rc<MapVal>,
        key: &Value,
        default: Option<Value>,
        checked: bool,
        at: Span,
    ) -> R<Value> {
        if map.get(key).is_none() {
            if let Some(f) = self.key_misfit(map, key) {
                return Err(self.fail(f, at));
            }
            return match default {
                // As the call would convert it (decision 268).
                Some(d) if holds_weak(&d) => self
                    .settle_arg(d, &map.val, "d", "get_or")
                    .map_err(|e| self.fail(e, at)),
                Some(d) => Ok(d),
                None => Err(self.fail(self.missing_key(key), at)),
            };
        }
        if Rc::strong_count(map) > 1 {
            self.stats.copies += 1;
        }
        let m = Rc::make_mut(map);
        m.changed();
        // A second look for the key, so only where a check may ask.
        let was = if checked && m.val.flags & WEAK != 0 {
            let left = |v| Was::new(self.types.of_value(v), self.types.leaves(v));
            m.get(key).map(left).unwrap_or_default()
        } else {
            Was::default()
        };
        match m.take(key, was) {
            Some(Value::Moved(_)) | None => {
                Err(self.internal("a map value read after it was moved", at))
            }
            Some(v) => Ok(v),
        }
    }

    /// A [`crate::moves::PLACE_OUT`] call of the prelude's `get_or(m, k,
    /// d)` (decision 201): the value at `k` moves out of the map in the
    /// path's slot, or `d` when `k` is missing, and the assignment after it
    /// refills the key, so `m[k] = push(get_or(m, k, []), v)` changes the
    /// value in place. It meets the limits that the call would, in the same order:
    /// one more call, and then a block for an arm of the `match` in its body.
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
        self.call_limit(at)?;
        // The map read so far: dropped first, so the slot's is unshared.
        drop(self.take(fr, *base, at)?);
        let moves = Rc::clone(&fr.moves);
        let Some((s, path)) = moves.place(op.result) else {
            return Err(self.internal("a moved value without its path", at));
        };
        let down = path.split_last().map_or(&[][..], |(_, d)| d);
        let checked = fr.moves.has(op.result, crate::moves::CHECKED);
        let Some(Value::Map(map)) = Self::walk_place(fr, *s, down) else {
            return Err(self.internal("a moved `get_or` outside a map", at));
        };
        let mut map = std::mem::take(map);
        // What the message of the call would name: the map, or the default.
        let from = if map.val.flags & OPEN != 0 {
            Some(Kept::Map(Rc::clone(&map.key), Rc::clone(&map.val)))
        } else {
            Self::open_argument(std::slice::from_ref(&default))
        };
        let out = self.map_place_out(&mut map, &key, Some(default), checked, at);
        if let Some(Value::Map(slot)) = Self::walk_place(fr, *s, down) {
            *slot = map;
        }
        // A call's result, as if it had been called: the default too.
        let v = out?;
        if let efe_ir::OpKind::Call { func, .. } = &op.kind {
            self.calls.push(at);
            let open = self.block_limit(self.match_of(*func).unwrap_or(at));
            self.calls.pop();
            open?;
        }
        if !self.claims(fr, op.result) {
            return Ok(v);
        }
        self.match_item(fr, op.result, v, at, |this| {
            this.result_of("get_or", from.as_ref())
        })
    }

    /// Where the first `match` of `func`'s body is.
    fn match_of(&self, func: efe_ir::FuncId) -> Option<Span> {
        let ops = &self.m.function(func).body.ops;
        let found = ops
            .iter()
            .find(|o| matches!(o.kind, efe_ir::OpKind::Match { .. }));
        found.map(|o| o.span)
    }

    /// True if `v` holds a map now.
    pub(super) fn is_map(fr: &Frame, v: ValueId) -> bool {
        matches!(fr.values.get(v.0 as usize), Some(Some(Value::Map(_))))
    }
}
