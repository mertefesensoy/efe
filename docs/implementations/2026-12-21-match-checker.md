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
