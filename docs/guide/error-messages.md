# Read an error message

Everybody makes mistakes when they write programs. Efe's messages all look the same, so once you can read one, you can read them
all.

## The parts of a message

Save this as `area.efe`:

```efe
fn area(width: f32, height: f32) -> f32 {
    width * heigth
}

fn main() {
    let size = area(3.0, 4.0);
    print(sise);
}
```

```text
error: `heigth` is not defined
 --> area.efe:2:13
  |
2 |     width * heigth
  |             ^^^^^^
  = help: did you mean `height`?

error: `sise` is not defined
 --> area.efe:7:11
  |
7 |     print(sise);
  |           ^^^^
  = help: did you mean `size`?

area.efe: 2 errors
```

Take the first message, from top to bottom:

- **`error: …`** says what is wrong.
- **`--> area.efe:2:13`** says where: in the file `area.efe`, line 2, character 13.
- Then comes the line itself, and **`^^^^^^`** marks the place.
- **`= help: …`** says how you could fix it. Not every message has one.
- The last line of all counts the errors.

Efe shows several errors at once, so you can fix both misspelled names before you run it again. Start with the first one,
because an error can cause others below it.

## The place can be just before

Save this as `sum.efe`:

```efe
fn main() {
    let a = 1
    let b = 2;
    print(a + b);
}
```

```text
error: expected `;`
 --> sum.efe:2:14
  |
2 |     let a = 1
  |              ^

sum.efe: 1 error
```

The `;` is missing after the `1`, so Efe points to the end of that line. If a marked place looks fine, look at what stands just
before it.

## When a type doesn't fit

This one is `double.efe`:

```efe
fn double(x: tensor[f32; N, 2]) -> tensor[f32; N, 2] {
    2.0 * x
}

fn main() {
    let names = "Ada";
    print(double(names));
    print(double([[1.0, 2.0, 3.0]]));
}
```

```text
error: mismatched types: argument `x` of `double` should be `tensor[f32; _, 2]`, but this is `str`
 --> double.efe:7:18
  |
7 |     print(double(names));
  |                  ^^^^^

error: mismatched types: argument `x` of `double` should be `tensor[f32; 1, 2]`, but this is `tensor[f32; 1, 3]`
 --> double.efe:8:18
  |
8 |     print(double([[1.0, 2.0, 3.0]]));
  |                  ^^^^^^^^^^^^^^^^^

double.efe: 2 errors
```

"Should be … but this is …" always has the same order: first what the place needs, and then what you gave it. In the second
message, compare the two types from left to right. The first difference is `2` and `3`, the number of columns.

## Errors while the program runs

Some mistakes only show when the program runs. Then the message starts with `runtime error`. Save this as `last.efe`:

```efe
fn pick(marks: tensor[f32; _], place: i64) -> f32 {
    marks[place]
}

fn main() {
    let marks = [7.0, 8.0, 9.0];
    print("first", pick(marks, 0));
    print("last", pick(marks, 3));
}
```

```text
first 7.0
runtime error: index 3 is out of range for dimension 0 of size 3
 --> last.efe:2:5
  |
2 |     marks[place]
  |     ^^^^^^^^^^^^
  = note: called from last.efe:8:19
```

The first line was printed, because the program had already started. Then it stopped in `pick`.

**`= note: called from …`** shows the way there: line 8 called `pick`, with a wrong number. That is often the more useful place. A
tensor with 3 numbers has the places 0, 1 and 2, so the fix is `pick(marks, 2)`.

## What to do with a message

1. Read the first line, and look at the marked place.
2. Read the `help`, if there is one.
3. Fix that one, and run `efe check` again.
4. For a `runtime error`, print the values that go into the marked line.

If a message says `internal error`, the mistake is in Efe and not in your program. Please
[report it](https://github.com/mertefesensoy/efe/issues/new/choose), with the program.

## In short

| You see | It means |
|---|---|
| `error:` | Found while checking. The program didn't start. |
| `runtime error:` | Found while running. Everything above it was already done. |
| `--> file.efe:2:13` | File, line and character |
| `[2, 3] @ [2, 3]: 3 ≠ 2` | Two shapes, and the two sizes that don't fit |
| `= help:` | How to fix it |
| `= note: called from` | Which line called this function |
