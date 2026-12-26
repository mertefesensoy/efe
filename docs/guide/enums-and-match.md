# Enums and `match`

Sometimes several values belong together, and sometimes a value is one of several kinds. For the first there is `struct`, and
for the second `enum`. `match` then does something else for each kind.

## Values that belong together

```efe
struct Book {
    title: str;
    pages: i64;
}

fn main() {
    let mut book = Book(title: "Emma", pages: 474);
    print(book.title, "has", book.pages, "pages");

    book.pages = 500;
    print(book);
}
```

```text
Emma has 474 pages
Book(title: "Emma", pages: 500)
```

You build a `struct` with the name of each field, and read a field with a dot.

## One of several kinds

A shape is a circle, or a rectangle, or nothing at all. Each kind needs other numbers:

```efe
enum Shape {
    Circle(radius: f32),
    Rect(width: f32, height: f32),
    Empty,
}

fn area(shape: Shape) -> f32 {
    match shape {
        Shape.Circle(radius) => 3.0 * radius * radius,
        Shape.Rect(width, height) => width * height,
        Shape.Empty => 0.0,
    }
}

fn main() {
    print(area(Shape.Circle(radius: 2.0)));
    print(area(Shape.Rect(width: 2.0, height: 4.5)));
    print(area(Shape.Empty));
}
```

```text
12.0
9.0
0.0
```

(To keep the numbers simple, this circle uses 3 and not 3.14159.)

`match` looks which kind the value is, takes the line for it, and gives you its fields by name. The result stands after the `=>`.

## Efe tells you what you forgot

Save this as `light.efe`:

```efe
enum Light { Red, Yellow, Green }

fn may_go(light: Light) -> bool {
    match light {
        Light.Red => false,
        Light.Green => true,
    }
}

fn main() {
    print(may_go(Light.Green));
}
```

```text
error: this `match` doesn't cover `Light.Yellow`
 --> light.efe:4:11
  |
4 |     match light {
  |           ^^^^^
  = help: add an arm for each, or `_ =>` for the rest

light.efe: 1 error
```

That helps most when a program grows. If you add a kind to an `enum`, Efe shows you every `match` that doesn't know it yet.

## Match numbers and texts

```efe
fn grade(points: i64) -> str {
    match points {
        90..101 => "very good",
        50..90 => "passed",
        0..50 => "not passed",
        _ => "not a result",
    }
}

fn is_weekend(day: str) -> bool {
    match day {
        "Saturday" | "Sunday" => true,
        _ => false,
    }
}

fn main() {
    print(grade(95), grade(50), grade(200));
    print(is_weekend("Sunday"), is_weekend("Monday"));
}
```

```text
very good passed not a result
true false
```

`50..90` takes the numbers from 50 to 89, as in a `for`. `|` means "or", and `_` takes everything that is left.

## A value that may be missing

Half of 7 isn't a whole number. A function can say so with `Option`, an `enum` that Efe brings along. It is either
`Option.Some`, with a value `v`, or `Option.None`:

```efe
fn half(n: i64) -> Option[i64] {
    if n % 2 == 0 {
        Option.Some(v: n / 2)
    } else {
        Option.None
    }
}

fn show(n: i64) {
    match half(n) {
        Option.Some(v) => print("half of", n, "is", v),
        Option.None => print(n, "has no whole half"),
    }
}

fn main() {
    show(8);
    show(7);
}
```

```text
half of 8 is 4
7 has no whole half
```

`Option[i64]` says that the value inside is an `i64`. Nobody can use it without asking first whether it's there.

## Try it

1. Add `Square(side: f32)` to `Shape`, and run the program before you change `area`. What does Efe say?
2. Repair `light.efe`.
3. Write a function `divide(a: i64, b: i64) -> Option[i64]` that gives `Option.None` if `b` is 0.

## In short

| You want | You write |
|---|---|
| Values that belong together | `struct Book { title: str; pages: i64; }` |
| One of several kinds | `enum Light { Red, Yellow, Green }` |
| A kind with fields | `Circle(radius: f32)` |
| To build one | `Shape.Circle(radius: 2.0)` |
| Something else for each kind | `match x { … => …, … => …, }` |
| Everything that is left | `_ => …` |
| A value that may be missing | `Option[i64]` |
