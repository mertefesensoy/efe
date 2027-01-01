# The interpreter computes with Efe's own math functions

- **Date:** 2027-01-01
- **Status:** planned
- **Scope:** `crates/efe_check/src/math.rs`, `crates/efe_interp`, `crates/efe_check/src/consts.rs`

Row 16 of [the order](../self-hosting/compiler.md#the-order-of-the-pull-requests).

## 1. Problem / Motivation

The interpreter takes `exp`, `log`, `sin`, `cos`, `tanh` and `**` on floats from the platform's math library. Its last bits
depend on the system: `4117.0_f32 ** 2.0` is 16949690 on Windows and 16949688 on Linux. Native programs will use the functions in
`runtime/math/`, written in Efe. They are compared with the interpreter byte for byte, so both have to compute the same bits.

## The plan

1. `crates/efe_check/src/math.rs`: a port of `runtime/math/` to Rust, line by line, with the same tables. It is in `efe_check`,
   because the checker computes `**` between constants, and the interpreter depends on that crate already.
2. Everything that a program can reach uses it: the five functions, `**`, `softmax`, `gelu`, `sigmoid`, `cross_entropy`, `normal`,
   `sample`, the gradients, and the checker's constants.
3. `crates/efe_interp/tests/own_math.rs`: the same bits as the Efe files, which the interpreter itself runs.
4. All 2^32 arguments of `f32`: the hashes of the results have to be those of the record of the Efe functions.
5. Every printed number that changes: old, new, and the exact result, from Python with whole numbers.
6. The time of the training examples, before and after, on one runner.
