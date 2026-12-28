//! Helpers shared by the interpreter's integration tests.

#![allow(dead_code)] // each test crate uses a different subset

pub mod shapes;
pub mod swapped;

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
    keep_ir(&module, src);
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

/// Writes the IR of `module` to the folder `EFE_IR_DUMP` names, if it is set: the
/// input of `EFE_IR_FILES` in `efe_cli`'s `ir_reader` test. A file is named after
/// its text, so equal ones are written once.
pub fn keep_ir(module: &efe_ir::Module, src: &str) {
    keep_text(|| efe_ir::print(module, src), "");
}

/// Writes `text` to `EFE_IR_DUMP`, if it is set, under a name of its own that ends in
/// `kind` and `.ir`.
pub fn keep_text(text: impl FnOnce() -> String, kind: &str) {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let Some(dir) = std::env::var_os("EFE_IR_DUMP") else {
        return;
    };
    let text = text();
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    let path = std::path::Path::new(&dir).join(format!("{:016x}{kind}.ir", h.finish()));
    std::fs::write(path, text).expect("write to EFE_IR_DUMP");
}

/// Runs `module` in the soundness mode too when `EFE_SOUND` names a file, and
/// adds what didn't fit its printed type to it, with the program (decision
/// 266).
pub fn sound(module: &efe_ir::Module, src: &str, options: &Options) {
    sound_with(module, &[], src, options);
}

/// [`sound`] of a program that takes arguments.
pub fn sound_with(module: &efe_ir::Module, args: &[String], src: &str, options: &Options) {
    use std::io::Write;
    let Some(path) = std::env::var_os("EFE_SOUND") else {
        return;
    };
    let (found, places) = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                let (_, found, places) =
                    efe_interp::run_sound(module, args, &mut Vec::new(), options);
                (found, places)
            })
            .expect("spawn the interpreter's thread")
            .join()
            .expect("the interpreter's thread finished")
    });
    note_reached(module, &places);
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

/// Every place of `module` the soundness mode can compare, with its op's name
/// (or `parameter`, `block argument`, `slot`, `return`), the form of its
/// printed type and where it is.
pub fn each_place(
    module: &efe_ir::Module,
) -> Vec<(
    (efe_ir::FuncId, efe_interp::Place),
    &'static str,
    String,
    usize,
)> {
    use efe_interp::Place;
    let mut out = Vec::new();
    for (i, f) in module.functions.iter().enumerate() {
        let func = efe_ir::FuncId(i as u32);
        let mut names = vec![("block argument", f.span.start); f.values.len()];
        for p in &f.params {
            names[p.value.0 as usize].0 = "parameter";
        }
        let mut regions = vec![&f.body];
        while let Some(r) = regions.pop() {
            for op in &r.ops {
                names[op.result.0 as usize] = (op.kind.name(), op.span.start);
                regions.extend(op.kind.regions());
            }
        }
        for (k, (ty, (name, at))) in f.values.iter().zip(names).enumerate() {
            // A region's last op leaves it and holds nothing.
            if matches!(
                name,
                "return" | "yield" | "condition" | "break" | "continue" | "unreachable"
            ) {
                continue;
            }
            let v = efe_ir::ValueId(k as u32);
            out.push(((func, Place::Value(v)), name, type_form(ty), at));
        }
        for (k, s) in f.slots.iter().enumerate() {
            let at = f.span.start;
            out.push(((func, Place::Slot(k as u32)), "slot", type_form(&s.ty), at));
        }
        out.push((
            (func, Place::Return),
            "return value",
            type_form(&f.ret),
            f.span.start,
        ));
    }
    out
}

/// What kind of type `ty` is, without names and sizes: `f32`-like, weak,
/// unknown and named element types apart, and a scalar, a known and an open
/// rank.
fn type_form(ty: &efe_check::ty::Ty) -> String {
    use efe_check::ty::{Dt, Ty};
    match ty {
        Ty::Tensor(t) => {
            let dt = match t.dtype {
                Dt::Known(_) => "known",
                Dt::Weak(_) => "weak",
                Dt::Param(_) => "E",
                _ => "_",
            };
            let shape = if t.shape.is_scalar() {
                "scalar"
            } else if t.shape.rest.is_none() {
                "tensor"
            } else {
                "tensor of open rank"
            };
            format!("{dt} {shape}")
        }
        Ty::Unknown => "unknown".to_owned(),
        Ty::Unit => "()".to_owned(),
        Ty::Str => "str".to_owned(),
        Ty::Range => "range".to_owned(),
        Ty::Never => "never".to_owned(),
        Ty::Param(_) => "T".to_owned(),
        Ty::List { .. } => "list".to_owned(),
        Ty::Map { .. } => "map".to_owned(),
        Ty::Enum { .. } => "enum".to_owned(),
        Ty::Struct { .. } => "struct".to_owned(),
        Ty::Layer { .. } => "layer".to_owned(),
        other => format!("{other:?}"),
    }
}

/// Adds each op and type form `places` reached to the file `EFE_REACHED`
/// names, once a run of the test binary.
pub fn note_reached(module: &efe_ir::Module, places: &efe_interp::Places) {
    use std::io::Write as _;
    static SEEN: std::sync::Mutex<std::collections::BTreeSet<String>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    let Some(path) = std::env::var_os("EFE_REACHED") else {
        return;
    };
    let mut seen = SEEN.lock().expect("no test panicked holding it");
    for (place, op, form, _) in each_place(module) {
        let line = format!("{op}\t{form}");
        if places.contains(&place) && !seen.contains(&line) {
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .expect("open EFE_REACHED's file");
            writeln!(file, "{line}").expect("write to it");
            seen.insert(line);
        }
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
