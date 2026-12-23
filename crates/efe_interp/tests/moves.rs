//! Decision 122 (Stage G1d): a value moves on its last use, so building text
//! or a tensor through a helper or a struct field writes in place, as a
//! local does. The owner's measurement before G1d: through a helper, 100k →
//! 200k appends took 0.20 s → 0.71 s (quadratic), against 0.024 s → 0.044 s
//! for a local. Each shape now makes no copy, and takes linear time.
//!
//! Moving never changes what a program computes: every test here also runs
//! with moves off and must print the same.

mod common;

use common::outcome;
use common::shapes::shapes;
use efe_interp::Options;

fn off() -> Options {
    Options {
        moves: false,
        ..Options::default()
    }
}

/// What `src` prints with moves on, after checking it prints the same with
/// them off; and the copies made with moves on.
fn both(src: &str) -> (String, u64) {
    let (on, stats) = outcome(src, &Options::default()).expect("runs");
    let (without, _) = outcome(src, &off()).expect("runs with moves off");
    assert_eq!(on, without, "moves changed the output of\n{src}");
    (on, stats.copies)
}

#[test]
fn every_shape_writes_in_place() {
    // 100,000 steps each: one copy per step would move gigabytes; the count
    // proves there is none.
    // A list copied per step copies every item each time, quadratic in its
    // length: with moves off, lists run 2,000 steps instead (below).
    let is_list = |name: &str| name.contains("list") || name.contains("stack");
    for (name, src) in shapes(100_000, "x") {
        let (out, stats) = outcome(&src, &Options::default()).expect("runs");
        assert_eq!(out, "100000\n", "{name}");
        assert_eq!(stats.copies, 0, "{name} copied");
        if is_list(name) {
            continue;
        }
        // With moves off, every step copies: the counts measure something.
        let (out, stats) = outcome(&src, &off()).expect("runs");
        assert_eq!(out, "100000\n", "{name}, moves off");
        assert!(
            stats.copies >= 99_999,
            "{name}, moves off: {} copies",
            stats.copies
        );
    }
    for (name, src) in shapes(2_000, "x").into_iter().filter(|(n, _)| is_list(n)) {
        let (out, stats) = outcome(&src, &off()).expect("runs");
        assert_eq!(out, "2000\n", "{name}, moves off");
        assert!(
            stats.copies >= 1_999,
            "{name}, moves off: {} copies",
            stats.copies
        );
    }
}

#[test]
fn unchanged_mutable_operands_and_nested_remainders_match() {
    let src = "fn main() {
        let mut xs: list[list[i64]] = [[], []];
        let mut k: i64 = 0;
        while k < 6 {
            xs[(k % 4) % 2] = push(xs[(k % 4) % 2], k);
            k = k + 1;
        }
        print(xs[0], xs[1]);
    }";
    assert_eq!(both(src), ("[0, 2, 4] [1, 3, 5]\n".into(), 0));
}

#[test]
fn only_identical_integer_expressions_refill_an_index() {
    for (append, want) in [
        ("xs[a % 3] = push(xs[a % 2], 9);", "[0] [1] [0, 9]\n"),
        ("xs[b % a] = push(xs[a % b], 9);", "[0] [0, 9] [2]\n"),
        ("xs[a - b] = push(xs[a % b], 9);", "[0] [0, 9] [2]\n"),
        (
            "xs[k % 2] = { let out = push(xs[k % 2], 9); k = 1; out };",
            "[0] [0, 9] [2]\n",
        ),
        (
            "xs[key(1) % 2] = push(xs[key(0) % 2], 9);",
            "0\n1\n[0] [0, 9] [2]\n",
        ),
    ] {
        let src = format!(
            "fn key(k: i64) -> i64 {{ print(k); k }}
            fn main() {{
                let a: i64 = 2;
                let b: i64 = 1;
                let mut k: i64 = 0;
                let mut xs: list[list[i64]] = [[0], [1], [2]];
                {append}
                print(xs[0], xs[1], xs[2]);
            }}"
        );
        assert_eq!(both(&src).0, want);
    }

    let src = "fn main() {
        let mut xs: list[list[i64]] = [];
        for i in 0..257 {
            let bucket: list[i64] = [i];
            xs = push(xs, bucket);
        }
        xs[128_u16 << 1] = push(xs[128_u8 << 1], 9);
        print(xs[0], xs[256]);
    }";
    assert_eq!(both(src).0, "[0] [0, 9]\n");

    let src = "let N = 2;
    let M: i64 = 3;
    fn main() {
        let a: i64 = 2;
        let mut xs: list[list[i64]] = [[0], [1], [2]];
        xs[a % N] = push(xs[a % M], 9);
        print(xs[0], xs[2]);
    }";
    assert_eq!(both(src).0, "[2, 9] [2]\n");
}

#[test]
fn fixed_width_integer_operators_can_name_a_bucket() {
    for (key, index) in [
        ("a + b", 3),
        ("a - b", 1),
        ("a * b", 2),
        ("a / b", 2),
        ("a % b", 0),
        ("a & b", 0),
        ("a | b", 3),
        ("a ^ b", 3),
        ("a << count", 4),
        ("a >> 1", 1),
        ("-(-b)", 1),
    ] {
        let src = format!(
            "fn main() {{
                let a: i64 = 2;
                let b: i64 = 1;
                let count: u8 = 1;
                let mut xs: list[list[i64]] = [[0], [1], [2], [3], [4]];
                xs[{key}] = push(xs[{key}], 9);
                print(xs[{index}]);
            }}"
        );
        assert_eq!(both(&src), (format!("[{index}, 9]\n"), 0), "{key}");
    }
}

#[test]
fn repeated_integer_expressions_keep_arithmetic_errors() {
    for (key, arg, message) in [
        ("1 % d", 0, "by zero"),
        ("1 / d", 0, "by zero"),
        ("d + 1", 127, "overflows"),
        ("-d", -128, "overflows"),
        ("d << count", 1, "shift count"),
    ] {
        // Pass the integer at run time so the checker's known-value rules
        // do not reject the operation before the interpreter reaches it.
        let src = format!(
            "fn run(d: i8, count: i64) {{
                let mut xs: list[list[i64]] = [[0]];
                xs[{key}] = push(xs[{key}], 9);
            }}
            fn main() {{ run({arg}, 64); }}"
        );
        let on = outcome(&src, &Options::default()).unwrap_err();
        let without = outcome(&src, &off()).unwrap_err();
        assert_eq!(on, without);
        assert!(on.contains(message), "{on}");
    }
}

#[test]
fn sharing_still_copies() {
    // Another owner of the value keeps its old contents.
    let src = "fn emit(out: str, piece: str) -> str {\n    out + piece\n}\n\nfn main() {\n    let mut out = \"ab\";\n    let keep = out;\n    out = emit(out, \"c\");\n    print(keep, out);\n}\n";
    assert_eq!(both(src), ("ab abc\n".to_owned(), 1));
    let src = "struct St {\n    out: str;\n}\n\nfn main() {\n    let mut st = St(out: \"ab\");\n    let keep = st;\n    st.out = st.out + \"c\";\n    print(keep.out, st.out);\n}\n";
    assert_eq!(both(src), ("ab abc\n".to_owned(), 1));
    let src = "struct St {\n    w: tensor[f32; 2];\n}\n\nfn main() {\n    let mut st = St(w: zeros(2));\n    let keep = st.w;\n    st.w[0] = 1.0;\n    print(keep, st.w);\n}\n";
    assert_eq!(both(src), ("[0.0, 0.0] [1.0, 0.0]\n".to_owned(), 1));
}

#[test]
fn a_value_read_again_is_not_moved() {
    let cases = [
        // The same value twice in one call.
        (
            "fn emit(out: str, piece: str) -> str {\n    out + piece\n}\n\nfn main() {\n    let mut out = \"ab\";\n    out = emit(out, out);\n    print(out);\n}\n",
            "abab\n",
        ),
        // The field read again on the right side, whole or through the struct.
        (
            "struct St {\n    out: str;\n}\n\nfn whole(st: St) -> str {\n    st.out\n}\n\nfn main() {\n    let mut st = St(out: \"ab\");\n    st.out = st.out + whole(st);\n    st.out = st.out + st.out;\n    print(st.out);\n}\n",
            "abababab\n",
        ),
        // Another field read in between moves nothing it shouldn't.
        (
            "struct St {\n    out: str;\n    n: str;\n}\n\nfn main() {\n    let mut st = St(out: \"a\", n: \"b\");\n    for i in 0..3 {\n        st.out = st.out + st.n;\n    }\n    print(st.out, st.n);\n}\n",
            "abbb b\n",
        ),
        // A loop that only reads keeps the value for the next pass.
        (
            "fn main() {\n    let out = \"ab\";\n    let mut n = 0;\n    for i in 0..3 {\n        n = n + len(out);\n    }\n    print(n, out);\n}\n",
            "6 ab\n",
        ),
        // A read in one branch only, then after the branch.
        (
            "fn emit(out: str, piece: str) -> str {\n    out + piece\n}\n\nfn main() {\n    let mut out = \"a\";\n    for i in 0..4 {\n        if i % 2 == 0 {\n            out = emit(out, \"b\");\n        } else {\n            print(out);\n        }\n    }\n    print(out);\n}\n",
            "ab\nabb\nabb\n",
        ),
        // A parameter read in a loop is shared, not moved, each pass.
        (
            "fn many(piece: str, n: i64) -> str {\n    let mut out = \"\";\n    for i in 0..n {\n        out = out + piece;\n    }\n    out\n}\n\nfn main() {\n    print(many(\"ab\", 3));\n}\n",
            "ababab\n",
        ),
        // A `while` whose condition reads the slot the body writes.
        (
            "fn main() {\n    let mut out = \"\";\n    while len(out) < 5 {\n        out = out + \"ab\";\n    }\n    print(out);\n}\n",
            "ababab\n",
        ),
    ];
    for (src, want) in cases {
        assert_eq!(both(src).0, want, "{src}");
    }
}

#[test]
fn moving_leaves_gradients_alone() {
    // `x = step(x)` and a field write inside a function `grad` records.
    let src = "struct St {\n    w: tensor[f32; 2];\n}\n\nfn step(x: tensor[f32; 2]) -> tensor[f32; 2] {\n    let mut y = x;\n    y[0] = y[0] * 3.0;\n    y\n}\n\nfn loss(w: tensor[f32; 2]) -> f32 {\n    let mut x = w * 1.0;\n    x = step(x);\n    let mut st = St(w: x);\n    st.w[1] = st.w[1] * 2.0;\n    sum(st.w .* st.w)\n}\n\nfn slope(w: tensor[f32; 2]) -> tensor[f32; 2] {\n    grad(loss(w), wrt: w)\n}\n\nfn main() {\n    let w = ones(2);\n    print(loss(w), slope(w));\n}\n";
    let (out, _) = both(src);
    assert_eq!(out, "13.0 [18.0, 8.0]\n");
}

/// What running `src` gives with `options`: its output or its rendered
/// error; `None` if it doesn't lower.
fn result(src: &str, options: &Options) -> Option<Result<String, String>> {
    let module = efe_ir::lower_source(src)?;
    let run = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                let mut out = Vec::new();
                efe_interp::run(&module, &mut out, options).map(|_| out)
            })
            .expect("spawn the interpreter's thread")
            .join()
            .expect("the interpreter's thread finished")
    });
    Some(match run {
        Ok(out) => Ok(String::from_utf8_lossy(&out).into_owned()),
        Err(efe_interp::Stop::Error(e)) => Err(efe_interp::render(src, "t.efe", &e)),
        Err(other) => Err(format!("{other:?}")),
    })
}

#[test]
fn every_program_runs_the_same_with_moves_off() {
    // The IR's test programs and the examples that need no data: the same
    // output, or the same error, either way.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files: Vec<_> = std::fs::read_dir(root.join("crates/efe_ir/tests/programs"))
        .expect("the IR's programs")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "efe"))
        .collect();
    files.extend(
        ["strings.efe", "enums.efe", "attention.efe", "hello.efe"]
            .map(|f| root.join("examples").join(f)),
    );
    files.sort();
    let mut ran = 0;
    for path in files {
        let src = std::fs::read_to_string(&path).expect("read");
        let Some(on) = result(&src, &Options::default()) else {
            continue;
        };
        let without = result(&src, &off()).expect("lowers");
        assert_eq!(on, without, "{}", path.display());
        ran += 1;
    }
    assert!(ran >= 20, "only {ran} programs ran");
}

#[test]
fn the_edges_of_path_liveness() {
    // Decision 135's edges. Reading all of `st` keeps every `st.…` path
    // live: the field can't move, so each append copies, and the value read
    // whole sees the old text.
    let src = "struct St {\n    out: str;\n}\n\nfn whole(st: St) -> i64 {\n    len(st.out)\n}\n\nfn main() {\n    let mut st = St(out: \"ab\");\n    let mut seen = 0;\n    for i in 0..3 {\n        st.out = st.out + \"c\";\n        seen = seen + whole(st);\n    }\n    print(st.out, seen);\n}\n";
    let (out, copies) = both(src);
    assert_eq!(out, "abccc 12\n");
    assert_eq!(copies, 0, "`whole(st)` after the write reads the new text");
    let src = "struct St {\n    out: str;\n}\n\nfn main() {\n    let mut st = St(out: \"ab\");\n    let mut keep = st;\n    for i in 0..3 {\n        st.out = st.out + \"c\";\n        keep = st;\n    }\n    print(st.out, keep.out);\n}\n";
    let (out, copies) = both(src);
    assert_eq!(out, "abccc abccc\n");
    assert_eq!(
        copies, 3,
        "`keep = st` shares the text, so each next append copies"
    );
    // Assigning `st.inner` ends `st.inner.s`: the read just before it is the
    // path's last use, so it moves, and the loop makes no copy.
    let src = "struct In {\n    s: str;\n}\n\nstruct St {\n    inner: In;\n    n: i64;\n}\n\nfn main() {\n    let mut st = St(inner: In(s: \"\"), n: 0);\n    for i in 0..1000 {\n        let t = st.inner.s + \"x\";\n        st.inner = In(s: t);\n    }\n    print(len(st.inner.s));\n}\n";
    assert_eq!(both(src), ("1000\n".to_owned(), 0));
    // A value the next pass of a loop needs never moves: a parameter's field
    // read in a loop, and a slot's field read without a write.
    let src = "struct St {\n    out: str;\n}\n\nfn shout(st: St) -> str {\n    let mut all = \"\";\n    for i in 0..3 {\n        all = all + st.out + \"!\";\n    }\n    all + st.out\n}\n\nfn main() {\n    let st = St(out: \"ab\");\n    let mut t = St(out: \"x\");\n    for i in 0..2 {\n        print(t.out + \"y\");\n    }\n    print(shout(st), t.out);\n}\n";
    assert_eq!(both(src).0, "xy\nxy\nab!ab!ab!ab x\n");
}

/// Stage G2a: a `match` arm is a branch like an `if`'s, so an append in an
/// arm, or through one (`st.out = match t { … }`), writes in place; and the
/// fields an arm binds move out of a matched value held once, so a value
/// rebuilt from its own fields appends in place too.
#[test]
fn appends_through_match_arms_write_in_place() {
    let src = "enum Tok {\n    Word(s: str),\n    End,\n}\n\nstruct St {\n    out: str;\n}\n\nfn main() {\n    let mut st = St(out: \"\");\n    let mut t = Tok.Word(s: \"\");\n    for i in 0..1000 {\n        let u = if i % 2 == 0 { Tok.Word(s: \"ab\") } else { Tok.End };\n        st.out = match u {\n            Tok.Word(s) => st.out + s,\n            Tok.End => st.out + \"-\",\n        };\n        t = match t {\n            Tok.Word(s) => Tok.Word(s: s + \"x\"),\n            Tok.End => Tok.End,\n        };\n    }\n    print(len(st.out), t == Tok.End);\n}\n";
    let (out, copies) = both(src);
    assert_eq!(out, "1500 false\n");
    assert_eq!(copies, 0);
    // On the `_` path `out` keeps its text, so the field built from it
    // shares it, and the append in the other arm copies: correct, not a
    // missed move.
    let src = "enum Tok {\n    Word(s: str),\n    End,\n}\n\nfn main() {\n    let mut out = \"\";\n    for i in 0..10 {\n        match Tok.Word(s: out) {\n            Tok.Word(s) => {\n                out = s + \"x\";\n            }\n            _ => {}\n        }\n    }\n    print(len(out));\n}\n";
    let (out, copies) = both(src);
    assert_eq!(out, "10\n");
    assert_eq!(copies, 10);
}

/// Stage G2a: a matched value that an arm reads again is not moved into the
/// `match`, nor are its fields moved out; nor is a top-level enum constant.
#[test]
fn a_matched_value_read_again_is_not_moved() {
    let src = "enum Tok {\n    Word(s: str),\n    End,\n}\n\nlet ORIGIN = Tok.Word(s: \"o\");\n\nfn show(t: Tok) -> str {\n    match t {\n        Tok.Word(s) => s,\n        _ => \"-\",\n    }\n}\n\nfn main() {\n    let u = Tok.Word(s: \"ab\");\n    match u {\n        Tok.Word(s) => print(s, show(u), u),\n        _ => {}\n    }\n    match ORIGIN {\n        Tok.Word(s) => print(s + \"!\"),\n        _ => {}\n    }\n    let v = u;\n    match v {\n        Tok.Word(s) => {\n            let w = s + \"!\";\n            print(w, v, ORIGIN);\n        }\n        _ => {}\n    }\n}\n";
    let (out, _) = both(src);
    assert_eq!(
        out,
        "ab ab Tok.Word(s: \"ab\")\no!\nab! Tok.Word(s: \"ab\") Tok.Word(s: \"o\")\n"
    );
}

/// The item a path names moves where the path ends. A read inside the path,
/// the variable's last use, had emptied it by then: an internal error.
#[test]
fn a_read_inside_a_path_may_take_the_variable() {
    let start = "struct St { xs: list[str]; ys: list[str]; i: i64; }
fn main() {
    let mut s = St(xs: [\"a\", \"b\"], ys: [\"c\"], i: 1);
    let mut t: map[str, list[i64]] = [\"a\": [1], \"b\": [2]];
    let mut n = [\"a\": 1, \"b\": 2];
";
    for (body, want) in [
        ("print(s.xs[s.i]);", "b"),
        ("print(s.xs[len(s.ys)]);", "b"),
        ("print(get_or(n, \"a\", get_or(n, \"z\", 5)));", "1"),
        ("print(get_or(n, \"z\", n[\"b\"]));", "2"),
        ("print(get_or(t, \"a\", push(t[\"b\"], 1)));", "[1]"),
        ("print(get_or(t, \"z\", push(t[\"b\"], 1)));", "[2, 1]"),
        // Both reads name the item that the assignment puts back.
        (
            "t[\"a\"] = push(get_or(t, \"a\", t[\"a\"]), 3); print(t);",
            "[\"a\": [1, 3], \"b\": [2]]",
        ),
        (
            "t[\"a\"] = get_or(t, \"a\", t[\"a\"]); print(t[\"a\"]);",
            "[1]",
        ),
        (
            "n[\"a\"] = get_or(n, \"a\", n[\"a\"]) + 1; print(n);",
            "[\"a\": 2, \"b\": 2]",
        ),
    ] {
        let (out, _) = both(&format!("{start}    {body}\n}}\n"));
        assert_eq!(out, format!("{want}\n"), "{body}");
    }
}

#[test]
fn an_item_moves_only_when_the_read_and_the_write_name_it() {
    // Decision 190's edges, each the same with moves off: another item read
    // between (it may be the same one), the index variable written between,
    // a different index written back, and the whole list read after.
    let cases = [
        // `xs[k]` and `xs[0]` may be one item: nothing moves.
        (
            "let mut k = 0;\n    xs[k] = push(xs[k], len(xs[0]));",
            "[[1, 2, 2], [3]]",
        ),
        // `k` changes between the read and the write.
        (
            "let mut k = 0;\n    let t = xs[k];\n    k = 1;\n    xs[k] = push(t, 9);",
            "[[1, 2], [1, 2, 9]]",
        ),
        // Read one item, write another.
        (
            "let mut k = 1;\n    xs[k] = push(xs[0], 5);",
            "[[1, 2], [1, 2, 5]]",
        ),
        // A constant read, a variable write of the same item.
        (
            "let mut k = 0;\n    xs[k] = push(xs[0], 7);",
            "[[1, 2, 7], [3]]",
        ),
    ];
    for (body, want) in cases {
        let src = format!(
            "fn main() {{\n    let mut xs: list[list[i64]] = [[1, 2], [3]];\n    {body}\n    print(xs);\n}}\n"
        );
        let (out, _) = both(&src);
        assert_eq!(out, format!("{want}\n"), "{body}");
    }
}

/// Programs in which a value moves out of a part of a struct or layer that a
/// later write still checks, or needs (decision 292). With what each prints or
/// says, moves on and off.
#[test]
fn a_check_sees_what_moved_out() {
    let out = "struct In[N] { a: tensor[f32; N]; }\nstruct Out[N] { i: In[N]; a: tensor[f32; N]; b: tensor[f32; N]; }\nfn go(o: Out[_], u) { let mut p = o; BODY }\nfn main() { go(Out(i: In(a: ones(2)), a: ones(2), b: ones(2)), ones(SIZE)); }\n";
    let gen_ = "struct G[type T] { v: T; l: list[T]; }\nfn go(o: G[_], x: list[u8], y: list[str], z: list[i16]) { let mut g = o; BODY }\nfn main() { go(G(v: VALUE, l: []), [1], [\"s\"], [1]); }\n";
    let layer = "layer L { param a: tensor[f32; _, O]; param b: tensor[f32; O]; }\nfn u(x) -> _ { x }\nfn main() { let mut l = L(a: ones(2, 3), b: ones(3)); let i = l.a; l.b = u(ones(SIZE)); print(l.b, i); }\n";
    let sized = |body: &str, n: &str| out.replace("BODY", body).replace("SIZE", n);
    let generic = |body: &str, v: &str| gen_.replace("BODY", body).replace("VALUE", v);
    let typed = |body: &str| {
        format!(
            "struct S {{ l: list[i64]; m: map[i64, i64]; i: I; }}\nstruct I {{ a: i64; b: i64; }}\nfn main() {{ let mut s = S(l: [2], m: [1: 2], i: I(a: 1, b: 2)); {body} }}\n"
        )
    };
    let cases = [
        // The size of a moved field still counts.
        (
            sized("let i = p.a; p.b = u; print(p.b, i);", "3"),
            Err("(with N = 2)"),
        ),
        (
            sized("let i = p.a; p.b = u; print(p.b, i);", "2"),
            Ok("[1.0, 1.0] [1.0, 1.0]\n"),
        ),
        // Out of the parameter itself, which nothing writes.
        (
            sized("let i = o.a; let mut q = o; q.b = u; print(q.b, i);", "3"),
            Err("(with N = 2)"),
        ),
        // A struct whose field moved out is still a valid one.
        (
            sized("let i = p.i.a; p.b = u; print(p.b, i);", "2"),
            Ok("[1.0, 1.0] [1.0, 1.0]\n"),
        ),
        (layer.replace("SIZE", "4"), Err("(with O = 3)")),
        (
            layer.replace("SIZE", "3"),
            Ok("[1.0, 1.0, 1.0] [[1.0, 1.0, 1.0], [1.0, 1.0, 1.0]]\n"),
        ),
        // A moved field's type parameter, and an untyped number that has to
        // fit the type a later write gives it.
        (
            generic("let i = g.v; g.l = hide(y); print(g.l, i);", "1_i64"),
            Err("`T` is `i64` from field `v`"),
        ),
        (
            generic("let i = g.v; g.l = hide(x); print(g.l, i);", "hide(300)"),
            Err("300"),
        ),
        (
            generic("let i = g.v; g.l = hide(x); print(g.l, i);", "hide(3)"),
            Ok("[1] 3\n"),
        ),
        (
            generic(
                "let i = g.v; g.l = hide(x); g.l = hide(z); print(g.l, i);",
                "hide(3)",
            ),
            Err("`T` is `u8`"),
        ),
        // A write inside a container needs the container.
        (typed("let q = s.l; s.l[0] = 5; print(q);"), Ok("[2]\n")),
        (typed("let q = s.m; s.m[1] = 5; print(q);"), Ok("[1: 2]\n")),
        (
            typed("let q = s.i; s.i.a = 5; print(q.a, q.b);"),
            Ok("1 2\n"),
        ),
        // So does a read whose result nothing uses.
        (
            "fn main() { let z: list[i64] = [5]; let mut l: list[list[i64]] = [[2]]; let q = l[0]; print(q); let r = l[0]; l[0] = z; }\n".to_owned(),
            Ok("[2]\n"),
        ),
        (
            "struct S { l: list[list[i64]]; }\nfn main() { let z: list[i64] = [5]; let mut s = S(l: [[2]]); let q = s.l[0]; print(q); let r = s.l[0]; s.l[0] = z; }\n".to_owned(),
            Ok("[2]\n"),
        ),
    ];
    let still = Options {
        moves: false,
        ..Options::default()
    };
    for (src, want) in cases {
        let src = src + "fn hide(x) -> _ { x }\n";
        for options in [&Options::default(), &still] {
            let got = common::outcome(&src, options).map(|(out, _)| out);
            match (&want, &got) {
                (Ok(a), Ok(b)) => assert_eq!(a, b, "{src}"),
                (Err(a), Err(b)) => assert!(b.contains(a), "{b}\n{src}"),
                _ => panic!("wanted {want:?}, got {got:?}\n{src}"),
            }
        }
    }
}

/// A key that a loop computes names another item in the next pass, so writing
/// `xs[i]` doesn't put back what the next pass reads as `xs[i]`.
#[test]
fn a_loop_key_names_another_item_in_the_next_pass() {
    let start = "fn main() {
    let mut xs: list[list[i64]] = [[0], [1], [2]];
    let mut m: map[i64, list[i64]] = [0: [0], 1: [1], 2: [2]];
    let five: list[i64] = [5];
    let seven: list[i64] = [7];
    let mut k = 0;
";
    for (body, want) in [
        (
            "for i in 0..3 { print(xs[i]); xs[2] = seven; let a = xs[2]; print(a); xs[i] = five; }",
            "[0] [7] [1] [7] [7] [7]",
        ),
        (
            "for i in 0..3 { print(m[i]); m[2] = seven; let a = m[2]; print(a); m[i] = five; }",
            "[0] [7] [1] [7] [7] [7]",
        ),
        (
            "while k < 3 { print(xs[k]); xs[2] = seven; let a = xs[2]; print(a); xs[k] = five; k = k + 1; }",
            "[0] [7] [1] [7] [7] [7]",
        ),
        // A key computed from the loop variable, and one that isn't.
        (
            "for i in 0..3 { print(xs[(i + 1) % 3]); xs[2] = seven; let a = xs[2]; print(a); xs[(i + 1) % 3] = five; }",
            "[1] [7] [7] [7] [0] [7]",
        ),
        (
            "let j = k + 2; for i in 0..2 { print(xs[j]); let a = xs[j]; print(a); xs[j] = push(a, i); }",
            "[2] [2] [2, 0] [2, 0]",
        ),
        // The key of an outer loop is the same in each pass of an inner one.
        (
            "for i in 0..2 { for j in 0..2 { let a = xs[i]; xs[i] = push(a, j); } print(xs[i]); }",
            "[0, 0, 1] [1, 0, 1]",
        ),
    ] {
        let (out, _) = both(&format!("{start}    {body}\n}}\n"));
        assert_eq!(out.replace('\n', " ").trim(), want, "{body}");
    }
}

/// Untyped numbers in a list, map or tensor that a write converts, when the one
/// that doesn't fit has moved out or changed since (decision 292). What each
/// prints or says, moves on and off.
#[test]
fn a_conversion_sees_the_numbers_that_moved_out() {
    let program = "struct G[type T] { v: T; l: list[T]; m: map[str, T]; o: Option[T]; p: P[T]; r: list[list[T]]; }
struct P[type T] { a: T; b: list[T]; }
struct W[type T] { t: T; s: T; }
enum E[type T] { More(v: T, l: list[T], next: E[T]), End }
struct C[type T] { e: E[T]; v: T; }
fn u(x) -> _ { x }
fn two(x, y) -> _ { push(push([], x), y) }
fn pair(x, y) -> _ { let mut m: map[str, _] = [:]; m[\"a\"] = x; m[\"b\"] = y; m }
fn deep(n: i64, x) -> _ { let mut e = u(E.More(v: x, l: two(1, 2), next: E.End)); for i in 0..n { e = E.More(v: u(1), l: two(1, 2), next: e); } e }
fn go(l0: list[_], m0: map[str, _], r0: list[list[_]], g0: G[_], w0: W[_], c0: C[_], y, z) {
    let mut l = l0; let mut m = m0; let mut r = r0; let mut g = g0; let mut w = w0; let mut c = c0;
    BODY
}
fn main() {
    let ok = u(5);
    go(two(u(1), u(300)), pair(u(1), u(300)), two(two(ok, ok), two(ok, u(300))),
       G(v: ok, l: two(ok, u(300)), m: pair(ok, ok), o: Option.None, p: P(a: ok, b: two(ok, ok)), r: two(two(ok, ok), two(ok, ok))),
       W(t: expand(u(300), 2), s: expand(ok, 2)), C(e: deep(DEEP, u(300)), v: ok), u(1_u8), u(1_i64));
}
";
    let item = "item 1 is 300, and `u8` holds only 0 to 255";
    let cases = [
        // A write to an item converts the others, and the one it replaces.
        ("let q = l[1]; l[0] = y; print(q);", Err(item)),
        (
            "let q = m[\"b\"]; m[\"a\"] = y; print(q);",
            Err("the value of entry 1 is 300"),
        ),
        ("let q = l[1]; print(q); l[1] = y;", Err(item)),
        (
            "let q = get_or(m, \"b\", 0); print(q); m[\"b\"] = y;",
            Err("the value of entry 1 is 300"),
        ),
        ("let q = r[1]; r[0] = two(y, y); print(q);", Err(item)),
        ("let q = l[1]; l[0] = z; print(q);", Ok("300\n")),
        // Changed after it moved out: the check still sees what was there.
        (
            "let mut q = g.l; q[1] = u(2); g.v = y; print(q);",
            Err(item),
        ),
        (
            "let mut q = g.l; q = push(q, u(-1)); g.v = z; g.l = q; print(g.l);",
            Ok("[5, 300, -1]\n"),
        ),
        (
            "let mut q = w.t; q[0] = u(2); w.s = expand(y, 2); print(q);",
            Err("can't convert 300 to `u8`"),
        ),
        // Changed before it is there again, so the check sees the change.
        (
            "let mut q = g.l; q[1] = u(2); g.l = q; let s = g.l; g.v = y; print(s, g.v);",
            Ok("[5, 2] 1\n"),
        ),
        (
            "let mut q = g.l; q = pop(q); g.l = q; let s = g.l; g.v = y; print(s, g.v);",
            Ok("[5] 1\n"),
        ),
        (
            "g.m[\"c\"] = u(-1); let mut q = remove(g.m, \"a\"); g.m = q; q = g.m; g.l = []; g.v = y; print(q);",
            Err("the value of entry 1 is -1"),
        ),
        (
            "g.r[1] = push(g.r[1], u(-1)); let q = g.r; g.l = []; g.v = y; print(q);",
            Err("item 2 is -1"),
        ),
        (
            "g.p.b[1] = u(-1); let q = g.p.b; g.l = []; g.v = y; print(q);",
            Err("item 1 is -1"),
        ),
        (
            "g.l = []; g.o = Option.Some(v: u(-1)); let q = g.o; g.v = y; print(q);",
            Err("field `v` is -1"),
        ),
        // The type it left is the one the write gave it.
        (
            "g.l = []; let q = g.m; g.v = y; g.v = z; print(q);",
            Err("`T` is `i64` from field `v` but `map[str, u8]` from field `m`"),
        ),
        // An enum that holds itself, less and more than 64 deep.
        (
            "let q = c.e; c.v = y; match q { E.More(v, ..) => print(v), E.End => {} }",
            Err("field `v` is 300"),
        ),
        (
            "let q = c.e; c.v = z; match q { E.More(v, ..) => print(v), E.End => {} }",
            Ok("DEEP\n"),
        ),
    ];
    let still = off();
    for deep in ["0", "3", "200"] {
        for (body, want) in &cases {
            let src = program.replace("BODY", body).replace("DEEP", deep);
            for options in [&Options::default(), &still] {
                let got = common::outcome(&src, options).map(|(out, _)| out);
                match (want, &got) {
                    (Ok("DEEP\n"), Ok(b)) => {
                        assert_eq!(b, if deep == "0" { "300\n" } else { "1\n" }, "{src}");
                    }
                    (Ok(a), Ok(b)) => assert_eq!(a, b, "{src}"),
                    (Err(a), Err(b)) => assert!(b.contains(a), "wanted {a}: {b}\n{src}"),
                    _ => panic!("wanted {want:?}, got {got:?}\n{src}"),
                }
            }
        }
    }
}

/// A conversion keeps the type a list or map carries, though it is empty by
/// then, as the specification has it: a carried type only gains.
#[test]
fn an_emptied_list_keeps_its_type_when_it_converts() {
    let program = "struct G[type T] { l: list[T]; m: map[i64, T]; v: T; }
fn u(x) -> _ { x }
fn go(g0: G[_], y, z) { let mut g = g0; g.l = pop(g.l); g.v = y; g.v = z; print(g.l, g.v); }
fn main() { go(G(l: push([], u(1)), m: [:], v: u(2)), u(1_u8), u(LAST)); }
";
    for options in [&Options::default(), &off()] {
        let run = |last: &str| common::outcome(&program.replace("LAST", last), options);
        assert_eq!(run("2_u8").expect("runs").0, "[] 2\n");
        let error = run("\"x\"").expect_err("a text beside `u8`");
        assert!(
            error.contains("`T` is `u8` from field `l` but `str` from field `v`"),
            "{error}"
        );
    }
}

/// Numbers count by the type parameter they meet, which the declaration says:
/// here `X` and `Y` change places at each level, though both hold integers.
#[test]
fn a_parameter_is_followed_through_an_enum_that_swaps_two() {
    let program = "enum Turn[type X, type Y] { Go(a: X, b: Y, next: Turn[Y, X]), Stop }
struct N[type X, type Y] { t: Turn[X, Y]; x: X; y: Y; }
fn u(x) -> _ { x }
fn go(n0: N[_, _], z) { let mut n = n0; let t = n.t; n.FIELD = z; print(n.FIELD); print(match t { Turn.Go(a, ..) => a, Turn.Stop => 0 }); }
fn main() {
    let inner = Turn.Go(a: u(A), b: u(B), next: Turn.Stop);
    go(N(t: Turn.Go(a: u(1), b: u(2), next: inner), x: u(3), y: u(4)), u(5_u8));
}
";
    for options in [&Options::default(), &off()] {
        for (field, a, b, want) in [
            ("x", "300", "6", Ok("5\n1\n")),
            ("x", "6", "300", Err("field `b` is 300")),
            ("y", "6", "300", Ok("5\n1\n")),
            ("y", "300", "6", Err("field `a` is 300")),
        ] {
            let src = program
                .replace("FIELD", field)
                .replace("u(A)", &format!("u({a})"))
                .replace("u(B)", &format!("u({b})"));
            match (want, common::outcome(&src, options)) {
                (Ok(want), Ok((out, _))) => assert_eq!(out, want, "{src}"),
                (Err(want), Err(e)) => assert!(e.contains(want), "{e}\n{src}"),
                (_, got) => panic!("wanted {want:?}, got {got:?}\n{src}"),
            }
        }
    }
}

/// Finding the numbers takes no stack, however deep a value is.
#[test]
fn numbers_are_found_at_any_depth() {
    let program = "enum Chain[type T] { More(v: T, next: Chain[T]), End }
struct Tree[type T] { v: T; kids: list[Tree[T]]; }
struct Q[type T] { c: Chain[T]; t: list[Tree[T]]; last: T; }
fn u(x) -> _ { x }
fn chain(n: i64, x) -> _ { let mut c = u(Chain.More(v: x, next: Chain.End)); for i in 0..n { c = Chain.More(v: u(1), next: c); } c }
fn tree(n: i64, x) -> _ { let mut t = Tree(v: x, kids: u([])); for i in 0..n { t = Tree(v: u(1), kids: push([], t)); } t }
fn go(g0: Q[_], y) { let mut g = g0; FIRST; g.last = y; print(g.last, len(t), match c { Chain.More(v, ..) => v, Chain.End => 0 }); }
fn main() { go(Q(c: chain(100000, u(CHAIN)), t: push([], tree(TREE, u(LEAF))), last: u(2)), u(1_u8)); }
";
    for options in [&Options::default(), &off()] {
        for (chain, leaf, want) in [
            ("7", "7", None),
            ("300", "7", Some("300")),
            ("7", "301", Some("301")),
        ] {
            let src = program
                .replace("FIRST", "let c = g.c; let t = g.t")
                .replace("CHAIN", chain)
                .replace("TREE", "20000")
                .replace("LEAF", leaf);
            match (want, common::outcome(&src, options)) {
                (None, Ok((out, _))) => assert_eq!(out, "1 1 1\n"),
                (Some(n), Err(e)) => assert!(e.contains(&format!("field `v` is {n}")), "{e}"),
                (_, got) => panic!("wanted {want:?}, got {:?}", got.map(|(o, _)| o)),
            }
        }
    }
}
