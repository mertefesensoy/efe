# Lists in the runtime

- **Date:** 2027-01-01
- **Status:** implemented, without a program that reaches it
- **Scope:** `runtime/lists.efe`, `types.efe`, `equals.efe`, `shows.efe`, `pending.efe`, `widths.efe`, `bounds.efe`, and tests

## 1. Problem / Motivation

Increment 4 adds lists to the native backend ([`backend.md`](../self-hosting/backend.md), sections 4 to 6). Their part of
the runtime can be written and tested before the backend prints a call to it. This is that part. No program changes yet:
`runtime.efe` doesn't import these files, so neither the IR of the runtime nor any `.exe` has them.

## 2. What Changed

| File | Change |
|------|--------|
| `runtime/lists.efe` | New lists, one item, `push`, `pop`, `insert`, `remove`, `index_set`, `concat`, `last` and slices. |
| `runtime/types.efe` | Type nodes: the constant ones, that of a list, and the type that holds what two types say. |
| `runtime/equals.efe` | `==` of two lists. |
| `runtime/shows.efe` | The text of a list, for `print` and `str(x)`. |
| `runtime/pending.efe` | A stack in the heap for these walks. |
| `runtime/widths.efe` | How many bytes an item takes, the longest list, and the sign of a small number. |
| `runtime/bounds.efe` | The errors of lists, with the interpreter's words. |
| `crates/efe_cli/tests/backend_common/containers.rs` | The lines that the backend, `raw.s` and `raw.efe` still need, for the tests alone. |
| `crates/efe_cli/tests/backend_files/lists/free.efe` | The body of `runtime/free.efe` that also frees lists and type nodes. |
| `crates/efe_cli/tests/backend_files/lists/machine.efe` | Runs a script of changes to lists, in place of a program. |
| `crates/efe_cli/tests/backend_run_lists.rs` | The native tests. |
| `crates/efe_cli/tests/backend_text_lists.rs` | The tests that run on every system. |

## 3. Implementation Approach

**The functions.** An item is a code and a payload, as section 4 has it. The list that changes and what enters it are
taken, and everything else is borrowed.

| Function | Gives |
|---|---|
| `make(node, tag, n)` | A list of length `n`. The caller stores the items before anything else happens |
| `first(n, code, payload)` | A list with one item and room for `n`. Its type is what the item says |
| `index(xs, code, i)`, `last(xs)` | A position that is there, or the error |
| `code(xs, k)`, `payload(xs, k)` | The item at a position. `payload` adds a count if it is an object |
| `push`, `insert`, `set`, `pop`, `remove`, `concat` | The list, in place if nobody else holds it, else a copy |
| `slice(xs, a_code, a, b_code, b)` | A list of its own. A bound that is missing has the code 0 |

**In place or a copy** is decided in one function, `own`:

- Nobody else holds the list, and there is room: the same list.
- Nobody else holds it, and there is no room: a block of the next power of 2. The items and the count of the type move
  there, no count changes, and the old block goes back without a `drop`.
- Somebody else holds it: a copy with exactly the room that is needed. Each item and the type get one holder more, and
  the old list gets one less.

**A part that moved out** has left a 0. Three places may meet it, and each tests for it: the copy above, the old item in
`set`, and the walk in `free.efe`. `keep` and `drop` never do.

**What everything else relies on:** `pop`, `remove`, `slice`, `concat`, `payload`, `last`, `==` and printing read the whole
list. So the backend must not take an item out of a list and then call one of them before the item is written back. Section 6
of `backend.md` has this rule already: a read takes its part only if nothing reads the part, or something around it, before
the write. In `xs[0] = push(xs[0], len(pop(xs)))`, for example, the item has to be shared. So these functions have no test,
because one would hide a mistake of the backend. In the model, a 0 at the item that they touch stops at address 0:

| A 0 at the item | What happens |
|---|---|
| that `pop` or `remove` takes away | `drop` at address 0 stops |
| that `slice` or `concat` copies, or `payload` reads | `keep` at address 0 stops |
| that `==` or printing reads | A read at address 8 stops |
| elsewhere in the list of `pop`, `remove`, `push` or `insert` | Nothing. The 0 stays where it is |
| that `set` replaces, or in a list that is copied or freed | Right, and tested natively |

The fourth row is the limit: a mistake there shows only at the next read of that item.

**The type of a list** grows with its items: `[]` in `[[], [1]]` says nothing of its items, and `[1]` does.
`types.joined` finds the type that holds both. Two equal addresses are one type, so the usual case is one comparison.
It knows structs and enums with any number of arguments too. If `Ok(1)` says `Result[i64, _]` and `Err("a")` says
`Result[_, str]`, the list has the new type `Result[i64, str]`.

**Freeing** is a chain through the dead objects themselves. The first 8 bytes of each hold the address of the next one,
divided by 16, and below it the object's own tag in 20 bits. One step takes an object off, counts down what it holds,
puts what died on the chain, and gives the block back. So it needs neither stack nor memory.

**Comparing and printing** walk with a stack in the heap. An entry is three words: two objects and a position, or one object
and a position. Lists of numbers and of texts need none. `==` keeps no entry for an inner list that is the last item, so a
chain of any length needs no memory. Printing keeps one for each open bracket, since something follows.

**What structs and enums need from their layout tables:**

| Who | What it reads |
|---|---|
| Freeing | The size of the object (+8), to give the block back, and for each field its offset and its storage tag. A field with the tag 0 is an address, which may be 0 if the part moved out |
| Comparing | For an enum first the tag of both objects, which is the variant. Then for each field the offset and the tag. Numbers compare by the tag as in `equals.efe` |
| Printing | The names: of the struct, or of the enum and its variant, and of each field. Then the same as comparing |
| The type of an item | In the type node: +20 how many arguments, +24 the table, whose address says which struct or enum it is, and +32 the arguments. An enum node without arguments is one whose variant says nothing of them |

Each of the three walks gets one more case for a struct or an enum: it takes its fields in place of the items of a list.

**Which lists a program of increments 3 to 6 can make,** by reading the checker and by running small programs with `efe run`:

| List | Can a program make it? | Here |
|---|---|---|
| Of numbers, `bool`, `str`, and lists of those | Yes | Done |
| Of `()` or of ranges | Only through a generic function, since nobody can write their type: `two(0..2, 1..)` is a `list[range]` | Done. `shows.range` prints a range with the layout of section 5 |
| Of structs or enums | Yes, from increment 4 on | Their types join. Comparing, printing and freeing wait for the layout tables |
| Of maps | Yes, from increment 5 on | Not yet |
| Of tensors, and structs with sizes | From increment 8 on | Not yet |
| Of numbers without a type | No. `let xs = [1, 2];` is a tensor, and the checker gives each number a type before it enters a list | Done all the same, for increment 7 |
| With an item of another type | No, the checker refuses it | An internal error |

**What the backend has to refuse,** since the runtime has no right answer and stops with an internal error:

- `print` and `str` of a list with narrow floats inside (`f16`, `bf16`, `f8e4m3`, `f8e5m2`), until increment 8 prints them.
- `==` of a list with `()` or ranges inside, at any depth. `efe check` accepts it, and `efe run` stops with
  ``` `==` compares two values of one type, not `range` and `range` ``` (run with ranges, and read for `()`). The checker refuses
  `0..2 == 0..3` already, so it may want to refuse this too. That isn't decided.

## 4. Mathematical / Statistical Details

**The longest list.** A program has 2^47 bytes of addresses. A list with the step `s` takes 32 + n * s bytes, so the most
items are `(2^47 - 32) / s`, rounded down. `sized` compares the length with that number first. Only then it multiplies,
and the product is below 2^47. A length itself is at most that number, so `n + 1` and the sum of two lengths stay below
2^64 too.

| Items | Step | Longest list |
|---|---|---|
| `bool`, `i4`, `i8`, `u8`, `f8e4m3`, `f8e5m2` | 1 | 140,737,488,355,296 |
| `i16`, `u16`, `f16`, `bf16` | 2 | 70,368,744,177,648 |
| `i32`, `u32`, `f32` | 4 | 35,184,372,088,824 |
| `i64`, `u64`, `f64`, objects | 8 | 17,592,186,044,412 |
| Numbers without a type | 16 | 8,796,093,022,206 |
| `()` | 0 | 9,223,372,036,854,775,807 |

One more is an error that names the length: ``there isn't enough memory for a `list` of N items``. **These words are
provisional,** since they aren't decided yet. They stand in one place, `bounds.memory`, and only the runtime's own tests know
them. In practice Windows says no long before that, with the same message. A list of `()` has no items in memory, so only its
length can reach a limit, which is that of an `i64`.

**An index below 0** is 2^63 or more as a word, and no list is that long. So one comparison without a sign finds both an
index that is too large and one below 0. Only the message looks at the sign.

**Growing by powers of 2** copies less than twice what was pushed: 32 + 64 + … + n is below 2n.

## 5. Design Decisions

- **The code and the payload of an item come from two calls,** since a function of the runtime has one result. For generic
  code an item costs three calls: `index`, `code` and `payload`. Typed code knows the step and can load the item itself.
- **`==` may compare in any order,** because in typed code no comparison of two parts can fail. The interpreter goes from the
  first item to the last. This code finishes the numbers of an inner list before it goes into the next one.
- **Two lists at the same address aren't equal at once.** One with a NaN isn't equal to itself, as in the interpreter.
- **A walk doesn't remember what it has seen.** A value that holds the same list twice on each of 40 levels takes 2^40 steps to
  compare or print, and a type like that as many to join. The interpreter's walks are the same (read in `records_equal` and
  `carried.rs`).
- **The constant type nodes are one table,** so the node of a number's type is an address plus its code times 48, and no
  function needs a list of labels.
- **`insert` moves items up with a function of its own,** `copy_up`, 8 bytes at a time from the end down. `copy` would
  overwrite what it still has to read.
- **No cycle of objects can arise, and freeing relies on it.** A value is built from values that exist already. A write in
  place needs a list with one holder. To put a list into itself, somebody has to hold it as an item and somebody as the
  list that changes, which are two holders. So the write goes into a copy.

## 6. Verification

All of it ran on GitHub, on Windows, unless it says Linux.

- **Random changes against the interpreter** (`random_lists`): 180 scripts of 50 to 60 changes each, for texts, for every
  number type that `print` has natively, for `()` and for ranges, also as lists in lists and as lists in those. After each
  change the list and its length are printed, and at the end no object is left. Each list of objects also checks that its
  type holds that of each item.
- **Each error** (`errors_of_lists`): 19 cases, with the interpreter's words. The places aren't compared, since only
  generated code can have the right ones.
- **Numbers without a type** (`numbers_without_a_type`): 100 random scripts with whole numbers, floats, and floats that come
  after whole numbers. No typed program has such a list, so a second version of the lists in Rust says what is right, also for
  the type of the list.
- **Every size of a block** (`full_blocks`): for each step and each of the 74 sizes, a list that is filled to its last byte
  with another object right behind it. Then one item more. A list that grows to 1,000,000 items moves 18 times, or 19 if it
  starts as a constant.
- **Nothing is left** at the end of each script: no object, and as many bytes went back as were taken.
- **No memory:** Windows refuses the next block, in nine places of a list (`no_memory_for_lists`), and in the middle of a walk
  (`no_memory_for_walks`): for the stack of `print`, for a type that two types make, and for the type of a list. Those three
  name no length, because no list asked: ``there isn't enough memory for a `list` ``.
- **Lists that are too long** (`lists_that_are_too_long`): 17 cases, such as 2^60 and 2^64 - 1 items, one past the longest
  list of each step, and a list of 2^63 - 1 times `()` that gets one more. Each ends with the message. They ran in the model
  first, which checks each address.
- **The longest lists** (`lengths_of_lists`, every system), and the sign of small numbers (`words_of_items`).
- **Freeing** (`freeing_of_many`): 3,000,000 lists in each other, and a list of 1,000,000 texts. The stack has 64 MiB, which
  is 22 bytes for each of those lists, and a call needs at least 32.
- **Comparing** (`comparing_of_lists`): 666 pairs of lists that are the same or differ in one place, for every item type and
  with lists in lists, and each pair of nine floats with 0, -0, infinities and NaN. Against the interpreter.
- **Comparing and printing** (`random_lists`, and `comparing_and_printing_of_deep_lists` with the same 3,000,000).
- **Types** (`joined_types`): 3,000 random pairs, against a second version of `joined` in Rust that also knows the flags.
  And two types in 200,000 lists, of which each says something that the other doesn't.
- **Time** (`time_of_pushes`), the best of five runs on GitHub's Windows, with the start of the program (5 ms) and freeing:

  | | 100,000 | 200,000 | 1,000,000 |
  |---|---|---|---|
  | Pushes of an `i64` | 9 ms | 12 ms | 39 ms |
  | Pushes of a new text | 42 ms | 76 ms | 344 ms |
  | Lists in each other, each with a type node of its own | 63 ms | 116 ms | 565 ms |

  The same for walks (`time_of_walks`). Making the lists is part of it:

  | | 100,000 | 200,000 |
  |---|---|---|
  | `print` of a list of `i64` | 24 ms | 45 ms |
  | `print` of lists in each other | 67 ms | 129 ms |
  | `==` of two lists of `i64` | 12 ms | 18 ms |
  | `==` of two lists of texts | 72 ms | 142 ms |
  | `==` of two such lists in each other | 120 ms | 225 ms |

  Twice as many take about twice as long. The tests' other bytes in freed blocks are part of it.
- **The assembly text** keeps to the scan for counts and assembles (`text_with_lists`, every system).

**The other encoding of counts** (a count of n is 4 n + 1, and a block that goes back gets other bytes): the same native tests
pass, on top of the backend that has it. That ran on a branch for tests only, since the switch isn't in this one yet.

**Planted faults.** 55 faults were planted one at a time in the runtime, in `raw.s` and in the backend's lines. Each is
noticed now. Not all were at first:

- **The first run** had 32, and four weren't noticed. Three needed a new check: how often a list moves while it grows, how many
  bytes go back, and a constant empty list that doesn't know its items. The fourth, in `copy_up`, read the same bytes as
  before, so it was no fault, and another one took its place.
- **The second run** had 55, and three weren't noticed. `comparing_of_lists` is new because of two of them, and
  `joined_types` now has pairs of other structs with the same parts. These 14 faults of `==` and of types then ran again. The
  other 41 didn't run again with the new tests.

| Fault | Noticed by |
|---|---|
| Growing with drop | `freeing_of_many`, `random_lists`, `time_of_pushes` |
| A copy without keep on items | `random_lists` |
| A copy without keep on the node | `random_lists` |
| A shared list with room changed in place | `lists_that_are_too_long`, `no_memory_for_lists`, `numbers_without_a_type`, `random_lists` |
| The fast push into a shared list | `random_lists` |
| A part that moved out gets a count | `random_lists` |
| The old part is dropped though it moved out | `random_lists` |
| The old part is not dropped | `random_lists` |
| Pop forgets the item | `random_lists` |
| A missing sign | `random_lists` |
| Room for one item too few | `freeing_of_many`, `full_blocks`, `lists_that_are_too_long`, `no_memory_for_lists`, `numbers_without_a_type`, `random_lists`, `time_of_pushes` |
| A slice without counts | `random_lists` |
| Concat counts one too few | `random_lists` |
| Insert moves down | `numbers_without_a_type`, `random_lists` |
| A new type is not stored | `numbers_without_a_type`, `random_lists` |
| The old type is not dropped | `random_lists` |
| A freed list forgets its items | `freeing_of_many`, `comparing_and_printing_of_deep_lists`, `random_lists`, `time_of_pushes` |
| A freed list walks its room | `freeing_of_many`, `comparing_and_printing_of_deep_lists`, `random_lists` |
| A freed object forgets its node | `freeing_of_many`, `comparing_and_printing_of_deep_lists`, `random_lists`, `time_of_pushes` |
| The check of the length is off by one | `errors_of_lists` |
| A chain that forgets what was on it | `freeing_of_many`, `comparing_and_printing_of_deep_lists`, `joined_types`, `random_lists`, `time_of_pushes` |
| A freed list of numbers gives back too little (at first by none) | `freeing_of_many`, `comparing_and_printing_of_deep_lists`, `full_blocks`, `numbers_without_a_type`, `random_lists`, `time_of_pushes` |
| A freed node forgets its parts | `freeing_of_many`, `comparing_and_printing_of_deep_lists`, `joined_types`, `random_lists`, `time_of_pushes` |
| The longest list is one too long | `lengths_of_lists` |
| A list that grows is copied each time (at first by none) | `full_blocks` |
| No memory names another length | `lists_that_are_too_long`, `no_memory_for_lists` |
| A list without memory goes on | `lists_that_are_too_long`, `no_memory_for_lists` |
| Bytes that move up start at the wrong end | `numbers_without_a_type`, `full_blocks`, `random_lists` |
| The rest of the bytes that move up is lost | `random_lists` |
| Drop_later frees one too early | `freeing_of_many`, `comparing_and_printing_of_deep_lists`, `joined_types`, `random_lists`, `time_of_pushes` |
| The link forgets the tag | `freeing_of_many`, `comparing_and_printing_of_deep_lists`, `full_blocks`, `numbers_without_a_type`, `lists_that_are_too_long`, `random_lists`, `time_of_pushes` |
| A static empty list without a tag (at first by none) | `numbers_without_a_type`, `random_lists` |
| Equal: the lengths are not compared | `comparing_of_lists`, `random_lists` |
| Equal: only the first items | `comparing_of_lists`, `numbers_without_a_type`, `random_lists` |
| Equal: NaN equals itself | `comparing_of_lists`, `numbers_without_a_type`, `random_lists` |
| Equal: 0 and -0 differ (at first by none) | `comparing_of_lists` |
| Equal: the rest of the bytes is not read | `comparing_of_lists`, `random_lists` |
| Equal: eight bytes without a check of the end | `comparing_of_lists`, `random_lists` |
| Equal: the rest of the outer list is forgotten (at first by none) | `comparing_of_lists` |
| Equal: the stack stays | `comparing_of_lists`, `random_lists` |
| Show: the stack stays | `freeing_of_many`, `comparing_and_printing_of_deep_lists`, `random_lists` |
| Show: no comma after an inner list | `comparing_and_printing_of_deep_lists`, `random_lists` |
| Show: an inner text without quotes | `freeing_of_many`, `random_lists` |
| Pending: an entry is lost when the stack grows | `comparing_and_printing_of_deep_lists` |
| Pending: room for one entry too few | `comparing_and_printing_of_deep_lists` |
| Joined: what the second lacks is not seen | `joined_types` |
| Joined: only the first part is compared | `joined_types` |
| Joined: two structs are the same (at first by none) | `joined_types` |
| Joined: an enum without arguments holds all | `joined_types` |
| Mixed: a part gets no count | `joined_types` |
| Mixed: the wrong one of two parts | `joined_types` |
| The joined type is not dropped | `comparing_of_lists`, `comparing_and_printing_of_deep_lists`, `random_lists` |
| Joined: a float after whole numbers is not seen | `joined_types`, `numbers_without_a_type` |
| A code of a number without a type is lost | `numbers_without_a_type` |
| A length is not checked before its size is computed | `lists_that_are_too_long` |

**Not covered:** the places in the errors, and calls from generated code. Lists of the narrow floats are stored like `u16`
and `u8`, and no native test prints or compares one. The model compares them. No test has Windows refuse a block
in the middle of `==`, whose stack is the same as that of `print`. A whole number without a type against a float
without one in `==` stops with an internal error. No typed program has such lists, and increment 7 has to say what is right.

## 7. Related Docs

- [`backend.md`](../self-hosting/backend.md), sections 4 (values), 5 (layouts), 6 (ownership), 8 (the stack), 9 (errors and limits)
  and 11 (the runtime)
- [Floats and texts in the runtime](2027-01-01-runtime-floats-and-texts.md)
