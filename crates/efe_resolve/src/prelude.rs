//! The prelude: names every file can use without declaring them.
//!
//! The grammar has no way to declare a function without a body (no `extern`), so
//! the library functions the language provides are listed here. This is the
//! one place to add, rename or remove a built-in.
//!
//! - **Shadowing.** A top-level item or a local with the same name shadows a
//!   built-in, with no error, so a file can define its own `relu`.
//! - **Provisional.** The list is provisional: it covers what the sample
//!   programs need plus the most common tensor operations. What each function
//!   accepts and returns is the type checker's business, not this table's.

/// Built-in functions, in the order they are suggested when a name is misspelt.
pub const FUNCTIONS: &[&str] = &[
    // Elementwise math.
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
    // Activations.
    "relu",
    "gelu",
    "sigmoid",
    "softmax",
    // Reductions.
    "sum",
    "mean",
    "max",
    "min",
    "norm",
    // Shapes and creation.
    "len",
    "transpose",
    "reshape",
    "zeros",
    "ones",
    "zeros_like",
    "ones_like",
    // Checks.
    "finite",
    // Training.
    "cross_entropy",
    "parameters",
    // Model helpers the sample programs use.
    "embed",
    "unembed",
    "batch",
    // Output.
    "print",
];

/// Built-in types: `bool` and the fifteen numeric dtypes, spelled as in literal
/// suffixes and tensor element types.
pub const TYPES: &[&str] = &[
    "bool", "f16", "bf16", "f32", "f64", "f8e4m3", "f8e5m2", "i4", "i8", "i16", "i32", "i64", "u8",
    "u16", "u32", "u64",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_name_is_listed_twice() {
        let mut seen = std::collections::HashSet::new();
        for name in FUNCTIONS.iter().chain(TYPES) {
            assert!(seen.insert(*name), "{name} is listed twice");
        }
    }

    #[test]
    fn the_types_are_bool_and_every_dtype() {
        let mut dtypes: Vec<&str> = efe_parser::Dtype::ALL.iter().map(|d| d.as_str()).collect();
        dtypes.insert(0, "bool");
        assert_eq!(TYPES, dtypes.as_slice());
    }
}
