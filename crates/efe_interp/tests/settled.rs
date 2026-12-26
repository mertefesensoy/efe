//! Values whose type a later line settles (decision 347): `[]`, `[:]` and
//! `Option.None` say nothing about what they hold.
//!
//! Each operation runs on such a value, before and after the line that settles its
//! type, and is compared with the same program with the type written out. Whatever
//! the checker accepts must verify, run and print the same; whatever it refuses must
//! get the error of decision 347, and the program that its hint writes must run.
//!
//! The random test combines them. `EFE_SETTLED` sets the count (800 by default),
//! `EFE_SETTLED_SEED` the seed, and `EFE_SETTLED_SHOW` prints the first programs.

mod common;

use efe_check::{CheckError, CheckErrorKind};
use efe_interp::{Options, Stop};

/// The declarations that every program here starts with.
const TOP: &str = "\
struct In { s: str; }
struct B[type T] { v: T; }
enum E { X(n: i64), Y }
layer L { param w: tensor[f32; 2]; fn go(self) -> i64 { 3 } fn add(self, k: i64) -> i64 { k + 1 } }
fn idf[type T](x: T) -> T { x }
fn shw(i: i64) -> i64 { i }
fn shs(s: str) -> str { s }
fn un(x) -> _ { x }
fn li() -> list[i64] { [3, 4] }
fn mp() -> map[str, i64] { [\"a\": 1] }
fn t2() -> tensor[f32; 2, 2] { [[1.0, 2.0], [3.0, 4.0]] }
";

/// Statements on a value `$`, by its type and a way to make one.
const OPS: &[(&str, &str, &[&str])] = &[
    (
        "i64",
        "3",
        &[
            "print($ + 1);",
            "print(1 + $);",
            "print($ + $);",
            "print($ - 1, $ * 2, $ / 2, $ % 2, $ ** 2);",
            "print($ == $);",
            "print($ == 1, $ != 1);",
            "print(1 == $);",
            "print($ < 2, 2 >= $);",
            "print($ & 1, $ | 4, $ ^ 1, $ << 1, $ >> 1);",
            "print($ + shw($));",
            "print(shw($) + $);",
            "print($ == shw($));",
            "print(-$);",
            "print(!$);",
            "print(f32($));",
            "print(u8($) + 1);",
            "for i in 0..$ { print(i); }",
            "for i in $..5 { print(i); }",
            "for i in $..shw($) { print(i); }",
            "print(f\"{$:4}\");",
            "print(f\"{$}\");",
            "print(f\"{$ + 1}\");",
            "print($);",
            "print(idf($));",
            "print(idf($) + 1);",
            "print(shw($));",
            "print(un($));",
            "print(un($) + $);",
            "print($ + un(1));",
            "print([$, $]);",
            "print([$, 1]);",
            "print([$: 1]);",
            "print([1: $]);",
            "print(push([$], $));",
            "print([1, 2, 3, 4, 5][$]);",
            "print([1, 2, 3, 4, 5][$..]);",
            "print([1, 2, 3, 4, 5][..$]);",
            "print(li()[$ - 3]);",
            "print(\"abcdef\"[$..]);",
            "print(str($));",
            "match $ { 3 => { print(1); } _ => { print(2); } }",
            "match $ { 0..9 => { print(1); } _ => { print(2); } }",
            "print(if true { $ } else { $ });",
            "print(if true { $ } else { 1 });",
            "print((if true { $ } else { 1 }) + 1);",
            "let w = $; print(w);",
            "let w = $; print(w + 1);",
            "let w: i64 = $; print(w + 1);",
            "print(Option.Some(v: $));",
            "print(B(v: $).v);",
            "print(B(v: $).v + 1);",
            "let mut w = $; w = 4; print(w);",
            "let mut w = $; w = w + 1; print(w);",
            "print(has([3: 1], $));",
            "print([3: 1][$]);",
            "print($ |> shw);",
            "print($ |> idf);",
            "print($ |> f32);",
            "print(($) + 1);",
            "print({ $ } + 1);",
            "print(zeros($));",
            "print(ones($, 2));",
            "print(sum($));",
            "print(sum(t2(), axis: $ - 3));",
            "print(len(t2(), axis: $ - 2));",
            "print(randint(0, $, 2) == randint($, 4, 2));",
            "let q: list[i64] = [$]; print($ + q[0]);",
        ],
    ),
    (
        "bool",
        "true",
        &[
            "print(!$);",
            "print($ && true);",
            "print(true && $);",
            "print(false || $);",
            "print($ == true);",
            "if $ { print(1); }",
            "print(if $ { 1 } else { 2 });",
            "let mut n = 0; while $ && n < 2 { n = n + 1; } print(n);",
            "let mut n = 0; while n < 2 && $ { n = n + 1; } print(n);",
            "match $ { true => { print(1); } false => { print(2); } }",
        ],
    ),
    (
        "str",
        "\"a\"",
        &[
            "print($ + \"x\");",
            "print(\"x\" + $);",
            "print($ + shs($));",
            "print($ == \"a\");",
            "print($ < \"b\");",
            "print(len($));",
            "print(chars($));",
            "print($[0]);",
            "print($[0..1]);",
            "print(bytes($));",
            "print(f\"{$:>4}\");",
            "print(str($));",
            "match $ { \"a\" => { print(1); } _ => { print(2); } }",
        ],
    ),
    (
        "In",
        "In(s: \"a\")",
        &[
            "print($.s);",
            "print($.s + \"x\");",
            "let mut m = $; m.s = \"x\"; print(m);",
            "print($ == $);",
            "print($ == In(s: \"a\"));",
            "print(str($));",
        ],
    ),
    (
        "list[i64]",
        "li()",
        &[
            "print($[0]);",
            "print($[0] + 1);",
            "print($[0..1]);",
            "let mut m = $; m[0] = 5; print(m);",
            "print(len($));",
            "for q in $ { print(q); }",
            "for q in $ { print(q + 1); }",
            "print(push($, 1));",
            "print(concat($, $));",
            "print(last($));",
            "print(last($) + 1);",
            "print(pop($));",
            "print(remove($, 0));",
            "print(insert($, 0, 1));",
            "print($ == $);",
            "print($ == li());",
        ],
    ),
    (
        "map[str, i64]",
        "mp()",
        &[
            "print($[\"a\"]);",
            "print($[\"a\"] + 1);",
            "let mut m = $; m[\"b\"] = 1; print(m);",
            "print(len($));",
            "print(keys($), values($));",
            "for q in keys($) { print(q + \"x\"); }",
            "print(has($, \"a\"));",
            "print(remove($, \"a\"));",
            "print(get($, \"a\"));",
            "print($ == $);",
        ],
    ),
    (
        "tensor[f32; 2, 2]",
        "t2()",
        &[
            "print($.T);",
            "print($ @ $);",
            "print($ @ t2());",
            "print(sum($));",
            "print(sum($, axis: 0));",
            "print($[li()[0] - 3]);",
            "print($[0]);",
            "print($[0, 1] + 1.0);",
            "print($ + $);",
            "print($ .* $, $ * 2.0, -$);",
            "print(len($), len($, axis: 1));",
            "print(exp($));",
            "print(softmax($, axis: 1));",
            "print(max($), argmax($, axis: 0));",
        ],
    ),
    (
        "E",
        "E.X(n: 1)",
        &[
            "match $ { E.X(n) => { print(n + 1); } E.Y => { print(0); } }",
            "print(match $ { E.X(n) => n, E.Y => 0 });",
            "print($ == E.Y);",
            "print(E.Y == $);",
        ],
    ),
    (
        "Option[i64]",
        "Option.Some(v: 1)",
        &[
            "match $ { Option.Some(v: q) => { print(q); } Option.None => { print(0); } }",
            "match $ { Option.Some(v: q) => { print(q + 1); } Option.None => { print(0); } }",
            "print($ == Option.Some(v: 1));",
            "print($ == Option.None);",
        ],
    ),
    (
        "B[i64]",
        "B(v: 2)",
        &["print($.v);", "print($.v + 1);", "print($ == B(v: 2));"],
    ),
    (
        "L",
        "L(w: [1.0, 2.0])",
        &[
            "print($.w);",
            "print($.w + 1.0);",
            "print($.go());",
            "print($.add(2));",
            "print(($ + $).w);",
            "print(($ * 2.0).w, (-$).w);",
        ],
    ),
];

/// Where a value of unsettled type lives: how it starts, its type, how an item gets
/// in, and the places that read one.
struct Place {
    empty: &'static str,
    ty: fn(&str) -> String,
    put: fn(&str, &str) -> String,
    read: &'static [&'static str],
}

/// `#` is the variable and `@` the statement on the item `$`.
const PLACES: &[Place] = &[
    Place {
        empty: "[]",
        ty: |t| format!("list[{t}]"),
        put: |c, v| format!("{c} = push({c}, {v});"),
        read: &[
            "for v in # { @v@ }",
            "if len(#) > 0 { @last(#)@ }",
            "if len(#) > 0 { @#[0]@ }",
            "if len(#) > 0 { let u = last(#); @u@ }",
            "for i in 0..len(#) { @#[i]@ }",
        ],
    },
    Place {
        empty: "[:]",
        ty: |t| format!("map[i64, {t}]"),
        put: |c, v| format!("{c}[1] = {v};"),
        read: &[
            "if has(#, 1) { @#[1]@ }",
            "for v in values(#) { @v@ }",
            "match get(#, 1) { Option.Some(v: v) => { @v@ } Option.None => {} }",
        ],
    },
    Place {
        empty: "Option.None",
        ty: |t| format!("Option[{t}]"),
        put: |c, v| format!("{c} = Option.Some(v: {v});"),
        read: &["match # { Option.Some(v: v) => { @v@ } Option.None => {} }"],
    },
];

/// `read` of the variable `c`, with `stmt` on the item.
fn use_of(read: &str, c: &str, stmt: &str) -> String {
    let mut parts = read.split('@');
    let (a, item, b) = (
        parts.next().unwrap(),
        parts.next().unwrap(),
        parts.next().unwrap(),
    );
    format!("{a}{}{b}", stmt.replace('$', item)).replace('#', c)
}

/// What became of a program.
#[derive(Debug, Clone, PartialEq)]
enum Did {
    Refused(Vec<CheckError>),
    /// Accepted, and then an error of the toolchain itself.
    Internal(String),
    Printed(String),
    Stopped(String),
}

fn attempt(src: &str) -> Did {
    let parsed = efe_parser::parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "{src}\n{:#?}",
        parsed.diagnostics
    );
    let resolved = efe_resolve::resolve(src, &parsed.file);
    assert!(
        resolved.diagnostics.is_empty(),
        "{src}\n{:#?}",
        resolved.diagnostics
    );
    let checked = efe_check::check(src, &parsed.file, &resolved);
    if !checked.diagnostics.is_empty() {
        return Did::Refused(checked.diagnostics);
    }
    let module = efe_ir::lower_source(src).expect("it checked clean");
    if let Some(b) = efe_ir::verify(&module).first() {
        return Did::Internal(format!("{b:?}"));
    }
    common::keep_ir(&module, src);
    common::sound(&module, src, &Options::default());
    let mut out = Vec::new();
    match efe_interp::run(&module, &mut out, &Options::default()) {
        Ok(_) => Did::Printed(String::from_utf8(out).expect("UTF-8")),
        Err(Stop::Error(e)) if e.message.starts_with("internal error") => Did::Internal(e.message),
        Err(Stop::Error(e)) => Did::Stopped(e.message),
        Err(other) => panic!("unexpected stop: {other:?}"),
    }
}

/// `src` with the lines that the errors' hints write in place of the ones they name.
fn apply_hints(src: &str, errors: &[CheckError]) -> Result<String, String> {
    let mut out = src.to_owned();
    for e in errors {
        let hint = e.hint.as_deref().unwrap_or("");
        let Some(line) = hint.split('`').find(|p| p.starts_with("let ")) else {
            return Err(format!("no line in the hint {hint:?}"));
        };
        let name = line.split(':').next().unwrap();
        if out.contains(line) {
            continue;
        }
        let old = format!("{name} = ");
        let Some(at) = out.find(&old) else {
            return Err(format!("no `{old}` for {line:?}"));
        };
        let end = at + out[at..].find(';').unwrap();
        out.replace_range(at..end, line);
    }
    Ok(out)
}

/// True where a function on a `tensor[E; ..]`, such as `sum`, settles an open type too
/// early, so that the right line after it is refused. Both are older than decision 347:
///
/// - `sum(k)` of a key `k` makes the key a tensor of any shape, which no map takes;
/// - `sum(v); let u = v;` gives the elements of `v` their default type at the `let`.
fn settled_wrong(e: &CheckError) -> bool {
    match e.kind {
        CheckErrorKind::Mismatch => e.message.contains("should be `tensor[i64]`"),
        CheckErrorKind::Bound => e.message.starts_with("`tensor[i64]` can't be `map`'s `K`"),
        _ => false,
    }
}

/// Compares `open` with `typed`, the same program with its types written out, and
/// returns whether it was accepted; `Err` says what is wrong.
fn compare(open: &str, typed: &str, may_refuse: bool) -> Result<bool, String> {
    let want = attempt(typed);
    if !matches!(want, Did::Printed(_) | Did::Stopped(_)) {
        return Err(format!("the typed program doesn't run: {want:?}\n{typed}"));
    }
    match attempt(open) {
        Did::Refused(errors) if may_refuse && errors.iter().any(settled_wrong) => Ok(false),
        Did::Refused(errors) => {
            for e in &errors {
                if e.kind != CheckErrorKind::CannotInfer || !may_refuse {
                    return Err(format!("refused with {e:?}\n{open}"));
                }
                let holes = ["`_`", "`…`", "[_", "_]", "[…", "…]"];
                if holes.iter().any(|h| e.message.contains(h)) {
                    return Err(format!("shows no type: {}\n{open}", e.message));
                }
            }
            let fixed = apply_hints(open, &errors).map_err(|m| format!("{m}\n{open}"))?;
            let got = attempt(&fixed);
            if got != want {
                return Err(format!(
                    "the hint's program: {got:?}, not {want:?}\n{fixed}"
                ));
            }
            Ok(false)
        }
        got if got == want => Ok(true),
        got => Err(format!("{got:?}, not {want:?}\n{open}")),
    }
}

/// Fails with the number of `bad` ones and the first few.
fn none_bad(bad: &[String], of: usize) {
    assert!(
        bad.is_empty(),
        "{} of {of}:\n{}",
        bad.len(),
        bad.iter().take(4).cloned().collect::<Vec<_>>().join("\n\n")
    );
}

/// The program of `body`, and the same with the type of `c` written out.
fn both(place: &Place, ty: &str, body: &str) -> (String, String) {
    let empty = place.empty;
    let make = |ann: &str| {
        format!("{TOP}fn main() {{\n    let mut c{ann} = {empty};\n    {body}\n    print(c);\n}}\n")
    };
    (make(""), make(&format!(": {}", (place.ty)(ty))))
}

/// Each operation in each place, with the program that `body` makes of the use and the
/// line that settles the type. `reads` limits the ways to read an item.
fn sweep(reads: usize, may_refuse: bool, body: impl Fn(&str, &str) -> String) -> (usize, usize) {
    let (mut bad, mut of, mut accepted) = (Vec::new(), 0, 0);
    for (ty, value, stmts) in OPS {
        for stmt in *stmts {
            for place in PLACES {
                for read in place.read.iter().take(reads) {
                    let body = body(&use_of(read, "c", stmt), &(place.put)("c", value));
                    let (open, typed) = both(place, ty, &body);
                    of += 1;
                    match compare(&open, &typed, may_refuse) {
                        Ok(yes) => accepted += usize::from(yes),
                        Err(m) => bad.push(m),
                    }
                }
            }
        }
    }
    none_bad(&bad, of);
    (of, accepted)
}

#[test]
fn every_operation_runs_where_the_type_is_written() {
    // What the other tests compare with. An operation that doesn't check says nothing.
    let (mut bad, mut of) = (Vec::new(), 0);
    for (ty, value, stmts) in OPS {
        for stmt in *stmts {
            of += 1;
            let src = format!(
                "{TOP}fn main() {{ let v: {ty} = {value}; {} }}\n",
                stmt.replace('$', "v")
            );
            match attempt(&src) {
                Did::Printed(_) => {}
                Did::Refused(e) => bad.push(format!("{stmt}: {} {:?}", e[0].message, e[0].hint)),
                other => bad.push(format!("{stmt}: {other:?}")),
            }
        }
    }
    none_bad(&bad, of);
}

#[test]
fn an_operation_after_the_type_is_settled_works_as_if_it_was_written() {
    let (of, accepted) = sweep(usize::MAX, false, |used, settles| {
        format!("{settles}\n    {used}")
    });
    assert_eq!(of, accepted);
    assert!(of > 1000, "{of}");
}

#[test]
fn an_operation_before_the_type_is_settled_runs_or_gets_the_error() {
    let (of, accepted) = sweep(usize::MAX, true, |used, settles| {
        format!("for r in 0..2 {{\n        {used}\n        {settles}\n    }}")
    });
    // Both happen, each often.
    assert!(accepted > 200 && of - accepted > 200, "{accepted} of {of}");
}

#[test]
fn code_after_a_return_gets_the_same_errors() {
    // It never runs, but a type mistake is an error there too.
    let count = |before: &str| {
        sweep(1, true, |used, settles| {
            format!("{before}\n    for r in 0..2 {{\n        {used}\n        {settles}\n    }}")
        })
    };
    let live = count("print(7);");
    assert_eq!(count("print(7); return;"), live);
    assert_eq!(
        count("print(7); if true { return; } else { return; }"),
        live
    );
    let (message, _) =
        refusal("let mut l = []; print(7); return; for x in l { print(x + 1); } l = push(l, 3);");
    assert_eq!(
        message,
        "`+` needs the type of `x`, and nothing before it settles that type"
    );
}

#[test]
fn an_operator_with_a_side_that_returns_needs_no_type() {
    // Such an operator takes a value of any type.
    for used in [
        "print(\"a\" + { return; });",
        "print(x + { return; });",
        "print({ return; } + x);",
        "print(x == { return; });",
    ] {
        prints(
            &format!(
                "let mut l = []; for r in 0..2 {{ print(r); for x in l {{ {used} }} l = push(l, r); }}"
            ),
            "0\n1\n",
        );
    }
}

/// The one error of `fn main() { body }`: its message and its hint.
fn refusal(body: &str) -> (String, String) {
    let src = format!("{TOP}fn main() {{\n    {body}\n}}\n");
    match attempt(&src) {
        Did::Refused(mut errors) => {
            assert_eq!(errors.len(), 1, "{errors:#?}");
            let e = errors.remove(0);
            assert_eq!(e.kind, CheckErrorKind::CannotInfer);
            (e.message, e.hint.unwrap_or_default())
        }
        other => panic!("{other:?}\n{src}"),
    }
}

fn prints(body: &str, want: &str) {
    let src = format!("{TOP}fn main() {{\n    {body}\n}}\n");
    assert_eq!(attempt(&src), Did::Printed(want.to_owned()), "{src}");
}

#[test]
fn the_programs_that_found_it() {
    prints(
        "let mut l = []; l = push(l, 3); for x in l { print(x + 1); }",
        "4\n",
    );
    prints(
        "let k = Option.None; match k { Option.Some(v) => { let l: list[In] = [v]; print(v.s); } Option.None => { print(\"none\"); } }",
        "none\n",
    );
    let (message, hint) =
        refusal("let mut l = []; for i in 0..3 { for x in l { print(x + 1); } l = push(l, i); }");
    assert_eq!(
        message,
        "`+` needs the type of `x`, and nothing before it settles that type"
    );
    assert_eq!(
        hint,
        "write the type where the value is made: `let mut l: list[i64] = []`"
    );
    let (message, hint) = refusal(
        "let mut m = [:]; for i in 0..3 { if has(m, i) { m[i] = m[i] + 1; } else { m[i] = 1; } }",
    );
    assert_eq!(
        message,
        "`+` needs the type of `m[i]`, and nothing before it settles that type"
    );
    assert_eq!(
        hint,
        "write the type where the value is made: `let mut m: map[i64, i64] = [:]`"
    );
    let (message, hint) = refusal(
        "let mut l = []; for i in 0..3 { if len(l) > 0 { print(last(l) + i); } l = push(l, i); }",
    );
    assert_eq!(
        message,
        "`+` needs the type of `last(l)`, and nothing before it settles that type"
    );
    assert_eq!(
        hint,
        "write the type where the value is made: `let mut l: list[i64] = []`"
    );
}

#[test]
fn what_needs_no_type_still_runs_before_it_is_settled() {
    prints(
        "let mut l = []; for i in 0..3 { for v in l { print(v, push([v], v)); } l = push(l, i); }",
        "0 [0, 0]\n0 [0, 0]\n1 [1, 1]\n",
    );
}

#[test]
fn an_equals_settles_the_type_as_decision_171_says() {
    prints(
        "let mut l = []; for i in 0..2 { for x in l { print(x == 0, x + 1); } l = push(l, i); }",
        "true 1\n",
    );
    // Two values of the same open type say nothing.
    let (message, _) =
        refusal("let mut l = []; for i in 0..2 { for x in l { print(x == x); } l = push(l, i); }");
    assert_eq!(
        message,
        "`==` needs the type of `x`, and nothing before it settles that type"
    );
}

#[test]
fn a_number_without_a_type_yet_matches_only_integers() {
    // Accepted before, and then an internal error.
    for (value, pattern, says) in [
        (
            "3",
            "\"a\"",
            "this pattern is a `str`, but the value matched is a `{integer}`",
        ),
        (
            "3",
            "true",
            "this pattern is a `bool`, but the value matched is a `{integer}`",
        ),
        (
            "3",
            "E.Y",
            "this pattern is a `E`, but the value matched is a `{integer}`",
        ),
        (
            "1.5",
            "1",
            "this pattern is an integer, but the value matched is a `{float}`",
        ),
        (
            "1.5",
            "0..2",
            "this pattern is an integer, but the value matched is a `{float}`",
        ),
    ] {
        for body in [
            format!("match {value} {{ {pattern} => {{ print(1); }} _ => {{ print(2); }} }}"),
            format!(
                "return; match {value} {{ {pattern} => {{ print(1); }} _ => {{ print(2); }} }}"
            ),
            format!(
                "let mut l = []; l = push(l, {value}); for v in l {{ match v {{ {pattern} => {{ print(1); }} _ => {{ print(2); }} }} }}"
            ),
        ] {
            let src = format!("{TOP}fn main() {{\n    {body}\n}}\n");
            let Did::Refused(errors) = attempt(&src) else {
                panic!("accepted:\n{src}");
            };
            assert_eq!(errors.len(), 1, "{errors:#?}");
            assert_eq!(errors[0].message, says);
        }
    }
    prints("match 3 { 3 => { print(1); } _ => { print(2); } }", "1\n");
}

#[test]
fn a_type_that_nothing_settles_keeps_its_one_error() {
    for used in ["l[0] + 1", "l[0].s", "len(l[0])", "-l[0]"] {
        let (message, _) = refusal(&format!("let l = []; if len(l) > 0 {{ print({used}); }}"));
        assert_eq!(
            message,
            "nothing here says what the element type of `[]` is"
        );
    }
}

#[test]
fn a_function_a_field_or_a_branch_settles_it_too() {
    let top = "struct B[type T] { v: T; }\nstruct H { l: list[i64]; }\n\
        fn same[type T](a: T, b: T) -> T { a }\n\
        fn add[type T](l: list[T], x: T) -> list[T] { push(l, x) }\n\
        fn wrap[type T](x: T) -> B[T] { B(v: x) }\n\
        fn takes(l: list[i64]) -> i64 { len(l) }\n";
    for (body, shows) in [
        (
            "let mut l = []; l = add(l, 3); for x in l { print(x + 1); }",
            "4\n",
        ),
        (
            "let q: list[i64] = [5]; let l = []; let m = same(l, q); for x in l { print(x + 1); } print(m);",
            "[]\n",
        ),
        (
            "let mut l = []; let h = H(l: l); l = push(l, 4); for x in l { print(x + 1); } print(h.l);",
            "5\n[]\n",
        ),
        (
            "let mut b = B(v: []); b.v = push(b.v, 3); for x in b.v { print(x + 1); }",
            "4\n",
        ),
        (
            "let k = wrap([]); print(takes(k.v)); for x in k.v { print(x + 1); } print(k.v);",
            "0\n[]\n",
        ),
        (
            "let mut l = []; print(takes(l)); for x in l { print(x + 1); } print(l);",
            "0\n[]\n",
        ),
        (
            "let q: list[i64] = [3]; let mut l = []; l = push(l, []); l = push(l, q); for x in l { for y in x { print(y + 1); } }",
            "4\n",
        ),
        (
            "let k = if 1 == 1 { [] } else { [] }; print(takes(k)); for x in k { print(x + 1); }",
            "0\n",
        ),
    ] {
        let did = attempt(&format!("{top}fn main() {{ {body} }}\n"));
        assert_eq!(did, Did::Printed(shows.to_owned()), "{body}");
    }
    for (body, line) in [
        (
            "let mut l = []; for i in 0..2 { for x in l { print(x + 1); } l = add(l, i); }",
            "let mut l: list[i64] = []",
        ),
        (
            "let mut l = []; for i in 0..2 { for x in l { print(x + 1); } l = H(l: push(l, i)).l; }",
            "let mut l: list[i64] = []",
        ),
        (
            "let mut b = B(v: []); for i in 0..2 { for x in b.v { print(x + 1); } b.v = push(b.v, i); }",
            "let mut b: B[list[i64]] = B(v: [])",
        ),
        (
            "let k = wrap([]); for x in k.v { print(x + 1); } print(takes(k.v));",
            "let k: B[list[i64]] = wrap([])",
        ),
        (
            "let k = if 1 == 1 { [] } else { [] }; for x in k { print(x + 1); } print(takes(k));",
            "let k: list[i64] = if 1 == 1 { [] } else { [] }",
        ),
    ] {
        let Did::Refused(errors) = attempt(&format!("{top}fn main() {{ {body} }}\n")) else {
            panic!("accepted: {body}");
        };
        assert_eq!(errors.len(), 1, "{body}");
        let hint = format!("write the type where the value is made: `{line}`");
        assert_eq!(errors[0].hint.as_deref(), Some(hint.as_str()), "{body}");
    }
}

/// Runs a loop that uses each item `v` of an open list and then adds `item` to it.
fn used_first(used: &str, item: &str) -> String {
    format!(
        "let mut l = []; for i in 0..2 {{ for v in l {{ {used} }} l = push(l, {item}); }} print(l);"
    )
}

#[test]
fn a_function_of_any_shape_leaves_the_shape_open() {
    // `exp` takes a `tensor[E; ..S]`. Its `..S` is its own, not the type of `v`.
    for (used, item, shows) in [
        (
            "print(exp(v));",
            "[0.0, 0.0]",
            "[1.0, 1.0]\n[[0.0, 0.0], [0.0, 0.0]]\n",
        ),
        ("print(exp(v));", "0.0", "1.0\n[0.0, 0.0]\n"),
        ("print(exp(v));", "f64(0.0)", "1.0\n[0.0, 0.0]\n"),
        (
            "print(exp(v));",
            "exp([[0.0]])",
            "[[2.7182817]]\n[[[1.0]], [[1.0]]]\n",
        ),
        (
            "print(exp(v), sqrt(v));",
            "[0.0]",
            "[1.0] [0.0]\n[[0.0], [0.0]]\n",
        ),
    ] {
        {
            prints(&used_first(used, item), shows);
        }
    }
    // The type is as open as before `exp` in what `exp` doesn't say, and no more: its
    // elements are floats.
    let src = format!(
        "{TOP}fn main() {{ {} }}\n",
        used_first("print(exp(v));", "\"a\"")
    );
    let Did::Refused(errors) = attempt(&src) else {
        panic!("accepted: {src}");
    };
    assert!(errors[0].message.contains("`push`"), "{errors:?}");
    // What shapes don't fit is found when it runs, as in other code without types.
    let src = format!(
        "{TOP}fn main() {{ let mut l = []; for i in 0..2 {{ for v in l {{ print(exp(v)); }} l = push(l, 0.0); l = push(l, [0.0]); }} }}\n"
    );
    assert!(matches!(attempt(&src), Did::Stopped(m) if m.contains("`push`")));
}

#[test]
fn a_key_that_no_list_takes_needs_the_type_of_the_map() {
    for (key, item, ty) in [
        ("\"a\"", "[\"a\": 1]", "map[str, i64]"),
        ("\"a\"", "[\"a\": \"x\"]", "map[str, str]"),
        ("true", "[true: 1]", "map[bool, i64]"),
        (
            "Option.Some(v: 1)",
            "[Option.Some(v: 1): 1]",
            "map[Option[i64], i64]",
        ),
        ("E.Y", "[E.Y: 1]", "map[E, i64]"),
    ] {
        for (used, of) in [
            (format!("print(remove(v, {key}));"), "v"),
            (
                format!("let mut w = v; w = remove(w, {key}); print(w);"),
                "w",
            ),
        ] {
            let body = used_first(&used, item);
            let (message, hint) = refusal(&body);
            assert_eq!(
                message,
                format!(
                    "`remove` needs the type of `{of}`, and nothing before it settles that type"
                )
            );
            let line = format!("let mut l: list[{ty}] = []");
            assert_eq!(
                hint,
                format!("write the type where the value is made: `{line}`")
            );
            // The hint's program runs.
            let fixed = body.replace("let mut l = []", &line);
            let src = format!("{TOP}fn main() {{ {fixed} }}\n");
            assert!(
                matches!(attempt(&src), Did::Printed(_)),
                "{:?}",
                attempt(&src)
            );
        }
    }
    // It doesn't make `v` a map: a later line may still say that it is a list, and then
    // the key is wrong.
    let body = used_first("print(remove(v, \"a\"));", "[\"x\"]");
    let (_, hint) = refusal(&body);
    assert_eq!(
        hint,
        "write the type where the value is made: `let mut l: list[list[str]] = []`"
    );
    // If nothing ever says more, only the `[]` has an error.
    let (message, _) = refusal("let l = []; for v in l { print(remove(v, \"a\")); }");
    assert_eq!(
        message,
        "nothing here says what the element type of `[]` is"
    );
}

#[test]
fn an_integer_still_removes_from_an_open_list() {
    for (used, item, shows) in [
        ("print(remove(v, 0));", "[\"a\", \"b\"]", "[\"b\"]\n"),
        ("print(remove(v, r()));", "[\"a\", \"b\"]", "[\"b\"]\n"),
        ("print(remove(v, un(0)));", "[\"a\", \"b\"]", "[\"b\"]\n"),
    ] {
        let src = format!(
            "{TOP}fn r() -> i64 {{ 0 }}\nfn main() {{ let mut l = []; for i in 0..2 {{ for v in l {{ {used} }} l = push(l, {item}); }} }}\n"
        );
        assert_eq!(attempt(&src), Did::Printed(shows.to_owned()), "{src}");
    }
    prints(
        "let l = []; let mut m = l; if len(m) > 0 { m = remove(m, 0); } m = push(m, 3); print(m);",
        "[3]\n",
    );
}

struct R(u64);
impl R {
    fn n(&mut self, k: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % k as u64) as usize
    }
    fn one_in(&mut self, k: usize) -> bool {
        self.n(k) == 0
    }
    fn of<'t, T>(&mut self, of: &'t [T]) -> &'t T {
        &of[self.n(of.len())]
    }
}

fn number(name: &str, or: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(or)
}

/// A random program and the same with its types written out: up to three variables,
/// each read and settled in random places of a loop, sometimes through branches, in a
/// function that nothing calls, or after a `return`.
fn program(r: &mut R) -> (String, String) {
    let count = 1 + r.n(3);
    let vars: Vec<_> = (0..count)
        .map(|i| (format!("c{i}"), r.of(PLACES), r.of(OPS)))
        .collect();
    let mut lines = Vec::new();
    for (c, place, (ty, value, stmts)) in &vars {
        for _ in 0..1 + r.n(3) {
            let mut stmt = (*r.of(stmts)).to_owned();
            // The item behind something that hands it on.
            match r.n(8) {
                0 => stmt = stmt.replace('$', "idf($)"),
                1 => stmt = stmt.replace('$', "($)"),
                // A brace ends the hole of an `f"…"`.
                2 if !stmt.contains("f\"") => stmt = stmt.replacen('$', "({ $ })", 1),
                _ => {}
            }
            let read: &&str = r.of(place.read);
            let mut line = use_of(read, c, &stmt);
            if r.one_in(5) {
                line = format!("if r == {} {{ {line} }}", r.n(3));
            }
            lines.push(line);
        }
        let mut puts = vec![(place.put)(c, value)];
        if r.one_in(4) {
            puts.push(format!("let z{c}: {} = {c};", (place.ty)(ty)));
        }
        if r.one_in(4) {
            puts[0] = format!("if r != 1 {{ {} }}", puts[0]);
        }
        for put in puts {
            let at = r.n(lines.len() + 1);
            lines.insert(at, put);
        }
    }
    for i in (1..lines.len()).rev() {
        if r.one_in(2) {
            let j = r.n(i + 1);
            lines.swap(i, j);
        }
    }
    let body = lines.join("\n        ");
    let shape = r.n(10);
    let make = |typed: bool| {
        let mut lets = String::new();
        let mut shows = String::new();
        for (c, place, (ty, ..)) in &vars {
            let ann = if typed {
                format!(": {}", (place.ty)(ty))
            } else {
                String::new()
            };
            lets += &format!("    let mut {c}{ann} = {};\n", place.empty);
            shows += &format!("    print({c});\n");
        }
        let run = format!("    for r in 0..3 {{\n        {body}\n    }}\n{shows}");
        match shape {
            0 => format!("{TOP}fn never() {{\n{lets}{run}}}\nfn main() {{ print(1); }}\n"),
            1 => format!("{TOP}fn main() {{\n{lets}    print(1); return;\n{run}}}\n"),
            2 => format!("{TOP}fn go() {{\n{lets}{run}}}\nfn main() {{ go(); }}\n"),
            _ => format!("{TOP}fn main() {{\n{lets}{run}}}\n"),
        }
    };
    (make(false), make(true))
}

#[test]
fn what_the_checker_accepts_never_ends_in_an_internal_error() {
    let count = number("EFE_SETTLED", 800);
    let mut r = R(number("EFE_SETTLED_SEED", 347).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let show = number("EFE_SETTLED_SHOW", 0);
    let (mut bad, mut accepted) = (Vec::new(), 0);
    for i in 0..count {
        let (open, typed) = program(&mut r);
        if i < show {
            println!("{open}\n");
        }
        match compare(&open, &typed, true) {
            Ok(yes) => accepted += u64::from(yes),
            Err(m) => bad.push(m),
        }
    }
    none_bad(&bad, usize::try_from(count).unwrap());
    println!("{accepted} of {count} accepted");
    // Both happen, each often.
    if count >= 500 {
        assert!(accepted > count / 10 && accepted < count * 9 / 10);
    }
}
