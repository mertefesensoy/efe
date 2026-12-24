//! The assembler written in Efe (`compiler/asm/`): the instruction table, the
//! encoder, jumps, and whole files. The parser's tests are in `asm_text.rs`.

mod asm_common;

use asm_common::{compile, compiler, on_stack, run};

/// Every file in `compiler/asm/` type-checks and lowers, also one that no driver
/// imports yet.
#[test]
fn every_module_compiles() {
    let mut names: Vec<String> = std::fs::read_dir(compiler().join("asm"))
        .expect("read compiler/asm")
        .map(|e| {
            let path = e.expect("an entry").path();
            assert_eq!(path.extension(), Some("efe".as_ref()), "{}", path.display());
            path.file_stem()
                .expect("a name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert!(names.contains(&"inst".to_owned()), "{names:?}");
    let mut entry = String::from("import object;\n");
    for (i, name) in names.iter().enumerate() {
        entry.push_str(&format!("import asm.{name} as m{i};\n"));
    }
    entry.push_str("fn main() { print(\"ok\"); }\n");
    let program = compile(&entry);
    assert_eq!(on_stack(|| run(&program, &[])), Ok("ok\n".to_owned()));
}
