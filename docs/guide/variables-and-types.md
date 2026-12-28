# Variables and types

A variable gives a value a name. A type says what kind of value it is. On this page you use both, and calculate with numbers.

## Give a value a name

```efe
fn main() {
    let name = "Ada";
    let year: i64 = 1815;
    let height: f32 = 1.68;
    let known = true;

    print(name, year, height, known);
    print(f"{name} was born in {year}.");
}
```

```text
Ada 1815 1.68 true
Ada was born in 1815.
```

`let` makes a variable. After a `:` you can write its type. If you leave it out, as with `name`, Efe finds it from the value.

| Type | What it holds | Example |
|---|---|---|
| `i64` | A whole number | `1815` |
| `f32` | A number with decimals | `1.68` |
| `bool` | Yes or no | `true`, `false` |
| `str` | Text | `"Ada"` |

A text with an `f` before its quotes can hold values: Efe replaces `{name}` with what `name` holds.

There are more number types, such as `u8` for whole numbers from 0 to 255, and `f64` for more exact decimals. You can read about
them in the [reference](../reference.md#type-and-shape-checking).

## Change a variable

A variable keeps its value, unless you write `let mut`:

```efe
fn main() {
    let mut steps = 0;
    steps = steps + 1;
    steps = steps + 1;
    print("steps", steps);
}
```

```text
steps 2
```

Without `mut`, Efe refuses the change. Save this as `steps.efe`:

```efe
fn main() {
    let steps = 0;
    steps = steps + 1;
    print("steps", steps);
}
```

```text
error: can't assign to `steps`: it is not declared `let mut`
 --> steps.efe:3:5
  |
3 |     steps = steps + 1;
  |     ^^^^^
  = help: declare it with `let mut steps` to change it

steps.efe: 1 error
```

So when you read `let` without `mut`, you know that the value stays the same.

## Calculate

```efe
fn main() {
    print(7 + 2, 7 - 2, 7 * 2);
    print(7 / 2, 7 % 2, 7.0 / 2.0);
    print(2 ** 10);
    print(3 < 5, 3 == 5, 3 != 5);
    print(3 < 5 && 5 < 4, 3 < 5 || 5 < 4, !true);
}
```

```text
9 5 14
3 1 3.5
1024
true false true
false true false
```

- **`/`** of two whole numbers gives a whole number, and drops the rest: `7 / 2` is `3`. **`%`** gives that rest.
- **`**`** is "to the power of".
- **`==`** asks whether two values are equal, and **`!=`** whether they differ. A single `=` gives a variable its value.
- **`&&`** means "and", **`||`** means "or", and **`!`** means "not".

## Types don't mix

What do three tickets cost? Save this as `tickets.efe`:

```efe
fn main() {
    let count: i64 = 3;
    let price: f32 = 2.5;
    print(count * price);
}
```

```text
error: `*` needs one element type on both sides, but these are `i64` and `f32`
 --> tickets.efe:4:11
  |
4 |     print(count * price);
  |           ^^^^^^^^^^^^^
  = help: convert the integer: `f32(count)`

tickets.efe: 1 error
```

Efe never turns a whole number into one with decimals behind your back, but it tells you how to do it:

```efe
fn main() {
    let count: i64 = 3;
    let price: f32 = 2.5;
    print(f32(count) * price);
    print(price * 2);
}
```

```text
7.5
5.0
```

The last line works without `f32(…)`, because a number that you write out, such as `2`, has no fixed type yet. It takes the one
that fits. The same goes for `let count = 3;` without `: i64`.

## Try it

1. Change `year` to `"1815"`, with quotes, and leave `: i64` as it is. What does Efe say?
2. How many minutes does a week have? Print it with a text around it, as in `f"A week has {…} minutes."`.
3. Print `10 / 4`, `10 % 4` and `10.0 / 4.0`.

## In short

| You want | You write |
|---|---|
| A value with a name | `let x = 5;` |
| Its type written down | `let x: i64 = 5;` |
| A value that changes | `let mut x = 5;`, then `x = 6;` |
| Another number type | `f32(x)`, `i64(x)` |
| A value inside a text | `f"x is {x}"` |
