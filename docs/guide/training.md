# Training with `grad`

Training means: look how wrong a model is, change its numbers a little so that it gets less wrong, and repeat. `grad` tells you
in which direction to change them. On this page you train a model with two numbers.

## What a gradient is

```efe
fn slope(x: f32) -> f32 {
    let y = x * x;
    grad(y, wrt: x)
}

fn main() {
    print(slope(3.0), slope(-1.0));
}
```

```text
6.0 -2.0
```

`grad(y, wrt: x)` asks: if `x` grows a little, how fast does `y` change? ("wrt" is short for "with respect to".) At `x = 3`, `y`
grows 6 times as fast as `x`. At `x = -1`, it falls twice as fast as `x` grows.

So if you want a smaller `y`, move `x` against the gradient. That is all that training does.

## Train a line

Here are four points: `x` is 0, 1, 2, 3, and `y` is 1, 3, 5, 7. The rule behind them is `y = 2 * x + 1`. The model doesn't know
that. It starts with two zeros, and has to find the `2` and the `1`:

```efe
layer Line {
    param W: tensor[f32; 1, 1] = [[0.0]];
    param b: tensor[f32; 1] = [0.0];

    fn forward(self, x: tensor[f32; N, 1]) -> tensor[f32; N, 1] {
        x @ self.W + self.b
    }
}

fn loss_of(line: Line, x: tensor[f32; N, 1], y: tensor[f32; N, 1]) -> f32 {
    mean((line.forward(x) - y) ** 2.0)
}

fn step(line: Line, x: tensor[f32; N, 1], y: tensor[f32; N, 1]) -> Line {
    let loss = loss_of(line, x, y);
    line - 0.05 * grad(loss, wrt: line)
}

fn main() {
    let x: tensor[f32; 4, 1] = [[0.0], [1.0], [2.0], [3.0]];
    let y: tensor[f32; 4, 1] = [[1.0], [3.0], [5.0], [7.0]];

    let mut line = Line();
    for i in 0..101 {
        if i % 20 == 0 {
            print(f"step {i}: loss {loss_of(line, x, y):.5}");
        }
        line = step(line, x, y);
    }
    print(f"y = {line.W[0, 0]:.2} * x + {line.b[0]:.2}");
}
```

```text
step 0: loss 21.00000
step 20: loss 0.00029
step 40: loss 0.00009
step 60: loss 0.00003
step 80: loss 0.00001
step 100: loss 0.00000
y = 2.00 * x + 1.00
```

It found both numbers. This is how:

- **`loss_of`** says how wrong the model is, in one number. For each point it takes the difference between the model's answer
  and the right one, squares it, and then takes the mean of all four. If every answer is right, the loss is 0.
- **`grad(loss, wrt: line)`** is a `Line` too. It holds the gradient for each `param` of the model, here for `W` and `b`.
- **`line - 0.05 * …`** moves every number a little against its gradient, and gives back a new `Line`. The `0.05` is the
  learning rate. If it's too small, training takes long. If it's too big, the loss grows instead.
- **`main`** repeats the step 101 times, and prints every 20th loss. `{…:.5}` in a text shows five decimals.

A real model has thousands of numbers or more, but the step stays the same line.

## Where `grad` may stand

`grad` belongs in a function that gets the model as a parameter, as `step` does. In `main`, where `line` is a variable, Efe refuses
it. Save this as `local.efe`:

```efe
layer Line {
    param W: tensor[f32; 1, 1] = [[2.0]];
}

fn main() {
    let line = Line();
    let loss = sum(line.W .* line.W);
    print(grad(loss, wrt: line));
}
```

```text
error: `grad` is taken with respect to a parameter of this function, or a field or member of one, but `line` is a local
 --> local.efe:8:27
  |
8 |     print(grad(loss, wrt: line));
  |                           ^^^^
  = help: move the step into a function that takes the model as a parameter, and take `grad` there, as `train_step` does in `examples/tiny_transformer.efe`

local.efe: 1 error
```

The reason: Efe remembers the steps of a calculation from the start of a function until it returns, and `grad` walks them
backwards. So everything that belongs to the loss has to happen in that call.

## A bigger one

[`learn.efe`](../../examples/learn.efe) is the program from the demo in the README. It learns four numbers from 64 random rows, and
you can read all of it now. [`mnist_mlp.efe`](../../examples/mnist_mlp.efe) learns to read handwritten digits, and its step works
in the same way.

## Try it

1. Change the learning rate to `0.01`, and then to `0.3`. What happens to the loss?
2. Change the points to the rule `y = -x + 4`. How many steps does the model need to find it?
3. Give the model only the first two points, and more steps. Does it still find both numbers?

## In short

| You want | You write |
|---|---|
| How wrong the model is | `let loss = mean((model.forward(x) - y) ** 2.0);` |
| The gradient of every `param` | `grad(loss, wrt: model)` |
| One step of training | `model - 0.05 * grad(loss, wrt: model)` |
| To repeat it | `for i in 0..200 { model = step(model, x, y); }` |

The [reference](../reference.md#type-and-shape-checking) says what `wrt:` may name.
