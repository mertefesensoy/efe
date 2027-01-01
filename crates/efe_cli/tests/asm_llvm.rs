//! The assembler written in Efe against LLVM's `llvm-mc`, byte for byte.
//!
//! LLVM is only a reference, and only in CI. The tests that need it are left out of a
//! normal run, and the workflow `.github/workflows/llvm-mc.yml` runs them. By hand, where
//! LLVM is installed:
//!
//! ```text
//! EFE_LLVM_MC=/usr/lib/llvm-22/bin/llvm-mc cargo test -p efe_cli --test asm_llvm -- --ignored
//! ```
//!
//! They never pass without comparing: a missing `llvm-mc`, another version than `VERSION`,
//! and a file without cases are failures.
//!
//! `EFE_ASM_SEED` and `EFE_ASM_FILES` give other random files.

mod asm_common;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use asm_common::{Random, assemble, cases, forms, golden, is_vex, kernel, setting, text, writers};

/// The version that the goldens rest on, which is also the LLVM inside rustc 1.95.0. Raise
/// it on purpose, together with the package in the workflow.
const VERSION: &str = "22.1.2";

/// What stands before each text of a file of cases.
const HEAD: &str = ".intel_syntax noprefix\n.text\n";

// ----- LLVM -----

/// `llvm-mc` in the pinned version. Anything else fails the test.
fn llvm_mc() -> PathBuf {
    let path = std::env::var_os("EFE_LLVM_MC").expect("EFE_LLVM_MC has to name llvm-mc");
    let path = PathBuf::from(path);
    let out = Command::new(&path)
        .arg("--version")
        .output()
        .unwrap_or_else(|e| panic!("run {}: {e}", path.display()));
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let found = version(&said);
    assert_eq!(found, Some(VERSION), "{} says {said}", path.display());
    println!("llvm-mc {VERSION}: {}", path.display());
    path
}

/// The version in what `llvm-mc --version` prints.
fn version(said: &str) -> Option<&str> {
    said.split_once("LLVM version ")?
        .1
        .split_whitespace()
        .next()
}

/// Only the pinned version is accepted, also beside one that begins like it.
#[test]
fn the_version_is_read_whole() {
    for (said, want) in [
        ("Ubuntu LLVM version 22.1.2\n  Optimized build.\n", true),
        ("LLVM (http://llvm.org/):\n  LLVM version 22.1.2", true),
        ("Ubuntu LLVM version 22.1.20\n", false),
        ("Ubuntu LLVM version 22.1.8\n", false),
        ("LLVM version 22.1.2git\n", false),
        ("llvm-mc 22.1.2\n", false),
        ("", false),
    ] {
        assert_eq!(version(said) == Some(VERSION), want, "{said:?}");
    }
}

/// What `llvm-mc` makes of a file: the bytes of a COFF object. An error fails the test,
/// since LLVM has to accept everything that the dialect allows.
fn coff(tool: &PathBuf, source: &str) -> Vec<u8> {
    let mut child = Command::new(tool)
        .args(["--triple=x86_64-pc-windows-msvc", "--filetype=obj"])
        .args(["-o", "-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start llvm-mc");
    let mut stdin = child.stdin.take().expect("its input");
    let out = std::thread::scope(|scope| {
        // Beside the reading, so that neither side waits for the other for ever.
        scope.spawn(move || {
            // If it stops early, its status and message say more than a broken pipe.
            let _ = stdin.write_all(source.as_bytes());
        });
        child.wait_with_output().expect("wait for llvm-mc")
    });
    assert!(
        out.status.success(),
        "llvm-mc refuses this:\n{source}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

// ----- Objects -----

/// What both assemblers have to agree on.
#[derive(Default, PartialEq)]
struct Object {
    /// The alignment, the size and the bytes of each section that isn't empty. `.bss` has
    /// a size only.
    sections: BTreeMap<String, (u64, usize, Vec<u8>)>,
    /// The section and the offset of each name that the file defines.
    symbols: BTreeMap<String, (String, usize)>,
    /// The names that it only uses.
    imports: BTreeSet<String>,
    /// Section, offset, kind and name, in order.
    relocs: BTreeSet<(String, usize, String, String)>,
}

const SECTIONS: [&str; 6] = [".text", ".rdata", ".data", ".bss", ".pdata", ".xdata"];

/// `N` bytes of `from` as a number, little-endian.
fn word<const N: usize>(from: &[u8], at: usize) -> usize {
    from[at..at + N]
        .iter()
        .rev()
        .fold(0, |n, &b| (n << 8) | usize::from(b))
}

/// The text up to the first zero byte.
fn name(from: &[u8]) -> String {
    let end = from.iter().position(|&b| b == 0).unwrap_or(from.len());
    String::from_utf8(from[..end].to_vec()).expect("a name in ASCII")
}

/// Reads a COFF object for x86-64.
fn read(o: &[u8]) -> Object {
    assert_eq!(word::<2>(o, 0), 0x8664, "an object for x86-64");
    let (count, table, symbols) = (word::<2>(o, 2), word::<4>(o, 8), word::<4>(o, 12));
    let strings = table + 18 * symbols;
    let first = 20 + word::<2>(o, 16);
    let mut object = Object::default();
    // By its number, the name of each section that is compared.
    let mut numbers = BTreeMap::new();
    for n in 0..count {
        let at = first + 40 * n;
        let (section, size) = (name(&o[at..at + 8]), word::<4>(o, at + 16));
        if size == 0 {
            continue;
        }
        assert!(SECTIONS.contains(&&*section), "the section {section}");
        let data = word::<4>(o, at + 20);
        let bytes = if section == ".bss" {
            Vec::new()
        } else {
            o[data..data + size].to_vec()
        };
        let align = 1 << (((word::<4>(o, at + 36) >> 20) & 15).max(1) - 1);
        let old = object
            .sections
            .insert(section.clone(), (align, size, bytes));
        assert!(old.is_none(), "two sections {section}");
        numbers.insert(n + 1, section);
    }
    // The names of the symbols by their index, which relocations use.
    let mut names = BTreeMap::new();
    let mut n = 0;
    while n < symbols {
        let at = table + 18 * n;
        let symbol = if word::<4>(o, at) == 0 {
            name(&o[strings + word::<4>(o, at + 4)..])
        } else {
            name(&o[at..at + 8])
        };
        let (value, section, more) = (word::<4>(o, at + 8), word::<2>(o, at + 12), o[at + 17]);
        // A symbol with more records is one that stands for a section.
        if more == 0 {
            if section == 0 {
                object.imports.insert(symbol.clone());
            } else if let Some(section) = numbers.get(&section) {
                let old = object
                    .symbols
                    .insert(symbol.clone(), (section.clone(), value));
                assert!(old.is_none(), "two symbols {symbol}");
            }
        }
        names.insert(n, symbol);
        n += 1 + usize::from(more);
    }
    for (n, section) in &numbers {
        let at = first + 40 * (n - 1);
        let (relocs, mut count) = (word::<4>(o, at + 24), word::<2>(o, at + 32));
        let mut from = 0;
        if word::<4>(o, at + 36) & 0x0100_0000 != 0 {
            // More than 65,534: the first one holds the count, with itself in it.
            (from, count) = (1, word::<4>(o, relocs));
        }
        for r in from..count {
            let at = relocs + 10 * r;
            let kind = match word::<2>(o, at + 8) {
                1 => "addr64",
                3 => "rva32",
                4 => "rel32",
                other => panic!("a relocation of kind {other}"),
            };
            let to = names[&word::<4>(o, at + 4)].clone();
            let new =
                object
                    .relocs
                    .insert((section.clone(), word::<4>(o, at), kind.to_owned(), to));
            assert!(new, "two equal relocations");
        }
    }
    object
}

/// Reads the text of an object as `object.text` writes it.
fn parse(text: &str) -> Object {
    assert!(text.starts_with("object 1\n"), "{text}");
    let mut object = Object::default();
    let mut section = String::new();
    let number = |s: &str| s.parse::<usize>().expect("a number");
    for line in text.lines().skip(1) {
        let words: Vec<&str> = line.split_whitespace().collect();
        if line.starts_with("  ") {
            let bytes = words
                .iter()
                .map(|b| u8::from_str_radix(b, 16).expect("a byte"));
            let to = object.sections.get_mut(&section).expect("a section");
            to.2.extend(bytes);
            continue;
        }
        match words[..] {
            ["section", name, "align", align, "size", size] => {
                section = name.to_owned();
                let new = (number(align) as u64, number(size), Vec::new());
                object.sections.insert(section.clone(), new);
            }
            ["symbol", name, section, at, ..] => {
                let place = (section.to_owned(), number(at));
                object.symbols.insert(name.to_owned(), place);
            }
            ["import", slot, ..] => {
                object.imports.insert(slot.to_owned());
            }
            ["reloc", section, at, kind, name, ..] => {
                object.relocs.insert((
                    section.to_owned(),
                    number(at),
                    kind.to_owned(),
                    name.to_owned(),
                ));
            }
            _ => panic!("the line `{line}` of an object"),
        }
    }
    object.sections.retain(|_, s| s.1 > 0);
    for (name, (_, size, bytes)) in &object.sections {
        let written = if name == ".bss" { 0 } else { *size };
        assert_eq!(bytes.len(), written, "the bytes of {name}");
    }
    object
}

/// The first difference between Efe's object and LLVM's, or nothing.
fn difference(efe: &Object, llvm: &Object) -> Option<String> {
    let names = |o: &Object| o.sections.keys().cloned().collect::<Vec<_>>();
    if names(efe) != names(llvm) {
        return Some(format!("sections {:?}, {:?}", names(efe), names(llvm)));
    }
    for (name, (align, size, bytes)) in &efe.sections {
        let (their_align, their_size, theirs) = &llvm.sections[name];
        // LLVM never gives these three less than 4.
        let least = if [".text", ".data", ".bss"].contains(&&**name) {
            4
        } else {
            1
        };
        if *their_align != (*align).max(least) {
            return Some(format!("{name}: align {align}, {their_align}"));
        }
        if let Some(at) = (0..bytes.len().min(theirs.len())).find(|&i| bytes[i] != theirs[i]) {
            let near = |b: &[u8]| {
                b[at.saturating_sub(4)..(at + 12).min(b.len())]
                    .iter()
                    .map(|b| format!("{b:02X} "))
                    .collect::<String>()
            };
            // The last name before it, to find the place in the text.
            let before = efe
                .symbols
                .iter()
                .filter(|(_, (s, o))| s == name && *o <= at)
                .max_by_key(|(_, (_, o))| *o)
                .map_or("the start".to_owned(), |(n, (_, o))| {
                    format!("{n} + {}", at - o)
                });
            return Some(format!(
                "{name}: byte {at}, {before}. From four bytes before it:\n  Efe  {}\n  LLVM {}",
                near(bytes),
                near(theirs)
            ));
        }
        if size != their_size {
            return Some(format!("{name}: size {size}, {their_size}"));
        }
    }
    fn apart<T: Ord + std::fmt::Debug>(
        what: &str,
        a: BTreeSet<T>,
        b: BTreeSet<T>,
    ) -> Option<String> {
        let (mine, theirs) = (a.difference(&b).next(), b.difference(&a).next());
        (mine.is_some() || theirs.is_some())
            .then(|| format!("{what}: only Efe {mine:?}, only LLVM {theirs:?}"))
    }
    apart(
        "symbols",
        efe.symbols.iter().collect(),
        llvm.symbols.iter().collect(),
    )
    .or_else(|| {
        apart(
            "imports",
            efe.imports.iter().collect(),
            llvm.imports.iter().collect(),
        )
    })
    .or_else(|| {
        apart(
            "relocations",
            efe.relocs.iter().collect(),
            llvm.relocs.iter().collect(),
        )
    })
}

/// The first section of Efe's object whose alignment isn't the largest `.p2align` that the
/// source has for it. LLVM's minimum of 4 would hide a wrong 1 or 2 in three sections.
fn misaligned(efe: &Object, source: &str) -> Option<String> {
    let mut largest: BTreeMap<&str, u64> = BTreeMap::new();
    let mut here = "";
    for line in source.lines() {
        let mut words = line.split([' ', '\t', ',', '#']).filter(|w| !w.is_empty());
        match (words.next(), words.next()) {
            (Some(section @ (".text" | ".data" | ".bss")), _) => here = section,
            (Some(".section"), Some(section)) => here = section,
            (Some(".p2align"), Some(log2)) => {
                let to = 1 << log2.parse::<u32>().expect("a power of two");
                let old = largest.entry(here).or_insert(1);
                *old = to.max(*old);
            }
            _ => {}
        }
    }
    efe.sections.iter().find_map(|(name, (align, _, _))| {
        let want = largest.get(&**name).copied().unwrap_or(1);
        (*align != want).then(|| format!("{name}: align {align}, but the text asks for {want}"))
    })
}

/// `f` of each item, on all processors, in the items' order.
fn each<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let part = items.len().div_ceil(workers).max(1);
    let out: Vec<R> = std::thread::scope(|scope| {
        let running: Vec<_> = items
            .chunks(part)
            .map(|chunk| scope.spawn(|| chunk.iter().map(&f).collect::<Vec<R>>()))
            .collect();
        running
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    assert_eq!(out.len(), items.len(), "a result for each item");
    out
}

/// Fails with the first ten differences.
fn report(count: usize, wrong: &[String]) {
    assert!(count > 0, "nothing was compared");
    let first = wrong.iter().take(10).cloned().collect::<Vec<_>>();
    assert!(
        wrong.is_empty(),
        "{} of {count} differ:\n{}",
        wrong.len(),
        first.join("\n")
    );
}

// ----- The comparisons -----

/// The files of cases that the ordinary tests hold the assembler to have LLVM's bytes and
/// relocations. Each case is a file of its own, so a wrong one can't move another.
#[test]
#[ignore = "needs llvm-mc 22.1.2, only in CI: .github/workflows/llvm-mc.yml runs it"]
fn cases_have_the_bytes_of_llvm() {
    let tool = llvm_mc();
    for file in ["integers.txt", "floats.txt", "vectors.txt", "functions.txt"] {
        let cases = cases(&golden(file));
        let wrong: Vec<String> = each(&cases, |(bytes, relocs, text)| {
            let object = read(&coff(
                &tool,
                &format!("{HEAD}{}\n", text.replace("\\n", "\n")),
            ));
            let code = object.sections.get(".text").map_or(&[][..], |s| &s.2);
            let code: Vec<String> = code.iter().map(|b| format!("{b:02X}")).collect();
            let found: Vec<String> = object
                .relocs
                .iter()
                .filter(|r| r.0 == ".text")
                .map(|(_, at, kind, name)| {
                    let kind = match &**kind {
                        "rva32" => "ADDR32NB".to_owned(),
                        other => other.to_uppercase(),
                    };
                    format!("{at}:{kind}:{name}")
                })
                .collect();
            let (code, found) = (code.join(" "), found.join(" "));
            ((&code, &found) != (bytes, relocs)).then(|| {
                format!("{file}: {text}\n  the file {bytes} {relocs}\n  LLVM     {code} {found}")
            })
        })
        .into_iter()
        .flatten()
        .collect();
        println!("{file}: {} cases, {} differ", cases.len(), wrong.len());
        report(cases.len(), &wrong);
    }
}

/// Every kind of line and spelling that the contract allows and that the other files here
/// don't have: blanks, numbers that count by their value, the largest local label, and
/// data. LLVM has to read each as the assembler does.
const SPELLINGS: &str = "\
# A comment, \"with a quote
.intel_syntax noprefix

\t.text # and one behind a statement
.p2align 4, 204
fn.a :
  mov\trax ,\trbx
  mov rax, qword ptr [-16]
  mov rax,qword ptr[rbx+rcx*0x8-0x10]
  lea rax, [ rip + str.1 - 1 ]
  mov eax, -0
  mov eax, 0xFfFfFfFf
  add rax, -0x80000000
  movabs rax, 18446744073709551615
  movabs rax, -9223372036854775808
  rep  movsb
.L9223372036854775807:
  je .L9223372036854775807
  jmp .L0
.L0 :
  ret
.data
.byte -128, 255, 0x7f
.short -32768, 65535
.long -2147483648, 4294967295
.quad -9223372036854775808, 18446744073709551615, 0
.quad fn.a
.rva fn.a + 1
.rva str.1 - 1
.quad str.1 + 0x2
.section .rdata,\"dr\"
.ascii \"\"
.ascii \"a\\\"\\\\\\n\\t\\r\\000\\303\\377 #,\"
str.1:
.zero 0
.byte 1, 2
.bss
.p2align 12
global.a:
.zero 5
";

/// An import's slot in every place that takes one.
const IMPORTS: &str = "\
.intel_syntax noprefix
.text
fn.a:
  lea rax, [rip + __imp_A]
  mov eax, dword ptr [rip + __imp_B]
  mov byte ptr [rip + __imp_C], 5
  jmp qword ptr [rip + __imp_D]
.data
.quad __imp_A
.rva __imp_E
.section .rdata,\"dr\"
.rva __imp_A
.section .xdata,\"dr\"
.rva __imp_F
.quad __imp_G
";

/// Every alignment from 1 to 4,096 in every section, with something of odd size before
/// each. The random files stop at 64.
fn alignments() -> String {
    let mut s = String::from(".intel_syntax noprefix\n");
    for (k, section) in SECTIONS.iter().enumerate() {
        s += &match *section {
            ".text" | ".data" | ".bss" => format!("{section}\n"),
            _ => format!(".section {section},\"dr\"\n"),
        };
        for log2 in 0..=12 {
            s += &match *section {
                ".text" => format!(".p2align {log2}, 0xcc\nfn.a{log2}:\n  ret\n"),
                ".bss" => format!(".p2align {log2}\nglobal.a{log2}:\n.zero 3\n"),
                _ => format!(".p2align {log2}\nstr.{k}.{log2}:\n.byte {log2}, 1, 2\n"),
            };
        }
    }
    s
}

/// Jumps, calls and addresses across 70,000 bytes of code, in both directions. In the
/// random files every distance inside `.text` fits 16 bits.
fn far() -> String {
    let code = "  movabs rax, 0\n".repeat(7_000);
    format!(
        "\
.intel_syntax noprefix
.text
fn.a:
  jmp .L1
  jne .L1
  call fn.b
  lea rax, [rip + fn.b + 1]
.L2:
{code}.L1:
  je .L2
  jmp .L2
  ret
fn.b:
  call fn.a
  cmp dword ptr [rip + fn.a + 3], 7
  lea rax, [rip + str.1]
  ret
.data
.quad fn.b
.section .rdata,\"dr\"
.zero 70000
str.1:
.quad str.1 - 70000
.rva fn.b
"
    )
}

/// Fails for each source whose object isn't LLVM's. `of` names a source in the error.
fn compare(tool: &PathBuf, sources: &[String], of: impl Fn(usize) -> String) {
    // The two at once, each on all processors.
    let parts: Vec<&[String]> = sources.chunks(4).collect();
    let (ours, theirs) = std::thread::scope(|scope| {
        let ours = scope.spawn(|| each(&parts, |part| assemble(part)));
        let theirs = each(sources, |source| read(&coff(tool, source)));
        (
            ours.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
            theirs,
        )
    });
    let ours: Vec<String> = ours.into_iter().flatten().collect();
    // `zip` would drop what one side has more, and the count below wouldn't show it.
    assert_eq!(ours.len(), sources.len(), "Efe's objects");
    assert_eq!(theirs.len(), sources.len(), "LLVM's objects");
    let wrong: Vec<String> = ours
        .into_iter()
        .zip(theirs)
        .enumerate()
        .filter_map(|(n, (ours, theirs))| {
            let why = if ours.starts_with("object 1\n") {
                let ours = parse(&ours);
                misaligned(&ours, &sources[n]).or_else(|| difference(&ours, &theirs))?
            } else {
                ours
            };
            Some(format!("{}: {why}", of(n)))
        })
        .collect();
    report(sources.len(), &wrong);
}

/// Both assemblers on whole files: the sections with their alignment, size and bytes, the
/// names, the imports and the relocations. `functions.txt` is here once more, because its
/// file of cases has only what stands in `.text`.
#[test]
#[ignore = "needs llvm-mc 22.1.2, only in CI: .github/workflows/llvm-mc.yml runs it"]
fn whole_files_are_equal() {
    let tool = llvm_mc();
    let mut names = vec![
        "hello.s",
        "sections.s",
        "SPELLINGS",
        "IMPORTS",
        "alignments()",
        "far()",
        "kernel()",
    ];
    let mut sources = vec![
        text(&golden("text/hello.s")),
        text(&golden("whole/sections.s")),
        SPELLINGS.to_owned(),
        IMPORTS.to_owned(),
        alignments(),
        far(),
        kernel(),
    ];
    for name in ["pointers.s", "dump.s", "frames.s"] {
        names.push(name);
        sources.push(text(&writers(name)));
    }
    let functions = cases(&golden("functions.txt"));
    sources.extend(
        functions
            .iter()
            .map(|c| format!("{HEAD}{}\n", c.2.replace("\\n", "\n"))),
    );
    compare(&tool, &sources, |n| match names.get(n) {
        Some(name) => (*name).to_owned(),
        None => format!("functions.txt, {}", functions[n - names.len()].2),
    });
    println!("{} whole files", sources.len());
}

/// The comparison notices each kind of difference: Efe's assembler gets one text and LLVM
/// another, in which one thing has changed.
#[test]
#[ignore = "needs llvm-mc 22.1.2, only in CI: .github/workflows/llvm-mc.yml runs it"]
fn a_difference_is_noticed() {
    const SOURCE: &str = "\
.intel_syntax noprefix
.text
_start:
  call qword ptr [rip + __imp_A]
  lea rax, [rip + str.1]
  ret
.section .rdata,\"dr\"
str.1:
.byte 1
str.2:
.byte 2
.data
.rva str.1
.long 0
.bss
global.a:
.zero 8
";
    let tool = llvm_mc();
    let ours = parse(&assemble(&[SOURCE])[0]);
    assert_eq!(difference(&ours, &read(&coff(&tool, SOURCE))), None);
    for (from, to, what) in [
        (".byte 1\n", ".byte 3\n", ".rdata: byte 0"),
        ("ret\n", "ret\nret\n", ".text: size"),
        (".zero 8\n", ".zero 9\n", ".bss: size"),
        (
            "\"dr\"\nstr.1",
            "\"dr\"\n.p2align 1\nstr.1",
            ".rdata: align",
        ),
        (".bss\nglobal.a:\n.zero 8\n", "", "sections"),
        ("str.2:", "str.3:", "symbols"),
        (".byte 1\nstr.2:\n", "str.2:\n.byte 1\n", "symbols"),
        ("__imp_A", "__imp_B", "imports"),
        ("[rip + str.1]", "[rip + str.2]", "relocations"),
        (".rva str.1", ".rva str.2", "relocations"),
        (".rva str.1", ".long 0", "relocations"),
        // Only the kind differs, and then only the place.
        (".rva str.1\n.long 0\n", ".quad str.1\n", "relocations"),
        (
            ".rva str.1\n.long 0\n",
            ".long 0\n.rva str.1\n",
            "relocations",
        ),
        (".bss\n", ".bss\n.p2align 4\n", ".bss: align"),
    ] {
        assert_eq!(SOURCE.matches(from).count(), 1, "{from:?}");
        let changed = SOURCE.replace(from, to);
        let found = difference(&ours, &read(&coff(&tool, &changed)));
        assert!(
            found.as_ref().is_some_and(|f| f.starts_with(what)),
            "{from:?} -> {to:?}: {found:?}"
        );
    }
}

// ----- Random files -----

/// A register by its size and number, as the contract spells it.
fn register(bits: usize, n: usize) -> String {
    const OLD: [&str; 8] = ["ax", "cx", "dx", "bx", "sp", "bp", "si", "di"];
    let end = match bits {
        8 => "b",
        16 => "w",
        32 => "d",
        _ => "",
    };
    match (bits, n) {
        (_, 8..) => format!("r{n}{end}"),
        (8, 4..) => format!("{}l", OLD[n]),
        (8, _) => format!("{}l", &OLD[n][..1]),
        (16, _) => OLD[n].to_owned(),
        (32, _) => format!("e{}", OLD[n]),
        _ => format!("r{}", OLD[n]),
    }
}

/// The `xmm` or `ymm` register of the operand `place` of `form`, in the file of `seed`. Chance
/// alone left some out. Here each 16 files whose seeds begin at a multiple of 16 have all of
/// them there: an odd multiple of the seed, moved by an offset that these files share, takes
/// each value once. The offset is another one for each form, place and 16 files, so the
/// pairs vary. An instruction with VEX takes the registers 0 to 7 only, each of them twice.
fn vector(seed: u64, form: &str, place: usize) -> u64 {
    let key = form.bytes().fold(seed / 16 * 2 + place as u64, |key, b| {
        key.wrapping_mul(31).wrapping_add(b.into())
    });
    let offset = Random::new(key).below(16) as u64;
    ((seed % 16) * [1, 3, 5][place] + offset) % vectors(form)
}

/// How many `xmm` or `ymm` registers the operands of `form` can name.
fn vectors(form: &str) -> u64 {
    if is_vex(form) { 8 } else { 16 }
}

/// A number from `low` to `high`, often at an end or where an encoding changes, in decimal
/// or in hexadecimal.
fn number(r: &mut Random, low: i128, high: i128) -> String {
    const EDGES: [i128; 11] = [
        0,
        1,
        -1,
        127,
        128,
        -128,
        -129,
        255,
        256,
        i32::MAX as i128,
        i32::MIN as i128,
    ];
    let any = ((r.below(1 << 32) as i128) << 32) | r.below(1 << 32) as i128;
    let n = match r.below(4) {
        0 => low,
        1 => high,
        2 => r.pick(&EDGES).clamp(low, high),
        _ => low + any % (high - low + 1),
    };
    match (r.below(3), n) {
        (0, 0..) => format!("{n:#x}"),
        (0, _) => format!("-{:#x}", -n),
        _ => n.to_string(),
    }
}

/// ` + n` or ` - n`, for `n` from `low` to `high`, or nothing.
fn plus(r: &mut Random, low: i128, high: i128) -> String {
    if r.below(3) == 0 {
        return String::new();
    }
    let n = number(r, low, high);
    match n.strip_prefix('-') {
        Some(n) => format!(" - {n}"),
        None => format!(" + {n}"),
    }
}

/// How many zero bytes stand at the start of each section with data, so that a name there
/// can be used with this much taken from it.
const ROOM: i128 = 40;

/// What stands in one file: the names that may be used, with the bytes that are certain
/// to follow each.
struct Names {
    /// The seed of the file, for [`vector`].
    seed: u64,
    functions: usize,
    data: Vec<(String, i128)>,
}

impl Names {
    /// A name with an offset that stays inside its section.
    fn any(&self, r: &mut Random) -> String {
        if r.below(3) == 0 {
            // A function has a byte at least.
            return format!("fn.f{}{}", r.below(self.functions), plus(r, 0, 1));
        }
        let (name, size) = &self.data[r.below(self.data.len())];
        format!("{name}{}", plus(r, -ROOM, *size))
    }

    /// What stands in the brackets of an address that can name the first `count` registers.
    fn address(&self, r: &mut Random, count: usize) -> String {
        let (low, high) = (i128::from(i32::MIN), i128::from(i32::MAX));
        let mut index = r.below(count);
        if index == 4 {
            index = count - 4; // `rsp` is never one.
        }
        let index = format!("{}{}", register(64, index), r.pick(&["", "*2", "*4", "*8"]));
        let base = register(64, r.below(count));
        match r.below(8) {
            0 => number(r, low, high),
            1 | 2 => format!("rip + {}", self.any(r)),
            3 | 4 => format!("{base}{}", plus(r, low, high)),
            // Without a scale it would be a base.
            5 if index.contains('*') => format!("{index}{}", plus(r, low, high)),
            _ => format!("{base} + {index}{}", plus(r, low, high)),
        }
    }

    /// An instruction of the form `form` of the contract, with one of `labels` if it jumps.
    fn instruction(&self, r: &mut Random, form: &str, labels: &[usize]) -> String {
        let (name, operands) = form.split_once(" | ").expect("two parts");
        // The size of the instruction is that of its first operand.
        let bits = |o: &str| o[1..].parse::<usize>().ok();
        let first = operands.split(',').next().expect("a part");
        let width = if first == "-" { None } else { bits(first) };
        let shift = ["shl", "shr", "sar", "rol", "ror"].contains(&name);
        let vex = is_vex(form);
        let registers = if vex { 12 } else { 16 };
        let mut out = name.to_owned();
        for (n, operand) in operands.split(',').enumerate() {
            let text = match operand {
                "-" => break,
                "cl" => "cl".to_owned(),
                "name" => format!("fn.f{}", r.below(self.functions)),
                ".L" => format!(".L{}", r.pick(labels)),
                "[]" => format!("[{}]", self.address(r, registers)),
                "x" => format!("xmm{}", vector(self.seed, form, n)),
                "y" => format!("ymm{}", vector(self.seed, form, n)),
                "i" => {
                    // With VEX it is one byte, whatever the operands are.
                    let width = if vex { 8 } else { width.expect("a size") };
                    let (low, high) = match (name, width) {
                        ("vpslld" | "vpsrld", _) => (0, 31),
                        _ if shift => (0, width as i128 - 1),
                        ("movabs", _) => (i128::from(i64::MIN), i128::from(u64::MAX)),
                        (_, 64) => (i128::from(i32::MIN), i128::from(i32::MAX)),
                        _ => (-(1 << (width - 1)), (1 << width) - 1),
                    };
                    number(r, low, high)
                }
                "m64" if r.below(6) == 0 => {
                    format!("qword ptr [rip + __imp_F{}]", r.below(5))
                }
                _ if operand.starts_with('m') => {
                    let size = match bits(operand).expect("a size") {
                        8 => "byte",
                        16 => "word",
                        32 => "dword",
                        64 => "qword",
                        128 => "xmmword",
                        256 => "ymmword",
                        other => panic!("an address of {other} bits"),
                    };
                    format!("{size} ptr [{}]", self.address(r, registers))
                }
                _ if operand.starts_with('r') => {
                    register(bits(operand).expect("a size"), r.below(16))
                }
                other => panic!("the operand {other} of {form}"),
            };
            out.push_str(if n == 0 { " " } else { ", " });
            out.push_str(&text);
        }
        out
    }
}

/// A file that has each of `forms` once, in functions with jumps between their local
/// labels, and data in three sections among them. The same seed gives the same file on
/// every system.
fn random_file(seed: u64, forms: &[String]) -> String {
    let mut random = Random::new(seed);
    let r = &mut random;
    let mut forms: Vec<&String> = forms.iter().collect();
    for i in (1..forms.len()).rev() {
        forms.swap(i, r.below(i + 1));
    }
    let mut functions: Vec<Vec<&String>> = Vec::new();
    let mut rest = &forms[..];
    while !rest.is_empty() {
        let most = r.pick(&[4, 30, 90]);
        let (now, later) = rest.split_at((1 + r.below(most)).min(rest.len()));
        functions.push(now.to_vec());
        rest = later;
    }

    // The data first, since the code uses its names.
    const WITH_DATA: [&str; 3] = [".section .rdata,\"dr\"", ".data", ".bss"];
    let mut names = Names {
        seed,
        functions: functions.len(),
        data: Vec::new(),
    };
    let mut data = Vec::new();
    for n in 0..24 {
        let section = WITH_DATA[n % 3];
        let mut lines = format!("{section}\n");
        if n < 3 {
            lines.push_str(&format!(".zero {ROOM}\n"));
        }
        if r.below(2) == 0 {
            lines.push_str(&format!(".p2align {}\n", r.below(7)));
        }
        let name = format!("{}.{n}", if section == ".bss" { "global" } else { "str" });
        lines.push_str(&format!("{name}:\n"));
        let mut size = 0;
        for _ in 0..r.below(5) {
            let kind = if section == ".bss" || names.data.is_empty() {
                0
            } else {
                r.below(5)
            };
            let (line, bytes) = match kind {
                0 => {
                    let zeros = r.below(50);
                    (format!(".zero {zeros}"), zeros)
                }
                1 => (format!(".quad {}", names.any(r)), 8),
                2 => (format!(".rva {}", names.any(r)), 4),
                3 => {
                    let (word, bytes) =
                        r.pick(&[(".byte", 1), (".short", 2), (".long", 4), (".quad", 8)]);
                    let bits = 8 * bytes;
                    let (low, high) = (-(1_i128 << (bits - 1)), (1_i128 << bits) - 1);
                    let (a, b) = (number(r, low, high), number(r, low, high));
                    (format!("{word} {a}, {b}"), 2 * bytes)
                }
                _ => {
                    const PIECES: [&str; 10] = [
                        "a", " ", "#", "\\\"", "\\\\", "\\n", "\\t", "\\r", "\\000", "\\303",
                    ];
                    let count = r.below(9);
                    let text: String = (0..count).map(|_| r.pick(&PIECES)).collect();
                    (format!(".ascii \"{text}\""), count)
                }
            };
            lines.push_str(&line);
            lines.push('\n');
            size += bytes as i128;
        }
        names.data.push((name, size));
        data.push(lines);
    }

    let mut out = String::from(".intel_syntax noprefix\n.text\n");
    let mut data = data.into_iter();
    let mut label = 0;
    let count = functions.len();
    for (n, forms) in functions.iter().enumerate() {
        if r.below(2) == 0 {
            out.push_str(&format!(".p2align {}, 0xcc\n", r.below(7)));
        }
        out.push_str(&format!("fn.f{n}:\n"));
        let labels: Vec<usize> = (0..1 + r.below(6)).map(|k| label + k).collect();
        label += labels.len();
        let mut lines: Vec<String> = forms
            .iter()
            .map(|form| format!("  {}", names.instruction(r, form, &labels)))
            .collect();
        for l in labels {
            lines.insert(r.below(lines.len() + 1), format!(".L{l}:"));
        }
        for line in lines {
            out.push_str(&line);
            out.push('\n');
        }
        // Some of the data between functions, and the rest behind the last one.
        let now = if n + 1 == count { 24 } else { r.below(3) };
        for lines in data.by_ref().take(now) {
            out.push_str(&lines);
        }
        out.push_str(".text\n");
    }
    out
}

/// The forms of the contract.
fn named() -> Vec<String> {
    forms(&text(&golden("forms.txt"))).into_iter().collect()
}

/// The assembler accepts a random file, and the comparison can read its object. So the
/// files stay good where there is no LLVM.
#[test]
fn a_random_file_is_accepted() {
    let source = random_file(1, &named());
    let object = &assemble(&[&source])[0];
    assert!(object.starts_with("object 1\n"), "{object}\n{source}");
    let object = parse(object);
    assert_eq!(object.sections.len(), 4);
    assert!(object.relocs.len() > 50 && !object.imports.is_empty());
}

/// The files that CI compares have each of `xmm0` to `xmm15` in every place of every form
/// that takes one, and with VEX each of `xmm0` to `xmm7` or `ymm0` to `ymm7`.
#[test]
fn the_random_files_have_every_vector_register() {
    let forms = named();
    let mut found = BTreeSet::new();
    for n in 0..FILES {
        for line in random_file(SEED + n, &forms).lines() {
            let line = line.trim();
            let Some((name, operands)) = line.split_once(' ') else {
                continue;
            };
            let operands: Vec<&str> = operands.split(", ").collect();
            let kinds: Vec<&str> = operands
                .iter()
                .map(|o| match o {
                    _ if o.starts_with("xmmword ptr") => "m128",
                    _ if o.starts_with("ymmword ptr") => "m256",
                    _ if o.starts_with("dword ptr") => "m32",
                    _ if o.starts_with("qword ptr") => "m64",
                    _ if o.starts_with("xmm") => "x",
                    _ if o.starts_with("ymm") => "y",
                    _ if o.starts_with(|c: char| c == '-' || c.is_ascii_digit()) => "i",
                    _ if (0..16).any(|n| register(32, n) == **o) => "r32",
                    _ => "r64",
                })
                .collect();
            let form = format!("{name} | {}", kinds.join(","));
            for (place, operand) in operands.iter().enumerate() {
                if ["x", "y"].contains(&kinds[place]) {
                    found.insert((form.clone(), place, operand[3..].to_owned()));
                }
            }
        }
    }
    let mut count = 0;
    for form in &forms {
        let operands = form.split(" | ").nth(1).expect("operands");
        let vector = |o: &str| ["x", "y"].contains(&o);
        for (place, _) in operands.split(',').enumerate().filter(|(_, o)| vector(o)) {
            count += 1;
            for n in 0..vectors(form) {
                let register = (form.clone(), place, n.to_string());
                assert!(found.contains(&register), "{register:?}");
            }
        }
    }
    // 62 for the forms with one float, 20 for the other SSE forms and 98 for those with VEX.
    assert_eq!(count, 180);
}

/// The seed and the number of the random files, unless the environment says otherwise.
const SEED: u64 = 20_261_226;
const FILES: u64 = 40;

/// Both assemblers on generated files, each with every form of the contract.
#[test]
#[ignore = "needs llvm-mc 22.1.2, only in CI: .github/workflows/llvm-mc.yml runs it"]
fn random_files_are_equal() {
    let tool = llvm_mc();
    let seed = setting("EFE_ASM_SEED", SEED);
    let count = setting("EFE_ASM_FILES", FILES);
    let forms = named();
    let sources: Vec<String> = (0..count)
        .map(|n| random_file(seed.wrapping_add(n), &forms))
        .collect();
    let lines: usize = sources.iter().map(|s| s.lines().count()).sum();
    println!("{count} random files from the seed {seed}, {lines} lines");
    compare(&tool, &sources, |n| {
        format!(
            "the file of EFE_ASM_SEED={} EFE_ASM_FILES=1",
            seed + n as u64
        )
    });
}
