//! Helpers shared by the interpreter's integration tests.

#![allow(dead_code)] // each test crate uses a different subset

pub mod shapes;

use efe_interp::{Options, Stats, Stop};

/// Lowers `src` (which must check clean) and runs it with `options`;
/// returns what it printed, or the rendered runtime error (path `t.efe`).
pub fn outcome(src: &str, options: &Options) -> Result<(String, Stats), String> {
    let module = efe_ir::lower_source(src).unwrap_or_else(|| {
        let parsed = efe_parser::parse(src);
        let resolved = efe_resolve::resolve(src, &parsed.file);
        let checked = efe_check::check(src, &parsed.file, &resolved);
        panic!(
            "test input must check clean: {:#?} {:#?} {:#?}",
            parsed.diagnostics, resolved.diagnostics, checked.diagnostics
        )
    });
    assert!(efe_ir::verify(&module).is_empty());
    sound(&module, src, options);
    // On a thread of the interpreter's own size, as `efe run` runs it: the
    // counted depth limits, not the test harness's 2 MiB threads, then
    // decide where a deep program stops.
    let result = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                let mut out = Vec::new();
                efe_interp::run(&module, &mut out, options).map(|stats| (out, stats))
            })
            .expect("spawn the interpreter's thread")
            .join()
            .expect("the interpreter's thread finished")
    });
    not_internal(&result, src);
    match result {
        Ok((out, stats)) => Ok((String::from_utf8(out).expect("UTF-8 output"), stats)),
        Err(Stop::Error(e)) => Err(efe_interp::render(src, "t.efe", &e)),
        Err(other) => panic!("unexpected stop: {other:?}"),
    }
}

/// Fails when a run stopped at an error of the toolchain itself, which no
/// program may cause (decision 271).
pub fn not_internal<T>(result: &Result<T, Stop>, src: &str) {
    if let Err(Stop::Error(e)) = result {
        assert!(
            !e.message.starts_with("internal error"),
            "{}:\n{src}",
            e.message
        );
    }
}

/// Runs `module` in the soundness mode too when `EFE_SOUND` names a file, and
/// adds what didn't fit its printed type to it, with the program (decision
/// 266).
pub fn sound(module: &efe_ir::Module, src: &str, options: &Options) {
    use std::io::Write;
    let Some(path) = std::env::var_os("EFE_SOUND") else {
        return;
    };
    let found = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                efe_interp::run_sound(module, &[], &mut Vec::new(), options).1
            })
            .expect("spawn the interpreter's thread")
            .join()
            .expect("the interpreter's thread finished")
    });
    if found.is_empty() {
        return;
    }
    let mut text = String::new();
    for m in &found {
        let line = src.get(..m.span.start).map_or(0, |s| s.lines().count());
        text.push_str(&format!("FOUND line {line} {m}\n"));
    }
    text.push_str(&format!("PROGRAM\n{src}\nEND\n"));
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("open EFE_SOUND's file");
    file.write_all(text.as_bytes()).expect("write to it");
}

/// What `src` prints; it must run without error.
pub fn run(src: &str) -> String {
    match outcome(src, &Options::default()) {
        Ok((out, _)) => out,
        Err(e) => panic!("runtime error:\n{e}"),
    }
}

/// What `body` (the body of `fn main()`) prints.
pub fn main(body: &str) -> String {
    run(&format!("fn main() {{\n{body}\n}}\n"))
}

/// The rendered runtime error of `src`, which must fail.
pub fn error(src: &str) -> String {
    match outcome(src, &Options::default()) {
        Ok((out, _)) => panic!("expected a runtime error, but it printed:\n{out}"),
        Err(e) => e,
    }
}

/// The first line of the runtime error of `fn main() { body }`, without
/// the `runtime error: ` heading.
pub fn main_error(body: &str) -> String {
    let e = error(&format!("fn main() {{\n{body}\n}}\n"));
    e.lines()
        .next()
        .unwrap_or("")
        .trim_start_matches("runtime error: ")
        .to_owned()
}
