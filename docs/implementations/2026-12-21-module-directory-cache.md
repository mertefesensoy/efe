# Directory listings during module loading

- **Date:** 2026-12-21
- **Status:** implemented. Passed the owner's Linux review on 21 December
  2026 with no findings.
- **Scope:** `crates/efe_cli` (module discovery and its tests), the G4 record

## 1. Problem / Motivation

G4 resolves `import a.b.c` to `a/b/c.efe` under the entry file's directory
(decision 215) and requires every component to match an on-disk name
exactly, also on case-insensitive filesystems. It enforced that by
enumerating the directory for every component of every import, stopping
at the first matching name. N imports of modules from one directory
therefore scanned up to N entries each. The owner's review of G4 measured
0.44 s, 1.62 s and 5.68 s on Linux at `4ea6993` for an import chain of
1,500, 3,000 and 6,000 one-function modules in one directory, run with
`efe run`. Directory reads took 96% of that time.

This is the third of the five pre-freeze changes. Its acceptance checks:

- one directory listing per directory per load, counted in a test;
- unchanged exact-case diagnostics;
- linear loading time at 1,500, 3,000 and 6,000 modules.

Acceptance rests on the direct read-count test and on the owner's Linux
timings against that baseline (decision 231). Both passed; see the Linux
review in §6. The Windows timings in §6 were disturbed and show the shape
of the change only.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_cli/src/modules.rs` | Adds a per-load `Directories` cache of exact on-disk names with a `read_dir` counter. `find_module` resolves every component from it. `load` delegates to `load_with`, and two unit tests count reads. |
| `crates/efe_cli/tests/modules.rs` | Checks that wrong-case directory and file imports still fail after a correct import has cached the directory. |
| `docs/implementations/2026-12-20-g4-modules-and-file-io.md` | Replaces the module-loading TODO with a pointer to this record. |
| `docs/implementations/2026-12-21-module-directory-cache.md` | This record. |

## 3. Implementation Approach

The loader keeps one cache per entry graph. Each directory path it reaches
is enumerated once, and later lookups test membership in the stored names.

- **`DirectoryListing::read(path) -> io::Result<DirectoryListing>`** calls
  `std::fs::read_dir` once and stores every entry's `file_name()` as an
  `OsString`, so case and non-UTF-8 names stay exact. It returns `Err` only
  when the directory cannot be opened. If iteration fails part-way, it
  keeps the names seen so far and the error.
- **`Directories::listing(&mut self, path) -> io::Result<&DirectoryListing>`**
  returns the cached listing for `path`. On a miss it increments `reads`,
  reads the directory and caches the listing. A directory that cannot be
  opened is not cached, because that error ends the load.
- **`Directories::reads`** counts `read_dir` calls in one load. A path is
  read at most once, so after a successful load `reads == listings.len()`,
  the number of distinct directories the load reached.
- **`find_module(root, module, &mut Directories) -> Result<PathBuf, String>`**
  rejects the `std` namespace without I/O. It then walks the components
  from `root`. Each one must appear exactly, as a directory name or as
  `<last>.efe`, in the listing of the path built so far. A missing name
  reports the listing's traversal error if it has one, and otherwise the
  unchanged exact-name diagnostic. This matches the old per-lookup rule:
  a name seen before an iteration error resolves, and any other name
  reports that error.
- **`load` and `load_with`.** `load` keeps its signature and passes a fresh
  `Directories` to `load_with`, which tests call with their own cache.
  `efe check a.efe b.efe` calls `load` once per entry, so each entry gets
  its own cache. Discovery order is unchanged: imports are followed depth
  first, and an import of an already-loaded module skips the lookup.

**Cache key.** The key is the path built from `root` and the matched
components, not a canonical path. Every component must equal an on-disk
name, so one load spells each directory one way. Two different paths
that reach one directory through a link get two listings. That costs one
extra read and cannot change a result.

**Lifetime.** The cache lives for one load. A file added during a load,
after its directory was read, is not seen until the next command. The
lookup unit test covers this.

**Determinism.** The cache uses `std` `HashMap` and `HashSet` only for
membership and is never iterated, like the loader's existing `active`
and `loaded` sets. Output order does not depend on it.

## 4. Mathematical / Statistical Details

**Cost model.** Let a load resolve imports whose paths make L component
lookups in total, and let D be the number of distinct directories those
lookups reach. Let `e(d)` be the number of entries in directory `d`.

- Before: every lookup enumerated its directory until it found the name,
  so it read up to `e(dir)` entries. The total is at most Σ over lookups
  of `e(dir)`. In the Windows benchmark, one file importing N siblings from
  `group/`, each import scans the entry directory and `group`, so a load
  reads up to N·(2 + N) entries. N·(2 + N) is a ceiling: on average a
  lookup scans about half of a directory, which is still quadratic, so
  time grows as N². The owner's import chain is quadratic the same way:
  each module adds one lookup into a directory of about N entries.
- After: each distinct directory is enumerated once, so the entries read
  are Σ over the D directories of `e(d)`. For the benchmark that is
  2 + N. Each lookup is an expected O(1) hash probe, so time grows as N.

The load-level test fixture makes L = 109 lookups (100 for the 50 siblings,
then 3, 3, 2 and 1 for the nested modules) over D = 4 directories. It
asserts `reads = 4`. With the cache bypassed, as a mutation check, the
count is 109 and the test fails.

**Linearity.** For a median time T(N), the doubling ratio is
r = T(2N)/T(N). Linear growth gives r ≈ 2. Quadratic growth pushes r
towards 4. The time per module, T(N)/N, stays roughly constant for linear
growth.

**A-B-B-A pairs.** Each round runs before (A), after (B), after, before.
If the time drifts linearly with run position p, as t = base + δ·p, the A
runs at positions 0 and 3 and the B runs at 1 and 2 both add 3δ. The
paired ratio (B₁ + B₂)/(A₁ + A₂) of a round therefore cancels a linear
drift. The summary reports the median of the paired ratios and, per
binary, the median, minimum and maximum of its samples.

## 5. Design Decisions

| Alternative | Why not |
|---|---|
| Open the constructed path directly, then check its case with `canonicalize` | Case-insensitive filesystems accept a wrongly cased path, so each import still needs a case check. `canonicalize` adds system calls per import and resolves links, which changes what a module path names. |
| Memoize resolved module paths | Each sibling is a different module, so a module memo saves nothing for the case that was quadratic. Listings also serve intermediate directories. |
| A cache shared across entries or processes | Needs invalidation and lets one entry's view leak into another. One cache per load needs neither. |
| Count reads through a global or test-only hook | A field in the loader state counts exactly the calls this load makes, needs no shared mutable state and is safe in parallel tests. |
| Change `load` to return the count | `load_with` gives tests the cache while the two callers in `main.rs` stay unchanged. |
| Treat an iteration error as a failed read | Keeping the partial listing preserves the old rule for each lookup. A name seen before the error still resolves. |

**Owner decisions, 21 December 2026.** These enter `memory/MEMORY.md` as
225 onward in the docs PR (`docs/pre-freeze-plan`), which lands after
PR #32 adds decision 224. The entries below are copied word for word from
that file on the docs branch, so "this log" means `memory/MEMORY.md`.

225. **Scope of the directory-cache PR.** The PR contains the loader code,
     its tests, its implementation record and the G4 record's
     module-loading paragraph rewritten against `main`, and nothing else.
226. **Count directory reads directly.** Count `read_dir` calls in the
     loader state and assert in a test that reads equal the distinct
     directories a load reaches.
227. **Directory-cache measurement protocol.** Use a fresh release build of
     `062380d` as "before". Run A-B-B-A rounds with nothing else running
     and report medians at 1,500, 3,000 and 6,000 modules. Complete the
     record from the template with full verification.
228. **Pre-freeze documentation.** `pre-freeze.md`, the `compiler.md`
     decision 224 edits, `HANDOFF.md` and `runtime.md` land together as
     their own docs PR (`docs/pre-freeze-plan`) after #32 merges. That PR
     also adds these decisions to this log.
229. **Back up and move the directory-cache work.** Commit the uncommitted
     work locally on `codex/module-directory-cache`, without pushing, and
     move its worktree from `target/worktrees/` to a folder beside the
     repository, out of reach of `cargo clean`.
230. **Leftover edits.** Keep the main checkout's leftover G4-record and
     decision 224 edits in the labelled stash `efe-leftovers-2026-12-21`
     until #32, the directory-cache PR and the docs PR have merged. Drop
     it after checking that nothing in it is still needed.
231. **Directory-cache timing evidence.** Keep all three Windows timing
     runs in the record, labelled as disturbed: apps open, background
     activity and a 40-minute suspend. Present their growth ratios as
     shape only. Acceptance rests on the direct read-count test and the
     owner's Linux timings against 0.44, 1.62 and 5.68 s.

Decision 232, also on the docs branch, later replaced the
release-packaging plan in those `compiler.md` edits with an independent
toolchain.

## 6. Verification

**Environment.** Windows 11 Home 10.0.26300 on NTFS (case-insensitive),
20 logical processors, rustc and cargo 1.95.0. Every result below comes
from one source state: `71be42c` plus the read-counter change, whose
`git diff HEAD -- crates` has SHA-256 `8a357fec…94848`. The commit that
carries the counter has the same tree under `crates/`.

### Checks

Commands run from the worktree root in Git Bash, one at a time:

| Command | Result |
|---|---|
| `cargo fmt --all --check` | Clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | Clean |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` | Clean |
| `cargo test --workspace` | 1,026 passed. `footprint` is ignored in debug by design. |
| `cargo test --workspace --release` | 1,027 passed, including both new read-count tests and the case-mismatch CLI test |
| `cargo test --release -p efe_interp --test footprint -- --nocapture` | Passed. Cons: 64,000,000 live and 64,000,261 peak bytes. Ints: 8,388,688 live and 8,388,948 peak. |
| `EFE_MOVEFUZZ=100000 EFE_MOVEFUZZ_SEED=149622889 cargo test --release -p efe_interp --test movefuzz -- --nocapture` | 100,000 programs, all with the same output with moves on and off |
| `EFE_BOUNDARYFUZZ=200000 EFE_BOUNDARYFUZZ_SEED=2805237996 cargo test --release -p efe_interp --test boundaryfuzz -- --nocapture` | 200,000 programs. 121,355 fit and ran the same, and 78,645 failed on the boundary's line in both forms. |

**Mutation check.** Making a cached path re-read on every lookup fails
both unit tests. The load-level test then counts 109 reads against the
expected 4.

### Diagnostics

A script compared `efe check`, `efe ir` and `efe run` byte for byte
between a fresh release build of `062380d` ("before") and this change
("after"). It wrote a fixture project with these cases:

- a wrongly cased directory, a wrongly cased file after a correct import
  from the same directory, and a wrongly cased `.EFE` suffix;
- a missing file, a missing directory, and a path through a regular file;
- an import cycle, the reserved `std` namespace, and a parse error in an
  imported file.

| Command | Exit before / after | Bytes | Result |
|---|---|---|---|
| `efe check` on 10 entry files in one call | 1 / 1 | stderr 1,824 / 1,824 | Identical |
| `efe ir good.efe` | 0 / 0 | stdout 271 / 271 | Identical |
| `efe run good.efe` | 0 / 0 | stdout 2 / 2 | Identical |

### Timing

**Fixture.** One `app.efe` imports N modules `group/m0000.efe` onward. Each
module is `pub fn get() -> i64 { i }`, and `main` prints the first and
last module's `get()`. The command is `efe check app.efe` with release
builds of both binaries, timed from process start to exit.

**Protocol.** Each round runs before, after, after, before (A-B-B-A). The
paired ratio cancels a linear drift; see §4.

**All three runs were disturbed.** The owner's apps stayed open, and
background activity slowed whole blocks for both binaries. In run 3 the
machine also suspended for about 40 minutes. Windows' Kernel-Power log
confirms it. The power source changed at 12:53:33, about ten seconds
before run 3 started. The laptop entered Modern Standby at 12:55:33 and
left it at 13:35:11 (local time, UTC+3), with a brief wake at 13:07:26,
and the power source changed again at 13:35:11. The runs are kept as
evidence of the change's shape. They are not acceptance evidence
(decision 231).

**Run 3, disturbed: apps open, background activity, a 40-minute
suspend.** It has 2 warm-up passes, then 10 rounds that visit all three
sizes, starting from a rotating size. Two "before" samples at 3,000
modules span the suspend and read 715 s and 1,664 s, and every size ran
slower after the resume. The run is reported whole and split at the
suspend:

| Part of run 3 | Binary | 1,500 | 3,000 | 6,000 | µs per module | Doublings | 6,000 ÷ 1,500 |
|---|---|---:|---:|---:|---|---|---:|
| All 10 rounds (20 samples each) | before | 0.968 s | 2.618 s | 7.563 s | 645, 873, 1,261 | 2.70, 2.89 | 7.81 |
| | after | 0.521 s | 1.273 s | 2.348 s | 347, 424, 391 | 2.44, 1.84 | 4.51 |
| Rounds 0–1, before the suspension | before | 0.902 s | 2.412 s | 6.953 s | 601, 804, 1,159 | 2.67, 2.88 | 7.71 |
| | after | 0.474 s | 1.019 s | 2.019 s | 316, 340, 337 | 2.15, 1.98 | 4.26 |
| Rounds 4–9, after the resume | before | 0.989 s | 2.618 s | 7.607 s | 659, 873, 1,268 | 2.65, 2.91 | 7.69 |
| | after | 0.575 s | 1.342 s | 2.495 s | 383, 447, 416 | 2.33, 1.86 | 4.34 |

Median paired after/before ratios over all 10 rounds: 0.527 at 1,500,
0.490 at 3,000 and 0.311 at 6,000.

**Two earlier runs** ran each size as a separate block of 5 rounds, so a
disturbance could fall on one size only. That is why run 3 interleaves
sizes.

- **Run 1, disturbed: apps open, background activity** (1 warm-up).
  Before: 1.20, 2.50 and 14.97 s. After: 0.81, 1.11 and 4.29 s. Rounds
  0–3 at 6,000 ran about twice as slow for both binaries as round 4.
  Median paired ratios: 0.60, 0.42 and 0.30.
- **Run 2, disturbed: apps open, background activity** (2 warm-ups).
  Before: 1.90, 2.48 and 7.07 s. After: 1.11, 1.22 and 2.39 s. The 1,500
  block was slow for both binaries: after took 739 µs per module there
  and about 400 µs at the other sizes. Median paired ratios: 0.57, 0.51
  and 0.34.

**Shape only.** In every run and in both halves of run 3, after is
faster than before, and the gap widens with N. Over the fourfold size
range, after grows by 4.26 to 4.51 times, where linear growth would give
4 and quadratic growth 16. Before grows by 7.7 to 7.8 times. Single
doubling ratios move between 1.84 and 2.44 because of the disturbances.
These ratios describe the shape of the change. They do not establish
linear loading.

**Acceptance.** Two pieces of evidence decide it:

- the direct read-count test, `a_load_reads_each_distinct_directory_once`.
  It asserts 4 reads for 4 distinct directories across 109 lookups, and
  it fails with the cache bypassed;
- the owner's Linux timings, against 0.44, 1.62 and 5.68 s at `4ea6993`.

Both passed; see the next section.

### Linux review

The owner reviewed this change on Linux with rustc 1.97.0 on 21 December
2026 and reported no findings.

- The read-count test and the wrong-case errors behave as specified, and
  1,026 release tests pass.
- The timings below are the owner's medians of A-B-B-A pairs against a
  fresh build of `062380d`. The doubling and growth columns are computed
  from those medians.

| Fixture | Binary | 1,500 | 3,000 | 6,000 | Doublings | 6,000 ÷ 1,500 |
|---|---|---:|---:|---:|---|---:|
| Import chain (`efe run`) | before | 0.48 s | 1.68 s | 5.93 s | 3.50, 3.53 | 12.4 |
| | after | 0.024 s | 0.041 s | 0.081 s | 1.71, 1.98 | 3.4 |
| One file importing all (`efe check`) | before | 0.52 s | 1.64 s | 6.02 s | 3.15, 3.67 | 11.6 |
| | after | 0.021 s | 0.032 s | 0.072 s | 1.52, 2.25 | 3.4 |

On both fixtures, after grows about 3.4 times over the fourfold size
range, at or below linear growth. A fixed per-process cost weighs most at
1,500 modules. Before grows 11.6 to 12.4 times, close to quadratic. At
6,000 modules the change is about 73 times faster on the chain and 84
times faster on the single file. The chain's "before" times reproduce the
G4 baseline of 0.44, 1.62 and 5.68 s to within 9%. This meets the
linear-loading acceptance check.

### Not covered

- **Windows against Linux.** The Windows timings cover the whole
  `efe check` and are not comparable with the Linux numbers. Linux is far
  faster for both binaries at every size.
- **"Nothing else running" was not fully met.** Chrome, Teams, ChatGPT,
  Steam, WD Discovery and Acronis TrueImageMonitor stayed open. They
  belong to the owner and were not closed. No build or test ran during
  any timing, and CPU load was 2–17% just before run 1.
- **Other platforms.** The macOS tests and the Rust 1.85 build are left to
  CI. Rust 1.85 is not installed locally.
- **Iteration errors.** A directory iteration error part-way through a
  listing keeps its old per-lookup behaviour by construction, but no test
  provokes one.

## 7. Related Docs

- [G4 modules and file I/O](2026-12-20-g4-modules-and-file-io.md): the
  module lookup rule and the TODO this change closes.
- The pre-freeze plan, `docs/self-hosting/pre-freeze.md`, arrives with the
  docs PR. This change is its PR 3.
- [Runtime and modules](../self-hosting/runtime.md) and
  [HANDOFF.md](https://github.com/mertefesensoy/efe/blob/b8b94b2/HANDOFF.md).
- `memory/MEMORY.md`, decision 215 (module paths resolve under the entry
  file's directory).
