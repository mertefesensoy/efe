//! What the runtime's lists need from the sizes of their items (`runtime/widths.efe`, `sizes.efe`), run by the
//! interpreter, and what the backend prints for them.

mod backend_common;

use std::fmt::Write;

use backend_common::containers::{compile_with, runtime};
use backend_common::{assemble, compile_tool_in, program, run, well_formed};

/// How many bytes an item takes, for each way to store items.
fn step(tag: u64) -> u64 {
    match tag {
        1 | 2 | 3 | 7 | 15 | 16 => 1,
        4 | 8 | 11 | 12 => 2,
        5 | 9 | 13 => 4,
        17 => 16,
        20 | 255 => 0,
        _ => 8,
    }
}

const TAGS: [u64; 20] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 20, 255,
];

/// The longest list of each kind takes at most 2^47 bytes, and one item more would take more. A full block never holds
/// more than it has room for.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn lengths_of_lists() {
    let tool = compile_tool_in(
        "runtime",
        "import sizes;
import widths;
fn main() {
    for t in [0_u64, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 20, 255] {
        let most = widths.most(t);
        print(t, widths.step(t), most, widths.bytes(t, most));
        let mut k: u64 = 2;
        while k < 77 {
            print(widths.capacity(t, sizes.size(k)));
            k = k + 1;
        }
    }
}
",
    );
    let mut want = String::new();
    for tag in TAGS {
        let step = step(tag);
        let most = match tag {
            20 => i64::MAX as u64,
            255 => 0,
            _ => ((1 << 47) - 32) / step,
        };
        let bytes = 32 + if step == 0 { 0 } else { most * step };
        assert!(bytes <= 1 << 47 && (step == 0 || bytes + step > 1 << 47));
        writeln!(want, "{tag} {step} {most} {bytes}").unwrap();
        let sizes = (2..=32_u64).map(|k| k * 16);
        let larger = (0..11).flat_map(|e| (5..=8_u64).map(move |k| (k * 128) << e));
        for room in sizes.chain(larger) {
            let fits = (room - 32).checked_div(step).unwrap_or(most);
            writeln!(want, "{fits}").unwrap();
        }
    }
    assert_eq!(run(&tool, &[]), want);
}

/// The word of a number from its lowest bytes, as Rust extends it.
#[test]
fn words_of_items() {
    let tool = compile_tool_in(
        "runtime",
        "import widths;
fn main() {
    for v in [0_u64, 1, 7, 127, 128, 248, 255, 32767, 32768, 65535, 2147483647, 2147483648, 4294967295] {
        for t in [1_u64, 2, 3, 4, 5, 7, 8, 9, 13] {
            let most: u64 = if widths.step(t) == 1 { 255 } else if widths.step(t) == 2 { 65535 } else { 4294967295 };
            if v <= most { print(widths.word(t, v)); }
        }
    }
}
",
    );
    let mut want = String::new();
    for v in [
        0_u64,
        1,
        7,
        127,
        128,
        248,
        255,
        32767,
        32768,
        65535,
        2_147_483_647,
        2_147_483_648,
        4_294_967_295,
    ] {
        for tag in [1, 2, 3, 4, 5, 7, 8, 9, 13] {
            if v < 1 << (8 * step(tag)) {
                let word = match tag {
                    2 | 3 => i64::from(v as u8 as i8) as u64,
                    4 => i64::from(v as u16 as i16) as u64,
                    5 => i64::from(v as u32 as i32) as u64,
                    _ => v,
                };
                writeln!(want, "{word}").unwrap();
            }
        }
    }
    assert_eq!(run(&tool, &[]), want);
}

/// The whole text with lists keeps to the rules that `well_formed` checks, also those of counts, and it assembles.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn text_with_lists() {
    let runtime = runtime(true, &|_, text| text);
    let program = program("fn main() {\n    print(\"h0 p0 n6 1 a0 q\");\n}\n");
    let got = compile_with(&runtime, &[program]).remove(0);
    well_formed(&got);
    assert_eq!(assemble(&got, None), "");
    for function in ["push", "pop", "insert", "remove", "set", "concat", "slice"] {
        assert!(
            got.contains(&format!("\nrt.lists.{function}:\n")),
            "{function}"
        );
    }
}
