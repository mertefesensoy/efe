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
    match result {
        Ok((out, stats)) => Ok((String::from_utf8(out).expect("UTF-8 output"), stats)),
        Err(Stop::Error(e)) => Err(efe_interp::render(src, "t.efe", &e)),
        Err(other) => panic!("unexpected stop: {other:?}"),
    }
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
