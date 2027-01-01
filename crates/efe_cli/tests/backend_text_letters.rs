//! The parts of the runtime that are written on plain numbers, `runtime/letters.efe`, `decimals.efe` and
//! `sizes.efe`, run by the interpreter: against the standard library of Rust for UTF-8 and UTF-16, and against
//! the lexer for what a literal has to escape.

mod backend_common;

use std::fmt::Write;

use backend_common::{compile_tool_in, run};

/// Every letter goes through UTF-8 and back, and has the units that Rust says.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn every_letter() {
    // One sum for each 4,096 letters, in which every part of the result counts.
    let tool = compile_tool_in(
        "runtime",
        "import letters;
fn byte(c: u64, n: u64, k: u64) -> u64 {
    if n == 1 { return c; }
    let rest = (c >> ((n - 1 - k) * 6)) % 64;
    if k > 0 { return 128 + rest; }
    if n == 2 { 192 + (c >> 6) } else if n == 3 { 224 + (c >> 12) } else { 240 + (c >> 18) }
}
fn main() {
    let mut c: u64 = 0;
    let mut sum: u64 = 0;
    while c < 0x110000 {
        if c < 0xD800 || c > 0xDFFF {
            let n: u64 = if c < 0x80 { 1 } else if c < 0x800 { 2 } else if c < 0x10000 { 3 } else { 4 };
            let mut state = letters.next(0, byte(c, n, 0));
            let mut back = letters.first(byte(c, n, 0));
            let mut k: u64 = 1;
            while k < n {
                if state == 0 || state == 9 { print(\"wrong\", c); }
                state = letters.next(state, byte(c, n, k));
                back = letters.add(back, byte(c, n, k));
                k = k + 1;
            }
            if state != 0 || back != c || letters.size(byte(c, n, 0)) != n { print(\"wrong\", c); }
            sum = (sum * 31 + letters.units(c) + letters.escape(c) * 7) % 1000000007;
        }
        c = c + 1;
        if c % 4096 == 0 { print(sum); }
    }
}
",
    );
    let mut want = String::new();
    let mut sum = 0_u64;
    for c in 0..0x11_0000_u32 {
        if let Some(letter) = char::from_u32(c) {
            let mut units = [0; 2];
            let units = letter.encode_utf16(&mut units);
            let units = units
                .iter()
                .rev()
                .fold(0, |sum, u| sum * 65536 + u64::from(*u));
            let text = letter.to_string();
            let escape = match efe_lexer::escape(&text).as_bytes() {
                [b'\\', b'u', ..] => 1,
                [b'\\', how] => u64::from(*how),
                _ => 0,
            };
            sum = (sum * 31 + units + escape * 7) % 1_000_000_007;
        }
        if (c + 1) % 4096 == 0 {
            writeln!(want, "{sum}").unwrap();
        }
    }
    assert_eq!(run(&tool, &[]), want);
}

/// Bytes at each limit of the table, and beside it.
const BYTES: [u8; 24] = [
    0x00, 0x41, 0x7f, 0x80, 0x8f, 0x90, 0x9f, 0xa0, 0xbf, 0xc0, 0xc1, 0xc2, 0xdf, 0xe0, 0xe1, 0xec,
    0xed, 0xee, 0xef, 0xf0, 0xf1, 0xf3, 0xf4, 0xf5,
];

/// Whether bytes are valid, and if not, where the first wrong letter starts and whether the bytes only end
/// too early: every byte alone and in pairs, and all rows of up to four bytes of `BYTES`.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn valid_bytes() {
    let list = BYTES.map(|b| b.to_string()).join(", ");
    let tool = compile_tool_in(
        "runtime",
        &format!(
            "import letters;
/// 0 for valid bytes. Else how many are right in front of the wrong letter, times 2, plus 1, and one more if
/// the letter isn't finished.
fn check(bytes: u64, n: u64) -> u64 {{
    let mut state: u64 = 0;
    let mut start: u64 = 0;
    let mut i: u64 = 0;
    while i < n {{
        if state == 0 {{ start = i; }}
        state = letters.next(state, (bytes >> (i * 8)) % 256);
        if state == 9 {{ return start * 2 + 1; }}
        i = i + 1;
    }}
    if state == 0 {{ 0 }} else {{ start * 2 + 2 }}
}}
fn main() {{
    let list: list[u64] = [{list}];
    for a in 0_u64..256 {{
        let mut line = \"\";
        for b in 0_u64..256 {{ line = line + str(check(a + b * 256, 2)); }}
        print(check(a, 1), line);
    }}
    for a in list {{
        for b in list {{
            let mut line = \"\";
            for c in list {{
                let three = a + b * 256 + c * 65536;
                line = line + str(check(three, 3));
                for d in list {{ line = line + str(check(three + d * 16777216, 4)); }}
            }}
            print(line);
        }}
    }}
}}
"
        ),
    );
    let check = |bytes: &[u8]| match std::str::from_utf8(bytes) {
        Ok(_) => 0,
        Err(e) => e.valid_up_to() * 2 + if e.error_len().is_some() { 1 } else { 2 },
    };
    let mut want = String::new();
    for a in 0..=255 {
        write!(want, "{} ", check(&[a])).unwrap();
        for b in 0..=255 {
            write!(want, "{}", check(&[a, b])).unwrap();
        }
        want.push('\n');
    }
    for a in BYTES {
        for b in BYTES {
            for c in BYTES {
                write!(want, "{}", check(&[a, b, c])).unwrap();
                for d in BYTES {
                    write!(want, "{}", check(&[a, b, c, d])).unwrap();
                }
            }
            want.push('\n');
        }
    }
    assert!(run(&tool, &[]) == want, "the bytes that are valid differ");
}

/// Every text of up to five of these letters is a number for `decimals.next` exactly if the grammar in
/// `crates/efe_interp/src/parse.rs` says so, which is written out here a second time.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn grammar_of_numbers() {
    const LETTERS: [u8; 10] = *b"+-.0e7infN";
    let tool = compile_tool_in(
        "runtime",
        &format!(
            "import decimals;
fn main() {{
    let list: list[u64] = [{}];
    let mut size = 1;
    for n in 0..6 {{
        let mut line = \"\";
        for k in 0..size {{
            let mut state: u64 = 0;
            let mut rest = k;
            for i in 0..n {{
                state = decimals.next(state, list[rest % 10]);
                rest = rest / 10;
            }}
            if decimals.complete(state) {{ line = line + str(k) + \" \"; }}
        }}
        print(line);
        size = size * 10;
    }}
}}
",
            LETTERS.map(|b| b.to_string()).join(", ")
        ),
    );
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let number = |text: &str| {
        let body = text.strip_prefix(['+', '-']).unwrap_or(text);
        if text == "NaN" || body == "inf" {
            return true;
        }
        let (number, exponent) = body.split_once('e').unwrap_or((body, "0"));
        let (whole, rest) = number.split_once('.').unwrap_or((number, "0"));
        digits(whole)
            && digits(rest)
            && digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent))
    };
    let mut want = String::new();
    for n in 0..6 {
        for k in 0..10_usize.pow(n) {
            let text: String = (0..n)
                .map(|i| char::from(LETTERS[k / 10_usize.pow(i) % 10]))
                .collect();
            if number(&text) {
                write!(want, "{k} ").unwrap();
            }
        }
        want.push('\n');
    }
    assert_eq!(run(&tool, &[]), want);
}

/// Each number of bytes up to 2^20 gets the smallest size that holds it, and no size is missing.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn sizes_of_blocks() {
    let tool = compile_tool_in(
        "runtime",
        "import sizes;
fn main() {
    let mut k: u64 = 1;
    while k < 77 {
        print(sizes.size(k));
        k = k + 1;
    }
    let mut n: u64 = 1;
    let mut want: u64 = 1;
    while n <= 1048576 {
        if n > sizes.size(want) { want = want + 1; }
        if sizes.class(n) != want || sizes.room(n) != sizes.size(want) { print(\"wrong\", n); }
        n = n + 1;
    }
    print(want, sizes.room(1048577), sizes.room(1052672), sizes.room(1052673));
    print(sizes.grown(1), sizes.grown(64), sizes.grown(65), sizes.grown(281474976710656));
}
",
    );
    let mut want = String::new();
    for size in (1..=32).map(|k| k * 16) {
        writeln!(want, "{size}").unwrap();
    }
    for unit in (7..=17).map(|power| 1 << power) {
        for steps in 5..=8 {
            writeln!(want, "{}", steps * unit).unwrap();
        }
    }
    want += "76 1052672 1052672 1056768\n64 64 128 281474976710656\n";
    assert_eq!(run(&tool, &[]), want);
}
