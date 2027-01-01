//! The runtime with lists, before the backend has the functions of `raw` that it needs.
//!
//! `runtime/lists.efe` and `types.efe` call `raw.types`, `raw.copy_up` and others that the backend's tables don't have
//! yet. **So this module adds them, for the tests alone:** `COMPILER`, `RUNTIME` and `ASSEMBLY` hold each line that
//! changes. When the backend has them, these lists are empty and go away.
//!
//! No program can use a list either. So `print(text)` runs the text as a script (`backend_files/lists/machine.efe`).

use std::sync::OnceLock;

use efe_ir::Module;

use super::{Program, file, ir, lower, repository, results, text};

/// A file, what stands in it once, and what stands there instead.
type Change = (&'static str, &'static str, &'static str);

const COMPILER: &[Change] = &[
    (
        "backend/calls.efe",
        "    Row(name: \"fail.internal\", args: [\"u64\"], result: \"()\"),\n",
        "    Row(name: \"lists.make\", args: [\"u64\", \"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"lists.first\", args: [\"u64\", \"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"lists.index\", args: [\"u64\", \"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"lists.last\", args: [\"u64\"], result: \"u64\"),
    Row(name: \"lists.code\", args: [\"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"lists.payload\", args: [\"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"lists.push\", args: [\"u64\", \"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"lists.pop\", args: [\"u64\"], result: \"u64\"),
    Row(name: \"lists.insert\", args: [\"u64\", \"u64\", \"u64\", \"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"lists.remove\", args: [\"u64\", \"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"lists.set\", args: [\"u64\", \"u64\", \"u64\", \"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"lists.concat\", args: [\"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"lists.slice\", args: [\"u64\", \"u64\", \"u64\", \"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"equals.lists\", args: [\"u64\", \"u64\"], result: \"bool\"),
    Row(name: \"shows.list\", args: [\"u64\"], result: \"()\"),
    Row(name: \"fail.internal\", args: [\"u64\"], result: \"()\"),\n",
    ),
    (
        "backend/calls.efe",
        "    load(\"load32\", \"mov eax, dword ptr [rax]\"),\n",
        "    load(\"load16\", \"movzx eax, word ptr [rax]\"),\n    load(\"load32\", \"mov eax, dword ptr [rax]\"),\n",
    ),
    (
        "backend/calls.efe",
        "    stub(\"copy\", [\"u64\", \"u64\", \"u64\"], \"()\"),\n",
        "    stub(\"copy\", [\"u64\", \"u64\", \"u64\"], \"()\"),\n    stub(\"copy_up\", [\"u64\", \"u64\", \"u64\"], \"()\"),\n    address(\"types\", \"lea rax, [rip + type.0]\"),\n",
    ),
    (
        "backend/calls.efe",
        "    counting(\"sole\", [\"u64\"], \"bool\"),\n",
        "    counting(\"sole\", [\"u64\"], \"bool\"),\n    counting(\"link\", [\"u64\", \"u64\"], \"()\"),\n    counting(\"linked\", [\"u64\"], \"u64\"),\n    counting(\"drop_later\", [\"u64\", \"u64\"], \"u64\"),\n",
    ),
    (
        "backend/addresses.efe",
        "fresh: [\"memory\"], free: []",
        "fresh: [\"memory\"], free: [\"free\"]",
    ),
    (
        "backend/addresses.efe",
        "    other(\"letters\", Home.Any),",
        "    other(\"types\", Home.Any), other(\"letters\", Home.Any),",
    ),
    (
        "backend/count.efe",
        "    if what == \"keep\" { keep(s) } else { drop(s) }
",
        "    if what == \"linked\" {
        s.code = s.code + \"  mov rax, qword ptr [rax]   # count\\n\";
        return s;
    }
    // The link of a dead object: the next one's address, divided by 16, above the 20 bits of its own tag.
    let link = \"  mov edx, dword ptr [rax + 4]\\n  shl rcx, 16\\n  or rcx, rdx\\n  mov qword ptr [rax], rcx   # count\\n\";
    if what == \"link\" {
        s.code = s.code + state.load(\"rcx\", s.values[args[1].n]) + link;
        return s;
    }
    if what == \"drop_later\" {
        // `rcx` is the first object of the chain, and then this one if nobody holds it any more.
        s = sound(s);
        let after = f\".L{s.out.label}\";
        s.out.label = s.out.label + 1;
        let one = number(s.out, 1) - number(s.out, 0);
        let at_zero = if s.out.other_counts { \"  cmp dword ptr [rax], 1   # count\\n\" } else { \"\" };
        s.code = s.code + state.load(\"rcx\", s.values[args[1].n])
            + f\"  cmp dword ptr [rax], 0   # count\\n  jle {after}\\n  sub dword ptr [rax], {one}   # count\\n\" + at_zero + f\"  jne {after}\\n\"
            + link + f\"  mov rcx, rax\\n{after}:\\n  mov rax, rcx\\n\";
        return s;
    }
    if what == \"keep\" { keep(s) } else { drop(s) }
",
    ),
    (
        "backend/count.efe",
        "    let less = if s.out.other_counts { \"  sub dword ptr [rip + rt.raw.alive], 1\\n\" } else { \"\" };
",
        "",
    ),
    (
        "backend/count.efe",
        "        + f\"  jne {after}\\n\" + less + f\"  mov qword ptr [rsp], rax\\n",
        "        + f\"  jne {after}\\n  mov qword ptr [rsp], rax\\n",
    ),
    (
        "backend/count.efe",
        "/// In the other encoding, this is the first thing that `GIVES_BACK` does: it writes over the whole block. Nobody reads
",
        "/// In the other encoding, this is the first thing that `GIVES_BACK` does: it counts one object less, also for one whose
/// parts have moved to a larger block, and writes over the whole block. Nobody reads
",
    ),
    (
        "backend/count.efe",
        "    s.code = s.code + \"  mov rax, qword ptr [rbp + 16]\\n",
        "    s.code = s.code + \"  sub dword ptr [rip + rt.raw.alive], 1\\n  mov rax, qword ptr [rbp + 16]\\n",
    ),
    (
        "backend/data.efe",
        "    out = out + f\".p2align 4\\ntype.str:\\n  .long {constant}, 3\\n  .quad 0, 0, 0\\n\";
",
        "    out = out + nodes(constant);
",
    ),
    (
        "backend/data.efe",
        "fn table(log2: i64,",
        "/// The type nodes without parts, and behind them a list of each (`runtime/types.efe`): 48 bytes for each node. Then
/// an empty list of each, with 32 bytes.
fn nodes(constant: i64) -> str {
    let mut out = \".p2align 4\\n\";
    for k in 0..24 {
        out = out + label(k) + f\":\\n  .long {constant}, {kind(k)}\\n  .quad type.0\\n  .long {flags(k) + 8}, 0\\n\"
            + f\"  .quad {if k < 20 { k } else { 0 }}, 0, 0\\n\";
    }
    for k in 0..24 {
        out = out + label(k + 24) + f\":\\n  .long {constant}, 6\\n  .quad type.0\\n  .long {flags(k) + 8}, 1\\n  .quad 0\\n  .quad \" + label(k)
            + \"\\n  .quad 0\\n\";
    }
    for k in 0..24 {
        let tag = if k == 21 { 255 } else if k == 18 || k == 19 { 17 } else if k > 20 { 0 } else { k };
        let room = if k == 20 { 9223372036854775807 } else { 0 };
        out = out + f\"empty.{k}:\\n  .long {constant}, {tag}\\n  .quad \" + label(k + 24) + f\"\\n  .quad 0, {room}\\n\";
    }
    out
}

fn label(k: i64) -> str {
    if k == 22 { \"type.str\" } else { f\"type.{k}\" }
}

/// The kind of a node: 0 a type node, 2 a number, 4 `()`, 1 nothing known, 3 `str` and 5 a range.
fn kind(k: i64) -> i64 {
    if k == 0 { 0 } else if k < 20 { 2 } else if k == 20 { 4 } else if k == 21 { 1 } else if k == 22 { 3 } else { 5 }
}

/// What is inside: 1 a float, 2 what `==` can't compare, 4 something that isn't known, 16 a number without a type and 32
/// one that has one.
fn flags(k: i64) -> i64 {
    if k == 0 || k == 22 { return 0; }
    if k < 11 { return 32; }
    if k < 17 { return 33; }
    if k == 19 { return 17; }
    if k < 19 { return 16; }
    if k == 21 { 4 } else { 2 }
}

fn table(log2: i64,",
    ),
];

const RUNTIME: &[Change] = &[
    (
        "raw.efe",
        "/// One, four or eight bytes from memory. The first two fill the upper bytes with 0.\n",
        "/// Two bytes from memory, with 0 above them.\npub fn load16(at: u64) -> u64 { at }\n\n/// One, four or eight bytes from memory. The first two fill the upper bytes with 0.\n",
    ),
    (
        "raw.efe",
        "/// Windows' handle of stdout",
        "/// The same for bytes that move up over themselves: the last one first.
pub fn copy_up(to: u64, from: u64, n: u64) { }

/// The table of the type nodes that need no others (`types.efe`).
pub fn types() -> u64 { 0 }

/// The chain of objects without holders, in `free.efe` only. `link` puts `p` in front of the object `next`, or of 0 for
/// none. `linked` gives the address of the next one, divided by 16, in the bits from 20 on, and the tag of `p` below.
pub fn link(p: u64, next: u64) { }
pub fn linked(p: u64) -> u64 { 0 }

/// One holder less. Without any, the object goes in front of the chain `head`. The result is the chain's first object.
pub fn drop_later(p: u64, head: u64) -> u64 { 0 }

/// Windows' handle of stdout",
    ),
    ("runtime.efe", "import free;\n", "import equals;\nimport free;\nimport lists;\nimport shows;\n"),
];

/// Only these tests have them: the script in place of a text, a limit on the blocks that Windows gives, how many objects
/// there are and how many bytes their blocks have, and other bytes in a block that goes back.
const PROBES: &[Change] = &[
    (
        "print.efe",
        "import output;\n",
        "import machine;\nimport output;\n",
    ),
    (
        "print.efe",
        "pub fn text(s: u64) {\n    output.text(s);\n}\n",
        "pub fn text(s: u64) {\n    machine.run(s);\n}\n",
    ),
    (
        "memory.efe",
        "        raw.fresh(p, tag, node);\n",
        "        raw.fresh(p, tag, node);\n        raw.store64(raw.state() + 656, raw.load64(raw.state() + 656) + 1);\n        raw.store64(raw.state() + 760, raw.load64(raw.state() + 760) + sizes.room(bytes));\n",
    ),
    (
        "memory.efe",
        "        return raw.virtual_alloc(bytes);\n",
        "        return pages(bytes);\n",
    ),
    (
        "memory.efe",
        "let chunk = raw.virtual_alloc(4194304);",
        "let chunk = pages(4194304);",
    ),
    (
        "memory.efe",
        "pub fn release(at: u64, bytes: u64) {\n",
        "pub fn release(at: u64, bytes: u64) {
    raw.store64(raw.state() + 656, raw.load64(raw.state() + 656) - 1);
    // More than were taken stops the program.
    raw.store64(raw.state() + 760, raw.load64(raw.state() + 760) - sizes.room(bytes));
    let mut i: u64 = 0;
    while i < sizes.room(bytes) && bytes <= 4096 {
        raw.store64(raw.plain(at) + i, 12297829382473034410);
        i = i + 8;
    }
",
    ),
    (
        "memory.efe",
        "/// Takes `bytes` off the last chunk, or off a new one.\n",
        "/// Blocks from Windows, as long as the variable at +648 isn't 1. 0 is no limit.
fn pages(bytes: u64) -> u64 {
    let left = raw.load64(raw.state() + 648);
    if left == 1 { return 0; }
    if left > 1 { raw.store64(raw.state() + 648, left - 1); }
    raw.virtual_alloc(bytes)
}

/// Takes `bytes` off the last chunk, or off a new one.\n",
    ),
];

const ASSEMBLY: &[Change] = &[
    (
        "raw.s",
        "# A stub gives Windows its first four arguments",
        "# The same for bytes that move up over themselves: eight at a time from the end, and then the rest.
rt.raw.copy_up:
  push rbp
  mov rbp, rsp
  mov rdi, qword ptr [rbp + 16]        # to
  mov rsi, qword ptr [rbp + 24]        # from
  mov rcx, qword ptr [rbp + 32]        # how many
.L14:
  cmp rcx, 8
  jb .L15
  sub rcx, 8
  mov rax, qword ptr [rsi + rcx]
  mov qword ptr [rdi + rcx], rax
  jmp .L14
.L15:
  test rcx, rcx
  je .L16
  sub rcx, 1
  movzx eax, byte ptr [rsi + rcx]
  mov byte ptr [rdi + rcx], al
  jmp .L15
.L16:
  lea rsp, [rbp]
  pop rbp
  ret

# A stub gives Windows its first four arguments",
    ),
    (
        "raw.s",
        "# +640: the text that the buffer goes to, or 0\n",
        "# +640: the text that the buffer goes to, or 0\n  .zero 120\n",
    ),
];

/// `text` with the changes for the file `path`.
fn changed(changes: &[Change], path: &str, mut text: String) -> String {
    for (_, old, new) in changes.iter().filter(|c| c.0 == path) {
        assert_eq!(text.matches(old).count(), 1, "{path}: {old}");
        text = text.replace(old, new);
    }
    text
}

/// The runtime's IR with lists, and with the probes if `probes` says so. `change` gets each of its files after that.
pub fn runtime(probes: bool, change: &dyn Fn(&str, String) -> String) -> String {
    let read = |path: &str| {
        let text = match path {
            "free.efe" => text(&file("lists/free.efe")),
            "machine.efe" => text(&file("lists/machine.efe")),
            _ => text(&repository().join("runtime").join(path)),
        };
        let mut text = changed(RUNTIME, path, text);
        if probes || path == "print.efe" {
            text = changed(PROBES, path, text);
        }
        change(path, text)
    };
    ir(&read("runtime.efe"), &read)
}

/// For each program its assembly text, from a backend that knows lists.
pub fn compile_with(runtime: &str, programs: &[Program]) -> Vec<String> {
    static TOOL: OnceLock<Module> = OnceLock::new();
    let tool = TOOL.get_or_init(|| {
        let read = |path: &str| {
            let text = text(&repository().join("compiler").join(path));
            changed(COMPILER, path, text)
        };
        lower(&text(&file("tools/compile.efe")), &read).0
    });
    let raw = changed(ASSEMBLY, "raw.s", super::raw());
    let mut args = vec![runtime.to_owned(), raw];
    for p in programs {
        args.extend([p.path.clone(), p.ir.clone(), p.frames.clone()]);
        args.push(p.files.len().to_string());
        for (label, text) in &p.files {
            args.extend([label.clone(), text.clone()]);
        }
    }
    let got = results(tool, &args);
    assert_eq!(got.len(), programs.len());
    got.into_iter()
        .map(|g| {
            assert!(!g.starts_with("error: "), "{g}");
            let (_, text) = g.split_once('\n').expect("a number and a text");
            text.strip_suffix('\n').expect("a line").to_owned()
        })
        .collect()
}
