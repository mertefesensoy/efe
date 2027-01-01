# A check of the count rules, and parts taken out before a branch

- **Date:** 2027-01-01
- **Status:** implemented (a model, the design and this record; no code of the compiler changed)
- **Scope:** section 6 of [the backend's design](../self-hosting/backend.md), and the Python model behind it

## 1. Problem / Motivation

Section 6 says who holds an object, when a count changes, and when a write happens in place. The
backend needs these rules from increment 3 on. A mistake in them frees memory too early or never.
So two things had to happen first: somebody who didn't write the rules had to look for mistakes in
them, and the model had to learn parts that are taken out before a branch and put back after it,
such as `s.xs = push(s.xs, if c { 1 } else { 2 })`.

## 2. What Changed

| File | Change |
|------|--------|
| `docs/self-hosting/backend.md` | Sections 5, 6, 9 and 12 have the missing rules, and how a part is taken out before a branch. Section 13 has what was run |
| `docs/implementations/2027-01-01-check-of-the-count-rules.md` | This record |

The model isn't in the repository, like its earlier versions.

## 3. Implementation Approach

**The check** read the rules against the model in both directions, then tried to break them on paper
and in the model. It found one mistake in the model and five places where the text lacks a rule:

| Found | Shown by |
|---|---|
| `index_set` on an `unknown` value: the model took the key only if the static type was a map, and then stored it without a count | Run: a freed object is used |
| An entry of a map that was removed still holds its old addresses. Nothing said that the walk, the copy and `keys` pass over it | Run since: an object is freed twice |
| A `get_or` that reads in place: nothing said who drops the key | Run: one object is left alive |
| The type node in an object's header is held too. The first rule didn't name it | Run since: an object is freed twice, or some are left |
| A place read happens at its last op. Nothing said that an op in between may not take an item that may be the same | Run since: a part that moved out is read |
| A map's block that grows or closes up moves a 0 along. It must not touch a count | Run since: a part that moved out is read, or an object is freed twice |

**A second reader,** who wrote none of this, then built a model from the text alone. The rules for counts held in every run. Two
sentences were missing, and without them a backend built from the text would be wrong:

| Found | Shown by |
|---|---|
| A path is no place read either if an op in between writes the variable or has a region. The model stopped there, and the text didn't say so | Run: `let w = p; p.a = "new"; print(w.a);` prints the new text, and a write of the variable inside its own index reads at address 0 |
| A `for` over a range with an object: nothing said that it copies the bounds first. By the other rules the object is freed before the second pass | Worked out. The interpreter reads both bounds before the first pass (read) |

Eight smaller points are in the design too: globals, the result of a `yield`, `unreachable`, `add` and the comparisons of `str`, who
may read a range without an object, a read around the part, the conditions for two loops, and the lookup that meets a removed entry.

**The analysis** is that of the interpreter (`crates/efe_interp/src/moves.rs`), written again for the
model. It goes backward through a function and knows, for each variable and value, which paths
inside it something ahead still reads. A read takes its part if nothing ahead reads that part, or
something around it or inside it, before the part is written again. In native code the counts
still decide at run time.

**The second checker** knows nothing of the analysis. It reads the chosen steps forward, on every
way, and keeps the set of paths that may be 0. Any op that could read one of them is an error.

**The heap of the model** now has entries with a mark and stale words behind it, blocks that grow and
close up, a counted node in the header of each list and map, and the test that a part of two words
needs.

## 4. Mathematical / Statistical Details

The analysis and the checker are two data-flow problems over sets of paths. A path is a variable or
value and a list of steps, each a field or an item with a key.

- **Analysis, backward.** At a branch the sets of all ways are joined by union. For a loop, the set at
  the start of the body is joined into the set at its end until nothing changes. There, a key that
  the loop computes is replaced by "any item", since the next pass computes another one. A write to
  a path removes exactly that path. A `return` starts again with the empty set.
- **Checker, forward.** A taking read adds its path to its own variable or value. `local.get` and
  `local.set` copy the set. A write removes its path if the key is the same one. Where ways meet,
  the sets are joined by union, so a part counts as there only if it is there on every way. The sets
  only grow until the end, and the keys that come from outside of a loop are finitely many, so the
  walk ends. A key that differs between two ways gets a new name where they meet. In a loop this name
  comes back with another value, so it is forgotten in all paths first. The first version didn't do
  that, and accepted a wrong program.
- **Keys.** Two keys are the same if they are equal constants, the same value, the same variable with
  no write in between, or the same arithmetic of such. They are different only if both are constants
  and not equal. Everything else may be equal.

"Linear" in the table of loops means: at 400 passes the model copies fewer than three times as many
items as at 200, plus 50. A quadratic loop copies four times as many.

## 5. Design Decisions

- **The interpreter's analysis, not a stretched old one.** The model's earlier analysis only followed
  straight code. Native code has to be linear wherever the interpreter is, so the same rules are the
  simplest way there.
- **A checker of its own for the 0s.** The earlier model excused an op that its own analysis had
  marked. So a mistake in the analysis could excuse itself.
- **Where the types may still be checked, the part is shared.** The interpreter takes it with a
  check. Native code can do the same from gradual code on.
- **The simplest heap that can fail.** The nodes only tell lists, maps, numbers, strings and declared
  types apart. Blocks start small, so that they grow and close up in small programs.

## 6. Verification

The programs ran in the interpreter on GitHub (Linux, release build of the source at db1c45f), on a helper
branch with only the generators and a workflow, which isn't kept. Both models ran on a laptop.

| Checked | Result |
|---|---|
| 1,462 random programs with branches, loops, `match`, `and_then` and `return` between the read and the write (seeds 1 to 6), 300 of an older mix (101, 102) and 600 with marked entries, moving blocks and types that an item brings (201 to 203). Each with parts taken out and without | The interpreter's output each time, no object left |
| 8 programs written by hand for single rules | The same |
| 46 loops, at 200 and 400 passes | Linear exactly where the interpreter copies nothing: 36 linear, 10 not |
| The IR reader of the compiler, run in the model on 14 small IR files and on one of 49,620 bytes | The same output, no object left. On the large one 44,801 parts moved out |
| Both checkers on the steps of the compiler's own programs (1,807 functions) and of the IR tests (195) | Nothing wrong |
| 29 planted mistakes: 13 in the analysis, 16 in what the ops do with counts, marks, blocks, nodes and two words | The run notices each of them in at least one program. The checker of the 0s notices all 13 of the analysis. It can't see the other 16 |
| 158 programs under each of the 13 wrong analyses: does the checker refuse whatever faults in a run? | 381 runs fault, and it refuses each of them. It also refuses 173 more, where the run didn't take the wrong way or another holder kept the part |
| Four mistakes planted in the checker of the 0s | It then misses wrong programs, or refuses right ones |

| The second reader's model: 28 programs by hand and 8,300 random ones, 77,323 parts taken out | No fault, no object left, and the same as with plain values. It wasn't compared with `efe run` |
| 598 of these programs as IR text in the first model, and five more planted mistakes there | The same output with and without parts taken out. All five mistakes are noticed |

**Not covered.** No native code ran: increment 3 isn't written. The model has no tensors with more than
one dimension, no layers, no `grad`, and no runtime errors. It has the test for two words, but not
their layout. `expand` was never run on an operand that it gives back. Programs come from generators,
so a form that none of them writes wasn't seen.

## 7. Related Docs

- [The backend's design](../self-hosting/backend.md), sections 5, 6, 9 and 13
- [The design record of the backend](2026-12-24-backend-design.md)
- [An old value that goes back](2026-12-25-put-back.md)
