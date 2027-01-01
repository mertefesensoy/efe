# Native code: memory and text

- **Date:** 2027-01-01
- **Status:** steps 1 to 4 of 5 are implemented, step 5 is written and not finished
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
| `compiler/backend/body.efe`, `state.efe` | A function of the program gets its steps. From step 3 on it prints them: a count before the op, and the drops behind it, on the way into a region, and on the way out of a loop. |
| `compiler/backend/count.efe` | Step 3: it prints every step that changes a count. For a test it has another encoding of counts, and the end of a program that looks for objects that are left. |
| `compiler/backend/texts.efe` | New, step 3. The code of `+`, comparisons, `len`, `index`, slices and patterns on a `str`. |
| `compiler/backend/formats.efe` | New, step 4. The code of `str(x)`, of each part of an f-string, and of `parse_…`. |
| `compiler/backend/specs.efe` | New, step 4. It reads a format spec. |
| `compiler/backend/ranges.efe`, `runtime/ranges.efe` | New, step 5. Ranges with an object: the code that makes and reads one, and the runtime's side. |
| `compiler/backend/flow.efe`, `state.efe`, `calls.efe`, `printing.efe`, `data.efe`, `runtime/free.efe` | Step 5: a loop takes its bounds from either kind of range, `raw.node` names the type node it wants, and a range's block is given back. |
| `compiler/backend/number.efe`, `convert.efe` | Step 4: the codes and the widths of the four narrow floats, for `parse` and `to_bits`. |
| `compiler/backend/data.efe` | Step 3: +8 of a constant text has the address of its type node. |
| `compiler/backend/facts.efe`, `covered.efe`, `globals.efe`, `program.efe` | Step 3: the ops on texts are covered, and a few lines that only somebody who writes IR by hand can make are refused. |
| `compiler/backend/facts.efe` | It takes the operands of an op from `operands.efe`, and has no list of its own. |
| `crates/efe_cli/src/toolchain.rs` | The list of the compiler's files has the two new ones. |
| `crates/efe_cli/tests/backend_common/steps.rs` | New. The checker of the steps. |
| `crates/efe_cli/tests/backend_text_holds.rs`, `backend_files/holds.*`, `tools/steps.efe` | New. The tests of the steps. |
| `crates/efe_cli/tests/backend_run_held.rs`, `backend_common/held.rs`, `backend_files/texts.*` | New, step 3. Programs with texts, by hand and at random. |
| `crates/efe_cli/tests/backend_run_formats.rs`, `backend_files/formats.*` | New, step 4. Each spec on each type, `parse` at its limits, and random ones. |
| `crates/efe_cli/tests/backend_run_ranges.rs`, `backend_files/ranges.*` | New, step 5. Ranges in variables, arms, globals and texts, with bounds of each type. |
| `crates/efe_cli/tests/backend_common/mod.rs`, `native.rs`, `tools/compile.efe` | Step 3: a program, or with `EFE_COUNTS=other` every program, gets the other encoding of counts. |
| `crates/efe_cli/tests/backend_common/scan.rs`, `planted.rs` | Step 3: a call of `rt.free.object` belongs behind a count that has become 0, and nowhere else. |
| `crates/efe_cli/tests/backend_run_check.rs` | Step 3: the test of the allocator drops the texts of its table and the table itself at the end, so that the check at exit finds none. All that it checked before is still there. |
| `compiler/backend/hold.efe`, `body.efe`, `crates/efe_cli/tests/backend_files/tools/problems.efe` | Step 4: a function with a drop behind a jump is refused, and its test. |
| `crates/efe_cli/src/native.rs`, `tests/build.rs`, `docs/reference.md`, `release/start/common.txt` | Step 4: `str` and f-strings are in the sentence that says what `efe build` covers. |
| `README*.md`, `crates/efe_cli/tests/docs.rs` | Steps 3 and 4: how many programs `main` can build. The test shows which ones they are when it fails. |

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

**From the steps to the code** (step 3). Each op of a program has its code in this order: the comment, one count more for each
operand with `Copy`, the code of the op with the store of its result, and behind all of its regions the drops of `after`. A
`local.get` and a `global.get` read first and count then, since only then the address is in a register. The drops of `enter`
stand before a region's first op, and those of `leave` behind the label where a loop ends.

**Making text** (step 4). `str(x)` and a part of an f-string without a spec are what `print` shows. So the code calls `texts.begin`,
then the same functions as `print`, and then `texts.end`, which gives the text. With a base or a precision `rt.format.whole` or
`rt.format.float` writes the value in place of them, and with a width `rt.texts.padded` makes the wide text from that one. The
width of a `str` needs no `begin`: the text itself goes to `padded`, which takes it, so it gets one more count first. `str(s)` of a text
is the same object with one more count.

**`begin` and `end` never nest.** Every part of an f-string is an op of its own in the IR, and all its operands are computed
before it. So between the two calls stand only calls that write one value.

**The specs are read twice.** The checker has refused every wrong one, but an IR file that somebody wrote may have one, and the
runtime looks for no mistake. So `facts.efe` reads each spec too. It also refuses one that isn't a constant.

**Ranges with an object** (step 5). A range that only a loop, a `print`, a `match` or a slice reads stays in the frame, as before. Any
other one is an object of 48 bytes: a header like that of every object, the two numbers, and their codes. A bound that is left
out has the code 0. The op `range` calls `rt.ranges.new`, and `print` and an f-string call `rt.ranges.shown`.
A slice never reads one: the type checker wants its range inside the brackets. An IR file in which one does is refused.

A `for` over such an object copies both bounds into the frame, drops the object if nobody reads it later, and only then starts. So
`let mut r = 0..3; for i in r { r = 5..9; print(i); }` prints 0, 1 and 2. `rt.ranges.code` gives a bound the code 17 or 18, as a
number without a type has it, whatever type it was made with. So from there on the loop is the one that a range in the frame has.

**The type node of a range** is in the tables only if the program makes such an object. So no other program changes.

**The other encoding of counts** is the first net of [`backend.md`](../self-hosting/backend.md), section 6. A count of n is the
number 4n + 1 there, and that of a constant -3. Only `count.efe` knows that, so an instruction anywhere else that adds 1 leaves
a number that isn't 1 more than a multiple of 4. Each change looks at the number first, and ends the program with the status
97 if it can't be a count. Three more things happen only in this encoding:

- `raw.fresh` counts the objects that live, and `drop` takes one off. At the end the globals are dropped, and if an
  object is left, the status is 98.
- `memory.release`, which gives every block back, writes over the whole block first. So whoever reads the object later gets
  other bytes, and a count that can't be. The backend prints these instructions at the start of that function, so the
  runtime's source and every normal program stay as they are.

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
- **The backend refuses a function in which an op that leaves its region has a drop after it** (step 4). That code would stand
  behind the jump and never run. Only the `yield` of an `and_then` or an `or_else` has one. So whoever covers these two ops gets
  an error until the drop stands before the jump, and no object that nobody gives back.

## 6. Verification

### Step 2: who holds what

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
- **Against the model of the rules,** a program in Python by somebody else, which has its own way to the held sets: 186,690 steps in
  1,071 functions of 47 IR files are the same, the compiler's own among them, and none differs. Before the left side of an `and_then`
  was decided, three did.

### Step 3: texts that live

`cargo test --release -p efe_cli --test backend_run_held -- --include-ignored`, and all native tests with the other encoding:
`EFE_COUNTS=other cargo test --release -p efe_cli --test 'backend_run*' -- --include-ignored`

- **Every native test passes with both encodings,** 156 of 156 each. None had to be left out.
- **Appending:** 100,000 times takes 8.7 ms and 200,000 times 13.7 ms, the best of five runs each, with the start of the program.
  The test fails above three times as long.
- **Planted faults:** 24 of 25 were found by `backend_run_held.rs`. The one that wasn't gives an offset without a type the code of an
  `i64`, so one of 2^63 and more would count as negative. `wrong_offsets` has two such offsets since then, and finds it.
- **Programs that can be built:** 11 of 37, two more than before. New are the first program of `docs/guide/functions.md`,
  which joins texts, and the fourth of `docs/guide/enums-and-match.md`, whose `match` is on a `str`.

**Goldens that changed,** each line read:

| Golden | What changed | Why |
|---|---|---|
| `flow.s` | `fn.flow.text`: a count for the `s` that a side of the `if` gives while the other still reads it, and a drop on each side for what only the other one reads | `s` is no constant there |
| | `fn.flow.show`: a drop behind two `print`s for the texts that calls gave | They were read for the last time |
| | `fn.flow.t_is_wanted`, `fn.flow.variables`: only other numbers of labels | They stand behind |
| `globals.s` | `fn.seven`, `fn.print_all`: the drop of the parameter. `fn.main`, `fn.NOTHING$20$init`: a count for the text that they read from a global, and in `main` its drop | As above |
| | `fn.BIG$20$init`: only other numbers of labels | It stands behind |
| `match.s` | `fn.nothing`: the drop of the parameter in the arm, and no load of a value that no pattern looks at. `fn.main`: a drop behind a `print` | As above |
| `texts.s` | New | |
| `primes.exe` | The same size, another hash | +8 of each constant text has the address of its type node |

### Step 4: making and reading text

`cargo test --release -p efe_cli --test backend_run_formats -- --include-ignored`

- `formats_of_whole_numbers`, `formats_of_floats` and `formats_of_texts` print each type with each kind of spec: width, side, fill of
  one to four bytes, zeros, base and precision. The narrow floats only have those with a precision.
- `an_f_string_inside_another` has parts that call functions with f-strings of their own, and `print`s whose arguments do.
- `parse_of_each_type` reads the limits of each type, what lies behind them, `+-5`, and texts that are no number.
- `random_formats` has two programs with 600 random values and specs each. The seeds are fixed, so every run has the same ones,
  and `EFE_SEED=5` takes another one by hand.
- `refuses_wrong_specs` in `backend_text.rs` changes the IR by hand, and the backend refuses each wrong spec.
- `nothing_is_dropped_behind_a_jump` in `backend_text_holds.rs` gives the code generator an `and_then` that `facts.efe` would refuse.

**Results of step 4:**

- **Every native test passes with both encodings of counts,** 163 of 163 each.
- **Planted faults:** 13 of 14 were found, the one that step 3 had missed among them. Not found was a spec like `7.`, a point without digits:
  only a whole number had one in `refuses_wrong_specs`, and it is refused for its precision anyway. An `f64` has two such specs since then.
- **Programs that can be built:** 12 of 37, one more than before: the first program of `docs/guide/variables-and-types.md`.
- **Goldens:** `formats.s` is new, and no other one changed.

### Step 5: ranges with an object

`cargo test --release -p efe_cli --test backend_run_ranges -- --include-ignored`

**Open:** the words ``there isn't enough memory for a `range` `` are provisional. They stand in `runtime/ranges.efe` alone.
