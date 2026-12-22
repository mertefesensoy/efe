//! Decision 266: a value always fits the type the IR prints for it, except
//! where the specification lists an exception.

mod common;

use efe_interp::{Misfit, Options, run_sound};

/// What `src` holds against its printed types, as `place: misfit`.
fn found(src: &str) -> Vec<(String, Misfit)> {
    let module = efe_ir::lower_source(src).unwrap_or_else(|| panic!("must check clean:\n{src}"));
    let mut out = Vec::new();
    let (_, found, places) = run_sound(&module, &[], &mut out, &Options::default());
    assert!(!places.is_empty());
    found.into_iter().map(|m| (m.place, m.misfit)).collect()
}

/// The mode sees each kind of misfit, and nothing in a program without one.
#[test]
fn the_mode_sees_what_it_is_for() {
    let sound = "struct Q[N] { a: tensor[f32; N]; }
         fn pair[type T](a: T, b: T) -> list[T] { let l: list[T] = [a, b]; l }
         fn grow(x: tensor[f32; N, ..S]) -> tensor[f32; 2 * N, ..S] { let a: _ = zeros(2 * N, 3); a }
         fn main() {
             let mut n = 1_i64;
             n = n + 1;
             let q = Q(a: ones(3));
             print(n, q.a, pair(1_i64, 2_i64), grow(ones(2, 3)));
             for x in pair(\"a\", \"b\") { print(x); }
             match Option.Some(v: 2.5_f32) { Option.Some(v) => print(v), Option.None => {} }
         }";
    assert_eq!(found(sound), []);
    // A type falsified after lowering, for a slot, a value and a result:
    // no program of its own prints a wrong one.
    let lie = |ty: &str, init: &str, claimed: &str| {
        let src = format!("fn main() {{ let mut n: {ty} = {init}; print(n); }}");
        let mut module = efe_ir::lower_source(&src).unwrap_or_else(|| panic!("{src}"));
        let other =
            format!("fn main() {{ let mut n: {claimed} = f(); }} fn f() -> {claimed} {{ f() }}");
        let other = efe_ir::lower_source(&other).unwrap_or_else(|| panic!("{other}"));
        let claimed = other.functions[0].slots[0].ty.clone();
        let main = &mut module.functions[0];
        main.slots[0].ty = claimed.clone();
        for op in &mut main.body.ops {
            if matches!(op.kind, efe_ir::OpKind::LocalGet(_)) {
                op.ty = claimed.clone();
                main.values[op.result.0 as usize] = claimed.clone();
            }
        }
        let (_, found, _) = run_sound(&module, &[], &mut Vec::new(), &Options::default());
        found
            .into_iter()
            .map(|m| (m.place, m.misfit))
            .collect::<Vec<_>>()
    };
    let slot = |m: Misfit| [("local.set $n".to_owned(), m), ("local.get".to_owned(), m)];
    assert_eq!(lie("i64", "1", "i64"), []);
    for (ty, init, claimed, misfit) in [
        ("i64", "1", "str", Misfit::Kind),
        ("list[i64]", "[1]", "map[str, i64]", Misfit::Kind),
        ("i64", "1", "u8", Misfit::ElementType),
        ("list[f32]", "[1.5]", "list[f64]", Misfit::ElementType),
        (
            "tensor[f32; 2, 2]",
            "ones(2, 2)",
            "tensor[f32; 2]",
            Misfit::Rank,
        ),
        ("tensor[f32; 3]", "ones(3)", "tensor[f32; 2]", Misfit::Size),
        (
            "list[tensor[f32; 3]]",
            "[ones(3)]",
            "list[tensor[f32; 2]]",
            Misfit::Size,
        ),
        (
            "list[tensor[f32; _]]",
            "[ones(3)]",
            "list[tensor[f32; 2]]",
            Misfit::Open,
        ),
    ] {
        assert_eq!(lie(ty, init, claimed), slot(misfit), "{ty} as {claimed}");
    }
    let weak = "fn go(u) { print(u); } fn main() { go(7); }";
    let mut module = efe_ir::lower_source(weak).expect("checks");
    let claimed = efe_ir::lower_source("fn f(x: i64) { }")
        .expect("checks")
        .functions[0]
        .values[0]
        .clone();
    module.functions[0].params[0].ty = claimed.clone();
    module.functions[0].values[0] = claimed;
    let (_, found, _) = run_sound(&module, &[], &mut Vec::new(), &Options::default());
    assert_eq!(found, [], "a parameter converts what it is given");
}

/// Mains for the golden programs that have none, so that every function of a
/// golden runs. `DIR` is a folder with the files they read.
const DRIVERS: &[(&str, &str)] = &[
    (
        "bits",
        "let t: tensor[i8; 4] = [1, -2, 3, -128]; print(pack(1, 2, 3), unpack_rd(pack(1, 2, 3), 27), sign(t));",
    ),
    ("builtins", "print(builtins(ones(4, 6), 3));"),
    ("constants", "print(use(1.0, 2));"),
    (
        "early_return",
        "print(first_over([1, 5], 2), first_over([1], 2), first_over([-3], -2));",
    ),
    (
        "fstrings",
        "print(text(1, 0.5, \"n\", ones(2)), round_trip(1.5), bytes_back(\"abc\"), hex(255));",
    ),
    (
        "generics",
        "print(use_both(ones(2), ones(3, 3))); untyped([0, 1], ones(3));",
    ),
    (
        "grad",
        "let l = Lin(W: ones(4, 2)); let y: tensor[i64; 3] = [0, 1, 1]; let s = step(l, ones(3, 4), y); print(s.loss, step(s.model, ones(1, 4), [0]).loss);",
    ),
    ("gradual", "print(gradual(H(field: 1), ones(4)));"),
    (
        "items",
        "let one: list[tensor[f32; 2]] = [ones(2)]; let l = entering(one, ones(2), ones(2), one); print(l, keyed([:], \"a\", 1), known(l, ones(2), [:])); literals(ones(2), \"a\", 1);",
    ),
    (
        "layers",
        "print(build(Lin(W: ones(3, 5)), ones(3, 5), ones(2, 2)));",
    ),
    ("named_args", "print(named());"),
    ("pipes", "print(piped(ones(3), Scale()));"),
    (
        "places",
        "print(mask(2), update(Pair(a: ones(2, 4), b: ones(2))));",
    ),
    (
        "returns",
        "returns_early(0); branches_unit(); print(any(3), any(ones(2)));",
    ),
    (
        "short_circuit",
        "print(logic(true, false, [true, false, true], true), logic(true, true, [true, false, true], false));",
    ),
    (
        "sizes",
        "let p = Pair(a: ones(3, 4), b: ones(3)); print(sizes(ones(2, 5, 7, 6), Outer(p: p, k: 1)), scale(ones(4)), Lin(W: ones(2, 3)).forward(ones(4, 2)), Holder(b: Box(v: ones(6))).size());",
    ),
    (
        "strings",
        "print(escapes(), build(3, \"-\"), compare(\"a\", \"b\"), first(Row(label: \"x\", count: 1)), loaded(ones(3)));",
    ),
    ("text", "print(text(zeros(3, 256)));"),
    ("values", "print(pick(-1), pick(0), pick(1), pick(2));"),
    (
        "library",
        "print(random(ones(3))); print(copy(\"DIR/b.txt\", \"DIR/c.txt\"), copy_bytes(\"DIR/none\", \"DIR/c.txt\"), copy_bytes(\"DIR/b.txt\", \"DIR/c.txt\"));",
    ),
];

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A folder with the files the golden programs read.
fn files() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("efe-sound-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a temporary folder");
    std::fs::write(dir.join("a.txt"), "a".repeat(300)).expect("write");
    std::fs::write(dir.join("b.txt"), "b".repeat(100)).expect("write");
    // An IDX file of two dimensions of two `u8`s.
    let idx = [0, 0, 8, 2, 0, 0, 0, 2, 0, 0, 0, 2, 1, 2, 3, 4];
    std::fs::write(dir.join("images"), idx).expect("write");
    dir
}

/// Runs `module` to its end in the mode: what didn't fit, and a line saying how
/// much of it ran. `EFE_PLACES` names a file for every place, reached or not.
fn whole(name: &str, module: &efe_ir::Module) -> (Vec<efe_interp::Mismatch>, String) {
    let (result, found, places) = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                run_sound(module, &[], &mut Vec::new(), &Options::default())
            })
            .expect("spawn")
            .join()
            .expect("the interpreter's thread finished")
    });
    let ended = match &result {
        Ok(_) => "ran".to_owned(),
        Err(efe_interp::Stop::Error(e)) => format!("stopped: {}", e.message),
        Err(e) => format!("{e:?}"),
    };
    let all = common::each_place(module);
    if let Some(path) = std::env::var_os("EFE_PLACES") {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .expect("open EFE_PLACES's file");
        for (place, op, form, at) in &all {
            let f = &module.functions[place.0.0 as usize].name;
            let hit = if places.contains(place) {
                "reached"
            } else {
                "missed"
            };
            writeln!(file, "{hit}\t{name}\t{f}\t{op}\t{form}\t{at}").expect("write to it");
        }
    }
    let note = format!(
        "{} of {} places, {} found, {ended}",
        places.len(),
        all.len(),
        found.len()
    );
    (found, note)
}

/// The golden program of several files.
fn modules() -> efe_ir::Module {
    let dir = root().join("crates/efe_ir/tests/modules");
    let mut sources = efe_resolve::Sources::default();
    // Dependencies first, as the loader finds them.
    for (module, file) in [
        (Some("geo.shapes.Kind"), "geo/shapes/Kind.efe"),
        (Some("geo.shapes.Lin"), "geo/shapes/Lin.efe"),
        (Some("geo.shapes"), "geo/shapes.efe"),
        (Some("geo"), "geo.efe"),
        (None, "app.efe"),
    ] {
        let text = std::fs::read_to_string(dir.join(file)).expect("read a module");
        let text = text.replace("\r\n", "\n");
        sources.push(module.map(str::to_owned), file.to_owned(), &text);
    }
    let parsed = sources.parse();
    let text = sources.text();
    let resolved = efe_resolve::resolve_sources(text, &parsed.file, &sources, None);
    let checked = efe_check::check_sources(text, &parsed.file, &resolved, &sources);
    assert!(!resolved.has_errors() && !checked.has_errors());
    efe_ir::lower_sources(&sources, &parsed.file, &resolved, &checked).expect("it lowers")
}

/// Every golden program, each with every function reached, and the examples.
#[test]
fn goldens_and_examples_fit_their_printed_types() {
    let dir = files();
    let shown = dir.display().to_string().replace('\\', "/");
    let mut report = String::new();
    let programs = root().join("crates/efe_ir/tests/programs");
    let mut paths: Vec<_> = std::fs::read_dir(programs)
        .expect("the golden programs")
        .chain(std::fs::read_dir(root().join("examples")).expect("the examples"))
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "efe"))
        .collect();
    paths.sort();
    for path in paths {
        let name = path.file_stem().expect("a name").to_string_lossy();
        // The lexer's frozen sample predates the grammar.
        if name == "attention" {
            continue;
        }
        let mut src = std::fs::read_to_string(&path)
            .expect("read a program")
            .replace("\r\n", "\n");
        let golden = path.components().any(|c| c.as_os_str() == "programs");
        if let Some((_, body)) = DRIVERS.iter().find(|(n, _)| golden && *n == name) {
            if src.contains("fn main() {") {
                src = src.replace("fn main() {", &format!("fn main() {{\n    {body}"));
            } else {
                let more = match &*name {
                    "gradual" => "struct H { field: i64; }\n",
                    "returns" => "fn branches_unit() { let u: _ = any(1); print(u); }\n",
                    _ => "",
                };
                src.push_str(&format!("{more}fn main() {{\n    {body}\n}}\n"));
            }
            for (old, new) in [("data/", "/"), ("DIR/", "/")] {
                src = src.replace(&format!("\"{old}"), &format!("\"{shown}{new}"));
            }
        }
        match &*name {
            "tiny_transformer" => {
                src = src
                    .replace("let QUICK = false;", "let QUICK = true;")
                    .replace("if QUICK { 300 }", "if QUICK { 2 }")
                    .replace("if QUICK { 100 }", "if QUICK { 5 }");
            }
            "mnist_mlp" if std::env::var_os("EFE_DATA").is_none() => continue,
            _ => {}
        }
        if let Some(data) = std::env::var_os("EFE_DATA") {
            let data = data.to_string_lossy().replace('\\', "/");
            src = src.replace("\"data/", &format!("\"{data}/"));
        } else if name == "tiny_transformer" {
            let text = dir.join("text.txt");
            std::fs::write(&text, "the quick brown fox jumps over. ".repeat(400)).expect("write");
            src = src.replace("data/tinyshakespeare.txt", &format!("{shown}/text.txt"));
        }
        let module = efe_ir::lower_source(&src).unwrap_or_else(|| panic!("{name}: must check"));
        let (found, note) = whole(&name, &module);
        eprintln!("{name}: {note}");
        for m in found {
            let line = src[..m.span.start].lines().count();
            report.push_str(&format!("{name}:{line}: {m}\n"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    let (found, note) = whole("modules/app", &modules());
    eprintln!("modules/app: {note}");
    for m in found {
        report.push_str(&format!("modules/app: {m}\n"));
    }
    assert!(report.is_empty(), "\n{report}");
}

/// What neither the goldens nor the generators reach: the transformer's `clip`
/// in each of its branches, and values that a function without `->` drops.
/// Two forms are left that no run can reach: an `if` of type `never`, which
/// has no value, and `parameters`, which the interpreter doesn't support yet.
#[test]
fn what_the_goldens_do_not_reach_fits() {
    let example = std::fs::read_to_string(root().join("examples/tiny_transformer.efe"))
        .expect("read the example")
        .replace("\r\n", "\n");
    let clip = example
        .split("\nfn clip(")
        .nth(1)
        .and_then(|t| t.split("\n}\n").next())
        .expect("the example's `clip`");
    let src = format!(
        "fn clip({clip}\n}}
fn any(x) -> _ {{ x }}
fn drops(x) {{ any(x) }}
fn returns_early(x, c: bool) {{ if c {{ return any(x); }} any(x) }}
fn main() {{
    print(clip(ones(2), 0.5), clip(f16(ones(2, 2)), 9.0), clip([1.0, 1.0 / 0.0], 1.0));
    print(clip(any(f64(ones(2))), 0.5), clip(any([1.0, 2.0]), any(0.5)));
    drops({{}});
    returns_early({{}}, true);
    returns_early({{}}, false);
}}
"
    );
    assert_eq!(found(&src), []);
}

struct R(u64);

impl R {
    fn n(&mut self, k: u64) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % k) as usize
    }

    fn of<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.n(xs.len() as u64)]
    }
}

/// A random expression over tensors whose types are known in part, untyped
/// values, weak literals and sizes.
fn expr(r: &mut R, depth: u32) -> String {
    if depth == 0 || r.n(5) == 0 {
        return r
            .of(&[
                "a",
                "b",
                "c",
                "d",
                "e",
                "f",
                "g",
                "h",
                "w",
                "x",
                "y",
                "i",
                "u8s",
                "u",
                "v",
                "2",
                "0.5",
                "7",
                "B",
                "[1, 2, 3]",
                "[0.5, 1.5, 2.5]",
                "ones(3)",
                "ones(2, 3)",
                "zeros(B, 3)",
                "1.5_f64",
                "true",
            ])
            .to_owned();
    }
    let one = expr(r, depth - 1);
    match r.n(12) {
        0..=3 => {
            let op = r.of(&[
                "+", "-", ".*", "/", "%", "*", "@", "<", "==", "!=", "&&", "||", "**", "&", "<<",
            ]);
            format!("({one} {op} {})", expr(r, depth - 1))
        }
        4..=6 => {
            let f = r.of(&[
                "relu",
                "abs",
                "exp",
                "sum",
                "mean",
                "max",
                "min",
                "argmax",
                "softmax",
                "norm",
                "transpose",
                "round",
                "floor",
                "finite",
                "ones_like",
                "zeros_like",
                "len",
                "f32",
                "i64",
                "f16",
                "any",
                "same",
                "halve",
                "twice",
                "-",
                "!",
            ]);
            format!("{f}({one})")
        }
        7 => {
            let f = r.of(&["sum", "mean", "max", "softmax", "len", "argmax"]);
            format!("{f}({one}, axis: {})", r.of(&["0", "1", "-1"]))
        }
        8 => format!(
            "({one}){}",
            r.of(&[
                "[0]", "[1]", "[0..1]", "[1..]", "[:, 0]", "[n]", "[0, 1]", ".T", "[..n]"
            ])
        ),
        9 => {
            let f = r.of(&["maximum", "minimum", "join", "pair", "expand3", "stack"]);
            let two = expr(r, depth - 1);
            match f {
                "stack" => format!("[{one}, {two}]"),
                "expand3" => format!("expand({one}, 2, 3)"),
                _ => format!("{f}({one}, {two})"),
            }
        }
        10 => format!("reshape({one}, {})", r.of(&["6", "3, 2", "n, 3", "2, 3"])),
        _ => format!("(if p {{ {one} }} else {{ {} }})", expr(r, depth - 1)),
    }
}

/// Every op's result fits its printed type, in random expressions.
/// `EFE_EXPRS` sets the count and `EFE_EXPRS_SEED` the seed.
#[test]
fn random_expressions_fit_their_printed_types() {
    let env = |name: &str| std::env::var(name).ok().and_then(|v| v.trim().parse().ok());
    let count: u64 = env("EFE_EXPRS").unwrap_or(2_000);
    let seed = env("EFE_EXPRS_SEED").unwrap_or(0x2545_F491_4F6C_DD1D);
    let mut r = R(seed);
    let (mut ran, mut stopped, mut uncompiled) = (0, 0, 0);
    let mut kinds: std::collections::BTreeMap<String, (u32, String)> =
        std::collections::BTreeMap::new();
    for _ in 0..count {
        let e = expr(&mut r, 3);
        let src = format!(
            "fn any(x) -> _ {{ x }}
fn same[type A](x: A) -> A {{ x }}
fn pair[type A](x: A, y: A) -> A {{ y }}
fn halve(x: tensor[E; ..S]) -> tensor[E; ..S] where E: float {{ x * 0.5 }}
fn twice(x: tensor[E; ..S]) -> tensor[E; ..S] where E: number {{ x + x }}
fn join(x: tensor[E; M, ..], y: tensor[E; M, ..]) -> tensor[E; M, ..] {{ y }}
fn go(p: bool, n: i64, a: tensor[f32; 2, 3], b: tensor[f32; _, 3], c: tensor[f32; 2, _], d: tensor[f32], e: tensor[_; 2, 3], f: tensor[f32; _], g: tensor[f32; 3], h: tensor[f16; B, 3], w: tensor[f32; B, _], x: tensor[f32; 1], y: tensor[f32; 1, _], i: tensor[i64; 3], u8s: tensor[u8; _], u, v) {{
    let r = {e};
    print(r);
}}
fn main() {{
    go({}, {}, ones(2, 3), ones({}, 3), ones(2, {}), {}, any({}), ones({}), ones(3), ones(2, 3), ones(2, {}), ones(1), ones(1, {}), [1, 2, 3], [1, 2, 3], {}, {});
}}
",
            r.of(&["true", "false"]),
            r.of(&["0", "1", "2"]),
            r.of(&["1", "2", "4"]),
            r.of(&["1", "3", "2"]),
            r.of(&["ones(3)", "ones(2, 3)", "ones(1)", "1.5"]),
            r.of(&["ones(2, 3)", "ones(2, 3) > 0.0", "i64(ones(2, 3))"]),
            r.of(&["1", "3", "2"]),
            r.of(&["1", "3"]),
            r.of(&["1", "3"]),
            r.of(&["7", "2.5", "ones(3)", "ones(2, 3)", "ones(4, 1)", "true", "1.5_f64"]),
            r.of(&["7", "0.5", "ones(3)", "i64(ones(3))", "ones(2, 1)", "\"s\""]),
        );
        let Some(module) = efe_ir::lower_source(&src) else {
            uncompiled += 1;
            continue;
        };
        assert!(
            efe_ir::verify(&module).is_empty(),
            "{:#?}\n{src}",
            efe_ir::verify(&module)
        );
        let (result, found, places) = run_sound(&module, &[], &mut Vec::new(), &Options::default());
        common::not_internal(&result, &src);
        common::note_reached(&module, &places);
        if result.is_ok() {
            ran += 1;
        } else {
            stopped += 1;
        }
        if let Some(m) = found.iter().find(|m| m.misfit != Misfit::Empty) {
            let key = format!("{:?} | {}", m.misfit, m.place);
            let entry = kinds.entry(key).or_insert_with(|| (0, String::new()));
            entry.0 += 1;
            // The shortest expression that shows it.
            let text = format!("prints `{}`, holds `{}`: {e}", m.printed, m.got);
            if entry.1.is_empty() || text.len() < entry.1.len() {
                entry.1 = text;
            }
        }
    }
    eprintln!(
        "{count} programs (seed {seed}): {ran} ran, {stopped} stopped, {uncompiled} don't compile"
    );
    assert!(ran > count / 50, "too few ran");
    let report: Vec<String> = kinds
        .iter()
        .map(|(k, (n, first))| format!("{n:6} {k}: {first}"))
        .collect();
    assert!(report.is_empty(), "\n{}", report.join("\n"));
}

/// Sizes in a layer's initializers and methods, whose reads differ from a
/// function's.
#[test]
fn sizes_in_a_layer_fit_their_printed_types() {
    let src = "layer L {
             param w: tensor[f32; N];
             buffer a: tensor[f32; _] = zeros(2 * N);
             buffer b: f32 = sum(ones(N)) / N;
             buffer c: i64 = N * 2 + 1;
             buffer g: tensor[f32; _, _] = zeros(maximum(N, 3), sum([N, 1]));
             buffer h: tensor[f32; _, _] = zeros(if N > 2 { N } else { 2 }, 1 << N);
             buffer d: f32 = sqrt(N) + sqrt(N * N);
             buffer e: tensor[f32; N] = normal(N, std: 1 / N);
             fn m(self) -> f32 { let k = N * 2; sqrt(N) + f32(k) }
         }
         fn main() { let l = L(w: ones(4)); print(l.c, l.d, l.m()); }";
    assert_eq!(found(src), []);
}
