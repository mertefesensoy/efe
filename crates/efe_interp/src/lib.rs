//! A reference interpreter for the IR of `.efe` programs: the sixth stage of
//! the `efe` toolchain, after the lexer, the parser, name resolution, type
//! checking and lowering.
//!
//! [`run`] evaluates a module's constants, then calls its `fn main()`,
//! writing what `print` prints to `out`. `efe run file.efe` uses it.
//!
//! ```
//! let src = "fn main() {\n    let x = [1.0, 2.0, 3.0];\n    print(\"sum\", sum(x), max: max(x));\n}\n";
//! let module = efe_ir::lower_source(src).expect("checks clean");
//! let mut out = Vec::new();
//! efe_interp::run(&module, &mut out, &efe_interp::Options::default()).expect("runs");
//! assert_eq!(String::from_utf8(out).unwrap(), "sum 6.0 max: 3.0\n");
//! ```
//!
//! # What it does
//!
//! - **Values.** Tensors with bit-exact storage per element type, shared
//!   copy-on-write; structs and layers; string literals; ranges. A weak value
//!   (a literal no context typed) takes the type of what it meets.
//! - **Arithmetic.** Floats compute in `f32` (`f64` for `f64`) and round to
//!   their type once per op; integers compute exactly and must fit their
//!   type. `bf16`, `f16`, `f8e4m3`, `f8e5m2` and `i4` round to nearest, ties
//!   to even.
//! - **Checks.** Everything the checker couldn't know is checked here: every
//!   op's shapes and element types, each call's arguments against its
//!   parameters (binding the sizes), results, constructions, and `check` ops.
//! - **Errors.** A [`RuntimeError`] carries the op's span and the active
//!   calls; [`render`] prints it as the other diagnostics are printed, headed
//!   `runtime error:`. Nothing panics.
//! - **Randomness.** `normal`, `uniform`, `randint` and `sample` draw from
//!   xoshiro256** seeded by [`Options::seed`]: one seed, one stream.
//!   The draws are the same on every system: `randint` is unbiased and uses
//!   integers only, and the others use Efe's own math functions.
//! - **Depth.** At most [`Options::max_calls`] calls (1,000) and
//!   [`Options::max_blocks`] blocks (`if`/`else`, loop bodies, `&&`/`||`
//!   right sides; 5,000) may be open at once; one more is an error. Both
//!   are counts, so a program stops at the same point in every build. Run on
//!   a thread of [`STACK_SIZE`] bytes (64 MiB), which holds both limits with
//!   a wide margin even in a debug build; [`Options::stack_budget`] is only a
//!   backstop below that.
//!
//! - **Gradients.** `grad` walks a tape (decisions 56 and 66) that lasts for
//!   one call of the function containing it: its parameters' float tensors
//!   are the leaves, every float op records while the call runs, and the
//!   tape is dropped when the call returns. Its size (nodes and saved
//!   tensors) is capped at [`Options::tape_budget`].
//! - **Data.** `load_idx(path)` reads an uncompressed IDX file, and
//!   `load_bytes(path)` any file as a `tensor[u8; n]`.
//! - **Text.** `print_text(x)` prints a `u8` scalar or row as UTF-8 text,
//!   each ill-formed sequence shown as U+FFFD, so the output is always valid
//!   UTF-8.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod bits;
mod builtins;
mod carried;
mod error;
mod file_io;
mod format;
#[cfg(test)]
mod gradcheck;
mod idx;
mod index;
mod interp;
mod map;
mod misfits;
mod moves;
mod ops;
mod parse;
#[doc(hidden)]
pub mod probe;
#[cfg(test)]
mod put_back;
mod rng;
mod round;
mod tape;
#[cfg(test)]
mod testing;
mod text;
mod value;
mod work;

pub use error::{RuntimeError, Stop, render, render_sources};
#[doc(hidden)]
pub use interp::sound::{Misfit, Mismatch, Place, Places};

use std::io::Write;

use efe_ir::Module;

/// How to run a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// The seed of `normal` and `uniform` (`efe run --seed N`).
    pub seed: u64,
    /// The most calls that may be active at once.
    pub max_calls: usize,
    /// The most blocks that may be open at once across the active calls: an
    /// `if` or `else` branch, a loop's condition or body, or the right side
    /// of `&&`/`||`. A function's body is part of its call, not a block.
    pub max_blocks: usize,
    /// The most bytes one `grad`'s tape may hold, its nodes and the tensors
    /// they save: past it the run stops with an error naming the limit
    /// (decision 66).
    pub tape_budget: usize,
    /// A backstop, never reached with the default limits on a
    /// [`STACK_SIZE`] thread: past this much stack the run stops with an
    /// error rather than overflow. Keep it at least 1 MiB below the thread's
    /// size.
    pub stack_budget: usize,
    /// Move a value on its last use instead of sharing it, so a write to a
    /// value nothing else holds happens in place (C10, decisions 106 and
    /// 122). On by default; off only to check that moving never changes
    /// what a program computes.
    pub moves: bool,
    /// Keep the types maps carry (Stage G3c, decision 204). On by default;
    /// off only to measure what they cost: an insert then skips their
    /// bookkeeping, as no typed boundary could check the map.
    pub map_types: bool,
}

/// The stack a run needs: run [`run`] on a thread of at least this many bytes
/// (64 MiB), as `efe run` does. The default limits use at most a third of it
/// in a debug build (record section 3), so the counted limits, not the
/// stack, decide where a deep program stops.
pub const STACK_SIZE: usize = 64 * 1024 * 1024;

/// Writes exactly `data` to `path` the way an Efe program's file writes do
/// (decision 220). The bytes go to a temporary file beside `path` first, and
/// `path` is replaced only after they are all written, so a failed write
/// leaves an existing file intact. `efe ir -o` writes with it too (decision
/// 237). Nothing is synced to disk.
///
/// # Errors
///
/// The I/O error of creating, writing or renaming the temporary file, or
/// `InvalidInput` when `path` names no file.
pub fn write_file(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    file_io::write(path, data)
}

impl Default for Options {
    /// Seed 0 (decision 60), 1,000 calls (C21), 5,000 blocks, a 2 GiB tape
    /// (decision 66), a backstop 4 MiB below [`STACK_SIZE`], and moves on.
    fn default() -> Self {
        Self {
            seed: 0,
            max_calls: 1000,
            max_blocks: 5_000,
            tape_budget: 2 << 30,
            stack_budget: STACK_SIZE - 4 * 1024 * 1024,
            moves: true,
            map_types: true,
        }
    }
}

/// What a run counted, for tests and diagnostics.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// How many times `x[i] = v` had to copy a tensor's storage, or `+`
    /// had to copy a `str` before appending to it, because something else
    /// shared it (C10, decision 106). Zero when every write was in place.
    pub copies: u64,
}

/// Runs `module`: its constants in order, then `fn main()`. What `print`
/// prints goes to `out`.
///
/// # Errors
///
/// [`Stop::Error`] for a runtime error (a module without `fn main()`, or
/// with an invalid entry signature, is one too). A returned `Err(e)`
/// also reports an error here. Use [`run_with_args`] to distinguish it.
/// [`Stop::OutputClosed`] when `out` was closed (`| head`), and
/// [`Stop::Output`] when writing to it failed otherwise.
pub fn run(module: &Module, out: &mut dyn Write, options: &Options) -> Result<Stats, Stop> {
    let mut it = interp::Interp::new(module, out, options);
    it.run_unit()?;
    Ok(it.stats)
}

/// The result of an entry that returned normally (decision 218).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainOutcome {
    /// What the program counted while running.
    pub stats: Stats,
    /// The formatted payload when `main` returned `Err(e)`.
    pub error: Option<String>,
}

/// Runs the initializers and entry with the UTF-8 program arguments.
/// Argument strings are passed to an entry declared with `list[str]`.
/// Output stops and runtime errors are reported as in [`run`].
pub fn run_with_args(
    module: &Module,
    args: &[String],
    out: &mut dyn Write,
    options: &Options,
) -> Result<MainOutcome, Stop> {
    let mut it = interp::Interp::new(module, out, options);
    let error = it.run(args)?;
    Ok(MainOutcome {
        stats: it.stats,
        error,
    })
}

/// [`run_with_args`] in the soundness mode, for tests (decision 266): the
/// program runs the same, and every value is compared with the type the IR
/// prints for it. Also what didn't fit, once per place, and the places that
/// were compared.
#[doc(hidden)]
pub fn run_sound(
    module: &Module,
    args: &[String],
    out: &mut dyn Write,
    options: &Options,
) -> (Result<MainOutcome, Stop>, Vec<Mismatch>, Places) {
    let mut it = interp::Interp::new(module, out, options);
    it.sound = Some(Box::default());
    let result = it.run(args);
    let result = result.map(|error| MainOutcome {
        stats: it.stats,
        error,
    });
    let sound = it.sound.take().unwrap_or_default();
    (result, sound.found, sound.compared)
}
