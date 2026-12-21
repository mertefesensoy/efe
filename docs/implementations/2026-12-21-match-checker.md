# Typed pattern constants and incremental match coverage

Immutable scalar integers can supply pattern values and range bounds when
their initializers use known integer operands. The evaluator follows the
resolved binding and the checked dtype of each operation. It checks each
arithmetic result against that width, uses the integer shift and bit rules,
and records a failure for reporting if a pattern uses the binding. An
initializer evaluated at runtime still reports its error at runtime. The
existing weak-constant evaluator still supplies weak bindings.

For example, `let a: u8 = 1; let limit: u8 = (a + 9) * 2;` supplies the
bound `20`. With `let a: u8 = 250; let limit: u8 = (a + 9) - 4;`, a
pattern that names `limit` reports that `250 + 9` overflows `u8`. The
existing folded pattern values carry the result into the IR.

The integer coverage union is a sorted map of disjoint inclusive intervals.
A predecessor lookup finds whether the new alternative is covered. Insertion
merges only adjacent or overlapping intervals, and the same union supplies
exhaustiveness and gaps. When coverage calls for a diagnostic, the checker
scans the original alternatives in source order for the first single
pattern that contains the new range. The combined-coverage hint still
applies when several earlier patterns are needed.

## Windows release measurements

Each generated file matches an `i64` against distinct integer literals and
a final wildcard. Both executables checked the same files on the same
Windows machine. Each measurement starts a fresh CLI process. The baseline
at `062380d` ran once per input. The candidate column gives the median of
five runs after a warmup per input.

| Arm order | Arms | Baseline | Candidate |
|---|---:|---:|---:|
| Sorted | 20,000 | 3.788 s | 0.0457 s |
| Sorted | 40,000 | 13.816 s | 0.0701 s |
| Sorted | 80,000 | 71.772 s | 0.1172 s |
| Shuffled | 20,000 | 9.159 s | 0.0569 s |
| Shuffled | 40,000 | 42.315 s | 0.0871 s |
| Shuffled | 80,000 | 188.219 s | 0.1631 s |

The baseline and candidate emitted identical stdout, stderr and exit
status on 109 diagnostic fixtures at identical paths. The 247,673 stderr
bytes cover overlaps, adjacency, source-order witnesses, combined coverage,
wildcards, dtype boundaries and seeded mixtures of integer alternatives.

The release pattern and CLI module tests passed, including comparison with
runtime integer results and an unused-as-a-pattern initializer that still
fails at runtime. Workspace formatting and Clippy passed.

## Owner's Linux review

The owner reviewed this change at `007c828` on Linux, also merged with
`ebfe25c` (the directory-cache merge), and reported no findings.

- 1,030 release tests pass on the merged tree.
- 10,000 random integer matches give the same results and error messages
  as `062380d`. The 3,000 exhaustive matches run with identical output,
  and the 7,000 mixed matches produce byte-identical diagnostics.
- Coverage checking times on Linux:

| Arm order | Arms | `main` | This change |
|---|---:|---:|---:|
| Sorted | 20,000 | 2.98 s | 0.039 s |
| Sorted | 40,000 | not measured | 0.103 s |
| Sorted | 80,000 | not measured | 0.190 s |
| Sorted | 160,000 | not measured | 0.461 s |
| Shuffled | 20,000 | 13.38 s | 0.047 s |
| Shuffled | 40,000 | not measured | 0.138 s |
| Shuffled | 80,000 | not measured | 0.296 s |
| Shuffled | 160,000 | not measured | 0.647 s |

At 20,000 arms this change is about 76 times faster on sorted arms and 285
times faster on shuffled ones.

## TODOs

- **Module-qualified constants as patterns.** `c.BASE =>` reports
  "type c is not defined", and a range with module-qualified bounds does
  not parse. This has been true since G4, and this change does not alter
  it.
- **Unreachable arms on the error path.** On Linux, reporting 40,000
  unreachable arms takes 2.1 s. This is recorded only, not addressed here.
