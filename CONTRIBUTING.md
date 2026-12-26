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
