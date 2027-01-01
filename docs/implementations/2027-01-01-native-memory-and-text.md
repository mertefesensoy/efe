# Native code: memory and text

- **Date:** 2027-01-01
- **Status:** steps 1 and 2 of 5 are implemented, steps 3 to 5 are planned
- **Scope:** `compiler/backend/`, `runtime/`, `crates/efe_cli/src/toolchain.rs`, the tests of the backend

## 1. Problem / Motivation

Native programs know a `str` only as a constant. A text that a program makes needs memory, and somebody has to give it
back. [`backend.md`](../self-hosting/backend.md) says how: each object counts its holders (section 6), and section 12 has five
steps for increment 3:

1. The runtime's objects: the allocator, the counts, and the functions for texts.
2. Who holds what, at every op of a function.
3. Texts that live: `str` in every home, `+`, `len`, `index`, slices, comparisons, patterns.
4. `format`, `str(…)`, `parse`, and `to_bits` of narrow floats.
5. Ranges with an object, and the console.

## 2. What Changed

| File | Change |
|------|--------|
| `runtime/`, `compiler/backend/count.efe`, `calls.efe` | Step 1: what [the record of the runtime](2027-01-01-runtime-floats-and-texts.md) describes is now in every build. |
| `compiler/backend/operands.efe` | New. For each op its operands, and whether the op takes or borrows each one. |
| `compiler/backend/hold.efe` | New. The steps of a function: how each op gets its operands, and what is dropped where. |
| `compiler/backend/body.efe`, `state.efe` | A function of the program gets its steps. So far nothing is printed from them. |
| `compiler/backend/facts.efe` | It takes the operands of an op from `operands.efe`, and has no list of its own. |
| `crates/efe_cli/src/toolchain.rs` | The list of the compiler's files has the two new ones. |
| `crates/efe_cli/tests/backend_common/steps.rs` | New. The checker of the steps. |
| `crates/efe_cli/tests/backend_text_holds.rs`, `backend_files/holds.*`, `tools/steps.efe` | New. The tests of the steps. |

## 3. Implementation Approach

**A root** is a value or a variable whose home may hold an object. At each point of a function some roots are **held**: those
that a path from there still reads. All ways into a point leave the same roots full, so no flag at run time says whether a home
is full.

`operands.row(module, b, kind)` gives the operands of an op in the order of its line in the IR. It is a `match` over all ops and
all built-ins, without an arm `_`. So an op without a row is an error of the type checker.

`hold.plan(module, b, params)` gives the steps of a function:

- `ways`: for each operand `Borrow`, `Copy` (one count more), `Move` (the home is empty from then on), or `Plain` (no count).
- `after`: what is dropped once the op has stored its result.
- `enter`: what is dropped on the way into a region.
- `leave`: what is dropped on the way out of a loop, or past the region of an `and_then` or `or_else`.
- `before`: the range object of a `for`, dropped once the loop has its bounds.
- `unset`: a variable that a path may read before anything fills it. The type checker refuses such a program, but an IR file may
  have one. The backend refuses it then, because it would take the bits of an empty home for an address.

Two passes find this. The first goes from the innermost regions outwards, and says of each region what it reads before it
fills it, what every way through it fills, and whether a way leads to its end. The second goes inwards. At each op it
knows what is held after it, and from that follow the steps.

## 4. Mathematical / Statistical Details

For a region with the reads `R` and the fills `F`, and the set `E` that is held behind it, the set that is held before it is
`R ∪ (E \ F)`, or `R` alone if no way leads to its end. Of two regions of which one runs, `R` is the union and `F` the
intersection. One that never comes to its end doesn't count for `F`.

**A loop needs no repetition until nothing changes.** Before a pass of a `for`, what is held is
`H = E ∪ (R_body \ {item}) ∪ {list}`. A pass leads back to the same point, so it needs `R_body ∪ (H \ F_body)` before it, and that
is a subset of `H` (and of the item). So the first `H` is the result already. The same holds for a `while`, with the test and the
body one after the other.

## 5. Design Decisions

- **The steps are data, and not printed at once.** So a checker can read them, and a test can damage them.
- **The checker is in Rust and reads the IR's text itself.** It has its own copy of the table of taken operands, and doesn't know
  the held sets. So one mistake would have to be in both.
- **The result of a `const` has no steps.** Its count is 0 and never changes, so a `keep` or a `drop` would do nothing. Once it is
  in a variable or an argument, it is treated like any other text.
- **A range that only a loop, a `print`, a `match` or a slice reads has no steps either,** because it has no object.
- **The left side of an `and_then` or an `or_else` is dropped on each of its two ways,** always after the result has its home.
  Past the region the result is the left side's `bool`, so that is taken out first. Through the region the left side is held up to
  the `yield`, since the result is made of both. The model of the rules drops it there before the result has its home. That
  hides nothing for increment 3: both ops are refused until increment 7, because the checker makes them only for `unknown`. A
  line in `covered.efe` says that they have to be run with real counts then.

## 6. Verification

`cargo test --release -p efe_cli --test backend_text_holds -- --include-ignored`

- `nothing_is_left_or_dropped_twice` goes every way through each function of the IR files of the seed's tests, the examples and the
  programs of the backend's tests. Then it makes one mistake after the other in the steps (a drop left out, a drop too many, a drop
  before the op's result, a move in place of a copy or the other way round, a move in place of a borrow), and the checker has to notice each one.
- `the_compiler_s_own_functions` does the first part with the whole compiler.
- `the_steps_of_each_rule` has the steps of one small function for each rule, in `holds.txt`.
- `a_variable_that_is_read_before_it_is_set` changes an IR by hand, and the backend refuses it.

**Results of step 2** (commit 2cac4bb):

- All tests pass on both systems ([run 53179929048](https://github.com/mertefesensoy/efe/actions/runs/53179929048)): 1,561 on
  Linux, and 77 and 76 on Windows.
- Each of 29 planted faults in `hold.efe`, `operands.efe` and `body.efe` makes a test of `backend_text_holds` fail
  ([run 53179168652](https://github.com/mertefesensoy/efe/actions/runs/53179168652)). Among them are the left side of an
  `and_then` that is dropped before the region, before the result has its home, not at all past the region or through it, and
  twice through it. Two of the 29 show only in one place: a binding that nothing reads, only in the compiler's own functions,
  and a loop that holds a range in the frame, only in `holds.txt`.
