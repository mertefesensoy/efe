//! A type that names an element-type variable `E` does what the same type does with `E`
//! written out (decision 314).
//!
//! Each place where a value can meet such a type gets the same untyped value twice: in a
//! function whose types name `E`, which its other arguments settle, and in that function
//! with `u8`, `i64` or `f32` written instead. Both must print the same, give values of the
//! same type and stop with the same error. A struct's field and a layer's member can't name
//! `E` themselves, so there a generic struct's argument and a method's signature do.

mod common;

use std::fmt::Write;

use efe_interp::{Options, Stop};

/// `probe` prints a value, and then stops with its whole type in the error.
const HEAD: &str = "\
fn u(x) -> _ { x }
fn probe(r) { print(r); let q: list[bool] = u(push([], u(r))); }
struct H[type T] { v: T; }
enum P[type T] { One(v: T), Two(a: T, b: T) }
";

/// A value around a tensor, and its type.
const HOLDERS: [(&str, &str); 7] = [
    ("%", "%"),
    ("push([], %)", "list[%]"),
    ("[\"a\": %]", "map[str, %]"),
    ("Option.Some(v: %)", "Option[%]"),
    ("H(v: %)", "H[%]"),
    ("push([], H(v: %))", "list[H[%]]"),
    ("[\"a\": Option.Some(v: %)]", "map[str, Option[%]]"),
];

/// A place: its name, the parameters after the first two, the result, the body and the
/// arguments. `$T` is the type under test and `#` its element type; `$S` is a value that
/// has the type, and `$Z` the untyped one.
type Place = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

/// Places for a tensor and for what holds one.
#[rustfmt::skip]
const PLACES: &[Place] = &[
    ("param", "z: $T", "", "{ probe(z); }", "$Z"),
    ("two params", "s: $T, z: $T", "", "{ probe(z); }", "$S, $Z"),
    ("param after", "z: $T, s: $T", "", "{ probe(z); }", "$Z, $S"),
    ("list param", "z: list[$T]", "", "{ probe(z); }", "u(push([], $Z))"),
    ("return", "z", "-> $T", "{ z }", "$Z"),
    ("early return", "s, z", "-> $T", "{ if u(true) { return z; } s }", "$S, $Z"),
    ("return if", "s, z", "-> $T", "{ if u(false) { s } else { z } }", "$S, $Z"),
    ("let", "z", "", "{ let a: $T = z; probe(a); }", "$Z"),
    ("assign", "s: $T, z", "", "{ let mut a: $T = s; a = z; probe(a); }", "$S, $Z"),
    ("assign weak first", "z, w", "", "{ let mut a: $T = z; a = w; probe(a); }", "$Z, $Z"),
    ("assign unwritten", "s: $T, z", "", "{ let mut a = s; a = z; probe(a); }", "$S, $Z"),
    ("assign in loop", "s: $T, z", "", "{ let mut a: $T = s; for i in 0..2 { a = z; } probe(a); }", "$S, $Z"),
    ("let if", "s: $T, z", "", "{ let a: $T = if u(false) { s } else { z }; probe(a); }", "$S, $Z"),
    ("if result", "s: $T, z", "", "{ let a = if u(false) { s } else { z }; probe(a); }", "$S, $Z"),
    ("if result first", "s: $T, z", "", "{ let a = if u(true) { z } else { s }; probe(a); }", "$S, $Z"),
    ("match result", "s: $T, z", "", "{ let a = match u(1) { 0 => s, _ => z }; probe(a); }", "$S, $Z"),
    ("let match", "s: $T, z", "", "{ let a: $T = match u(1) { 0 => s, _ => z }; probe(a); }", "$S, $Z"),
    ("struct new", "z", "", "{ let b: H[$T] = H(v: z); probe(b); }", "$Z"),
    ("struct param", "b: H[$T]", "", "{ probe(b.v); }", "u(H(v: $Z))"),
    ("enum new", "z", "", "{ let b: Option[$T] = Option.Some(v: z); probe(b); }", "$Z"),
    ("enum two", "s: $T, z", "", "{ probe(P.Two(a: s, b: z)); }", "$S, $Z"),
    ("enum two back", "s: $T, z", "", "{ probe(P.Two(a: z, b: s)); }", "$S, $Z"),
    ("enum two written", "z, w", "", "{ let b: P[$T] = P.Two(a: z, b: w); probe(b); }", "$Z, $Z"),
    ("field write", "s: $T, z", "", "{ let mut b: H[$T] = H(v: s); b.v = z; probe(b); }", "$S, $Z"),
    ("field write unwritten", "s: $T, z", "", "{ let mut b = H(v: s); b.v = z; probe(b); }", "$S, $Z"),
    ("field write weak", "z, w", "", "{ let mut b: H[$T] = H(v: z); b.v = w; probe(b); }", "$Z, $Z"),
    ("field write param", "c: H[$T], z", "", "{ let mut b = c; b.v = z; probe(b); }", "u(H(v: $S)), $Z"),
    ("field in field", "c: H[H[$T]], z", "", "{ let mut b = c; b.v.v = z; probe(b); }", "u(H(v: H(v: $S))), $Z"),
    ("list literal", "s: $T, z", "", "{ probe([s, z]); }", "$S, $Z"),
    ("list literal back", "s: $T, z", "", "{ probe([z, s]); }", "$S, $Z"),
    ("list literal written", "z, w", "", "{ let l: list[$T] = push(push([], z), w); probe(l); }", "$Z, $Z"),
    ("push", "l: list[$T], z", "", "{ probe(push(l, z)); }", "u(push([], $S)), $Z"),
    ("push empty", "z", "", "{ let l: list[$T] = []; probe(push(l, z)); }", "$Z"),
    ("push mut", "z", "", "{ let mut l: list[$T] = []; l = push(l, z); l = push(l, z); probe(l); }", "$Z"),
    ("push empty weak", "l: list[$T], z", "", "{ probe(push(l, z)); }", "u(push([], $Z)), $Z"),
    ("insert", "l: list[$T], z", "", "{ probe(insert(l, 0, z)); }", "u(push([], $S)), $Z"),
    ("list set", "l: list[$T], z", "", "{ let mut m = l; m[0] = z; probe(m); }", "u(push([], $S)), $Z"),
    ("concat", "l: list[$T], z", "", "{ probe(concat(l, z)); }", "u(push([], $S)), u(push([], $Z))"),
    ("concat back", "l: list[$T], z", "", "{ probe(concat(z, l)); }", "u(push([], $S)), u(push([], $Z))"),
    ("map literal", "s: $T, z", "", "{ probe([\"a\": s, \"b\": z]); }", "$S, $Z"),
    ("map literal back", "s: $T, z", "", "{ probe([\"a\": z, \"b\": s]); }", "$S, $Z"),
    ("map set", "m: map[str, $T], z", "", "{ let mut n = m; n[\"b\"] = z; probe(n); }", "u([\"a\": $S]), $Z"),
    ("map set empty", "z", "", "{ let mut n: map[str, $T] = [:]; n[\"b\"] = z; probe(n); }", "$Z"),
    ("map replace", "m: map[str, $T], z", "", "{ let mut n = m; n[\"a\"] = z; probe(n); }", "u([\"a\": $S]), $Z"),
    ("get_or", "m: map[str, $T], z", "", "{ probe(get_or(m, \"b\", z)); }", "u([\"a\": $S]), $Z"),
    ("get", "m: map[str, $T]", "", "{ probe(get(m, \"a\")); }", "u([\"a\": $Z])"),
    ("map read", "m: map[str, $T]", "", "{ probe(m[\"a\"]); }", "u([\"a\": $Z])"),
    ("values", "m: map[str, $T]", "", "{ probe(values(m)); }", "u([\"a\": $Z])"),
    ("arm of param", "o: Option[$T]", "", "{ match o { Option.Some(v) => { probe(v); }, Option.None => {} } }", "u(Option.Some(v: $Z))"),
    ("arm of let", "z", "", "{ let o: Option[$T] = u(Option.Some(v: z)); match o { Option.Some(v) => { probe(v); }, Option.None => {} } }", "$Z"),
    ("arm of new", "s: $T, z", "", "{ match P.Two(a: s, b: z) { P.Two(a, b) => { probe(b); }, P.One(v) => {} } }", "$S, $Z"),
    ("for", "l: list[$T]", "", "{ for x in l { probe(x); } }", "u(push([], $Z))"),
    ("for of let", "z", "", "{ let l: list[$T] = z; for x in l { probe(x); } }", "u(push([], $Z))"),
    ("list read", "l: list[$T]", "", "{ probe(l[0]); }", "u(push([], $Z))"),
    ("last", "l: list[$T]", "", "{ probe(last(l)); }", "u(push([], $Z))"),
    ("method param", "z", "", "{ L(w: ones(1)).keep(y, z); }", "$Z"),
    ("method return", "z", "", "{ probe(L(w: ones(1)).give(y, z)); }", "$Z"),
    ("param of a callee", "z", "", "{ kept(y, z); }", "$Z"),
    ("return of a callee", "z", "", "{ probe(back(y, z)); }", "$Z"),
    ("return twice", "z", "-> $T", "{ back(y, z) }", "$Z"),
    ("while", "s: $T, z", "", "{ let mut a: $T = s; let mut n = 0; while n < 2 { a = z; n = n + 1; } probe(a); }", "$S, $Z"),
    ("slot param", "s: $T, z", "", "{ let mut a = s; if u(true) { a = z; } probe(a); }", "$S, $Z"),
    ("for writes", "l: list[$T], z", "", "{ let mut m = l; for i in 0..1 { m[i] = z; } probe(m); }", "u(push([], $S)), $Z"),
    ("remove", "l: list[$T], z", "", "{ probe(remove(push(l, z), 0)); }", "u(push([], $S)), $Z"),
    ("enum own let", "z", "", "{ let b: P[$T] = P.One(v: z); match b { P.One(v) => { probe(v); }, P.Two(a, b) => {} } }", "$Z"),
    ("match binds", "o: P[$T]", "", "{ let a = match o { P.One(v) => v, P.Two(a, b) => b }; probe(a); }", "u(P.Two(a: $Z, b: $Z))"),
    ("field of param", "b: H[$T]", "-> $T", "{ b.v }", "u(H(v: $Z))"),
    ("struct in struct", "z", "", "{ let b: H[H[$T]] = H(v: H(v: z)); probe(b); }", "$Z"),
];

/// Places for a tensor or a number alone.
#[rustfmt::skip]
const TENSOR_PLACES: &[Place] = &[
    ("eq", "s: tensor[#; 2], z", "", "{ probe(u(s == z)); }", "$S, $Z"),
    ("index set", "z", "", "{ let mut t = y; t[0] = z[0]; probe(t); }", "$Z"),
    ("index set all", "z", "", "{ let mut t = y; t[0..2] = z; probe(t); }", "$Z"),
    ("index set written", "z, w", "", "{ let mut t: tensor[#; 2] = z; t[1] = w[1]; probe(t); }", "$Z, $Z"),
    ("index set row", "z", "", "{ let mut t = [y, y]; t[1] = z; probe(t); }", "$Z"),
    ("array", "z", "", "{ probe([y, z]); }", "$Z"),
    ("add", "z", "", "{ probe(y + z); }", "$Z"),
    ("maximum", "z", "", "{ probe(maximum(y, z)); }", "$Z"),
    ("nested index set", "z", "", "{ let mut l: list[tensor[#; 2]] = push([], y); l[0][1] = z[0]; probe(l); }", "$Z"),
    ("field index set", "z", "", "{ let mut b: H[tensor[#; 2]] = H(v: y); b.v[1] = z[0]; probe(b); }", "$Z"),
    ("stack", "z", "", "{ let t: tensor[#; 2, 2] = [z, z]; probe(t); }", "$Z"),
    ("rank", "z", "", "{ let t: tensor[#; ..] = z; probe(t); }", "$Z"),
    ("open size", "z", "", "{ let t: list[tensor[#; _]] = push([], z); probe(t); }", "$Z"),
    ("product", "z", "", "{ probe(y @ z); }", "$Z"),
    ("conversion", "z", "", "{ probe(#(z)); }", "$Z"),
];

/// Places for a number alone, where the element type is an integer.
#[rustfmt::skip]
const INTEGER_PLACES: &[Place] = &[
    ("range", "z", "", "{ for i in y[0]..z { probe(i); } }", "$Z"),
    ("range in a variable", "z", "", "{ let r = y[0]..z; for i in r { probe(i); } }", "$Z"),
    ("literal pattern", "z: #", "", "{ match z { 2 => { probe(1); }, _ => { probe(z); } } }", "$Z"),
    ("contains", "l: list[#], z", "", "{ probe(contains(l, z)); }", "u(push([], $Z)), $Z"),
];

/// The untyped values, a tensor and a number of each kind: one that every type holds, one
/// that is too large for `u8` and that `f32` rounds, one too large for `i64`, one that can't
/// become a float, one that floats round, and one too large for `f32`.
const VALUES: [(&str, &str); 6] = [
    ("u([1, 2])", "u(2)"),
    ("u([16777217, 1])", "u(16777217)"),
    (
        "(u([1, 9223372036854775807]) + 1)",
        "(u(9223372036854775807) + 1)",
    ),
    ("(u([7, 9]) / 2)", "(u(7) / 2)"),
    ("u([0.1, 2.5])", "u(0.1)"),
    ("u([1e300, 0.1])", "u(1e300)"),
];

/// What settles `E`: a type, and an argument that has it or that settles it untyped.
const SETTLED: [(&str, &str); 5] = [
    ("u8", "u(u8([1, 2]))"),
    ("i64", "u(i64([1, 2]))"),
    ("f32", "u(f32([1, 2]))"),
    ("i64", "u([1, 2])"),
    ("f32", "u([1.5, 2.5])"),
];

/// A place with one type under test. Each spelling has a program, whose arguments say which
/// of [`VALUES`] and of [`SETTLED`] it uses.
#[derive(Clone, Copy)]
struct Case {
    place: &'static Place,
    holder: (&'static str, &'static str),
    /// The untyped value is a number, not a tensor.
    number: bool,
    /// The types to write out.
    types: &'static [&'static str],
}

/// What some places call.
const CALLED: [(&str, &str); 3] = [
    ("kept(", "fn kept(y: tensor[#; 2], z: $T) { probe(z); }\n"),
    ("back(", "fn back(y: tensor[#; 2], z) -> $T { z }\n"),
    (
        "L(",
        "\
layer L {
    param w: tensor[f32; 1];
    fn keep(self, y: tensor[#; 2], z: $T) { probe(z); }
    fn give(self, y: tensor[#; 2], z) -> $T { z }
}
",
    ),
];

impl Case {
    /// The program with `element` for the element type: `E`, or one of the types.
    fn program(&self, element: &str) -> String {
        let (_, params, ret, body, args) = self.place;
        let (item, numbers) = match self.number {
            true => ("#", "3"),
            false => ("tensor[#; 2]", "[3, 4]"),
        };
        let bound = match element {
            "E" if body.contains("y[0]..z") => "where E: int",
            "E" if ["y + z", "y @ z", "maximum"]
                .iter()
                .any(|op| body.contains(op)) =>
            {
                "where E: number"
            }
            _ => "",
        };
        let called = CALLED.iter().filter(|(call, _)| body.contains(call));
        let mut text: String = called.map(|(_, function)| *function).collect();
        let g = "fn g(x: tensor[#; 2], y: tensor[#; 2], ";
        text.push_str(&format!("{g}{params}) {ret} {bound} {body}\n"));
        text = text.replace("$T", &self.holder.1.replace('%', item));
        text = HEAD.to_owned() + &text.replace('#', element) + "fn value(k) -> _ {\n";
        for (i, (tensor, number)) in VALUES.iter().enumerate() {
            let value = if self.number { number } else { tensor };
            writeln!(text, "    if k == \"{i}\" {{ return {value}; }}").expect("a string");
        }
        text.push_str("    0\n}\nfn main(k: list[str]) {\n");
        let of = |item: &str| match self.holder.0 {
            "%" => item.to_owned(),
            h => format!("u({})", h.replace('%', item)),
        };
        for (i, (written, given)) in self.settled() {
            if element != "E" && element != written {
                continue;
            }
            let typed = of(&format!("u({written}({numbers}))"));
            let args = args.replace("$S", &typed).replace("$Z", &of("value(k[0])"));
            let mut call = format!("g({given}, {given}, {args})");
            if !ret.is_empty() {
                call = format!("probe({call})");
            }
            writeln!(text, "    if k[1] == \"{i}\" {{ {call}; return; }}").expect("a string");
        }
        text + "    print(\"no call\");\n}\n"
    }

    /// What settles `E` here, with its place in [`SETTLED`].
    fn settled(&self) -> impl Iterator<Item = (usize, (&'static str, &'static str))> {
        let types = self.types;
        let all = SETTLED.into_iter().enumerate();
        all.filter(move |(_, (written, _))| types.contains(written))
    }
}

/// Whether [`VALUES`] at `i` would settle `E` differently beside the untyped `given`.
fn settles(i: usize, written: &str, given: &str) -> bool {
    let value = VALUES[i].0;
    let other = value.contains("1e300")
        || value.contains("775807")
        || (written == "i64" && value.contains('.'));
    other && !given.contains(written)
}

/// What the program prints with these arguments, and the message of its error.
fn run(module: &efe_ir::Module, src: &str, args: &[String]) -> (String, String) {
    let options = Options::default();
    common::sound_with(module, args, src, &options);
    let mut out = Vec::new();
    let done = efe_interp::run_with_args(module, args, &mut out, &options);
    let error = match done {
        Ok(_) => String::new(),
        Err(Stop::Error(e)) => e.message,
        Err(other) => panic!("unexpected stop: {other:?}"),
    };
    assert!(!error.starts_with("internal error"), "{error}:\n{src}");
    (String::from_utf8(out).expect("UTF-8 output"), error)
}

/// `message` with `E` as `written`, and without what `E` stands for.
fn unnamed(message: &str, written: &str) -> String {
    let mut text = message.replace(&format!("E = {written}, "), "");
    text = text.replace(&format!(" (with E = {written})"), "");
    for (from, to) in [("[E;", "["), ("[E]", "["), ("`E`", "`"), (" E]", " ")] {
        text = text.replace(from, &format!("{to}{written}{}", &from[from.len() - 1..]));
    }
    text
}

/// Whether two errors are the same. Where a call settles a type, its error also names the
/// argument, as in "argument `z` of `g` can't become `H[u8]`: ", and the field in it.
fn same_error(named: &str, want: &str, written: &str) -> bool {
    let named = unnamed(named, written);
    if named == want {
        return true;
    }
    let argument = named.strip_prefix("argument `");
    let Some((what, why)) = argument.and_then(|rest| rest.split_once("`: ")) else {
        return false;
    };
    let field = why.strip_prefix("field `v` is ");
    let number = field.and_then(|f| f.split_once(", and ")).map(|(n, _)| n);
    let converted = |n| want.starts_with(&format!("can't convert {n} to `{written}`, "));
    what.contains("` of `") && (why == want || number.is_some_and(converted))
}

/// Compares both spellings for each value: whether one gave a value, how many there are,
/// and where the two differ.
fn compare(case: &Case) -> (bool, usize, Vec<String>) {
    let lowered = |element: &str| {
        let src = case.program(element);
        let module = efe_ir::lower_source(&src);
        let module = module.unwrap_or_else(|| panic!("this must check clean:\n{src}"));
        (src, module)
    };
    let (src, named) = lowered("E");
    let (mut gave, mut count, mut found) = (false, 0, Vec::new());
    for ty in case.types {
        let (plain_src, plain) = lowered(ty);
        for (i, (written, given)) in case.settled().filter(|(_, (w, _))| w == ty) {
            for value in (0..VALUES.len()).filter(|v| !settles(*v, written, given)) {
                let args = [value.to_string(), i.to_string()];
                let got = run(&named, &src, &args);
                let want = run(&plain, &plain_src, &args);
                assert!(!want.0.contains("no call"), "{plain_src}");
                gave |= !want.0.is_empty();
                count += 1;
                if got.0 != want.0 || !same_error(&got.1, &want.1, written) {
                    let what = format!("{}, {given} and {written}, value {value}", case.place.0);
                    found.push(format!("{what}\n E: {got:?}\n w: {want:?}\n{src}"));
                }
            }
        }
    }
    (gave, count, found)
}

/// Every place with every holder. A number is tried in the first five alone.
fn cases() -> Vec<Case> {
    let (one, all) = (&HOLDERS[..1], &["u8", "i64", "f32"][..]);
    let mut cases = Vec::new();
    for (places, holders, numbers, types) in [
        (PLACES, &HOLDERS[..], &[false][..], all),
        (PLACES, &HOLDERS[..5], &[true], all),
        (TENSOR_PLACES, one, &[false], all),
        (INTEGER_PLACES, one, &[true], &["u8", "i64"]),
    ] {
        for place in places {
            for &holder in holders {
                cases.extend(numbers.iter().map(|&number| Case {
                    place,
                    holder,
                    number,
                    types,
                }));
            }
        }
    }
    cases
}

#[test]
fn a_named_element_type_does_what_the_written_one_does() {
    let cases = cases();
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
    let done: Vec<_> = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..threads)
            .map(|t| {
                let mine = cases.iter().skip(t).step_by(threads);
                let work = move || mine.map(|c| (c.place.0, compare(c))).collect::<Vec<_>>();
                std::thread::Builder::new()
                    .stack_size(efe_interp::STACK_SIZE)
                    .spawn_scoped(scope, work)
                    .expect("spawn a part")
            })
            .collect();
        let joined = parts.into_iter().map(|p| p.join().expect("a part"));
        joined.flatten().collect()
    });
    let count: usize = done.iter().map(|(_, (_, n, _))| n).sum();
    let found: Vec<&String> = done.iter().flat_map(|(_, (_, _, found))| found).collect();
    println!(
        "{count} values in {} cases, {} differ",
        cases.len(),
        found.len()
    );
    for d in found.iter().take(5) {
        println!("{d}");
    }
    assert!(found.is_empty(), "the two spellings differ");
    let places = [PLACES, TENSOR_PLACES, INTEGER_PLACES].concat();
    for place in places {
        let gave = done
            .iter()
            .any(|(name, (gave, ..))| *gave && *name == place.0);
        assert!(gave, "`{}` never gives a value", place.0);
    }
}
