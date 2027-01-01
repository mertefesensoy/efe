<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/efe-logo-dark.svg">
    <img src="assets/logo/efe-logo.svg" alt="Efe" width="260">
  </picture>
</p>

<p align="center">
  Efe 是一種用來打造 AI 模型的程式語言。它在程式執行之前就檢查張量的形狀。
</p>

<p align="center">
  <a href="README.md">English</a> | <a href="README.tr.md">Türkçe</a> | <a href="README.zh-CN.md">简体中文</a> | <b>繁體中文</b>
</p>

> 本文譯自 2026 年 12 月 26 日的英文版 README（[73e7db2](https://github.com/mertefesensoy/efe/blob/73e7db2/README.md)）。內容若有出入，以英文版為準。
>
> 這份譯文還沒有經過中文母語人士校閱，歡迎指正。

<p align="center">
  <a href="https://github.com/mertefesensoy/efe/actions/workflows/ci.yml"><img src="https://github.com/mertefesensoy/efe/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-Apache--2.0-0a43f5" alt="授權條款：Apache 2.0"></a>
  <img src="https://img.shields.io/badge/status-preview-0a43f5" alt="狀態：預覽版">
</p>

<p align="center">
  <img src="assets/efe-demo.gif" width="760" alt="一段螢幕錄影，上方是編輯器，下方是終端機。程式 learn.efe 計算 self.W @ x。efe check 指令不接受它，並指出對不上的大小：[4, 1] @ [N, 4]，1 ≠ N。這一行改成 x @ self.W 之後，檢查顯示 ok。接著 efe run 訓練模型：loss 從 16.8 降到 0.0000028，學到的數字很接近 2、-1、0.5 和 3。">
</p>

## Efe 能做什麼

- **及早找出形狀錯誤**。張量的大小是型別的一部分，也可以取名字，例如 `N`。如果兩個大小對不上，`efe check` 會在程式執行之前指出錯誤的位置和這兩個大小。只有執行時才知道的大小，會在執行時檢查。
- **計算梯度**。`grad(loss, wrt: model)` 會給出模型每個參數的梯度，而 `model - 0.2 * grad(loss, wrt: model)` 就是一個完整的訓練步驟。
- **用層來描述模型**，數值型別從 `f64` 一路到 `f16`、`bf16` 和 `i4`。
- **處理模型以外的工作**：文字、串列、map、列舉、`match`、檔案和模組。
- **出錯時幫你一把**。每則錯誤訊息都會指出位置，很多還會告訴你怎麼修正。
- **自給自足**。Efe 不使用任何外部套件，也不使用 LLVM。它的組譯器和產生 `.exe` 的程式都是用 Efe 寫的，CI 會把組譯器輸出的位元組拿來和 LLVM 的比對。

## 開始使用

Efe 目前是預覽版。0.1.0 版可以在 Windows、macOS 和 Linux 上執行。

**1. 下載適合你系統的 zip 檔並解壓縮。** 所有檔案都在 [0.1.0 版的頁面](https://github.com/mertefesensoy/efe/releases/tag/v0.1.0)上。

- **Windows**，x86-64：[efe-0.1.0-windows-x86_64.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-windows-x86_64.zip)
- **macOS**，Apple 晶片：[efe-0.1.0-macos-apple.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-macos-apple.zip)
- **macOS**，Intel 晶片：[efe-0.1.0-macos-intel.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-macos-intel.zip)
- **Linux**，x86-64，glibc 2.31 或更新的版本：[efe-0.1.0-linux-x86_64.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-linux-x86_64.zip)

這些檔案沒有簽章，所以 Windows 或 macOS 可能會發出警告，或者阻止 `efe` 執行。遇到這種情況該怎麼做，以及如何驗證下載的檔案，請看 zip 裡的 `START.txt`（英文）。如果你用的是其他系統，請[從原始碼編譯 Efe](#從原始碼編譯-efe)。

**2. 在 `efe-0.1.0` 資料夾裡開啟終端機**，執行第一個範例。在 Windows 上：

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

本頁後面的內容和指南裡都只寫 `efe`。如果你用的是 zip，請在 Windows 上改寫成 `.\efe.exe`，在 macOS 和 Linux 上改寫成 `./efe`，並且留在這個資料夾裡。

**3. 在同一個資料夾裡，把下面的程式存成 `first.efe`：**

```efe
fn main() {
    print("Hello from Efe!");

    let x: tensor[f32; 2, 3] = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]];
    print(x @ x.T);
}
```

**4. 執行它：**

```sh
efe run first.efe
```

```text
Hello from Efe!
[[14.0, 32.0], [32.0, 77.0]]
```

現在把 `x @ x.T` 改成 `x @ x` 再執行一次，你就會看到第一個形狀錯誤。想移除 Efe 的話，刪除這個資料夾就可以了。

### 從原始碼編譯 Efe

Windows、Linux 和 macOS 上的指令都一樣。這樣得到的是最新的狀態，可能比 0.1.0 版更新。

**1. 安裝 [Git](https://git-scm.com/downloads) 和 [Rust](https://rustup.rs)**，Rust 需要 1.85 或更新的版本。Rust 還需要一個連結器，它包含在下列工具裡：

- **Windows**：Visual Studio 的 C++ 建置工具
- **Linux**：C 編譯器，例如 `gcc`
- **macOS**：Apple 的命令列工具

**2. 開啟新的終端機，安裝 Efe**。這需要一分鐘到幾分鐘：

```sh
git clone https://github.com/mertefesensoy/efe.git
cd efe
cargo install --locked --path crates/efe_cli
```

現在 `efe` 在任何資料夾裡都能用，`efe run examples/hello.efe` 會執行第一個範例。想移除 Efe 的話，執行 `cargo uninstall efe_cli` 就可以了。

## 範例

請在包含 `examples` 的資料夾裡執行這些範例，例如 `efe run examples/learn.efe`。

| 範例 | 內容 | 時間 | 資料 |
|---|---|---|---|
| [`learn.efe`](examples/learn.efe) | 上面的示範：一個學會四個數字的模型 | 不到一秒 | 不需要 |
| [`hello.efe`](examples/hello.efe) | 第一個層、一個迴圈和 `print` | 不到一秒 | 不需要 |
| [`strings.efe`](examples/strings.efe) | 計算單字數量，以及位元打包 | 不到一秒 | 不需要 |
| [`enums.efe`](examples/enums.efe) | 一個小計算機，用列舉和 `match` 計算以文字寫成的算式 | 不到一秒 | 不需要 |
| [`primes.efe`](examples/primes.efe) | 用兩層迴圈找出質數。`efe build` 可以把它編譯成 Windows 程式 | 不到一秒 | 不需要 |
| [`mnist_mlp.efe`](examples/mnist_mlp.efe) | 辨識手寫數字的網路，正確率 95% | 約 12 秒 | [MNIST](docs/reference.md#training-on-mnist) |
| [`tiny_transformer.efe`](examples/tiny_transformer.efe) | 一個小型 transformer，學著一個字母一個字母地寫出莎士比亞風格的文字，其中仍有許多自創的單字 | 約 7 分鐘 | [Tiny Shakespeare](docs/reference.md#training-on-tiny-shakespeare) |

時間是在一台 Intel Core i7-13650HX 筆電上測得的，當時沒有執行其他程式。「資料」欄的連結說明如何下載資料。[範例頁面](docs/examples.md)（英文）對每個範例有更多說明，也列出它的輸出。

## 原生程式

`efe build` 把一個程式編譯成 x86-64 Windows 的 `.exe` 檔。這個指令在 Windows、Linux 和 macOS 上都能用。產生的檔案只能在 Windows 上執行，而且不需要安裝 Efe。

```sh
efe build examples/primes.efe
```

這個指令會在目前的資料夾裡寫入 `primes.exe`。在 Windows 上可以用 `.\primes.exe` 執行它，輸出和 `efe run examples/primes.efe` 相同。

這個部分還是實驗性的。它的編譯器用 Efe 本身撰寫，目前只涵蓋語言的一小部分。在這份 README、指南和範例的 37 個程式中，0.1.0 版能編譯 3 個，`main` 分支上的版本能編譯 11 個，其中不計那些故意寫錯、被 `efe check` 拒絕的程式。對於其他程式，`efe build` 會指出第一個還不能編譯的地方。

## 目前還做不到的

- **大多數原生程式**。`efe build` 目前只涵蓋語言的一小部分，而且只能產生 Windows 程式。`efe run` 在一個 CPU 核心上直譯你的程式，不支援 GPU。
- **語言的某些部分**。沒有 tuple，沒有閉包，沒有 `break` 和 `continue`，也沒有 `+=`。只有 `layer` 可以有自己的函式，`struct` 不行。
- **周邊工具**。沒有套件管理工具，也沒有編輯器支援。
- **穩定性**。從一個版本到下一個版本，語言仍可能改變。

## 繼續閱讀

- **[指南](docs/guide/)**（英文）從零開始，每頁都很短。
- **[參考手冊](docs/reference.md)**（英文）包含語言的所有規則，以及工具鏈的建置和測試方式。
- **[編譯器計畫](docs/self-hosting/compiler.md)**（英文）說明 Efe 如何一步步學會編譯自己。

## Efe 是如何開發的

Efe 由我設計，各項決定也由我來做。程式碼使用 AI 程式開發代理撰寫，並在 Windows、macOS 和 Linux 上測試。

## 參與貢獻

歡迎回報 bug、提出想法和送出 pull request，請看 [CONTRIBUTING.md](CONTRIBUTING.md)（英文）。安全性問題請[私下回報](SECURITY.md)。

## 授權條款

Copyright 2026 Mert Efe Şensoy。Efe 採用 [Apache License 2.0](LICENSE) 授權。
