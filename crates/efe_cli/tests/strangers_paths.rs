//! More of a folder that somebody else has made: links in a circle, pipes in place of a folder, and other
//! spellings of the path of a source file for `-o`. `strangers_folder.rs` has the plain cases.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("efe_paths_{}_{tag}", std::process::id()));
        std::fs::create_dir_all(path.join("parts")).expect("make a folder");
        let folder = Self(path);
        folder.write("app.efe", APP);
        folder.write("parts/one.efe", ONE);
        folder
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).expect("write a file");
    }

    fn read(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.0.join(name)).expect("read a file")
    }

    /// Exit status and stderr of a command that has to end within 60 seconds. `input` is its stdin.
    #[track_caller]
    fn efe(&self, args: &[&str], input: Stdio) -> (Option<i32>, String) {
        let mut command = if cfg!(unix) {
            let mut sh = Command::new("sh");
            sh.args(["-c", "ulimit -v 4194304 2>/dev/null; exec \"$0\" \"$@\""])
                .arg(env!("CARGO_BIN_EXE_efe"));
            sh
        } else {
            Command::new(env!("CARGO_BIN_EXE_efe"))
        };
        let mut child = command
            .args(args)
            .current_dir(&self.0)
            .stdin(input)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run the efe binary");
        let begin = Instant::now();
        while child.try_wait().expect("ask for the command").is_none() {
            if begin.elapsed() > Duration::from_secs(60) {
                child.kill().expect("end the command");
                child.wait().expect("the end of the command");
                panic!("{args:?} didn't end");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let out = child.wait_with_output().expect("its output");
        let said = String::from_utf8(out.stderr).expect("UTF-8");
        (out.status.code(), said)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const APP: &str = "import parts.one;\nfn main() { print(one.f()); }\n";
const ONE: &str = "pub fn f() -> i64 { 1 }\n";

/// Whatever the spelling is, the source keeps its bytes. `refused` says whether the command has to say no: a
/// hard link may be replaced, because that leaves the source alone.
#[track_caller]
fn keeps_the_sources(folder: &Folder, out: &Path, refused: bool) {
    let out = out.to_str().expect("UTF-8");
    for command in ["ir", "build"] {
        let (status, said) = folder.efe(&[command, "app.efe", "-o", out], Stdio::null());
        assert_eq!(
            folder.read("app.efe"),
            APP.as_bytes(),
            "{command} -o {out}: {said}"
        );
        assert_eq!(
            folder.read("parts/one.efe"),
            ONE.as_bytes(),
            "{command} -o {out}: {said}"
        );
        println!("{command} -o {out}: {status:?} {said}");
        if refused {
            assert_eq!(status, Some(2), "{command} -o {out}: {said}");
        }
    }
}

#[test]
fn a_source_under_another_spelling() {
    let folder = Folder::new("spelling");
    let full = |name: &str| folder.0.join(name);
    for name in [
        "./app.efe",
        "parts/../app.efe",
        "parts/./one.efe",
        "parts//one.efe",
    ] {
        keeps_the_sources(&folder, Path::new(name), true);
        keeps_the_sources(&folder, &full(name), true);
    }
    for name in ["app.efe", "parts/one.efe"] {
        let real = full(name).canonicalize().expect("the real path");
        keeps_the_sources(&folder, &real, true);
    }
}

/// `--keep` writes two files more, and no module is called so, but the first file may be.
#[test]
fn a_source_where_keep_writes() {
    let folder = Folder::new("keep");
    for name in ["tool.ir", "tool.s"] {
        folder.write(name, APP);
        let (status, said) =
            folder.efe(&["build", name, "-o", "tool.exe", "--keep"], Stdio::null());
        let why = format!(
            "error: `efe build` won't write {name}, because it is the source file {name}\n"
        );
        assert_eq!((status, said), (Some(2), why));
        assert_eq!(folder.read(name), APP.as_bytes());
        assert!(!folder.0.join("tool.exe").exists());
        std::fs::remove_file(folder.0.join(name)).expect("remove the file");
    }
}

/// Windows, and macOS as it comes, take both for one file.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_source_in_upper_case() {
    let folder = Folder::new("case");
    if !folder.0.join("APP.EFE").exists() {
        panic!("this disk tells the cases apart, so the test says nothing");
    }
    for name in ["APP.EFE", "App.efe", "PARTS/one.efe", "parts/ONE.EFE"] {
        keeps_the_sources(&folder, Path::new(name), true);
        keeps_the_sources(&folder, &folder.0.join(name), true);
    }
}

/// `é` as one letter and as two. macOS takes both for one name.
#[cfg(target_os = "macos")]
#[test]
fn a_source_with_another_form_of_a_letter() {
    let folder = Folder::new("letters");
    folder.write("\u{e9}.efe", "fn main() { }\n");
    for command in ["ir", "build"] {
        let (status, said) = folder.efe(
            &[command, "\u{e9}.efe", "-o", "e\u{301}.efe"],
            Stdio::null(),
        );
        assert_eq!(folder.read("\u{e9}.efe"), b"fn main() { }\n", "{said}");
        assert_eq!(status, Some(2), "{said}");
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_hard_link_to_a_source() {
    let folder = Folder::new("hard");
    for (source, link) in [("app.efe", "a.out"), ("parts/one.efe", "b.out")] {
        std::fs::hard_link(folder.0.join(source), folder.0.join(link)).expect("make a link");
        keeps_the_sources(&folder, Path::new(link), false);
    }
}

#[cfg(windows)]
#[test]
fn a_source_by_the_ways_of_windows() {
    use std::os::windows::fs::{symlink_dir, symlink_file};

    let folder = Folder::new("windows");
    for name in [
        ".\\app.efe",
        "parts\\..\\app.efe",
        "app.efe.",
        "app.efe ",
        "app.efe...",
    ] {
        keeps_the_sources(&folder, Path::new(name), true);
    }
    // A stream of the file is no other file. Whatever becomes of it, the text stays.
    keeps_the_sources(&folder, Path::new("app.efe::$DATA"), false);
    symlink_file("app.efe", folder.0.join("link.out")).expect("make a link");
    keeps_the_sources(&folder, Path::new("link.out"), true);
    symlink_dir("parts", folder.0.join("linked")).expect("make a link");
    keeps_the_sources(&folder, Path::new("linked\\one.efe"), true);
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J", "joined", "parts"])
        .current_dir(&folder.0)
        .status();
    assert!(made.expect("run mklink").success());
    keeps_the_sources(&folder, Path::new("joined\\one.efe"), true);
}

/// What an import can be that isn't a file: a folder with its name, and nothing at all.
#[test]
fn an_import_that_is_a_folder() {
    let folder = Folder::new("folder");
    std::fs::remove_file(folder.0.join("parts/one.efe")).expect("remove it");
    std::fs::create_dir(folder.0.join("parts/one.efe")).expect("make a folder");
    for command in ["check", "ir", "run", "build"] {
        let (status, said) = folder.efe(&[command, "app.efe"], Stdio::null());
        assert_eq!(status, Some(1), "{command}: {said}");
        assert!(said.starts_with("error: cannot read "), "{command}: {said}");
        assert!(said.contains("\n --> app.efe:1:1\n"), "{command}: {said}");
    }
}

#[cfg(unix)]
mod links {
    use super::{Folder, ONE};
    use std::fs::File;
    use std::os::unix::fs::symlink;
    use std::process::{Command, Stdio};

    fn refused(folder: &Folder, what: &str) {
        for command in ["check", "ir", "run", "build"] {
            let (status, said) = folder.efe(&[command, "app.efe"], Stdio::null());
            assert_eq!(status, Some(1), "{what}, {command}: {said}");
            assert!(
                said.starts_with("error: cannot "),
                "{what}, {command}: {said}"
            );
            assert!(
                said.contains("\n --> app.efe:1:1\n"),
                "{what}, {command}: {said}"
            );
        }
    }

    #[test]
    fn a_circle_of_links() {
        let folder = Folder::new("circle");
        let one = folder.0.join("parts/one.efe");
        std::fs::remove_file(&one).expect("remove it");
        symlink("one.efe", &one).expect("make a link");
        refused(&folder, "a link to itself");
        std::fs::remove_file(&one).expect("remove it");
        symlink("two.efe", &one).expect("make a link");
        symlink("one.efe", folder.0.join("parts/two.efe")).expect("make a link");
        refused(&folder, "two links in a circle");
        std::fs::remove_file(&one).expect("remove it");
        symlink("nothing", &one).expect("make a link");
        refused(&folder, "a link to nothing");
        // A folder inside itself is a long way to the same file, and it ends.
        std::fs::remove_file(&one).expect("remove it");
        folder.write("parts/one.efe", ONE);
        symlink(".", folder.0.join("parts/again")).expect("make a link");
        folder.write(
            "app.efe",
            "import parts.again.again.one;\nfn main() { print(one.f()); }\n",
        );
        assert_eq!(folder.efe(&["check", "app.efe"], Stdio::null()).0, Some(0));
    }

    /// The folder of a module is a pipe, a device or a file. Opening one as a folder may not wait.
    #[test]
    fn a_folder_that_is_none() {
        let folder = Folder::new("nofolder");
        std::fs::remove_dir_all(folder.0.join("parts")).expect("remove it");
        let parts = folder.0.join("parts");
        let made = Command::new("mkfifo").arg(&parts).status();
        assert!(made.expect("run mkfifo").success());
        refused(&folder, "a pipe");
        for target in ["/dev/zero", "/dev/null", "app.efe"] {
            std::fs::remove_file(&parts).expect("remove it");
            symlink(target, &parts).expect("make a link");
            refused(&folder, target);
        }
    }

    /// An import that leads to the command's own stdin, which is a pipe here.
    #[test]
    fn an_import_from_stdin() {
        let folder = Folder::new("stdin");
        let one = folder.0.join("parts/one.efe");
        std::fs::remove_file(&one).expect("remove it");
        symlink("/dev/stdin", &one).expect("make a link");
        for command in ["check", "ir", "run", "build"] {
            let (status, said) = folder.efe(&[command, "app.efe"], Stdio::piped());
            assert_eq!(status, Some(1), "{command}: {said}");
            assert!(
                said.contains("it isn't an ordinary file"),
                "{command}: {said}"
            );
        }
    }

    /// The first file through stdin, for the commands that write a file.
    #[test]
    #[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
    fn the_first_file_from_stdin_and_an_output() {
        let folder = Folder::new("first");
        folder.write("app.efe", "fn main() { print(42); }\n");
        for (command, out) in [("ir", "out.ir"), ("build", "out.exe")] {
            let app = File::open(folder.0.join("app.efe")).expect("open it");
            let (status, said) = folder.efe(&[command, "/dev/stdin", "-o", out], app.into());
            assert_eq!(status, Some(0), "{command}: {said}");
            assert!(!folder.read(out).is_empty());
        }
    }
}
