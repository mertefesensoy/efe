//! Format specs in interpolated strings (decisions 112 and 123): the text
//! after the first `:` outside parentheses and brackets in `{value:spec}`.
//! The checker reads a spec here and checks it against the value's type;
//! the interpreter reads it here too and formats with it, so a spec means
//! the same thing in both.
//!
//! The grammar, a subset of Rust's:
//!
//! ```text
//! spec  = [[fill] align] ["0"] [width] ["." precision] [type]
//! align = "<" | ">" | "^"            (left, right, centre)
//! type  = "x" | "X" | "b" | "o"      (hex, upper-case hex, binary, octal)
//! ```
//!
//! - `fill` is any one character, and needs an `align` after it.
//! - `0` pads a number with zeros after its sign.
//! - `width` and `precision` are decimal numbers of at most 65,535, as in
//!   Rust's format strings.
//! - Which parts a value takes: `.precision` only a float; a `type` only an
//!   integer; `0` only a number. Fill, alignment and width go with any
//!   scalar and with a `str`.

/// How a value is aligned within its width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// `<`
    Left,
    /// `>`
    Right,
    /// `^`
    Center,
}

/// How an integer is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Radix {
    /// `x`: lower-case hex.
    Hex,
    /// `X`: upper-case hex.
    UpperHex,
    /// `b`: binary.
    Binary,
    /// `o`: octal.
    Octal,
}

/// A read format spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spec {
    /// The fill character, a space unless written.
    pub fill: char,
    /// The alignment; `None` takes the value's default (numbers right,
    /// text left).
    pub align: Option<Align>,
    /// `0`: zero padding after the sign.
    pub zero: bool,
    /// The least number of characters.
    pub width: Option<usize>,
    /// Digits after the decimal point, for a float.
    pub precision: Option<usize>,
    /// The radix, for an integer.
    pub radix: Option<Radix>,
}

/// The kinds of value a spec can be checked against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An integer of any width.
    Int,
    /// A float of any width.
    Float,
    /// A `bool`.
    Bool,
    /// A `str`.
    Text,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Int => "an integer",
            Self::Float => "a float",
            Self::Bool => "a `bool`",
            Self::Text => "a `str`",
        }
    }
}

/// The largest width or precision, as in Rust's format strings.
pub const MAX_WIDTH: usize = 65_535;

/// Reads `text`, the spec after the `:`.
///
/// # Errors
///
/// A message naming what can't be read, for a spec outside the grammar.
pub fn parse(text: &str) -> Result<Spec, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let mut spec = Spec {
        fill: ' ',
        align: None,
        zero: false,
        width: None,
        precision: None,
        radix: None,
    };
    let align = |c: char| match c {
        '<' => Some(Align::Left),
        '>' => Some(Align::Right),
        '^' => Some(Align::Center),
        _ => None,
    };
    if let (Some(&fill), Some(a)) = (chars.first(), chars.get(1).and_then(|&c| align(c))) {
        spec.fill = fill;
        spec.align = Some(a);
        i = 2;
    } else if let Some(a) = chars.first().and_then(|&c| align(c)) {
        spec.align = Some(a);
        i = 1;
    }
    if chars.get(i) == Some(&'0') {
        spec.zero = true;
        i += 1;
    }
    let (width, next) = number(&chars, i)?;
    spec.width = width;
    i = next;
    if chars.get(i) == Some(&'.') {
        let (precision, next) = number(&chars, i + 1)?;
        if precision.is_none() {
            return Err(format!(
                "the format spec `{text}` has a `.` with no precision after it"
            ));
        }
        spec.precision = precision;
        i = next;
    }
    match chars.get(i) {
        Some('x') => spec.radix = Some(Radix::Hex),
        Some('X') => spec.radix = Some(Radix::UpperHex),
        Some('b') => spec.radix = Some(Radix::Binary),
        Some('o') => spec.radix = Some(Radix::Octal),
        _ => {}
    }
    if spec.radix.is_some() {
        i += 1;
    }
    if let Some(c) = chars.get(i) {
        return Err(format!(
            "can't read the format spec `{text}` from `{c}`: it is `[[fill]align][0][width][.precision][x|X|b|o]`"
        ));
    }
    Ok(spec)
}

/// A decimal number at `i`, if there is one, and where it ends.
fn number(chars: &[char], i: usize) -> Result<(Option<usize>, usize), String> {
    let mut end = i;
    while chars.get(end).is_some_and(char::is_ascii_digit) {
        end += 1;
    }
    if end == i {
        return Ok((None, i));
    }
    let text: String = chars.get(i..end).unwrap_or_default().iter().collect();
    match text.parse::<usize>() {
        Ok(n) if n <= MAX_WIDTH => Ok((Some(n), end)),
        _ => Err(format!(
            "a width or precision is at most {MAX_WIDTH}, not {text}"
        )),
    }
}

impl Spec {
    /// What is wrong with formatting a value of kind `kind` with this spec,
    /// if anything: `.precision` is for a float, a radix for an integer,
    /// `0` for a number.
    ///
    /// # Errors
    ///
    /// The message for the first part the kind doesn't take.
    pub fn check(&self, kind: Kind) -> Result<(), String> {
        if self.precision.is_some() && kind != Kind::Float {
            return Err(format!(
                "a precision (`.N`) is for a float, not {}",
                kind.name()
            ));
        }
        if self.radix.is_some() && kind != Kind::Int {
            return Err(format!(
                "`x`, `X`, `b` and `o` are for an integer, not {}",
                kind.name()
            ));
        }
        if self.zero && !matches!(kind, Kind::Int | Kind::Float) {
            return Err(format!("`0` padding is for a number, not {}", kind.name()));
        }
        Ok(())
    }

    /// `body` (the value's text, its sign included) laid out to the width:
    /// zero padding after the sign for a number with `0`, else the fill on
    /// the side the alignment leaves, `numeric` values aligning right by
    /// default and text left. Widths count characters, not bytes.
    #[must_use]
    pub fn pad(&self, body: &str, numeric: bool) -> String {
        let len = body.chars().count();
        let Some(width) = self.width.filter(|&w| w > len) else {
            return body.to_owned();
        };
        let missing = width - len;
        if self.zero && numeric {
            let (sign, digits) = match body.strip_prefix('-') {
                Some(rest) => ("-", rest),
                None => ("", body),
            };
            return format!("{sign}{}{digits}", "0".repeat(missing));
        }
        let align = self
            .align
            .unwrap_or(if numeric { Align::Right } else { Align::Left });
        let fill = |n: usize| self.fill.to_string().repeat(n);
        match align {
            Align::Left => format!("{body}{}", fill(missing)),
            Align::Right => format!("{}{body}", fill(missing)),
            Align::Center => format!("{}{body}{}", fill(missing / 2), fill(missing - missing / 2)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Align, Kind, Radix, parse};

    #[test]
    fn reads_every_part() {
        let s = parse("*^+08.3x").map(|_| ()).unwrap_err();
        assert!(s.contains("from `+`"), "{s}");
        let s = parse("*^08.3").unwrap();
        assert_eq!((s.fill, s.align, s.zero), ('*', Some(Align::Center), true));
        assert_eq!((s.width, s.precision, s.radix), (Some(8), Some(3), None));
        let s = parse(">10").unwrap();
        assert_eq!(
            (s.fill, s.align, s.width),
            (' ', Some(Align::Right), Some(10))
        );
        let s = parse("08X").unwrap();
        assert_eq!(
            (s.zero, s.width, s.radix),
            (true, Some(8), Some(Radix::UpperHex))
        );
        let s = parse("").unwrap();
        assert_eq!(
            (s.width, s.precision, s.radix, s.align),
            (None, None, None, None)
        );
        assert_eq!(parse(".3").unwrap().precision, Some(3));
        assert_eq!(parse("b").unwrap().radix, Some(Radix::Binary));
        // A fill needs an alignment after it: `<` alone is the alignment.
        assert_eq!(parse("<").unwrap().align, Some(Align::Left));
        assert_eq!(parse("<<").unwrap().fill, '<');
        assert_eq!(parse("ş>4").unwrap().fill, 'ş');
    }

    #[test]
    fn rejects_what_isnt_a_spec() {
        for bad in ["3.", "q", ".x", "5x5", ">>>", "065536", ".70000", "e"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert_eq!(parse("65535").unwrap().width, Some(65_535));
    }

    #[test]
    fn checks_the_parts_against_the_value() {
        assert!(parse(".3").unwrap().check(Kind::Float).is_ok());
        assert_eq!(
            parse(".3").unwrap().check(Kind::Int).unwrap_err(),
            "a precision (`.N`) is for a float, not an integer"
        );
        assert_eq!(
            parse("x").unwrap().check(Kind::Float).unwrap_err(),
            "`x`, `X`, `b` and `o` are for an integer, not a float"
        );
        assert_eq!(
            parse("05").unwrap().check(Kind::Text).unwrap_err(),
            "`0` padding is for a number, not a `str`"
        );
        assert!(parse("*^9").unwrap().check(Kind::Bool).is_ok());
    }

    #[test]
    fn pads_by_characters() {
        let s = parse("6").unwrap();
        assert_eq!(s.pad("12", true), "    12");
        assert_eq!(s.pad("ab", false), "ab    ");
        assert_eq!(parse("*^7").unwrap().pad("Şen", false), "**Şen**");
        assert_eq!(parse("06").unwrap().pad("-1.5", true), "-001.5");
        assert_eq!(parse("2").unwrap().pad("long", false), "long");
    }
}
