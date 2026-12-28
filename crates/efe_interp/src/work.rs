//! Counts the comparisons of values and types that checks make, in this
//! crate's unit tests only (decision 260).
//!
//! A check that walked a list's items would allocate and copy nothing, so
//! neither [`crate::Stats`] nor a count of allocated bytes would show it.
//! [`compared`] is called wherever a value or a carried type is compared or
//! read: [`crate::carried::Types::of_value`], `Types::add`, each step of
//! `Types::join` and `Types::settle`, and the interpreter's `fit` and `conform`, and wherever an untyped number is
//! compared with the types' limits (`crate::misfits`). [`walked`] is called for each entry
//! that a walk over a map reads. Outside the unit tests both are empty.

#[cfg(test)]
thread_local! {
    static COMPARED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static WALKED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// One value or type was compared or read.
#[inline(always)]
pub(crate) fn compared() {
    #[cfg(test)]
    COMPARED.with(|c| c.set(c.get() + 1));
}

/// One entry of a map was read by a walk over the map (`crate::map::MapVal::iter`).
#[inline(always)]
pub(crate) fn walked() {
    #[cfg(test)]
    WALKED.with(|c| c.set(c.get() + 1));
}

#[cfg(test)]
mod tests {
    use super::{COMPARED, WALKED};
    use crate::Options;

    /// The comparisons `src` makes while it runs, checking its output.
    fn comparisons(src: &str, want: usize) -> u64 {
        work(src, want).0
    }

    /// The comparisons `src` makes and the entries of maps that it walks over, checking its
    /// output.
    fn work(src: &str, want: usize) -> (u64, u64) {
        let module =
            efe_ir::lower_source(src).unwrap_or_else(|| panic!("must check clean:\n{src}"));
        let (out, count) = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(crate::STACK_SIZE)
                .spawn_scoped(scope, || {
                    let mut out = Vec::new();
                    let before = (COMPARED.get(), WALKED.get());
                    let stats = crate::run(&module, &mut out, &Options::default()).expect("runs");
                    assert!(stats.copies <= 1, "{} copies in\n{src}", stats.copies);
                    let walked = WALKED.get() - before.1;
                    (out, (COMPARED.get() - before.0, walked))
                })
                .expect("spawn the interpreter's thread")
                .join()
                .expect("the interpreter's thread finished")
        });
        assert_eq!(String::from_utf8_lossy(&out), format!("{want}\n"));
        count
    }

    /// Asserts that `4 * n` steps make about four times the comparisons of
    /// `n`: a walk over the items at each step would make about sixteen.
    fn linear(name: &str, n: usize, make: impl Fn(usize) -> String) {
        let (small, large) = (comparisons(&make(n), n), comparisons(&make(4 * n), 4 * n));
        let ratio = large as f64 / small as f64;
        eprintln!("{name}: {small} comparisons, then {large}: {ratio:.2}x");
        assert!(small >= n as u64, "{name}: nothing was counted");
        assert!(ratio < 5.0, "{name}: {ratio:.1}x, not linear");
    }

    // Building and writing members look at the type a list or map carries,
    // never at its items (decision 253).

    #[test]
    fn building_a_struct_costs_the_same_at_any_length() {
        linear("a struct built around the list each step", 500, |n| {
            format!(
                "struct P[N] {{ a: list[tensor[f32; N]]; k: i64; }}
                 fn mk(l, i: i64) -> P {{ P(a: l, k: i) }}
                 fn main() {{
                     let e: list[tensor[f32; 2]] = [];
                     let mut q = mk(e, 0);
                     for i in 0..{n} {{ q = mk(push(q.a, zeros(2)), i); }}
                     print(len(q.a));
                 }}"
            )
        });
    }

    #[test]
    fn writing_a_list_field_costs_the_same_at_any_length() {
        linear("the list written back to its field", 500, |n| {
            format!(
                "struct Q[N] {{ a: list[tensor[f32; N]]; b: tensor[f32; N]; }}
                 fn two() -> Q[2] {{ let l: list[tensor[f32; 2]] = [ones(2)]; Q(a: l, b: ones(2)) }}
                 fn grow(q: Q) -> i64 {{
                     let mut p = q;
                     for i in 0..{n} {{ p.a = push(p.a, zeros(2)); }}
                     len(p.a) - 1
                 }}
                 fn main() {{ print(grow(two())); }}"
            )
        });
    }

    #[test]
    fn writing_a_map_field_costs_the_same_at_any_length() {
        linear("a map in a field", 500, |n| {
            format!(
                "struct M[N] {{ m: map[i64, tensor[f32; N]]; b: tensor[f32; N]; }}
                 fn grow(q: M) -> i64 {{
                     let mut p = q;
                     for i in 0..{n} {{ p.m[i] = zeros(2); }}
                     len(p.m)
                 }}
                 fn main() {{ let m: map[i64, tensor[f32; 2]] = [:]; print(grow(M(m: m, b: ones(2)))); }}"
            )
        });
    }

    /// Decision 292: what a check needs of the untyped numbers that moved out is
    /// found once, and kept up to date. These fit most types, so finding them
    /// again at each step would allocate nothing.
    #[test]
    fn keeping_misfits_costs_the_same_at_any_length() {
        for (name, body) in [
            ("a push", "xs = push(xs, x);"),
            ("a push and a write", "xs = push(xs, x); xs[i] = x;"),
            (
                "a push, a removal and a push",
                "xs = remove(push(push(xs, x), x), i);",
            ),
        ] {
            linear(name, 500, |n| {
                format!(
                    "struct G[type T] {{ l: list[T]; v: T; }}
                     fn u(x) -> _ {{ x }}
                     fn go(g0: G[_], x) {{
                         let mut g = g0;
                         for i in 0..{n} {{ let mut xs = g.l; {body} g.v = x; g.l = xs; }}
                         print(len(g.l) - 1);
                     }}
                     fn main() {{ go(G(l: push([], u(1)), v: u(2)), u(3)); }}"
                )
            });
        }
    }

    /// Decision 313: a write into an untyped tensor has to know whether a number in it needs
    /// a `u64`. The only one here is the last, so looking for it at each write would read
    /// the whole tensor each time.
    #[test]
    fn writing_an_untyped_u64_tensor_costs_the_same_at_any_length() {
        linear("a write into an untyped `u64` tensor", 500, |n| {
            format!(
                "fn u(x) -> _ {{ x }}
                 fn main() {{
                     let mut t = expand(u(9223372036854775807) + 1, {n});
                     for i in 0..{n} - 1 {{ t[i] = i; }}
                     print(len(t));
                 }}"
            )
        });
    }

    /// Decision 192: a typed push compares the item's carried type with the
    /// list's, never with the items already there.
    #[test]
    fn a_typed_push_costs_the_same_at_any_length() {
        linear("a typed push of a generic value", 500, |n| {
            format!(
                "fn add(xs: list[Option[i64]], i: i64) -> list[Option[i64]] {{
                     push(xs, Option.Some(v: i))
                 }}
                 fn main() {{
                     let mut xs: list[Option[i64]] = [];
                     for i in 0..{n} {{ xs = add(xs, i); }}
                     print(len(xs));
                 }}"
            )
        });
    }

    /// Decision 272: an item read from a container that carries `_` is
    /// compared with its type, and nothing else of the container is, nor the
    /// items of a list that is itself the item.
    #[test]
    fn reading_an_item_costs_the_same_at_any_length() {
        for (name, body) in [
            (
                "the last item",
                "l = push(l, ones(2)); s = s + len(last(l)) - 2;",
            ),
            (
                "a list in a list",
                "g[0] = push(g[0], ones(2)); s = s + len(g[0][0]) - 2;",
            ),
            (
                "a generic call's result",
                "l = push(l, ones(2)); s = s + len(first(l)) - 2;",
            ),
            (
                "a map's list",
                "m[\"a\"] = push(get_or(m, \"a\", []), ones(2)); s = s + len(m[\"a\"][0]) - 2;",
            ),
        ] {
            linear(name, 500, |n| {
                format!(
                    "fn any(x) -> _ {{ x }}
                     fn open() -> list[tensor[f32; _]] {{ let k = 2; let l: list[tensor[f32; _]] = [ones(k)]; l }}
                     fn first[type T](l: list[T]) -> T {{ l[0] }}
                     fn go(n: i64, l0: list[tensor[f32; 2]], g0: list[list[tensor[f32; 2]]], m0: map[str, list[tensor[f32; 2]]]) {{
                         let mut l = l0;
                         let mut g = g0;
                         let mut m = m0;
                         let mut s = n;
                         for i in 0..n {{ {body} }}
                         print(s);
                     }}
                     fn main() {{ go({n}, any(open()), any([open()]), any([\"a\": open()])); }}"
                )
            });
        }
    }

    /// Decision 305: a lookup refuses a key of another type, and where the checker has
    /// compared the types already, finding or missing a key compares none.
    #[test]
    fn a_typed_lookup_compares_no_types() {
        // `#` stands for the number that a key is made of.
        for (ty, key) in [
            ("i64", "0 + #"),
            ("u8", "u8(#)"),
            ("str", "str(#)"),
            ("E", "E.B(n: #)"),
            ("Option[i64]", "Option.Some(v: #)"),
            ("list[i64]", "push([], #)"),
            ("P", "P(a: #, b: true)"),
            ("Box[list[i64]]", "Box(v: push([], #))"),
        ] {
            let of = |n: &str| key.replace('#', n);
            let count = |rounds: usize| {
                comparisons(
                    &format!(
                        "enum E {{ A, B(n: i64) }}
                         struct P {{ a: i64; b: bool; }}
                         struct Box[type T] {{ v: T; }}
                         fn any[type K, type V](m: map[K, V], k: K) -> bool where K: key {{
                             let mut found = false;
                             for i in 0..{rounds} {{ found = has(m, k); }}
                             found
                         }}
                         fn go(m0: map[{ty}, i64], k: {ty}, no: {ty}) {{
                             let mut m = m0;
                             let mut s = 0;
                             for i in 0..{rounds} {{
                                 if has(m, k) && !has(m, no) {{ s = s + m[k]; }}
                                 match get(m, k) {{ Option.Some(v: v) => {{ s = s + v; }}, Option.None => {{}}, }}
                                 m[k] = m[k] + 1;
                                 m[k] = get_or(m, k, 0) - 1;
                             }}
                             if any(m, k) {{ print(s); }}
                         }}
                         fn main() {{
                             let mut m: map[{ty}, i64] = [:];
                             for i in 0..3 {{ m[{}] = 1; }}
                             go(m, {}, {});
                         }}",
                        of("i"),
                        of("2"),
                        of("7"),
                    ),
                    2 * rounds,
                )
            };
            let (few, many) = (count(10), count(40));
            eprintln!("{ty}: {few} comparisons for 10 rounds, {many} for 40");
            assert_eq!(few, many, "{ty}");
        }
    }

    /// Decision 204: an insert where the checker knows the types, into a map that carries
    /// them, compares no types and reads no other entry. The same loop into a map without
    /// known types compares some at every insert, and `keys` reads every entry, so both
    /// counts see what they are for. `tests/allocations.rs` counts the loop's bytes.
    #[test]
    fn a_typed_insert_compares_no_types() {
        let count = |ty: &str, item: &str, n: usize| {
            work(
                &format!(
                    "struct P {{ a: i64; b: bool; }}
                     fn main() {{
                         let item = {item};
                         let mut m: {ty} = [:];
                         for i in 0..{n} {{ m[i] = item; }}
                         print(len(m));
                     }}"
                ),
                n,
            )
        };
        for (item, ty) in [
            ("7", "i64"),
            ("\"a\"", "str"),
            ("P(a: 1, b: true)", "P"),
            ("Option.Some(v: 1)", "Option[i64]"),
            ("[1, 2]", "tensor[i64; 2]"),
        ] {
            let ty = format!("map[i64, {ty}]");
            let (few, many) = (count(&ty, item, 100), count(&ty, item, 400));
            let untyped = count("_", item, 400);
            eprintln!("{ty}: {few:?} for 100 inserts, {many:?} for 400, {untyped:?} untyped");
            assert_eq!(few, many, "{ty}");
            assert!(
                untyped.0 >= 400,
                "{ty}: {untyped:?} for 400 untyped inserts"
            );
        }
        let walk = "fn main() { let mut m: map[i64, i64] = [:]; for i in 0..40 { m[i] = len(keys(m)); } print(len(m)); }";
        assert_eq!(work(walk, 40).1, 39 * 40 / 2);
    }

    /// Untyped keys that a key with a type settles are found once, not at each lookup.
    #[test]
    fn a_lookup_among_untyped_keys_costs_the_same_at_any_length() {
        linear("a map with untyped keys", 500, |n| {
            format!(
                "fn u(x) -> _ {{ x }}
                 fn main() {{
                     let mut m = u([:]);
                     for i in 0..{n} {{ m[u(300)] = 1; m[u(len(m))] = 1; }}
                     let mut s = 0;
                     for i in 0..{n} {{ if has(m, u(1_u16)) {{ s = s + 1; }} }}
                     print(s);
                 }}"
            )
        });
    }

    /// Decision 308: a value settles its type at every level where its numbers take
    /// one. The type of each level is a part of the one above, and is settled once.
    #[test]
    fn converting_a_deep_value_costs_the_same_at_each_level() {
        for (name, first, second) in [
            ("untyped after typed", "1_u8", "1"),
            ("typed after untyped", "1", "1_u8"),
        ] {
            linear(name, 500, |n| {
                format!(
                    "fn deep(x) -> _ {{ let mut l: _ = x; for i in 0..{n} {{ l = push([], l); }} l }}
                     fn main() {{ print(len(push(push([], deep({first})), deep({second}))) - 2 + {n}); }}"
                )
            });
        }
    }
}
