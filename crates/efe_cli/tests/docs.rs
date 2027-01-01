//! The programs of the README, the guide and the examples page do what the
//! pages say.
//!
//! - **An `efe` block with `fn main()`** is a complete program. It is checked
//!   and run, and the `text` block after it is its whole output.
//! - **An `efe` block without one** is a module that the page's later programs
//!   import. It starts with its name, as in `// tools/numbers.efe`.
//! - **An example that needs no data** is run too, and its section of
//!   `docs/examples.md` shows its output. The others are only checked.
//! - **Each translation of the README** has the same sections, the same blocks
//!   and the same examples as `README.md`. Its sentences aren't compared.
//! - **The number of programs that `efe build` can build** is right in every
//!   README. That test is slow in debug, so CI runs it in release.
//!
//! A computed float may differ in its last digits, because `exp`, `**` and a
//! few others come from the system's C library. Everything else is exact.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Two printed floats are the same if they differ by at most this share of
/// the larger one, plus [`ABSOLUTE`]. That is about the last three digits that
/// an `f32` prints.
const RELATIVE: f64 = 1e-4;
/// The part of the tolerance that doesn't shrink with the numbers: the loss of
/// a trained model is a difference that is close to zero.
const ABSOLUTE: f64 = 1e-6;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .replace("\r\n", "\n")
}

/// The files with extension `ext` in `dir`, by name.
fn names(dir: &str, ext: &str) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(root().join(dir))
        .expect("read a folder")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == ext))
        .map(|p| {
            let name = p.file_name().expect("a name");
            name.to_str().expect("a UTF-8 name").to_owned()
        })
        .collect();
    out.sort();
    out
}

/// One fenced block of a page: its language, its text, and the line it starts on.
struct Block {
    lang: String,
    body: String,
    line: usize,
}

fn blocks(page: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut open: Option<Block> = None;
    for (i, line) in page.lines().enumerate() {
        match (&mut open, line.strip_prefix("```")) {
            (None, Some(lang)) => {
                open = Some(Block {
                    lang: lang.trim().to_owned(),
                    body: String::new(),
                    line: i + 1,
                });
            }
            (None, None) => assert!(
                !line.trim_start().starts_with("```"),
                "line {}: this test doesn't see an indented block",
                i + 1
            ),
            (Some(_), Some(_)) => out.extend(open.take()),
            (Some(block), None) => {
                block.body.push_str(line);
                block.body.push('\n');
            }
        }
    }
    assert!(open.is_none(), "a block isn't closed");
    out
}

/// The name in a first line such as `// tools/numbers.efe`.
fn named(src: &str) -> Option<&str> {
    let name = src.lines().next()?.strip_prefix("// ")?;
    (name.ends_with(".efe") && !name.contains(' ')).then_some(name)
}

/// The file that an error message points to.
fn pointed(output: &str) -> Option<&str> {
    let at = output.lines().find_map(|l| l.trim().strip_prefix("--> "))?;
    at.split(':').next()
}

/// A folder of its own for one program, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("efe_docs_{}_{tag}", std::process::id()));
        std::fs::create_dir_all(&path).expect("make a folder");
        Self(path)
    }

    fn write(&self, name: &str, src: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("make a folder");
        std::fs::write(path, src).expect("write a program");
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs `efe <command> <file>` in `dir`: its status, and its standard output
/// followed by its standard error.
fn efe(dir: &Path, command: &str, file: &str) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_efe"))
        .args([command, file])
        .current_dir(dir)
        .output()
        .expect("run the efe binary");
    let mut all = String::from_utf8(out.stdout).expect("UTF-8 output");
    all.push_str(std::str::from_utf8(&out.stderr).expect("UTF-8 errors"));
    (out.status.code(), all.replace("\r\n", "\n"))
}

/// A line's numbers and the text between them, in order.
fn pieces(line: &str) -> Vec<&str> {
    let bytes = line.as_bytes();
    let digit = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
    let mut out = Vec::new();
    let (mut start, mut i) = (0, 0);
    while i < bytes.len() {
        if !digit(i) {
            i += 1;
            continue;
        }
        let first = i;
        while digit(i) {
            i += 1;
        }
        // `0..3` is a range, not a float.
        if bytes.get(i) == Some(&b'.') && digit(i + 1) {
            i += 1;
            while digit(i) {
                i += 1;
            }
        }
        if bytes.get(i) == Some(&b'e') {
            let sign = usize::from(bytes.get(i + 1) == Some(&b'-'));
            if digit(i + 1 + sign) {
                i += 1 + sign;
                while digit(i) {
                    i += 1;
                }
            }
        }
        out.push(&line[start..first]);
        out.push(&line[first..i]);
        start = i;
    }
    out.push(&line[start..]);
    out
}

/// Whether two outputs agree, up to the last digits of their floats.
fn agree(want: &str, got: &str) -> bool {
    let float = |s: &str| {
        let number = s.starts_with(|c: char| c.is_ascii_digit()) && s.contains(['.', 'e']);
        number.then(|| s.parse::<f64>().ok()).flatten()
    };
    let same = |a: &str, b: &str| {
        a == b
            || match (float(a), float(b)) {
                (Some(x), Some(y)) => (x - y).abs() <= RELATIVE * x.max(y) + ABSOLUTE,
                _ => false,
            }
    };
    want.lines().count() == got.lines().count()
        && want.lines().zip(got.lines()).all(|(w, g)| {
            let (w, g) = (pieces(w), pieces(g));
            w.len() == g.len() && w.iter().zip(&g).all(|(a, b)| same(a, b))
        })
}

/// Checks and runs `file` in `dir` against the output that a page shows.
/// `Err` says what differs.
fn try_program(dir: &Path, file: &str, want: &str) -> Result<(), String> {
    let refused = want.starts_with("error: ");
    let stopped = want.lines().any(|l| l.starts_with("runtime error: "));
    let (status, got) = efe(dir, "check", file);
    if status != Some(i32::from(refused)) {
        return Err(format!("`efe check` ended with {status:?}:\n{got}"));
    }
    let (status, got) = efe(dir, "run", file);
    let expected = if refused {
        1
    } else if stopped {
        3
    } else {
        0
    };
    if status != Some(expected) || !agree(want, &got) {
        return Err(format!(
            "`efe run` ended with {status:?} and printed:\n{got}\nThe page shows:\n{want}"
        ));
    }
    Ok(())
}

/// The block with the output of the program in block `i`.
fn output(blocks: &[Block], i: usize) -> Option<&Block> {
    blocks[i + 1..]
        .iter()
        .take_while(|b| b.lang != "efe")
        .find(|b| b.lang == "text")
}

/// A folder with the program in block `i` of a page and the modules before it,
/// and the program's file name.
fn set_up(test: &str, page: &str, blocks: &[Block], i: usize) -> (Folder, String) {
    let tag = page.replace(['/', '.'], "_");
    let folder = Folder::new(&format!("{test}_{tag}_{i}"));
    for block in &blocks[..i] {
        if block.lang == "efe" && !block.body.contains("fn main(") {
            if let Some(module) = named(&block.body) {
                folder.write(module, &block.body);
            }
        }
    }
    let src = &blocks[i].body;
    let name = named(src)
        .or_else(|| output(blocks, i).and_then(|o| pointed(&o.body)))
        .unwrap_or("program.efe");
    folder.write(name, src);
    (folder, name.to_owned())
}

/// Tries every complete program of one page: how many there were, and what
/// went wrong.
fn try_page(page: &str) -> (usize, Vec<String>) {
    let blocks = blocks(&text(&root().join(page)));
    let (mut count, mut wrong) = (0, Vec::new());
    for (i, block) in blocks.iter().enumerate() {
        if block.lang != "efe" {
            continue;
        }
        let place = format!("{page}:{}", block.line);
        if !block.body.contains("fn main(") {
            if named(&block.body).is_none() {
                wrong.push(format!("{place}: neither a program nor a named module"));
            }
            continue;
        }
        count += 1;
        let Some(shown) = output(&blocks, i) else {
            wrong.push(format!("{place}: no output follows this program"));
            continue;
        };
        let (folder, name) = set_up("run", page, &blocks, i);
        if let Err(e) = try_program(&folder.0, &name, &shown.body) {
            wrong.push(format!("{place}: {e}"));
        }
    }
    (count, wrong)
}

/// The pages with programs: the README and the guide.
fn pages() -> Vec<String> {
    let mut pages = vec!["README.md".to_owned()];
    let guide = names("docs/guide", "md");
    pages.extend(guide.iter().map(|n| format!("docs/guide/{n}")));
    pages
}

#[test]
fn every_program_in_the_readme_and_the_guide_does_what_the_page_shows() {
    let pages = pages();
    let results: Vec<_> = std::thread::scope(|s| {
        let running: Vec<_> = pages.iter().map(|p| s.spawn(|| try_page(p))).collect();
        let done = running.into_iter().map(|r| r.join().expect("a page"));
        done.collect()
    });
    let mut total = 0;
    let mut wrong = Vec::new();
    for (page, (count, mut faults)) in pages.iter().zip(results) {
        // The start page only lists the others.
        if count == 0 && page != "docs/guide/README.md" {
            faults.push(format!("{page} has no complete program"));
        }
        total += count;
        wrong.append(&mut faults);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    assert!(total >= 35, "only {total} programs were found");
}

#[test]
fn the_guide_lists_each_of_its_pages_once() {
    let start = text(&root().join("docs/guide/README.md"));
    for name in names("docs/guide", "md") {
        let links = start.matches(&format!("]({name})")).count();
        assert_eq!(links, usize::from(name != "README.md"), "{name}");
    }
}

/// The rows of a page's table of examples: the program, and its last cell.
fn rows(page: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = page
        .lines()
        .filter_map(|l| {
            let name = l.strip_prefix("| [`")?.split('`').next()?;
            let data = l.trim_end_matches([' ', '|']).rsplit("| ").next()?;
            Some((name.to_owned(), data.to_owned()))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn every_example_is_listed_and_does_what_its_page_shows() {
    let page = text(&root().join("docs/examples.md"));
    let listed = rows(&page);
    let files = names("examples", "efe");
    let listed_names = |rows: &[(String, String)]| -> Vec<String> {
        rows.iter().map(|(name, _)| name.clone()).collect()
    };
    assert_eq!(listed_names(&listed), files, "docs/examples.md");
    let readme = rows(&text(&root().join("README.md")));
    assert_eq!(listed_names(&readme), files, "README.md");

    let mut ran = 0;
    for ((name, data), (_, in_readme)) in listed.iter().zip(&readme) {
        assert_eq!(data == "None", in_readme == "None", "{name}: its data");
        let file = format!("examples/{name}");
        let section = page
            .split("\n## ")
            .find(|s| s.lines().next() == Some(name))
            .unwrap_or_else(|| panic!("docs/examples.md has no section on {name}"));
        assert!(section.contains(&format!("efe run {file}\n")), "{name}");
        if data != "None" {
            let (status, got) = efe(&root(), "check", &file);
            assert_eq!(status, Some(0), "{name}: {got}");
            continue;
        }
        let blocks = blocks(section);
        let shown = blocks
            .iter()
            .find(|b| b.lang == "text")
            .unwrap_or_else(|| panic!("{name}: no output"));
        // A last line `…` stands for the rest of the output.
        let (want, part) = match shown.body.strip_suffix("…\n") {
            Some(start) => (start, true),
            None => (&*shown.body, false),
        };
        let (status, mut got) = efe(&root(), "run", &file);
        assert_eq!(status, Some(0), "{name}: {got}");
        if part {
            let lines = want.lines().count();
            assert!(got.lines().count() > lines, "{name} prints no more");
            got = got.lines().take(lines).collect::<Vec<_>>().join("\n");
        }
        assert!(agree(want, &got), "{name} printed:\n{got}");
        ran += 1;
    }
    assert!(ran >= 4, "only {ran} examples ran");
}

/// The translations of `README.md`.
const TRANSLATIONS: [&str; 3] = ["README.tr.md", "README.zh-CN.md", "README.zh-TW.md"];

/// The level of each heading outside the fenced blocks, in order: 2 for `##`.
fn headings(page: &str) -> Vec<usize> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in page.lines() {
        if line.starts_with("```") {
            inside = !inside;
        }
        let level = line.bytes().take_while(|b| *b == b'#').count();
        if !inside && level > 0 && line[level..].starts_with(' ') {
            out.push(level);
        }
    }
    out
}

/// Where the translation `page` doesn't follow `english`, the README.
fn differences(english: &str, page: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (want, got) = (headings(english), headings(page));
    if want != got {
        out.push(format!(
            "its headings have the levels {got:?}, and README.md's {want:?}"
        ));
    }
    let (want, got) = (blocks(english), blocks(page));
    if want.len() != got.len() {
        let (w, g) = (want.len(), got.len());
        out.push(format!("README.md has {w} blocks, it has {g}"));
    }
    for (w, g) in want.iter().zip(&got) {
        if (&w.lang, &w.body) != (&g.lang, &g.body) {
            let (w, g) = (w.line, g.line);
            out.push(format!("its block at line {g} isn't the one at line {w}"));
        }
    }
    let examples =
        |page: &str| -> Vec<String> { rows(page).into_iter().map(|(name, _)| name).collect() };
    let (want, got) = (examples(english), examples(page));
    if want != got {
        out.push(format!("its table lists {got:?}, and README.md {want:?}"));
    }
    out
}

#[test]
fn each_translation_follows_the_readme() {
    let english = text(&root().join("README.md"));
    assert!(!headings(&english).is_empty() && !blocks(&english).is_empty());
    let found = names(".", "md").into_iter();
    let found: Vec<String> = found.filter(|n| n.starts_with("README.")).collect();
    let mut expected = vec!["README.md"];
    expected.extend(TRANSLATIONS);
    assert_eq!(found, expected, "TRANSLATIONS lists every translation");

    let mut wrong = Vec::new();
    for name in TRANSLATIONS {
        let page = text(&root().join(name));
        for other in expected.iter().filter(|other| **other != name) {
            if !page.contains(&format!("<a href=\"{other}\">")) {
                wrong.push(format!("{name}: no link to {other} at its top"));
            }
        }
        wrong.extend(
            differences(&english, &page)
                .iter()
                .map(|d| format!("{name}: {d}")),
        );
    }
    for name in TRANSLATIONS {
        if !english.contains(&format!("<a href=\"{name}\">")) {
            wrong.push(format!("README.md: no link to {name} at its top"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{}\nCONTRIBUTING.md says what to do, under \"The README's translations\".",
        wrong.join("\n")
    );
}

/// How many programs 0.1.0 can build, and of how many. A released version doesn't change, so these
/// numbers stay until the next release. Then the READMEs have one number again
/// (`release/README.md`).
const RELEASED: (usize, usize) = (3, 37);

/// What each README says about the programs that `efe build` can build: first 0.1.0, which people
/// download, and then `main`.
fn counted(built: usize) -> [(&'static str, String); 4] {
    let (released, total) = RELEASED;
    [
        (
            "README.md",
            format!(
                "Version 0.1.0 can build {released} of the {total} programs in this README, the guide \
                 and the examples. The version on `main` can build {built}."
            ),
        ),
        (
            "README.tr.md",
            format!(
                "0.1.0 sürümü, bu README'de, rehberde ve örneklerde bulunan {total} programdan \
                 {released} tanesini derleyebiliyor. `main` dalındaki sürüm ise {built} tanesini \
                 derleyebiliyor."
            ),
        ),
        (
            "README.zh-CN.md",
            format!(
                "在本 README、指南和示例的 {total} 个程序中，0.1.0 版能编译 {released} 个，\
                 `main` 分支上的版本能编译 {built} 个，"
            ),
        ),
        (
            "README.zh-TW.md",
            format!(
                "在這份 README、指南和範例的 {total} 個程式中，0.1.0 版能編譯 {released} 個，\
                 `main` 分支上的版本能編譯 {built} 個，"
            ),
        ),
    ]
}

/// Tries to build the program `name` in `dir`: whether it worked, or `None` if
/// `efe check` refuses the program on purpose.
fn builds(dir: &Path, name: &str) -> Option<bool> {
    if efe(dir, "check", name).0 != Some(0) {
        return None;
    }
    let out = Command::new(env!("CARGO_BIN_EXE_efe"))
        .args(["build", name, "-o", "built.exe"])
        .current_dir(dir)
        .output()
        .expect("run the efe binary");
    let said = String::from_utf8(out.stderr).expect("UTF-8 errors");
    match out.status.code() {
        Some(0) => assert!(
            said.starts_with("built.exe: built (experimental)"),
            "{said}"
        ),
        Some(1) => assert!(
            said.starts_with("error: `efe build` can't compile this yet\n"),
            "{name}: {said}"
        ),
        other => panic!("{name}: `efe build` ended with {other:?}: {said}"),
    }
    Some(out.status.success())
}

#[test]
#[ignore = "builds every program, which is slow in debug"]
fn the_readmes_say_how_many_programs_can_be_built() {
    let mut programs = Vec::new();
    for page in pages() {
        let blocks = blocks(&text(&root().join(&page)));
        for (i, block) in blocks.iter().enumerate() {
            if block.lang == "efe" && block.body.contains("fn main(") {
                programs.push(set_up("build", &page, &blocks, i));
            }
        }
    }
    for name in names("examples", "efe") {
        let folder = Folder::new(&format!("build_example_{name}"));
        folder.write(&name, &text(&root().join("examples").join(&name)));
        programs.push((folder, name));
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<bool> = std::thread::scope(|s| {
        let work = || {
            let mut out = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((folder, name)) = programs.get(i) else {
                    return out;
                };
                out.extend(builds(&folder.0, name));
            }
        };
        let running: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        let done = running.into_iter();
        done.flat_map(|r| r.join().expect("a worker")).collect()
    });
    let (built, total) = (results.iter().filter(|b| **b).count(), results.len());
    assert_eq!(
        total, RELEASED.1,
        "the READMEs give one total for 0.1.0 and `main`: they have to say both now"
    );
    for (page, says) in counted(built) {
        // A sentence may go over the end of a line.
        let page_text = text(&root().join(page));
        let words = page_text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(words.contains(&says), "{page} should say: {says}");
    }
}

#[test]
fn only_the_last_digits_of_a_float_may_differ() {
    for (a, b) in [
        ("loss 7.326792e-6\n", "loss 7.3267915e-6\n"),
        ("[[2.0000741, -1.0001956]]\n", "[[2.0000739, -1.0001957]]\n"),
        ("0..3 is 1.5\n", "0..3 is 1.5\n"),
    ] {
        assert!(agree(a, b), "{a}{b}");
    }
    for (a, b) in [
        ("loss 7.326792e-6\n", "loss 9.326792e-6\n"),
        ("8.25\n", "8.26\n"),
        ("8.25\n", "-8.25\n"),
        ("steps 100000\n", "steps 100001\n"),
        ("8.0\n", "8\n"),
        (" --> a.efe:2:5\n", " --> a.efe:2:6\n"),
        ("one\n", "one\ntwo\n"),
        ("loss 1.5\n", "Loss 1.5\n"),
    ] {
        assert!(!agree(a, b), "{a}{b}");
    }
}

/// The start page in every zip says what `efe build` covers in the words of the command
/// itself, and names only pages that exist.
#[test]
fn the_start_page_says_what_efe_build_covers() {
    let page = text(&root().join("release/start/common.txt"));
    let folder = std::env::temp_dir().join(format!("efe-start-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("make a folder");
    std::fs::write(
        folder.join("app.efe"),
        "fn main() {\n    print(len(\"a\"));\n}\n",
    )
    .expect("write");
    let out = Command::new(env!("CARGO_BIN_EXE_efe"))
        .args(["build", "app.efe"])
        .current_dir(&folder)
        .output()
        .expect("run efe");
    let _ = std::fs::remove_dir_all(&folder);
    let said = String::from_utf8_lossy(&out.stderr);
    let (_, rest) = said.split_once("only covers ").expect("what is covered");
    let (covered, _) = rest.split_once(" so far").expect("its end");
    let covered = covered.replace('`', "");
    let words = page.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        words.contains(&format!("only covers {covered} so far.")),
        "release/start/common.txt doesn't say: {covered}"
    );
    let links: Vec<&str> = page
        .lines()
        .filter_map(|l| l.split_once("/blob/vVERSION/"))
        .map(|(_, path)| path)
        .collect();
    assert_eq!(links.len(), 2, "{links:?}");
    for path in links {
        assert!(root().join(path).is_file(), "{path}");
    }
}
