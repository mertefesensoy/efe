//! Random programs with every op of increment 1. The same seed gives the same program on
//! every system: all that decides something here is a `u64` from `Dice`, and no map, no
//! time and no path is involved.
//!
//! A program has functions in the entry file and in the module `part`, each with random
//! parameters, statements and results, and `main` runs one of its cases. **What a case has to
//! show is dealt and not left to chance:**
//!
//! - case 0 runs the functions in which nothing can fail,
//! - then each error of its half of `STOPS` has a case, somewhere in a function, and behind up
//!   to two others,
//! - a recursion through one to three functions opens 1,000 calls, then 1,001, and then stops
//!   with an error while about 1,000 are open. A real call with over 500 arguments makes the
//!   frame of one of them larger than a page,
//! - and each function that may fail has a case.
//!
//! **Every number has its type written down,** and none is a literal of 2^63. So no result
//! depends on what type a bare number gets.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use efe_check::ty::{Dt, Ty as Type};
use efe_interp::{Options, Stop};
use efe_ir::{BinOp, Const, Function as Lowered, Module, Op, OpKind, Region, UnOp};

use super::{Program, compile_all, functions, lower_modules, on_stack, raw, real_runtime, words};

/// The seeds that every `cargo test` runs. Two in a row have all the errors.
pub const SEEDS: [u64; 2] = [1, 2];

/// The errors: the op, its type, and what else there is to say.
pub const STOPS: [&str; 23] = [
    "add i64",
    "add u64",
    "add u8",
    "sub i64",
    "sub u64",
    "sub u8",
    "mul i64",
    "mul u64",
    "mul u8",
    "neg i64",
    "neg u64",
    "neg u8",
    "div i64",
    "div i64 by zero",
    "div u64 by zero",
    "div u8 by zero",
    "rem i64 by zero",
    "rem u64 by zero",
    "rem u8 by zero",
    "convert i64 to u64",
    "convert i64 to u8",
    "convert u64 to i64",
    "convert u64 to u8",
];

/// What `Sample::ends` calls the limit of calls.
pub const LIMIT: &str = "the limit of calls";

/// The line that says which case runs.
pub const WHICH: &str = "fn which() -> i64 { 0 }\n";

/// What a case is there for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// It can't fail.
    Fine,
    /// It stops with this error of `STOPS`.
    Stop(&'static str),
    /// 1,000 calls are open.
    LastCall,
    /// The 1,001st call.
    OneCallMore,
    /// Whatever happens.
    Any,
}

/// A random program.
pub struct Sample {
    pub seed: u64,
    main: String,
    part: String,
    pub cases: Vec<Case>,
}

impl Sample {
    /// The program that runs case 0.
    pub fn program(&self) -> Program {
        self.lower().1
    }

    fn lower(&self) -> (Module, Program) {
        lower_modules("main.efe", &self.main, &[("part", &self.part)])
    }

    /// The files of the program with this line in place of `WHICH`, for `efe run`. It has no IR.
    pub fn files(&self, which: &str) -> Program {
        assert_eq!(self.main.matches(WHICH).count(), 1);
        let main = self.main.replace(WHICH, which);
        Program {
            path: "main.efe".to_owned(),
            ir: String::new(),
            files: vec![
                (String::new(), main),
                ("part".to_owned(), self.part.clone()),
            ],
            frames: String::new(),
        }
    }

    /// How each case ends in the interpreter: "" if it runs to its end, one of `STOPS`, or
    /// `LIMIT`. A case that ends otherwise than it has to fails the test.
    pub fn ends(&self) -> Vec<String> {
        let (mut module, _) = self.lower();
        let mut out = Vec::new();
        for (n, case) in self.cases.iter().enumerate() {
            choose(&mut module, n);
            let end = on_stack(|| {
                match efe_interp::run_with_args(&module, &[], &mut Vec::new(), &Options::default())
                {
                    Ok(_) => String::new(),
                    Err(Stop::Error(e)) if e.message.contains("nested calls") => LIMIT.to_owned(),
                    Err(Stop::Error(e)) => kind(&module, e.span, &e.message),
                    Err(other) => panic!("case {n} stopped: {other:?}"),
                }
            });
            match case {
                Case::Fine | Case::LastCall => assert_eq!(end, "", "case {n}, {case:?}"),
                Case::Stop(what) => assert_eq!(end, *what, "case {n}"),
                Case::OneCallMore => assert_eq!(end, LIMIT, "case {n}"),
                Case::Any => assert_ne!(end, LIMIT, "case {n}"),
            }
            out.push(end);
        }
        out
    }

    /// The largest frame of a function of the recursion, from its text. It is above a page.
    pub fn frame(&self, got: &str) -> u64 {
        let mut most = 0;
        let mut name = String::new();
        let starts: Vec<String> = functions(got).into_iter().map(|f| f.0 + ":").collect();
        for line in got.lines().map(words) {
            if starts.contains(&line) {
                name = line;
            } else if name.starts_with("fn.r") {
                let n = line.strip_prefix("sub rsp, ").unwrap_or("0");
                most = most.max(n.parse().expect("a number"));
            }
        }
        assert!(most >= 4096, "the largest frame of the recursion is {most}");
        most
    }

    /// FNV-1a of both files. A 0 stands between them.
    pub fn hash(&self) -> u64 {
        let files = [self.main.as_bytes(), &[0], self.part.as_bytes()];
        files.concat().iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    }

    /// Runs a check that has to fail, and gives the message. It has the seed and both files.
    pub fn shown(&self, check: impl FnOnce()) -> String {
        let why = catch_unwind(AssertUnwindSafe(|| self.guard(check)));
        let why = message(&*why.expect_err("the check has to fail")).to_owned();
        let seed = format!("the random program with the seed {} failed: ", self.seed);
        assert!(why.starts_with(&seed), "{why}");
        for file in [&self.main, &self.part] {
            assert!(why.contains(&format!("-----\n{file}\n-----")), "{why}");
        }
        why
    }

    /// Runs `check`. If it panics, for whatever reason, the seed and the whole program are
    /// part of the message.
    pub fn guard<T>(&self, check: impl FnOnce() -> T) -> T {
        match catch_unwind(AssertUnwindSafe(check)) {
            Ok(value) => value,
            Err(why) => {
                panic!(
                    "the random program with the seed {} failed: {}\n\
                     Only this one runs with EFE_SEEDS={}..{} set.\n\
                     ----- main.efe -----\n{}\n----- part.efe -----\n{}\n-----",
                    self.seed,
                    message(&*why),
                    self.seed,
                    self.seed + 1,
                    self.main,
                    self.part
                )
            }
        }
    }
}

/// The assembly text of each program. If compiling them together fails, each is compiled alone,
/// so that the message shows the one that is to blame.
pub fn compile_samples(samples: &[Sample]) -> Vec<String> {
    let texts = |some: &[Sample]| -> Vec<String> {
        let programs: Vec<Program> = some.iter().map(Sample::program).collect();
        let got = compile_all(real_runtime(), &raw(), &programs);
        got.into_iter().map(|g| g.1).collect()
    };
    let got = match catch_unwind(AssertUnwindSafe(|| texts(samples))) {
        Ok(got) => got,
        Err(why) => {
            for s in samples {
                s.guard(|| texts(std::slice::from_ref(s)));
            }
            resume_unwind(why)
        }
    };
    for (s, text) in samples.iter().zip(&got) {
        s.guard(|| assert!(!text.starts_with("error: "), "{text}"));
    }
    got
}

/// Makes `which` give this number.
fn choose(module: &mut Module, case: usize) {
    let which = module.functions.iter_mut().find(|f| f.name == "which");
    let op = &mut which.expect("`which`").body.ops[0];
    assert!(matches!(op.kind, OpKind::Const(Const::Int(_))));
    op.kind = OpKind::Const(Const::Int(case as i128));
}

/// Which of `STOPS` an error is: what the op at its place does, and with which types. Only a
/// division by zero shows in the message alone.
fn kind(module: &Module, at: efe_lexer::Span, message: &str) -> String {
    let mut found = Vec::new();
    for f in &module.functions {
        look(&f.body, &mut |op| {
            if op.span == at {
                found.extend(could_be(f, op));
            }
        });
    }
    assert_eq!(found.len(), 1, "{message}: {found:?}");
    let zero = if message.contains("by zero") {
        " by zero"
    } else {
        ""
    };
    format!("{}{zero}", found[0])
}

/// Every op of a region, with those inside of it.
fn look<'a>(region: &'a Region, each: &mut impl FnMut(&'a Op)) {
    for op in &region.ops {
        each(op);
        for inner in op.kind.regions() {
            look(inner, each);
        }
    }
}

/// What an op is called in `STOPS`, if it is one that can fail.
fn could_be(f: &Lowered, op: &Op) -> Option<String> {
    let name = |ty: &Type| match ty {
        Type::Tensor(t) => match t.dtype {
            Dt::Known(e) => e.as_str(),
            _ => "?",
        },
        _ => "?",
    };
    let of = |v: efe_ir::ValueId| name(&f.values[v.0 as usize]);
    match &op.kind {
        OpKind::Binary(
            what @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem),
            a,
            _,
        ) => Some(format!("{} {}", what.name(), of(*a))),
        OpKind::Unary(UnOp::Neg, a) => Some(format!("neg {}", of(*a))),
        OpKind::Convert(a) => Some(format!("convert {} to {}", of(*a), name(&op.ty))),
        _ => None,
    }
}

/// The text of a panic.
fn message(why: &(dyn Any + Send)) -> &str {
    let text = why.downcast_ref::<String>().map(String::as_str);
    let text = text.or(why.downcast_ref::<&str>().copied());
    text.unwrap_or("a panic without a text")
}

/// The seeds to run: `SEEDS`, or those of the variable `EFE_SEEDS`, as in `100..140`.
pub fn seeds() -> Vec<u64> {
    let Ok(range) = std::env::var("EFE_SEEDS") else {
        return SEEDS.to_vec();
    };
    let (from, to) = range.split_once("..").expect("EFE_SEEDS=from..to");
    (from.parse().expect("a number")..to.parse().expect("a number")).collect()
}

// ----- Numbers at random -----

/// SplitMix64. Seeds that are close to each other give numbers that aren't.
pub struct Dice(pub u64);

impl Dice {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number below `n`.
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// True in `n` of 100 throws.
    pub fn percent(&mut self, n: u64) -> bool {
        self.below(100) < n
    }

    pub fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u64) as usize]
    }
}

/// Cards that are dealt in a random order. When none is left, all come back. So a program
/// that is long enough has each of them.
struct Deck<T> {
    all: Vec<T>,
    left: Vec<T>,
}

impl<T: Copy> Deck<T> {
    fn new(all: &[T]) -> Self {
        Self {
            all: all.to_vec(),
            left: Vec::new(),
        }
    }

    fn deal(&mut self, dice: &mut Dice) -> T {
        if self.left.is_empty() {
            self.left.clone_from(&self.all);
        }
        let n = dice.below(self.left.len() as u64) as usize;
        self.left.remove(n)
    }
}

// ----- What there is -----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ty {
    I64,
    U64,
    U8,
    Bool,
    Str,
    Unit,
}

use Ty::{Bool, I64, Str, U8, U64, Unit};

const NUMBERS: [Ty; 3] = [I64, U64, U8];
/// What a parameter can be. Efe has no way to write `()` as a type.
const VALUES: [Ty; 5] = [I64, U64, U8, Bool, Str];

impl Ty {
    fn name(self) -> &'static str {
        match self {
            I64 => "i64",
            U64 => "u64",
            U8 => "u8",
            Bool => "bool",
            Str => "str",
            Unit => "()",
        }
    }
}

/// The ways to make a value.
#[derive(Clone, Copy)]
enum Form {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Neg,
    Not,
    From(Ty),
    Compare(&'static str, Ty),
    And,
    Or,
    If,
    Call,
    /// A block without a value.
    Block,
}

/// The kinds of statements.
#[derive(Clone, Copy)]
enum Step {
    Let,
    LetMut,
    Set,
    Print,
    If,
    IfElse,
    While,
    Call,
    Return,
}

#[derive(Clone)]
struct Var {
    name: String,
    ty: Ty,
    mutable: bool,
}

#[derive(Clone)]
struct Function {
    /// How the entry file calls it.
    name: String,
    params: Vec<Ty>,
    ret: Ty,
    /// Nothing in it can fail.
    safe: bool,
    /// How many calls one call of it can make, itself included.
    cost: u64,
}

/// An expression. `whole` says that it needs no parentheses inside another one.
struct Text {
    text: String,
    whole: bool,
}

fn whole(text: impl Into<String>) -> Text {
    Text {
        text: text.into(),
        whole: true,
    }
}

fn open(text: String) -> Text {
    Text { text, whole: false }
}

impl Text {
    fn inner(self) -> String {
        if self.whole {
            self.text
        } else {
            format!("({})", self.text)
        }
    }
}

// ----- Writing one -----

struct Writer {
    dice: Dice,
    numbers: [Deck<Form>; 3],
    bools: Deck<Form>,
    texts: Deck<Form>,
    units: Deck<Form>,
    steps: Deck<Step>,
    results: Deck<Ty>,
    functions: Vec<Function>,
    /// The file that is being written, and whether that is the entry.
    out: String,
    entry: bool,
    /// Of the function that is being written: what can be named, its result, whether it must
    /// not fail, whether it may call others, and what its calls cost so far.
    vars: Vec<Var>,
    ret: Ty,
    safe: bool,
    calls: bool,
    cost: u64,
    /// How often what is being written runs in one call, because of loops around it.
    rounds: u64,
    /// The next number for a name.
    names: u64,
    /// The most ops inside each other. Where something else matters, few are enough: the backend
    /// and the assembler need most of a test's time, and it grows with the program.
    deepest: u64,
}

/// What a function may cost.
const MOST: u64 = 60;

pub fn sample(seed: u64) -> Sample {
    let mut dice = Dice(seed);
    // The first number of a seed decides nothing, so that seed 0 is like any other.
    dice.next();
    Writer::new(dice).program(seed)
}

impl Writer {
    fn new(dice: Dice) -> Self {
        let number = |ty: Ty| {
            use Form::{Add, Call, Div, From, If, Mul, Neg, Not, Rem, Sub};
            let mut all = vec![Add, Sub, Mul, Div, Rem, Neg, Not, If, Call, Call];
            all.extend(NUMBERS.map(From));
            // Most programs are about `i64`.
            if ty == I64 {
                all.extend([Add, Sub, Mul, Call]);
            }
            Deck::new(&all)
        };
        let mut bools = vec![Form::Not, Form::And, Form::Or, Form::If, Form::Call];
        for op in ["==", "!=", "<", ">", "<=", ">="] {
            bools.extend(NUMBERS.map(|ty| Form::Compare(op, ty)));
        }
        bools.extend([Form::Compare("==", Bool), Form::Compare("!=", Bool)]);
        Self {
            dice,
            numbers: NUMBERS.map(number),
            bools: Deck::new(&bools),
            texts: Deck::new(&[Form::If, Form::Call]),
            units: Deck::new(&[Form::If, Form::Call, Form::Block]),
            steps: Deck::new(&[
                Step::Let,
                Step::Let,
                Step::LetMut,
                Step::Set,
                Step::Set,
                Step::Print,
                Step::Print,
                Step::If,
                Step::IfElse,
                Step::While,
                Step::Call,
                Step::Return,
            ]),
            results: Deck::new(&[I64, I64, U64, U8, Bool, Str, Unit]),
            functions: Vec::new(),
            out: String::new(),
            entry: false,
            vars: Vec::new(),
            ret: Unit,
            safe: true,
            calls: true,
            cost: 0,
            rounds: 1,
            names: 0,
            deepest: 3,
        }
    }

    // ----- Expressions -----

    /// A name that nothing else has. Some have letters of two bytes. `start` isn't `f`, `i` or `u`,
    /// because `f64`, `i64` and `u8` are types.
    fn name(&mut self, start: &str) -> String {
        self.names += 1;
        let more = if self.dice.percent(15) { "ö" } else { "" };
        format!("{start}{more}{}", self.names)
    }

    fn literal(&mut self, ty: Ty) -> Text {
        const I64S: [&str; 12] = [
            "0_i64",
            "1_i64",
            "-1_i64",
            "7_i64",
            "-10_i64",
            "255_i64",
            "2147483648_i64",
            "-2147483649_i64",
            "4294967295_i64",
            "9223372036854775807_i64",
            "-9223372036854775807_i64",
            "-9223372036854775807_i64 - 1_i64",
        ];
        const U64S: [&str; 9] = [
            "0_u64",
            "1_u64",
            "9_u64",
            "10_u64",
            "256_u64",
            "4294967296_u64",
            "9223372036854775807_u64",
            "9223372036854775809_u64",
            "18446744073709551615_u64",
        ];
        const U8S: [&str; 7] = [
            "0_u8", "1_u8", "2_u8", "100_u8", "127_u8", "128_u8", "255_u8",
        ];
        const TEXTS: [&str; 8] = [
            "",
            "a",
            "two words",
            "é",
            "\\t|",
            "🦀 x",
            "a \\\"b\\\"",
            "ß\\n%d {",
        ];
        let small = self.dice.percent(50);
        match ty {
            I64 if small => {
                let n = self.dice.below(100);
                if self.dice.percent(30) {
                    open(format!("-{}_i64", n + 1))
                } else {
                    whole(format!("{n}_i64"))
                }
            }
            U64 if small => whole(format!("{}_u64", self.dice.below(100))),
            U8 if small => whole(format!("{}_u8", self.dice.below(20))),
            I64 => open(self.dice.pick(&I64S).to_owned()),
            U64 => whole(self.dice.pick(&U64S)),
            U8 => whole(self.dice.pick(&U8S)),
            Bool => whole(self.dice.pick(&["true", "false"])),
            Str => whole(format!("\"{}\"", self.dice.pick(&TEXTS))),
            Unit => whole("{ }"),
        }
    }

    /// A variable, or a constant.
    fn leaf(&mut self, ty: Ty) -> Text {
        let fit: Vec<String> = self
            .vars
            .iter()
            .filter(|v| v.ty == ty)
            .map(|v| v.name.clone())
            .collect();
        if fit.is_empty() || self.dice.percent(20) {
            return self.literal(ty);
        }
        // The last ones are named more often.
        let n = fit.len() as u64;
        let back = self.dice.below(n).min(self.dice.below(n)) as usize;
        whole(fit[fit.len() - 1 - back].clone())
    }

    fn value(&mut self, ty: Ty, depth: u64) -> Text {
        let depth = depth.min(self.deepest);
        if depth == 0 || self.dice.percent(25) {
            return self.leaf(ty);
        }
        let deck = match ty {
            I64 => &mut self.numbers[0],
            U64 => &mut self.numbers[1],
            U8 => &mut self.numbers[2],
            Bool => &mut self.bools,
            Str => &mut self.texts,
            Unit => &mut self.units,
        };
        let form = deck.deal(&mut self.dice);
        self.form(form, ty, depth - 1)
    }

    /// A value from 0 to `most`, or in an `i64` from -`most` on.
    fn small(&mut self, ty: Ty, most: u64, depth: u64) -> Text {
        let value = self.value(ty, depth).inner();
        open(format!("{value} % {}_{}", most + 1, ty.name()))
    }

    /// A value from 1 to at most 7. Often it is 1, with which an error of `stop` is just outside
    /// of the type.
    fn little(&mut self, ty: Ty, depth: u64) -> String {
        if self.dice.percent(40) {
            return format!("1_{}", ty.name());
        }
        let value = self.value(ty, depth).inner();
        match ty {
            I64 => format!("({value} % 4_i64 + 4_i64)"),
            U64 => format!("({value} % 7_u64 + 1_u64)"),
            _ => format!("({value} % 4_u8 + 1_u8)"),
        }
    }

    /// `a op b`. Sometimes the second one stands on a line of its own.
    fn binary(&mut self, a: Text, op: &str, b: Text) -> Text {
        let (a, b) = (a.inner(), b.inner());
        let gap = if self.dice.percent(4) {
            "\n        "
        } else {
            " "
        };
        open(format!("{a} {op}{gap}{b}"))
    }

    fn form(&mut self, form: Form, ty: Ty, depth: u64) -> Text {
        // Where it may fail, one of seven takes whatever comes.
        let sure = self.safe || !self.dice.percent(15);
        let t = ty.name();
        match form {
            Form::Add | Form::Mul | Form::Sub if !sure => {
                let op = match form {
                    Form::Add => "+",
                    Form::Mul => "*",
                    _ => "-",
                };
                let (a, b) = (self.value(ty, depth), self.value(ty, depth));
                self.binary(a, op, b)
            }
            Form::Add => {
                let (a, b) = (self.small(ty, 99, depth), self.small(ty, 99, depth));
                self.binary(a, "+", b)
            }
            Form::Mul => {
                // 15 * 15 is a `u8`.
                let (a, b) = (self.small(ty, 15, depth), self.small(ty, 15, depth));
                self.binary(a, "*", b)
            }
            Form::Sub => {
                let (a, b) = (self.small(ty, 99, depth), self.small(ty, 99, depth));
                let a = if ty == I64 {
                    a
                } else {
                    open(format!("{} + 99_{t}", a.inner()))
                };
                self.binary(a, "-", b)
            }
            Form::Div | Form::Rem => {
                let op = if matches!(form, Form::Div) { "/" } else { "%" };
                let a = self.value(ty, depth);
                let b = if sure {
                    let b = self.small(ty, 98, depth).inner();
                    let up = if ty == I64 { 99 } else { 1 };
                    open(format!("{b} + {up}_{t}"))
                } else {
                    self.small(ty, 2, depth)
                };
                self.binary(a, op, b)
            }
            Form::Neg => {
                let a = match ty {
                    _ if !sure => self.value(ty, depth),
                    I64 => self.small(ty, 1000, depth),
                    // Of these, only 0 has one.
                    _ => self.small(ty, 0, depth),
                };
                // Without parentheses, the sign would belong to a literal.
                open(format!("-({})", a.text))
            }
            Form::Not => open(format!("!{}", self.value(ty, depth).inner())),
            Form::From(from) => {
                let a = if !sure || from == ty || from == U8 {
                    self.value(from, depth)
                } else if from == U64 {
                    self.small(from, 255, depth)
                } else {
                    let a = self.small(from, 127, depth).inner();
                    open(format!("{a} + 128_i64"))
                };
                whole(format!("{t}({})", a.text))
            }
            Form::Compare(op, of) => {
                let (a, b) = (self.value(of, depth), self.value(of, depth));
                self.binary(a, op, b)
            }
            // Two `bool`s, both computed only if the first one doesn't decide.
            Form::And | Form::Or => {
                let op = if matches!(form, Form::And) {
                    "&&"
                } else {
                    "||"
                };
                let (a, b) = (self.value(Bool, depth), self.value(Bool, depth));
                self.binary(a, op, b)
            }
            Form::If => {
                let cond = self.value(Bool, depth).text;
                let (a, b) = (self.value(ty, depth).text, self.value(ty, depth).text);
                open(format!("if {cond} {{ {a} }} else {{ {b} }}"))
            }
            Form::Call => self
                .call(Some(ty), depth)
                .map_or_else(|| self.leaf(ty), whole),
            Form::Block => whole("{ }"),
        }
    }

    /// A call of an earlier function that has this result, if one fits. Its cost is added.
    fn call(&mut self, ret: Option<Ty>, depth: u64) -> Option<String> {
        let fit: Vec<Function> = self
            .functions
            .iter()
            .filter(|f| ret.is_none_or(|r| f.ret == r) && (f.safe || !self.safe))
            .filter(|f| self.cost + f.cost * self.rounds <= MOST)
            .cloned()
            .collect();
        if !self.calls || fit.is_empty() {
            return None;
        }
        let f = &fit[self.dice.below(fit.len() as u64) as usize];
        self.cost += f.cost * self.rounds;
        Some(self.call_of(f, depth))
    }

    fn call_of(&mut self, f: &Function, depth: u64) -> String {
        let args: Vec<String> = f
            .params
            .iter()
            .map(|&ty| self.value(ty, depth.min(1)).text)
            .collect();
        let name = if self.entry {
            f.name.as_str()
        } else {
            f.name.trim_start_matches("part.")
        };
        format!("{name}({})", args.join(", "))
    }

    // ----- Statements -----

    fn line(&mut self, indent: usize, text: &str) {
        let pad = if self.dice.percent(10) {
            "\t".repeat(indent)
        } else {
            "    ".repeat(indent)
        };
        let end = match self.dice.below(40) {
            0 => " // ß",
            1..3 => "\r",
            _ => "",
        };
        self.out += &format!("{pad}{text}{end}\n");
    }

    /// `count` statements. What they name is forgotten at the end of the block.
    fn steps(&mut self, indent: usize, count: u64) {
        for _ in 0..count {
            let step = self.steps.deal(&mut self.dice);
            self.step(step, indent);
        }
    }

    /// The statements of an inner block.
    fn block(&mut self, indent: usize, last: Option<String>) {
        let known = self.vars.len();
        let count = 1 + self.dice.below(2);
        self.steps(indent, count);
        if let Some(last) = last {
            self.line(indent, &last);
        }
        self.vars.truncate(known);
    }

    fn step(&mut self, step: Step, indent: usize) {
        match step {
            Step::Let | Step::LetMut => {
                let ty = self.dice.pick(&[I64, I64, U64, U8, Bool, Str, Unit]);
                self.bind(ty, matches!(step, Step::LetMut), indent);
            }
            Step::Set => {
                let fit: Vec<Var> = self.vars.iter().filter(|v| v.mutable).cloned().collect();
                if fit.is_empty() {
                    return self.bind(I64, true, indent);
                }
                let v = &fit[self.dice.below(fit.len() as u64) as usize];
                let value = self.value(v.ty, 2).text;
                self.line(indent, &format!("{} = {value};", v.name));
            }
            Step::Print => {
                let mut args = Vec::new();
                for _ in 0..self.dice.below(5) {
                    let ty = self.dice.pick(&[I64, U64, U8, Bool, Str, Unit]);
                    args.push(self.value(ty, 2).text);
                }
                for label in ["sum: ", "größe: "] {
                    if self.dice.percent(20) {
                        args.push(format!("{label}{}", self.value(I64, 1).text));
                    }
                }
                self.line(indent, &format!("print({});", args.join(", ")));
            }
            // Not too deep: a program with a recursion may have only so many blocks.
            Step::If | Step::IfElse | Step::While if indent > 3 => {
                let ty = self.dice.pick(&NUMBERS);
                self.bind(ty, false, indent);
            }
            Step::If | Step::IfElse => {
                let cond = self.value(Bool, 2).text;
                self.line(indent, &format!("if {cond} {{"));
                self.block(indent + 1, None);
                if matches!(step, Step::IfElse) {
                    self.line(indent, "} else {");
                    self.block(indent + 1, None);
                }
                self.line(indent, "}");
            }
            Step::While => {
                let ty = self.dice.pick(&NUMBERS);
                let count = 1 + self.dice.below(3);
                let name = self.name("n");
                let t = ty.name();
                self.line(indent, &format!("let mut {name}: {t} = {count}_{t};"));
                let mut cond = format!("{name} > 0_{t}");
                if self.dice.percent(30) {
                    cond += &format!(" && {}", self.value(Bool, 1).inner());
                }
                self.line(indent, &format!("while {cond} {{"));
                self.line(indent + 1, &format!("{name} = {name} - 1_{t};"));
                // It can be read, but only the line above changes it.
                self.vars.push(Var {
                    name,
                    ty,
                    mutable: false,
                });
                self.rounds *= count;
                self.block(indent + 1, None);
                self.rounds /= count;
                self.vars.pop();
                self.line(indent, "}");
            }
            Step::Call => match self.call(None, 1) {
                Some(call) => self.line(indent, &format!("{call};")),
                None => self.bind(I64, false, indent),
            },
            Step::Return => {
                let cond = self.value(Bool, 2).text;
                let last = self.returned();
                self.line(indent, &format!("if {cond} {{"));
                self.block(indent + 1, Some(last));
                self.line(indent, "}");
            }
        }
    }

    fn returned(&mut self) -> String {
        if self.ret == Unit {
            "return;".to_owned()
        } else {
            format!("return {};", self.value(self.ret, 2).text)
        }
    }

    /// `let v: T = …;`, and the same with `mut`.
    fn bind(&mut self, ty: Ty, mutable: bool, indent: usize) {
        let value = self.value(ty, 3).text;
        self.bind_to(ty, mutable, indent, &value);
    }

    fn bind_to(&mut self, ty: Ty, mutable: bool, indent: usize, value: &str) {
        let name = self.name("v");
        let start = if mutable { "let mut" } else { "let" };
        let of = if ty == Unit || self.dice.percent(50) {
            String::new()
        } else {
            format!(": {}", ty.name())
        };
        self.line(indent, &format!("{start} {name}{of} = {value};"));
        self.vars.push(Var { name, ty, mutable });
    }

    // ----- Functions -----

    /// Starts a function, and gives its name in its own file.
    fn begin(&mut self, start: &str, params: &[Ty], ret: Ty, safe: bool) -> String {
        let name = self.name(start);
        self.begin_as(&name, params, ret, safe);
        name
    }

    fn begin_as(&mut self, name: &str, params: &[Ty], ret: Ty, safe: bool) {
        self.vars.clear();
        for &ty in params {
            let name = self.name("p");
            self.vars.push(Var {
                name,
                ty,
                mutable: false,
            });
        }
        (self.ret, self.safe, self.calls) = (ret, safe, true);
        (self.cost, self.rounds) = (1, 1);
        let given: Vec<String> = self
            .vars
            .iter()
            .map(|v| format!("{}: {}", v.name, v.ty.name()))
            .collect();
        let start = if self.entry { "" } else { "pub " };
        let gives = if ret == Unit {
            String::new()
        } else {
            format!(" -> {}", ret.name())
        };
        self.line(
            0,
            &format!("{start}fn {name}({}){gives} {{", given.join(", ")),
        );
    }

    /// Ends a function, and gives it to those that come later.
    fn end(&mut self, name: &str, params: &[Ty]) -> Function {
        self.last();
        self.out += "}\n\n";
        let place = if self.entry { "" } else { "part." };
        Function {
            name: format!("{place}{name}"),
            params: params.to_vec(),
            ret: self.ret,
            safe: self.safe,
            cost: self.cost,
        }
    }

    /// The result, or an `if` whose two arms both return. Nothing comes behind that one.
    fn last(&mut self) {
        if self.dice.percent(30) {
            let cond = self.value(Bool, 2).text;
            for start in [format!("if {cond} {{"), "} else {".to_owned()] {
                self.line(1, &start);
                let last = self.returned();
                self.line(2, &last);
            }
            self.line(1, "}");
        } else if self.ret != Unit {
            let value = self.value(self.ret, 3).text;
            self.line(1, &value);
        }
    }

    fn params(&mut self, least: u64, more: u64) -> Vec<Ty> {
        (0..least + self.dice.below(more))
            .map(|_| self.dice.pick(&VALUES))
            .collect()
    }

    fn function(&mut self, safe: bool) {
        let params = self.params(0, 5);
        let ret = self.results.deal(&mut self.dice);
        let name = self.begin("g", &params, ret, safe);
        let count = 2 + self.dice.below(4);
        self.steps(1, count);
        let f = self.end(&name, &params);
        self.functions.push(f);
    }

    // ----- The errors -----

    /// An expression that stops with this error, whatever its parts are.
    fn stop(&mut self, what: &str) -> (Ty, String) {
        let ty = match what.split(' ').nth(1) {
            Some("i64") => I64,
            Some("u64") => U64,
            _ => U8,
        };
        let t = ty.name();
        let (a, b) = (self.little(ty, 2), self.little(ty, 1));
        let any = self.value(ty, 2).inner();
        let zero = format!("({any} % 1_{t})");
        let other = self.dice.percent(50);
        let text = match what {
            "add i64" if other => {
                format!("(-9223372036854775800_i64 - {a}) + (-7_i64 - {b})")
            }
            "add i64" => format!("(9223372036854775800_i64 + {a}) + (6_i64 + {b})"),
            "sub i64" if other => {
                format!("(-9223372036854775800_i64 - {a}) - (7_i64 + {b})")
            }
            "sub i64" => format!("(9223372036854775800_i64 + {a}) - (-6_i64 - {b})"),
            "mul i64" if other => {
                format!("(3037000500_i64 + {a}) * (-3037000500_i64 - {b})")
            }
            "mul i64" => format!("(4611686018427387904_i64 + {a}) * (1_i64 + {b})"),
            "neg i64" => format!("-(-9223372036854775807_i64 - {a} / {a})"),
            "div i64" => format!("(-9223372036854775807_i64 - {a} / {a}) / (0_i64 - {b} / {b})"),
            "add u64" => format!("(18446744073709551600_u64 + {a}) + (14_u64 + {b})"),
            "mul u64" if other => {
                format!("(18446744073709551600_u64 + {a}) * (18446744073709551600_u64 + {b})")
            }
            "mul u64" => format!("(9223372036854775807_u64 + {a}) * (1_u64 + {b})"),
            "add u8" => format!("(250_u8 + {a}) + (4_u8 + {b})"),
            "mul u8" => format!("(127_u8 + {a}) * (1_u8 + {b})"),
            "sub u64" | "sub u8" => format!("{a} - ({a} + {b})"),
            "neg u64" | "neg u8" => format!("-({a})"),
            "convert i64 to u64" => return (U64, format!("u64(0_i64 - {a})")),
            "convert i64 to u8" if other => return (U8, format!("u8(0_i64 - {a})")),
            "convert i64 to u8" => return (U8, format!("u8(255_i64 + {a})")),
            "convert u64 to i64" => return (I64, format!("i64(9223372036854775807_u64 + {a})")),
            "convert u64 to u8" => return (U8, format!("u8(255_u64 + {a})")),
            _ if what.starts_with("div") => format!("{any} / {zero}"),
            _ => format!("{any} % {zero}"),
        };
        (ty, text)
    }

    /// The statement that stops, in one of a few places.
    fn stop_here(&mut self, what: &str, indent: usize) {
        let (ty, text) = self.stop(what);
        let t = ty.name();
        match self.dice.below(5) {
            0 => self.line(indent, &format!("print(\"no\", {text}, end: 1_i64);")),
            1 => {
                self.line(indent, &format!("if ({text}) == 1_{t} {{"));
                self.block(indent + 1, None);
                self.line(indent, "}");
            }
            2 => {
                let name = self.name("w");
                self.line(indent, &format!("let mut {name} = 2_i64;"));
                self.line(indent, &format!("while {name} > 0_i64 {{"));
                self.line(indent + 1, &format!("{name} = {name} - 1_i64;"));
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

    /// A function that stops with this error, and up to two that call it. The last one is
    /// what `main` calls.
    fn stopping(&mut self, what: &str) -> Function {
        let mut inner: Option<Function> = None;
        for _ in 0..1 + self.dice.below(3) {
            let params = self.params(0, 4);
            let ret = self.results.deal(&mut self.dice);
            let name = self.begin("s", &params, ret, true);
            // A `return` before it could leave the function.
            if self.dice.percent(50) {
                self.steps_without_return(1);
            }
            match &inner {
                None => self.stop_here(what, 1),
                Some(f) => {
                    let call = self.call_of(f, 1);
                    self.line(1, &format!("{call};"));
                }
            }
            inner = Some(self.end(&name, &params));
        }
        inner.expect("at least one")
    }

    fn steps_without_return(&mut self, indent: usize) {
        for _ in 0..1 + self.dice.below(2) {
            let step = self
                .dice
                .pick(&[Step::Let, Step::LetMut, Step::Set, Step::Print]);
            self.step(step, indent);
        }
    }

    // ----- The recursion -----

    /// One to three functions that call each other in a circle, each with the number of rounds
    /// to go. At the end the last one calls a chain that is up to three calls long. `go` says
    /// what happens there: with 1 the error `what`. Gives the first of them, and the number of
    /// calls in the chain.
    fn recursion(&mut self, what: &str) -> (Function, u64) {
        // The chain, the innermost first.
        let length = 1 + self.dice.below(3);
        let mut chain = String::new();
        for n in 0..length {
            let name = self.begin("c", &[I64], I64, true);
            self.calls = false;
            let go = self.vars[0].name.clone();
            self.steps_without_return(1);
            if n == 0 {
                self.line(1, &format!("if {go} == 1_i64 {{"));
                let known = self.vars.len();
                self.stop_here(what, 2);
                self.vars.truncate(known);
                self.line(1, "}");
            } else {
                self.bind_to(I64, false, 1, &format!("{chain}({go})"));
            }
            self.end(&name, &[I64]);
            chain = name;
        }

        // A call with many arguments. They stand in the frame of the caller.
        let params: Vec<Ty> = [I64, I64, I64].into_iter().chain(VALUES).collect();
        let count = 505 + self.dice.below(60) as usize;
        let many: Vec<Ty> = (0..count).map(|_| self.dice.pick(&params)).collect();
        let wide = self.begin("w", &many, I64, true);
        self.calls = false;
        self.steps_without_return(1);
        self.end(&wide, &many);

        let circle = 1 + self.dice.below(3);
        let names: Vec<String> = (0..circle).map(|_| self.name("r")).collect();
        let widest = self.dice.below(circle);
        for n in 0..circle {
            self.begin_as(&names[n as usize], &params, I64, true);
            self.calls = false;
            let [left, go] = [0, 1].map(|n: usize| self.vars[n].name.clone());
            self.steps_without_return(1);
            if n == widest {
                let args: Vec<String> = many
                    .iter()
                    .map(|&ty| {
                        if self.dice.percent(80) {
                            return self.literal(ty).text;
                        }
                        let fit: Vec<String> = self
                            .vars
                            .iter()
                            .filter(|v| v.ty == ty)
                            .map(|v| v.name.clone())
                            .collect();
                        fit[self.dice.below(fit.len() as u64) as usize].clone()
                    })
                    .collect();
                // The frame is as large if the call is rare, and the interpreter is slow. 89 has no
                // factor in common with the number of functions, so each of them has its turn.
                self.line(1, &format!("if {left} % 89_i64 == 7_i64 {{"));
                self.line(2, &format!("print(\"wide\", {wide}({}));", args.join(", ")));
                self.line(1, "}");
            }
            self.line(1, &format!("if {left} > 0_i64 {{"));
            let known = self.vars.len();
            let next = &names[((n + 1) % circle) as usize];
            let mut given = vec![format!("{left} - 1_i64"), go.clone()];
            given.extend(
                params[2..]
                    .iter()
                    .map(|&ty| self.value(ty, 1).text)
                    .collect::<Vec<_>>(),
            );
            let call = format!("{next}({})", given.join(", "));
            // Up to two more blocks deep. The interpreter stops at 5,000.
            match self.dice.below(3) {
                0 => self.bind_to(I64, false, 2, &call),
                1 => {
                    let cond = self.value(Bool, 1).text;
                    let value = format!("if {cond} {{ {call} }} else {{ {call} }}");
                    self.bind_to(I64, false, 2, &value);
                }
                _ => {
                    let name = self.name("v");
                    self.line(2, &format!("let mut {name}: i64 = 1_i64;"));
                    self.line(2, &format!("while {name} == 1_i64 {{"));
                    self.line(3, &format!("{name} = 2_i64 + {call} % 100_i64 * 2_i64;"));
                    self.line(2, "}");
                    self.vars.push(Var {
                        name,
                        ty: I64,
                        mutable: true,
                    });
                }
            }
            self.steps_without_return(2);
            let back = self.returned();
            self.line(2, &back);
            self.vars.truncate(known);
            self.line(1, "}");
            self.bind_to(I64, false, 1, &format!("{chain}({go})"));
            self.last();
            self.out += "}\n\n";
        }
        let first = Function {
            name: names[0].clone(),
            params,
            ret: I64,
            safe: true,
            cost: 0,
        };
        (first, length)
    }

    // ----- The program -----

    fn program(mut self, seed: u64) -> Sample {
        for safe in [true, false] {
            self.function(safe);
        }
        let part = std::mem::take(&mut self.out);

        self.entry = true;
        if self.dice.percent(30) {
            self.out += "\u{feff}";
        }
        self.out += "import part;\n\n";
        self.out += WHICH;
        self.out += "\n";
        for safe in [true, false, true, false] {
            self.function(safe);
        }
        self.deepest = 1;
        // Every second one, so two seeds in a row have all of them.
        let stops: Vec<&'static str> = STOPS
            .iter()
            .enumerate()
            .filter(|(n, _)| *n as u64 % 2 == seed % 2)
            .map(|(_, what)| *what)
            .collect();
        let mut calls: Vec<(Case, Function)> = Vec::new();
        for what in stops {
            let f = self.stopping(what);
            calls.push((Case::Stop(what), f));
        }
        let deep = self.dice.pick(&STOPS);
        let (recursion, length) = self.recursion(deep);

        self.begin_as("main", &[], Unit, true);
        self.calls = false;
        self.deepest = 0;
        self.line(1, "let c = which();");
        self.line(1, "print(\"start\", c);");
        self.line(1, "if c == 0_i64 {");
        for f in self.functions.clone().iter().filter(|f| f.safe) {
            let call = self.call_of(f, 1);
            self.line(2, &format!("print({call});"));
        }
        self.line(1, "}");
        let mut cases = vec![Case::Fine];
        let mut case = |writer: &mut Self, what: Case, call: &str| {
            writer.line(1, &format!("if c == {}_i64 {{", cases.len()));
            writer.line(2, &format!("print({call});"));
            writer.line(1, "}");
            cases.push(what);
        };
        for (what, f) in calls {
            let call = self.call_of(&f, 1);
            case(&mut self, what, &call);
        }
        // `r(n)` opens n + 1 calls, and then those of the chain.
        for (what, left, go) in [
            (Case::LastCall, 999 - length, 0),
            (Case::OneCallMore, 1000 - length, 0),
            (Case::Stop(deep), 999 - length, 1),
        ] {
            let mut args = vec![format!("{left}_i64"), format!("{go}_i64")];
            for &ty in &recursion.params[2..] {
                args.push(self.value(ty, 1).text);
            }
            case(
                &mut self,
                what,
                &format!("{}({})", recursion.name, args.join(", ")),
            );
        }
        self.safe = false;
        for f in self.functions.clone().iter().filter(|f| !f.safe) {
            let call = self.call_of(f, 1);
            case(&mut self, Case::Any, &call);
        }
        self.line(1, "print(\"end\", c);");
        self.out += "}\n";
        Sample {
            seed,
            main: self.out,
            part,
            cases,
        }
    }
}
