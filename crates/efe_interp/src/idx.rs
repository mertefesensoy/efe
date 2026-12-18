//! `load_idx(path)`: reads an uncompressed IDX file (decision 58), the
//! format MNIST ships in.
//!
//! - **Header.** Two zero bytes, a type code, the number of dimensions `r`,
//!   then `r` sizes, each a 4-byte unsigned integer, most significant byte
//!   first.
//! - **Type codes.** `0x08` unsigned byte (`u8`), `0x09` signed byte
//!   (`i8`), `0x0B` 2-byte short (`i16`), `0x0C` 4-byte int (`i32`), `0x0D`
//!   4-byte float (`f32`), `0x0E` 8-byte double (`f64`).
//! - **Data.** The elements in row-major order, each most significant byte
//!   first. The file must hold exactly as many bytes as the header says.
//!
//! A path is relative to the directory the program runs in (C23). A `.gz`
//! path is refused before it is opened: the reader doesn't decompress
//! (decision 63; the README shows how to). The file's length is checked
//! against the header before anything is allocated, so a damaged header
//! can't ask for a huge tensor.

use crate::error::Fail;
use crate::value::{Data, Tensor, element_count, shape_text, try_vec_with_capacity};

/// The tensor in the IDX file at `path`.
pub fn load(path: &str) -> Result<Tensor, Fail> {
    if path.ends_with(".gz") {
        return Err(Fail::new(format!(
            "`load_idx` reads uncompressed IDX files, and `{path}` is gzip-compressed"
        ))
        .hint(format!(
            "decompress it first, and load the file without `.gz` (`{}`); the README shows how",
            path.trim_end_matches(".gz")
        )));
    }
    let bytes = std::fs::read(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Fail::new(format!("`load_idx` can't find `{path}`")).hint(
                "a path is relative to the directory `efe run` runs in; \
                 the README shows how to download MNIST into `data/`",
            )
        } else {
            Fail::new(format!("`load_idx` can't read `{path}`: {e}"))
        }
    })?;
    parse(path, &bytes)
}

/// The tensor an IDX file's `bytes` hold; `path` is for messages.
pub fn parse(path: &str, bytes: &[u8]) -> Result<Tensor, Fail> {
    let truncated = |what: String| Fail::new(format!("`{path}` is truncated: {what}"));
    if bytes.len() < 4 {
        return Err(truncated(format!(
            "it has {}, too few for an IDX header",
            count_of(bytes.len(), "byte")
        )));
    }
    let (code, rank) = (bytes[2], usize::from(bytes[3]));
    let size = match code {
        0x08 | 0x09 => 1,
        0x0B => 2,
        0x0C | 0x0D => 4,
        0x0E => 8,
        _ => 0,
    };
    if bytes[0] != 0 || bytes[1] != 0 || size == 0 {
        let magic = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let fail = Fail::new(format!(
            "`{path}` isn't an IDX file: its magic number is 0x{magic:08X}"
        ));
        return Err(if bytes[0] == 0x1F && bytes[1] == 0x8B {
            fail.hint("it is gzip-compressed: decompress it first (the README shows how)")
        } else {
            fail.hint(
                "an IDX file starts with two zero bytes, a type code (0x08, 0x09, 0x0B, \
                 0x0C, 0x0D or 0x0E) and its number of dimensions",
            )
        });
    }
    if rank > efe_parser::MAX_RANK {
        return Err(crate::builtins::rank_limit(rank));
    }
    let header = 4 + 4 * rank;
    if bytes.len() < header {
        return Err(truncated(format!(
            "it ends inside the sizes of its {rank} dimensions, after {}",
            count_of(bytes.len(), "byte")
        )));
    }
    let shape: Vec<usize> = (0..rank)
        .map(|d| {
            let at = 4 + 4 * d;
            let s = u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
            usize::try_from(s).unwrap_or(usize::MAX)
        })
        .collect();
    let count = element_count(&shape)?;
    let want = count
        .checked_mul(size)
        .and_then(|n| n.checked_add(header))
        .ok_or_else(|| {
            Fail::new(format!(
                "`{path}`'s header asks for {}, more than this machine can count",
                shape_text(&shape)
            ))
        })?;
    if bytes.len() < want {
        return Err(truncated(format!(
            "its header says {} elements of {} each, {} in all, but it has {}",
            shape_text(&shape),
            count_of(size, "byte"),
            count_of(want, "byte"),
            bytes.len()
        )));
    }
    if bytes.len() > want {
        return Err(Fail::new(format!(
            "`{path}` has {} more than the {} elements its header says",
            count_of(bytes.len() - want, "byte"),
            shape_text(&shape)
        )));
    }
    let body = &bytes[header..];
    let data = match code {
        0x08 => Data::U8(collect(count, &shape, body, 1, |b| b[0])?),
        0x09 => Data::I8(collect(count, &shape, body, 1, |b| {
            i8::from_be_bytes([b[0]])
        })?),
        0x0B => Data::I16(collect(count, &shape, body, 2, |b| {
            i16::from_be_bytes([b[0], b[1]])
        })?),
        0x0C => Data::I32(collect(count, &shape, body, 4, |b| {
            i32::from_be_bytes([b[0], b[1], b[2], b[3]])
        })?),
        0x0D => Data::F32(collect(count, &shape, body, 4, |b| {
            f32::from_be_bytes([b[0], b[1], b[2], b[3]])
        })?),
        _ => Data::F64(collect(count, &shape, body, 8, |b| {
            f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
        })?),
    };
    Ok(Tensor::new(shape, data))
}

/// `count` elements of `size` bytes each, decoded by `f`.
fn collect<T>(
    count: usize,
    shape: &[usize],
    body: &[u8],
    size: usize,
    f: impl Fn(&[u8]) -> T,
) -> Result<Vec<T>, Fail> {
    let mut out = try_vec_with_capacity(count, shape)?;
    out.extend(body.chunks_exact(size).map(f));
    Ok(out)
}

/// `1 byte`, `2 bytes`.
fn count_of(n: usize, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}
