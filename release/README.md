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

2. The workflow checks the tag, and builds and tests the four zips. Then it signs a proof of origin for each zip and for `SHA256SUMS.txt`, checks the
   proofs, makes a **draft** with these five files, and asks GitHub whether they are all there with their sizes. **The signature is public from that moment, before you
   publish the draft:** Sigstore's log keeps the workflow, the commit, the tag and the run for ever, and GitHub shows the names and checksums of the files.
3. Read the draft on GitHub's page of releases, which shows it only to people who may write to the repository.
   Look whether it has the four zips and `SHA256SUMS.txt`: after publishing, no file can be added or replaced.
   **Publish only when the whole run is green.** Then press "Publish release".
4. Merge the pull request that points the READMEs to the new files. It also brings the count of programs that `efe build` can build
   back to **one number,** since the newest version and `main` are the same then: in the four READMEs, with `counted()` in
   `crates/efe_cli/tests/docs.rs`. The other places that name 0.1.0 beside `main` go back too: "Native programs" in
   `docs/reference.md`, `primes.efe` in `docs/examples.md`, and the sentence on that test in `docs/reference.md` and `CONTRIBUTING.md`.

## If a step fails

A tag that starts with `v` can't be moved or deleted. So a failed release is either run again with the same commit, or it needs the next version number.
Running again uses the same commit and the same `release.yml`, so **it can never bring in a correction.**

On the page of the run, "Re-run failed jobs" runs what failed and everything that waits for it. It doesn't build or sign again what is done.

| What failed | "Re-run failed jobs" is enough | It needs a new version number |
|---|---|---|
| `tag, version and text` | The network. Or the commit isn't on `main` yet: bring exactly this commit there with a merge commit, without squash or rebase, and run again | The tag and the version differ, or the changelog has no text |
| `no release yet` | The network. Or a draft is there that nobody needs: delete it on GitHub's page of releases, and run again | The version is published already |
| One of the four builds, `linux-x86_64 on Ubuntu 22.04`, `checksums` | A machine, the network, or a test that fails only sometimes | A real fault in the code, the tests or `release/` |
| `proof of origin` | GitHub or Sigstore is down. A second proof for the same file does no harm | A right is missing, or something in the job is wrong |
| `draft release`, at the proofs | The proof isn't visible yet | Something in the command is wrong |
| `draft release`, later | An upload failed. The job has deleted the incomplete draft. **If its last step failed too, look at the page of releases and delete the draft by hand first** | Something in the script is wrong |

- "Re-run all jobs" builds and signs new files. Use it only if the files of the run are gone: GitHub keeps them for 7 days. It doesn't sign if the tag has a draft or a release, but it builds
  all the same. The files of the run are then new ones without a proof, and **the draft that was there is still the good one.**
- A run can be started again for 30 days. After that, only a new version number helps.
- **Never publish a draft while the run isn't green.** If the job `draft release` is just deleting its draft, it could delete the published release instead,
  and then no other release can use that tag.
- If a version number is used up, the changelog of the next one says so in one sentence, and its tag stays without a release.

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

In a pull request that changes any of this, everything runs but `no release yet`, `proof of origin` and `draft release`. A pull request
never makes a proof, a draft or a release. Whoever changes one of the jobs `check`, `unreleased`, `attest` or `draft` changes
`crates/efe_cli/tests/workflows/held-jobs.txt` too, or a test fails.
