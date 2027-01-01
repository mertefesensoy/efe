# Threat model, pinned actions and proof of origin

- **Date:** 2027-01-01
- **Status:** implemented, and corrected after an independent check. The signing itself has never run
- **Scope:** `.github/workflows/`, `docs/security/`, one test of `crates/efe_cli`

## 1. Problem / Motivation

Nobody had written down who could attack Efe and what protects against it. Three gaps were known from the roadmap (item 7):

- Every workflow named its actions by a tag, and a tag can be moved to other code.
- Each job could read the repository by default, also one that needed something else.
- Nothing proved which workflow and commit had made a file of a release.

## 2. What Changed

| File | Change |
|------|--------|
| `docs/security/threat-model.md` | New: who could attack what, what protects today, what doesn't, and how each line was checked |
| `docs/security/workflows.md` | New: the rules for the workflows, each right with its reason, and how to raise a pinned action |
| `docs/security/check-a-download.md` | New: how a user checks a file of a release |
| `.github/workflows/ci.yml`, `quick.yml`, `llvm-mc.yml` | Each action is named by its commit, each job by its rights. No checkout leaves a token behind |
| `.github/workflows/release.yml` | The same. The new job `attest` signs the origin of each file. `draft` checks each proof first, and afterwards that the draft is complete. The new job `unreleased` stops a second run for a version that is out. The long tests of the backend run for all files `backend_run*` and `backend_text*` |
| `crates/efe_cli/tests/workflows.rs` | New: fails for everything in a workflow that isn't on its lists |
| `crates/efe_cli/tests/workflows/held-jobs.txt` | New: every job of `release.yml`, word for word |

## 3. Implementation Approach

**Pins.** Each `uses:` is `owner/name@<40 digits> # vX.Y.Z`. The hashes came from GitHub's interface, from the tag of a release in the official
repository. GitHub shows all four commits as verified. They are the same commits that the tags `v7` and `v8` named on that day, so no
action changed.

**Rights.** Each file starts with `permissions: {}`. So a new job without rights of its own gets none, and fails at once instead of having too
many.

**The test knows only what is allowed.** The project has no YAML reader and gets none for this. So the test has a small one of its own, for plain ASCII and the
few forms that our files use. It doesn't search for bad forms: each key, action, event, machine, variable and expression has to be on a list, and a line that it
can't read is an error. Its first version looked only at the lines with `uses` and `permissions`. An independent check got past it in several ways, such as a lone carriage
return in a comment, which ends a line in YAML and not in Rust.

**Every job of `release.yml` is held word for word.** No list can say whether a command in `run:` is harmless. So the test compares all seven jobs with a text beside it, and another
job in that file is an error: `together` signs nothing, but it collects the files that are signed. Comments of YAML are left out. Comments in a command count, because one behind a
`\` cuts the command off. The commits of the actions aren't in that text, because the list of actions has them for all workflows. What starts a release and the block
`concurrency` are compared too. The scripts in `release/` aren't. In the other workflows the test can't see what a command does. Their jobs can only read.

**No incomplete draft, as far as the workflow can help it.** `gh release create --draft` leaves the draft behind when an upload fails (read: its source at v2.108.0), and a published release can't be completed
later. So `draft` compares the names and sizes at GitHub with its files, and deletes the draft if they differ. It deletes only a draft of this tag that GitHub's own
account for workflows made, and only if this run had begun to make one. In both steps a call that fails, also after a part of the answer, means "not yet". The first
look, before the draft is made, stops at any error. GitHub also gives a SHA-256 of each file (`digest`, seen for 0.1.0). Comparing that would be stronger than sizes.
Nobody has seen yet whether a draft has it. Before that, it has made sure that there was none. If the deletion fails too, the run
says that somebody has to delete the draft by hand.

**A version that is out isn't signed again.** "Re-run all jobs" builds new bytes. Without `unreleased` they would be signed before `draft` sees that the version is out. It is a job of its
own because only a job that may write sees drafts, and `check` runs scripts of the repository.

**Proof of origin.** `actions/attest` takes the SHA-256 of each file in `release-files/` and signs a statement: this workflow, this commit, this
tag. For that it gets a certificate that lasts some minutes, so there is no key to keep or to lose. The statement goes to the repository at GitHub. Sigstore's public log gets its
hash and the certificate, which names the workflow, the commit, the tag and the run (read: a real entry, of jq 1.8.2, and the built code of the action, which asks for that kind of entry).

- **`attest` is a job of its own,** because every step of a job can use its rights. It checks out nothing and runs nothing of ours.
- **`draft` checks the proofs with the command from the documents,** on the files that it is about to upload. So what users are told to run has worked
  for each file, or there is no draft. It also wants the commit of its own run.

## 4. Mathematical / Statistical Details

None. The change is purely structural.

## 5. Design Decisions

- **`actions/attest` and not `actions/attest-build-provenance`.** The second is only a wrapper around the first since version 4, and its page sends new users there.
- **No signing in the jobs that build.** It would be closer to the place where a file is made. But these jobs run all tests, and everything that runs there
  could then sign any file. The way from a build to `attest` is an artifact of the same run.
- **The command for users is long.** With `--repo` alone, a file signed by any workflow on any branch would pass.
- **The signing wasn't tried out.** For a public repository each signature stays in a public log for ever. One for a file that is no release would only
  confuse.
- **No Dependabot.** It would open pull requests by itself. Whether it may is the owner's choice.
- **The commits of the actions are on a list in the test.** It is a second place to change, and it can't show whether a hash is right. But a job that is held word for word would be worth
  little if its action could become another one without a word. A commit of a fork can be reached under the name of the original.

## 6. Verification

All on GitHub's machines. Nothing was built on a laptop.

- **The test and its faults.** `cargo test -p efe_cli --test workflows` passes. It makes 93 changes in a sample and in the real workflows, one at a time, and wants the
  right error for each. 41 faults were planted in the real files, and each was found with its own error
  ([run](https://github.com/mertefesensoy/efe/actions/runs/53153933068)):
  - 15 that the first version found already, such as a tag, a job without rights, and `pull_request_target`.
  - 7 that the first version missed: `attest` without its `if:`, `draft` with a script of the repository, without the check of the proofs and without `--draft`, a download that `attest`
    runs, no check that the commit is on `main`, and a right behind a carriage return.
  - 8 new ones: an action behind the character U+0085, the branch name of a pull request in a command, a whole workflow of somebody else as a job, a machine of somebody else,
    `BASH_ENV`, a comment that cuts off the flags of `gh`, a space behind a `\`, and `continue-on-error`.
  - 11 that a second look found: another commit for an action in `attest`, `draft` and `check`, a download in `together`, a new job with one more zip, `zip` and `ubuntu-22-04` without a test,
    `EFE_BLESS` for all of `ci.yml` and of `release.yml`, a pull request that cancels the run of a tag, and the name of a tag in the matrix.
- **The steps of `unreleased` and `draft`** ran in the same run, taken out of `release.yml`, with a script in the place of `gh` that plays GitHub. In 22 runs of `draft` and 6 of `unreleased` all
  ended as they should: a good draft and one that shows late stay. An upload that fails, a missing file, a wrong size, a file that isn't uploaded and a sixth file end without a draft.
  An older draft or release isn't touched. If the deletion fails or GitHub shows no draft, the log says what to do by hand. A call that fails once,
  also in the middle of its answer, doesn't end the two waiting steps. If every call fails, the draft stays and the log says that GitHub didn't answer. GitHub itself kept the output
  of a step that failed afterwards, which the deletion needs ([run](https://github.com/mertefesensoy/efe/actions/runs/53150684397)).
- **A rehearsal of the release** on a branch of its own, without a right to write
  ([run](https://github.com/mertefesensoy/efe/actions/runs/53139976195)). It built the four zips, used each on its system, and made the checksums. It left
  the long tests out, and had other jobs in the place of `attest` and `draft`:
  - The five files arrive as `attest` and `draft` expect them, and `SHA256SUMS.txt` fits.
  - GitHub fetched `actions/attest` by its hash. Its step was switched off and never ran.
  - The command of `draft` refused all five files, since they have no proof. `gh attestation verify` also refused the five published files of 0.1.0.
  - The last step of this run failed: it took a file of another project as an example, and that file has no proof. The next run took one that has.
- **A real proof** ([run](https://github.com/mertefesensoy/efe/actions/runs/53140546643)). A file of `cli/cli` passed the command with all its flags. It was refused
  with another repository, another workflow, another tag, and with one byte more. Without an account at GitHub `gh` doesn't ask for the proof. With a proof
  that was downloaded before, it needs none.
- **The headers** of a built `primes.exe` and of the four `efe` were read in the first rehearsal. `primes.exe` has `0x8160`, no section that can be both
  written and run, and imports only `kernel32.dll`.
- **Two habits of `efe`** were tried there too: a build replaces an older `.exe`, and an import follows a link.
- **More ways in** were tried by an independent check, each once, on Linux, on 2027-01-01. They are the lines of the threat model that say "Run on Linux": an ESC in a line and in the name of a file,
  U+202E and U+200B, an error that shows a line of the file behind a link, an import that is a pipe or leads to `/dev/zero`, what `--keep` and `efe ir … -o` overwrite, and lines
  of the source in a built `.exe`. The same check gave a signed file of jq 1.8.2 another name, and it passed.

**Not checked:**

- `attest` has never signed anything, and `draft` has never found a proof of ours, asked GitHub for a real draft or deleted one. All of that runs for the first time with a tag. If it
  goes wrong, nothing is published, but an incomplete draft can be left: the log of the run says so.
- How GitHub reads the forms of YAML that the test refuses.
- Whether GitHub shows a new proof at once to the job after it. If not, `draft` fails, and "Re-run failed jobs" is enough.
- The commands for users on macOS, and `gh release verify-asset`. The long command ran on Linux, and later on Windows in Git Bash and PowerShell.
- How the owner's account is protected.

## 7. Related Docs

- [The threat model](../security/threat-model.md), [the workflows](../security/workflows.md), [checking a download](../security/check-a-download.md)
- [The release workflow](2026-12-26-release-workflow.md)
- [Roadmap](../roadmap.md), items 7 and 8
