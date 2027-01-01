//! Check of lane G2: what the lexer and the parser make of many texts, to compare two versions.
//!
//!     g2dump hash <folder> > hashes      one line for each text
//!     g2dump show <folder> <list>        everything about the texts whose numbers are in the file <list>
//!
//! The texts are: every readable text file below <folder>, every ```efe block in its .md files, all
//! sequences of up to four pieces in a hole, holes near the nesting limit, and random f-strings.

use std::fmt::Write as _;
use std::hash::Hasher;
use std::io::Write as _;
use std::path::Path;

use efe_parser::{Diagnostic, Span, parse, parse_region, to_sexpr};

struct Fnv(u64);
impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}
fn hash(s: &str) -> u64 {
    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    h.write(s.as_bytes());
    h.finish()
}

const SMALL: [&str; 24] = [
    "//", "///", "////", "\u{FEFF}", ":", "(", ")", "[", "]", "{", "}", " ", ";", ",", "x", "1", "-",
    "let ", "\u{3b8}", "$", "\\", "\r", "\n", "\"",
];

const POOL: [&str; 64] = [
    "//", "///", "////", "// c", "/// d", "\u{FEFF}", ":", "(", ")", "[", "]", "{", "}", "{{", "}}",
    " ", "  ", "\t", ";", ",", "x", "y", "1", "2.5", "-", "!", "let ", "return ", "else ", "\u{3b8}",
    "\u{e9}", "\u{1F600}", "$", "?", "\\", "\\n", "\\u{41}", "\\u{", "\\\"", "\r", "\n", "\r\n", "\"",
    "f\"", "..", "..=", ".", "=>", "=", "==", "+", "*", "match x { _ => 1 }", "match x { A.B => 1, _ => 2 }",
    "if x { 1 } else { 2 }", "f(x, 2)", "a[1..2]", "P(a: 1)", ":.3f", ":>8", "\u{A0}", "\u{200B}", "|", "x // y",
];

fn files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    all.sort();
    for p in all {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if name == ".git" || name == "target" {
            continue;
        }
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push(p);
        }
    }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

/// Calls `f` with the number, the name and the text of each case.
fn cases(folder: &str, mut f: impl FnMut(usize, &str, &str)) {
    let mut n = 0;
    let mut go = |name: &str, src: &str| {
        f(n, name, src);
        n += 1;
    };
    let mut all = Vec::new();
    files(Path::new(folder), &mut all);
    for p in &all {
        let Ok(text) = std::fs::read_to_string(p) else { continue };
        if text.len() > 400_000 {
            continue;
        }
        let name = p.strip_prefix(folder).unwrap().to_string_lossy().into_owned();
        go(&format!("file:{name}"), &text);
        if name.ends_with(".md") {
            for (i, block) in text.split("```efe\n").skip(1).enumerate() {
                let block = block.split("```").next().unwrap();
                go(&format!("md:{name}:{i}"), block);
            }
        }
    }
    // Every sequence of up to four pieces as the only hole.
    for len in 0..=4u32 {
        for mut code in 0..SMALL.len().pow(len) {
            let mut hole = String::new();
            for _ in 0..len {
                hole.push_str(SMALL[code % SMALL.len()]);
                code /= SMALL.len();
            }
            go("small", &format!("fn f(x: i64) {{ print(f\"{{{hole}}}\"); }}"));
        }
    }
    // Around the nesting limit, with every ending.
    for depth in 250..=259usize {
        for inner in ["", "x", "//x", "///x", "\u{FEFF}x", " \u{FEFF}x", ";", "x // y", "x}{//", "x:.3"] {
            for (open, close) in [("(", ")"), ("[", "]"), ("{", "}"), ("-", "")] {
                let (o, c) = (open.repeat(depth), close.repeat(depth));
                go("deep-out", &format!("fn f() {{ let s = {o}f\"{{{inner}}}\"{c}; }}"));
                go("deep-in", &format!("fn f() {{ let s = f\"{{{o}{inner}{c}}}\"; }}"));
            }
        }
    }
    let mut r = Lcg(0x6733);
    for _ in 0..1_500_000 {
        let mut s = String::new();
        if r.next(20) == 0 {
            s.push('\u{FEFF}');
        }
        s.push_str(["fn f(x: i64) { print(f\"", "let s = f\"", "layer L { fn g(self) { f\"", "const C = f\""][r.next(4)]);
        for _ in 0..1 + r.next(3) {
            if r.next(3) == 0 {
                s.push_str(POOL[r.next(POOL.len())]);
            }
            s.push('{');
            for _ in 0..r.next(6) {
                s.push_str(POOL[r.next(POOL.len())]);
            }
            s.push('}');
        }
        s.push_str(["\"); }", "\";\nfn g() {}", "\" } }", "\""][r.next(4)]);
        go("random", &s);
    }
}

fn shown(src: &str) -> [String; 3] {
    let out = parse(src);
    let lexed = efe_lexer::lex(src);
    [format!("{lexed:?}"), format!("{:?}", out.diagnostics), format!("{:?}", out.file)]
}

/// Takes `by` off each offset of a span in a `Debug` text.
fn shifted(text: &str, by: usize) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("Span { start: ") {
        let (a, b) = rest.split_at(at + 14);
        out.push_str(a);
        let end = b.find(',').unwrap();
        let start: usize = b[..end].parse().unwrap();
        let b = &b[end + 7..];
        let stop = b.find(' ').unwrap();
        let last: usize = b[..stop].parse().unwrap();
        let _ = write!(out, "{}, end: {}", start as i64 - by as i64, last as i64 - by as i64);
        rest = &b[stop..];
    }
    out.push_str(rest);
    out
}

/// A file behind another one has to give the same, only further back.
fn region_differs(src: &str) -> bool {
    let prefix = "fn a() {}\nlet \u{3b8} = 1;\n";
    let all = format!("{prefix}{src}\n\nfn b() {{}}\n");
    let range = Span::new(prefix.len(), prefix.len() + src.len());
    let mut there = parse_region(&all, range).unwrap();
    let mut here = parse(src);
    // These are offsets without a name, which `shifted` doesn't see.
    let public: Vec<usize> = there.file.public_items.iter().map(|at| at - prefix.len()).collect();
    if public != here.file.public_items {
        return true;
    }
    there.file.public_items.clear();
    here.file.public_items.clear();
    shifted(&format!("{:?}", there.file), prefix.len()) != format!("{:?}", here.file)
        || shifted(&format!("{:?}", there.diagnostics), prefix.len()) != format!("{:?}", here.diagnostics)
}

fn run() {
    let args: Vec<String> = std::env::args().collect();
    let out = std::io::stdout();
    let mut out = std::io::BufWriter::new(out.lock());
    if args[1] == "hash" {
        let (mut regions, mut total) = (0, 0);
        cases(&args[2], |n, name, src| {
            let [a, b, c] = shown(src).map(|s| hash(&s));
            let ok = !parse(src).has_errors();
            writeln!(out, "{n}\t{name}\t{}\t{a:x}\t{b:x}\t{c:x}", u8::from(ok)).unwrap();
            total += 1;
            if src.len() < 60_000 && region_differs(src) {
                regions += 1;
                if regions <= 20 {
                    eprintln!("REGION {n} {name} {:?}", src.chars().take(200).collect::<String>());
                }
            }
        });
        eprintln!("{total} texts, {regions} differ as a region");
    } else {
        let want: std::collections::HashSet<usize> =
            std::fs::read_to_string(&args[3]).unwrap().lines().map(|l| l.parse().unwrap()).collect();
        cases(&args[2], |n, name, src| {
            if !want.contains(&n) {
                return;
            }
            let parsed = parse(src);
            writeln!(out, "@@ {n} {name}\nSRC {src:?}").unwrap();
            for d in &parsed.diagnostics {
                let what = if matches!(d, Diagnostic::Lex(_)) { "LEX" } else { "PARSE" };
                let text = src.get(d.span().start..d.span().end).unwrap_or("?");
                let first = efe_parser::render_diagnostic(src, d);
                let first = first.lines().next().unwrap_or("").to_owned();
                writeln!(out, "{what} {}..{} {}:{} {text:?} {first}", d.span().start, d.span().end, d.line(), d.col()).unwrap();
            }
            writeln!(out, "SEXPR {:?}", to_sexpr(&parsed.file)).unwrap();
            writeln!(out, "TREE {:?}", parsed.file).unwrap();
        });
    }
}

fn main() {
    std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
}
