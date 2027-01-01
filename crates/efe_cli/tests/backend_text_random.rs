//! The random programs with the forms of increment 2, as far as no program has to run natively:
//! each case ends as the generator says, and together they have every form that the backend covers.
//! `backend_run_random.rs` runs the same programs natively.

mod backend_common;

use std::sync::Mutex;
use std::time::Duration;

use backend_common::program;
use backend_common::random::{
    Case, SEEDS, Sample, compile_samples, each, seeds, shrink, wide_sample,
};
use backend_common::results;
use backend_common::texts::tool;
use backend_common::well_formed;

/// What the lists in `covered.efe` have and no program can: the checker never makes a `bool` of a
/// number without a type.
const NEVER: [&str; 1] = ["no adapt bool"];

/// Each report of increment 2 in `runtime/fail.efe` that a checked program can reach: how the name of a
/// case starts, and what the error has. The list is kept by hand, so a new report doesn't fail a test. The variable of a loop over typed numbers is an `i64` if it isn't of
/// their type, and holds every number of a type with a sign. So nothing gets to `range_first_i64` and
/// `range_last_i64`.
const ERRORS: [(&str, &str); 52] = [
    ("Overflow(I64, \"+\")", "`+` overflows `i64`: "),
    ("Overflow(I64, \"-\")", "`-` overflows `i64`: "),
    ("Overflow(I64, \"*\")", "`*` overflows `i64`: "),
    (
        "Overflow(I64, \"neg\")",
        "`-` overflows `i64`: 9223372036854775808 ",
    ),
    (
        "Overflow(I64, \"/\")",
        "`/` overflows `i64`: 9223372036854775808 ",
    ),
    (
        "Overflow(I64, \"abs\")",
        "`abs` overflows `i64`: 9223372036854775808 ",
    ),
    ("Overflow(I64, \"**\")", "`**` overflows `i64`: "),
    ("Overflow(U64, \"+\")", "`+` overflows `u64`: "),
    ("Overflow(U64, \"-\")", "`-` overflows `u64`: -"),
    ("Overflow(U64, \"*\")", "`*` overflows `u64`: "),
    ("Overflow(U64, \"far\")", "` overflows `u64`, which holds "),
    ("Overflow(U64, \"neg\")", "`-` overflows `u64`: -"),
    (
        "Overflow(U64, \"**\")",
        "`**` overflows `u64`: 18446744073709551616 ",
    ),
    ("Overflow(U32, \"*\")", "`*` overflows `u32`: "),
    ("Overflow(U32, \"far\")", "`*` overflows `u32`: 184467440"),
    ("Overflow(I4, \"+\")", "`+` overflows `i4`: "),
    ("Overflow(U16, \"-\")", "`-` overflows `u16`: -"),
    ("Overflow(I8, \"*\")", "`*` overflows `i8`: "),
    ("Overflow(U8, \"neg\")", "`-` overflows `u8`: -"),
    ("Overflow(I8, \"/\")", "`/` overflows `i8`: 128 "),
    ("Overflow(I16, \"abs\")", "`abs` overflows `i16`: 32768 "),
    ("Overflow(I32, \"**\")", "`**` overflows `i32`: 4294967296 "),
    ("LargePower(true)", "`3 ** 100` overflows `i"),
    ("LargePower(false)", "`3 ** 100` overflows `u"),
    ("NegativePower", " can't be raised to a negative power: "),
    ("Zero(\"/\", I64)", "integer division by zero: "),
    ("Zero(\"%\", I64)", "integer remainder by zero: "),
    ("Zero(\"/\", I16)", "integer division by zero: "),
    ("Zero(\"%\", I16)", "integer remainder by zero: "),
    ("Zero(\"/\", U64)", "integer division by zero: "),
    ("Zero(\"%\", U64)", "integer remainder by zero: "),
    ("Convert(I32, true)", " to `i32`, which holds "),
    ("Convert(I32, false)", " to `i32`, which holds "),
    ("Convert(U64, true)", " to `u64`, which holds "),
    ("ConvertUntyped", "can't convert "),
    ("CutOff(U64)", " to `u64`"),
    ("NaN", "can't convert NaN to `"),
    (
        "NegativeCount(\"<<\")",
        "a shift count can't be negative: -",
    ),
    ("LargeCount(\">>\", Signed)", "shift count "),
    ("LargeCount(\">>\", Unsigned)", "shift count "),
    ("LargeCount(\"<<\", Untyped)", "shift count "),
    ("OpenRange", "a `for` loop needs a range with an end"),
    ("FirstNumber(U64)", "this range starts at 92233720368547758"),
    ("LastNumber(U64)", "this range goes to 92233720368547758"),
    ("LastOfTwo", "this range goes to 92233720368547758"),
    (
        "FirstNumber(Whole)",
        "this range starts at 92233720368547758",
    ),
    ("LastNumber(Whole)", "this range goes to 92233720368547758"),
    ("Divided(F32, true)", "can't become `f32`"),
    ("Divided(F32, false)", "can't become `f32`"),
    ("Divided(Real, true)", "can't become `a float`"),
    ("LargeFloat(", " to `f32`, whose largest finite value is "),
    ("one block more", "too deeply nested: more than 5000 blocks"),
];

/// The same seed gives the same program on every system.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn wide_programs_are_the_same_everywhere() {
    const HASHES: [u64; 2] = [0xd3f9_8bd6_fd3e_e7fd, 0x4e2f_4aa6_22bb_d37e];
    let got = SEEDS.map(|seed| wide_sample(seed).hash());
    assert_eq!(got, HASHES, "other programs, now {got:#018x?}");
}

/// Each case ends as it has to, in the interpreter. Each error of the list has one in two seeds in
/// a row.
///
/// `EFE_SEEDS=100..300 cargo test --release -p efe_cli --test backend_text_random wide_programs_end`
/// checks others.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn wide_programs_end_as_they_have_to() {
    let all = Mutex::new(Vec::new());
    each(&seeds(), |seed| {
        let sample = wide_sample(seed);
        let ends = sample.guard(|| sample.ends());
        for (case, end) in sample.cases.iter().zip(ends) {
            if let Case::Says { what, .. } = case {
                all.lock().expect("no panic").push((what.clone(), end));
            }
        }
    });
    if seeds().len() < 2 {
        return;
    }
    let all = all.into_inner().expect("no panic");
    let left: Vec<_> = ERRORS
        .iter()
        .filter(|(what, part)| {
            !all.iter()
                .any(|(w, e)| w.starts_with(what) && e.contains(part))
        })
        .collect();
    assert!(left.is_empty(), "no case stops with these: {left:#?}");
}

/// Two seeds in a row have every op and every type that the backend covers.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn wide_programs_have_everything() {
    let forms = tool("forms");
    let irs = |seed: u64| [seed, seed + 1].map(|s| wide_sample(s).program().ir);
    each(&seeds(), |seed| {
        let left = results(&forms, &irs(seed)).remove(0);
        let left: Vec<&str> = left.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(
            left,
            NEVER,
            "no program of the seeds {seed} and {} has these",
            seed + 1
        );
    });
    // The tool notices what is missing.
    let few = results(&forms, &[program("fn main() { print(1_i64); }\n").ir]).remove(0);
    assert!(few.lines().count() > 400, "{few}");
    assert!(few.contains("no bitxor u16\n") && !few.contains("no print i64\n"));
}

/// The backend compiles them, and the scan finds nothing. On Windows, `backend_run_random` does
/// this, and runs them too.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn wide_programs_compile() {
    if cfg!(windows) {
        return;
    }
    let seeds = seeds();
    let few: Vec<u64> = (0..seeds.len() as u64).step_by(4).collect();
    each(&few, |at| {
        let some = seeds.iter().skip(at as usize).take(4);
        let samples: Vec<Sample> = some.map(|&s| wide_sample(s)).collect();
        for (sample, got) in samples.iter().zip(compile_samples(&samples)) {
            sample.guard(|| {
                well_formed(&got);
                sample.frame(&got);
            });
        }
    });
}

/// A program that shows a fault becomes a few lines long. Here the fault is that a program has an op.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_program_with_a_fault_becomes_small() {
    shrink::check_lines();
    for (seed, op) in [(1, "bitxor"), (2, "bitxor"), (1, "shr")] {
        let (main, part) = wide_sample(seed).texts(0);
        let small = shrink::shrink(&main, &part, Duration::from_secs(60), &|all| {
            all.iter().position(|p| p.ir.contains(op))
        });
        let small = small.expect("it has the op");
        let text: Vec<&str> = small.files.iter().map(|f| f.1.as_str()).collect();
        let text = text.join("----- part.efe -----\n");
        println!("seed {seed}, {op}:\n{text}");
        assert!(text.lines().count() <= 12 && text.len() < 400, "{text}");
    }
    // One that doesn't show the fault.
    let none = shrink::shrink("fn main() { }", "", Duration::from_secs(9), &|_| None);
    assert!(none.is_none());
}
