# The release workflow of version 0.1.0

- **Date:** 2026-12-26
- **Status:** implemented. The complete workflow hasn't run on GitHub yet, and there is no release yet.
- **Scope:** `.github/workflows/release.yml`, `release/`, `CHANGELOG.md`

## 1. Problem / Motivation

Version 0.1.0 is a preview for people who have no Rust (decision 352). They need a file that they can download,
unpack and start. The owner chose the design from question cards (decisions 357 to 361).

## 2. What Changed

| File | Change |
|------|--------|
| `.github/workflows/release.yml` | Builds and tests four zips, and makes a draft release when the owner pushes a tag. |
| `release/` | The start pages and the scripts of the workflow. [`release/README.md`](../../release/README.md) lists them, with the owner's steps. |
| `CHANGELOG.md` | The text of 0.1.0, which is also the text of the release. |
| `crates/efe_cli/tests/docs.rs` | The start page says what `efe build` covers in the command's own words, and its links exist. |
| `.gitignore` | What the scripts write. |
| `memory/MEMORY.md`, `docs/self-hosting/pre-freeze.md`, `docs/self-hosting/compiler.md` | Decisions 357 to 361, the next action and the order. |

## 3. Implementation Approach

**The jobs,** in order. Every one only reads, except for the last:

1. `check`: the changelog has a text for the version. For a tag: it names the version of `Cargo.toml`, and its commit is on `main`.
2. `zip`, once for each file: build, run every test with exactly that build, make the zip, unpack it and use it. That
   includes the tests that a normal run leaves out, but not the comparison with `llvm-mc`.
3. `ubuntu-22-04`: the Linux zip on a whole Ubuntu 22.04. Containers of Ubuntu 20.04, Debian 13 and Fedora 44 use the
   unpacked folder already in `zip`.
4. `together`: `primes.exe` has the same bytes from all four systems, and `SHA256SUMS.txt` covers the four zips.
5. `draft`: only after the push of a tag. It runs nothing from the repository, and stops if a release or a draft for the tag exists.

**The four builds:**

| Zip | Built on | Special |
|---|---|---|
| `windows-x86_64` | Windows Server 2025 | The C runtime is inside (`+crt-static`). The test reads the names of the libraries from the file, because GitHub's machines have the runtime, and a start there would show nothing. |
| `macos-apple` | macOS 26, Apple chip | |
| `macos-intel` | macOS 26, Intel | `ci.yml` has no Intel Mac, so its tests run only here. |
| `linux-x86_64` | A container of Ubuntu 20.04, pinned by its digest | The file may need glibc 2.31 at most, and only six known libraries. |

**The test of a zip** follows `START.txt`. It unpacks the zip outside the repository, in a folder called "Efe için deneme", and
compares the list of files. `efe` has to be executable without help. The first example must print what the page shows.
Four more examples run, and `efe build` makes `primes.exe`, which also runs on Windows. On macOS the test puts a
made-up mark of a download on `efe` and removes it with the command from the page.

**Licences:** Rust brings `COPYRIGHT-library.html` for whoever ships its standard library. It goes into each zip as
`THIRD-PARTY.html`, from the same Rust that built the file.

## 4. Mathematical / Statistical Details

The trials below compared 28,000 results: `exp`, `log`, `sin`, `cos`, `tanh`, `**` and `sqrt`, in `f32` and `f64`, at x = 0.012006·i −
12.0017 for i from 0 to 1,999. `log`, `**` and `sqrt` took |x| + 0.001, and `**` had the exponent 1.7. Efe prints a float with the
fewest digits that name it, so two lines are equal exactly if the results are the same float. Times are the median of five runs of each
build in turn, on one machine.

## 5. Design Decisions

**The Linux file.** Two trials ran in this pull request before the rest was written. Their workflow and scripts are gone again. They are
in the commits 519cf3b and 9a3ba7a, before step 1 of the backend's increment 2 came in.

| | Build of `ubuntu-latest` | Static, with musl | In the container |
|---|---|---|---|
| Tests, release build | 1,483 pass | 1,483 pass | 1,483 pass |
| Other digits than `ubuntu-latest`, of 28,000 | | 335 | 0 |
| `mnist_mlp`, 1 epoch | | 1.34 times as long | 1.02 |
| `tiny_transformer`, 20 steps | | 1.26 | 1.01 |
| `efe build` of `primes` | | 1.50 | 1.00 |
| Highest glibc | 2.34 | none | 2.30 |
| Starts on Ubuntu 22.04 | yes | yes | yes |
| Starts on Ubuntu 20.04 | not tried | not tried | yes |
| Starts on Debian 13 and Fedora 44 | not tried | not tried | yes |
| Starts on Alpine, without glibc | no | yes | not tried |

- With musl, `sin` differed in 84 results, `cos` in 103, `tanh` in 146 and `**` in 2, each of 4,000. `exp`, `log` and
  `sqrt` never did. Because of the digits and the speed, the owner chose the build from the container (decision 361).
- **The digits still depend on the system,** because the file uses the math functions of its glibc. The same file gave 101 other
  results on Ubuntu 20.04 than on 26.04, and none on Debian 13. The owner accepted that, and `START.txt` says it.
- **The second trial ended red on Fedora:** `efe` worked there, but the script compared two files with `cmp`, which that
  image doesn't have. Now the bytes of `primes.exe` are compared outside the containers, for all three images.
- **For later:** the outside reviewer tried a static build with glibc inside, on Ubuntu 24.04 with glibc 2.39. None of 28,000 results
  differed, the speed was about the same, and 1,481 tests passed. The owner didn't choose it for 0.1.0, because of the
  duties of glibc's licence, the LGPL. Why musl is slower isn't known yet.

**Other choices:**

- **A container and not an old machine:** GitHub removes its Ubuntu 22.04 in April 2027, and Ubuntu 20.04 is gone already. The image
  `buildpack-deps:20.04` has a C compiler for linking, so nothing is installed in it.
- **A zip is tested on the machine that built it** (decision 359), because GitHub often has no free Mac. The checks of the
  libraries cover what that machine would hide.
- **`ditto` unpacks on macOS,** and `Expand-Archive` on Windows. A zip from the Explorer isn't tested.
- **`draft` has no checkout,** so no script of the repository ever runs with the right to write.

## 6. Verification

On Windows, from the repository's root:

```sh
RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked -p efe_cli --target x86_64-pc-windows-msvc
bash release/package.sh windows-x86_64 target/x86_64-pc-windows-msvc/release/efe.exe
bash release/test-zip.sh windows-x86_64
cargo test --release -p efe_cli --test docs
```

- **Links in the zips and in the release text** lead to the files at the tag, not to `main`. There, "Get started" in `README.md`
  shows how to build from the source, also after it begins with the zips on `main` (decision 360).
- The Windows zip was made, unpacked and used like that, on Windows 11, again after `main` came in with step 1 of
  increment 2. `primes.exe` has 26,624 bytes. All tests of `efe_cli` that this change can affect pass with that build.
- Eleven planted faults were noticed, one at a time: an `efe.exe` that needs the C runtime, other numbers in `START.txt`, a placeholder
  left in it, a missing `NOTICE`, a start page that promises too much, other bytes from one system, a missing zip, a tag with another
  version, a tag whose commit isn't on `main`, a release that exists already, and a list of releases that can't be read. For the
  last two, a small script stood in for GitHub.
- `linux-needs.sh` noticed a glibc of 2.32, a new library and a file that it can't read, with made-up input.

**Not checked yet:** the complete workflow on GitHub, the zips for macOS and Linux, and anything on an Intel Mac. The job
`draft` runs for the first time with the owner's tag. Nobody has tried a real download with a browser on Windows or macOS.

## 7. Related Docs

- [Making a release](../../release/README.md)
- [Version 0.1.0](../self-hosting/compiler.md#version-010) and its order
- [`efe build`](2026-12-26-efe-build.md)
- `memory/MEMORY.md`, decisions 352 and 357 to 361
