# The design of the native backend

- **Date:** 2026-12-24
- **Status:** the design is complete and waits for its outside review. No backend code exists.
- **Scope:** `docs/self-hosting/backend.md` (new), this record

## 1. Problem / Motivation

Efe programs run only in the Rust interpreter. The self-hosting plan
([`compiler.md`](../self-hosting/compiler.md)) needs a backend that turns the IR text
(`efe-ir 1`) into x86-64 assembly for Windows. That backend decides how every value sits
in memory, who frees it, and how a call works. Those choices are expensive to change once a
runtime is written on them, so the owner wants them written down and reviewed by someone outside
the project before anyone writes backend code.

## 2. What Changed

| File | Change |
|------|--------|
| `docs/self-hosting/backend.md` | New: the whole design |
| `docs/implementations/2026-12-24-backend-design.md` | This record |

## 3. Implementation Approach

The document is written for a reader who knows compilers and has never seen Efe. It goes from
values and layouts (sections 4 and 5) to ownership, calls, the stack and errors (6 to 9), numbers
(10), the runtime (11), and the instructions and increments (12). It ends with what was checked, the
open questions, the risks, and nine places where a reviewer should look hardest.

The assembly in it wasn't typed into the document. A script copies it from files that were assembled, linked
with a throwaway runtime and run, so the text and the tested code are the same. The probes stay
outside the repository.

## 4. Mathematical / Statistical Details

- **Rounding with SSE2 only.** For |x| < 2^52, adding 2^52 leaves no bits after the point, so the
  processor's rounding to nearest, ties to even, gives the nearest whole number, and
  subtracting 2^52 is exact. `floor` and `ceil` correct that by 1. For `f32` the constant is 2^23.
- **Exact integer sums.** With terms of size at most M, a 64-bit sum of n terms can't overflow while
  n × M ≤ 2^63 - 1. Beyond that the sum has two words. The seed's own limit is 2^127 - 1.
- **The order of additions** is stated for each reduction and for `@`, because float addition isn't
  associative. A lane of a vector may hold one result, never some of the terms of one.

## 5. Design Decisions

The owner's answers of 2026-12-24 are D1 to D11 in the document. These follow from them and were made
here:

| Name | Decision | Instead of |
|---|---|---|
| backend-design-1 | A container stores items by the type it carries, with the storage in its own tag | By the static type, which breaks when a list passes through untyped code |
| backend-design-2 | Container ops take an item as a code and a payload | The item's static type, which is wrong for an empty list that carries nothing (F1) |
| backend-design-3 | Values are dropped where the paths ahead stop reading them, decided when compiling | Flags at run time that say whether a home is full |
| backend-design-4 | Dead objects form a chain through their own headers | Recursion, or a list that needs memory while freeing it |
| backend-design-5 | The running place is a number in the frame | A table of return addresses, which the dialect can't express |
| backend-design-6 | The AVX2 check is printed only where the text has an AVX2 or F16C instruction | In every program that has a tensor, which would include the compiler |
| backend-design-7 | The backend refuses a program that could need more than 64 MiB of stack | A handler for stack overflow |
| backend-design-8 | All count sequences come from one file, and the tests run with a second encoding of the count | A scan of the text alone, which misses stores through `raw` |
| backend-design-9 | The prologue ends with `mov rbp, rsp`, so one unwind record serves every frame | One record for each frame size |
| backend-design-10 | Probes from 4,096 bytes of frame on, before `sub rsp` | Relying on the guard area being larger than one page, as it is on this machine |
| backend-design-11 | A write tests whether the part it replaces is 0, and `drop` doesn't | `drop` tests always: two more instructions at every drop, and an address that is 0 by mistake would pass without a word. Or the backend proves that a part is there: it can't, since that depends on counts and branches |
| backend-design-12 | The third net refuses a `-` where an address starts and in its chain of additions, not in a term that is added, and says what it doesn't see. It doesn't follow an address through variables, arguments, results or memory | Refuse every `-` whose result goes into a variable or an argument. Lengths are `u64` as addresses are, so that would refuse right code, such as `raw.write_file(h, at + done, n - done)` |

**The owner's answers after the first version** (2026-12-24): a sum starts from its first term, and the sum
of nothing is `0.0` (F12); the first of equal numbers wins (F13); the order of additions stays, is decided
again in increment 8, and changes in the interpreter and native code in the same PR if it ever does;
`--seed N` is an option of the compiler; a user's own module `raw` is ordinary; backend-design-6 is
confirmed; and both contracts were at draft 6 then. The document has the reasons in section 14.

**The independent check** of the first version (commit 99a3f60) found five places with a wrong result,
seven contradictions and nine gaps, A1 to C9. Each was run or worked out again before the text
changed. This is what became of them. F1, F14 and F15 are the owner's answers to three.

| Finding | Answer |
|---|---|
| A1 `bf16` and NaN | Right. The step was missing in the text only: the test program had it. The document has a tested listing now. |
| A2 `neg`, `abs`, `/` by -1 | Right. The range check follows them too. |
| A3 mixed signs in narrow types | Right, and wider than reported: an `i64` scalar beside a narrow tensor has the same problem in a product, and `&`, `\|` and `^` can leave the range. The rule now goes by the two types, and a model of it ran on every pair. |
| A4 `get_or` and the limits | Right. F14: both limits count it. At a limit, native code makes the ordinary call, which reports the error itself. |
| A5 `maximum` with a wider scalar | Right. F15: they convert as `add` does. |
| B1 a cycle in the runtime's calls | Right. A seventh function in `count.efe`, `drop_later`, only links a dead object to the chain. |
| B2 members of a layer | Right. A layer is laid out as a struct. |
| B3 empty containers | Right. F1 in the owner's words, decided from the written type alone. |
| B4 `None` of a type made at run time | Right. It is an object on the heap. |
| B5 size of a long list | Right. The rule changed, not only the figure: a full block moves to the next power of two. |
| B6 the place of an internal error | Right. The cold block passes it and stores nothing. |
| B7 the second net for counts | Right. A third net checks the addresses in the runtime's IR. Its first form refused the runtime's own allocator and hash, so memory without a header is marked with `raw.plain`. Tried on four pieces of runtime code and eleven planted mistakes. |
| C1 values that nothing reads | Right. One rule for every step from one point to the next replaces the list of cases. |
| C2 other rules of ownership | Right in all five. The rule and the table of operands cover the first four. For the fifth, a part of a shared struct gets a count, and nothing is copied until the write. |
| C3 constant data | Right. `raw.text` and `raw.node`, with a constant as argument. |
| C4 weak integers | Right. They have a table of their own. |
| C5 weak tensors | Right. One code for the whole tensor, in its node. |
| C6 which error comes first | Right. Two rounds, as for `@`. |
| C7 initializers | Right. Each is a function that `_start` calls as it calls `main`. |
| C8 conversions | Right. A table says how each rounds once. |
| C9 `gelu`, `sigmoid`, draws, `sample` | Right. Their steps are listed. |

**The rules of section 6 were written as a model first,** in Python and outside the repository, and only then as text.
One part chooses the steps from the IR of a program. Another sees only the steps and follows every way
through a function. A third runs the program with real counts and compares its output with the seed's.
It showed four more things that the text has to say. The first two were missing in the table of operands, and the
other two were mistakes in the model itself, which the random programs found:

- `array` takes its operands, as `list.new` does. Without that, its items were freed twice.
- `check.call` borrows: it looks at the arguments, and the `call` after it takes them.
- After a branch, everything that is read later is held, also a variable that only the branch has filled.
- The condition of a `while` can drop a value itself, if the body always returns and nothing else reads it.

**The outside review passed** (2026-12-24) with five changes. The first: each constant is read by the parser of
its own type, not by `parse_f32`. The document has a table of constants beside a halfway point for all six
types, run on the seed. Looking for other places that turn text into a float showed one that no parser
settles at compile time: `const 0.1 : E`, whose type is known only when the function runs. It gets a
word for each type that `E` may be.

**The scan for counts** looks at every load and store now, not only at `add`, `sub` and `cmp`. An operand without
an offset of at least 4 is an error outside a short list of places, and so are bytes in `.text`. Tried with 32
spellings. **Writing** goes
on to the last byte: the stub for `WriteFile` gives the number of bytes or the error. On a full pipe that doesn't
wait, Windows reported success with 0 bytes, so that is an error, not another try.

**The third check found holes in both nets** (`backend-e8f7a4b.md`, points 1 and 2). All its cases were run again before
the text changed, and all were as reported. The third net now has a row for each function of `raw`, so the kernels, `write_file` and
`read_file` are in it and a new function can't be forgotten. `numbers` has its own files, as `plain` had. An address must
start with something that can be an object, and both functions lift the demand only there.
In the scan, `rsp` and `rbp` change only by the prologue and the epilogue, have no index, names have no offset, an
unknown word is an error, and program code calls nothing in `raw.s` but the processor check.

- **Two of the proposed rules weren't enough.** `raw.plain(0) + xs` does start with `plain`, so a number as its argument is an error too.
  And `push rax`, then `pop rbp`, passed the proposed rule for `rbp`. So there is no `push` but `push rbp`, and `pop rbp` stands right before `ret`.
- **One case of the list isn't a mistake:** `tag4(xs)`, a function that adds 4 itself, is right and stays accepted.
- **"A mark from another place is an error"** had no way to be checked. It is a test on the backend's source now.
- **What still passes** is listed in section 6 for each net. The text no longer says "anything else is an error" of
  something that the net can't see.

**Two statements on writing to stdout didn't match the seed** (points 3 and 4). For a full pipe the document gave the text of the rarer case. The
native program now always says `failed to write the buffered data`, also in increments 1 to 4, where other errors are given by number. And a
pipe that doesn't wait is named as a difference: 65,536 bytes at once can fail where the seed's single lines pass.

**The rest of the third check** (points 5 and 6). `None` from a line `: Option[@M]`, where `struct M[N]` declares a size, carries
nothing, unlike a list from `: list[@M]`. The table of section 5 says so now, and that `Some(m)` takes the size from `m`.
For `shl` and `shr` only the left operand passes on its mark. The path of a module has two cases more: an entry such as `C:main.efe`, and one in a root.
The random generator is written down, with its seeding and `randint`. The three constants of the `bf16` listing have their values.

*A question for the owner:* the sentence for F17 says "in full and no size in it is `_`". A size that is left out, as in `Option[M]`, has
to count as `_` there. The seed does it that way, and the IR prints `M[_]` and `M` alike. The sentence itself is unchanged.

**The fourth check** (`backend-7a4ab81.md`), with the lead's decisions (`_lead\plans\backend-md-4.md`). First what touches increment 1:

- The third net refused the read of a frame's place, which the report of an error needs, and also right code such as `s + 32 + (n - 1)`. Now only the
  start and the chain of additions must be free of a `-`. The price is one more thing that it doesn't see, `raw.state() + (xs - raw.state())`, which the
  stricter rule found. It is on the list.
- `# plain` stood free for every line that the file with the prologue prints. In the program's code the scan now allows it only on the store of a stack probe.
- Import slots are harmless only in `raw.s`, and no operand touches the saved `rbp` or the return address. The second matters: `pop rbp` would hand the caller an
  object as its frame. Two simple rules close it, one for `rbp` and one for `rsp`.
- **Whether each line goes out at once, as in the seed** (finding 3), was the owner's to decide. The answer is under "Each `print` goes out at once" below.

Then what belongs before increments 3 and 4:

- **A third thing meets the 0 of a part that moved out:** the copy that a write makes of a shared object. The text said that it never does. It does if the whole
  is read while the part is out, but only other parts of it are used, and the seed takes the part there. The copy now takes the 0 over. My model had hidden
  this once more, since it shared the part in that case. It takes it now, and the fault "the copy keeps the 0" is among the planted ones.
- **The nested write** `st.a.out = st.a.out + t` has a second read, of `a`. The document shows its IR, and says that the analysis has to mark both. The lead's
  decision was that they move together or not at all. At run time neither direction holds: for `st.a.n = st.a.n + 1` only the second moves, because a number has no count, and
  with `let w = st;` between the reads only the first does (both run in the model, `num.efe` and `between.efe`).
- **The default of a `get_or` that moves** is dropped if the key exists. Nobody owned it before.
- **Functions that take the object itself,** such as `keep` and `sole`, get no sum and no number, and `fresh`, `link`, `linked` and `drop_later` have their files. The call of
  `rt.free.object` needs the mark `# count`. I chose the mark because it is one word in `count.efe`, and without it a wrong call has no operand that a net could look at.
- **A write past the end of an object** is on both lists of what the nets don't see, and gets tests at the limit of each size.
- The second word of a global takes a `lea` first. The scan refuses the shorter form.
- An empty `list[tensor[f32]]` carries nothing, because its rank is unknown, though the IR prints no `_`. The table has a row for it now.
- On a pipe that doesn't wait, the seed can also stop where a native program finishes. The text named only the other direction.
- In gradual code, a list and a map may be checked whole before the part is back, like a struct.

**The fifth check** (`backend-394db8e.md`), with the lead's order (`_lead\plans\backend-md-5.md`). It found the three things that may meet the 0 complete, and one gap:

- **An old value that goes back into its own variable** brings the 0 back: `let saved = p; p.a = a + "x"; p = saved;`, if `p.a` was taken before. The text named a call,
  another object and another variable as the places that aren't followed, but not the variable itself. My model had the gap too, because I had built its analysis after the
  seed's, and the seed has it (F19). Now `p = w` counts as a read of all of `p`, and `q.p = w` as one of all of `q.p`. The seed keeps the second rule and not the first.
- **The exception of the second rule needs a sentence more than the order gave it.** If the struct and the value come from one `local.get`, putting the part back replaces nothing. Then the
  struct is itself an old value, and the first rule has to look at where it goes. I found this with IR written by hand (`net4\f19\hand\hand.ir`). The compiler makes no such IR today,
  since each use of a variable gets its own `local.get`.
- **A function that hands its parameter to `drop`, `sole` and the like** puts the demand on its callers, as with addresses. A function that returns `xs + 16`, and a variable that got it,
  still pass, and are on the list. Refusing them would refuse `let mut p` for `fresh` too.
- **What the two rules rely on:** an old value in which another part is replaced would bring the 0 back too, and my model faults on it (IR written by hand, `net4\f19\hand\other.ir`). The compiler
  can't make one, since it reads the variable last before each write. I looked for one with four programs whose index or new value writes to the same variable (`o.efe` there). The document names the condition.
- **Copies of `rsp` and `rbp` are refused** outside of four places, instead of being listed as unseen. It costs the programs nothing: in the whole text of a program with its runtime there are three, in `_start`, in
  `rt.report.finish` and in the stub for `WriteFile`. `lea` had to be in the rule too, since `lea rax, [rbp]` is the same copy.
  One expected text of increment 1, `regions.s`, has `raw.frame()` in a function of its own. No scan reads it there today, and the document leaves such texts out. Increment 1 has no stack probes yet, so
  the line for them was compared with the document's own listing only. Its version of the scan in Rust still accepts the copies (`planted.rs`) and has to follow.
- Nothing stands between the two lines of a stack probe, not even a label, and an address starts with the object, not with a number.
- The spelling that each rule accepts stands beside it. The order named `dec rcx` for `lea rcx, [rcx - 1]`. The contract has no `dec`, so the text says `sub rcx, 1` only.

**Three notes of the math track.** `convert` keeps the fixed NaN of each type fixed. The kernel for `bf16` used to
make every NaN `ffff`; it now does what `round.rs` does, bit for bit. Subnormal numbers are never flushed to 0: Windows
starts a program that way, and nothing can change it. The runtime's `math.exp` and a user's module of that name differ
by `rt.` and `fn.`.

**Section 12 says what increment 1 needs:** the runtime's functions, its variables, `_start`, and every message. The
runtime may use only what its own increment compiles; a sample with exact products and quotients of 128 bits does. Increment 1
doesn't count blocks, so it refuses a program that would need it. The stack is sized for 1,001 frames, since the call
that is refused has its own there already.

**A write over a part that moved out** (B1 of the second check). `s.xs = push(s.xs, v)` takes the list out of its field and
leaves 0 there. The text said that the walk of a dead object skips such a 0, but not that `field_set` and `index_set` meet it
too, nor that they drop the part they replace. Followed to the letter, the section's own first example leaks or crashes. Now
one table says what an op drops of what it took, replaced or took out, and one part of the section says what may meet a 0.
A key that a map has already is in that table too. The listing ran natively, and without its test for 0 it crashed.
The model had hidden this, since its `drop` passed over a 0 everywhere. Then exactly the two places of the text might meet
one (three since the fourth check, above), anything else was a fault, and the keys of maps had counts. 76 planted mistakes were noticed, each by the run with real
counts and none by the checker of the steps, which takes the table of operands and the types with a count from the backend.

**Draft 8 of the assembly contract** makes the table "AVX2 and F16C" part of the contract, and every instruction that isn't
named an error. So the document lists the missing instructions that it relies on. Besides `std`, `ldmxcsr` and fused
multiply-add these are `popfq`, `vldmxcsr`, `fxrstor`, `xrstor`, `leave`, `enter`, `xlatb`, `maskmovdqu`, and the string instructions other than
`rep movsb` and `rep stosb`. Every line of its listings was compared with the contract's forms, with sizes.

**F17 is settled:** an enum value carries something for each type parameter by itself, first from its line, if that is
in full without a `_`, and otherwise from its fields. The document treated `enum.new` like `list.new`, which would
have refused programs that the seed accepts, and the reverse. The second independent check found it, and also that a
bare name such as `list[@Box]` carries nothing where `Box` has a type parameter. The owner settled the bare names on
2026-12-25 with a third sentence, which also covers layers: a layer's name is always in full. It changed no rule here, but
the tables had no row for a layer.

**Each `print` goes out at once,** in one write at its end. The owner decided it on 2026-12-25, after the check of the slice had shown what a buffer
changes: with a reader that leaves after the first line, a program that fails later ended with 3 and a report, and the seed with 0. The lead changed
sections 11, 12 and 13. *The other choice* was to keep the buffer, which is faster for very many lines: 100,000 of 40 bytes take 351 ms instead of 11
into a file, and 95 instead of 9 into a pipe. The seed takes 497 and 273. How that was measured is in the record of increment 1.

With it, the pipe that doesn't wait was tried again, for the first time with native programs (`_lead\probes\lead\lines\pieces.py`, three runs each, a24b0b4, Windows 11).
The difference has become smaller. If nobody reads, both sides stop after the same bytes in all four cases tried. With a reader at a pipe of
4,096 bytes both can stop, and it depends on their speed. The statement above that the seed's single lines pass was too strong: with 100,000 lines two of three runs stopped.

**The sixth check** (`_lead\reviews\backend-e5433b6.md`) covers 394db8e to e5433b6, so also the lead's own changes. The points of the fifth check are closed, and an old value that goes back was right in 34 more programs.
Its four findings, corrected by the lead:

- **A jump got past the rules for `rsp`.** They go by the order of lines, and `je .L2`, `sub rsp, 48`, `.L2:` leaves one out. Section 6 now says what every way through a function meets: the prologue, only a stack probe before
  `sub rsp`, `ret` right after `pop rbp`, and jumps that stay in the function. The reviewer proposed the first three. The probe's own label is an addition: a jump back to it would lower `rsp` twice.
- **A console wasn't described.** Section 11 says now how one is noticed, that a letter is never cut in two, and that reports go the same way. The lead ran both sides on a console for the first time: before increment 3 a native program shows letters outside ASCII wrongly there.
  The owner decided on 2026-12-25 that this is a known difference until then, and that a program never changes the console's code page, since that would outlast it. Section 12 lists it, and also the stderr that can't be written, which only the record of increment 1 had.
- **`rt.raw.top` and `raw.frame()`** give an address in a frame without a copy of `rbp`. The program's functions name neither, and a frame is only read.
- **`+16` is 0 while an error is reported.** The table says so.

*The other choice for the first* was to follow all ways through a function in the scan. The four conditions are simpler, and nothing that the backend prints breaks them.

**The seventh check** (`_lead\reviews\backend-ab33f3f.md`) covers the lead's corrections, e5433b6 to ab33f3f, by somebody who hadn't seen the design before. The rules against the jump were right and refused nothing that the backend prints. Corrected by the lead:

- **Three more ways to a wrong `ret`:** a function that runs into the next one, a stack probe that isn't the one `N` needs, and a store above the frame, which hits the caller's return address. Each crashed in a native program of the reviewer. Section 6 has a rule for each, in the reviewer's words or close to them.
  One more came from the lead's own random texts: the two lines of the loop a second time, after the loop.
- **The console:** `write_all` can't know whether its handle is one, so files would have failed on a console from increment 5 on, and no test would have shown it. Letters have a function of their own now, and only `flush` looks at +48. `used` has to return the bytes that `flush` kept.
  Section 11 also says what happens after a short write, what the interpreter can test, and what increment 3 changes in the files of increment 1.
- **"A frame is only read"** missed the usual ways to a frame, a parameter among them. The new rule is about the file and not about the address: `report.efe` calls only the loads.
- **Smaller points:** the 48 bytes for a call of Windows, the part of the second known difference that stays, and the remark in section 7 on another prologue.

- **The owner's addition of 2026-12-25:** `write_letters` stands in the list of increment 3, with a test that a program started on a console can still write to a file. The lead found a way for it without `unsafe`, so it can run in Cargo
  (`_lead\probes\lead\console2\t.rs`: the seed in all three cases, a native program of increment 1 in the two that it can do). Files of a program's own come with increment 5, so until then the file is stderr. The three programs that crashed stay as planted faults in the slice's scan.

*The other choice for the console* was a parameter of `write_all` that says what the handle is. Every caller for files would have to pass the right one, and a wrong one shows only on a console.

**The eighth check** (`_lead\reviews\backend-70000e2.md`) covers a4faeac and 70000e2, again by somebody new. The owner wanted it before G3. The rule on stack probes holds for every multiple of 16, computed and run at each limit. Corrected by the lead:

- **`N` is a multiple of 16** as a rule of the second net, and the number of stores is `N` / 4,096 up to 36,848. The native test doesn't notice one or two missing pages, so its text goes through the scan.
- **The console,** which the reviewer built into a copy of increment 1: it works. But `say` through `write_letters` ran until the stack overflowed if the conversion had a fault, so `say` stays with bytes. `flush` empties the buffer before it writes, as today. Each test has the mutation that it finds, and the new functions have names.
- **The third net:** `report.efe` calls no function of `raw` that is given an object either.
- **Stubs:** the frame and the place of a result leave out the words for the arguments after the fourth.

**Untyped integers around 2^63** (the owner, 2026-12-25): the checker and the interpreter disagree there, and a fix is proposed for before the freeze. Sections 4 and 10 describe today's seed, and say so now. They have to be read again after the fix, before increment 2.

**The outside review of increment 1's slice** (PR 46, passed at `be928f9` on 2026-12-25) added one rule to section 9: a second `runtime error:` starts on a new line if a check fails in the middle of an ordinary report.

**The pipe that doesn't wait** stays a known difference for good. The only cure would be to wait until there is room. Then a
native program would hang where the seed stops, if nobody reads, which is worse than a clear error.

**Smaller findings of the second check:** the draws of `sample` and `normal`; a product past 2^127 that stops at once;
the order of the errors of `@`; arguments for a `main` without a parameter; lists of `()`; and the wording of the one
rule of section 6. Each was run again before it was changed. Layout tables start with a 0 now, and a tensor's numbers
have a function of their own, `raw.numbers`, so files that copy and free objects never need `raw.plain`. While at it, I
found which ops pass on the marks of a weak integer. The IR text didn't say it. The owner settled it as F18, with
three cases that my list missed: `convert`, the options, and `index_set`.

**The plan for increment 1** (`track/backend`) departs from the document in 16 points. The owner accepted all of them on
2026-12-24, with three fixes to the text, and section 14 lists them. Two of the fixes close a gap: a path of the walk over
the call graph may stop at any function, not only where nothing is called, and in `raw.s` the first statement after coming
back to `.text` must be a label. The bounds for blocks and for the stack were compared with the exact maximum over all
chains of calls, on 60,000 random call graphs: never too low. With the path stopping only where nothing is called, 4,873
were.

**F16 is settled:** a lookup in a map takes the keys that `index_set` could store. An earlier version joined the
key's type with the map's, which accepts a tensor in an empty map. Now both ops call one check.

**PR 43** is merged (a24b0b4, decisions 297 to 304). It changes loops, sizes, powers and conversions in the seed, and
it has F12 to F15. The document's rules were compared with the merged text. One was missing: a loop variable
whose type is a type parameter. This was read, not run: no build of a24b0b4 got a slot. The others agree: a loop's bounds may have other types than its variable, the first and the last number
are checked before the first step, a range keeps the types of its bounds, and a size past `i64` fits
nothing.

**What changed against the plan of the investigation:** the storage tag moved into the list; `push` takes a
code, not a type node; map entries use whole words; `adc`, `sbb` and the one-operand `imul` are needed from increment 2
on; the epilogue uses `lea rsp, [rbp]`; unwind tables are in; a test for stack probes needs a frame
far above 4 KiB.

## 6. Verification

[Section 13](../self-hosting/backend.md#13-what-was-checked) of the document lists every check with its result
and limits. In short, on one Windows 11 machine with the release `efe.exe` of 17c4f1f:

- The five example functions, run as one program, gave the interpreter's stdout, stderr and exit
  status. So did a program that stops at the limit of 1,000 calls.
- Frames up to 65,984 bytes ran with probes, and crashed without them above about 12 KiB.
- A script checks the document: every instruction is in a listed form and none is fused, frames and
  layouts add up, every form of `crates/efe_ir/tests/inventory.rs` has an increment, and no name has an offset.
  It failed for a planted mistake of each kind. It compares kinds of operands, not their sizes, and for some
  instructions only the name.
- Links and anchors were checked too, but three targets aren't on this branch yet: `assembly.md` and `object.md`
  come with the assembler's and the writer's tracks, and `../ir/efe-ir-1.md` with the freeze.

- `llvm-mc` 22.1.2 in CI (draft PR 42, commit 989dd7d) gave the expected bytes for all 51 example lines of the
  table of AVX2 and F16C forms.
- The model of section 6 left nothing alive and dropped nothing twice: 450 functions of 50 IR files on every way
  through them, then 20 programs, the IR reader on five files, and 600 random programs against the seed's output
  (seeds 51 to 56, 1,200 runs with parts taken out and without, none wrong and no object left, with the seed of a24b0b4).
  With any one of the rules left out it reported a fault, and so it did for 76 planted mistakes with parts, keys, operands and types.
- **The two nets, after the third check** (Python scripts in `_lead\probes\backend-design\own`: `net.py`, `scan.py`, and the planted cases in `net4`; the IR came from the
  release `efe.exe` of a24b0b4, on Windows 11). The scan finds 79 of 79 planted pieces of text, accepts 26 harmless ones, and has nothing against the 396 lines of listings.
  Of the checker's 47 lines it finds 42, where the earlier one found 26. The third net accepts 25 right functions. It finds the 14 earlier mistakes, and of
  the checker's 25 it finds 21, or 20 in a file that may call `plain` and `numbers`. The earlier one found 12. These are models of the checks: the backend's own don't exist yet.
- **Writing to pipes that don't wait,** again with the release `efe.exe` of a24b0b4: six programs on a full pipe, and 20,000 lines through three sizes of pipe
  with a reader, beside a C program that writes 65,536 or 4,096 bytes at once (`net4\out\full.py`, `nowait.py`). No native program was run on them.
- **Points 5 and 6,** with the same `efe.exe`: eight small programs on `Option`, `list` and `M[N]`, four on weak shifts and `&`, 26 spellings of an entry's
  path (25 agreed with the old rule, and `C:main.efe` is the new case), and 50 numbers of `randint` against a version in Python. An entry in a root was only read.
- **Names without brackets (F17),** again with that `efe.exe`: 28 types as the argument of a list, an `Option` and a map, each
  made empty, its type hidden, and handed to a place with `str` and to one of its own type. All 168 programs do what the three
  paragraphs say, and the error names the type that they give (`_lead\probes\lead\left\f17\gen.py`).
- **The two nets, after the fourth check,** with the same scripts and the `efe.exe` of a24b0b4: the scan finds 105 of 105 planted pieces and accepts 36 harmless ones, and of the
  checker's 47 lines still 42. The third net accepts 36 right functions, and the runtime of increment 1 as it stood on 2026-12-25. Of 77 mistakes it finds 60, or 53 in a file that may call `plain`,
  `numbers`, `fresh` and `link`. The rest are named in the document. Neither has anything against the listings here, or against `slice.s`, `calls.s` and `raw.s` of that day.
- **The model of section 6, after the fourth check** (`own.py`, `run.py`, `places.py`, `plant.py` and `gen44.py`), with that `efe.exe`: 718 functions of 72 IR files on every way through them,
  24 programs, the IR reader on six files, and 1,100 random programs, 2,200 runs, none wrong and no object left. In the 500 new ones the copy took over a 0 502 times. In the 600 older
  ones it never did, so they couldn't have found this. Of 87 planted mistakes 85 were noticed, and the other two change nothing, since the value has no count. An analysis that takes too much
  failed in 11 of 80 runs. The checker's own model, which also takes parts before branches and with early returns, was right with the new rule in 460 programs, as the review reports.
- **The small points of the fourth check,** with that `efe.exe` (`net4\p10\rank.py` and `late.py`): 36 empty containers of `tensor[f32]`, `tensor[f32; _]`, `tensor[f32; 3]` and a struct with a tensor,
  of which 4 aren't Efe, because a tensor or such a struct can't be a key; and a pipe of 4,096 bytes whose reader comes late, three runs each for the seed and a C program.
- **The model of section 6, after the fifth check** (`places.py`, `gen45.py` and `gen45.sh`, `net4\f19`), with the `efe.exe` of a24b0b4 (release, Windows): 780 functions of 79 IR files, 31 programs, the IR reader
  on six files, and 1,600 random programs, 3,200 runs, none wrong and no object left. In 500 of them (seeds 82 to 86) an old value goes back, whole or in part, also in loops and behind an `if`. The seed gets
  103 of these wrong, as well as `b1`, `b4`, `b5` and `b6` of the checker and the 45 programs that the checker had found. There the model with parts taken out gives what it gives without. If the first rule is left
  out, 35 of the 45 fault. The second shows in `b2` and `b3`, and once in 60 random programs. Of 90 planted mistakes 88 were noticed. The table of linear loops didn't change.
- **The two nets, after the fifth check:** the scan finds 130 of 130 planted pieces and accepts 35 harmless ones, the listings here, and of increment 1 (track/backend at 3045607) `raw.s`, `calls.s`, `slice.s` and
  the whole text of `slice.efe` with its runtime, 4,395 lines, as the checker had compiled it. In `regions.s` it finds `mov rax, rbp`, since that test calls `raw.frame()` in a function of its own. The third net accepts 42 right
  functions (not the `main` that calls them with bare numbers, so that they are in the IR) and the runtime of increment 1. Of 88 mistakes it finds 67, or 60 in a file that may call `plain`, `numbers`, `fresh` and `link`. (`plant.py` prints 26 for the checker's group, not 25: `tag4(xs)` in it is right code.) Of the checker's 47 lines it is still 42.
- **A console,** by the lead on 2026-12-25 (`_lead\probes\lead\console`): a console without a window, code page 437, on Windows 11. The interpreter showed `ä é ß ş €` and 40,000 times `é` right, and native programs of increment 1 wrongly.
  `GetConsoleMode` gave 0 for a file, a pipe and `NUL`. `WriteConsoleW` took 131,072 units in one call. The way of section 11 itself isn't built yet.
- **The third net's rule on frames,** in its second form: 13 wrong uses of a frame in a copy of `report.efe` are found, 2 loads are accepted, and 2 right reads through `raw.copy` and `raw.write_file` are refused, which nothing needs. The runtime of increment 1 and 40 other files get the same answer as before.
- **The second net after the seventh and the eighth check** (`scan.py`, `shape_all.py`, and `model.py` in `_lead\probes\backend-check8`): 214 planted pieces found, 62 harmless ones and 397 lines of listings accepted, and the texts of the slice too, but for the exception in `regions.s`. The random texts have the reviewer's 7 kinds of blocks, so other instructions weren't tried there.
- **The `bf16` kernel over every `f32`,** run by the lead on 2026-12-25 with the checker's corrected program (`backend-check\v3\lst\bf33.exe`, logs `bf33-0.log` and `bf33-80000000.log`):
  4,294,967,296 values with 16,777,214 NaNs, none wrong. The earlier figures are gone from the document, since those programs didn't save `xmm6` and `xmm7`. The two planted
  faults of then, something added to a NaN and no `0x40`, weren't repeated with it.
- The rules F12 and F13 were tried with `0.0`, `-0.0` and NaN in every position, in lanes and one at a time.
  The seed itself doesn't have them yet.

**Not covered:** parts taken out of their places across branches, which `moves.rs` also finds: the model does it in
straight code only. Tensors, layers and `grad` in the model: their steps were checked, but they weren't run, and
neither were most goldens. The listings in `llvm-mc`, and Efe's own assembler, since `ml64` reads another syntax. Linux, macOS,
another processor. Any figure for the speed of whole programs. Increments 7 to 9 (gradual code,
tensors, layers) are designed on paper, but for the kernels and layouts named in section 13.

No Rust or Efe code in the repository changed, so the test suite wasn't run.

### Where this stopped (2026-12-24, 19:19)

The owner stopped all tracks because usage ran low. Written by the lead from the commits and logs.

- **Done:** the three text fixes of the owner, the accepted departures without their marks (598ee6b), and B1 of the second check, what a write
  over a part that moved out does. B1 is committed as it stood, and nobody has checked it yet.
- **Run since then:** the 600 random programs for the new version of the model (`gen43.py` and `gen600.sh` in `_lead\probes\backend-design\own`).
- **Not checked by anybody else yet:** the corrections after the eighth check (`_lead\reviews\backend-70000e2.md`), which looked at those after the seventh. They follow the reviewer's own words, and their lines in `scan.py` and `net.py` were run by the lead only.
- **Still to do on `track/backend`,** after the owner's review of the slice: its scan (`scan.rs`) needs the rules on the ways through a function and on `rt.raw.top`, and those of the seventh check. Its author has them. The slice's own texts keep them already (`shape_all.py`: `raw.s`, the expected texts and 11 whole programs).
- **By the lead, after the check of the slice** (`_lead\reviews\backend-slice-3045607.md`): the scan let a store below the frame and a second prologue through. Section 6 has two rules
  for that now. The slice's author added a third: `[rsp]` before `sub rsp` and after `lea rsp, [rbp]` is the saved `rbp`. `scan.py` has 19 cases for the three, 3 harmless pieces beside. All 149 planted pieces are found (214 since the eighth check, and 62 harmless ones pass). The whole text of the slice, `raw.s`, `slice.s`, `calls.s` and the listings pass.
- **Done since then:** the findings of parts 2 to 5 of the third check (`_lead\reviews\backend-e8f7a4b.md`), all six points, and
  those of the fourth. The last of them, that each `print` goes out at once, is the owner's decision of 2026-12-25. Also all five points after the fifth.
- **Next,** before increment 4: parts that are taken out before a branch and put back after it, also with a `return` inside.
- With the seed of a24b0b4 only the checks for the third, the fourth and the fifth check, F17 and the model have run (section 6). The other figures here come from 17c4f1f.

## 7. Related Docs

- [`backend.md`](../self-hosting/backend.md), [`compiler.md`](../self-hosting/compiler.md),
  [`runtime.md`](../self-hosting/runtime.md), [`pre-freeze.md`](../self-hosting/pre-freeze.md)

**Still to do in files this track doesn't edit,** after the freeze: `compiler.md` should link to
`backend.md`, name the small `u8` and `bool` tensors before self-compilation, and drop the open
choices that are decided now. `memory/MEMORY.md` and `HANDOFF.md` need the decisions with their real numbers.
