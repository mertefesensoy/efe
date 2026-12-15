//! Character classes: whitespace, line breaks, and identifier characters.
//!
//! Identifier rules approximate Unicode UAX #31 without pulling in Unicode tables:
//! `char::is_alphabetic` (from `std`) stands in for `XID_Start`, plus a few
//! deliberate additions and removals listed on [`is_ident_start`] and
//! [`is_ident_continue`].

/// True for the four ASCII whitespace characters: space, tab, LF and CR.
///
/// No other character is whitespace. Non-ASCII whitespace such as NBSP (U+00A0)
/// or EM SPACE (U+2003) between tokens is an error, which catches code pasted from
/// PDFs and web pages. A UTF-8 BOM is accepted only at byte offset 0, by the lexer.
#[must_use]
pub(crate) const fn is_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// True for the characters that end a line: LF and CR.
///
/// A line break is `\n`, `\r\n` (counted once), or a lone `\r`.
#[must_use]
pub(crate) const fn is_line_break(c: char) -> bool {
    matches!(c, '\n' | '\r')
}

/// Can `c` begin an identifier?
///
/// Yes for `_`, for `∇` (U+2207) and `∂` (U+2202), and for any `char::is_alphabetic`
/// character that is not a superscript or subscript letter.
///
/// `∇` and `∂` are math symbols (category Sm), which `is_alphabetic` rejects; they
/// are added by hand so gradients read naturally (`∇loss`, `∂L`).
///
/// Superscript letters (`ⁿ`, `ᵀ`, `ⁱ`, …) are never identifier characters, like the
/// superscript digit `²`: `Aᵀ` and `xⁿ` read as operations, so they must not
/// silently lex as names. Subscript letters (`ᵢ`, `ₐ`, …) may only continue an
/// identifier, never start one.
#[must_use]
pub(crate) fn is_ident_start(c: char) -> bool {
    if c.is_ascii() {
        return c == '_' || c.is_ascii_alphabetic();
    }
    c == '\u{2207}'
        || c == '\u{2202}'
        || (c.is_alphabetic() && !is_superscript_letter(c) && !is_subscript_letter(c))
}

/// Can `c` continue an identifier?
///
/// Yes for every start character, plus ASCII digits, the subscript digits `₀`–`₉`
/// (U+2080–U+2089), and subscript letters such as `ᵢ` (so `x₁` and `xᵢ` are names).
/// Not for subscript `₊ ₋ ₌ ₍ ₎`, and not for any superscript.
#[must_use]
pub(crate) fn is_ident_continue(c: char) -> bool {
    if c.is_ascii() {
        return c == '_' || c.is_ascii_alphanumeric();
    }
    is_ident_start(c) || ('\u{2080}'..='\u{2089}').contains(&c) || is_subscript_letter(c)
}

/// True for any superscript character: the digits `⁰¹²³⁴⁵⁶⁷⁸⁹`, the signs
/// `⁺⁻⁼⁽⁾`, and the superscript letters. Used only to choose an error hint.
#[must_use]
pub(crate) fn is_superscript(c: char) -> bool {
    matches!(
        c,
        '\u{00B2}' | '\u{00B3}' | '\u{00B9}' | '\u{2070}' | '\u{2074}'..='\u{207E}'
    ) || is_superscript_letter(c)
}

/// True for characters Unicode marks `<super>` that `char::is_alphabetic` accepts.
#[must_use]
pub(crate) fn is_superscript_letter(c: char) -> bool {
    in_ranges(c, SUPERSCRIPT_LETTERS)
}

/// True for characters Unicode marks `<sub>` that `char::is_alphabetic` accepts.
#[must_use]
pub(crate) fn is_subscript_letter(c: char) -> bool {
    in_ranges(c, SUBSCRIPT_LETTERS)
}

/// Binary search over sorted, non-overlapping inclusive ranges.
fn in_ranges(c: char, ranges: &[(char, char)]) -> bool {
    ranges
        .binary_search_by(|&(lo, hi)| {
            if hi < c {
                std::cmp::Ordering::Less
            } else if lo > c {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

// The two tables below were generated, not typed: every code point whose Unicode
// decomposition is tagged `<super>` (or `<sub>`) in the Unicode 15.0 character
// database (Python 3.12 `unicodedata`), kept only if Rust 1.95's
// `char::is_alphabetic` returns true for it, then merged into ranges. Non-alphabetic
// superscripts and subscripts (`²`, `₁`, `₊`, …) need no entry: `is_alphabetic`
// already rejects them. Letters added after Unicode 15.0 are not covered.

/// Superscript letters: 215 code points in 26 ranges.
const SUPERSCRIPT_LETTERS: &[(char, char)] = &[
    ('\u{00AA}', '\u{00AA}'),   // ª
    ('\u{00BA}', '\u{00BA}'),   // º
    ('\u{02B0}', '\u{02B8}'),   // ʰ .. ʸ
    ('\u{02E0}', '\u{02E4}'),   // ˠ .. ˤ
    ('\u{10FC}', '\u{10FC}'),   // ჼ
    ('\u{1D2C}', '\u{1D2E}'),   // ᴬ .. ᴮ
    ('\u{1D30}', '\u{1D3A}'),   // ᴰ .. ᴺ
    ('\u{1D3C}', '\u{1D4D}'),   // ᴼ .. ᵍ
    ('\u{1D4F}', '\u{1D61}'),   // ᵏ .. ᵡ
    ('\u{1D78}', '\u{1D78}'),   // ᵸ
    ('\u{1D9B}', '\u{1DBF}'),   // ᶛ .. ᶿ
    ('\u{2071}', '\u{2071}'),   // ⁱ
    ('\u{207F}', '\u{207F}'),   // ⁿ
    ('\u{2C7D}', '\u{2C7D}'),   // ⱽ
    ('\u{2D6F}', '\u{2D6F}'),   // ⵯ
    ('\u{A69C}', '\u{A69D}'),   // ꚜ .. ꚝ
    ('\u{A770}', '\u{A770}'),   // ꝰ
    ('\u{A7F2}', '\u{A7F4}'),   // ꟲ .. ꟴ
    ('\u{A7F8}', '\u{A7F9}'),   // ꟸ .. ꟹ
    ('\u{AB5C}', '\u{AB5F}'),   // ꭜ .. ꭟ
    ('\u{AB69}', '\u{AB69}'),   // ꭩ
    ('\u{10781}', '\u{10785}'), // 𐞁 .. 𐞅
    ('\u{10787}', '\u{107B0}'), // 𐞇 .. 𐞰
    ('\u{107B2}', '\u{107BA}'), // 𐞲 .. 𐞺
    ('\u{1E030}', '\u{1E050}'), // 𞀰 .. 𞁐
    ('\u{1E06B}', '\u{1E06D}'), // 𞁫 .. 𞁭
];

/// Subscript letters: 49 code points in 4 ranges.
const SUBSCRIPT_LETTERS: &[(char, char)] = &[
    ('\u{1D62}', '\u{1D6A}'),   // ᵢ .. ᵪ
    ('\u{2090}', '\u{209C}'),   // ₐ .. ₜ
    ('\u{2C7C}', '\u{2C7C}'),   // ⱼ
    ('\u{1E051}', '\u{1E06A}'), // 𞁑 .. 𞁪
];

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_sorted_disjoint(table: &[(char, char)]) {
        for &(lo, hi) in table {
            assert!(lo <= hi, "range {lo:?}..={hi:?} is inverted");
        }
        for pair in table.windows(2) {
            assert!(
                pair[0].1 < pair[1].0,
                "ranges overlap or are unsorted: {pair:?}"
            );
        }
    }

    #[test]
    fn tables_are_sorted_and_disjoint() {
        assert_sorted_disjoint(SUPERSCRIPT_LETTERS);
        assert_sorted_disjoint(SUBSCRIPT_LETTERS);
    }

    #[test]
    fn table_sizes_match_generation() {
        let count = |t: &[(char, char)]| -> u32 {
            t.iter().map(|&(lo, hi)| hi as u32 - lo as u32 + 1).sum()
        };
        assert_eq!(count(SUPERSCRIPT_LETTERS), 215);
        assert_eq!(count(SUBSCRIPT_LETTERS), 49);
    }

    #[test]
    fn every_table_entry_is_alphabetic() {
        // Entries that `is_alphabetic` rejects would be dead weight: the table
        // exists only to remove letters that `is_alphabetic` would otherwise admit.
        for &(lo, hi) in SUPERSCRIPT_LETTERS.iter().chain(SUBSCRIPT_LETTERS) {
            for cp in lo as u32..=hi as u32 {
                if let Some(c) = char::from_u32(cp) {
                    assert!(c.is_alphabetic(), "U+{cp:04X} is not alphabetic");
                }
            }
        }
    }

    #[test]
    fn identifier_starts() {
        for c in ['a', 'Z', '_', 'θ', 'Σ', 'λ', '∇', '∂', 'ж', '字'] {
            assert!(is_ident_start(c), "{c:?} should start an identifier");
        }
        for c in ['0', '₁', '²', 'ⁿ', 'ᵀ', 'ᵢ', 'ₐ', '$', ' ', '\u{0301}', '∑'] {
            assert!(!is_ident_start(c), "{c:?} should not start an identifier");
        }
    }

    #[test]
    fn identifier_continues() {
        for c in ['a', '_', '9', '₀', '₉', 'ᵢ', 'ₐ', 'ⱼ', '∇', 'θ'] {
            assert!(is_ident_continue(c), "{c:?} should continue an identifier");
        }
        for c in ['²', 'ⁿ', 'ᵀ', 'ⁱ', '₊', '₋', '₌', '₍', '₎', '-', '\u{A0}'] {
            assert!(
                !is_ident_continue(c),
                "{c:?} should not continue an identifier"
            );
        }
    }

    #[test]
    fn superscripts_for_hints() {
        for c in ['²', '³', '¹', '⁰', '⁴', '⁹', '⁺', '⁾', 'ⁿ', 'ᵀ'] {
            assert!(is_superscript(c), "{c:?} is a superscript");
        }
        for c in ['2', '₂', 'n', 'ᵢ'] {
            assert!(!is_superscript(c), "{c:?} is not a superscript");
        }
    }

    #[test]
    fn whitespace_and_line_breaks() {
        for c in [' ', '\t', '\n', '\r'] {
            assert!(is_whitespace(c));
        }
        for c in ['\u{A0}', '\u{2003}', '\u{FEFF}', '\u{0B}', '\u{0C}'] {
            assert!(!is_whitespace(c));
        }
        assert!(is_line_break('\n') && is_line_break('\r') && !is_line_break(' '));
    }
}
