# Examples

These programs are in the folder [`examples/`](../examples). Install Efe first, as in [Get started](../README.md#get-started),
and run them from the folder that has `examples` in it.

| Example | What it shows | Time | Data |
|---|---|---|---|
| [`hello.efe`](../examples/hello.efe) | A first layer, a loop and `print` | Under a second | None |
| [`learn.efe`](../examples/learn.efe) | A model that learns four numbers | Under a second | None |
| [`strings.efe`](../examples/strings.efe) | Text, tables and bits | Under a second | None |
| [`enums.efe`](../examples/enums.efe) | A small calculator, with enums and `match` | Under a second | None |
| [`primes.efe`](../examples/primes.efe) | Prime numbers, with a loop inside a loop | Under a second | None |
| [`mnist_mlp.efe`](../examples/mnist_mlp.efe) | A network that reads handwritten digits | About 12 seconds | [MNIST](reference.md#training-on-mnist), 11 MB |
| [`tiny_transformer.efe`](../examples/tiny_transformer.efe) | A transformer that writes text | About 7 minutes | [Tiny Shakespeare](reference.md#training-on-tiny-shakespeare), 1 MB |

The times are from one laptop with an Intel Core i7-13650HX and Windows 11, with nothing else running. They depend a lot
on the processor, and on which of its cores the system chooses: tied to one of the fast cores, `mnist_mlp.efe` took 6 seconds
and not 12.

In version 0.1.0 the last digits of a number can differ between systems, because it uses each system's own functions for `exp`, `log`,
`**` and a few others. Since then these functions are Efe's own, and every system prints the same digits: the ones below. The demo in
the README was recorded on Linux before that, so its last two losses end in other digits: `7.326792e-6` and `2.7830931e-6`.

## hello.efe

One layer with fixed numbers, its result for two rows, and a function that counts the numbers above zero.

```sh
efe run examples/hello.efe
```

```text
y [[1.25, 0.5], [0.0, 1.5]]
sum 3.25 mean: 0.8125 positive: 3
```

## learn.efe

The demo from the README, in 21 lines. The right numbers are 2, -1, 0.5 and 3. The model starts with four zeros, sees 64 random
rows, and comes close to them in 16 steps. [Training with `grad`](guide/training.md) explains how.

```sh
efe run examples/learn.efe
```

```text
loss 16.822577
loss 4.5093226
loss 1.3753115
loss 0.4570378
loss 0.15939851
loss 0.05700181
loss 0.020648453
loss 0.0075333887
loss 0.0027613863
loss 0.0010160744
loss 0.00037527975
loss 0.0001391797
loss 5.1862244e-5
loss 1.9430752e-5
loss 7.3267915e-6
loss 2.783093e-6
learned [[2.0000741, -1.0001956, 0.4997132, 2.9989958]]
```

## strings.efe

Counts the words of a sentence, prints them as a table, and packs three numbers into the bits of one.

```sh
efe run examples/strings.efe
```

```text
18 words in 84 bytes
Şensoy: 7 bytes, 6 characters, from byte 2: ensoy
word       count    share
-------------------------
to             3    16.7%
be             2    11.1%
the            2    11.1%
question       1     5.6%
mind           1     5.6%
word ae20fffe = 10101110001000001111111111111110
opcode 43, register 17, immediate 65534
immediate as signed: -2
round trip: true
text and back: -41 0.1
```

## enums.efe

Reads formulas such as `12 * (3 + 4) - 5`, and calculates them. A formula that makes no sense gets an error that says why. The
first formula looks like this:

```sh
efe run examples/enums.efe
```

```text
input:  12 * (3 + 4) - 5
tokens: 12 `*` `(` 3 `+` 4 `)` `-` 5
tree:   (- (* 12 (+ 3 4)) 5)
value:  79
…
```

## primes.efe

Finds the prime numbers below 10,000, by trying to divide each number by smaller ones.

```sh
efe run examples/primes.efe
```

```text
prime 2
prime 3
prime 5
prime 7
prime 11
primes below 10000 are 1229 and the largest is 9973
```

`efe build` can make a Windows program of it, in version 0.1.0 and on `main`. It can do that for few programs so far. That takes about 2 seconds:

```sh
efe build examples/primes.efe
```

It writes `primes.exe` into the current folder, on Linux and macOS too. On Windows, `.\primes.exe` runs it and prints the same.
[Native programs](reference.md#native-programs) in the reference says what `efe build` covers.

## mnist_mlp.efe

Learns to read handwritten digits from 60,000 small pictures, and then tries 10,000 others. It reads about 95% of them correctly.
[Download MNIST](reference.md#training-on-mnist) into the folder `data` first.

```sh
efe run examples/mnist_mlp.efe
```

These are the lines with its share of right answers:

```text
before training test_accuracy: 0.1082
epoch 1 test_accuracy: 0.9215
epoch 2 test_accuracy: 0.9392
epoch 3 test_accuracy: 0.9495
```

## tiny_transformer.efe

Learns from a megabyte of Shakespeare's plays which letter comes next, and then writes a passage of its own, letter by letter.
[Download Tiny Shakespeare](reference.md#training-on-tiny-shakespeare) into the folder `data` first.

```sh
efe run examples/tiny_transformer.efe
```

It is a very small model, so don't expect a new play. It has picked up the look of one: names in capitals, a colon, short lines,
and some real words between many invented ones. This is a part of what it wrote on the laptop above:

```text
COPENTIXERSS:
'Comitisy, you, nothat, lothat buth, ant leman to to my no steall worese of me or dron walll cold crown iren fore ath tho takety noth's lik nothink
peay conpe's we inst ire browhall halllony Romallannd not ire day know willl,
What seed hise and fromenleaty
Ou to maden to my ant to thiman:
```

With `let QUICK = true;` at the top of the file, it trains only a tenth as long, and writes a shorter and worse passage.
