# Contributing to Efe

Bug reports, ideas and pull requests are welcome. Efe is a preview, so the language can still change. By taking part you
agree to the [code of conduct](CODE_OF_CONDUCT.md).

## Report a bug

Open an [issue](https://github.com/mertefesensoy/efe/issues/new/choose) and choose the form for a bug. The most useful
part is the smallest program that shows it, with what you expected and what Efe printed. Report a security problem
[in private](SECURITY.md) instead.

## Build

You need [Rust](https://rustup.rs) 1.85 or newer, with the linker that Rust uses on your system, such as the C++ build tools
of Visual Studio on Windows. Efe itself needs no other package. In the folder of the repository:

```sh
cargo build --release -p efe_cli
```

The program is then `target/release/efe`, or `target\release\efe.exe` on Windows. This runs an example:

```sh
cargo run --release -p efe_cli -- run examples/hello.efe
```

## Test

Run the tests of the part that you changed first, as in `cargo test -p efe_check`. The full checks take much longer. They are
listed under [Verification before a PR](docs/reference.md#verification-before-a-pr), and CI runs them on Linux, Windows and
macOS for every pull request.

## The README's translations

`README.md` is also in Turkish and in Simplified and Traditional Chinese: `README.tr.md`, `README.zh-CN.md` and
`README.zh-TW.md`. The English one counts if they differ. A test, `cargo test -p efe_cli --test docs`, compares each translation
with it, and CI fails if one has other code blocks or outputs, other files in its table of examples, or another number of
sections. So change all four files in the same pull request. You don't need to know the languages for that:

- **Code, commands and outputs** are the same in every language. Copy them as they are.
- **A new section or a new row of the table** goes to the same place in each translation. Write the text in English there if
  you can't translate it, and say so in the pull request.
- **A changed sentence** isn't noticed by the test. Leave the translations as they are if you can't write them, and name the
  sentence in the pull request.

The section on native programs says how many programs `efe build` can build, first in 0.1.0 and then on `main`. Another test
compares the number for `main`, in all four files: `cargo test --release -p efe_cli --test docs -- --ignored`.

- **If the backend covers more,** the test shows the new sentence. Change only the number for `main`, in the translations too. The number of
  0.1.0 stays, because that version is released.
- **If you add a program** to the README, the guide or the examples, the test says that the total is another one now. The sentence gives one
  total for both versions, so it then has to name two: change it in all four files, and in `counted()` in `crates/efe_cli/tests/docs.rs`.

The top of each translation names the version of `README.md` that it follows. Change that line only when the whole translation
follows the newer version. Corrections by native speakers are very welcome.

## What a pull request needs

- **An issue first,** if you want to change the language, a message or a file format. Then we can agree on it before you
  write the code.
- **One change,** with the reason for it.
- **A test** that fails without the change. A new error needs a test of its message and its place.
- **A record** in `docs/implementations/`, from [the template](docs/implementations/_TEMPLATE.md), if it is more than a
  small correction.
- **What you ran,** and what you didn't check.
- **No new dependencies.** Efe uses only Rust's standard library.
- **No generated files,** such as programs, logs, datasets and model weights.

[How to change Efe safely](docs/reference.md#how-to-change-efe-safely) has more advice on the code.

## Licence

Efe is under the [Apache License 2.0](LICENSE). As its section 5 says, what you contribute is under the same licence, unless you
say otherwise.
