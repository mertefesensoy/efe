//! The random programs with the forms of increment 2, as far as no program has to run natively:
//! each case ends as the generator says, and together they have every form that the backend covers.
//! `backend_run_random.rs` runs the same programs natively.

mod backend_common;

use std::time::Duration;

use backend_common::program;
use backend_common::random::{SEEDS, Sample, compile_samples, each, seeds, shrink, wide_sample};
use backend_common::results;
use backend_common::texts::tool;
use backend_common::well_formed;

/// What the lists in `covered.efe` have and no program can: the checker never makes a `bool` of a
/// number without a type.
const NEVER: [&str; 1] = ["no adapt bool"];

/// The same seed gives the same program on every system.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn wide_programs_are_the_same_everywhere() {
    const HASHES: [u64; 2] = [0, 0];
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
    each(&seeds(), |seed| {
        let sample = wide_sample(seed);
        sample.guard(|| sample.ends());
    });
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
