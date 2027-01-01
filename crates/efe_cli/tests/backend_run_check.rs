//! An independent check of reading numbers, formats, texts and the allocator, natively. The values in
//! `backend_files/check/` come from exact fractions in Python. So three things are compared: these, the
//! interpreter and the native program.
#![cfg(windows)]

mod backend_common;

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use backend_common::native::{WHICH, folder, from_environment, interpreter, output, show, write};
use backend_common::{
    Program, assemble, compile_tool, compile_with, file, program, raw, runtime, text, well_formed,
};
use efe_interp::{Options, Stop};
use efe_ir::Module;

/// What the runtime does in place of `print(number)` and `print(text)`. The last number before a text says
/// what becomes of the text, and the four before it are kept.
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
    if what == 41 || what == 43 || what == 45 {
        raw.store64(raw.state() + 648, what + 1);
        raw.store64(raw.state() + 688, s);
        return;
    }
    let first = raw.load64(raw.state() + 688);
    if what == 0 { output.text(s); }
    if what == 1 { boolean(parse.boolean(s)); }
    if what > 1 && what < 11 { output.number(parse.whole(s, what)); }
    if what > 10 && what < 17 { output.number(parse.float(s, what)); }
    if what == 30 { format.whole(kept(1), kept(2), s); }
    if what == 31 { format.float(kept(1), kept(2), s); }
    if what == 42 {
        boolean(strings.equal(first, s));
        output.byte(32);
        boolean(strings.less(first, s));
    }
    if what == 44 { shown(texts.padded(texts.join(first, raw.text(\"\")), s, false)); }
    if what == 46 { shown(texts.padded(texts.join(first, raw.text(\"\")), s, true)); }
    if what == 50 { shown(texts.slice(s, kept(4), kept(3), kept(2), kept(1))); }
    if what == 51 { output.number(offsets.byte(s, kept(2), kept(1))); }
    if what == 60 { shown(doubled(s, kept(1))); }
    if what == 61 {
        texts.begin();
        beside(kept(2), s, kept(1));
        shown(texts.end());
    }
    if what == 62 { beside(kept(2), s, kept(1)); }
    if what == 70 { random(kept(2), kept(1)); }
    if what == 73 {
        // A narrow type without a precision has no text yet: an internal error, in the middle of a text.
        texts.begin();
        output.text(s);
        format.float(11, 15360, raw.text(\"\"));
        shown(texts.end());
    }
    if what == 71 {
        raw.drop(joined.make(100));
        raw.store64(raw.state() + 696, raw.load64(raw.letters() + 16384));
    }
    if what == 72 { boolean(raw.load64(raw.state() + 696) == raw.load64(raw.letters() + 16384)); }
}

fn shown(s: u64) {
    output.text(s);
    raw.drop(s);
}

fn beside(n: u64, s: u64, m: u64) {
    output.repeat(120, n);
    output.text(s);
    output.repeat(121, m);
}

/// `s = s + s`, again and again. Each second time somebody else holds it too.
fn doubled(s: u64, times: u64) -> u64 {
    let mut out = texts.join(s, raw.text(\"\"));
    let mut i: u64 = 0;
    while i < times {
        if i % 2 == 0 {
            out = texts.join(out, out);
        } else {
            raw.keep(out);
            let more = texts.join(out, out);
            raw.drop(out);
            out = more;
        }
        i = i + 1;
    }
    out
}

fn dice(n: u64) -> u64 {
    let v = raw.load64(raw.state() + 696) * 48271 % 2147483647;
    raw.store64(raw.state() + 696, v);
    v % n
}

fn length() -> u64 {
    let how = dice(40);
    if how < 20 { return dice(600); }
    // Around the sizes that are powers of 2, with the 32 bytes of the header.
    if how < 30 { return decimals.power(2, 6 + dice(11)) + dice(5) - 34; }
    if how < 39 { return dice(9000); }
    1048540 + dice(9)
}

/// Fills the whole block of a text, also behind its end.
fn fill(s: u64, b: u64) {
    let n = raw.load64(s + 24);
    let mut i: u64 = 0;
    while i < n {
        raw.store8(s + 32 + i, b);
        i = i + 1;
    }
}

/// 1 if something is wrong with a text of `n` bytes `b` that has one holder.
fn wrong(s: u64, n: u64, b: u64) -> u64 {
    if s % 16 != 0 || !raw.sole(s) || raw.load64(s + 16) != n || raw.load64(s + 24) < n { return 1; }
    if raw.load64(s + 8) != raw.node(\"str\") || raw.load32(s + 4) != 0 { return 1; }
    // Of a long one, the first byte and then each 97th from the last one back.
    let step: u64 = if n > 20000 { 97 } else { 1 };
    let mut i = n;
    while i > 0 {
        if raw.load8(s + 31 + i) != b { return 1; }
        i = if i > step { i - step } else { 0 };
    }
    0
}

/// Makes, lengthens, shares and frees texts in 40 places. Each has a byte of its own, so one that gets into
/// another is seen. Shows how many things were wrong, and whether there ever was no memory.
fn random(seed: u64, steps: u64) {
    raw.store64(raw.state() + 696, seed);
    let mut bad: u64 = 0;
    let mut none: u64 = 0;
    let mut table: u64 = 0;
    while table == 0 { table = joined.make(640); }
    let mut i: u64 = 0;
    while i < 640 {
        raw.store8(table + 32 + i, 0);
        i = i + 1;
    }
    i = 0;
    while i < steps {
        let at = dice(40);
        let place = table + 32 + at * 16;
        let s = raw.load64(place);
        let n = raw.load64(place + 8);
        let how = dice(10);
        let mut next = s;
        let mut size = n;
        if s == 0 {
            size = length();
            next = joined.make(size);
            if next != 0 { fill(next, 33 + at); }
        } else {
            bad = bad + wrong(s, n, 33 + at);
            if how < 4 {
                raw.drop(s);
                next = 0;
                size = 0;
            } else if how < 8 {
                let most = if n > 1100000 { 50 } else { n };
                let part = if n > 0 { dice(most) + 1 } else { 0 };
                next = joined.grow(s, s + 32 + (n - part), part);
                size = n + part;
            } else {
                raw.keep(s);
                let more = joined.grow(s, s + 32, n);
                if n > 0 {
                    if more == s { bad = bad + 1; }
                    if more == 0 { none = 1; } else {
                        bad = bad + wrong(more, n + n, 33 + at);
                        raw.drop(more);
                    }
                } else { raw.drop(s); }
                bad = bad + wrong(s, n, 33 + at);
            }
        }
        if next == 0 {
            if size > 0 || s == 0 { none = 1; }
            size = 0;
        }
        raw.store64(place, next);
        raw.store64(place + 8, size);
        i = i + 1;
    }
    i = 0;
    while i < 640 {
        let left = raw.load64(table + 32 + i);
        if left != 0 { raw.drop(left); }
        i = i + 16;
    }
    raw.drop(table);
    output.number(bad);
    output.byte(32);
    output.number(none);
}
";

/// `failing` is 0, or Windows has no memory at every call with this rest.
fn compiled(programs: &[Program], console: bool, failing: u64) -> Vec<String> {
    let runtime = runtime(&|path, mut text| {
        if path == "memory.efe" && failing > 0 {
            assert_eq!(text.matches("raw.virtual_alloc(").count(), 2);
            text = text.replace("raw.virtual_alloc(", "windows(");
            write!(
                text,
                "
fn windows(bytes: u64) -> u64 {{
    let n = raw.load64(raw.state() + 704);
    raw.store64(raw.state() + 704, n + 1);
    if n % {failing} == {} {{ 0 }} else {{ raw.virtual_alloc(bytes) }}
}}
",
                failing - 1
            )
            .unwrap();
        }
        if path != "print.efe" {
            return text;
        }
        let mut text = format!(
            "import decimals;\nimport format;\nimport joined;\nimport offsets;\nimport parse;\nimport strings;\nimport texts;\n{text}"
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
    let mut raw = raw();
    let old = "# +640: the text that the buffer goes to, or 0\n";
    let mut changes = vec![(old, format!("{old}  .zero 72\n"))];
    if console {
        changes.push(("  mov eax, 1\n.L11:\n", ".L11:\n  mov eax, 1\n".to_owned()));
        changes.push(("__imp_WriteConsoleW", "__imp_WriteFile".to_owned()));
        changes.push((
            "  lea r9, [rbp - 24]                   # where Windows puts how many it wrote\n",
            "  cmp r8, 1000\n  jbe .L900\n  mov r8, 1000\n.L900:\n  add r8, r8\n  lea r9, [rbp - 24]\n"
                .to_owned(),
        ));
        changes.push((
            "  mov eax, dword ptr [rbp - 24]\n",
            "  mov eax, dword ptr [rbp - 24]\n  shr rax, 1\n".to_owned(),
        ));
    }
    for (old, new) in changes {
        assert_eq!(raw.matches(old).count(), 1, "{old}");
        raw = raw.replace(old, &new);
    }
    compile_with(&runtime, &raw, programs)
}

fn build(folder: &Path, got: &str) -> PathBuf {
    well_formed(got);
    let exe = folder.join("main.exe");
    assert_eq!(assemble(got, Some(&exe)), "");
    exe
}

/// The rows of a file of `backend_files/check/`, cut at the tabs.
fn rows(name: &str) -> Vec<Vec<String>> {
    text(&file(&format!("check/{name}.txt")))
        .lines()
        .map(|l| l.split('\t').map(str::to_owned).collect())
        .collect()
}

fn literal(text: &str) -> String {
    format!("\"{}\"", efe_lexer::escape(text))
}

/// A native line, the same for the interpreter, and what both have to print, if that is known.
type Line = (String, String, Option<String>);

const REPEAT: &str = "fn rep(s: str, n: i64) -> str {\n    let mut out = \"\";\n    let mut part = s;\n    let mut left = n;\n    while left > 0 {\n        if left % 2 == 1 { out = out + part; }\n        part = part + part;\n        left = left / 2;\n    }\n    out\n}\n";

#[track_caller]
fn agree(test: &str, lines: &[Line]) {
    let chunks: Vec<_> = lines.chunks(400).collect();
    let source = |part: &[Line], native: bool| {
        let mut out = String::from(if native { "" } else { REPEAT });
        out += "fn main() {\n";
        for l in part {
            writeln!(out, "    {}", if native { &l.0 } else { &l.1 }).unwrap();
        }
        program(&format!("{out}}}\n"))
    };
    let native: Vec<Program> = chunks.iter().map(|c| source(c, true)).collect();
    let mut wrong = String::new();
    for (k, (part, got)) in chunks.iter().zip(compiled(&native, false, 0)).enumerate() {
        let folder = folder(&format!("{test}{k}"));
        let seed = source(part, false);
        write(&folder, &seed);
        let want = output(&mut interpreter(&folder, &seed));
        let ran = output(&mut Command::new(build(&folder, &got)));
        for o in [&want, &ran] {
            let said = String::from_utf8_lossy(&o.stderr);
            assert_eq!((o.status.code(), &*said), (Some(0), ""), "{test}{k}");
        }
        let [want, ran] = [want, ran].map(|o| String::from_utf8(o.stdout).expect("UTF-8"));
        let [want, ran]: [Vec<&str>; 2] = [&want, &ran].map(|t| t.split('\n').collect());
        assert_eq!((want.len(), ran.len()), (part.len() + 1, part.len() + 1));
        for (l, (want, ran)) in part.iter().zip(want.iter().zip(&ran)) {
            let known =
                l.2.as_deref()
                    .is_none_or(|e| want.trim_start_matches(' ') == e.trim_start_matches(' '));
            if want != ran || !known {
                let cut = |s: &str| s.chars().take(300).collect::<String>();
                writeln!(
                    wrong,
                    "{}\n  native {}\n  efe    {}\n  exact  {:?}",
                    cut(&l.1),
                    cut(ran),
                    cut(want),
                    l.2.as_deref().map(cut)
                )
                .unwrap();
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

const CODES: [&str; 17] = [
    "", "bool", "i4", "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "f16", "bf16", "f32",
    "f64", "f8e4m3", "f8e5m2",
];

fn code(name: &str) -> usize {
    CODES.iter().position(|c| *c == name).expect("a type")
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_parse_values() {
    let lines: Vec<Line> = rows("parse")
        .iter()
        .map(|r| {
            let (name, text, bits) = (&r[0], &r[1], &r[2]);
            let c = code(name);
            let value = format!("parse_{name}(\"{text}\")");
            let (shown, bits) = match c {
                1 => (value, if bits == "1" { "true" } else { "false" }.to_owned()),
                2..=5 => (format!("to_bits(i64({value}))"), bits.clone()),
                7..=10 => (value, bits.clone()),
                _ => (format!("to_bits({value})"), bits.clone()),
            };
            (
                format!("print({c}_u64, \"{text}\");"),
                format!("print(\"\", {shown});"),
                Some(bits),
            )
        })
        .collect();
    assert!(lines.len() > 3500);
    agree("check_parse_values", &lines);
}

fn why(tool: &Module, args: &[String]) -> (String, String) {
    match efe_interp::run_with_args(tool, args, &mut Vec::new(), &Options::default()) {
        Err(Stop::Error(e)) => (e.message, e.hint.unwrap_or_default()),
        other => panic!("{args:?}: {other:?}"),
    }
}

/// Native lines that each end with an error, and the message and the hint.
fn errors(test: &str, cases: &[(String, (String, String))]) {
    let mut wrong = String::new();
    for (k, part) in cases.chunks(300).enumerate() {
        let mut source = format!("{WHICH}fn main() {{\n    match which() {{\n");
        for (n, c) in part.iter().enumerate() {
            writeln!(source, "        {n} => {{ {} }}", c.0).unwrap();
        }
        source += "        _ => {}\n    }\n}\n";
        let got = compiled(&[program(&source)], false, 0).remove(0);
        well_formed(&got);
        let exe = folder(&format!("{test}{k}")).join("main.exe");
        assert_eq!(assemble(&from_environment(&got), Some(&exe)), "");
        for (n, (line, want)) in part.iter().enumerate() {
            let ran = output(Command::new(&exe).env("EFE_CASE", n.to_string()));
            let said = String::from_utf8_lossy(&ran.stderr).into_owned();
            let first = said.lines().next().unwrap_or_default();
            let help = said.lines().find_map(|l| l.split_once("= help: "));
            let help = help.map(|h| h.1).unwrap_or_default();
            let first = first.strip_prefix("runtime error: ").unwrap_or(first);
            if ran.status.code() != Some(3) || (first, help) != (&*want.0, &*want.1) {
                writeln!(wrong, "{line}\n  wanted {want:?}\n  {}", show(&ran)).unwrap();
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_parse_errors() {
    static TOOL: OnceLock<Module> = OnceLock::new();
    let tool = TOOL.get_or_init(|| {
        let ways: String = CODES[1..]
            .iter()
            .map(|t| format!("    if args[0] == \"{t}\" {{ print(parse_{t}(args[1])); }}\n"))
            .collect();
        compile_tool(&format!("fn main(args: list[str]) {{\n{ways}}}\n"))
    });
    // The text itself, and not its literal.
    let plain = |s: &str| {
        let mut out = s.to_owned();
        for (from, to) in [
            ("\\n", "\n"),
            ("\\t", "\t"),
            ("\\0", "\0"),
            ("\\u{200b}", "\u{200b}"),
            ("\\\"", "\""),
        ] {
            out = out.replace(from, to);
        }
        out.replace("\\\\", "\\")
    };
    let mut cases = Vec::new();
    for r in rows("errors") {
        // A backslash in front of one of the letters above would be read wrongly here.
        if r[1].contains("\\\\") {
            continue;
        }
        let said = why(tool, &[r[0].clone(), plain(&r[1])]);
        assert_eq!(said, (r[2].clone(), r[3].clone()), "{}: {}", r[0], r[1]);
        cases.push((format!("print({}_u64, \"{}\");", code(&r[0]), r[1]), said));
    }
    assert!(cases.len() > 1000);
    errors("check_parse_errors", &cases);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_formats() {
    let mut lines: Vec<Line> = Vec::new();
    for r in rows("formats") {
        let (name, bits, spec) = (&r[0], &r[1], &r[2]);
        let c = code(name);
        let value = match &**name {
            "u64" => format!("{bits}_u64"),
            "f64" => format!("f64_from_bits({bits}_u64)"),
            "f32" => format!("f32_from_bits(u32({bits}_u64))"),
            "f16" | "bf16" => format!("{name}_from_bits(u16({bits}_u64))"),
            "f8e4m3" | "f8e5m2" => format!("{name}_from_bits(u8({bits}_u64))"),
            _ => format!("{name}(i64_from_bits({bits}_u64))"),
        };
        let spec_of = if spec.is_empty() {
            String::new()
        } else {
            format!(":{spec}")
        };
        let what = if c > 10 { 31 } else { 30 };
        lines.push((
            format!("print({bits}_u64, {c}_u64, {what}_u64, \"{spec}\");"),
            format!("print(\"\", \"\", \"\", f\"{{{value}{spec_of}}}\");"),
            (r[3] != "-").then(|| r[3].clone()),
        ));
    }
    agree("check_formats", &lines);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_widths() {
    let mut lines: Vec<Line> = Vec::new();
    for (n, r) in rows("widths").iter().enumerate() {
        let (kind, body, spec) = (&r[0], &r[1], &r[2]);
        let number = kind == "number";
        let value = if number { body.clone() } else { literal(body) };
        let spec_of = if spec.is_empty() {
            String::new()
        } else {
            format!(":{spec}")
        };
        lines.push((
            format!(
                "print({}_u64, {}, \"{spec}\");",
                if number { 45 } else { 43 },
                literal(body)
            ),
            format!("let t{n} = {value}; print(\"\", \"\", f\"{{t{n}{spec_of}}}\");"),
            (r[3] != "-").then(|| r[3].clone()),
        ));
    }
    agree("check_widths", &lines);
}

const LETTERS: [&str; 7] = ["a", "ä", "€", "🦀", "\u{7ff}", "\u{ffff}", "\u{10ffff}"];

/// Letters of each size around the end of the buffer, straight and in a text that is collected. And texts that
/// double.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_the_end_of_the_buffer() {
    let mut lines: Vec<Line> = Vec::new();
    for c in LETTERS {
        for before in 65526..=65537 {
            for after in [0, 1, 65_540] {
                for what in [61, 62] {
                    // With 3 spaces in front, `what` = 62 reaches the end 3 bytes earlier.
                    lines.push((
                        format!("print({before}_u64, {after}_u64, {what}_u64, \"{c}{c}\");"),
                        format!("print(\"\", \"\", \"\", rep(\"x\", {before}) + \"{c}{c}\" + rep(\"y\", {after}));"),
                        None,
                    ));
                }
            }
        }
    }
    for (base, times) in [
        ("ab", 20),
        ("", 5),
        ("€", 12),
        ("0123456789012345678901234567890", 16),
    ] {
        for k in 0..=times {
            let n = lines.len();
            lines.push((
                format!("print({k}_u64, 60_u64, \"{base}\");"),
                format!("let mut d{n} = \"{base}\"; for i in 0..{k} {{ d{n} = d{n} + d{n}; }} print(\"\", \"\", d{n});"),
                None,
            ));
        }
    }
    agree("check_the_end_of_the_buffer", &lines);
}

/// The same letters for a console, whose units go to a file.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_the_end_of_the_buffer_on_a_console() {
    let mut source = String::from("fn main() {\n");
    let mut want = String::new();
    for c in LETTERS {
        for before in 65526..=65537 {
            for after in [0, 8190, 65_540] {
                writeln!(
                    source,
                    "    print({before}_u64, {after}_u64, 62_u64, \"{c}{c}\");"
                )
                .unwrap();
                writeln!(want, "   {}{c}{c}{}", "x".repeat(before), "y".repeat(after)).unwrap();
            }
        }
    }
    let got = compiled(&[program(&format!("{source}}}\n"))], true, 0).remove(0);
    let folder = folder("check_the_end_of_the_buffer_on_a_console");
    let ran = output(&mut Command::new(build(&folder, &got)));
    assert_eq!(ran.status.code(), Some(0));
    let units: Vec<u16> = ran
        .stdout
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let got = String::from_utf16(&units).expect("UTF-16");
    for (k, (got, want)) in got.lines().zip(want.lines()).enumerate() {
        assert!(got == want, "line {k}");
    }
    assert_eq!(got.len(), want.len());
}

/// Two texts that differ at one place, for every place, and where one ends.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_comparing() {
    let mut lines: Vec<Line> = Vec::new();
    for n in [1, 7, 8, 9, 15, 16, 17, 24, 25] {
        let a: String = "mnopqrstuvwxyzabcdefghijkl"[..n].to_owned();
        let mut others = vec![a.clone(), format!("{a}\0"), a[..n - 1].to_owned()];
        for d in 0..n {
            for c in ["A", "~", "\u{80}", "\0"] {
                others.push(format!("{}{c}{}", &a[..d], &a[d + 1..]));
            }
        }
        for b in others {
            for (x, y) in [(&a, &b), (&b, &a)] {
                lines.push((
                    format!("print(41_u64, {}, {});", literal(x), literal(y)),
                    format!(
                        "print(\"\", \"\", {0} == {1}, {0} < {1});",
                        literal(x),
                        literal(y)
                    ),
                    Some(format!("{} {}", x == y, x.as_bytes() < y.as_bytes())),
                ));
            }
        }
    }
    agree("check_comparing", &lines);
}

/// Every pair of offsets, and every single one.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_slices_at_every_byte() {
    let tool = compile_tool(
        "fn main(args: list[str]) {\n    let a = parse_i64(args[1]);\n    if args[2] == \"\" { print(args[0][a]); } \
         else { print(args[0][a..parse_i64(args[2])]); }\n}\n",
    );
    let mut lines: Vec<Line> = Vec::new();
    let mut wrong = Vec::new();
    for s in ["", "a", "äb", "x🦀€", "\u{200b}\""] {
        let n = s.len() as i64;
        let shown = literal(s);
        for a in -1..=n + 1 {
            let byte = format!("print(6_u64, {}_u64, 51_u64, {shown});", a as u64);
            if a >= 0 && a < n {
                lines.push((
                    byte,
                    format!("print(\"\", \"\", \"\", {shown}[{a}]);"),
                    Some(s.as_bytes()[a as usize].to_string()),
                ));
            } else {
                wrong.push((
                    byte,
                    why(&tool, &[s.to_owned(), a.to_string(), String::new()]),
                ));
            }
            for b in -1..=n + 1 {
                let native = format!(
                    "print(6_u64, {}_u64, 6_u64, {}_u64, 50_u64, {shown});",
                    a as u64, b as u64
                );
                let part = (a >= 0 && b >= 0)
                    .then(|| s.get(a as usize..b as usize))
                    .flatten();
                if let Some(part) = part {
                    let spaces = "\"\", ".repeat(5);
                    // The line can't hold a part that the trimmed comparison would change.
                    lines.push((
                        native,
                        format!("print({spaces}{shown}[{a}..{b}]);"),
                        Some(part.to_owned()),
                    ));
                } else {
                    wrong.push((
                        native,
                        why(&tool, &[s.to_owned(), a.to_string(), b.to_string()]),
                    ));
                }
            }
        }
    }
    agree("check_slices_at_every_byte", &lines);
    errors("check_slices_that_are_wrong", &wrong);
}

/// Texts at random, each block filled to its end, also if Windows gives no memory now and then.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_the_allocator_at_random() {
    for failing in [0, 1, 2, 3, 7] {
        let mut source = String::from("fn main() {\n");
        for seed in 1..=8 {
            let steps = if failing == 1 { 0 } else { 3000 };
            writeln!(
                source,
                "    print({}_u64, {steps}_u64, 70_u64, \"\");",
                seed * 7919 + failing
            )
            .unwrap();
        }
        if failing == 1 {
            // Never any memory: the first text that needs some ends the program.
            source = "fn main() {\n    print(1_u64, 60_u64, \"abc\");\n".to_owned();
        }
        let got = compiled(&[program(&format!("{source}}}\n"))], false, failing).remove(0);
        let folder = folder(&format!("check_the_allocator_at_random{failing}"));
        let ran = output(&mut Command::new(build(&folder, &got)));
        if failing == 1 {
            let said = String::from_utf8_lossy(&ran.stderr).into_owned();
            assert!(
                said.starts_with(
                    "runtime error: there isn't enough memory for a `str` of 6 bytes\n"
                ),
                "{said}"
            );
            assert_eq!(ran.status.code(), Some(3));
            continue;
        }
        let want = if failing == 0 { "   0 0\n" } else { "   0 1\n" };
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout),
            want.repeat(8),
            "{failing}: {}",
            show(&ran)
        );
        assert_eq!(ran.status.code(), Some(0), "{}", show(&ran));
    }
}

/// 8,191 bytes of one unit each and then a letter of two units are more units than the block for a console has.
/// So that letter has to go out with the next piece. Behind that block stand the free blocks.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_a_piece_for_a_console_fits_its_block() {
    let mut source = String::from("fn main() {\n    print(71_u64, \"\");\n");
    let mut want = String::from(" \n");
    for before in 8180..8200 {
        writeln!(
            source,
            "    print({before}_u64, 9000_u64, 62_u64, \"🦀🦀\");"
        )
        .unwrap();
        writeln!(source, "    print(72_u64, \"\");").unwrap();
        writeln!(
            want,
            "   {}🦀🦀{}\n true",
            "x".repeat(before),
            "y".repeat(9000)
        )
        .unwrap();
    }
    let got = compiled(&[program(&format!("{source}}}\n"))], true, 0).remove(0);
    let folder = folder("check_a_piece_for_a_console_fits_its_block");
    let ran = output(&mut Command::new(build(&folder, &got)));
    let units: Vec<u16> = ran
        .stdout
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    assert!(String::from_utf16(&units).expect("UTF-16") == want);
    assert_eq!(ran.status.code(), Some(0));
}

/// Windows refuses one block while a text is collected, and has memory again after that. The text is lost, so
/// the program must not go on with the rest of it.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_a_text_that_once_had_no_memory() {
    let source = "fn main() {\n    print(1500000_u64, 0_u64, 61_u64, \"z\");\n}\n";
    let got = compiled(&[program(source)], false, 2).remove(0);
    let folder = folder("check_a_text_that_once_had_no_memory");
    let ran = output(&mut Command::new(build(&folder, &got)));
    let said = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert!(
        said.starts_with("runtime error: there isn't enough memory for a `str`\n"),
        "{} bytes: {said}",
        ran.stdout.len()
    );
    assert_eq!(ran.status.code(), Some(3));
}

/// An exponent that makes up for 20,000 zeros.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_parse_of_long_texts() {
    let zeros = "0".repeat(20_000);
    let mut lines: Vec<Line> = Vec::new();
    for text in [format!("0.{zeros}1e20001"), format!("1{zeros}e-20000")] {
        for (name, bits) in [
            ("f64", 0x3FF0_0000_0000_0000_u64),
            ("f32", 0x3F80_0000),
            ("f8e5m2", 0x3C),
        ] {
            lines.push((
                format!("print({}_u64, \"{text}\");", code(name)),
                format!("print(\"\", to_bits(parse_{name}(\"{text}\")));"),
                Some(bits.to_string()),
            ));
        }
    }
    agree("check_parse_of_long_texts", &lines);
}

/// An error while a text is collected: the unfinished text is lost, and the report isn't.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn check_a_report_in_the_middle_of_a_text() {
    let source = "fn main() {\n    print(73_u64, \"unfinished\");\n}\n";
    let got = compiled(&[program(source)], false, 0).remove(0);
    let folder = folder("check_a_report_in_the_middle_of_a_text");
    let ran = output(&mut Command::new(build(&folder, &got)));
    let said = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert!(
        said.starts_with("runtime error: internal error in the native runtime, at "),
        "{}",
        show(&ran)
    );
    assert!(!show(&ran).contains("unfinished\n"), "{}", show(&ran));
    assert_eq!(ran.status.code(), Some(3));
}
