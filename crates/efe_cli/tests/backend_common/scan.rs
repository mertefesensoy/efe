//! The second net for counts (`backend.md`, section 6): a scan of assembly text. A load or a
//! store that could reach the first 4 bytes of an object, where its count is, needs a mark
//! or a function with that right. Whatever could hide such an access is an error too.
//!
//! **It reads what the backend prints.** So a test that changes a text, or puts a function of
//! its own into it, scans the text before that.
//!
//! `scan` goes by the order of the lines, and takes any piece of a text. `ways` looks at the
//! ways through a function, so it takes only whole ones.

use super::words;

/// Labels of static objects. They start with a header, so only `lea` may name them.
const OBJECTS: [&str; 4] = ["empty", "str", "none", "type"];
/// Labels of everything else, besides `rt.raw.…` and `__imp_…`. **A word on neither list is
/// an error,** so a new kind of label has to be put on one of them first.
const OTHERS: [&str; 7] = [
    "const", "layout", "places", "lines", "files", "text", "global",
];
/// The functions of `raw.s` that get the address of bytes, by their full names.
const BYTES: [&str; 3] = ["rt.raw.copy", "rt.raw.copy_up", "rt.raw.fill"];
/// The one place in the program's code that may have the mark `plain`, with the line right
/// before it: the loop of stack probes.
const PROBE: (&str, &str) = ("sub rcx, 4096", "mov dword ptr [rcx], eax");

/// What code of the program may call in `raw.s`.
const NO_ADDRESS: [&str; 1] = ["rt.raw.has_avx2"];
/// The variables in `raw.s` that it may name, the second one only as `counts_blocks` says. `_start`
/// also sets `TOP`, which holds an address in the stack.
const COUNTERS: [&str; 2] = ["rt.raw.calls", BLOCKS];
const BLOCKS: &str = "rt.raw.blocks";
const TOP: &str = "rt.raw.top";
/// Only a count that reaches 0 may free an object.
const FREE: &str = "rt.free.object";
const CALL_FREE: &str = "call rt.free.object";
/// The instructions that only read an operand in memory that stands first.
const READS: [&str; 7] = ["cmp", "test", "mul", "imul", "div", "idiv", "call"];
const STACK: [&str; 8] = ["rsp", "esp", "sp", "spl", "rbp", "ebp", "bp", "bpl"];

/// What may excuse a line that isn't allowed.
#[derive(PartialEq)]
enum Excuse {
    Nothing,
    /// The name of its function, one of `BYTES`.
    Name,
    /// The same, or a mark.
    Mark,
}

/// Where a statement stands.
struct Place<'a> {
    function: &'a str,
    /// The N of the function's `sub rsp, N`, or 0. The N bytes below `[rbp]` are its own.
    frame: i64,
    /// How many bytes from `rsp` on belong to the functions that this one calls.
    passed: i64,
    /// Whether that line has stood before. Until then `rsp` is `rbp`.
    lowered: bool,
    /// The statement before it and the one after it. A label and a directive are one too.
    last: &'a str,
    next: &'a str,
}

/// Each line that is an error, with its number and why. `marks` are the marks that this
/// text may have: `count` and `plain`.
pub fn scan(text: &str, marks: &[&str]) -> Vec<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let bare: Vec<String> = lines
        .iter()
        .map(|l| words(l.split('#').next().unwrap_or("")))
        .collect();
    let mut out = Vec::new();
    let mut place = Place {
        function: "",
        frame: frame(&bare),
        passed: passed(&bare),
        lowered: false,
        last: "",
        next: "",
    };
    let mut code = true; // A piece of text starts in `.text`.
    let mut before = "";
    for (n, line) in lines.iter().enumerate() {
        let st = bare[n].as_str();
        if !st.is_empty() {
            place.last = std::mem::replace(&mut before, st);
            let next = bare[n + 1..].iter().find(|b| !b.is_empty());
            place.next = next.map_or("", |b| b);
        }
        let mut bad = |why: &str| out.push(format!("{}: {}: {why}", n + 1, line.trim()));
        if let Some(text) = section(st) {
            code = text;
            continue;
        }
        if !code || st == ".intel_syntax noprefix" {
            continue;
        }
        let mark = ["count", "plain"]
            .into_iter()
            .find(|m| comment(line).is_some_and(|c| c == *m));
        if st.ends_with(':') {
            if starts_function(st) {
                place.function = st.strip_suffix(':').unwrap_or(st);
                place.frame = frame(&bare[n + 1..]);
                place.passed = passed(&bare[n + 1..]);
                place.lowered = false;
            }
        } else if st.starts_with('.') && !st.starts_with(".p2align ") {
            bad("bytes in `.text` that are no instruction");
        } else if mark.is_some_and(|m| !marks.contains(&m)) {
            bad("a mark that this text may not have");
        } else if !st.is_empty() && !st.starts_with('.') {
            let program = !place.function.starts_with("rt.");
            if mark.is_some() && place.function.starts_with("rt.raw.") {
                bad("a mark in `raw.s`");
            } else if mark == Some("plain") && program && (place.last, st) != PROBE {
                bad("`plain` in the program's code, on a line that is no stack probe");
            } else {
                let (why, excuse) = suspect(st, &place);
                let excused = match excuse {
                    Excuse::Nothing => false,
                    Excuse::Name => BYTES.contains(&place.function),
                    Excuse::Mark => mark.is_some() || BYTES.contains(&place.function),
                };
                if !why.is_empty() && !excused {
                    bad(why);
                }
                // `drop` prints the one call, and nobody else needs it.
                if st.contains(FREE) && (st, mark) != (CALL_FREE, Some("count")) {
                    bad("`rt.free.object` outside of `drop`");
                }
            }
            place.lowered = place.lowered || st.starts_with("sub rsp, ");
        }
    }
    out
}

/// The way through each function of a whole text. The rules of `scan` go by the order of the
/// lines, and a jump could leave some of them out: with `je .L2` over the `sub rsp`, a store
/// to `[rsp + 8]` hits the return address. So for each function:
///
/// - It starts with the prologue. N is a multiple of 16, and only the stack probe that it needs
///   stands before `sub rsp, N`. `mov rcx, rbp` stands nowhere else, and in the program's code neither do the
///   two lines that write in its loop.
/// - `ret` stands right after `pop rbp`. The last line is `ret`, `int3` or a `jmp`, so that no
///   function runs into the next one.
/// - A jump names a local label of the function, but not that of the probe. A call doesn't
///   name the end of a function.
/// - What is added to the open blocks before a call is taken off right after it. The jump behind a
///   comparison of them goes to the report of too many blocks.
///
/// Each line that breaks one of these is an error, with its number and why.
pub fn ways(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut code = true;
    let mut function: Vec<(usize, String)> = Vec::new();
    for (n, line) in text.split('\n').enumerate() {
        let st = words(line.split('#').next().unwrap_or(""));
        if let Some(text) = section(&st) {
            code = text;
        } else if code && !st.is_empty() && (!st.starts_with('.') || st.ends_with(':')) {
            if starts_function(&st) {
                way(&function, &mut out);
                function.clear();
            }
            function.push((n + 1, st));
        }
    }
    way(&function, &mut out);
    out
}

/// One function, from its label on: each statement with the number of its line. The label of
/// a function's end has nothing after it.
fn way(function: &[(usize, String)], out: &mut Vec<String>) {
    let st: Vec<&str> = function.iter().map(|(_, st)| st.as_str()).collect();
    if st.is_empty() || st.len() == 1 && st[0].starts_with("end.") {
        return;
    }
    let mut bad = |i: usize, why: &str| {
        out.push(format!("{}: {}: {why}", function[i].0, st[i]));
    };
    if !starts_function(st[0]) || !st[1..].starts_with(&["push rbp", "mov rbp, rsp"]) {
        bad(0, "a function without the prologue");
    }
    // The lines of the probe are those from 3 up to here.
    let sub = st.iter().position(|line| line.starts_with("sub rsp"));
    let end = sub.unwrap_or(3);
    let between = st.get(3..end).unwrap_or(&[]);
    if sub.is_some_and(|i| i < 3 || between != probe(st[i], between)) {
        bad(end, "not the stack probe that N needs before it");
    }
    if sub.is_some_and(|i| bytes(st[i]) % 16 != 0) {
        bad(end, "an N that is no multiple of 16");
    }
    for (i, line) in st.iter().enumerate() {
        let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
        let before = if i == 0 { "" } else { st[i - 1] };
        let inside = (3..end).contains(&i);
        if line.starts_with("sub rsp") && Some(i) != sub {
            bad(i, "a second `sub rsp`");
        }
        if *line == "mov rcx, rbp" && !inside {
            bad(i, "a copy of `rbp` without a stack probe");
        }
        if *line == PROBE.1 && before == PROBE.0 && !inside && !st[0].starts_with("rt.") {
            bad(i, "the store of a stack probe outside of it");
        }
        if first == "ret" && before != "pop rbp" {
            bad(i, "`ret` not right after `pop rbp`");
        }
        // `scan` has seen to it that a call of the program stands between the two.
        let added = with_blocks("add", line);
        if added.is_some() && added != st.get(i + 2).and_then(|l| with_blocks("sub", l)) {
            bad(i, "blocks that are added and not taken off again");
        }
        let started = i >= 2 && with_blocks("add", st[i - 2]).is_some();
        if with_blocks("sub", line).is_some() && !started {
            bad(i, "blocks that are taken off and were not added");
        }
        // `scan` has seen to it that this is a `jg`.
        if with_blocks("cmp", before).is_some() && !reports_blocks(&st, rest) {
            bad(
                i,
                "a jump from the counter of blocks to something else than its report",
            );
        }
        if first == "call" && rest.starts_with("end.") {
            bad(i, "a call of the end of a function");
        }
        if first.starts_with('j') && !line.ends_with(':') {
            let label = format!("{rest}:");
            if !rest.starts_with(".L") || !st.contains(&label.as_str()) {
                bad(i, "a jump to something else than a label of the function");
            } else if between.contains(&label.as_str()) && !inside {
                bad(i, "a jump into the stack probe");
            }
        }
    }
    let last = st[st.len() - 1];
    if last != "ret" && last != "int3" && !last.starts_with("jmp ") {
        bad(st.len() - 1, "a function that runs into the next one");
    }
}

/// Whether the block `label` only stores the place and calls the report of too many blocks.
fn reports_blocks(st: &[&str], label: &str) -> bool {
    let Some(at) = st.iter().position(|l| l.strip_suffix(':') == Some(label)) else {
        return false;
    };
    let after = &st[at + 1..];
    let stores = |l: &&&str| l.starts_with("mov dword ptr [rbp - 4], ");
    after.get(usize::from(after.first().filter(stores).is_some())) == Some(&"call rt.fail.blocks")
}

/// The stack probe that has to stand before `sub`, a line `sub rsp, N` (section 8): one store
/// for each whole page, and above 8 of them a loop. `found` is what stands there, only for the
/// name of the loop's label.
fn probe(sub: &str, found: &[&str]) -> Vec<String> {
    let pages = bytes(sub) / 4096;
    if pages <= 8 {
        return (1..=pages)
            .map(|k| format!("mov dword ptr [rbp - {}], eax", 4096 * k))
            .collect();
    }
    let label = found.get(2).and_then(|line| line.strip_suffix(':'));
    let label = label.unwrap_or(".L1");
    vec![
        "mov rcx, rbp".to_owned(),
        format!("lea rax, [rbp - {}]", 4096 * pages),
        format!("{label}:"),
        PROBE.0.to_owned(),
        PROBE.1.to_owned(),
        "cmp rcx, rax".to_owned(),
        format!("jne {label}"),
    ]
}

/// The N of a line `sub rsp, N`. What is no number counts as 1, which no rule allows.
fn bytes(sub: &str) -> i64 {
    sub.strip_prefix("sub rsp, ").and_then(number).unwrap_or(1)
}

/// Both, for the text of a program.
pub fn program(text: &str) -> Vec<String> {
    let mut out = scan(text, &["count", "plain"]);
    out.extend(ways(text));
    out
}

/// Whether a directive that changes the section goes to `.text`. `None` for any other line.
fn section(st: &str) -> Option<bool> {
    let first = st.split(' ').next().unwrap_or("");
    [".text", ".section", ".data", ".bss"]
        .contains(&first)
        .then_some(st == ".text")
}

/// True for a label that isn't local.
fn starts_function(st: &str) -> bool {
    st.ends_with(':') && !st.starts_with('.')
}

/// The N of `sub rsp, N` in what stands before the next function, or 0 without one. The stores
/// of a stack probe stand before that line, so it is looked for ahead of them.
fn frame(rest: &[String]) -> i64 {
    rest.iter()
        .take_while(|st| !starts_function(st))
        .find_map(|st| st.strip_prefix("sub rsp, ").and_then(number))
        .unwrap_or(0)
}

/// How many bytes from `rsp` on a function of Windows uses that is called there: 32 of its own,
/// and one word for each argument after the fourth, up to the highest in what stands before
/// the next function.
fn passed(rest: &[String]) -> i64 {
    rest.iter()
        .take_while(|st| !starts_function(st))
        .filter_map(|st| st.split_once("[rsp + ")?.1.split_once(']'))
        .filter_map(|(n, _)| number(n))
        .fold(32, |most, n| most.max(n + 8))
}

/// The last comment of a line, without blanks around it.
fn comment(line: &str) -> Option<&str> {
    line.rsplit_once('#').map(|(_, c)| c.trim())
}

/// True if the line is one of the prologue or the epilogue, and stands where that has it.
fn frames(st: &str, place: &Place) -> bool {
    match st {
        "push rbp" => starts_function(place.last),
        "mov rbp, rsp" => place.last == "push rbp",
        // After it `[rsp]` is the saved `rbp`, so nothing may follow but its `pop`.
        "lea rsp, [rbp]" => place.next == "pop rbp",
        "pop rbp" => place.next == "ret" && (place.last == "lea rsp, [rbp]" || place.frame == 0),
        _ => st
            .strip_prefix("sub rsp, ")
            .is_some_and(|n| is_decimal(n) && !place.lowered),
    }
}

/// True if the line is one of the four that may give an address in the frame to another place.
/// The scan doesn't follow registers: after `mov rax, rbp`, a store to `[rax + 8]` would look
/// harmless and overwrite the return address.
fn copies(st: &str, place: &Place) -> bool {
    let below = st
        .strip_prefix("lea ")
        .and_then(|r| r.strip_suffix(']'))
        .and_then(|r| r.split_once(", [rbp - "))
        .filter(|(to, n)| !names_stack(to) && is_decimal(n));
    // Windows writes a result there. So it lies within the function's own bytes, and above the
    // words that the called function uses.
    let own = |n: &str| number(n).is_some_and(|n| (16..=place.frame - place.passed).contains(&n));
    match st {
        "mov qword ptr [rip + rt.raw.top], rbp" => place.function == "_start",
        "mov rcx, rbp" => place.last == "mov rbp, rsp",
        "mov rax, rbp" => place.function.starts_with("rt.report."),
        _ => {
            below.is_some_and(|(to, _)| to == "rax") && place.last == "mov rcx, rbp"
                || below.is_some_and(|(_, n)| own(n)) && place.function.starts_with("rt.raw.")
        }
    }
}

/// The number of a line `add dword ptr [rip + rt.raw.blocks], 3`, for `add` or another op.
fn with_blocks<'a>(op: &str, st: &'a str) -> Option<&'a str> {
    let rest = st.strip_prefix(op)?.strip_prefix(" dword ptr [rip + ")?;
    rest.strip_prefix(BLOCKS)?.strip_prefix("], ")
}

/// Whether the line is one of the three that may name the counter of blocks, in a function of the
/// program: the comparison before a jump, and what is added right before a call of the program and
/// taken off right after it.
fn counts_blocks(st: &str, place: &Place) -> bool {
    if !place.function.starts_with("fn.") {
        return false;
    }
    let several = |n: &str| is_decimal(n) && n != "0";
    if let Some(n) = with_blocks("cmp", st) {
        // Below 0 in a function that has more than 5,000 blocks itself.
        return is_decimal(n.strip_prefix('-').unwrap_or(n)) && place.next.starts_with("jg .L");
    }
    with_blocks("add", st).is_some_and(several) && place.next.starts_with("call fn.")
        || with_blocks("sub", st).is_some_and(several) && place.last.starts_with("call fn.")
}

/// Why the instruction may touch a count, or "", and what excuses it.
fn suspect(st: &str, place: &Place) -> (&'static str, Excuse) {
    let fine = ("", Excuse::Nothing);
    let bad = |why| (why, Excuse::Nothing);
    let name = st.strip_prefix("rep ").unwrap_or(st);
    if ["movs", "stos", "lods", "cmps", "scas"]
        .iter()
        .any(|s| name.starts_with(s) && name.len() == 5 && !name.contains(' '))
    {
        return (
            "a string instruction has no operand to look at",
            Excuse::Name,
        );
    }
    let (outside, address) = match (st.find('['), st.find(']')) {
        (Some(a), Some(b)) if a < b => {
            (format!("{}{}", &st[..a], &st[b + 1..]), Some(&st[a + 1..b]))
        }
        _ => (st.to_owned(), None),
    };
    let first = st.split(' ').next().unwrap_or("");
    if names_stack(&outside) || first == "push" || first == "pop" {
        if !frames(st, place) && !copies(st, place) {
            return bad(
                "`rsp` or `rbp` in another way than in the prologue, the epilogue and the four copies",
            );
        }
        if st == "lea rsp, [rbp]" {
            return fine;
        }
    }
    if let Some(called) = st.strip_prefix("call ") {
        if called.starts_with("rt.raw.")
            && !place.function.starts_with("rt.")
            && !NO_ADDRESS.contains(&called)
        {
            return bad("a call of `raw.s` from the program's code");
        }
    }
    let Some(address) = address else {
        return fine;
    };
    let lea = first == "lea";
    let terms = terms(address);
    let registers: Vec<&str> = terms
        .iter()
        .filter(|t| number(t.1).is_none())
        .map(|t| t.1)
        .collect();
    let offset: i64 = terms
        .iter()
        .filter_map(|(minus, t)| number(t).map(|n| if *minus { -n } else { n }))
        .sum();
    if registers.is_empty() {
        return bad("an address without a register");
    }
    if registers.iter().any(|r| names_stack(r)) {
        // At [rbp] is what `pop rbp` gives the caller, and after it the return address. From 16
        // on are the arguments, and somewhere above them the caller's own return address.
        let end = offset + size(st);
        let written = !st.split('[').next().unwrap_or("").contains(',') && !READS.contains(&first);
        return if registers != ["rsp"] && registers != ["rbp"] {
            bad("an index beside `rsp` or `rbp`")
        } else if lea {
            if copies(st, place) {
                fine
            } else {
                bad("an address in the frame, in another register")
            }
        } else if registers == ["rbp"] && offset < 16 && end > 0 {
            bad("the saved `rbp` or the return address")
        } else if registers == ["rbp"] && offset >= 16 && written {
            bad("a store above the function's frame")
        } else if registers == ["rbp"] && offset < -place.frame {
            bad("below the function's frame")
        } else if registers == ["rsp"] && !(place.lowered && offset >= 0 && end <= place.frame) {
            bad("outside of the function's frame")
        } else {
            fine
        };
    }
    if registers[0] == "rip" {
        let name = registers.get(1).copied().unwrap_or("");
        let word = name.split('.').next().unwrap_or("");
        return if terms.len() != 2 {
            bad("an offset on a name")
        } else if name.starts_with("__imp_") && !place.function.starts_with("rt.raw.") {
            bad("Windows is reached from outside of `raw.s`")
        } else if name.starts_with("__imp_") && place.frame < place.passed + 16 {
            // 16 for a result and the function's own place (section 11).
            bad("a frame too small for what the called function of Windows uses")
        } else if name.starts_with("rt.raw.")
            && !place.function.starts_with("rt.")
            && !COUNTERS.contains(&name)
            && (place.function, name) != ("_start", TOP)
        {
            bad("a name of the runtime in the program's code")
        } else if name == BLOCKS && !counts_blocks(st, place) {
            bad("the counter of blocks in another way than for a block or a call")
        } else if OTHERS.contains(&word)
            || name.starts_with("rt.raw.")
            || name.starts_with("__imp_")
        {
            fine
        } else if !OBJECTS.contains(&word) {
            bad("a name that no list has")
        } else if !lea {
            bad("the first bytes of a constant object")
        } else {
            fine
        };
    }
    if lea {
        if offset < 0 {
            bad("an address before the object")
        } else {
            fine
        }
    } else if offset < 4 {
        ("no offset of at least 4", Excuse::Mark)
    } else {
        fine
    }
}

/// The parts of an address, each with whether a `-` stands before it.
fn terms(address: &str) -> Vec<(bool, &str)> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut minus = false;
    for (i, c) in address.char_indices().chain([(address.len(), '+')]) {
        if c == '+' || c == '-' {
            let term = address[from..i].trim();
            if !term.is_empty() {
                out.push((minus, term));
            }
            minus = c == '-';
            from = i + 1;
        }
    }
    out
}

/// How many bytes the operand in memory has. One that doesn't say it has at least 1.
fn size(st: &str) -> i64 {
    let word = st
        .split(" ptr [")
        .next()
        .and_then(|s| s.split(' ').next_back());
    match word {
        Some("word") => 2,
        Some("dword") => 4,
        Some("qword") => 8,
        Some("xmmword") => 16,
        Some("ymmword") => 32,
        _ => 1,
    }
}

fn number(term: &str) -> Option<i64> {
    match term.strip_prefix("0x") {
        Some(hex) => i64::from_str_radix(hex, 16).ok(),
        None => term.parse().ok(),
    }
}

fn is_decimal(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// True if one of the words is `rsp` or `rbp`, or a part of one.
fn names_stack(s: &str) -> bool {
    s.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.')
        .any(|w| STACK.contains(&w))
}
