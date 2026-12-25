//! The executable writer in Efe, `compiler/pe/`, through its driver
//! `compiler/pe_check.efe`.
//!
//! Every system checks the bytes: `pe_image` reads the program without any help from
//! the writer, and [`matches`] compares what it finds with the object. Only Windows
//! runs the programs, from Cargo's own folder for tests, `target/tmp`.
//!
//! Two tests make their own objects. `EFE_PEFUZZ` sets how many (24 by default, and twice
//! as many changed texts), `EFE_PEFUZZ_SEED` the seed: `$env:EFE_PEFUZZ = "2000";
//! cargo test --release -p efe_cli --test pe_writer fuzz -- --nocapture`. The seed can't be 0,
//! from which this kind of generator makes nothing but zeros.

mod pe_image;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use efe_interp::{Options, Stop};
use efe_ir::Module;

/// The contract's shared example, which prints `Hello, Efe!` and exits with 42.
const HELLO: &str = include_str!("pe_files/hello.obj.txt");
/// Prints the lines of a table that it reaches through absolute addresses only. Its text
/// is in `pointers.s`, like those of the next two in `frames.s` and `dump.s`.
const POINTERS: &str = include_str!("pe_files/pointers.obj.txt");
/// Lets Windows walk its stack by its unwind tables. It has every kind of section.
const FRAMES: &str = include_str!("pe_files/frames.obj.txt");
/// Writes its own memory. [`dumping`] adds sections to it.
const DUMP: &str = include_str!("pe_files/dump.obj.txt");

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

// ----- Running the writer -----

/// The writer's modules, each after the ones it imports.
const MODULES: &[&str] = &[
    "object",
    "pe/buffer",
    "pe/bases",
    "pe/functions",
    "pe/imports",
    "pe/write",
    "pe/read",
];

fn source(name: &str) -> String {
    let path = root().join(format!("compiler/{name}.efe"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// The program `entry`, which can import the writer's modules.
fn compile(entry: &str) -> Module {
    let mut sources = efe_resolve::Sources::default();
    for name in MODULES {
        let module = Some(name.replace('/', "."));
        sources.push(module, format!("{name}.efe"), &source(name));
    }
    sources.push(None, "entry.efe".to_owned(), entry);
    let parsed = sources.parse();
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let resolved = efe_resolve::resolve_sources(sources.text(), &parsed.file, &sources, None);
    assert!(!resolved.has_errors(), "{:#?}", resolved.diagnostics);
    let checked = efe_check::check_sources(sources.text(), &parsed.file, &resolved, &sources);
    assert!(!checked.has_errors(), "{:#?}", checked.diagnostics);
    let module =
        efe_ir::lower_sources(&sources, &parsed.file, &resolved, &checked).expect("it lowers");
    let broken = efe_ir::verify(&module);
    assert!(broken.is_empty(), "{broken:#?}");
    module
}

fn driver() -> &'static Module {
    static DRIVER: OnceLock<Module> = OnceLock::new();
    DRIVER.get_or_init(|| compile(&source("pe_check")))
}

/// Runs `f` on a thread as large as `efe run`'s.
fn on_large_stack(f: impl FnOnce() + Send) {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, f)
            .expect("spawn a worker");
        if let Err(panic) = worker.join() {
            std::panic::resume_unwind(panic);
        }
    });
}

/// What `program` prints, or the error it returns. Any other end than those two
/// fails the test: no input may cause one.
fn run(program: &Module, args: &[&str]) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let mut out = Vec::new();
    match efe_interp::run_with_args(program, &args, &mut out, &Options::default()) {
        Ok(end) => match end.error {
            None => Ok(String::from_utf8(out).expect("the output is text")),
            Some(e) => Err(e),
        },
        Err(Stop::Error(e)) => panic!("the writer itself stopped: {}", e.message),
        Err(other) => panic!("unexpected stop: {other:?}"),
    }
}

/// A folder of one test's own in `target/tmp`, with a number, so that two tests can't share
/// one by having the same `tag`. It is removed at the end, unless the test fails: then what it
/// wrote is worth a look.
struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("pe_{}_{number}_{tag}", std::process::id());
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        std::fs::create_dir_all(&path).expect("make a folder");
        Self(path)
    }

    fn file(&self, name: &str) -> String {
        let path = self.0.join(name);
        path.to_str().expect("a UTF-8 path").to_owned()
    }

    /// The program for the object `text`, or the error, without the folder in it.
    fn write(&self, text: &str) -> Result<Vec<u8>, String> {
        let (input, output) = (self.file("in.txt"), self.file("out.exe"));
        std::fs::write(&input, text).expect("write the object");
        let _ = std::fs::remove_file(&output);
        match run(driver(), &[&input, &output]) {
            Ok(printed) => {
                assert_eq!(printed, "", "the driver prints nothing");
                Ok(std::fs::read(&output).expect("read the program"))
            }
            Err(e) => {
                assert!(!Path::new(&output).exists(), "an error left a file: {e}");
                let rest = e.strip_prefix(&input);
                Err(rest
                    .unwrap_or_else(|| panic!("no file named: {e}"))
                    .to_owned())
            }
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

// ----- What a program must be -----

/// An object, read from its text by this test's own means.
struct Object {
    /// Name, alignment, size and bytes.
    sections: Vec<(String, usize, usize, Vec<u8>)>,
    symbols: Vec<(String, Place)>,
    /// Section, offset, kind and symbol.
    relocs: Vec<(String, usize, String, String)>,
}

enum Place {
    In(String, usize),
    Import(String, String),
}

/// Reads a text that the writer accepted, so its shape is right.
fn object(text: &str) -> Object {
    let mut o = Object {
        sections: Vec::new(),
        symbols: Vec::new(),
        relocs: Vec::new(),
    };
    let n = |word: &str| word.parse::<usize>().expect("a number");
    for line in text.lines().skip(1) {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[0] {
            "section" => {
                let head = (words[1].to_owned(), n(words[3]), n(words[5]), Vec::new());
                o.sections.push(head);
            }
            "symbol" => {
                let place = Place::In(words[2].to_owned(), n(words[3]));
                o.symbols.push((words[1].to_owned(), place));
            }
            "import" => {
                let place = Place::Import(words[2].to_owned(), words[3].to_owned());
                o.symbols.push((words[1].to_owned(), place));
            }
            "reloc" => o.relocs.push((
                words[1].to_owned(),
                n(words[2]),
                words[3].to_owned(),
                words[4].to_owned(),
            )),
            _ => {
                let bytes = words
                    .iter()
                    .map(|w| u8::from_str_radix(w, 16).expect("a byte"));
                let section = o.sections.last_mut().expect("a section before its bytes");
                section.3.extend(bytes);
            }
        }
    }
    o
}

/// An address that Windows could load a program at. Both halves differ from the
/// preferred one's.
const ELSEWHERE: u64 = 0x7FF6_1234_0000;

/// Checks `file` in every byte: that it is a sound program, that it holds `o` and
/// nothing else, and that every relocated field leads where the object says.
fn matches(o: &Object, file: &[u8]) -> Result<(), String> {
    let image = pe_image::check(file)?;
    let ensure = |ok: bool, why: &str| if ok { Ok(()) } else { Err(why.to_owned()) };

    // The imports, DLL by DLL in the order of their first function.
    let wanted: Vec<(&str, &str)> = o
        .symbols
        .iter()
        .filter_map(|(_, p)| match p {
            Place::Import(dll, name) => Some((dll.as_str(), name.as_str())),
            Place::In(..) => None,
        })
        .collect();
    let first = |dll: &str| wanted.iter().position(|(d, _)| *d == dll);
    let mut ordered = wanted.clone();
    ordered.sort_by_key(|(dll, _)| first(dll));
    let found = image.imports.iter();
    let found: Vec<_> = found.map(|i| (i.dll.as_str(), i.name.as_str())).collect();
    ensure(found == ordered, "the imports differ")?;

    // The sections: the object's, and an `.rdata` where only the imports need one.
    let own = |name: &str| o.sections.iter().find(|s| s.0 == name);
    let absolute = o.relocs.iter().filter(|r| r.2 == "addr64");
    let expected = [
        ".text", ".rdata", ".data", ".bss", ".pdata", ".xdata", ".reloc",
    ]
    .into_iter()
    .filter(|n| match *n {
        ".rdata" => own(n).is_some() || !wanted.is_empty(),
        ".reloc" => absolute.clone().count() > 0,
        _ => own(n).is_some(),
    });
    let names = image.sections.iter().map(|s| s.name.as_str());
    ensure(names.eq(expected), "the sections differ")?;
    ensure(
        image.stack_reserve == 64 << 20 && image.stack_commit == 4096,
        "the stack differs",
    )?;

    let address = |symbol: &str| -> i64 {
        let place = o.symbols.iter().find(|(n, _)| n == symbol);
        let at = match &place.expect("the symbol is there").1 {
            Place::In(section, offset) => {
                image.section(section).expect("just compared").rva + offset
            }
            Place::Import(dll, name) => {
                let mut all = image.imports.iter();
                let import = all.find(|i| i.dll == *dll && i.name == *name);
                import.expect("just compared").slot
            }
        };
        i64::try_from(at).expect("inside the program")
    };
    ensure(
        i64::try_from(image.entry) == Ok(address("_start")),
        "the entry differs",
    )?;

    // Each 4 bytes of the table of functions are one address.
    let fields = o.relocs.iter().filter(|r| r.0 == ".pdata");
    let fields = fields.map(|r| (r.1, r.2.as_str()));
    let size = own(".pdata").map_or(0, |s| s.2);
    ensure(
        fields.eq((0..size).step_by(4).map(|at| (at, "rva32"))),
        "a field of .pdata has no relocation of its own",
    )?;

    let place = |r: &(String, usize, String, String)| image.section(&r.0).map(|s| s.rva + r.1);
    let corrected: Option<Vec<usize>> = absolute.map(place).collect();
    ensure(
        corrected.as_ref() == Some(&image.addresses),
        "other fields are corrected than the object's addresses",
    )?;

    let memory = image.load(ELSEWHERE, |i| 0x7FFE_0000_0000 + i.slot as u64);
    for (name, align, size, bytes) in &o.sections {
        let s = image.section(name).expect("just compared");
        ensure(s.rva % align == 0, "a section isn't aligned")?;
        let mut want = bytes.clone();
        want.resize(*size, 0);
        for (_, offset, how, symbol) in o.relocs.iter().filter(|r| r.0 == *name) {
            if how == "addr64" {
                let field = &mut want[*offset..offset + 8];
                let addend = i64::from_le_bytes((&*field).try_into().expect("8 bytes"));
                let there = address(symbol) + addend;
                let value = ELSEWHERE.wrapping_add_signed(there);
                field.copy_from_slice(&value.to_le_bytes());
                continue;
            }
            let field = &mut want[*offset..offset + 4];
            let addend = i32::from_le_bytes((&*field).try_into().expect("4 bytes"));
            let there = address(symbol) + i64::from(addend);
            let value = match how.as_str() {
                "rel32" => {
                    let next = i64::try_from(s.rva + offset + 4).expect("inside the program");
                    i32::try_from(there - next).map(i32::to_le_bytes)
                }
                "rva32" => u32::try_from(there).map(u32::to_le_bytes),
                _ => panic!("{how} is no relocation"),
            };
            field.copy_from_slice(&value.map_err(|e| e.to_string())?);
        }
        // In `.rdata` the import tables follow, at the next multiple of 16.
        let end = match image.tables {
            Some(tables) if name == ".rdata" => {
                want.resize(size.next_multiple_of(16), 0);
                tables
            }
            _ => s.rva + s.size,
        };
        if memory[s.rva..end] != want[..] {
            return Err(format!("the contents of {name} differ"));
        }
    }
    if own(".rdata").is_none() {
        let start = image.section(".rdata").map(|s| s.rva);
        ensure(image.tables == start, "something is before the imports")?;
    }
    Ok(())
}

/// `HELLO` with `from`, which it has exactly once, replaced by `to`.
fn changed(from: &str, to: &str) -> String {
    assert_eq!(HELLO.matches(from).count(), 1, "{from:?}");
    HELLO.replace(from, to)
}

// ----- Tests -----

/// Every module of the writer is compiled here, and nothing else is there.
#[test]
fn the_writer_s_modules_are_listed() {
    let files = std::fs::read_dir(root().join("compiler/pe")).expect("read compiler/pe");
    let mut names: Vec<String> = files
        .map(|e| {
            let name = e.expect("an entry").file_name();
            format!("pe/{}", name.to_string_lossy())
        })
        .collect();
    names.sort();
    let of_folder = MODULES.iter().filter(|m| m.starts_with("pe/"));
    let mut listed: Vec<String> = of_folder.map(|m| format!("{m}.efe")).collect();
    listed.sort();
    assert_eq!(names, listed);
}

#[test]
fn the_shared_example_is_a_sound_program_with_the_same_bytes_twice() {
    on_large_stack(|| {
        let folder = Folder::new("twice");
        let first = folder.write(HELLO).expect("it is written");
        assert_eq!(first.len(), 1536);
        matches(&object(HELLO), &first).expect("a sound program");
        assert_eq!(folder.write(HELLO).expect("it is written"), first);
    });
}

/// The bytes of `file`, 16 to a line after their place. Lines of zeros are left out,
/// and the last line has the size.
fn listing(file: &[u8]) -> String {
    let mut out = String::new();
    for (i, row) in file.chunks(16).enumerate() {
        if row.iter().any(|&b| b != 0) {
            let bytes: Vec<String> = row.iter().map(|b| format!("{b:02x}")).collect();
            out += &format!("{:06x}  {}\n", i * 16, bytes.join(" "));
        }
    }
    out + &format!("{} bytes\n", file.len())
}

/// The same bytes on every system: the shared example, and a program with every kind of
/// section. `EFE_BLESS=1` rewrites the listings: read the difference, and run the programs
/// on Windows, before it is committed.
#[test]
fn two_programs_have_the_golden_bytes() {
    on_large_stack(|| {
        let folder = Folder::new("golden");
        for (name, text) in [("hello", HELLO), ("frames", FRAMES)] {
            let found = listing(&folder.write(text).expect("it is written"));
            let path = root().join(format!("crates/efe_cli/tests/pe_files/{name}.exe.txt"));
            if std::env::var_os("EFE_BLESS").is_some() {
                std::fs::write(&path, &found).expect("write the listing");
            }
            let golden = std::fs::read_to_string(&path).expect("read the listing");
            assert_eq!(found, golden.replace("\r\n", "\n"), "{name}");
        }
    });
}

/// Each byte of the file has one right value, and the checks know it. Otherwise a
/// mistake of the writer in that byte would go unseen.
#[test]
fn a_change_of_any_byte_is_noticed() {
    on_large_stack(|| {
        let folder = Folder::new("bytes");
        for text in [HELLO, POINTERS, FRAMES] {
            let file = folder.write(text).expect("it is written");
            let o = object(text);
            matches(&o, &file).expect("the file itself passes");
            for i in 0..file.len() {
                for flip in [0x01, 0x20, 0x80, 0xFF] {
                    let mut other = file.clone();
                    other[i] ^= flip;
                    let seen = matches(&o, &other).is_err();
                    assert!(seen, "byte {i:#x} can be {:#04x}", other[i]);
                }
            }
            for cut in [0, 1, 511, 512, 1024, file.len() - 512, file.len() - 1] {
                assert!(matches(&o, &file[..cut]).is_err(), "cut to {cut} bytes");
            }
            let mut longer = file.clone();
            longer.resize(file.len() + 512, 0);
            assert!(matches(&o, &longer).is_err(), "a longer file");
        }
    });
}

/// Objects whose sections and imports are laid out in other ways.
#[test]
fn other_layouts_are_sound_programs() {
    let no_rdata = HELLO
        .replace(
            "section .rdata align 1 size 13\n  48 65 6c 6c 6f 2c 20 45 66 65 21 0d 0a\n",
            "",
        )
        .replace("symbol str.0 .rdata 0", "symbol str.0 .text 63");
    let variables = "section .data align 4096 size 3\n  01 02 03\nsection .bss align 16 size 70000\nsymbol _start";
    let mut code = "section .text align 16 size 5000\n".to_owned();
    for _ in 0..312 {
        code += "  cc cc cc cc cc cc cc cc cc cc cc cc cc cc cc cc\n";
    }
    code += "  cc cc cc cc cc cc cc cc\n";
    let cases = [
        ("no .rdata of its own", no_rdata.clone()),
        ("variables", changed("symbol _start", variables)),
        (
            "variables and no .rdata",
            no_rdata.replace("symbol _start", variables),
        ),
        (
            "a relocation into .bss with an addend",
            changed("symbol _start", variables)
                .replace("symbol str.0 .rdata 0", "symbol str.0 .bss 65000")
                .replace("48 8d 15 00 00 00 00", "48 8d 15 f0 ff ff ff"),
        ),
        (
            "imports whose names have even and odd lengths",
            HELLO
                .replace("WriteFile", "WriteFileE")
                .replace("kernel32.dll ExitProcess", "a.dll ExitProcess"),
        ),
        (
            "DLLs in turn",
            HELLO
                .replace("kernel32.dll WriteFile", "user32.dll WriteFile")
                .replace(
                    "ExitProcess line 15\nreloc",
                    "ExitProcess line 15\nimport __imp_X user32.dll X line 16\nreloc",
                ),
        ),
        (
            "17 bytes of .rdata, so that the tables start 15 later",
            changed("size 13", "size 17").replace("21 0d 0a", "21 0d 0a 01 02 03\n  04"),
        ),
        (
            "no imports and more than one page of code",
            format!("object 1\n{code}symbol _start .text 4999 line 1\n"),
        ),
    ];
    on_large_stack(|| {
        let folder = Folder::new("layouts");
        for (name, text) in &cases {
            let file = folder.write(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            matches(&object(text), &file).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    });
}

/// What the writer says about an object that it can't write, and about a broken one.
#[test]
fn an_object_that_cannot_be_written_names_the_reason_and_the_line() {
    let bss = |size: u64| {
        changed(
            "symbol _start",
            &format!("section .bss align 16 size {size}\nsymbol _start"),
        )
    };
    let cases: Vec<(String, &str)> = vec![
        // The entry.
        (
            changed("symbol _start", "symbol _main"),
            "the entry `_start` isn't defined",
        ),
        (
            changed("_start .text 0", "_start .rdata 0"),
            "the entry `_start` is in .rdata, and it must be in .text (line 4 of the assembly text)",
        ),
        (
            changed("_start .text 0", "_start .text 63"),
            "the entry `_start` is at the end of .text, where no code is (line 4 of the assembly text)",
        ),
        // One byte more than fits beside the three pages before it.
        (
            bss(0x76FF_D001),
            "the program needs 1996492800 bytes of memory, more than the 1996488704 that Windows 11 took when it was measured (build 26300)",
        ),
        // The same for one section, before anything is added to its size.
        (
            bss(0x7700_0000),
            "the program needs 1996500992 bytes of memory, more than the 1996488704 that Windows 11 took when it was measured (build 26300)",
        ),
        (
            bss(0x7700_0001),
            ".bss has 1996488705 bytes, more than the 1996488704 that Windows 11 took for a whole program when it was measured (build 26300)",
        ),
        // The rules of `object.broken`, as far as a text can break them.
        (
            changed(
                "symbol _start",
                "section .text align 1 size 1\n  00\nsymbol _start",
            ),
            "internal error: a broken object: section .text is there twice or out of order",
        ),
        (
            changed("align 1 size", "align 3 size"),
            "internal error: a broken object: section .rdata has the alignment 3",
        ),
        (
            changed("size 13", "size 14"),
            "internal error: a broken object: section .rdata has 13 bytes and the size 14",
        ),
        (
            bss(0),
            "internal error: a broken object: section .bss is empty",
        ),
        (
            changed("kernel32.dll WriteFile", "KERNEL32.dll WriteFile"),
            "internal error: a broken object: KERNEL32.dll!WriteFile isn't the name of an import",
        ),
        (
            changed("kernel32.dll WriteFile", "kernel32.dll GetStdHandle"),
            "internal error: a broken object: kernel32.dll!GetStdHandle is imported twice",
        ),
        (
            HELLO.replace("str.0", "__imp_"),
            "internal error: a broken object: the symbol of line 19 has a name that the assembly dialect doesn't allow",
        ),
        (
            HELLO.replace("str.0", "rax"),
            "internal error: a broken object: the symbol of line 19 has a name that the assembly dialect doesn't allow",
        ),
        (
            HELLO.replace("__imp_WriteFile", "__imp_Write"),
            "internal error: a broken object: symbol __imp_Write is the slot of the import WriteFile, which is named __imp_WriteFile",
        ),
        (
            HELLO.replace("str.0", "_start"),
            "internal error: a broken object: symbol _start is there twice",
        ),
        (
            changed(".rdata 0 line", ".rdata 14 line"),
            "internal error: a broken object: symbol str.0 is outside its section, or its import is missing or out of order",
        ),
        (
            changed("reloc .text 21", "reloc .text 13"),
            "internal error: a broken object: the relocation of line 9 is out of order or overlaps the one before",
        ),
        (
            changed("reloc .text 58", "reloc .text 60"),
            "internal error: a broken object: the relocation of line 15 is outside its section's bytes",
        ),
    ];
    on_large_stack(|| {
        let folder = Folder::new("refused");
        for (text, want) in &cases {
            let error = folder.write(text).expect_err(want);
            assert_eq!(error, format!(": {want}"));
        }
        let file = folder
            .write(&bss(0x76FF_D000))
            .expect("the largest program");
        assert_eq!(pe_image::check(&file).expect("sound").size, 0x7700_0000);
    });
}

/// A program whose code is `padding` bytes and then `code`, in which the field `at` bytes
/// into it leads to `symbol`. `str.1` is the first byte after the code's last page.
fn with_field(padding: usize, code: &str, at: usize, symbol: &str) -> String {
    let mut bytes = vec!["cc"; padding];
    bytes.extend(code.split(' '));
    let rows = bytes.chunks(16).map(|r| format!("  {}\n", r.join(" ")));
    format!(
        "object 1\nsection .text align 16 size {}\n{}section .rdata align 1 size 1\n  00\n\
         symbol _start .text 0 line 3\nsymbol str.1 .rdata 0 line 6\n\
         reloc .text {} rel32 {symbol} line 4\n",
        bytes.len(),
        rows.collect::<String>(),
        padding + at,
    )
}

/// `HELLO` with a `.data` that holds the place of `str.0`, plus `field`. That place is
/// 0x2000 bytes from the program's start.
fn with_place(how: &str, field: &str) -> String {
    let size = field.split(' ').count();
    let data = format!("section .data align 4 size {size}\n  {field}\nsymbol _start");
    changed("symbol _start", &data) + &format!("reloc .data 0 {how} str.0 line 20\n")
}

/// The writer works a field's value out in 64 bits and refuses one that doesn't fit.
/// Comparing with LLVM can't show this, because its assembler lets the addend wrap.
#[test]
fn a_field_takes_its_limits_and_nothing_beyond() {
    // `HELLO`'s `lea`: `str.0` is 0xFE7 bytes after the end of the field, and the start of
    // the code is 0x19 bytes before it.
    let up = |field: &str| changed("48 8d 15 00 00 00 00", &format!("48 8d 15 {field}"));
    let down = |field: &str| up(field).replace("rel32 str.0", "rel32 _start");
    let fits = [
        up("18 f0 ff 7f"),
        down("19 00 00 80"),
        with_place("rva32", "00 e0 ff ff"),
        with_place("rva32", "00 00 00 00"),
        // The preferred address is 0x140000000, so `str.0` is at 0x140002000.
        with_place("addr64", "ff df ff bf fe ff ff 7f"),
        with_place("addr64", "00 e0 ff bf fe ff ff ff"),
    ];
    let near = "bytes away here, and the field holds -2147483648 to 2147483647";
    let start = "bytes from the program's start here, and the field holds 0 to 4294967295";
    let far = |addend: i64| {
        format!(
            "`str.0` with the addend {addend} isn't an address, which is from 0 to 9223372036854775807"
        )
    };
    let refused = [
        (
            up("19 f0 ff 7f"),
            format!("`str.0` is 2147483648 {near}"),
            9,
        ),
        (
            down("18 00 00 80"),
            format!("`_start` is -2147483649 {near}"),
            9,
        ),
        (
            with_place("rva32", "ff df ff ff"),
            format!("`str.0` is -1 {start}"),
            20,
        ),
        (
            with_place("rva32", "00 00 00 80"),
            format!("`str.0` is -2147475456 {start}"),
            20,
        ),
        (
            with_place("addr64", "00 e0 ff bf fe ff ff 7f"),
            far(i64::MAX - 0x1_4000_1FFF),
            20,
        ),
        (
            with_place("addr64", "ff df ff bf fe ff ff ff"),
            far(-0x1_4000_2001),
            20,
        ),
        (
            with_place("addr64", "ff ff ff ff ff ff ff 7f"),
            far(i64::MAX),
            20,
        ),
        (
            with_place("addr64", "00 00 00 00 00 00 00 80"),
            far(i64::MIN),
            20,
        ),
        // `mov dword ptr [rip + str.1 - 2147483648], 5`, with the field that LLVM writes.
        (
            with_field(0, "c7 05 fc ff ff 7f 05 00 00 00", 2, "str.1"),
            format!("`str.1` is 2147487734 {near}"),
            4,
        ),
        // The same where the code ends its page, so that `str.1` is as close as it can be.
        // It is after the instruction, so the wrapped value is always too large, here by
        // one byte: with 4, 2 and 1 bytes between the field and the instruction's end.
        (
            with_field(4086, "c7 05 fc ff ff 7f 05 00 00 00", 2, "str.1"),
            format!("`str.1` is 2147483648 {near}"),
            4,
        ),
        (
            with_field(4087, "66 c7 05 fe ff ff 7f 05 00", 3, "str.1"),
            format!("`str.1` is 2147483648 {near}"),
            4,
        ),
        (
            with_field(4089, "80 3d ff ff ff 7f 05", 2, "str.1"),
            format!("`str.1` is 2147483648 {near}"),
            4,
        ),
    ];
    // What the writer can't notice: the addend wrapped before it got here, and what it
    // leads to is in the field's range again. Only the assembler can refuse these texts.
    let unnoticed = [
        // `lea rax, [rip + str.1 + 2147483648]`
        with_field(0, "48 8d 05 00 00 00 80", 3, "str.1"),
        // `lea rdx, [rip + str.0 - 2147487720]`, the largest such offset below -2^31. The
        // same field is the largest one that fits, `up("18 f0 ff 7f")`.
        up("18 f0 ff 7f"),
        // `lea rax, [rip + str.1 + 4294967296]`
        with_field(0, "48 8d 05 00 00 00 00", 3, "str.1"),
        // `mov dword ptr [rip + _start - 2147483648], 5`. The assembler completes this field
        // itself, since `_start` is in `.text` too, and has to check it then.
        with_field(0, "c7 05 fc ff ff 7f 05 00 00 00", 2, "_start"),
        // `.rva str.0 - 2147483649`
        with_place("rva32", "ff ff ff 7f"),
        // `.rva str.0 + 4294967295`
        with_place("rva32", "ff ff ff ff"),
    ];
    on_large_stack(|| {
        let folder = Folder::new("limits");
        for text in fits.iter().chain(&unnoticed) {
            let file = folder
                .write(text)
                .unwrap_or_else(|e| panic!("{e} for:\n{text}"));
            matches(&object(text), &file).expect("a sound program");
        }
        for (text, want, line) in &refused {
            let error = folder.write(text).expect_err(want);
            assert_eq!(
                error,
                format!(": {want} (line {line} of the assembly text)")
            );
        }

        // The largest place there is, the end of the largest program, plus the largest
        // addend. It fits, so nothing reaches the upper limit of `rva32`. Loading this
        // program here would take its 1.9 GB, so only the field is read.
        let text = with_place("rva32", "ff ff ff 7f")
            .replace(
                "symbol _start",
                "section .bss align 1 size 1996472320\nsymbol _start",
            )
            .replace("symbol str.0 .rdata 0", "symbol str.0 .bss 1996472320");
        let file = folder.write(&text).expect("it fits");
        let image = pe_image::check(&file).expect("sound");
        assert_eq!(image.size, 0x7700_0000);
        let at = image.section(".data").expect("it is there").at;
        assert_eq!(file[at..at + 4], 0xF6FF_FFFF_u32.to_le_bytes());
    });
}

/// The bytes of a section as the text form has them.
fn rows(bytes: &[u8]) -> String {
    let row = |r: &[u8]| r.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>();
    let rows = bytes
        .chunks(16)
        .map(|r| format!("  {}\n", row(r).join(" ")));
    rows.collect()
}

/// A section of `size` bytes, no two neighbours equal, with an address in each of
/// `fields`: its place, the symbol it leads to, and the addend. The second text has its
/// relocations.
fn addresses(name: &str, size: usize, fields: &[(usize, &str, i64)]) -> (String, String) {
    let mut bytes: Vec<u8> = (1..=251).cycle().take(size).collect();
    let mut relocs = String::new();
    for (at, symbol, addend) in fields {
        bytes[*at..at + 8].copy_from_slice(&addend.to_le_bytes());
        relocs += &format!("reloc {name} {at} addr64 {symbol} line 40\n");
    }
    let head = format!("section {name} align 16 size {size}\n");
    (head + &rows(&bytes), relocs)
}

/// [`DUMP`] with more sections, symbols and relocations. It writes `pages` pages, which
/// are all that it has after its headers.
fn dumping(pages: u32, sections: &str, symbols: &str, relocs: &str) -> String {
    let [a, b, c, d] = (pages * 4096).to_le_bytes();
    let mov = format!("41 b8 {a:02x} {b:02x} {c:02x} {d:02x}");
    assert_eq!(DUMP.matches("41 b8 00 00 00 00").count(), 1);
    let text = DUMP.replace("41 b8 00 00 00 00", &mov);
    let text = text.replacen("symbol", &format!("{sections}symbol"), 1);
    text.replacen("reloc", &format!("{symbols}reloc"), 1) + relocs
}

/// A name, and the program that the writer made.
type Program = (&'static str, Vec<u8>);

/// Programs with addresses at places that matter to `.reloc`, whose blocks are for one
/// page each. `.text` has the program's second page, and `.rdata` starts at the third.
fn programs_with_addresses() -> &'static [Program] {
    static PROGRAMS: OnceLock<Vec<Program>> = OnceLock::new();
    PROGRAMS.get_or_init(|| {
        let (rdata, in_rdata) = addresses(
            ".rdata",
            0x3020,
            &[
                // The first and the last place that is in one page only, and the first of
                // the next page.
                (0, "_start", 0),
                (4088, "str.end", 0),
                (4096, "global.first", -3),
                // From one page into the next, where no address starts.
                (8189, "global.last", 1),
                // An odd number of them, after a page without.
                (0x3010, "__imp_WriteFile", 0),
            ],
        );
        let (data, in_data) = addresses(
            ".data",
            4110,
            &[
                (1, "global.first", 5),
                // Into a page with an address of its own.
                (4091, "_start", 1 << 32),
                (4099, "_start", -0x1_4000_1000),
            ],
        );
        let bss = "section .bss align 16 size 70000\n";
        let symbols = "symbol str.end .rdata 12320 line 41\nsymbol global.first .data 0 line 42\n\
                       symbol global.last .bss 69999 line 43\n";
        // 1 page of code, 4 of `.rdata`, 2 of `.data`, 18 of `.bss` and 1 of `.reloc`.
        let edges = dumping(26, &(rdata + &data + bss), symbols, &(in_rdata + &in_data));

        let (one, in_one) = addresses(".data", 8, &[(0, "global.one", 0)]);
        let one = dumping(4, &one, "symbol global.one .data 0 line 42\n", &in_one);

        // The first page has as many as it can, and the last one reaches into the second.
        let fields: Vec<_> = (0..600_u16)
            .map(|k| (3 + 8 * usize::from(k), "global.all", i64::from(k)))
            .collect();
        let (full, in_full) = addresses(".data", 3 + 8 * 600, &fields);
        let full = dumping(5, &full, "symbol global.all .data 0 line 42\n", &in_full);

        let folder = Folder::new("addresses");
        let write = |(name, text): (&'static str, String)| {
            let file = folder.write(&text);
            let file = file.unwrap_or_else(|e| panic!("{name}: {e}"));
            matches(&object(&text), &file).unwrap_or_else(|e| panic!("{name}: {e}"));
            (name, file)
        };
        let texts = [
            ("no address at all", dumping(2, "", "", "")),
            ("one address", one),
            ("addresses at the edges of pages", edges),
            ("a full page", full),
        ];
        texts.into_iter().map(write).collect()
    })
}

/// The bytes of `.reloc`, worked out by hand.
#[test]
fn the_table_of_addresses_has_these_bytes() {
    let table = |file: &[u8]| -> Vec<u32> {
        let image = pe_image::check(file).expect("a sound program");
        let s = image.section(".reloc").expect("it has addresses");
        let words = file[s.at..s.at + s.size].chunks(4);
        words
            .map(|w| u32::from_le_bytes(w.try_into().expect("whole words")))
            .collect()
    };
    on_large_stack(|| {
        let folder = Folder::new("table");
        // Blocks of a page, a size, and two places in each word, the first one in its lower
        // half. `.rdata` is at 0x2000 and `.data` at 0x3000.
        let file = folder.write(POINTERS).expect("it is written");
        let page_2 = vec![0x2000, 12, 0xA018_A010];
        let page_3 = vec![0x3000, 20, 0xA008_A000, 0xA020_A010, 0x0000_A030];
        assert_eq!(table(&file), [page_2, page_3].concat());
        // Here `.data` is at 0x6000, after four pages of `.rdata`.
        let (name, file) = &programs_with_addresses()[2];
        assert_eq!(*name, "addresses at the edges of pages");
        let blocks = [
            [0x2000, 12, 0xAFF8_A000],
            [0x3000, 12, 0xAFFD_A000],
            [0x5000, 12, 0x0000_A010],
            [0x6000, 12, 0xAFFB_A001],
            [0x7000, 12, 0x0000_A003],
        ];
        assert_eq!(table(file), blocks.concat());
    });
}

/// `HELLO` with these bytes as its `.pdata`, two unwind records of 8 bytes in `.xdata`, the
/// first of them named `unwind.0`, and the relocations of `.pdata`: each one's place, kind
/// and symbol. Their lines are 40, 41 and so on.
fn with_table(bytes: &[u8], relocs: &[(usize, &str, &str)]) -> String {
    let record = "01 04 02 05 04 03 01 50";
    let sections = format!(
        "section .pdata align 4 size {}\n{}section .xdata align 4 size 16\n  {record} {record}\nsymbol _start",
        bytes.len(),
        rows(bytes),
    );
    let text = changed("symbol _start", &sections);
    let mut text = text.replacen("reloc", "symbol unwind.0 .xdata 0 line 30\nreloc", 1);
    for (k, (at, how, symbol)) in relocs.iter().enumerate() {
        text += &format!("reloc .pdata {at} {how} {symbol} line {}\n", 40 + k);
    }
    text
}

/// [`with_table`] with a relocation for every field. The first two places of an entry are
/// counted from `_start`, whose code has 63 bytes, and the third one from `unwind.0`.
fn with_functions(entries: &[[i32; 3]]) -> String {
    let fields = entries.iter().flatten();
    let bytes: Vec<u8> = fields.flat_map(|n| n.to_le_bytes()).collect();
    let symbol = |k: usize| if k % 3 == 2 { "unwind.0" } else { "_start" };
    let relocs = (0..3 * entries.len()).map(|k| (4 * k, "rva32", symbol(k)));
    with_table(&bytes, &relocs.collect::<Vec<_>>())
}

/// Windows looks a function up by halving `.pdata`, and Microsoft asks for records at
/// multiples of 4. The writer refuses a table that breaks this, and changes nothing in it.
#[test]
fn unwind_tables_are_in_order_and_complete() {
    let one = with_functions(&[[0, 63, 0]]);
    let edit = |from: &str, to: &str| {
        assert_eq!(one.matches(from).count(), 1, "{from:?}");
        one.replace(from, to)
    };
    let bytes = "size 12\n  00 00 00 00 3f 00 00 00 00 00 00 00\n";
    let last = "reloc .pdata 8 rva32 unwind.0 line 42\n";
    let no_records = edit(last, "reloc .pdata 8 rva32 _start line 42\n");
    let start = no_records.find("section .xdata").expect("it has records");
    let end = no_records.find("symbol _start").expect("it has an entry");
    let no_records = no_records.replacen(&no_records[start..end], "", 1);
    let no_records = no_records.replace("symbol unwind.0 .xdata 0 line 30\n", "");

    // The writer adds an `.rdata` for the imports, so the sections after it have other
    // numbers in the program than in the object.
    let own = "section .rdata align 1 size 13\n  48 65 6c 6c 6f 2c 20 45 66 65 21 0d 0a\n";
    let no_rdata = edit(own, "").replace("symbol str.0 .rdata 0", "symbol str.0 .text 63");
    // `_start` is at 0x1000, and its code ends at 0x103F.
    let fits = [
        (no_rdata, vec![(0x1000, 0x103F)]),
        // Without a gap, and with a large one. Each entry has a record of its own, whose
        // prologue has 4 bytes, so no function is shorter.
        (
            with_functions(&[[0, 16, 0], [16, 63, 8]]),
            vec![(0x1000, 0x1010), (0x1010, 0x103F)],
        ),
        (
            with_functions(&[[0, 4, 8], [59, 63, 0]]),
            vec![(0x1000, 0x1004), (0x103B, 0x103F)],
        ),
    ];
    let order = "entry 2 of .pdata starts before the end of entry 1";
    let empty = "entry 1 of .pdata ends where it starts, or before";
    let none = "entry 1 of .pdata has no unwind record in .xdata";
    let place = |n: i32| {
        let why = format!(
            "the unwind record of entry 2 of .pdata is at {n} in .xdata, and it must be at a multiple of 4"
        );
        (with_functions(&[[0, 16, 0], [16, 63, n]]), why, 45)
    };
    let size = |n: usize| format!(".pdata has {n} bytes, and each of its entries has 12");
    let refused = [
        (
            with_functions(&[[16, 63, 0], [0, 16, 0]]),
            order.to_owned(),
            43,
        ),
        (
            with_functions(&[[0, 17, 0], [16, 63, 0]]),
            order.to_owned(),
            43,
        ),
        (with_functions(&[[0, 0, 0]]), empty.to_owned(), 41),
        (with_functions(&[[16, 15, 0]]), empty.to_owned(), 41),
        (with_functions(&[[0, 63, 16]]), none.to_owned(), 42),
        (with_functions(&[[0, 63, -4]]), none.to_owned(), 42),
        (no_records, none.to_owned(), 42),
        place(1),
        place(2),
        place(3),
        place(15),
        // 4 bytes too many and 4 too few. The line is the last one with a place.
        (
            edit(
                bytes,
                "size 16\n  00 00 00 00 3f 00 00 00 00 00 00 00 00 00 00 00\n",
            ),
            size(16),
            42,
        ),
        (
            edit(bytes, "size 8\n  00 00 00 00 3f 00 00 00\n").replace(last, ""),
            size(8),
            41,
        ),
    ];
    on_large_stack(|| {
        let folder = Folder::new("functions");
        for (text, functions) in &fits {
            let file = folder
                .write(text)
                .unwrap_or_else(|e| panic!("{e} for:\n{text}"));
            matches(&object(text), &file).expect("a sound program");
            let image = pe_image::check(&file).expect("a sound program");
            let found = image.functions.iter().map(|f| (f.start, f.end));
            assert_eq!(found.collect::<Vec<_>>(), *functions);
        }
        for (text, want, line) in &refused {
            let error = folder.write(text).expect_err(want);
            assert_eq!(
                error,
                format!(": {want} (line {line} of the assembly text)")
            );
        }
        // Without a relocation there is no line.
        let plain = "section .pdata align 4 size 1\n  00\nsymbol _start";
        let error = folder
            .write(&changed("symbol _start", plain))
            .expect_err("too short");
        assert_eq!(error, format!(": {}", size(1)));
    });
}

/// [`with_functions`] with `record` as all of its `.xdata`.
fn with_record(record: &[u8], entries: &[[i32; 3]]) -> String {
    let text = with_functions(entries);
    let start = text.find("section .xdata").expect("it has records");
    let end = text.find("symbol _start").expect("it has an entry");
    let records = format!(
        "section .xdata align 4 size {}\n{}",
        record.len(),
        rows(record)
    );
    text.replacen(&text[start..end], &records, 1)
}

/// Records that the writer takes: the bytes of `.xdata`, and the table of functions.
fn right_records() -> Vec<(Vec<u8>, Vec<[i32; 3]>)> {
    let many = |last: usize| {
        // 255 steps, of which 253 make the frame larger at one place, and the 2 bytes after them.
        let mut b = vec![1, 4, 255, 5];
        (0..253).for_each(|_| b.extend([4, 0xF2]));
        b.extend([4, 3, 1, 0x50, 9, 9]);
        b.truncate(last);
        b
    };
    let all = vec![[0, 63, 0]];
    vec![
        // No steps, up to the last byte of `.xdata`, also as the second record there.
        (vec![1, 0, 0, 0], all.clone()),
        (
            vec![1, 4, 2, 5, 4, 3, 1, 0x50, 1, 0, 0, 0],
            vec![[0, 4, 0], [4, 5, 8]],
        ),
        // The kinds 0 and 2 alone. The 2 bytes after an odd number of steps can have any value.
        (vec![1, 1, 1, 0, 1, 0x50, 0xFF, 0xFF], all.clone()),
        (vec![1, 4, 1, 0, 4, 0x42, 9, 9], all.clone()),
        // All three, and kind 3 twice.
        (vec![1, 8, 3, 5, 8, 0x42, 4, 3, 1, 0x50, 0, 0], all.clone()),
        (vec![1, 4, 3, 5, 4, 3, 4, 3, 1, 0x50, 0, 0], all.clone()),
        // Without a frame register, any register is pushed in any step.
        (
            vec![1, 4, 3, 0, 4, 0x50, 2, 0x42, 1, 0x40, 0, 0],
            all.clone(),
        ),
        // Two steps at one place, and a last step before the end of the prologue.
        (vec![1, 4, 2, 5, 4, 3, 4, 0x50], all.clone()),
        (vec![1, 9, 2, 5, 4, 3, 1, 0x50], all.clone()),
        // A prologue as long as the function: of 4 bytes, and of all 63.
        (vec![1, 4, 2, 5, 4, 3, 1, 0x50], vec![[0, 4, 0]]),
        (vec![1, 63, 0, 0], all.clone()),
        // The upper four bits aren't the kind, and not the frame register.
        (vec![1, 4, 1, 0, 4, 0xF0, 0, 0], all.clone()),
        (vec![1, 4, 2, 5, 4, 0x13, 1, 0x50], all.clone()),
        (vec![1, 0, 0, 0x10], all.clone()),
        (many(516), all),
    ]
}

/// Records that the writer refuses: the bytes of `.xdata`, the table of functions, what is
/// wrong with the record, the number of its entry, and the line.
type Broken = (Vec<u8>, Vec<[i32; 3]>, String, usize, usize);

fn broken_records() -> Vec<Broken> {
    let mut out: Vec<Broken> = Vec::new();
    let mut add = |record: &[u8], entries: &[[i32; 3]], why: &str, entry: usize| {
        let line = 39 + 3 * entry;
        out.push((
            record.to_vec(),
            entries.to_vec(),
            why.to_owned(),
            entry,
            line,
        ));
    };
    let all = [[0, 63, 0]];
    let good = [1, 4, 2, 5, 4, 3, 1, 0x50];

    // The header has 1 to 3 bytes, alone and after a right record.
    for left in 1..4 {
        let why = format!("has a header of 4 bytes, and .xdata ends after {left}");
        add(&[1, 0, 0][..left], &all, &why, 1);
        let two = [&good[..], &[1, 0, 0][..left]].concat();
        add(&two, &[[0, 16, 0], [16, 63, 8]], &why, 2);
    }
    // Another version, and version 1 with each of the flags.
    for first in [0, 2, 3, 9, 0x11, 0x21] {
        let why = format!("starts with the byte {first}, and it must be 1");
        add(&[first, 4, 2, 5, 4, 3, 1, 0x50], &all, &why, 1);
    }
    // The second function's record is in the middle of the first one's.
    let why = "starts with the byte 4, and it must be 1";
    add(&good, &[[0, 16, 0], [16, 63, 4]], why, 2);
    // The steps, or the 2 bytes after an odd number, aren't all there.
    let mut many = vec![1, 4, 255, 5];
    (0..256).for_each(|_| many.extend([4, 3]));
    for (record, size) in [
        (&good[..4], 8),
        (&good[..7], 8),
        (&[1, 4, 1, 5, 4, 3], 8),
        (&[1, 4, 1, 5, 4, 3, 0], 8),
        (&[1, 4, 3, 5, 4, 3, 4, 3, 1, 0x50], 12),
        (&[1, 4, 255, 5, 4, 3, 1, 0x50], 516),
        (&many[..514], 516),
        (&many[..515], 516),
    ] {
        let why = format!(
            "has {size} bytes with its steps, and .xdata ends after {}",
            record.len()
        );
        add(record, &all, &why, 1);
    }
    // Every other kind, in the last step, and one in the first.
    for kind in [1, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] {
        let why = format!("has kind {kind} in step 2, and a step's kind must be 0, 2 or 3");
        add(&[1, 4, 2, 5, 4, 3, 1, 0x50 + kind], &all, &why, 1);
    }
    let why = "has kind 1 in step 1, and a step's kind must be 0, 2 or 3";
    add(&[1, 4, 1, 0, 4, 1, 0, 0], &all, why, 1);
    // A step after the prologue, and steps that go up, each by a single byte.
    let why = "has step 1 at 5, and its prologue ends at 4";
    add(&[1, 4, 2, 5, 5, 3, 1, 0x50], &all, why, 1);
    let up = |k: usize, at: u8, before: u8| {
        format!(
            "has step {k} at {at} and step {} at {before}, and the steps must go from the last to the first",
            k - 1
        )
    };
    add(&[1, 4, 2, 5, 3, 0x50, 4, 3], &all, &up(2, 4, 3), 1);
    // The third step isn't after the prologue, nor after the first one.
    let third = [1, 8, 3, 5, 8, 0x42, 1, 0x50, 2, 3, 0, 0];
    add(&third, &all, &up(3, 2, 1), 1);
    // Nothing but the order is wrong with these: they have the steps of `push rbp; mov rbp, rsp`.
    let first = [1, 8, 3, 5, 2, 0x42, 4, 3, 1, 0x50, 0, 0];
    add(&first, &all, &up(2, 4, 2), 1);
    let last = [1, 8, 3, 5, 8, 0x42, 1, 3, 2, 0x50, 0, 0];
    add(&last, &all, &up(3, 2, 1), 1);
    // `rbp` that no step sets, without steps and with both other kinds.
    let why = "names the frame register 5, and no step of kind 3 sets it";
    add(&[1, 0, 0, 5], &all, why, 1);
    add(&[1, 4, 2, 0x15, 4, 0x42, 1, 0x50], &all, why, 1);
    // The step without a register, first and last. The upper bits don't name one.
    let why = "has a step of kind 3, and names no frame register";
    add(&[1, 4, 2, 0, 4, 3, 1, 0x50], &all, why, 1);
    add(&[1, 4, 2, 0x10, 4, 0x50, 1, 3], &all, why, 1);
    // Another register than 5, right beside it and at both ends, with its step first, last and
    // not at all. 13 ends in the same three bits as 5.
    for register in [1, 4, 6, 13, 15] {
        let why = format!("names the frame register {register}, and it must be 5, which is rbp");
        add(&[1, 4, 2, register, 4, 3, 1, 0x50], &all, &why, 1);
        add(&[1, 4, 2, 0x50 + register, 4, 0x50, 1, 3], &all, &why, 1);
        add(&[1, 0, 0, register], &all, &why, 1);
    }
    for (record, why) in other_prologues() {
        add(&record, &all, &why, 1);
    }
    // One byte more than the function has. Two functions share the second record, and only
    // the second one is too short for it.
    let why = "has a prologue of 4 bytes, and the function has 3";
    add(&good, &[[0, 3, 0]], why, 1);
    add(&good, &[[0, 4, 0], [16, 19, 0]], why, 2);
    let why = "has a prologue of 64 bytes, and the function has 63";
    add(&[1, 64, 0, 0], &all, why, 1);
    out
}

/// Records with the frame register 5 that don't fit `push rbp; mov rbp, rsp`, and what is wrong
/// with each. The first four parts here break one part of the rule only.
fn other_prologues() -> Vec<(Vec<u8>, String)> {
    let offset =
        |n: u8| format!("has the frame offset {n}, and with a frame register it must be 0");
    let last = |step: usize| {
        format!(
            "has no push of register 5 in step {step}, and with a frame register the last step, \
             which is the first in the code, must be one"
        )
    };
    let before = |kind: u8, step: usize| {
        format!(
            "has kind {kind} in step {step}, and with a frame register the step before the last \
             must have kind 3"
        )
    };
    let push = |register: u8, step: usize| {
        format!(
            "pushes register {register} in step {step}, and with a frame register only the last \
             step may be a push"
        )
    };
    let mut out = Vec::new();
    // The offset, at both ends and in the middle.
    for n in [1, 2, 8, 15] {
        out.push((vec![1, 4, 2, 0x10 * n + 5, 4, 3, 1, 0x50], offset(n)));
    }
    // The last step: a push of another register, of `r13` too, whose number ends in the same
    // three bits, and another kind, also with a 5 beside it.
    for does in [0x00, 0x30, 0x40, 0x60, 0xD0, 0x02, 0x52, 0x03, 0x53] {
        out.push((vec![1, 4, 2, 5, 4, 3, 1, does], last(2)));
    }
    // The step before it, after one of kind 3.
    out.push((vec![1, 4, 3, 5, 4, 3, 2, 0x42, 1, 0x50, 0, 0], before(2, 2)));
    // Another push, in the first step, in a middle one and in the last that isn't one of the two.
    out.push((vec![1, 4, 3, 5, 4, 0x40, 4, 3, 1, 0x50, 0, 0], push(4, 1)));
    for (at, register) in [(0, 15), (1, 0), (2, 5)] {
        let mut record = vec![1, 8, 5, 5, 8, 2, 8, 3, 8, 2, 4, 3, 1, 0x50, 0, 0];
        record[5 + 2 * at] = register << 4;
        out.push((record, push(register, at + 1)));
    }
    // More than one part. The message is that of the first: the offset, the end, the pushes.
    out.push((vec![1, 4, 2, 0x25, 4, 0x50, 1, 3], offset(2)));
    out.push((vec![1, 4, 3, 5, 4, 3, 4, 0x30, 1, 0x50, 0, 0], before(0, 2)));
    out.push((vec![1, 4, 3, 5, 4, 3, 1, 0x50, 1, 0x40, 0, 0], last(3)));
    out.push((vec![1, 4, 1, 5, 4, 3, 0, 0], last(1)));
    out.push((vec![1, 4, 2, 5, 4, 0x50, 3, 3], last(2)));
    out.push((
        vec![1, 4, 4, 5, 4, 3, 4, 0x30, 1, 0x30, 1, 0x50],
        before(0, 3),
    ));
    // 255 steps, all of kind 3, and the same with a push of `rbx` right before the last two.
    let mut many = vec![1, 4, 255, 5];
    (0..256).for_each(|_| many.extend([4, 3]));
    out.push((many.clone(), last(255)));
    many[4 + 2 * 252 + 1] = 0x30;
    many[4 + 2 * 254 + 1] = 0x50;
    out.push((many, push(3, 253)));
    out
}

/// What a record has to be is point 8 of the contract. Windows reads it when it looks for a
/// function's caller, and with a broken one it can miss the caller or never stop looking.
#[test]
fn a_broken_unwind_record_is_refused() {
    on_large_stack(|| {
        let folder = Folder::new("records");
        for (record, entries) in right_records() {
            let text = with_record(&record, &entries);
            let file = folder
                .write(&text)
                .unwrap_or_else(|e| panic!("{e} for:\n{text}"));
            matches(&object(&text), &file).unwrap_or_else(|e| panic!("{e} for:\n{text}"));
        }
        for (record, entries, why, entry, line) in broken_records() {
            let text = with_record(&record, &entries);
            let error = folder.write(&text).expect_err(&why);
            assert_eq!(
                error,
                format!(
                    ": the unwind record of entry {entry} of .pdata {why} (line {line} of the assembly text)"
                )
            );
        }
    });
}

/// The tests' own checker refuses the same records. The writer makes no file with one, so
/// each is put into a finished program whose record has neither a prologue nor steps.
#[test]
fn the_checker_refuses_the_same_unwind_records() {
    on_large_stack(|| {
        let folder = Folder::new("checker");
        let mut tried = 0;
        for (record, entries, why, ..) in broken_records() {
            if record.len() < 4 {
                continue;
            }
            let mut plain = vec![0; record.len()];
            plain[0] = 1;
            let at_first: Vec<[i32; 3]> = entries.iter().map(|e| [e[0], e[1], 0]).collect();
            let mut file = folder
                .write(&with_record(&plain, &at_first))
                .expect("a sound program");
            let image = pe_image::check(&file).expect("a sound program");
            let place = |name: &str| image.section(name).expect("it is there").at;
            let (table, records) = (place(".pdata"), place(".xdata"));
            file[records..records + record.len()].copy_from_slice(&record);
            for (k, entry) in entries.iter().enumerate() {
                // The field has the place of the first record. None is 256 bytes further on.
                file[table + 12 * k + 8] += u8::try_from(entry[2]).expect("a small place");
            }
            let error = pe_image::check(&file).expect_err(&why);
            assert!(error.contains("unwind record"), "{error} for {why}");
            tried += 1;
        }
        // All but the three whose `.xdata` is shorter than a header.
        assert_eq!(tried, broken_records().len() - 3);
    });
}

/// A right table of six functions, each 2 bytes after the one before, and the bytes of six
/// records. The functions have these in order, or from the last to the first.
fn six_functions(upwards: bool) -> (Vec<u8>, Vec<[i32; 3]>) {
    let record = |i: i32| 8 * if upwards { i } else { 5 - i };
    let entries = (0..6).map(|i| [10 * i, 10 * i + 8, record(i)]);
    (BACKEND.repeat(6), entries.collect())
}

/// Every rule holds for the first, a middle and the last entry of a table, and the message
/// names the right one. Each case breaks one rule in one entry of [`six_functions`].
fn broken_at_each_place() -> Vec<Broken> {
    let mut out: Vec<Broken> = Vec::new();
    for n in [1, 4, 6] {
        let i = n - 1;
        let mut add = |records: &[u8], entries: &[[i32; 3]], field: usize, why: String| {
            let line = 40 + 3 * i + field;
            out.push((records.to_vec(), entries.to_vec(), why, n, line));
        };
        let its = format!("the unwind record of entry {n} of .pdata");
        let short = format!("{its} has a prologue of 4 bytes, and the function has 3");

        // One of its three numbers.
        let (records, entries) = six_functions(true);
        let [start, end, record] = entries[i];
        let outside = format!("entry {n} of .pdata starts outside .text");
        let empty = format!("entry {n} of .pdata ends where it starts, or before");
        let none = format!("entry {n} of .pdata has no unwind record in .xdata");
        let grid = format!(
            "{its} is at {} in .xdata, and it must be at a multiple of 4",
            record + 2
        );
        for (entry, field, why) in [
            ([63, 64, record], 0, &outside),
            ([-1, end, record], 0, &outside),
            ([start, start, record], 1, &empty),
            (
                [start, 64, record],
                1,
                &format!("entry {n} of .pdata ends outside .text"),
            ),
            ([start, end, 48], 2, &none),
            ([start, end, -4], 2, &none),
            ([start, end, record + 2], 2, &grid),
            ([start, start + 3, record], 2, &short),
        ] {
            let mut entries = entries.clone();
            entries[i] = entry;
            add(&records, &entries, field, why.clone());
        }
        // All have one record, and only this function is too short for it.
        let mut entries: Vec<_> = entries.iter().map(|e| [e[0], e[1], 0]).collect();
        entries[i][1] = start + 3;
        add(&records, &entries, 2, short);

        // One byte of its record, which is after all the right ones or before them.
        for upwards in [true, false] {
            let (good, entries) = six_functions(upwards);
            let at = usize::try_from(entries[i][2]).expect("a small place");
            let left = good.len() - at;
            for (byte, value, why) in [
                (0, 9, "starts with the byte 9, and it must be 1".to_owned()),
                (
                    2,
                    255,
                    format!("has 516 bytes with its steps, and .xdata ends after {left}"),
                ),
                (
                    3,
                    0,
                    "has a step of kind 3, and names no frame register".to_owned(),
                ),
                (
                    3,
                    4,
                    "names the frame register 4, and it must be 5, which is rbp".to_owned(),
                ),
                (
                    3,
                    0x15,
                    "has the frame offset 1, and with a frame register it must be 0".to_owned(),
                ),
                (
                    4,
                    5,
                    "has step 1 at 5, and its prologue ends at 4".to_owned(),
                ),
                (
                    5,
                    1,
                    "has kind 1 in step 1, and a step's kind must be 0, 2 or 3".to_owned(),
                ),
            ] {
                let mut records = good.clone();
                records[at + byte] = value;
                add(&records, &entries, 2, format!("{its} {why}"));
            }
        }
    }
    // Entry 1 has none before it, and the others here have even numbers, so entry 5 is tried too.
    for n in [2, 4, 5, 6] {
        let (records, mut entries) = six_functions(true);
        entries[n - 1][0] = entries[n - 2][1] - 1;
        let why = format!(
            "entry {n} of .pdata starts before the end of entry {}",
            n - 1
        );
        out.push((records, entries, why, n, 40 + 3 * (n - 1)));
    }
    out
}

#[test]
fn every_rule_holds_for_the_first_a_middle_and_the_last_entry() {
    on_large_stack(|| {
        let folder = Folder::new("places");
        for upwards in [true, false] {
            let (records, entries) = six_functions(upwards);
            let text = with_record(&records, &entries);
            let file = folder.write(&text).expect("a right table");
            matches(&object(&text), &file).expect("a sound program");
        }
        for (records, entries, why, _, line) in broken_at_each_place() {
            let error = folder
                .write(&with_record(&records, &entries))
                .expect_err(&why);
            assert_eq!(error, format!(": {why} (line {line} of the assembly text)"));
        }
    });
}

/// The same for the relocation that each field needs: another kind, and none. Without one,
/// the line is that of the entry's first.
#[test]
fn every_field_needs_its_relocation_in_every_entry() {
    let (records, entries) = six_functions(true);
    let text = with_record(&records, &entries);
    on_large_stack(|| {
        let folder = Folder::new("each_field");
        for n in [1, 4, 6] {
            for (k, what) in ["start", "end", "unwind record"].into_iter().enumerate() {
                let field = 3 * (n - 1) + k;
                let symbol = if k == 2 { "unwind.0" } else { "_start" };
                let line = 40 + field;
                let own = format!("reloc .pdata {} rva32 {symbol} line {line}\n", 4 * field);
                assert_eq!(text.matches(&own).count(), 1, "{own}");
                let first = 40 + 3 * (n - 1) + usize::from(k == 0);
                for (other, line) in [
                    (own.replace("rva32", "rel32"), line),
                    (String::new(), first),
                ] {
                    let error = folder
                        .write(&text.replacen(&own, &other, 1))
                        .expect_err("it needs one");
                    assert_eq!(
                        error,
                        format!(
                            ": entry {n} of .pdata has no Rva32 relocation for its {what} (line {line} of the assembly text)"
                        )
                    );
                }
            }
        }
    });
}

/// The number of functions in [`hundreds`]. The first 341 entries of a table fill a page.
const COUNT: usize = 400;

/// The entries of [`COUNT`] functions, 12 bytes each. Each has another one of two records than
/// the function before, and the last one ends with the code.
fn hundreds() -> Vec<[i32; 3]> {
    let starts = (0..).step_by(12).take(COUNT);
    let entries: Vec<_> = starts.map(|n| [n, n + 12, 8 * (n / 12 % 2)]).collect();
    assert_eq!(entries[..2], [[0, 12, 0], [12, 24, 8]]);
    entries
}

/// `text`, which has the code of [`HELLO`], with 12 bytes of code for each of [`COUNT`] functions.
fn with_code_for_hundreds(text: &str) -> String {
    let mut code = object(HELLO).sections.swap_remove(0).3;
    let section = |b: &[u8]| format!("section .text align 16 size {}\n{}", b.len(), rows(b));
    let short = section(&code);
    code.resize(12 * COUNT, 0xCC);
    assert_eq!(text.matches(&short).count(), 1);
    text.replacen(&short, &section(&code), 1)
}

/// A table that is longer than a page of memory, over code that is too. Real programs have
/// one, and the tables of the other tests have ten entries at most.
#[test]
fn a_table_of_several_hundred_functions() {
    let with = |entries: &[[i32; 3]]| with_code_for_hundreds(&with_functions(entries));
    let mut entries = hundreds();
    let right = with(&entries);
    let last = "reloc .pdata 4796 rva32 unwind.0 line 1239\n";
    assert_eq!(right.matches(last).count(), 1);
    let wrong_kind = right.replacen(last, &last.replace("rva32", "rel32"), 1);
    entries[COUNT - 1][0] -= 1;
    let refused = [
        (
            with(&entries),
            "entry 400 of .pdata starts before the end of entry 399 (line 1237",
        ),
        (
            wrong_kind,
            "entry 400 of .pdata has no Rva32 relocation for its unwind record (line 1239",
        ),
    ];
    on_large_stack(|| {
        let folder = Folder::new("hundreds");
        let file = folder.write(&right).expect("a right table");
        matches(&object(&right), &file).expect("a sound program");
        let image = pe_image::check(&file).expect("a sound program");
        let starts = (0x1000..).step_by(12).take(COUNT);
        let functions: Vec<_> = starts.map(|n| n..n + 12).collect();
        assert_eq!(image.functions, functions);
        assert!(image.section(".pdata").expect("it is there").size > 4096);
        for (text, want) in &refused {
            let error = folder.write(text).expect_err(want);
            assert_eq!(error, format!(": {want} of the assembly text)"));
        }
    });
}

/// Each rule about the three numbers of an entry and about its record holds behind the first page
/// of a table too. Each case breaks one rule, in the last entry only. The order of the entries
/// and their relocations are in the test above.
#[test]
fn every_rule_holds_after_several_hundred_entries() {
    // The third record is broken, and no entry of the right table has it.
    let mut records = BACKEND.repeat(3);
    records[16] = 9;
    let with = |entries: &[[i32; 3]]| with_code_for_hundreds(&with_record(&records, entries));
    let right = hundreds();
    let [start, end, record] = right[COUNT - 1];
    assert_eq!([start, end, record], [4788, 4800, 8]);
    on_large_stack(|| {
        let folder = Folder::new("after_hundreds");
        let file = folder.write(&with(&right)).expect("a right table");
        matches(&object(&with(&right)), &file).expect("a sound program");
        for (entry, field, why) in [
            (
                [-1, end, record],
                0,
                "entry 400 of .pdata starts outside .text",
            ),
            (
                [end, end + 1, record],
                0,
                "entry 400 of .pdata starts outside .text",
            ),
            (
                [start, start, record],
                1,
                "entry 400 of .pdata ends where it starts, or before",
            ),
            (
                [start, end + 1, record],
                1,
                "entry 400 of .pdata ends outside .text",
            ),
            (
                [start, end, -4],
                2,
                "entry 400 of .pdata has no unwind record in .xdata",
            ),
            (
                [start, end, 24],
                2,
                "entry 400 of .pdata has no unwind record in .xdata",
            ),
            (
                [start, end, record + 2],
                2,
                "the unwind record of entry 400 of .pdata is at 10 in .xdata, and it must be at a multiple of 4",
            ),
            (
                [start, end, 16],
                2,
                "the unwind record of entry 400 of .pdata starts with the byte 9, and it must be 1",
            ),
            (
                [start, start + 3, record],
                2,
                "the unwind record of entry 400 of .pdata has a prologue of 4 bytes, and the function has 3",
            ),
        ] {
            let mut entries = right.clone();
            entries[COUNT - 1] = entry;
            let line = 1237 + field;
            assert_eq!(
                folder.write(&with(&entries)).expect_err(why),
                format!(": {why} (line {line} of the assembly text)")
            );
        }
    });
}

/// The tests' own checker refuses the same tables. Each is put into the finished program of
/// the right one.
#[test]
fn the_checker_refuses_the_same_entries() {
    on_large_stack(|| {
        let folder = Folder::new("checked_places");
        let (records, entries) = six_functions(true);
        let good = folder
            .write(&with_record(&records, &entries))
            .expect("a right table");
        let image = pe_image::check(&good).expect("a sound program");
        let place = |name: &str| image.section(name).expect("it is there");
        let (table, xdata) = (place(".pdata"), place(".xdata"));
        let xdata_at = i32::try_from(xdata.rva).expect("small");
        let with = |records: &[u8], entries: &[[i32; 3]]| {
            let mut file = good.clone();
            file[xdata.at..xdata.at + records.len()].copy_from_slice(records);
            let numbers = entries
                .iter()
                .flat_map(|e| [0x1000 + e[0], 0x1000 + e[1], xdata_at + e[2]]);
            let bytes: Vec<u8> = numbers.flat_map(i32::to_le_bytes).collect();
            file[table.at..table.at + bytes.len()].copy_from_slice(&bytes);
            file
        };
        assert_eq!(with(&records, &entries), good);
        let (records, entries) = six_functions(false);
        pe_image::check(&with(&records, &entries)).expect("the other right table");
        for (records, entries, why, ..) in broken_at_each_place() {
            let error = pe_image::check(&with(&records, &entries)).expect_err(&why);
            let of_the_table = error.contains("unwind record") || error.contains("is out of place");
            assert!(of_the_table, "{error} for {why}");
        }
        // Two rules hide behind others there: an empty function is also shorter than its
        // prologue, and 2 bytes further on is no record. This one is right at both places.
        let records = [1, 0, 1, 0, 0, 0, 0, 0].repeat(6);
        let (_, entries) = six_functions(true);
        pe_image::check(&with(&records, &entries)).expect("a right table");
        for i in [0, 3, 5] {
            let [start, end, record] = entries[i];
            for (entry, want) in [
                ([start, start, record], "is out of place"),
                ([start, end, record + 2], "place is 0x2 and must be 0x0"),
            ] {
                let mut entries = entries.clone();
                entries[i] = entry;
                let error = pe_image::check(&with(&records, &entries)).expect_err(want);
                assert!(error.contains(want), "{error}");
            }
        }
    });
}

/// The record of every function that Efe's backend writes: `push rbp; mov rbp, rsp`.
const BACKEND: [u8; 8] = [1, 4, 2, 5, 4, 3, 1, 0x50];

/// Point 8 of the contract names one frame register, 5, which is `rbp`. Every other one is
/// refused, with the line of the relocation that leads to the record.
#[test]
fn a_frame_register_other_than_rbp_is_refused() {
    on_large_stack(|| {
        let folder = Folder::new("registers");
        for register in 0..16 {
            // The upper four bits aren't the register: 0x50 is a 5 in the wrong half.
            for upper in [0, 0x50] {
                let mut record = BACKEND;
                record[3] = upper + register;
                let text = with_record(&record, &[[0, 63, 0]]);
                let why = match register {
                    0 => "has a step of kind 3, and names no frame register".to_owned(),
                    5 if upper != 0 => {
                        "has the frame offset 5, and with a frame register it must be 0".to_owned()
                    }
                    5 => {
                        let file = folder.write(&text).expect("rbp is allowed");
                        matches(&object(&text), &file).expect("a sound program");
                        continue;
                    }
                    _ => format!(
                        "names the frame register {register}, and it must be 5, which is rbp"
                    ),
                };
                assert_eq!(
                    folder.write(&text).expect_err(&why),
                    format!(
                        ": the unwind record of entry 1 of .pdata {why} (line 42 of the assembly text)"
                    )
                );
            }
        }
    });
}

/// `text` with relocations of `.xdata`, the last section, whose lines are 60, 61 and so on.
fn with_fields(text: &str, relocs: &[(usize, &str, &str)]) -> String {
    let mut text = text.to_owned();
    for (k, (at, how, symbol)) in relocs.iter().enumerate() {
        text += &format!("reloc .xdata {at} {how} {symbol} line {}\n", 60 + k);
    }
    text
}

/// Windows changes an `Addr64` when it moves the program, and an unwind record may not
/// change. So there is none in `.xdata`, whatever it leads to and whether or not a record is
/// there. The other two kinds stay as they are in the file, and are allowed.
#[test]
fn an_absolute_address_in_the_unwind_records_is_refused() {
    // Two records of 8 bytes, and functions that have only the first one.
    let table = with_functions(&[[0, 16, 0], [16, 63, 0]]);
    let start = table.find("section .pdata").expect("it has a table");
    let end = table.find("section .xdata").expect("it has records");
    let without_table = table.replacen(&table[start..end], "", 1);
    let line = |l: &&str| !l.starts_with("reloc .pdata");
    let without_table: String = without_table
        .lines()
        .filter(line)
        .map(|l| format!("{l}\n"))
        .collect();
    assert!(!without_table.contains(".pdata"));
    let near = (0, "rva32", "_start");
    // The relocations, and the number and place of the one that is refused.
    let refused = [
        // At the first, a middle and the last place, and off the grid of 4 bytes.
        (vec![(0, "addr64", "_start")], 0, 0),
        (vec![(5, "addr64", "_start")], 0, 5),
        (vec![(8, "addr64", "_start")], 0, 8),
        // To each other sort of place: data, an import slot, and `.xdata` itself.
        (vec![(0, "addr64", "str.0")], 0, 0),
        (vec![(0, "addr64", "__imp_WriteFile")], 0, 0),
        (vec![(0, "addr64", "unwind.0")], 0, 0),
        // After one that is allowed, and before one.
        (vec![near, (4, "addr64", "_start")], 1, 4),
        (
            vec![near, (4, "rel32", "_start"), (8, "addr64", "_start")],
            2,
            8,
        ),
        (vec![(0, "addr64", "_start"), (8, "rva32", "_start")], 0, 0),
    ];
    on_large_stack(|| {
        let folder = Folder::new("fields");
        for text in [&table, &without_table] {
            let file = folder.write(text).expect("it has no such address");
            matches(&object(text), &file).expect("a sound program");
            for (relocs, k, at) in &refused {
                let text = with_fields(text, relocs);
                assert_eq!(
                    folder.write(&text).expect_err("an absolute address"),
                    format!(
                        ": .xdata has an Addr64 at {at}, which changes when Windows moves the program, \
                         so it must be an Rva32 or a Rel32 (line {} of the assembly text)",
                        60 + k
                    )
                );
            }
        }
        // The backend's record again, whose last 4 bytes come from a relocation.
        for (field, how, symbol) in COMPLETED {
            let record = [&BACKEND[..4], &i32::to_le_bytes(field)[..]].concat();
            let text = with_record(&record, &[[0, 63, 0]]);
            let text = with_fields(&text, &[(4, how, symbol)]);
            let file = folder.write(&text).expect("it doesn't change");
            matches(&object(&text), &file).expect("a sound program");
            let image = pe_image::check(&file).expect("a sound program");
            let at = image.section(".xdata").expect("it is there").at;
            assert_eq!(file[at..at + 8], BACKEND, "{how}");
        }
    });
}

/// What the last 4 bytes of [`BACKEND`] are before their relocation, its kind and its symbol.
/// `_start` is 0x1000 bytes after the program's start, and `unwind.0` is 8 bytes before the
/// end of the field.
const COMPLETED: [(i32, &str, &str); 2] = [
    (0x5001_0304 - 0x1000, "rva32", "_start"),
    (0x5001_0304 + 8, "rel32", "unwind.0"),
];

/// Four programs that an independent check made from `frames.s` when both of these records
/// were still allowed. Run by Windows, they crashed or never ended.
#[test]
fn the_programs_that_crashed_or_never_ended_are_refused() {
    let record = "  01 04 02 05 04 03 01 50\n";
    assert_eq!(FRAMES.matches(record).count(), 1);
    let address = "reloc .xdata 0 addr64 _start line 150\n";
    let changes = |line: &str| {
        format!(
            ".xdata has an Addr64 at 0, which changes when Windows moves the program, \
             so it must be an Rva32 or a Rel32 (line {line} of the assembly text)"
        )
    };
    let names = |register: usize| {
        format!(
            "the unwind record of entry 1 of .pdata names the frame register {register}, \
             and it must be 5, which is rbp (line 131 of the assembly text)"
        )
    };
    let cases = [
        // At the preferred address this is the right record. It crashed at every other one.
        ("  01 f4 01 c5 02 03 01 50\n", address, changes("150")),
        // `.quad _start + 1`, which is a right record there too. It never ended.
        ("  01 00 00 00 00 00 00 00\n", address, changes("150")),
        // `rsp`, which crashed, and `rcx`, with which it never ended.
        ("  01 04 02 04 04 03 01 50\n", "", names(4)),
        ("  01 04 02 01 04 03 01 50\n", "", names(1)),
    ];
    on_large_stack(|| {
        let folder = Folder::new("crashed");
        for (other, end, why) in cases {
            let text = FRAMES.replacen(record, other, 1) + end;
            let error = folder.write(&text).expect_err(&why);
            assert_eq!(error, format!(": {why}"));
        }
    });
}

/// `frames.s` with another record for all of its functions.
fn frames_with(record: &[u8]) -> String {
    let own = "section .xdata align 4 size 8\n  01 04 02 05 04 03 01 50\n";
    assert_eq!(FRAMES.matches(own).count(), 1);
    let other = format!(
        "section .xdata align 4 size {}\n{}",
        record.len(),
        rows(record)
    );
    FRAMES.replacen(own, &other, 1)
}

/// `rbp` is set twice, and found right both times.
const SET_TWICE: [u8; 12] = [1, 4, 3, 5, 4, 3, 4, 3, 1, 0x50, 0, 0];

/// 13 more programs of the independent check, all `frames.s` with another record, and what each
/// did on Windows before the third refusal. Its functions begin with `push rbp; mov rbp, rsp`,
/// and most of the records say something else. None of the broken programs is run here.
#[test]
fn records_for_another_prologue_and_what_becomes_of_them() {
    let offset =
        |n: usize| format!("has the frame offset {n}, and with a frame register it must be 0");
    let last = |step: usize| {
        format!(
            "has no push of register 5 in step {step}, and with a frame register the last step, \
             which is the first in the code, must be one"
        )
    };
    let push = |register: usize, step: usize| {
        format!(
            "pushes register {register} in step {step}, and with a frame register only the last \
             step may be a push"
        )
    };
    let mut long = vec![1, 4, 254, 5];
    (0..251).for_each(|_| long.extend([4, 0xF2]));
    long.extend([4, 0x30, 4, 3, 1, 0x50]);
    let refused: [(&str, Vec<u8>, String); 11] = [
        // `rsp` in place of `rbp`: it never ended. Beside it: 0xC0000005. Before the `mov` it did
        // no harm, and is refused because every push is, except the one of `rbp`.
        ("rsp", vec![1, 4, 2, 5, 4, 3, 1, 0x40], last(2)),
        (
            "rsp too",
            vec![1, 4, 3, 5, 4, 3, 1, 0x50, 1, 0x40, 0, 0],
            last(3),
        ),
        (
            "rsp, harmless",
            vec![1, 4, 3, 5, 4, 0x40, 4, 3, 1, 0x50, 0, 0],
            push(4, 1),
        ),
        // The frame register set after the push, besides and only there. Neither ended.
        (
            "set again",
            vec![1, 4, 3, 5, 4, 3, 1, 0x50, 1, 3, 0, 0],
            last(3),
        ),
        ("set late", vec![1, 4, 2, 5, 4, 0x50, 4, 3], last(2)),
        // A frame offset. Neither ended.
        ("offset 1", vec![1, 4, 2, 0x15, 4, 3, 1, 0x50], offset(1)),
        ("offset 15", vec![1, 4, 2, 0xF5, 4, 3, 1, 0x50], offset(15)),
        // `rbx`, or no push. They never ended, or ended with 0xC0000005.
        ("rbx", vec![1, 4, 2, 5, 4, 3, 1, 0x30], last(2)),
        (
            "rbx too",
            vec![1, 4, 3, 5, 4, 3, 1, 0x50, 1, 0x30, 0, 0],
            last(3),
        ),
        ("rbx after 251 steps", long, push(3, 252)),
        ("no push", vec![1, 4, 1, 5, 4, 3, 0, 0], last(1)),
    ];
    // Without a frame register the record says that the function has no frame at all. This
    // program ended with 0xC0000005. The writer doesn't compare a record with the code, and a
    // function without a frame needs this record, so it can't refuse it.
    let written = [SET_TWICE.to_vec(), vec![1, 0, 0, 0]];
    on_large_stack(|| {
        let folder = Folder::new("prologues");
        for (name, record, why) in &refused {
            let error = folder.write(&frames_with(record)).expect_err(name);
            assert_eq!(
                error,
                format!(
                    ": the unwind record of entry 1 of .pdata {why} (line 131 of the assembly text)"
                ),
                "{name}"
            );
        }
        for record in &written {
            let text = frames_with(record);
            let file = folder.write(&text).expect("it is allowed");
            matches(&object(&text), &file).expect("a sound program");
        }
    });
}

/// The tests' own checker refuses an address in `.xdata` too. The writer makes no such file,
/// so the only entry of `.reloc` is led from `.data` to there.
#[test]
fn the_checker_refuses_a_corrected_unwind_record() {
    on_large_stack(|| {
        let folder = Folder::new("corrected");
        // The record twice, so that a field of 8 bytes has more than one place there.
        let one = "section .xdata align 4 size 8\n  01 04 02 05 04 03 01 50\n";
        assert_eq!(FRAMES.matches(one).count(), 1);
        let two = one
            .replace("size 8", "size 16")
            .replace(" 50\n", " 50 01 04 02 05 04 03 01 50\n");
        let mut file = folder
            .write(&FRAMES.replace(one, &two))
            .expect("it is written");
        let image = pe_image::check(&file).expect("a sound program");
        let place = |name: &str| image.section(name).expect("it is there");
        let (data, records) = (place(".data").rva, place(".xdata").rva);
        assert_eq!(image.addresses, [data]);
        let block = place(".reloc").at;
        let page = u32::try_from(records).expect("small").to_le_bytes();
        file[block..block + 4].copy_from_slice(&page);
        // The first place, two in the middle and the last. The lowest byte of the correction
        // is that of its place in the page.
        for at in [0, 1, 4, 8] {
            file[block + 8] = at;
            assert_eq!(
                pe_image::check(&file).err(),
                Some(format!(
                    "the correction at {:#x} is in .xdata",
                    records + usize::from(at)
                ))
            );
        }
    });
}

/// Every function is in `.text` and has a byte at least. Each case breaks this in one way.
#[test]
fn an_entry_that_leads_out_of_the_code_is_refused() {
    let start = "entry 1 of .pdata starts outside .text";
    let end = "entry 1 of .pdata ends outside .text";
    let empty = "entry 1 of .pdata ends where it starts, or before";
    // The first two fields: what each one leads to, and how far from there. `_start` is
    // where `.text` starts, and its 63 bytes are all that `.text` has.
    let cases = [
        (("_start", 0), ("_start", 63), None),
        (("_start", 62), ("_start", 63), None),
        // One byte before `.text`, at its end, and in three other sections.
        (("_start", -1), ("_start", 63), Some((start, 40))),
        (("_start", 63), ("_start", 64), Some((start, 40))),
        (("str.0", 0), ("str.0", 1), Some((start, 40))),
        (
            ("__imp_WriteFile", 0),
            ("__imp_WriteFile", 8),
            Some((start, 40)),
        ),
        (("unwind.0", 0), ("unwind.0", 1), Some((start, 40))),
        (("_start", 0), ("_start", 64), Some((end, 41))),
        (("_start", 0), ("str.0", 0), Some((end, 41))),
        (("_start", 0), ("__imp_WriteFile", 0), Some((end, 41))),
        // From 2^31 on a place is a large number, not a negative one.
        (("_start", 0), ("_start", i32::MAX), Some((end, 41))),
        (("_start", i32::MAX), ("_start", 63), Some((start, 40))),
        (("_start", 0), ("_start", 0), Some((empty, 41))),
        (("_start", 2), ("_start", 1), Some((empty, 41))),
        (("_start", 0), ("_start", -1), Some((empty, 41))),
    ];
    on_large_stack(|| {
        let folder = Folder::new("outside");
        for (first, second, want) in cases {
            let bytes = [first.1, second.1, 0].map(i32::to_le_bytes).concat();
            let relocs = [
                (0, "rva32", first.0),
                (4, "rva32", second.0),
                (8, "rva32", "unwind.0"),
            ];
            let text = with_table(&bytes, &relocs);
            // A record without a prologue, so that a function can have a single byte.
            let text = text.replace("01 04 02 05 04 03 01 50", "01 00 00 00 00 00 00 00");
            match (folder.write(&text), want) {
                (Ok(file), None) => matches(&object(&text), &file).expect("a sound program"),
                (Err(error), Some((why, line))) => {
                    assert_eq!(error, format!(": {why} (line {line} of the assembly text)"))
                }
                (written, _) => panic!("{first:?} {second:?}: {:?}", written.map(|b| b.len())),
            }
        }
    });
}

/// The bytes and relocations of a `.pdata`, why it is refused, and the line that is named.
type Unrelocated<'a> = (
    Vec<u8>,
    Vec<(usize, &'a str, &'a str)>,
    String,
    Option<usize>,
);

/// Each field needs an `Rva32` of its own. In every case here the finished program would
/// have the right numbers in its table all the same, so nothing else can notice it.
#[test]
fn a_field_of_an_entry_without_its_relocation_is_refused() {
    // `.text` is at 0x1000, `.pdata` at 0x3000, and `.xdata` at 0x4000.
    let (good, code, record) = ("rva32", "_start", "unwind.0");
    let table = |fields: &[i32]| fields.iter().flat_map(|n| n.to_le_bytes()).collect();
    // Two fields as one address, or one across parts of two: what is in them before.
    let with = |fields: &[i32], at: usize, addend: &[u8]| {
        let mut bytes: Vec<u8> = table(fields);
        bytes[at..at + addend.len()].copy_from_slice(addend);
        bytes
    };
    let absolute = |low: i64, high: i64| ((high << 32) + low - 0x1_4000_1000).to_le_bytes();
    let one = |k: usize, what: &str| {
        format!("entry {k} of .pdata has no Rva32 relocation for its {what}")
    };
    let cases: [Unrelocated; 15] = [
        // One is missing: the line is that of the entry's first one.
        (
            table(&[0x1000, 63, 0]),
            vec![(4, good, code), (8, good, record)],
            one(1, "start"),
            Some(40),
        ),
        (
            table(&[0, 0x103F, 0]),
            vec![(0, good, code), (8, good, record)],
            one(1, "end"),
            Some(40),
        ),
        (
            table(&[0, 63, 0x4000]),
            vec![(0, good, code), (4, good, code)],
            one(1, "unwind record"),
            Some(40),
        ),
        // Only the last one is left, and only the first one.
        (
            table(&[0x1000, 0x103F, 0]),
            vec![(8, good, record)],
            one(1, "start"),
            Some(40),
        ),
        (
            table(&[0, 0x103F, 0x4000]),
            vec![(0, good, code)],
            one(1, "end"),
            Some(40),
        ),
        // The entry has none, and its number has to do. No other entry's line is given.
        (
            table(&[0x1000, 0x103F, 0x4000]),
            vec![],
            one(1, "start"),
            None,
        ),
        (
            table(&[0, 16, 0, 0x1010, 0x103F, 0x4000]),
            vec![(0, good, code), (4, good, code), (8, good, record)],
            one(2, "start"),
            None,
        ),
        (
            table(&[0x1000, 0x1010, 0x4000, 16, 63, 0]),
            vec![(12, good, code), (16, good, code), (20, good, record)],
            one(1, "start"),
            None,
        ),
        // The second entry's own first one, which isn't the table's.
        (
            table(&[0, 16, 0, 16, 63, 0x4000]),
            vec![
                (0, good, code),
                (4, good, code),
                (8, good, record),
                (12, good, code),
                (16, good, code),
            ],
            one(2, "unwind record"),
            Some(43),
        ),
        // Another kind: the line is its own.
        (
            table(&[0x3004, 63, 0]),
            vec![(0, "rel32", code), (4, good, code), (8, good, record)],
            one(1, "start"),
            Some(40),
        ),
        (
            table(&[0, 0x3008 + 63, 0]),
            vec![(0, good, code), (4, "rel32", code), (8, good, record)],
            one(1, "end"),
            Some(41),
        ),
        (
            with(&[0, 0, 0], 0, &absolute(0x1000, 0x103F)),
            vec![(0, "addr64", code), (8, good, record)],
            one(1, "start"),
            Some(40),
        ),
        (
            with(&[0, 0, 0], 4, &absolute(0x103F, 0x4000)),
            vec![(0, good, code), (4, "addr64", code)],
            one(1, "end"),
            Some(41),
        ),
        // The right kind, over a part of its field and of the next one, which can be in
        // the next entry.
        (
            with(&[0, 0x103F, 0x4000], 5, &(0x10_i32 - 0x1000).to_le_bytes()),
            vec![(0, good, code), (5, good, code)],
            one(1, "end"),
            Some(41),
        ),
        (
            with(
                &[0, 16, 0x4000, 0x1010, 63, 0],
                10,
                &(0x1010_0000_i32 - 0x1000).to_le_bytes(),
            ),
            vec![
                (0, good, code),
                (4, good, code),
                (10, good, code),
                (16, good, code),
                (20, good, record),
            ],
            one(1, "unwind record"),
            Some(42),
        ),
    ];
    on_large_stack(|| {
        let folder = Folder::new("fields");
        for (bytes, relocs, why, line) in &cases {
            let error = folder.write(&with_table(bytes, relocs)).expect_err(why);
            let at = line.map(|n| format!(" (line {n} of the assembly text)"));
            assert_eq!(error, format!(": {why}{}", at.unwrap_or_default()));
        }
    });
}

/// What a text can't say: a `Target`, wrong numbers of symbols, and numbers near the ends
/// of an `i64`.
#[test]
fn a_wrong_target_or_number_is_an_internal_error() {
    let entry = r#"
import object;
import pe.read as reader;
import pe.write as writer;

fn main(args: list[str]) -> Result[i64, str] {
    let read = match read_text(args[0]) {
        Result.Ok(v: text) => reader.read(text),
        Result.Err(..) => { return Result.Err(e: "no file"); }
    };
    match read {
        Result.Ok(v: o) => { show(o); Result.Ok(v: 0) }
        Result.Err(e) => Result.Err(e: e.why),
    }
}

fn show(o: object.Object) {
    let fine = object.Target(entry: "_start", stack_reserve: 8192, stack_commit: 8192);
    try(o, fine);
    try(o, object.Target(entry: "str.0", stack_reserve: 8192, stack_commit: 4096));
    try(o, object.Target(entry: "__imp_WriteFile", stack_reserve: 8192, stack_commit: 4096));
    try(o, object.Target(entry: "_start", stack_reserve: 8192, stack_commit: 12288));
    try(o, object.Target(entry: "_start", stack_reserve: 8191, stack_commit: 4096));
    try(o, object.Target(entry: "_start", stack_reserve: 8192, stack_commit: 100));
    try(o, object.Target(entry: "_start", stack_reserve: 8192, stack_commit: -4096));
    let mut a = o;
    a.symbols[1].place = object.Place.Slot(import: 1);
    try(a, fine);
    let mut b = o;
    b.symbols = pop(b.symbols);
    b.relocs = pop(b.relocs);
    try(b, fine);
    let mut c = o;
    c.relocs[0].symbol = object.SymbolId(n: 5);
    try(c, fine);
    // Sizes to which nothing can be added, and a field at such a place.
    for size in [9223372036854775807, 9223372036854763000] {
        let mut d = o;
        d.sections = push(d.sections, object.Section(kind: object.Kind.Bss, align: 16, data: [], size: size));
        try(d, fine);
    }
    let mut e = o;
    e.relocs[3].offset = 9223372036854775807;
    try(e, fine);
}

fn try(o: object.Object, t: object.Target) {
    match writer.write(o, t) {
        Result.Ok(v: b) => print("written", len(b)),
        Result.Err(e) => print(e.line, e.col, e.why),
    }
}
"#;
    on_large_stack(|| {
        let folder = Folder::new("target");
        let input = folder.file("in.txt");
        std::fs::write(&input, HELLO).expect("write the object");
        let printed = run(&compile(entry), &[&input]).expect("it runs");
        let outside = "0 0 internal error: a broken object: symbol __imp_GetStdHandle is outside its section, or its import is missing or out of order";
        let want = [
            "written 1536",
            "19 0 the entry `str.0` is in .rdata, and it must be in .text",
            "13 0 the entry `__imp_WriteFile` is an import, and it must be in .text",
            "0 0 internal error: a stack of 8192 bytes with 12288 committed",
            "0 0 internal error: a stack of 8191 bytes with 4096 committed",
            "0 0 internal error: a stack of 8192 bytes with 100 committed",
            "0 0 internal error: a stack of 8192 bytes with -4096 committed",
            outside,
            "0 0 internal error: a broken object: an import has no symbol",
            "0 0 internal error: a broken object: the relocation of line 7 has no symbol",
            "0 0 .bss has 9223372036854775807 bytes, more than the 1996488704 that Windows 11 took for a whole program when it was measured (build 26300)",
            "0 0 .bss has 9223372036854763000 bytes, more than the 1996488704 that Windows 11 took for a whole program when it was measured (build 26300)",
            "0 0 internal error: a broken object: the relocation of line 15 is outside its section's bytes",
        ];
        assert_eq!(printed.lines().collect::<Vec<_>>(), want);
    });
}

/// The reader of the text form takes only what `object.text` writes.
#[test]
fn a_text_that_is_not_canonical_names_its_place() {
    let cases: Vec<(String, &str)> = vec![
        (
            String::new(),
            "1:1: `object.text` writes this in another way or order",
        ),
        (changed("object 1", "object 2"), "1:1: expected `object 1`"),
        (
            HELLO.replace('\n', "\r\n"),
            "1:9: only visible ASCII and spaces can be here",
        ),
        (
            changed("str.0 .rdata", "str.é .rdata"),
            "11:12: only visible ASCII and spaces can be here",
        ),
        (
            changed("  48 65", "  4g 65"),
            "8:3: expected a byte of two hexadecimal digits",
        ),
        (
            changed("21 0d 0a", "21 0d 0"),
            "8:39: expected a byte of two hexadecimal digits",
        ),
        (
            changed("  48 65", "  4C 65"),
            "8:3: expected a byte of two hexadecimal digits",
        ),
        (
            changed("  48 65 6c", "  48 65  6c"),
            "8:9: expected a byte of two hexadecimal digits",
        ),
        (
            changed("  48 65 6c", "  48 65_6c"),
            "8:8: `object.text` writes this in another way or order",
        ),
        (
            HELLO
                .replace("section .rdata align 1 size 13\n", "")
                .replace("str.0 .rdata", "str.0 .text"),
            "6:47: `object.text` writes this in another way or order",
        ),
        (
            changed(
                "symbol _start .text 0 line 4\n",
                "symbol _start .text 0 line 4\n  00\n",
            ),
            "10:1: bytes outside a section",
        ),
        (
            changed("section .rdata", "section .tls"),
            "7:1: no section is called `.tls`",
        ),
        (
            changed("size 13", "size x"),
            "7:1: expected a number as word 6, and here is `x`",
        ),
        (
            changed("size 13", "size 1000000000000000000"),
            "7:1: expected a number as word 6, and here is `1000000000000000000`",
        ),
        (
            changed("size 13", "size 013"),
            "7:29: `object.text` writes this in another way or order",
        ),
        (
            changed("size 13", "size 13 "),
            "7:1: expected 6 words, and here are 7",
        ),
        (
            changed("symbol str.0 .rdata", "symbol str.0 .data"),
            "11:1: no section `.data` before this line",
        ),
        (
            changed("reloc .text 21 rel32 str.0", "reloc .text 21 rel32 str.1"),
            "15:1: no symbol `str.1` before this line",
        ),
        (
            changed("reloc .text 21 rel32", "reloc .text 21 rel64"),
            "15:1: no relocation is called `rel64`",
        ),
        (
            changed("reloc .text 21", "reloc .rsrc 21"),
            "15:1: no section `.rsrc` before this line",
        ),
        (
            changed("reloc .text 21", "relocs .text 21"),
            "15:1: expected `section`, `symbol`, `import` or `reloc`",
        ),
        (
            changed("reloc .text 21", "\nreloc .text 21"),
            "15:1: expected `section`, `symbol`, `import` or `reloc`",
        ),
        (
            format!("{HELLO}\n"),
            "18:1: expected `section`, `symbol`, `import` or `reloc`",
        ),
        (
            HELLO.trim_end().to_owned(),
            "17:47: `object.text` writes this in another way or order",
        ),
        (
            format!("{HELLO}section .bss align 1 size 1\n"),
            "9:2: `object.text` writes this in another way or order",
        ),
    ];
    on_large_stack(|| {
        let folder = Folder::new("text");
        for (text, want) in &cases {
            let error = folder.write(text).expect_err(want);
            assert_eq!(error, format!(":{want}"), "for:\n{text}");
        }
    });
}

/// Every line left out, doubled or swapped with the next one: the driver refuses the
/// text with an error, or writes a sound program for it.
#[test]
fn edited_lines_give_an_error_or_a_sound_program() {
    let lines: Vec<&str> = HELLO.lines().collect();
    let mut edits = Vec::new();
    for i in 0..lines.len() {
        let mut without = lines.clone();
        without.remove(i);
        edits.push(without);
        let mut twice = lines.clone();
        twice.insert(i, lines[i]);
        edits.push(twice);
        if i + 1 < lines.len() {
            let mut swapped = lines.clone();
            swapped.swap(i, i + 1);
            edits.push(swapped);
        }
    }
    on_large_stack(|| {
        let folder = Folder::new("lines");
        let mut written = 0;
        for lines in &edits {
            let text = lines.join("\n") + "\n";
            if let Ok(file) = folder.write(&text) {
                matches(&object(&text), &file).unwrap_or_else(|e| panic!("{e} for:\n{text}"));
                written += 1;
            }
        }
        // Two symbols, or two bytes' lines, can change places.
        assert!((5..edits.len() / 2).contains(&written), "{written}");
    });
}

/// How long a program may run that a test starts. None needs more than a second or two, but
/// the machine may be slow and busy.
const LIMIT: Duration = Duration::from_secs(60);

/// A program that a test started, and its name in an error.
struct Started {
    child: Child,
    name: String,
}

impl Started {
    fn new(name: &str, command: &mut Command) -> Self {
        let command = command.stdin(Stdio::null());
        let command = command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = command.spawn();
        Self {
            child: child.unwrap_or_else(|e| panic!("{name} doesn't start: {e}")),
            name: name.to_owned(),
        }
    }

    /// Waits for the program's end, and returns its output and its exit code. After `limit` it
    /// ends this one program by its own handle, and the error has the name.
    fn finish(mut self, limit: Duration) -> Result<Output, String> {
        // Read while the program runs, because a full pipe would stop it.
        fn read(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
            std::thread::spawn(move || {
                let mut all = Vec::new();
                pipe.read_to_end(&mut all).expect("read a pipe");
                all
            })
        }
        let begin = Instant::now();
        let stdout = read(self.child.stdout.take().expect("a pipe"));
        let stderr = read(self.child.stderr.take().expect("a pipe"));
        let late = loop {
            if self.child.try_wait().expect("ask for its end").is_some() {
                break false;
            }
            if begin.elapsed() >= limit {
                self.child.kill().expect("end the program");
                break true;
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        let output = Output {
            status: self.child.wait().expect("wait for its end"),
            stdout: stdout.join().expect("stdout"),
            stderr: stderr.join().expect("stderr"),
        };
        if late {
            return Err(format!(
                "{} didn't end within {limit:?}, so the test ended it. It had written {} bytes",
                self.name,
                output.stdout.len()
            ));
        }
        Ok(output)
    }
}

/// Also when a test fails before the program's end, so that none runs on.
impl Drop for Started {
    fn drop(&mut self) {
        // For a program that has ended, this does nothing.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Runs a program to its end, which must come within [`LIMIT`].
fn finished(name: &str, command: &mut Command) -> Output {
    let output = Started::new(name, command).finish(LIMIT);
    output.unwrap_or_else(|e| panic!("{e}"))
}

/// The limit itself: the error names the program, and another one of the same file runs on.
#[test]
fn a_program_that_never_ends_is_ended_and_named() {
    let folder = Folder::new("endless");
    let file = folder.file("endless.efe");
    std::fs::write(&file, "fn main() {\n    while true { }\n}\n").expect("write it");
    let start = |name: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_efe"));
        Started::new(name, command.arg("run").arg(&file))
    };
    let (first, mut second) = (start("the first"), start("the second"));
    assert_eq!(
        first.finish(Duration::from_millis(300)).err().as_deref(),
        Some("the first didn't end within 300ms, so the test ended it. It had written 0 bytes")
    );
    let end = second.child.try_wait().expect("ask for its end");
    assert_eq!(end, None, "only the first was to be ended");
}

/// `efe run` on the driver, from a folder of the caller's choice.
fn efe_run(from: &Path, args: &[&str]) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_efe"));
    command.current_dir(from).arg("run");
    command.arg(root().join("compiler/pe_check.efe"));
    let out = finished("efe run", command.arg("--").args(args));
    assert_eq!(out.stdout, b"", "the driver prints nothing");
    (
        out.status.code(),
        String::from_utf8(out.stderr).expect("text"),
    )
}

/// The command as a user runs it: the same bytes from any folder and under any name,
/// and an error leaves an earlier program as it was.
#[test]
fn the_command_writes_the_same_bytes_anywhere_and_nothing_on_an_error() {
    let folder = Folder::new("command");
    let input = folder.file("hello.obj.txt");
    std::fs::write(&input, HELLO).expect("write the object");
    let elsewhere = folder.0.join("a folder with spaces, ş");
    std::fs::create_dir_all(&elsewhere).expect("make a folder");

    let one = folder.file("one.exe");
    assert_eq!(efe_run(&root(), &[&input, &one]), (Some(0), String::new()));
    let relative = ["../hello.obj.txt", "two.exe"];
    assert_eq!(efe_run(&elsewhere, &relative), (Some(0), String::new()));
    let bytes = std::fs::read(&one).expect("read the program");
    assert_eq!(
        std::fs::read(elsewhere.join("two.exe")).expect("read"),
        bytes
    );
    matches(&object(HELLO), &bytes).expect("a sound program");

    std::fs::write(&input, changed("symbol _start", "symbol _main")).expect("write");
    let (code, error) = efe_run(&root(), &[&input, &one]);
    assert_eq!(code, Some(4));
    assert!(
        error.contains("the entry `_start` isn't defined"),
        "{error}"
    );
    let (code, error) = efe_run(&root(), &[&folder.file("missing.txt"), &one]);
    assert_eq!(code, Some(4));
    assert!(error.contains("missing.txt: "), "{error}");
    let (code, error) = efe_run(&root(), &[&input]);
    assert_eq!(code, Some(4));
    assert!(
        error.contains("usage: efe run compiler/pe_check.efe"),
        "{error}"
    );
    assert_eq!(std::fs::read(&one).expect("still there"), bytes);
}

/// Runs a program on Windows, and returns its output and its exit code. The file must
/// still be there and unchanged afterwards. If it isn't, a virus scanner may have taken
/// it, and that is to be reported, not worked around.
#[cfg(windows)]
fn run_program(folder: &Folder, name: &str, file: &[u8]) -> (Vec<u8>, Option<i32>) {
    let path = folder.0.join(format!("{}.exe", name.replace(' ', "_")));
    std::fs::write(&path, file).expect("write the program");
    let out = finished(&path.display().to_string(), &mut Command::new(&path));
    assert_eq!(out.stderr, b"", "{name}");
    let after = std::fs::read(&path);
    let after = after.unwrap_or_else(|e| panic!("{} is gone: {e}", path.display()));
    assert_eq!(after, file, "{} was changed", path.display());
    (out.stdout, out.status.code())
}

/// The limit for a program of the writer: `jmp` to itself is its first instruction. Windows
/// keeps the file of a program that still runs, so removing it shows that this one ended.
#[cfg(windows)]
#[test]
fn windows_ends_a_program_that_never_ends() {
    on_large_stack(|| {
        let folder = Folder::new("jmp");
        let file = folder.write(&changed("  48 83 ec 38", "  eb fe ec 38"));
        let path = folder.file("jmp.exe");
        std::fs::write(&path, file.expect("it is written")).expect("write the program");
        let started = Started::new("jmp.exe", &mut Command::new(&path));
        let error = started.finish(Duration::from_millis(300)).err();
        let want = "jmp.exe didn't end within 300ms, so the test ended it. It had written 0 bytes";
        assert_eq!(error.as_deref(), Some(want));
        // A virus scanner may hold the file for a moment.
        let begin = Instant::now();
        while let Err(e) = std::fs::remove_file(&path) {
            assert!(begin.elapsed() < LIMIT / 4, "it still runs: {e}");
            std::thread::sleep(Duration::from_millis(20));
        }
    });
}

/// The text, and exit codes of the program's own choice, 0xC0000005 among them.
#[cfg(windows)]
#[test]
fn windows_runs_the_program_and_gets_its_exit_code() {
    on_large_stack(|| {
        let folder = Folder::new("run");
        for code in [42_i32, 0, 1, 255, 0x1234_5678, -0x3FFF_FFFB] {
            let [a, b, c, d] = code.to_le_bytes();
            let mov = format!("b9 {a:02x} {b:02x} {c:02x} {d:02x} ff");
            let text = changed("b9 2a 00 00 00 ff", &mov);
            let file = folder.write(&text).expect("it is written");
            let (output, exit) = run_program(&folder, &format!("hello {code}"), &file);
            assert_eq!(output, b"Hello, Efe!\r\n");
            assert_eq!(exit, Some(code));
        }
    });
}

/// A program that is right only if its addresses, its variables, its zeros and its
/// functions from three DLLs are.
#[cfg(windows)]
#[test]
fn windows_corrects_the_addresses_that_a_program_uses() {
    let crc = |bytes: &[u8]| {
        let bit = |c: u32| (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg());
        let byte = |c: u32, b: &u8| (0..8).fold(c ^ u32::from(*b), |c, _| bit(c));
        !bytes.iter().fold(!0, byte)
    };
    assert_eq!(crc(b"123456789"), 0xCBF4_3926, "the known example");
    on_large_stack(|| {
        let folder = Folder::new("pointers");
        let file = folder.write(POINTERS).expect("it is written");
        matches(&object(POINTERS), &file).expect("a sound program");
        let (output, exit) = run_program(&folder, "pointers", &file);
        assert_eq!(output, b"one\ntwo\nthree\n");
        let want = crc(&output) ^ u32::from(14_u16.swap_bytes());
        assert_eq!(exit, Some(i32::from_le_bytes(want.to_le_bytes())));
    });
}

/// Runs a program that sends back the address of `_start` and its memory from there to its
/// end. Every byte must be the one that [`pe_image::Image::load`] expects for the address
/// that Windows chose. Only what Windows writes into the import slots isn't known here.
#[cfg(windows)]
fn loads_as_expected(folder: &Folder, name: &str, file: &[u8]) {
    let image = pe_image::check(file).expect("a sound program");
    let (output, exit) = run_program(folder, name, file);
    assert_eq!(exit, Some(42), "{name}");
    assert_eq!(output.len(), 8 + image.size - image.entry, "{name}");
    let eight = |at: usize| u64::from_le_bytes(output[at..at + 8].try_into().expect("8 bytes"));
    let base = eight(0) - image.entry as u64;
    // Only then does the comparison show that Windows corrected anything.
    assert_ne!(base, pe_image::PREFERRED, "{name}: Windows didn't move it");
    let slot = |i: &pe_image::Import| eight(8 + i.slot - image.entry);
    for i in &image.imports {
        let inside = (base..base + image.size as u64).contains(&slot(i));
        assert!(slot(i) != 0 && !inside, "{name}: {i:?} is {:#x}", slot(i));
    }
    let want = image.load(base, slot);
    let differs = (image.entry..image.size).find(|&at| output[8 + at - image.entry] != want[at]);
    assert_eq!(differs, None, "{name}, loaded at {base:#x}");
}

/// Windows loads each program at an address of its own choice, with every byte as expected.
#[cfg(windows)]
#[test]
fn windows_loads_every_byte_as_expected_and_somewhere_else() {
    on_large_stack(|| {
        let folder = Folder::new("dump");
        for (name, file) in programs_with_addresses() {
            loads_as_expected(&folder, name, file);
        }
    });
}

/// The control for the test above: Windows corrects an address because `.reloc` names it.
/// Without its entry, the same address stays as the file has it.
#[cfg(windows)]
#[test]
fn windows_leaves_an_address_alone_that_the_table_does_not_name() {
    on_large_stack(|| {
        let folder = Folder::new("unnamed");
        let (name, file) = &programs_with_addresses()[1];
        assert_eq!(*name, "one address");
        let image = pe_image::check(file).expect("a sound program");
        // The entry is the word after the block's page and size. A 0 there is a filler.
        let entry = image.section(".reloc").expect("it has an address").at + 8;
        let field = image.addresses[0];
        for named in [true, false] {
            let mut file = file.clone();
            if !named {
                file[entry..entry + 2].fill(0);
            }
            let (output, exit) = run_program(&folder, &format!("named {named}"), &file);
            assert_eq!(exit, Some(42));
            let eight =
                |at: usize| u64::from_le_bytes(output[at..at + 8].try_into().expect("8 bytes"));
            let base = eight(0) - 0x1000;
            assert_ne!(base, pe_image::PREFERRED, "Windows didn't move it");
            let want = if named { base } else { pe_image::PREFERRED };
            assert_eq!(eight(8 + field - 0x1000), want + field as u64);
        }
    });
}

/// One walk of the stack by `frames.s`: where it started, and the addresses that Windows
/// found, from the innermost frame out. An address outside the program is `None`.
#[cfg(windows)]
struct Walk {
    fault: Option<usize>,
    found: Vec<Option<usize>>,
}

/// The walks in the output of `frames.s`, whose entry is the program's 0x1000th byte.
#[cfg(windows)]
fn walks(output: &[u8], size: usize) -> Vec<Walk> {
    let read = |walk: &[u8]| {
        let words = walk.chunks(8);
        let words: Vec<u64> = words
            .map(|w| u64::from_le_bytes(w.try_into().expect("whole words")))
            .collect();
        let base = words[0] - 0x1000;
        assert_ne!(base, pe_image::PREFERRED, "Windows didn't move it");
        let place = |word: u64| {
            let at = usize::try_from(word.checked_sub(base)?).ok()?;
            (at < size).then_some(at)
        };
        let count = usize::try_from(words[2]).expect("a small number");
        Walk {
            fault: place(words[1]),
            found: words[3..3 + count].iter().map(|&w| place(w)).collect(),
        }
    };
    assert_eq!(output.len() % 520, 0, "each walk has 65 words");
    output.chunks(520).map(read).collect()
}

/// Runs `frames.s`, or `text` that is a variant of it. Windows must find every caller by the
/// tables: from the innermost of 25 frames, with frames of 32 to 8,192 bytes, and from the
/// filter that it calls after a fault there.
#[cfg(windows)]
fn walks_the_stack(folder: &Folder, name: &str, text: &str) {
    let file = folder.write(text).expect("it is written");
    let o = object(text);
    matches(&o, &file).expect("a sound program");
    let image = pe_image::check(&file).expect("a sound program");
    let memory = image.load(pe_image::PREFERRED, |_| 0);
    let (output, exit) = run_program(folder, name, &file);
    assert_eq!(exit, Some(7), "the filter ends the program");
    let walks = walks(&output, image.size);
    assert_eq!(walks.len(), 2);

    // The function around an address, and its start.
    let function = |at: usize| {
        let all = image.functions.iter();
        let f = all.filter(|f| f.contains(&at)).collect::<Vec<_>>();
        assert_eq!(f.len(), 1, "{at:#x} is in no function");
        let is_start =
            |p: &Place| matches!(p, Place::In(s, n) if s == ".text" && n + 0x1000 == f[0].start);
        let mut names = o.symbols.iter().filter(|(_, p)| is_start(p));
        (names.next().expect("it has a name").0.as_str(), f[0].start)
    };
    // Checks that `found` is in `names`, one after the other, and then outside.
    // Each address but the first must follow a call of the function before it.
    let check = |found: &[Option<usize>], names: &[&str]| {
        let inside: Vec<usize> = found.iter().map_while(|&a| a).collect();
        let functions: Vec<_> = inside.iter().map(|&a| function(a)).collect();
        let found_names: Vec<&str> = functions.iter().map(|f| f.0).collect();
        assert_eq!(found_names, names);
        for (i, &at) in inside.iter().enumerate().skip(1) {
            let distance = i32::from_le_bytes(memory[at - 4..at].try_into().expect("4"));
            let to = i64::try_from(at).expect("small") + i64::from(distance);
            assert_eq!(memory[at - 5], 0xE8, "a call is before {at:#x}");
            assert_eq!(to, i64::try_from(functions[i - 1].1).expect("small"));
        }
        assert!(found.len() > inside.len(), "Windows itself called `_start`");
        assert!(found[inside.len()..].iter().all(Option::is_none));
    };
    let mut callers = vec!["fn.last"];
    callers.extend(["fn.deep"; 21]);
    callers.extend(["fn.outer", "_start"]);

    assert_eq!(walks[0].fault, None);
    check(&walks[0].found, &[&["fn.trace"], &callers[..]].concat());

    // From the filter through Windows to the fault, and on from there.
    let found = &walks[1].found;
    let fault = walks[1].fault.expect("the fault is in the program");
    assert_eq!(memory[fault..fault + 3], [0x48, 0x8B, 0x00]);
    assert_eq!(
        [found[0], found[1]].map(|a| function(a.expect("inside")).0),
        ["fn.trace", "fn.filter"]
    );
    let at = found
        .iter()
        .position(|&a| a == Some(fault))
        .expect("it finds the fault");
    assert!(at > 2 && found[2..at].iter().all(Option::is_none));
    check(&found[at..], &callers);
}

/// With the record that the backend writes, with one that sets `rbp` twice, and with the first
/// one completed by the two relocations that are allowed in it: they stay right although Windows
/// moves the program.
#[cfg(windows)]
#[test]
fn windows_walks_the_stack_by_the_unwind_tables() {
    on_large_stack(|| {
        let folder = Folder::new("frames");
        walks_the_stack(&folder, "frames", FRAMES);
        walks_the_stack(&folder, "frames set twice", &frames_with(&SET_TWICE));
        for (field, how, symbol) in COMPLETED {
            let [a, b, c, d] = field.to_le_bytes();
            let record = format!("  01 04 02 05 {a:02x} {b:02x} {c:02x} {d:02x}\n");
            let text = FRAMES.replacen("  01 04 02 05 04 03 01 50\n", &record, 1);
            assert_ne!(text, FRAMES);
            let text = with_fields(&text, &[(4, how, symbol)]);
            walks_the_stack(&folder, &format!("frames {how}"), &text);
        }
    });
}

/// The control for the test above: the same program without its tables. The walk goes
/// astray, and Windows never gets to the filter.
#[cfg(windows)]
#[test]
fn windows_loses_its_way_without_the_unwind_tables() {
    let start = FRAMES.find("section .pdata").expect("it has tables");
    let end = FRAMES.find("symbol _start").expect("it has an entry");
    let text = FRAMES.replacen(&FRAMES[start..end], "", 1);
    let table = |l: &&str| l.contains(".pdata") || l.contains(".xdata");
    let text: String = text
        .lines()
        .filter(|l| !table(l))
        .map(|l| format!("{l}\n"))
        .collect();
    on_large_stack(|| {
        let folder = Folder::new("no_tables");
        let file = folder.write(&text).expect("it is written");
        matches(&object(&text), &file).expect("a sound program");
        let (output, exit) = run_program(&folder, "no tables", &file);
        assert_eq!(exit, Some(-0x3FFF_FFFB), "the fault ends the program");
        let walks = walks(&output, 0x8000);
        assert_eq!(walks.len(), 1, "the filter didn't run");
        let inside = walks[0].found.iter().flatten().count();
        assert!(inside < 25, "{:x?}", walks[0].found);
    });
}

// ----- Generated objects -----

/// The generator of numbers in the project's other fuzzers.
struct R(u64);

impl R {
    /// A number from 0 to `k` less 1.
    fn n(&mut self, k: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % k as u64).expect("less than a usize")
    }

    fn one_of<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.n(items.len())]
    }

    /// True once in `k` times.
    fn rarely(&mut self, k: usize) -> bool {
        self.n(k) == 0
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.n(i + 1));
        }
    }
}

/// Three rounds of the [`SHAPES`]. From this number on, no case may be missing.
const OBJECTS: usize = 24;

/// How many objects to make, the seed, and the generator.
fn fuzzing() -> (usize, u64, R) {
    let env = |name: &str| std::env::var(name).ok();
    let count = env("EFE_PEFUZZ").map_or(OBJECTS, |v| v.parse().expect("a number of objects"));
    let seed = env("EFE_PEFUZZ_SEED").map_or(0x9E37_79B9_7F4A_7C15, |v| v.parse().expect("a seed"));
    assert_ne!(seed, 0, "the seed 0 gives only zeros");
    (count, seed, R(seed))
}

/// Functions that every Windows has, whose names have even and odd lengths.
const FUNCTIONS: [(&str, &str); 12] = [
    ("kernel32.dll", "GetTickCount"),
    ("kernel32.dll", "Sleep"),
    ("kernel32.dll", "lstrlenA"),
    ("ntdll.dll", "RtlComputeCrc32"),
    ("ntdll.dll", "RtlNtStatusToDosError"),
    ("ws2_32.dll", "htons"),
    ("ws2_32.dll", "ntohs"),
    ("advapi32.dll", "RegCloseKey"),
    ("msvcrt.dll", "strlen"),
    ("msvcrt.dll", "abs"),
    ("version.dll", "VerQueryValueW"),
    ("bcrypt.dll", "BCryptGenRandom"),
];

/// A field to complete: its place in its section, its kind, and the symbol it leads to.
type Field = (usize, &'static str, String);

/// An object being made. The sections have their name, alignment, size and bytes.
struct Making {
    sections: Vec<(&'static str, usize, usize, Vec<u8>)>,
    /// The name and the rest of the line, up to its number.
    symbols: Vec<(String, String)>,
    /// Those of each section, in the order of `sections`.
    fields: Vec<Vec<Field>>,
}

impl Making {
    fn section(&mut self, name: &'static str, align: usize, bytes: Vec<u8>) {
        self.sections.push((name, align, bytes.len(), bytes));
        self.fields.push(Vec::new());
    }

    /// Up to three symbols in the last section, often at its start or its end.
    fn name_places(&mut self, r: &mut R) {
        let (section, _, size, _) = self.sections.last().expect("there is one");
        for _ in 0..r.n(4) {
            let at = match r.n(4) {
                0 => 0,
                1 => *size,
                _ => r.n(size + 1),
            };
            let name = format!("x.{}", self.symbols.len());
            self.symbols.push((name, format!("{section} {at}")));
        }
    }

    /// Puts fields into bytes `from..to` of section `k`: a few at random places, or as many
    /// addresses as fit. Where there is room, one lies across the end of a page.
    fn add_fields(&mut self, r: &mut R, shape: usize, k: usize, from: usize, to: usize) {
        let mut taken: Vec<(usize, usize)> = Vec::new();
        let mut wanted: Vec<(usize, &'static str)> = Vec::new();
        let kinds: &[&'static str] = match shape {
            NO_ADDRESS => &["rel32", "rva32"],
            _ => &["addr64", "rel32", "rva32"],
        };
        if shape == FULL {
            let first = from + r.n(8);
            wanted.extend((first..to).step_by(8).map(|at| (at, "addr64")));
        } else {
            for page in (4096..to + 1).step_by(4096) {
                let how = if shape == ACROSS {
                    "addr64"
                } else {
                    r.one_of(kinds)
                };
                wanted.push((page - 1 - r.n(7), how));
            }
            for _ in 0..r.n(12) {
                wanted.push((from + r.n(to - from + 1), r.one_of(kinds)));
            }
        }
        for (at, how) in wanted {
            let end = at + if how == "addr64" { 8 } else { 4 };
            if at < from || end > to || taken.iter().any(|t| at < t.1 && t.0 < end) {
                continue;
            }
            taken.push((at, end));
            let symbol = self.symbols[r.n(self.symbols.len())].0.clone();
            // The largest steps back lead to the program's start, and not before it.
            let small = i64::try_from(r.n(5000)).expect("small");
            let addend = match (how, r.n(4)) {
                (_, 0) => 0,
                ("addr64", 1) => r.one_of(&[1 << 32, 1 << 62, -0x1_4000_1000]),
                ("rva32", 1) => r.one_of(&[0x7FFF_FFFF, 1 << 20, -4096]),
                ("rel32", 1) => r.one_of(&[1 << 30, -(1 << 30)]),
                ("rva32", _) => small,
                _ => small - 2500,
            };
            self.sections[k].3[at..end].copy_from_slice(&addend.to_le_bytes()[..end - at]);
            self.fields[k].push((at, how, symbol));
        }
    }

    fn text(mut self, r: &mut R) -> String {
        let mut out = "object 1\n".to_owned();
        for (name, align, size, bytes) in &self.sections {
            out += &format!("section {name} align {align} size {size}\n{}", rows(bytes));
        }
        r.shuffle(&mut self.symbols);
        for (name, rest) in &self.symbols {
            let word = if name.starts_with("__imp_") {
                "import"
            } else {
                "symbol"
            };
            out += &format!("{word} {name} {rest} line {}\n", 1 + r.n(99_999));
        }
        for (section, mut fields) in self.sections.iter().zip(self.fields) {
            fields.sort();
            for (at, how, symbol) in fields {
                let line = 1 + r.n(99_999);
                out += &format!("reloc {} {at} {how} {symbol} line {line}\n", section.0);
            }
        }
        out
    }
}

/// A number of bytes, now and then next to a sector's or a page's.
fn some_size(r: &mut R) -> usize {
    match r.n(10) {
        0 => r.one_of(&[1, 511, 512, 513]),
        1 => r.one_of(&[4095, 4096, 4097, 4100]),
        _ => 1 + r.n(200),
    }
}

fn some_bytes(r: &mut R, size: usize) -> Vec<u8> {
    (1..=251).cycle().skip(r.n(251)).take(size).collect()
}

/// What is rare by chance has a turn of its own: object `i` has the shape `i % SHAPES`.
/// The other shapes force nothing.
const SHAPES: usize = 8;
/// `.data` is larger than a page and full of addresses.
const FULL: usize = 0;
/// An address of `.data` starts in one page and ends in the next.
const ACROSS: usize = 1;
const NO_ADDRESS: usize = 2;
const RECORDS_WITHOUT_FUNCTIONS: usize = 3;
const TWO_PAGES_OF_CODE: usize = 4;

/// The text of a random object around the code of [`DUMP`], which the writer has to accept.
fn generated(r: &mut R, shape: usize) -> String {
    let dump = object(DUMP);
    let code = &dump.sections[0].3;
    let mut m = Making {
        sections: Vec::new(),
        symbols: Vec::new(),
        fields: Vec::new(),
    };
    let align = |r: &mut R| 1 << r.n(13);

    let before = r.one_of(&[0, 0, 1, 16, 100]);
    let after = match shape {
        TWO_PAGES_OF_CODE => 4096 + r.n(100),
        _ if r.rarely(3) => 0,
        _ => some_size(r),
    };
    let mut text = some_bytes(r, before);
    text.extend(code);
    text.extend(some_bytes(r, after));
    m.section(".text", align(r), text);
    m.symbols
        .push(("_start".to_owned(), format!(".text {before}")));
    m.name_places(r);
    if !r.rarely(3) {
        let (size, align) = (some_size(r), align(r));
        m.section(".rdata", align, some_bytes(r, size));
        m.name_places(r);
    }
    let paged = shape == FULL || shape == ACROSS;
    if paged || !r.rarely(3) {
        let size = if paged { 4104 + r.n(20) } else { some_size(r) };
        let align = align(r);
        m.section(".data", align, some_bytes(r, size));
        m.name_places(r);
    }
    let last_with_fields = m.sections.len();
    if r.rarely(2) {
        let other = 1 + r.n(20_000);
        let size = r.one_of(&[1, 4096, 4097, 70_000, other]);
        m.sections.push((".bss", align(r), size, Vec::new()));
        m.fields.push(Vec::new());
        m.name_places(r);
    }

    // The imports, each with its symbol. `text` brings them all into a random order.
    let own = dump.symbols.iter().filter_map(|(_, p)| match p {
        Place::Import(dll, name) => Some((dll.as_str(), name.as_str())),
        Place::In(..) => None,
    });
    let mut imports: Vec<(&str, &str)> = own.collect();
    let mut more = FUNCTIONS;
    r.shuffle(&mut more);
    imports.extend(&more[..r.n(6)]);
    for (dll, name) in imports {
        m.symbols
            .push((format!("__imp_{name}"), format!("{dll} {name}")));
    }

    // Unwind records: one for a function without a prologue, then others for the frame of
    // `push rbp; mov rbp, rsp`, whose prologue has 4 bytes.
    let tables = shape == RECORDS_WITHOUT_FUNCTIONS || !r.rarely(4);
    let mut functions = Vec::new();
    if tables && shape != RECORDS_WITHOUT_FUNCTIONS {
        let size = m.sections[0].2;
        let mut cuts: Vec<usize> = (0..2 + r.n(8)).map(|_| r.n(size + 1)).collect();
        // Often from the first byte of the code, and to its last.
        cuts.extend([0, size].into_iter().filter(|_| r.rarely(2)));
        cuts.sort_unstable();
        cuts.dedup();
        for pair in cuts.windows(2) {
            if !r.rarely(4) {
                functions.push((pair[0], pair[1]));
            }
        }
    }
    if tables {
        let long = [1, 4, 2, 5, 4, 3, 1, 0x50];
        let mut records = vec![1, 0, 0, 0];
        let count = 1 + r.n(3);
        (0..count).for_each(|_| records.extend(long));
        if !functions.is_empty() {
            let mut bytes = Vec::new();
            let mut fields: Vec<Field> = Vec::new();
            for &(start, end) in &functions {
                let record = match end - start {
                    0..4 => 0,
                    _ => 4 + 8 * r.n(count),
                };
                let from_start = |at: usize| {
                    let at = i32::try_from(at).expect("small");
                    at - i32::try_from(before).expect("small")
                };
                let record = i32::try_from(record).expect("small");
                let places = [
                    (from_start(start), "_start"),
                    (from_start(end), "_start"),
                    (record, "unwind.0"),
                ];
                for (addend, symbol) in places {
                    fields.push((bytes.len(), "rva32", symbol.to_owned()));
                    bytes.extend(addend.to_le_bytes());
                }
            }
            m.section(".pdata", 4, bytes);
            *m.fields.last_mut().expect("just added") = fields;
        }
        m.section(".xdata", 4, records);
        m.symbols
            .push(("unwind.0".to_owned(), ".xdata 0".to_owned()));
    }

    // `DUMP`'s own fields, and others around its code and in the other sections.
    for (_, at, _, symbol) in &dump.relocs {
        m.fields[0].push((before + at, "rel32", symbol.clone()));
    }
    let size = m.sections[0].2;
    m.add_fields(r, shape, 0, 0, before);
    m.add_fields(r, shape, 0, before + code.len(), size);
    for k in 1..last_with_fields {
        let size = m.sections[k].2;
        m.add_fields(r, shape, k, 0, size);
    }
    m.text(r)
}

/// Random objects: the writer takes each one, the checker finds every byte as the object
/// says, and Windows loads the program like the checker's own loader does.
#[test]
fn fuzz_generated_objects_are_sound_programs() {
    let (count, seed, mut r) = fuzzing();
    on_large_stack(|| {
        let folder = Folder::new("fuzz");
        let mut seen: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
        for i in 0..count {
            let text = generated(&mut r, i % SHAPES);
            let name = format!("object {i} of seed {seed}");
            let mut file = folder
                .write(&text)
                .unwrap_or_else(|e| panic!("{name}: {e}\n{text}"));
            matches(&object(&text), &file).unwrap_or_else(|e| panic!("{name}: {e}\n{text}"));

            let image = pe_image::check(&file).expect("a sound program");
            let has = |name: &str| image.section(name).is_some();
            let crosses = |at: &usize| at % 4096 > 4088;
            let dlls = image.imports.windows(2).filter(|w| w[0].dll != w[1].dll);
            for (what, is) in [
                ("no .rdata of its own", !text.contains("section .rdata")),
                (".data", has(".data")),
                (".bss", has(".bss")),
                (".pdata", has(".pdata")),
                (".xdata without .pdata", has(".xdata") && !has(".pdata")),
                ("no .reloc", !has(".reloc")),
                (
                    "an address across pages",
                    image.addresses.iter().any(crosses),
                ),
                ("more than 100 addresses", image.addresses.len() > 100),
                ("three DLLs or more", dlls.count() >= 2),
                ("an entry after other bytes", image.entry > 0x1000),
                ("more than one page of code", image.sections[0].size > 4096),
            ] {
                *seen.entry(what).or_default() += usize::from(is);
            }

            // The number of bytes to send, in `mov r8d, 0`, 76 bytes after `_start`.
            let at = image.sections[0].at + image.entry - 0x1000 + 76;
            let size = u32::try_from(image.size - image.entry).expect("small");
            assert_eq!(file[at - 2..at + 4], [0x41, 0xB8, 0, 0, 0, 0]);
            file[at..at + 4].copy_from_slice(&size.to_le_bytes());
            #[cfg(windows)]
            loads_as_expected(&folder, &name, &file);
        }
        println!("{count} objects of seed {seed}: {seen:?}");
        if count >= OBJECTS {
            assert!(seen.values().all(|&n| n > 0), "a case is missing: {seen:?}");
        }
    });
}

/// `text` with a number, a word or a line changed: every other time one that belongs to
/// `.pdata`, if there is one, because that table has the most rules.
fn with_a_change(r: &mut R, text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let mut in_table = false;
    let mut table = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        in_table = line.starts_with("section .pdata") || in_table && line.starts_with("  ");
        if in_table || line.starts_with("reloc .pdata") {
            table.push(i);
        }
    }
    let i = if table.is_empty() || r.rarely(2) {
        1 + r.n(lines.len() - 1)
    } else {
        r.one_of(&table)
    };
    // Numbers that a size could have, at the ends of 32 bits, and too large for the reader.
    // None makes a program that is large and still allowed: loading it here takes its size.
    const NUMBERS: [&str; 16] = [
        "0",
        "1",
        "2",
        "3",
        "4",
        "8",
        "12",
        "511",
        "4096",
        "4097",
        "65536",
        "2147483647",
        "2147483648",
        "4294967296",
        "999999999999999999",
        "9223372036854775808",
    ];
    let mut words: Vec<String> = lines[i].split(' ').map(str::to_owned).collect();
    let numbers: Vec<usize> = (0..words.len())
        .filter(|&k| k > 1 && words[k].parse::<usize>().is_ok())
        .collect();
    match r.n(8) {
        0 => {
            lines.remove(i);
        }
        1 => {
            let line = lines[i].clone();
            lines.insert(1 + r.n(lines.len()), line);
        }
        2 => {
            let line = lines.remove(i);
            lines.insert(1 + r.n(lines.len()), line);
        }
        k if k < 5 || numbers.is_empty() && !lines[i].starts_with("  ") => {
            let other = &lines[1 + r.n(lines.len() - 1)];
            let others: Vec<&str> = other.split(' ').collect();
            let word = r.one_of(&others).to_owned();
            let k = r.n(words.len());
            words[k] = word;
            lines[i] = words.join(" ");
        }
        _ if lines[i].starts_with("  ") => {
            // Four bytes at the ends of a field's range.
            let from = 2 + r.n(words.len() - 2);
            let field = r.one_of(&["ff ff ff 7f", "00 00 00 80", "ff ff ff ff", "00 f0 ff 7f"]);
            for (word, byte) in words[from..].iter_mut().zip(field.split(' ')) {
                byte.clone_into(word);
            }
            lines[i] = words.join(" ");
        }
        k => {
            let at = r.one_of(&numbers);
            let old: usize = words[at].parse().expect("just tried");
            words[at] = match k {
                5 => r.one_of(&NUMBERS).to_owned(),
                6 => (old + 1 + r.n(9)).to_string(),
                _ => old.saturating_sub(1 + r.n(9)).to_string(),
            };
            lines[i] = words.join(" ");
        }
    }
    lines.join("\n") + "\n"
}

/// `text` with one byte of its unwind records changed, or with up to 8 bytes cut off after
/// them. The changes above almost never get this far: a text needs the right number of bytes.
fn with_a_record_changed(r: &mut R, text: &str) -> String {
    let section = |b: &[u8]| format!("section .xdata align 4 size {}\n{}", b.len(), rows(b));
    let sections = object(text).sections;
    let records = sections.into_iter().find(|s| s.0 == ".xdata");
    let old = records.expect("it has records").3;
    let mut new = old.clone();
    if r.rarely(4) {
        new.truncate(old.len() - 1 - r.n(8));
    } else {
        let at = r.n(old.len());
        new[at] = r.one_of(&[0, 1, 2, 3, 4, 5, 8, 9, 0x10, 0x53, 0xFF]);
    }
    assert_eq!(text.matches(&section(&old)).count(), 1, "{text}");
    text.replacen(&section(&old), &section(&new), 1)
}

/// A part of each message about a broken unwind record.
const RECORD_FAULTS: [&str; 14] = [
    "has a header of 4 bytes",
    "starts with the byte",
    "bytes with its steps",
    "a step's kind must be",
    "and its prologue ends at",
    "from the last to the first",
    "and no step of kind 3 sets it",
    "names no frame register",
    "and it must be 5, which is rbp",
    "with a frame register it must be 0",
    "with a frame register the last step",
    "with a frame register the step before",
    "with a frame register only the last",
    "has a prologue of",
];

/// Random changes to random texts: an error with a message, or a sound program. Every fourth
/// time only the unwind records change, if there are any. The interpreter stopping would fail
/// the test, and so would a file after an error. Nothing that comes out here is run. A change
/// can put in what was there already, and such a text is only counted.
#[test]
fn fuzz_changed_texts_give_an_error_or_a_sound_program() {
    let (count, seed, mut r) = fuzzing();
    on_large_stack(|| {
        let folder = Folder::new("changes");
        let (mut sound, mut by_reader, mut by_writer, mut same) = (0, 0, 0, 0);
        let mut by_record: std::collections::BTreeMap<&str, usize> =
            RECORD_FAULTS.iter().map(|&f| (f, 0)).collect();
        for i in 0..2 * count {
            let before = generated(&mut r, i % SHAPES);
            let mut text = before.clone();
            if before.contains("section .xdata") && r.rarely(4) {
                text = with_a_record_changed(&mut r, &text);
            } else {
                for _ in 0..1 + r.n(3) {
                    text = with_a_change(&mut r, &text);
                }
            }
            if text == before {
                same += 1;
                continue;
            }
            let name = format!("text {i} of seed {seed}");
            match folder.write(&text) {
                Ok(file) => match matches(&object(&text), &file) {
                    Ok(()) => sound += 1,
                    Err(e) => panic!("{name}: {e}\n{text}"),
                },
                Err(e) if e.starts_with(": ") => {
                    by_writer += 1;
                    if let Some(f) = RECORD_FAULTS.iter().find(|&&f| e.contains(f)) {
                        *by_record.entry(f).or_default() += 1;
                    }
                }
                Err(e) => {
                    let place = e.split(": ").next().expect("there is a first part");
                    let numbers = place.split(':').skip(1).map(str::parse::<usize>);
                    assert_eq!(numbers.flatten().count(), 2, "{name}: {e}\n{text}");
                    by_reader += 1;
                }
            }
        }
        println!(
            "seed {seed}: {same} texts didn't change, {sound} sound programs, {by_reader} refused by \
             the reader, {by_writer} by the writer, of these for a broken unwind record: {by_record:?}"
        );
        if count >= OBJECTS {
            assert!(sound.min(by_reader).min(by_writer) > 0, "a case is missing");
        }
        // Too few texts may have no broken record by chance.
        if count >= 4 * OBJECTS {
            let broken: usize = by_record.values().sum();
            assert!(broken > 0 && broken < by_writer, "a case is missing");
        }
    });
}

// ----- Times -----

/// Makes an object with so many bytes of code, calls, addresses and functions, writes the
/// program if the first argument asks for it, and prints its size.
const TIMED: &str = r#"
import object;
import pe.read as reader;
import pe.write as writer;

fn main(args: list[str]) -> Result[i64, str] {
    if args[0] == "read" {
        let text = match read_text(args[1]) {
            Result.Ok(v: text) => text,
            Result.Err(..) => { return Result.Err(e: "no file"); }
        };
        return match reader.read(text) {
            Result.Ok(v: o) => { print(len(o.sections[0].data)); Result.Ok(v: 0) }
            Result.Err(e) => Result.Err(e: e.why),
        };
    }
    let o = made(parse_i64(args[1]), parse_i64(args[2]), parse_i64(args[3]), parse_i64(args[4]));
    if args[0] == "make" {
        print(len(o.relocs));
        return Result.Ok(v: 0);
    }
    match writer.write(o, object.Target(entry: "_start", stack_reserve: 8192, stack_commit: 4096)) {
        Result.Ok(v: b) => { print(len(b)); Result.Ok(v: 0) }
        Result.Err(e) => Result.Err(e: e.why),
    }
}

fn made(code: i64, calls: i64, addresses: i64, functions: i64) -> object.Object {
    let text = object.SectionId(n: 0);
    let start = object.SymbolId(n: 0);
    let mut o = object.Object(
        sections: [object.Section(kind: object.Kind.Text, align: 16, data: nothing(code), size: code)],
        symbols: [object.Symbol(name: "_start", place: object.Place.In(section: text, offset: 0), line: 1)],
        relocs: [], imports: [],
    );
    for i in 0..calls {
        o.relocs = push(o.relocs, object.Reloc(section: text, offset: 4 * i, symbol: start, how: object.How.Rel32, line: 1));
    }
    if addresses > 0 {
        let data = object.SectionId(n: len(o.sections));
        o.sections = push(o.sections, object.Section(kind: object.Kind.Data, align: 16, data: nothing(8 * addresses), size: 8 * addresses));
        for i in 0..addresses {
            o.relocs = push(o.relocs, object.Reloc(section: data, offset: 8 * i, symbol: start, how: object.How.Addr64, line: 1));
        }
    }
    if functions > 0 {
        let table = object.SectionId(n: len(o.sections));
        let mut bytes: list[u8] = [];
        for i in 0..functions {
            for place in [16 * i, 16 * i + 16, 0] {
                for k in 0..4 {
                    bytes = push(bytes, u8((place >> (8 * k)) & 0xFF));
                }
            }
        }
        o.sections = push(o.sections, object.Section(kind: object.Kind.Pdata, align: 4, data: bytes, size: len(bytes)));
        let records = object.SectionId(n: len(o.sections));
        o.sections = push(o.sections, object.Section(kind: object.Kind.Xdata, align: 4, data: [1, 0, 0, 0], size: 4));
        o.symbols = push(o.symbols, object.Symbol(name: "unwind.0", place: object.Place.In(section: records, offset: 0), line: 1));
        for i in 0..3 * functions {
            let symbol = if i % 3 == 2 { object.SymbolId(n: 1) } else { start };
            o.relocs = push(o.relocs, object.Reloc(section: table, offset: 4 * i, symbol: symbol, how: object.How.Rva32, line: 1));
        }
    }
    o
}

fn nothing(n: i64) -> list[u8] {
    let mut out: list[u8] = [];
    for i in 0..n {
        out = push(out, 0);
    }
    out
}
"#;

/// Prints how long the writer takes, each time the shortest of three runs. Nothing here
/// can fail for being slow. The figures count only in a release build on a quiet machine:
/// `cargo test --release -p efe_cli --test pe_writer how_long -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, run explicitly with --ignored"]
fn how_long_writing_takes() {
    on_large_stack(|| {
        let program = compile(TIMED);
        let shortest = |args: &[&str]| {
            let time = |_| {
                let start = Instant::now();
                let printed = run(&program, args).expect("it runs");
                (start.elapsed().as_secs_f64(), printed)
            };
            let runs = (0..3).map(time);
            runs.min_by(|a, b| a.0.total_cmp(&b.0)).expect("three runs")
        };
        println!(
            "| Code | Calls | Addresses | Functions | Making the object | Writing it | Bytes |"
        );
        println!("|---|---|---|---|---|---|---|");
        for row in [
            ["65536", "0", "0", "0"],
            ["1048576", "0", "0", "0"],
            ["4194304", "0", "0", "0"],
            ["1048576", "50000", "0", "0"],
            ["1048576", "100000", "0", "0"],
            ["1048576", "0", "50000", "0"],
            ["1048576", "0", "100000", "0"],
            ["1048576", "0", "0", "10000"],
            ["1048576", "0", "0", "20000"],
        ] {
            let [code, calls, addresses, functions] = row;
            let (make, _) = shortest(&["make", code, calls, addresses, functions]);
            let (both, bytes) = shortest(&["write", code, calls, addresses, functions]);
            println!(
                "| {code} | {calls} | {addresses} | {functions} | {make:.2} s | {:.2} s | {} |",
                both - make,
                bytes.trim()
            );
        }
        let folder = Folder::new("times");
        println!("| Code in the text form | Reading it |\n|---|---|");
        for size in [16_384, 65_536] {
            let code = format!(
                "section .text align 16 size {size}\n{}",
                rows(&vec![0xC3; size])
            );
            let path = folder.file("long.txt");
            let text = format!("object 1\n{code}symbol _start .text 0 line 1\n");
            std::fs::write(&path, text).expect("write the object");
            let (read, _) = shortest(&["read", &path]);
            println!("| {size} | {read:.2} s |");
        }
    });
}
