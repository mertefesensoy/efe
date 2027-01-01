//! The runtime with objects, before the backend has the functions of `raw` that it needs.
//!
//! `runtime/memory.efe`, `joined.efe`, `free.efe` and `texts.efe` make and free texts. They call `raw.fresh`,
//! `raw.drop` and others that the backend's tables don't have yet. **So this module adds them, for the tests
//! alone:** `COMPILER` and `RUNTIME` hold each line that changes, and `COUNT` the new file of the backend. When
//! the backend and the runtime have them, the lists here are empty and go away.

use std::sync::OnceLock;

use efe_ir::Module;

use super::{Program, file, ir, lower, repository, results, scan, text};

/// A file, what stands in it once, and what stands there instead.
type Change = (&'static str, &'static str, &'static str);

const COMPILER: &[Change] = &[
    // What generated code will call.
    (
        "backend/calls.efe",
        "    Row(name: \"fail.internal\", args: [\"u64\"], result: \"()\"),\n",
        "    Row(name: \"parse.boolean\", args: [\"u64\"], result: \"bool\"),
    Row(name: \"parse.whole\", args: [\"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"parse.float\", args: [\"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"format.whole\", args: [\"u64\", \"u64\", \"u64\"], result: \"()\"),
    Row(name: \"format.float\", args: [\"u64\", \"u64\", \"u64\"], result: \"()\"),
    Row(name: \"strings.equal\", args: [\"u64\", \"u64\"], result: \"bool\"),
    Row(name: \"strings.less\", args: [\"u64\", \"u64\"], result: \"bool\"),
    Row(name: \"offsets.byte\", args: [\"u64\", \"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"texts.join\", args: [\"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"texts.slice\", args: [\"u64\", \"u64\", \"u64\", \"u64\", \"u64\"], result: \"u64\"),
    Row(name: \"texts.begin\", args: [], result: \"()\"),
    Row(name: \"texts.end\", args: [], result: \"u64\"),
    Row(name: \"texts.padded\", args: [\"u64\", \"u64\", \"bool\"], result: \"u64\"),
    Row(name: \"fail.internal\", args: [\"u64\"], result: \"()\"),
",
    ),
    (
        "backend/calls.efe",
        "    /// A call of the function with this name in `raw.s`, with the arguments on the stack.\n    Call(name: str),\n",
        "    /// A call of the function with this name in `raw.s`, with the arguments on the stack.\n    Call(name: str),\n    /// What `count.efe` prints under this name.\n    Count(name: str),\n",
    ),
    (
        "backend/calls.efe",
        "    store(\"store8\", \"mov byte ptr [rax], cl\"),\n",
        "    store(\"store8\", \"mov byte ptr [rax], cl\"),\n    store(\"store16\", \"mov word ptr [rax], cx\"),\n",
    ),
    (
        "backend/calls.efe",
        "    address(\"places\", \"lea rax, [rip + places.0]\"),\n",
        "    address(\"letters\", \"lea rax, [rip + rt.raw.letters]\"),\n    address(\"pool\", \"lea rax, [rip + rt.raw.pool]\"),\n    address(\"places\", \"lea rax, [rip + places.0]\"),\n",
    ),
    (
        "backend/calls.efe",
        "    stub(\"exit\", [\"u64\"], \"()\"),\n",
        "    stub(\"exit\", [\"u64\"], \"()\"),
    stub(\"is_console\", [\"u64\"], \"u64\"),
    stub(\"write_console\", [\"u64\", \"u64\", \"u64\"], \"i64\"),
    stub(\"virtual_alloc\", [\"u64\"], \"u64\"),
    stub(\"virtual_free\", [\"u64\"], \"()\"),
    // A `str` has the only type node so far.
    Replaced(row: Row(name: \"raw.node\", args: [\"str\"], result: \"u64\"), by: Raw.Code(lines: \"  lea rax, [rip + type.str]\\n\")),
    counting(\"fresh\", [\"u64\", \"u64\", \"u64\"], \"()\"),
    counting(\"keep\", [\"u64\"], \"()\"),
    counting(\"drop\", [\"u64\"], \"()\"),
    counting(\"sole\", [\"u64\"], \"bool\"),
",
    ),
    (
        "backend/calls.efe",
        "/// True for a function of the module `raw`.",
        "fn counting(name: str, args: list[str], result: str) -> Replaced {
    Replaced(row: Row(name: \"raw.\" + name, args: args, result: result), by: Raw.Count(name: name))
}

/// True for a function of the module `raw`.",
    ),
    (
        "backend/addresses.efe",
        "    Files(plain: [\"output\", \"report\"], numbers: [], fresh: [], free: [], frame: [\"report\"])\n",
        "    Files(plain: [\"memory\", \"output\", \"report\"], numbers: [], fresh: [\"memory\"], free: [], frame: [\"report\"])\n",
    ),
    (
        "backend/addresses.efe",
        "    other(\"std_handle\", Home.Any),",
        "    other(\"letters\", Home.Any), other(\"pool\", Home.Any), other(\"is_console\", Home.Any),\n    other(\"std_handle\", Home.Any),",
    ),
    ("backend/body.efe", "import backend.convert", "import backend.count;\nimport backend.convert"),
    (
        "backend/body.efe",
        "                    table.Raw.Call(name: stub) => state.store(state.call(s, stub, args), o),\n",
        "                    table.Raw.Call(name: stub) => state.store(state.call(s, stub, args), o),\n                    table.Raw.Count(name: what) => state.store(count.printed(s, what, args), o),\n",
    ),
    (
        "backend/program.efe",
        "                        calls.Raw.Call(name: stub) => { out = push(out, stub); }\n",
        "                        calls.Raw.Call(name: stub) => { out = push(out, stub); }\n                        calls.Raw.Count(name: what) => { if what == \"drop\" { out = push(out, \"rt.free.object\"); } }\n",
    ),
    (
        "backend/data.efe",
        "    let mut places: list[str] = [];\n",
        "    // The type node of `str` (section 4): an object of kind 3 that says nothing more.
    out = out + \".p2align 4\\ntype.str:\\n  .long 0, 3\\n  .quad 0, 0, 0\\n\";
    let mut places: list[str] = [];\n",
    ),
];

/// `compiler/backend/count.efe`, as far as texts need it.
const COUNT: &str = "\
// Every change of an object's count (`backend.md`, section 6). **Nothing else prints an instruction that reads
// or writes the first 4 bytes of an object.** A count of 0 or less is that of a constant, and never changes.

import backend.state;
import ir.module as m;

/// Adds what the function `what` of `raw` does with the object that is the first of `args`. What it gives is in
/// `rax`.
pub fn printed(s0: state.State, what: str, args: list[m.ValueId]) -> state.State {
    let mut s = s0;
    s.code = s.code + state.load(\"rax\", s.values[args[0].n]);
    if what == \"fresh\" {
        s.code = s.code + state.load(\"rcx\", s.values[args[1].n]) + state.load(\"rdx\", s.values[args[2].n])
            + \"  mov dword ptr [rax], 1   # count\\n  mov dword ptr [rax + 4], ecx\\n  mov qword ptr [rax + 8], rdx\\n\";
        return s;
    }
    if what == \"sole\" {
        s.code = s.code + \"  cmp dword ptr [rax], 1   # count\\n  sete al\\n  movzx eax, al\\n\";
        return s;
    }
    let after = f\".L{s.out.label}\";
    s.out.label = s.out.label + 1;
    if what == \"keep\" {
        s.code = s.code + f\"  cmp dword ptr [rax], 0   # count\\n  jle {after}\\n  add dword ptr [rax], 1   # count\\n{after}:\\n\";
        return s;
    }
    // `drop`: one holder less. At 0 the object is freed.
    s = state.calling(s, \"rt.free.object\", 1);
    s.code = s.code + f\"  cmp dword ptr [rax], 0   # count\\n  jle {after}\\n  sub dword ptr [rax], 1   # count\\n\"
        + f\"  jne {after}\\n  mov qword ptr [rsp], rax\\n  call rt.free.object\\n{after}:\\n\";
    s
}
";

const RUNTIME: &[Change] = &[
    (
        "raw.efe",
        "/// The runtime's variables, and the buffer",
        "/// The lowest two bytes of `v`.
pub fn store16(at: u64, v: u64) { }

/// An object of `bytes` bytes gets a count of 1, this tag and this type node. Only `memory` may ask for it.
pub fn fresh(p: u64, tag: u64, node: u64) { }

/// One holder more. A constant counts none.
pub fn keep(p: u64) { }

/// One holder less. Without any, the object is freed.
pub fn drop(p: u64) { }

/// Whether the object has one holder, so that it may be changed in place. A constant has none.
pub fn sole(p: u64) -> bool { false }

/// The type node of the type that the constant `s` names.
pub fn node(s: str) -> u64 { 0 }

/// The places of the free blocks (`memory.efe`), and the block for letters in UTF-16 (`output.efe`).
pub fn pool() -> u64 { 0 }
pub fn letters() -> u64 { 0 }

/// Memory from Windows, or 0, and the way back.
pub fn virtual_alloc(bytes: u64) -> u64 { 0 }
pub fn virtual_free(at: u64) { }

/// 1 if the handle is a console, and else 0.
pub fn is_console(handle: u64) -> u64 { 0 }

/// Like `write_file`, for units of UTF-16 and a console.
pub fn write_console(handle: u64, at: u64, units: u64) -> i64 { 0 }

/// The runtime's variables, and the buffer",
    ),
    ("runtime.efe", "import start;\n", "import free;\nimport start;\nimport texts;\n"),
    (
        "output.efe",
        "//     +56   0 until",
        "//     +48   1 if the handle at +24 is a console, which gets UTF-16\n//     +56   0 until",
    ),
    (
        "output.efe",
        "(`shortest.efe`, `parse.efe`)\n",
        "(`shortest.efe`, `parse.efe`)\n//     +640  0, or the text that the buffer goes to, or 1 if there was no memory for it\n",
    ),
    ("output.efe", "import raw;\n", "import joined;\nimport letters;\nimport raw;\n"),
    (
        "output.efe",
        "pub fn to_stdout(handle: u64) {
    raw.store64(raw.state() + 16, handle);
    raw.store64(raw.state() + 24, handle);
}
",
        "pub fn to_stdout(handle: u64) {
    raw.store64(raw.state() + 16, handle);
    to_handle(handle);
}

fn to_handle(handle: u64) {
    raw.store64(raw.state() + 24, handle);
    raw.store64(raw.state() + 48, raw.is_console(handle));
}

/// From here on the buffer goes to a new text, until `collected` gives it back. It is empty before, since each
/// `print` has all of its values first.
pub fn collect() {
    raw.store64(raw.state() + 640, raw.text(\"\"));
}

/// The text, or 0 if there was no memory for it.
pub fn collected() -> u64 {
    flush();
    let s = raw.load64(raw.state() + 640);
    raw.store64(raw.state() + 640, 0);
    if s == 1 { 0 } else { s }
}
",
    ),
    (
        "output.efe",
        "pub fn to_stderr() {
    flush();
",
        "pub fn to_stderr() {
    // Nobody sees a text that isn't finished.
    if raw.load64(raw.state() + 640) != 0 {
        raw.store64(raw.state() + 640, 0);
        raw.store64(raw.state() + 32, 0);
    }
    flush();
    raw.store64(raw.state() + 32, 0);
",
    ),
    (
        "output.efe",
        "    raw.store64(raw.state() + 24, raw.std_handle(-12));\n",
        "    to_handle(raw.std_handle(-12));\n",
    ),
    (
        "output.efe",
        "/// Writes the buffer, and empties it. If stdout can't be written, that may end the program.
pub fn flush() {
    let n = raw.load64(raw.state() + 32);
",
        "/// Writes the buffer, and empties it. If stdout can't be written, that may end the program. For a console, up
/// to 3 bytes of a letter that isn't complete yet stay in it.
pub fn flush() {
    let n = raw.load64(raw.state() + 32);
    let collects = raw.load64(raw.state() + 640);
    if collects != 0 {
        raw.store64(raw.state() + 32, 0);
        if collects != 1 {
            let s = joined.grow(collects, raw.plain(raw.buffer()), n);
            raw.store64(raw.state() + 640, if s == 0 { 1 } else { s });
        }
        return;
    }
",
    ),
    (
        "output.efe",
        "    let got = write_all(raw.load64(raw.state() + 24), raw.buffer(), n);
",
        "    let mut got: i64 = 1;
    if raw.load64(raw.state() + 48) == 0 {
        got = write_all(raw.load64(raw.state() + 24), raw.buffer(), n);
    } else {
        let end = complete(n);
        got = write_letters(raw.load64(raw.state() + 24), raw.buffer(), end);
        raw.copy(raw.plain(raw.buffer()), raw.plain(raw.buffer()) + end, n - end);
        raw.store64(raw.state() + 32, n - end);
    }
",
    ),
    (
        "output.efe",
        "/// How many bytes the buffer holds. There is room for at least one more.
fn used() -> u64 {
    let n = raw.load64(raw.state() + 32);
    if n < 65536 {
        return n;
    }
    flush();
    0
}
",
        "/// How many of the first `n` bytes of the buffer are complete letters.
fn complete(n: u64) -> u64 {
    let mut start = n;
    while start > 0 && n - start < 4 {
        start = start - 1;
        let b = raw.load8(raw.plain(raw.buffer()) + start);
        if b < 0x80 || b > 0xBF {
            return if start + letters.size(b) > n { start } else { n };
        }
    }
    n
}

/// How many bytes the buffer holds. There is room for at least one more.
fn used() -> u64 {
    let n = raw.load64(raw.state() + 32);
    if n < 65536 {
        return n;
    }
    flush();
    raw.load64(raw.state() + 32)
}
",
    ),
    (
        "output.efe",
        "/// What becomes of a program whose stdout can't be written",
        "/// The same for a console, which gets UTF-16. The bytes are complete letters. They go out in pieces of at most
/// 8,192 bytes, and no byte becomes more than one unit, so the block has room for each.
fn write_letters(handle: u64, at: u64, n: u64) -> i64 {
    let mut done: u64 = 0;
    while done < n {
        let most = smaller(n, done + 8189);
        let mut units: u64 = 0;
        while done < most {
            let size = letters.size(raw.load8(raw.plain(at) + done));
            let mut c = letters.first(raw.load8(raw.plain(at) + done));
            let mut k: u64 = 1;
            while k < size {
                c = letters.add(c, raw.load8(raw.plain(at) + done + k));
                k = k + 1;
            }
            done = done + size;
            let pair = letters.units(c);
            raw.store16(raw.plain(raw.letters()) + units * 2, pair);
            units = units + 1;
            if pair > 65535 {
                raw.store16(raw.plain(raw.letters()) + units * 2, pair / 65536);
                units = units + 1;
            }
        }
        let mut sent: u64 = 0;
        while sent < units {
            let wrote = raw.write_console(handle, raw.plain(raw.letters()) + sent * 2, units - sent);
            if wrote <= 0 {
                return wrote;
            }
            sent = sent + u64(wrote);
        }
    }
    1
}

/// What becomes of a program whose stdout can't be written",
    ),
];

const ASSEMBLY: &[Change] = &[
    (
        "raw.s",
        "rt.raw.exit:\n",
        "# Memory from Windows, in whole pages that are all 0, or 0 if there is none.
rt.raw.virtual_alloc:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  xor ecx, ecx                         # anywhere
  mov rdx, qword ptr [rbp + 16]        # how many bytes
  mov r8d, 12288                       # MEM_RESERVE and MEM_COMMIT
  mov r9d, 4                           # PAGE_READWRITE: it never holds code
  call qword ptr [rip + __imp_VirtualAlloc]
  lea rsp, [rbp]
  pop rbp
  ret

rt.raw.virtual_free:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  mov rcx, qword ptr [rbp + 16]        # the address that virtual_alloc gave
  xor edx, edx                         # all of it
  mov r8d, 32768                       # MEM_RELEASE
  call qword ptr [rip + __imp_VirtualFree]
  lea rsp, [rbp]
  pop rbp
  ret

# 1 if the handle is a console, and else 0.
rt.raw.is_console:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  mov rcx, qword ptr [rbp + 16]        # the handle
  lea rdx, [rbp - 16]                  # where Windows puts the console's mode
  call qword ptr [rip + __imp_GetConsoleMode]
  cmp eax, 0                           # a BOOL has 32 bits
  je .L11
  mov eax, 1
.L11:
  lea rsp, [rbp]
  pop rbp
  ret

# Like write_file, for units of UTF-16 and a console.
rt.raw.write_console:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  mov rcx, qword ptr [rbp + 16]        # the console's handle
  mov rdx, qword ptr [rbp + 24]        # the address of the units
  mov r8, qword ptr [rbp + 32]         # how many, below 2^32
  lea r9, [rbp - 24]                   # where Windows puts how many it wrote
  mov qword ptr [rsp + 32], 0          # the fifth argument
  call qword ptr [rip + __imp_WriteConsoleW]
  cmp eax, 0
  je .L12
  mov eax, dword ptr [rbp - 24]
.L13:
  lea rsp, [rbp]
  pop rbp
  ret
.L12:
  call qword ptr [rip + __imp_GetLastError]
  mov eax, eax
  not rax                              # -1 less the error code
  jmp .L13

rt.raw.exit:\n",
    ),
    (
        "raw.s",
        "for a float and its text\n",
        "for a float and its text\n  .quad 0                              # +640: the text that the buffer goes to, or 0\n",
    ),
    (
        "raw.s",
        "rt.raw.buffer:\n  .zero 65536\n",
        "rt.raw.buffer:\n  .zero 65536\nrt.raw.letters:\n  .zero 16384                          # letters in UTF-16, for a console\nrt.raw.pool:\n  .zero 624                            # the free blocks (`memory.efe`)\n",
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

/// The runtime's IR with objects. `change` gets each of its files after that.
pub fn runtime(change: &dyn Fn(&str, String) -> String) -> String {
    let read = |path: &str| {
        let text = text(&repository().join("runtime").join(path));
        change(path, changed(RUNTIME, path, text))
    };
    ir(&read("runtime.efe"), &read)
}

/// `runtime/raw.s` with them.
pub fn raw() -> String {
    changed(ASSEMBLY, "raw.s", super::raw())
}

/// For each program its assembly text, from the backend that knows objects.
pub fn compile_with(runtime: &str, raw: &str, programs: &[Program]) -> Vec<String> {
    static TOOL: OnceLock<Module> = OnceLock::new();
    let tool = TOOL.get_or_init(|| {
        let read = |path: &str| {
            if path == "backend/count.efe" {
                return COUNT.to_owned();
            }
            changed(
                COMPILER,
                path,
                text(&repository().join("compiler").join(path)),
            )
        };
        lower(&text(&file("tools/compile.efe")), &read).0
    });
    let mut args = vec![runtime.to_owned(), raw.to_owned()];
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

/// What `build` checks of an assembly text, with the marks of `count.efe`.
pub fn well_formed(text: &str) {
    assert_eq!(scan::scan(text, &["count", "plain"]), Vec::<String>::new());
    assert_eq!(scan::ways(text), Vec::<String>::new());
}
