<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/efe-logo-dark.svg">
    <img src="assets/logo/efe-logo.svg" alt="Efe" width="260">
  </picture>
</p>

<p align="center">
  Efe 是一门用来构建 AI 模型的编程语言。它在程序运行之前就检查张量的形状。
</p>

<p align="center">
  <a href="README.md">English</a> | <a href="README.tr.md">Türkçe</a> | <b>简体中文</b> | <a href="README.zh-TW.md">繁體中文</a>
</p>

> 本文译自 2026 年 12 月 26 日的英文版 README（[73e7db2](https://github.com/mertefesensoy/efe/blob/73e7db2/README.md)）。如有出入，以英文版为准。
>
> 这份译文还没有经过中文母语者审校，欢迎指正。

<p align="center">
  <a href="https://github.com/mertefesensoy/efe/actions/workflows/ci.yml"><img src="https://github.com/mertefesensoy/efe/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-Apache--2.0-0a43f5" alt="许可证：Apache 2.0"></a>
  <img src="https://img.shields.io/badge/status-preview-0a43f5" alt="状态：预览版">
</p>

<p align="center">
  <img src="assets/efe-demo.gif" width="760" alt="一段录屏，上方是编辑器，下方是终端。程序 learn.efe 计算 self.W @ x。efe check 命令拒绝了它，并指出对不上的尺寸：[4, 1] @ [N, 4]，1 ≠ N。这一行改成 x @ self.W 之后，检查显示 ok。接着 efe run 训练模型：loss 从 16.8 降到 0.0000028，学到的数接近 2、-1、0.5 和 3。">
</p>

## Efe 能做什么

- **尽早发现形状错误**。张量的尺寸是类型的一部分，还可以起名字，例如 `N`。如果两个尺寸对不上，`efe check` 会在程序运行之前指出出错的位置和这两个尺寸。只有运行时才知道的尺寸，则在运行时检查。
- **计算梯度**。`grad(loss, wrt: model)` 给出模型每个参数的梯度，而 `model - 0.2 * grad(loss, wrt: model)` 就是完整的一步训练。
- **用层来描述模型**，数值类型从 `f64` 一直到 `f16`、`bf16` 和 `i4`。
- **处理模型之外的工作**：文本、列表、map、枚举、`match`、文件和模块。
- **出错时帮助你**。每条错误信息都指出位置，很多还会告诉你怎么改。
- **自给自足**。Efe 不使用任何外部包，也不使用 LLVM。它的汇编器和生成 `.exe` 的程序都是用 Efe 写的，CI 会把汇编器输出的字节与 LLVM 的逐一对比。

## 快速开始

Efe 目前是预览版。0.1.0 版可以在 Windows、macOS 和 Linux 上运行。

**1. 下载适合你系统的 zip 文件并解压。** 所有文件都在 [0.1.0 版的页面](https://github.com/mertefesensoy/efe/releases/tag/v0.1.0)上。

- **Windows**，x86-64：[efe-0.1.0-windows-x86_64.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-windows-x86_64.zip)
- **macOS**，Apple 芯片：[efe-0.1.0-macos-apple.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-macos-apple.zip)
- **macOS**，Intel 芯片：[efe-0.1.0-macos-intel.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-macos-intel.zip)
- **Linux**，x86-64，glibc 2.31 或更新的版本：[efe-0.1.0-linux-x86_64.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-linux-x86_64.zip)

这些文件没有签名，所以 Windows 或 macOS 可能会发出警告，或者阻止 `efe` 运行。遇到这种情况该怎么做，以及如何校验下载的文件，请看 zip 里的 `START.txt`（英文）。如果你用的是其他系统，请[从源代码编译 Efe](#从源代码编译-efe)。

**2. 在 `efe-0.1.0` 文件夹里打开终端**，运行第一个示例。在 Windows 上：

```powershell
.\efe.exe run examples\hello.efe
```

在 macOS 和 Linux 上：

```sh
./efe run examples/hello.efe
```

```text
y [[1.25, 0.5], [0.0, 1.5]]
sum 3.25 mean: 0.8125 positive: 3
```

本页后面的内容和指南里都只写 `efe`。如果你用的是 zip，请在 Windows 上改写成 `.\efe.exe`，在 macOS 和 Linux 上改写成 `./efe`，并且留在这个文件夹里。

**3. 在同一个文件夹里，把下面的程序保存为 `first.efe`：**

```efe
fn main() {
    print("Hello from Efe!");

    let x: tensor[f32; 2, 3] = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]];
    print(x @ x.T);
}
```

**4. 运行它：**

```sh
efe run first.efe
```

```text
Hello from Efe!
[[14.0, 32.0], [32.0, 77.0]]
```

现在把 `x @ x.T` 改成 `x @ x` 再运行一次，你就会看到第一个形状错误。想删除 Efe，删掉这个文件夹即可。

### 从源代码编译 Efe

Windows、Linux 和 macOS 上的命令都一样。这样得到的是最新的状态，可能比 0.1.0 版更新。

**1. 安装 [Git](https://git-scm.com/downloads) 和 [Rust](https://rustup.rs)**，Rust 需要 1.85 或更新的版本。Rust 还需要一个链接器，它包含在下面这些工具里：

- **Windows**：Visual Studio 的 C++ 生成工具
- **Linux**：C 编译器，例如 `gcc`
- **macOS**：Apple 的命令行工具

**2. 打开一个新的终端，安装 Efe**。这需要一分钟到几分钟：

```sh
git clone https://github.com/mertefesensoy/efe.git
cd efe
cargo install --locked --path crates/efe_cli
```

现在 `efe` 在任何文件夹里都能用，`efe run examples/hello.efe` 会运行第一个示例。想卸载 Efe，运行 `cargo uninstall efe_cli` 即可。

## 示例

请在包含 `examples` 的文件夹里运行这些示例，例如 `efe run examples/learn.efe`。

| 示例 | 内容 | 用时 | 数据 |
|---|---|---|---|
| [`learn.efe`](examples/learn.efe) | 上面的演示：一个学会四个数的模型 | 不到一秒 | 不需要 |
| [`hello.efe`](examples/hello.efe) | 第一个层、一个循环和 `print` | 不到一秒 | 不需要 |
| [`strings.efe`](examples/strings.efe) | 统计单词，以及按位打包 | 不到一秒 | 不需要 |
| [`enums.efe`](examples/enums.efe) | 一个小计算器，用枚举和 `match` 计算文本形式的算式 | 不到一秒 | 不需要 |
| [`primes.efe`](examples/primes.efe) | 用两层循环求素数。`efe build` 可以把它编译成 Windows 程序 | 不到一秒 | 不需要 |
| [`mnist_mlp.efe`](examples/mnist_mlp.efe) | 识别手写数字的网络，正确率 95% | 约 12 秒 | [MNIST](docs/reference.md#training-on-mnist) |
| [`tiny_transformer.efe`](examples/tiny_transformer.efe) | 一个小型 transformer，学着一个字母一个字母地写出莎士比亚风格的文字，其中仍有许多生造的词 | 约 7 分钟 | [Tiny Shakespeare](docs/reference.md#training-on-tiny-shakespeare) |

用时是在一台 Intel Core i7-13650HX 笔记本电脑上测得的，当时没有运行其他程序。“数据”一列的链接说明了如何下载数据。[示例页面](docs/examples.md)（英文）对每个示例有更多介绍，并列出它的输出。

## 原生程序

`efe build` 把一个程序编译成 x86-64 Windows 的 `.exe` 文件。这个命令在 Windows、Linux 和 macOS 上都能用。生成的文件只能在 Windows 上运行，而且不需要安装 Efe。

```sh
efe build examples/primes.efe
```

这个命令会在当前文件夹里写入 `primes.exe`。在 Windows 上可以用 `.\primes.exe` 运行它，输出与 `efe run examples/primes.efe` 相同。

这一部分还是实验性的。它的编译器用 Efe 自身编写，目前只覆盖语言的一小部分。在本 README、指南和示例的 37 个程序中，0.1.0 版能编译 3 个，`main` 分支上的版本能编译 12 个，其中不计那些故意写错、被 `efe check` 拒绝的程序。对于其他程序，`efe build` 会指出第一处还不能编译的地方。

## 目前还不支持的

- **大多数原生程序**。`efe build` 目前只覆盖语言的一小部分，而且只能生成 Windows 程序。`efe run` 在一个 CPU 核心上解释执行你的程序，不支持 GPU。
- **语言的一些部分**。没有元组，没有闭包，没有 `break` 和 `continue`，也没有 `+=`。只有 `layer` 可以有自己的函数，`struct` 不行。
- **周边工具**。没有包管理器，也没有编辑器支持。
- **稳定性**。从一个版本到下一个版本，语言仍可能改变。

## 继续阅读

- **[指南](docs/guide/)**（英文）从零开始，每页都很短。
- **[参考手册](docs/reference.md)**（英文）包含语言的全部规则，以及工具链的构建和测试方法。
- **[编译器计划](docs/self-hosting/compiler.md)**（英文）介绍 Efe 如何一步步学会编译自己。

## Efe 是怎样开发的

Efe 由我设计，各项决定也由我来做。代码使用 AI 编程智能体编写，并在 Windows、macOS 和 Linux 上测试。

## 参与贡献

欢迎报告 bug、提出想法和提交 pull request，请看 [CONTRIBUTING.md](CONTRIBUTING.md)（英文）。安全问题请[私下报告](SECURITY.md)。

## 许可证

Copyright 2026 Mert Efe Şensoy。Efe 使用 [Apache License 2.0](LICENSE) 许可证。
