<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/efe-logo-dark.svg">
    <img src="assets/logo/efe-logo.svg" alt="Efe" width="260">
  </picture>
</p>

<p align="center">
  Efe is a programming language for building AI models. It checks the shapes of your tensors before your program runs.
</p>

<p align="center">
  <b>English</b> | <a href="README.tr.md">Türkçe</a> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/mertefesensoy/efe/actions/workflows/ci.yml"><img src="https://github.com/mertefesensoy/efe/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-Apache--2.0-0a43f5" alt="Licence: Apache 2.0"></a>
  <img src="https://img.shields.io/badge/status-preview-0a43f5" alt="Status: preview">
</p>

<p align="center">
  <img src="assets/efe-demo.gif" width="760" alt="A recording of an editor above a terminal. The program learn.efe multiplies self.W @ x. The command efe check refuses it and names the sizes that don't fit: [4, 1] @ [N, 4], 1 ≠ N. The line is changed to x @ self.W, and the check says ok. Then efe run trains the model: the loss falls from 16.8 to 0.0000028, and the learned numbers are close to 2, -1, 0.5 and 3.">
</p>

## What Efe can do

- **Find shape mistakes early.** A tensor's sizes are part of its type, and they can have names, such as `N`. If two sizes
  don't fit, `efe check` shows the place and both sizes before anything runs. Sizes that are only known while the program
  runs are checked then.
- **Compute gradients.** `grad(loss, wrt: model)` gives the gradient for every parameter of a model, and
  `model - 0.2 * grad(loss, wrt: model)` is a whole training step.
- **Describe models** as layers, with number types from `f64` down to `f16`, `bf16` and `i4`.
- **Do the work around a model,** with text, lists, maps, enums, `match`, files and modules.
- **Help with errors.** Each one points to its place, and many say how to fix it.
- **Stand on its own.** Efe uses no outside packages and no LLVM. Its assembler and its `.exe` writer are written in Efe,
  and CI compares the assembler's bytes with LLVM's.

## Get started

Efe is a preview. Version 0.1.0 runs on Windows, macOS and Linux.

**1. Download the zip for your system** and unpack it. All files are on [the page of version
0.1.0](https://github.com/mertefesensoy/efe/releases/tag/v0.1.0).

- **Windows** on x86-64: [efe-0.1.0-windows-x86_64.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-windows-x86_64.zip)
- **macOS** with an Apple chip: [efe-0.1.0-macos-apple.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-macos-apple.zip)
- **macOS** with an Intel chip: [efe-0.1.0-macos-intel.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-macos-intel.zip)
- **Linux** on x86-64, with glibc 2.31 or newer: [efe-0.1.0-linux-x86_64.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-linux-x86_64.zip)

The files aren't signed, so Windows or macOS can warn you or block `efe`. `START.txt` in the zip says what to do then, and how
to check the download. For any other system, [build Efe from its source](#build-efe-from-its-source).

**2. Open a terminal in the folder `efe-0.1.0`,** and run the first example. On Windows:

```powershell
.\efe.exe run examples\hello.efe
```

On macOS and Linux:

```sh
./efe run examples/hello.efe
```

```text
y [[1.25, 0.5], [0.0, 1.5]]
sum 3.25 mean: 0.8125 positive: 3
```

The rest of this page and the guide write only `efe`. With the zip, write `.\efe.exe` on Windows and `./efe` on macOS and Linux
instead, and stay in this folder.

**3. Save this as `first.efe`** in the same folder:

```efe
fn main() {
    print("Hello from Efe!");

    let x: tensor[f32; 2, 3] = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]];
    print(x @ x.T);
}
```

**4. Run it:**

```sh
efe run first.efe
```

```text
Hello from Efe!
[[14.0, 32.0], [32.0, 77.0]]
```

Now write `x @ x` instead of `x @ x.T`, and run it again to see your first shape error. To remove Efe,
delete the folder.

### Build Efe from its source

This works on Windows, Linux and macOS, with the same commands. You get the newest state, which can be newer than 0.1.0.

**1. Install [Git](https://git-scm.com/downloads) and [Rust](https://rustup.rs),** version 1.85 or newer. Rust also needs a
linker, which comes with:

- **Windows:** the C++ build tools of Visual Studio
- **Linux:** a C compiler, such as `gcc`
- **macOS:** Apple's command line tools

**2. Install Efe** in a new terminal. This takes a minute or a few:

```sh
git clone https://github.com/mertefesensoy/efe.git
cd efe
cargo install --locked --path crates/efe_cli
```

Now `efe` works in every folder, and `efe run examples/hello.efe` runs the first example. `cargo uninstall efe_cli` removes Efe
again.

## Examples

Run them from the folder that has `examples` in it, as in `efe run examples/learn.efe`.

| Example | What it shows | Time | Data |
|---|---|---|---|
| [`learn.efe`](examples/learn.efe) | The demo above: a model that learns four numbers | Under a second | None |
| [`hello.efe`](examples/hello.efe) | A first layer, a loop and `print` | Under a second | None |
| [`strings.efe`](examples/strings.efe) | Counting words, and packing bits | Under a second | None |
| [`enums.efe`](examples/enums.efe) | A small calculator for formulas in text, with enums and `match` | Under a second | None |
| [`primes.efe`](examples/primes.efe) | Prime numbers, with a loop inside a loop. `efe build` can make a Windows program of it | Under a second | None |
| [`mnist_mlp.efe`](examples/mnist_mlp.efe) | A network that reads handwritten digits, 95% of them correctly | About 12 seconds | [MNIST](docs/reference.md#training-on-mnist) |
| [`tiny_transformer.efe`](examples/tiny_transformer.efe) | A small transformer that learns to write text in the style of Shakespeare, letter by letter, still with many invented words | About 7 minutes | [Tiny Shakespeare](docs/reference.md#training-on-tiny-shakespeare) |

The times are from one laptop with an Intel Core i7-13650HX, with nothing else running. The links under "Data" show how to download it.
[The examples page](docs/examples.md) says more about each one, and shows what it prints.

## Native programs

`efe build` makes an `.exe` file for Windows on x86-64 from a program. The command works on Windows, Linux and macOS, and
the file runs only on Windows, also where Efe isn't installed.

```sh
efe build examples/primes.efe
```

This writes `primes.exe` into the current folder. On Windows, `.\primes.exe` runs it, and it prints the same as
`efe run examples/primes.efe`.

This part is experimental. Its compiler is written in Efe itself, and covers a small part of the language so far. Version 0.1.0 can
build 3 of the 37 programs in this README, the guide and the examples. The version on `main` can build 12. Programs that `efe check`
refuses on purpose don't count. If `efe build` can't build a program, it shows the first place that it can't compile yet.

## What doesn't work yet

- **Most native programs.** `efe build` covers little of the language so far, and makes programs only for Windows. `efe run`
  interprets your program on one CPU core, and there is no GPU support.
- **Parts of the language.** There are no tuples, no closures, no `break` or `continue`, and no `+=`. Only a `layer` can have functions of its own, a
  `struct` can't.
- **Tools around it.** There is no package manager and no support for editors.
- **Stability.** The language can still change from one version to the next.

## Read on

- **[The guide](docs/guide/)** starts from zero, in small pages.
- **[The reference](docs/reference.md)** has every rule of the language, and how the toolchain is built and tested.
- **[The plan for the compiler](docs/self-hosting/compiler.md)** shows how Efe learns to compile itself.

## How Efe is built

I design Efe and make its decisions. The code is written with AI coding agents, and tested on Windows, macOS and Linux.

## Contributing

Bug reports, ideas and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). Please report a security problem
[in private](SECURITY.md).

## Licence

Copyright 2026 Mert Efe Şensoy. Efe is under the [Apache License 2.0](LICENSE).
