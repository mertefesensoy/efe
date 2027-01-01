//! The native compiler and its runtime, which are written in Efe and built into this command,
//! like the standard library. So `efe build` works from any folder, and the compiler always
//! fits the `efe` that runs it.
//!
//! **A file that `compiler/build.efe` or `runtime/runtime.efe` imports has to stand in a list
//! here.** A test compares the lists with what they import.

use std::collections::HashSet;

use efe_ir::Module;
use efe_resolve::Sources;

/// Texts by their path in a folder of the repository.
type Files = &'static [(&'static str, &'static str)];

macro_rules! files {
    ($folder:literal, $($name:literal),* $(,)?) => {
        &[$(($name, include_str!(concat!("../../../", $folder, "/", $name)))),*]
    };
}

/// The files of `compiler/` that `build.efe` needs, and itself.
const COMPILER: Files = files![
    "compiler",
    "asm/assemble.efe",
    "asm/encode.efe",
    "asm/inst.efe",
    "asm/jumps.efe",
    "asm/operand.efe",
    "asm/table.efe",
    "asm/text.efe",
    "backend/addresses.efe",
    "backend/body.efe",
    "backend/calls.efe",
    "backend/convert.efe",
    "backend/count.efe",
    "backend/covered.efe",
    "backend/cut.efe",
    "backend/data.efe",
    "backend/facts.efe",
    "backend/floats.efe",
    "backend/flow.efe",
    "backend/globals.efe",
    "backend/graph.efe",
    "backend/hold.efe",
    "backend/names.efe",
    "backend/number.efe",
    "backend/numbers.efe",
    "backend/operands.efe",
    "backend/printing.efe",
    "backend/program.efe",
    "backend/read.efe",
    "backend/scalar.efe",
    "backend/state.efe",
    "backend/texts.efe",
    "backend/weak.efe",
    "build.efe",
    "ir/check.efe",
    "ir/module.efe",
    "ir/order.efe",
    "ir/parse.efe",
    "ir/print.efe",
    "ir/source.efe",
    "ir/token.efe",
    "ir/types.efe",
    "ir/words.efe",
    "object.efe",
    "pe/bases.efe",
    "pe/buffer.efe",
    "pe/functions.efe",
    "pe/imports.efe",
    "pe/write.efe",
];

/// The files of `runtime/` in Efe.
const RUNTIME: Files = files![
    "runtime",
    "bounds.efe",
    "decimals.efe",
    "equals.efe",
    "fail.efe",
    "floats.efe",
    "format.efe",
    "free.efe",
    "joined.efe",
    "letters.efe",
    "lists.efe",
    "memory.efe",
    "offsets.efe",
    "output.efe",
    "parse.efe",
    "pending.efe",
    "power.efe",
    "print.efe",
    "raw.efe",
    "report.efe",
    "runtime.efe",
    "shortest.efe",
    "shows.efe",
    "sizes.efe",
    "start.efe",
    "strings.efe",
    "tens.efe",
    "texts.efe",
    "types.efe",
    "wide.efe",
    "widths.efe",
];

/// The part of the runtime in assembly.
pub(super) const RAW: &str = include_str!("../../../runtime/raw.s");

/// `compiler/build.efe`, ready to run. The error is a fault in this command.
pub(super) fn builder() -> Result<Module, String> {
    load(COMPILER, "build.efe").map(|(module, _)| module)
}

/// The IR of the runtime, as `efe ir runtime/runtime.efe` prints it.
pub(super) fn runtime() -> Result<String, String> {
    load(RUNTIME, "runtime.efe").map(|(module, sources)| efe_ir::print_sources(&module, &sources))
}

fn load(files: Files, entry: &str) -> Result<(Module, Sources), String> {
    let mut sources = Sources::default();
    add(files, None, entry, &mut HashSet::new(), &mut sources)?;
    match crate::modules::compile(&sources, true) {
        Ok(Some(module)) => Ok((module, sources)),
        Ok(None) => Err(format!("{entry} doesn't lower")),
        Err((report, _)) => Err(report),
    }
}

/// Adds a file after the ones that it imports.
fn add(
    files: Files,
    module: Option<String>,
    path: &str,
    seen: &mut HashSet<String>,
    sources: &mut Sources,
) -> Result<(), String> {
    let text = files
        .iter()
        .find(|f| f.0 == path)
        .ok_or_else(|| format!("`{path}` isn't built into `efe`"))?
        .1;
    for import in &efe_parser::parse(text).file.imports {
        let name = import.module_name();
        // An import cycle ends here too, and then the check reports it.
        if seen.insert(name.clone()) {
            let path = format!("{}.efe", name.replace('.', "/"));
            add(files, Some(name), &path, seen, sources)?;
        }
    }
    sources.push(module, path.to_owned(), text);
    Ok(())
}

/// A program that imports files of `compiler/`, ready to run.
#[cfg(test)]
pub(super) fn beside_the_compiler(program: &'static str) -> Module {
    let mut files = COMPILER.to_vec();
    files.push(("program.efe", program));
    match load(files.leak(), "program.efe") {
        Ok((module, _)) => module,
        Err(e) => panic!("{e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything in a list is used, and everything that is used is in it. A missing file
    /// is an error with its name.
    #[test]
    fn the_lists_have_just_the_files_that_are_imported() {
        for (files, entry) in [(COMPILER, "build.efe"), (RUNTIME, "runtime.efe")] {
            let (_, sources) = load(files, entry).unwrap_or_else(|e| panic!("{e}"));
            let mut used: Vec<_> = sources.files().iter().map(|f| f.path.as_str()).collect();
            used.sort_unstable();
            let listed: Vec<_> = files.iter().map(|f| f.0).collect();
            assert_eq!(used, listed, "the files that {entry} needs, in order");
        }
    }
}
