//! Random programs dense in `list[u8]` (decision 223): lists of bytes, of
//! untyped numbers that gain the type, and of nothing known, in locals, fields,
//! enums, lists and maps, changed, compared, converted and printed. Each runs
//! with moves on and off, which must give the same output or the same error.
//!
//! `EFE_BYTEFUZZ` sets the count (400 by default), `EFE_BYTEFUZZ_SEED` the seed.
//! `EFE_BYTEFUZZ_DIGEST` names a file that gets a line for each program: its
//! number, how it ended and a hash of all it printed. Two builds of the
//! interpreter that agree write the same file. `EFE_BYTEFUZZ_COUNTS=1` prints how
//! many programs ran each kind of statement and met each error.
//!
//! Lookups by floats or tensors are left out: each is an error (decision 305),
//! and `bytelists.rs` has them.

mod common;

use efe_interp::{Options, Stop};
use std::collections::BTreeMap;
use std::fmt::Write;

struct R(u64);
impl R {
    fn n(&mut self, k: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % k as u64) as usize
    }
}

const HEADER: &str = r#"struct H[type T] { v: T; l: list[T]; n: i64; }
struct S { b: list[u8]; g: list[list[u8]]; n: i64; }
enum E[type T] { Has(l: list[T], n: i64), No }
fn u(x) -> _ { x }
fn two(a, b) -> _ { push(push([], a), b) }
fn add[type T](xs: list[T], x: T) -> list[T] { push(xs, x) }
fn grow(xs: list[u8], x: u8) -> list[u8] { push(xs, x) }
fn cap[type T](xs: list[T]) -> list[T] { if len(xs) > 12 { xs[..12] } else { xs } }
"#;

/// The variables, each with its parameter's type and what it starts as.
const VARS: [(&str, &str, &str); 14] = [
    ("a", "list[u8]", "[1, 2, 200]"),
    ("o", "list[_]", "two(1_u8, 2)"),
    ("w", "list[_]", "two(3, 4)"),
    ("x", "_", "two(5, 6)"),
    ("s", "S", "S(b: [1], g: [[], [1]], n: 0)"),
    ("h", "H[_]", "H(v: u(1), l: two(1, 2), n: 1)"),
    ("g", "list[list[u8]]", "[[1], [2, 3]]"),
    ("r", "list[list[_]]", "two(two(1, 2), two(3, 4))"),
    ("m", "map[str, list[u8]]", "[\"k\": [1]]"),
    ("k", "map[list[u8], i64]", "[[1]: 1]"),
    ("e", "E[_]", "E.No"),
    ("t", "tensor[u8; _]", "u8([1, 2, 3])"),
    ("li", "list[i64]", "[1, 2]"),
    ("lt", "list[tensor[f32; 2]]", "[ones(2), ones(2)]"),
];

/// Statements by name. `$b` is a typed byte, `$w` an untyped number that fits
/// one, `$n` either, `$l` a `list[u8]`, `$o` a list of either, `$r` a row, 0 or
/// 1, and `$s` more statements. A name reached the end of its statement when the
/// program printed it.
const STATEMENTS: &[(&str, &str)] = &[
    ("push", "a = cap(push(a, $b));"),
    ("push field", "s.b = cap(push(s.b, $b));"),
    ("push row", "g[$r] = push(g[$r], $b); g[0] = cap(g[0]);"),
    (
        "push field row",
        "s.g[$r] = push(s.g[$r], $b); s.g[1] = cap(s.g[1]);",
    ),
    (
        "push map",
        "m[\"k\"] = cap(push(get_or(m, \"k\", []), $b));",
    ),
    ("push other key", "m[f\"{n}\"] = $l;"),
    ("push unknown", "o = cap(push(o, $n));"),
    ("push weak", "w = cap(push(w, $w));"),
    ("push untyped", "x = cap(push(x, $n));"),
    ("push generic field", "h.l = cap(push(h.l, $w));"),
    (
        "push unknown row",
        "r[$r] = push(r[$r], $w); r[0] = cap(r[0]);",
    ),
    ("grow", "a = cap(grow(a, $b));"),
    ("add", "a = cap(add(a, $b));"),
    ("add untyped", "x = cap(add(u(x), $w));"),
    ("insert", "a = cap(insert(a, len(a) / 2, $b));"),
    ("insert untyped", "x = cap(insert(x, 0, $n));"),
    ("remove", "if len(a) > 1 { a = remove(a, len(a) / 2); }"),
    ("pop", "if len(a) > 0 { a = pop(a); }"),
    ("pop untyped", "if len(x) > 1 { x = pop(x); }"),
    ("slice", "a = a[len(a) / 2..];"),
    ("slice untyped", "x = x[..(len(x) + 1) / 2];"),
    ("concat", "a = cap(concat($l, $l));"),
    ("concat unknown", "o = cap(concat($o, $o));"),
    ("reverse", "a = reverse($l);"),
    ("write", "if len(a) > 0 { a[len(a) - 1] = $b; }"),
    ("write item", "if len(a) > 1 { a[0] = a[1]; }"),
    ("write row item", "if len(g[1]) > 0 { g[1][0] = $b; }"),
    ("write untyped", "if len(x) > 0 { x[0] = $n; }"),
    ("write unknown", "if len(o) > 0 { o[len(o) - 1] = $w; }"),
    ("reset weak", "w = two($w, $w);"),
    ("reset untyped", "x = two($w, $w);"),
    ("reset empty", "x = u([]); x = push(x, $n);"),
    (
        "gain by item",
        "let mut z = two($w, $w); z[0] = $b; z = push(z, $w); print(z, !z[1]);",
    ),
    (
        "gain by own item",
        "let mut z = two($w, $w); z[1] = u8(z[1]); print(z); z = push(z, $w); print(!z[0], !z[2]);",
    ),
    (
        "gain by push",
        "let mut z = push(two($w, $w), $b); print(z, !z[0]);",
    ),
    (
        "gain by concat",
        "let mut z = concat(two($w, $w), $l); print(z, !z[1]);",
    ),
    (
        "gain in a field",
        "let mut z = u(H(v: u(2), l: two($w, $w), n: n)); z.l = push(z.l, $b); print(z, !z.l[0]);",
    ),
    (
        "gain in a row",
        "let mut z = u(two(two($w, $w), two($w, $w))); z[0] = push(z[0], $b); print(z);",
    ),
    ("gain at a type", "let z = two($w, $w); a = z; print(z, a);"),
    ("own item", "if len(a) > 0 { a[0] = a[0] / 2; }"),
    (
        "own row item",
        "if len(g[1]) > 0 { g[1][0] = g[1][0] / 2; }",
    ),
    (
        "gain, item out",
        "w = two($w, $w); w[0] = u8(w[0]); print(w, !w[1]); w = push(w, $w);",
    ),
    (
        "gain, last item out",
        "let mut z: list[_] = two($w, $w); z[1] = u8(z[1]); z = push(z, $w); print(z, !z[0], !z[2]);",
    ),
    (
        "gain in a field, item out",
        "h = H(v: u(1), l: two($w, $w), n: n); h.l[0] = u8(h.l[0]); h.l = push(h.l, $w); print(h, !h.l[1]);",
    ),
    (
        "gain in a row, item out",
        "r = two(two($w, $w), two($w, $w)); r[1][0] = u8(r[1][0]); r[1] = push(r[1], $w); print(r, !r[0][1], !r[1][1]);",
    ),
    (
        "write generic field",
        "h.v = 7_u8; h.l = push(h.l, $w); print(h); h.l = two($w, $w);",
    ),
    ("rows", "g = push(g[..2], $l); g[0] = $l;"),
    ("rows unknown", "r = push(r[..2], $o); r[1] = $o;"),
    (
        "row out",
        "let z = g[0]; g[1] = cap(concat(z, g[1])); g[0] = z;",
    ),
    (
        "take row",
        "let mut z = g[0]; z = push(z, $b); g[0] = cap(z);",
    ),
    ("write key", "k[$l] = n;"),
    ("write weak key", "k[two($w, $w)] = n;"),
    (
        "look up",
        "print(has(k, $l), get(k, $l), get_or(u(k), $o, -1), has(u(k), $o));",
    ),
    // Untyped numbers find the key of bytes that they made, and that key finds them.
    (
        "look up a weak key",
        "let z = two($w, $w); k[z] = n; print(has(u(k), z), get(u(k), z)); let q: list[u8] = z; print(has(u([z: 1]), q));",
    ),
    (
        "keys and values",
        "for y in keys(k) { a = cap(concat(a, y)); } for y in values(m) { a = y; }",
    ),
    (
        "keys of bytes",
        "let mut z: map[u8, u8] = [:]; for y in a { z[y] = $b; } print(keys(z), values(z), z); a = keys(z);",
    ),
    ("few keys", "if len(k) > 6 { k = k0; }"),
    ("same", "print($l == $l, $l != $l);"),
    ("same untyped", "print(u($l) == $o, $o == u($l));"),
    (
        "same rows",
        "print(g == g[..], u(g) == u(two(two($w, $w), two($w, $w))), two(a, a) == g);",
    ),
    (
        "same enums",
        "print(u(E.Has(l: $l, n: 1)) == u(E.Has(l: $o, n: 1)));",
    ),
    (
        "search",
        "print(contains($l, $b), index_of($l, $b), contains(u($o), $w));",
    ),
    ("enum", "e = E.Has(l: $o, n: n);"),
    (
        "match",
        "match e { E.Has(l, ..) => { x = push(l, $w); } E.No => { e = E.Has(l: u(a), n: 0); } }",
    ),
    ("to tensor", "t = list_to_bytes($l);"),
    ("to tensor untyped", "t = list_to_bytes($o);"),
    ("to list", "a = cap(bytes_to_list(t));"),
    (
        "to text",
        "let z = $l; print(f\"{from_utf8_lossy(list_to_bytes(z))}|\");",
    ),
    (
        "from text",
        "a = bytes_to_list(bytes(\"h\u{e9}y\")); print(from_utf8(list_to_bytes(a)));",
    ),
    (
        "there and back",
        "print(bytes_to_list(list_to_bytes($l)) == a, a == bytes_to_list(list_to_bytes(a)));",
    ),
    (
        "read tensor",
        "a = []; for i in 0..len(t) { a = push(a, t[i]); } a = cap(a);",
    ),
    ("for", "for y in a { a = push(a, y); } a = cap(a);"),
    ("for untyped", "for y in x { o = push(o, y); } o = cap(o);"),
    (
        "sum",
        "let mut z = 0; for y in $l { z = z + i64(y); } print(z);",
    ),
    ("print", "print(a, o, w, x, f\"{a} {x}\");"),
    ("share", "let z = a; $s print(z);"),
    (
        "share untyped",
        "let z = x; x = cap(push(x, $n)); $s print(z);",
    ),
    ("share rows", "let z = g; $s print(z, g == z);"),
    ("unknown from typed", "o = $l;"),
    ("untyped from any", "x = $o;"),
    ("typed from any", "a = $o;"),
    ("if", "if n % 2 == 0 { $s } else { $s }"),
    ("loop", "for i in 0..3 { $s }"),
];

/// Statements most of which are errors. A program has at most one.
const RISKS: &[&str] = &[
    "x = push(u(a), 300);",
    "x = push(u(a), 5_i64);",
    "x = push(u(a), 1.5);",
    "x = push(u(a), \"s\");",
    "x = push(u(a), u(ones(2)));",
    "x = u(a); x[0] = u(-1);",
    "x = u(a); x[0] = 5_i64;",
    "x = insert(u(a), 0, 256);",
    "a[len(a)] = 1;",
    "a = insert(a, 99, 1);",
    "print(a[2..1]);",
    "print(a[..99]);",
    "print(last(a[..0]));",
    "let z: list[u8] = [1, 2]; print(u(z) == u(li));",
    "let z: list[u8] = [1, 2]; print(u(li) == u(z));",
    "let z: list[u8] = [1, 2]; print(u(z) == u(lt));",
    "let z: list[u8] = [1, 2]; print(u(lt) == u(z));",
    "print(u(H(v: 1, l: u(a), n: 1)) == u(H(v: 1, l: u(lt), n: 1)));",
    "let z: list[u8] = [1, 2]; print(u(z) == two(1, 300));",
    "let z: list[u8] = [1, 2]; print(two(1.0, 2.0) == u(z));",
    "x = concat(u(a), u(li));",
    "x = concat(two(1, 300), u(a));",
    "x = two(1, 300); x[0] = 7_u8;",
    "x = push(two(1, 300), 7_u8);",
    "w = two(1, 300); w[0] = u8(w[0]);",
    "w = two(300, 1); w[0] = u8(w[0]);",
    "r = two(two(1, 2), two(3, 300)); r[1][0] = u8(r[1][0]);",
    "h = H(v: u(1), l: two(300, 1), n: 1); h.l[1] = u8(h.l[1]);",
    "a = u(li);",
    "a = two(1, 256);",
    "a = u(two(1.0, 2.0));",
    "g[0] = u(li);",
    "r[0] = u(li); r[1] = u(a);",
    "k[two(1, 300)] = 1;",
    "x = u(k); x[u(li)] = 1;",
    "let z: map[list[u8], i64] = [[1, 2]: 1]; print(has(u(z), u(li))); print(has(u(z), u(li[..1])));",
    "let z: map[list[i64], i64] = [li: 1]; print(get(u(z), two(1, 2))); print(get(u(z), u(a)));",
    "h.v = 7_u8; h.l = push(h.l, u(300));",
    "t = list_to_bytes(u(li));",
    "t = list_to_bytes(two(1, 300));",
    "a = bytes_to_list(u(li));",
    "print(from_utf8(list_to_bytes(push(a, 255))));",
    "a[0] = a[0] + 250; print(a[0] + 250);",
    "print(-u(a));",
];

fn expand(r: &mut R, template: &str, depth: u32, out: &mut String) {
    const BYTES: [&str; 8] = [
        "7_u8",
        "200_u8",
        "u8(n % 256)",
        "255_u8",
        "s.g[1][0]",
        "0_u8",
        "u8(len(a))",
        "u8(i64(9))",
    ];
    const WEAK: [&str; 7] = [
        "u(7)",
        "u(200)",
        "u(0)",
        "u(9) / u(2)",
        "(u(1) | u(4))",
        "u(255)",
        "u(3)",
    ];
    const LISTS: [&str; 12] = [
        "a",
        "a",
        "s.b",
        "g[0]",
        "s.g[1]",
        "get_or(m, \"k\", [])",
        "bytes_to_list(t)",
        "a[len(a) / 2..]",
        "push($l, $b)",
        "concat($l, s.b)",
        "reverse(a)",
        "insert($l, 0, $b)",
    ];
    const OTHERS: [&str; 11] = [
        "u(a)",
        "o",
        "w",
        "x",
        "h.l",
        "r[0]",
        "two($w, $w)",
        "two($b, $w)",
        "u($l)",
        "push(two($w, $w), $w)",
        "u([])",
    ];
    let mut rest = template;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        let what = rest.as_bytes()[at + 1];
        rest = &rest[at + 2..];
        // Past a few levels, only what holds no other.
        let small = |all: usize, few: usize| if depth > 3 { few } else { all };
        let pick = match what {
            b'b' => BYTES[r.n(8)],
            b'w' => WEAK[r.n(7)],
            b'n' if r.n(2) == 0 => BYTES[r.n(8)],
            b'n' => WEAK[r.n(7)],
            b'l' => LISTS[r.n(small(12, 8))],
            b'o' => OTHERS[r.n(small(11, 6))],
            b'r' => ["0", "1"][r.n(2)],
            b's' => {
                for _ in 0..=r.n(2) {
                    statement(r, depth + 1, out);
                }
                continue;
            }
            _ => unreachable!("no such placeholder"),
        };
        expand(r, pick, depth + 1, out);
    }
    out.push_str(rest);
}

fn statement(r: &mut R, depth: u32, out: &mut String) {
    let nests = |t: &str| t.contains("$s");
    let (name, text) = loop {
        let pick = STATEMENTS[r.n(STATEMENTS.len())];
        if depth < 3 || !nests(pick.1) {
            break pick;
        }
    };
    // A block of its own, so the names it defines end with it.
    out.push_str("if u(true) { ");
    expand(r, text, depth, out);
    writeln!(out, " print(\"@{name}\"); }}").unwrap();
}

fn program(r: &mut R) -> String {
    let mut s = String::from(HEADER);
    let list = |f: &dyn Fn(&(&str, &str, &str)) -> String| {
        VARS.iter().map(f).collect::<Vec<_>>().join(", ")
    };
    writeln!(s, "fn go({}) {{", list(&|v| format!("{}0: {}", v.0, v.1))).unwrap();
    for (v, ..) in VARS {
        writeln!(s, "let mut {v} = {v}0;").unwrap();
    }
    s.push_str("let mut n = 0;\nfor step in 0..2 {\nn = n + 1;\n");
    let count = 4 + r.n(9);
    let risk = if r.n(4) == 0 { r.n(count) } else { count };
    for i in 0..count {
        if i == risk {
            let text = RISKS[r.n(RISKS.len())];
            writeln!(s, "if step == 1 {{ print(\"@!\"); {text} }}").unwrap();
        }
        statement(r, 0, &mut s);
    }
    writeln!(s, "}}\nprint({});\n}}", list(&|v| v.0.to_owned())).unwrap();
    writeln!(s, "fn main() {{ go({}); }}", list(&|v| v.2.to_owned())).unwrap();
    s
}

/// What `src` prints, then its rendered error if it has one, and whether it
/// ran to the end.
fn result(src: &str, module: &efe_ir::Module, options: &Options) -> (bool, String) {
    common::sound(module, src, options);
    let (run, out) = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                let mut out = Vec::new();
                let run = efe_interp::run(module, &mut out, options);
                (run, out)
            })
            .expect("spawn the interpreter's thread")
            .join()
            .expect("the interpreter's thread finished")
    });
    common::not_internal(&run, src);
    let out = String::from_utf8(out).expect("UTF-8 output");
    match run {
        Ok(_) => (true, out),
        Err(Stop::Error(e)) => (false, out + &efe_interp::render(src, "t.efe", &e)),
        Err(other) => panic!("unexpected stop: {other:?}\n{src}"),
    }
}

/// FNV-1a, so that the file is the same on every platform.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn env(name: &str) -> Option<u64> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

#[test]
fn random_byte_lists_run_the_same_with_moves_off() {
    let count = env("EFE_BYTEFUZZ").unwrap_or(400);
    let seed = env("EFE_BYTEFUZZ_SEED").unwrap_or(0x2545_F491_4F6C_DD1D);
    let mut digest = std::env::var_os("EFE_BYTEFUZZ_DIGEST").map(|path| {
        std::io::BufWriter::new(std::fs::File::create(path).expect("open the digest file"))
    });
    let mut r = R(seed);
    let off = Options {
        moves: false,
        ..Options::default()
    };
    // How many programs got to the end of each statement at least once, and
    // the first line of each error.
    let mut ran: BTreeMap<&str, u64> = STATEMENTS.iter().map(|s| (s.0, 0)).collect();
    let mut errors: BTreeMap<String, u64> = BTreeMap::new();
    let (mut ok, mut unplanned) = (0, 0);
    for i in 0..count {
        let src = program(&mut r);
        let module = efe_ir::lower_source(&src)
            .unwrap_or_else(|| panic!("program {i} (seed {seed}) must check clean:\n{src}"));
        assert!(efe_ir::verify(&module).is_empty(), "{src}");
        let on = result(&src, &module, &Options::default());
        let without = result(&src, &module, &off);
        assert_eq!(
            on, without,
            "program {i} (seed {seed}) differs with moves off:\n{src}"
        );
        let (ended, out) = on;
        for (name, times) in &mut ran {
            *times += u64::from(out.contains(&format!("@{name}\n")));
        }
        if ended {
            ok += 1;
        } else {
            unplanned += u64::from(!out.contains("@!\n"));
            let first = out.lines().find(|l| l.starts_with("runtime error: "));
            *errors
                .entry(first.expect("an error").to_owned())
                .or_default() += 1;
        }
        if let Some(file) = &mut digest {
            use std::io::Write;
            let how = if ended { "ok" } else { "error" };
            writeln!(file, "{i} {how} {:016x}", hash(&out)).expect("write the digest");
        }
    }
    if let Some(mut file) = digest {
        std::io::Write::flush(&mut file).expect("write the digest");
    }
    eprintln!(
        "{count} programs (seed {seed}): {ok} same output, {} same error ({unplanned} before a risky statement), 0 different",
        count - ok
    );
    if std::env::var_os("EFE_BYTEFUZZ_COUNTS").is_some() {
        eprintln!("{ran:#?}\n{errors:#?}");
    }
    assert!(ok * 10 > count * 6, "only {ok} of {count} ran to the end");
    if count >= 400 {
        let never: Vec<_> = ran.iter().filter(|(_, n)| **n == 0).collect();
        assert!(never.is_empty(), "never ran: {never:?}");
    }
}
