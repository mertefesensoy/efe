//! Layers and sizes: building a layer from its members and initializers,
//! layer arithmetic and `norm(layer)` expanded member by member, and where a
//! function reads each of its sizes from.

use std::collections::HashMap;

use efe_check::dim::{Atom, Dim};
use efe_check::ty::{Dt, Ty};
use efe_parser::{Arg, Span};
use efe_resolve::DefId;

use super::func::{DimSource, Fb};
use crate::ir::{BinOp, Builtin, Const, MemberRole, OpKind, Param, UnOp, ValueId};
use crate::types;

/// One operand of a layer operator: a layer, or the scalar that scales one.
#[derive(Clone)]
enum Side {
    Layer(ValueId, Ty),
    Scalar(ValueId),
}

impl<'a> Fb<'_, '_, 'a> {
    /// `L(member: value, …)`: given members as written, every other member
    /// from its initializer, called with the layer's sizes it reads. A size
    /// is read from the first given member that has it, else an op raises a
    /// runtime error naming it.
    #[inline(never)]
    pub(crate) fn construct(
        &mut self,
        def: DefId,
        args: &[Arg<'a>],
        values: &[ValueId],
        span: Span,
    ) -> ValueId {
        let Some(layout) = self.cx.layer_layout(def) else {
            return self.unit(span);
        };
        let layout = layout.clone();
        let mut given: Vec<Option<ValueId>> = vec![None; layout.members.len()];
        for (a, v) in args.iter().zip(values) {
            if let Some(i) = a.name.and_then(|n| layout.member_index(n.name)) {
                given[i] = Some(*v);
            }
        }
        let mut sizes: HashMap<DefId, ValueId> = HashMap::new();
        let mut members = Vec::with_capacity(layout.members.len());
        for (i, m) in layout.members.iter().enumerate() {
            if let Some(v) = given[i] {
                members.push(v);
                continue;
            }
            let Some(init) = m.init else {
                // The checker made sure a member without an initializer is
                // given.
                members.push(self.unit(span));
                continue;
            };
            let index = u32::try_from(i).unwrap_or(u32::MAX);
            let dims = self
                .cx
                .init_dims
                .get(&(def, index))
                .cloned()
                .unwrap_or_default();
            let mut dim_args = Vec::with_capacity(dims.len());
            for d in dims {
                let v = match sizes.get(&d) {
                    Some(v) => *v,
                    None => {
                        let v = self.size_for_construction(&layout, &given, d, span);
                        sizes.insert(d, v);
                        v
                    }
                };
                dim_args.push(v);
            }
            let ty = types::forget(&m.ty, &layout.dims);
            members.push(self.emit(
                OpKind::Call {
                    func: init,
                    args: dim_args,
                },
                ty,
                span,
            ));
        }
        self.emit(
            OpKind::LayerNew { def, members },
            Ty::Layer { def, own: false },
            span,
        )
    }

    fn size_for_construction(
        &mut self,
        layout: &crate::ir::LayerLayout,
        given: &[Option<ValueId>],
        d: DefId,
        span: Span,
    ) -> ValueId {
        let i64_ty = types::scalar("i64");
        for (m, v) in layout.members.iter().zip(given) {
            let Some(v) = v else { continue };
            if let Some((path, axis)) = self.source_in(&m.ty, d) {
                let root_ty = types::forget(&m.ty, &layout.dims);
                return self.read_at(*v, root_ty, &path, axis, i64_ty, span);
            }
        }
        self.emit(
            OpKind::DimUnbound {
                name: self.cx.name(d).to_owned(),
                layer: layout.name.clone(),
            },
            i64_ty,
            span,
        )
    }

    /// `a + b`, `a - b` between layers of one type, `s * a`, `a * s`, `a / s`:
    /// member by member, through nested layers. Buffers come from the left
    /// layer operand (C7, decision 53).
    #[inline(never)]
    pub(crate) fn layer_binary(
        &mut self,
        def: DefId,
        op: BinOp,
        l: (ValueId, Ty),
        r: (ValueId, Ty),
        span: Span,
    ) -> ValueId {
        let side = |(v, t): (ValueId, Ty)| match t {
            Ty::Tensor(_) => Side::Scalar(v),
            other => Side::Layer(v, other),
        };
        let (left, right) = (side(l), side(r));
        self.expand(def, op, &[left, right], span)
    }

    /// `-a` on a layer: its params negated, its buffers kept.
    #[inline(never)]
    pub(crate) fn layer_unary(&mut self, def: DefId, v: ValueId, ty: Ty, span: Span) -> ValueId {
        self.expand_neg(def, v, ty, span)
    }

    fn expand(&mut self, def: DefId, op: BinOp, sides: &[Side; 2], span: Span) -> ValueId {
        let Some(layout) = self.cx.layer_layout(def).cloned() else {
            return self.unit(span);
        };
        let mut members = Vec::with_capacity(layout.members.len());
        for (i, m) in layout.members.iter().enumerate() {
            let index = u32::try_from(i).unwrap_or(u32::MAX);
            let mty = types::forget(&m.ty, &layout.dims);
            // A buffer is copied from the first layer operand.
            if m.role == MemberRole::Buffer {
                let src = sides.iter().find_map(|s| match s {
                    Side::Layer(v, t) => Some((*v, t.clone())),
                    Side::Scalar(_) => None,
                });
                let v = match src {
                    Some((v, t)) => self.member(v, &t, index, span),
                    None => self.unit(span),
                };
                members.push(v);
                continue;
            }
            let parts: Vec<Side> = sides
                .iter()
                .map(|s| match s {
                    Side::Layer(v, t) => {
                        let read = self.member(*v, t, index, span);
                        Side::Layer(read, self.ty_of(read))
                    }
                    Side::Scalar(v) => Side::Scalar(*v),
                })
                .collect();
            let v = match &mty {
                Ty::Layer { def: inner, .. } => {
                    let pair = [parts[0].clone(), parts[1].clone()];
                    self.expand(*inner, op, &pair, span)
                }
                _ => {
                    let a = side_value(&parts[0]);
                    let b = side_value(&parts[1]);
                    self.emit(OpKind::Binary(op, a, b), mty.clone(), span)
                }
            };
            members.push(v);
        }
        self.emit(
            OpKind::LayerNew { def, members },
            Ty::Layer { def, own: false },
            span,
        )
    }

    fn expand_neg(&mut self, def: DefId, v: ValueId, ty: Ty, span: Span) -> ValueId {
        let Some(layout) = self.cx.layer_layout(def).cloned() else {
            return self.unit(span);
        };
        let mut members = Vec::with_capacity(layout.members.len());
        for (i, m) in layout.members.iter().enumerate() {
            let index = u32::try_from(i).unwrap_or(u32::MAX);
            let read = self.member(v, &ty, index, span);
            let out = match (&m.role, self.ty_of(read)) {
                (MemberRole::Buffer, _) => read,
                (MemberRole::Param, Ty::Layer { def: inner, .. }) => {
                    let t = self.ty_of(read);
                    self.expand_neg(inner, read, t, span)
                }
                (MemberRole::Param, t) => self.emit(OpKind::Unary(UnOp::Neg, read), t, span),
            };
            members.push(out);
        }
        self.emit(
            OpKind::LayerNew { def, members },
            Ty::Layer { def, own: false },
            span,
        )
    }

    /// `norm(layer)`: the square root of the sum of every param's squared
    /// elements, through nested layers, computed in `f32`.
    #[inline(never)]
    pub(crate) fn layer_norm(&mut self, def: DefId, v: ValueId, span: Span) -> ValueId {
        let f32_ty = types::scalar("f32");
        let mut total: Option<ValueId> = None;
        let ty = self.ty_of(v);
        self.sum_squares(def, v, &ty, &mut total, span);
        let total = match total {
            Some(t) => t,
            None => self.emit(
                OpKind::Const(Const::Float("0.0".to_owned())),
                f32_ty.clone(),
                span,
            ),
        };
        self.emit(
            OpKind::Builtin {
                func: Builtin::Sqrt,
                args: vec![total],
                options: Vec::new(),
            },
            f32_ty,
            span,
        )
    }

    fn sum_squares(
        &mut self,
        def: DefId,
        v: ValueId,
        ty: &Ty,
        total: &mut Option<ValueId>,
        span: Span,
    ) {
        let Some(layout) = self.cx.layer_layout(def).cloned() else {
            return;
        };
        let f32_ty = types::scalar("f32");
        for (i, m) in layout.members.iter().enumerate() {
            if m.role != MemberRole::Param {
                continue;
            }
            let index = u32::try_from(i).unwrap_or(u32::MAX);
            let read = self.member(v, ty, index, span);
            let rt = self.ty_of(read);
            match &rt {
                Ty::Layer { def: inner, .. } => {
                    self.sum_squares(*inner, read, &rt, total, span);
                }
                _ => {
                    let x = if is_f32(&rt) {
                        read
                    } else {
                        let t = types::with_dtype(&rt, "f32");
                        self.emit(OpKind::Convert(read), t, span)
                    };
                    let xt = self.ty_of(x);
                    let sq = self.emit(OpKind::Binary(BinOp::Mul, x, x), xt, span);
                    let s = self.emit(
                        OpKind::Builtin {
                            func: Builtin::Sum,
                            args: vec![sq],
                            options: Vec::new(),
                        },
                        f32_ty.clone(),
                        span,
                    );
                    *total = Some(match *total {
                        Some(t) => {
                            self.emit(OpKind::Binary(BinOp::Add, t, s), f32_ty.clone(), span)
                        }
                        None => s,
                    });
                }
            }
        }
    }

    /// Member `index` of the layer `v` of type `ty`.
    fn member(&mut self, v: ValueId, ty: &Ty, index: u32, span: Span) -> ValueId {
        let (name, mty) = self
            .cx
            .field_info(ty, index)
            .unwrap_or_else(|| ("?".to_owned(), Ty::Unknown));
        self.emit(
            OpKind::Field {
                base: v,
                name,
                index: Some(index),
            },
            mty,
            span,
        )
    }

    // ----- Where sizes come from -----

    /// Records, for each size `vars` declares, where the body reads it: the
    /// first parameter that names it as a whole dimension (through struct
    /// fields if needed); and in a method, the layer's sizes from `self`'s
    /// members.
    pub(crate) fn find_dim_sources(&mut self, params: &[Param], vars: &[DefId]) {
        for p in params {
            match &p.ty {
                Ty::Tensor(_) => {
                    for (d, axis) in plain_dims(&p.ty) {
                        if vars.contains(&d) && !self.dims.contains_key(&d) {
                            self.dims.insert(
                                d,
                                DimSource::Axis {
                                    root: p.value,
                                    root_ty: p.ty.clone(),
                                    path: Vec::new(),
                                    axis,
                                },
                            );
                        }
                    }
                }
                Ty::Struct { def, dims, .. } => {
                    for (k, dim) in dims.iter().enumerate() {
                        let Some(d) = plain_atom(dim) else { continue };
                        if !vars.contains(&d) || self.dims.contains_key(&d) {
                            continue;
                        }
                        let mut seen = Vec::new();
                        if let Some((path, axis)) = self.struct_source(*def, k, &mut seen) {
                            self.dims.insert(
                                d,
                                DimSource::Axis {
                                    root: p.value,
                                    root_ty: p.ty.clone(),
                                    path,
                                    axis,
                                },
                            );
                        }
                    }
                }
                Ty::Layer { def, own: true } => {
                    let Some(layout) = self.cx.layer_layout(*def).cloned() else {
                        continue;
                    };
                    for d in &layout.dims {
                        for (i, m) in layout.members.iter().enumerate() {
                            if let Some((sub, axis)) = self.source_in(&m.ty, *d) {
                                let mut path = vec![u32::try_from(i).unwrap_or(u32::MAX)];
                                path.extend(sub);
                                self.dims.entry(*d).or_insert_with(|| DimSource::Axis {
                                    root: p.value,
                                    root_ty: p.ty.clone(),
                                    path,
                                    axis,
                                });
                                break;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Where a value of type `ty` carries size `d` readably: a field path
    /// inside the value and an axis. A whole dimension of a tensor, or of a
    /// struct whose own dimension there its fields carry. The checker's
    /// `readable_in` accepts exactly these, so a program that checks clean
    /// always finds one.
    pub(crate) fn source_in(&self, ty: &Ty, d: DefId) -> Option<(Vec<u32>, i64)> {
        match ty {
            Ty::Tensor(_) => plain_axis(ty, d).map(|axis| (Vec::new(), axis)),
            Ty::Struct { def, dims, .. } => dims.iter().enumerate().find_map(|(k, dim)| {
                if plain_atom(dim) != Some(d) {
                    return None;
                }
                let mut seen = Vec::new();
                self.struct_source(*def, k, &mut seen)
            }),
            _ => None,
        }
    }

    /// Where dimension `k` of struct `def` can be read: a field path and an
    /// axis. `seen` guards against a struct reached twice.
    fn struct_source(
        &self,
        def: DefId,
        k: usize,
        seen: &mut Vec<DefId>,
    ) -> Option<(Vec<u32>, i64)> {
        if seen.contains(&def) {
            return None;
        }
        seen.push(def);
        let layout = self.cx.struct_layout(def)?;
        let var = *layout.dims.get(k)?;
        for (f, field) in layout.fields.iter().enumerate() {
            let f = u32::try_from(f).ok()?;
            match &field.ty {
                Ty::Tensor(_) => {
                    if let Some(axis) = plain_axis(&field.ty, var) {
                        return Some((vec![f], axis));
                    }
                }
                Ty::Struct {
                    def: inner, dims, ..
                } => {
                    for (k2, dim) in dims.iter().enumerate() {
                        if plain_atom(dim) == Some(var) {
                            if let Some((mut path, axis)) = self.struct_source(*inner, k2, seen) {
                                path.insert(0, f);
                                return Some((path, axis));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        None
    }
}

/// The value of an operand side.
fn side_value(s: &Side) -> ValueId {
    match s {
        Side::Layer(v, _) | Side::Scalar(v) => *v,
    }
}

/// The name a size is, if it is exactly one name.
fn plain_atom(d: &Dim) -> Option<DefId> {
    match d.poly()?.as_atom()? {
        Atom::Name(def) => Some(def),
        Atom::Fresh(_) => None,
    }
}

/// Every dimension of a tensor type that is exactly one name, with its axis
/// (negative after a `..`).
fn plain_dims(ty: &Ty) -> Vec<(DefId, i64)> {
    let Ty::Tensor(t) = ty else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (i, d) in t.shape.prefix.iter().enumerate() {
        if let (Some(def), Ok(axis)) = (plain_atom(d), i64::try_from(i)) {
            out.push((def, axis));
        }
    }
    let n = t.shape.suffix.len();
    for (j, d) in t.shape.suffix.iter().enumerate() {
        if let (Some(def), Ok(back)) = (plain_atom(d), i64::try_from(n - j)) {
            out.push((def, -back));
        }
    }
    out
}

/// The axis at which a tensor type names `d` as a whole dimension.
fn plain_axis(ty: &Ty, d: DefId) -> Option<i64> {
    plain_dims(ty)
        .into_iter()
        .find(|(x, _)| *x == d)
        .map(|(_, a)| a)
}

fn is_f32(ty: &Ty) -> bool {
    matches!(ty, Ty::Tensor(t) if matches!(t.dtype, Dt::Known(e) if e.as_str() == "f32"))
}
