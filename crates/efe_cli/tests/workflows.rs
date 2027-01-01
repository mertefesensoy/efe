//! The workflows of GitHub Actions run only code that is named by its content, and each job has only
//! the rights that are written down here.
//!
//! - **Every `uses:` names a full commit hash,** with the version behind it as a comment. A tag like
//!   `v7` can be moved to other code, and a commit hash can't. This is checked in every YAML file
//!   in `.github`.
//! - **Every workflow starts without rights** (`permissions: {}`), and every job names its own, each
//!   with a reason. A right that is more than reading the repository has to stand in [`MORE`] too.
//! - **Every checkout leaves no token behind** in the folder where the tests run.
//! - **No workflow starts on `pull_request_target` or `workflow_run`.** Both give code from a
//!   stranger's pull request a way to the rights of this repository.
//!
//! The project has no YAML reader, so the test reads lines. It knows only the way in which our files
//! are written, and everything else that could name an action or a right is an error. It can't see
//! whether a hash belongs to the version in its comment: `docs/security/workflows.md` says how to
//! check that.

use std::path::{Path, PathBuf};

/// The rights beyond `contents: read`: the workflow, the job and the right.
const MORE: [(&str, &str, &str); 4] = [
    ("release.yml", "attest", "id-token: write"),
    ("release.yml", "attest", "attestations: write"),
    ("release.yml", "draft", "contents: write"),
    ("release.yml", "draft", "attestations: read"),
];

/// The events that run with this repository's rights on something that a stranger can choose.
const RISKY: [&str; 2] = ["pull_request_target", "workflow_run"];

fn github() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github")
}

/// Every YAML file in `dir` and below.
fn yaml_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("a folder entry").path();
        if path.is_dir() {
            yaml_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "yml" || e == "yaml") {
            out.push(path);
        }
    }
    out.sort();
}

/// Whether `line` has `word` as a key of YAML, also in quotes or in `{ … }`.
fn has_key(line: &str, word: &str) -> bool {
    line.match_indices(word).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let after = line[at + word.len()..].trim_start_matches(['"', '\'']);
        !before.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_')
            && after.trim_start().starts_with(':')
    })
}

/// What is wrong with the action that a line names, or nothing if it names none.
fn action_problem(line: &str) -> Option<String> {
    let text = line.trim();
    if text.starts_with('#') || !has_key(text, "uses") {
        return None;
    }
    let wrong = |why: &str| Some(format!("{why}: `{text}`"));
    let Some(value) = text
        .strip_prefix("- ")
        .unwrap_or(text)
        .strip_prefix("uses: ")
    else {
        return wrong("write it as `uses: owner/name@<commit> # v1.2.3`");
    };
    let Some((action, version)) = value.split_once(" # ") else {
        return wrong("the version is missing, as in `# v1.2.3`");
    };
    let Some((name, commit)) = action.split_once('@') else {
        return wrong("no commit is named");
    };
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    if name.split('/').count() < 2 || !name.split('/').all(plain) {
        return wrong("this isn't `owner/name`");
    }
    let digit = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    if commit.len() != 40 || !commit.chars().all(digit) {
        return wrong("this isn't a full commit hash, which has 40 digits");
    }
    let numbers: Vec<&str> = version.strip_prefix('v').unwrap_or("").split('.').collect();
    let number = |n: &&str| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit());
    if numbers.len() != 3 || !numbers.iter().all(number) {
        return wrong("this isn't a whole version, as in `# v1.2.3`");
    }
    None
}

/// How many spaces a line starts with, or `None` for an empty line or a comment.
fn indent(line: &str) -> Option<usize> {
    let text = line.trim_start_matches(' ');
    (!text.is_empty() && !text.starts_with('#')).then(|| line.len() - text.len())
}

/// Everything that is wrong with one workflow.
fn workflow_problems(file: &str, text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let mut out: Vec<String> = lines.iter().filter_map(|l| action_problem(l)).collect();
    for line in &lines {
        if line.contains('\t') {
            out.push(format!("a tab: `{line}`"));
        }
        if let Some(event) = RISKY.iter().find(|e| {
            indent(line).is_some()
                && line
                    .split(|c: char| c != '_' && !c.is_alphanumeric())
                    .any(|w| w == **e)
        }) {
            out.push(format!("it starts on `{event}`"));
        }
    }

    let top: Vec<&&str> = lines
        .iter()
        .filter(|l| indent(l) == Some(0) && has_key(l, "permissions"))
        .collect();
    if top != [&"permissions: {}"] {
        out.push("the file has to start without rights: `permissions: {}`".to_owned());
    }

    let start = lines.iter().position(|l| *l == "jobs:");
    let body = start.map_or(&[][..], |at| &lines[at + 1..]);
    let end = body.iter().position(|l| indent(l) == Some(0));
    let body = &body[..end.unwrap_or(body.len())];
    let jobs: Vec<usize> = (0..body.len())
        .filter(|&i| indent(body[i]) == Some(2))
        .collect();
    if jobs.is_empty() {
        out.push("no job was found".to_owned());
    }
    for (n, &at) in jobs.iter().enumerate() {
        let job = body[at].trim().trim_end_matches(':');
        let until = jobs.get(n + 1).copied().unwrap_or(body.len());
        job_problems(file, job, &body[at + 1..until], &mut out);
    }
    out
}

/// Everything that is wrong with the rights and the checkouts of one job.
fn job_problems(file: &str, job: &str, lines: &[&str], out: &mut Vec<String>) {
    let rights: Vec<usize> = (0..lines.len())
        .filter(|&i| indent(lines[i]).is_some() && has_key(lines[i], "permissions"))
        .collect();
    let mut named = Vec::new();
    if let [at] = rights[..] {
        if lines[at] != "    permissions:" {
            out.push(format!(
                "{job}: write `permissions:` and a line for each right"
            ));
        }
        for line in &lines[at + 1..] {
            match indent(line) {
                None => {}
                Some(6) => match line.trim().split_once(" # ") {
                    Some((right, why)) if !why.trim().is_empty() => named.push(right.trim()),
                    _ => out.push(format!(
                        "{job}: this right has no reason: `{}`",
                        line.trim()
                    )),
                },
                Some(_) => break,
            }
        }
    }
    if named.is_empty() {
        out.push(format!("{job}: the job has to name its rights, once"));
    }
    for right in &named {
        if *right != "contents: read" && !MORE.contains(&(file, job, *right)) {
            out.push(format!("{job}: `{right}` is more than the test allows"));
        }
    }

    let checkouts = lines
        .iter()
        .filter(|l| l.contains("uses: actions/checkout@"))
        .count();
    let without = lines
        .iter()
        .filter(|l| l.trim() == "persist-credentials: false")
        .count();
    if checkouts != without {
        out.push(format!(
            "{job}: each checkout needs `persist-credentials: false`"
        ));
    }
}

#[test]
fn every_action_is_named_by_its_commit() {
    let mut files = Vec::new();
    yaml_files(&github(), &mut files);
    let mut found = 0;
    let mut wrong = Vec::new();
    for path in &files {
        let text = std::fs::read_to_string(path).expect("a YAML file");
        for (i, line) in text.lines().enumerate() {
            found += usize::from(line.contains("uses: "));
            if let Some(why) = action_problem(line) {
                wrong.push(format!("{}:{}: {why}", path.display(), i + 1));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(found >= 10, "only {found} actions were found");
}

#[test]
fn every_job_has_only_the_rights_it_names() {
    let mut files = Vec::new();
    yaml_files(&github().join("workflows"), &mut files);
    assert!(!files.is_empty());
    let mut wrong = Vec::new();
    for path in &files {
        let name = path.file_name().and_then(|n| n.to_str()).expect("a name");
        let text = std::fs::read_to_string(path).expect("a workflow");
        let problems = workflow_problems(name, &text);
        wrong.extend(problems.iter().map(|p| format!("{name}: {p}")));
        // A right that nothing uses any more has to go from the list too.
        for (_, job, right) in MORE.iter().filter(|m| m.0 == name) {
            if !text.contains(&format!("      {right} # ")) {
                wrong.push(format!("{name}: {job} doesn't have `{right}` any more"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

const COMMIT: &str = "3d3c42e5aac5ba805825da76410c181273ba90b1";

#[test]
fn only_a_whole_commit_with_its_version_passes() {
    for good in [
        format!("      - uses: actions/checkout@{COMMIT} # v7.0.1"),
        format!("        uses: owner/name/folder@{COMMIT} # v10.20.30"),
        "# uses: actions/checkout@v7".to_owned(),
        "      - run: echo the action uses nothing".to_owned(),
    ] {
        assert_eq!(action_problem(&good), None, "{good}");
    }
    for bad in [
        "- uses: actions/checkout@v7".to_owned(),
        "- uses: actions/checkout@v7 # v7.0.1".to_owned(),
        "- uses: actions/checkout@main # v7.0.1".to_owned(),
        "- uses: actions/checkout # v7.0.1".to_owned(),
        format!("- uses: actions/checkout@{COMMIT}"),
        format!("- uses: actions/checkout@{COMMIT} # v7"),
        format!("- uses: actions/checkout@{COMMIT} # newest"),
        format!("- uses: actions/checkout@{} # v7.0.1", &COMMIT[..39]),
        format!("- uses: actions/checkout@{}g # v7.0.1", &COMMIT[..39]),
        format!(
            "- uses: actions/checkout@{} # v7.0.1",
            COMMIT.to_uppercase()
        ),
        format!("- uses: checkout@{COMMIT} # v7.0.1"),
        format!("- uses: \"actions/checkout@{COMMIT}\" # v7.0.1"),
        format!("- \"uses\": actions/checkout@{COMMIT} # v7.0.1"),
        format!("- {{ uses: actions/checkout@{COMMIT} }} # v7.0.1"),
        "- { name: x, 'uses' : actions/checkout@v7 }".to_owned(),
        "- uses: docker://alpine:3 # v3.0.0".to_owned(),
        "- uses: ./.github/actions/own # v1.0.0".to_owned(),
        "- uses:".to_owned(),
        "- uses : actions/checkout@v7".to_owned(),
    ] {
        assert!(action_problem(&bad).is_some(), "{bad}");
    }
}

/// A workflow that is right, and then the same one with one thing wrong in it.
#[test]
fn each_missing_or_larger_right_is_found() {
    let good = format!(
        "name: x\non:\n  push:\n\npermissions: {{}}\n\njobs:\n  one:\n    runs-on: ubuntu-latest\n    \
         permissions:\n      contents: read # to check out the repository\n    steps:\n      \
         - uses: actions/checkout@{COMMIT} # v7.0.1\n        with:\n          \
         persist-credentials: false\n"
    );
    assert_eq!(workflow_problems("x.yml", &good), Vec::<String>::new());
    // Git may give Windows other line ends.
    let windows = good.replace('\n', "\r\n");
    assert_eq!(workflow_problems("x.yml", &windows), Vec::<String>::new());

    let job = "    permissions:\n      contents: read # to check out the repository\n";
    for (from, to) in [
        ("permissions: {}\n", ""),
        ("permissions: {}", "permissions: write-all"),
        ("permissions: {}", "permissions:\n  contents: read"),
        (job, ""),
        (job, "    permissions: write-all\n"),
        (job, "    permissions: {}\n"),
        ("contents: read #", "contents: write #"),
        (" # to check out the repository", ""),
        (
            "repository\n",
            "repository\n      id-token: write # to sign\n",
        ),
        ("persist-credentials: false", "fetch-depth: 0"),
        ("  push:", "  pull_request_target:"),
        ("on:\n  push:", "on: [push, workflow_run]"),
        ("jobs:", "jobs: # all"),
        ("    steps:", "    steps:\n\t"),
        ("\n    steps:", "\n  two:\n    steps:"),
    ] {
        assert!(good.contains(from), "{from:?}");
        let bad = good.replacen(from, to, 1);
        assert!(!workflow_problems("x.yml", &bad).is_empty(), "{bad}");
    }
}
