//! The prelude: names every file can use without declaring them.
//!
//! - **Functions.** The standard library, `std/prelude.efe`, declares most of
//!   them as signatures written in Efe (see [`crate::library`]). A
//!   few can't be written as one signature, and the type checker types them by
//!   its own rules: [`SPECIAL`]. Together they are [`functions`].
//! - **Types.** `bool` and the dtypes, in [`TYPES`].
//! - **Reserved words.** What a type parameter can't be called besides, in
//!   [`IR_TYPE_WORDS`].
//! - **Shadowing.** A top-level item or a local with the same name shadows a
//!   built-in, with no error, so a file can define its own `relu`.

use std::sync::LazyLock;

use crate::library::library;

/// Built-in functions the type checker types by its own rules, because their
/// result's shape depends on an argument's value, or they take any number of
/// arguments. The standard library does not declare them.
pub const SPECIAL: &[&str] = &[
    "len",
    "transpose",
    "reshape",
    "zeros",
    "ones",
    "normal",
    "uniform",
    "expand",
    "maximum",
    "minimum",
    "parameters",
    "print",
    "load_idx",
    "load_bytes",
    "randint",
    "sample",
    "print_text",
    "to_bits",
    "wrapping_add",
    "wrapping_sub",
    "wrapping_mul",
];

/// Every built-in function: the standard library's, in source order, then
/// [`SPECIAL`]. This is also the order they are suggested in when a name is
/// misspelt.
#[must_use]
pub fn functions() -> &'static [&'static str] {
    static NAMES: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
        let mut names: Vec<&'static str> = library().function_names().collect();
        names.extend_from_slice(SPECIAL);
        names
    });
    &NAMES
}

/// Built-in types: `bool` and the fifteen numeric dtypes, spelled as in literal
/// suffixes and tensor element types, then `str`, the type of text (decision
/// 105), which is not an element type: there is no `tensor[str]`; then
/// `list`, which takes its element type as one type argument, `list[i64]`
/// (Stage G3b, decision 160); then `map`, which takes its key and value
/// types, `map[str, i64]` (Stage G3c, decision 200).
pub const TYPES: &[&str] = &[
    "bool", "f16", "bf16", "f32", "f64", "f8e4m3", "f8e5m2", "i4", "i8", "i16", "i32", "i64", "u8",
    "u16", "u32", "u64", "str", "list", "map",
];

/// Words the IR's text writes bare in a type that name no type in source
/// code. A type parameter can't take one, as it can't take one of [`TYPES`]:
/// `%x: unknown` must mean a value of any type, never a variable called
/// `unknown` (decision 256). A size variable may, since its place in a type
/// tells it apart, and an element-type variable starts with a capital.
///
/// `docs/ir/efe-ir-1.md` has the grammar these come from, and
/// `crates/efe_ir/tests/spec.rs` fails if it gains a word that a type
/// parameter can still take.
pub const IR_TYPE_WORDS: &[&str] = &["range", "never", "unknown", "own"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_name_is_listed_twice() {
        let mut seen = std::collections::HashSet::new();
        for name in functions().iter().chain(TYPES).chain(IR_TYPE_WORDS) {
            assert!(seen.insert(*name), "{name} is listed twice");
        }
    }

    #[test]
    fn the_types_are_bool_every_dtype_and_str() {
        let mut dtypes: Vec<&str> = efe_parser::Dtype::ALL.iter().map(|d| d.as_str()).collect();
        dtypes.insert(0, "bool");
        dtypes.push("str");
        dtypes.push("list");
        dtypes.push("map");
        assert_eq!(TYPES, dtypes.as_slice());
    }

    #[test]
    fn the_library_loads_cleanly_and_declares_every_other_function() {
        let lib = library();
        assert!(
            lib.parsed.diagnostics.is_empty(),
            "{:#?}",
            lib.parsed.diagnostics
        );
        assert!(
            lib.resolved.diagnostics.is_empty(),
            "{:#?}",
            lib.resolved.diagnostics
        );
        let declared: Vec<&str> = lib.function_names().collect();
        assert_eq!(
            declared,
            [
                "abs",
                "exp",
                "log",
                "sqrt",
                "round",
                "floor",
                "ceil",
                "sin",
                "cos",
                "tanh",
                "relu",
                "gelu",
                "sigmoid",
                "softmax",
                "sum",
                "mean",
                "max",
                "min",
                "norm",
                "argmax",
                "zeros_like",
                "ones_like",
                "finite",
                "cross_entropy",
                "embed",
                "unembed",
                // Text, Stage G1c.
                "bytes",
                "from_utf8",
                "from_utf8_lossy",
                "parse_i4",
                "parse_i8",
                "parse_i16",
                "parse_i32",
                "parse_i64",
                "parse_u8",
                "parse_u16",
                "parse_u32",
                "parse_u64",
                "parse_f16",
                "parse_bf16",
                "parse_f32",
                "parse_f64",
                "parse_f8e4m3",
                "parse_f8e5m2",
                "parse_bool",
                "push",
                "pop",
                "insert",
                "remove",
                "last",
                "concat",
                "chars",
                "get",
                "has",
                "keys",
                "values",
                "contains",
                "index_of",
                "reverse",
                "get_or",
                "read_text",
                "read_bytes",
                "write_text",
                "write_bytes",
                "same_bytes",
                "bytes_to_list",
                "list_to_bytes",
                // Bits, before the freeze.
                "f16_from_bits",
                "bf16_from_bits",
                "f32_from_bits",
                "f64_from_bits",
                "f8e4m3_from_bits",
                "f8e5m2_from_bits",
                "i8_from_bits",
                "i16_from_bits",
                "i32_from_bits",
                "i64_from_bits",
            ]
        );
        for name in SPECIAL {
            assert!(!declared.contains(name), "{name} is special and declared");
        }
    }
}
