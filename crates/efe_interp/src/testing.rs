//! What the unit tests share.

/// What `source` prints with a `main` of the statements `body`. Panics when it
/// doesn't check or run.
pub(crate) fn run_with(source: &str, body: &str) -> String {
    let src = format!("{source}\nfn main() {{\n{body}}}\n");
    let module = efe_ir::lower_source(&src).expect("checks clean");
    assert!(efe_ir::verify(&module).is_empty());
    std::thread::Builder::new()
        .stack_size(crate::STACK_SIZE)
        .spawn(move || {
            let mut out = Vec::new();
            crate::run(&module, &mut out, &crate::Options::default()).expect("runs");
            String::from_utf8(out).expect("UTF-8 output")
        })
        .expect("spawn the interpreter's thread")
        .join()
        .expect("the interpreter's thread finished")
}
