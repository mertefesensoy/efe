//! The executable writer in Efe, `compiler/pe/`, through its driver
//! `compiler/pe_check.efe`.
//!
//! Every system checks the bytes: `pe_image` reads the program without any help from
//! the writer, and [`matches`] compares what it finds with the object. Only Windows
//! runs the programs, from Cargo's own folder for tests, `target/tmp`.

mod pe_image;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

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

/// A folder of one test's own in `target/tmp`. It is removed at the end, unless the
/// test fails: then what it wrote is worth a look.
struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str) -> Self {
        let name = format!("pe_{}_{tag}", std::process::id());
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

/// `HELLO` with a `.pdata`. The first two places of an entry are counted from `_start`,
/// whose code has 63 bytes, and the third one from `unwind.0`, the first of two records of
/// 8 bytes in `.xdata`. The lines of the fields are 40, 41 and so on.
fn with_functions(entries: &[[i32; 3]]) -> String {
    let fields = entries.iter().flatten();
    let bytes: Vec<u8> = fields.flat_map(|n| n.to_le_bytes()).collect();
    let record = "01 04 02 05 04 03 01 50";
    let sections = format!(
        "section .pdata align 4 size {}\n{}section .xdata align 4 size 16\n  {record} {record}\nsymbol _start",
        bytes.len(),
        rows(&bytes),
    );
    let text = changed("symbol _start", &sections);
    let mut text = text.replacen("reloc", "symbol unwind.0 .xdata 0 line 30\nreloc", 1);
    for k in 0..3 * entries.len() {
        let symbol = if k % 3 == 2 { "unwind.0" } else { "_start" };
        text += &format!("reloc .pdata {} rva32 {symbol} line {}\n", 4 * k, 40 + k);
    }
    text
}

/// Windows looks a function up by halving `.pdata`, and reads a record only at a multiple
/// of 4. The writer refuses a table that breaks this, and changes nothing in it.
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
        // Places from 2^31 on count as large ones, not as negative ones.
        (
            with_functions(&[[i32::MAX - 9, i32::MAX, 0], [0, 63, 0]]),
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

/// `efe run` on the driver, from a folder of the caller's choice.
fn efe_run(from: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_efe"))
        .current_dir(from)
        .arg("run")
        .arg(root().join("compiler/pe_check.efe"))
        .arg("--")
        .args(args)
        .output()
        .expect("run efe");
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
    let out = Command::new(&path).output();
    let out = out.unwrap_or_else(|e| panic!("{} doesn't start: {e}", path.display()));
    assert_eq!(out.stderr, b"", "{name}");
    let after = std::fs::read(&path);
    let after = after.unwrap_or_else(|e| panic!("{} is gone: {e}", path.display()));
    assert_eq!(after, file, "{} was changed", path.display());
    (out.stdout, out.status.code())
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

/// Windows loads each program at an address of its own choice, and the program sends back
/// its memory from there. Every byte must be the one that [`pe_image::Image::load`] expects
/// for that address. Only what Windows writes into the import slots isn't known here.
#[cfg(windows)]
#[test]
fn windows_loads_every_byte_as_expected_and_somewhere_else() {
    on_large_stack(|| {
        let folder = Folder::new("dump");
        for (name, file) in programs_with_addresses() {
            let image = pe_image::check(file).expect("a sound program");
            let (output, exit) = run_program(&folder, name, file);
            assert_eq!(exit, Some(42), "{name}");
            // The program starts with its first section, whose place is 0x1000.
            assert_eq!(output.len(), 8 + image.size - 0x1000, "{name}");
            let eight =
                |at: usize| u64::from_le_bytes(output[at..at + 8].try_into().expect("8 bytes"));
            let base = eight(0) - 0x1000;
            // Only then does the comparison show that Windows corrected anything.
            assert_ne!(base, pe_image::PREFERRED, "{name}: Windows didn't move it");
            let slot = |i: &pe_image::Import| eight(8 + i.slot - 0x1000);
            for i in &image.imports {
                let inside = (base..base + image.size as u64).contains(&slot(i));
                assert!(slot(i) != 0 && !inside, "{name}: {i:?} is {:#x}", slot(i));
            }
            let want = image.load(base, slot);
            let differs = (0x1000..image.size).find(|&at| output[8 + at - 0x1000] != want[at]);
            assert_eq!(differs, None, "{name}, loaded at {base:#x}");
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

/// Windows finds every caller by the tables: from the innermost of 25 frames, with frames of
/// 32 to 8,192 bytes, and from the filter that it calls after a fault there.
#[cfg(windows)]
#[test]
fn windows_walks_the_stack_by_the_unwind_tables() {
    on_large_stack(|| {
        let folder = Folder::new("frames");
        let file = folder.write(FRAMES).expect("it is written");
        let o = object(FRAMES);
        matches(&o, &file).expect("a sound program");
        let image = pe_image::check(&file).expect("a sound program");
        let memory = image.load(pe_image::PREFERRED, |_| 0);
        let (output, exit) = run_program(&folder, "frames", &file);
        assert_eq!(exit, Some(7), "the filter ends the program");
        let walks = walks(&output, image.size);
        assert_eq!(walks.len(), 2);

        // The function around an address, and its start.
        let function = |at: usize| {
            let all = image.functions.iter();
            let f = all.filter(|f| f.contains(&at)).collect::<Vec<_>>();
            assert_eq!(f.len(), 1, "{at:#x} is in no function");
            let is_start = |p: &Place| matches!(p, Place::In(s, n) if s == ".text" && n + 0x1000 == f[0].start);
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
