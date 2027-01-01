//! What the random programs of `random.rs` have beside the ops of increment 1, if they are made by
//! `wide_sample`: every whole type, `f32` and `f64`, numbers without a type, bits, `**`, `match`,
//! loops over ranges, and globals.
//!
//! **Two things are dealt here.** Each form of `deals` stands once in two seeds in a row, at the
//! start of a function that case 0 runs, so it is compiled and it also runs. And each error of
//! `faults` has a case of its own in one of the two.
//!
//! **Numbers without a type** come from globals that only the running program knows, like
//! `let ONE = if yes(1) { 1 } else { 2 };`. The checker computes what it can see, and would refuse
//! much of it.
//!
//! **No program shows the bits of a NaN,** because the processor may give another one than the
//! interpreter has. `bits32` and `bits64` of `part.efe` give 1 for each of them.

use super::super::nested;
use super::super::whole::Type;
use super::{Case, Deck, Form, Function, MOST, Step, Text, Ty, Var, Writer, open, whole};
use Ty::{Bool, F32, F64, I4, I8, I16, I32, I64, Real, Str, U8, U16, U32, U64, Unit, Whole};

/// How the error of one open block too many starts.
pub const BLOCKS: &str = "too deeply nested: more than 5000 blocks";

pub(super) const WHOLE: &[Ty] = &[I4, I8, I16, I32, I64, U8, U16, U32, U64];
/// What a parameter can be.
pub(super) const VALUES: &[Ty] = &[
    I4, I8, I16, I32, I64, U8, U16, U32, U64, F32, F64, Bool, Str,
];
/// What a `let` can bind. A number without a type would get one there.
pub(super) const BOUND: &[Ty] = &[
    I4, I8, I16, I32, I64, I64, U8, U16, U32, U64, F32, F64, Bool, Str, Unit,
];
/// What a `print` shows.
pub(super) const SHOWN: &[Ty] = &[
    I4, I8, I16, I32, I64, U8, U16, U32, U64, F32, F64, F32, F64, Bool, Str, Unit, Whole, Whole,
    Real, Real,
];

/// What the second kind of programs has in `Writer`.
pub(super) struct Wide {
    seed: u64,
    /// The forms that no function has yet, and how many there were.
    deals: Vec<Deal>,
    all: usize,
    /// The globals, as the entry file names them.
    globals: Vec<Var>,
    /// The error that the next call of `fail_here` plants, and what the last one says.
    fault: Option<Fault>,
    failed: Option<Case>,
}

// ----- What is dealt -----

/// A form that a program has to have.
#[derive(Clone, Copy, Debug)]
enum Deal {
    Value(Form, Ty),
    Global(Ty),
    /// A local constant without a type, of the second kind, becomes the first one.
    Adapt(Ty, Ty),
    /// A range with bounds of this type, printed and looped over.
    Range(Ty),
}

const SUMS: [Form; 5] = [Form::Add, Form::Sub, Form::Mul, Form::Div, Form::Rem];
const MATHS: [&str; 5] = ["abs", "sqrt", "round", "floor", "ceil"];
const BITS: [&str; 3] = ["&", "|", "^"];
const WRAPPING: [&str; 3] = ["wrapping_add", "wrapping_sub", "wrapping_mul"];
const COMPARE: [&str; 6] = ["==", "!=", "<", ">", "<=", ">="];

/// The type with the bits of a number, if it has any.
fn bits_of(ty: Ty) -> Option<Ty> {
    Some(match ty {
        I8 | U8 => U8,
        I16 | U16 => U16,
        I32 | U32 | F32 => U32,
        I64 | U64 | F64 => U64,
        _ => return None,
    })
}

/// How many bits a whole type has. A number without one counts as 64.
fn width(ty: Ty) -> u64 {
    let Type { low, high, .. } = ty.limits();
    if ty == Whole {
        64
    } else {
        (high - low + 1).ilog2().into()
    }
}

/// The ways to make a number of the type. Conversions come on top.
fn ways(ty: Ty) -> Vec<Form> {
    let mut out = SUMS.to_vec();
    out.extend([Form::Neg, Form::If, Form::MatchAny]);
    if ty.is_float() {
        out.extend(MATHS.map(Form::Maths));
    } else {
        out.extend([Form::Not, Form::Power, Form::Shift("<<"), Form::Shift(">>")]);
        out.extend(BITS.map(Form::Bits));
        out.push(Form::Maths("abs"));
    }
    if matches!(ty, F32 | F64 | I8 | I16 | I32 | I64) {
        out.push(Form::FromBits);
    }
    if !ty.is_untyped() {
        out.push(Form::Meet);
        if !ty.is_float() {
            out.extend(WRAPPING.map(Form::Wrapping));
        }
    }
    out
}

/// Every type that a value can be converted from.
fn sources() -> Vec<Ty> {
    [WHOLE, &[Bool, F32, F64, Whole, Real]].concat()
}

/// Every form, each once, but for the conversions: of those, each type is there as what it was and
/// as what it becomes.
fn deals() -> Vec<Deal> {
    let mut out = Vec::new();
    let numbers = [WHOLE, &[F32, F64, Whole, Real]].concat();
    for &ty in &numbers {
        out.extend(ways(ty).into_iter().map(|form| Deal::Value(form, ty)));
        out.extend(COMPARE.map(|op| Deal::Value(Form::Compare(op, ty), Bool)));
        out.push(Deal::Global(ty));
        if let Some(bits) = bits_of(ty) {
            out.push(Deal::Value(Form::ToBits(ty), bits));
        }
        if !ty.is_float() {
            out.extend(["round", "floor", "ceil"].map(|f| Deal::Value(Form::Maths(f), ty)));
            out.extend([Deal::Range(ty), Deal::Value(Form::Match(ty), I64)]);
        }
        if !ty.is_untyped() {
            out.push(Deal::Adapt(ty, Whole));
        }
    }
    out.extend([F32, F64].map(|ty| Deal::Adapt(ty, Real)));
    out.extend([F32, F64].map(|ty| Deal::Value(Form::From(U64), ty)));
    out.push(Deal::Adapt(Real, Whole));
    for ty in [Bool, Str, Unit] {
        out.extend([Deal::Value(Form::If, ty), Deal::Global(ty)]);
    }
    for form in [
        Form::Not,
        Form::And,
        Form::Or,
        Form::Meet,
        Form::Match(Bool),
        Form::MatchNone,
        Form::Compare("==", Bool),
        Form::Compare("!=", Bool),
    ] {
        out.push(Deal::Value(form, Bool));
    }
    out.push(Deal::Value(Form::Block, Unit));
    // Each step of 5 in a list of 12 and one of 14 types meets other pairs.
    let (to, from) = ([WHOLE, &[Bool, F32, F64]].concat(), sources());
    for n in 0..28 {
        out.push(Deal::Value(
            Form::From(from[n % from.len()]),
            to[(n * 5 + n / 14) % to.len()],
        ));
    }
    out
}

// ----- Errors -----

/// An error. Where a type isn't named, or an op, chance decides.
#[derive(Clone, Copy, Debug)]
enum Fault {
    Overflow(Ty, &'static str),
    /// `/` or `%`, in this type.
    Zero(&'static str, Ty),
    NegativePower,
    /// Past 128 bits.
    LargePower(bool),
    NegativeCount(&'static str),
    /// The count has a sign, or none, or no type.
    LargeCount(&'static str, Count),
    /// To this type, from one with a sign or from one without.
    Convert(Ty, bool),
    ConvertUntyped,
    CutOff(Ty),
    NaN,
    /// The one float just past the largest number that has no point in its error.
    Edge(Ty),
    Adapt(Ty),
    /// A global without a type meets a type, with a sign or without one.
    Global(bool),
    /// The same with a number that a bit operation has made.
    Marked,
    /// An op on numbers without a type, and how the error starts.
    Untyped(&'static str, &'static str),
    /// A number that `/` has made becomes a float, from a global or a local constant.
    Divided(Ty, bool),
    LargeFloat(bool),
    OpenRange,
    FirstNumber(Ty),
    LastNumber(Ty),
    /// The same with a start that has a sign and an end that has none. The backend has other code for it.
    LastOfTwo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Count {
    Signed,
    Unsigned,
    Untyped,
}

/// The ops whose result doesn't fit, by type. `i64`, `u64` and the product of two `u32` have checks
/// and reports of their own, and the other types share theirs. "far" is `*` of the two largest numbers:
/// of two `u32` it is above 2^63, and of two `u64` above 2^127.
const OVERFLOWS: [(Ty, &[&str]); 9] = [
    (I4, &["+", "neg", "**"]),
    (I8, &["-", "*", "/"]),
    (I16, &["*", "abs", "neg"]),
    (I32, &["+", "-", "**"]),
    (I64, &["+", "-", "*", "neg", "/", "abs", "**"]),
    (U8, &["+", "neg"]),
    (U16, &["-", "*"]),
    (U32, &["+", "*", "far", "**"]),
    (U64, &["+", "-", "*", "far", "neg", "**"]),
];

/// The ops on numbers without a type that fail, and how their errors start. `W` is any number.
const UNTYPED: [(&str, &str); 15] = [
    ("HUGE + ONE", "`+` overflows `u64`: 18446744073709551616 is"),
    ("LOW - TWO", "`-` overflows `i64`: -9223372036854775810 is"),
    ("HUGE * TWO", "`*` overflows `u64`: 36893488147419103230 is"),
    (
        "LOW * THREE",
        "`*` overflows `i64`: -27670116110564327424 is",
    ),
    ("-HUGE", "`-` overflows `i64`: -18446744073709551615 is"),
    (
        "-ONE ^ HUGE",
        "`^` overflows `i64`: -18446744073709551616 is",
    ),
    ("TWO ** 64", "`**` overflows `u64`: 18446744073709551616 is"),
    (
        "HUGE ** THREE",
        "`18446744073709551615 ** 3` overflows `i64`, which",
    ),
    (
        "HUGE * HUGE",
        "`18446744073709551615 * 18446744073709551615` overflows `i64`, which",
    ),
    ("W / NIL", "integer division by zero"),
    ("W % NIL", "integer remainder by zero"),
    ("W << (ONE - TWO)", "a shift count can't be negative: -1"),
    ("W >> (ONE + 63)", "shift count 64 is out of range for `"),
    (
        "HUGE << (ONE + 63)",
        "shift count 64 is out of range for `u64`",
    ),
    (
        "TWO ** -ONE",
        "an integer can't be raised to a negative power: 2 ** -1",
    ),
];

fn faults() -> Vec<Fault> {
    let mut out = Vec::new();
    for (ty, ops) in OVERFLOWS {
        out.extend(ops.iter().map(|op| Fault::Overflow(ty, op)));
    }
    for &ty in WHOLE {
        out.extend([Fault::CutOff(ty), Fault::Adapt(ty)]);
        for signed in [true, false] {
            // `i64` has every number of a type with a sign, and `u64` those of one without.
            if ty != if signed { I64 } else { U64 } {
                out.push(Fault::Convert(ty, signed));
            }
        }
    }
    for op in ["/", "%"] {
        out.extend([I64, I16, U64].map(|ty| Fault::Zero(op, ty)));
    }
    for signed in [true, false] {
        out.extend([Fault::LargePower(signed), Fault::Global(signed)]);
    }
    for op in ["<<", ">>"] {
        out.push(Fault::NegativeCount(op));
        out.extend([Count::Signed, Count::Unsigned].map(|of| Fault::LargeCount(op, of)));
    }
    for global in [true, false] {
        out.extend([F32, F64, Real].map(|ty| Fault::Divided(ty, global)));
        out.push(Fault::LargeFloat(global));
    }
    for ty in [U64, Whole] {
        out.extend([Fault::FirstNumber(ty), Fault::LastNumber(ty)]);
    }
    out.extend([
        Fault::LargeCount("<<", Count::Untyped),
        Fault::ConvertUntyped,
        Fault::NegativePower,
        Fault::NaN,
        Fault::Edge(I64),
        Fault::Edge(U64),
        Fault::Marked,
        Fault::OpenRange,
        Fault::LastOfTwo,
    ]);
    out.extend(UNTYPED.map(|(text, start)| Fault::Untyped(text, start)));
    out
}

/// What stops: a value of this type, or a loop over this range.
enum What {
    Value(Ty, String),
    Loop(String),
}

/// The code of an error.
struct Planted {
    /// A `let` that comes before.
    before: Option<String>,
    what: What,
    /// How the message starts, and what else it has.
    start: String,
    part: String,
}

impl Planted {
    fn value(ty: Ty, text: String, start: impl Into<String>, part: impl Into<String>) -> Self {
        Self {
            before: None,
            what: What::Value(ty, text),
            start: start.into(),
            part: part.into(),
        }
    }
}

impl Writer {
    /// A writer of the second kind of programs.
    pub(super) fn new_wide(dice: super::Dice, seed: u64) -> Self {
        let mut out = Self::new(dice);
        // All decks that decide what a number is made of.
        out.numbers = [WHOLE, &[F32, F64, Whole, Real]]
            .concat()
            .into_iter()
            .map(|ty| {
                let mut all = ways(ty);
                // A program where all is mixed has more of the sums than of the rest.
                all.extend(SUMS);
                if !ty.is_untyped() {
                    all.extend([Form::Call; 4]);
                    all.extend([I64, U8, F32, F64, Whole, Real, Bool].map(Form::From));
                    all.extend(WHOLE.iter().copied().map(Form::From));
                }
                if let (false, Some(bits)) = (ty.is_float(), bits_of(ty)) {
                    if bits == ty {
                        let of = [I8, I16, I32, I64, F32, F64];
                        let of = of.into_iter().filter(|&t| bits_of(t) == Some(ty));
                        all.extend(of.map(Form::ToBits));
                    }
                }
                (ty, Deck::new(&all))
            })
            .collect();
        let mut bools = vec![Form::Not, Form::And, Form::Or, Form::If, Form::Call];
        bools.extend([Form::Call, Form::MatchAny, Form::Meet, Form::Meet]);
        for ty in sources() {
            bools.push(Form::From(ty));
            let ops: &[&'static str] = if ty == Bool { &COMPARE[..2] } else { &COMPARE };
            bools.extend(ops.iter().map(|op| Form::Compare(op, ty)));
        }
        out.bools = Deck::new(&bools);
        out.texts = Deck::new(&[Form::If, Form::Call, Form::MatchAny]);
        out.units = Deck::new(&[Form::If, Form::Call, Form::Block, Form::MatchAny]);
        let more = [
            Step::For,
            Step::For,
            Step::Match,
            Step::Range,
            Step::Untyped,
        ];
        out.steps = Deck::new(&[out.steps.all.as_slice(), &more].concat());
        out.results = Deck::new(BOUND);
        out.deepest = 2;
        // The first one is with seed 0, the second one with seed 1, and so on.
        let mut deals: Vec<Deal> = (0..)
            .zip(deals())
            .filter(|(n, _)| n % 2 == seed % 2)
            .map(|(_, deal)| deal)
            .collect();
        for n in (1..deals.len()).rev() {
            let k = out.dice.below(n as u64 + 1) as usize;
            deals.swap(n, k);
        }
        out.wide = Some(Box::new(Wide {
            seed,
            all: deals.len(),
            deals,
            globals: Vec::new(),
            fault: None,
            failed: None,
        }));
        out
    }

    fn wide(&mut self) -> &mut Wide {
        self.wide.as_mut().expect("the second kind of programs")
    }

    /// Any of `all`.
    fn one(&mut self, all: &[Ty]) -> Ty {
        self.dice.pick(all)
    }

    // ----- Names of `part.efe` -----

    fn of_part(&self, name: &str) -> String {
        let place = if self.entry { "part." } else { "" };
        format!("{place}{name}")
    }

    /// A function of `part.efe` that costs one call, if there is room for it.
    fn helper(&mut self, name: &str) -> Option<String> {
        if !self.calls || self.cost + self.rounds > MOST {
            return None;
        }
        self.cost += self.rounds;
        Some(self.of_part(name))
    }

    /// The 0 of a type that the checker doesn't know.
    fn zero(&self, ty: Ty) -> String {
        match ty {
            Whole => self.of_part("NIL"),
            Real => self.of_part("NOUGHT"),
            _ => self.of_part(&format!("z_{}", ty.name())),
        }
    }

    /// A number without a type from 1 to 3, which fits everywhere.
    fn little_untyped(&mut self) -> String {
        let name = self.dice.pick(&["ONE", "TWO", "THREE"]);
        self.of_part(name)
    }

    /// The globals, as the file names them that is being written.
    pub(super) fn globals(&self) -> Vec<Var> {
        let Some(wide) = &self.wide else {
            return Vec::new();
        };
        let mut out = wide.globals.clone();
        if !self.entry {
            for v in &mut out {
                v.name = v.name.trim_start_matches("part.").to_owned();
            }
        }
        out
    }

    /// Makes a global known, and writes it.
    fn global(&mut self, name: &str, ty: Ty, value: &str) {
        let (place, start) = if self.entry {
            ("", "")
        } else {
            ("part.", "pub ")
        };
        let of = if ty.is_untyped() || ty == Unit {
            String::new()
        } else {
            format!(": {}", ty.name())
        };
        self.line(0, &format!("{start}let {name}{of} = {value};"));
        self.wide().globals.push(Var {
            name: format!("{place}{name}"),
            ty,
            mutable: false,
        });
    }

    /// Before the initializer of a global is written. What it names is a global too.
    fn begin_global(&mut self, calls: bool) {
        self.vars = self.globals();
        self.first = self.vars.len();
        (self.ret, self.safe, self.calls) = (Unit, true, calls);
        (self.cost, self.rounds) = (1, 1);
    }

    pub(super) fn start_of_part(&mut self) {
        if self.wide.is_none() {
            return;
        }
        self.out += "\
fn yes(n: i64) -> bool { n > 0 }
fn nothing() { }
pub fn bits32(x: f32) -> u32 { if x != x { 1 } else { to_bits(x) } }
pub fn bits64(x: f64) -> u64 { if x != x { 1 } else { to_bits(x) } }
pub fn within32(x: f32, low: f32, high: f32) -> f32 { if x > low && x < high { x } else { low + 1.5 } }
pub fn within64(x: f64, low: f64, high: f64) -> f64 { if x > low && x < high { x } else { low + 1.5 } }
";
        let some = |value: &str, ty: Ty| {
            // The checker knows a value if both sides are the same.
            let other = match (ty.is_float(), value) {
                (true, _) => "1.5",
                (false, "1") => "2",
                _ => "1",
            };
            format!("if yes(1) {{ {value} }} else {{ {other} }}")
        };
        // The zeros are no variables, or half of all numbers would be 0. Nor is what `/` has made,
        // since that can't meet a float.
        for &ty in WHOLE.iter().chain(&[F32, F64]) {
            let t = ty.name();
            let zero = some(if ty.is_float() { "0.0" } else { "0" }, ty);
            self.out += &format!("pub let z_{t}: {t} = {zero};\n");
        }
        self.out += &format!("pub let DIV = {};\n", some("7 / 2", Whole));
        for (name, value) in [
            ("NIL", "0"),
            ("ONE", "1"),
            ("TWO", "2"),
            ("THREE", "3"),
            ("HUGE", "18446744073709551615"),
            ("LOW", "-9223372036854775808"),
        ] {
            self.global(name, Whole, &some(value, Whole));
        }
        for n in 1..=4 {
            let value = nested::number(&mut self.dice, Whole.limits()).to_string();
            self.global(&format!("W{n}"), Whole, &some(&value, Whole));
        }
        for (name, value) in [
            ("NOUGHT", "0.0"),
            ("FAR", "1e300"),
            ("Q1", "0.1"),
            ("Q2", "4.75"),
        ] {
            self.global(name, Real, &some(value, Real));
        }
        for n in 1..=3 {
            let value = self.float(F64);
            self.global(&format!("R{n}"), Real, &some(&value, Real));
        }
        for &ty in VALUES {
            self.begin_global(false);
            let value = self.value(ty, 1).text;
            let name = self.name("g");
            self.global(&name, ty, &value);
        }
        let name = self.name("g");
        self.global(&name, Unit, "nothing()");
        self.out += "\n";
    }

    /// Globals whose initializers call functions of `part.efe`, and each other.
    pub(super) fn start_of_entry(&mut self) {
        if self.wide.is_none() {
            return;
        }
        for _ in 0..8 {
            let ty = self.one(VALUES);
            self.begin_global(true);
            let value = self.value(ty, 2).text;
            let name = self.name("g");
            self.global(&name, ty, &value);
        }
        self.out += "\n";
    }

    // ----- Values -----

    /// A float as a program writes it, without a suffix.
    fn float(&mut self, ty: Ty) -> String {
        const USUAL: [&str; 14] = [
            "0.0",
            "1.0",
            "0.1",
            "1.5",
            "-2.25",
            "3.75",
            "7.0",
            "-0.5",
            "1e-3",
            "123456.789",
            "16777217.0",
            "0.33333334",
            "-41.0",
            "2.5",
        ];
        const SINGLE: [&str; 8] = [
            "-0.0",
            "1e-45",
            "3.4028235e38",
            "1e-40",
            "-1e30",
            "1e16",
            "9999999.5",
            "1.17549435e-38",
        ];
        const DOUBLE: [&str; 8] = [
            "-0.0",
            "5e-324",
            "1.7976931348623157e308",
            "9007199254740993.0",
            "1e22",
            "-123456789012345680.0",
            "0.30000000000000004",
            "2.2250738585072014e-308",
        ];
        let text = if self.dice.percent(75) {
            self.dice.pick(&USUAL)
        } else if ty == F32 {
            self.dice.pick(&SINGLE)
        } else {
            self.dice.pick(&DOUBLE)
        };
        text.to_owned()
    }

    /// A constant of a type that increment 1 doesn't have.
    pub(super) fn other_literal(&mut self, ty: Ty, small: bool) -> Text {
        let text = if ty.is_float() {
            self.float(ty)
        } else if small {
            let n = self.dice.below(ty.half(99) + 1);
            if ty.is_signed() && self.dice.percent(30) {
                format!("-{}", n + 1)
            } else {
                n.to_string()
            }
        } else {
            nested::number(&mut self.dice, ty.limits()).to_string()
        };
        open(format!("{text}{}", ty.suffix()))
    }

    /// For the ops whose faults show with a few numbers only: a 0, one between -1 and -0.5, two that are
    /// far apart for `%`, and a `u64` just above the middle of two floats.
    pub(super) fn special(&mut self, form: Form, ty: Ty) -> Option<Text> {
        if self.wide.is_none() || !ty.is_float() || self.dice.percent(50) {
            return None;
        }
        let (zero, suffix) = (self.zero(ty), ty.suffix());
        match form {
            Form::Neg => Some(open(format!("-({zero})"))),
            Form::Rem => {
                let a = self.dice.pick(&["1e9", "-1e16", "3e30", "123456789.5"]);
                let b = self.dice.pick(&["3.0", "0.7", "-1e-3", "7e-9"]);
                Some(open(format!("({zero} + {a}{suffix}) % {b}{suffix}")))
            }
            Form::Maths("ceil") => Some(whole(format!("ceil(-({zero} + 0.75{suffix}))"))),
            // The last bit decides, and the backend halves a number from 2^63 on before it converts it.
            Form::From(U64) if !ty.is_untyped() => {
                let bit = if ty == F32 { 39 } else { 10 };
                let of = (1_u64 << 63) + (1 << bit) + 1;
                Some(whole(format!(
                    "{}({of}_u64 + {})",
                    ty.name(),
                    self.zero(U64)
                )))
            }
            _ => None,
        }
    }

    /// The forms that only these programs have. `sure` says that it must not fail.
    pub(super) fn other_form(&mut self, form: Form, ty: Ty, depth: u64, sure: bool) -> Text {
        match form {
            Form::Bits(op) => {
                // `-1 ^ HUGE` is less than -2^63.
                let (a, b) = if ty == Whole && op == "^" && sure {
                    (self.small(ty, 99, depth), self.right(ty, 99, depth))
                } else if self.dice.percent(20) {
                    (self.value(ty, depth), self.right(ty, ty.half(99), depth))
                } else {
                    (self.value(ty, depth), self.value(ty, depth))
                };
                self.binary(a, op, b)
            }
            Form::Shift(op) => {
                // Zeros come in at the top of a number below 0, and few numbers without a type are below 0.
                let a = if ty == Whole && op == ">>" && self.dice.percent(40) {
                    let name = self.dice.pick(&["LOW", "ONE"]);
                    let sign = if name == "ONE" { "-" } else { "" };
                    whole(format!("({sign}{})", self.of_part(name)))
                } else {
                    self.value(ty, depth)
                };
                let b = self.count(ty, depth, sure);
                self.binary(a, op, b)
            }
            Form::Power => self.power(ty, depth, sure),
            // Beside a half and beside 0 is where rounding goes wrong.
            Form::Maths(name) if ty.is_float() && name != "sqrt" && self.dice.percent(50) => {
                let x = self
                    .dice
                    .pick(&["0.5", "1.5", "2.5", "0.25", "0.0", "7.75"]);
                let sign = self.dice.pick(&["", "-"]);
                whole(format!(
                    "{name}({sign}({} + {x}{}))",
                    self.zero(ty),
                    ty.suffix()
                ))
            }
            Form::Maths(name) => {
                let a = if name == "abs" && sure && ty != Whole && !ty.is_float() && ty.is_signed()
                {
                    let most = (ty.limits().high - 1).min(1000) as u64;
                    self.small(ty, most, depth)
                } else {
                    self.value(ty, depth)
                };
                whole(format!("{name}({})", a.text))
            }
            Form::Wrapping(name) => {
                let a = self.value(ty, depth).text;
                let b = if self.dice.percent(20) {
                    self.right(ty, ty.half(99), depth).text
                } else {
                    self.value(ty, depth).text
                };
                whole(format!("{name}({a}, {b})"))
            }
            Form::ToBits(from) if from.is_float() => {
                let name = if from == F32 { "bits32" } else { "bits64" };
                let Some(name) = self.helper(name) else {
                    return self.leaf(ty);
                };
                whole(format!("{name}({})", self.value(from, depth).text))
            }
            Form::ToBits(from) => whole(format!("to_bits({})", self.value(from, depth).text)),
            Form::FromBits => {
                let bits = bits_of(ty).expect("a type with bits");
                let bits = self.value(bits, depth).text;
                whole(format!("{}_from_bits({bits})", ty.name()))
            }
            Form::MatchAny => {
                let on = self.one(&[WHOLE, &[Bool, Bool, Whole, Whole, Str]].concat());
                if on == Str {
                    self.match_none(ty, depth)
                } else {
                    self.match_on(on, ty, depth)
                }
            }
            Form::Match(on) => self.match_on(on, ty, depth),
            Form::MatchNone => self.match_none(ty, depth),
            Form::Meet => self.meet(ty, depth),
            _ => unreachable!("`form` has the others"),
        }
    }

    /// The count of a shift of a `ty`, of any whole type or without one. Where it may fail, it can be
    /// below 0 or a little too large. The checker refuses such a constant, so a zero that it doesn't
    /// know is added.
    fn count(&mut self, ty: Ty, depth: u64, sure: bool) -> Text {
        let width = width(ty);
        if self.dice.percent(25) {
            return whole(self.dice.below(width).to_string());
        }
        let of = self.one(&[WHOLE, &[Whole]].concat());
        let high = of.limits().high;
        if !sure {
            let most = (high - 1).min((width + 8).into()) as u64;
            let count = self.small(of, most, depth).inner();
            return open(format!("{count} + {}", self.zero(of)));
        }
        let most = high.min((width - 1).into()) as u64;
        if !of.is_signed() {
            return self.small(of, most, depth);
        }
        let count = self.small(of, most / 2, depth).inner();
        open(format!("{count} + {}{}", most / 2, of.suffix()))
    }

    /// `a ** b`.
    fn power(&mut self, ty: Ty, depth: u64, sure: bool) -> Text {
        if !sure {
            let most = (ty.limits().high - 1).min(40) as u64;
            let (a, b) = (self.small(ty, most, depth), self.small(ty, most, depth));
            return self.binary(a, "**", b);
        }
        // The largest sides whose power every type with so many bits holds.
        let (base, most) = match width(ty) {
            4 => (2, 2),
            8 => (3, 4),
            16 => (6, 5),
            32 => (11, 8),
            _ => (30, 12),
        };
        let a = self.small(ty, base, depth);
        let b = if self.dice.percent(30) {
            whole(self.dice.below(most + 1).to_string())
        } else if ty.is_signed() {
            let b = self.small(ty, most / 2, depth).inner();
            open(format!("{b} + {}{}", most / 2, ty.suffix()))
        } else {
            self.small(ty, most, depth)
        };
        self.binary(a, "**", b)
    }

    /// A float as a whole number, `ty(…)`, inside of the type.
    pub(super) fn cut_off(&mut self, from: Ty, ty: Ty, depth: u64) -> Text {
        let t = ty.name();
        if from == Real {
            let x = self.dice.pick(&["Q1", "Q2", "NOUGHT"]);
            let more = self.dice.pick(&["", "", " * 1.5", " + 0.5"]);
            return whole(format!("{t}({}{more})", self.of_part(x)));
        }
        let name = if from == F32 { "within32" } else { "within64" };
        let Some(name) = self.helper(name) else {
            let x = self.dice.pick(&["0.0", "1.5", "3.99", "0.25", "6.75"]);
            return whole(format!("{t}({x}{})", from.suffix()));
        };
        let Type { low, high, .. } = ty.limits();
        let x = self.value(from, depth).text;
        whole(format!("{t}({name}({x}, {}.0, {}.0))", low - 1, high + 1))
    }

    // ----- `match` -----

    /// A value of the type `on`, and patterns for it. Together they take every value.
    fn patterns(&mut self, on: Ty, depth: u64) -> (String, Vec<String>) {
        if on == Bool {
            let all: [&[&str]; 4] = [
                &["true", "false"],
                &["false", "_"],
                &["true", "_"],
                &["true | false"],
            ];
            let some = self.dice.pick(&all);
            let value = self.value(Bool, depth).inner();
            return (value, some.iter().map(|&p| p.to_owned()).collect());
        }
        let of = on.limits();
        // Of small numbers, so that the patterns often take one, or of any.
        let (value, at) = if self.dice.percent(60) {
            let most = (of.high - 1).min(6) as u64;
            let value = self.small(on, most, depth);
            (value, self.dice.below(most + 1).into())
        } else {
            let value = self.value(on, depth);
            (value, nested::number(&mut self.dice, of))
        };
        let (mut taken, mut out) = (Vec::new(), Vec::new());
        for _ in 0..1 + self.dice.below(3) {
            // Without a type, only `_` takes the rest.
            let some = nested::patterns(&mut self.dice, of, at, &mut taken, on != Whole);
            if !some.is_empty() {
                out.push(some);
            }
        }
        if !nested::has_all(&taken, of.low, of.high + 1) {
            out.push("_".to_owned());
        }
        (value.inner(), out)
    }

    fn match_on(&mut self, on: Ty, ty: Ty, depth: u64) -> Text {
        let (value, patterns) = self.patterns(on, depth);
        let arms: Vec<String> = patterns
            .into_iter()
            .map(|p| format!("{p} => {}", self.value(ty, depth).text))
            .collect();
        open(format!("match {value} {{ {} }}", arms.join(", ")))
    }

    /// No pattern looks at the value.
    fn match_none(&mut self, ty: Ty, depth: u64) -> Text {
        let on = self.one(SHOWN);
        let (value, arm) = (self.value(on, depth).inner(), self.value(ty, depth).text);
        open(format!("match {value} {{ _ => {arm} }}"))
    }

    // ----- Numbers without a type -----

    /// A number without a type that every type holds, or only an `f64`.
    fn untyped(&mut self, ty: Ty) -> String {
        if !ty.is_float() || self.dice.percent(40) {
            return self.little_untyped();
        }
        let some: &[&str] = if ty == F64 {
            &["Q1", "Q2", "FAR", "R1", "R2", "R3"]
        } else {
            &["Q1", "Q2", "NOUGHT"]
        };
        let name = self.dice.pick(some);
        self.of_part(name)
    }

    /// `ty` is the type of the result, and one side has it.
    fn meet(&mut self, ty: Ty, depth: u64) -> Text {
        if ty == Bool {
            let of = self.one(&[WHOLE, &[F32, F64]].concat());
            let (a, b) = (self.value(of, depth), whole(self.untyped(of)));
            let op = self.dice.pick(&COMPARE);
            return if self.dice.percent(50) {
                self.binary(a, op, b)
            } else {
                self.binary(b, op, a)
            };
        }
        let other = self.untyped(ty);
        match self.dice.below(4) {
            0 => {
                let (cond, a) = (self.value(Bool, depth).text, self.value(ty, depth).text);
                open(if self.dice.percent(50) {
                    format!("if {cond} {{ {other} }} else {{ {a} }}")
                } else {
                    format!("if {cond} {{ {a} }} else {{ {other} }}")
                })
            }
            _ => self.beside(ty, other, depth),
        }
    }

    /// A value of the type `ty` and a number without a type, which is from 1 to 3 for a whole type.
    fn beside(&mut self, ty: Ty, other: String, depth: u64) -> Text {
        let op = if ty.is_float() {
            self.dice.pick(&["+", "-", "*", "/", "%"])
        } else if ty.is_signed() {
            self.dice.pick(&["+", "-", "*", "/", "%", "&", "|", "^"])
        } else {
            self.dice.pick(&["+", "*", "/", "%", "&", "|", "^"])
        };
        let a = match op {
            "+" | "-" if !ty.is_float() => self.small(ty, ty.half(99), depth),
            // 2 * 3 is an `i4`.
            "*" if !ty.is_float() => self.small(ty, ty.half(99) / 3 * 2, depth),
            _ => self.value(ty, depth),
        };
        let other = whole(other);
        if matches!(op, "+" | "*" | "&" | "|" | "^") && self.dice.percent(50) {
            self.binary(other, op, a)
        } else {
            self.binary(a, op, other)
        }
    }

    /// A local constant without a type, from 1 to 3 in size, or a small float, that the type `to` can
    /// take. Gives its name.
    fn local_untyped(&mut self, of: Ty, to: Ty, indent: usize) -> String {
        let text = if of == Real {
            let (a, b) = (self.of_part("Q1"), self.of_part("Q2"));
            self.dice
                .pick(&[
                    "2.5",
                    &format!("{a} * 1.5"),
                    &format!("{b} - {a}"),
                    &format!("{a} / 3.0 + {b}"),
                    &format!("-{b}"),
                ])
                .to_owned()
        } else {
            let [one, two, three] = ["ONE", "TWO", "THREE"].map(|n| self.of_part(n));
            let mut all = vec![
                "3".to_owned(),
                format!("{two} - {one}"),
                format!("{one} + {two}"),
                format!("{one} * 3"),
                format!("{three} % {two}"),
                format!("{one} ** {three}"),
                format!("-(0 - {two})"),
            ];
            // What a bit operation has made can't become a float.
            if !to.is_float() {
                all.extend([
                    format!("{one} << {one}"),
                    format!("{three} & 2"),
                    format!("{two} | {one}"),
                    format!("{three} ^ {one}"),
                ]);
            }
            let n = self.dice.below(all.len() as u64) as usize;
            all.swap_remove(n)
        };
        let name = self.name("w");
        self.line(indent, &format!("let {name} = {text};"));
        name
    }

    /// A local constant without a type meets the type `to`.
    fn adapt(&mut self, to: Ty, from: Ty, indent: usize) {
        let w = self.local_untyped(from, to, indent);
        let text = match to {
            Real => {
                let (f, q) = (self.dice.pick(&MATHS[1..]), self.of_part("Q2"));
                format!("{f}({w}), {q} * {w}")
            }
            _ if self.dice.percent(30) => {
                let name = self.name("v");
                self.line(indent, &format!("let {name}: {} = {w};", to.name()));
                name
            }
            _ => self.beside(to, w.clone(), 1).text,
        };
        // Also as it is, and with a conversion.
        self.line(indent, &format!("print({text}, {w}, i64({w}));"));
    }

    // ----- Statements -----

    /// Forms that are dealt, in front of everything that could leave the function.
    pub(super) fn dealt(&mut self) {
        for _ in 0..7 {
            let Some(deal) = self.wide.as_mut().and_then(|w| w.deals.pop()) else {
                return;
            };
            self.deal(deal, 1);
        }
    }

    /// Functions until only `left` of `of` parts of the forms are left.
    pub(super) fn functions_for(&mut self, left: usize, of: usize) {
        while let Some(wide) = &self.wide {
            if wide.deals.len() * of <= wide.all * left {
                return;
            }
            self.function(true);
        }
    }

    fn deal(&mut self, deal: Deal, indent: usize) {
        match deal {
            Deal::Value(form, ty) => {
                let depth = self.dice.below(2);
                let text = self.form(form, ty, depth).text;
                if ty.is_untyped() || self.dice.percent(70) {
                    // More than one, because a fault often shows with a few numbers only.
                    let more = [0, 1].map(|_| self.form(form, ty, 1).text).join(", ");
                    return self.line(indent, &format!("print({text}, {more});"));
                }
                let mutable = self.dice.percent(30);
                self.bind_to(ty, mutable, indent, &text);
                let name = self.vars.last().expect("the last one").name.clone();
                self.line(indent, &format!("print({name});"));
            }
            Deal::Global(ty) => {
                let all: Vec<String> = self.vars[..self.first]
                    .iter()
                    .filter(|v| v.ty == ty)
                    .map(|v| v.name.clone())
                    .collect();
                let n = self.dice.below(all.len() as u64) as usize;
                self.line(indent, &format!("print({}, g: {});", all[n], all[0]));
            }
            Deal::Adapt(to, from) => self.adapt(to, from, indent),
            Deal::Range(ty) => {
                let (a, b) = (self.small(ty, 1, 1), self.small(ty, 3, 1));
                let name = self.name("r");
                self.line(
                    indent,
                    &format!("let {name} = {}..{};", a.inner(), b.inner()),
                );
                let (a, b) = (self.value(ty, 0).inner(), self.value(ty, 0).inner());
                self.line(
                    indent,
                    &format!("print({name}, .., from: {a}.., to: ..{b}, both: {b}..{a});"),
                );
                let item = self.name("j");
                self.line(
                    indent,
                    &format!("for {item} in {name} {{ print({item}); }}"),
                );
            }
        }
    }

    pub(super) fn other_step(&mut self, step: Step, indent: usize) {
        match step {
            Step::For => self.for_loop(indent),
            Step::Match => {
                let on = self.one(&[WHOLE, &[Bool, Whole]].concat());
                let (value, patterns) = self.patterns(on, 1);
                self.line(indent, &format!("match {value} {{"));
                for p in patterns {
                    self.line(indent + 1, &format!("{p} => {{"));
                    self.block(indent + 2, None);
                    // After a block without a comma, a pattern `..5` would go on with it.
                    self.line(indent + 1, "},");
                }
                self.line(indent, "}");
            }
            Step::Range => {
                let ty = self.one(&[WHOLE, &[Whole]].concat());
                self.deal(Deal::Range(ty), indent);
            }
            Step::Untyped => {
                let to = self.one(&[WHOLE, &[F32, F64, Real]].concat());
                let from = if matches!(to, F32 | F64) && self.dice.percent(50) {
                    Real
                } else {
                    Whole
                };
                self.adapt(to, from, indent);
            }
            _ => unreachable!("`step` has the others"),
        }
    }

    /// A `for` with at most four steps, or none.
    fn for_loop(&mut self, indent: usize) {
        let ty = self.one(WHOLE);
        let (suffix, Type { low, high, .. }) = (ty.suffix(), ty.limits());
        let count = 1 + self.dice.below(3);
        let (range, item) = match self.dice.below(7) {
            0 | 1 => {
                let start = self.small(ty, ty.half(50), 1).text;
                self.bind_to(ty, false, indent, &start);
                let start = self.vars.last().expect("the last one").name.clone();
                (format!("{start}..{start} + {count}{suffix}"), ty)
            }
            // Up to the last number of the type, or from the first one.
            2 => {
                let count = i128::from(count);
                let (a, b) = if self.dice.percent(70) {
                    (high - count, high)
                } else {
                    (low, low + count)
                };
                (format!("{a}{suffix}..{b}{suffix}"), ty)
            }
            3 => (format!("..{}", self.small(ty, count, 1).text), ty),
            4 => {
                let from = self.dice.below(9);
                (format!("{from}..{}", from + count), I64)
            }
            5 => {
                let (a, b) = (self.small(ty, 1, 1).inner(), self.little_untyped());
                (format!("{a}..{b}"), ty)
            }
            // Bounds of two types. The variable is an `i64`.
            _ => {
                let all = [WHOLE, &[Whole]].concat();
                let (a, b) = (self.one(&all), self.one(&all));
                let (a, b) = (self.small(a, 1, 1).inner(), self.small(b, 3, 1).inner());
                let name = self.name("r");
                self.line(indent, &format!("let {name} = {a}..{b};"));
                (name, I64)
            }
        };
        let name = self.name("j");
        self.line(indent, &format!("for {name} in {range} {{"));
        self.vars.push(Var {
            name,
            ty: item,
            mutable: false,
        });
        self.rounds *= 4;
        self.block(indent + 1, None);
        self.rounds /= 4;
        self.vars.pop();
        self.line(indent, "}");
    }

    // ----- Errors -----

    /// A number from 1 to 3 of a whole type.
    fn tiny(&mut self, ty: Ty) -> String {
        if ty == Whole {
            return self.little_untyped();
        }
        let suffix = ty.suffix();
        if self.dice.percent(40) {
            return format!("({} + 1{suffix})", self.zero(ty));
        }
        let value = self.value(ty, 1).inner();
        if ty.is_signed() {
            format!("({value} % 2{suffix} + 2{suffix})")
        } else {
            format!("({value} % 3{suffix} + 1{suffix})")
        }
    }

    /// A whole type with a sign or without one.
    fn whole_type(&mut self, signed: bool) -> Ty {
        let some: Vec<Ty> = WHOLE
            .iter()
            .copied()
            .filter(|t| t.is_signed() == signed)
            .collect();
        self.one(&some)
    }

    /// A number of the type `of` that is outside of the type `to`: by 1, or at the other end of
    /// `of`. The low bits of 2^64 - 1 are those of a -1, so the second kind shows a check of too few bits.
    fn outside(&mut self, to: Ty, of: Ty) -> String {
        let (t, f, suffix) = (to.limits(), of.limits(), of.suffix());
        let (zero, by) = (self.zero(of), self.tiny(of));
        let above = f.high >= t.high + 4;
        let above = above && (f.low > t.low - 4 || self.dice.percent(50));
        let far = self.dice.percent(50);
        match (above, far) {
            (true, true) => format!("{}{suffix} - {zero} - {by}", f.high - 1),
            (true, false) => format!("{}{suffix} + {zero} + 1{suffix}", t.high),
            (false, true) => format!("{}{suffix} + {zero} + {by}", f.low),
            (false, false) => format!("{}{suffix} + {zero} - 1{suffix}", t.low),
        }
    }

    /// The result of `op` in the type `ty` doesn't fit. Nothing inside of it fails.
    fn overflow(&mut self, ty: Ty, op: &str) -> Planted {
        let Type { low, high, .. } = ty.limits();
        let suffix = ty.suffix();
        let (zero, by) = (self.zero(ty), self.tiny(ty));
        let least = format!("({low}{suffix} + {zero})");
        let most = format!("({high}{suffix} - {zero})");
        let below = ty.is_signed() && self.dice.percent(50);
        let text = match op {
            "+" if below => format!("{least} + ({zero} - {by})"),
            "+" => format!("{most} + {by}"),
            "-" if !ty.is_signed() => format!("{zero} - {by}"),
            "-" if below => format!("{least} - {by}"),
            "-" => format!("{most} - ({zero} - {by})"),
            "*" if below => format!("{least} * ({by} + 1{suffix})"),
            "*" => format!("{most} * ({by} + 1{suffix})"),
            "far" => format!("{most} * ({most} - {by})"),
            "neg" if ty.is_signed() => format!("-{least}"),
            "neg" => format!("-({zero} + {by})"),
            "/" => format!("{least} / ({zero} - 1{suffix})"),
            "abs" => format!("abs{least}"),
            _ => format!("(2{suffix} + {zero}) ** {}{suffix}", width(ty)),
        };
        if (ty, op) == (U64, "far") {
            let start = format!("`{high} * ");
            return Planted::value(ty, text, start, "` overflows `u64`, which holds");
        }
        let op = match op {
            "neg" => "-",
            "far" => "*",
            _ => op,
        };
        Planted::value(
            ty,
            text,
            format!("`{op}` overflows `{}`: ", ty.name()),
            " is outside ",
        )
    }

    fn planted(&mut self, fault: Fault) -> Planted {
        let to = |ty: Ty| format!(" to `{}`", ty.name());
        match fault {
            Fault::Overflow(ty, op) => self.overflow(ty, op),
            Fault::Zero(op, ty) => {
                let a = self.value(ty, 1).inner();
                let what = if op == "/" { "division" } else { "remainder" };
                let text = format!("{a} {op} {}", self.zero(ty));
                Planted::value(ty, text, format!("integer {what} by zero: "), op)
            }
            Fault::NegativePower => {
                let ty = self.whole_type(true);
                let (a, zero, by) = (self.small(ty, 2, 1).inner(), self.zero(ty), self.tiny(ty));
                Planted::value(
                    ty,
                    format!("{a} ** ({zero} - {by})"),
                    "an integer can't be raised to a negative power: ",
                    "** -",
                )
            }
            Fault::LargePower(signed) => {
                let mut ty = self.whole_type(signed);
                if ty == I4 {
                    ty = I8;
                }
                let (zero, suffix) = (self.zero(ty), ty.suffix());
                Planted::value(
                    ty,
                    format!("(3{suffix} + {zero}) ** (100{suffix} + {zero})"),
                    format!("`3 ** 100` overflows `{}`, which holds", ty.name()),
                    "",
                )
            }
            Fault::NegativeCount(op) => {
                let (ty, of) = (self.one(WHOLE), self.whole_type(true));
                let (a, zero, by) = (self.value(ty, 1).inner(), self.zero(of), self.tiny(of));
                Planted::value(
                    ty,
                    format!("{a} {op} ({zero} - {by})"),
                    "a shift count can't be negative: -",
                    "",
                )
            }
            Fault::LargeCount(op, kind) => {
                let ty = self.one(WHOLE);
                let width = width(ty);
                let all: Vec<Ty> = [WHOLE, &[Whole]]
                    .concat()
                    .into_iter()
                    .filter(|&t| match kind {
                        Count::Untyped => t == Whole,
                        _ => t != Whole && t.is_signed() == (kind == Count::Signed),
                    })
                    .filter(|t| t.limits().high >= i128::from(width) + 2)
                    .collect();
                let of = self.one(&all);
                let (a, by) = (self.value(ty, 1).inner(), self.tiny(of));
                let most = format!("{}{} + {}", width - 1, of.suffix(), self.zero(of));
                Planted::value(
                    ty,
                    format!("{a} {op} ({most} + {by})"),
                    "shift count ",
                    format!(" is out of range for `{}`, which has {width} ", ty.name()),
                )
            }
            Fault::Convert(ty, signed) => {
                let t = ty.limits();
                let all: Vec<Ty> = WHOLE
                    .iter()
                    .copied()
                    .filter(|f| f.is_signed() == signed)
                    .filter(|f| f.limits().high >= t.high + 4 || f.limits().low <= t.low - 4)
                    .collect();
                let of = self.one(&all);
                let text = format!("{}({})", ty.name(), self.outside(ty, of));
                Planted::value(ty, text, "can't convert ", to(ty))
            }
            Fault::ConvertUntyped => {
                let ty = self.one(WHOLE);
                let text = format!("{}({})", ty.name(), self.outside(ty, Whole));
                Planted::value(ty, text, "can't convert ", to(ty))
            }
            Fault::CutOff(ty) => {
                let Type { low, high, .. } = ty.limits();
                let of = self.one(&[F32, F64, Real]);
                let x = if self.dice.percent(50) {
                    2 * high + 10
                } else {
                    2 * low - 10
                };
                let text = format!("{}({x}.0{} + {})", ty.name(), of.suffix(), self.zero(of));
                Planted::value(ty, text, "can't convert ", to(ty))
            }
            Fault::NaN => {
                let (ty, of) = (self.one(WHOLE), self.one(&[F32, F64, Real]));
                let zero = self.zero(of);
                Planted::value(
                    ty,
                    format!("{}({zero} / {zero})", ty.name()),
                    "can't convert NaN",
                    to(ty),
                )
            }
            Fault::Edge(ty) => {
                let of = self.one(&[F32, F64, Real]);
                let x = ty.limits().high + 1;
                let text = format!("{}({x}.0{} + {})", ty.name(), of.suffix(), self.zero(of));
                Planted::value(ty, text, format!("can't convert {x}"), to(ty))
            }
            Fault::Adapt(ty) => {
                let (text, w) = (self.outside(ty, Whole), self.name("w"));
                let mut out = Planted::value(
                    ty,
                    format!("{w} + {}", self.zero(ty)),
                    "can't convert ",
                    to(ty),
                );
                out.before = Some(format!("let {w} = {text};"));
                out
            }
            Fault::Global(signed) => {
                let ty = self.whole_type(signed);
                let of = self.of_part(if signed { "HUGE" } else { "LOW" });
                let text = format!("{} + {of}", self.zero(ty));
                Planted::value(ty, text, "can't convert ", to(ty))
            }
            Fault::Marked => {
                let (ty, w) = (self.whole_type(false), self.name("w"));
                let mut out = Planted::value(
                    ty,
                    format!("{} | {w}", self.zero(ty)),
                    "can't convert -2",
                    to(ty),
                );
                out.before = Some(format!("let {w} = !{};", self.of_part("ONE")));
                out
            }
            Fault::Untyped(text, start) => {
                let w = self.dice.pick(&["W1", "W2", "W3", "W4", "THREE", "LOW"]);
                let text: Vec<String> = text
                    .split(' ')
                    .map(|word| {
                        let at = word.find(|c: char| c.is_ascii_uppercase());
                        at.map_or(word.to_owned(), |at| {
                            let (sign, name) = word.split_at(at);
                            let end = name.trim_end_matches(')');
                            let name = self.of_part(if end == "W" { w } else { end });
                            format!(
                                "{sign}{name}{}",
                                if end.len() < word.len() - at { ")" } else { "" }
                            )
                        })
                    })
                    .collect();
                Planted::value(Whole, text.join(" "), start, "")
            }
            Fault::Divided(ty, global) => {
                let (div, side) = (self.of_part("DIV"), self.zero(ty));
                let w = self.name("w");
                let what = if ty == Real { "a float" } else { ty.name() };
                let mut out = Planted::value(
                    ty,
                    format!("{side} + {}", if global { &div } else { &w }),
                    "an integer computed with `/` can't become ",
                    format!("`{what}`"),
                );
                if !global {
                    out.before = Some(format!("let {w} = {div} + {};", self.of_part("ONE")));
                }
                out
            }
            Fault::LargeFloat(global) => {
                let (far, side, w) = (self.of_part("FAR"), self.zero(F32), self.name("w"));
                let mut out = Planted::value(
                    F32,
                    format!("{side} + {}", if global { &far } else { &w }),
                    "can't convert ",
                    "to `f32`, whose largest finite value is",
                );
                if !global {
                    out.before = Some(format!("let {w} = {far} * 2.0;"));
                }
                out
            }
            Fault::OpenRange => {
                let ty = self.one(&[WHOLE, &[Whole]].concat());
                let (from, name) = (self.zero(ty), self.name("r"));
                let named = self.dice.percent(50);
                let range = format!("{from}..");
                Planted {
                    before: named.then(|| format!("let {name} = {range};")),
                    what: What::Loop(if named { name } else { range }),
                    start: "a `for` loop needs a range with an end".to_owned(),
                    part: String::new(),
                }
            }
            Fault::FirstNumber(_) | Fault::LastNumber(_) | Fault::LastOfTwo => {
                let first = matches!(fault, Fault::FirstNumber(_));
                let (low, of) = match fault {
                    Fault::FirstNumber(of) | Fault::LastNumber(of) => (of, of),
                    _ => (I64, U64),
                };
                let (zero, suffix, name) = (self.zero(of), of.suffix(), self.name("r"));
                let begin = (self.zero(low), low.suffix());
                // 2^63 is the first number that an `i64` doesn't hold.
                let edge = (1_i128 << 63) + i128::from(self.dice.below(5));
                let start = if first { edge } else { (1 << 63) - 1 };
                Planted {
                    before: Some(format!(
                        "let {name} = {start}{} + {}..{}{suffix} + {zero};",
                        begin.1,
                        begin.0,
                        edge + 2
                    )),
                    what: What::Loop(name),
                    start: format!(
                        "this range {} ",
                        if first { "starts at" } else { "goes to" }
                    ),
                    part: "which the loop's variable can't hold: it is of type `i64`".to_owned(),
                }
            }
        }
    }

    /// Plants the error that is next, in one of a few places.
    pub(super) fn fail_here(&mut self, indent: usize) {
        let fault = self.wide().fault.take().expect("an error that is next");
        let planted = self.planted(fault);
        self.note(fault, &planted);
        if let Some(before) = &planted.before {
            self.line(indent, before);
        }
        let (ty, text) = match planted.what {
            What::Value(ty, text) => (ty, text),
            What::Loop(range) => {
                let item = self.name("j");
                self.line(indent, &format!("for {item} in {range} {{"));
                self.line(indent + 1, &format!("print({item});"));
                // A loop that should have stopped may be very long.
                let back = self.returned();
                self.line(indent + 1, &back);
                return self.line(indent, "}");
            }
        };
        // In a `let`, a number without a type would get one before the op.
        let suffix = ty.suffix();
        match self.dice.below(if ty.is_untyped() { 3 } else { 5 }) {
            0 => self.line(indent, &format!("print(\"no\", {text}, end: 1_i64);")),
            1 => {
                self.line(indent, &format!("if ({text}) == 1{suffix} {{"));
                self.block(indent + 1, None);
                self.line(indent, "}");
            }
            2 => {
                let name = self.name("n");
                self.line(indent, &format!("for {name} in 0_i64..2_i64 {{"));
                self.line(indent + 1, &format!("print({name}, {text});"));
                self.line(indent, "}");
            }
            3 => {
                let cond = self.value(Bool, 1).text;
                let value = format!("if {cond} {{ {text} }} else {{ {text} }}");
                self.bind_to(ty, true, indent, &value);
            }
            _ => self.bind_to(ty, false, indent, &text),
        }
    }

    fn note(&mut self, fault: Fault, planted: &Planted) {
        self.wide().failed = Some(Case::Says {
            what: format!("{fault:?}"),
            start: planted.start.clone(),
            part: planted.part.clone(),
        });
    }

    /// What the last planted error says.
    pub(super) fn failed(&mut self) -> Option<Case> {
        self.wide.as_mut().and_then(|w| w.failed.take())
    }

    /// A function for each error of this seed, as the cases from 1 on. **Some errors stand in a global,**
    /// and stop the program before `main`. Those have no function.
    pub(super) fn failing(&mut self) -> Vec<(Case, Option<Function>)> {
        let mut out = Vec::new();
        let seed = self.wide().seed;
        for (_, fault) in (0..).zip(faults()).filter(|(n, _)| n % 2 == seed % 2) {
            let mut f = None;
            if !(self.dice.percent(20) && self.fails_in_global(fault, out.len() + 1)) {
                self.wide().fault = Some(fault);
                f = Some(self.stopping(""));
            }
            out.push((self.failed().expect("an error"), f));
        }
        // And one for the recursion.
        let fault = self.dice.pick(&faults());
        self.wide().fault = Some(fault);
        out
    }

    /// A global whose initializer stops with this error in the case `case`, if it can be a single value.
    fn fails_in_global(&mut self, fault: Fault, case: usize) -> bool {
        self.begin_global(false);
        let planted = self.planted(fault);
        let (None, What::Value(ty, text)) = (&planted.before, &planted.what) else {
            return false;
        };
        self.note(fault, &planted);
        let other = match ty {
            Whole => "1".to_owned(),
            Real => "1.5".to_owned(),
            _ => self.literal(*ty).text,
        };
        let name = self.name("g");
        let value = format!("if which() == {case}_i64 {{ {text} }} else {{ {other} }}");
        self.global(&name, *ty, &value);
        self.out += "\n";
        true
    }

    /// A recursion through random kinds of blocks, and its calls with exactly 5,000 open blocks and with
    /// one more.
    pub(super) fn blocks(&mut self) -> Vec<(Case, String)> {
        if self.wide.is_none() {
            return Vec::new();
        }
        let (source, [_, last, more]) = nested::recursion(self.dice.next());
        self.out += &source;
        let case = Case::Says {
            what: "one block more".to_owned(),
            start: BLOCKS.to_owned(),
            part: String::new(),
        };
        vec![(Case::Fine, last), (case, more)]
    }
}
