//! F19: a copy of a whole variable that is put back later, in this crate's unit tests
//! only.
//!
//! In `let a = p.a; let k = p; p.a = x; p = k;` the variable ends with the parts that `k`
//! has, so `p.a` may not move out at its read. The analysis took the write `p = k` for one
//! that reads nothing, because `k` is the variable's own value. The part was then missing,
//! and `print(p)` showed `<moved>` with status 0.
//!
//! Each program here runs three times: as it is, with moves off, and with the bug brought
//! back ([`crate::moves::FORGET_PUT_BACK`]). The third run shows two things. The program
//! does need the fix, and a part that moved out never gets into any output.

use crate::Options;
use crate::error::Stop;
use crate::moves::FORGET_PUT_BACK;

/// What the programs share. Texts and lists are computed, so that a value in one is held
/// by nothing else.
const HEADER: &str = r#"
struct In { s: str; n: i64; }
struct P { a: str; i: In; l: list[str]; m: map[str, list[str]]; w: tensor[f32; 3]; e: E; o: Option[str]; }
struct Box[type T] { v: T; n: i64; }
enum E { A(s: str), B(p: In), C }
layer L {
    param w: tensor[f32; 3]; param b: tensor[f32; 3];
    fn always(self) -> L { let mut y = self; let a = y.w; let k = y; y.w = a + 1.0; y = k; y }
    fn sometimes(self, c: bool) -> L { let mut y = self; let a = y.w; let k = y; y.w = a + 1.0; if c { y = k; } y }
}
fn t(n: i64) -> str { f"k{n}" }
fn mk() -> P { P(a: t(1), i: In(s: t(2), n: 1), l: [t(3), t(4)], m: ["k": [t(5)]], w: ones(3), e: E.A(s: t(6)), o: Option.Some(v: t(7))) }
fn more(i: In) -> In { In(s: i.s + "x", n: i.n + 1) }
fn u(x) -> _ { x }
"#;

/// Where the part is that was read, and how the copy goes back: a name, the body of
/// `main`, and what it prints.
const COPIES: [(&str, &str, &str); 31] = [
    (
        "a field",
        r#"let mut p = mk(); let a = p.a; let k = p; p.a = a + "x"; p = k; print(p.a, a);"#,
        "k1 k1\n",
    ),
    (
        "a nested field",
        r#"let mut p = mk(); let a = p.i.s; let k = p; p.i.s = a + "x"; p = k; print(p.i, a);"#,
        "In(s: \"k2\", n: 1) k2\n",
    ),
    (
        "a struct in a field",
        r#"let mut p = mk(); let a = p.i; let k = p; p.i = more(a); p = k; print(p.i);"#,
        "In(s: \"k2\", n: 1)\n",
    ),
    (
        "a generic struct's field",
        r#"let mut b = Box(v: [t(1)], n: 1); let a = b.v; let k = b; b.v = push(a, "x"); b = k; print(b);"#,
        "Box(v: [\"k1\"], n: 1)\n",
    ),
    (
        "a list's item",
        r#"let mut l = [t(1), t(2)]; let a = l[0]; let k = l; l[0] = a + "x"; l = k; print(l);"#,
        "[\"k1\", \"k2\"]\n",
    ),
    (
        "a list in a list, by a variable index",
        r#"let i = len(t(1)) - 1; let mut l = [[t(1)], [t(2)]]; let a = l[i]; let k = l; l[i] = push(a, "x"); l = k; print(l);"#,
        "[[\"k1\"], [\"k2\"]]\n",
    ),
    (
        "a field's list item",
        r#"let mut p = mk(); let a = p.l[0]; let k = p; p.l[0] = a + "x"; p = k; print(p.l);"#,
        "[\"k3\", \"k4\"]\n",
    ),
    (
        "a map's item",
        r#"let mut m = ["k": [t(1)]]; let a = m["k"]; let k = m; m["k"] = push(a, "x"); m = k; print(m);"#,
        "[\"k\": [\"k1\"]]\n",
    ),
    (
        "a map's item by get_or",
        r#"let mut m = ["k": [t(1)]]; let a = get_or(m, "k", []); let k = m; m["k"] = push(a, "x"); m = k; print(m);"#,
        "[\"k\": [\"k1\"]]\n",
    ),
    (
        "a field's map item",
        r#"let mut p = mk(); let a = p.m["k"]; let k = p; p.m["k"] = push(a, "x"); p = k; print(p.m);"#,
        "[\"k\": [\"k5\"]]\n",
    ),
    (
        "a tensor field",
        "let mut p = mk(); let a = p.w; let k = p; p.w = a + 1.0; p = k; print(p.w);",
        "[1.0, 1.0, 1.0]\n",
    ),
    (
        "an enum field",
        "let mut p = mk(); let a = p.e; let k = p; p.e = E.C; p = k; print(p.e, a);",
        "E.A(s: \"k6\") E.A(s: \"k6\")\n",
    ),
    (
        "an Option field",
        "let mut p = mk(); let a = p.o; let k = p; p.o = Option.None; p = k; print(p.o, a);",
        "Option.Some(v: \"k7\") Option.Some(v: \"k7\")\n",
    ),
    (
        "a layer's member",
        "let mut y = L(w: ones(3), b: ones(3)); let a = y.w; let k = y; y.w = a + 1.0; y = k; print(y.w);",
        "[1.0, 1.0, 1.0]\n",
    ),
    (
        "a method's self",
        "let y = L(w: ones(3), b: ones(3)); print(y.always().w);",
        "[1.0, 1.0, 1.0]\n",
    ),
    (
        "a method's self, in one branch",
        "let y = L(w: ones(3), b: ones(3)); print(y.sometimes(false).w); print(y.sometimes(true).w);",
        "[2.0, 2.0, 2.0]\n[1.0, 1.0, 1.0]\n",
    ),
    (
        "one branch of an if",
        r#"let mut p = mk(); let a = p.a; let k = p; p.a = a + "x"; if len(a) > 0 { p = k; } print(p.a);"#,
        "k1\n",
    ),
    (
        "the other branch",
        r#"let mut p = mk(); let a = p.a; let k = p; p.a = a + "x"; if len(a) > 9 { print("no"); } else { p = k; } print(p.a);"#,
        "k1\n",
    ),
    (
        "a branch in a branch",
        r#"let mut p = mk(); let a = p.a; let k = p; p.a = a + "x"; if len(a) > 0 { if len(a) > 1 { p = k; } } print(p.a);"#,
        "k1\n",
    ),
    (
        "an arm of a match",
        r#"let mut p = mk(); let a = p.a; let k = p; p.a = a + "x"; match p.o { Option.Some(v) => { p = k; } Option.None => {} } print(p.a);"#,
        "k1\n",
    ),
    (
        "one pass of a for",
        r#"let mut p = mk(); for i in 0..3 { let a = p.a; let k = p; p.a = a + "x"; if i == 1 { p = k; } } print(p.a);"#,
        "k1xx\n",
    ),
    (
        "one pass of a while",
        r#"let mut p = mk(); let mut i = 0; while i < 3 { let a = p.a; let k = p; p.a = a + "x"; if i == 1 { p = k; } i = i + 1; } print(p.a);"#,
        "k1xx\n",
    ),
    (
        "every pass, from a copy made before the loop",
        r#"let mut p = mk(); let a = p.a; let k = p; for i in 0..3 { p.a = "x"; p = k; } print(p.a, a);"#,
        "k1 k1\n",
    ),
    (
        "through a block",
        r#"let mut p = mk(); let a = p.a; let k = p; p.a = a + "x"; p = { let q = k; q }; print(p.a);"#,
        "k1\n",
    ),
    (
        "a let with a type",
        r#"let mut p = mk(); let a = p.a; let k: P = p; p.a = a + "x"; p = k; print(p.a);"#,
        "k1\n",
    ),
    (
        "a read after the copy",
        r#"let mut p = mk(); let k = p; let a = p.a; p.a = a + "x"; p = k; print(p.a);"#,
        "k1\n",
    ),
    (
        "two copies",
        r#"let mut p = mk(); let k = p; p.a = p.a + "x"; let j = p; p.a = p.a + "y"; p = k; print(p.a); p = j; print(p.a);"#,
        "k1\nk1x\n",
    ),
    (
        "an untyped variable",
        r#"let mut p = u(mk()); let a = p.a; let k = p; p.a = a + "x"; p = k; print(p.a);"#,
        "k1\n",
    ),
    (
        "a part put back",
        r#"let mut p = mk(); let a = p.i.s; let k = p.i; p.i.s = a + "x"; p.i = k; print(p.i);"#,
        "In(s: \"k2\", n: 1)\n",
    ),
    (
        "a write inside the value of another write",
        r#"let mut p = mk(); let a = p.a; p.o = { p.a = a + "x"; Option.None }; print(p.a, p.o);"#,
        "k1x Option.None\n",
    ),
    (
        "a write inside the index of another write",
        r#"let mut p = mk(); let a = p.a; p.l[{ p.a = a + "x"; 0 }] = "z"; print(p.a, p.l);"#,
        "k1x [\"z\", \"k4\"]\n",
    ),
];

/// The programs above that were right before the fix, too. In the first five, the part is
/// still held or read by something else, so it never moved out. The last two put nothing
/// back: they hold only as long as lowering reads a variable after the value and the
/// indices of an assignment, which `Analysis::put_back` relies on.
const RIGHT_BEFORE: [&str; 7] = [
    "every pass, from a copy made before the loop",
    "a read after the copy",
    "two copies",
    "an untyped variable",
    "a part put back",
    "a write inside the value of another write",
    "a write inside the index of another write",
];

/// Everything that can show, compare or hand on a value that lacks a part. `p`, `l`, `m`
/// and `key` each hold one in the third run.
const READERS: [(&str, &str); 29] = [
    ("print", "print(p);"),
    ("print with a label", "print(p: p);"),
    ("print of a list", "print(l);"),
    ("print of a map", "print(m);"),
    ("print inside another value", "print([Option.Some(v: p)]);"),
    ("str", "print(str(p));"),
    ("an f-string", "print(f\"{p}\");"),
    ("==", "print(p == In(s: t(1), n: 2));"),
    ("!=", "print(In(s: t(1), n: 2) != p);"),
    ("== of lists", "print(l == [[t(1)]]);"),
    ("== of maps", "print(m == [\"k\": [t(1)]]);"),
    ("for", "for x in l { print(x); }"),
    ("an item", "print(l[0]);"),
    ("last", "print(last(l));"),
    ("pop, then last", "print(last(push(pop(l), last(l))));"),
    ("values", "print(values(m));"),
    ("get", "print(get(m, \"k\"));"),
    ("a key that is there", "print(names[key]);"),
    ("has", "print(has(names, key));"),
    ("get_or", "print(get_or(names, key, 0));"),
    ("a write", "names[key] = 1; print(names);"),
    (
        "a write by get_or",
        "names[key] = get_or(names, In(s: t(1), n: 2), 0) + 1; print(len(names));",
    ),
    (
        "a write to an empty map",
        "let mut none: map[In, i64] = [:]; none[key] = 1; print(len(none));",
    ),
    (
        "a write to an untyped map",
        "let mut some = u(names); some[u(key)] = 1; print(len(some));",
    ),
    (
        "a write by an untyped key",
        "let mut some = u([:]); some[u(key)] = 1; print(len(some));",
    ),
    (
        "a write by a key deep inside",
        "let mut some = [[Option.Some(v: In(s: t(1), n: 2))]: 7]; some[[Option.Some(v: key)]] = 1; print(len(some));",
    ),
    ("a map literal", "print(len([key: 1]));"),
    (
        "a key twice in a literal",
        "print(len([In(s: t(1), n: 2): 1, key: 2]));",
    ),
    (
        "an untyped map literal",
        "print(len([u(In(s: t(1), n: 2)): 1, u(key): 2]));",
    ),
];

/// What `src` prints, `main`'s `Err` included, then its error if it stops.
fn outcome(src: &str, moves: bool, forget: bool) -> (String, Option<String>) {
    let module = efe_ir::lower_source(src).unwrap_or_else(|| panic!("doesn't check:\n{src}"));
    assert!(efe_ir::verify(&module).is_empty(), "{src}");
    std::thread::Builder::new()
        .stack_size(crate::STACK_SIZE)
        .spawn(move || {
            FORGET_PUT_BACK.set(forget);
            let options = Options {
                moves,
                ..Options::default()
            };
            let mut out = Vec::new();
            let ended = crate::run_with_args(&module, &[], &mut out, &options);
            let mut out = String::from_utf8(out).expect("UTF-8 output");
            match ended {
                Ok(main) => {
                    out.extend(main.error.map(|e| format!("Err: {e}\n")));
                    (out, None)
                }
                Err(Stop::Error(e)) => (out, Some(e.message)),
                Err(e) => panic!("{e:?}"),
            }
        })
        .expect("spawn the interpreter's thread")
        .join()
        .expect("the interpreter's thread finished")
}

/// What is wrong with `src`, if something is. It prints `want`, also with moves off. With
/// the bug back it stops with an internal error, having printed nothing that isn't in
/// `want`; or, if it was `right_before`, it still prints `want`.
fn check(name: &str, src: &str, want: &str, right_before: bool) -> Option<String> {
    let right = (want.to_owned(), None);
    for (moves, forget) in [(true, false), (false, false), (true, true)] {
        let got = outcome(src, moves, forget);
        let stopped = got
            .1
            .as_ref()
            .is_some_and(|e| e.starts_with("internal error in the interpreter: "));
        let fine = if forget && !right_before {
            stopped && want.starts_with(&got.0)
        } else {
            got == right
        };
        if !fine {
            return Some(format!(
                "{name} (moves {moves}, bug back {forget}): {got:?} for {want:?}"
            ));
        }
    }
    None
}

/// Fails with every problem found.
fn none(problems: Vec<String>) {
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_copy_that_goes_back_has_every_part() {
    let run = |(name, body, want): (&str, &str, &str)| {
        let src = format!("{HEADER}fn main() {{ {body} }}\n");
        check(name, &src, want, RIGHT_BEFORE.contains(&name))
    };
    none(COPIES.into_iter().filter_map(run).collect());
}

#[test]
fn a_part_that_moved_out_is_never_shown() {
    let setup = r#"
    let mut p = In(s: t(1), n: 2); let a = p.s; let p0 = p; p.s = a + "x"; p = p0;
    let mut l = [[t(1)]]; let b = l[0]; let l0 = l; l[0] = push(b, "x"); l = l0;
    let mut m = ["k": [t(1)]]; let d = m["k"]; let m0 = m; m["k"] = push(d, "x"); m = m0;
    let mut names = [In(s: t(1), n: 2): 7];
    let mut key = In(s: t(1), n: 2); let e = key.s; let key0 = key; key.s = e + "x"; key = key0;
"#;
    let wants = [
        "In(s: \"k1\", n: 2)\n",
        "p: In(s: \"k1\", n: 2)\n",
        "[[\"k1\"]]\n",
        "[\"k\": [\"k1\"]]\n",
        "[Option.Some(v: In(s: \"k1\", n: 2))]\n",
        "In(s: \"k1\", n: 2)\n",
        "In(s: \"k1\", n: 2)\n",
        "true\n",
        "false\n",
        "true\n",
        "true\n",
        "[\"k1\"]\n",
        "[\"k1\"]\n",
        "[\"k1\"]\n",
        "[\"k1\"]\n",
        "[[\"k1\"]]\n",
        "Option.Some(v: [\"k1\"])\n",
        "7\n",
        "true\n",
        "7\n",
        "[In(s: \"k1\", n: 2): 1]\n",
        "1\n",
        "1\n",
        "1\n",
        "1\n",
        "1\n",
        "1\n",
        "1\n",
        "1\n",
    ];
    let run = |((name, body), want): ((&str, &str), &str)| {
        let src = format!("{HEADER}fn main() {{ {setup} {body} }}\n");
        check(name, &src, want, false)
    };
    none(READERS.into_iter().zip(wants).filter_map(run).collect());
}

/// The two texts that don't come from a `print`: the message of `main`'s `Err`, and the key
/// that an error names.
#[test]
fn an_error_never_shows_a_part_that_moved_out() {
    let lose = r#"let mut p = In(s: t(1), n: 2); let a = p.s; let k = p; p.s = a + "x"; p = k;"#;
    let src = format!("{HEADER}fn main() -> Result[i64, In] {{ {lose} Result.Err(e: p) }}\n");
    none(Vec::from_iter(check(
        "main's Err",
        &src,
        "Err: In(s: \"k1\", n: 2)\n",
        false,
    )));
    let src = format!(
        "{HEADER}fn main() {{ {lose} let m = [In(s: \"other\", n: 2): 7]; print(m[p]); }}\n"
    );
    let missing = |moves| outcome(&src, moves, false).1.expect("the key isn't there");
    assert_eq!(
        missing(true),
        "the key In(s: \"k1\", n: 2) isn't in this map"
    );
    assert_eq!(missing(true), missing(false));
    let (out, error) = outcome(&src, true, true);
    assert_eq!(out, "");
    assert_eq!(
        error.as_deref(),
        Some("internal error in the interpreter: a value read after it was moved")
    );
}

/// Packed lists (`list[u8]`, decision 223) around, beside and in place of what moved out:
/// what the programs set up, a name, what they read, and what that prints. A packed list has
/// no place for a part that moved out, so a list with one must not pack, and no comparison,
/// hash or text of the two forms may pass over it.
const PACKED: [(&str, &str, &str); 32] = [
    ("BESIDE", "print", "Q(s: \"k1\", b: [1, 200])\n"),
    ("BESIDE", "str", "Q(s: \"k1\", b: [1, 200])\n"),
    ("BESIDE", "==", "true\n"),
    ("BESIDE", "!=", "false\n"),
    ("BESIDE", "has", "true\n"),
    ("BESIDE", "a write", "1\n"),
    ("BESIDE", "a literal", "1\n"),
    ("FIELD", "print", "Q(s: \"k1\", b: [1, 200])\n"),
    ("FIELD", "str", "Q(s: \"k1\", b: [1, 200])\n"),
    ("FIELD", "==", "true\n"),
    ("FIELD", "!=", "false\n"),
    ("FIELD", "has", "true\n"),
    ("FIELD", "a write", "1\n"),
    ("FIELD", "a literal", "1\n"),
    ("ROW", "print(g);", "[[1, 200], [1, 200]]\n"),
    ("ROW", "print(g == [b(), b()]);", "true\n"),
    ("ROW", "for r in g { print(r); }", "[1, 200]\n[1, 200]\n"),
    ("ROW", "print(has([[b(), b()]: 1], g));", "true\n"),
    ("VALUE", "print(m);", "[\"k\": [1, 200]]\n"),
    ("VALUE", "print(m == [\"k\": b()]);", "true\n"),
    ("VALUE", "print(values(m));", "[[1, 200]]\n"),
    ("NUMBER", "print(w);", "[1, 200]\n"),
    ("NUMBER", "print(w == b());", "true\n"),
    ("NUMBER", "print(u(b()) == w);", "true\n"),
    (
        "NUMBER",
        "let z: list[i64] = [1, 200]; print(z == w);",
        "true\n",
    ),
    ("NUMBER", "print(has(u([b(): 1]), w));", "true\n"),
    (
        "NUMBER",
        "let mut n = u([b(): 1]); n[w] = 2; print(n);",
        "[[1, 200]: 2]\n",
    ),
    ("NUMBER", "w[1] = 7_u8; print(w);", "[1, 7]\n"),
    ("NUMBER", "print(push(w, 7_u8));", "[1, 200, 7]\n"),
    ("NUMBER", "print(concat(w, b()));", "[1, 200, 1, 200]\n"),
    ("NUMBER", "print(concat(u(b()), w));", "[1, 200, 1, 200]\n"),
    ("NUMBER", "print(list_to_bytes(w));", "[1, 200]\n"),
];

#[test]
fn a_part_that_moved_out_near_a_packed_list_is_never_shown() {
    let more = "struct Q { s: str; b: list[u8]; }\nfn b() -> list[u8] { push([1_u8], 200) }\n";
    let run = |(set, read, want): (&str, &str, &str)| {
        let setup = match set {
            "BESIDE" => {
                "let mut q = Q(s: t(1), b: b()); let a = q.s; let k = q; q.s = a + \"x\"; q = k;"
            }
            "FIELD" => {
                "let mut q = Q(s: t(1), b: b()); let a = q.b; let k = q; q.b = push(a, 1); q = k;"
            }
            "ROW" => "let mut g = [b(), b()]; let a = g[0]; let k = g; g[0] = push(a, 1); g = k;",
            "VALUE" => {
                "let mut m = [\"k\": b()]; let a = m[\"k\"]; let k = m; m[\"k\"] = push(a, 1); m = k;"
            }
            _ => {
                "let mut w: list[_] = [u(1), u(200)]; let a = w[0]; let k = w; w[0] = a + 1; w = k;"
            }
        };
        let body = match read {
            "print" => "print(q);",
            "str" => "print(str(q));",
            "==" => "print(q == Q(s: t(1), b: b()));",
            "!=" => "print(Q(s: t(1), b: b()) != q);",
            "has" => "print(has([Q(s: t(1), b: b()): 1], q));",
            "a write" => "let mut n = [Q(s: t(1), b: b()): 1]; n[q] = 2; print(len(n));",
            "a literal" => "print(len([Q(s: t(1), b: b()): 1, q: 2]));",
            other => other,
        };
        let src = format!("{HEADER}{more}fn main() {{ {setup} {body} }}\n");
        check(&format!("{set}: {read}"), &src, want, false)
    };
    none(PACKED.into_iter().filter_map(run).collect());
}
