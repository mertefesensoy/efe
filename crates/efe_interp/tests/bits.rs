//! Stage G1b: the bit operators when the program runs (decisions 107, 116
//! and 117). Every operator on every integer type, `i4` included, against
//! Rust's own integer types (and a reference for `i4`, which Rust lacks);
//! shift counts out of range per type; bits pushed out are discarded while
//! arithmetic stays checked; the errors of gradual code.

mod common;

use common::{error, main, run};

/// The values a test runs every operator on, for one type: its extremes,
/// small numbers around zero and bit patterns.
fn values(ty: &str) -> Vec<i128> {
    let (lo, hi, bits): (i128, i128, u32) = match ty {
        "i4" => (-8, 7, 4),
        "i8" => (i8::MIN.into(), i8::MAX.into(), 8),
        "u8" => (0, u8::MAX.into(), 8),
        "i16" => (i16::MIN.into(), i16::MAX.into(), 16),
        "u16" => (0, u16::MAX.into(), 16),
        "i32" => (i32::MIN.into(), i32::MAX.into(), 32),
        "u32" => (0, u32::MAX.into(), 32),
        "i64" => (i64::MIN.into(), i64::MAX.into(), 64),
        _ => (0, u64::MAX.into(), 64),
    };
    if ty == "i4" {
        return (lo..=hi).collect();
    }
    let ones: i128 = (1_i128 << bits) - 1;
    let pattern = |p: i128| {
        // 0x55… and 0xAA… cut to the width, read in the type.
        let v = p & ones;
        if lo < 0 && v > hi {
            v - (1_i128 << bits)
        } else {
            v
        }
    };
    let mut v = vec![
        lo,
        hi,
        0,
        1,
        2,
        hi / 3,
        pattern(0x5555_5555_5555_5555),
        pattern(0xAAAA_AAAA_AAAA_AAAA),
    ];
    if lo < 0 {
        v.extend([-1, -2, lo + 1]);
    }
    v
}

/// `v` as an Efe array literal of type `ty`.
fn array(v: &[i128]) -> String {
    let items: Vec<String> = v.iter().map(i128::to_string).collect();
    format!("[{}]", items.join(", "))
}

/// The value `v` (any integer) reads as in `bits` bits, signed or not:
/// the low `bits` bits, two's complement. The reference for every type,
/// checked against Rust's own types where they exist.
fn wrap(v: i128, bits: u32, signed: bool) -> i128 {
    let raw = v & ((1_i128 << bits) - 1);
    if signed && raw >> (bits - 1) & 1 == 1 {
        raw - (1_i128 << bits)
    } else {
        raw
    }
}

fn width(ty: &str) -> (u32, bool) {
    let bits = ty[1..].parse().expect("a width");
    (bits, ty.starts_with('i'))
}

/// What Efe must print for `x op y` in `ty`, from Rust's own integer types
/// (from `wrap` for `i4`, which agrees with them on the others).
fn reference(ty: &str, op: &str, x: i128, y: i128) -> i128 {
    macro_rules! native {
        ($t:ty) => {{
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let (a, b) = (x as $t, y as $t);
            #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
            let c = y as u32;
            i128::from(match op {
                "&" => a & b,
                "|" => a | b,
                "^" => a ^ b,
                "!" => !a,
                "<<" => a << c,
                _ => a >> c,
            })
        }};
    }
    let (bits, signed) = width(ty);
    let via_wrap = match op {
        "&" => x & y,
        "|" => x | y,
        "^" => x ^ y,
        "!" => !x,
        "<<" => wrap(x << y, bits, signed),
        _ => x >> y,
    };
    let via_wrap = wrap(via_wrap, bits, signed);
    let native = match ty {
        "i8" => native!(i8),
        "u8" => native!(u8),
        "i16" => native!(i16),
        "u16" => native!(u16),
        "i32" => native!(i32),
        "u32" => native!(u32),
        "i64" => native!(i64),
        "u64" => native!(u64),
        _ => via_wrap,
    };
    assert_eq!(
        native, via_wrap,
        "the reference disagrees with Rust: {x} {op} {y} in {ty}"
    );
    native
}

const TYPES: [&str; 9] = ["i4", "i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64"];

#[test]
fn and_or_xor_not_on_every_integer_type() {
    for ty in TYPES {
        let v = values(ty);
        let (xs, ys): (Vec<i128>, Vec<i128>) = v
            .iter()
            .flat_map(|&x| v.iter().map(move |&y| (x, y)))
            .unzip();
        let n = xs.len();
        let src = format!(
            "fn main() {{\n    let x: tensor[{ty}; {n}] = {};\n    let y: tensor[{ty}; {n}] = {};\n    let v: tensor[{ty}; {}] = {};\n    print(x & y);\n    print(x | y);\n    print(x ^ y);\n    print(!v);\n}}\n",
            array(&xs),
            array(&ys),
            v.len(),
            array(&v)
        );
        let show = |r: Vec<i128>| array(&r);
        let expected = [
            show(
                xs.iter()
                    .zip(&ys)
                    .map(|(&x, &y)| reference(ty, "&", x, y))
                    .collect(),
            ),
            show(
                xs.iter()
                    .zip(&ys)
                    .map(|(&x, &y)| reference(ty, "|", x, y))
                    .collect(),
            ),
            show(
                xs.iter()
                    .zip(&ys)
                    .map(|(&x, &y)| reference(ty, "^", x, y))
                    .collect(),
            ),
            show(v.iter().map(|&x| reference(ty, "!", x, 0)).collect()),
        ];
        let out = run(&src);
        let got: Vec<&str> = out.lines().collect();
        assert_eq!(got, expected, "{ty}");
    }
}

#[test]
fn shifts_on_every_integer_type_and_every_count() {
    // Every count from 0 to width - 1: `<<` discards the bits it pushes
    // out (a signed result may change sign), `>>` is arithmetic on signed
    // types (decisions 107 and 117).
    for ty in TYPES {
        let (bits, _) = width(ty);
        let v = values(ty);
        let counts: Vec<i128> = (0..i128::from(bits)).collect();
        let (xs, cs): (Vec<i128>, Vec<i128>) = v
            .iter()
            .flat_map(|&x| counts.iter().map(move |&c| (x, c)))
            .unzip();
        let n = xs.len();
        // The counts are `i64`, a different type: any integer type will do.
        let src = format!(
            "fn main() {{\n    let x: tensor[{ty}; {n}] = {};\n    let c: tensor[i64; {n}] = {};\n    print(x << c);\n    print(x >> c);\n}}\n",
            array(&xs),
            array(&cs)
        );
        // Up to 1,000 elements, `print` shows every one.
        assert!(n <= 1000, "{ty}: {n} pairs");
        let out = run(&src);
        let shl: Vec<i128> = xs
            .iter()
            .zip(&cs)
            .map(|(&x, &c)| reference(ty, "<<", x, c))
            .collect();
        let shr: Vec<i128> = xs
            .iter()
            .zip(&cs)
            .map(|(&x, &c)| reference(ty, ">>", x, c))
            .collect();
        assert_eq!(out, format!("{}\n{}\n", array(&shl), array(&shr)), "{ty}");
    }
}

#[test]
fn a_shift_count_out_of_range_is_a_runtime_error_per_type() {
    for ty in TYPES {
        let (bits, _) = width(ty);
        let src = format!(
            "fn shl(x: {ty}, n: i64) -> {ty} {{\n    x << n\n}}\n\nfn main() {{\n    print(shl(1, {}));\n    print(shl(1, {bits}));\n}}\n",
            bits - 1
        );
        let e = error(&src);
        assert_eq!(
            e.lines().next().unwrap_or(""),
            format!(
                "runtime error: shift count {bits} is out of range for `{ty}`, which has {bits} bits: it must be 0 to {}",
                bits - 1
            ),
            "{ty}"
        );
        assert!(e.contains("2 |     x << n\n  |     ^^^^^^"), "{e}");
        let src = format!(
            "fn shr(x: {ty}, n: i64) -> {ty} {{\n    x >> n\n}}\n\nfn main() {{\n    print(shr(1, -1));\n}}\n"
        );
        assert_eq!(
            error(&src).lines().next(),
            Some("runtime error: a shift count can't be negative: -1")
        );
    }
}

#[test]
fn bit_operators_work_on_bits_arithmetic_is_checked() {
    // The principle (decision 117): `<<` is not multiplication. Pushing a
    // bit out is fine; the same value times two overflows.
    let out = main(
        "    let x: u8 = 0x80;\n    let y: i32 = 1;\n    print(x << 1, y << 31, (0xFF_i64 << 56) >> 56);",
    );
    assert_eq!(out, "0 -2147483648 -1\n");
    let e = main_error_text("    let x: u8 = 0x80;\n    print(x * 2);");
    assert!(
        e.starts_with("runtime error: `*` overflows `u8`: 256 is outside 0 to 255"),
        "{e}"
    );
}

fn main_error_text(body: &str) -> String {
    error(&format!("fn main() {{\n{body}\n}}\n"))
}

#[test]
fn untyped_values_shift_and_negate_as_i64() {
    let out =
        main("    let n = 4;\n    print(1 << n, !0, !5, 0xF0 >> n, 0b1010 ^ 0b0110, 0o17 & 017);");
    assert_eq!(out, "16 -1 -6 15 12 1\n");
}

#[test]
fn tensors_broadcast_through_bit_operators() {
    let out = main(
        "    let x: tensor[u16; 2, 3] = [[1, 2, 4], [8, 16, 32]];\n    print(x << 1, x & [1, 2, 0], x | 0x100, x >> [0, 1, 2]);",
    );
    assert_eq!(
        out,
        "[[2, 4, 8], [16, 32, 64]] [[1, 2, 0], [0, 0, 0]] [[257, 258, 260], [264, 272, 288]] [[1, 1, 1], [8, 8, 8]]\n"
    );
}

#[test]
fn gradual_code_reports_operands_that_are_not_integers() {
    let src = "fn f(a, b) {\n    print(a & b);\n}\n\nfn main() {\n    f(true, false);\n}\n";
    assert_eq!(
        error(src).lines().next(),
        Some("runtime error: `&` works on integers, not `bool`")
    );
    let src = "fn f(a, b) {\n    print(a << b);\n}\n\nfn main() {\n    f(1.5, 1);\n}\n";
    assert_eq!(
        error(src).lines().next(),
        Some("runtime error: `<<` works on integers, not `{float}`")
    );
    let src = "fn f(a) {\n    print(!a);\n}\n\nfn main() {\n    f(2.5);\n}\n";
    assert_eq!(
        error(src).lines().next(),
        Some("runtime error: `!` needs a `bool` or an integer, not `{float}`")
    );
}

#[test]
fn packing_three_fields_into_a_word_and_back() {
    // A 6-bit opcode, a 5-bit register and a 16-bit immediate in one `u32`.
    let src = "fn pack(op: u32, rd: u32, imm: u32) -> u32 {\n    (op & 0x3F) << 26 | (rd & 0b1_1111) << 21 | imm & 0xFFFF\n}\n\nfn main() {\n    let w = pack(0b10_1011, 17, 0xBEEF);\n    print(w, w >> 26, w >> 21 & 0x1F, w & 0xFFFF);\n}\n";
    let w: u32 = 0b10_1011 << 26 | 17 << 21 | 0xBEEF;
    assert_eq!(
        run(src),
        format!("{w} {} {} {}\n", w >> 26, w >> 21 & 0x1F, w & 0xFFFF)
    );
}

#[test]
fn shifting_out_bits_is_fine_and_overflowing_arithmetic_is_an_error_per_type() {
    // Decision 117 for every integer type: `max << 1` keeps the low bits;
    // `max * 2` is an overflow error naming the type's range.
    for ty in TYPES {
        let (bits, signed) = width(ty);
        let (lo, hi): (i128, i128) = if signed {
            (-(1_i128 << (bits - 1)), (1_i128 << (bits - 1)) - 1)
        } else {
            (0, (1_i128 << bits) - 1)
        };
        let src = format!("fn main() {{\n    let x: {ty} = {hi};\n    print(x << 1);\n}}\n");
        assert_eq!(
            run(&src),
            format!("{}\n", wrap(hi << 1, bits, signed)),
            "{ty}"
        );
        let src = format!("fn main() {{\n    let x: {ty} = {hi};\n    print(x * 2);\n}}\n");
        assert_eq!(
            error(&src).lines().next().unwrap_or(""),
            format!(
                "runtime error: `*` overflows `{ty}`: {} is outside {lo} to {hi}",
                hi * 2
            ),
            "{ty}"
        );
    }
}

#[test]
fn widths_come_from_the_types_the_checker_gave() {
    // A literal takes its type from the context before it is shifted.
    let out = main(
        "    let a: u8 = 0x80 << 1;\n    let b: i4 = 1 << 3;\n    let c: i8 = 1 << 7;\n    print(a, b, c, \"abc\"[0x80_u8 << 1]);",
    );
    assert_eq!(out, "0 -8 -128 97\n");
    // An untyped `0x80 << 1` is an `i64` 256, out of range for "abc".
    let e = error("fn main() {\n    print(\"abc\"[0x80 << 1]);\n}\n");
    assert_eq!(
        e.lines().next(),
        Some("runtime error: byte offset 256 is out of range: the `str` has 3 bytes")
    );
}

#[test]
fn untyped_code_computes_an_untyped_bit_operand_as_an_i64() {
    // Recorded choice: with a `u8` `x`, typed code reads `!0x0F` as a `u8`
    // (0xF0); untyped code computes it as the weak `i64` -16, which no `u8`
    // holds, so it fails. Converting first gives both the same value.
    let typed = "fn t(x: u8) -> u8 {\n    x & !0x0F\n}\n\nfn main() {\n    print(t(255));\n}\n";
    assert_eq!(run(typed), "240\n");
    let untyped = "fn u(x) {\n    print(x & !0x0F);\n}\n\nfn main() {\n    u(255_u8);\n}\n";
    assert_eq!(
        error(untyped).lines().next(),
        Some("runtime error: can't convert -16 to `u8`, which holds 0 to 255")
    );
    let converted = "fn u(x) {\n    print(x & !u8(0x0F));\n}\n\nfn main() {\n    u(255_u8);\n}\n";
    assert_eq!(run(converted), "240\n");
}
