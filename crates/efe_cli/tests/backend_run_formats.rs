//! Texts of values and values of texts, natively: `str(x)`, f-strings with every kind of spec, `parse_…` of every
//! type, and the bits of narrow floats. The interpreter says what has to come, and each program runs with both
//! encodings of counts.
#![cfg(windows)]

mod backend_common;

use std::fmt::Write;

use backend_common::native::{Cases, agrees_twice};
use backend_common::random::Dice;
use backend_common::{Program, file, program, text};

/// The whole types with their limits.
const WHOLE: [(&str, &str, &str); 9] = [
    ("i4", "-8", "7"),
    ("i8", "-128", "127"),
    ("i16", "-32768", "32767"),
    ("i32", "-2147483648", "2147483647"),
    ("i64", "-9223372036854775808", "9223372036854775807"),
    ("u8", "0", "255"),
    ("u16", "0", "65535"),
    ("u32", "0", "4294967295"),
    ("u64", "0", "18446744073709551615"),
];
const NARROW: [&str; 4] = ["f16", "bf16", "f8e4m3", "f8e5m2"];

/// Specs for a value of any type, but for the zeros, which only a number takes.
const SPECS: [&str; 17] = [
    "", "1", "30", "<30", ">30", "^30", "^31", "*<30", "ü^30", "🦊>30", "0>5", "<", "-^3", "030",
    "<030", "00030", "0",
];
const WITHOUT_ZEROS: usize = 13;
const BASES: [&str; 9] = ["x", "X", "b", "o", "04X", "03o", "070b", "<20x", "é^21X"];
const PLACES: [&str; 11] = [
    ".0", ".1", ".3", ".17", ".60", "012.2", ">12.2", "_^13.4", "<8.0", ".03", "1.1",
];

/// A program with these lines, in functions of 40, since one with all of them would have a huge frame.
fn lines(all: &[String]) -> String {
    let mut src = String::new();
    let mut main = String::new();
    for (i, part) in all.chunks(40).enumerate() {
        writeln!(src, "fn part{i}() {{\n{}\n}}", part.join("\n")).unwrap();
        writeln!(main, "    part{i}();").unwrap();
    }
    format!("{src}fn main() {{\n{main}}}\n")
}

/// `str(v)` and an f-string for each spec, one on a line.
fn holes(specs: &[&str]) -> String {
    let mut out = "    print(str(v));\n".to_owned();
    for spec in specs {
        let hole = if spec.is_empty() {
            "{v}".to_owned()
        } else {
            format!("{{v:{spec}}}")
        };
        writeln!(out, "    print(f\"[{hole}]\");").unwrap();
    }
    out
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn each_form_of_text() {
    agrees_twice("formats", &program(&text(&file("formats.efe"))));
}

/// Every whole type at both limits and around 0, with every kind of spec. Without a type, as an `i64` and as a `u64`.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn formats_of_whole_numbers() {
    let shown = holes(&[&SPECS[..], &BASES[..]].concat());
    let (mut src, mut main) = (String::new(), String::new());
    for (ty, low, high) in WHOLE {
        writeln!(src, "fn of_{ty}(v: {ty}) {{\n{shown}}}").unwrap();
        for value in [low, "0", "1", "7", high] {
            writeln!(main, "    of_{ty}(parse_{ty}(\"{value}\"));").unwrap();
        }
    }
    for (i, value) in ["5", "-5", "9223372036854775808"].iter().enumerate() {
        writeln!(src, "fn weak{i}() {{\n    let v = {value};\n{shown}}}").unwrap();
        writeln!(main, "    weak{i}();").unwrap();
    }
    agrees_twice(
        "formats_whole",
        &program(&format!("{src}fn main() {{\n{main}}}\n")),
    );
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn formats_of_floats() {
    const VALUES: [&str; 14] = [
        "0",
        "-0.0",
        "1",
        "-1.5",
        "0.1",
        "2.5",
        "3.5",
        "1e-5",
        "1e16",
        "-123456.789",
        "1e30",
        "NaN",
        "inf",
        "-inf",
    ];
    let shown = holes(&[&SPECS[..], &PLACES[..]].concat());
    let (mut src, mut main) = (String::new(), String::new());
    for ty in ["f32", "f64"] {
        writeln!(src, "fn of_{ty}(v: {ty}) {{\n{shown}}}").unwrap();
        for value in VALUES {
            writeln!(main, "    of_{ty}(parse_{ty}(\"{value}\"));").unwrap();
        }
    }
    for (i, value) in ["0.1", "-2.5", "1e300"].iter().enumerate() {
        writeln!(src, "fn weak{i}() {{\n    let v = {value};\n{shown}}}").unwrap();
        writeln!(main, "    weak{i}();").unwrap();
    }
    // A narrow float has a text only with a precision.
    let shown = holes(&PLACES).replace("    print(str(v));\n", "");
    for ty in NARROW {
        writeln!(
            src,
            "fn of_{ty}(s: str) {{\n    let v = parse_{ty}(s);\n{shown}}}"
        )
        .unwrap();
        for value in ["0", "-1.5", "0.1", "NaN"] {
            writeln!(main, "    of_{ty}(\"{value}\");").unwrap();
        }
    }
    agrees_twice(
        "formats_floats",
        &program(&format!("{src}fn main() {{\n{main}}}\n")),
    );
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn formats_of_texts() {
    let shown = holes(&SPECS[..WITHOUT_ZEROS]);
    let src = format!(
        "fn nothing() {{ }}
fn of_str(v: str) {{\n{shown}}}
fn of_bool(v: bool) {{\n{shown}}}
fn main() {{
    of_str(\"\");
    of_str(\"üben\");
    of_str(\"a\" + \"🦊\");
    of_bool(true);
    of_bool(1 > 2);
    let u = nothing();
    print(u, f\"{{u}}\");
}}
"
    );
    agrees_twice("formats_texts", &program(&src));
}

/// All parts of an f-string are computed before the text of one begins: a part that calls a function with an f-string
/// of its own, one inside another, and a `print` whose argument does that.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn an_f_string_inside_another() {
    let src = "fn inner(n: i64) -> str { f\"<{n:03}|{str(n * 2)}>\" }
fn says(n: i64) -> i64 { print(f\"says {inner(n)}\"); n + 1 }
fn nested(n: i64) -> str { if n == 0 { \"end\" } else { f\"{n}({nested(n - 1)}){n:x}\" } }
fn main() {
    print(f\"a {inner(1)} b {inner(2):*^20} c {says(3)}\", inner(5), says(6));
    print(f\"{nested(5)}\", n: f\"{says(says(7)):>5}\");
    let mut all = \"\";
    for i in 0..20 {
        all = all + f\"{i}{inner(i)}\";
    }
    print(all);
    print(f\"{all}{all:.<700}\");
}
";
    agrees_twice("formats_nested", &program(src));
}

/// Every type at its limits and right behind them, and texts that are none of its values.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn parse_of_each_type() {
    let (mut fine, mut wrong) = (Vec::new(), Vec::new());
    for (ty, low, high) in WHOLE {
        for s in [low, high, "0", "+5", "007"] {
            fine.push(format!("    print(parse_{ty}(\"{s}\"));"));
        }
        // More than the largest, one sign too many, and no number.
        for s in [&*format!("{high}0"), "+-5", "", "1.0", " 1"] {
            wrong.push(format!("print(parse_{ty}(\"{s}\"))"));
        }
    }
    for ty in ["f16", "bf16", "f8e4m3", "f8e5m2", "f32", "f64"] {
        for s in ["0", "-0", "1.5", "1e2", "-1E-5", "0.1", "1e-400", "NaN"] {
            fine.push(format!("    print(to_bits(parse_{ty}(\"{s}\")));"));
        }
        // Some of these stop only for some of the types.
        for s in [
            "1,5", "", ".5", "5.", "65504", "1e5", "1e400", "inf", "-inf",
        ] {
            wrong.push(format!("print(to_bits(parse_{ty}(\"{s}\")))"));
        }
    }
    fine.push("    print(parse_bool(\"true\"), parse_bool(\"fal\" + \"se\"));".to_owned());
    wrong.push("print(parse_bool(\"True\"))".to_owned());
    agrees_twice("formats_parse", &program(&lines(&fine)));

    let mut src = String::from("fn main() {\n    match which() {\n");
    for (i, line) in wrong.iter().enumerate() {
        let pattern = if i + 1 == wrong.len() {
            "_".to_owned()
        } else {
            i.to_string()
        };
        writeln!(src, "        {pattern} => {{ {line}; }}").unwrap();
    }
    src += "    }\n}\n";
    let source = |which: &str| program(&format!("{src}{which}"));
    let cases = Cases::new("formats_parse_errors", &source);
    let stops = |i: &usize| cases.agree(*i).status.code() == Some(3);
    let stopped = (0..wrong.len()).filter(stops).count();
    println!("{stopped} of {} cases stop", wrong.len());
    // Those of the whole types, two for each float type, and the `bool`.
    assert!(stopped >= 58, "{stopped}");
}

/// Random numbers, widths and specs, the same in each run. `EFE_SEED=5` takes the seed 5 in place of these.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn random_formats() {
    let chosen = std::env::var("EFE_SEED");
    let seeds = chosen.map_or_else(
        |_| vec![1, 2],
        |s| vec![s.parse().expect("EFE_SEED is a number")],
    );
    for seed in seeds {
        // The folder has the name, so a failure says which seed it was.
        agrees_twice(&format!("formats_random_{seed}"), &random_program(seed));
    }
}

/// A program that formats 600 random values.
fn random_program(seed: u64) -> Program {
    let mut dice = Dice(seed);
    let mut all = Vec::new();
    for _ in 0..600 {
        let side = dice.pick(&["", "<", ">", "^", "é^", "0<", "*>"]);
        let zero = dice.pick(&["", "", "0"]);
        let width = match dice.below(3) {
            0 => String::new(),
            1 => (1 + dice.below(9)).to_string(),
            _ => (1 + dice.below(80)).to_string(),
        };
        let (ty, value, last) = if dice.percent(50) {
            let (ty, low, high) = dice.pick(&WHOLE);
            let (low, high): (i128, i128) = (low.parse().unwrap(), high.parse().unwrap());
            let value = low + i128::from(dice.next()) % (high - low + 1);
            let base = dice.pick(&["", "x", "X", "b", "o"]);
            (ty, value.to_string(), base.to_owned())
        } else {
            let places = if dice.percent(70) {
                format!(".{}", dice.below(25))
            } else {
                String::new()
            };
            let bits = dice.next();
            if dice.percent(50) {
                ("f64", format!("{:?}", f64::from_bits(bits)), places)
            } else {
                let half = u32::try_from(bits >> 32).expect("32 bits");
                ("f32", format!("{:?}", f32::from_bits(half)), places)
            }
        };
        all.push(format!("    let v = parse_{ty}(\"{value}\"); print(f\"{{v:{side}{zero}{width}{last}}}\", str(v));"));
    }
    program(&lines(&all))
}
