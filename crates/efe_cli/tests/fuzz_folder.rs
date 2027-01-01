//! `fuzz/` needs packages that aren't ours, and Efe has none. So this holds the two apart: what stands in
//! the lock file of Efe, and what stands in the one of `fuzz/`.
//!
//! The second list also says what is fuzzed. Only the lexer and the parser may be, because everything that
//! a run finds is public. `docs/security/fuzzing.md` says more.

use std::path::{Path, PathBuf};

/// The packages of `fuzz/Cargo.lock` that come from crates.io. The lock file has their hashes.
const PACKAGES: [&str; 7] = [
    "arbitrary 1.5.0",
    "cc 1.14.0",
    "find-msvc-tools 0.1.18",
    "jobserver 0.1.32",
    "libc 0.2.192",
    "libfuzzer-sys 0.4.13",
    "shlex 2.0.1",
];

/// Our own packages there, besides `efe_fuzz` itself.
const FUZZED: [&str; 2] = ["efe_lexer", "efe_parser"];

const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

fn read(path: &str) -> String {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.replace("\r\n", "\n")
}

#[derive(Debug, Default)]
struct Package {
    /// The name and the version, with a space between them.
    name: String,
    source: String,
    checksum: String,
}

/// The packages of a lock file.
fn packages(lock: &str) -> Vec<Package> {
    let value = |part: &str, key: &str| {
        let start = format!("{key} = \"");
        part.lines()
            .find_map(|l| l.strip_prefix(start.as_str())?.strip_suffix('"'))
            .unwrap_or("")
            .to_owned()
    };
    lock.split("[[package]]")
        .skip(1)
        .map(|part| Package {
            name: format!("{} {}", value(part, "name"), value(part, "version")),
            source: value(part, "source"),
            checksum: value(part, "checksum"),
        })
        .collect()
}

/// What in the lock file of Efe isn't ours.
fn efe_problems(lock: &str) -> Vec<String> {
    let all = packages(lock);
    let mut wrong = Vec::new();
    if !all.iter().any(|p| p.name.starts_with("efe_cli ")) {
        wrong.push("Cargo.lock: efe_cli wasn't found".to_owned());
    }
    for package in all {
        // A package without a source is a folder of the workspace.
        if !package.name.starts_with("efe_") || !package.source.is_empty() {
            wrong.push(format!("Cargo.lock: {} isn't a part of Efe", package.name));
        }
    }
    wrong
}

/// How the lock file of `fuzz/` differs from the two lists, when Efe has the version `efe`.
fn fuzz_problems(lock: &str, efe: &str) -> Vec<String> {
    let mut ours: Vec<String> = FUZZED.iter().map(|n| format!("{n} {efe}")).collect();
    ours.push("efe_fuzz 0.0.0".to_owned());
    let mut want: Vec<String> = ours.clone();
    want.extend(PACKAGES.map(str::to_owned));
    let all = packages(lock);
    let mut wrong = Vec::new();
    for package in &all {
        let name = &package.name;
        let outside = !ours.contains(name);
        if !want.contains(name) {
            wrong.push(format!("fuzz/Cargo.lock: {name} isn't on the lists"));
        } else if outside && (package.source != CRATES_IO || package.checksum.len() != 64) {
            wrong.push(format!("fuzz/Cargo.lock: {name} has no hash of crates.io"));
        } else if !outside && !package.source.is_empty() {
            wrong.push(format!("fuzz/Cargo.lock: {name} isn't our own folder"));
        }
    }
    for name in want {
        if !all.iter().any(|p| p.name == name) {
            wrong.push(format!("fuzz/Cargo.lock: {name} is missing"));
        }
    }
    wrong
}

#[test]
fn efe_has_no_package_of_somebody_else() {
    let wrong = efe_problems(&read("Cargo.lock"));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(
        !read("Cargo.toml").contains("fuzz"),
        "the Cargo.toml of the repository may not name `fuzz`"
    );
}

#[test]
fn the_fuzzing_has_only_the_packages_of_the_lists() {
    let wrong = fuzz_problems(&read("fuzz/Cargo.lock"), env!("CARGO_PKG_VERSION"));
    assert!(
        wrong.is_empty(),
        "{}\n\nA new version of Efe needs its number in fuzz/Cargo.lock too, at `efe_lexer` and `efe_parser`.",
        wrong.join("\n")
    );
}

#[test]
fn only_the_parser_is_fuzzed() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fuzz/fuzz_targets");
    let mut files: Vec<String> = std::fs::read_dir(folder)
        .expect("fuzz/fuzz_targets")
        .map(|entry| entry.expect("an entry").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(files, ["parser.rs"], "see docs/security/fuzzing.md first");
}

/// Git would change a CR LF in a finding to LF, and then it might find nothing any more.
#[test]
fn a_finding_keeps_every_byte() {
    assert!(
        read(".gitattributes")
            .lines()
            .any(|l| l == "fuzz/found/* -text")
    );
}

/// Each change of a lock file gives its error.
#[test]
fn each_change_of_a_lock_file_is_found() {
    let efe = read("Cargo.lock");
    let fuzz = read("fuzz/Cargo.lock");
    let other = "\n[[package]]\nname = \"other\"\nversion = \"1.0.0\"\n";
    let checker = "\n[[package]]\nname = \"efe_check\"\nversion = \"0.1.0\"\n";
    let changed = |text: &str, from: &str, to: &str| {
        assert!(text.contains(from), "{from:?} isn't in the file");
        text.replacen(from, to, 1)
    };
    let version = env!("CARGO_PKG_VERSION");
    let hash = fuzz
        .lines()
        .find(|l| l.starts_with("checksum"))
        .expect("a hash");
    let lexer = format!("name = \"efe_lexer\"\nversion = \"{version}\"\n");
    let from_outside = format!("{lexer}source = \"{CRATES_IO}\"\n");
    let cases = [
        (
            efe_problems(&format!("{efe}{other}")),
            "other 1.0.0 isn't a part of Efe",
        ),
        (
            efe_problems(&changed(&efe, &lexer, &from_outside)),
            "isn't a part of Efe",
        ),
        (efe_problems(""), "efe_cli wasn't found"),
        (
            fuzz_problems(&format!("{fuzz}{other}"), version),
            "other 1.0.0 isn't on the lists",
        ),
        (
            fuzz_problems(&format!("{fuzz}{checker}"), version),
            "efe_check 0.1.0 isn't on the lists",
        ),
        (
            fuzz_problems(
                &changed(&fuzz, "version = \"1.14.0\"", "version = \"1.17.0\""),
                version,
            ),
            "cc 1.14.0 is missing",
        ),
        (
            fuzz_problems(&changed(&fuzz, hash, ""), version),
            "has no hash of crates.io",
        ),
        (
            fuzz_problems(
                &changed(&fuzz, CRATES_IO, "git+https://example.org/x"),
                version,
            ),
            "has no hash of crates.io",
        ),
        (
            fuzz_problems(&changed(&fuzz, &lexer, &from_outside), version),
            "isn't our own folder",
        ),
        (fuzz_problems(&fuzz, "9.9.9"), "efe_lexer 9.9.9 is missing"),
    ];
    for (found, error) in cases {
        assert!(
            found.iter().any(|p| p.contains(error)),
            "has to say {error:?}, and says {found:?}"
        );
    }
}
