//! Bytes and text: `load_bytes(path)` (decision 90) and how `print_text`
//! shows bytes (decision 93).
//!
//! - **`load_bytes`** reads a whole file into a `tensor[u8; n]`. Every file
//!   is valid bytes, so the only errors are about the file: it isn't there,
//!   it is a directory, it can't be read, or memory runs out. A path is
//!   relative to the directory the program runs in (C23). The buffer is
//!   reserved fallibly from the file's length before reading, as every size
//!   a program chooses is (`try_vec_with_capacity`); a file that grows while
//!   it is read may still reallocate.
//! - **`print_text`** decodes bytes as UTF-8 and replaces each ill-formed
//!   sequence with U+FFFD (`�`), as Rust's `String::from_utf8_lossy` does:
//!   one replacement per maximal subpart of an ill-formed sequence, the
//!   practice the Unicode Standard recommends (chapter 3, "U+FFFD
//!   Substitution of Maximal Subparts") and the WHATWG Encoding Standard
//!   requires. The output is valid UTF-8 everywhere, so a console that
//!   refuses other bytes (Windows) shows the same text as a pipe or a file.
//!   A later `str` type converting bytes lossily would give the same text.

use std::io::Read;

use crate::error::Fail;
use crate::value::{Data, Tensor, element_count, try_vec_with_capacity};

/// The bytes of the file at `path`, as a `tensor[u8; n]`.
pub fn load_bytes(path: &str) -> Result<Tensor, Fail> {
    let meta = std::fs::metadata(path).map_err(|e| read_error(path, &e))?;
    if meta.is_dir() {
        return Err(Fail::new(format!(
            "`load_bytes` can't read `{path}`: it is a directory"
        ))
        .hint("give the path of a file inside it"));
    }
    let mut file = std::fs::File::open(path).map_err(|e| read_error(path, &e))?;
    // A length past a machine word is refused before anything is reserved.
    let len = usize::try_from(meta.len()).unwrap_or(usize::MAX);
    element_count(&[len])?;
    let mut bytes: Vec<u8> = try_vec_with_capacity(len, &[len])?;
    file.read_to_end(&mut bytes)
        .map_err(|e| read_error(path, &e))?;
    let n = bytes.len();
    Ok(Tensor::new(vec![n], Data::U8(bytes)))
}

/// The error for a file `load_bytes` can't open or read.
fn read_error(path: &str, e: &std::io::Error) -> Fail {
    if e.kind() == std::io::ErrorKind::NotFound {
        Fail::new(format!("`load_bytes` can't find `{path}`")).hint(
            "a path is relative to the directory `efe run` runs in; \
             the README shows how to download Tiny Shakespeare into `data/`",
        )
    } else {
        Fail::new(format!("`load_bytes` can't read `{path}`: {e}"))
    }
}

/// The text `print_text` shows for a `u8` scalar or row: UTF-8, with
/// U+FFFD for each maximal ill-formed subpart.
pub fn decode(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn valid_utf8_is_unchanged_and_each_maximal_bad_subpart_is_one_replacement() {
        assert_eq!(decode(b"To be, or not to be"), "To be, or not to be");
        assert_eq!(decode("café θ".as_bytes()), "café θ");
        // A lone continuation byte, a byte that never starts a sequence, a
        // truncated three-byte sequence (one replacement for its two bytes),
        // and a surrogate's encoding (three replacements: `ED` can't start
        // `A0`, so each byte is its own maximal subpart).
        assert_eq!(decode(b"a\x80b"), "a\u{FFFD}b");
        assert_eq!(decode(b"\xFF"), "\u{FFFD}");
        assert_eq!(decode(b"\xE2\x82z"), "\u{FFFD}z");
        assert_eq!(decode(b"\xED\xA0\x80"), "\u{FFFD}\u{FFFD}\u{FFFD}");
        // An overlong encoding of '/' is two replacements.
        assert_eq!(decode(b"\xC0\xAF"), "\u{FFFD}\u{FFFD}");
        assert_eq!(decode(b""), "");
    }
}
