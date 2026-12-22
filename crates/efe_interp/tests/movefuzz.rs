//! The owner's move fuzzer (decisions 135 and 141): random programs over
//! strings, nested structs and tensors, each run with moves on and off, must
//! give the same output or the same error. From the owner's `movefuzz2.rs`
//! (G1e's shapes added, and a seed), kept as given but for the count, the
//! seed's variable and the dump of programs, and run as a test.
//!
//! Stage G2a extends it with enums (decision 145): `Tok` holds strings,
//! structs and a tensor, and `match` statements bind its fields, read the
//! matched value in an arm, reassign it there, and assign through arms (as
//! `st.out = match t { … }`); `Mode` is compared with `==`. Statements 36 to
//! 45 and the nested `match` (56 and 57 since G3b) are new; the rest are as
//! given. Stage G2b adds literal, range, constant and or-patterns (46 and
//! 47). Stage G3a adds generic functions (48 to 51): strings, structs and
//! tensors passed through `idg`, and wrapped in and read out of the
//! prelude's `Option`. Stage G3b adds a list (52 and 53): pushed onto, and
//! walked by a loop that appends to a string; and a list of lists (54 to
//! 56): an item pushed onto and written back at a constant, at a `let mut`
//! index that then changes, and from another index that may be the same
//! (decision 190). The nested statements are 57 to 60 since.
//!
//! `EFE_MOVEFUZZ` sets the count (400 by default), `EFE_MOVEFUZZ_SEED` the
//! seed: `$env:EFE_MOVEFUZZ = "100000"; cargo test --release -p efe_interp
//! --test movefuzz -- --nocapture`.

mod common;

use efe_interp::Options;
use std::fmt::Write;

struct R(u64);
impl R {
    fn n(&mut self, k: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % k
    }
}

const HEADER: &str = "let BUCKETS = 2;
let TYPED_BUCKETS: i64 = 2;
struct In { s: str; }
struct MS { m: map[str, list[str]]; }
struct St { out: str; n: i64; inner: In; w: tensor[f32; 4]; }
fn emit(out: str, p: str) -> str { out + p }
fn step2(st: St) -> St { St(out: st.out + \"x\", n: st.n + 1, inner: st.inner, w: st.w) }
fn step1(st: St) -> St { let mut s = st; s.out = s.out + \"y\"; s }
fn mutate(s: St) -> i64 { let mut t = s; t.out = t.out + \"q\"; t.inner.s = t.inner.s + \"q\"; t.w[2] = 9.0; len(t.out) + len(t.inner.s) }
fn bump(x: tensor[f32; 4]) -> tensor[f32; 4] { let mut y = x; y[0] = y[0] + 1.0; y }
fn grow(s: In, p: str) -> In { In(s: s.s + p) }
fn whole(st: St) -> str { st.out }
enum Tok { Word(s: str, n: i64), Num(v: tensor[f32; 4]), Pair(a: In, b: St), End }
enum Mode { On(k: i64, tag: str), Off }
let KW = \"kw\";
fn label(t: Tok) -> str { match t { Tok.Word(s, ..) => s, Tok.Pair(b: y, ..) => y.out, _ => \"-\" } }
fn idg[type T](x: T) -> T { x }
fn wrapg[type T](x: T) -> Option[T] { Option.Some(v: x) }
fn getg[type T](o: Option[T], d: T) -> T { match o { Option.Some(v) => v, Option.None => d } }
fn addl(xs: list[str], x: str) -> list[str] { push(xs, x) }
fn hide(x) -> _ { x }
";

fn stmt(r: &mut R, depth: u32, keeps: &mut u32, out: &mut String) {
    let choices = if depth < 2 { 94 } else { 88 };
    match r.n(choices) {
        0 => out.push_str("a = a + \"x\";"),
        1 => out.push_str("a = emit(a, b);"),
        2 => out.push_str("b = a;"),
        3 => out.push_str("b = emit(b, \"k\");"),
        4 => {
            if *keeps < 6 {
                write!(out, "k{} = a;", *keeps).unwrap();
                *keeps += 1;
            } else {
                out.push_str("a = a + \"1\";")
            }
        }
        5 => out.push_str("st.out = st.out + a;"),
        6 => out.push_str("st.out = emit(st.out, \"e\");"),
        7 => out.push_str("st = step2(st);"),
        8 => out.push_str("st = step1(st);"),
        9 => out.push_str("st.inner.s = st.inner.s + \"y\";"),
        10 => out.push_str("o = st.inner;"),
        11 => out.push_str("st.inner = o;"),
        12 => out.push_str("o = grow(o, a);"),
        13 => out.push_str("st.inner = grow(st.inner, \"g\");"),
        14 => out.push_str("w[1] = w[1] + 2.0;"),
        15 => out.push_str("w = bump(w);"),
        16 => out.push_str("kw = w;"),
        17 => out.push_str("st.w[3] = st.w[3] + 1.0;"),
        18 => out.push_str("st.w = w;"),
        19 => out.push_str("w = st.w;"),
        20 => out.push_str("n = n + mutate(st);"),
        21 => out.push_str("st.out = if len(a) % 2 == 0 { st.out + \"p\" } else { b };"),
        22 => out.push_str("print(a, st.out, len(o.s));"),
        23 => out.push_str("ks = st;"),
        24 => out.push_str("st.n = st.n + len(st.out);"),
        25 => out.push_str("a = if n % 2 == 0 { emit(a, \"m\") } else { a + st.out };"),
        26 => {
            out.push_str("st.out = if len(a) % 2 == 0 { st.out + \"p\" } else { st.out + \"q\" };")
        }
        27 => out.push_str("if len(a) % 2 == 0 { b = st.out + \"r\"; } st.out = a;"),
        28 => out.push_str("st.out = st.out + \"c\"; n = n + len(whole(st));"),
        29 => out.push_str("ks = st; st.out = st.out + \"z\";"),
        30 => out.push_str("for j in 0..2 { b = b + st.out; st.n = st.n + 1; }"),
        31 => out.push_str("st = St(out: st.out + a, n: st.n + 1, inner: st.inner, w: st.w);"),
        32 => out.push_str("st = step2(st); ks = st;"),
        33 => out.push_str("st.w = bump(st.w);"),
        34 => out.push_str("o = if len(b) % 2 == 0 { st.inner } else { grow(o, \"h\") };"),
        35 => {
            out.push_str("st = St(out: st.inner.s, n: len(st.out), inner: In(s: st.out), w: st.w);")
        }
        36 => out.push_str("t = Tok.Word(s: a, n: n);"),
        37 => out.push_str("t = Tok.Num(v: w);"),
        38 => out.push_str("t = Tok.Pair(a: o, b: st);"),
        39 => out.push_str(
            "match t { Tok.Word(s, n: k) => { a = a + s; n = n + k; } Tok.Num(v) => { w = v; } Tok.Pair(a: x, b: y) => { o = x; ks = y; } Tok.End => {} }",
        ),
        40 => out.push_str("st.out = match t { Tok.Word(s, ..) => st.out + s, _ => st.out + \"m\" };"),
        41 => out.push_str(
            "a = match t { Tok.Word(..) => emit(a, \"w\"), Tok.Pair(b: y, ..) => a + y.out, _ => a };",
        ),
        42 => out.push_str(
            "match t { Tok.Pair(a: x, ..) => { st.inner = x; t = Tok.End; } _ => { b = b + label(t); } }",
        ),
        43 => out.push_str(
            "n = n + match t { Tok.Num(v) => len(v), Tok.Word(s, ..) => len(s), _ => 0 };",
        ),
        44 => out.push_str("ks = match t { Tok.Pair(b: y, ..) => y, _ => st };"),
        45 => out.push_str(
            "m = if n % 2 == 0 { Mode.On(k: n, tag: a) } else { Mode.Off }; if m == Mode.Off { n = n + 1; } if m != mk { mk = m; }",
        ),
        46 => out.push_str(
            "n = n + match n % 7 { 0 | 1 => 2, 2..5 => len(a), _ => 1 };",
        ),
        47 => out.push_str(
            "a = match b { \"b\" => a + \"B\", KW => emit(a, b), _ => a };",
        ),
        48 => out.push_str("a = idg(a) + \"g\";"),
        49 => out.push_str("st = idg(st); st.out = idg(st.out) + a;"),
        50 => out.push_str("w = idg(w); w[0] = w[0] + 1.0;"),
        51 => out.push_str("a = getg(wrapg(a), b) + \"o\"; o = getg(Option.Some(v: o), st.inner);"),
        52 => out.push_str("l = push(l, a);"),
        53 => out.push_str("for y in l { b = b + y; } l = push(l, b);"),
        54 => out.push_str("ll[0] = push(ll[0], a);"),
        55 => out.push_str("ll[k] = push(ll[k], b); k = len(ll[k]) % 2;"),
        56 => out.push_str("ll[k] = push(ll[1 - k], a);"),
        // Stage G3b2: through untyped code, so a `check.call` reads the
        // arguments between the move and the call.
        57 => out.push_str("l = addl(hide(l), a);"),
        58 => out.push_str("ll[0] = addl(hide(ll[0]), b);"),
        59 => out.push_str("a = idg(hide(a)) + \"h\"; st = idg(hide(st));"),
        // Stage G3c (decision 207): counting and grouping through
        // `get_or`, constant and computed keys, keys that may alias, a map
        // in a field, a kept copy, and reads at a key.
        60 => out.push_str("mc[a] = get_or(mc, a, 0) + 1;"),
        61 => out.push_str("mc[\"x\"] = get_or(mc, \"x\", 0) + len(b);"),
        62 => out.push_str("mg[b] = push(get_or(mg, b, []), a);"),
        63 => out.push_str("mg[\"g\"] = push(get_or(mg, \"g\", []), b);"),
        64 => out.push_str("km = mg;"),
        65 => out.push_str("mg[a] = push(get_or(mg, b, []), a);"),
        66 => out.push_str("ms.m[a] = push(get_or(ms.m, a, []), b);"),
        67 => out.push_str("if has(mg, a) { mg = remove(mg, a); }"),
        68 => out.push_str("for q in keys(mc) { n = n + mc[q]; }"),
        69 => out.push_str("mg[a] = push(get_or(km, a, []), b);"),
        70 => out.push_str("if has(mg, b) { mg[b] = push(mg[b], a); l = mg[b]; }"),
        71 => out.push_str("mg = hide(mg); mg[a] = push(get_or(mg, a, []), \"u\");"),
        72 => out.push_str("ms.m = mg; mg[\"f\"] = push(get_or(ms.m, \"f\", []), a);"),
        73 => out.push_str("ll[k % 2] = push(ll[k % 2], a);"),
        74 => out.push_str("ll[k % 2] = push(ll[k % 3], b);"),
        75 => out.push_str("ll[k % 2] = { let v = push(ll[k % 2], a); k = 1 - k; v };"),
        76 => out.push_str("mi[n % 3] = push(get_or(mi, n % 3, []), a);"),
        77 => out.push_str("mi[n % 2] = push(get_or(mi, n % 3, []), b);"),
        78 => out.push_str("ll[(k + 1) % 2] = push(ll[(k + 1) % 2], a);"),
        79 => out.push_str("mask[n & 7] = push(mask[n & 7], b);"),
        80 => out.push_str("mi[n % 3 + 1] = push(get_or(mi, n % 3 + 1, []), b);"),
        81 => out.push_str("let cap = 2; ll[(k + 1) % cap] = push(ll[(k + 1) % cap], a);"),
        82 => out.push_str("ll[(k + 1) % BUCKETS] = push(ll[(k + 1) % BUCKETS], a);"),
        83 => out.push_str("ll[(k + 1) % TYPED_BUCKETS] = push(ll[(k + 1) % TYPED_BUCKETS], b);"),
        // Decision 244: writes at a loop variable's key, so the move
        // analysis sees a list loop's variable with its element type.
        84 => out.push_str("for y in l { mg[y] = push(get_or(mg, y, []), a); }"),
        85 => out.push_str("for q in keys(mg) { mg[q] = push(get_or(mg, q, []), b); }"),
        // Decision 252: writes at a match binding's key, so the move analysis
        // sees a binding with the matched value's type: a list's item, then
        // the binding itself. Half of them fill the entry first, since the
        // maps are often empty. `hv` and `hk` count the writes that ran.
        86 => {
            if r.n(2) == 0 {
                out.push_str("mi[n % 3] = push(get_or(mi, n % 3, []), b); ");
            }
            out.push_str(
                "match get(mi, n % 3) { Option.Some(v) => { if len(v) > 0 { mg[v[0]] = push(get_or(mg, v[0], []), a); hv = hv + 1; } } Option.None => {} }",
            );
        }
        87 => {
            if r.n(2) == 0 {
                out.push_str("mc[a] = get_or(mc, a, 0) + 1; ");
            }
            out.push_str(
                "match get(mc, a) { Option.Some(v) => { mi[v] = push(get_or(mi, v, []), b); hk = hk + 1; } Option.None => {} }",
            );
        }
        88 | 89 => {
            write!(out, "if len(a) % 3 == {} {{ ", r.n(3)).unwrap();
            for _ in 0..1 + r.n(3) {
                stmt(r, depth + 1, keeps, out);
                out.push(' ');
            }
            out.push_str("} else { ");
            for _ in 0..r.n(3) {
                stmt(r, depth + 1, keeps, out);
                out.push(' ');
            }
            out.push('}');
        }
        90 | 91 => {
            out.push_str("match t { Tok.Word(s, ..) => { a = a + s; ");
            for _ in 0..r.n(3) {
                stmt(r, depth + 1, keeps, out);
                out.push(' ');
            }
            out.push_str("} Tok.Pair(b: y, ..) => { ");
            for _ in 0..r.n(3) {
                stmt(r, depth + 1, keeps, out);
                out.push(' ');
            }
            out.push_str("b = b + y.out; } _ => { ");
            for _ in 0..r.n(2) {
                stmt(r, depth + 1, keeps, out);
                out.push(' ');
            }
            out.push_str("} }");
        }
        _ => {
            write!(out, "for i{depth} in 0..{} {{ ", 1 + r.n(3)).unwrap();
            for _ in 0..1 + r.n(4) {
                stmt(r, depth + 1, keeps, out);
                out.push(' ');
            }
            out.push('}');
        }
    }
}

fn program(r: &mut R) -> String {
    let mut s = String::from(HEADER);
    s.push_str("fn main() {\n    let mut a = \"a\";\n    let mut b = \"b\";\n    let mut n = 0;\n    let mut w = zeros(4);\n    let mut kw = zeros(4);\n    let mut o = In(s: \"o\");\n    let mut st = St(out: \"s\", n: 0, inner: In(s: \"i\"), w: zeros(4));\n    let mut ks = St(out: \"\", n: 0, inner: In(s: \"\"), w: zeros(4));\n    let mut t = Tok.End;\n    let mut m = Mode.Off;\n    let mut mk = Mode.Off;\n    let mut l: list[str] = [];\n    let mut ll: list[list[str]] = [[], []];\n    let mut k = 0;\n    let mut mc: map[str, i64] = [:];\n    let mut mg: map[str, list[str]] = [:];\n    let mut km: map[str, list[str]] = [:];\n    let mut ms = MS(m: [:]);\n");
    s.push_str("    let mut mi: map[i64, list[str]] = [:];\n");
    s.push_str("    let mut mask: list[list[str]] = [[], [], [], [], [], [], [], []];\n");
    for k in 0..6 {
        writeln!(s, "    let mut k{k} = \"\";").unwrap();
    }
    s.push_str("    let mut hv = 0;\n    let mut hk = 0;\n");
    let mut keeps = 0;
    for _ in 0..4 + r.n(14) {
        s.push_str("    ");
        stmt(r, 0, &mut keeps, &mut s);
        s.push('\n');
    }
    s.push_str("    print(a, b, n, w, kw, o.s, st.out, st.n, st.inner.s, st.w, ks.out, ks.inner.s, ks.w);\n");
    s.push_str("    print(len(k0), len(k1), len(k2), len(k3), len(k4), len(k5), k0, k5);\n");
    s.push_str("    print(t, m, mk, len(l), len(ll[0]), len(ll[1]), k);\n");
    s.push_str("    print(\"binding keys\", hv, hk);\n");
    s.push_str("    print(mc, mg, km, ms.m, mi, ll[0], ll[1], mask);\n}\n");
    s
}

fn result(src: &str, options: &Options) -> Result<String, String> {
    let Some(module) = efe_ir::lower_source(src) else {
        return Err("does not lower".into());
    };
    let broken = efe_ir::verify(&module);
    assert!(broken.is_empty(), "{broken:#?}\n{src}");
    common::sound(&module, src, options);
    let run = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                let mut out = Vec::new();
                efe_interp::run(&module, &mut out, options).map(|_| out)
            })
            .unwrap()
            .join()
            .unwrap()
    });
    common::not_internal(&run, src);
    match run {
        Ok(out) => Ok(String::from_utf8_lossy(&out).into_owned()),
        Err(efe_interp::Stop::Error(e)) => Err(efe_interp::render(src, "t.efe", &e)),
        Err(other) => Err(format!("{other:?}")),
    }
}

fn env(name: &str) -> Option<u64> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

#[test]
fn random_programs_run_the_same_with_moves_off() {
    let count = env("EFE_MOVEFUZZ").unwrap_or(400);
    let seed = env("EFE_MOVEFUZZ_SEED").unwrap_or(0x9E37_79B9_7F4A_7C15);
    let mut r = R(seed);
    let off = Options {
        moves: false,
        ..Options::default()
    };
    let (mut ok, mut errs, mut nolower) = (0, 0, 0);
    // Programs that write at a loop variable's key (decision 244), so a
    // run shows it reached that path.
    let mut loop_keys = 0;
    // Programs in which a write at a match binding's item, and at the
    // binding itself, ran at least once (decision 252).
    let (mut item_keys, mut binding_keys) = (0, 0);
    for i in 0..count {
        let src = program(&mut r);
        if src.contains("for y in l { mg[y]") || src.contains("for q in keys(mg)") {
            loop_keys += 1;
        }
        let on = result(&src, &Options::default());
        if on == Err("does not lower".into()) {
            nolower += 1;
            continue;
        }
        let without = result(&src, &off);
        assert_eq!(
            on, without,
            "program {i} (seed {seed}) differs with moves off:\n{src}"
        );
        if let Ok(out) = &on {
            let ran = out
                .lines()
                .find_map(|l| l.strip_prefix("binding keys "))
                .expect("every program prints its counts");
            let (items, bindings) = ran.split_once(' ').expect("two counts");
            item_keys += u64::from(items != "0");
            binding_keys += u64::from(bindings != "0");
            ok += 1;
        } else {
            errs += 1;
        }
    }
    eprintln!(
        "{count} programs (seed {seed}): {ok} same output, {errs} same error, {nolower} did not lower, 0 different; {loop_keys} write at a loop variable's key; a write ran at a match binding's item in {item_keys}, at the binding itself in {binding_keys}"
    );
    assert_eq!(nolower, 0, "every generated program lowers");
    assert!(ok > count * 9 / 10, "only {ok} ran to the end");
}
