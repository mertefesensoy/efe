//! What the native backend prints, and what it refuses. None of this runs a program, so
//! it is checked on every system.
//!
//! A debug build runs only a few of these tests, because the backend and the assembler run in the
//! interpreter, which is slow there. CI runs all of them in a release build with Rust's overflow
//! checks on, so an overflow in the interpreter still shows (decision 343).

mod backend_common;

use std::collections::BTreeMap;
use std::path::Path;

use backend_common::planted::{
    BODY, CRASHED, FINE, MARKED, MISSED, PARTS, PLANTED, RIGHT, UNEXCUSED, WAYS,
};
use backend_common::scan::{self, scan, ways};
use backend_common::texts::{refused, refused_in_main, text_with_globals, tool};
use backend_common::whole;
use backend_common::{
    FRAMES, Program, Random, assemble, compile, compile_tool_in, compile_tool_that_exits,
    compile_with, file, functions, golden, ir, modules, on_stack, program, program_part, raw,
    real_runtime, repository, results, run, runtime, runtime_line, stops, text, well_formed,
};

use backend_common::random::{self, LIMIT, SEEDS, STOPS, compile_samples, sample, seeds};

// ----- The text -----

/// The program of the slice: arguments, results, a check that fails, a place for every op
/// that calls, `print` with a label, and an `if`.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_a_program() {
    let slice = program(&text(&file("slice.efe")));
    let got = compile(&[slice.clone(), slice]);
    let part = program_part(&got[0]);
    assert_eq!(scan::program(&part), Vec::<String>::new());
    golden("slice.s", &part);
    assert!(got[0] == got[1], "the same program gave two texts");
}

/// Names from modules, names outside ASCII, results that nobody uses, a `()` as a result,
/// and numbers on both sides of 32 bits.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_calls() {
    let main = "import geo.shapes;\n\nfn nothing() { }\n\nfn größe(a: i64, b: i64) -> i64 { b }\n\n\
        fn main() {\n    nothing();\n    größe(2147483647, 2147483648);\n    größe(-2147483648, -2147483649);\n    \
        print(shapes.area(7));\n}\n";
    let shapes = "pub fn area(side: i64) -> i64 { side + 2147483648 }\n";
    let got = compile(&[modules("main.efe", main, &[("geo.shapes", shapes)])]);
    let part = program_part(&got[0]);
    assert_eq!(scan::program(&part), Vec::<String>::new());
    golden("calls.s", &part);
}

/// A value that a block without a tail gives, as an op of its own.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_constant_without_a_value() {
    let src = "fn main() {\n    let u = { };\n    print(u, { });\n}\n";
    let program = program(src);
    assert_eq!(program.ir.matches(" = const () : ()").count(), 2);
    let part = program_part(&compile(&[program])[0]);
    assert_eq!(part.matches("  call rt.print.text\n").count(), 2, "{part}");
}

/// Every op on texts, and every way that a count goes. `_start` and the places show the global that is made.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_texts() {
    text_with_globals("texts");
}

/// `str(x)`, f-strings and `parse`.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_formats() {
    let got = compile(&[program(&text(&file("formats.efe")))]).remove(0);
    well_formed(&got);
    assert_eq!(assemble(&got, None), "");
    golden("formats.s", &program_part(&got));
}

/// The checker has read each spec, but somebody may write another one into the IR.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_wrong_specs() {
    const NOT: &str = "the native backend can't compile";
    let src = |ty: &str| {
        let value = match ty {
            "f64" => "1.5",
            "str" => "\"a\"",
            "bool" => "true",
            _ => "1",
        };
        format!("fn f(v: {ty}) -> str {{ f\"{{v:>7}}\" }}\nfn main() {{ print(f({value})); }}\n")
    };
    let old = "const \">7\" : str";
    for (ty, specs) in [
        (
            "i64",
            &[
                "7.",
                ".2",
                "65536",
                "99999999999999999999",
                "x7",
                "7xx",
                "<<<",
                "é7",
                "+7",
                " 7",
            ][..],
        ),
        ("f64", &[".65536", "7x", "b", "..2", "7.", "."][..]),
        ("str", &["07", "x", ".1", "0"][..]),
        ("bool", &["07", "o", "5.1"][..]),
    ] {
        assert!(!compile(&[program(&src(ty))])[0].starts_with("error"));
        for spec in specs {
            let mut other = program(&src(ty));
            assert_eq!(other.ir.matches(old).count(), 1, "{}", other.ir);
            other.ir = other.ir.replace(old, &format!("const \"{spec}\" : str"));
            let got = compile(&[other]).remove(0);
            let want = format!(": {NOT} `format` on `{ty}` with this spec yet");
            assert!(got.ends_with(&want), "{spec}: {got}");
        }
    }
    // One that isn't a constant.
    let mut other = program(&src("str"));
    let (from, to) = ("format %v, %0", "format %v, %v");
    assert_eq!(other.ir.matches(from).count(), 1, "{}", other.ir);
    other.ir = other.ir.replace(from, to);
    let got = compile(&[other]).remove(0);
    let want = format!("{NOT} `format` with a spec that is no constant yet");
    assert!(got.ends_with(&want), "{got}");
}

/// A program that counts its calls: at the start of each function, and before each way out.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_counting() {
    let src = "fn nothing() { }\n\n\
        fn down(n: i64) -> i64 {\n    if n == 0 {\n        return 7;\n    }\n    down(n - 1)\n}\n\n\
        fn main() {\n    nothing();\n    print(down(3));\n}\n";
    let got = compile(&[program(src)]);
    let part = program_part(&got[0]);
    assert_eq!(scan::program(&part), Vec::<String>::new());
    golden("counts.s", &part);
}

/// The runtime's role: loops, variables, conversions, `!`, an `if` with a value, `return`
/// inside a region, what replaces a call of `raw`, and a failed check, which gives its
/// place to `rt.fail.internal`. The assembler takes the text.
///
/// The scan for counts leaves this text out, as section 6 of `backend.md` says: `raw.frame()`
/// stands in a function of the test's own here, and only `rt.report.…` may take that address.
/// So it isn't the text of a program.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_regions() {
    let raw = text(&repository().join("runtime/raw.efe"));
    let fail = "pub fn internal(place: u64) { }\n";
    let entry = text(&file("regions.efe"));
    let ir = modules("main.efe", &entry, &[("raw", &raw), ("fail", fail)]).ir;
    // What `raw.s` has, as far as this program uses it.
    let rest = ".data\nrt.raw.state:\n  .zero 48\n".to_owned();
    let got = backend_common::results(&tool("functions"), &[ir, rest]);
    golden("regions.s", got[0].strip_suffix('\n').expect("a line"));
    assert_eq!(got[1], "assembled: \n");
}

/// One function for each op and type.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_every_op() {
    let got = compile(&[program(&text(&file("ops.efe")))]).remove(0);
    let part = program_part(&got);
    assert_eq!(scan::program(&part), Vec::<String>::new());
    golden("ops.s", &part);
}

/// The code for the whole types of increment 2.
#[test]
fn the_text_of_whole_numbers() {
    let got = compile(&[program(&text(&file("whole.efe")))]).remove(0);
    let part = program_part(&got);
    assert_eq!(scan::program(&part), Vec::<String>::new());
    golden("whole.s", &part);
    assert_eq!(assemble(&got, None), "");
}

/// `match` with each kind of pattern: bounds with a sign and without one, constants that an
/// instruction can't hold, and arms that give a value, do something, or leave.
#[test]
fn the_text_of_match() {
    let got = compile(&[program(&text(&file("match.efe")))]).remove(0);
    let part = program_part(&got);
    assert_eq!(scan::program(&part), Vec::<String>::new());
    golden("match.s", &part);
    assert_eq!(assemble(&got, None), "");
}

/// `for` with each kind of bounds: those that need no check, with a sign and without one, and those
/// that are checked. Also a range without an end, and one that only a `print` reads.
#[test]
fn the_text_of_for() {
    let got = compile(&[program(&text(&file("for.efe")))]).remove(0);
    let part = program_part(&got);
    assert_eq!(scan::program(&part), Vec::<String>::new());
    golden("for.s", &part);
    assert_eq!(assemble(&got, None), "");
}

/// Every way through a function, and values that aren't numbers.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_every_way() {
    let main = "import flow;\nfn main() { flow.show(); }\n";
    let flow = text(&file("flow.efe"));
    let got = compile(&[modules("main.efe", main, &[("flow", &flow)])]).remove(0);
    let part = program_part(&got);
    assert_eq!(scan::program(&part), Vec::<String>::new());
    golden("flow.s", &part);
}

/// A whole text: the assembler takes it, and it keeps to what `well_formed` asks.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_whole_text() {
    let got = compile(&[program(&text(&file("slice.efe")))]).remove(0);
    assert_eq!(assemble(&got, None), "");

    well_formed(&got);
    let functions = functions(&got);
    assert!(functions.len() > 15, "{functions:?}");
    // A run can't show all of `_start`: the chain of frames would end without the first `mov`
    // too, as long as Windows starts a program with 0 in `rbp`.
    let start = "_start:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  mov qword ptr [rip + rt.raw.top], rbp
  mov dword ptr [rip + rt.raw.calls], -1
  call rt.start.begin
  call fn.main
  mov qword ptr [rsp], 0
  call rt.start.finish
  int3
end.0:
";
    assert!(got.contains(start), "{got}");
    // Each group in its place, and nothing that isn't reached.
    let names: Vec<&str> = functions.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names[..4], ["_start", "fn.add", "fn.which", "fn.main"]);
    let first_raw = names.iter().position(|n| n.starts_with("rt.raw."));
    assert!(
        names[first_raw.expect("a stub")..]
            .iter()
            .all(|n| n.starts_with("rt.raw."))
    );
}

/// The same input gives the same text, whatever was compiled before it in this process.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_same_text_twice() {
    let slice = program(&text(&file("slice.efe")));
    let other = program("fn main() { print(\"another\", 7_i64); }");
    let got = compile(&[slice.clone(), other, slice]);
    assert_eq!(got[0], got[2]);
    assert_ne!(got[0], got[1]);
}

/// An error marks at least one character, even if its place is empty. `efe ir` gives no op
/// such a place so far, so the IR is changed here.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn marks_at_least_one_character() {
    let mut p =
        program("fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\nfn main() { add(1, 2); }\n");
    let places = |p: &Program| {
        let got = compile(std::slice::from_ref(p)).remove(0);
        let at = got.find("places.0:\n").expect("the table") + 10;
        got[at..].lines().next().expect("an entry").to_owned()
    };
    assert_eq!(places(&p), "  .long 0, 5, 5");
    assert!(p.ir.contains("@2:5..2:10"), "{}", p.ir);
    p.ir = p.ir.replace("@2:5..2:10", "@2:5..2:5");
    assert_eq!(places(&p), "  .long 0, 5, 1");
}

/// The driver, as a user starts it: it reads the files, and writes the same text or says
/// why there is none.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_driver() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("backend-driver");
    std::fs::create_dir_all(folder.join("geo")).expect("make a folder");
    let main = "import geo.shapes;\nfn main() { print(shapes.grow(1)); }\n";
    let shapes = "pub fn grow(n: i64) -> i64 { n + 1 }\n";
    let good = modules("main.efe", main, &[("geo.shapes", shapes)]);
    let bad = program("fn main() { print(1.5_f16); }\n");
    let write = |name: &str, text: &str| {
        std::fs::write(folder.join(name), text).expect("write a file");
    };
    write("geo/shapes.efe", shapes);
    let driver = repository().join("compiler/backend_check.efe");
    let raw = repository().join("runtime/raw.s");
    let run = |program: &Program, runtime: &str| {
        write("runtime.ir", runtime);
        write("main.efe", &program.files[0].1);
        write("main.ir", &program.ir);
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_efe"))
            .current_dir(&folder)
            .arg("run")
            .arg(&driver)
            .args(["--", "main.efe", "main.ir", "runtime.ir"])
            .arg(&raw)
            .arg("app.s")
            .output()
            .expect("run efe");
        (
            out.status.code(),
            String::from_utf8(out.stderr).expect("UTF-8"),
        )
    };
    assert_eq!(run(&good, real_runtime()), (Some(0), String::new()));
    let want = compile(std::slice::from_ref(&good)).remove(0);
    assert_eq!(text(&folder.join("app.s")), want);

    let why = "main.efe:1:19: the native backend can't compile `const` on `f16` yet\n";
    assert_eq!(run(&bad, real_runtime()), (Some(4), why.to_owned()));

    // Broken IR. The names are those of the files, and the program's error comes first.
    let broken = real_runtime().replacen("  return", "  retrun", 1);
    let line = 1 + broken[..broken.find("retrun").expect("it is there")]
        .matches('\n')
        .count();
    let (status, why) = run(&good, &broken);
    assert_eq!(status, Some(4));
    let first = format!("runtime.ir:{line}:3: ");
    assert!(why.starts_with(&first), "{why}");
    assert!(why.contains("\n  it comes from runtime/"), "{why}");
    let mut also = good.clone();
    also.ir = good.ir.replacen("  return", "  retrun", 1);
    let (status, why) = run(&also, &broken);
    assert_eq!(status, Some(4));
    assert!(why.starts_with("main.ir:"), "{why}");
    assert!(
        why.contains("\n  it comes from .\\geo\\shapes.efe:1:"),
        "{why}"
    );
    assert_eq!(text(&folder.join("app.s")), want, "the old text stays");
}

/// A user's own module `raw` is a module like any other.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_program_may_have_a_module_raw() {
    let main = "import raw;\nfn main() { print(raw.load64(5)); }";
    let own = "pub fn load64(at: i64) -> i64 { at + 1 }";
    let got = compile(&[modules("main.efe", main, &[("raw", own)])]).remove(0);
    assert!(
        program_part(&got).contains("  call fn.raw.load64\n"),
        "{got}"
    );
    assert!(program_part(&got).contains("\nfn.raw.load64:\n"), "{got}");
}

// ----- Counts -----

/// The scan finds the one planted line in each piece, and none that is right. `EFE_SHOW=1`
/// prints why it takes each for an error.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_scan_finds_what_was_planted() {
    let none = Vec::<String>::new();
    let whole = |piece: &str| {
        if piece.split('\n').next().is_some_and(|l| l.ends_with(':')) {
            piece.to_owned()
        } else {
            format!("{BODY}  {piece}")
        }
    };
    let one = |text: &str, marks: &[&str]| {
        let found = scan(text, marks);
        assert_eq!(found.len(), 1, "{text}\n{found:#?}");
        if std::env::var_os("EFE_SHOW").is_some() {
            println!("{}", found[0]);
        }
    };
    assert_eq!(scan(BODY, &[]), none);
    for piece in PLANTED {
        one(&whole(piece), &[]);
    }
    for (label, line, marks) in UNEXCUSED {
        one(&format!("{label}\n  {line}"), marks);
    }
    for piece in MARKED {
        assert_eq!(scan(piece, &["count", "plain"]), none, "{piece}");
        one(piece, &[]);
    }
    for piece in FINE.into_iter().chain(MISSED) {
        assert_eq!(scan(&whole(piece), &[]), none, "{piece}");
    }
}

/// The same for the ways through whole functions, with the numbers of the lines.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_scan_follows_every_way() {
    let whole = |piece: &str| -> String {
        let lines = piece.split('\n').map(|line| {
            let part = PARTS.iter().find(|p| p.0 == line);
            part.map_or_else(|| format!("{line}\n"), |p| p.1.to_owned())
        });
        lines.collect()
    };
    for (piece, want) in WAYS {
        let found = ways(&whole(piece));
        let lines: Vec<usize> = found
            .iter()
            .map(|f| f.split(':').next().unwrap_or("").parse().expect("a line"))
            .collect();
        assert_eq!(lines, want, "{piece}\n{found:#?}");
        if std::env::var_os("EFE_SHOW").is_some() {
            println!("{}", found.join("\n"));
        }
    }
    for piece in RIGHT {
        let text = whole(piece);
        assert_eq!(ways(&text), Vec::<String>::new(), "{piece}");
        assert_eq!(
            scan(&text, &["count", "plain"]),
            Vec::<String>::new(),
            "{piece}"
        );
    }
}

/// Each program that crashed is found by the rule that was made for it, and by no other one.
/// So the test fails without that rule.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_scan_finds_what_crashed() {
    for (want, text) in CRASHED {
        assert_eq!(scan::program(text), [want]);
    }
}

/// `raw.s` has no mark, and the scan finds nothing in all of it.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn raw_touches_no_count() {
    assert_eq!(scan(&raw(), &[]), Vec::<String>::new());
    assert_eq!(ways(&raw()), Vec::<String>::new());
}

/// A mark says that something else has checked the address. So only the file that replaces
/// a call of `raw` may print `# plain`, and the one with the loop of a stack probe, on that one
/// line. And only `count.efe` may print `# count`.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn marks_stand_in_their_files() {
    const PROBE: &str = r#"+ "  sub rcx, 4096\n  mov dword ptr [rcx], eax   # plain\n""#;
    let mut probes = 0;
    let mut seen = Vec::new();
    for entry in std::fs::read_dir(repository().join("compiler/backend")).expect("a folder") {
        let path = entry.expect("an entry").path();
        for line in text(&path).lines() {
            if path.ends_with("body.efe") && line.trim() == PROBE {
                probes += 1;
                continue;
            }
            for after in line.split('#').skip(1) {
                let after = after.trim_start();
                if after.starts_with("plain") || after.starts_with("count") {
                    seen.push((
                        path.file_name().expect("a name").to_owned(),
                        after[..5].to_owned(),
                    ));
                }
            }
        }
    }
    assert_eq!(probes, 1);
    assert!(!seen.is_empty());
    for (name, mark) in seen {
        assert!(
            name == "calls.efe" && mark == "plain" || name == "count.efe" && mark == "count",
            "`# {mark}` in {name:?}"
        );
    }
}

// ----- The runtime -----

/// `raw.s` is cut into functions only if it keeps to its rules.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_a_wrong_raw() {
    const START: &str = "push rbp\n  mov rbp, rsp\n  ";
    const END: &str = "lea rsp, [rbp]\n  pop rbp\n  ret\n";
    // Each case stands after the first two lines, so its own first line is line 3.
    let function = |name: &str, body: &str| format!("rt.raw.{name}:\n  {START}{body}{END}");
    let cases = [
        (
            function("a", "") + &function("b", "sub rsp, 4080\n  "),
            "rt.raw.a rt.raw.b ",
        ),
        // The second half of a function that leaves `.text` and comes back.
        (
            function("a", "") + ".data\nrt.raw.x:\n  .quad 0\n.text\n  ret\n",
            "13: the first statement in `.text`, also after coming back to it, must be the label of a function",
        ),
        (
            function("a", "") + ".data\nrt.raw.x:\n  .quad 0\n.text\n.L1:\n  ret\n",
            "13: the first statement in `.text`, also after coming back to it, must be the label of a function",
        ),
        (
            function("a", "") + ".data\nrt.raw.x:\n  .quad 0\n.text\n" + &function("b", ""),
            "rt.raw.a rt.raw.b ",
        ),
        (
            "  ret\n".to_owned(),
            "3: the first statement in `.text`, also after coming back to it, must be the label of a function",
        ),
        (
            "rt.raw.a:\n  mov rbp, rsp\n".to_owned(),
            "4: a function must start with `push rbp` and `mov rbp, rsp`",
        ),
        (
            function("a", "sub rsp, 4096\n  "),
            "6: a frame must be a multiple of 16, from 16 to 4080",
        ),
        (
            function("a", "sub rsp, 24\n  "),
            "6: a frame must be a multiple of 16, from 16 to 4080",
        ),
        (
            function("a", "mov eax, eax\n  sub rsp, 16\n  "),
            "7: nothing but the prologue and the epilogue may change or copy `rsp` or `rbp`",
        ),
        (
            function("a", "mov rbp, rax\n  "),
            "6: nothing but the prologue and the epilogue may change or copy `rsp` or `rbp`",
        ),
        (
            function("a", "mov rax, rbp\n  "),
            "6: nothing but the prologue and the epilogue may change or copy `rsp` or `rbp`",
        ),
        (
            function("a", "mov qword ptr [rbp - 16], rsp\n  "),
            "6: nothing but the prologue and the epilogue may change or copy `rsp` or `rbp`",
        ),
        (
            function(
                "a",
                "sub rsp, 16\n  mov rcx, qword ptr [rbp + 16]\n  lea r9, [rbp - 16]\n  ",
            ),
            "rt.raw.a ",
        ),
        (
            function("a", "push rax\n  "),
            "6: nothing but the prologue and the epilogue may use the stack this way",
        ),
        (
            format!("rt.raw.a:\n  {START}sub rsp, 16\n  pop rbp\n  ret\n"),
            "7: `lea rsp, [rbp]` must stand before `pop rbp`",
        ),
        (format!("rt.raw.a:\n  {START}pop rbp\n  ret\n"), "rt.raw.a "),
        (
            format!("rt.raw.a:\n  {START}ret\n"),
            "6: `pop rbp` and `ret` must follow one another",
        ),
        (
            format!("rt.raw.a:\n  {START}pop rbp\n  int3\n"),
            "7: `pop rbp` and `ret` must follow one another",
        ),
        (
            format!("rt.raw.a:\n  {START}mov eax, eax\n") + &function("b", ""),
            "7: the function `rt.raw.a` must end with `ret`, `int3` or `jmp`",
        ),
        (
            function("a", "") + &function("a", ""),
            "9: the label `rt.raw.a` stands here for the second time",
        ),
        (
            function("a", ".L1:\n  ") + &function("b", ".L1:\n  "),
            "13: the label `.L1` stands here for the second time",
        ),
        (
            function("a", ".L1000:\n  "),
            "6: a local label must be `.L1` to `.L999`",
        ),
        (
            function("a", ".L0:\n  "),
            "6: a local label must be `.L1` to `.L999`",
        ),
        (
            "rt.copy:\n".to_owned(),
            "3: a name here must be `rt.raw.<name>`",
        ),
        (
            function("a", "") + ".data\nconst.3:\n  .quad 0\n",
            "10: a name here must be `rt.raw.<name>`",
        ),
        (
            ".p2align 4, 0xcc\n".to_owned() + &function("a", ""),
            "3: the first statement in `.text`, also after coming back to it, must be the label of a function",
        ),
        (
            function("a", ".byte 0x90\n  "),
            "6: only labels and instructions may stand in `.text`: the backend adds the padding, and data has its own sections",
        ),
        (
            function("a", "") + ".section .pdata,\"dr\"\n",
            "9: the backend writes the unwind tables itself",
        ),
        (
            function("a", "call fn.main\n  "),
            "6: a function here may call only Windows and functions of this file",
        ),
        (
            function(
                "a",
                "sub rsp, 48\n  call rt.raw.b\n  call qword ptr [rip + __imp_Sleep]   # wait\n  ",
            ),
            "rt.raw.a ",
        ),
        (
            format!("rt.raw.a:\n  {START}sub rsp, 48\n  jmp qword ptr [rip + __imp_ExitProcess]\n"),
            "7: a function here may jump only to its own labels",
        ),
        // Less than 32 bytes for Windows and 16 for the place, and nothing of the function
        // before it that counts for this one.
        (
            function("a", "sub rsp, 32\n  call qword ptr [rip + __imp_Sleep]\n  "),
            "7: a function that calls Windows needs `sub rsp, 48` or more, because Windows may write to the 32 bytes from `rsp` on",
        ),
        (
            function("a", "call qword ptr [rip + __imp_Sleep]\n  "),
            "6: a function that calls Windows needs `sub rsp, 48` or more, because Windows may write to the 32 bytes from `rsp` on",
        ),
        (
            function("a", "sub rsp, 64\n  ")
                + &function("b", "call qword ptr [rip + __imp_Sleep]\n  "),
            "13: a function that calls Windows needs `sub rsp, 48` or more, because Windows may write to the 32 bytes from `rsp` on",
        ),
        (
            function("a", "mov eax, é\n  "),
            "6: only ASCII may stand here",
        ),
    ];
    let mut raws: Vec<String> = cases
        .iter()
        .map(|c| format!(".intel_syntax noprefix\n.text\n{}", c.0))
        .collect();
    raws.push(".text\n".to_owned());
    raws.push(".intel_syntax noprefix\nrt.raw.a:\n".to_owned());
    let mut want: Vec<&str> = cases.iter().map(|c| c.1).collect();
    want.push("1: the first line must be `.intel_syntax noprefix`");
    want.push("2: this stands outside of any section");
    let got = on_stack(|| run(&tool("cut"), &raws));
    assert_eq!(got.lines().count(), raws.len());
    for ((raw, want), got) in raws.iter().zip(want).zip(got.lines()) {
        assert_eq!(
            got.strip_prefix("runtime/raw.s:").unwrap_or(got),
            want,
            "{raw}"
        );
    }
}

const FINE_PROGRAM: &str = "fn main() { print(\"a\", f()); }\nfn f() -> i64 { 1 }";

/// The error for a program that is fine, with `new` in place of `old` in one file of the
/// runtime. `old` stands there once.
fn with_runtime(file: &str, old: &str, new: &str) -> String {
    let change = |path: &str, text: String| {
        if path == file {
            assert_eq!(text.matches(old).count(), 1, "{old}");
            text.replace(old, new)
        } else {
            text
        }
    };
    let got = compile_with(&runtime(&change), &raw(), &[program(FINE_PROGRAM)]).remove(0);
    got.lines().next().unwrap_or("").to_owned()
}

/// The backend looks at the runtime before it prints a call of it.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_another_runtime() {
    // LINE is the line in the runtime's file where the change starts.
    let cases = [
        // Nothing is wrong with this one, so the others say something.
        (
            "print.efe",
            "output.byte(32);",
            "output.byte(33);",
            ".intel_syntax noprefix",
        ),
        (
            "print.efe",
            "/// The bytes of the text object `s`, as they are.\npub fn text(s: u64) {",
            "pub fn text(s: u64, more: u64) {",
            "error: runtime/print.efe:LINE:1: the runtime's function `print.text` should be `(u64) -> ()`, but it is `(u64, u64) -> ()`",
        ),
        (
            "print.efe",
            "pub fn space() {",
            "pub fn blank() {",
            "error: runtime/print.efe: the function `print.space` is missing",
        ),
        (
            "raw.efe",
            "/// Ends the program.\npub fn exit(status: u64) { }",
            "pub fn sleep(ms: u64) { }\npub fn exit(status: u64) { }",
            "error: runtime/raw.efe:LINE:1: the native backend doesn't know the runtime's function `raw.sleep`",
        ),
        (
            "print.efe",
            "output.byte(32);",
            "output.byte(u64(abs(-32_i64)));",
            "error: runtime/print.efe:LINE:21: the native backend can't compile `abs` yet",
        ),
        // A cycle of one function, and of two. Of these, the first call in the file is shown.
        (
            "print.efe",
            "output.byte(32);",
            "space();",
            "error: runtime/print.efe:LINE:5: a call in the runtime leads back to its own function",
        ),
        (
            "print.efe",
            "output.byte(32);\n}\n\npub fn line() {",
            "line();\n}\n\npub fn line() {\n    space();",
            "error: runtime/print.efe:LINE:5: a call in the runtime leads back to its own function",
        ),
        (
            "print.efe",
            "pub fn space() {",
            "let G = 1;\npub fn space() {",
            "error: runtime/print.efe:LINE:1: the native backend can't compile a global yet",
        ),
    ];
    for (file, old, new, want) in cases {
        let line = runtime_line(file, old);
        let want = want.replace("LINE", &line.to_string());
        assert_eq!(with_runtime(file, old, new), want, "{new}");
    }
    // A stub that isn't there.
    let less = raw().replace("rt.raw.exit:", "rt.raw.leave:");
    let got = compile_with(real_runtime(), &less, &[program("fn main() { }")]).remove(0);
    assert_eq!(
        got,
        "error: runtime/raw.s: the function `rt.raw.exit` is missing"
    );
    // One that calls itself. What the runtime needs of the stack couldn't be said then.
    let call = "  call qword ptr [rip + __imp_ExitProcess]\n";
    assert_eq!(raw().matches(call).count(), 1);
    let around = raw().replace(call, &format!("  call rt.raw.exit\n{call}"));
    let got = compile_with(real_runtime(), &around, &[program("fn main() { }")]).remove(0);
    assert_eq!(
        got,
        "error: runtime/raw.s: a call leads back to its own function"
    );
}

// ----- The third net -----

/// What the lines `//! ` below each function in `cases` say about the third net's answer, as
/// `label:line: why`. The file is the module `label`, and starts on this line. `ordinary: `
/// is only for the module with that name.
fn expected(label: &str, first: usize, cases: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = 0;
    for (n, text) in cases.lines().enumerate() {
        if text.starts_with("fn ") || text.starts_with("pub fn ") {
            line = first + n;
        }
        let Some(why) = text.strip_prefix("//! ") else {
            continue;
        };
        let why = match why.split_once(": ") {
            Some(("ordinary", _)) if label != "ordinary" => continue,
            Some(("ordinary" | "both", why)) => why,
            _ => why,
        };
        out.push(format!("{label}:{line}: {why}"));
    }
    out
}

/// What the third net refuses, as `expected` writes it: without the column, and without the
/// module of a function that isn't one of `raw`.
fn net(args: &[String]) -> Vec<String> {
    let got = results(&tool("addresses"), args).remove(0);
    got.lines()
        .map(|line| {
            let mut parts = line.splitn(4, ':');
            let mut part = || parts.next().expect("label:line:column: why");
            let (label, line, _, why) = (part(), part(), part(), part());
            format!("{label}:{line}:{}", why.replace(&format!("`{label}."), "`"))
        })
        .collect()
}

/// The names of the functions of a file, as `label.name`, whose line starts so.
fn names(label: &str, text: &str, start: &str) -> Vec<String> {
    let lines = text.lines().filter_map(|l| l.strip_prefix(start));
    lines
        .map(|l| format!("{label}.{}", l.split('(').next().expect("a name")))
        .collect()
}

/// The design's accepted and refused functions, and more for each row of the table. The
/// refused ones stand in a file that may call everything, and in one that may not.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_third_net() {
    const RIGHT: [&str; 9] = [
        "list", "heap", "tables", "tensors", "output", "remove", "report", "text", "free",
    ];
    let read = |name: &str| text(&file(&format!("addresses/{name}")));
    let cases = read("cases.efe");
    let mut entry = "import ordinary;\nimport owner;\n".to_owned();
    let mut entries = names("ordinary", &cases, "pub fn ");
    entries.extend(names("owner", &cases, "pub fn "));
    assert_eq!(entries.len(), 2 * 119);
    for label in RIGHT {
        entry += &format!("import {label};\n");
        entries.extend(names(
            label,
            &read(&format!("right/{label}.efe")),
            "pub fn ",
        ));
    }
    // These two are given an address by the runtime itself.
    entries.retain(|e| !["heap.fnv", "output.write_all"].contains(&e.as_str()));
    let ir = ir(&(entry + "fn main() { }\n"), &|path| match path {
        "ordinary.efe" | "owner.efe" => cases.clone(),
        "raw.efe" => read(path),
        _ => read(&format!("right/{path}")),
    });
    let got = net(&[
        ir,
        entries.join(" "),
        "owner heap output report tables remove".to_owned(),
        "owner tensors".to_owned(),
        "owner heap".to_owned(),
        "owner free".to_owned(),
        "report".to_owned(),
    ]);
    let new = read("raw.efe")
        .lines()
        .position(|l| l.starts_with("pub fn load_new("));
    let mut want = vec![format!(
        "raw:{}: the native backend doesn't know what the runtime's function `load_new` takes",
        new.expect("it is there") + 1
    )];
    want.extend(expected("ordinary", 1, &cases));
    want.extend(expected("owner", 1, &cases));
    assert_eq!(got, want);
}

/// What a parameter is goes on to the callers, one function in each round if the callers stand
/// first. Addresses and objects are each alone here, since one of them would keep the net going
/// for the other.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_third_net_goes_on_to_the_callers() {
    let read = |_: &str| text(&file("addresses/raw.efe"));
    let chain = |given: &str, last: &str| {
        let src = format!(
            "import raw;\nfn start(xs: u64) {{ f1({given}); }}\nfn f1(p: u64) {{ f2(p); }}\n\
             fn f2(p: u64) {{ f3(p); }}\nfn f3(p: u64) {{ {last}(p); }}\nfn main() {{ }}\n"
        );
        let mut args = vec![ir(&src, &read), "start".to_owned()];
        args.extend((0..5).map(|_| String::new()));
        let mut got = net(&args);
        got.retain(|line| !line.starts_with("raw:"));
        got
    };
    assert_eq!(
        chain("xs", "raw.load8"),
        [":2: generated code calls `start`, so its parameter 1 can't be an address"]
    );
    assert_eq!(
        chain("xs + 16", "raw.keep"),
        [":2: argument 1 of `f1` is an object, so it can't come from `add`"]
    );
}

/// The runtime passes as it is, with the backend's own lists. The file that asks for a frame
/// can only read from it.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_frame_is_only_read() {
    let uses = text(&file("addresses/frames.efe"));
    let mut first = 0;
    let with_uses = runtime(&|path, text| {
        if path == "report.efe" {
            text + &uses
        } else {
            text
        }
    });
    first += text(&repository().join("runtime/report.efe"))
        .lines()
        .count()
        + 1;
    assert_eq!(net(&[with_uses]), expected("report", first, &uses));
    assert_eq!(net(&[real_runtime().to_owned()]), Vec::<String>::new());
}

/// The third net in the real files, since their lists aren't those of the design's cases. Five
/// faults at once: the net gives all of them, and the backend shows the first with its whole
/// place. A program's own error comes before.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_third_net_on_the_runtime() {
    const DOC: &str = "/// The bytes of the text object `s`, as they are.\n";
    let text_of = format!("{DOC}pub fn text(s: u64) {{");
    // A file, what stands there and what does then, on one line, and what is wrong with it.
    let faults = [
        (
            "output",
            "let n = raw.load64(raw.state() + 32);\n    if n < 65536 {",
            "let n = raw.load64(raw.frame() + 32);\n    if n < 65536 {",
            "this file may not call `raw.frame`",
        ),
        (
            "report",
            "raw.exit(3);",
            "raw.store64(raw.state() + 8, 0);",
            "this file may ask for a frame, so it only reads, and may not call `raw.store64`",
        ),
        (
            "print",
            &text_of,
            &format!("{DOC}pub fn text(s: u64) {{ output.byte(raw.load32(s));"),
            "generated code calls `text`, so its parameter 1 can't be an address",
        ),
        (
            "print",
            "output.byte(32);",
            "output.byte(raw.load8(raw.plain(raw.state())));",
            "this file may not call `raw.plain`",
        ),
        (
            "print",
            "    output.line();",
            "    output.byte(raw.load8(raw.state() - 8));",
            "argument 1 of `raw.load8` is an address, so it can't start with `sub`",
        ),
    ];
    let broken = runtime(&|path, mut text| {
        for (label, old, new, _) in &faults {
            if path == format!("{label}.efe") {
                assert_eq!(text.matches(old).count(), 1, "{old}");
                text = text.replace(old, new);
            }
        }
        text
    });
    let want = faults.map(|(label, old, _, why)| {
        let line = runtime_line(&format!("{label}.efe"), old);
        format!("{label}:{line}: {why}")
    });
    assert_eq!(net(std::slice::from_ref(&broken)), want);

    let float = program("fn main() { print(1.5_f16); }");
    let got = compile_with(&broken, &raw(), &[program(FINE_PROGRAM), float]);
    let line = runtime_line("output.efe", faults[0].1);
    let first = format!("error: runtime/output.efe:{line}:24: {}", faults[0].3);
    assert_eq!(got[0], first);
    assert_eq!(
        got[1],
        "error: main.efe:1:19: the native backend can't compile `const` on `f16` yet"
    );
}

/// An IR file that the reader refuses is shown with its own place and with the one in the
/// source. That is a file of the runtime for the runtime's, and one of the program for the
/// program's, also if both have a module `output`. The program's error comes first.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_broken_ir_with_both_places() {
    // `new` in place of `old`, which stands in one line that ends in `place`.
    let broken = |ir: &str, old: &str, new: &str, place: &str| {
        let lines: Vec<&str> = ir.lines().collect();
        let hits: Vec<usize> = (0..lines.len())
            .filter(|&n| lines[n].contains(old) && lines[n].ends_with(place))
            .collect();
        assert_eq!(hits.len(), 1, "{old} {place}");
        let mut lines: Vec<String> = lines.iter().map(|&l| l.to_owned()).collect();
        lines[hits[0]] = lines[hits[0]].replace(old, new);
        (lines.join("\n") + "\n", hits[0] + 1)
    };
    let main = "import output;\nfn main() {\n    print(output.half(5_i64));\n}\n";
    let half = "// Half of it.\npub fn half(n: i64) -> i64 { n / 2 }\n";
    let good = modules("src/main.efe", main, &[("output", half)]);
    // One that can't be read, and one that breaks a rule.
    let at = runtime_line("output.efe", "raw.store64(raw.state() + 16, handle);");
    let (unread, line) = broken(
        real_runtime(),
        "@raw.store64(%2, %handle)",
        "@raw.store64(%2, %gone)",
        &format!(" @output:{at}:5..{at}:42"),
    );
    let gone = format!(
        "error: runtime.ir:{line}:25: `%gone` isn't defined before this\n  it comes from runtime/output.efe:{at}:5"
    );
    let at = runtime_line("wide.efe", "while left > 0 {");
    let (wrong, line) = broken(
        real_runtime(),
        "condition %10",
        "condition %9",
        &format!(" @wide:{at}:11..{at}:19"),
    );
    let condition = format!(
        "error: runtime.ir:{line}:5: a condition is a `bool`\n  it comes from runtime/wide.efe:{at}:11"
    );

    // The same two in the program, one in the entry file, and one that has no place there.
    let mut unread_program = good.clone();
    let (ir, line) = broken(
        &good.ir,
        "div %n, %0",
        "div %n, %gone",
        " @output:2:30..2:35",
    );
    unread_program.ir = ir;
    let div = format!(
        "error: main.ir:{line}:16: `%gone` isn't defined before this\n  it comes from src\\output.efe:2:30"
    );
    let mut wrong_program = good.clone();
    let (ir, line) = broken(&good.ir, "return %1", "return", " @output:2:30..2:35");
    wrong_program.ir = ir;
    let end = format!(
        "error: main.ir:{line}:3: this `return` needs a value\n  it comes from src\\output.efe:2:30"
    );
    let mut entry = good.clone();
    let (ir, line) = broken(&good.ir, "print %1", "print %gone", " @3:5..3:30");
    entry.ir = ir;
    let print = format!(
        "error: main.ir:{line}:9: `%gone` isn't defined before this\n  it comes from src/main.efe:3:5"
    );
    let mut nothing = good.clone();
    nothing.ir = "efe-ir 2\n".to_owned();

    let programs = [good, unread_program, wrong_program, entry, nothing];
    let say = |runtime: &str| compile_with(runtime, &raw(), &programs);
    let got = say(real_runtime());
    assert!(!got[0].starts_with("error: "), "{}", got[0]);
    assert_eq!(got[1..4], [div, end, print]);
    assert!(got[4].starts_with("error: main.ir:1:"), "{}", got[4]);
    assert_eq!(got[4].lines().count(), 1, "{}", got[4]);
    // With a broken runtime, only the program that is right gets another answer.
    for (runtime, why) in [(unread, gone), (wrong, condition)] {
        let also = say(&runtime);
        assert_eq!(also[0], why);
        assert_eq!(also[1..], got[1..]);
    }
}

/// Sums and decimal text of numbers of two words, against Rust's `u128`.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn wide_numbers() {
    let tool = compile_tool_in("runtime", &text(&file("tools/wide.efe")));
    let half = 1_u64 << 32;
    let mut words = vec![
        0,
        1,
        9,
        10,
        999_999_999,
        1_000_000_000,
        half - 1,
        half,
        half + 1,
    ];
    words.extend([
        (1 << 63) - 1,
        1 << 63,
        (1 << 63) + 1,
        10_u64.pow(19),
        u64::MAX - 1,
        u64::MAX,
    ]);
    let mut pairs = Vec::new();
    for &high in &words {
        pairs.extend(words.iter().map(|&low| (high, low)));
    }
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    pairs.extend((0..400).map(|i| (random.next() >> (i % 64), random.next() >> (i / 7 % 64))));

    let args: Vec<String> = pairs
        .iter()
        .flat_map(|p| [p.0.to_string(), p.1.to_string()])
        .collect();
    let got = on_stack(|| run(&tool, &args));
    assert_eq!(got.lines().count(), pairs.len());
    for ((high, low), got) in pairs.iter().zip(got.lines()) {
        let number = u128::from(*high) << 64 | u128::from(*low);
        let group = |n: u32| number / 10_u128.pow(9 * n) % 1_000_000_000;
        let sum = u128::from(*high) + u128::from(*low);
        let product = u128::from(*high) * u128::from(*low);
        let want = format!(
            "{} {} {} {} {} {} {} {} {}",
            group(4),
            group(3),
            group(2),
            group(1),
            group(0),
            sum >> 64,
            sum as u64,
            product >> 64,
            product as u64
        );
        assert_eq!(got, want, "{high} {low}");
    }

    let mut signed = vec![0, 1, -1, i64::MAX, i64::MIN, i64::MIN + 1];
    signed.extend((0..100).map(|i| random.next() as i64 >> (i % 64)));
    let mut args: Vec<String> = signed.iter().map(i64::to_string).collect();
    args.push("size".to_owned());
    let want: String = signed
        .iter()
        .map(|v| format!("{}\n", v.unsigned_abs()))
        .collect();
    assert_eq!(on_stack(|| run(&tool, &args)), want);
}

/// The runtime's `**` against 128 bits, on every system: the powers that fit each type, those of any
/// size in two words, and which ones it refuses. A refusal ends the run, so each has its own.
#[test]
fn whole_powers() {
    let tool = compile_tool_that_exits(&text(&file("tools/power.efe")));
    let mut args = Vec::new();
    let mut refused = Vec::new();
    let mut want = String::new();
    let mut lines = 0;
    let mut add = |line: [String; 4]| {
        want += &line[3];
        want.push('\n');
        args.extend(line.into_iter().take(3));
        lines += 1;
    };
    // The order of the codes.
    let types = [0, 1, 2, 3, 6, 7, 4, 5, 8].map(|k| whole::TYPES[k]);
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for (i, t) in types.into_iter().enumerate() {
        let mut pairs = Vec::new();
        for a in t.bases(&[2, 3]) {
            pairs.extend(t.exponents().into_iter().map(|n| (a, n)));
        }
        for _ in 0..60 {
            // Numbers of every size, and exponents that often fit.
            let bits = random.next() % 64;
            let a = i128::from(random.next() >> bits);
            let a = if random.next() % 2 == 0 { a } else { -a };
            pairs.push((a, i128::from(random.next() % 9)));
        }
        for (a, n) in pairs {
            if t.has(a) && t.has(n) {
                let code = i + 2;
                let call = [code.to_string(), a.to_string(), n.to_string()];
                let power = if n < 0 { None } else { whole::power(a, n) };
                match power.filter(|&r| t.has(r)) {
                    Some(r) => {
                        let [code, a, n] = call;
                        add([code, a, n, r.to_string()]);
                    }
                    None => refused.push(call),
                }
            }
            // -2^127 is in `i128`, and `wide.power` gets only the size of a base. The two largest
            // types have the bases of all others.
            let (size, n) = (a.unsigned_abs(), n.unsigned_abs());
            if t.width() == 64 && size >= 2 && n < 1 << 32 {
                let power = size.checked_pow(n as u32).filter(|&p| p <= 1 << 127);
                let words = match power {
                    Some(p) => format!("{} {} 0", p >> 64, p as u64),
                    None => "0 0 1".to_owned(),
                };
                add(["0".to_owned(), size.to_string(), n.to_string(), words]);
            }
        }
    }
    assert!(lines > 1000, "{lines}");
    assert!(refused.len() > 1000, "{}", refused.len());
    on_stack(|| {
        assert_eq!(run(&tool, &args), want);
        for call in refused {
            let why = stops(&tool, &call);
            assert!(why.contains("exit 3"), "{call:?}: {why}");
        }
    });
}

// ----- Refusals -----

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_ops_that_are_not_covered() {
    const NOT: &str = "the native backend can't compile";
    refused_in_main(&[
        (
            "let r = match f() { 1 => 0..2, _ => 1..2 };",
            &format!("21: {NOT} `match` on `range`"),
        ),
        (
            "let x = match f() { 1 => 0.5_f16, _ => 1.5_f16 };",
            &format!("21: {NOT} `match` on `f16`"),
        ),
        // A narrow float has no text yet, but for one with a precision.
        (
            "print(str(parse_f16(\"1\")));",
            &format!("19: {NOT} `convert` on `f16`"),
        ),
        (
            "print(parse_bf16(\"1\"));",
            &format!("13: {NOT} `print` on `bf16`"),
        ),
        (
            "let x = parse_f8e4m3(\"1\"); print(f\"{x:>9}\");",
            &format!("51: {NOT} `format` on `f8e4m3` without a precision"),
        ),
        (
            "let x = parse_f8e5m2(\"1\"); print(f\"{x}\");",
            &format!("49: {NOT} `format` on `f8e5m2` without a precision"),
        ),
        ("print(1.5_f16);", &format!("19: {NOT} `const` on `f16`")),
        (
            "print(bf16(f()));",
            &format!("19: {NOT} `convert` on `bf16`"),
        ),
        (
            "print(f64(f()) ** 2.0 > 1.0);",
            &format!("19: {NOT} `pow` on `f64`"),
        ),
        (
            "let n = 1.5; print(n ** 2.0 > 1.0);",
            &format!("32: {NOT} `pow` on `{{float}}`"),
        ),
        ("print(exp(f64(f())) > 1.0);", &format!("19: {NOT} `exp`")),
        // A range that needs an object: in a variable that can change, given by an arm, or taken by
        // another function. The place is that of the range, or of what gives it.
        (
            "let mut r = 0..f(); r = 1..2; for i in r { }",
            &format!("25: {NOT} a `range` that needs an object"),
        ),
        (
            "let r = if true { 0..f() } else { 0..1 }; for i in r { }",
            &format!("21: {NOT} `if` on `range`"),
        ),
        ("for i in [1, 2] { }", &format!("22: {NOT} `list.new`")),
        ("let xs = [f()];", &format!("22: {NOT} `array`")),
    ]);
}

/// An untyped constant is refused where it stands, unless every use of it gives it a type.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_other_untyped_numbers() {
    const NOT: &str = "the native backend can't compile";
    refused_in_main(&[
        // The conversion gives it a type, but not one that is covered.
        ("print(f16(3));", &format!("19: {NOT} `convert` on `f16`")),
    ]);
    let fine = "fn main() { let n = 3; print(i8(n), u64(n), n, !15, 1 + 2, 4 == 4, 1 << n, abs(-4), i32(2 * 3)); match n { 3 => { } _ => { } } for i in 0..n { } let unused = 5; }";
    assert!(!compile(&[program(fine)])[0].starts_with("error"));
}

/// The checker lets no op have sides of two types, but somebody may write such IR by hand.
#[test]
fn refuses_two_types_in_one_op() {
    let src = "fn f(a: i64, b: u8) { print(b, a + a, a % a, a ** a, a & a, a | a, a ^ a, a < a, a == a, wrapping_mul(a, a), a << a); }\nfn main() { f(1, 2); }\n";
    let mixed = |old: &str, new: &str| {
        let mut out = program(src);
        assert_eq!(out.ir.matches(old).count(), 1, "{}", out.ir);
        out.ir = out.ir.replace(old, new);
        out
    };
    let ops = [
        ("add", "a + a"),
        ("rem", "a % a"),
        ("pow", "a ** a"),
        ("bitand", "a & a"),
        ("bitor", "a | a"),
        ("bitxor", "a ^ a"),
        ("lt", "a < a"),
        ("eq", "a == a"),
        ("wrapping_mul", "wrapping_mul"),
    ];
    // Every second one has the other type on the left.
    let sides = |k: usize| {
        if k % 2 == 0 {
            ("%a, %b", "`i64` and `u8`")
        } else {
            ("%b, %a", "`u8` and `i64`")
        }
    };
    let mut programs: Vec<Program> = ops
        .iter()
        .enumerate()
        .map(|(k, (op, _))| mixed(&format!(" {op} %a, %a"), &format!(" {op} {}", sides(k).0)))
        .collect();
    // The count of a shift may have another type.
    programs.push(mixed("shl %a, %a", "shl %a, %b"));
    let got = compile(&programs);
    for (k, (op, source)) in ops.iter().enumerate() {
        let column = src.find(source).expect("the op") + 1;
        let types = sides(k).1;
        assert_eq!(
            got[k],
            format!(
                "error: main.efe:1:{column}: the native backend can't compile `{op}` on {types} yet"
            )
        );
    }
    assert!(!got[ops.len()].starts_with("error"));
}

/// Types that no op shows.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_types_that_are_not_covered() {
    const NOT: &str = "the native backend can't compile";
    refused(&[
        (
            "fn main(args: list[str]) { print(\"ran\"); }",
            &format!("main.efe:1:1: {NOT} `list[str]` yet"),
        ),
        (
            "fn f(m: map[str, tensor[f32; 2, _]]) { }\nfn g() -> Option[i64] { Option.None }\nfn main() { g(); f([:]); }",
            &format!("main.efe:1:1: {NOT} `map[str, tensor[f32; 2, _]]` yet"),
        ),
        (
            "fn f() -> Option[i64] { Option.None }\nfn main() { f(); }",
            &format!("main.efe:1:1: {NOT} `@std.Option[i64]` yet"),
        ),
        (
            "fn main() { let mut s = 1_f16; s = 2_f16; }",
            &format!("main.efe:1:1: {NOT} `f16` yet"),
        ),
        (
            "fn f[type T](x: i64, y: T) { }\nfn main() { f(1, \"a\"); }",
            &format!("main.efe:1:1: {NOT} `[type T]` yet"),
        ),
    ]);
}

/// Globals of types that aren't covered, and what their initializers have. Each global is looked at,
/// also one that nothing uses, because the interpreter computes it all the same.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_globals() {
    const NOT: &str = "the native backend can't compile";
    refused(&[
        (
            "fn main() { print(\"ran\"); }\n\nlet G: f16 = 1.5;",
            &format!("main.efe:3:1: {NOT} `f16` yet"),
        ),
        (
            "let G = 1.5;\nfn main() { print(G ** 2.0); }",
            &format!("main.efe:2:19: {NOT} `pow` on `{{float}}` yet"),
        ),
        (
            "fn end() -> i64 { 3 }\nlet R = 0..end();\nfn main() { for i in R { print(i); } }",
            &format!("main.efe:2:9: {NOT} a `range` that needs an object yet"),
        ),
        (
            "let XS = [1_i64, 2];\nfn main() { }",
            &format!("main.efe:1:1: {NOT} `tensor[i64; 2]` yet"),
        ),
        // A global stands before every function, and what only an initializer calls is looked at too.
        (
            "fn f() -> i64 { i64(exp(1.0)) }\nfn main() { print(1.5_f16); }\nlet G = f() + 1;\nlet H = f() == i64(exp(2.0));",
            &format!("main.efe:4:20: {NOT} `exp` yet"),
        ),
        (
            "fn f() -> i64 { i64(exp(1.0)) }\nfn main() { }\nlet G = f() + 1;",
            &format!("main.efe:1:21: {NOT} `exp` yet"),
        ),
    ]);
    let main = "import geo;\nfn main() { print(geo.f()); }";
    let geo = "pub fn f() -> i64 { 1 }\nlet G = f() == i64(exp(1.0));\n";
    let got = compile(&[modules("./main.efe", main, &[("geo", geo)])]);
    assert_eq!(got[0], format!("error: .\\geo.efe:2:20: {NOT} `exp` yet"));

    // The checker gives a read the global's own type, but somebody may write such IR by hand.
    let mut other = program("fn f() -> bool { true }\nlet G = f();\nfn main() { print(G); }");
    let read = "global.get @G : bool";
    assert_eq!(other.ir.matches(read).count(), 1, "{}", other.ir);
    other.ir = other.ir.replace(read, "global.get @G : i64");
    assert_eq!(
        compile(&[other])[0],
        format!("error: main.efe:3:19: {NOT} `global.get` of `bool` as `i64` yet")
    );
    // A number would be taken for the address of a text.
    let mut other = program("let G = 5;\nfn main() { print(G); }");
    let read = "global.get @G : {integer}";
    assert_eq!(other.ir.matches(read).count(), 1, "{}", other.ir);
    other.ir = other.ir.replace(read, "global.get @G : str");
    assert_eq!(
        compile(&[other])[0],
        format!("error: main.efe:2:19: {NOT} `global.get` of `{{integer}}` as `str` yet")
    );
}

/// A constant or a pattern without a type at both ends of what two words hold, and one number beyond. The
/// checker refuses that one, but somebody may write such IR.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_too_wide_numbers() {
    let src = "let G = 7;\nfn main() {\n    print(1 << 5, 5);\n    let r = 5..9; print(r, u8(5), G);\n    print(match G { 21 => \"a\", 33..44 => \"b\", 77.. => \"c\", _ => \"d\" });\n}\n";
    let with = |old: &str, new: &str| {
        let mut other = program(src);
        assert!(other.ir.contains(old), "{old}: {}", other.ir);
        other.ir = other.ir.replacen(old, new, 1);
        compile(&[other]).remove(0)
    };
    for (old, number, place) in [
        ("const 5 : {integer}", "5", "3:16"),
        ("const 7 : {integer}", "7", "1:9"),
        ("21 =>", "21", "5:11"),
        ("33..44 =>", "33", "5:11"),
        ("33..44 =>", "44", "5:11"),
        ("77.. =>", "77", "5:11"),
    ] {
        let with = |digits: &str| with(old, &old.replacen(number, digits, 1));
        for fine in ["-9223372036854775808", "18446744073709551615"] {
            let got = with(fine);
            if number == "33" && !fine.starts_with('-') || number == "44" && fine.starts_with('-') {
                // The reader refuses a range without a number in it.
                assert!(
                    got.contains("error") && !got.contains("native backend"),
                    "{got}"
                );
                continue;
            }
            assert!(!got.starts_with("error"), "{old}, {fine}: {got}");
            assert_eq!(assemble(&got, None), "", "{old}, {fine}");
        }
        for digits in [
            "-9223372036854775809",
            "18446744073709551616",
            "-18446744073709551616",
            "340282366920938463463374607431768211456",
        ] {
            let got = with(digits);
            if old.ends_with("=>") {
                // The reader has looked at the patterns before.
                assert!(got.starts_with("error: main.ir:"), "{old}, {number}: {got}");
                assert!(
                    got.contains(digits) && got.contains("isn't a value of the type"),
                    "{old}, {number}: {got}"
                );
                assert!(
                    got.ends_with(&format!("it comes from main.efe:{place}")),
                    "{old}, {number}: {got}"
                );
                continue;
            }
            assert_eq!(
                got,
                format!(
                    "error: main.efe:{place}: the native backend can't compile a number that neither `i64` nor `u64` holds yet"
                )
            );
        }
    }
}

/// Only an initializer gives back a number without a type, and nothing takes the type of a number
/// away. The checker makes no such IR, but somebody may write it.
#[test]
fn refuses_untyped_places() {
    const NOT: &str = "the native backend can't compile";
    let src = "fn f(n: i64) -> i64 { n }\nlet G = if f(1) == 1 { 7 } else { 8 };\nfn main() {\n    let mut s = 1;\n    s = 2;\n    for i in 0..3 { print(i); }\n    print(f(4), s, u8(G), G, u8(f(3)));\n    let t: u8 = G;\n    print(-s, G + G);\n}\n";
    assert!(!compile(&[program(src)])[0].starts_with("error"));
    for (old, new, place, what) in [
        ("(%n: i64)", "(%n: {integer})", "1:1", "`{integer}`"),
        (") -> i64", ") -> {integer}", "1:1", "`{integer}`"),
        ("local $s: i64", "local $s: {integer}", "3:1", "`{integer}`"),
        (
            "for %5 : i64",
            "for %5 : {integer}",
            "6:5",
            "`for` with a variable of type `{integer}`",
        ),
        (
            "%14 = convert %13 : u8",
            "%14 = convert %13 : {integer}",
            "7:30",
            "`convert` of `i64` as `{integer}`",
        ),
        (
            "%14 = convert %13 : u8",
            "%14 = adapt %13 : u8",
            "7:30",
            "`adapt` of `i64` as `u8`",
        ),
        // Two words where the type says one, and the other way round.
        (
            "%17 = neg %16 : i64",
            "%17 = neg %16 : {integer}",
            "9:11",
            "`neg` on `i64` as `{integer}`",
        ),
        (
            "%20 = add %18, %19 : {integer}",
            "%20 = add %18, %19 : i64",
            "9:15",
            "`add` on `{integer}` as `i64`",
        ),
    ] {
        let mut other = program(src);
        assert_eq!(other.ir.matches(old).count(), 1, "{old}: {}", other.ir);
        other.ir = other.ir.replace(old, new);
        assert_eq!(
            compile(&[other])[0],
            format!("error: main.efe:{place}: {NOT} {what} yet"),
            "{new}"
        );
    }
}

/// The same for texts. An offset or a result of another type would be a number that is taken for an address.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_texts_as_another_type() {
    const NOT: &str = "the native backend can't compile";
    let src = "fn f(s: str, i: i64, b: bool) {\n    print(len(s), s[i], s[1..i], s + s, s < s);\n}\nfn main() { f(\"a\", 0, true); }\n";
    assert!(!compile(&[program(src)])[0].starts_with("error"));
    for (old, new, place, what) in [
        ("len %s : {integer}", "len %s : u8", "2:11", "`len` as `u8`"),
        (
            "len %s : {integer}",
            "len %s : str",
            "2:11",
            "`len` as `str`",
        ),
        (
            "[%i] : u8",
            "[%i] : str",
            "2:19",
            "`index` with `i64` as `str`",
        ),
        (
            "[%i] : u8",
            "[%b] : u8",
            "2:19",
            "`index` with `bool` as `u8`",
        ),
        (
            "[%i] : u8",
            "[%s] : u8",
            "2:19",
            "`index` with `str` as `u8`",
        ),
        (
            "add %s, %s : str",
            "add %s, %s : i64",
            "2:34",
            "`add` on `str` as `i64`",
        ),
        (
            "add %s, %s : str",
            "add %s, %i : str",
            "2:34",
            "`add` on `str` and `i64`",
        ),
        (
            "lt %s, %s : bool",
            "lt %s, %i : bool",
            "2:41",
            "`lt` on `str` and `i64`",
        ),
    ] {
        let mut other = program(src);
        assert_eq!(other.ir.matches(old).count(), 1, "{old}: {}", other.ir);
        other.ir = other.ir.replace(old, new);
        assert_eq!(
            compile(&[other])[0],
            format!("error: main.efe:{place}: {NOT} {what} yet"),
            "{new}"
        );
    }
}

/// The same for floats: one has other bits in another type, so no line may give it one without a `convert`.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_floats_as_another_type() {
    const NOT: &str = "the native backend can't compile";
    let src = "let G = 1.5;\nfn f(a: f32, b: f64) -> f32 { -a + sqrt(a) }\nfn main() {\n    let n = 2.5;\n    print(to_bits(f(n, 1.0)), G > 1.0, G + 0.5 > 1.0);\n}\n";
    assert!(!compile(&[program(src)])[0].starts_with("error"));
    for (old, new, place, what) in [
        (
            "(%a: f32, %b: f64)",
            "(%a: {float}, %b: f64)",
            "2:1",
            "`{float}`",
        ),
        (
            "neg %a : f32",
            "neg %a : f64",
            "2:31",
            "`neg` on `f32` as `f64`",
        ),
        (
            "sqrt %a : f32",
            "sqrt %a : {float}",
            "2:36",
            "`sqrt` on `f32` as `{float}`",
        ),
        (
            "sqrt %a : f32",
            "sqrt %b : f32",
            "2:36",
            "`sqrt` on `f64` as `f32`",
        ),
        (
            "neg %a : f32",
            "neg %a : i32",
            "2:31",
            "`neg` on `f32` as `i32`",
        ),
    ] {
        let mut other = program(src);
        assert_eq!(other.ir.matches(old).count(), 1, "{old}: {}", other.ir);
        other.ir = other.ir.replace(old, new);
        assert_eq!(
            compile(&[other])[0],
            format!("error: main.efe:{place}: {NOT} {what} yet"),
            "{new}"
        );
    }
}

/// The code for floats.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_floats() {
    text_with_globals("floats");
}

/// `round`, `floor`, `ceil` and `%` of the runtime against the built-in ones, in the interpreter. So this
/// runs on every system.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn rounding_in_the_runtime() {
    let tool = compile_tool_in("runtime", &text(&file("tools/rounding.efe")));
    assert_eq!(run(&tool, &[]), "0 wrong of 26844\n");
}

/// The names, the places, the initializers and `_start` of a program with globals. A `()` has no place.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_globals() {
    text_with_globals("globals");
    let none = compile(&[program("fn main() { }")]).remove(0);
    assert!(!none.contains("global."), "{none}");
}

/// The two words of a number without a type.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_untyped_numbers() {
    text_with_globals("weak");
    text_with_globals("weak_ops");
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_what_is_no_main() {
    const SHAPE: &str = "main.efe:1:1: `main` must take no parameters or one `list[str]`, and return nothing or a `Result`";
    refused(&[
        (
            "fn helper() { }",
            "main.efe: this program has no `fn main()`",
        ),
        ("fn main() -> i64 { 1 }", SHAPE),
        ("fn main(n: i64) { print(n); }", SHAPE),
    ]);
}

/// Only a program that could open more than 5,000 blocks counts them: those of the table "Blocks and
/// stack" that are about blocks. `backend_run.rs` runs them.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn counts_blocks_where_needed() {
    counts_blocks(false);
}

/// The large ones:
/// `cargo test --release -p efe_cli --test backend_text -- --ignored counts_more_blocks`
#[test]
#[ignore = "takes minutes in a debug build"]
fn counts_more_blocks() {
    counts_blocks(true);
}

fn counts_blocks(large: bool) {
    let mut cases = backend_common::blocks::cases();
    cases.retain(|c| c.is_large() == large);
    // It takes long to compile, and `backend_run.rs` does it.
    cases.retain(|c| large || !c.name.ends_with(", 5000"));
    let programs: Vec<Program> = cases.iter().map(|c| program(&c.src)).collect();
    for (case, got) in cases.iter().zip(compile(&programs)) {
        assert!(!got.starts_with("error"), "{}: {got}", case.name);
        let code = program_part(&got);
        assert_eq!(
            code.contains("rt.raw.blocks"),
            case.counted,
            "{}",
            case.name
        );
    }
}

/// A function that `main` doesn't reach isn't looked at, and isn't in the text.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn leaves_out_what_is_not_reached() {
    let src = "fn unused(xs: list[str]) -> i64 { unused(xs) }\nfn main() { print(\"ran\"); }";
    let got = compile(&[program(src)]).remove(0);
    assert!(got.contains("\nfn.main:\n"), "{got}");
    assert!(!got.contains("unused"), "{got}");
}

/// Frames that really are that large: 4,080 bytes is the largest one without a stack probe. The
/// test's option can't make one smaller.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_frame_of_a_page() {
    // One home for each `+`, 16 bytes of arguments for the report, and 8 for the place.
    let sums = |n: usize| {
        let sum = "a".to_owned() + &" + 1".repeat(n);
        program(&format!(
            "fn f(a: i64) -> i64 {{\n    {sum}\n}}\n\nfn main() {{ print(f(1)); }}\n"
        ))
    };
    let got = compile(&[sums(507), sums(508).with_frames("f:64")]);
    let start = "fn.f:\n  push rbp\n  mov rbp, rsp\n  ";
    assert!(got[0].contains(&format!("{start}sub rsp, 4080\n")));
    let probe = "mov dword ptr [rbp - 4096], eax\n  sub rsp, 4096\n";
    assert!(got[1].contains(&format!("{start}{probe}")));
}

/// The stack probes on both sides of each limit, and that a frame is rounded up to 16 bytes.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_stack_probes() {
    const SIZES: [u32; 9] = [4080, 4081, 4096, 8176, 8192, 32768, 36848, 36864, 65968];
    let mut src = String::new();
    let mut calls = String::new();
    let mut frames = Vec::new();
    for n in SIZES {
        src += &format!("fn f{n}() {{ }}\n");
        calls += &format!(" f{n}();");
        frames.push(format!("f{n}:{n}"));
    }
    let src = format!("{src}fn main() {{{calls} }}\n");
    let got = compile(&[program(&src).with_frames(&frames.join(" "))]);
    assert_eq!(scan::program(&got[0]), Vec::<String>::new());
    golden("probes.s", &program_part(&got[0]));
}

/// The text of the native test with the largest frame. With one or two pages missing, that
/// test would still pass, because Windows' guard area has three. So the scan has to notice.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_scan_counts_the_pages() {
    let frames = program(&text(&file("frames.efe"))).with_frames(FRAMES);
    let got = compile(&[frames]).remove(0);
    assert_eq!(scan::program(&got), Vec::<String>::new());
    let loops = "  lea rax, [rbp - 65536]\n";
    let sub = "  sub rsp, 65968\n";
    let stores = "  mov dword ptr [rbp - 28672], eax\n  mov dword ptr [rbp - 32768], eax\n";
    let probe = "not the stack probe that N needs before it";
    let multiple = "an N that is no multiple of 16";
    for (old, new, line, why) in [
        (sub, "  sub rsp, 65960\n", "sub rsp, 65960", multiple),
        (sub, "  sub rsp, 65976\n", "sub rsp, 65976", multiple),
        // One page missing, and two.
        (loops, "  lea rax, [rbp - 61440]\n", "sub rsp, 65968", probe),
        (loops, "  lea rax, [rbp - 57344]\n", "sub rsp, 65968", probe),
        (
            stores,
            "  mov dword ptr [rbp - 28672], eax\n",
            "sub rsp, 36848",
            probe,
        ),
        (stores, "", "sub rsp, 36848", probe),
        // A frame of one page more than its probe touches.
        (sub, "  sub rsp, 69632\n", "sub rsp, 69632", probe),
    ] {
        assert_eq!(got.matches(old).count(), 1, "{old}");
        let found = scan::program(&got.replace(old, new));
        assert_eq!(found.len(), 1, "{new}: {found:#?}");
        assert!(
            found[0].ends_with(&format!(": {line}: {why}")),
            "{found:#?}"
        );
    }
}

/// The refusal of a program because of its stack, from its source to the message. A frame
/// before a recursion, on it, or behind it is the one that is too large, and a `main` that
/// something calls.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_a_program_for_its_stack() {
    const ALL: u64 = 64 << 20;
    let src = "fn behind() { }\n\
        fn f(n: i64) {\n    if n > 0 { f(n - 1); } else { behind(); }\n}\n\
        fn before() { f(3); }\n\
        fn main() { before(); }\n";
    let sized = |src: &str, frames: String| program(src).with_frames(&frames);
    let all = |programs: &[Program]| backend_common::compile_all(real_runtime(), &raw(), programs);
    let refused = |place: &str, name: &str, frame: u64| {
        format!(
            "error: main.efe:{place}: this program could need 65 MiB of stack, and a native \
             program has 64 MiB: a call of `{name}` takes {frame} bytes"
        )
    };

    // What is left if these three have a million bytes each. Then one of them gets all of it, and
    // 16 bytes more.
    const LARGE: [(&str, &str); 3] = [("behind", "1:1"), ("before", "5:1"), ("main", "6:1")];
    let given = |large: &str, more: u64| {
        let one = |name: &str| 1_000_000 + if name == large { more } else { 0 };
        let of = LARGE.map(|(name, _)| format!("{name}:{}", one(name)));
        sized(src, format!("f:60000 {}", of.join(" ")))
    };
    let base = all(&[given("", 0)]).remove(0);
    assert!(base.0 > 0, "{}", base.1);
    let left = ALL - base.0;
    let mut programs = Vec::new();
    for (name, _) in LARGE {
        programs.extend([given(name, left), given(name, left + 16)]);
    }
    let got = all(&programs);
    for (i, (name, place)) in LARGE.into_iter().enumerate() {
        assert_eq!(got[2 * i].0, ALL, "{name}: {}", got[2 * i].1);
        let frame = 1_000_000 + left + 16 + 16;
        assert_eq!(got[2 * i + 1].1, refused(place, name, frame));
    }

    // The recursion itself, and a `main` that calls itself or that another function calls.
    let itself = "fn main() { main(); }\n";
    let again = "fn again() { main(); }\nfn main() { again(); }\n";
    let got = all(&[
        sized(src, "f:65968".to_owned()),
        sized(src, "f:65984".to_owned()),
        sized(itself, "main:65888".to_owned()),
        sized(itself, "main:66000".to_owned()),
        sized(again, "main:65888".to_owned()),
        sized(again, "main:66000".to_owned()),
    ]);
    for (n, stack) in [(0, got[0].0), (2, got[2].0), (4, got[4].0)] {
        assert!(stack > ALL - 100_000 && stack <= ALL, "{n}: {stack}");
    }
    assert_eq!(got[1].1, refused("2:1", "f", 66_000));
    assert_eq!(got[3].1, refused("1:1", "main", 66_016));
    assert_eq!(got[5].1, refused("2:1", "main", 66_016));
}

// ----- The graph of calls -----

/// What the graph gets from a program: the deepest block, and how deep each call is.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn reads_calls_and_blocks() {
    let src = "fn a() -> i64 { 1 }\n\
        fn b() { a(); if a() == 1 { a(); if a() == 2 { } else { a(); if a() == 3 {\n a(); } } } b(); }\n\
        fn c() { while a() == 1 { a(); } }\n\
        fn d() { match a() { 1 => { a(); } _ => { for i in a()..5 { b(); } b(); } } }\n\
        fn main() { }\n";
    let ir = program(src).ir;
    let got = on_stack(|| run(&tool("nodes"), &[ir]));
    assert_eq!(
        got,
        "a: 0\n\
         b: 3, a 0, a 0, b 0, a 1, a 1, a 2, a 2, a 3\n\
         c: 1, a 1, a 1\n\
         d: 2, a 0, a 1, a 1, b 1, b 2\n\
         main: 0\n"
    );
}

/// For each graph whether calls are counted, the bounds for blocks and stack, and whether blocks are
/// counted. The graphs are written as in `tools/walk.efe`.
fn walk(graphs: &[String]) -> Vec<String> {
    let out = on_stack(|| run(&tool("walk"), graphs));
    out.lines().map(str::to_owned).collect()
}

/// Both sides of the limits, on graphs that no program has to have.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn bounds_of_graphs() {
    // `calls` functions behind `main`, each called by the one before it, `depth` blocks deep.
    let chain = |calls: usize, depth: usize, last: &str| {
        let mut out: Vec<String> = (1..=calls).map(|n| format!("0/16 {n}:{depth}")).collect();
        out.push(last.to_owned());
        out.join(";")
    };
    // 24 calls 200 deep. The last function calls another one at depth 0, and has a deeper block.
    let behind = |deepest| format!("{};0/16", chain(24, 200, &format!("{deepest}/16 25:0")));
    let cases = [
        // Calls are counted from 1,000 on, and in every cycle.
        (chain(999, 0, "0/16"), "false 0 15984 false"),
        (chain(1000, 0, "0/16"), "true 0 16000 false"),
        ("0/16 1:0;0/16 1:0".to_owned(), "true 0 16016 false"),
        ("0/16 1:0;0/16 0:0".to_owned(), "true 0 16016 false"),
        // Function 1 is a recursion that nobody calls, and it is large.
        ("0/16;7000/9999 1:9".to_owned(), "false 0 0 false"),
        // Blocks without a cycle.
        (chain(25, 200, "0/16"), "false 5000 400 false"),
        (chain(24, 200, "201/16"), "false 5001 384 true"),
        (behind(200), "false 5000 400 false"),
        (behind(201), "false 5001 400 true"),
        ("5000/16".to_owned(), "false 5000 0 false"),
        ("5001/16".to_owned(), "false 5001 0 true"),
        // The second call is the heavier one, and the third is seen before.
        (
            "0/16 1:0 2:4999 1:4000;1000/16;1/16".to_owned(),
            "false 5000 16 false",
        ),
        (
            "0/16 1:0 2:4999 1:4001;1000/16;1/16".to_owned(),
            "false 5001 16 true",
        ),
        // A cycle whose calls are 4 deep, and what comes before it, behind it, and in it.
        (
            "0/16 1:500;0/16 1:4 2:300;200/16".to_owned(),
            "true 5000 16016 false",
        ),
        (
            "0/16 1:501;0/16 1:4 2:300;200/16".to_owned(),
            "true 5001 16016 true",
        ),
        (
            "0/16 1:500;0/16 1:4 2:301;200/16".to_owned(),
            "true 5001 16016 true",
        ),
        (
            "0/16 1:500;0/16 1:4 2:300;201/16".to_owned(),
            "true 5001 16016 true",
        ),
        (
            "0/16 1:500;501/16 1:4 2:300;200/16".to_owned(),
            "true 5001 16016 true",
        ),
        // The depth of a call counts from the function on the cycle that makes it, and the
        // function that is entered may be another one: 0 to 1, 1 to 2, 2 to 1, 2 to 3.
        (
            "0/16 1:7;0/16 2:3;0/16 1:2 3:900;90/16".to_owned(),
            "true 3997 16016 false",
        ),
        // No call on the cycle is in a block.
        (
            "0/16 1:0;0/16 1:0 2:3000;2001/16".to_owned(),
            "true 5001 16016 true",
        ),
        // Each call is at most 4 deep and each block at most 1,000: the second bound.
        (
            "0/16 1:4;0/16 2:4;1000/16 1:4 3:4;1000/16".to_owned(),
            "true 5000 16016 false",
        ),
        // Frames before a cycle, on it, and behind it. The larger one on the cycle counts.
        (
            "0/7 1:0;0/1000000 2:0;0/32 3:0;0/64 2:0 4:0;0/2000000".to_owned(),
            "true 0 3064064 false",
        ),
        // 1,001 times the largest frame is less than with the way to the cycle.
        ("0/7 1:0;0/60 2:0;0/64 2:0".to_owned(), "true 0 64064 false"),
        // `main` counts for the 1,001 only if something calls it.
        ("0/70000 1:0;0/32 1:0".to_owned(), "true 0 32032 false"),
        ("0/70000 0:0".to_owned(), "true 0 70070000 false"),
        ("0/70000 1:0;0/32 0:0".to_owned(), "true 0 70070000 false"),
    ];
    let graphs: Vec<String> = cases.iter().map(|c| c.0.clone()).collect();
    for (case, got) in cases.iter().zip(walk(&graphs)) {
        assert_eq!(got, case.1, "{}", case.0);
    }
}

/// Each root is the start of its own chains, and none of them adds to another.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn bounds_of_several_roots() {
    // Function 1 calls 0, 2 or itself. Function 0 calls nothing, unless a case says so.
    let chain = |first: usize, calls: usize| {
        let link = |n: usize| {
            if (first..first + calls).contains(&n) {
                format!("0/16 {}:0", n + 1)
            } else {
                "0/16".to_owned()
            }
        };
        (0..=first + calls).map(link).collect::<Vec<_>>().join(";")
    };
    let cases = [
        // Only what a root reaches counts, and each root does.
        ("0/16;7000/9999 1:9".to_owned(), "false 0 0 false"),
        (
            "0 1|0/16;7000/9999 1:9".to_owned(),
            "true 16000 0/10008999 true",
        ),
        // 999 calls from the second root, and 1,000.
        (format!("0 1|{}", chain(1, 999)), "false 0 0/15984 false"),
        (format!("0 1|{}", chain(1, 1000)), "true 0 0/16000 false"),
        // Two roots with 3,000 blocks each, and with a call from one to the other.
        ("0 1|3000/16;3000/16".to_owned(), "false 3000 0/0 false"),
        (
            "0 1|3000/16;3000/16 0:3000".to_owned(),
            "false 6000 0/16 true",
        ),
        ("0 1|0/16;5001/16".to_owned(), "false 5001 0/0 true"),
        // The large frame belongs to a cycle that only the second root gets to, and a root that
        // is called has a frame like any other function.
        (
            "0 1|0/70000 2:0;0/32 3:0;0/64;0/80 3:0".to_owned(),
            "true 0 64/80080 false",
        ),
        ("0 1|0/70000;0/32 0:0".to_owned(), "false 0 0/70000 false"),
    ];
    let graphs: Vec<String> = cases.iter().map(|c| c.0.clone()).collect();
    for (case, got) in cases.iter().zip(walk(&graphs)) {
        assert_eq!(got, case.1, "{}", case.0);
    }
}

/// Random graphs against the exact maximum over all chains of calls, which is computed one
/// call after the other. The bounds may never be lower. Without a cycle they are exact. The first
/// 600 have one root, and 300 more have up to three.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn bounds_of_random_graphs() {
    struct Function {
        deepest: u64,
        frame: u64,
        calls: Vec<(usize, u64)>,
    }
    /// The most that `calls` more calls add to each function, if `one` is what a call adds and
    /// `end` what a function has at the end.
    fn most(
        graph: &[Function],
        calls: usize,
        end: impl Fn(&Function) -> u64,
        one: impl Fn(usize, u64) -> u64,
    ) -> Vec<u64> {
        let mut out: Vec<u64> = graph.iter().map(&end).collect();
        for _ in 0..calls {
            let next = |f: &Function| {
                let on = f.calls.iter().map(|&(to, depth)| one(to, depth) + out[to]);
                on.fold(end(f), u64::max)
            };
            out = graph.iter().map(next).collect();
        }
        out
    }
    fn reaches_itself(graph: &[Function], first: usize) -> bool {
        let mut seen = vec![false; graph.len()];
        let mut waiting = vec![first];
        while let Some(f) = waiting.pop() {
            for &(to, _) in &graph[f].calls {
                if to == first {
                    return true;
                }
                if !seen[to] {
                    seen[to] = true;
                    waiting.push(to);
                }
            }
        }
        false
    }
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut below = |n: u64| random.next() % n;
    let mut texts = Vec::new();
    let mut want = Vec::new();
    for round in 0..900 {
        let n = 1 + below(7) as usize;
        let graph: Vec<Function> = (0..n)
            .map(|from| Function {
                deepest: below(12) * below(100),
                frame: 16 * (1 + below(50)),
                calls: (0..below(4))
                    .map(|_| {
                        // Most calls go to a later function, or nearly every graph has a cycle.
                        let to = if below(3) == 0 {
                            below(n as u64)
                        } else {
                            from as u64 + 1 + below(3)
                        };
                        (to as usize, below(3) * below(6))
                    })
                    .filter(|c| c.0 < n)
                    .collect(),
            })
            .collect();
        let mut roots = vec![0];
        if round >= 600 {
            for _ in 0..2 {
                let root = below(n as u64) as usize;
                if !roots.contains(&root) {
                    roots.push(root);
                }
            }
        }
        let mut reached = vec![false; n];
        for &root in &roots {
            reached[root] = true;
        }
        let mut waiting = roots.clone();
        while let Some(f) = waiting.pop() {
            for &(to, _) in &graph[f].calls {
                if !reached[to] {
                    reached[to] = true;
                    waiting.push(to);
                }
            }
        }
        let cycle = (0..n).any(|f| reached[f] && reaches_itself(&graph, f));
        let all = most(&graph, 1000, |f| f.deepest, |_, depth| depth);
        let blocks = roots.iter().map(|&r| all[r]).max().expect("a root");
        // The call that is refused has its frame. The first call of a root isn't in the sum.
        let all = most(&graph, 1001, |_| 0, |to, _| graph[to].frame);
        let stacks: Vec<u64> = roots.iter().map(|&r| all[r]).collect();
        want.push((cycle, blocks, stacks));
        let functions: Vec<String> = graph
            .iter()
            .map(|f| {
                let calls: String = f.calls.iter().map(|(to, d)| format!(" {to}:{d}")).collect();
                format!("{}/{}{calls}", f.deepest, f.frame)
            })
            .collect();
        let roots: Vec<String> = roots.iter().map(usize::to_string).collect();
        let front = if round < 600 {
            String::new()
        } else {
            roots.join(" ") + "|"
        };
        texts.push(front + &functions.join(";"));
    }
    let (mut cycles, mut blocks_exact, mut stack_exact) = (0, 0, 0);
    let got = walk(&texts);
    for (round, ((graph, (cycle, blocks, stacks)), got)) in
        texts.iter().zip(want).zip(got).enumerate()
    {
        let words: Vec<&str> = got.splitn(4, ' ').collect();
        let number = |n: usize| words[n].parse::<u64>().expect("a number");
        assert_eq!(words[0] == "true", cycle, "{graph}");
        assert_eq!(words[3] == "true", number(1) > 5000, "{graph}: {got}");
        assert!(number(1) >= blocks, "{graph}: {got}, and not {blocks}");
        let bounds: Vec<u64> = words[2]
            .split('/')
            .map(|n| n.parse().expect("a number"))
            .collect();
        assert_eq!(bounds.len(), stacks.len(), "{graph}: {got}");
        for (bound, stack) in bounds.iter().zip(&stacks) {
            assert!(bound >= stack, "{graph}: {got}, and not {stacks:?}");
        }
        if !cycle {
            assert_eq!((number(1), bounds), (blocks, stacks), "{graph}");
        } else if round < 600 {
            cycles += 1;
            blocks_exact += usize::from(number(1) == blocks);
            stack_exact += usize::from(bounds == stacks);
        }
    }
    println!("{cycles} with a cycle: blocks exact {blocks_exact}, stack {stack_exact}");
    assert!((200..400).contains(&cycles), "{cycles} graphs with a cycle");
}

/// The need of stack, on both sides of 64 MiB. Frames are given as numbers, because no real
/// one can be large enough before the stack probes are there.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_too_much_stack() {
    const FREE: u64 = (64 - 1) << 20;
    // `main` calls `before`, that calls the recursion `f`, and `f` calls `behind`.
    let src = "fn behind() { }\n\
        fn f(n: i64) {\n    if n > 0 { f(n - 1); } else { behind(); }\n}\n\
        fn before() { f(3); }\n\
        fn main() { before(); }\n";
    // Function 0 is the first in the IR, and `main` has to be that for the tool.
    let src = format!(
        "fn main() {{ before(); }}\n{}",
        src.replace("fn main() { before(); }\n", "")
    );
    let ir = program(&src).ir;
    // What the runtime needs, and the frames of `main`, `behind`, `f` and `before`.
    // Each of the 1,001 is as large as the largest, or `behind` and `before` come on top of `f`.
    let need = |own: [u64; 5]| {
        let [rest, main, behind, f, before] = own;
        rest + main + (1001 * behind.max(f).max(before)).min(1001 * f + behind + before)
    };
    let numbers = |own: [u64; 5]| own.map(|n| n.to_string()).join(" ");
    let mut args = vec![ir];
    let mut want = Vec::new();
    for (large, name, place) in [
        (0, "main", "1:1"),
        (1, "main", "1:1"),
        (2, "behind", "2:1"),
        (4, "before", "6:1"),
    ] {
        let mut own = [5000, 32, 48, 65_008, 64];
        // Large enough that the heaviest path is the smaller bound, and then exact.
        own[large] += 2_000_000;
        own[large] -= need(own) - FREE;
        args.push(numbers(own));
        want.push("fine".to_owned());
        own[large] += 1;
        args.push(numbers(own));
        // With the runtime's part too large, the largest frame is that of `f`.
        let (name, place, bytes) = if large == 0 {
            ("f", "3:1", own[3])
        } else {
            (name, place, own[large])
        };
        want.push(format!(
            "{place}: this program could need 65 MiB of stack, and a native program has 64 MiB: \
             a call of `{name}` takes {bytes} bytes"
        ));
    }
    // The recursion itself: 65,984 bytes fit 1,001 times, and 66,000 don't.
    args.push(numbers([5000, 32, 48, 65_984, 64]));
    want.push("fine".to_owned());
    args.push(numbers([5000, 32, 48, 66_000, 64]));
    want.push(
        "3:1: this program could need 65 MiB of stack, and a native program has 64 MiB: \
         a call of `f` takes 66000 bytes"
            .to_owned(),
    );
    let got = on_stack(|| run(&tool("stack"), &args));
    assert_eq!(got.lines().collect::<Vec<_>>(), want);
}

/// The need of real programs, computed once more from the frames and the calls that the printed
/// text has: once a recursion with a function before it and one behind it, and once a chain.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn needs_the_stack_of_the_text() {
    const INTERNAL: &str = "rt.fail.internal";
    struct Function {
        frame: u64,
        calls: Vec<String>,
    }
    /// The heaviest path from `name` on, without the calls of `INTERNAL`.
    fn path(all: &BTreeMap<String, Function>, name: &str) -> u64 {
        let f = &all[name];
        let calls = f.calls.iter().filter(|c| *c != INTERNAL);
        f.frame + calls.map(|c| path(all, c)).max().unwrap_or(0)
    }
    let ends = "fn end(n: i64) -> i64 { n + 1 }\nfn main() { print(before(3)); }\n";
    let sources = [
        format!(
            "fn before(n: i64) -> i64 {{ let a = n * 2; let b = a * 3; f(a + b) }}\n\
             fn f(n: i64) -> i64 {{ if n > 0 {{ f(n - 1) }} else {{ end(n) }} }}\n{ends}"
        ),
        format!(
            "fn before(n: i64) -> i64 {{ let a = n * 2; let b = a * 3; f(a + b) }}\n\
             fn f(n: i64) -> i64 {{ end(n) + end(n * n) }}\n{ends}"
        ),
    ];
    let programs = sources.map(|src| program(&src));
    let got = backend_common::compile_all(real_runtime(), &raw(), &programs);
    for (n, (need, text)) in got.iter().enumerate() {
        let mut all: BTreeMap<String, Function> = BTreeMap::new();
        let mut name = String::new();
        for line in text.lines().take_while(|l| !l.starts_with(".section")) {
            if let Some(label) = line.strip_suffix(':') {
                if !label.starts_with('.') && !label.starts_with("end.") {
                    name = label.to_owned();
                    // The return address and the pushed `rbp`.
                    let calls = Vec::new();
                    all.insert(name.clone(), Function { frame: 16, calls });
                }
            } else if let Some(n) = line.strip_prefix("  sub rsp, ") {
                all.get_mut(&name).expect("a function").frame += n.parse::<u64>().expect("N");
            } else if let Some(to) = line.strip_prefix("  call ").filter(|t| !t.contains('[')) {
                // A call that `drop` prints has a mark behind it.
                let to = to.split_once("   # ").map_or(to, |(name, _)| name);
                let calls = &mut all.get_mut(&name).expect("a function").calls;
                calls.push(to.to_owned());
            }
        }
        let frame = |name: &str| all[name].frame;
        let runtime = all
            .keys()
            .filter(|k| k.starts_with("rt.") && *k != INTERNAL);
        let ordinary = runtime.map(|k| path(&all, k)).max().expect("a function");
        let (before, f, end) = (frame("fn.before"), frame("fn.f"), frame("fn.end"));
        let calls = if n == 0 {
            (1001 * f + before + end).min(1001 * f.max(before).max(end))
        } else {
            before + f + end
        };
        let want = frame("_start") + frame("fn.main") + calls + ordinary + 2 * path(&all, INTERNAL);
        println!(
            "program {n}: {want} and 1 MiB, of which the runtime {ordinary} and twice {}",
            path(&all, INTERNAL)
        );
        assert_eq!(*need, want + (1 << 20), "program {n}");
    }
}

// ----- Paths -----

/// What `efe run` of a24b0b4 shows on Windows for the module `geo.shapes`. The last three
/// are only read off the seed's source, because a test would need a file in a root.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn shows_a_module_as_the_interpreter_does() {
    const CASES: [(&str, &str); 24] = [
        ("main.efe", r".\geo\shapes.efe"),
        ("./main.efe", r".\geo\shapes.efe"),
        (r".\main.efe", r".\geo\shapes.efe"),
        ("././main.efe", r".\geo\shapes.efe"),
        (".//main.efe", r".\geo\shapes.efe"),
        ("mod/main.efe", r"mod\geo\shapes.efe"),
        (r"mod\main.efe", r"mod\geo\shapes.efe"),
        ("mod//main.efe", r"mod\geo\shapes.efe"),
        ("mod/./main.efe", r"mod\geo\shapes.efe"),
        ("mod/.//./main.efe", r"mod\geo\shapes.efe"),
        ("./mod/main.efe", r"./mod\geo\shapes.efe"),
        ("mod/../main.efe", r"mod/..\geo\shapes.efe"),
        ("../pm/main.efe", r"../pm\geo\shapes.efe"),
        ("../pm/./mod/main.efe", r"../pm/./mod\geo\shapes.efe"),
        (r"mod.\main.efe", r"mod.\geo\shapes.efe"),
        (r".\.\mod\.\.\main.efe", r".\.\mod\geo\shapes.efe"),
        ("C:main.efe", r"C:geo\shapes.efe"),
        ("C:mod/main.efe", r"C:mod\geo\shapes.efe"),
        ("C:./main.efe", r"C:.\geo\shapes.efe"),
        ("C:mod/../main.efe", r"C:mod/..\geo\shapes.efe"),
        ("C:/x/mod/main.efe", r"C:/x/mod\geo\shapes.efe"),
        ("C:/main.efe", r"C:/geo\shapes.efe"),
        ("/main.efe", r"/geo\shapes.efe"),
        (r"C:\.\main.efe", r"C:\geo\shapes.efe"),
    ];
    let entries: Vec<String> = CASES.iter().map(|c| c.0.to_owned()).collect();
    let got = on_stack(|| run(&tool("paths"), &entries));
    assert_eq!(got.lines().count(), CASES.len());
    for (case, got) in CASES.iter().zip(got.lines()) {
        assert_eq!(got, case.1, "{}", case.0);
    }
}

// ----- Every IR golden -----

/// The types that a global may have.
const COVERED_GLOBALS: [&str; 16] = [
    "()",
    "bool",
    "str",
    "i4",
    "i8",
    "i16",
    "i32",
    "i64",
    "u8",
    "u16",
    "u32",
    "u64",
    "f32",
    "f64",
    "{integer}",
    "{float}",
];

/// Every IR file of the seed's tests gives a text or a refusal, and no op stops the
/// interpreter. Few of them have a `main`, so the list of what isn't covered is asked for
/// all their functions as well.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn goes_through_every_golden() {
    let folder = repository().join("crates/efe_ir/tests");
    let mut args = vec![real_runtime().to_owned(), raw()];
    let mut names = Vec::new();
    for part in ["programs", "modules", "snapshots"] {
        for entry in std::fs::read_dir(folder.join(part)).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.extension().is_some_and(|e| e == "ir") {
                args.push(text(&path));
                names.push(path.file_name().expect("a name").to_owned());
            }
        }
    }
    // No file has both a `main` and a first global of a type that isn't covered.
    names.extend(["a tensor".into(), "an f16".into()]);
    args.push(program("let XS = [1_i64, 2];\nfn main() { }").ir);
    args.push(program("fn main() { }\nlet G: f16 = 1.5;").ir);
    let count = args.len() - 2;
    assert!(count > 42, "only {count} files");
    let got = backend_common::results(&tool("sweep"), &args);
    assert_eq!(got.len(), count);
    let (mut without_main, mut globals, mut refused) = (0, 0, 0);
    let mut covered = Vec::new();
    for ((ir, got), name) in args[2..].iter().zip(&got).zip(&names) {
        let (result, list) = got.split_once('\n').expect("two lines");
        // The first global stands before everything else, so its type decides, unless that is covered.
        let first = ir.lines().find(|l| l.starts_with("global "));
        globals += usize::from(first.is_some() && ir.contains("\nfn @main("));
        let first = first.map(|line| {
            let (_, rest) = line.split_once(": ").expect("a type");
            let end = rest.find(" untyped @").or_else(|| rest.find(" @"));
            (line, &rest[..end.expect("a place")])
        });
        let first = first.filter(|(_, ty)| !COVERED_GLOBALS.contains(ty));
        if !ir.contains("\nfn @main(") {
            assert_eq!(result, "error: main.efe: this program has no `fn main()`");
            without_main += 1;
        } else if let Some((line, ty)) = first {
            let place = line.rsplit_once('@').expect("a place").1;
            let place = place.split_once("..").expect("a range").0;
            // `geo.shapes:1:2` in a module, and `1:2` in the entry file.
            let shown = match place.rsplit(':').collect::<Vec<_>>()[..] {
                [col, line] => format!("main.efe:{line}:{col}"),
                [col, line, module] => format!("{module}:{line}:{col}"),
                _ => panic!("{place}"),
            };
            let want = format!("error: {shown}: the native backend can't compile `{ty}` yet");
            assert_eq!(result, want);
            refused += 1;
        } else {
            assert!(
                result.starts_with("error: ") || result == "text",
                "{result}"
            );
        }
        if list == "0\n" {
            covered.push(name);
        }
    }
    // Each of the others has something that isn't covered.
    covered.sort();
    assert_eq!(
        covered,
        [
            "float_constants.ir",
            "int_floats.ir",
            "slots.ir",
            "values.ir"
        ]
    );
    assert!(
        without_main > 10 && globals > 7 && refused == 2,
        "{without_main} {globals} {refused}"
    );
}

// ----- Random programs -----

/// The same seed gives the same program on every system.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn random_programs_are_the_same_everywhere() {
    const HASHES: [u64; 2] = [0x7b3e_21f7_bce6_4a2d, 0xa39f_a637_1298_fa54];
    for (seed, hash) in SEEDS.into_iter().zip(HASHES) {
        let sample = sample(seed);
        sample.guard(|| {
            let got = sample.hash();
            assert_eq!(got, hash, "another program, now {got:#018x}");
        });
    }
}

/// The fixed ones have every op and type that the backend compiles, and stop with every error.
/// Each case ends as the generator says. `unreachable` is only printed, since nothing gets there.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn random_programs_have_everything() {
    let mut left: Vec<String> = STOPS.map(str::to_owned).to_vec();
    left.push(LIMIT.to_owned());
    let mut irs = Vec::new();
    for seed in seeds() {
        let sample = sample(seed);
        sample.guard(|| {
            let ends = sample.ends();
            left.retain(|what| !ends.contains(what));
            irs.push(sample.program().ir);
        });
    }
    if std::env::var_os("EFE_SEEDS").is_some() {
        // Another choice of seeds, perhaps a single one, doesn't have to have everything.
        return;
    }
    assert_eq!(left, Vec::<String>::new(), "no case stops with these");
    let ops = tool("ops");
    assert_eq!(results(&ops, &irs), [""], "no program has these");
    // The tool notices what is missing.
    let few = results(&ops, &[program("fn main() { print(1_i64); }\n").ir]).remove(0);
    assert_eq!(few.lines().count(), 75, "{few}");
    assert!(few.contains("no unreachable\n") && !few.contains("no print i64\n"));
}

/// Whatever goes wrong with one, the message has its seed and its text.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_random_program_is_shown_if_a_check_fails() {
    let sample = sample(7);
    let why = sample.shown(|| assert_eq!(1, 2, "a number"));
    assert!(why.contains("failed: assertion `left == right` failed: a number\n"));
    assert!(why.contains("Only this one runs with EFE_SEEDS=7..8 set.\n"));
    let why = sample.shown(|| panic!("a text"));
    assert!(why.contains("failed: a text\n"));
}

/// The backend compiles them, and the scan finds nothing. On Windows, `backend_run` does this,
/// and runs them too, so here nothing is left to do.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn random_programs_compile() {
    if cfg!(windows) && std::env::var_os("EFE_SEEDS").is_none() {
        return;
    }
    let samples: Vec<random::Sample> = seeds().into_iter().map(sample).collect();
    for (sample, got) in samples.iter().zip(compile_samples(&samples)) {
        sample.guard(|| {
            well_formed(&got);
            sample.frame(&got);
        });
    }
}
