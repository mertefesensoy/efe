# Threat model, pinned actions and proof of origin

- **Date:** 2027-01-01
- **Status:** implemented. The signing itself runs for the first time with the next release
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
| `.github/workflows/release.yml` | The same, with two changes at the end: the new job `attest` signs the origin of each file, and `draft` checks each proof first |
| `crates/efe_cli/tests/workflows.rs` | New: fails if a tag, a right that isn't on its list, or a token in the folder comes back |

## 3. Implementation Approach

**Pins.** Each `uses:` is `owner/name@<40 digits> # vX.Y.Z`. The hashes came from GitHub's interface, from the tag of a release in the official
repository. GitHub shows all four commits as verified. They are the same commits that the tags `v7` and `v8` named on that day, so no
action changed.

**Rights.** Each file starts with `permissions: {}`. So a new job without rights of its own gets none, and fails at once instead of having too
many.

**The test reads lines.** The project has no YAML reader and gets none for this. So the test turns the question round: it doesn't search for
bad forms, but accepts exactly one good form. Every other line with the key `uses`, also in quotes, in `{ … }` or without a value, is an error.

**Proof of origin.** `actions/attest` takes the SHA-256 of each file in `release-files/` and signs a statement: this workflow, this commit, this
tag. For that it gets a certificate that lasts some minutes, so there is no key to keep or to lose. The statement goes to the repository and into
Sigstore's public log.

- **`attest` is a job of its own,** because every step of a job can use its rights. It checks out nothing and runs nothing of ours.
- **`draft` checks the proofs with the command from the documents,** on the files that it is about to upload. So what users are told to run has worked
  for each file, or there is no draft.

## 4. Mathematical / Statistical Details

None. The change is purely structural.

## 5. Design Decisions

- **`actions/attest` and not `actions/attest-build-provenance`.** The second is only a wrapper around the first since version 4, and its page sends new users there.
- **No signing in the jobs that build.** It would be closer to the place where a file is made. But these jobs run all tests, and everything that runs there
  could then sign any file. The way from a build to `attest` is an artifact of the same run.
- **The command for users is long.** With `--repo` alone, a file signed by any workflow on any branch would pass.
- **The signing wasn't tried out.** For a public repository each proof stays in a public log for ever. A proof of a file that is no release would only
  confuse.
- **No Dependabot.** It would open pull requests by itself. Whether it may is the owner's choice.
- **A comment with the version and no list of hashes in the test.** A list would be a second place to change, and it wouldn't show either whether a hash is right.

## 6. Verification

All on GitHub's machines. Nothing was built on a laptop.

- **The test and its faults.** `cargo test -p efe_cli --test workflows` passes. 15 faults were planted in the real files, one at a time, and each
  was found: a tag, a branch, a short hash, no version, a new file and an action of our own with a tag, a quoted key, a job without rights, `contents: write`
  for a build, `id-token: write` in another job, `write-all`, no top line, a token that stays, `pull_request_target`, and a right on the list
  that no job has any more ([run](https://github.com/mertefesensoy/efe/actions/runs/53140026833)).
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

**Not checked:**

- `attest` has never signed anything, and `draft` has never found a proof of ours. Both run for the first time with the next tag. If one fails, there is no
  draft, and nothing is published.
- Whether GitHub shows a new proof at once to the job after it. If not, `draft` fails, and "Re-run failed jobs" is enough.
- The command for users on Windows and macOS. It was run on Linux only.
- How the owner's account is protected.

## 7. Related Docs

- [The threat model](../security/threat-model.md), [the workflows](../security/workflows.md), [checking a download](../security/check-a-download.md)
- [The release workflow](2026-12-26-release-workflow.md)
- [Roadmap](../roadmap.md), items 7 and 8
