//! The parser of the assembler written in Efe (`compiler/asm/text.efe` and
//! `operand.efe`): from the text of an assembly file to its statements.
//!
//! `asm_files/text/write.efe` writes back what the parser read. The module
//! `reference` is a second reader of the dialect, written from the contract and in
//! another way: it cuts a line into tokens and compares them with patterns. The two
//! have to agree on every text, on each statement and on every column.

mod asm_common;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use asm_common::{compile, on_stack, run, text};
use efe_interp::{Options, run_with_args};
use efe_ir::Module;

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/asm_files/text")
        .join(name)
}

fn writer() -> &'static Module {
    static WRITER: OnceLock<Module> = OnceLock::new();
    WRITER.get_or_init(|| compile(&text(&file("write.efe"))))
}

/// What the parser made of each text: a line per statement, then one that begins
/// with `$` (the end) or `!` (an error).
fn parse<S: AsRef<str>>(sources: &[S]) -> Vec<Vec<String>> {
    let args: Vec<&str> = sources.iter().map(AsRef::as_ref).collect();
    let out = on_stack(|| run(writer(), &args)).expect("main returns nothing");
    let mut all = vec![Vec::new()];
    for line in out.lines() {
        all.last_mut().expect("never empty").push(line.to_owned());
        if line.starts_with(['$', '!']) {
            all.push(Vec::new());
        }
    }
    assert_eq!(all.pop(), Some(Vec::new()), "{out}");
    assert_eq!(all.len(), sources.len(), "{out}");
    all
}

/// A second reader of the dialect. It gives the lines that `write.efe` prints.
mod reference {
    /// A token and the column of its first character.
    #[derive(Debug, Clone, Copy)]
    enum Tok<'a> {
        /// Letters, digits, `_`, `.` and `$`, not beginning with a digit.
        W(usize, &'a str),
        /// A number without its sign, at most `i128::MAX`.
        N(usize, i128),
        /// A string, as it is spelled.
        S(&'a str),
        P(usize, char),
    }
    use Tok::{N, P, S, W};

    const WORDS: [&str; 15] = [
        "mov",
        "add",
        "sub",
        "lea",
        "call",
        "jmp",
        "jne",
        "ret",
        "int3",
        "push",
        "movabs",
        "movaps",
        "vmovaps",
        "rep movsb",
        "rep stosb",
    ];
    const LONG: [&str; 16] = [
        "rax", "rbx", "rcx", "rdx", "rsi", "rdi", "rbp", "rsp", "r8", "r9", "r10", "r11", "r12",
        "r13", "r14", "r15",
    ];
    const SHORT: [&str; 24] = [
        "eax", "ebx", "ecx", "edx", "esi", "edi", "ebp", "esp", "ax", "bx", "cx", "dx", "si", "di",
        "bp", "sp", "al", "bl", "cl", "dl", "sil", "dil", "bpl", "spl",
    ];

    /// The statements of `src`, one string each, and `$ line` or, for a text that isn't
    /// in the dialect, `! line`.
    pub fn read(src: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut number = 1;
        let mut rest = src;
        while !rest.is_empty() {
            let line = rest.split('\n').next().expect("one at least");
            let whole = line.len() < rest.len();
            match tokens(line).and_then(|t| statement(&t)) {
                Some(s) if whole => {
                    if let Some((columns, text)) = s {
                        let col = 1 + line.len() - line.trim_start_matches([' ', '\t']).len();
                        out.push(format!("{number}:{col} [{columns}] {text}"));
                    }
                }
                _ => {
                    out.push(format!("! {number}"));
                    return out;
                }
            }
            rest = &rest[line.len() + 1..];
            number += 1;
        }
        out.push(format!("$ {number}"));
        out
    }

    fn tokens(line: &str) -> Option<Vec<Tok<'_>>> {
        let b = line.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            let from = i;
            let word = |c: &u8| c.is_ascii_alphanumeric() || b"_.$".contains(c);
            match b[i] {
                b' ' | b'\t' => i += 1,
                b'#' => {
                    let fine = b[i..].iter().all(|c| *c == b'\t' || (32..127).contains(c));
                    return fine.then_some(out);
                }
                b'"' => {
                    i += 1;
                    while *b.get(i)? != b'"' {
                        i += if b[i] == b'\\' { 2 } else { 1 };
                    }
                    i += 1;
                    out.push(S(line.get(from..i)?));
                }
                c if word(&c) => {
                    i += b[i..].iter().take_while(|c| word(c)).count();
                    let run = &line[from..i];
                    out.push(if c.is_ascii_digit() {
                        N(from + 1, number(run)?)
                    } else {
                        W(from + 1, run)
                    });
                }
                c if c.is_ascii_graphic() => {
                    i += 1;
                    out.push(P(from + 1, char::from(c)));
                }
                _ => return None,
            }
        }
        Some(out)
    }

    fn number(run: &str) -> Option<i128> {
        let (digits, radix) = match run.strip_prefix("0x") {
            Some(hex) => (hex, 16),
            None if run.len() > 1 && run.starts_with('0') => return None,
            None => (run, 10),
        };
        let fine = !digits.is_empty() && digits.chars().all(|c| c.is_digit(radix));
        fine.then(|| i128::from_str_radix(digits, radix).unwrap_or(i128::MAX))
    }

    fn is_name(w: &str) -> bool {
        (w.starts_with('_') && w != "__imp_")
            || (w.contains('.') && w.starts_with(|c: char| c.is_ascii_alphabetic()))
    }

    /// `.L<n>` in its one spelling.
    fn is_local(w: &str) -> bool {
        w.strip_prefix(".L")
            .and_then(|n| n.parse::<i64>().ok())
            .is_some_and(|n| n >= 0 && w == format!(".L{n}"))
    }

    fn is_register(w: &str) -> bool {
        let vector = w.strip_prefix("xmm").or_else(|| w.strip_prefix("ymm"));
        LONG.contains(&w)
            || SHORT.contains(&w)
            || w.strip_suffix(['d', 'w', 'b'])
                .is_some_and(|r| LONG[8..].contains(&r))
            || vector.is_some_and(|n| (0..16).any(|k| n == k.to_string()))
    }

    /// A number with its sign, and what follows it.
    fn signed<'a, 't>(t: &'t [Tok<'a>]) -> Option<(i128, &'t [Tok<'a>])> {
        match t {
            [N(_, n), rest @ ..] => Some((*n, rest)),
            [P(at, '-'), N(next, n), rest @ ..] if *next == at + 1 => Some((-n, rest)),
            _ => None,
        }
    }

    /// Nothing, `+ n` or `- n`, as it is written back. It has 32 bits with its sign.
    fn addend(t: &[Tok]) -> Option<String> {
        match t {
            [] => Some(String::new()),
            [P(_, sign @ ('+' | '-')), N(_, n)] if *n < (1 << 31) + i128::from(*sign == '-') => {
                Some(if *n == 0 {
                    String::new()
                } else {
                    format!(" {sign} {n}")
                })
            }
            _ => None,
        }
    }

    fn address(t: &[Tok], columns: &mut String) -> Option<String> {
        if let Some((n, [])) = signed(t) {
            return i32::try_from(n).is_ok().then(|| n.to_string());
        }
        let reg = |r: &str| LONG.contains(&r);
        let index = |r: &str| reg(r) && r != "rsp";
        let scale = |s: &i128| [2, 4, 8].contains(s);
        let (start, rest) = match t {
            [W(_, "rip"), P(_, '+'), W(at, name), rest @ ..] if is_name(name) => {
                columns.push_str(&format!("@{at}"));
                (format!("rip + {name}"), rest)
            }
            [W(_, b), P(_, '+'), W(_, i), P(_, '*'), N(_, s), rest @ ..]
                if reg(b) && index(i) && scale(s) =>
            {
                (format!("{b} + {i}*{s}"), rest)
            }
            [W(_, b), P(_, '+'), W(_, i), rest @ ..] if reg(b) && index(i) => {
                (format!("{b} + {i}"), rest)
            }
            [W(_, i), P(_, '*'), N(_, s), rest @ ..] if index(i) && scale(s) => {
                (format!("{i}*{s}"), rest)
            }
            [W(_, b), rest @ ..] if reg(b) => ((*b).to_owned(), rest),
            _ => return None,
        };
        Some(start + &addend(rest)?)
    }

    /// One operand without the commas around it.
    fn operand(t: &[Tok], columns: &mut String) -> Option<String> {
        let (W(at, _) | N(at, _) | P(at, _)) = t.first()? else {
            return None;
        };
        columns.push_str(&at.to_string());
        match t {
            [W(_, w)] if is_register(w) || is_local(w) => Some((*w).to_owned()),
            [W(at, w)] if is_name(w) => {
                columns.push_str(&format!("@{at}"));
                Some((*w).to_owned())
            }
            [P(_, '['), inside @ .., P(_, ']')] => Some(format!("[{}]", address(inside, columns)?)),
            [
                W(_, size @ ("byte" | "word" | "dword" | "qword" | "xmmword" | "ymmword")),
                W(_, "ptr"),
                P(_, '['),
                inside @ ..,
                P(_, ']'),
            ] => Some(format!("{size} ptr [{}]", address(inside, columns)?)),
            _ => match signed(t)? {
                (n, []) if (-(1 << 63)..1 << 64).contains(&n) => Some(n.to_string()),
                _ => None,
            },
        }
    }

    /// The columns and the text of a statement. `Some(None)` is a line without one.
    #[allow(clippy::option_option)]
    fn statement(t: &[Tok]) -> Option<Option<(String, String)>> {
        let mut columns = String::new();
        let out = match t {
            [] => return Some(None),
            [W(_, w), P(_, ':')] if is_name(w) || is_local(w) => format!("{w}:"),
            [W(_, ".intel_syntax"), W(_, "noprefix")] => ".intel_syntax noprefix".to_owned(),
            [W(_, w @ (".text" | ".data" | ".bss"))] => (*w).to_owned(),
            [
                W(_, ".section"),
                W(_, w @ (".rdata" | ".pdata" | ".xdata")),
                P(_, ','),
                S("\"dr\""),
            ] => format!(".section {w},\"dr\""),
            [W(_, ".p2align"), rest @ ..] => match signed(rest)? {
                (n @ 0..=12, []) => format!(".p2align {n}"),
                (n @ 0..=12, [P(_, ','), fill @ ..])
                    if matches!(signed(fill), Some((0xcc, []))) =>
                {
                    format!(".p2align {n}, 0xcc")
                }
                _ => return None,
            },
            [W(_, ".zero"), rest @ ..] => match signed(rest)? {
                (n, []) if (0..=1 << 30).contains(&n) => format!(".zero {n}"),
                _ => return None,
            },
            [W(_, ".ascii"), S(s)] => format!(".ascii {}", string(s)?),
            [W(_, w @ (".quad" | ".rva")), W(at, name), rest @ ..] if is_name(name) => {
                columns = format!("@{at}");
                format!("{w} {name}{}", addend(rest)?)
            }
            [
                W(_, w @ (".byte" | ".short" | ".long" | ".quad")),
                rest @ ..,
            ] => {
                let bits = match *w {
                    ".byte" => 8,
                    ".short" => 16,
                    ".long" => 32,
                    _ => 64,
                };
                let mut out = Vec::new();
                for part in rest.split(|t| matches!(t, P(_, ','))) {
                    match signed(part)? {
                        (n, []) if (-(1 << (bits - 1))..1 << bits).contains(&n) => {
                            // A `.quad` keeps the bits of a number and not its sign.
                            let wraps = bits == 64 && n >= 1 << 63;
                            out.push((if wraps { n - (1 << 64) } else { n }).to_string());
                        }
                        _ => return None,
                    }
                }
                format!("{w} {}", out.join(", "))
            }
            [W(_, "rep"), W(_, second), rest @ ..] => {
                instruction(&format!("rep {second}"), rest, &mut columns)?
            }
            [W(_, word), rest @ ..] => instruction(word, rest, &mut columns)?,
            _ => return None,
        };
        Some(Some((columns, out)))
    }

    fn instruction(word: &str, t: &[Tok], columns: &mut String) -> Option<String> {
        if !WORDS.contains(&word) {
            return None;
        }
        let mut out = word.to_owned();
        if !t.is_empty() {
            for (i, part) in t.split(|t| matches!(t, P(_, ','))).enumerate() {
                if i > 0 {
                    columns.push(' ');
                }
                out.push_str(if i > 0 { ", " } else { " " });
                out.push_str(&operand(part, columns)?);
            }
        }
        Some(out)
    }

    /// The string `s` with each byte in its one spelling.
    fn string(s: &str) -> Option<String> {
        let mut out = String::from("\"");
        let mut rest = &s.as_bytes()[1..s.len() - 1];
        while let [first, tail @ ..] = rest {
            let (byte, len) = match (first, tail) {
                (b'\\', [c @ (b'"' | b'\\'), ..]) => (*c, 2),
                (b'\\', [b'n', ..]) => (b'\n', 2),
                (b'\\', [b't', ..]) => (b'\t', 2),
                (b'\\', [b'r', ..]) => (b'\r', 2),
                (b'\\', _) => {
                    let digits = std::str::from_utf8(rest.get(1..4)?).ok()?;
                    let octal = digits.bytes().all(|c| (b'0'..=b'7').contains(&c));
                    (octal.then(|| u8::from_str_radix(digits, 8).ok())??, 4)
                }
                (32..127, _) => (*first, 1),
                _ => return None,
            };
            out.push_str(&match byte {
                b'"' => "\\\"".to_owned(),
                b'\\' => "\\\\".to_owned(),
                b'\n' => "\\n".to_owned(),
                b'\t' => "\\t".to_owned(),
                b'\r' => "\\r".to_owned(),
                32..127 => char::from(byte).to_string(),
                _ => format!("\\{byte:03o}"),
            });
            rest = &rest[len..];
        }
        Some(out + "\"")
    }
}

/// Fails unless the parser and the reference agree on `src`: the same statements at
/// the same places, or an error in the same line and inside it.
fn agrees(src: &str, got: &[String]) {
    let want = reference::read(src);
    let last = got.last().expect("an end");
    let Some(error) = last.strip_prefix("! ") else {
        assert_eq!(got, want, "for {src:?}");
        return;
    };
    let mut parts = error.splitn(3, ':');
    let line = parts.next().expect("a line");
    let col: usize = parts.next().and_then(|c| c.parse().ok()).expect("a column");
    let refused = want.last().expect("an end");
    assert_eq!(
        refused,
        &format!("! {line}"),
        "for {src:?}, which gave {last}"
    );
    assert_eq!(got[..got.len() - 1], want[..want.len() - 1], "for {src:?}");
    let index = line.parse::<usize>().expect("a line") - 1;
    let text = src.split('\n').nth(index).expect("the line exists");
    // Everything before an error is ASCII, and the error may be the line's end.
    let before = text.get(..col - 1);
    assert!(before.is_some_and(str::is_ascii), "{last} for {src:?}");
    assert!(
        parts.next().is_some_and(|why| why.contains("expected ")),
        "{last}"
    );
}

/// The file that statements at these places and with these texts were read from.
fn file_of(statements: &[String]) -> String {
    let mut out = String::new();
    let mut line = 1;
    for s in statements {
        if let Some(end) = s.strip_prefix("$ ") {
            out.push_str(&"\n".repeat(end.parse::<usize>().expect("a line") - line));
            return out;
        }
        let (place, rest) = s.split_once(' ').expect("a place");
        let (number, col) = place.split_once(':').expect("a line and a column");
        let number: usize = number.parse().expect("a line");
        out.push_str(&"\n".repeat(number - line));
        line = number;
        out.push_str(&" ".repeat(col.parse::<usize>().expect("a column") - 1));
        out.push_str(rest.split_once("] ").expect("columns and a text").1);
    }
    panic!("no end: {statements:#?}");
}

/// Without comments, a file in the writer's own spelling comes back byte for byte.
#[test]
fn files_are_written_back() {
    for name in ["hello.s", "forms.s"] {
        let src = text(&file(name));
        let got = parse(&[&src]).remove(0);
        agrees(&src, &got);
        let mut bare = String::new();
        for line in src.lines() {
            bare.push_str(if line.starts_with('#') { "" } else { line });
            bare.push('\n');
        }
        assert_eq!(file_of(&got), bare, "{name}");
    }
}

/// Other spellings of the same: blanks, comments, numbers, escapes. Each is read as
/// the text beside it.
#[test]
fn spellings_are_read() {
    let cases = [
        // Blanks and comments.
        ("\t mov\trax ,\t rbx \t# c", "1:3 [7 14] mov rax, rbx"),
        ("mov rax,rbx#c", "1:1 [5 9] mov rax, rbx"),
        ("ret#x", "1:1 [] ret"),
        ("a.b\t: # \"it's", "1:1 [] a.b:"),
        (".L3 :", "1:1 [] .L3:"),
        (
            "mov rax,qword  ptr[rbp-8]",
            "1:1 [5 9] mov rax, qword ptr [rbp - 8]",
        ),
        (
            "mov rax, qword ptr [ rax  +rcx * 8+ 0x10 ]",
            "1:1 [5 10] mov rax, qword ptr [rax + rcx*8 + 16]",
        ),
        (
            "lea rax, [ rip+a.b-  8 ]",
            "1:1 [5 10@16] lea rax, [rip + a.b - 8]",
        ),
        ("rep \t movsb", "1:1 [] rep movsb"),
        (
            ".section\t.rdata , \"dr\" # c",
            "1:1 [] .section .rdata,\"dr\"",
        ),
        (".intel_syntax   noprefix#", "1:1 [] .intel_syntax noprefix"),
        ("\n\n# c\n   # \t~\n  ret", "5:3 [] ret"),
        // Numbers count by their value.
        ("mov eax, -0", "1:1 [5 10] mov eax, 0"),
        ("mov eax, -0x0010", "1:1 [5 10] mov eax, -16"),
        ("mov eax, 0xaBcDeF", "1:1 [5 10] mov eax, 11259375"),
        (".p2align 0x4 , 0xCC", "1:1 [] .p2align 4, 0xcc"),
        (".p2align -0, 204", "1:1 [] .p2align 0, 0xcc"),
        ("lea rax, [rbx*0x8]", "1:1 [5 10] lea rax, [rbx*8]"),
        ("lea rax, [rbx + 0]", "1:1 [5 10] lea rax, [rbx]"),
        ("lea rax, [rbx - 0]", "1:1 [5 10] lea rax, [rbx]"),
        ("lea rax, [0]", "1:1 [5 10] lea rax, [0]"),
        ("lea rax, [ -0x10 ]", "1:1 [5 10] lea rax, [-16]"),
        (".byte 0x7f,-0x80 , 1", "1:1 [] .byte 127, -128, 1"),
        (".byte 0xA, 0xF, 0xa, 0xf", "1:1 [] .byte 10, 15, 10, 15"),
        ("lea rax, [rcx *8]", "1:1 [5 10] lea rax, [rcx*8]"),
        (".quad a.b+0", "1:1 [@7] .quad a.b"),
        // Names.
        (
            "lea rax, [rip + rax.0]",
            "1:1 [5 10@17] lea rax, [rip + rax.0]",
        ),
        ("call __imp_x", "1:1 [6@6] call __imp_x"),
        (".rva __imp", "1:1 [@6] .rva __imp"),
        ("_:", "1:1 [] _:"),
        ("mov.x:", "1:1 [] mov.x:"),
        ("A.$:", "1:1 [] A.$:"),
        // `#` in a string is a byte of it.
        (".ascii \"a#b\"#\"", "1:1 [] .ascii \"a#b\""),
        (".ascii\"\\101\\012\\0419\"", "1:1 [] .ascii \"A\\n!9\""),
        // Not the parser's to refuse: `inst.efe` says whose it is.
        (
            "ret rax, 1, [rax], a.b, .L1",
            "1:1 [5 10 13 20@20 25] ret rax, 1, [rax], a.b, .L1",
        ),
        (".bss\n.L1:\nret\n.byte 1", "4:1 [] .byte 1"),
        (".p2align 3\n.p2align 3, 0xcc", "2:1 [] .p2align 3, 0xcc"),
    ];
    let sources: Vec<String> = cases.iter().map(|(src, _)| format!("{src}\n")).collect();
    for ((src, want), got) in sources.iter().zip(cases.map(|c| c.1)).zip(parse(&sources)) {
        agrees(src, &got);
        assert_eq!(
            got.iter().rev().nth(1).map(String::as_str),
            Some(want),
            "{src:?}: {got:?}"
        );
    }
}

/// The parser's number for each register, in the order of the processor's numbers.
#[test]
fn registers_have_their_numbers() {
    let src = text(&file("forms.s"));
    let start = src.find("# Every register.").expect("the part is there");
    let end = src.find("# Every size.").expect("the part is there");
    let mut found: Vec<&str> = Vec::new();
    for line in src[start..end].lines().skip(1).filter(|l| !l.is_empty()) {
        found.extend(
            line.trim_start()
                .split_once(' ')
                .expect("operands")
                .1
                .split(", "),
        );
    }
    // `write.efe` finds a register's name by its number, so what comes back in place
    // shows the number, if its tables are in the processor's order. This is that order.
    let writer = text(&file("write.efe"));
    let tables: Vec<Vec<&str>> = ["let R64 = [", "let R32 = [", "let R16 = [", "let R8 = ["]
        .iter()
        .map(|start| {
            let at = writer.find(start).expect("a table") + start.len();
            let line = writer[at..].split(']').next().expect("its end");
            line.split(", ").map(|w| w.trim_matches('"')).collect()
        })
        .collect();
    let order = ["ax", "cx", "dx", "bx", "sp", "bp", "si", "di"];
    for n in 0..16 {
        let low = match n {
            0..4 => format!("{}l", &order[n][..1]),
            4..8 => format!("{}l", order[n]),
            _ => format!("r{n}b"),
        };
        let row = if n < 8 {
            [
                format!("r{}", order[n]),
                format!("e{}", order[n]),
                order[n].to_owned(),
                low,
            ]
        } else {
            [format!("r{n}"), format!("r{n}d"), format!("r{n}w"), low]
        };
        for (table, want) in tables.iter().zip(&row) {
            assert_eq!(table[n], want);
        }
        for (k, want) in row.iter().enumerate() {
            assert_eq!(found[k * 16 + n], want);
        }
        assert_eq!(found[64 + n], format!("xmm{n}"));
        assert_eq!(found[80 + n], format!("ymm{n}"));
    }
    assert_eq!(found.len(), 96);
}

/// The cases of `errors.txt`: the text and `line:column: message`.
fn errors() -> Vec<(String, String)> {
    let table = text(&file("errors.txt"));
    let lines: Vec<&str> = table
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .collect();
    let mut out = Vec::new();
    for pair in lines.chunks(2) {
        let [spelled, error] = pair else {
            panic!("no error under {pair:?}");
        };
        let mut src = (*spelled).to_owned();
        for (name, c) in [
            ("<LF>", "\n"),
            ("<CR>", "\r"),
            ("<TAB>", "\t"),
            ("<FF>", "\u{c}"),
            ("<NUL>", "\0"),
            ("<DEL>", "\u{7f}"),
            ("<BOM>", "\u{feff}"),
        ] {
            src = src.replace(name, c);
        }
        let src = match src.strip_suffix("<EOF>") {
            Some(open) => open.to_owned(),
            None => src + "\n",
        };
        let error = error.strip_prefix("    ").expect("an error is indented");
        assert!(
            !error.starts_with(' ') && !spelled.starts_with(' '),
            "{pair:?}"
        );
        out.push((src, error.to_owned()));
    }
    out
}

/// Every kind of bad input that a line shows by itself.
#[test]
fn errors_have_their_place_and_message() {
    let cases = errors();
    assert!(cases.len() >= 280, "{}", cases.len());
    let sources: Vec<&String> = cases.iter().map(|(src, _)| src).collect();
    let mut wrong = Vec::new();
    for ((src, want), got) in cases.iter().zip(parse(&sources)) {
        let last = got.last().expect("an end");
        if *last != format!("! {want}") {
            wrong.push(format!("{src:?}\n  gives {last}\n  not   ! {want}"));
        }
        agrees(src, &got);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Three rules that the owner added to the contract (decision 339). LLVM accepts such a
/// label and such an offset, so a comparison with it can't notice that a rule is gone.
/// Every refused text stands beside the nearest one that is fine.
#[test]
fn the_rules_of_decision_339() {
    let label = "expected a local label, `.L` and a number from 0 to 9223372036854775807 \
                 without a leading zero, but found";
    let sign = "expected a number without a sign, but found `-`";
    let end = "but found the end of the file";
    let cases = [
        // The number of a local label is decimal, without a leading zero.
        (".L3:\n", String::new()),
        (".L0:\njmp .L0\n", String::new()),
        (".L03:\n", format!("1:1: {label} `.L03`")),
        (".L00:\n", format!("1:1: {label} `.L00`")),
        ("jmp .L03\n", format!("1:5: {label} `.L03`")),
        ("jmp .L0x3\n", format!("1:5: {label} `.L0x3`")),
        // The number of an offset has no sign of its own.
        (".quad a.b - 8\n", String::new()),
        (".quad a.b + -8\n", format!("1:13: {sign}")),
        (".quad a.b - -8\n", format!("1:13: {sign}")),
        (".rva a.b + -8\n", format!("1:12: {sign}")),
        ("lea rax, [rip + a.b - 8]\n", String::new()),
        ("lea rax, [rip + a.b + -8]\n", format!("1:23: {sign}")),
        // The last line ends in LF too.
        ("ret\n", String::new()),
        (
            "ret",
            format!("1:4: expected an operand or the end of the line, {end}"),
        ),
        (
            "ret\n# c",
            format!("2:4: expected the end of the line, {end}"),
        ),
        (
            "ret\n ",
            format!("2:2: expected the end of the line, {end}"),
        ),
    ];
    let sources: Vec<String> = cases.iter().map(|(src, _)| (*src).to_owned()).collect();
    let sources: Vec<&String> = sources.iter().collect();
    for ((src, want), got) in cases.iter().zip(parse(&sources)) {
        let last = got.last().expect("an end");
        let error = last.strip_prefix("! ").unwrap_or("");
        assert_eq!(error, want, "for {src:?}");
        agrees(src, &got);
    }
}

/// The largest and smallest numbers, spelled in decimal and in hexadecimal, and the
/// next ones, which are errors.
#[test]
fn numbers_end_where_they_should() {
    // What stands before the number, the smallest and the largest one, what stands
    // behind it, and the column of the number.
    let places: [(&str, i128, i128, &str); 14] = [
        ("mov rax, ", -(1 << 63), (1 << 64) - 1, ""),
        (".byte ", -128, 255, ""),
        (".short ", -32768, 65535, ""),
        (".long ", -(1 << 31), (1 << 32) - 1, ""),
        (".quad ", -(1 << 63), (1 << 64) - 1, ""),
        (".byte 1, ", -128, 255, ", 1"),
        (".zero ", 0, 1 << 30, ""),
        (".p2align ", 0, 12, ""),
        ("lea rax, [", -(1 << 31), (1 << 31) - 1, "]"),
        ("lea rax, [rbx + rcx*2 + ", 0, (1 << 31) - 1, "]"),
        ("lea rax, [rbx - ", 0, 1 << 31, "]"),
        ("lea rax, [rip + a.b - ", 0, 1 << 31, "]"),
        (".quad a.b + ", 0, (1 << 31) - 1, ""),
        (".rva a.b - ", 0, 1 << 31, ""),
    ];
    let decimal = |n: i128| n.to_string();
    let hexadecimal = |n: i128| {
        let sign = if n < 0 { "-" } else { "" };
        format!("{sign}0x000{:X}", n.unsigned_abs())
    };
    let mut sources = Vec::new();
    let mut fine = Vec::new();
    for (before, lo, hi, after) in places {
        for spell in [&decimal as &dyn Fn(i128) -> String, &hexadecimal] {
            // Around 2^63 and 2^64 too, where a number changes its shape.
            for n in [lo - 1, lo, lo + 1, 0, hi - 1, hi, hi + 1]
                .into_iter()
                .chain([63, 64, 100].map(|b| (1_i128 << b) - 1))
                .chain([63, 64, 100].map(|b| 1_i128 << b))
                .chain([63, 64, 100].map(|b| -(1_i128 << b) - 1))
            {
                sources.push(format!("{before}{}{after}\n", spell(n)));
                fine.push((lo..=hi).contains(&n));
            }
        }
    }
    for ((src, fine), got) in sources.iter().zip(fine).zip(parse(&sources)) {
        assert_eq!(
            got.last().expect("an end").starts_with('$'),
            fine,
            "{src:?}: {got:?}"
        );
        agrees(src, &got);
    }
}

/// Random numbers from a seed: xorshift64*.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let high = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32;
        usize::try_from(high).expect("32 bits") % n
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

/// One to three good lines, changed in one place or in two.
fn mutant(r: &mut Random, good: &[&str]) -> String {
    const CHARS: &str = "\t\n\r\0\u{7f}\u{feff} é😀#\"\\,:;.$_+-*[]()0189abcdefglnrstx@LRX";
    const PIECES: [&str; 40] = [
        "0x",
        "0X",
        "-",
        " - ",
        " + ",
        "*2",
        "*1",
        "*3",
        ", ",
        ",",
        ":",
        "[",
        "]",
        " ptr ",
        "qword ",
        "qword ptr [",
        "rip + ",
        "rax",
        "rsp",
        "eax",
        "xmm1",
        ".L",
        ".L1",
        ".L01",
        "a.b",
        "_x",
        "foo",
        "rep ",
        "010",
        "2147483648",
        "9223372036854775808",
        "18446744073709551615",
        "18446744073709551616",
        "0xcc",
        "\\",
        "\\303",
        "\\400",
        "\"",
        "\n",
        ".quad ",
    ];
    let mut lines = String::new();
    for _ in 0..=r.below(3) {
        lines.push_str(r.pick(good));
        lines.push('\n');
    }
    let mut out: Vec<char> = lines.chars().collect();
    let chars: Vec<char> = CHARS.chars().collect();
    for _ in 0..=r.below(3) / 2 {
        let at = r.below(out.len().max(1));
        let end = (at + 1 + r.below(6)).min(out.len());
        if out.is_empty() {
            break;
        }
        match r.below(8) {
            0 => out[at] = r.pick(&chars),
            1 => drop(out.remove(at)),
            2 => out.insert(at, out[at]),
            3 => out.insert(at, r.pick(&chars)),
            4 => drop(out.drain(at..end)),
            5 => drop(out.splice(at..at, r.pick(&PIECES).chars())),
            6 => {
                // The rest of the line goes, or, now and then, the rest of the file.
                let line = out[at..].iter().position(|c| *c == '\n');
                let stop = line.filter(|_| r.below(4) > 0);
                out.drain(at..stop.map_or(out.len(), |n| at + n));
            }
            _ => {
                let part = out[at..end].to_vec();
                let to = r.below(out.len());
                out.splice(to..to, part);
            }
        }
    }
    out.into_iter().collect()
}

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |v| v.parse().expect("a number"))
}

/// Changed text never stops the interpreter. What the parser accepts is what the
/// reference accepts, with the same meaning, and both refuse the same line.
/// `EFE_ASMTEXT_MUTANTS` and `EFE_ASMTEXT_SEED` give other texts.
#[test]
fn changed_text_is_read_or_refused() {
    let count = setting("EFE_ASMTEXT_MUTANTS", 6000);
    let seed = setting("EFE_ASMTEXT_SEED", 20_261_224);
    let forms = text(&file("forms.s"));
    let errors = errors();
    // The refused texts too: a change may mend one, or break it in another way.
    let mut good: Vec<&str> = forms.lines().filter(|l| !l.is_empty()).collect();
    let fine = good.len();
    good.extend(errors.iter().map(|(src, _)| src.trim_end_matches('\n')));
    let accepted: usize = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|k| {
                let good = &good;
                scope.spawn(move || {
                    let mut r = Random((seed + k).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
                    let mut accepted = 0;
                    for _ in 0..count.div_ceil(4 * 50) {
                        // Good lines come three times as often as refused ones.
                        let sources: Vec<String> = (0..50)
                            .map(|_| {
                                let only = if r.below(4) > 0 { fine } else { good.len() };
                                mutant(&mut r, &good[..only])
                            })
                            .collect();
                        for (src, got) in sources.iter().zip(parse(&sources)) {
                            agrees(src, &got);
                            accepted += usize::from(!got[got.len() - 1].starts_with('!'));
                        }
                    }
                    accepted
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .sum()
    });
    let count = usize::try_from(count).expect("it fits");
    println!("{accepted} of {count} changed texts were accepted");
    assert!(
        accepted > count / 20 && accepted < count / 2,
        "{accepted} of {count}"
    );
}

/// Building a statement, going to the next one and staying in a long line change
/// their lists in place: four times the text makes no more copies.
#[test]
fn nothing_is_copied_twice() {
    let copies = |src: &str| {
        let args = ["quiet".to_owned(), src.to_owned()];
        on_stack(|| {
            let mut out = Vec::new();
            let end = run_with_args(writer(), &args, &mut out, &Options::default());
            let out = String::from_utf8(out).expect("UTF-8");
            assert!(
                out.lines().last().is_some_and(|l| l.starts_with('$')),
                "{out}"
            );
            end.expect("it runs").stats.copies
        })
    };
    let forms = text(&file("forms.s"));
    let shapes: [(&str, &str, &str); 9] = [
        ("", &forms, ""),
        ("", "\n", ""),
        ("", " # a comment\n", ""),
        ("# ", "long ", "\n"),
        (".byte 1", ", -128", "\n"),
        (".ascii \"", "abc\\n\\303", "\"\n"),
        ("ret rax", ", qword ptr [rax + rbx*2 + 8]", "\n"),
        ("a.", "b", ":\n"),
        ("mov rax, 0x", "0", "1\n"),
    ];
    for (before, unit, after) in shapes {
        let of = |n: usize| copies(&format!("{before}{}{after}", unit.repeat(n)));
        assert_eq!(of(20), of(5), "{unit:?}");
    }
}
