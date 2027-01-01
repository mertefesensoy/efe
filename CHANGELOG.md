# Changelog

What changed in each version of Efe. The text of a version is also the text of its release on GitHub.

## Unreleased

- `efe build` also covers `match` on whole numbers and `bool`, `for` loops over a range, and `print` of a range.
- `efe build` also covers constants outside functions that are a whole number, a `bool`, a text or `()`. A whole number
  no longer needs a type, so `print(4)` works.
- `efe build` no longer refuses a program because it could have more than 5,000 blocks open at once. The program stops with the
  same error as under `efe run` if that happens.
- `efe build` also covers `f32`, `f64` and decimal numbers without a type: arithmetic, comparisons, `abs`, `sqrt`, `round`,
  `floor`, `ceil`, `to_bits`, `from_bits`, conversions to and from whole numbers and between the two types, and `print`.
- `exp`, `log`, `sin`, `cos`, `tanh` and `**` on floats are Efe's own functions now, so every system prints the same digits. A program
  that uses them a lot takes a little longer: the small transformer took 2 to 5% longer in full length on Windows, and 6 to 15% in short runs on Linux and Windows.
- `efe build` says what isn't covered yet about decimal numbers if that is why it refuses a program, as for `1.5 ** 2.0`.
- Errors show control characters, and invisible ones that change the direction of text, as `\u{1b}`. So a file can't hide or fake what an
  error says. What a program prints stays as it is.
- Hints that quote an expression over several lines show it on one line, or as `…` if it is long or has a comment in it.
- An import has to be an ordinary file of at most 64 MiB. On Linux and macOS, a pipe or a device there is an error, and no longer makes
  `efe check` wait.
- `efe ir -o` no longer replaces a source file of the program. One exception is left, on macOS: a source that comes from `/dev/stdin`, as in
  `efe ir /dev/stdin -o app.efe < app.efe`.
- The error for a whole number made by `/` that meets a decimal number without a type has plain words, and its hint can be used.
- From this version on, each file of a release comes with a proof of the workflow, commit and tag that made it.
  [How to check it](https://github.com/mertefesensoy/efe/blob/main/docs/security/check-a-download.md).

## 0.1.0

The first version that you can download. It is a **preview**: programs can stop working with a later version.

**What Efe can do**

- `efe check` checks a program, with the shapes of its tensors, before it runs. An error message shows the place.
- `efe run` runs a program. It has tensors, gradients, layers, structs, enums, lists, maps, text and files.
- `efe build` makes a Windows program that runs without Efe. This part is **experimental**, and only covers whole
  numbers of every type, `bool`, functions, `if`, `while` loops and printing so far.

The [guide](https://github.com/mertefesensoy/efe/blob/v0.1.0/docs/guide/README.md) starts from the beginning.

**Which file is for you**

| File | For |
|---|---|
| `efe-0.1.0-windows-x86_64.zip` | Windows on x86-64 |
| `efe-0.1.0-macos-apple.zip` | A Mac with an Apple chip |
| `efe-0.1.0-macos-intel.zip` | A Mac with an Intel processor |
| `efe-0.1.0-linux-x86_64.zip` | Linux on x86-64, with glibc 2.31 or newer. Tested on Ubuntu 20.04, 22.04 and 26.04, Debian 13 and Fedora 44 |

Unpack the zip and open `START.txt`. On Alpine Linux, which has no glibc, and on older systems, Efe has to be
[built from its source](https://github.com/mertefesensoy/efe/blob/v0.1.0/README.md#get-started).

**Good to know**

- The programs aren't signed, so Windows and macOS may warn you or block them. `START.txt` says what you can do for this
  one program. `SHA256SUMS.txt` has the checksums of all four zips.
- The zips were built and tested on GitHub's machines. For Windows, a zip made the same way was also tried on one laptop
  with Windows 11 before that. Windows 10 hasn't been tried.
- The last digits of a result can differ between systems, because each has its own math functions.
