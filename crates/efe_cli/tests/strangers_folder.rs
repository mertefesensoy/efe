//! `efe` in a folder that somebody else has made: an import is only read if it is an ordinary file, so it can't
//! make the command wait for ever or fill the memory. And `efe` never writes over a source file.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A folder for one test, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("efe_stranger_{}_{tag}", std::process::id()));
        std::fs::create_dir_all(&path).expect("make a folder");
        Self(path)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("make a folder");
        std::fs::write(path, text).expect("write a file");
    }

    fn read(&self, name: impl AsRef<Path>) -> Vec<u8> {
        std::fs::read(self.0.join(name)).expect("read a file")
    }

    fn efe(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_efe"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("run the efe binary")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const APP: &str = "import parts.one;\nfn main() { print(one.f()); }\n";
const ONE: &str = "pub fn f() -> i64 { 1 }\n";

#[test]
fn efe_ir_never_writes_over_a_source_file() {
    let folder = Folder::new("ir");
    folder.write("own.efe", "fn main() { }\n");
    folder.write("app.efe", APP);
    folder.write("parts/one.efe", ONE);
    let refuses = |file: &str, out: &str, source: &str| {
        let got = folder.efe(&["ir", file, "-o", out]);
        let said = String::from_utf8_lossy(&got.stderr).into_owned();
        assert_eq!(got.status.code(), Some(2), "{file} {out}: {said}");
        assert_eq!(
            said,
            format!("error: `efe ir` won't write {out}, because it is the source file {source}\n")
        );
    };
    refuses("own.efe", "own.efe", "own.efe");
    refuses("own.efe", "parts/../own.efe", "own.efe");
    refuses("app.efe", "app.efe", "app.efe");
    let one = Path::new(".").join("parts").join("one.efe");
    refuses("app.efe", "parts/one.efe", one.to_str().unwrap());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("own.efe", folder.0.join("link.ir")).expect("make a link");
        refuses("own.efe", "link.ir", "own.efe");
    }
    assert_eq!(folder.read("own.efe"), b"fn main() { }\n");
    assert_eq!(folder.read("app.efe"), APP.as_bytes());
    assert_eq!(folder.read("parts/one.efe"), ONE.as_bytes());

    // A file that isn't part of the program is replaced, as before, and so is an older result.
    for file in ["own.efe", "app.efe"] {
        for _ in 0..2 {
            let got = folder.efe(&["ir", file, "-o", "out.ir"]);
            assert_eq!(got.status.code(), Some(0));
            assert_eq!(folder.read("out.ir"), folder.efe(&["ir", file]).stdout);
        }
    }
}

/// A name that isn't valid UTF-8 is the same file too, though it can't be shown as it is. macOS has no such names.
#[cfg(target_os = "linux")]
#[test]
fn a_source_file_whose_name_is_not_text() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let folder = Folder::new("bytes");
    let inside = folder.0.join(OsStr::from_bytes(b"x\xff"));
    std::fs::create_dir_all(inside.join("parts")).expect("make a folder");
    std::fs::write(inside.join("app.efe"), APP).expect("write a file");
    std::fs::write(inside.join("parts/one.efe"), ONE).expect("write a file");
    for (out, text) in [("app.efe", APP), ("parts/one.efe", ONE)] {
        for command in ["ir", "build"] {
            let got = Command::new(env!("CARGO_BIN_EXE_efe"))
                .arg(command)
                .arg(inside.join("app.efe"))
                .arg("-o")
                .arg(inside.join(out))
                .output()
                .expect("run the efe binary");
            let said = String::from_utf8_lossy(&got.stderr).into_owned();
            assert_eq!(got.status.code(), Some(2), "{said}");
            assert!(said.contains("because it is the source file "), "{said}");
            assert_eq!(folder.read(inside.join(out)), text.as_bytes());
        }
    }
}

/// An import may have 64 MiB and not one byte more.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn an_import_of_64_mib() {
    let folder = Folder::new("large");
    folder.write("app.efe", APP);
    let mut one = ONE.as_bytes().to_vec();
    one.resize(64 * 1024 * 1024, b' ');
    std::fs::create_dir(folder.0.join("parts")).expect("make a folder");
    std::fs::write(folder.0.join("parts/one.efe"), &one).expect("write a file");
    let got = folder.efe(&["check", "app.efe"]);
    assert_eq!(String::from_utf8_lossy(&got.stderr), "app.efe: ok\n");
}

#[test]
fn an_import_of_more_than_64_mib() {
    let folder = Folder::new("larger");
    folder.write("app.efe", APP);
    folder.write("parts/one.efe", ONE);
    let one = std::fs::File::options()
        .write(true)
        .open(folder.0.join("parts/one.efe"))
        .expect("open the file");
    for size in [64 * 1024 * 1024 + 1, 256 * 1024 * 1024] {
        one.set_len(size).expect("make the file longer");
        let got = folder.efe(&["check", "app.efe"]);
        let said = String::from_utf8_lossy(&got.stderr).into_owned();
        assert_eq!(got.status.code(), Some(1), "{said}");
        let path = Path::new(".").join("parts").join("one.efe");
        let want = format!(
            "error: cannot read {}: it is larger than 64 MiB, the most that an import may have\n --> app.efe:1:1\n",
            path.display()
        );
        assert!(said.starts_with(&want), "{said}");
    }
}

/// Pipes, and devices without an end. If one were read, the command would wait or fill the memory. So each one
/// has 10 seconds, and 4 GiB where the shell can set a limit.
#[cfg(unix)]
mod not_ordinary {
    use super::{APP, Folder};
    use std::io::Write as _;
    use std::os::unix::fs::symlink;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// The exit status and stderr of a command that has to end.
    #[track_caller]
    fn ends(folder: &Folder, args: &[&str]) -> (Option<i32>, String) {
        let (status, _, said) = ends_with(folder, args, None);
        (status, said)
    }

    /// The same with stdout. `input` comes through a pipe as stdin.
    #[track_caller]
    fn ends_with(
        folder: &Folder,
        args: &[&str],
        input: Option<&str>,
    ) -> (Option<i32>, String, String) {
        let mut child = Command::new("sh")
            .args(["-c", "ulimit -v 4194304 2>/dev/null; exec \"$0\" \"$@\""])
            .arg(env!("CARGO_BIN_EXE_efe"))
            .args(args)
            .current_dir(&folder.0)
            .stdin(input.map_or_else(Stdio::null, |_| Stdio::piped()))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run the efe binary");
        if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
            // A short text fits into the pipe. If the command ends without reading it, its status says more.
            let _ = stdin.write_all(text.as_bytes());
        }
        let begin = Instant::now();
        while child.try_wait().expect("ask for the command").is_none() {
            if begin.elapsed() > Duration::from_secs(10) {
                child.kill().expect("end the command");
                child.wait().expect("the end of the command");
                panic!("{args:?} didn't end");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let out = child.wait_with_output().expect("its output");
        let [printed, said] =
            [out.stdout, out.stderr].map(|b| String::from_utf8(b).expect("UTF-8"));
        (out.status.code(), printed, said)
    }

    fn pipe(folder: &Folder, name: &str) {
        let made = Command::new("mkfifo").arg(folder.0.join(name)).status();
        assert!(made.expect("run mkfifo").success());
    }

    #[test]
    fn an_import() {
        let folder = Folder::new("import");
        folder.write("app.efe", APP);
        std::fs::create_dir(folder.0.join("parts")).expect("make a folder");
        let one = folder.0.join("parts/one.efe");
        pipe(&folder, "pipe");
        let refuses = |what: &str| {
            for command in ["check", "ir", "run", "build"] {
                let (status, said) = ends(&folder, &[command, "app.efe"]);
                assert_eq!(status, Some(1), "{what}: {said}");
                let want = "error: cannot read ./parts/one.efe: it isn't an ordinary file\n --> app.efe:1:1\n";
                assert!(said.starts_with(want), "{what}: {said}");
            }
        };
        pipe(&folder, "parts/one.efe");
        refuses("a pipe");
        for target in ["../pipe", "/dev/zero", "/dev/null"] {
            std::fs::remove_file(&one).expect("remove the old one");
            symlink(target, &one).expect("make a link");
            refuses(target);
        }
        // Linux calls this one an ordinary file without any bytes, and it goes on for hundreds of GiB.
        #[cfg(target_os = "linux")]
        {
            std::fs::remove_file(&one).expect("remove the old one");
            symlink("/proc/self/pagemap", &one).expect("make a link");
            let (status, said) = ends(&folder, &["check", "app.efe"]);
            assert_eq!(status, Some(1), "{said}");
            assert!(said.contains("it is larger than 64 MiB"), "{said}");
        }
        // A link to an ordinary file is fine.
        std::fs::remove_file(&one).expect("remove the old one");
        folder.write("real.txt", super::ONE);
        symlink("../real.txt", &one).expect("make a link");
        assert_eq!(ends(&folder, &["check", "app.efe"]).0, Some(0));
    }

    /// Whoever types the command names the first file, so it may be a pipe, also one that a shell makes.
    #[test]
    fn the_first_file_may_be_a_pipe() {
        let folder = Folder::new("first");
        let src = "fn main() { print(42); }\n";
        folder.write("app.efe", src);
        pipe(&folder, "pipe.efe");
        for (command, printed) in [("check", ""), ("run", "42\n")] {
            let said = match command {
                "check" => "/dev/stdin: ok\n",
                _ => "",
            };
            let got = ends_with(&folder, &[command, "/dev/stdin"], Some(src));
            assert_eq!(got, (Some(0), printed.to_owned(), said.to_owned()));

            let mut writer = Command::new("sh")
                .args(["-c", "exec cat app.efe > pipe.efe"])
                .current_dir(&folder.0)
                .spawn()
                .expect("write to the pipe");
            let got = ends_with(&folder, &[command, "pipe.efe"], None);
            let _ = writer.kill();
            writer.wait().expect("the end of the writer");
            let said = said.replace("/dev/stdin", "pipe.efe");
            assert_eq!(got, (Some(0), printed.to_owned(), said));
        }
    }
}
