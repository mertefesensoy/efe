//! Texts that live, natively: what each op gives, and who holds what. **Each program runs twice,** with the usual
//! counts and with the other encoding of `count.efe`. That one ends the program with the status 97 if a count was
//! changed anywhere else, and with 98 if an object is left at the end. It also writes over each block that is given
//! back, so that somebody who still reads it sees something else.
#![cfg(windows)]

mod backend_common;

use std::process::Command;
use std::time::{Duration, Instant};

use backend_common::held;
use backend_common::native::{Cases, WHICH, agrees, build, folder, output, same, show};
use backend_common::random::seeds;
use backend_common::{Program, compile, compile_with, file, program, raw, runtime, text};

/// Runs a program in both encodings, and compares it with the interpreter.
#[track_caller]
fn agrees_twice(test: &str, program: &Program) {
    let got = agrees(test, program);
    let other = agrees(
        &format!("{test}_other"),
        &program.clone().with_other_counts(),
    );
    same(&other, &got, test);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn each_op_on_texts() {
    agrees_twice("held_ops", &program(&text(&file("texts.efe"))));
}

/// A constant that goes through a variable, an argument, a result and the left side of `+`, and out of an `if`
/// and a `match` next to a counted text. Its count never changes.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn constants_everywhere() {
    let src = "let KEPT = \"kept\";
fn same(s: str) -> str { s }
fn given() -> str { \"given\" }
fn twice(a: str, b: str) -> str { a + b + a }
fn one(c: bool, s: str) -> str { if c { \"constant\" } else { s + \"!\" } }
fn other(n: i64, s: str) -> str { match n { 0 => \"zero\", 1 => s, _ => s + s } }
fn main() {
    let mut s = \"variable\";
    print(s);
    let t = s;
    s = s + \"+\";
    print(s, t, same(\"argument\"), given(), twice(\"a\", \"b\"));
    for i in 0..4 {
        print(one(i % 2 == 0, t), other(i, \"c\"), other(i, s), \"left\" + given());
        s = if i == 1 { \"again\" } else { s + \".\" };
        s = one(i > 2, s);
    }
    let mut g = KEPT;
    g = g + KEPT;
    print(g, KEPT, same(KEPT), s);
}
";
    agrees_twice("held_constants", &program(src));
}

/// The other encoding finds what it is there for: a count that somebody else changes, one too many and one too few.
/// So none of the tests here passes because it looks at nothing.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_other_encoding_finds_a_wrong_count() {
    let src = "fn two(a: str, b: str) -> str { a + b }\nfn main() {\n    let s = two(\"a\", \"b\");\n    print(two(s, s));\n}\n";
    let got = compile(&[program(src).with_other_counts()]).remove(0);
    let folder = folder("held_found");
    let status = |change: &dyn Fn(&str) -> String| {
        let out = output(&mut Command::new(build(&folder, &got, change)));
        out.status.code()
    };
    assert_eq!(status(&str::to_owned), Some(0));
    // The function that gives a block back writes over it.
    let release = got
        .split_once("\nrt.memory.release:\n")
        .expect("the function")
        .1;
    let release = release.split_once("\nend.").expect("its end").0;
    assert!(
        release.contains("  mov byte ptr [rax + rcx], dl\n"),
        "{release}"
    );
    // In `main`: one more holder for the first argument, and one less at the end.
    let in_main = |old: &str, new: &str| {
        let (before, main) = got.split_once("\nfn.main:\n").expect("main");
        assert!(main.contains(old), "{old}\n{main}");
        let main = main.replacen(old, new, 1);
        format!("{before}\nfn.main:\n{main}")
    };
    let add = "  add dword ptr [rax], 4   # count\n";
    for (new, want) in [
        ("  add dword ptr [rax], 1   # count\n", 97),
        ("  add dword ptr [rax], 8   # count\n", 98),
    ] {
        assert_eq!(status(&|_| in_main(add, new)), Some(want), "{new}");
    }
    assert_ne!(status(&|_| in_main(add, "")), Some(0), "without the count");
}

/// Every error of an offset, with its place: with a type and without one, in a slice and for a byte.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn wrong_offsets() {
    const WRONG: [&str; 18] = [
        "s[5]",
        "s[i64(0) - 1]",
        "s[i4(7)]",
        "s[i4(0) - 1]",
        "s[i32(0) - 2147483647]",
        "s[u8(255)]",
        "s[u64(18446744073709551615)]",
        "s[1000000000000]",
        "s[len(s)]",
        "s[2..1]",
        "s[i8(3)..i8(2)]",
        "s[..6]",
        "s[6..]",
        "s[i64(0) - 1..]",
        "s[..u32(4294967295)]",
        "t[1..]",
        "t[..2]",
        "t[u64(1)..u64(4)]",
    ];
    let mut src =
        "fn main() {\n    let s = \"hel\" + \"lo\";\n    let t = \"ü\" + s;\n    match which() {\n"
            .to_owned();
    for (i, wrong) in WRONG.iter().enumerate() {
        let pattern = if i + 1 == WRONG.len() {
            "_".to_owned()
        } else {
            i.to_string()
        };
        src += &format!("        {pattern} => {{ print(s, {wrong}, t); }}\n");
    }
    src += "    }\n}\n";
    let source = |which: &str| program(&format!("{src}{which}"));
    let cases = Cases::new("held_offsets", &source);
    for (i, wrong) in WRONG.iter().enumerate() {
        let got = cases.agree(i);
        assert_eq!(got.status.code(), Some(3), "{wrong}: {}", show(&got));
    }
}

/// Windows has no memory for the block. The interpreter has no such error, so the text stands here.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn no_memory_for_a_text() {
    let none = runtime(&|path, text| {
        if path != "memory.efe" {
            return text;
        }
        assert_eq!(text.matches("raw.virtual_alloc(").count(), 2);
        text.replace("raw.virtual_alloc(", "windows(") + "\nfn windows(bytes: u64) -> u64 { 0 }\n"
    });
    let of = |src: &str| {
        let got = compile_with(&none, &raw(), &[program(src)]).remove(0);
        let exe = build(&folder("held_memory"), &got, &str::to_owned);
        output(&mut Command::new(exe))
    };
    for (body, bytes, col) in [("s + \"cd\"", 4, 11), ("s[1..]", 1, 11)] {
        let got = of(&format!(
            "fn main() {{\n    let s = \"ab\";\n    print({body});\n}}\n"
        ));
        let said = String::from_utf8_lossy(&got.stderr).replace('\r', "");
        let want = format!("there isn't enough memory for a `str` of {bytes} bytes\n");
        assert!(said.contains(&want), "{said}");
        assert!(said.contains(&format!("main.efe:3:{col}\n")), "{said}");
        assert_eq!(got.status.code(), Some(3));
    }
}

/// A text that nobody else holds grows in place, also when it goes through a function and comes back. Otherwise
/// twice as many would take four times as long.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn appending_takes_no_copy() {
    let src = "fn more(s: str, t: str) -> str { s + t }
fn main() {
    let mut s = \"\";
    let mut t = \"\";
    for i in 0..which() * 100000 {
        s = s + \"x\";
        t = more(t, \"y\");
    }
    print(len(s), len(t), s == t, s[len(s) - 3..], t[..3]);
}
";
    let source = |which: &str| program(&format!("{src}{which}"));
    let cases = Cases::new("held_appending", &source);
    cases.agree(1);
    cases.agree(2);
    // The best of five, since something else may run on the machine.
    let best = |n: usize| {
        let runs = (0..5).map(|_| {
            let begin = Instant::now();
            assert_eq!(output(&mut cases.native(n)).status.code(), Some(0));
            begin.elapsed()
        });
        runs.min().expect("a run")
    };
    let (one, two) = (best(1), best(2));
    println!("100,000 times: {one:?}, 200,000 times: {two:?}");
    assert!(
        two < one * 3 + Duration::from_millis(50),
        "{one:?}, {two:?}"
    );
}

/// Random programs that share, change, return early and drop texts (`held.rs`).
///
/// `EFE_SEEDS=100..140 cargo test --release -p efe_cli --test backend_run_held random_holders` runs others.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn random_holders() {
    let seeds = if std::env::var_os("EFE_SEEDS").is_some() {
        seeds()
    } else {
        (1..=12).collect()
    };
    for few in seeds.chunks(4) {
        std::thread::scope(|scope| {
            for &seed in few {
                scope.spawn(move || {
                    let src = held::source(seed);
                    let source = |which: &str| program(&format!("{src}{which}"));
                    let both = compile(&[source(WHICH), source(WHICH).with_other_counts()]);
                    let usual = Cases::of(&format!("held{seed}"), &both[0], &source);
                    let other = Cases::of(&format!("held{seed}_other"), &both[1], &source);
                    for case in 0..held::CASES {
                        let got = usual.agree(case);
                        if seed % 2 == 0 {
                            assert_eq!(got.status.code(), Some(0), "seed {seed}: {}", show(&got));
                        }
                        let again = output(&mut other.native(case));
                        same(&again, &got, &format!("seed {seed}, case {case}"));
                    }
                });
            }
        });
    }
}
