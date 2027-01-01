//! Makes a random program smaller that shows a fault, so that a person can read it.
//!
//! It knows nothing of the fault. It takes something away, and asks whether the rest still shows
//! it. What doesn't pass the checker any more is never asked about, since the checker is fast and
//! the question is not. It stops when nothing can go, or when its time is over.
//!
//! It works on lines, because the generator writes one statement on each, and a block from a line
//! that ends with `{` to one that starts with `}`. Inside of a line it puts a part of an expression
//! in place of the whole.

use std::collections::HashSet;
use std::ops::Range;
use std::time::{Duration, Instant};

use efe_check::ty::{Dt, Ty as Type, is_float};
use efe_ir::{Builtin, Function as Lowered, OpKind, ValueId};
use efe_resolve::Sources;

use super::super::Program;
use super::look;

/// Both files of a program, as lines.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Files([Vec<String>; 2]);

impl Files {
    /// The same with other lines in place of these.
    fn with(&self, file: usize, lines: Range<usize>, by: &[String]) -> Files {
        let mut out = self.clone();
        out.0[file].splice(lines, by.iter().cloned());
        out
    }
}

/// Of a few programs the number of one that still shows the fault, if there is one.
pub type Shows<'a> = &'a dyn Fn(&[Program]) -> Option<usize>;

/// How much IR is asked about at once, and the most programs. A question costs the backend about 3 seconds,
/// and one more for each 80,000 bytes of IR. So a few small programs cost little more than one.
const TEXT: usize = 150_000;
const FEW: usize = 8;

/// The functions of `part.efe` that keep the bits of a NaN out of a program. They stay whole, or the
/// small program could differ for another reason than the large one.
const WHOLE: [&str; 4] = ["fn bits32(", "fn bits64(", "fn within32(", "fn within64("];

/// The smallest program it finds in this time, if the given one shows the fault.
pub fn shrink(main: &str, part: &str, time: Duration, shows: Shows) -> Option<Program> {
    let start = Instant::now();
    // A fault can need the line break inside of an expression, or what another case leaves behind, so the
    // program as it is comes last.
    let whole = [true, false].map(|join| Files([main, part].map(|text| tidy(text, join))));
    let begin = [one_case(&whole[0]), whole[0].clone(), whole[1].clone()];
    let (files, best) = begin.into_iter().find_map(|files| {
        let best = checked(&files)?;
        shows(std::slice::from_ref(&best))?;
        Some((files, best))
    })?;
    let mut work = Work {
        shows,
        end: start + time,
        files,
        best,
        asked: HashSet::new(),
    };
    loop {
        let before = work.files.clone();
        for file in [0, 1] {
            work.chunks(file);
        }
        for file in [0, 1] {
            work.lines(file);
        }
        for file in [0, 1] {
            work.parts(file);
        }
        if work.files == before || work.late() {
            return Some(work.best);
        }
    }
}

/// The number that `which` gives, as in `3_i64`.
fn number(files: &Files) -> Option<String> {
    let mut lines = files.0[0].iter();
    let rest = lines.find_map(|l| l.strip_prefix("fn which() -> i64 { "))?;
    Some(format!("{}_i64", word(rest)))
}

/// Without the other cases in `main`, and what only they use. Each is an `if` on the number that `which`
/// gives, and there are about 60. Taking them away in steps would need most of the time.
fn one_case(files: &Files) -> Files {
    let Some(number) = number(files) else {
        return files.clone();
    };
    let (ours, mut out) = (format!("if c == {number} {{"), files.clone());
    for unit in (0..files.0[0].len()).rev() {
        let line = files.0[0][unit].trim_start();
        if line.starts_with("if c == ") && line != ours {
            if let Some(unit) = self::unit(&files.0[0], unit) {
                out.0[0].drain(unit);
            }
        }
    }
    unused(out)
}

/// The lines without comments, blanks at the end, and empty ones. With `join` a statement that goes on
/// in the next line becomes one line, because the rest of this file takes whole lines away.
fn tidy(text: &str, join: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let code = line.find(" // ").map_or(line, |at| &line[..at]).trim_end();
        if code.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(before) if join && !before.ends_with(['{', '}', ';', ',']) => {
                before.push(' ');
                before.push_str(code.trim_start());
            }
            _ => out.push(code.to_owned()),
        }
    }
    out
}

/// The program, if the checker takes it and nothing but `bits32` and `bits64` takes the bits of a float.
fn checked(files: &Files) -> Option<Program> {
    let [main, part] = [0, 1].map(|n| files.0[n].join("\n") + "\n");
    let mut sources = Sources::default();
    sources.push(Some("part".to_owned()), "part.efe".to_owned(), &part);
    sources.push(None, "main.efe".to_owned(), &main);
    let parsed = sources.parse();
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let resolved = efe_resolve::resolve_sources(sources.text(), &parsed.file, &sources, None);
    if resolved.has_errors() {
        return None;
    }
    let checked = efe_check::check_sources(sources.text(), &parsed.file, &resolved, &sources);
    if checked.has_errors() {
        return None;
    }
    let module = efe_ir::lower_sources(&sources, &parsed.file, &resolved, &checked)?;
    if module.functions.iter().any(shows_nan) {
        return None;
    }
    Some(Program {
        path: "main.efe".to_owned(),
        ir: efe_ir::print_sources(&module, &sources),
        files: vec![(String::new(), main), ("part".to_owned(), part)],
        frames: String::new(),
    })
}

/// Whether a function has the bits of a float that may be a NaN. The processor may give another one
/// than the interpreter has, which is no fault.
fn shows_nan(f: &Lowered) -> bool {
    let mut found = false;
    look(&f.body, &mut |op| {
        if let OpKind::Builtin { func, args, .. } = &op.kind {
            let float = |v: &ValueId| match &f.values[v.0 as usize] {
                Type::Tensor(t) => matches!(t.dtype, Dt::Known(e) if is_float(e)),
                _ => false,
            };
            found |= *func == Builtin::ToBits && args.iter().any(float);
        }
    });
    found && !f.name.ends_with("bits32") && !f.name.ends_with("bits64")
}

/// The files without the functions and globals that `main` can't get to. Some call each other in a circle,
/// so it isn't enough to look for names that stand nowhere else. A global whose own initializer has the
/// error of this case stays too: it runs before `main`, which doesn't name it.
fn unused(mut files: Files) -> Files {
    let case = number(&files).map(|n| format!("which() == {n} "));
    // Each function and global: its file, its lines, and whether something that stays names it.
    let mut all: Vec<(usize, Range<usize>, String, bool)> = Vec::new();
    for file in [0, 1] {
        for unit in top(&files.0[file]) {
            let first = files.0[file][unit.start].as_str();
            let first = first.strip_prefix("pub ").unwrap_or(first);
            let name = first.strip_prefix("fn ").or(first.strip_prefix("let "));
            if let Some(name) = name.map(word) {
                let fails = case.as_ref().is_some_and(|c| first.contains(c));
                all.push((file, unit, name.to_owned(), name == "main" || fails));
            }
        }
    }
    let mut todo: Vec<usize> = (0..all.len()).filter(|&n| all[n].3).collect();
    if todo.is_empty() {
        return files;
    }
    while let Some(n) = todo.pop() {
        let lines = files.0[all[n].0][all[n].1.clone()].iter();
        let words: HashSet<&str> = lines
            .flat_map(|l| l.split(|c: char| !(c.is_alphanumeric() || c == '_')))
            .collect();
        for (k, other) in all.iter_mut().enumerate() {
            if !other.3 && words.contains(other.2.as_str()) {
                other.3 = true;
                todo.push(k);
            }
        }
    }
    for (file, unit, _, _) in all.into_iter().rev().filter(|u| !u.3) {
        files.0[file].drain(unit);
    }
    files
}

struct Work<'a> {
    shows: Shows<'a>,
    end: Instant,
    files: Files,
    best: Program,
    /// The IR of every program that didn't show the fault. Two ways often lead to the same one.
    asked: HashSet<String>,
}

impl Work<'_> {
    fn late(&self) -> bool {
        Instant::now() >= self.end
    }

    /// Takes the first of these that still shows the fault, and gives the number that stands beside it.
    fn take(&mut self, mut all: impl Iterator<Item = (usize, Files)>) -> Option<usize> {
        let mut few: Vec<(usize, Files, Program)> = Vec::new();
        loop {
            let next = all.next();
            let last = next.is_none();
            if let Some((n, files)) = next {
                if files != self.files {
                    let program = checked(&files).filter(|p| !self.asked.contains(&p.ir));
                    few.extend(program.map(|p| (n, files, p)));
                }
            }
            if self.late() {
                return None;
            }
            let text: usize = few.iter().map(|f| f.2.ir.len()).sum();
            if few.len() == FEW || text > TEXT || last && !few.is_empty() {
                let programs: Vec<Program> = few.iter().map(|f| f.2.clone()).collect();
                if let Some(k) = (self.shows)(&programs) {
                    let (n, files, program) = few.swap_remove(k);
                    (self.files, self.best) = (files, program);
                    return Some(n);
                }
                self.asked.extend(few.drain(..).map(|f| f.2.ir));
            }
            if last {
                return None;
            }
        }
    }

    /// Takes many statements away at once: half of those in a block, then a quarter, and so on. The
    /// last block is first, and what nothing names any more goes with them. A large program gets small here.
    fn chunks(&mut self, file: usize) {
        let mut block = 0;
        loop {
            let Some(inner) = blocks(&self.files.0[file]).get(block).cloned() else {
                let files = unused(self.files.clone());
                self.take([(0, files)].into_iter());
                return;
            };
            let mut size = inner.len() / 2;
            while size > 1 && !self.late() {
                let files = self.files.clone();
                let blocks = blocks(&files.0[file]);
                let Some(inner) = blocks.get(block) else {
                    return;
                };
                let units = top(&files.0[file][inner.clone()]);
                size = size.min(units.len());
                let chunks = units.rchunks(size.max(1)).map(|few| {
                    let (first, last) = (few[0].start, few[few.len() - 1].end);
                    let lines = inner.start + first..inner.start + last;
                    (0, unused(files.with(file, lines, &[])))
                });
                if self.take(chunks).is_none() {
                    size /= 2;
                }
            }
            block += 1;
        }
    }

    /// Takes statements, functions and globals away, the last first: what comes early may be named
    /// later. Of a block it also tries to keep only what is inside.
    fn lines(&mut self, file: usize) {
        // What stands before `at` was not tried yet, and a change behind it doesn't move it.
        let mut at = self.files.0[file].len();
        while at > 0 && !self.late() {
            let files = self.files.clone();
            let lines = &files.0[file];
            let all = (0..at).rev().flat_map(|start| {
                let unit = unit(lines, start);
                let left = unit.map(|unit| (kept(&lines[unit.clone()]), unit));
                let (left, unit) = left.unwrap_or_default();
                let files = &files;
                left.into_iter()
                    .map(move |by| (start, files.with(file, unit.clone(), &by)))
            });
            match self.take(all) {
                // The same line once more: another one may stand there now.
                Some(start) => at = (start + 1).min(self.files.0[file].len()),
                None => return,
            }
        }
    }

    /// Makes each line shorter, as often as it goes.
    fn parts(&mut self, file: usize) {
        for n in (0..self.files.0[file].len()).rev() {
            while !self.late() {
                let files = self.files.clone();
                let line = &files.0[file][n];
                let code = line.trim_start().trim_start_matches("pub ");
                if code.starts_with("fn ")
                    && (WHOLE.iter().any(|w| code.starts_with(w)) || code.ends_with('{'))
                {
                    break;
                }
                let all = shorter(line)
                    .into_iter()
                    .map(|by| (0, files.with(file, n..n + 1, &[by])));
                if self.take(all).is_none() {
                    break;
                }
            }
        }
    }
}

// ----- Lines -----

/// What a char of a line is for.
fn code(line: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let (mut text, mut escaped) = (false, false);
    line.char_indices().filter(move |&(_, c)| {
        let free = !text;
        if escaped {
            escaped = false;
        } else if c == '"' {
            text = !text;
        } else {
            escaped = text && c == '\\';
        }
        free && !text
    })
}

/// How many blocks a line opens and doesn't close.
fn opens(line: &str) -> i64 {
    code(line)
        .map(|(_, c)| match c {
            '{' => 1,
            '}' => -1,
            _ => 0,
        })
        .sum()
}

/// The statement, arm, function or global that starts on this line.
fn unit(lines: &[String], start: usize) -> Option<Range<usize>> {
    let first = lines[start].trim_start();
    if first.is_empty() || first.starts_with('}') {
        return None;
    }
    let mut open = 0;
    for (n, line) in lines.iter().enumerate().skip(start) {
        open += opens(line);
        if open <= 0 {
            return (open == 0).then_some(start..n + 1);
        }
    }
    None
}

/// Those that stand in no other one.
fn top(lines: &[String]) -> Vec<Range<usize>> {
    let (mut out, mut at) = (Vec::new(), 0);
    while at < lines.len() {
        let unit = unit(lines, at).unwrap_or(at..at + 1);
        at = unit.end;
        out.push(unit);
    }
    out
}

/// What stands inside of each block, from the end of the file up, and then the whole file. So `main` is
/// first, which calls the functions of every case. Without these calls nothing names most of the file.
/// That matters because the backend needs many seconds for each question about a large program.
fn blocks(lines: &[String]) -> Vec<Range<usize>> {
    let inner = (0..lines.len())
        .filter_map(|start| unit(lines, start).filter(|u| u.len() > 3))
        .map(|unit| unit.start + 1..unit.end - 1);
    let mut out: Vec<Range<usize>> = inner.collect();
    out.sort_by_key(|r| (std::cmp::Reverse(r.end), r.start));
    out.push(0..lines.len());
    out
}

/// What could be left of a statement: nothing, or what stands inside of its blocks.
fn kept(unit_of: &[String]) -> Vec<Vec<String>> {
    let mut out = vec![Vec::new()];
    if unit_of.len() < 3 {
        return out;
    }
    let inner = &unit_of[1..unit_of.len() - 1];
    if let Some(other) = inner
        .iter()
        .position(|l| l.trim_start() == "} else {" && opens(l) == 0)
    {
        // Only the one of this `if`: those inside of it stand between a line that opens a block and one
        // that closes it.
        let before: i64 = inner[..other].iter().map(|l| opens(l)).sum();
        if before == 0 {
            out.push(inner[..other].to_vec());
            out.push(inner[other + 1..].to_vec());
            let end = unit_of[unit_of.len() - 1].clone();
            out.push([&unit_of[..=other], &[end]].concat());
        }
    } else {
        out.push(inner.to_vec());
    }
    // The arms of a `match`.
    for arm in top(inner) {
        if arm.len() > 2 && inner[arm.start].ends_with("=> {") {
            out.push(inner[arm.start + 1..arm.end - 1].to_vec());
        }
    }
    out
}

/// The first name in a text.
fn word(text: &str) -> &str {
    let end = text.find(|c: char| !(c.is_alphanumeric() || c == '_'));
    &text[..end.unwrap_or(text.len())]
}

// ----- Parts of a line -----

/// The line with one expression less, the shortest first. Most of these aren't even a program.
fn shorter(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut put = |range: Range<usize>, by: &str| {
        let by = by.trim();
        if by.len() < range.len() {
            out.push(format!(
                "{}{by}{}",
                &line[..range.start],
                &line[range.end..]
            ));
        }
    };
    for (start, end) in groups(line) {
        let inner = &line[start..end];
        let name_end = start - 1;
        let name = line[..name_end]
            .rfind(|c: char| !(c.is_alphanumeric() || "_.".contains(c)))
            .map_or(0, |at| at + 1);
        let called = &line[name..name_end];
        // An arm of a `match` in one line, or an argument.
        if line[name_end..].starts_with('{') || called == "print" {
            for (from, to) in cut(inner, &[","]) {
                if from > 0 {
                    put(start + from - 1..start + to, "");
                } else {
                    put(start..start + (to + 1).min(inner.len()), "");
                }
            }
            continue;
        }
        for part in pieces(inner) {
            let simple = part
                .chars()
                .all(|c| c.is_alphanumeric() || "_.".contains(c));
            if simple {
                put(name..end + 1, part);
            } else {
                put(name..end + 1, &format!("({part})"));
            }
        }
        for value in ["0", "1", "1.5", "true", "false", "\"\""] {
            put(name..end + 1, value);
        }
    }
    // The value of a `let`, of a variable and of a `return`, a condition, and a result.
    let begin = line.len() - line.trim_start().len();
    let starts = [" = ", "return ", "if ", "match ", " in ", "while "];
    let start = starts
        .iter()
        .filter_map(|s| line.find(s).map(|at| at + s.len()))
        .min()
        .unwrap_or(begin);
    let end = line.trim_end_matches(['{', ';', ' ']).len();
    if start < end {
        for part in pieces(&line[start..end]) {
            put(start..end, part);
        }
    }
    // An argument may have another type than the `let` names, so that type goes too.
    let code = line.trim_start();
    let name = code.strip_prefix("let mut ").or(code.strip_prefix("let "));
    if let Some(name) = name.map(word) {
        for (start, end) in groups(line) {
            let inner = &line[start..end];
            let whole = cut(inner, &[", "])
                .into_iter()
                .map(|(from, to)| &inner[from..to]);
            for part in whole.chain(pieces(inner)) {
                put(begin..line.len(), &format!("let {name} = {};", part.trim()));
            }
        }
    }
    out.sort_by_key(String::len);
    out.dedup();
    out
}

/// What stands between each `(` or `{` of a line and its partner.
fn groups(line: &str) -> Vec<(usize, usize)> {
    let (mut open, mut out) = (Vec::new(), Vec::new());
    for (at, c) in code(line) {
        match c {
            '(' | '{' => open.push(at + 1),
            ')' | '}' => {
                if let Some(start) = open.pop() {
                    out.push((start, at));
                }
            }
            _ => {}
        }
    }
    out
}

/// Where the parts of a text start and end that one of these divides, outside of parentheses.
fn cut(text: &str, by: &[&str]) -> Vec<(usize, usize)> {
    let (mut out, mut from, mut depth) = (Vec::new(), 0, 0);
    for (at, c) in code(text) {
        match c {
            '(' | '{' => depth += 1,
            ')' | '}' => depth -= 1,
            _ => {}
        }
        if depth != 0 || at < from {
            continue;
        }
        if let Some(op) = by.iter().find(|op| text[at..].starts_with(*op)) {
            out.push((from, at));
            from = at + op.len();
        }
    }
    if from < text.len() {
        out.push((from, text.len()));
    }
    out
}

/// The operands of an expression, the arguments of a call, and the values of an `if` or a `match`.
fn pieces(text: &str) -> Vec<&str> {
    const OPS: [&str; 22] = [
        ", ", " => ", " + ", " - ", " ** ", " * ", " / ", " % ", " & ", " | ", " ^ ", " << ",
        " >> ", " == ", " != ", " <= ", " >= ", " < ", " > ", " && ", " || ", "..",
    ];
    let mut out = Vec::new();
    for (from, to) in cut(text, &OPS) {
        out.push(text[from..to].trim());
    }
    // Inside of the blocks.
    for (start, end) in groups(text) {
        if text[..start].ends_with('{') {
            out.push(text[start..end].trim());
            out.extend(pieces(&text[start..end]));
        }
    }
    let text = text.trim();
    if let Some(rest) = text.strip_prefix(['-', '!']) {
        out.push(rest);
    }
    out.retain(|p| !p.is_empty() && *p != text);
    out
}

// ----- Its own tests -----

/// What the tests of this file check, for `backend_text_random.rs`.
pub fn check_lines() {
    assert_eq!(opens("print(\"{\"); if a {"), 1);
    let text = "let a = b /\n        c; // why\n\nd;\n";
    assert_eq!(tidy(text, true), ["let a = b / c;", "d;"]);
    assert_eq!(tidy(text, false), ["let a = b /", "        c;", "d;"]);
    let main = "fn which() -> i64 { 1 }\nlet f = if which() == 1_i64 { 0 } else { 1 };\n\
                let h = if which() == 11_i64 { 0 } else { 1 };\nfn a() { d(); }\nfn d() { a(); }\nfn b() { }\nfn main() {\nlet c = which();\n\
                if c == 0_i64 {\na();\n}\nif c == 1_i64 {\nb();\n}\nif c == 10_i64 {\na();\n}\n}";
    let one = one_case(&Files([tidy(main, true), Vec::new()])).0[0].join(" ");
    let want = "fn which() -> i64 { 1 } let f = if which() == 1_i64 { 0 } else { 1 }; fn b() { } fn main() { let c = which(); if c == 1_i64 { b(); } }";
    assert_eq!(one, want);
    let lines = ["if a {", "b;", "} else {", "c;", "}", "d;"].map(str::to_owned);
    assert_eq!(top(&lines), [0..5, 5..6]);
    let left: Vec<String> = kept(&lines[..5]).iter().map(|l| l.join(" ")).collect();
    assert_eq!(left, ["", "b;", "c;", "if a { b; }"]);
    assert_eq!(
        pieces("if a { b + c } else { d }"),
        ["b + c", "b", "c", "d"]
    );
    assert_eq!(opens("x(\"\\\"{\"); }"), -1);
    assert_eq!(pieces("(a + 1) * f(b, c)"), ["(a + 1)", "f(b, c)"]);
    let short = shorter("    let v: i64 = (a + b) * 2_i64;");
    for want in ["(a + b)", "2_i64", "a * 2_i64", "0 * 2_i64"] {
        let want = format!("    let v: i64 = {want};");
        assert!(short.contains(&want), "{want} is not in {short:#?}");
    }
    assert!(shorter("  let v: i64 = f(b, c ^ d);").contains(&"  let v = c ^ d;".to_owned()));
    assert!(shorter("print(a, f(b, c));").contains(&"print( f(b, c));".to_owned()));
}
