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

/// True for a combining mark that appears in the canonical decomposition (NFD)
/// of some precomposed character and that `char::is_alphabetic` rejects, such as
/// U+0327 COMBINING CEDILLA (`ş` = `s` + U+0327) or U+0307 COMBINING DOT ABOVE
/// (`İ` = `I` + U+0307). Used only to choose an error hint.
///
/// Meeting one of these where a token should start almost always means the text
/// was stored decomposed (NFD), as PDF copy-paste and macOS file names often do.
/// Saving the file as NFC recomposes the letter, which then lexes normally.
#[must_use]
pub(crate) fn is_nfd_combining_mark(c: char) -> bool {
    in_ranges(c, NFD_COMBINING_MARKS)
}

/// True for a character that renders as nothing: control characters, format
/// characters such as ZERO WIDTH SPACE, bidirectional controls and a mid-file
/// BOM, and variation selectors. Used only to choose an error hint, because a
/// caret under such a character points at what looks like empty space.
#[must_use]
pub(crate) fn is_invisible(c: char) -> bool {
    c.is_control() || in_ranges(c, INVISIBLE)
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

/// Combining marks used by canonical decompositions that `is_alphabetic` rejects:
/// 43 code points in 20 ranges.
///
/// Generated: every Mn/Mc/Me character occurring in `NFD(c)` for some `c`, in the
/// Unicode 15.0 database (Python 3.12 `unicodedata`), kept only if Rust 1.95's
/// `char::is_alphabetic` returns false for it. The 73 NFD marks that
/// `is_alphabetic` accepts (mostly Indic vowel signs) never reach an error: they
/// lex silently as identifier chars.
const NFD_COMBINING_MARKS: &[(char, char)] = &[
    ('\u{0300}', '\u{0304}'),   // grave, acute, circumflex, tilde, macron
    ('\u{0306}', '\u{030C}'), // breve (ğ), dot above (İ), diaeresis (ö ü), hook, ring, double acute, caron
    ('\u{030F}', '\u{030F}'), // double grave
    ('\u{0311}', '\u{0311}'), // inverted breve
    ('\u{0313}', '\u{0314}'), // Greek psili, dasia
    ('\u{031B}', '\u{031B}'), // horn
    ('\u{0323}', '\u{0328}'), // dot below, diaeresis below, ring below, comma below, cedilla (ç ş), ogonek
    ('\u{032D}', '\u{032E}'), // circumflex below, breve below
    ('\u{0330}', '\u{0331}'), // tilde below, macron below
    ('\u{0338}', '\u{0338}'), // long solidus overlay
    ('\u{0342}', '\u{0342}'), // Greek perispomeni
    ('\u{093C}', '\u{093C}'), // Devanagari nukta
    ('\u{09BC}', '\u{09BC}'), // Bengali nukta
    ('\u{0A3C}', '\u{0A3C}'), // Gurmukhi nukta
    ('\u{0B3C}', '\u{0B3C}'), // Oriya nukta
    ('\u{0DCA}', '\u{0DCA}'), // Sinhala al-lakuna
    ('\u{3099}', '\u{309A}'), // kana voiced and semi-voiced sound marks
    ('\u{110BA}', '\u{110BA}'), // Kaithi nukta
    ('\u{1D165}', '\u{1D165}'), // musical stem
    ('\u{1D16E}', '\u{1D172}'), // musical flags
];

/// Invisible characters (besides control characters): 418 code points in 17
/// ranges.
///
/// Generated from the Unicode 15.0 database: every format character (category
/// Cf) except the visible "prepended concatenation marks" (ARABIC NUMBER SIGN
/// and kin, U+0600–U+0605, U+06DD, U+070F, U+0890–U+0891, U+08E2, U+110BD,
/// U+110CD), plus the variation selectors (U+180B–U+180F, U+FE00–U+FE0F,
/// U+E0100–U+E01EF) and COMBINING GRAPHEME JOINER (U+034F). Every entry is
/// checked to be neither alphabetic, whitespace nor control in Rust 1.95.
const INVISIBLE: &[(char, char)] = &[
    ('\u{00AD}', '\u{00AD}'),   // soft hyphen
    ('\u{034F}', '\u{034F}'),   // combining grapheme joiner
    ('\u{061C}', '\u{061C}'),   // Arabic letter mark
    ('\u{180B}', '\u{180F}'),   // Mongolian variation selectors, vowel separator
    ('\u{200B}', '\u{200F}'),   // zero-width space, ZWNJ, ZWJ, LRM, RLM
    ('\u{202A}', '\u{202E}'),   // bidi embeddings and overrides
    ('\u{2060}', '\u{2064}'),   // word joiner, invisible math operators
    ('\u{2066}', '\u{206F}'),   // bidi isolates, deprecated format controls
    ('\u{FE00}', '\u{FE0F}'),   // variation selectors 1-16
    ('\u{FEFF}', '\u{FEFF}'),   // zero width no-break space / byte order mark
    ('\u{FFF9}', '\u{FFFB}'),   // interlinear annotation controls
    ('\u{13430}', '\u{1343F}'), // Egyptian hieroglyph format controls
    ('\u{1BCA0}', '\u{1BCA3}'), // shorthand format controls
    ('\u{1D173}', '\u{1D17A}'), // musical beam, tie, slur, phrase controls
    ('\u{E0001}', '\u{E0001}'), // language tag
    ('\u{E0020}', '\u{E007F}'), // tag characters
    ('\u{E0100}', '\u{E01EF}'), // variation selectors 17-256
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
        assert_sorted_disjoint(NFD_COMBINING_MARKS);
        assert_sorted_disjoint(INVISIBLE);
    }

    #[test]
    fn table_sizes_match_generation() {
        let count = |t: &[(char, char)]| -> u32 {
            t.iter().map(|&(lo, hi)| hi as u32 - lo as u32 + 1).sum()
        };
        assert_eq!(count(SUPERSCRIPT_LETTERS), 215);
        assert_eq!(count(SUBSCRIPT_LETTERS), 49);
        assert_eq!(
            (count(NFD_COMBINING_MARKS), NFD_COMBINING_MARKS.len()),
            (43, 20)
        );
        assert_eq!((count(INVISIBLE), INVISIBLE.len()), (418, 17));
    }

    #[test]
    fn hint_tables_only_hold_chars_that_reach_an_error() {
        // A hint table entry that the lexer accepts (alphabetic), skips
        // (whitespace) or classifies elsewhere would never get its hint.
        for &(lo, hi) in NFD_COMBINING_MARKS.iter().chain(INVISIBLE) {
            for cp in lo as u32..=hi as u32 {
                let c = char::from_u32(cp).unwrap();
                assert!(!is_ident_continue(c), "U+{cp:04X} is an identifier char");
                assert!(!c.is_whitespace(), "U+{cp:04X} is whitespace");
                assert!(
                    !c.is_control(),
                    "U+{cp:04X} is already covered by is_control"
                );
            }
        }
        for &(lo, hi) in NFD_COMBINING_MARKS {
            for cp in lo as u32..=hi as u32 {
                assert!(
                    !is_invisible(char::from_u32(cp).unwrap()),
                    "U+{cp:04X} in both tables"
                );
            }
        }
    }

    #[test]
    fn nfd_marks_and_invisible_chars() {
        // Turkish letters in NFD: ç ş (cedilla), ğ (breve), İ (dot above), ö ü (diaeresis).
        for c in [
            '\u{327}', '\u{306}', '\u{307}', '\u{308}', '\u{301}', '\u{3099}',
        ] {
            assert!(is_nfd_combining_mark(c), "U+{:04X}", c as u32);
        }
        for c in ['a', 'ş', '\u{345}', '\u{34F}', '\u{200B}'] {
            assert!(!is_nfd_combining_mark(c), "U+{:04X}", c as u32);
        }
        for c in [
            '\u{0}', '\u{7F}', '\u{85}', '\u{AD}', '\u{200B}', '\u{200D}', '\u{202E}',
        ] {
            assert!(is_invisible(c), "U+{:04X}", c as u32);
        }
        for c in ['\u{2062}', '\u{FE0F}', '\u{FEFF}', '\u{E0041}', '\u{E01EF}'] {
            assert!(is_invisible(c), "U+{:04X}", c as u32);
        }
        // Visible format characters and ordinary chars are not invisible.
        for c in ['\u{600}', '\u{6DD}', '\u{110BD}', 'a', '$', '\u{327}'] {
            assert!(!is_invisible(c), "U+{:04X}", c as u32);
        }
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
