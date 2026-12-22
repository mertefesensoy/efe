//! The programs of decision 122 and later: ways to build a value step by
//! step, each of which must write in place. `moves.rs` counts their copies,
//! `allocations.rs` the bytes they allocate.

/// Separately lowered integer expressions must name the same bucket.
fn repeated_key_shapes(steps: usize) -> [(&'static str, String); 5] {
    let group = |buckets, init, append, bucket| {
        format!(
            "fn main() {{
    let n: i64 = {buckets};
    {init}
    for i in 0..{steps} {{ {append} }}
    let mut count = 0;
    for k in 0..n {{ count = count + len({bucket}); }}
    print(count);
}}"
        )
    };
    let list = "let mut xs: list[list[i64]] = []; for k in 0..n { xs = push(xs, []); }";
    let map = "let mut m: map[i64, list[i64]] = [:];";
    [
        (
            "a list of lists at a repeated remainder",
            group(100, list, "xs[i % 100] = push(xs[i % 100], i);", "xs[k]"),
        ),
        (
            "a map of lists at a repeated remainder",
            group(
                100,
                map,
                "m[i % 100] = push(get_or(m, i % 100, []), i);",
                "m[k]",
            ),
        ),
        (
            "a list of lists at a repeated sum inside a remainder",
            group(
                10,
                list,
                "xs[(i + 1) % n] = push(xs[(i + 1) % n], i);",
                "xs[k]",
            ),
        ),
        (
            "a list of lists at a repeated bit mask",
            group(8, list, "xs[i & 7] = push(xs[i & 7], i);", "xs[k]"),
        ),
        (
            "a map of lists at a repeated offset remainder",
            group(
                11,
                map,
                "m[i % 10 + 1] = push(get_or(m, i % 10 + 1, []), i);",
                "get_or(m, k, [])",
            ),
        ),
    ]
}

fn constant_key_shapes(steps: usize) -> [(&'static str, String); 3] {
    let group = |global, local, divisor| {
        format!(
            "{global}
fn main() {{
    {local}
    let mut xs: list[list[str]] = [];
    for k in 0..10 {{ xs = push(xs, []); }}
    for i in 0..{steps} {{
        xs[(i + 1) % {divisor}] = push(xs[(i + 1) % {divisor}], \"x\");
    }}
    let mut count = 0;
    for bucket in xs {{ count = count + len(bucket); }}
    print(count);
}}"
        )
    };
    [
        (
            "a list of lists at a repeated untyped local divisor",
            group("", "let n = 10;", "n"),
        ),
        (
            "a list of lists at a repeated untyped global divisor",
            group("let N = 10;", "", "N"),
        ),
        (
            "a list of lists at a repeated typed global divisor",
            group("let N: i64 = 10;", "", "N"),
        ),
    ]
}

/// The shapes of decision 122 and later, each `n` times with a `piece` of text
/// (or, for the tensors, a write per step), printing a length or a sum.
pub fn shapes(n: usize, piece: &str) -> Vec<(&'static str, String)> {
    let header = "struct In {\n    out: str;\n}\n\nstruct St {\n    out: str;\n    a: In;\n    w: tensor[f32; 4];\n    n: i64;\n}\n\nfn emit(out: str, piece: str) -> str {\n    out + piece\n}\n\nfn step(x: tensor[f32; 4]) -> tensor[f32; 4] {\n    let mut y = x;\n    y[0] = y[0] + 1.0;\n    y\n}\n\nfn next(st: St, piece: str) -> St {\n    St(out: st.out + piece, a: st.a, w: st.w, n: st.n + 1)\n}\n\nfn next2(st: St, piece: str) -> St {\n    let n = st.n + 1;\n    St(out: st.out + piece, a: st.a, w: st.w, n: n)\n}\n\nfn idg[type T](x: T) -> T {\n    x\n}\n\nstruct L {\n    xs: list[i64];\n}\n\nfn add(xs: list[i64], x: i64) -> list[i64] {\n    push(xs, x)\n}\n\nfn hide(x) -> _ {\n    x\n}\n\nstruct LM {\n    m: map[str, list[i64]];\n}\n\nstruct LC {\n    m: map[str, i64];\n}\n\nfn total(m: map[str, i64]) -> i64 {\n    let mut s = 0;\n    for v in values(m) {\n        s = s + v;\n    }\n    s\n}\n\n";
    let body = |name: &'static str, init: &str, each: &str, show: &str| {
        (
            name,
            format!(
                "{header}fn main() {{\n    let piece = \"{piece}\";\n    {init}\n    for i in 0..{n} {{\n        {each}\n    }}\n    print({show});\n}}\n"
            ),
        )
    };
    let mut shapes = vec![
        body(
            "a local",
            "let mut out = \"\";",
            "out = out + piece;",
            "len(out)",
        ),
        body(
            "a helper",
            "let mut out = \"\";",
            "out = emit(out, piece);",
            "len(out)",
        ),
        body(
            "a field",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st.out = st.out + piece;",
            "len(st.out)",
        ),
        body(
            "a nested field",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st.a.out = st.a.out + piece;",
            "len(st.a.out)",
        ),
        body(
            "a tensor through a helper",
            "let mut x = zeros(4);",
            "x = step(x);",
            "i64(x[0])",
        ),
        body(
            "state through a struct",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st = next(st, piece);",
            "len(st.out)",
        ),
        body(
            "state through a struct, with a `let`",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st = next2(st, piece);",
            "len(st.out)",
        ),
        body(
            "a field in a branch",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st.out = if i % 2 == 0 { st.out + piece } else { emit(st.out, piece) };",
            "len(st.out)",
        ),
        // Stage G3a: through a generic function, as G3b's lists will be.
        body(
            "a generic helper",
            "let mut out = \"\";",
            "out = idg(out) + piece;",
            "len(out)",
        ),
        body(
            "a struct through a generic helper",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st = idg(next(idg(st), piece));",
            "len(st.out)",
        ),
        // Stage G3b: a list through `push`, as decisions 162 and 165 ask.
        body(
            "a list",
            "let mut xs: list[i64] = [];",
            "xs = push(xs, i);",
            "len(xs)",
        ),
        body(
            "a list through a helper",
            "let mut xs: list[i64] = [];",
            "xs = add(xs, i);",
            "len(xs)",
        ),
        body(
            "a list in a field",
            "let mut l = L(xs: []);",
            "l.xs = push(l.xs, i);",
            "len(l.xs)",
        ),
        // Decision 190: an item of a list in a variable, by a constant, an
        // immutable `let` and a `let mut` index, as G1d's fields.
        body(
            "a list in a list, at a constant",
            "let mut xs: list[list[i64]] = [[]];",
            "xs[0] = push(xs[0], i);",
            "len(xs[0])",
        ),
        body(
            "a list in a list, at a `let`",
            "let mut xs: list[list[i64]] = [[], []];\n    let j = 1;",
            "xs[j] = push(xs[j], i);",
            "len(xs[1])",
        ),
        body(
            "a list in a list, at a `let mut`",
            "let mut xs: list[list[i64]] = [[], []];\n    let mut k = 0;",
            "xs[k] = push(xs[k], i);",
            "len(xs[0])",
        ),
        body(
            "a stack of `push`, `last` and `pop`",
            "let mut xs: list[i64] = [];",
            "xs = push(xs, i);\n        let top = last(xs);\n        xs = pop(xs);\n        xs = push(xs, top);",
            "len(xs)",
        ),
        // Stage G3b2: through untyped code, so a `check.call` reads each
        // argument between the move and the call; it borrows, so the value
        // is still held once when the call writes it.
        body(
            "a list through a helper, from untyped code",
            "let mut xs: list[i64] = [];",
            "xs = add(hide(xs), i);",
            "len(xs)",
        ),
        body(
            "a list in a field through a helper, from untyped code",
            "let mut l = L(xs: []);",
            "l.xs = add(hide(l.xs), i);",
            "len(l.xs)",
        ),
        body(
            "text through a generic helper, from untyped code",
            "let mut out = \"\";",
            "out = idg(hide(out)) + piece;",
            "len(out)",
        ),
        // Stage G3c (decision 201): a map's value through `get_or`, read as
        // `m[k]`, and through `m[k]` itself, written back in place.
        body(
            "counting in a map through `get_or`",
            "let mut c: map[i64, i64] = [:];",
            "c[0] = get_or(c, 0, 0) + 1;",
            "c[0]",
        ),
        // Decision 164's shape, `m[w] = m[w] + 1`, through a local and a
        // field; counting through `get_or` in a field and over 100 keys.
        body(
            "counting in a map through `m[w]`",
            "let mut c: map[str, i64] = [\"w\": 0];",
            "c[\"w\"] = c[\"w\"] + 1;",
            "c[\"w\"]",
        ),
        body(
            "counting in a map in a field through `m[w]`",
            "let mut l = LC(m: [\"w\": 0]);",
            "l.m[\"w\"] = l.m[\"w\"] + 1;",
            "l.m[\"w\"]",
        ),
        body(
            "counting in a map in a field through `get_or`",
            "let mut l = LC(m: [:]);",
            "l.m[\"w\"] = get_or(l.m, \"w\", 0) + 1;",
            "l.m[\"w\"]",
        ),
        body(
            "counting 100 words in a map through `get_or`",
            "let mut c: map[str, i64] = [:];",
            "let w = str(i % 100);\n        c[w] = get_or(c, w, 0) + 1;",
            "total(c)",
        ),
        body(
            "a map of lists through `get_or`",
            "let mut m: map[str, list[i64]] = [:];",
            "m[\"k\"] = push(get_or(m, \"k\", []), i);",
            "len(m[\"k\"])",
        ),
        body(
            "a map of lists through `get_or`, at a computed key",
            "let mut m: map[str, list[i64]] = [:];",
            "let k = if i % 2 == 0 { \"a\" } else { \"b\" };\n        m[k] = push(get_or(m, k, []), i);",
            "len(m[\"a\"]) + len(m[\"b\"])",
        ),
        body(
            "a map of lists in a field through `get_or`",
            "let mut l = LM(m: [:]);",
            "l.m[\"k\"] = push(get_or(l.m, \"k\", []), i);",
            "len(l.m[\"k\"])",
        ),
        body(
            "a map of lists at a key",
            "let mut m: map[str, list[i64]] = [\"k\": []];",
            "m[\"k\"] = push(m[\"k\"], i);",
            "len(m[\"k\"])",
        ),
        body(
            "a tensor field",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st.w[1] = st.w[1] + 1.0;",
            "i64(st.w[1])",
        ),
    ];
    shapes.extend(repeated_key_shapes(n));
    shapes.extend(constant_key_shapes(n));
    shapes
}
