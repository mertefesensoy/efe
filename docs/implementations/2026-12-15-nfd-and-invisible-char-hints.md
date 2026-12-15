# Hints for decomposed letters and invisible characters

- **Date:** 2026-12-15
- **Status:** implemented
- **Scope:** `crates/efe_lexer` (`chars.rs`, `error.rs`, tests), README

## 1. Problem / Motivation

The owner reviewed v1 and reported two diagnostics that were correct but
unhelpful.

1. **Decomposed letters.** Text from a PDF or a Mac can store `ş` as `s` plus
   U+0327 COMBINING CEDILLA (Unicode NFD). The lexer reported "unexpected
   character U+0327" and nothing more, so the user could not tell why `şimdi`
   failed when the same word, typed normally (NFC, as `ŞİMDİ` is), works.
2. **Invisible characters.** A ZERO WIDTH SPACE (`a` U+200B `b`) or a
   byte order mark in the middle of a file splits a name into `a`, an error and
   `b`. The message was right, but the caret sits under what looks like empty
   space, so the user cannot see what it points at.

Both are common in code pasted from documents, which matters for a language
aimed at ML practitioners who copy formulas from papers.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_lexer/src/chars.rs` | Adds `is_nfd_combining_mark` and `is_invisible`, with two generated tables (`NFD_COMBINING_MARKS`, `INVISIBLE`) and unit tests for their size, order and reachability. |
| `crates/efe_lexer/src/error.rs` | Adds the two new hints for `UnexpectedChar`. `hint()` now returns `Option<Cow<'static, str>>` so a hint can name a code point. The old zero-width and BOM hints are folded into the invisible-character hint. |
| `crates/efe_lexer/tests/errors.rs` | Adds tests for `s` + U+0327, NFD `ŞİMDİ`, Japanese and Latin NFD marks, named invisible characters, the mid-file BOM, and visible characters getting no invisible hint. |
| `crates/efe_lexer/tests/operators.rs` | Compares hints with `.as_deref()` for the new return type. |
| `crates/efe_lexer/tests/fuzz.rs` | Adds `s` + U+0327, U+0307, U+202E and U+00AD to the fragment pool. |
| `README.md` | Updates the error table and the API row, and adds an NFD paragraph to the identifier caveats. |
| `memory/MEMORY.md` | Updates the state and test counts, and sharpens the `x.0.1` note for the parser. |

## 3. Implementation Approach

`LexErrorKind::hint` picks the `UnexpectedChar` hint from the **first** char of
the error run, checking these cases in order. The first match wins.

| First char | Hint |
|------------|------|
| U+FEFF | `invisible character U+FEFF (byte order mark), only allowed at the very start of a file` |
| `is_nfd_combining_mark(c)` | `combining mark, the file may be NFD; save it as NFC` |
| `is_invisible(c)` | `invisible character U+XXXX; delete it` (built with `format!`) |
| `'` | `strings use double quotes; there are no char literals` (unchanged) |
| `is_superscript(c)` | the superscript hint (unchanged) |

**Function contracts.**
- **`is_nfd_combining_mark(c: char) -> bool`.** Pure. True only for the 43 table
  entries.
- **`is_invisible(c: char) -> bool`.** Pure. True for `char::is_control` (C0, DEL
  and C1) or the 418 table entries.
- **The two tables** are disjoint from each other and from identifier
  characters, whitespace and control characters. A unit test checks this, so
  every entry can actually reach an error and get its hint.

**Lexing is unchanged.** Tokens, spans, errors and run boundaries are the same
as before. Only hint text changed, so the fuzz invariants are untouched.

**Why `Cow`.** A hint that names a code point must be built at run time, so it
cannot be `&'static str`. `Cow::Borrowed` keeps every fixed hint free of
allocation. `LexError` itself still owns no heap data and stays `Copy`; the
allocation happens only when `hint()` is called on an invisible-character
error.

## 4. Mathematical / Statistical Details

Both tables were generated from data, like the v1 superscript tables. Let `U` be
the Unicode 15.0 database (Python 3.12 `unicodedata`), and let
`A = { c : char::is_alphabetic(c) }` under Rust 1.95.

- **NFD combining marks.**
  `M = { m : category(m) ∈ {Mn, Mc, Me} and m occurs in NFD(c) for some c ≠ NFD(c) }`.
  This gives |M| = 116. The table is `M \ A`: 43 code points in 20 ranges.
  The other 73 marks (`M ∩ A`, mostly Indic vowel signs) are identifier
  characters already, so they never produce an error.
- **Invisible characters.**
  `INVISIBLE = (Cf \ PCM) ∪ VS ∪ {U+034F}`, giving 418 code points in 17
  ranges. The parts are:
  - `Cf`: all format characters;
  - `PCM`: the visible prepended concatenation marks, identified by name:
    U+0600–U+0605, U+06DD, U+070F, U+0890–U+0891, U+08E2, U+110BD, U+110CD;
  - `VS`: the variation selectors U+180B–U+180D, U+180F, U+FE00–U+FE0F and
    U+E0100–U+E01EF;
  - U+034F: COMBINING GRAPHEME JOINER.

  `is_invisible` adds the control characters at run time.

Lookup is a binary search over sorted, disjoint ranges: O(log 20) and O(log 17)
comparisons. It runs only while formatting an error, never on the lexing path.

## 5. Design Decisions

- **Which marks get the NFD hint.**
  - *Chosen:* a data-derived set of marks used in canonical decompositions.
  - *Alternative:* whole combining-mark blocks such as U+0300–U+036F.
  - *Why:* the hint tells the user to save as NFC, which only helps if an NFC
    form exists. For a mark with no precomposed form, the advice would be
    wrong. The data-derived set also covers marks outside the Latin block,
    such as the kana voiced marks U+3099/U+309A, which macOS NFD file names
    contain.
- **What counts as invisible.**
  - *Chosen:* Unicode's format characters minus the visible ones, plus
    variation selectors and control characters.
  - *Alternatives:* a short hand-written list (zero-width set and BOM), or the
    full `Default_Ignorable_Code_Point` property.
  - *Why:* the hand-written list misses bidi overrides, which have security
    relevance ("Trojan Source"), and the invisible math operators found in
    pasted formulas. The property file is not available offline, and fetching
    it would mean downloading data.
- **Hint wording.**
  - The NFD hint uses the owner's wording verbatim.
  - The invisible hint names the code point, as the owner asked, and adds
    "delete it".
  - The BOM keeps its rule ("only allowed at the very start of a file").
- **No change to error runs.** Splitting runs by class (invisible, combining,
  other) would guarantee the hint even when such a character is not first in a
  run, as in `$` + U+200B. It was rejected because it multiplies errors for
  emoji sequences: ❤️ is U+2764 plus U+FE0F, and family emoji contain ZWJs.
  The owner's cases all start a run.
- **No change to `render_error`.** The caret still counts chars. Zero-width
  characters therefore put the caret under the next visible character (under
  `i` in `şimdi`, under `b` in `a`·`b`). The hint is what tells the user what
  is really there.

## 6. Verification

Put the cargo folder on PATH first:

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
```

Then run the checks:

```powershell
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

**Results on 2026-12-15** (rustc 1.95.0, Windows 11):
- fmt and clippy are clean;
- 126 tests pass: 31 unit, 93 integration and 2 doctests.

**A manual `dump` run** on a scratch file holding `s` + U+0327, `a` U+200B `b`
and `x` U+FEFF `y` printed all three hints under the right lines.

**Not covered:**
- Marks and format characters added after Unicode 15.0 get no hint.
- A combining or invisible character that is not first in its error run gets
  no hint.
- The caret alignment described in section 5 is unchanged.

## 7. Related Docs

- `docs/implementations/2026-12-15-lexer-v1.md`: the v1 design, including the
  superscript tables this follows.
- `README.md`: the error table and the identifier caveats.
- UAX #15, Unicode Normalization Forms: <https://www.unicode.org/reports/tr15/>
