//! Indexing: `x[i, a..b]` and its value form `x[i] = v` (`index_set`).
//!
//! Each index applies to the next leading dimension: an integer drops it, a
//! range keeps a slice of it; dimensions after the last index are kept whole.
//! An integer must be in `0..size` and a range within `0..=size` with
//! `start <= end`; there are no negative indices and nothing is clamped (an
//! out-of-range index is an error, as in Rust).

use crate::error::Fail;
use crate::value::{Tensor, Value, shape_text, tensor_type_text};

/// What one index selects in its dimension.
#[derive(Debug, Clone, Copy)]
enum Pick {
    At(usize),
    Slice(usize, usize),
}

/// What `x[indices]` selects: the start of each contiguous block, in
/// row-major order, the block's length (the trailing dimensions selected
/// whole), and the shape of the result.
pub(crate) fn select(
    shape: &[usize],
    indices: &[Value],
) -> Result<(Vec<usize>, usize, Vec<usize>), Fail> {
    if indices.len() > shape.len() {
        return Err(Fail::new(format!(
            "{} indices for a tensor of shape {}",
            indices.len(),
            shape_text(shape)
        )));
    }
    let mut picks = Vec::with_capacity(shape.len());
    for (d, item) in indices.iter().enumerate() {
        picks.push(pick(d, shape[d], item)?);
    }
    for &size in &shape[indices.len()..] {
        picks.push(Pick::Slice(0, size));
    }
    let mut strides = vec![1usize; shape.len()];
    for d in (0..shape.len().saturating_sub(1)).rev() {
        strides[d] = strides[d + 1] * shape[d + 1];
    }
    let out_shape: Vec<usize> = picks
        .iter()
        .filter_map(|p| match p {
            Pick::Slice(a, b) => Some(b - a),
            Pick::At(_) => None,
        })
        .collect();
    // The trailing dimensions selected whole form one contiguous block.
    let mut whole = shape.len();
    while whole > 0 && matches!(picks[whole - 1], Pick::Slice(0, b) if b == shape[whole - 1]) {
        whole -= 1;
    }
    let block: usize = shape[whole..].iter().product();
    // Every combination of the other picks, last dimension fastest.
    let mut starts = vec![0usize];
    for (d, p) in picks.iter().enumerate().take(whole) {
        let (lo, hi) = match *p {
            Pick::At(i) => (i, i + 1),
            Pick::Slice(a, b) => (a, b),
        };
        let mut next = Vec::with_capacity(starts.len() * (hi - lo));
        for base in &starts {
            for j in lo..hi {
                next.push(base + j * strides[d]);
            }
        }
        starts = next;
    }
    if block == 0 {
        starts.clear();
    }
    Ok((starts, block, out_shape))
}

fn pick(d: usize, size: usize, item: &Value) -> Result<Pick, Fail> {
    match item {
        Value::Range(bounds) => {
            let (lo, hi) = **bounds;
            let lo = lo.unwrap_or(0);
            let hi = hi.unwrap_or(i64::try_from(size).unwrap_or(i64::MAX));
            let ok = lo >= 0 && lo <= hi && usize::try_from(hi).is_ok_and(|h| h <= size);
            if !ok {
                return Err(Fail::new(format!(
                    "slice {lo}..{hi} is out of range for dimension {d} of size {size}"
                )));
            }
            Ok(Pick::Slice(
                usize::try_from(lo).unwrap_or(0),
                usize::try_from(hi).unwrap_or(0),
            ))
        }
        Value::Tensor(t) => match t.as_int() {
            Some(i) => match usize::try_from(i) {
                Ok(i) if i < size => Ok(Pick::At(i)),
                _ => Err(Fail::new(format!(
                    "index {i} is out of range for dimension {d} of size {size}"
                ))),
            },
            None => Err(Fail::new(format!(
                "an index must be an integer scalar or a range, not `{}`",
                tensor_type_text(t)
            ))),
        },
        _ => Err(Fail::new("an index must be an integer scalar or a range")),
    }
}

/// `x[indices]`.
pub fn index(x: &Tensor, indices: &[Value]) -> Result<Tensor, Fail> {
    let (starts, block, shape) = select(x.shape(), indices)?;
    let mut t = Tensor::new(shape, x.data().gather_blocks(&starts, block));
    t.weak = x.weak;
    Ok(t)
}

/// `x` with `x[indices]` replaced by `value` (already of `x`'s element
/// type): `value` has the selected shape, is a scalar, or equals its last
/// dimensions. Writes in place when `x` owns its storage alone (C10);
/// `copied` is set when it had to copy.
pub fn index_set(
    mut x: Tensor,
    indices: &[Value],
    value: &Tensor,
    copied: &mut bool,
) -> Result<Tensor, Fail> {
    let (starts, block, shape) = select(x.shape(), indices)?;
    let fits = value.shape() == shape || value.shape().is_empty() || shape.ends_with(value.shape());
    if !fits {
        return Err(Fail::new(format!(
            "the value's shape {} doesn't fit the selected shape {}",
            shape_text(value.shape()),
            shape_text(&shape)
        )));
    }
    let len = value.len().max(1);
    let kept = x.take_misfits();
    let data = x.data_mut(copied);
    data.scatter_blocks(&starts, block, &value.data(), len);
    x.put_misfits(kept, &starts, block);
    Ok(x)
}
