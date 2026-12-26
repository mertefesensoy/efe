# Layers

A model is made of layers. A layer holds the numbers that the model learns, and the function that uses them. On this page you
build two layers, and put them together.

## One layer

This layer takes rows of 3 numbers, and makes rows of 2 numbers out of them:

```efe
layer Dense {
    param W: tensor[f32; 3, 2] = [[1.0, -1.0], [0.5, 0.5], [-2.0, 1.0]];
    param b: tensor[f32; 2] = [0.25, 0.0];

    fn forward(self, x: tensor[f32; N, 3]) -> tensor[f32; N, 2] {
        x @ self.W + self.b
    }
}

fn main() {
    let x = [[1.0, 2.0, 0.5], [0.0, -1.0, 2.0]];

    let dense = Dense();
    print(dense.forward(x));
    print("b is", dense.b);

    let other = Dense(b: [10.0, 20.0]);
    print(other.forward(x));
}
```

```text
[[1.25, 0.5], [-4.25, 1.5]]
b is [0.25, 0.0]
[[11.0, 20.5], [5.5, 21.5]]
```

- **`param`** is a tensor that belongs to the layer. After the `=` stands the value that it starts with. Training will change it.
- **`fn forward(self, …)`** is a function of the layer. `self` is the layer itself, so `self.W` is its `W`.
- **`Dense()`** builds the layer with its starting values. `Dense(b: …)` gives one of them another value.
- **`dense.forward(x)`** calls the function, and `dense.b` reads a `param`.

The shapes follow the rule for `@`: `[N, 3] @ [3, 2]` gives `[N, 2]`, for any number of rows `N`. `self.b` is one row of 2
numbers, and `+` adds it to each row.

## Start with random numbers

A real model has too many numbers to write them down, so it starts with random ones. `normal(3, 4, std: 0.5)` makes a tensor of 3
rows and 4 columns with random numbers around 0. Most of them lie between -0.5 and 0.5. `zeros(4)` makes 4 zeros, and `ones(3, 2)` a table of ones.

## Layers in a layer

Save this as `model.efe`:

```efe
let INPUTS = 3;
let HIDDEN = 4;

layer Hidden {
    param W: tensor[f32; INPUTS, HIDDEN] = normal(INPUTS, HIDDEN, std: 0.5);
    param b: tensor[f32; HIDDEN] = zeros(HIDDEN);

    fn forward(self, x: tensor[f32; N, INPUTS]) -> tensor[f32; N, HIDDEN] {
        relu(x @ self.W + self.b)
    }
}

layer Output {
    param W: tensor[f32; HIDDEN, 1] = normal(HIDDEN, 1, std: 0.5);

    fn forward(self, x: tensor[f32; N, HIDDEN]) -> tensor[f32; N, 1] {
        x @ self.W
    }
}

layer Model {
    param hidden: Hidden = Hidden();
    param output: Output = Output();

    fn forward(self, x: tensor[f32; N, INPUTS]) -> tensor[f32; N, 1] {
        self.output.forward(self.hidden.forward(x))
    }
}

fn main() {
    let model = Model();
    let y = model.forward([[1.0, 2.0, 0.5], [0.0, -1.0, 2.0]]);
    print("rows", len(y), "columns", len(y, axis: 1));
    print("b of the hidden layer", model.hidden.b);
}
```

```text
rows 2 columns 1
b of the hidden layer [0.0, 0.0, 0.0, 0.0]
```

- **`let INPUTS = 3;`** stands outside every function. The whole file can use it, also as a size in a type.
- **`relu`** replaces every number below 0 with 0. Without such a step between them, two layers could do no more than one.
- **`Model`** holds the other two as its `param`s, and gives the result of the first to the second.

`normal` gives the same numbers each time you run the program. `efe run model.efe --seed 1` starts with other ones.

## Efe checks that the layers fit

In this shorter version, `Output` expects 3 numbers in a row, but `Hidden` gives 4. Save it as `mismatch.efe`:

```efe
let INPUTS = 3;
let HIDDEN = 4;

layer Hidden {
    param W: tensor[f32; INPUTS, HIDDEN] = normal(INPUTS, HIDDEN, std: 0.5);

    fn forward(self, x: tensor[f32; N, INPUTS]) -> tensor[f32; N, HIDDEN] {
        relu(x @ self.W)
    }
}

layer Output {
    param W: tensor[f32; INPUTS, 1] = normal(INPUTS, 1, std: 0.5);

    fn forward(self, x: tensor[f32; N, INPUTS]) -> tensor[f32; N, 1] {
        x @ self.W
    }
}

fn main() {
    let y = Hidden().forward([[1.0, 2.0, 0.5]]);
    print(Output().forward(y));
}
```

```text
error: mismatched types: argument `x` of `forward` should be `tensor[f32; 1, INPUTS]`, but this is `tensor[f32; 1, HIDDEN]`
  --> mismatch.efe:22:28
   |
22 |     print(Output().forward(y));
   |                            ^

mismatch.efe: 1 error
```

The error stands where the two layers meet, and names both sizes.

## Try it

1. In the first program, write `Dense(W: ones(3, 2))`, and guess the result before you run it.
2. Change `HIDDEN` to 8 in `model.efe`. Do you have to change anything else?
3. Add `print(y);` at the end of `main` in `model.efe`. Run it without `--seed`, and then with `--seed 1`.

## In short

| You want | You write |
|---|---|
| A layer | `layer Name { … }` |
| Numbers that it learns | `param W: tensor[f32; 3, 2] = zeros(3, 2);` |
| A function of the layer | `fn forward(self, x: …) -> … { … }` |
| To build it | `Name()` |
| Random numbers | `normal(3, 2, std: 0.5)` |
| A size with a name for the whole file | `let HIDDEN = 4;` outside every function |
