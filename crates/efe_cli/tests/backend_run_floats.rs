//! Native programs that print floats, and that make other numbers of them. Each has the output of
//! the interpreter, and that of Rust (`backend_common/float_text.rs`).
#![cfg(windows)]

mod backend_common;

use std::process::Command;

use backend_common::float_text::{self, A_ROUND};
use backend_common::floats;
use backend_common::native::{agrees, build, folder, output, show, whole_cases};
use backend_common::random::seeds;
use backend_common::{compile, file, program, text};

/// Runs a program natively and in the interpreter, and compares both with what Rust says.
#[track_caller]
fn table(test: &str, table: &floats::Table) {
    let ran = agrees(test, &program(&table.source));
    assert_eq!(ran.status.code(), Some(0), "{test}: {}", show(&ran));
    let said = String::from_utf8(ran.stdout).expect("UTF-8");
    for (n, (got, want)) in said.lines().zip(table.want.lines()).enumerate() {
        assert_eq!(got, want, "{test}, line {}", n + 1);
    }
    assert_eq!(said, table.want, "{test}");
}

/// Every power of 2 of both types, with the numbers beside it.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn prints_every_power_of_two() {
    table("prints_every_power_of_two", &float_text::powers());
}

/// Where an exponent starts, 1e-4 and 1e16, the smallest and the largest numbers, and hard ones.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn prints_the_limits() {
    table("prints_the_limits", &float_text::limits());
}

/// Floats at random. `EFE_SEEDS=100..125 cargo test --release -p efe_cli --test backend_run_floats
/// prints_random` prints 1,000,000 others.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn prints_random_floats() {
    let chosen = std::env::var_os("EFE_SEEDS").is_some();
    let seeds = if chosen { seeds() } else { vec![1, 2] };
    for seed in &seeds {
        let first = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        table(
            &format!("prints_random_floats{seed}"),
            &float_text::random(first, 5000),
        );
    }
    println!("{} floats", seeds.len() * 5000 * A_ROUND);
}

/// The program of the golden `float_text.s`.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn each_way_to_print_a_float() {
    let program = program(&text(&file("float_text.efe")));
    let ran = agrees("each_way_to_print_a_float", &program);
    assert_eq!(ran.status.code(), Some(0), "{}", show(&ran));
}

/// Both types into every whole type, at its limits and beside them, and what has no whole number.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn floats_into_whole_numbers() {
    whole_cases(
        "floats_into_whole_numbers",
        &[float_text::conversions()],
        false,
    );
}

/// Floats without a type where they meet an `f32`, and as whole numbers.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn untyped_floats_take_a_type() {
    whole_cases("untyped_floats_take_a_type", &[float_text::adapted()], true);
}

/// The random programs of `floats.rs`, but each result is printed as a float.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn float_programs_print() {
    let chosen = std::env::var_os("EFE_SEEDS").is_some();
    for seed in if chosen { seeds() } else { (21..=26).collect() } {
        let source = floats::source(seed);
        assert!(source.contains("to_bits("));
        let source = source.replace("to_bits(", "(");
        let ran = agrees(&format!("float_programs_print{seed}"), &program(&source));
        assert_eq!(ran.status.code(), Some(0), "seed {seed}: {}", show(&ran));
    }
}

/// A constant that no `f32` holds, which the checker refuses. In an IR that somebody wrote it stops
/// the program where it meets an `f32`, and `f32(…)` makes an infinity of it.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_constant_too_large_for_an_f32_stops() {
    let mut program = program(
        "fn same(a: f32) -> f32 { a }\nfn main() {\n    let n = 2.5;\n    print(n, f32(n));\n    print(same(n));\n}\n",
    );
    let old = "const 2.5 : {float}";
    assert_eq!(program.ir.matches(old).count(), 1, "{}", program.ir);
    program.ir = program.ir.replace(old, "const -1e39 : {float}");
    let folder = folder("a_constant_too_large_for_an_f32_stops");
    let got = compile(&[program]).remove(0);
    let ran = output(&mut Command::new(build(&folder, &got, &str::to_owned)));
    assert_eq!(ran.status.code(), Some(3), "{}", show(&ran));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "-1e39 -inf\n");
    let said = String::from_utf8_lossy(&ran.stderr);
    let why = "runtime error: can't convert -1e39 to `f32`, whose largest finite value is 3.4028235e38\n  --> main.efe:5:16\n";
    assert!(said.starts_with(why), "{said}");
}
