# Tensors and shapes

A tensor is a block of numbers: a row, a table, or a stack of tables. Models are made of them, so Efe has them built in. On
this page you make some, calculate with them, and let Efe find a mistake in their sizes.

## A table of numbers

Two students wrote three exams. Each student is a row, and each exam is a column. Save this as `marks.efe`:

```efe
fn main() {
    let marks: tensor[f32; 2, 3] = [[7.0, 8.0, 9.0], [4.0, 5.0, 6.0]];

    print("all", marks);
    print("rows", len(marks), "columns", len(marks, axis: 1));
    print("row 0", marks[0]);
    print("row 1, column 2", marks[1, 2]);
    print("column 0", marks[.., 0]);
    print("from column 1 on", marks[.., 1..]);
}
```

`efe run marks.efe` prints:

```text
all [[7.0, 8.0, 9.0], [4.0, 5.0, 6.0]]
rows 2 columns 3
row 0 [7.0, 8.0, 9.0]
row 1, column 2 6.0
column 0 [7.0, 4.0]
from column 1 on [[8.0, 9.0], [5.0, 6.0]]
```

The type `tensor[f32; 2, 3]` says two things. `f32` is the kind of number, here one with decimals. `2, 3` is the **shape**:
2 rows and 3 columns.

Counting starts at 0, so `marks[1, 2]` is the second row and the third column. `..` means "all of them", and `1..` means
"from 1 to the end".

## Calculate with tensors

```efe
fn main() {
    let marks: tensor[f32; 2, 3] = [[7.0, 8.0, 9.0], [4.0, 5.0, 6.0]];

    print("one more point", marks + 1.0);
    print("doubled", marks * 2.0);
    print("squared", marks .* marks);
    print("mean of everything", mean(marks));
    print("mean of each exam", mean(marks, axis: 0));
    print("mean of each student", mean(marks, axis: 1));
    print("turned over", marks.T);
}
```

```text
one more point [[8.0, 9.0, 10.0], [5.0, 6.0, 7.0]]
doubled [[14.0, 16.0, 18.0], [8.0, 10.0, 12.0]]
squared [[49.0, 64.0, 81.0], [16.0, 25.0, 36.0]]
mean of everything 6.5
mean of each exam [5.5, 6.5, 7.5]
mean of each student [8.0, 5.0]
turned over [[7.0, 4.0], [8.0, 5.0], [9.0, 6.0]]
```

- **`+` and `-`** go number by number.
- **`*`** multiplies a tensor by a single number. To multiply two tensors number by number, write **`.*`**.
- **`axis: 0`** goes down the rows, and leaves one number for each column. **`axis: 1`** goes along the columns, and leaves
  one number for each row.
- **`.T`** turns rows into columns, so the shape `2, 3` becomes `3, 2`.

## Multiply matrices, and give sizes a name

The last exam counts double: the weights are 0.25, 0.25 and 0.5. For each student you multiply each mark by its weight and add
the results. That is what **`@`**, the matrix product, does:

```efe
fn final_marks(marks: tensor[f32; S, E], weights: tensor[f32; E, 1]) -> tensor[f32; S, 1] {
    marks @ weights
}

fn main() {
    let weights = [[0.25], [0.25], [0.5]];

    print(final_marks([[7.0, 8.0, 9.0], [4.0, 5.0, 6.0]], weights));
    print(final_marks([[10.0, 10.0, 6.0]], weights));
}
```

```text
[[8.25], [5.25]]
[[8.0]]
```

`S` and `E` are names for sizes: any number of students, and any number of exams. The function works for two students and for
one. But `E` stands there twice, so there must be exactly as many weights as exams.

For `a @ b`, the last size of `a` must equal the first size of `b`. The rest is the shape of the result:

```text
[S, E] @ [E, 1]  gives  [S, 1]
```

## Let Efe find the mistake

It's easy to write the two sides in the wrong order. Save this as `mistake.efe`:

```efe
fn final_marks(marks: tensor[f32; S, E], weights: tensor[f32; E, 1]) -> tensor[f32; S, 1] {
    weights @ marks
}

fn main() {
    print(final_marks([[7.0, 8.0, 9.0]], [[0.25], [0.25], [0.5]]));
}
```

`efe check mistake.efe` reads the program without running it:

```text
error: matmul inner dimensions don't match
 --> mistake.efe:2:5
  |
2 |     weights @ marks
  |     ^^^^^^^^^^^^^^^ [E, 1] @ [S, E]: 1 ≠ S

mistake.efe: 1 error
```

Read the last line under the code from left to right: `weights` has the shape `[E, 1]`, `marks` has `[S, E]`, and the two sizes
in the middle, `1` and `S`, are not the same.

With only one student, as here, `weights @ marks` could even be calculated. But the result would be a table of 3 rows and
3 columns, and not a mark. Efe finds such a mistake before a wrong number can go unnoticed.

## Sizes have to fit

How far is each mark from that student's own mean? This looks right, but Efe refuses it. Save it as `distance.efe`:

```efe
fn main() {
    let marks: tensor[f32; 2, 3] = [[7.0, 8.0, 9.0], [4.0, 5.0, 6.0]];
    print(marks - mean(marks, axis: 1));
}
```

```text
error: the shapes of `-` don't match
 --> distance.efe:3:11
  |
3 |     print(marks - mean(marks, axis: 1));
  |           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^ [2, 3] - [2]: 3 ≠ 2
  = help: a lower-rank tensor must equal the other's last dimensions exactly

distance.efe: 1 error
```

The two means are a row of 2 numbers, and each row of `marks` has 3. So say what you want: `reshape` makes the means a column,
and `expand` repeats that column three times.

```efe
fn main() {
    let marks: tensor[f32; 2, 3] = [[7.0, 8.0, 9.0], [4.0, 5.0, 6.0]];
    let means = reshape(mean(marks, axis: 1), 2, 1);
    print(marks - expand(means, 2, 3));
}
```

```text
[[-1.0, 0.0, 1.0], [-1.0, 0.0, 1.0]]
```

Efe never stretches a size of 1 on its own. That would hide mistakes like the one above.

## Sizes that nobody knows yet

Sometimes a size only becomes known while the program runs, for example when a tensor comes from a file. Then you write `_`
in the type, which means "any size". Save this as `product.efe`:

```efe
fn product(a: tensor[f32; _, _], b: tensor[f32; _, _]) -> tensor[f32; _, _] {
    a @ b
}

fn main() {
    print(product([[1.0, 2.0, 3.0]], [[1.0, 2.0]]));
}
```

`efe check` accepts it, because the types don't say that `a` and `b` can't fit. `efe run` checks the sizes at the `@`, and
stops there:

```text
runtime error: matmul inner dimensions don't match: [1, 3] @ [1, 2]: 3 ≠ 1
 --> product.efe:2:5
  |
2 |     a @ b
  |     ^^^^^
  = note: called from product.efe:6:11
```

So give a size a number or a name wherever you can. With `a: tensor[f32; R, N]` and `b: tensor[f32; N, C]`, Efe finds this
mistake before the program runs.

## Try it

1. Add a third student to `marks.efe`. What does Efe say if you forget to change the `2` in the type?
2. In `final_marks`, call the function with only two weights, and read the error.
3. Print `marks @ marks.T`. Which shape do you expect?

## In short

| You want | You write |
|---|---|
| A type with a shape | `tensor[f32; 2, 3]` |
| One number, one row, one column | `x[1, 2]`, `x[1]`, `x[.., 2]` |
| Number by number | `x + y`, `x .* y` |
| The matrix product | `x @ y` |
| Rows and columns swapped | `x.T` |
| Another shape with the same numbers | `reshape(x, 3, 2)` |
| A size of 1 repeated | `expand(x, 2, 3)` |
| A size with a name | `fn f(x: tensor[f32; N, 3], y: tensor[f32; N])` |
| Any size, checked while running | `tensor[f32; _]` |

Every rule stands in the [reference](../reference.md#type-and-shape-checking).
