//! Stage G1c when the program runs: `str(x)` and `parse_<type>` (decision
//! 108), the bytes bridge (decisions 109 and 119), and `f"…"` strings
//! (decisions 110, 112 and 123).

mod common;

use common::{error, main, outcome, run};
use efe_interp::Options;

/// The first line of the runtime error of `body` as `main`'s body.
fn main_error(body: &str) -> String {
    let e = error(&format!("fn main() {{\n{body}\n}}\n"));
    e.lines().next().unwrap_or("").to_owned()
}

// ----- `str(x)` and `parse_<type>` -----

#[test]
fn str_agrees_with_print_for_every_type() {
    // Decision 108: one text for a value, whether printed or converted.
    let values = [
        ("i4", "-8"),
        ("i8", "-128"),
        ("i16", "-300"),
        ("i32", "123456"),
        ("i64", "-9223372036854775808"),
        ("u8", "255"),
        ("u16", "65535"),
        ("u32", "4294967295"),
        ("u64", "18446744073709551615"),
        ("f16", "0.1"),
        ("bf16", "0.1"),
        ("f32", "1e-7"),
        ("f64", "0.1"),
        ("f8e4m3", "448.0"),
        ("f8e5m2", "-0.375"),
        ("bool", "true"),
    ];
    for (ty, v) in values {
        let out = main(&format!("    let x: {ty} = {v};\n    print(x, str(x));"));
        let (printed, converted) = out.trim_end().split_once(' ').expect("two values");
        assert_eq!(printed, converted, "{ty}");
        // And it reads back (decision 108; D5).
        let out = main(&format!(
            "    let x: {ty} = {v};\n    print(parse_{ty}(str(x)) == x);"
        ));
        assert_eq!(out, "true\n", "{ty}");
    }
    // Weak values print as the type they would take alone.
    assert_eq!(
        main("    print(str(2), str(0.5), str(\"text\"));"),
        "2 0.5 text\n"
    );
}

#[test]
fn parse_errors_name_the_text_and_the_type() {
    let src = "fn main() {\n    let n = parse_i64(\"12a\");\n}\n";
    assert_eq!(
        error(src),
        "runtime error: can't read \"12a\" as `i64`\n --> t.efe:2:13\n  |\n2 |     let n = parse_i64(\"12a\");\n  |             ^^^^^^^^^^^^^^^^\n  = help: write decimal digits, as `str` does: `-42`\n"
    );
    assert_eq!(
        main_error("    let n = parse_u8(\"256\");"),
        "runtime error: \"256\" doesn't fit `u8`, which holds 0 to 255"
    );
    assert_eq!(
        main_error("    let n = parse_f32(\" 1.5\");"),
        "runtime error: can't read \" 1.5\" as `f32`"
    );
    assert_eq!(
        main_error("    let n = parse_bool(\"yes\");"),
        "runtime error: can't read \"yes\" as `bool`"
    );
    assert_eq!(
        main(
            "    print(parse_i8(\"+7\"), parse_f64(\"-inf\"), parse_u64(\"18446744073709551615\"));"
        ),
        "7 -inf 18446744073709551615\n"
    );
}

// ----- The bytes bridge -----

#[test]
fn bytes_and_back() {
    let out = main(
        "    let b = bytes(\"Şensoy\");\n    print(len(b), b, from_utf8(b), from_utf8(b[2..]), from_utf8(bytes(\"\")));",
    );
    assert_eq!(out, "7 [197, 158, 101, 110, 115, 111, 121] Şensoy ensoy \n");
}

#[test]
fn invalid_utf8_is_an_error_naming_the_byte() {
    let cases = [
        (
            "[0x61, 0xFF, 0x62]",
            "byte 1 (0xFF) doesn't start or continue a character there",
        ),
        (
            "[0x9E, 0x61]",
            "byte 0 (0x9E) doesn't start or continue a character there",
        ),
        (
            "[0x61, 0xC5]",
            "byte 1 (0xC5) starts a character the bytes end before finishing",
        ),
        (
            "[0xED, 0xA0, 0x80]",
            "byte 0 (0xED) doesn't start or continue a character there",
        ),
    ];
    for (bytes, what) in cases {
        let n = bytes.matches(',').count() + 1;
        let e = error(&format!(
            "fn main() {{\n    let b: tensor[u8; {n}] = {bytes};\n    print(from_utf8(b));\n}}\n"
        ));
        assert_eq!(
            e.lines().next(),
            Some(format!("runtime error: the bytes aren't valid UTF-8: {what}").as_str()),
            "{bytes}"
        );
        assert!(e.contains("= help: `from_utf8_lossy(b)` replaces each bad part with U+FFFD"));
        // The lossy decoding never fails: one U+FFFD per maximal bad part.
        let out = run(&format!(
            "fn main() {{\n    let b: tensor[u8; {n}] = {bytes};\n    print(len(bytes(from_utf8_lossy(b))));\n}}\n"
        ));
        assert!(out.trim_end().parse::<usize>().is_ok(), "{out}");
    }
    assert_eq!(
        main("    let b: tensor[u8; 3] = [0x61, 0xFF, 0x62];\n    print(from_utf8_lossy(b));"),
        "a\u{FFFD}b\n"
    );
}

// ----- `f"…"` strings -----

#[test]
fn interpolation_formats_each_hole() {
    let out = main(
        "    let i = 7;\n    let l: f32 = 2.718281;\n    let name = \"Şensoy\";\n    print(f\"step {i} loss {l:.3} [{name:>8}] [{name:<8}] [{name:*^10}] {{lit}} {i + 1:04}\");",
    );
    assert_eq!(
        out,
        "step 7 loss 2.718 [  Şensoy] [Şensoy  ] [**Şensoy**] {lit} 0008\n"
    );
}

#[test]
fn radix_specs_write_two_s_complement_within_the_width() {
    let out = main(
        "    print(f\"{255_u8:x} {255_u8:X} {5_u8:08b} {-1_i8:x} {-1_i4:b} {-2_i16:o} {-1:x} {0x0F:02x}\");",
    );
    assert_eq!(out, "ff FF 00000101 ff 1111 177776 ffffffffffffffff 0f\n");
}

#[test]
fn floats_take_a_precision_and_zero_padding_keeps_the_sign() {
    let out = main(
        "    let a: f64 = -1.5;\n    let b: bf16 = 0.1;\n    print(f\"{a:08.2} {a:.0} {b:.5} {b} {1e-7:.3} {2.5:>6.1}|\");",
    );
    assert_eq!(out, "-0001.50 -2 0.10010 0.1 0.000    2.5|\n");
    let out = main("    let n: f32 = 0.0;\n    print(f\"{n / n:.2} {1.0 / n:5.1} {-1.0 / n}\");");
    assert_eq!(out, "NaN   inf -inf\n");
}

#[test]
fn a_hole_without_a_spec_shows_any_value_as_print_does() {
    let src = "struct P {\n    v: i64;\n}\n\nfn main() {\n    let x: tensor[f32; 2, 2] = [[1.0, 2.0], [3.0, 4.0]];\n    print(f\"{x} {P(v: 3)} {true} {0..4}\");\n}\n";
    assert_eq!(run(src), "[[1.0, 2.0], [3.0, 4.0]] P(v: 3) true 0..4\n");
}

#[test]
fn the_colon_rule_lets_named_arguments_into_a_hole() {
    // Decision 123: the spec starts at the first `:` outside parentheses
    // and brackets, so `axis: 1` stays in the value.
    let out = main(
        "    let x: tensor[f32; 2, 3] = [[1.0, 2.0, 3.0], [0.0, 0.0, 0.0]];\n    print(f\"{mean(softmax(x, axis: 1)):.3} {sum(x, axis: 0)}\");",
    );
    assert_eq!(out, "0.333 [1.0, 2.0, 3.0]\n");
}

#[test]
fn edge_cases_that_run() {
    let out = main(
        "    let a = 1;\n    let b = 2;\n    let c = true;\n    print(f\"\");\n    print(f\"{a}{b}\");\n    print(f\"{{}}\\t\\u{15E}\\\"{a}\\\"\");\n    print(f\"{if c { a } else { b }} {[a, b][1]} { a + b }\");",
    );
    assert_eq!(out, "\n12\n{}\tŞ\"1\"\n1 2 3\n");
}

#[test]
fn a_spec_on_a_value_untyped_until_it_runs_is_checked_then() {
    let src = "fn show(u) -> _ {\n    f\"{u:.2}\"\n}\n\nfn main() {\n    print(show(1.5));\n    print(show(3));\n}\n";
    let e = error(src);
    assert_eq!(
        e.lines().next(),
        Some("runtime error: a precision (`.N`) is for a float, not an integer")
    );
    assert!(e.starts_with("runtime error"), "{e}");
    let src = "fn show(u) -> _ {\n    f\"{u:x}\"\n}\n\nfn main() {\n    print(show([1, 2]));\n}\n";
    assert_eq!(
        error(src).lines().next(),
        Some(
            "runtime error: a format spec applies to one value or a `str`, not `tensor[{integer}; 2]`"
        )
    );
}

#[test]
fn building_text_with_interpolation_in_a_loop_never_copies() {
    let src = "fn main() {\n    let mut out = \"\";\n    for i in 0..1000 {\n        out = out + f\"{i:>4},\";\n    }\n    print(len(out), out[..10]);\n}\n";
    let (out, stats) = outcome(src, &Options::default()).expect("runs");
    assert_eq!(out, "5000    0,   1,\n");
    assert_eq!(stats.copies, 0);
}

/// `examples/strings.efe` (Stage G1c) prints exactly this.
#[test]
fn the_strings_example_prints_its_table_and_bits() {
    let src = include_str!("../../../examples/strings.efe");
    let expected = "\
18 words in 84 bytes
Şensoy: 7 bytes, 6 characters, from byte 2: ensoy
word       count    share
-------------------------
to             3    16.7%
be             2    11.1%
the            2    11.1%
question       1     5.6%
mind           1     5.6%
word ae20fffe = 10101110001000001111111111111110
opcode 43, register 17, immediate 65534
immediate as signed: -2
round trip: true
text and back: -41 0.1
";
    assert_eq!(run(src), expected);
}
