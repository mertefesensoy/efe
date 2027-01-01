# Roadmap

These are plans and not promises. Only items 7 and 8 are being worked on, as part of the work on the native backend. Each item
says what is missing, how it shows today and what counts as done. How it will look, such as its syntax, its options or its file
formats, isn't decided for any of them.

They come from testing Efe on a real training project. What Efe does today was checked at `a4b8649`.

## The order

All of this comes after the steps that are [planned now](self-hosting/compiler.md#the-order-of-the-pull-requests). Then the
owner's order is (decision 367):

1. Items 1 and 2 together
2. Item 12
3. Item 11, with "Save and load" in [the training document](self-hosting/training.md#ml-library-and-parallel-execution)
4. Item 5

Items 7 and 8 come before all of these: the owner moved them forward on 2027-01-01. The signed files of item 7 stay open,
since there is no certificate. The owner has agreed to a proposal for item 8.

The other six have no order yet: 3, 4, 6, 9, 10 and 13. Item 10 needs item 2 first.

## Safety

### 1. Parsing that can fail gently

- **Missing:** a way to read a number from a text and go on if the text isn't one.
- **Today:** `parse_f32("abc")` ends the program with a runtime error and exit status 3. So does every other `parse_<type>`, and
  `parse_bool`. One bad field in a file stops the whole run.
- **Done when:** a program can try to read a text as any of these types, notice that it failed, and continue.

### 2. `assert`, and stopping with your own message

- **Missing:** a way to check a condition, and a way to stop anywhere in a program, both with a message of your own.
- **Today:** `assert` and `panic` are not defined. Only an `Err` that `main` returns ends a program with your own text, with exit
  status 4. So a function deep inside has to pass it all the way up.
- **Done when:** any function can stop the program with its own message, and a failed check does the same. The error shows the
  place in the source, as other runtime errors do.

### 3. Short error passing

- **Missing:** a short way to pass an error on to the caller.
- **Today:** every `Result` needs a full `match`, also where the function only hands the error on. `?`, which some languages have
  for this, is an unexpected character.
- **Done when:** a function that calls several others that can fail can pass their errors on without a `match` for each call.

### 4. A strict mode for NaN and infinity

- **Missing:** a way to make a run stop where the first NaN or infinity appears.
- **Today:** `sqrt` of `[-1.0, 4.0]` prints `[NaN, 2.0]`, and the program exits with 0. `finite()` finds such values, but only
  where it is called.
- **Done when:** a whole run can be checked without a change to the program. It then stops at the operation that made the first
  NaN or infinity, and shows its place. Without the mode, nothing changes.

## Security

### 5. File permissions for `efe run`

- **Missing:** a way to limit which files a program may read and write.
- **Today:** a program runs with all the rights of the person who starts it. [SECURITY.md](../SECURITY.md) says that there is no
  sandbox.
- **Done when:** whoever starts a program can say which files it may read and which it may write. Any other access is an error that
  names the file, and SECURITY.md says what this protects against and what it doesn't.

### 6. Memory and time limits for `efe run`

- **Missing:** limits for the memory and the time of a whole run.
- **Today:** a program can use all the memory of the machine and run forever. The tape of one `grad` has a budget of 2 GiB, but it
  can't be set from the command line.
- **Done when:** whoever starts a program can limit both, and set the tape's budget. A program that passes a limit ends with an
  error that names it.

### 7. Release trust

- **Missing:** signed files. Windows and macOS may warn about the files or block them, and a signature needs a certificate.
- **Today:** a release has SHA-256 checksums. Every action in every workflow is pinned to a commit hash, and a test keeps it so.
  Each file of a release gets a proof of the workflow, commit and tag that made it, and
  [anybody can check it](security/check-a-download.md). This proof has not been made for a real release yet. Files that an older
  workflow made, like those of 0.1.0, have none.
- **Done when:** a user can check who made a downloaded file and from which commit, by steps that are written down. Every action
  in every workflow is pinned to a commit hash.

### 8. Coverage-guided fuzzing

- **Missing:** fuzz tests that learn from which code an input reached.
- **Today:** the fuzz tests are random, with fixed seeds, but not guided. They can miss what only a rare input reaches. The
  owner has agreed to a proposal: `cargo-fuzz` in a folder of its own, outside the product, for the parser first. It isn't built yet.
- **Done when:** the parser is fuzzed this way regularly, and each input that broke it becomes a normal test. Any reader of weight
  files (item 11) follows once it exists.

## Stability

### 9. A compatibility policy

- **Missing:** rules for what may break between versions, how something is deprecated, and what 1.0 needs.
- **Today:** [the changelog](../CHANGELOG.md) only says that programs can stop working with a later version. `print_text` is
  deprecated, but only the documents say so, because Efe has no warnings.
- **Done when:** one page answers all three questions, and each release follows it.

### 10. `efe test`

- **Missing:** a way to test a project that is written in Efe.
- **Today:** there is no such command. A project has to write its own program that runs its checks, and a script around it.
- **Done when:** one command runs all tests of a project, names each one that failed with its place, and shows by its exit status
  whether all passed. It needs item 2, because a test has to be able to fail.

## Real ML projects

### 11. Import of pretrained weights with bounded memory

- **Missing:** a way to load the weights of a model that was trained elsewhere, without many times their size in memory.
- **Today:** a simple loader written in Efe took 22.6 s and 8,849 MiB for a file of 440 MB. The outside reviewer measured 926 MiB
  for 44 MB on Linux. Both are about 20 times the size of the file.
- **Done when:** the peak of memory stays close to the file's size, measured with files of different sizes. A damaged file is an
  error and never a half-loaded model.
- **Belongs to** "Save and load" in the training document, which is about what Efe saves itself.

### 12. Lists of layers, and elementwise operations on whole layers

- **Missing:** a list of layers as a `param`, and operations that work on each number of a whole layer.
- **Today:** `param b: list[L]` is refused, so a deep model needs one field for each layer. `m .* m` is refused too. A layer only
  takes `+` and `-` with one of its type, and `*` and `/` by a float. That is enough for SGD, but Adam has to be written tensor by
  tensor.
- **Done when:** the depth of a model is a number in the program, and all its layers are trained. Adam is written once and works
  for any model.
- **Belongs to** "Layers and optimizers" in the training document, which names an adaptive optimizer.

### 13. Text and data tools

- **Missing:** splitting a text, searching in it, sorting, and lowercase, also with the Turkish rules (`I` to `ı`, `İ` to `i`).
  After that, reading and writing CSV and JSON.
- **Today:** none of them exists. `contains` and `index_of` take only lists. A program has to go through the bytes itself.
- **Done when:** a program can prepare a text dataset with the standard library alone. Lowercase is tested with and without the
  Turkish rules, and CSV and JSON with quotes, line breaks and damaged files.
- **Belongs to** "Standard library" in [the training document](self-hosting/training.md#tools-standard-library-and-packages).
