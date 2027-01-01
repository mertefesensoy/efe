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

const COMPILER: &[Change] = &[];

const RUNTIME: &[Change] = &[];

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

const ASSEMBLY: &[Change] = &[(
    "raw.s",
    "# +640: the text that the buffer goes to, or 0\n",
    "# +640: the text that the buffer goes to, or 0\n  .zero 120\n",
)];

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
