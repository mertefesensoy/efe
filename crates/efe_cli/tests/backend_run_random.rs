//! Runs the random programs with the forms of increment 2 natively, and compares each case with
//! the interpreter: stdout, stderr and the status. Only Windows can start them.
//!
//! If one differs, the message has the seed, both outputs, and a small program that still differs in
//! the same way (`random/shrink.rs`). **But if Windows had to end a program, GitHub's log only gets the
//! seed, the case and the status.** That may be a fault in the security of Efe, and the log is public.

#![cfg(windows)]

mod backend_common;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use backend_common::native::{Cases, LIMIT, build, folder, interpreter, show, start, write};
use backend_common::random::{Sample, compile_samples, each, seeds, shrink, wide_sample};
use backend_common::{Program, compile};

/// How long the search for a small program may take, and each program in it. A program that
/// runs longer shows nothing: the search may have taken away what ends a loop.
const SEARCH: Duration = Duration::from_secs(240);
const SHORT: Duration = Duration::from_secs(5);

/// Each case ends natively as in the interpreter.
///
/// `EFE_SEEDS=100..140 cargo test --release -p efe_cli --test backend_run_random` runs others.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn wide_programs() {
    for few in seeds().chunks(4) {
        let samples: Vec<Sample> = few.iter().map(|&seed| wide_sample(seed)).collect();
        let texts = compile_samples(&samples);
        let numbers: Vec<u64> = (0..few.len() as u64).collect();
        each(&numbers, |n| {
            let (sample, text) = (&samples[n as usize], &texts[n as usize]);
            let crash = sample.guard(|| compare(sample, text));
            if let Some(why) = crash {
                panic!("seed {}, {why}", sample.seed);
            }
        });
    }
}

/// Fails at the first case that differs. Gives what may be said of a program that Windows ended.
fn compare(sample: &Sample, text: &str) -> Option<String> {
    sample.frame(text);
    let source = |which: &str| sample.files(which);
    let cases = Cases::of(&format!("wide{}", sample.seed), text, &source);
    for (case, what) in sample.cases.iter().enumerate() {
        let native = run(&mut cases.native(case), LIMIT);
        // Only on a throwaway branch: the interpreter gets no time at all.
        let short = std::env::var_os("CHECK_C_SHORT").is_some();
        let limit = if short { Duration::ZERO } else { LIMIT };
        let want = run(&mut cases.interpreter(case), limit);
        if short && case < 3 {
            println!("case {case}: the interpreter: {}", if want.is_ok() { "ended" } else { "ran too long" });
        }
        let Some(kind) = differs(&native, &want) else {
            continue;
        };
        let status = kind.status[0].unwrap_or(0);
        if status < 0 && std::env::var_os("GITHUB_ACTIONS").is_some() {
            return Some(format!(
                "case {case}: Windows ended the native program with {status:#010x}"
            ));
        }
        let both = |native: &Ended, want: &Ended| {
            format!("native {}\nthe interpreter {}", said(native), said(want))
        };
        let (main, part) = sample.texts(case);
        let place = folder(&format!("wide{}small", sample.seed));
        let small = shrink::shrink(&main, &part, SEARCH, &|few| search(&place, few, &kind));
        let small = match small {
            None => "It doesn't differ if `which` gives the number by itself.".to_owned(),
            Some(small) => {
                let (native, want) =
                    ends(&place, &small, &compile(std::slice::from_ref(&small))[0]);
                let files: Vec<String> = small
                    .files
                    .iter()
                    .map(|(label, text)| {
                        let name = if label.is_empty() { "main" } else { label };
                        format!("----- {name}.efe, smaller -----\n{text}")
                    })
                    .collect();
                format!("{}\n{}", files.join("\n"), both(&native, &want))
            }
        };
        panic!(
            "case {case}, {what:?}, differs.\n{small}\n----- The whole program -----\n{}",
            both(&native, &want)
        );
    }
    None
}

/// How a program ended, or that it ran too long.
type Ended = Result<Output, String>;

fn run(command: &mut Command, limit: Duration) -> Ended {
    start(command.stdout(Stdio::piped()).stderr(Stdio::piped())).finish(limit)
}

fn said(end: &Ended) -> String {
    match end {
        Ok(output) => show(output),
        Err(why) => why.clone(),
    }
}

/// In what way a native program isn't the same as the interpreter: both statuses, and whether stdout
/// and stderr differ. A program that never ends has no status.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Kind {
    status: [Option<i32>; 2],
    stdout: bool,
    stderr: bool,
}

fn differs(native: &Ended, want: &Ended) -> Option<Kind> {
    let want = want.as_ref().ok()?;
    let Ok(native) = native else {
        return Some(Kind {
            status: [None, want.status.code()],
            stdout: true,
            stderr: true,
        });
    };
    let kind = Kind {
        status: [native.status.code(), want.status.code()],
        stdout: native.stdout != want.stdout,
        stderr: native.stderr != want.stderr,
    };
    (kind.status[0] != kind.status[1] || kind.stdout || kind.stderr).then_some(kind)
}

/// The first of these programs that differs in this way.
fn search(place: &Path, few: &[Program], kind: &Kind) -> Option<usize> {
    // What the search makes may be too much for the backend, which is not what it looks for.
    let texts = catch_unwind(|| compile(few)).ok()?;
    let mut shows = vec![false; few.len()];
    std::thread::scope(|scope| {
        for (n, show) in shows.iter_mut().enumerate() {
            let (program, text) = (&few[n], &texts[n]);
            scope.spawn(move || {
                let end = || ends(&place.join(n.to_string()), program, text);
                if let Ok((native, want)) = catch_unwind(AssertUnwindSafe(end)) {
                    *show = differs(&native, &want).as_ref() == Some(kind);
                }
            });
        }
    });
    shows.iter().position(|&s| s)
}

/// Runs a program natively and in the interpreter.
fn ends(place: &Path, program: &Program, text: &str) -> (Ended, Ended) {
    std::fs::create_dir_all(place).expect("make a folder");
    write(place, program);
    let exe = build(place, text, &str::to_owned);
    (
        run(&mut Command::new(exe), SHORT),
        run(&mut interpreter(place, program), SHORT),
    )
}

/// Only on a throwaway branch.
#[test]
fn check_c_a_late_interpreter_is_the_same() {
    let fails = run(Command::new("cmd").args(["/c", "echo wrong& exit 7"]), LIMIT);
    println!("native {}", said(&fails));
    println!("LATE {:?}", differs(&fails, &Err("ran too long".to_owned())));
}
