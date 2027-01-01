//! What the runtime does with the bytes of a text: reading numbers, comparing, the form that a literal has,
//! and format specs, natively and against the interpreter.
//!
//! **The backend doesn't know these functions yet.** So the runtime has a change here: a number in front of a
//! text says which function gets the text, and `print` shows what it gives.
#![cfg(windows)]

mod backend_common;

use std::fmt::Write;
use std::sync::OnceLock;

use backend_common::lines;
use backend_common::native::{Cases, WHICH, build, output, show};
use backend_common::random::seeds;
use backend_common::{Program, compile_tool, compile_with, program, raw, runtime};
use efe_interp::{Options, Stop};
use efe_ir::Module;

/// For `print(what, text)`: up to 16, the text is read as the type with that code.
const QUOTED: u64 = 20;
const LETTERS: u64 = 21;
/// Takes two texts.
const COMPARE: u64 = 22;
/// The value and its code stand in front, and the text is the spec.
const WHOLE: u64 = 30;
const FLOAT: u64 = 31;
/// Takes the text of a value, and the spec.
const PADDED_TEXT: u64 = 32;
const PADDED_NUMBER: u64 = 34;

/// The runtime for these tests. Behind the digits of a float it has room for the last
/// three numbers and the first text.
fn changed() -> (String, String) {
    let runtime = runtime(&|path, text| {
        if path != "print.efe" {
            return text;
        }
        let mut text = format!("import format;\nimport parse;\nimport strings;\n{text}");
        for (old, new) in [
            (
                "\npub fn uint(v: u64) {\n    output.number(v);\n}\n",
                "
pub fn uint(v: u64) {
    raw.store64(raw.state() + 656, raw.load64(raw.state() + 648));
    raw.store64(raw.state() + 648, raw.load64(raw.state() + 640));
    raw.store64(raw.state() + 640, v);
}
",
            ),
            (
                "\npub fn text(s: u64) {\n    output.text(s);\n}\n",
                "
pub fn text(s: u64) {
    let what = raw.load64(raw.state() + 640);
    if what == 22 || what == 32 || what == 34 {
        raw.store64(raw.state() + 640, what + 1);
        raw.store64(raw.state() + 664, s);
        return;
    }
    let code = raw.load64(raw.state() + 648);
    let value = raw.load64(raw.state() + 656);
    let first = raw.load64(raw.state() + 664);
    raw.store64(raw.state() + 640, 0);
    if what == 0 { output.text(s); }
    if what == 1 { boolean(parse.boolean(s)); }
    if what > 1 && what < 11 { output.number(parse.whole(s, what)); }
    if what > 10 && what < 17 { output.number(parse.float(s, what)); }
    if what == 20 { output.byte(91); strings.quoted(s, 0); output.byte(93); }
    if what == 21 { output.number(strings.count(s)); }
    if what == 23 {
        boolean(strings.equal(first, s));
        output.byte(32);
        boolean(strings.less(first, s));
    }
    if what == 30 { format.whole(code, value, s); }
    if what == 31 { format.float(code, value, s); }
    if what == 33 { format.padded(first, s, false); }
    if what == 35 { format.padded(first, s, true); }
}
",
            ),
        ] {
            assert_eq!(text.matches(old).count(), 1, "{old}");
            text = text.replace(old, new);
        }
        text
    });
    let raw = raw();
    let old = "  .zero 576 ";
    assert_eq!(raw.matches(old).count(), 1);
    (runtime, raw.replace(old, "  .zero 608 "))
}

fn compiled(programs: &[Program]) -> Vec<String> {
    let (runtime, raw) = changed();
    compile_with(&runtime, &raw, programs)
}

fn literal(text: &str) -> String {
    format!("\"{}\"", efe_lexer::escape(text))
}

/// Every type that `parse` reads, with its code, and how the interpreter shows the word of its value.
const TYPES: [(&str, u64, &str); 16] = [
    ("bool", 1, "X"),
    ("i4", 2, "to_bits(i64(X))"),
    ("i8", 3, "to_bits(i64(X))"),
    ("i16", 4, "to_bits(i64(X))"),
    ("i32", 5, "to_bits(i64(X))"),
    ("i64", 6, "to_bits(X)"),
    ("u8", 7, "X"),
    ("u16", 8, "X"),
    ("u32", 9, "X"),
    ("u64", 10, "X"),
    ("f16", 11, "to_bits(X)"),
    ("bf16", 12, "to_bits(X)"),
    ("f32", 13, "to_bits(X)"),
    ("f64", 14, "to_bits(X)"),
    ("f8e4m3", 15, "to_bits(X)"),
    ("f8e5m2", 16, "to_bits(X)"),
];

#[track_caller]
fn same_lines(test: &str, lines: &[(String, String)]) {
    lines::same_lines(test, lines, &compiled, &|folder, got| {
        build(folder, got, &str::to_owned)
    });
}

/// `parse` of a text in every type that can hold it.
fn parsed(text: &str, out: &mut Vec<(String, String)>) {
    let literal = literal(text);
    for (name, code, shown) in TYPES {
        if why(name, text).is_none() {
            let value = shown.replace('X', &format!("parse_{name}({literal})"));
            out.push((
                format!("print({code}_u64, {literal});"),
                format!("print(\"\", {value});"),
            ));
        }
    }
}

/// The error of `parse_…(text)` in the interpreter, with its hint.
fn why(name: &str, text: &str) -> Option<(String, Option<String>)> {
    static TOOL: OnceLock<Module> = OnceLock::new();
    let tool = TOOL.get_or_init(|| {
        let ways: String = TYPES
            .iter()
            .map(|t| {
                format!(
                    "    if args[0] == \"{0}\" {{ print(parse_{0}(args[1])); }}\n",
                    t.0
                )
            })
            .collect();
        compile_tool(&format!("fn main(args: list[str]) {{\n{ways}}}\n"))
    });
    let args = [name.to_owned(), text.to_owned()];
    match efe_interp::run_with_args(tool, &args, &mut Vec::new(), &Options::default()) {
        Ok(_) => None,
        Err(Stop::Error(e)) => Some((e.message, e.hint)),
        Err(other) => panic!("{other:?}"),
    }
}

/// `odd` * 2^power in decimal, with all its digits.
fn exact(odd: u64, power: i32) -> String {
    let mut digits: Vec<u32> = odd
        .to_string()
        .bytes()
        .rev()
        .map(|b| u32::from(b - b'0'))
        .collect();
    // 2^-1 is 5 / 10.
    let by = if power < 0 { 5 } else { 2 };
    for _ in 0..power.unsigned_abs() {
        let mut carry = 0;
        for d in &mut digits {
            let v = *d * by + carry;
            *d = v % 10;
            carry = v / 10;
        }
        if carry > 0 {
            digits.push(carry);
        }
    }
    let places = if power < 0 {
        power.unsigned_abs() as usize
    } else {
        0
    };
    while digits.len() <= places {
        digits.push(0);
    }
    let mut out = String::new();
    for (i, d) in digits.iter().enumerate().rev() {
        out.push(char::from_digit(*d, 10).expect("a digit"));
        if i == places && places > 0 {
            out.push('.');
        }
    }
    out
}

/// The float types: their code, the bits of a fraction, and the exponent of the last bit of the smallest and of
/// the largest numbers.
const FLOATS: [(&str, u32, i32, i32); 6] = [
    ("f16", 10, -24, 5),
    ("bf16", 7, -133, 120),
    ("f32", 23, -149, 104),
    ("f64", 52, -1074, 971),
    ("f8e4m3", 3, -9, 4),
    ("f8e5m2", 2, -16, 13),
];

/// The points halfway between two floats of every type, with all digits, and the texts just above and just below
/// them. So nothing but the last digit decides, up to 1,075 places behind the point.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn parse_beside_halfway_points() {
    let mut lines = Vec::new();
    for (name, fraction, low, high) in FLOATS {
        let (_, code, shown) = TYPES
            .into_iter()
            .find(|t| t.0 == name)
            .expect("the type is there");
        let hidden = 1_u64 << fraction;
        let mut points = Vec::new();
        // Beside 0, the smallest numbers, and the smallest and the largest of each exponent.
        for v in [0, 1, 2, hidden - 1, hidden, hidden + 1] {
            points.push((2 * v + 1, low - 1));
        }
        let step = ((high - low) / 12).max(1);
        for e in (low + 1..=high)
            .step_by(step as usize)
            .chain([-(fraction as i32), high])
        {
            for v in [hidden, hidden + 2, 2 * hidden - 2] {
                points.push((2 * v + 1, e - 1));
            }
        }
        for (odd, power) in points {
            let middle = exact(odd, power);
            let point = if middle.contains('.') { "" } else { "." };
            let above = format!("{middle}{point}{}1", "0".repeat(30));
            // The last digit isn't 0, except in a whole number.
            let (digits, zeros) = middle.split_at(middle.trim_end_matches('0').len());
            let (front, last) = digits.split_at(digits.len() - 1);
            let last = last.parse::<u32>().expect("a digit") - 1;
            let below = format!("{front}{last}{}{point}999", zeros.replace('0', "9"));
            let mut texts = vec![above, below];
            // A whole number that is 1 above the point: what is above it then stands before the decimal point,
            // where `parse.nearest` cuts digits off.
            if zeros.is_empty() && point == "." && last < 8 {
                texts.push(format!("{front}{}", last + 2));
            }
            texts.push(middle);
            for text in texts {
                let literal = literal(&text);
                let value = shown.replace('X', &format!("parse_{name}({literal})"));
                lines.push((
                    format!("print({code}_u64, {literal});"),
                    format!("print(\"\", {value});"),
                ));
            }
        }
    }
    same_lines("parse_beside_halfway_points", &lines);
}

/// Texts that are numbers of some type, with each form of the grammar and each limit.
const NUMBERS: &[&str] = &[
    "0",
    "-0",
    "+0",
    "7",
    "-8",
    "8",
    "-9",
    "127",
    "-128",
    "128",
    "255",
    "256",
    "32767",
    "-32768",
    "65535",
    "2147483647",
    "-2147483648",
    "4294967295",
    "9223372036854775807",
    "-9223372036854775808",
    "9223372036854775808",
    "18446744073709551615",
    "+18446744073709551615",
    "000000000000000000000000000007",
    "-000128",
    "true",
    "false",
    "0.0",
    "-0.0",
    "1.5",
    "+1.5",
    "-1.5e3",
    "1E5",
    "1e+5",
    "1e-5",
    "00.100",
    "1e0",
    "0e99999999999999999999999",
    "1e-99999999999999999999999",
    "-1e-400",
    "inf",
    "+inf",
    "-inf",
    "NaN",
    "1.7976931348623157e308",
    "1.7976931348623158e308",
    "1.7976931348623158079e308",
    "4.9e-324",
    "5e-324",
    "2.4703282292062327e-324",
    "2.4703282292062328e-324",
    "9.9e-324",
    "1e-323",
    "2.2250738585072011e-308",
    "2.2250738585072014e-308",
    "3.4028235e38",
    "3.4028235677973362e38",
    "1e-45",
    "7.0e-46",
    "7.1e-46",
    "65504",
    "65519.99",
    "3.3895314e38",
    "448",
    "463.99",
    "464",
    "57344",
    "61439.9",
    "999999999999999999",
    "1000000000000000000",
    "9007199254740993",
    "9007199254740993.00000000000000000000000000000000000001",
    "123456789012345678901234567890",
    "0.1",
    "0.3",
    "1.000000059604644775390625000001",
];

/// Texts that are no number, or none that the type holds.
const WRONG: &[&str] = &[
    "",
    " 1",
    "1 ",
    "+",
    "-",
    "--5",
    "-+5",
    "++5",
    "+-5",
    "+-0",
    "+-999",
    "+-",
    "+-+5",
    "1_000",
    "0x10",
    "1.",
    ".5",
    "1.5.",
    "1e",
    "1e+",
    "1e5.0",
    "e5",
    "nan",
    "-NaN",
    "Na",
    "NaNN",
    "in",
    "inff",
    "-in",
    "Inf",
    "infinity",
    "True",
    "truee",
    "tru",
    "1,5",
    "٣",
    "18446744073709551616",
    "99999999999999999999999999999999999999999999999",
    "-1",
    "256",
    "1e309",
    "-1e99999999999999999999",
    "1.7976931348623159e308",
    "3.4028236e38",
    "65520",
    "465",
    "61440",
    "3.4e38",
    "tab\tquote\"back\\line\nreturn\rnull\0",
    "\u{200b}\u{1f980}é\u{7f}\u{ad}",
    "1234567890123456789012345678901234567890x",
    "ääääääääääääääääääääääääääääääääääääääää",
    "ääääääääääääääääääääääääääääääääääääääää🦀",
    "1234567890123456789012345678901234567890.",
];

/// Every one of these texts in every type: the value, or the message with its hint.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn parse_of_every_type() {
    let mut lines = Vec::new();
    let mut errors = Vec::new();
    for text in NUMBERS.iter().chain(WRONG) {
        parsed(text, &mut lines);
        for (name, code, _) in TYPES {
            if let Some(why) = why(name, text) {
                errors.push((code, *text, why));
            }
        }
    }
    // A text that fits is read, and none is there without an error somewhere.
    assert!(
        lines.len() > 300 && errors.len() > 500,
        "{} {}",
        lines.len(),
        errors.len()
    );
    same_lines("parse_of_every_type", &lines);

    let arms: String = errors
        .iter()
        .enumerate()
        .map(|(k, e)| {
            format!(
                "        {k} => {{ print({}_u64, {}); }}\n",
                e.0,
                literal(e.1)
            )
        })
        .collect();
    let source = |which: &str| {
        program(&format!(
            "{which}fn main() {{\n    match which() {{\n{arms}        _ => {{}}\n    }}\n}}\n"
        ))
    };
    let got = compiled(&[source(WHICH)]).remove(0);
    let native = Cases::of("parse_errors", &got, &source);
    // The messages for one text differ only in the type, so a fifth of them is enough. There are 16 types, so that
    // is another one each time. One type has no infinity, and a message of its own for that.
    for (k, (code, text, (message, hint))) in errors.iter().enumerate() {
        if k % 5 != 0 && !(*code == 15 && text.ends_with("inf")) {
            continue;
        }
        let ran = output(&mut native.native(k));
        let said = String::from_utf8_lossy(&ran.stderr).into_owned();
        assert_eq!(ran.status.code(), Some(3), "{text:?}: {}", show(&ran));
        assert_eq!(
            said.lines().next(),
            Some(&*format!("runtime error: {message}"))
        );
        let help = said.lines().find_map(|l| l.split_once("= help: "));
        assert_eq!(help.map(|h| h.1), hint.as_deref(), "{text:?}: {said}");
    }
}

/// Random texts that are numbers: up to 40 digits, with a point and an exponent.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn parse_of_random_numbers() {
    for seed in seeds() {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut dice = |n: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 20) % n
        };
        let mut lines = Vec::new();
        for _ in 0..400 {
            let mut text = ["", "", "-", "+"][dice(4) as usize].to_owned();
            let most = [5, 20, 40][dice(3) as usize];
            for _ in 0..=dice(most) {
                text.push(char::from(b'0' + dice(10) as u8));
            }
            if dice(2) == 0 {
                text.push('.');
                for _ in 0..=dice(most) {
                    text.push(char::from(b'0' + dice(10) as u8));
                }
            }
            match dice(4) {
                0 => write!(text, "e-{}", dice(40)).unwrap(),
                1 => write!(text, "E{}", dice(30)).unwrap(),
                2 => write!(text, "e-{}", dice(350)).unwrap(),
                _ => {}
            }
            parsed(&text, &mut lines);
        }
        same_lines(&format!("parse_of_random_numbers{seed}"), &lines);
    }
}

/// How texts are ordered, whether they are equal, how many letters they have, and how a literal shows them.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn texts_as_they_are() {
    let mut texts: Vec<String> = [
        "",
        "a",
        "b",
        "ab",
        "abc",
        "ä",
        "ä\u{308}",
        "é",
        "€",
        "🦀",
        "\u{ffff}",
        "\u{10ffff}",
        "a\0",
        "\"\\\n\t\r",
        "\u{1}\u{1b}\u{7f}\u{80}\u{9f}\u{a0}",
        "\u{200b}\u{feff}\u{e0001}",
        "12345678",
        "12345679",
        "1234567",
        "123456781",
        "1234567812345678",
        "1234567812345679",
        "1234567812345678\0",
    ]
    .map(str::to_owned)
    .to_vec();
    for n in [7, 8, 9, 15, 16, 17, 300] {
        for last in ["x", "y", "ÿ"] {
            texts.push(format!("{}{last}", "k".repeat(n - 1)));
        }
    }
    let mut lines = Vec::new();
    for a in &texts {
        let a = literal(a);
        // A list shows its texts as literals, between two brackets.
        lines.push((
            format!("print({QUOTED}_u64, {a});"),
            format!("print(\"\", [{a}]);"),
        ));
        lines.push((
            format!("print({LETTERS}_u64, {a});"),
            format!("print(\"\", len(chars({a})));"),
        ));
        for b in &texts {
            let b = literal(b);
            lines.push((
                format!("print({COMPARE}_u64, {a}, {b});"),
                format!("print(\"\", \"\", {a} == {b}, {a} < {b});"),
            ));
        }
    }
    same_lines("texts_as_they_are", &lines);
}

/// Whole numbers in each base and type, by the spec alone. Then texts and numbers in a width.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn specs_of_whole_numbers_and_widths() {
    let mut lines = Vec::new();
    for (name, code, low, high) in [
        ("i4", 2, -8, 7),
        ("i8", 3, i64::from(i8::MIN), 127),
        ("i16", 4, i64::from(i16::MIN), 32767),
        ("i32", 5, i64::from(i32::MIN), 2147483647),
        ("i64", 6, i64::MIN, i64::MAX),
        ("u8", 7, 0, 255),
        ("u16", 8, 0, 65535),
        ("u32", 9, 0, 4294967295),
        ("u64", 10, 0, i64::MAX),
    ] {
        for v in [low, low + 1, 0, 1, 5, high / 3, high] {
            for spec in ["x", "X", "b", "o", "0"] {
                lines.push((
                    format!(
                        "print({}_u64, {code}_u64, {WHOLE}_u64, \"{spec}\");",
                        v as u64
                    ),
                    format!(
                        "print(\"\", \"\", \"\", f\"{{{name}(i64_from_bits({}_u64)):{spec}}}\");",
                        v as u64
                    ),
                ));
            }
        }
    }
    let specs = [
        "0", "1", "3", "4", "5", "12", "<9", ">9", "^9", "^10", "*<9", "é>9", "🦀^8", "<<6", ">^7",
        "^^7", "08", "-^08", "0<8", "0>8", "00", "300",
    ];
    for spec in specs {
        // `0` is for numbers.
        let zeros = spec.starts_with('0') || spec == "-^08";
        for text in ["", "a", "-1", "äöü", "🦀🦀 x"] {
            if !zeros {
                let text = literal(text);
                let n = lines.len();
                lines.push((
                    format!("print({PADDED_TEXT}_u64, {text}, \"{spec}\");"),
                    format!("let t{n} = {text}; print(\"\", \"\", f\"{{t{n}:{spec}}}\");"),
                ));
            }
        }
        for number in ["0", "-1", "12345", "-123456789"] {
            let n = lines.len();
            lines.push((
                format!("print({PADDED_NUMBER}_u64, \"{number}\", \"{spec}\");"),
                format!("let t{n} = {number}; print(\"\", \"\", f\"{{t{n}:{spec}}}\");"),
            ));
        }
    }
    same_lines("specs_of_whole_numbers_and_widths", &lines);
}

/// Numbers without a type: a whole one counts as an `i64` or a `u64`, and a float as an `f32`, or as an `f64`
/// that no `f32` holds.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn specs_of_numbers_without_a_type() {
    let mut lines = Vec::new();
    for spec in ["x", "X", "b", "o", "0"] {
        for (code, word, text) in [
            (17_u64, 255, "255"),
            (17, u64::MAX, "-1"),
            (17, 1 << 63, "-9223372036854775808"),
            (18, u64::MAX, "18446744073709551615"),
        ] {
            lines.push((
                format!("print({word}_u64, {code}_u64, {WHOLE}_u64, \"{spec}\");"),
                format!("print(\"\", \"\", \"\", f\"{{{text}:{spec}}}\");"),
            ));
        }
    }
    for spec in [".0", ".3", ".20", ".60", "0"] {
        for x in [
            0.1,
            0.3,
            2.5,
            -0.5,
            16777217.0,
            1e-50,
            1e22,
            3.4028235e38,
            1e39,
            -1e300,
        ] {
            lines.push((
                format!(
                    "print({}_u64, 19_u64, {FLOAT}_u64, \"{spec}\");",
                    f64::to_bits(x)
                ),
                format!("print(\"\", \"\", \"\", f\"{{{x:?}:{spec}}}\");"),
            ));
        }
    }
    same_lines("specs_of_numbers_without_a_type", &lines);
}

/// Floats with a precision: each type, the limits, numbers that lie halfway, and random ones.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn specs_of_floats() {
    let mut lines = Vec::new();
    let mut line = |code: u64, bits: u64, spec: &str| {
        let value = match code {
            11 => format!("f16_from_bits(u16({bits}_u64))"),
            12 => format!("bf16_from_bits(u16({bits}_u64))"),
            13 => format!("f32_from_bits(u32({bits}_u64))"),
            14 => format!("f64_from_bits({bits}_u64)"),
            15 => format!("f8e4m3_from_bits(u8({bits}_u64))"),
            _ => format!("f8e5m2_from_bits(u8({bits}_u64))"),
        };
        lines.push((
            format!("print({bits}_u64, {code}_u64, {FLOAT}_u64, \"{spec}\");"),
            format!("print(\"\", \"\", \"\", f\"{{{value}:{spec}}}\");"),
        ));
    };
    for x in [
        0.0,
        -0.0,
        0.5,
        1.5,
        2.5,
        -0.5,
        0.25,
        0.125,
        0.375,
        9.5,
        99.5,
        999_999_999.5,
        0.999_999_999_9,
        1e22,
        1e23,
        0.1,
        0.05,
        0.005,
        5e-324,
        2.225e-308,
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        4503599627370496.5,
        4503599627370495.5,
        9007199254740993.0,
        123_456_789.987_654_33,
    ] {
        for spec in [
            ".0", ".1", ".2", ".3", ".8", ".9", ".10", ".17", ".18", ".27", ".60", ".1073",
            ".1074", ".1100", "0",
        ] {
            line(14, f64::to_bits(x), spec);
            if spec.len() < 4 {
                line(13, u64::from((x as f32).to_bits()), spec);
            }
        }
    }
    for (code, last, step) in [
        (11, 0xffff_u64, 977),
        (12, 0xffff, 977),
        (15, 0xff, 5),
        (16, 0xff, 5),
    ] {
        for bits in (0..=last).step_by(step).chain([last / 2, last]) {
            line(code, bits, ".2");
            line(code, bits, ".20");
        }
    }
    for seed in seeds() {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        for _ in 0..300 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            line(14, state, &format!(".{}", state % 40));
            let near_one = (state % (1 << 52)) | ((980 + (state >> 52) % 90) << 52);
            line(14, near_one, &format!(".{}", state % 23));
            line(13, state >> 32, &format!(".{}", state % 20));
        }
    }
    same_lines("specs_of_floats", &lines);
}
