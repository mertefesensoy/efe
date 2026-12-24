//! G4 module loading, resolution and source positions through the CLI.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Project(PathBuf);

impl Project {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("efe_modules_{}_{tag}", std::process::id()));
        fs::create_dir(&path).expect("create module fixture");
        Self(path)
    }

    fn file(&self, relative: &str, source: &str) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).expect("create source directory");
        fs::write(path, source).expect("write module source");
    }

    fn command(&self, args: &[&str], status: i32) -> Output {
        let out = Command::new(env!("CARGO_BIN_EXE_efe"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .expect("run efe");
        assert_eq!(out.status.code(), Some(status), "{}", stderr(&out));
        out
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn two_files_check_lower_and_run_with_public_types() {
    let p = Project::new("two");
    p.file(
        "util/math.efe",
        concat!(
            "pub let BASE: i64 = 40;\r\n",
            "pub let AMOUNT = 2;\r\n",
            "fn private(x: i64) -> i64 { x + BASE }\r\n",
            "pub fn add(x: i64) -> i64 { private(x) }\r\n",
            "pub fn count(xs: list[i64]) -> i64 { len(xs) }\r\n",
            "pub struct Pair[type T] { value: T; }\r\n",
            "pub enum Status { Ready(value: i64), Empty }\r\n",
            "fn main() { print(123); }\r\n",
        ),
    );
    p.file(
        "app.efe",
        concat!(
            "import util.math;\n",
            "import util.math as m;\n",
            "struct Pair { value: str; }\n",
            "fn read(x: math.Pair[i64]) -> i64 { x.value }\n",
            "fn first(xs: list[math.Pair[i64]]) -> math.Pair[i64] { xs[0] }\n",
            "fn pub(pub: i64) -> i64 { pub }\n",
            "fn main() {\n",
            "    let item: m.Pair[i64] = math.Pair(value: 2);\n",
            "    let st: m.Status = m.Status.Ready(value: read(first([item])) |> m.add);\n",
            "    let x = match st { math.Status.Ready(value) => value, math.Status.Empty => 0 };\n",
            "    let math = Pair(value: \"local\");\n",
            "    let amount = m.AMOUNT;\n",
            "    print(pub(x), m.BASE, math.value, m.count([]), u8(1) + amount);\n",
            "}\n",
        ),
    );
    p.command(&["check", "app.efe"], 0);
    let out = p.command(&["run", "app.efe"], 0);
    assert_eq!(out.stdout, b"42 40 local 0 3\n");
    let out = p.command(&["ir", "app.efe"], 0);
    let ir = String::from_utf8(out.stdout).unwrap();
    assert!(ir.contains("fn @util.math.add"), "{ir}");
    assert!(ir.contains("@util.math:4:1"), "{ir}");
    // The project can be found from a different cwd, with no absolute path in IR.
    let relocated = Command::new(env!("CARGO_BIN_EXE_efe"))
        .current_dir(p.0.parent().unwrap())
        .arg("ir")
        .arg(p.0.join("app.efe"))
        .output()
        .unwrap();
    assert!(relocated.status.success(), "{}", stderr(&relocated));
    assert_eq!(ir.as_bytes(), relocated.stdout);

    p.file("no_main.efe", "import util.math;\n");
    assert!(stderr(&p.command(&["run", "no_main.efe"], 1)).contains("has no `fn main()`"));
}

/// A module's constant can wait for the importing file's: an imported function
/// calls a method by name, and the layer comes from the file that imports it
/// (decisions 293 and 296).
#[test]
fn constants_wait_for_each_other_across_modules() {
    let p = Project::new("constant_order");
    p.file(
        "util.efe",
        "pub let BASE = start();\nfn start() -> i64 { LATE * 2 }\npub let LATE = 5;\npub fn ask(u) -> i64 { u.size() }\npub layer One { param w: tensor[f32; 1]; fn size(self) -> i64 { 1 } }\npub let ASKED = ask(One(w: [1.0]));\n",
    );
    let app = |last: &str| {
        format!(
            "import util;\nlet N = f();\nfn f() -> i64 {{ util.BASE + M }}\nlayer L {{ param w: tensor[f32; 1]; fn size(self) -> i64 {{ {last} }} }}\nlet M = util.ask(L(w: [1.0]));\nlet K = 7;\nfn main() {{ print(N, M, util.ASKED); }}\n"
        )
    };
    p.file("app.efe", &app("K"));
    let out = p.command(&["run", "app.efe"], 0);
    assert_eq!(out.stdout, b"17 7 1\n");
    let ir = String::from_utf8(p.command(&["ir", "app.efe"], 0).stdout).unwrap();
    let order: Vec<&str> = ir
        .lines()
        .filter_map(|l| l.strip_prefix("global @")?.split_once(':').map(|x| x.0))
        .collect();
    assert_eq!(
        order,
        ["util.LATE", "util.BASE", "K", "util.ASKED", "M", "N"]
    );

    p.file("app.efe", &app("util.ASKED"));
    let err = stderr(&p.command(&["check", "app.efe"], 1));
    assert!(
        err.contains(
            "constant `util.ASKED` is defined in terms of itself: `util.ASKED` → `util.ask` → `L.size` → `util.ASKED`"
        ),
        "{err}"
    );
    assert!(err.contains("util.efe:6:9"), "{err}");
}

#[test]
fn imported_typed_initializers_fold_to_their_runtime_values_in_patterns() {
    let p = Project::new("patterns");
    p.file(
        "limits.efe",
        "let base: u8 = 0x80;
         pub let zero: u8 = base << 1;
         pub let mask: u8 = !zero;
         pub let signed: i4 = -8_i4 >> 1;",
    );
    p.file(
        "app.efe",
        "import limits;
         fn main() {
             let zero = limits.zero;
             let high: u8 = (limits.mask - 1) / 2;
             let signed = limits.signed;
             let quotient: i64 = -7 / 3;
             let power: i64 = (2 ** 5) ^ 1;
             let found = match limits.mask { zero..high => 0, _ => 1 };
             print(found, zero, high, signed, quotient, power);
             print(match zero { zero => true, _ => false },
                   match high { high => true, _ => false },
                   match signed { signed => true, _ => false },
                   match quotient { quotient => true, _ => false },
                   match power { power => true, _ => false });
         }",
    );
    let out = p.command(&["run", "app.efe"], 0);
    assert_eq!(out.stdout, b"1 0 127 -4 -2 33\ntrue true true true true\n");

    p.file(
        "overflow.efe",
        "fn main() { let a: u8 = 250; let n: u8 = (a + 9) - 4; print(n); }",
    );
    p.command(&["check", "overflow.efe"], 0);
    let err = p.command(&["run", "overflow.efe"], 3);
    assert!(stderr(&err).contains("overflows `u8`"), "{}", stderr(&err));
}

#[test]
fn diamond_initializers_run_once_and_basenames_do_not_merge() {
    let p = Project::new("diamond");
    p.file(
        "shared.efe",
        "pub let V: i64 = init();\nfn init() -> i64 { print(\"shared\"); 41 }\n",
    );
    p.file("a/lib.efe", "import shared;\npub let V: i64 = init();\nfn init() -> i64 { print(\"a\"); shared.V + 1 }\n");
    p.file("b/lib.efe", "import shared;\npub let V: i64 = init();\nfn init() -> i64 { print(\"b\"); shared.V + 2 }\n");
    p.file(
        "app.efe",
        "import a.lib as a;\nimport b.lib as b;\nfn main() { print(a.V, b.V); }\n",
    );
    let out = p.command(&["run", "app.efe"], 0);
    assert_eq!(out.stdout, b"shared\na\nb\n42 43\n");
}

#[test]
fn imports_keep_the_existing_prelude_and_per_file_shadowing() {
    let p = Project::new("prelude");
    p.file(
        "lib.efe",
        "pub fn found(xs: list[i64]) -> Option[i64] { index_of(xs, 2) }\n",
    );
    p.file(
        "app.efe",
        concat!(
            "import lib;\n",
            "enum Option { Local }\n",
            "fn index_of() -> i64 { 123 }\n",
            "fn main() { print(lib.found([1, 2, 3]), Option.Local, index_of()); }\n",
        ),
    );
    let out = p.command(&["run", "app.efe"], 0);
    assert_eq!(out.stdout, b"std.Option.Some(v: 1) Option.Local 123\n");
}

#[test]
fn source_paths_require_exact_case_and_reserve_std() {
    let p = Project::new("paths");
    p.file("Tools/Values.efe", "pub fn get() -> i64 { 1 }\n");
    p.file("Tools/Suffix.EFE", "pub fn get() -> i64 { 1 }\n");
    p.file("std/fake.efe", "pub fn get() -> i64 { 1 }\n");
    for (source, expected) in [
        (
            "import tools.Values;",
            "expected exact on-disk name `tools`",
        ),
        (
            "import Tools.values;",
            "expected exact on-disk name `values.efe`",
        ),
        (
            "import Tools.Suffix;",
            "expected exact on-disk name `Suffix.efe`",
        ),
        ("import missing;", "cannot find module `missing`"),
        ("import std.fake;", "reserved `std` namespace"),
    ] {
        p.file("app.efe", source);
        let error = stderr(&p.command(&["check", "app.efe"], 1));
        assert!(error.contains(expected), "{error}");
        assert!(error.contains("app.efe:1:1"), "{error}");
    }
    p.file(
        "app.efe",
        "import Tools.Values;\nfn main() { print(Values.get()); }\n",
    );
    p.file("alone.efe", "fn main() {}\n");
    p.command(&["check", "app.efe", "alone.efe"], 0);

    for wrong in ["tools.Values", "Tools.values"] {
        p.file(
            "app.efe",
            &format!("import Tools.Values;\nimport {wrong} as wrong;\nfn main() {{}}\n"),
        );
        let error = stderr(&p.command(&["check", "app.efe"], 1));
        assert!(error.contains("expected exact on-disk name"), "{error}");
        assert!(error.contains("app.efe:2:1"), "{error}");
    }
}

#[test]
fn import_bindings_clash_in_either_order_and_remain_local() {
    let p = Project::new("binding");
    p.file("helper.efe", "pub fn get() -> i64 { 1 }\n");
    p.file(
        "bridge.efe",
        "import helper;\npub fn get() -> i64 { helper.get() }\n",
    );
    for source in [
        "import helper;\nfn helper() {}",
        "fn helper() {}\nimport helper;",
        "import helper;\nimport bridge as helper;",
    ] {
        p.file("app.efe", source);
        let error = stderr(&p.command(&["check", "app.efe"], 1));
        assert!(error.contains("import binding `helper` clashes"), "{error}");
    }
    p.file(
        "app.efe",
        "import bridge;\nfn main() { print(helper.get()); }",
    );
    let error = stderr(&p.command(&["check", "app.efe"], 1));
    assert!(error.contains("`helper`"), "{error}");
    assert!(error.contains("app.efe:2:"), "{error}");
}

#[test]
fn private_members_and_types_do_not_leak() {
    let p = Project::new("private");
    p.file(
        "lib.efe",
        "struct Hidden { n: i64; }\nfn hidden() {}\npub fn ok() {}\n",
    );
    for statement in ["lib.hidden();", "let x: lib.Hidden = lib.Hidden(n: 1);"] {
        p.file(
            "app.efe",
            &format!("import lib;\nfn main() {{ {statement} }}"),
        );
        let error = stderr(&p.command(&["check", "app.efe"], 1));
        assert!(error.contains("private"), "{error}");
        assert!(error.contains("app.efe:2:"), "{error}");
    }
    p.file("app.efe", "import lib;\nfn main() {}");
    p.file(
        "lib.efe",
        "struct Hidden { n: i64; }\npub fn leak(items: list[Hidden]) -> list[Hidden] { items }",
    );
    let error = stderr(&p.command(&["check", "app.efe"], 1));
    assert_eq!(error.matches("private type `Hidden`").count(), 2, "{error}");
    assert!(error.contains("lib.efe:2:"), "{error}");
}

#[test]
fn every_public_declaration_keeps_private_types_out_of_its_interface() {
    let p = Project::new("public-types");
    p.file("app.efe", "import leak;\nfn main() {}");
    for item in [
        "pub struct Record { h: Hidden; }",
        "pub enum Wrapper { Value(v: Option[Hidden]) }\npub fn wrap() -> Wrapper { Wrapper.Value(v: Option.None) }",
        "pub let H: Hidden = Hidden(v: 1);",
        "pub let H = Hidden(v: 1);",
        "pub let H = Option.Some(v: Hidden(v: 1));",
        "pub let H: _ = Hidden(v: 1);",
        "pub layer Box { buffer h: Hidden; }",
        "pub layer Box { fn wrap(self, h: Hidden) -> i64 { h.v } }",
    ] {
        p.file("leak.efe", &format!("struct Hidden {{ v: i64; }}\n{item}"));
        let error = stderr(&p.command(&["check", "app.efe"], 1));
        assert!(error.contains("private type `Hidden`"), "{item}: {error}");
        assert!(error.contains("leak.efe:2:"), "{error}");
    }
    p.file(
        "leak.efe",
        r#"
struct Hidden { v: i64; }
pub struct Visible { v: i64; }
pub enum Wrapper { Value(v: Visible) }
pub let H = { let h: Hidden = Hidden(v: 1); Visible(v: h.v) };
pub fn wrap() -> Wrapper {
    let h: Hidden = Hidden(v: H.v);
    Wrapper.Value(v: Visible(v: h.v))
}
"#,
    );
    p.file(
        "app.efe",
        r#"
import leak;
fn main() {
    let local = match leak.wrap() { leak.Wrapper.Value(v) => v };
    print(leak.H.v, local.v);
}
"#,
    );
    assert_eq!(p.command(&["run", "app.efe"], 0).stdout, b"1 1\n");
}

#[test]
fn cycles_report_every_import_position() {
    let p = Project::new("cycle");
    p.file("app.efe", "import a;\n");
    p.file("a.efe", "// α\r\n\r\nimport b;\r\n");
    p.file("b.efe", "\nimport c;\n");
    p.file("c.efe", "import a;\n");
    let error = stderr(&p.command(&["check", "app.efe"], 1));
    for expected in [
        "import cycle: a -> b -> c -> a",
        "a.efe:3:1",
        "b.efe:2:1",
        "c.efe:1:1",
    ] {
        assert!(error.contains(expected), "{error}");
    }
    p.file("app.efe", "import app;\n");
    let error = stderr(&p.command(&["check", "app.efe"], 1));
    assert!(error.contains("import cycle: app -> app"), "{error}");
    assert!(error.contains("app.efe:1:1"), "{error}");
}

#[test]
fn diagnostics_use_each_files_unicode_columns_and_crlf_lines() {
    let p = Project::new("positions");
    p.file("app.efe", "import helper;\nfn main() { helper.fail(0); }\n");
    let prefix = "pub fn fail(β: i64) {\r\n    let π = 1;\r\n";
    p.file("helper.efe", &format!("{prefix}    print(π, $);\r\n}}\r\n"));
    let error = stderr(&p.command(&["ir", "app.efe"], 1));
    assert!(error.contains("helper.efe:3:14"), "{error}");
    p.file(
        "helper.efe",
        &format!("{prefix}    print(π, nope);\r\n}}\r\n"),
    );
    let error = stderr(&p.command(&["check", "app.efe"], 1));
    assert!(error.contains("helper.efe:3:14"), "{error}");
    p.file(
        "helper.efe",
        &format!("{prefix}    print(π, \"x\" + β);\r\n}}\r\n"),
    );
    let error = stderr(&p.command(&["check", "app.efe"], 1));
    assert!(error.contains("helper.efe:3:20"), "{error}");
    p.file(
        "helper.efe",
        &format!("{prefix}    print(π, 1 / β);\r\n}}\r\n"),
    );
    let error = stderr(&p.command(&["run", "app.efe"], 3));
    assert!(error.contains("helper.efe:3:14"), "{error}");
    assert!(error.contains("called from app.efe:2:13"), "{error}");
}
