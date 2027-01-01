//! Ranges that need an object, natively: in a variable that can change, given by an `if` or a `match`, and in a global.
//! The interpreter says what has to come, and each program runs with both encodings of counts.
#![cfg(windows)]

mod backend_common;

use std::fmt::Write;
use std::process::Command;

use backend_common::native::{Cases, agrees_twice, build, folder, output};
use backend_common::{compile_with, file, program, raw, runtime, text};

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn each_form_of_range() {
    agrees_twice("ranges", &program(&text(&file("ranges.efe"))));
}

/// A loop copies the bounds before its first pass. The body may give the variable another range, also in a loop inside
/// this one, and the first range is gone by then.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_loop_keeps_its_first_bounds() {
    let src = "fn main() {
    let mut r = 0..3;
    for i in r { r = 5..9; print(i); }
    print(r);
    for i in r {
        let old = r;
        r = i..i + 2;
        for j in r { r = old; print(i, j); }
    }
    let mut a = 0..2;
    let mut b = a;
    for i in 0..3 { b = a; a = i..9; }
    print(a, b);
    for i in a { for j in b { if j > 2 { } else { print(i, j); } } }
}
";
    agrees_twice("ranges_first", &program(src));
}

/// Bounds of every type, with and without one of them, at the limits of their types. A range without a number has no
/// step.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn bounds_of_each_type() {
    let mut src = String::from("fn show(pick: bool) {\n");
    for (ty, low, high) in [
        ("i4", "-8", "7"),
        ("i8", "-128", "127"),
        ("i16", "-32768", "32767"),
        ("i32", "-2147483648", "2147483647"),
        ("i64", "-9223372036854775808", "9223372036854775807"),
        ("u8", "0", "255"),
        ("u16", "0", "65535"),
        ("u32", "0", "4294967295"),
        ("u64", "0", "9223372036854775807"),
    ] {
        let of = |n: &str| format!("parse_{ty}(\"{n}\")");
        let near: i128 = high.parse().unwrap();
        for (a, b) in [
            (of(&(near - 2).to_string()), of(high)),
            (of(low), of("0")),
            (of(high), of(low)),
            (of("3"), of("3")),
            (String::new(), of("2")),
        ] {
            // Only the first numbers of a long one.
            writeln!(
                src,
                "    {{\n        let r = if pick {{ {a}..{b} }} else {{ 1.. }};\n        print(r, f\"<{{r}}>\");\n        let mut n = 0;\n        \
                 if f\"{{r}}\" == f\"{{{low}..0}}\" {{ }} else {{ for i in r {{ print(i); n = n + 1; }} }}\n        print(n);\n    }}"
            )
            .unwrap();
        }
    }
    src += "}\nfn main() {\n    show(true);\n    let mut open = 1..;\n    print(open);\n    open = ..;\n    print(open);\n";
    src += "    open = ..18446744073709551615;\n    print(open);\n    open = -3..-1;\n    for i in open { print(i); }\n}\n";
    agrees_twice("ranges_bounds", &program(&src));
}

/// The objects are given back: as many as this at once would need 480 MB.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn many_ranges() {
    let src = "let G = if 1 > 0 { 2..5 } else { 0..1 };
fn pass(n: i64) -> i64 {
    let r = match n % 3 { 0 => 0..2, 1 => G, _ => n..n + 1 };
    let mut sum = 0;
    for i in r { if i == 4 { return sum; } sum = sum + i % 7; }
    sum
}
fn main() {
    let mut all = 0;
    for n in 0..300000 { all = all + pass(n); }
    print(all, G);
}
";
    agrees_twice("ranges_many", &program(src));
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn errors_of_ranges() {
    let bodies = [
        "let mut r = 1..; for i in r { r = 0..1; print(i); }",
        "let mut r = 18446744073709551600..18446744073709551610; r = r; for i in r { print(i); }",
        "let mut r = 0..u64(9223372036854775807) + 9; for i in r { print(i); if i == 1 { return; } }",
        "let mut r = ..2; r = 2..9; print(\"abc\"[r]);",
        "let mut r = 2..1; r = r; print(\"abc\"[r]);",
        "let mut r = 1..2; r = r; print(\"aüb\"[r]);",
        "let mut r = -1..2; r = r; print(\"aüb\"[r]);",
        "let mut r = 1..; r = r; print(\"abc\"[r]);",
    ];
    let mut src = String::from("fn main() {\n    match which() {\n");
    for (i, body) in bodies.iter().enumerate() {
        let pattern = if i + 1 == bodies.len() {
            "_".to_owned()
        } else {
            i.to_string()
        };
        writeln!(src, "        {pattern} => {{ {body} }}").unwrap();
    }
    src += "    }\n}\n";
    let source = |which: &str| program(&format!("{src}{which}"));
    let cases = Cases::new("ranges_errors", &source);
    for i in 0..bodies.len() {
        let want = if i + 1 == bodies.len() { 0 } else { 3 };
        assert_eq!(cases.agree(i).status.code(), Some(want), "{}", bodies[i]);
    }
}

/// Windows has no memory for the object. The interpreter has no such error, so the text stands here.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn no_memory_for_a_range() {
    let none = runtime(&|path, text| {
        if path != "memory.efe" {
            return text;
        }
        assert_eq!(text.matches("raw.virtual_alloc(").count(), 2);
        text.replace("raw.virtual_alloc(", "windows(") + "\nfn windows(bytes: u64) -> u64 { 0 }\n"
    });
    let src = "fn main() {\n    let mut r = 0..3;\n    r = r;\n    print(r);\n}\n";
    let got = compile_with(&none, &raw(), &[program(src)]).remove(0);
    let exe = build(&folder("ranges_memory"), &got, &str::to_owned);
    let got = output(&mut Command::new(exe));
    let said = String::from_utf8_lossy(&got.stderr).replace('\r', "");
    assert!(
        said.contains("there isn't enough memory for a `range`\n"),
        "{said}"
    );
    assert!(said.contains("main.efe:2:17\n"), "{said}");
    assert_eq!(got.status.code(), Some(3));
}
