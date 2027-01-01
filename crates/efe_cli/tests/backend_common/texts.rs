//! For the tests of what the backend prints and refuses (`backend_text*.rs`), on every system.

use super::{
    Program, assemble, compile, compile_tool, file, golden, program, program_part, text,
    well_formed,
};

/// A program of `backend_files/tools/`.
pub fn tool(name: &str) -> efe_ir::Module {
    compile_tool(&text(&file(&format!("tools/{name}.efe"))))
}

/// Compares the functions of a program, `_start` and the places of its globals with a golden.
pub fn text_with_globals(name: &str) {
    let got = compile(&[program(&text(&file(&format!("{name}.efe"))))]).remove(0);
    well_formed(&got);
    assert_eq!(assemble(&got, None), "");
    let start = got.find("_start:\n").expect("_start");
    let end = start + got[start..].find("end.0:").expect("its end");
    let places = got.find("\n.bss\n").expect("the places");
    let raw = places + 1 + got[places + 1..].find("\n\n").expect("their end");
    golden(
        &format!("{name}.s"),
        &format!(
            "{}{}{}\n",
            program_part(&got),
            &got[start..end],
            &got[places..raw]
        ),
    );
}

/// Compiles one program for each line and compares the errors.
pub fn refused(cases: &[(&str, &str)]) {
    let programs: Vec<Program> = cases.iter().map(|c| program(c.0)).collect();
    for ((src, want), got) in cases.iter().zip(compile(&programs)) {
        assert_eq!(got, format!("error: {want}"), "{src}");
    }
}

/// `cases` are the bodies of `main`, on line 3. `f` gives an `i64`.
pub fn refused_in_main(cases: &[(&str, &str)]) {
    let cases: Vec<(String, String)> = cases
        .iter()
        .map(|(body, want)| {
            (
                format!("fn f() -> i64 {{ 1 }}\n\nfn main() {{ {body} }}\n"),
                format!("main.efe:3:{want} yet"),
            )
        })
        .collect();
    let cases: Vec<(&str, &str)> = cases.iter().map(|c| (&*c.0, &*c.1)).collect();
    refused(&cases);
}
