//! What the native backend prints, and what it refuses. None of this runs a program, so
//! it is checked on every system.

mod backend_common;

use std::path::Path;

use backend_common::planted::{
    BODY, CRASHED, FINE, MARKED, MISSED, PARTS, PLANTED, RIGHT, UNEXCUSED, WAYS,
};
use backend_common::scan::{self, scan, ways};
use backend_common::{
    Program, Random, assemble, compile, compile_tool, compile_tool_in, compile_with, file,
    functions, golden, modules, on_stack, program, program_part, raw, real_runtime, repository,
    run, runtime, runtime_line, text, well_formed,
};

fn tool(name: &str) -> efe_ir::Module {
    compile_tool(&text(&file(&format!("tools/{name}.efe"))))
}

// ----- The text -----

/// The program of the slice: arguments, results, a check that fails, a place for every op
/// that calls, `print` with a label, and an `if`.
#[test]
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

/// The runtime's role: loops, variables, conversions, `!`, an `if` with a value, `return`
/// inside a region, what replaces a call of `raw`, and a failed check, which gives its
/// place to `rt.fail.internal`. The assembler takes the text.
///
/// The scan for counts leaves this text out, as section 6 of `backend.md` says: `raw.frame()`
/// stands in a function of the test's own here, and only `rt.report.…` may take that address.
/// So it isn't the text of a program.
#[test]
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
fn the_text_of_every_op() {
    let got = compile(&[program(&text(&file("ops.efe")))]).remove(0);
    let part = program_part(&got);
    assert_eq!(scan::program(&part), Vec::<String>::new());
    golden("ops.s", &part);
}

/// Every way through a function, and values that aren't numbers.
#[test]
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
fn the_driver() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("backend-driver");
    std::fs::create_dir_all(folder.join("geo")).expect("make a folder");
    let main = "import geo.shapes;\nfn main() { print(shapes.grow(1)); }\n";
    let shapes = "pub fn grow(n: i64) -> i64 { n + 1 }\n";
    let good = modules("main.efe", main, &[("geo.shapes", shapes)]);
    let bad = program("fn main() { print(1.5_f64); }\n");
    let write = |name: &str, text: &str| {
        std::fs::write(folder.join(name), text).expect("write a file");
    };
    write("runtime.ir", real_runtime());
    write("geo/shapes.efe", shapes);
    let driver = repository().join("compiler/backend_check.efe");
    let raw = repository().join("runtime/raw.s");
    let run = |program: &Program| {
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
    assert_eq!(run(&good), (Some(0), String::new()));
    let want = compile(std::slice::from_ref(&good)).remove(0);
    assert_eq!(text(&folder.join("app.s")), want);

    let why = "main.efe:1:19: the native backend can't compile `const` on `f64` yet\n";
    assert_eq!(run(&bad), (Some(4), why.to_owned()));
    assert_eq!(text(&folder.join("app.s")), want, "the old text stays");
}

/// A user's own module `raw` is a module like any other.
#[test]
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
fn the_scan_finds_what_crashed() {
    for (want, text) in CRASHED {
        assert_eq!(scan::program(text), [want]);
    }
}

/// `raw.s` has no mark, and the scan finds nothing in all of it.
#[test]
fn raw_touches_no_count() {
    assert_eq!(scan(&raw(), &[]), Vec::<String>::new());
    assert_eq!(ways(&raw()), Vec::<String>::new());
}

/// A mark says that something else has checked the address. So only the file that replaces
/// a call of `raw` may print `# plain`, and until increment 3 nothing prints `# count`.
#[test]
fn marks_stand_in_one_file() {
    let mut seen = Vec::new();
    for entry in std::fs::read_dir(repository().join("compiler/backend")).expect("a folder") {
        let path = entry.expect("an entry").path();
        for line in text(&path).lines() {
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
    assert!(!seen.is_empty());
    for (name, mark) in seen {
        assert!(
            name == "calls.efe" && mark == "plain",
            "`# {mark}` in {name:?}"
        );
    }
}

// ----- The runtime -----

/// `raw.s` is cut into functions only if it keeps to its rules.
#[test]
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
    let program = program("fn main() { print(\"a\", f()); }\nfn f() -> i64 { 1 }");
    let got = compile_with(&runtime(&change), &raw(), &[program]).remove(0);
    got.lines().next().unwrap_or("").to_owned()
}

/// The backend looks at the runtime before it prints a call of it.
#[test]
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
            "pub fn text(s: u64) {",
            "pub fn text(s: u64, more: u64) {",
            "error: the runtime's function `print.text` should be `(u64) -> ()`, but it is `(u64, u64) -> ()`",
        ),
        (
            "print.efe",
            "pub fn space() {",
            "pub fn blank() {",
            "error: the runtime's function `print.space` should be `() -> ()`, but it is `missing`",
        ),
        (
            "raw.efe",
            "pub fn exit(status: u64) { }",
            "pub fn exit(status: u64) { }\npub fn sleep(ms: u64) { }",
            "error: the native backend doesn't know the runtime's function `raw.sleep`",
        ),
        (
            "print.efe",
            "output.byte(32);",
            "output.byte(u64(abs(-32_i64)));",
            "error: runtime/print.efe:LINE:21: the native backend can't compile `abs` yet",
        ),
        // A cycle of one function, and of two.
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
            "error: runtime/print.efe:LINE+4:5: a call in the runtime leads back to its own function",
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
        let want = want
            .replace("LINE+4", &(line + 4).to_string())
            .replace("LINE", &line.to_string());
        assert_eq!(with_runtime(file, old, new), want, "{new}");
    }
    // A stub that isn't there.
    let less = raw().replace("rt.raw.exit:", "rt.raw.leave:");
    let got = compile_with(real_runtime(), &less, &[program("fn main() { }")]).remove(0);
    assert_eq!(
        got,
        "error: runtime/raw.s: the function `rt.raw.exit` is missing"
    );
}

/// Sums and decimal text of numbers of two words, against Rust's `u128`.
#[test]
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

// ----- Refusals -----

/// Compiles one program for each line and compares the errors.
fn refused(cases: &[(&str, &str)]) {
    let programs: Vec<Program> = cases.iter().map(|c| program(c.0)).collect();
    for ((src, want), got) in cases.iter().zip(compile(&programs)) {
        assert_eq!(got, format!("error: {want}"), "{src}");
    }
}

/// `cases` are the bodies of `main`, on line 3. `f` gives an `i64`.
fn refused_in_main(cases: &[(&str, &str)]) {
    let cases: Vec<(String, String)> = cases
        .iter()
        .map(|(body, want)| {
            (
                format!("fn f() -> i64 {{ 1 }}\n\nfn main() {{ {body} }}\n"),
                format!("main.efe:3:{want} yet"),
            )
        })
        .collect();
    let cases: Vec<(&str, &str)> = cases.iter().map(|c| (&*c.0, &*c.1)).collect();
    refused(&cases);
}

#[test]
fn refuses_ops_that_are_not_covered() {
    const NOT: &str = "the native backend can't compile";
    refused_in_main(&[
        ("print(f() & 1);", &format!("19: {NOT} `bitand`")),
        ("print(abs(f()));", &format!("19: {NOT} `abs`")),
        ("if \"a\" == \"b\" { }", &format!("16: {NOT} `eq` on `str`")),
        // A bare number has no type of its own yet.
        ("print(4);", &format!("19: {NOT} `const` on `{{integer}}`")),
        (
            "print(n: 4);",
            &format!("22: {NOT} `const` on `{{integer}}`"),
        ),
        ("print(1.5_f64);", &format!("19: {NOT} `const` on `f64`")),
        (
            "print(i64(f() == 1));",
            &format!("19: {NOT} `convert` on `bool`"),
        ),
        ("print(i32(f()));", &format!("19: {NOT} `convert` on `i32`")),
        ("for i in 0..f() { }", &format!("22: {NOT} `range`")),
        ("let xs = [f()];", &format!("22: {NOT} `array`")),
    ]);
}

/// Types that no op shows.
#[test]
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
            "fn main() { let mut s = 1_i32; s = 2_i32; }",
            &format!("main.efe:1:1: {NOT} `i32` yet"),
        ),
        (
            "fn f[type T](x: i64, y: T) { }\nfn main() { f(1, \"a\"); }",
            &format!("main.efe:1:1: {NOT} `[type T]` yet"),
        ),
    ]);
}

/// The interpreter computes every global before `main`, also one that nothing uses.
#[test]
fn refuses_globals() {
    const NOT: &str = "the native backend can't compile a global yet";
    refused(&[
        (
            "fn noisy() -> i64 { print(\"first\"); 1 }\nlet G = noisy();\nfn main() { print(G); }",
            &format!("main.efe:2:1: {NOT}"),
        ),
        (
            "fn big() -> i64 { 9223372036854775807 }\n\nlet G = big() + 1;\nfn main() { print(\"ran\"); }",
            &format!("main.efe:3:1: {NOT}"),
        ),
        (
            "let G = 1;\nfn main() { print(\"ran\"); }",
            &format!("main.efe:1:1: {NOT}"),
        ),
    ]);
    let main = "import geo;\nfn main() { print(geo.f()); }";
    let geo = "pub fn f() -> i64 { 1 }\nlet G = f();\n";
    let got = compile(&[modules("./main.efe", main, &[("geo", geo)])]);
    assert_eq!(got[0], format!("error: .\\geo.efe:2:1: {NOT}"));
}

#[test]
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

/// Nothing counts calls yet, so none of these may run.
#[test]
fn refuses_recursion() {
    const NOT: &str =
        "the native backend can't compile a call that could reach the limit of 1000 calls yet";
    refused(&[
        (
            "fn f(n: i64) -> i64 {\n    f(n + 1)\n}\nfn main() { print(f(0)); }",
            &format!("main.efe:2:5: {NOT}"),
        ),
        (
            "fn f(n: i64) {\n    if n == 5 { g(n); }\n}\nfn g(n: i64) { f(n + 1); }\nfn main() { f(0); }",
            &format!("main.efe:4:16: {NOT}"),
        ),
        ("fn main() { main(); }", &format!("main.efe:1:13: {NOT}")),
    ]);
}

/// A function that `main` doesn't reach isn't looked at, and isn't in the text.
#[test]
fn leaves_out_what_is_not_reached() {
    let src = "fn unused(xs: list[str]) -> i64 { unused(xs) }\nfn main() { print(\"ran\"); }";
    let got = compile(&[program(src)]).remove(0);
    assert!(got.contains("\nfn.main:\n"), "{got}");
    assert!(!got.contains("unused"), "{got}");
}

/// A frame of 4,080 bytes is the largest one without stack probes.
#[test]
fn refuses_a_large_frame() {
    // One home for each `+`, 16 bytes of arguments for the report, and 8 for the place.
    let sums = |n: usize| {
        let sum = "a".to_owned() + &" + 1".repeat(n);
        program(&format!(
            "fn f(a: i64) -> i64 {{\n    {sum}\n}}\n\nfn main() {{ print(f(1)); }}\n"
        ))
    };
    let got = compile(&[sums(507), sums(508)]);
    assert!(got[0].contains("fn.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 4080\n"));
    assert_eq!(
        got[1],
        "error: main.efe:1:1: the native backend can't compile a frame of 4096 bytes or more yet"
    );
}

// ----- The walk over the calls -----

/// What the walk gets from a program: the deepest block, and how deep each call is.
#[test]
fn reads_calls_and_blocks() {
    let src = "fn a() -> i64 { 1 }\n\
        fn b() { a(); if a() == 1 { a(); if a() == 2 { } else { a(); if a() == 3 {\n a(); } } } b(); }\n\
        fn c() { while a() == 1 { a(); } }\n\
        fn main() { }\n";
    let ir = program(src).ir;
    let got = on_stack(|| run(&tool("nodes"), &[ir]));
    assert_eq!(
        got,
        "a: 0 at line 1\n\
         b: 3 at line 3, a 0, a 0, b 0, a 1, a 1, a 2, a 2, a 3\n\
         c: 1 at line 4, a 1, a 1\n\
         main: 0 at line 5\n"
    );
}

/// The verdict for each graph, written as in `tools/walk.efe`.
fn walk(graphs: &[String]) -> Vec<String> {
    let out = on_stack(|| run(&tool("walk"), graphs));
    out.lines().map(str::to_owned).collect()
}

#[test]
fn stops_at_both_limits() {
    // `calls` functions behind `main`, each called by the one before it, `depth` blocks deep.
    let chain = |calls: usize, depth: usize, last: &str| {
        let mut out: Vec<String> = (1..=calls).map(|n| format!("0 {n}:{depth}")).collect();
        out.push(last.to_owned());
        out.join(";")
    };
    // 24 calls 200 deep. The last function calls `small` at depth 0, and has a deeper block.
    let behind = |deepest: usize| format!("{};0", chain(24, 200, &format!("{deepest} 25:0")));
    let cases = [
        (chain(999, 0, "0"), "fine"),
        (chain(1000, 0, "0"), "calls: function 0, call 0"),
        (chain(25, 200, "0"), "fine"),
        (chain(24, 200, "201"), "blocks: function 24"),
        (behind(200), "fine"),
        (behind(201), "blocks: function 24"),
        ("5000".to_owned(), "fine"),
        ("5001".to_owned(), "blocks: function 0"),
        // The second call is the heavier one, and the third is seen before.
        ("0 1:0 2:4999 1:4000;1000;1".to_owned(), "fine"),
        (
            "0 1:0 2:4999 1:4001;1000;1".to_owned(),
            "blocks: function 1",
        ),
        // Behind two functions, and into itself.
        ("0 1:0;0 2:0;0 1:3".to_owned(), "calls: function 2, call 0"),
        ("0 1:0;0 1:0".to_owned(), "calls: function 1, call 0"),
        // Function 1 is a recursion that nobody calls.
        ("0;0 1:0".to_owned(), "fine"),
    ];
    let graphs: Vec<String> = cases.iter().map(|c| c.0.clone()).collect();
    for (case, got) in cases.iter().zip(walk(&graphs)) {
        assert_eq!(got, case.1, "{}", case.0);
    }
}

/// Random graphs against a search of every chain of calls.
#[test]
fn walks_random_graphs() {
    type Graph = Vec<(u64, Vec<(usize, u64)>)>;
    /// The most blocks open from the start of `at` on, or nothing if it can reach itself.
    fn most(graph: &Graph, at: usize, open: &mut Vec<usize>) -> Option<u64> {
        if open.contains(&at) {
            return None;
        }
        open.push(at);
        let mut out = graph[at].0;
        for &(to, depth) in &graph[at].1 {
            out = out.max(depth + most(graph, to, open)?);
        }
        open.pop();
        Some(out)
    }
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut below = |n: u64| random.next() % n;
    let mut graphs = Vec::new();
    let mut want = Vec::new();
    for _ in 0..400 {
        let n = 1 + below(7) as usize;
        let graph: Graph = (0..n)
            .map(|from| {
                let calls = (0..below(4))
                    .map(|_| {
                        // Most calls go to a later function, or nearly every graph has a cycle.
                        let to = if below(12) == 0 {
                            below(n as u64)
                        } else {
                            from as u64 + 1 + below(3)
                        };
                        (to as usize, below(2500))
                    })
                    .filter(|c| c.0 < n)
                    .collect();
                // Some blocks are deeper than every call, so that a chain ends before its last
                // function.
                let more = if below(3) == 0 { below(3000) } else { 0 };
                (below(2500) + more, calls)
            })
            .collect();
        want.push(match most(&graph, 0, &mut Vec::new()) {
            None => "calls",
            Some(b) if b > 5000 => "blocks",
            Some(_) => "fine",
        });
        let functions: Vec<String> = graph
            .iter()
            .map(|(deepest, calls)| {
                let calls: String = calls.iter().map(|(to, d)| format!(" {to}:{d}")).collect();
                format!("{deepest}{calls}")
            })
            .collect();
        graphs.push(functions.join(";"));
    }
    for kind in ["calls", "blocks", "fine"] {
        let n = want.iter().filter(|w| **w == kind).count();
        assert!(n > 40, "only {n} graphs are {kind}");
    }
    for ((graph, want), got) in graphs.iter().zip(want).zip(walk(&graphs)) {
        assert_eq!(got.split(':').next(), Some(want), "{graph}");
    }
}

// ----- Paths -----

/// What `efe run` of a24b0b4 shows on Windows for the module `geo.shapes`. The last three
/// are only read off the seed's source, because a test would need a file in a root.
#[test]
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

/// Every IR file of the seed's tests gives a text or a refusal, and no op stops the
/// interpreter. Few of them have a `main`, so the list of what isn't covered is asked for
/// all their functions as well.
#[test]
fn goes_through_every_golden() {
    let folder = repository().join("crates/efe_ir/tests");
    let mut args = vec![real_runtime().to_owned(), raw()];
    for part in ["programs", "modules", "snapshots"] {
        for entry in std::fs::read_dir(folder.join(part)).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.extension().is_some_and(|e| e == "ir") {
                args.push(text(&path));
            }
        }
    }
    let count = args.len() - 2;
    assert!(count > 40, "only {count} files");
    let got = backend_common::results(&tool("sweep"), &args);
    assert_eq!(got.len(), count);
    let (mut without_main, mut globals) = (0, 0);
    for (ir, got) in args[2..].iter().zip(&got) {
        let (result, list) = got.split_once('\n').expect("two lines");
        let first = ir.lines().find(|l| l.starts_with("global "));
        if !ir.contains("\nfn @main(") {
            assert_eq!(result, "error: main.efe: this program has no `fn main()`");
            without_main += 1;
        } else if let Some(line) = first {
            let place = line.rsplit_once('@').expect("a place").1;
            let place = place.split_once("..").expect("a range").0;
            // `geo.shapes:1:2` in a module, and `1:2` in the entry file.
            let shown = match place.rsplit(':').collect::<Vec<_>>()[..] {
                [col, line] => format!("main.efe:{line}:{col}"),
                [col, line, module] => format!("{module}:{line}:{col}"),
                _ => panic!("{place}"),
            };
            let want = format!("error: {shown}: the native backend can't compile a global yet");
            assert_eq!(result, want);
            globals += 1;
        } else {
            assert!(
                result.starts_with("error: ") || result == "text",
                "{result}"
            );
        }
        // Each of them has something that isn't covered.
        assert_ne!(list, "0\n", "{ir}");
    }
    assert!(without_main > 10 && globals > 5, "{without_main} {globals}");
}
