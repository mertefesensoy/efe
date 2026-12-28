# Functions

A function is a piece of a program with a name. You write it once, and use it wherever you need it. This page also shows how a
program decides something, and how it repeats something.

## Write one

```efe
fn area(width: f32, height: f32) -> f32 {
    width * height
}

fn greet(name: str) {
    print(f"Hello, {name}!");
}

fn main() {
    greet("Ada");
    print(area(3.0, 4.5));
    print(area(width: 3.0, height: 4.5));
}
```

```text
Hello, Ada!
13.5
13.5
```

- **`width: f32`** is something that the function needs, with its type.
- **`-> f32`** is the type of its result. `greet` has none, because it only prints.
- **`width * height`** is the last line, without a `;`. That is the result.
- When you use a function, you can write the names too, as in `area(width: 3.0, height: 4.5)`. That helps when there are several
  numbers.

A `;` after the last line is an easy mistake. Save this as `area.efe`:

```efe
fn area(width: f32, height: f32) -> f32 {
    width * height;
}

fn main() {
    print(area(3.0, 4.5));
}
```

```text
error: `area` returns `f32`, but its body ends without a value
 --> area.efe:1:41
  |
1 | fn area(width: f32, height: f32) -> f32 {
  |                                         ^
  = help: end the body with the value, without `;`

area.efe: 1 error
```

## Decide with `if`

```efe
fn sign(x: i64) -> str {
    if x < 0 {
        "below zero"
    } else if x == 0 {
        "zero"
    } else {
        "above zero"
    }
}

fn main() {
    print(sign(-5), sign(0), sign(12));
}
```

```text
below zero zero above zero
```

Only one of the three blocks runs, and its last line is the value of the whole `if`. If you don't need a value, you can leave
out the `else`.

## Repeat with `for`

```efe
fn sum_to(n: i64) -> i64 {
    let mut total = 0;
    for i in 1..n + 1 {
        total = total + i;
    }
    total
}

fn main() {
    for i in 0..3 {
        print("round", i);
    }
    print("1 to 10 make", sum_to(10));
}
```

```text
round 0
round 1
round 2
1 to 10 make 55
```

`0..3` counts 0, 1, 2. The end doesn't belong to it, so `1..n + 1` counts from 1 to `n`.

## Repeat with `while`

`while` repeats as long as something is true. This function asks how often you can halve a number:

```efe
fn halvings(start: i64) -> i64 {
    let mut n = start;
    let mut count = 0;
    while n > 1 {
        n = n / 2;
        count = count + 1;
    }
    count
}

fn first_square_above(limit: i64) -> i64 {
    for n in 0..limit + 2 {
        if n * n > limit {
            return n * n;
        }
    }
    0
}

fn main() {
    print(halvings(1000));
    print(first_square_above(50));
}
```

```text
9
64
```

`return` leaves a function at once, also from inside a loop. Efe has no `break` yet, so this is how you stop a loop early.

## Try it

1. Write a function `circle(radius: f32) -> f32` for the area of a circle: `3.14159 * radius * radius`.
2. Call `area(3.0)`, with one number missing, and read the error.
3. Print each number from 1 to 20 that you can divide by 3. `i % 3 == 0` helps.

## In short

| You want | You write |
|---|---|
| A function with a result | `fn half(x: f32) -> f32 { x / 2.0 }` |
| A function without one | `fn greet(name: str) { … }` |
| To decide | `if x > 0 { … } else { … }` |
| To count from 0 to 9 | `for i in 0..10 { … }` |
| To repeat while something is true | `while x > 1 { … }` |
| To leave a function early | `return x;` |
