# Text and files

This page works with text, collects things in lists and maps, and reads and writes files.

## Text

```efe
fn main() {
    let city = "Ankara";
    print(city + "!", len(city));
    print(city[0..3]);
    print(city == "Izmir");
    print(chars("Şeker"), len("Şeker"));
    print(f"[{city:>10}] {3.14159:.2}");
}
```

```text
Ankara! 6
Ank
false
["Ş", "e", "k", "e", "r"] 6
[    Ankara] 3.14
```

- **`+`** joins two texts, and **`==`** compares them.
- **`len`** counts bytes. That is the space that a text needs in memory, and a letter such as `Ş` needs two.
- **`chars`** gives you the letters one by one.
- **`{city:>10}`** makes the text 10 letters wide, with the spaces in front. **`{3.14159:.2}`** shows two decimals.

## Lists

A list holds any number of values of one type, in order:

```efe
fn main() {
    let mut names = ["Ada", "Alan"];
    names = push(names, "Grace");
    print(names, len(names), names[0]);

    let mut squares: list[i64] = [];
    for i in 1..5 {
        squares = push(squares, i * i);
    }
    for s in squares {
        print(s);
    }
}
```

```text
["Ada", "Alan", "Grace"] 3 Ada
1
4
9
16
```

`push` gives back the longer list, so write `names = push(names, …)`. An empty list needs its type, because there is no value to
see it from.

## Maps

A map finds a value by its key. This program counts how often each word occurs:

```efe
fn words(text: str) -> list[str] {
    let mut found: list[str] = [];
    let mut word = "";
    for c in chars(text + " ") {
        if c != " " {
            word = word + c;
        } else if word != "" {
            found = push(found, word);
            word = "";
        }
    }
    found
}

fn main() {
    let text = "the cat and the dog and the bird";

    let mut counts: map[str, i64] = [:];
    for word in words(text) {
        counts[word] = get_or(counts, word, 0) + 1;
    }
    for word in keys(counts) {
        print(f"{word:<5} {counts[word]}");
    }
}
```

```text
the   3
cat   1
and   2
dog   1
bird  1
```

- **`map[str, i64]`** has texts as keys, and whole numbers as values. **`[:]`** is an empty map.
- **`counts[word]`** reads or writes the value for a key. If you read a key that isn't there, the program stops.
- **`get_or(counts, word, 0)`** gives 0 instead, if the key isn't there.
- **`keys`** gives a list of all keys, in the order in which they came in.
- **`{word:<5}`** makes the word 5 letters wide, with the spaces behind it.

## Files

Reading a file can go wrong: maybe it isn't there. So `read_text` gives you a `Result`, an `enum` like `Option`. It is either
`Result.Ok`, with the text as `v`, or `Result.Err`, with the error as `e`:

```efe
fn show(path: str) {
    match read_text(path) {
        Result.Ok(v) => print(v),
        Result.Err(..) => print("can't read", path),
    }
}

fn main() {
    match write_text("list.txt", "milk\nbread") {
        Result.Ok(v) => print("wrote", v, "bytes"),
        Result.Err(e) => print("can't write:", e),
    }
    show("list.txt");
    show("nothing.txt");
}
```

```text
wrote 10 bytes
milk
bread
can't read nothing.txt
```

- **`\n`** in a text starts a new line.
- **`write_text`** makes the file, or replaces it if it's there already.
- **`Result.Err(..)`** leaves out the fields of the error. With `Result.Err(e)` you can print it, and see the reason.
- Efe looks for `list.txt` in the folder in which you run the program.

## Try it

1. Count the letters of a text in place of its words.
2. Print each line of `list.txt` with a number in front. `words` is a good start: cut at `"\n"` and not at `" "`.
3. Print `counts["fish"]` at the end of the second-last program, and read the error.

## In short

| You want | You write |
|---|---|
| A part of a text | `text[0..3]` |
| Its letters | `chars(text)` |
| A number as text, or back | `str(42)`, `parse_i64("42")` |
| A list, and one more value | `[1, 2]` as a `list[i64]`, `xs = push(xs, 3);` |
| A map | `["Ada": 36, "Alan": 41]` |
| A value, or another one if the key isn't there | `get_or(m, key, 0)` |
| To read or write a file | `read_text(path)`, `write_text(path, text)` |

The [reference](../reference.md#file-io) also has the functions for files that aren't text.
