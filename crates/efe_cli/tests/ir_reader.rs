//! The IR reader written in Efe, `compiler/ir_check.efe` (decisions 275 to 283):
//! it accepts and exactly reprints every golden, rejects everything else with a
//! proper error, and nothing stops it any other way.
//!
//! The reader is compiled once and run in this process. The bytes are compared
//! here, not only by the program.
//!
//! More than the default runs with environment variables:
//!
//! - `EFE_IRFUZZ` sets how many mutated files each worker tries, and
//!   `EFE_IRFUZZ_SEED` the seed;
//! - `EFE_IR_FILES` names a folder of `.ir` files that must all come back, such as
//!   one that the interpreter's fuzzers filled through `EFE_IR_DUMP`. One named
//!   `….early.ir` has a global before one it needs, by the Rust verifier, and must
//!   get that error instead.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use efe_interp::{Options, Stop};
use efe_ir::Module;

#[path = "../../efe_interp/tests/common/swapped.rs"]
mod swapped;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .replace("\r\n", "\n")
}

/// The reader's modules, each after the ones it imports.
const MODULES: &[&str] = &[
    "source", "token", "module", "words", "types", "parse", "order", "check", "print",
];

/// The program `entry`, which can import the reader's modules.
fn compile(entry: &str) -> Module {
    let mut sources = efe_resolve::Sources::default();
    for name in MODULES {
        sources.push(
            Some(format!("ir.{name}")),
            format!("ir/{name}.efe"),
            &text(&root().join(format!("compiler/ir/{name}.efe"))),
        );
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

fn reader() -> &'static Module {
    static READER: OnceLock<Module> = OnceLock::new();
    READER.get_or_init(|| compile(&text(&root().join("compiler/ir_check.efe"))))
}

/// Runs `f` on `n` threads that are as large as `efe run`'s, with their numbers.
fn on_workers(n: usize, f: impl Fn(usize) + Sync) {
    std::thread::scope(|scope| {
        let f = &f;
        let workers: Vec<_> = (0..n)
            .map(|i| {
                std::thread::Builder::new()
                    .stack_size(efe_interp::STACK_SIZE)
                    .spawn_scoped(scope, move || f(i))
                    .expect("spawn a worker")
            })
            .collect();
        for w in workers {
            if let Err(panic) = w.join() {
                std::panic::resume_unwind(panic);
            }
        }
    });
}

const WORKERS: usize = 4;

/// A folder of this test's own, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("efe_ir_{}_{tag}", std::process::id()));
        std::fs::create_dir(&path).expect("make a folder");
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What `program` prints for `bytes`, or the error it returns. Any other end
/// than those two fails the test: no input may cause one.
fn run(program: &Module, file: &Path, bytes: &[u8]) -> Result<Vec<u8>, String> {
    std::fs::write(file, bytes).expect("write the input");
    let mut out = Vec::new();
    let args = [file.to_str().expect("a UTF-8 path").to_owned()];
    match efe_interp::run_with_args(program, &args, &mut out, &Options::default()) {
        Ok(end) => match end.error {
            None => Ok(out),
            Some(e) => {
                assert!(out.is_empty(), "it printed something before the error {e}");
                Err(e)
            }
        },
        Err(Stop::Error(e)) => panic!(
            "the reader itself stopped: {}\non this input:\n{}",
            e.message,
            String::from_utf8_lossy(bytes)
        ),
        Err(other) => panic!("unexpected stop: {other:?}"),
    }
}

/// Reads `input`, which must come back exactly or be a proper error, one that
/// names the file and a place in it.
fn read(file: &Path, input: &[u8]) -> Result<(), String> {
    match run(reader(), file, input) {
        Ok(out) => {
            assert!(
                out == input,
                "it accepts this, but prints it differently:\n{}\nas:\n{}",
                String::from_utf8_lossy(input),
                String::from_utf8_lossy(&out)
            );
            Ok(())
        }
        Err(e) => {
            assert!(
                !e.contains("bug in the reader"),
                "{e}\n{}",
                String::from_utf8_lossy(input)
            );
            let rest = e
                .strip_prefix(file.to_str().expect("a UTF-8 path"))
                .unwrap_or_else(|| panic!("the error doesn't start with the file: {e}"));
            assert!(rest.contains("(byte "), "no place in the error: {e}");
            Err(rest.to_owned())
        }
    }
}

/// Every golden's name and text.
fn goldens() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for dir in ["programs", "modules", "snapshots"] {
        let dir = root().join("crates/efe_ir/tests").join(dir);
        for entry in std::fs::read_dir(&dir).expect("read a golden folder") {
            let path = entry.expect("an entry").path();
            if path.extension().is_some_and(|e| e == "ir") {
                let name = path.file_stem().expect("a name").to_string_lossy();
                out.push((name.into_owned(), text(&path)));
            }
        }
    }
    out.sort();
    assert!(out.len() >= 41, "only {} goldens found", out.len());
    out
}

/// Every module of the reader is compiled here, and nothing else is there.
#[test]
fn the_reader_s_modules_are_listed() {
    let mut names: Vec<String> = std::fs::read_dir(root().join("compiler/ir"))
        .expect("read compiler/ir")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    let mut listed: Vec<String> = MODULES.iter().map(|m| format!("{m}.efe")).collect();
    listed.sort();
    assert_eq!(names, listed);
}

#[test]
fn every_golden_and_example_comes_back() {
    let mut inputs = goldens();
    for entry in std::fs::read_dir(root().join("examples")).expect("read examples") {
        let path = entry.expect("an entry").path();
        if path.extension().is_some_and(|e| e == "efe") {
            let name = path.file_stem().expect("a name").to_string_lossy();
            // The transformer's IR is a golden.
            if name == "tiny_transformer" {
                continue;
            }
            let src = text(&path);
            let module = efe_ir::lower_source(&src).expect("the example checks");
            inputs.push((format!("example {name}"), efe_ir::print(&module, &src)));
        }
    }
    // The longest first, so that no worker is left with it at the end.
    inputs.sort_by_key(|(_, t)| std::cmp::Reverse(t.len()));
    all_come_back("goldens", &inputs);
}

// ----- The goldens from the freeze (decisions 282, 316 and 319) -----

/// The goldens that `efe-ir 1` had at its freeze. `crates/efe_ir/tests/efe-ir-1` holds
/// their copies, which `EFE_BLESS` doesn't write: they change only with `efe-ir 2`.
const FROZEN: &[&str] = &[
    "modules/app",
    "programs/bit_functions",
    "programs/bits",
    "programs/builtins",
    "programs/carried",
    "programs/const_sizes",
    "programs/constants",
    "programs/dtypes",
    "programs/early_return",
    "programs/enums",
    "programs/float_constants",
    "programs/fstrings",
    "programs/generics",
    "programs/grad",
    "programs/gradual",
    "programs/int_floats",
    "programs/items",
    "programs/layers",
    "programs/lets",
    "programs/library",
    "programs/lists",
    "programs/maps",
    "programs/members",
    "programs/named_args",
    "programs/patterns",
    "programs/pipes",
    "programs/places",
    "programs/rare",
    "programs/reads",
    "programs/returns",
    "programs/short_circuit",
    "programs/sizes",
    "programs/slots",
    "programs/strings",
    "programs/text",
    "programs/type_names",
    "programs/type_params",
    "programs/unknown_args",
    "programs/untyped",
    "programs/values",
    "snapshots/tiny_transformer",
];

/// The FNV-1a hash of those files, each after its name, so that an edit to many `.ir`
/// files at once can't change them unnoticed.
const FROZEN_HASH: u64 = 0x5F88_D95C_9A5C_BB2A;

/// The reader reads every golden from the freeze and prints it back exactly, whatever
/// the compiler prints for that program today.
#[test]
fn every_frozen_golden_comes_back() {
    let base = root().join("crates/efe_ir/tests/efe-ir-1");
    let mut inputs = Vec::new();
    for dir in ["modules", "programs", "snapshots"] {
        for entry in std::fs::read_dir(base.join(dir)).expect("read a frozen folder") {
            let path = entry.expect("an entry").path();
            let file = path.file_name().expect("a name").to_string_lossy();
            let name = file.strip_suffix(".ir").unwrap_or(&file);
            inputs.push((format!("{dir}/{name}"), text(&path)));
        }
    }
    inputs.sort();
    let names: Vec<&str> = inputs.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, FROZEN, "the goldens from the freeze");
    let bytes = inputs
        .iter()
        .flat_map(|(n, t)| n.bytes().chain(*b"\n").chain(t.bytes()));
    let hash = bytes.fold(0xCBF2_9CE4_8422_2325, |h: u64, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3)
    });
    assert_eq!(
        hash, FROZEN_HASH,
        "a golden from the freeze changed, which needs `efe-ir 2`"
    );
    // The longest first, as above.
    inputs.sort_by_key(|(_, t)| std::cmp::Reverse(t.len()));
    all_come_back("frozen", &inputs);
}

/// Fails with every input that doesn't come back exactly, or that has a name with
/// `.early` and gets no error for the order of its globals.
fn all_come_back(tag: &str, inputs: &[(String, String)]) {
    let folder = Folder::new(tag);
    let next = AtomicUsize::new(0);
    let refused = std::sync::Mutex::new(Vec::new());
    on_workers(WORKERS, |w| {
        let file = folder.0.join(format!("{w}.ir"));
        while let Some((name, ir)) = inputs.get(next.fetch_add(1, Ordering::Relaxed)) {
            let wrong = match (read(&file, ir.as_bytes()), name.contains(".early")) {
                (Ok(()), false) => continue,
                (Err(e), true) if e.contains(" can reach this") => continue,
                (Ok(()), true) => ": accepted, with globals in the wrong order".to_owned(),
                (Err(e), _) => e,
            };
            refused
                .lock()
                .expect("no panic")
                .push(format!("{name}{wrong}"));
        }
    });
    let refused = refused.into_inner().expect("no panic");
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}

/// The files of `EFE_IR_FILES`: what the fuzzers' programs print.
#[test]
fn the_named_files_come_back() {
    let Some(dir) = std::env::var_os("EFE_IR_FILES") else {
        return;
    };
    let inputs: Vec<(String, String)> = std::fs::read_dir(dir)
        .expect("read EFE_IR_FILES")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "ir"))
        .map(|p| (p.display().to_string(), text(&p)))
        .collect();
    assert!(!inputs.is_empty());
    all_come_back("files", &inputs);
    let early = inputs.iter().filter(|(n, _)| n.contains(".early")).count();
    println!(
        "{} files came back, {early} had globals in the wrong order",
        inputs.len() - early
    );
}

/// The reader and the Rust verifier agree on every order that two neighbouring globals
/// can have, in programs that need each other in many ways (decision 295).
#[test]
fn the_reader_and_the_verifier_agree_on_the_order_of_globals() {
    let dir = root().join("crates/efe_interp/tests/efe/constants");
    let mut inputs = Vec::new();
    let mut swaps = [0; 2];
    for entry in std::fs::read_dir(dir).expect("read the programs") {
        let path = entry.expect("an entry").path();
        let src = text(&path);
        let module = efe_ir::lower_source(&src).expect("the program checks");
        let name = path.file_stem().expect("a name").to_string_lossy();
        inputs.push((name.to_string(), efe_ir::print(&module, &src)));
        for i in 1..module.globals.len() {
            let m = swapped::neighbours_swapped(&module, i - 1);
            let fine = efe_ir::verify(&m).is_empty();
            swaps[usize::from(fine)] += 1;
            let kind = if fine { "" } else { ".early" };
            inputs.push((format!("{name} {i}{kind}"), efe_ir::print(&m, &src)));
        }
    }
    assert!(swaps[0] >= 15 && swaps[1] >= 3, "{swaps:?}");
    all_come_back("order", &inputs);
}

// ----- One file per rule (decision 279) -----

/// How many files `tests/ir_files` holds. The test reads exactly these, so a run that
/// finds fewer, or none, fails.
const RULE_FILES: usize = 271;

/// `tests/ir_files` holds valid files, named `valid…`, and for each rule one that
/// breaks only it. `errors.txt` has the error of each: its name, a tab, and the
/// place and the text, with ` / ` for a line's end. `EFE_BLESS=1` with the release
/// command below rewrites it.
///
/// In debug these files take two thirds of this suite's time, so CI reads them in its
/// release step (decision 318).
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "slow in debug; run `cargo test --release -p efe_cli --test ir_reader`"
)]
fn each_rule_s_file_gets_its_error() {
    let dir = root().join("crates/efe_cli/tests/ir_files");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("read the files")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "ir"))
        .map(|p| {
            p.file_stem()
                .expect("a name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    let folder = Folder::new("rules");
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let lines = std::sync::Mutex::new(Vec::new());
    on_workers(WORKERS, |w| {
        let file = folder.0.join(format!("{w}.ir"));
        while let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)) {
            let bytes = text(&dir.join(format!("{name}.ir")));
            let end = read(&file, bytes.as_bytes());
            assert_eq!(end.is_ok(), name.starts_with("valid"), "{name}: {end:?}");
            if let Err(e) = end {
                let e = e.trim_start_matches(':').replace('\n', " / ");
                lines
                    .lock()
                    .expect("no panic")
                    .push(format!("{name}\t{e}\n"));
            }
            done.fetch_add(1, Ordering::Relaxed);
        }
    });
    assert_eq!(done.into_inner(), RULE_FILES, "the rule files read");
    let mut lines = lines.into_inner().expect("no panic");
    lines.sort();
    let got = lines.concat();
    let path = dir.join("errors.txt");
    if std::env::var_os("EFE_BLESS").is_some() {
        std::fs::write(&path, &got).expect("write errors.txt");
        return;
    }
    let want = text(&path);
    for (w, g) in want.lines().zip(got.lines()) {
        assert_eq!(w, g);
    }
    assert_eq!(want, got);
}

// ----- The gate isn't trivial (decision 277) -----

/// `ir_changes.efe` changes one stored field at a time before it prints. Each
/// change must show, so nothing is printed from the file's own text. It also
/// lists where each op is, which must be its line in the file.
#[test]
fn a_changed_field_changes_the_text() {
    let program = compile(&text(&root().join("crates/efe_cli/tests/ir_changes.efe")));
    let ir = text(&root().join("crates/efe_cli/tests/ir_files/valid.ir"));
    let folder = Folder::new("changes");
    let out = std::sync::Mutex::new(Vec::new());
    on_workers(1, |_| {
        let end = run(&program, &folder.0.join("a.ir"), ir.as_bytes());
        *out.lock().expect("no panic") = end.expect("it reads the file");
    });
    let out = String::from_utf8(out.into_inner().expect("no panic")).expect("UTF-8");
    // A change's name and its text, each before a NUL, and a line's end.
    let parts: Vec<&str> = out.split_terminator('\0').collect();
    let mut seen = std::collections::BTreeMap::new();
    let mut places: Vec<usize> = Vec::new();
    for pair in parts.chunks(2) {
        let [name, changed] = pair else {
            assert_eq!(pair, ["\n"]);
            continue;
        };
        let name = name.trim_start_matches('\n');
        if name == "places" {
            places = changed
                .split_whitespace()
                .map(|n| n.parse().expect("a number"))
                .collect();
            continue;
        }
        assert_eq!(*changed == ir, name == "nothing", "the change `{name}`");
        if let Some(before) = seen.insert(changed.to_owned(), name) {
            panic!("`{before}` and `{name}` give the same text");
        }
    }
    assert!(seen.len() > 60, "only {} changes ran", seen.len());

    let mut at = 0;
    let mut in_body = false;
    let mut want = Vec::new();
    for line in ir.split_inclusive('\n') {
        let start = line.trim_start();
        let is_op = in_body
            && !start.starts_with(['}', '@'])
            && !start.starts_with("local $")
            && !start.trim_end().ends_with("=> {");
        if line.starts_with(' ') && is_op {
            want.push(at + line.len() - start.len());
        }
        if !line.starts_with(' ') {
            in_body = line.starts_with("fn ") || line.starts_with("global ");
        }
        at += line.len();
    }
    assert!(want.len() > 60);
    assert_eq!(places, want);
}

// ----- Mutated files (decision 278) -----

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n.max(1)
    }
}

/// Pieces that mean something to the format, for insertions.
const PIECES: &[&str] = &[
    "%0",
    "%1",
    "%99",
    "@",
    "@std.",
    "$x",
    ".1",
    "::",
    "..",
    "...",
    "[",
    "]",
    "{",
    "}",
    "(",
    ")",
    " ",
    "\n",
    "\n\n",
    "\r",
    "\t",
    "\0",
    "\u{feff}",
    "é",
    "\u{200b}",
    "𝒳",
    "-",
    "0",
    "1",
    "00",
    "9223372036854775807",
    "9223372036854775808",
    "18446744073709551615",
    "18446744073709551616",
    "99999999999999999999999999",
    ":",
    ", ",
    " = ",
    " : ",
    "_",
    "own ",
    "unknown",
    "never",
    "f32",
    "tensor[f32; ",
    "list[",
    "\"",
    "\\",
    "\\u{",
    "\\u{d800}",
    "\\u{110000}",
    "\\u{0}",
    "true",
    "return",
    "yield",
    "unreachable",
    "match %0",
    "  ",
    " tape",
    " untyped",
    " | ",
    " => ",
    "1 * ",
    " + 0",
    " - 1",
];

/// `text` with one to three small changes. Sometimes it isn't UTF-8 any more.
fn mutate(r: &mut Rng, text: &str) -> Vec<u8> {
    let mut b = text.as_bytes().to_vec();
    for _ in 0..=[0, 0, 0, 1, 2][r.below(5)] {
        if b.is_empty() {
            break;
        }
        let i = r.below(b.len());
        let lines: Vec<usize> = std::iter::once(0)
            .chain((0..b.len()).filter(|&k| b[k] == b'\n').map(|k| k + 1))
            .collect();
        let line = |k: usize| lines[k]..lines.get(k + 1).copied().unwrap_or(b.len());
        match r.below(12) {
            0 => drop(b.remove(i)),
            1 => b.insert(i, b[r.below(b.len())]),
            2 => b[i] = b[r.below(b.len())],
            3 => b[i] = r.below(256) as u8,
            4 => {
                let j = r.below(b.len());
                b.swap(i, j);
            }
            5 => {
                let piece = PIECES[r.below(PIECES.len())].bytes();
                b.splice(i..i, piece);
            }
            6 => b.truncate(i),
            7 => drop(b.drain(line(r.below(lines.len())))),
            8 => {
                let copy = b[line(r.below(lines.len()))].to_vec();
                let at = lines[r.below(lines.len())];
                b.splice(at..at, copy);
            }
            9 => {
                // Two lines change places.
                let (x, y) = (r.below(lines.len()), r.below(lines.len()));
                let (x, y) = (line(x.min(y)), line(x.max(y)));
                if x.end <= y.start {
                    let swapped = [&b[y.clone()], &b[x.end..y.start], &b[x.clone()]].concat();
                    b.splice(x.start..y.end, swapped);
                }
            }
            10 => {
                // A short piece moves elsewhere.
                let end = (i + 1 + r.below(12)).min(b.len());
                let piece: Vec<u8> = b.drain(i..end).collect();
                let at = r.below(b.len() + 1);
                b.splice(at..at, piece);
            }
            _ => {
                // A number becomes another one.
                if let Some(k) = (i..b.len()).find(|&k| b[k].is_ascii_digit()) {
                    b[k] = b'0' + r.below(10) as u8;
                }
            }
        }
    }
    b
}

#[test]
fn a_mutated_file_is_an_error_or_comes_back() {
    let number = |name: &str| {
        std::env::var(name)
            .ok()
            .map(|v| v.parse::<u64>().expect(name))
    };
    // Few, so that these tests stay under about a minute on the slowest CI job
    // (decision 281).
    let count = number("EFE_IRFUZZ").unwrap_or(10);
    let seed = number("EFE_IRFUZZ_SEED").unwrap_or(0x2545_F491_4F6C_DD1D);
    // A normal run takes the short goldens, which hold every form but few of
    // each. A long one takes all.
    let limit = if count > 60 { usize::MAX } else { 3_500 };
    let inputs: Vec<(String, String)> = goldens()
        .into_iter()
        .filter(|(_, t)| t.len() < limit)
        .collect();
    let folder = Folder::new("mutated");
    let (same, rejected) = (AtomicUsize::new(0), AtomicUsize::new(0));
    on_workers(WORKERS, |w| {
        let file = folder.0.join(format!("{w}.ir"));
        let mut r = Rng(seed ^ (w as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        for _ in 0..count {
            let (_, golden) = &inputs[r.below(inputs.len())];
            let input = mutate(&mut r, golden);
            let end = if read(&file, &input).is_ok() {
                &same
            } else {
                &rejected
            };
            end.fetch_add(1, Ordering::Relaxed);
        }
    });
    let (same, rejected) = (same.into_inner(), rejected.into_inner());
    println!("seed {seed}: {rejected} rejected, {same} valid and printed exactly");
    assert!(rejected > same, "the mutations change too little");
}

// ----- The command -----

/// `efe run compiler/ir_check.efe -- <file>`: its status, stdout and stderr.
fn command(args: &[&Path]) -> (Option<i32>, Vec<u8>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_efe"))
        .arg("run")
        .arg(root().join("compiler/ir_check.efe"))
        .arg("--")
        .args(args)
        .output()
        .expect("run efe");
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    (out.status.code(), out.stdout, err)
}

#[test]
fn the_command_prints_the_same_bytes() {
    let folder = Folder::new("command");
    let file = folder.0.join("a.ir");
    let ir = text(&root().join("crates/efe_ir/tests/modules/app.ir"));
    std::fs::write(&file, &ir).unwrap();
    let (status, out, err) = command(&[&file]);
    assert_eq!((status, err.as_str()), (Some(0), ""));
    assert!(out == ir.as_bytes());
}

/// The name of a file can be anybody's, and the command shows no character of it that a terminal would obey.
#[test]
fn the_command_shows_hidden_characters() {
    let folder = Folder::new("hidden");
    // Windows has no names with a character below U+0020.
    let (name, shown) = if cfg!(windows) {
        ("é\u{202e}\u{9b}b.ir", "é\\u{202e}\\u{9b}b.ir")
    } else {
        ("é\u{202e}\u{1b}[2J\nb.ir", "é\\u{202e}\\u{1b}[2J\\u{a}b.ir")
    };
    let file = folder.0.join(name);
    for (bytes, want) in [
        (None, ": "),
        (Some(&b"efe-ir 2\n"[..]), ":1:8 (byte 7): "),
        (Some(b"e\xff\n"), " (byte 1): this isn't valid UTF-8. "),
    ] {
        if let Some(bytes) = bytes {
            std::fs::write(&file, bytes).unwrap();
        }
        let (status, out, err) = command(&[&file]);
        assert_eq!(status, Some(4), "{err}");
        assert!(out.is_empty());
        assert!(err.contains(&format!("{shown}{want}")), "{err}");
        let line = err.strip_suffix('\n').unwrap();
        let raw = |c: char| c.is_control() || c == '\u{202e}';
        assert!(!line.contains(raw), "{err:?}");
    }
}

#[test]
fn the_command_names_what_a_shell_did_to_a_file() {
    let folder = Folder::new("encodings");
    let file = folder.0.join("a.ir");
    let ir = text(&root().join("crates/efe_ir/tests/programs/values.ir"));
    let utf16 = |order: fn(u16) -> [u8; 2]| -> Vec<u8> {
        std::iter::once(0xFEFF)
            .chain(ir.encode_utf16())
            .flat_map(order)
            .collect()
    };
    let cases: [(Vec<u8>, &str); 7] = [
        (format!("\u{feff}{ir}").into_bytes(), "a byte-order mark"),
        (
            ir.replace('\n', "\r\n").into_bytes(),
            "a carriage return (CR)",
        ),
        (ir.replacen("  return", "\treturn", 1).into_bytes(), "a tab"),
        (utf16(u16::to_le_bytes), "this file is UTF-16"),
        (utf16(u16::to_be_bytes), "this file is UTF-16"),
        (vec![b'e', 0xFF, b'\n'], "isn't valid UTF-8"),
        (Vec::new(), "the header is missing"),
    ];
    for (bytes, want) in cases {
        std::fs::write(&file, &bytes).unwrap();
        let (status, out, err) = command(&[&file]);
        assert_eq!(status, Some(4), "{err}");
        assert!(out.is_empty());
        assert!(err.contains(want), "expected {want:?} in {err}");
        if want != "the header is missing" {
            assert!(err.contains("efe ir <file> -o <out>"), "{err}");
        }
    }
    let (status, _, err) = command(&[&folder.0.join("missing.ir")]);
    assert_eq!(status, Some(4), "{err}");
    let (status, _, err) = command(&[]);
    assert_eq!(status, Some(4), "{err}");
    assert!(err.contains("usage"), "{err}");
}
