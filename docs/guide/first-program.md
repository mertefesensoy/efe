# Your first program

On this page you write a small program, check it, run it, and see what Efe says about a mistake. If you haven't installed Efe
yet, follow [Get started](../../README.md#get-started) first.

## Write it and run it

A program is a text file whose name ends in `.efe`. Any text editor will do. Save this as `hello.efe`:

```efe
// My first program.
fn main() {
    print("Hello!");
    print("Two and three make", 2 + 3);
}
```

Open a terminal in the same folder, and run it:

```sh
efe run hello.efe
```

```text
Hello!
Two and three make 5
```

## Line by line

- **`// My first program.`** is a comment. Efe ignores everything from `//` to the end of the line.
- **`fn main()`** is where every program starts. Its steps stand between `{` and `}`, and run from top to bottom.
- **`print(…)`** writes a line. You can give it several things, with commas between them, and it puts a space between them.
- **`"Hello!"`** is text, because of the quotes. `2 + 3` has none, so Efe calculates it.
- **`;`** ends each step.

## Check it without running it

`efe check` reads a program and looks for mistakes, but doesn't run it:

```sh
efe check hello.efe
```

If it finds nothing, it says `hello.efe: ok`. `efe run` does the same check first, so a program with such a mistake never starts.

## Make a mistake

Leave out the first `;`, and save it as `mistake.efe`:

```efe
fn main() {
    print("Hello!")
    print("Two and three make", 2 + 3);
}
```

```text
error: expected `;`
 --> mistake.efe:2:20
  |
2 |     print("Hello!")
  |                    ^

mistake.efe: 1 error
```

Efe says what is missing and where: line 2, just after the `)`. Nothing was printed, not even the first line, because the
program never started.

## Try it

1. Print your own name, and how many days a year has: `365`.
2. Write `prnt` instead of `print`. What does Efe suggest?
3. Leave out the last `}`, and read the error.

## In short

| You want | You write |
|---|---|
| The start of a program | `fn main() { … }` |
| A line of output | `print("text", 1 + 2);` |
| A comment | `// for people only` |
| To look for mistakes | `efe check hello.efe` |
| To run it | `efe run hello.efe` |
