# `efe build` says that decimal numbers aren't covered

- **Date:** 2026-12-29
- **Status:** implemented
- **Scope:** `crates/efe_cli/src/native.rs`, `crates/efe_cli/tests/build.rs`, a comment in `compiler/build.efe`, documents

## 1. Problem / Motivation

`efe build` refuses `let F = 1.5;`, and its message says that it covers "constants outside functions". Only the line for a bug report names the
type, `{float}`. The independent check of [step 3](2026-12-29-backend-globals-weak-integers.md) found this.

The owner asked for two things (decision 368): a message that says that a decimal number isn't covered, and the removal of the hint "this number has
no type yet", which no program gets any more, **unless step 4 needs it for numbers like `1.5`**. It does, so the hint stays (section 5).

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_cli/src/native.rs` | A note about decimal numbers, and a comment that says why the hint stays |
| `compiler/build.efe` | The same in the comment of `simple`. No code changed |
| `crates/efe_cli/tests/build.rs` | A test of the note, with and without a decimal number |
| `docs/self-hosting/backend.md` | Points step 4 to the list in section 5 |
| `docs/implementations/2026-12-29-backend-globals-weak-integers.md` | Points from its recommendation to this record |
| `CHANGELOG.md`, `memory/MEMORY.md` | The message; decision 368 and a TODO |

## 3. Implementation Approach

The backend's reason ends with the type that it refuses, as in ``can't compile `const` on `{float}` yet``. `is_decimal` in `native.rs` compares that
end with `{float}` and the six float types. If it is one of them, the report gets this line above the one for a bug report:

```text
= note: decimal numbers aren't covered yet: `f32`, `f64` and the other float types, and numbers without a type such as `1.5`
```

It names the types, since `let x: f32 = 1;` is refused as well. A container such as `list[f32]` doesn't get the note, because
its own type isn't covered either. A place in the library doesn't get it: the user doesn't see that code.

## 4. Mathematical / Statistical Details

None. Only a message changed.

## 5. Design Decisions

- **The hint "this number has no type yet" stays.** Step 4 still refuses a float without a type that becomes an `f32` while the program runs
  ([the plan](../self-hosting/backend.md#what-increment-2-needs)), and a type is what helps there. The IR shows it (run):

  | Program | What `half(F)`, with an `f32` parameter, reads | In step 4 |
  |---|---|---|
  | `let F = 1.5;` | `global.get @F : f32`, where `@F` is a `{float}` | Refused |
  | `let F: f32 = 1.5;` | `global.get @F : f32`, where `@F` is an `f32` | Nothing that step 4 refuses |

  Such a conversion can fail while the program runs, with an error that shows a float, and step 4 can't print one yet. With
  `let F = if yes() { 1e300 } else { 1.5 };`, `half(F)` gives ``runtime error: can't convert 1e300 to `f32`, whose largest finite value is
  3.4028235e38`` (run). For a plain `let F = 1.5;` the checker already knows that it fits, but the plan refuses the whole kind of op.

  A `let n = 1.5;` inside a function gives an `adapt` of a constant to `f32`. A type takes that away too.
- **Its code doesn't work for floats as it is.** Step 4 has to change this:
  - `ON_UNTYPED` in `native.rs` only knows `{integer}`, and so does `simple` in `compiler/build.efe`.
  - `simple` also looks for ``compile `adapt` yet``. Since step 3 covers `adapt` for whole numbers, the backend names it with a type,
    as in ``compile `adapt` on `f32` yet``.
  - Where a `global.get` changes the type, `facts.efe` probably words the refusal as ``compile `global.get` of `{float}` as `f32` yet``,
    and an `adapt` the same way. Both would need the hint. `print(1.5)` and a float that becomes a whole number must not get it, since
    step 4 refuses them with a type too.
  - `WHOLE` has no float type, `is_number` says no to `1.5`, and the advice is `let x: i64 = 5`.
  - The refused place is where the number is used, such as `F` in `half(F)`, and not the number. So the advice to give the *variable* a type counts.
- **Step 5 covers what step 4 refuses here.** The hint, with its tests, can go then.
- **The new note is for now.** Step 4 takes `f32`, `f64` and `{float}` out of it.
- **The list of what is covered stays.** `docs/reference.md` has the same words, and says right after them which constants are covered.
- **`fn f(a: f32)` gets two notes,** the one about "a parameter, the result or a variable" and the new one. The first says where, the second says what.

## 6. Verification

```text
cargo test --release -p efe_cli --test build --test docs --bin efe
cargo clippy --release -p efe_cli --all-targets -- -D warnings
```

- **The new test,** `a_decimal_number_is_explained` in `build.rs`, has nine programs with the note: constants outside functions with and without a type,
  a bare number, a whole number for an `f32`, a conversion to each of the four narrow types and a parameter. Two programs with lists don't get it.
- **Planted faults:** without `{float}`, without `bf16`, and with a type anywhere in the reason instead of at its end. The test noticed each.
- **No test was removed or changed.** Those of the hint stay with it.
- **The independent check,** by an agent that didn't write this: about 90 small programs, and no note was wrong or missing. It found that the list for
  step 4 lacked the `global.get`, and that the test lacked three of the narrow types. Both are in now.
- **Not tested:** that a place in the library gets no such note. No function of the library is refused for a decimal number today.
- **Not tried:** the hint with floats. Step 4 isn't started, so the table of section 5 rests on the IR and the plan.

## 7. Related Docs

- [`backend.md`](../self-hosting/backend.md), section 12
- [Step 3 of increment 2](2026-12-29-backend-globals-weak-integers.md)
