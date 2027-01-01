# The workflows and their rights

GitHub's machines test Efe and build its releases. This page says what they may do and why, and how to change it.

## The rules

- **Every action is named by a full commit hash,** with its release as a comment. A tag like `v7` can be moved to other code later, and
  a commit hash can't.
- **Every workflow starts without rights:** `permissions: {}`. Each job names its own, each with a reason.
- **No checkout leaves its token behind** (`persist-credentials: false`), so the tests don't find one in the folder.
- **A workflow starts only on `push` and `pull_request`.** Others, such as `pull_request_target`, can give code from a stranger's pull request the rights of this
  repository. Only `fuzz.yml` starts otherwise: each night by the clock, and by hand, which needs the right to write to the repository.
- **Only `fuzz.yml` uses GitHub's cache,** and no other workflow may name `fuzz`. What one run puts into the cache, a later one reads, so a release never takes anything from
  there. [Fuzzing the parser](fuzzing.md) says more.
- **Everything else is on a list too:** the actions and what they are told, the events that start a workflow, the machines, the keys, the variables, and
  what may stand in `${{ … }}`. In a `run:` only `matrix.…` may, because GitHub puts the value into the script before the shell reads it.
- **Every job of `release.yml` is held word for word,** and that file may have no other job. The commits of the actions are compared with the list of actions, for all
  workflows. The scripts in `release/` that these jobs start aren't compared.
- **A release starts only with a tag that begins with `v`.** In a pull request the same workflow runs without `unreleased`, `attest` and `draft`.

`crates/efe_cli/tests/workflows.rs` checks all of this, in every run of the tests. It reads a small part of YAML, and only plain ASCII. What it doesn't know is an
error, so a new key or event needs a line there, and a change in a held job needs the same change in `tests/workflows/held-jobs.txt`.

**What the test can't see:**

- **What a command in a `run:` does.** One that downloads something and starts it, as `curl … | bash` or `docker run` do, passes in every workflow but
  `release.yml`. The jobs of the others can only read, and that limits the harm. Only reading the change helps.
- **A stranger's text that reaches a command without `${{ … }}`.** Variables such as `$GITHUB_HEAD_REF` and the file `$GITHUB_EVENT_PATH` hold text that the author of a pull request
  chose. A command must never run it as code.
- What a script of the repository or an action does, and whether a hash belongs to its version.
- A wrong change that is made in the test and its lists as well.

## Who may do what

| Workflow | Job | Right | Why |
|---|---|---|---|
| all | all but the three below | `contents: read` | To check out the repository |
| `release.yml` | `unreleased` | `contents: write` | To see whether a draft exists: GitHub shows drafts only to those who may write. It changes nothing |
| `release.yml` | `attest` | `id-token: write` | To sign as this workflow. The certificate for it lasts some minutes |
| | | `attestations: write` | To keep the signed proof at the repository |
| `release.yml` | `draft` | `contents: write` | To make the draft, and to see the drafts that exist |
| | | `attestations: read` | To check the proof of each file before it goes into the draft |

- **The three run only for the tag of a version,** never for a pull request or a branch.
- **They run nothing from the repository:** no checkout, no test and no script of ours. The jobs that build and test have no right that is
  worth stealing.
- **`actions/attest` asks for a third right in its documentation,** `artifact-metadata: write`. Its source uses that only for images in
  a registry (`src/attest.ts` at `1e69f48`), so the job doesn't have it.
- **Uploading and downloading files inside one run** needs no right, and neither does the cache.

## The actions

All are GitHub's own. Each hash was read from the tag of its release with GitHub's interface on 2027-01-01, and GitHub shows the
commit's signature as verified.

| Action | Release | Commit |
|---|---|---|
| `actions/checkout` | v7.0.1 | `3d3c42e5aac5ba805825da76410c181273ba90b1` |
| `actions/upload-artifact` | v7.0.2 | `cf430e030ddbb5b0abf93d22962f4752f3646cd9` |
| `actions/download-artifact` | v8.0.2 | `9000827ccba6bdab643e8b6fd33ac0654aef8333` |
| `actions/attest` | v4.2.2 | `1e69f48acb82d1966a394da916b4c1698aa569d6` |
| `actions/cache/restore`, `actions/cache/save`, only in `fuzz.yml` | v6.1.0 | `55cc8345863c7cc4c66a329aec7e433d2d1c52a9` |

## Raise an action to a newer release

A pinned action gets no fixes by itself, so somebody has to look at the releases now and then.

1. Read the notes of the release on the action's page, and ask for the commit of its tag:

   ```sh
   gh api repos/actions/checkout/commits/v7.0.1 --jq '.sha, .commit.verification.verified'
   ```

2. Look for the same hash behind the tag on GitHub's page of that repository. A hash from a **fork** opens under the address
   of the original too, so a hash that somebody sends you proves nothing.
3. Change the hash and the comment in every workflow, in the list `ACTIONS` of `crates/efe_cli/tests/workflows.rs`, and in the table above. All workflows use the same
   version of an action. The test compares them with its list, and can't see whether the hash belongs to the version.

## What isn't pinned

- **The machines:** `ubuntu-latest` and the others get updates from GitHub.
- **Rust** is pinned to a version, and not to a hash. `rustup` downloads it from Rust's own server.
- **`cargo-fuzz`** in `fuzz.yml` is pinned to a version, and not to a hash. It never reaches a release either.
- **LLVM** in `llvm-mc.yml` comes from Ubuntu's packages. It only compares bytes there, and never reaches a release.
- **The containers** in `release/` are pinned by their digests.
