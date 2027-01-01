//! Texts that the runtime makes and frees, natively: joining, slices, `str(x)`, format widths, the allocator
//! below them, and what a console gets.
//!
//! **The backend can't print the calls below these functions yet.** `backend_common/objects.rs` adds what is
//! missing, for these tests alone.
#![cfg(windows)]

mod backend_common;

use std::fmt::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use backend_common::lines::same_lines;
use backend_common::native::{Cases, WHICH, folder, interpreter, output, show, start, write};
use backend_common::{Program, assemble, objects, program};

/// What the runtime does in place of `print(number)` and `print(text)`. A number is kept, with the four before
/// it. A text is what the last number says: 1 and 11 wait for a second text.
const PROBE: &str = "
pub fn uint(v: u64) {
    let mut i: u64 = 4;
    while i > 0 {
        raw.store64(raw.state() + 648 + i * 8, raw.load64(raw.state() + 640 + i * 8));
        i = i - 1;
    }
    raw.store64(raw.state() + 648, v);
}

fn kept(i: u64) -> u64 { raw.load64(raw.state() + 648 + i * 8) }

pub fn text(s: u64) {
    let what = kept(0);
    raw.store64(raw.state() + 648, 0);
    if what == 0 { output.text(s); }
    if what == 1 || what == 11 || what == 13 {
        raw.store64(raw.state() + 648, what + 1);
        raw.store64(raw.state() + 688, s);
        return;
    }
    let first = raw.load64(raw.state() + 688);
    if what == 2 {
        // Of two constants, in place, and in place no more once the block is full.
        let mut out = texts.join(first, s);
        out = texts.join(out, first);
        out = texts.join(out, s);
        shown(out);
    }
    if what == 3 { shown(texts.slice(s, kept(4), kept(3), kept(2), kept(1))); }
    if what == 4 { output.number(offsets.byte(s, kept(2), kept(1))); }
    if what == 5 {
        texts.begin();
        let mut i: u64 = 0;
        while i < kept(1) {
            output.text(s);
            i = i + 1;
        }
        shown(texts.end());
    }
    if what == 6 { output.number(edges()); }
    if what == 7 { output.number(again()); }
    if what == 8 { output.number(large()); }
    if what == 10 { output.number(shared()); }
    if what == 9 {
        // No memory for this one: the program stops.
        let end = joined.make(140737488355328);
        fail.memory(raw.load64(s + 16) + end);
    }
    if what == 12 { shown(texts.padded(texts.join(first, raw.text(\"\")), s, false)); }
    if what == 14 { shown(texts.padded(texts.join(first, raw.text(\"\")), s, true)); }
}

fn shown(s: u64) {
    output.text(s);
    raw.drop(s);
}

/// For each size of a block, a text that fills it to its last byte, with another object right behind it. How
/// often that one stood there, plus 1,000 for each thing that is wrong.
fn edges() -> u64 {
    let mut out: u64 = 0;
    let mut k: u64 = 3;
    while k < 77 {
        let n = sizes.size(k) - 32;
        // It may take a block that an earlier size has left.
        let other = joined.make(n);
        let a = joined.make(n);
        let b = joined.make(n);
        if b == a + 32 + n { out = out + 1; }
        filled(a, n, 120);
        filled(b, n, 121);
        if !is_text(a, n) || !is_text(b, n) || raw.load64(a + 24) != n { out = out + 1000; }
        // One byte more doesn't fit.
        let c = joined.grow(a, raw.text(\"z\") + 32, 1);
        if c == a || !is_text(c, n + 1) || !is_text(b, n) { out = out + 1000; }
        if !holds(c, n, 120) || raw.load8(c + 32 + n) != 122 || !holds(b, n, 121) { out = out + 1000; }
        raw.drop(b);
        raw.drop(other);
        raw.drop(c);
        k = k + 1;
    }
    out
}

fn filled(s: u64, n: u64, b: u64) {
    let mut i: u64 = 0;
    while i < n {
        raw.store8(s + 32 + i, b);
        i = i + 1;
    }
}

fn holds(s: u64, n: u64, b: u64) -> bool {
    let mut i: u64 = 0;
    while i < n && raw.load8(s + 32 + i) == b {
        i = i + 1;
    }
    i == n
}

/// Whether the header is that of a text of `n` bytes with one holder.
fn is_text(s: u64, n: u64) -> bool {
    raw.sole(s) && raw.load32(s + 4) == 0 && raw.load64(s + 8) == raw.node(\"str\") && raw.load64(s + 16) == n
}

/// Makes and frees 300,000 texts. From the second round on, all of them fit what was freed, so the chunk stays
/// as it is: the result is how many bytes were taken off it since then.
fn again() -> u64 {
    let mut before: u64 = 0;
    let mut round: u64 = 0;
    while round < 10000 {
        if round == 1 { before = raw.load64(raw.pool() + 616); }
        let mut s = raw.text(\"\");
        let mut i: u64 = 0;
        while i < 30 {
            s = texts.join(s, raw.text(\"0123456789\"));
            let part = texts.slice(s, 10, i, 0, 0);
            raw.drop(part);
            i = i + 1;
        }
        raw.drop(s);
        round = round + 1;
    }
    before - raw.load64(raw.pool() + 616)
}

/// A text with two holders and room for more: what one adds must not reach the other. Each thing that is wrong
/// counts 1,000.
fn shared() -> u64 {
    let mut out: u64 = 0;
    let s = joined.make(3);
    filled(s, 3, 120);
    if raw.load64(s + 24) < 4 || !is_text(s, 3) { out = out + 1000; }
    raw.keep(s);
    if raw.sole(s) { out = out + 1000; }
    let c = joined.grow(s, raw.text(\"z\") + 32, 1);
    if c == s || !is_text(c, 4) || !holds(c, 3, 120) || raw.load8(c + 35) != 122 { out = out + 1000; }
    // The other holder has it alone now.
    if !is_text(s, 3) || !holds(s, 3, 120) { out = out + 1000; }
    if joined.grow(s, raw.text(\"z\") + 32, 1) != s { out = out + 1000; }
    raw.drop(s);
    raw.drop(c);
    // A constant counts no holders.
    let a = raw.text(\"a\");
    raw.keep(a);
    raw.drop(a);
    raw.drop(a);
    if raw.sole(a) || raw.load8(a + 32) != 97 { out = out + 1000; }
    out
}

/// Blocks that Windows gives: 1,000 for each thing that is wrong.
fn large() -> u64 {
    let mut out: u64 = 0;
    let mut i: u64 = 0;
    while i < 2000 {
        // A little more than 1 MiB each.
        let mut s = joined.make(1048545);
        if !is_text(s, 1048545) || raw.load64(s + 24) != 1052640 { out = out + 1000; }
        raw.store8(s + 32 + 1052639, 1);
        s = joined.grow(s, raw.text(\"0123456789\") + 32, 10);
        if !is_text(s, 1048555) || raw.load8(s + 32 + 1048554) != 57 { out = out + 1000; }
        raw.drop(s);
        i = i + 1;
    }
    // More than a program can have, each refused before anything is added to it.
    if joined.make(18446744073709551615) != 0 || joined.make(140737488355329) != 0 { out = out + 1000; }
    if joined.make(140737488355328) != 0 || joined.make(70368744177664) != 0 { out = out + 1000; }
    if joined.grow(raw.text(\"a\"), raw.text(\"b\") + 32, 18446744073709551615) != 0 { out = out + 1000; }
    if joined.grow(raw.text(\"a\"), raw.text(\"b\") + 32, 140737488355328) != 0 { out = out + 1000; }
    out
}
";

/// The runtime with the probe, and its `raw.s`.
fn changed() -> (String, String) {
    let runtime = objects::runtime(&|path, text| {
        if path != "print.efe" {
            return text;
        }
        let mut text = format!(
            "import fail;\nimport joined;\nimport offsets;\nimport raw;\nimport sizes;\nimport texts;\n{}",
            text.replace("import fail;\n", "")
                .replace("import raw;\n", "")
        );
        for old in [
            "\npub fn uint(v: u64) {\n    output.number(v);\n}\n",
            "\npub fn text(s: u64) {\n    output.text(s);\n}\n",
        ] {
            assert_eq!(text.matches(old).count(), 1, "{old}");
            text = text.replace(old, "\n");
        }
        text + PROBE
    });
    let raw = objects::raw();
    let old = "# +640: the text that the buffer goes to, or 0\n";
    assert_eq!(raw.matches(old).count(), 1);
    (runtime, raw.replace(old, &format!("{old}  .zero 48\n")))
}

fn compiled(programs: &[Program]) -> Vec<String> {
    let (runtime, raw) = changed();
    objects::compile_with(&runtime, &raw, programs)
}

fn build(folder: &Path, got: &str) -> PathBuf {
    objects::well_formed(got);
    let exe = folder.join("main.exe");
    assert_eq!(assemble(got, Some(&exe)), "");
    exe
}

fn literal(text: &str) -> String {
    format!("\"{}\"", efe_lexer::escape(text))
}

/// Joins, slices, single bytes, `str(x)` and widths, as the interpreter has them.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn objects_of_text() {
    let mut texts: Vec<String> = ["", "a", "ab", "äöü", "€uro", "🦀 crab", "0123456789abcdef"]
        .map(str::to_owned)
        .to_vec();
    for n in [31, 32, 33, 95, 96, 97, 480, 481, 1000] {
        texts.push("lmnopqrs".repeat(n / 8 + 1)[..n].to_owned());
    }
    let mut lines = Vec::new();
    for a in &texts {
        let shown = literal(a);
        for b in &texts {
            let b = literal(b);
            lines.push((
                format!("print(1_u64, {shown}, {b});"),
                format!("print(\"\", \"\", {shown} + {b} + {shown} + {b});"),
            ));
        }
        for spec in ["", "3", ">12", "^40", "é^600"] {
            let n = lines.len();
            let width = if spec.is_empty() {
                String::new()
            } else {
                format!(":{spec}")
            };
            lines.push((
                format!("print(11_u64, {shown}, \"{spec}\");"),
                format!("let t{n} = {shown}; print(\"\", \"\", f\"{{t{n}{width}}}\");"),
            ));
        }
        for n in [0, 1, 3, 100] {
            lines.push((
                format!("print({n}_u64, 5_u64, {shown});"),
                format!("print(\"\", \"\", {});", literal(&a.repeat(n))),
            ));
        }
        let ends: Vec<usize> = (0..=a.len())
            .filter(|i| a.is_char_boundary(*i) && (*i < 12 || a.len() - *i < 3))
            .collect();
        for lo in &ends {
            for hi in ends.iter().filter(|hi| *hi >= lo) {
                lines.push((
                    format!("print(6_u64, {lo}_u64, 10_u64, {hi}_u64, 3_u64, {shown});"),
                    format!("print(\"\", \"\", \"\", \"\", \"\", {shown}[{lo}..{hi}]);"),
                ));
            }
            lines.push((
                format!("print(10_u64, {lo}_u64, 0_u64, 0_u64, 3_u64, {shown});"),
                format!("print(\"\", \"\", \"\", \"\", \"\", {shown}[{lo}..]);"),
            ));
            if *lo < a.len() {
                lines.push((
                    format!("print(6_u64, {lo}_u64, 4_u64, {shown});"),
                    format!("print(\"\", \"\", \"\", {shown}[{lo}]);"),
                ));
            }
        }
    }
    for number in ["0", "-1", "-12345"] {
        let n = lines.len();
        lines.push((
            format!("print(13_u64, \"{number}\", \"08\");"),
            format!("let t{n} = {number}; print(\"\", \"\", f\"{{t{n}:08}}\");"),
        ));
    }
    // More than the buffer holds.
    lines.push((
        "print(9000_u64, 5_u64, \"0123456789\");".to_owned(),
        "let mut long = \"\"; for i in 0..9000 { long = long + \"0123456789\"; } print(\"\", \"\", long);"
            .to_owned(),
    ));
    same_lines("objects_of_text", &lines, &compiled, &build);
}

/// Offsets that are wrong, with the message and the hint of the interpreter.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn offsets_that_are_wrong() {
    // The text, and the two offsets or only one.
    let cases: [(&str, i64, Option<i64>); 17] = [
        ("abc", -1, None),
        ("abc", 3, None),
        ("a", 1, None),
        ("", 0, None),
        ("abc", i64::MIN, None),
        ("abc", i64::MAX, None),
        ("abc", -2, Some(9)),
        ("abc", 9, Some(-2)),
        ("abc", 0, Some(-1)),
        ("abc", 0, Some(4)),
        ("abc", 2, Some(1)),
        ("aäb", 3, Some(2)),
        ("aäb", 2, Some(4)),
        ("aäb", 0, Some(2)),
        ("€", 2, Some(3)),
        ("x🦀", 1, Some(4)),
        ("\u{200b}", 1, Some(3)),
    ];
    let arms = |native: bool| -> String {
        let mut out = String::new();
        for (k, (text, a, b)) in cases.iter().enumerate() {
            let text = literal(text);
            let line = match (native, b) {
                (true, None) => format!("print(6_u64, {}_u64, 4_u64, {text});", *a as u64),
                (true, Some(b)) => format!(
                    "print(6_u64, {}_u64, 6_u64, {}_u64, 3_u64, {text});",
                    *a as u64, *b as u64
                ),
                // The checker would see two constants.
                (false, None) => format!("let t = text({text}); print(t[number({a})]);"),
                (false, Some(b)) => {
                    format!("let t = text({text}); print(t[number({a})..number({b})]);")
                }
            };
            writeln!(out, "        {k} => {{ {line} }}").unwrap();
        }
        out.replace(
            "number(-9223372036854775808)",
            "number(-9223372036854775807 - 1)",
        )
    };
    let of = |which: &str, native: bool| {
        let more = if native {
            ""
        } else {
            "fn text(s: str) -> str { s }\nfn number(n: i64) -> i64 { n }\n"
        };
        program(&format!(
            "{which}{more}fn main() {{\n    match which() {{\n{}        _ => {{}}\n    }}\n}}\n",
            arms(native)
        ))
    };
    let got = compiled(&[of(WHICH, true)]).remove(0);
    objects::well_formed(&got);
    let folder = folder("offsets_that_are_wrong");
    let exe = folder.join("main.exe");
    let changed = backend_common::native::from_environment(&got);
    assert_eq!(assemble(&changed, Some(&exe)), "");
    let source = |which: &str| of(which, false);
    let cases_of = Cases {
        folder,
        exe,
        source: &source,
    };
    for (k, case) in cases.iter().enumerate() {
        let ran = output(&mut cases_of.native(k));
        let want = output(&mut cases_of.interpreter(k));
        let said = [&ran, &want].map(|o| {
            assert_eq!(o.status.code(), Some(3), "{case:?}: {}", show(o));
            let text = String::from_utf8_lossy(&o.stderr).into_owned();
            let help = text.lines().find_map(|l| l.split_once("= help: "));
            let help = help.map(|h| h.1.to_owned());
            (text.lines().next().map(str::to_owned), help)
        });
        assert_eq!(said[0], said[1], "{case:?}");
    }
}

/// The allocator: blocks filled to the last byte, blocks that are used again, and blocks from Windows.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn blocks_of_memory() {
    let source = "fn main() {\n    print(6_u64, \"\");\n    print(7_u64, \"\");\n    print(8_u64, \"\");\n    print(10_u64, \"\");\n    \
                  print(9_u64, \"abc\");\n}\n";
    let got = compiled(&[program(source)]).remove(0);
    let folder = folder("blocks_of_memory");
    let ran = output(&mut Command::new(build(&folder, &got)));
    // Of 74 sizes, one pair stands in two chunks.
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        " 73\n 0\n 0\n 0\n ",
        "{}",
        show(&ran)
    );
    assert_eq!(ran.status.code(), Some(3));
    let said = String::from_utf8_lossy(&ran.stderr).into_owned();
    let want =
        "runtime error: there isn't enough memory for a `str` of 3 bytes\n --> main.efe:6:5\n";
    assert!(said.starts_with(want), "{said}");
}

/// What goes to a console, in a file: there, the units of UTF-16 arrive as bytes, and never more than 100 of
/// them at once. Whole letters go out, also where the buffer is full.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn letters_for_a_console() {
    let runtime = objects::runtime(&|_, text| text);
    let mut raw = objects::raw();
    for (old, new) in [
        ("  mov eax, 1\n.L11:\n", ".L11:\n  mov eax, 1\n"),
        ("__imp_WriteConsoleW", "__imp_WriteFile"),
        (
            "  mov r8, qword ptr [rbp + 32]         # how many, below 2^32\n  lea r9, [rbp - 24]                   # where Windows puts how many it wrote\n  mov qword ptr [rsp + 32], 0          # the fifth argument\n  call qword ptr [rip + __imp_WriteFile]\n  cmp eax, 0\n  je .L12\n  mov eax, dword ptr [rbp - 24]\n",
            "  mov r8, qword ptr [rbp + 32]\n  cmp r8, 100\n  jbe .L900\n  mov r8, 100\n.L900:\n  add r8, r8\n  lea r9, [rbp - 24]\n  mov qword ptr [rsp + 32], 0\n  call qword ptr [rip + __imp_WriteFile]\n  test eax, eax\n  je .L12\n  mov eax, dword ptr [rbp - 24]\n  shr rax, 1\n",
        ),
    ] {
        assert_eq!(raw.matches(old).count(), 1, "{old}");
        raw = raw.replace(old, new);
    }
    // The buffer is full in the middle of a `€` each time, and a piece of 8,192 bytes ends inside each letter.
    let mut source =
        String::from("fn zero() -> i64 { 0 }\nfn main() {\n    print(\"a\", 1, true);\n");
    let mut want = String::from("a 1 true\n");
    for (shift, part, n) in [
        ("xy", "€", 24_000),
        ("x", "🦀€ä", 8_000),
        ("", "\u{ffff}\u{10000}", 2_500),
        ("xyz", "ä€", 4_000),
    ] {
        let text = format!("{shift}{}", part.repeat(n));
        writeln!(source, "    print(\"{text}\");").unwrap();
        writeln!(want, "{text}").unwrap();
    }
    source += "    print(1 / zero()); // ä€🦀\n}\n";
    let program = program(&source);
    let got = objects::compile_with(&runtime, &raw, std::slice::from_ref(&program)).remove(0);
    let folder = folder("letters_for_a_console");
    write(&folder, &program);
    let ran = output(&mut Command::new(build(&folder, &got)));
    let text = |bytes: &[u8]| {
        let units: Vec<u16> = bytes
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16(&units).expect("UTF-16")
    };
    let got = text(&ran.stdout);
    for (k, (got, want)) in got.lines().zip(want.lines()).enumerate() {
        assert!(got == want, "line {k}");
    }
    assert_eq!(got.len(), want.len());
    let seed = output(&mut interpreter(&folder, &program));
    assert_eq!(text(&ran.stderr), String::from_utf8_lossy(&seed.stderr));
    assert_eq!(ran.status.code(), Some(3));
}

/// A program on a console whose stderr is a file. What the console shows is for a person to look at, but the
/// file has to hold what the interpreter writes: **bytes, because only stdout is the console.**
///
/// The console belongs to this test, which starts itself once more for that, without a window.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_file_beside_a_console() {
    const INNER: &str = "EFE_INSIDE_A_CONSOLE";
    const NO_WINDOW: u32 = 0x0800_0000;
    if std::env::var_os(INNER).is_none() {
        let mut command = Command::new(std::env::current_exe().expect("this test"));
        command
            .args(["a_file_beside_a_console", "--exact", "--include-ignored"])
            .env(INNER, "1")
            .creation_flags(NO_WINDOW);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let limit = std::time::Duration::from_secs(300);
        let ran = start(&mut command).finish(limit).expect("it ends");
        assert!(ran.status.success(), "{}", show(&ran));
        return;
    }
    let runtime = objects::runtime(&|_, text| text);
    let source = "fn zero() -> i64 { 0 }\nfn main() {\n    print(\"ä é € 🦀\");\n    print(1 / zero()); // ä é € 🦀\n}\n";
    let program = program(source);
    let got =
        objects::compile_with(&runtime, &objects::raw(), std::slice::from_ref(&program)).remove(0);
    let folder = folder("a_file_beside_a_console");
    write(&folder, &program);
    let exe = build(&folder, &got);
    let console = |writes: bool| {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(writes)
            .open("CONOUT$")
            .expect("a console");
        assert!(std::io::IsTerminal::is_terminal(&file) || !writes);
        Stdio::from(file)
    };
    let run = |mut command: Command, writes: bool, name: &str| {
        let path = folder.join(name);
        let file = std::fs::File::create(&path).expect("a file");
        let ended = start(command.stdout(console(writes)).stderr(file)).end();
        (ended.status.code(), std::fs::read(path).expect("the file"))
    };
    let native = run(Command::new(&exe), true, "native.txt");
    let seed = run(interpreter(&folder, &program), true, "seed.txt");
    assert_eq!(native.0, Some(3));
    assert_eq!(
        String::from_utf8_lossy(&native.1),
        String::from_utf8_lossy(&seed.1)
    );
    // A console that can't be written.
    let (code, said) = run(Command::new(&exe), false, "closed.txt");
    assert_eq!(
        String::from_utf8_lossy(&said),
        "error: cannot write to stdout: Windows error 5\n"
    );
    assert_eq!(code, Some(2));
}
