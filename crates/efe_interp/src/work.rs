//! Counts the comparisons of values and types that checks make, in this
//! crate's unit tests only (decision 260).
//!
//! A check that walked a list's items would allocate and copy nothing, so
//! neither [`crate::Stats`] nor a count of allocated bytes would show it.
//! [`compared`] is called wherever a value or a carried type is compared or
//! read: [`crate::carried::Types::of_value`], `Types::add`, and the
//! interpreter's `fit` and `conform`. Outside the unit tests it is empty.

#[cfg(test)]
thread_local! {
    static COMPARED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// One value or type was compared or read.
#[inline(always)]
pub(crate) fn compared() {
    #[cfg(test)]
    COMPARED.with(|c| c.set(c.get() + 1));
}

#[cfg(test)]
mod tests {
    use super::COMPARED;
    use crate::Options;

    /// The comparisons `src` makes while it runs, checking its output.
    fn comparisons(src: &str, want: usize) -> u64 {
        let module =
            efe_ir::lower_source(src).unwrap_or_else(|| panic!("must check clean:\n{src}"));
        let (out, count) = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(crate::STACK_SIZE)
                .spawn_scoped(scope, || {
                    let mut out = Vec::new();
                    let before = COMPARED.get();
                    let stats = crate::run(&module, &mut out, &Options::default()).expect("runs");
                    assert!(stats.copies <= 1, "{} copies in\n{src}", stats.copies);
                    (out, COMPARED.get() - before)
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
}
