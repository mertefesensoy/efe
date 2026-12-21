# Repeated integer keys in move analysis

This follow-up to decision 190 covers the owner’s list and map cases.

```efe
xs[i % 100] = push(xs[i % 100], i);
m[i % 100] = push(get_or(m, i % 100, []), i);
xs[(i + 1) % n] = push(xs[(i + 1) % n], i);
xs[i & 7] = push(xs[i & 7], i);
m[i % 10 + 1] = push(get_or(m, i % 10 + 1, []), i);
```

The two occurrences of `i % 100` lower to different SSA values. Previously,
the move analysis treated them as different keys and shared the bucket with
`push`. Each append then copied the growing bucket. With a fixed number of
buckets, the total work grew quadratically in the number of appends.

During the forward pass that versions local reads, the analysis interns
scalar integer `+`, `-`, `*`, `/`, `%`, `&`, `|`, `^`, `<<`, `>>` and unary
minus. It uses the operation, concrete result dtype, and the type and identity
of each operand in order. Shift counts can have a different integer dtype,
including a weak integer literal. Identical constants, the same SSA value,
and reads of one slot at one version already have the same identity, so a
remainder can reuse the identity assigned to `i + 1`. Distinct computed keys
still may alias. All existing requirements for moving a bucket apply.

Adaptive integer locals use the target dtype and operand identity for `adapt`.
Top-level integer constants use the global ID and use-site dtype for `global.get`.
An untyped global can adopt different types at different uses.

Each instruction still executes in the same order and performs its usual
checks. Tests cover every operator, different literals and operations, reversed
operands, mutable inputs, effectful calls, nested expressions, divide by zero,
overflow and out-of-range shifts. The moves fuzzer generates repeated list
indices and integer map keys, including expressions that may alias.

This analysis runs inside the interpreter. The match-checker PR must land
before the freeze candidate's goldens are generated. The move analysis and
directory-listing cache can proceed independently of that candidate.

## Owner's Linux review of `c84260a`

- 1,023 release and 1,022 debug tests passed. The moves fuzzer ran 100,000
  programs and the boundary fuzzer ran 50,000 on fresh seeds with no difference.
- For `xs[i % 10]`, 80,000 string pushes took 3.59 s on main and 0.09 s on
  the reviewed revision. The owner verified linear scaling.
- The first revision interned only `%`. These three cases still copied
  growing buckets. A single named key took 0.05 s at 40,000 steps and 0.09 s
  at 80,000 steps in the comparison.

| Repeated key | 40,000 steps | 80,000 steps |
|---|---:|---:|
| `xs[(i + 1) % n]` | 0.97 s | 3.74 s |
| `xs[i & 7]` | 1.14 s | 4.56 s |
| `m[i % 10 + 1]` through `get_or` | 0.97 s | 3.67 s |

## Windows release measurements at `c84260a`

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

## Windows verification at `c84260a`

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

## Windows verification of the full operator set

The three added fixtures push integers and print the total number of items.
Moves on and off produced identical totals. Times are medians of three runs
per mode in alternating pairs, including lowering. The copy counter covers
both containers and their buckets.

| Repeated key | Steps | Moves on | Moves off | Copies on | Copies off |
|---|---:|---:|---:|---:|---:|
| `xs[(i + 1) % n]` | 40,000 | 0.0863 s | 0.1932 s | 0 | 80,010 |
| `xs[(i + 1) % n]` | 80,000 | 0.1629 s | 0.4821 s | 0 | 160,010 |
| `xs[i & 7]` | 40,000 | 0.0485 s | 0.1745 s | 0 | 80,008 |
| `xs[i & 7]` | 80,000 | 0.1001 s | 0.4731 s | 0 | 160,008 |
| `m[i % 10 + 1]` | 40,000 | 0.1145 s | 0.2914 s | 0 | 80,000 |
| `m[i % 10 + 1]` | 80,000 | 0.2721 s | 0.7420 s | 0 | 160,000 |

- All 1,025 workspace release tests passed. The follow-up check with
  shifts of the same literal at different widths passed in release too.
- The moves fuzzer ran 5,000 programs at seed `2026122103` and printed
  identical output with moves on and off in every case.
- The boundary fuzzer ran 5,000 programs at seed `2026122104`. Of those,
  3,021 ran identically and 1,979 failed at the corresponding boundary.

## Owner's Linux review of `4d7bcc6`

- 1,024 release tests passed. The moves fuzzer ran 100,000 programs at seed
  `27271` with no difference. The three previously reported expressions,
  unary minus and shifts all scaled linearly.
- An untyped local `let n = 10;` still took 1.07 s at 40,000 string appends
  and 4.67 s at 80,000. The separately lowered `adapt` instructions had
  distinct SSA values. A top-level `let N = 10;` or `let N: i64 = 10;`
  took about 1.1 s and 4.5 s because each use lowered to a fresh `global.get`.
- The copy-count and scaling tests now cover all three constant forms, and
  the moves fuzzer generates them as list indices.

## Windows verification of constant operands

All 1,025 workspace release tests passed. The fixtures below push strings
and print the total bucket lengths. Both modes produced identical totals.
Times include lowering and are medians of three runs per mode.

| Divisor | Appends | Moves on | Moves off | Copies on | Copies off |
|---|---:|---:|---:|---:|---:|
| Untyped local | 40,000 | 0.0918 s | 1.1051 s | 0 | 80,010 |
| Untyped local | 80,000 | 0.1896 s | 4.4765 s | 0 | 160,010 |
| Untyped global | 40,000 | 0.0954 s | 1.0914 s | 0 | 80,010 |
| Untyped global | 80,000 | 0.2015 s | 4.4359 s | 0 | 160,010 |
| Typed global | 40,000 | 0.0892 s | 1.1648 s | 0 | 80,010 |
| Typed global | 80,000 | 0.1879 s | 4.4175 s | 0 | 160,010 |

The owner verified the merged `062380d` on Linux. Each constant form scaled
from 0.08 s at 40,000 string appends to 0.16 s at 80,000.

## Open follow-up

Recognize repeatable string-key construction from `str(k)`, f-strings and
concatenation. Use this case when adding the regression test.

```efe
g[str(k)] = push(get_or(g, str(k), []), v);
```
