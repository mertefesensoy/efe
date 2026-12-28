# Making a release

The workflow [`release.yml`](../.github/workflows/release.yml) builds, tests and offers the files. Only the owner starts it, with
a tag, and only the owner publishes the result.

## Before the tag

1. The version in `Cargo.toml` is the new one.
2. `CHANGELOG.md` has a text for it: the section "Unreleased" gets the version as its heading. That becomes the text of the release.
3. `CHANGELOG.md` and `release/start/` say what `efe build` covers today. A test compares `release/start/common.txt` with
   the command. The changelog has to be read by a person.
4. All of that is on `main`, and its CI is green.

## The release

1. Push the tag, on the commit of `main` that is to be released:

   ```sh
   git fetch origin
   git tag -a v0.1.0 origin/main -m "Efe 0.1.0"
   git push origin v0.1.0
   ```

2. The workflow checks the tag, builds and tests the four zips, and makes a **draft** with the zips and
   `SHA256SUMS.txt`. If anything fails, there is no draft.
3. Read the draft on GitHub's page of releases, which shows it only to people who may write to the repository. Then press "Publish release".
4. Merge the pull request that points the READMEs to the new files. It also brings the count of programs that `efe build` can build
   back to **one number,** since the newest version and `main` are the same then: in the four READMEs, with `counted()` in
   `crates/efe_cli/tests/docs.rs`. The other places that name 0.1.0 beside `main` go back too: "Native programs" in
   `docs/reference.md`, `primes.efe` in `docs/examples.md`, and the sentence on that test in `docs/reference.md` and `CONTRIBUTING.md`.

If a release or a draft for the tag exists already, the workflow stops and changes nothing. To start again, delete the draft on GitHub
first, and then use "Re-run failed jobs".

## The files

| File | What it does |
|---|---|
| `start/` | The start page of each system, and the part that all have in common |
| `package.sh` | Makes the zip of one system |
| `test-zip.sh` | Unpacks a zip outside the repository, in a folder with a space and a Turkish letter in its name, and uses it |
| `check-folder.sh` | Does in the unpacked folder what `START.txt` says |
| `test-linux.sh` | Does that in containers of Ubuntu 20.04, Debian 13 and Fedora 44 |
| `old-linux.sh` | Runs a command in a container of Ubuntu 20.04, where the Linux file is built and tested |
| `linux-needs.sh` | Fails if the Linux file needs a glibc above 2.31 or a new library |
| `together.sh` | Checks the four zips together and writes `SHA256SUMS.txt` |
| `version.sh`, `notes.sh` | Read the version from `Cargo.toml`, and its text from `CHANGELOG.md` |

In a pull request that changes any of this, everything runs but the last job. A pull request never makes a release or a draft.
