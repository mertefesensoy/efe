//! The lexer and the parser on any text. A fault is a panic, a broken rule, or too much time or
//! memory. The rules are those of the normal tests, from the same files.

#![no_main]

use libfuzzer_sys::{Corpus, fuzz_target};

#[path = "../../crates/efe_lexer/tests/common/mod.rs"]
mod lexer;
#[path = "../../crates/efe_parser/tests/common/syntax.rs"]
mod syntax;

fuzz_target!(|data: &[u8]| -> Corpus {
    // `efe` refuses a file that isn't UTF-8 before the lexer sees it.
    let Ok(src) = std::str::from_utf8(data) else {
        return Corpus::Reject;
    };
    lexer::checked(src);
    let out = efe_parser::parse(src);
    syntax::check_syntax(src, &out);
    syntax::tokens_agree(src, &out);
    Corpus::Keep
});
