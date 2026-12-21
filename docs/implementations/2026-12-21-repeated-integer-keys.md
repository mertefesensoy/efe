# Repeated integer keys in move analysis

This follow-up to decision 190 covers the owner’s list and map cases.

```efe
xs[i % 100] = push(xs[i % 100], i);
m[i % 100] = push(get_or(m, i % 100, []), i);
```

The two occurrences of `i % 100` lower to different SSA values. Previously,
the move analysis treated them as different keys and shared the bucket with
`push`. Each append then copied the growing bucket. With a fixed number of
buckets, the total work grew quadratically in the number of appends.

During the forward pass that versions local reads, the analysis interns a
scalar integer remainder by its concrete type and the identities of its
ordered operands. Both operands must have the result’s concrete scalar
integer type. Identical constants, the same SSA value, and reads of one
slot at one version already have the same identity. Nested remainders can
reuse the identity of a remainder computed earlier. Distinct computed keys
still may alias. All existing requirements for moving a bucket apply.

Both remainder instructions still execute in the same order and perform their
usual checks. Tests cover different literals, reversed operands, a mutable
operand changed between evaluations, calls with observable effects, nested
remainders and division by zero. The moves fuzzer generates repeated list
indices and integer map keys, including expressions that may alias.

## Windows release measurements

Each fixture groups appends into 100 buckets and prints the sum of the
bucket lengths. Moves on and off printed the same totals. Times are medians
of three runs per mode in alternating pairs, including lowering, with other
local checks running. The counter measures all copy-on-write copies, so
the moves-off counts include container copies as well as bucket copies.

| Container | Appends | Moves on | Moves off | Copies on | Copies off |
|---|---:|---:|---:|---:|---:|
| List | 100,000 | 0.472 s | 1.294 s | 0 | 200,100 |
| List | 200,000 | 0.915 s | 3.103 s | 0 | 400,100 |
| List | 400,000 | 1.404 s | 9.524 s | 0 | 800,100 |
| Map | 100,000 | 0.615 s | 4.872 s | 0 | 200,000 |
| Map | 200,000 | 0.851 s | 4.586 s | 0 | 400,000 |
| Map | 400,000 | 1.482 s | 11.132 s | 0 | 800,000 |

The moves-off map timings varied under concurrent load. With moves on,
both fixtures completed 400,000 appends in under 1.5 s and made zero copies
at every size. The regression suite checks the copy count and checks the
10,000 to 40,000 step timing ratio for both shapes.

## Verification

- All 1,024 workspace release tests passed on Windows.
- The concurrent Windows debug run passed 1,021 tests. Two existing timing
  checks missed their thresholds. `typed_inserts_cost_what_inserts_cost` and
  the mutable-index list case in `every_shape_takes_linear_time` passed when
  rerun individually, covering all 1,023 debug tests.
- The release moves fuzzer at seed `2026122101` produced 5,000 programs.
  All lowered and printed identical output with moves on and off.
- The release boundary fuzzer at seed `2026122102` produced 5,000 programs.
  Of those, 2,984 ran the same. The other 2,016 failed to compile in typed
  form and failed at the corresponding runtime boundary in untyped form.
- `cargo fmt --all --check` and workspace Clippy with `-D warnings` passed.

## Open follow-up

Recognize repeatable string-key construction from `str(k)`, f-strings and
concatenation. Use this case when adding the regression test.

```efe
g[str(k)] = push(get_or(g, str(k), []), v);
```
