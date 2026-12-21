//! File effects shared by static checking and the interpreter.

/// Whether a prelude function is one of G4's whole-file operations.
#[must_use]
pub fn is_file_io(name: &str) -> bool {
    matches!(
        name,
        "read_text" | "read_bytes" | "write_text" | "write_bytes"
    )
}

/// Where executing a whole-file operation is forbidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileEffectContext {
    /// Initializing a top-level constant, including calls it makes.
    ModuleInitializer,
    /// Running a function under the tape, including calls it makes.
    Differentiated,
}

impl FileEffectContext {
    /// The common message for static and runtime diagnostics.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::ModuleInitializer => "file I/O is not allowed in a module initializer",
            Self::Differentiated => "file I/O is not allowed during differentiated execution",
        }
    }

    /// The common help text for static and runtime diagnostics, if any.
    #[must_use]
    pub fn hint(self) -> Option<&'static str> {
        match self {
            Self::ModuleInitializer => None,
            Self::Differentiated => Some("do the file operation in the caller"),
        }
    }
}
