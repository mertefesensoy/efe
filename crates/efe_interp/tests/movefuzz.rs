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
//! All tests also keep a copy of a whole variable in an immutable `let`
//! and put it back later: after a part was read and written, in one branch
//! only, in a loop, or never. Before, each copy that went back had been in a
//! `let mut`, which is a variable of its own, so the tests couldn't find F19:
//! a part that moved out before the copy was made came back as `<moved>`.
//!
//! A fourth test has packed lists (`list[u8]`, decision 223) as those parts, and
//! lists of untyped numbers that become packed ones. `EFE_MOVEFUZZ_COUNTS` prints how
//! many of its programs ran each change of each kind of place, and
//! `EFE_MOVEFUZZ_DIGEST` names a file that gets a hash of what each prints, to
//! compare two builds.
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

/// The immutable copies of whole variables that a program can still name, so
/// that one can go back where the program is then, in a block inside the
/// copy's too.
#[derive(Default)]
struct Copies {
    /// How many names there are so far: each is used once in a program.
    names: u32,
    /// Each copy in scope: its number and the variable it is of.
    live: Vec<(u32, &'static str)>,
}

impl Copies {
    fn name(&mut self) -> u32 {
        self.names += 1;
        self.names
    }

    /// `let c = root;`
    fn keep(&mut self, root: &'static str, out: &mut String) -> u32 {
        let c = self.name();
        write!(out, "let c{c} = {root}; ").unwrap();
        self.live.push((c, root));
        c
    }

    /// `root = c;` for a copy in scope, if there is one; `pb` counts the times
    /// it ran.
    fn put_back(&self, r: &mut R, out: &mut String) -> bool {
        if self.live.is_empty() {
            return false;
        }
        let (c, root) = self.live[usize::try_from(r.n(self.live.len() as u64)).expect("small")];
        write!(out, "{root} = c{c}; pb = pb + 1; ").unwrap();
        true
    }

    /// Reads a part (`read`), keeps a copy of `root`, writes the part
    /// (`write`), and puts the copy back always, in one branch, in one pass of a
    /// loop, or not at all.
    fn around(&mut self, r: &mut R, root: &'static str, read: &str, write: &str, out: &mut String) {
        let q = self.name();
        // The read before the copy, or after it.
        let first = r.n(4) > 0;
        if first {
            write!(out, "let r{q} = {read}; ").unwrap();
        }
        let c = self.keep(root, out);
        if !first {
            write!(out, "let r{q} = {read}; ").unwrap();
        }
        let write = write.replace("READ", &format!("r{q}"));
        let back = format!("{root} = c{c}; pb = pb + 1;");
        match r.n(8) {
            0..=2 => write!(out, "{write} {back}"),
            3 => write!(out, "{write} if pb % 2 == {} {{ {back} }}", r.n(2)),
            4 => write!(
                out,
                "{write} if pb % 2 == {} {{ {root} = {root}; }} else {{ {back} }}",
                r.n(2)
            ),
            5 => write!(
                out,
                "for x{q} in 0..3 {{ {write} if x{q} == {} {{ {back} }} }}",
                r.n(3)
            ),
            6 => write!(
                out,
                "{write} match pb % 3 {{ 0 | 1 => {{ {back} }} _ => {{}} }}"
            ),
            _ => write!(out, "{write}"),
        }
        .unwrap();
    }
}

const HEADER: &str = "let BUCKETS = 2;
let TYPED_BUCKETS: i64 = 2;
struct In { s: str; }
struct MS { m: map[str, list[str]]; }
struct St { out: str; n: i64; inner: In; w: tensor[f32; 4]; }
struct En { t: Tok; o: Option[str]; i: In; }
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

/// The parts of the variables in [`program`], each with its variable, how it is
/// read, and writes to it that may use what was read (`READ`).
const PARTS: [(&str, &str, [&str; 3]); 14] = [
    (
        "st",
        "st.out",
        [
            "st.out = READ + \"x\";",
            "st.out = emit(st.out, a);",
            "st.out = b;",
        ],
    ),
    (
        "st",
        "st.inner.s",
        [
            "st.inner.s = READ + \"x\";",
            "st.inner = o;",
            "st.inner.s = a;",
        ],
    ),
    (
        "st",
        "st.inner",
        [
            "st.inner = grow(READ, \"g\");",
            "st.inner.s = b;",
            "st.inner = o;",
        ],
    ),
    (
        "st",
        "st.w",
        ["st.w = bump(READ);", "st.w[1] = 5.0;", "st.w = w;"],
    ),
    (
        "o",
        "o.s",
        ["o.s = READ + \"x\";", "o.s = a;", "o = grow(o, b);"],
    ),
    (
        "en",
        "en.t",
        [
            "en.t = Tok.Word(s: label(READ), n: n);",
            "en.t = t;",
            "en.t = Tok.End;",
        ],
    ),
    (
        "en",
        "en.o",
        [
            "en.o = Option.Some(v: getg(READ, a) + \"x\");",
            "en.o = Option.None;",
            "en.o = wrapg(b);",
        ],
    ),
    (
        "en",
        "en.i.s",
        ["en.i.s = READ + \"x\";", "en.i = o;", "en.i.s = b;"],
    ),
    (
        "ll",
        "ll[0]",
        [
            "ll[0] = push(READ, a);",
            "ll[0] = [];",
            "ll[k] = push(ll[k], b);",
        ],
    ),
    (
        "ll",
        "ll[k]",
        [
            "ll[k] = push(READ, a);",
            "ll[1 - k] = l;",
            "ll[k] = push(ll[k], b);",
        ],
    ),
    (
        "mask",
        "mask[n & 7]",
        [
            "mask[n & 7] = push(READ, a);",
            "mask[n & 7] = l;",
            "mask[1] = push(mask[1], b);",
        ],
    ),
    (
        "mg",
        "get_or(mg, b, [])",
        [
            "mg[b] = push(READ, a);",
            "mg[b] = l;",
            "mg[a] = push(get_or(mg, a, []), b);",
        ],
    ),
    (
        "ms",
        "get_or(ms.m, \"g\", [])",
        [
            "ms.m[\"g\"] = push(READ, a);",
            "ms.m = mg;",
            "ms.m[\"g\"] = l;",
        ],
    ),
    (
        "ms",
        "ms.m",
        [
            "ms.m[a] = push(get_or(READ, a, []), b);",
            "ms.m = mg;",
            "ms.m = [:];",
        ],
    ),
];

/// The variables of [`program`] with parts, and one that has none that can move
/// out: a `str`.
const ROOTS: [&str; 9] = ["st", "o", "en", "ll", "mask", "mg", "ms", "w", "a"];

fn stmt(r: &mut R, depth: u32, keeps: &mut u32, copies: &mut Copies, out: &mut String) {
    let choices = if depth < 2 { 100 } else { 94 };
    let scope = copies.live.len();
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
        // F19: a copy of a whole variable in an immutable `let`, which goes back.
        88..=90 => {
            let (root, read, writes) = PARTS[usize::try_from(r.n(14)).expect("small")];
            let write = writes[usize::try_from(r.n(3)).expect("small")];
            copies.around(r, root, read, write, out);
        }
        91 => {
            copies.keep(ROOTS[usize::try_from(r.n(9)).expect("small")], out);
        }
        92 => {
            if !copies.put_back(r, out) {
                out.push_str("en.t = t; print(en);");
            }
        }
        93 => {
            let (_, read, writes) = PARTS[usize::try_from(r.n(14)).expect("small")];
            let write = writes[usize::try_from(r.n(3)).expect("small")];
            let q = copies.name();
            let write = write.replace("READ", &format!("r{q}"));
            write!(out, "let r{q} = {read}; {write}").unwrap();
        }
        94 | 95 => {
            write!(out, "if len(a) % 3 == {} {{ ", r.n(3)).unwrap();
            for _ in 0..1 + r.n(3) {
                stmt(r, depth + 1, keeps, copies, out);
                out.push(' ');
            }
            copies.live.truncate(scope);
            out.push_str("} else { ");
            for _ in 0..r.n(3) {
                stmt(r, depth + 1, keeps, copies, out);
                out.push(' ');
            }
            copies.live.truncate(scope);
            out.push('}');
        }
        96 | 97 => {
            out.push_str("match t { Tok.Word(s, ..) => { a = a + s; ");
            for _ in 0..r.n(3) {
                stmt(r, depth + 1, keeps, copies, out);
                out.push(' ');
            }
            copies.live.truncate(scope);
            out.push_str("} Tok.Pair(b: y, ..) => { ");
            for _ in 0..r.n(3) {
                stmt(r, depth + 1, keeps, copies, out);
                out.push(' ');
            }
            copies.live.truncate(scope);
            out.push_str("b = b + y.out; } _ => { ");
            for _ in 0..r.n(2) {
                stmt(r, depth + 1, keeps, copies, out);
                out.push(' ');
            }
            copies.live.truncate(scope);
            out.push_str("} }");
        }
        _ => {
            write!(out, "for i{depth} in 0..{} {{ ", 1 + r.n(3)).unwrap();
            for _ in 0..1 + r.n(4) {
                stmt(r, depth + 1, keeps, copies, out);
                out.push(' ');
            }
            copies.live.truncate(scope);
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
    s.push_str(
        "    let mut en = En(t: Tok.End, o: Option.None, i: In(s: \"e\"));\n    let mut pb = 0;\n",
    );
    s.push_str("    let mut hv = 0;\n    let mut hk = 0;\n");
    let mut keeps = 0;
    let mut copies = Copies::default();
    for _ in 0..4 + r.n(14) {
        s.push_str("    ");
        stmt(r, 0, &mut keeps, &mut copies, &mut s);
        s.push('\n');
    }
    s.push_str("    print(a, b, n, w, kw, o.s, st.out, st.n, st.inner.s, st.w, ks.out, ks.inner.s, ks.w);\n");
    s.push_str("    print(len(k0), len(k1), len(k2), len(k3), len(k4), len(k5), k0, k5);\n");
    s.push_str("    print(t, m, mk, len(l), len(ll[0]), len(ll[1]), k);\n");
    s.push_str("    print(\"binding keys\", hv, hk);\n    print(\"put back\", pb);\n");
    s.push_str("    print(en, st);\n");
    s.push_str("    print(mc, mg, km, ms.m, mi, ll[0], ll[1], mask);\n}\n");
    s
}

fn result(src: &str, options: &Options) -> Result<String, String> {
    counted(src, options).map(|(out, _)| out)
}

/// What `src` prints and how many copies it made, or what it printed and its error.
fn counted(src: &str, options: &Options) -> Result<(String, u64), String> {
    let Some(module) = efe_ir::lower_source(src) else {
        return Err("does not lower".into());
    };
    let broken = efe_ir::verify(&module);
    assert!(broken.is_empty(), "{broken:#?}\n{src}");
    common::keep_ir(&module, src);
    common::sound(&module, src, options);
    let run = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                let mut out = Vec::new();
                let run = efe_interp::run(&module, &mut out, options);
                (run, String::from_utf8_lossy(&out).into_owned())
            })
            .unwrap()
            .join()
            .unwrap()
    });
    let (run, out) = run;
    common::not_internal(&run, src);
    match run {
        Ok(stats) => Ok((out, stats.copies)),
        // With what it printed before it stopped.
        Err(efe_interp::Stop::Error(e)) => Err(out + &efe_interp::render(src, "t.efe", &e)),
        Err(other) => Err(format!("{other:?}")),
    }
}

/// True if the program that printed `out` put a kept copy back.
fn copy_went_back(out: &str) -> bool {
    out.lines()
        .find_map(|l| l.strip_prefix("put back "))
        .expect("every program prints its count")
        != "0"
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
    // Programs in which a kept copy went back (F19).
    let mut put_back = 0;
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
            put_back += u64::from(copy_went_back(out));
            ok += 1;
        } else {
            errs += 1;
        }
    }
    eprintln!(
        "{count} programs (seed {seed}): {ok} same output, {errs} same error, {nolower} did not lower, 0 different; {loop_keys} write at a loop variable's key; a write ran at a match binding's item in {item_keys}, at the binding itself in {binding_keys}; a kept copy went back in {put_back}"
    );
    assert!(
        put_back > count / 10,
        "a kept copy went back in only {put_back}"
    );
    assert_eq!(nolower, 0, "every generated program lowers");
    assert!(ok > count * 9 / 10, "only {ok} ran to the end");
}

/// Structs and layers whose fields share a size or a type parameter
/// (decision 292): a field's last read, then writes whose value the checker
/// knows nothing of, which are checked against the fields still there.
const SIZED: &str = "struct In[N] { a: tensor[f32; N]; n: i64; }
struct Out[N] { i: In[N]; w: tensor[f32; N]; l: list[tensor[f32; N]]; k: i64; }
struct Gen[type T] { v: T; l: list[T]; m: map[i64, T]; o: Option[T]; n: i64; }
struct Both[N, type T] { g: Gen[T]; x: tensor[f32; N]; l: list[list[T]]; }
struct Key[type K] where K: key { k: K; l: list[K]; }
layer Lay {
    param w: tensor[f32; _, O]; param b: tensor[f32; O];
    fn back(self, x, c: bool) -> Lay { let mut s = self; let a = s.w; let k = s; s.w = x; if c { s = k; } print(sum(a)); s }
    fn turn(self, x, c: bool) -> Lay { let mut s = self; for i in 0..3 { let a = s.b; let k = s; s.b = x; s.b = a + s.b; if c == (i == 1) { s = k; } } s }
}
fn u(x) -> _ { x }
fn vecs(n: i64) -> list[tensor[f32; _]] { [ones(n)] }
fn out(n: i64) -> Out[_] { Out(i: In(a: ones(n), n: 1), w: ones(n), l: vecs(n), k: 0) }
fn grow[type T](xs: list[T], x: T) -> list[T] { push(xs, x) }
";

fn sized_value(r: &mut R) -> &'static str {
    const VALUES: [&str; 26] = [
        "ones(2)",
        "ones(2)",
        "ones(3)",
        "zeros(2)",
        "vecs(2)",
        "vecs(3)",
        "In(a: ones(2), n: 2)",
        "In(a: ones(3), n: 3)",
        "1",
        "300",
        "7_u8",
        "7_i64",
        "1.5",
        "\"t\"",
        "[1, 2]",
        "[300]",
        "li",
        "lu",
        "ls",
        "[[1], [300]]",
        "Option.Some(v: 5_u8)",
        "Option.Some(v: 300)",
        "Option.None",
        "[1: 2]",
        "[1: 7_u8]",
        "ones(2, 3)",
    ];
    VALUES[usize::try_from(r.n(26)).expect("small")]
}

/// A value for a path of kind `kind`, mostly one that fits.
fn fitting_value(r: &mut R, kind: char) -> &'static str {
    let fits: &[&str] = match kind {
        't' => &["ones(2)", "zeros(2)", "ones(3)"],
        'n' => &["1", "7_i64"],
        'v' => &["1", "7_i64", "300"],
        'm' => &["[1: 2]", "[1: 300]"],
        'o' => &["Option.Some(v: 5)", "Option.None"],
        'l' => &["li", "li", "vecs(2)"],
        _ => return sized_value(r),
    };
    if r.n(8) == 0 {
        return sized_value(r);
    }
    fits[usize::try_from(r.n(fits.len() as u64)).expect("small")]
}

/// A path of a program's variables, which starts with the variable's name, and what
/// kind of value it holds.
const PATHS: [(&str, char); 25] = [
    ("p.i.a", 't'),
    ("p.i", 's'),
    ("p.i.n", 'n'),
    ("p.w", 't'),
    ("p.l", 'l'),
    ("p.l[0]", 't'),
    ("p.k", 'n'),
    ("g.v", 'v'),
    ("g.l", 'l'),
    ("g.l[0]", 'v'),
    ("g.m", 'm'),
    ("g.m[1]", 'v'),
    ("g.o", 'o'),
    ("g.n", 'n'),
    ("b.g.v", 'v'),
    ("b.g.l", 'l'),
    ("b.g", 's'),
    ("b.x", 't'),
    ("b.l", 'l'),
    ("b.l[0]", 'l'),
    ("k.k", 'v'),
    ("k.l", 'l'),
    ("y.w", 't'),
    ("y.b", 't'),
    ("p.i.a[0]", 'n'),
];

/// The variables of a program with sizes.
const SIZED_ROOTS: [&str; 7] = ["p", "g", "b", "k", "y", "c", "h"];

/// The variable that the path `p` starts at.
fn root_of(roots: &[&'static str], p: &str) -> &'static str {
    let name = p.split(['.', '[']).next();
    roots
        .iter()
        .copied()
        .find(|r| Some(*r) == name)
        .expect("a path of a variable")
}

/// A copy of a variable that is kept, or one that goes back.
fn copy_stmt(r: &mut R, roots: &[&'static str], copies: &mut Copies, out: &mut String) {
    if r.n(3) == 0 || !copies.put_back(r, out) {
        let root = roots[usize::try_from(r.n(roots.len() as u64)).expect("small")];
        copies.keep(root, out);
    }
}

fn sized_stmt(r: &mut R, depth: u32, names: &mut u32, copies: &mut Copies, out: &mut String) {
    let path = |r: &mut R| PATHS[usize::try_from(r.n(25)).expect("small")];
    match r.n(if depth < 2 { 18 } else { 15 }) {
        // F19: a copy of a whole variable that goes back.
        11 | 12 => {
            let (p, kind) = path(r);
            let value = if r.n(3) == 0 {
                "READ"
            } else {
                fitting_value(r, kind)
            };
            let write = format!("{p} = u({value});");
            copies.around(r, root_of(&SIZED_ROOTS, p), p, &write, out);
        }
        13 => copy_stmt(r, &SIZED_ROOTS, copies, out),
        // A method that does the same with its `self`.
        14 => write!(
            out,
            "y = y.{}(u({}), {});",
            pick(r, &["back", "turn"]),
            pick(r, &["ones(2, 3)", "zeros(2, 3)", "ones(3)", "zeros(3)"]),
            pick(r, &["true", "false"])
        )
        .unwrap(),
        0..=2 => {
            let (p, _) = path(r);
            write!(out, "let q{names} = {p};").unwrap();
            // Kept until later, or dropped here.
            if r.n(3) == 0 {
                write!(out, " print(q{names});").unwrap();
            }
            *names += 1;
        }
        3..=6 => {
            let (p, kind) = path(r);
            write!(out, "{p} = u({});", fitting_value(r, kind)).unwrap();
        }
        7 => {
            let ((to, a), (from, b)) = (path(r), path(r));
            if a == b {
                write!(out, "{to} = u({from});").unwrap();
            } else {
                write!(out, "print({from});").unwrap();
            }
        }
        8 => {
            let (p, x) = [
                ("p.l", "ones(2)"),
                ("g.l", "g.v"),
                ("b.l", "b.g.l"),
                ("k.l", "k.k"),
            ][usize::try_from(r.n(4)).expect("small")];
            write!(out, "{p} = grow({p}, {x});").unwrap();
        }
        9 => write!(
            out,
            "print({});",
            ["p", "g", "b", "k", "p.i", "b.g"][usize::try_from(r.n(6)).expect("small")]
        )
        .unwrap(),
        10 => out.push_str(
            ["c = p; p = out(2);", "h = g;", "p = c;", "g = h;"]
                [usize::try_from(r.n(4)).expect("small")],
        ),
        15 => {
            out.push_str("if u(true) { ");
            sized_stmts(r, depth + 1, names, copies, out);
            out.push_str(" } else { ");
            sized_stmts(r, depth + 1, names, copies, out);
            out.push_str(" }");
        }
        16 => {
            out.push_str("for j in 0..2 { ");
            sized_stmts(r, depth + 1, names, copies, out);
            out.push_str(" }");
        }
        _ => {
            out.push_str("match g.o { Option.Some(v) => { print(v); ");
            sized_stmts(r, depth + 1, names, copies, out);
            out.push_str(" } Option.None => {} }");
        }
    }
    out.push('\n');
}

fn sized_stmts(r: &mut R, depth: u32, names: &mut u32, copies: &mut Copies, out: &mut String) {
    let scope = copies.live.len();
    for _ in 0..=r.n(3) {
        sized_stmt(r, depth, names, copies, out);
    }
    copies.live.truncate(scope);
}

fn sized_program(r: &mut R) -> String {
    let mut body = String::new();
    let mut names = 0;
    let mut copies = Copies::default();
    for _ in 0..3 + r.n(6) {
        sized_stmt(r, 0, &mut names, &mut copies, &mut body);
    }
    let (v, l) = [
        ("1", "[2]"),
        ("u(300)", "[]"),
        ("u(1)", "u([300])"),
        ("7_u8", "[2]"),
        ("7_i64", "[2]"),
        ("\"a\"", "[\"b\"]"),
    ][usize::try_from(r.n(6)).expect("small")];
    // The parameters' types leave sizes and type arguments open.
    format!(
        "{SIZED}fn go(p0: Out[_], g0: Gen[_], b0: Both[_, _], k0: Key[_], y0: Lay, li: list[i64], lu: list[u8], ls: list[str]) {{\nlet mut p = p0;\nlet mut g = g0;\nlet mut b = b0;\nlet mut k = k0;\nlet mut y = y0;\nlet mut c = p;\nlet mut h = g;\nlet mut pb = 0;\n{body}print(\"put back\", pb);\nprint(y);\n}}\nfn main() {{\ngo(out(2), Gen(v: {v}, l: {l}, m: [1: {v}], o: Option.Some(v: {v}), n: 1), Both(g: Gen(v: {v}, l: {l}, m: [1: {v}], o: Option.None, n: 1), x: ones(2), l: [{l}]), Key(k: 1, l: [2]), Lay(w: ones(2, 3), b: ones(3)), [1, 2], [3, 4], [\"s\"]);\n}}\n"
    )
}

#[test]
fn sized_structs_and_layers_run_the_same_with_moves_off() {
    let count = env("EFE_MOVEFUZZ").unwrap_or(400).max(400);
    let seed = env("EFE_MOVEFUZZ_SEED").unwrap_or(0x9E37_79B9_7F4A_7C15);
    let mut r = R(seed);
    let (mut ran, mut stopped, mut uncompiled, mut put_back) = (0, 0, 0, 0);
    for _ in 0..count {
        let src = sized_program(&mut r);
        if efe_ir::lower_source(&src).is_none() {
            uncompiled += 1;
            if let Ok(dir) = std::env::var("EFE_DUMP") {
                std::fs::write(format!("{dir}/n{uncompiled}.efe"), &src).unwrap();
            }
            continue;
        }
        let moved = result(&src, &Options::default());
        let plain = Options {
            moves: false,
            ..Options::default()
        };
        let still = result(&src, &plain);
        assert_eq!(moved, still, "seed {seed}\n{src}");
        if let Ok(out) = &moved {
            put_back += u64::from(copy_went_back(out));
            ran += 1;
        } else {
            stopped += 1;
        }
    }
    eprintln!(
        "{count} programs with sizes (seed {seed}): {ran} ran, {stopped} stopped, {uncompiled} don't compile; a kept copy went back in {put_back} of those that ran"
    );
    assert!(ran > count / 20 && stopped > count / 20 && put_back > count / 40);
}

/// Untyped numbers inside structs, lists and maps (decision 292). They take the
/// type of the first typed one written beside them, and one that doesn't fit is
/// an error naming its place, whether or not it has moved out by then.
const UNTYPED: &str = "struct G[type T] { v: T; l: list[T]; m: map[i64, T]; o: Option[T]; n: i64; }
struct B[type T] { g: G[T]; v: T; r: list[list[T]]; }
struct W[type T] { t: T; s: T; r: list[T]; }
struct D[type K, type V] where K: key { k: K; v: V; m: map[K, V]; p: Pair[V, K]; }
enum Pair[type X, type Y] { Both(a: X, l: list[Y]), One(a: X) }
enum Chain[type T] { More(v: T, l: list[T], next: Chain[T]), End }
enum Turn[type X, type Y] { Go(a: X, b: Y, next: Turn[Y, X]), Stop(l: list[Y]) }
struct Tree[type T] { v: T; kids: list[Tree[T]]; }
struct N[type X, type Y] { c: Chain[X]; t: Turn[X, Y]; k: Tree[Y]; x: X; y: Y; }
fn u(x) -> _ { x }
fn either(c, x, y) -> _ { if c { x } else { y } }
fn list1(x) -> _ { push([], x) }
fn list2(x, y) -> _ { push(push([], x), y) }
fn map2(x, y) -> _ { let mut m: map[i64, _] = [:]; m[0] = x; m[1] = y; m }
fn chain(n: i64, x, y) -> _ { let mut c = u(Chain.End); for i in 0..n { c = Chain.More(v: either(i == 0, x, u(1)), l: list1(either(i == 1, y, u(2))), next: c); } c }
fn turn(n: i64, x, y) -> _ { let mut t = u(Turn.Stop(l: list1(y))); for i in 0..n { t = Turn.Go(a: u(1), b: either(i == n / 2, x, u(3)), next: t); } t }
fn tree(n: i64, x) -> _ { let mut t = Tree(v: x, kids: u([])); for i in 0..n { t = Tree(v: u(1), kids: list1(t)); } t }
fn dive(c, x) -> _ { match c { Chain.More(v, l, next) => Chain.More(v: v, l: push(l, x), next: dive(next, x)), Chain.End => Chain.More(v: x, l: list1(x), next: c) } }
fn gen(x, y) -> _ { G(v: u(1), l: list2(x, y), m: map2(y, x), o: Option.Some(v: x), n: 1) }
";

const NUMBERS: [&str; 14] = [
    "u(1)",
    "u(3)",
    "u(3)",
    "u(300)",
    "u(300)",
    "u(-1)",
    "u(-1)",
    "u(200)",
    "u(70000)",
    "u(5000000000)",
    "u(2.5)",
    "u(100000.5)",
    "u(1.0e300)",
    "(u(7) / u(2))",
];

const TYPED: [&str; 10] = [
    "1_u8",
    "1_u8",
    "2_i8",
    "1_i16",
    "3_i64",
    "1_u64",
    "1.0_f16",
    "1.0_f32",
    "2.0_f8e4m3",
    "\"t\"",
];

fn pick(r: &mut R, from: &[&'static str]) -> &'static str {
    from[usize::try_from(r.n(from.len() as u64)).expect("small")]
}

/// A number, one in `typed` with a type.
fn number(r: &mut R, typed: u64) -> &'static str {
    if r.n(typed) == 0 {
        pick(r, &TYPED)
    } else {
        pick(r, &NUMBERS)
    }
}

/// The places of a program, and what kind of value each holds.
const PLACES: [(&str, char); 43] = [
    ("g.v", 'v'),
    ("g.l", 'l'),
    ("g.l", 'l'),
    ("g.l[0]", 'v'),
    ("g.l[k]", 'v'),
    ("g.m", 'm'),
    ("g.m[0]", 'v'),
    ("g.m[k]", 'v'),
    ("g.o", 'o'),
    ("b.g", 'g'),
    ("b.g.v", 'v'),
    ("b.g.l", 'l'),
    ("b.g.l[1]", 'v'),
    ("b.g.m", 'm'),
    ("b.v", 'v'),
    ("b.r", 'r'),
    ("b.r[0]", 'l'),
    ("b.r[k]", 'l'),
    ("l", 'l'),
    ("l[0]", 'v'),
    ("l[k]", 'v'),
    ("m", 'm'),
    ("m[1]", 'v'),
    ("r", 'r'),
    ("r[0]", 'l'),
    ("r[k]", 'l'),
    ("w.t", 't'),
    ("w.s", 't'),
    ("w.r", 'x'),
    ("w.r[0]", 't'),
    ("d.k", 'v'),
    ("d.v", 'v'),
    ("d.m", 'm'),
    ("d.p", 'p'),
    ("n.c", 'c'),
    ("n.c", 'c'),
    ("n.t", 'n'),
    ("n.t", 'n'),
    ("n.k", 'k'),
    ("n.k.v", 'v'),
    ("n.k.kids", 'K'),
    ("n.x", 'v'),
    ("n.y", 'v'),
];

/// A value of `kind`, now and then one with a type.
fn value_of(r: &mut R, kind: char, typed: u64) -> String {
    let (x, y) = (number(r, typed), number(r, typed.saturating_mul(3)));
    match kind {
        'v' => x.to_owned(),
        'l' => format!("list2({y}, {x})"),
        'm' => format!("map2({y}, {x})"),
        'o' if r.n(3) == 0 => "Option.None".to_owned(),
        'o' => format!("Option.Some(v: {x})"),
        'g' => format!("gen({x}, {y})"),
        'r' => format!("list2(list1({x}), list2({y}, {x}))"),
        't' => format!("expand({x}, 2)"),
        'x' => format!("list1(expand({x}, 2))"),
        'c' => format!("chain({}, {x}, {y})", pick(r, &["0", "2", "80"])),
        'n' => format!("turn({}, {x}, {y})", pick(r, &["0", "1", "2", "5"])),
        'k' => format!("tree({}, {x})", pick(r, &["0", "2", "80"])),
        'K' => format!("list2(tree(1, {x}), tree(0, {y}))"),
        _ if r.n(2) == 0 => format!("Pair.One(a: {x})"),
        _ => format!("Pair.Both(a: {x}, l: list1({y}))"),
    }
}

/// A change in place to `name`, which holds a `kind`.
fn change(r: &mut R, name: &str, kind: char, typed: u64) -> String {
    let x = number(r, typed);
    match (kind, r.n(6)) {
        ('l', 0) => format!("{name}[0] = {x};"),
        ('l', 1) => format!("{name} = insert({name}, 0, {x});"),
        ('l', 2) => format!("if len({name}) > 2 {{ {name} = remove({name}, 0); }}"),
        ('l', 3) => format!("if len({name}) > 2 {{ {name} = pop({name}); }}"),
        ('l', 4) => format!("{name} = concat({name}, list1({x}));"),
        ('l', _) => format!("{name} = push({name}, {x});"),
        ('m', 0) => format!("if len({name}) > 2 {{ {name} = remove({name}, len({name}) - 1); }}"),
        ('m', 1..=3) => format!("{name}[len({name})] = {x};"),
        ('m', _) => format!("{name}[0] = {x};"),
        ('r', 0..=2) => format!("{name}[0] = push({name}[0], {x});"),
        ('r', _) => format!("{name} = push({name}, list1({x}));"),
        ('t', _) => format!("{name}[1] = {x};"),
        ('c', 0..=2) => format!("{name} = Chain.More(v: {x}, l: list1(u(1)), next: {name});"),
        ('c', _) => format!("{name} = dive({name}, {x});"),
        ('n', 0..=2) => format!(
            "{name} = match {name} {{ Turn.Go(next, ..) => next, Turn.Stop(l) => Turn.Stop(l: push(l, {x})) }};"
        ),
        ('k', 0..=2) => format!("{name}.kids = push({name}.kids, tree(1, {x}));"),
        ('k', _) => format!("{name}.v = {x};"),
        ('K', _) => format!("{name} = push({name}, tree(2, {x}));"),
        _ => String::new(),
    }
}

/// A loop that takes one place out, changes it and puts it back in every pass,
/// beside a write that has a type in the last one.
fn same_loop(r: &mut R, q: u32, typed: u64, out: &mut String) {
    let (p, kind, beside) = [
        ("g.l", 'l', "g.v"),
        ("g.l", 'l', "g.v"),
        ("g.m", 'm', "g.v"),
        ("g.m", 'm', "g.v"),
        ("b.r", 'r', "b.v"),
        ("b.g.l", 'l', "b.g.v"),
        ("b.r[k]", 'l', "b.v"),
        ("d.m", 'm', "d.v"),
        ("r[1]", 'l', "r[0][0]"),
        ("n.c", 'c', "n.x"),
        ("n.t", 'n', "n.x"),
        ("n.t", 'n', "n.y"),
        ("n.k", 'k', "n.y"),
    ][usize::try_from(r.n(13)).expect("small")];
    let passes = 2 + r.n(3);
    write!(out, "for i{q} in 0..{passes} {{ let mut q{q} = {p}; ").unwrap();
    let mut changes = String::new();
    for _ in 0..1 + r.n(3) {
        changes.push_str(&change(r, &format!("q{q}"), kind, typed * 4));
        changes.push(' ');
    }
    let first = pick(r, &["u(1)", "u(3)", "u(300)"]);
    let last = pick(r, &TYPED[..8]);
    let write = format!(
        "{beside} = either(i{q} == {}, {last}, {first}); ",
        passes - 1
    );
    if r.n(3) == 0 {
        out.push_str(&write);
        out.push_str(&changes);
    } else {
        out.push_str(&changes);
        out.push_str(&write);
    }
    write!(out, "{p} = q{q}; }}").unwrap();
}

/// Two writes with types beside one place that moved out: the second meets the
/// type that the first gave what the place held.
fn two_writes(r: &mut R, q: u32, out: &mut String) {
    let (p, beside) = [
        ("g.l", "g.v"),
        ("g.m", "g.v"),
        ("g.v", "g.l[0]"),
        ("b.r", "b.v"),
        ("b.g", "b.v"),
        ("d.m", "d.v"),
        ("l[1]", "l[0]"),
        ("m[1]", "m[0]"),
        ("n.c", "n.x"),
        ("n.t", "n.x"),
        ("n.t", "n.y"),
        ("n.k", "n.y"),
    ][usize::try_from(r.n(12)).expect("small")];
    let (first, second) = (pick(r, &TYPED[..8]), pick(r, &TYPED[..8]));
    write!(
        out,
        "let q{q} = {p}; {beside} = {first}; {beside} = {second}; print(q{q});"
    )
    .unwrap();
}

/// A loop over the items of a list or map, by the loop's own key and others.
fn key_loop(r: &mut R, q: u32, out: &mut String) {
    let (p, kind) = [
        ("r", 'l'),
        ("l", 'v'),
        ("m", 'v'),
        ("b.r", 'l'),
        ("g.l", 'v'),
        ("g.m", 'v'),
    ][usize::try_from(r.n(6)).expect("small")];
    let i = format!("i{q}");
    let next = format!("(i{q} + 1) % 2");
    let keys = [i.as_str(), i.as_str(), "0", "1", "k", next.as_str()];
    write!(out, "for i{q} in 0..2 {{ ").unwrap();
    // An item read, another written and taken out, and one put back.
    if r.n(2) == 0 {
        let [a, b, c] = [(); 3].map(|()| keys[usize::try_from(r.n(6)).expect("small")]);
        let (x, y) = (value_of(r, kind, 9_999), value_of(r, kind, 9_999));
        write!(
            out,
            "print({p}[{a}]); {p}[{b}] = {x}; let a{q} = {p}[{b}]; print(a{q}); {p}[{c}] = {y}; }}"
        )
        .unwrap();
        return;
    }
    for j in 0..2 + r.n(4) {
        let key = keys[usize::try_from(r.n(6)).expect("small")];
        match r.n(6) {
            0 => write!(out, "print({p}[{key}]); "),
            1 | 2 => write!(out, "let a{q}x{j} = {p}[{key}]; print(a{q}x{j}); "),
            3 if kind == 'l' => write!(out, "{p}[{key}] = push({p}[{key}], {}); ", number(r, 90)),
            _ => write!(out, "{p}[{key}] = {}; ", value_of(r, kind, 90)),
        }
        .unwrap();
    }
    out.push('}');
}

/// The variables of a program with untyped numbers.
const UNTYPED_ROOTS: [&str; 8] = ["g", "b", "l", "m", "r", "w", "d", "n"];

fn untyped_stmts(
    r: &mut R,
    depth: u32,
    names: &mut u32,
    copies: &mut Copies,
    typed: u64,
    out: &mut String,
) {
    let scope = copies.live.len();
    for _ in 0..=r.n(3) {
        let (p, kind) = PLACES[usize::try_from(r.n(43)).expect("small")];
        let q = *names;
        match r.n(if depth < 2 { 29 } else { 12 }) {
            // F19: a copy of a whole variable that goes back.
            25..=27 => {
                let value = value_of(r, kind, typed);
                let write = if r.n(2) == 0 {
                    format!("{p} = {value};")
                } else {
                    let c = change(r, p, kind, typed);
                    format!("{c} {p} = READ;")
                };
                copies.around(r, root_of(&UNTYPED_ROOTS, p), p, &write, out);
            }
            28 => copy_stmt(r, &UNTYPED_ROOTS, copies, out),
            16..=18 => {
                *names += 1;
                same_loop(r, q, typed, out);
            }
            19..=21 => {
                *names += 1;
                key_loop(r, q, out);
            }
            22..=24 => {
                *names += 1;
                two_writes(r, q, out);
            }
            // Out, and perhaps changed there; read later, or not at all.
            0..=2 => {
                *names += 1;
                write!(out, "let mut q{q} = {p}; ").unwrap();
                if r.n(3) > 0 {
                    out.push_str(&change(r, &format!("q{q}"), kind, typed));
                }
                if r.n(3) > 0 {
                    write!(out, " print(q{q});").unwrap();
                }
            }
            // Out, changed, another place written, and back.
            3..=5 => {
                *names += 1;
                let (other, k) = PLACES[usize::try_from(r.n(43)).expect("small")];
                let v = value_of(r, k, 3);
                let c = change(r, &format!("q{q}"), kind, typed);
                if r.n(2) == 0 {
                    write!(out, "let mut q{q} = {p}; {c} {other} = {v}; {p} = q{q};").unwrap();
                } else {
                    write!(out, "let mut q{q} = {p}; {other} = {v}; {c} {p} = q{q};").unwrap();
                }
            }
            6..=8 => {
                let v = value_of(r, kind, 4);
                write!(out, "{p} = {v};").unwrap();
            }
            9 => write!(out, "print({p});").unwrap(),
            10 => out.push_str(&change(r, p, kind, typed)),
            11 => write!(
                out,
                "print({});",
                pick(r, &["g", "b", "l", "m", "r", "w", "d", "n"])
            )
            .unwrap(),
            12 | 13 => {
                out.push_str("if u(k == 0) { ");
                untyped_stmts(r, depth + 1, names, copies, typed, out);
                out.push_str(" } else { ");
                untyped_stmts(r, depth + 1, names, copies, typed, out);
                out.push_str(" }");
            }
            14 => {
                write!(out, "for i{q} in 0..2 {{ ").unwrap();
                *names += 1;
                untyped_stmts(r, depth + 1, names, copies, typed, out);
                write!(out, " k = i{q}; }}").unwrap();
            }
            _ => {
                out.push_str("match g.o { Option.Some(v) => { print(v); ");
                untyped_stmts(r, depth + 1, names, copies, typed, out);
                out.push_str(" } Option.None => {} }");
            }
        }
        out.push('\n');
    }
    copies.live.truncate(scope);
}

fn untyped_program(r: &mut R) -> String {
    let (mut body, mut names, mut copies) = (String::new(), 0, Copies::default());
    // How rare a typed number is: a program that meets one early stops early.
    let typed = [4, 12, 40][usize::try_from(r.n(3)).expect("small")];
    for _ in 0..2 + r.n(3) {
        untyped_stmts(r, 0, &mut names, &mut copies, typed, &mut body);
    }
    let mut n = || number(r, 40);
    let (g, b, l, m) = (
        format!("gen({}, {})", n(), n()),
        format!(
            "B(g: gen({}, u(2)), v: {}, r: list2(list1({}), list1({})))",
            n(),
            n(),
            n(),
            n()
        ),
        format!("list2({}, {})", n(), n()),
        format!("map2({}, {})", n(), n()),
    );
    let w = format!(
        "W(t: expand({}, 2), s: expand(u(1), 2), r: list1(expand({}, 2)))",
        n(),
        n()
    );
    let d = format!(
        "D(k: u(1), v: {}, m: map2({}, u(4)), p: Pair.Both(a: {}, l: list1(u(5))))",
        n(),
        n(),
        n()
    );
    let deep = format!(
        "N(c: chain({}, {}, {}), t: turn({}, {}, {}), k: tree({}, {}), x: u(1), y: u(1))",
        pick(r, &["1", "3", "80"]),
        number(r, 40),
        number(r, 40),
        // Not deep: converting one of two parameters that change places at
        // each level takes twice as long for each.
        pick(r, &["1", "2", "5"]),
        number(r, 40),
        number(r, 40),
        pick(r, &["0", "1", "80"]),
        number(r, 40),
    );
    format!(
        "{UNTYPED}fn go(g0: G[_], b0: B[_], l0: list[_], m0: map[i64, _], r0: list[list[_]], w0: W[_], d0: D[_, _], n0: N[_, _]) {{\nlet mut g = g0; let mut b = b0; let mut l = l0; let mut m = m0; let mut r = r0; let mut w = w0; let mut d = d0; let mut n = n0; let mut k = 0; let mut pb = 0;\n{body}print(\"put back\", pb);\n}}\nfn main() {{\ngo({g}, {b}, {l}, {m}, list2({l}, list1(u(9))), {w}, {d}, {deep});\n}}\n"
    )
}

#[test]
fn untyped_numbers_run_the_same_with_moves_off() {
    let count = env("EFE_MOVEFUZZ").unwrap_or(400).max(400);
    let seed = env("EFE_MOVEFUZZ_SEED").unwrap_or(0x9E37_79B9_7F4A_7C15);
    let mut r = R(seed);
    let plain = Options {
        moves: false,
        ..Options::default()
    };
    let (mut ran, mut stopped, mut misfit, mut uncompiled) = (0, 0, 0, 0);
    let mut put_back = 0;
    for _ in 0..count {
        let src = untyped_program(&mut r);
        if efe_ir::lower_source(&src).is_none() {
            uncompiled += 1;
            if let Ok(dir) = std::env::var("EFE_DUMP") {
                std::fs::write(format!("{dir}/n{uncompiled}.efe"), &src).unwrap();
            }
            continue;
        }
        let moved = result(&src, &Options::default());
        let still = result(&src, &plain);
        assert_eq!(moved, still, "seed {seed}\n{src}");
        match moved {
            Ok(out) => {
                put_back += u64::from(copy_went_back(&out));
                ran += 1;
            }
            Err(e) => {
                stopped += 1;
                misfit += u64::from(e.contains("holds only") || e.contains("largest finite"));
            }
        }
    }
    eprintln!(
        "{count} programs with untyped numbers (seed {seed}): {ran} ran, {stopped} stopped, {misfit} of them at a number that doesn't fit, {uncompiled} don't compile; a kept copy went back in {put_back} of those that ran"
    );
    assert!(ran > count / 20 && misfit > count / 20 && put_back > count / 40);
}

/// Packed lists (decision 223) as parts of structs, enums, lists and maps.
const PACKED: &str = r#"enum Hold { Bytes(b: list[u8], n: i64), Rows(g: list[list[u8]]), No }
struct In { b: list[u8]; n: i64; }
struct P { b: list[u8]; s: str; i: In; g: list[list[u8]]; m: map[str, list[u8]]; o: Option[list[u8]]; h: Hold; z: list[i64]; }
struct G[type T] { v: T; l: list[T]; g: list[list[T]]; }
fn u(x) -> _ { x }
fn two(a, b) -> _ { push(push([], a), b) }
fn add[type T](xs: list[T], x: T) -> list[T] { push(xs, x) }
fn cap(xs: list[u8]) -> list[u8] { if len(xs) > 24 { xs[..24] } else { xs } }
fn some(n: i64) -> P { let x: list[u8] = [10]; P(b: [1, 2], s: f"s{n}", i: In(b: [3, 200], n: n), g: [[4], [5, 6]], m: ["k": [7], "j": [8, 9]], o: Option.Some(v: x), h: Hold.Bytes(b: [11, 12], n: n), z: [1, 300]) }
fn three() -> list[u8] { [1, 2, 3] }
fn weak(a, b) -> _ { G(v: u(1), l: two(a, b), g: two(two(b, a), two(a, a))) }
"#;

/// The places of a program with packed lists, and what each holds: bytes (`b`), untyped
/// numbers that may become bytes (`w`), `i64`s (`z`), rows (`g`), a struct (`i`), a map
/// (`m`), an `Option` (`o`) or an enum (`h`). The maps always have the keys `"k"` and
/// `"j"`, and rows have two items at least.
const PACKED_PLACES: [(&str, char); 25] = [
    ("p.b", 'b'),
    ("p.b", 'b'),
    ("p.i.b", 'b'),
    ("p.i", 'i'),
    ("p.g", 'g'),
    ("p.g[0]", 'b'),
    ("p.g[n % 2]", 'b'),
    ("p.m", 'm'),
    ("p.m[\"k\"]", 'b'),
    ("p.m[y]", 'b'),
    ("p.o", 'o'),
    ("p.h", 'h'),
    ("p.z", 'z'),
    ("g[1]", 'b'),
    ("g[n % 2]", 'b'),
    ("m[\"j\"]", 'b'),
    ("m[y]", 'b'),
    ("l[0].b", 'b'),
    ("l[n % 2]", 'i'),
    ("b", 'b'),
    ("q.l", 'w'),
    ("q.l", 'w'),
    ("q.g[0]", 'w'),
    ("q.g[n % 2]", 'w'),
    ("w", 'w'),
];

const PACKED_ROOTS: [&str; 7] = ["p", "g", "m", "l", "b", "q", "w"];

/// An item for a list of `kind`.
fn item_of(r: &mut R, kind: char) -> &'static str {
    const BYTES: [&str; 5] = ["7_u8", "255_u8", "u8(n % 256)", "0_u8", "u8(len(b) % 256)"];
    const WEAK: [&str; 4] = ["u(7)", "u(200)", "u(9) / u(2)", "u(255)"];
    match kind {
        'z' => pick(r, &["7", "300", "n"]),
        'w' if r.n(80) == 0 => "u(300)",
        'w' if r.n(3) > 0 => pick(r, &WEAK),
        _ => pick(r, &BYTES),
    }
}

/// `x`, a list of `kind`, changed: the change's name and an expression for it.
fn changed(r: &mut R, x: &str, kind: char) -> (&'static str, String) {
    let v = item_of(r, kind);
    let short = match kind {
        'z' => "p.z[..1]",
        'w' => pick(r, &["two(u(1), u(2))", "u(cap(b))", "w[..1]"]),
        _ => pick(r, &["cap(b)", "cap(p.i.b)", "three()", "cap(g[0])", "[]"]),
    };
    match r.n(13) {
        0 | 1 => ("push", format!("push({x}, {v})")),
        2 => ("push by a function", format!("add({x}, {v})")),
        3 => (
            "pop",
            format!("if len({x}) > 1 {{ pop({x}) }} else {{ {x} }}"),
        ),
        4 => ("insert", format!("insert({x}, len({x}) / 2, {v})")),
        5 => (
            "remove",
            format!("if len({x}) > 1 {{ remove({x}, 0) }} else {{ {x} }}"),
        ),
        6 => ("the end", format!("{x}[len({x}) / 2..]")),
        7 => ("the start", format!("{x}[..(len({x}) + 1) / 2]")),
        8 => ("concat", format!("concat({x}, {short})")),
        9 => ("concat in front", format!("concat({short}, {x})")),
        10 if kind == 'b' => (
            "a tensor and back",
            format!("bytes_to_list(list_to_bytes({x}))"),
        ),
        10 | 11 => (
            "write",
            format!("{{ let mut y = {x}; if len(y) > 0 {{ y[len(y) - 1] = {v}; }} y }}"),
        ),
        _ => (
            "pushes in a loop",
            format!("{{ let mut y = {x}; for j in 0..3 {{ y = push(y, {v}); }} y }}"),
        ),
    }
}

/// `x`, which holds a `kind`, changed: the change's name and an expression for it.
fn other_of(r: &mut R, x: &str, kind: char) -> (&'static str, String) {
    match kind {
        'i' => {
            let (name, e) = changed(r, "c.b", 'b');
            (name, format!("{{ let c = {x}; In(b: {e}, n: c.n + 1) }}"))
        }
        'g' => {
            let (name, e) = changed(r, "c[1]", 'b');
            (name, format!("{{ let mut c = {x}; c[1] = {e}; c }}"))
        }
        'm' => {
            let (name, e) = changed(r, "c[y]", 'b');
            (name, format!("{{ let mut c = {x}; c[y] = {e}; c }}"))
        }
        'o' => {
            let (name, e) = changed(r, "c", 'b');
            (
                name,
                format!(
                    "match {x} {{ Option.Some(v: c) => Option.Some(v: {e}), Option.None => Option.Some(v: b) }}"
                ),
            )
        }
        'h' => {
            let (name, e) = changed(r, "c", 'b');
            (
                name,
                format!(
                    "match {x} {{ Hold.Bytes(b: c, n: k) => Hold.Bytes(b: {e}, n: k), Hold.Rows(g: c) => Hold.Bytes(b: c[0], n: 1), Hold.No => Hold.Rows(g: g) }}"
                ),
            )
        }
        _ => changed(r, x, kind),
    }
}

/// A write to the place `p` that doesn't use what was read from it.
fn fresh(r: &mut R, p: &str, kind: char) -> String {
    let v = item_of(r, kind);
    match kind {
        'b' | 'w' | 'z' if r.n(2) == 0 => format!("if len({p}) > 0 {{ {p}[0] = {v}; }}"),
        // The item written is the one that was read.
        'b' if r.n(2) == 0 => format!("if len({p}) > 0 {{ {p}[0] = {p}[0] / 2; }}"),
        'w' if r.n(2) == 0 => format!("if len({p}) > 0 {{ {p}[0] = u8({p}[0]); }}"),
        'b' => format!("{p} = {};", pick(r, &["[]", "b", "cap(p.b)", "three()"])),
        'w' => format!("{p} = {};", pick(r, &["two(u(1), u(200))", "u(cap(b))"])),
        'z' => format!("{p} = push([], n);"),
        'i' => format!("{p} = {};", pick(r, &["In(b: b, n: n)", "l[0]", "p.i"])),
        'g' => format!("{p} = {};", pick(r, &["g", "[b, []]", "[p.b, p.i.b]"])),
        'm' => format!("{p} = {};", pick(r, &["m", "[\"k\": b, \"j\": []]"])),
        'o' => format!("{p} = {};", pick(r, &["Option.None", "Option.Some(v: b)"])),
        _ => format!(
            "{p} = {};",
            pick(r, &["Hold.No", "Hold.Rows(g: g)", "Hold.Bytes(b: b, n: n)"])
        ),
    }
}

fn packed_stmt(r: &mut R, depth: u32, copies: &mut Copies, out: &mut String) {
    let (p, kind) = PACKED_PLACES[usize::try_from(r.n(25)).expect("small")];
    // What is named here ends with the block.
    let scope = copies.live.len();
    match r.n(if depth < 2 { 22 } else { 18 }) {
        // Read, a copy of the whole variable kept, changed, and the copy put back.
        0..=6 => {
            let (name, write) = if r.n(4) > 0 {
                let (name, e) = other_of(r, "READ", kind);
                (name, format!("{p} = {e};"))
            } else {
                ("fresh", fresh(r, p, kind))
            };
            let write = format!("{write} print(\"@{name} {kind}\");");
            copies.around(r, root_of(&PACKED_ROOTS, p), p, &write, out);
        }
        // Changed in place.
        7..=9 => {
            let (name, e) = other_of(r, p, kind);
            write!(out, "{p} = {e}; print(\"@{name} {kind}\");").unwrap();
        }
        10 => write!(out, "{} print(\"@fresh {kind}\");", fresh(r, p, kind)).unwrap(),
        // Out, changed, another place written, and back.
        11 | 12 => {
            let q = copies.name();
            let (to, of) = PACKED_PLACES[usize::try_from(r.n(25)).expect("small")];
            let beside = fresh(r, to, of);
            let (name, e) = other_of(r, &format!("r{q}"), kind);
            write!(
                out,
                "let r{q} = {p}; {beside} {p} = {e}; print(\"@{name} {kind}\");"
            )
            .unwrap();
        }
        13 => copy_stmt(r, &PACKED_ROOTS, copies, out),
        // As keys, beside reads of the same place.
        14 if kind == 'b' => write!(
            out,
            "k[cap({p})] = {p}; print(has(k, cap({p})), get(k, {p}), k[cap({p})] == {p}); if len(k) > 5 {{ k = [b: b]; }} print(\"@key {kind}\");"
        )
        .unwrap(),
        14 | 15 => write!(out, "print({p}, {p} == {p}); print(\"@print {kind}\");").unwrap(),
        16 => out.push_str(pick(
            r,
            &[
                "kp = p; print(\"@keep p\");",
                "p = kp; print(\"@back p\");",
                "print(p == kp, p);",
                "q.v = 7_u8; print(\"@gain\");",
                "q = weak(u(1), u(200)); w = two(u(3), u(4)); print(\"@weak\");",
                "l = push(l[..2], p.i); g = push(g[..2], b); print(\"@rows\");",
            ],
        )),
        17 => out.push_str("n = n + 1; y = if y == \"k\" { \"j\" } else { \"k\" };"),
        18 | 19 => {
            write!(out, "if n % 2 == {} {{ ", r.n(2)).unwrap();
            packed_stmts(r, depth + 1, copies, out);
            out.push_str(" } else { ");
            packed_stmts(r, depth + 1, copies, out);
            out.push_str(" }");
            copies.live.truncate(scope);
        }
        20 => {
            write!(out, "for i{depth} in 0..{} {{ ", 2 + r.n(2)).unwrap();
            packed_stmts(r, depth + 1, copies, out);
            out.push_str(" }");
        }
        _ => {
            out.push_str("match p.h { Hold.Bytes(b: c, ..) => { p.b = c; ");
            packed_stmts(r, depth + 1, copies, out);
            out.push_str(" } Hold.Rows(g: c) => { g = c; } Hold.No => {} }");
        }
    }
    out.push('\n');
}

fn packed_stmts(r: &mut R, depth: u32, copies: &mut Copies, out: &mut String) {
    let scope = copies.live.len();
    for _ in 0..=r.n(3) {
        packed_stmt(r, depth, copies, out);
    }
    copies.live.truncate(scope);
}

fn packed_program(r: &mut R) -> String {
    let (mut body, mut copies) = (String::new(), Copies::default());
    for _ in 0..4 + r.n(8) {
        packed_stmt(r, 0, &mut copies, &mut body);
    }
    format!(
        "{PACKED}fn go(q0: G[_], w0: list[_]) {{\nlet mut n = 0; let mut pb = 0; let mut y = \"k\";\nlet mut p = some(1); let mut kp = some(2); let mut b: list[u8] = [20, 21, 22];\nlet mut g: list[list[u8]] = [[30], [31, 32]]; let mut m: map[str, list[u8]] = [\"k\": [40], \"j\": [41]];\nlet mut l = [In(b: [50], n: 0), In(b: [51, 52], n: 1)]; let mut k: map[list[u8], list[u8]] = [[1, 2]: [60]];\nlet mut q = q0; let mut w = w0;\n{body}print(\"put back\", pb);\nprint(p, kp);\nprint(b, g, m, l, k);\nprint(q, w);\n}}\nfn main() {{ go(weak(u(1), u(2)), two(u(3), u(4))); }}\n"
    )
}

fn hash_of(x: &impl std::hash::Hash) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut h = DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

#[test]
fn packed_lists_as_parts_run_the_same_with_moves_off() {
    use std::collections::BTreeMap;
    let count = env("EFE_MOVEFUZZ").unwrap_or(400).max(400);
    let seed = env("EFE_MOVEFUZZ_SEED").unwrap_or(0x9E37_79B9_7F4A_7C15);
    let mut r = R(seed);
    let plain = Options {
        moves: false,
        ..Options::default()
    };
    // `saved` counts the programs with fewer copies with moves on: a part did move out.
    let (mut ran, mut stopped, mut put_back, mut saved) = (0, 0, 0, 0);
    // How many programs ran each change of each kind of place.
    let mut changes: BTreeMap<String, u64> = BTreeMap::new();
    let mut digest = String::new();
    for i in 0..count {
        let src = packed_program(&mut r);
        let moved = counted(&src, &Options::default());
        assert!(
            moved != Err("does not lower".into()),
            "program {i} (seed {seed}) doesn't compile:\n{src}"
        );
        let still = counted(&src, &plain);
        let text = |x: &Result<(String, u64), String>| x.clone().map(|(out, _)| out);
        assert_eq!(
            text(&moved),
            text(&still),
            "program {i} (seed {seed})\n{src}"
        );
        writeln!(digest, "{i} {:016x}", hash_of(&text(&moved))).unwrap();
        let (Ok((out, few)), Ok((_, many))) = (moved, still) else {
            stopped += 1;
            continue;
        };
        ran += 1;
        put_back += u64::from(copy_went_back(&out));
        saved += u64::from(few < many);
        let marks: std::collections::BTreeSet<&str> =
            out.lines().filter(|l| l.starts_with('@')).collect();
        for mark in marks {
            *changes.entry(mark.to_owned()).or_default() += 1;
        }
    }
    eprintln!(
        "{count} programs with packed lists (seed {seed}): {ran} ran, {stopped} stopped; a kept copy went back in {put_back} of those that ran, and {saved} copied less with moves"
    );
    if let Some(path) = std::env::var_os("EFE_MOVEFUZZ_DIGEST") {
        std::fs::write(path, digest).expect("write the digest");
    }
    if std::env::var_os("EFE_MOVEFUZZ_COUNTS").is_some() {
        eprintln!("{changes:#?}");
    }
    assert!(ran > count * 8 / 10 && put_back > count / 4 && saved > count / 2);
    for name in [
        "push",
        "push by a function",
        "pop",
        "insert",
        "remove",
        "the end",
        "the start",
        "concat",
        "concat in front",
        "write",
        "pushes in a loop",
        "fresh",
    ] {
        // Places of the other kinds are rarer: a long run shows them.
        for kind in ['b', 'w'] {
            let mark = format!("@{name} {kind}");
            assert!(changes.contains_key(&mark), "`{mark}` never ran");
        }
    }
}
