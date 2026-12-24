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
/// The one line of a program's own function that may have the mark `plain`: a stack probe.
const PROBE: &str = "mov dword ptr [rcx], eax";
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

/// Each line that is an error, with its number and why. `marks` are the marks that this
/// text may have: `count` and `plain`.
pub fn scan(text: &str, marks: &[&str]) -> Vec<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let bare: Vec<String> = lines
        .iter()
        .map(|l| words(l.split('#').next().unwrap_or("")))
        .collect();
    let mut out = Vec::new();
    let mut function = "";
    let mut code = true; // A piece of text starts in `.text`.
    for (n, line) in lines.iter().enumerate() {
        let st = bare[n].as_str();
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
        if let Some(name) = st.strip_suffix(':') {
            if !name.starts_with('.') {
                function = line.split(':').next().unwrap_or("");
            }
        } else if st.starts_with('.') && !st.starts_with(".p2align ") {
            bad("bytes in `.text` that are no instruction");
        } else if mark.is_some_and(|m| !marks.contains(&m)) {
            bad("a mark that this text may not have");
        } else if mark == Some("plain") && !function.starts_with("rt.") && st != PROBE {
            bad("`plain` in the program's code, on a line that is no stack probe");
        } else if !st.is_empty() && !st.starts_with('.') {
            let next = bare[n + 1..].iter().find(|b| !b.is_empty());
            let (why, excuse) = suspect(st, next.map_or("", |b| b), function);
            let excused = match excuse {
                Excuse::Nothing => false,
                Excuse::Name => BYTES.contains(&function),
                Excuse::Mark => mark.is_some() || BYTES.contains(&function),
            };
            if !why.is_empty() && !excused {
                bad(why);
            }
        }
    }
    out
}

/// The last comment of a line, without blanks around it.
fn comment(line: &str) -> Option<&str> {
    line.rsplit_once('#').map(|(_, c)| c.trim())
}

/// Why the instruction may touch a count, or "", and what excuses it. `next` is the
/// statement after it.
fn suspect(st: &str, next: &str, function: &str) -> (&'static str, Excuse) {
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
        let frame = ["push rbp", "mov rbp, rsp", "lea rsp, [rbp]"].contains(&st)
            || st.strip_prefix("sub rsp, ").is_some_and(is_decimal)
            || (st == "pop rbp" && next == "ret");
        // `mov` may copy one of the two to another place.
        let copied = outside
            .strip_prefix("mov ")
            .and_then(|r| r.strip_suffix(", rsp").or(r.strip_suffix(", rbp")))
            .is_some_and(|to| !names_stack(to));
        if !frame && !copied {
            return bad(
                "`rsp` or `rbp` changes in another way than by the prologue and the epilogue",
            );
        }
        if st == "lea rsp, [rbp]" {
            return fine;
        }
    }
    if let Some(called) = st.strip_prefix("call ") {
        if called.starts_with("rt.raw.")
            && !function.starts_with("rt.")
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
        // With a constant or without one.
        return if registers == ["rsp"] || registers == ["rbp"] {
            fine
        } else {
            bad("an index beside `rsp` or `rbp`")
        };
    }
    if registers[0] == "rip" {
        let name = registers.get(1).copied().unwrap_or("");
        let word = name.split('.').next().unwrap_or("");
        return if terms.len() != 2 {
            bad("an offset on a name")
        } else if name.starts_with("__imp_") && !function.starts_with("rt.raw.") {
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
