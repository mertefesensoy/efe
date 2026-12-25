//! The second net for counts (`backend.md`, section 6): a scan of assembly text. A load or a
//! store that could reach the first 4 bytes of an object, where its count is, needs a mark
//! or a function with that right. Whatever could hide such an access is an error too.
//!
//! **It reads what the backend prints.** So a test that changes a text, or puts a function of
//! its own into it, scans the text before that.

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
        if [".text", ".section", ".data", ".bss"].contains(&st.split(' ').next().unwrap_or("")) {
            code = st == ".text";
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
            }
            place.lowered = place.lowered || st.starts_with("sub rsp, ");
        }
    }
    out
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
        .filter(|(to, n)| !names_stack(to) && is_decimal(n))
        .map(|(to, _)| to);
    match st {
        "mov qword ptr [rip + rt.raw.top], rbp" => place.function == "_start",
        "mov rcx, rbp" => place.last == "mov rbp, rsp",
        "mov rax, rbp" => place.function.starts_with("rt.report."),
        _ => {
            below == Some("rax") && place.last == "mov rcx, rbp"
                || below.is_some() && place.function.starts_with("rt.raw.")
        }
    }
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
        // At [rbp] is what `pop rbp` gives the caller, and after it the return address.
        let end = offset + size(st);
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
