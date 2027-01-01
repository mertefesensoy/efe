//! The interpreter: frames, regions, ops and calls.
//!
//! # Execution
//!
//! A call gets a [`Frame`]: a slot per IR value and per `let mut` slot, and
//! the sizes, ranks and element types its signature binds (`Env`). A region
//! runs its ops in order until a terminator: `yield`, `condition`, or
//! `return`, which unwinds every enclosing region of the call.
//!
//! # Runtime checks (C11)
//!
//! `conform` checks a value against a type, binding what isn't bound yet:
//!
//! - at a call's entry (each argument against its parameter), so `B` in
//!   `x: tensor[f32; B, D]` takes the argument's size and every other `B`
//!   must agree; sizes written as arithmetic (`2 * N`) are checked once the
//!   names in them are bound;
//! - at `return`, at struct and layer construction, and at `check` ops.
//!
//! A weak value (C4) takes the type it is checked against.
//!
//! # In-place writes (C10, decisions 106 and 122)
//!
//! Values are shared until written, and a value moves on its last use
//! instead of being shared ([`crate::moves`]): `x[i] = v`, `s = s + t`,
//! `out = emit(out, t)`, `st.out = st.out + t` and `st.w[i] = v` then write
//! in place when nothing else holds the value. Another owner (`let mut a =
//! b;` shares `b`'s storage) makes the write copy first, so `b` never
//! changes.
//!
//! # Stack
//!
//! An interpreted call recurses through `call`, `region`, `op` and the ops
//! that hold regions; those stay thin, and the work of an op runs in
//! `#[inline(never)]` helpers, so 1,000 nested calls fit the CLI's 8 MiB
//! thread in a debug build (C21).

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::rc::Rc;

use efe_check::dim::{Atom, Dim, Poly, SizeValue};
use efe_check::ty::{Dt, Names, Rest, Ty, write_ty};
use efe_ir::{
    ArmPattern, BinOp, Builtin, CheckReason, Const, FuncId, Function, Logic, MatchArm, MemberRole,
    Module, Op, OpKind, Region, ValueId,
};
use efe_parser::{Dtype, ElemType, Span};
use efe_resolve::{DefId, DefKind};

use crate::builtins;
use crate::carried::{RtTy, Stands, Types, parts};
use crate::error::{Fail, RuntimeError, Stop};
use crate::format;
use crate::index;
use crate::misfits;
use crate::moves::{self, CHECKED, FIELD_OUT, LAST_READ, Moves, PLACE_OUT, Step};
use crate::ops;
use crate::rng::Rng;
use crate::tape::{self, Op as Diff, Tape};
use crate::value::{
    Agg, Data, EnumVal, Fields, ListVal, RangeVal, Tensor, Value, Was, adopt, convert, is_float,
    tensor_type_text, type_text,
};
use crate::{Options, Stats};

mod checks;
mod file_io;
mod maps;
mod reads;
mod sites;
pub(crate) mod sound;

use reads::Kept;
use sites::Site;

/// What a region ended with.
enum Flow {
    /// It ran out of ops (never, in a verified module).
    Next,
    /// `yield`, with a value or none.
    Yield(Option<Value>),
    /// `return`: leaves the function.
    Return(Value),
    /// `condition`, ending a `while`'s condition.
    Cond(bool),
}

/// What a call's signature binds.
#[derive(Default, Debug, Clone)]
struct Env {
    dims: HashMap<DefId, i64>,
    dtypes: HashMap<DefId, ElemType>,
    rests: HashMap<DefId, Vec<usize>>,
}

impl Env {
    /// For the fields of a struct: their sizes bind afresh, but an element-type variable
    /// in the struct's type arguments is the one of the function. It moves there, and
    /// goes back after.
    fn of_elements(&mut self) -> Self {
        Self {
            dtypes: std::mem::take(&mut self.dtypes),
            ..Self::default()
        }
    }

    /// What the variables that this binds stand for in a type.
    fn stands(&self) -> Stands<'_> {
        Stands {
            dtypes: Some(&self.dtypes),
            ..Stands::default()
        }
    }
}

/// One call's values.
struct Frame {
    values: Vec<Option<Value>>,
    slots: Vec<Option<Value>>,
    env: Env,
    /// Which of this function's values move on their last use.
    moves: Rc<Moves>,
    /// The op running now (its result): a read of a value whose last use
    /// it is takes the value.
    at: ValueId,
    /// The function running, for a site's entry resolved when the program
    /// was loaded (decision 204).
    func: FuncId,
    /// What the function's type parameters stand for in this call, for its
    /// checks against them. Empty when it has none.
    params: Vec<Option<Rc<RtTy>>>,
    /// What the type variables hold, in the soundness mode only.
    held: Option<Box<sound::Held>>,
}

pub(crate) struct Interp<'m, 'o> {
    m: &'m Module,
    out: &'o mut dyn Write,
    rng: Rng,
    globals: Vec<Option<Value>>,
    initializing: bool,
    /// The call sites of the active calls, outermost first.
    calls: Vec<Span>,
    max_calls: usize,
    /// The blocks open at once across the active calls, and their limit.
    blocks: usize,
    max_blocks: usize,
    /// The stack address where the run started, and how much stack below it
    /// the run may use (`Options::stack_budget`).
    stack_base: usize,
    stack_budget: usize,
    pub(crate) stats: Stats,
    moves: Vec<Option<Rc<Moves>>>,
    /// False to share every value instead of moving it (`Options::moves`).
    moving: bool,
    /// The recording tape, while a function containing `grad` runs.
    tape: Option<Tape>,
    /// The generation of the latest tape: marks of others are stale.
    tape_gen: u32,
    tape_budget: usize,
    /// How many calls are active, `main` and constants' inits included.
    depth: usize,
    /// The carried types of lists and generic enums (Stage G3b2).
    types: Types<'m>,
    /// Carried types by function and operation (decisions 199 and 204).
    sites: Vec<Vec<Site>>,
    /// Which values of each function are items matched with their printed type
    /// when they are read (decision 272).
    claims: Vec<Vec<bool>>,
    /// Which parameters of each function name a size inside a container.
    sized: Vec<Vec<bool>>,
    /// Which functions check a value against a type parameter of their own.
    checks_params: Vec<bool>,
    /// False to skip a map's type bookkeeping (`Options::map_types`).
    map_types: bool,
    /// The soundness mode's findings; `None` in a normal run.
    pub(crate) sound: Option<Box<sound::Sound>>,
}

type R<T> = Result<T, Stop>;

impl<'m, 'o> Interp<'m, 'o> {
    pub(crate) fn new(m: &'m Module, out: &'o mut dyn Write, options: &Options) -> Self {
        let mut this = Self::bare(m, out, options);
        this.sites = m.functions.iter().map(|f| this.sites_of(f)).collect();
        this.claims = m.functions.iter().map(|f| reads::claims_of(m, f)).collect();
        this.sized = m
            .functions
            .iter()
            .map(|f| reads::sized_containers(m, f))
            .collect();
        this.checks_params = m.functions.iter().map(checks::checks_params).collect();
        this
    }

    fn bare(m: &'m Module, out: &'o mut dyn Write, options: &Options) -> Self {
        Self {
            m,
            out,
            rng: Rng::new(options.seed),
            globals: vec![None; m.globals.len()],
            initializing: false,
            calls: Vec::new(),
            max_calls: options.max_calls,
            blocks: 0,
            max_blocks: options.max_blocks,
            stack_base: 0,
            stack_budget: options.stack_budget,
            stats: Stats::default(),
            moves: vec![None; m.functions.len()],
            moving: options.moves,
            tape: None,
            tape_gen: 0,
            tape_budget: options.tape_budget,
            depth: 0,
            types: Types::new(m),
            sites: Vec::new(),
            claims: Vec::new(),
            sized: Vec::new(),
            checks_params: Vec::new(),
            map_types: options.map_types,
            sound: None,
        }
    }

    /// Evaluates every constant, in the module's order (dependencies first),
    /// then calls `main`.
    pub(crate) fn run(&mut self, args: &[String]) -> R<Option<String>> {
        let Some(main) = self.m.main else {
            return Err(self.fail(Fail::new("the program has no `fn main()`"), Span::new(0, 0)));
        };
        let f = self.m.function(main);
        let Some(takes_args) = self.m.main_accepts_args() else {
            return Err(self.fail(
                Fail::new("`main` must take no parameters or one `list[str]`, and return nothing or a `Result`"),
                f.span,
            ));
        };
        if !takes_args && !args.is_empty() {
            return Err(self.fail(Fail::new("`main` takes no program arguments"), f.span));
        }
        let arguments = if takes_args {
            let values = args
                .iter()
                .map(|arg| Value::Str(Rc::new(arg.clone())))
                .collect();
            vec![Value::List(Rc::new(ListVal::new(
                values,
                self.types.text(),
            )))]
        } else {
            Vec::new()
        };
        self.stack_base = stack_address();
        self.initializing = true;
        for (i, g) in self.m.globals.iter().enumerate() {
            // An untyped constant's value is weak (decision 136): the bit
            // and division flags come from the operators that computed it.
            let v = self.invoke(g.init, Vec::new(), g.span, None)?;
            self.globals[i] = Some(v);
        }
        self.initializing = false;
        let result = self.invoke(main, arguments, f.span, None)?;
        self.out.flush().map_err(output_error)?;
        self.main_result(result, f.span)
    }

    fn main_result(&self, result: Value, at: Span) -> R<Option<String>> {
        match result {
            Value::Unit => Ok(None),
            Value::Enum(value) => {
                let layout = self.m.enum_of(value.def);
                let tag = layout.and_then(|layout| layout.variants.get(value.variant as usize));
                match (tag.map(|v| v.name.as_str()), &*value.fields) {
                    (Some("Ok"), [_]) => Ok(None),
                    (Some("Err"), [error]) => format::value_text(error, self.m)
                        .map(Some)
                        .map_err(|e| self.fail(e, at)),
                    _ => Err(self.internal("invalid Result returned by main", at)),
                }
            }
            _ => Err(self.internal("invalid value returned by main", at)),
        }
    }

    pub(crate) fn run_unit(&mut self) -> R<()> {
        if let Some(error) = self.run(&[])? {
            let at = self
                .m
                .main
                .map_or(Span::new(0, 0), |main| self.m.function(main).span);
            return Err(self.fail(Fail::new(error), at));
        }
        Ok(())
    }

    // ----- Gradients -----

    /// `grad(loss, wrt: x)`: walks this call's tape back from `loss` to the
    /// leaves `x` holds, and gives a value of `x`'s type (decision 66).
    #[inline(never)]
    fn grad_op(
        &mut self,
        f: &'m Function,
        fr: &mut Frame,
        loss: ValueId,
        wrt: ValueId,
        at: Span,
    ) -> R<Value> {
        let owner = match &self.tape {
            Some(t) if t.depth == self.depth => None,
            Some(t) => Some(t.owner.clone()),
            None => {
                return Err(self.internal("`grad` ran with no tape recording", at));
            }
        };
        if let Some(owner) = owner {
            return Err(self.fail(
                Fail::new(format!(
                    "nested `grad` isn't supported: `{}` takes a gradient while the tape of \
                     `{owner}` is recording",
                    f.name
                ))
                .hint("take the gradients one after the other, each in a call of its own"),
                at,
            ));
        }
        let l = self.tensor(fr, loss, at, "`grad`'s loss")?;
        if !l.shape().is_empty() || !l.is_float() {
            return Err(self.fail(
                Fail::new(format!(
                    "`grad` needs a float scalar loss, not `{}`",
                    crate::value::tensor_type_text(&l)
                )),
                at,
            ));
        }
        let w = self.get(fr, wrt, at)?;
        let Some(tape) = self.tape.as_ref() else {
            return Err(self.internal("`grad` ran with no tape recording", at));
        };
        let mut targets = HashSet::new();
        self.grad_targets(&w, tape, true, &mut targets)
            .map_err(|e| self.fail(e, at))?;
        let found = match tape.node_of(&l) {
            Some(n) => tape.backward(n, &targets).map_err(|e| self.fail(e, at))?,
            None => HashMap::new(),
        };
        Ok(self.grad_value(&w, tape, &found, false))
    }

    /// Collects the tape nodes of `w`'s tensors, checking it is something
    /// `grad` is taken with respect to: a float tensor that isn't a buffer
    /// (`top`: named by `wrt:` itself), or a layer.
    fn grad_targets(
        &self,
        w: &Value,
        tape: &Tape,
        top: bool,
        out: &mut HashSet<u32>,
    ) -> Result<(), Fail> {
        match w {
            Value::Tensor(t) => {
                if !t.is_float() {
                    if top {
                        return Err(Fail::new(format!(
                            "`grad` is taken with respect to a float tensor or a layer, not `{}`",
                            crate::value::tensor_type_text(t)
                        ))
                        .hint(
                            "integers have no gradient; take it with respect to a float tensor",
                        ));
                    }
                    return Ok(());
                }
                if let Some(n) = tape.node_of(t) {
                    if top && tape.is_buffer(n) {
                        return Err(Fail::new(
                            "`grad` isn't taken with respect to a buffer".to_owned(),
                        )
                        .hint("buffers aren't trained; make it a param"));
                    }
                    out.insert(n);
                }
                Ok(())
            }
            Value::Layer(a) => {
                for field in a.fields.iter() {
                    self.grad_targets(field, tape, false, out)?;
                }
                Ok(())
            }
            // A `str` buffer has no gradient, as an integer one has none;
            // `grad_value` keeps it as it is.
            Value::Str(_) if !top => Ok(()),
            other => {
                let shown = type_text(other, &|d| self.m.def_name(d).to_owned());
                Err(Fail::new(format!(
                    "`grad` is taken with respect to a float tensor or a layer, not `{shown}`"
                )))
            }
        }
    }

    /// The gradient with `w`'s type: each float tensor's adjoint (zeros if
    /// the loss doesn't reach it), rounded to its type; a layer's buffers
    /// get zeros (`buffer`: under a buffer member).
    fn grad_value(
        &self,
        w: &Value,
        tape: &Tape,
        found: &HashMap<u32, Vec<f64>>,
        buffer: bool,
    ) -> Value {
        match w {
            Value::Tensor(t) => {
                let adjoint = if buffer {
                    None
                } else {
                    tape.node_of(t).and_then(|n| found.get(&n).cloned())
                };
                let g = match tape::float_dtype(t) {
                    Some(d) => tape::gradient(adjoint, t.shape(), d),
                    None => {
                        Tensor::new(t.shape().to_vec(), Data::filled(t.dtype(), t.len(), false))
                    }
                };
                Value::Tensor(g.with_weak(t.weak))
            }
            Value::Layer(a) => {
                let roles: Vec<bool> = self
                    .m
                    .layer_of(a.def)
                    .map(|l| {
                        l.members
                            .iter()
                            .map(|m| m.role == MemberRole::Buffer)
                            .collect()
                    })
                    .unwrap_or_default();
                let fields: Vec<Value> = a
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let b = buffer || roles.get(i).copied().unwrap_or(false);
                        self.grad_value(v, tape, found, b)
                    })
                    .collect();
                Value::Layer(Rc::new(Agg {
                    def: a.def,
                    fields: fields.into(),
                }))
            }
            other => other.clone(),
        }
    }

    // ----- Errors -----

    /// A backstop: stops cleanly before the thread's stack runs out. The
    /// counted limits (`max_calls`, `max_blocks`) stop every program first
    /// on a [`crate::STACK_SIZE`] thread, in debug and release builds alike
    /// (record section 3); this guards an embedder's smaller thread or a
    /// stack-hungry case nobody measured. Checked at every call and region.
    #[inline(never)]
    fn stack_check(&self, at: Span) -> R<()> {
        let used = self.stack_base.saturating_sub(stack_address());
        if used > self.stack_budget {
            return Err(self.too_deep(at));
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn too_deep(&self, at: Span) -> Stop {
        self.fail(
            Fail::new(format!(
                "out of stack: the active calls and blocks need more than {}",
                bytes_text(self.stack_budget)
            ))
            .hint("a recursion this deep usually never ends; check its base case"),
            at,
        )
    }

    fn fail(&self, f: Fail, span: Span) -> Stop {
        Stop::Error(Box::new(RuntimeError {
            message: f.message,
            span,
            hint: f.hint,
            calls: self.calls.iter().rev().copied().collect(),
            prelude: self.m.prelude.clone(),
        }))
    }

    fn internal(&self, what: &str, span: Span) -> Stop {
        self.fail(
            Fail::new(format!("internal error in the interpreter: {what}")),
            span,
        )
    }

    // ----- Calls -----

    /// The error of one more call at `at`, if as many as may be open are.
    fn call_limit(&self, at: Span) -> R<()> {
        if self.calls.len() < self.max_calls {
            return Ok(());
        }
        Err(self.fail(
            Fail::new(format!(
                "too many nested calls: the limit is {}",
                self.max_calls
            ))
            .hint("a recursion this deep usually never ends; check its base case"),
            at,
        ))
    }

    /// Calls `func` with `args`. `site` is the call's source, for the
    /// `called from` notes; `None` for `main` and constants.
    fn invoke(&mut self, func: FuncId, args: Vec<Value>, at: Span, site: Option<Span>) -> R<Value> {
        self.stack_check(at)?;
        if site.is_some() {
            self.call_limit(at)?;
        }
        let f = self.m.function(func);
        let mut fr = Frame {
            values: vec![None; f.values.len()],
            slots: vec![None; f.slots.len()],
            env: Env::default(),
            moves: self.moves(func),
            at: ValueId(u32::MAX),
            func,
            params: Vec::new(),
            held: None,
        };
        self.enter(f, &mut fr, args, at)?;
        if self.sound.is_some() {
            for p in &f.params {
                self.sound_value(f, &mut fr, p.value, &format!("parameter `{}`", p.name), at);
            }
        }
        if let Some(s) = site {
            self.calls.push(s);
        }
        self.depth += 1;
        // A function containing `grad` owns a tape unless one is already
        // recording, which it then adds to (decision 66).
        let owns = f.tape && self.tape.is_none();
        if owns {
            self.start_tape(f, &mut fr);
        }
        let mut result = self.body(func, f, &mut fr);
        if owns {
            self.tape = None;
            result = result.map(tape::detach);
        }
        self.depth -= 1;
        if site.is_some() {
            self.calls.pop();
        }
        result
    }

    /// Starts the tape of this call: every float tensor of the parameters
    /// becomes a leaf (a layer's buffers marked as such).
    #[inline(never)]
    fn start_tape(&mut self, f: &'m Function, fr: &mut Frame) {
        self.tape_gen = self.tape_gen.wrapping_add(1);
        let mut tape = Tape::new(self.tape_gen, self.tape_budget, f.name.clone(), self.depth);
        for p in &f.params {
            let slot = &mut fr.values[p.value.0 as usize];
            if let Some(v) = slot.take() {
                *slot = Some(self.leaves(v, false, &mut tape));
            }
        }
        self.tape = Some(tape);
    }

    /// `v` with each float tensor made a leaf of `tape`.
    fn leaves(&self, v: Value, buffer: bool, tape: &mut Tape) -> Value {
        match v {
            Value::Tensor(mut t) => {
                if t.is_float() {
                    tape.leaf(&mut t, buffer);
                }
                Value::Tensor(t)
            }
            Value::Layer(mut a) => {
                let roles: Vec<bool> = self
                    .m
                    .layer_of(a.def)
                    .map(|l| {
                        l.members
                            .iter()
                            .map(|m| m.role == MemberRole::Buffer)
                            .collect()
                    })
                    .unwrap_or_default();
                let agg = Rc::make_mut(&mut a);
                for (i, field) in agg.fields.iter_mut().enumerate() {
                    let v = std::mem::replace(field, Value::Unit);
                    *field = self.leaves(v, roles.get(i).copied().unwrap_or(false), tape);
                }
                Value::Layer(a)
            }
            Value::Struct(mut a) => {
                let agg = Rc::make_mut(&mut a);
                for field in agg.fields.iter_mut() {
                    let v = std::mem::replace(field, Value::Unit);
                    *field = self.leaves(v, false, tape);
                }
                Value::Struct(a)
            }
            other => other,
        }
    }

    /// Records `out`, the result of `op` on `inputs`, on the tape when one
    /// is recording and an input is on it. A result is never tracked as its
    /// input: its mark is cleared first.
    #[inline(never)]
    fn record(&mut self, op: Diff<'_>, inputs: &[&Tensor], out: &mut Value, at: Span) -> R<()> {
        let Some(tape) = self.tape.as_ref() else {
            return Ok(());
        };
        let Value::Tensor(t) = out else {
            return Ok(());
        };
        t.set_mark(None);
        let parents: Vec<Option<u32>> = inputs.iter().map(|x| tape.node_of(x)).collect();
        if parents.iter().all(Option::is_none) {
            return Ok(());
        }
        let rule = match tape::rule(op, inputs, t) {
            Ok(Some(rule)) => rule,
            Ok(None) => return Ok(()),
            Err(e) => return Err(self.fail(e, at)),
        };
        let pushed = match self.tape.as_mut() {
            Some(tape) => tape.push(rule, parents, t),
            None => Ok(()),
        };
        pushed.map_err(|e| self.fail(e, at))
    }

    fn body(&mut self, func: FuncId, f: &'m Function, fr: &mut Frame) -> R<Value> {
        match self.region(func, f, fr, &f.body)? {
            Flow::Return(v) => Ok(v),
            _ => Err(self.internal("a function's body ended without `return`", f.span)),
        }
    }

    /// Binds the parameters: each argument checked against its type, the
    /// sizes and types it carries bound for the body.
    #[inline(never)]
    fn enter(&mut self, f: &'m Function, fr: &mut Frame, args: Vec<Value>, at: Span) -> R<()> {
        if args.len() != f.params.len() {
            return Err(self.internal(
                &format!("`{}` called with {} arguments", f.name, args.len()),
                at,
            ));
        }
        // Untyped arguments of a function with type or element-type variables
        // take what the others settle.
        let args = if !f.vars.is_empty() || !f.type_params.is_empty() {
            if args.iter().any(misfits::holds_weak) {
                self.settle_args(f, args, &mut fr.env)
                    .map_err(|e| self.fail(e, at))?
            } else {
                args
            }
        } else {
            args
        };
        let mut deferred = Vec::new();
        for (k, (p, a)) in f.params.iter().zip(args).enumerate() {
            if let Some(d) = p.size_of {
                if let Some(n) = a.tensor().and_then(Tensor::as_int) {
                    fr.env.dims.insert(d, i64::try_from(n).unwrap_or(i64::MAX));
                }
            }
            let shown = type_text(&a, &|d| self.m.def_name(d).to_owned());
            match self.conform(a, &p.ty, &mut fr.env, &mut deferred) {
                Ok(v) => {
                    if self.sized[fr.func.0 as usize][k] {
                        let got = self.argument_sizes(&v, &p.ty, &mut fr.env, &mut deferred);
                        if let Some(got) = got {
                            let what = format!("argument `{}` of `{}`", p.name, f.name);
                            let fail = self.mismatch(Fail::new(""), &what, &p.ty, &got, &fr.env);
                            return Err(self.fail(fail, at));
                        }
                    }
                    fr.values[p.value.0 as usize] = Some(v);
                }
                Err(e) => {
                    let fail = self.mismatch(
                        e,
                        &format!("argument `{}` of `{}`", p.name, f.name),
                        &p.ty,
                        &shown,
                        &fr.env,
                    );
                    return Err(self.fail(fail, at));
                }
            }
        }
        if self.checks_params[fr.func.0 as usize] {
            fr.params = self.bound_params(f, fr);
        }
        self.deferred(deferred, &fr.env, &format!("the arguments of `{}`", f.name))
            .map_err(|e| self.fail(e, at))
    }

    // ----- Regions -----

    fn region(&mut self, func: FuncId, f: &'m Function, fr: &mut Frame, r: &'m Region) -> R<Flow> {
        if let Some(op) = r.ops.first() {
            self.stack_check(op.span)?;
        }
        for op in &r.ops {
            match self.op(func, f, fr, op)? {
                Flow::Next if self.sound.is_some() => self.sound_op(f, fr, op),
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    /// A nested region: an `if` or `else` branch, a loop's condition or
    /// body, or the right side of `&&`/`||`. At most `max_blocks` are open
    /// at once across the active calls (a function's body is part of its
    /// call, not a block). Counted, not measured in bytes, so a program
    /// stops at the same point in every build.
    fn block(
        &mut self,
        func: FuncId,
        f: &'m Function,
        fr: &mut Frame,
        r: &'m Region,
        at: Span,
    ) -> R<Flow> {
        self.block_limit(at)?;
        self.blocks += 1;
        let flow = self.region(func, f, fr, r);
        self.blocks -= 1;
        flow
    }

    /// The error of one more block of the op at `at`, if as many as may be open are.
    fn block_limit(&self, at: Span) -> R<()> {
        if self.blocks < self.max_blocks {
            return Ok(());
        }
        Err(self.too_many_blocks(at))
    }

    #[cold]
    #[inline(never)]
    fn too_many_blocks(&self, at: Span) -> Stop {
        self.fail(
            Fail::new(format!(
                "too deeply nested: more than {} blocks are open at once in the active calls",
                self.max_blocks
            ))
            .hint("a recursion this deep usually never ends; check its base case"),
            at,
        )
    }

    fn op(&mut self, func: FuncId, f: &'m Function, fr: &mut Frame, op: &'m Op) -> R<Flow> {
        fr.at = op.result;
        let probing = crate::probe::on();
        if probing {
            for k in crate::probe::form(f, op) {
                crate::probe::hit(k);
            }
        }
        match &op.kind {
            OpKind::If { .. } => self.if_op(func, f, fr, op),
            OpKind::Match { .. } => self.match_op(func, f, fr, op),
            OpKind::For { .. } => self.for_op(func, f, fr, op),
            OpKind::While { .. } => self.while_op(func, f, fr, op),
            OpKind::LogicThen { .. } => self.logic_op(func, f, fr, op),
            // `get_or(m, k, d)` read as `m[k]`, its value moving out
            // (decision 201).
            OpKind::Call { args, .. } if fr.moves.has(op.result, PLACE_OUT) => {
                let v = self.place_out_get_or(fr, op, args)?;
                fr.values[op.result.0 as usize] = Some(v);
                Ok(Flow::Next)
            }
            OpKind::Call { .. } | OpKind::CallMethod { .. } => self.call_op(fr, op),
            OpKind::Yield(v) => Ok(Flow::Yield(match v {
                Some(v) => Some(self.get(fr, *v, op.span)?),
                None => None,
            })),
            OpKind::Return(v) => self.return_op(f, fr, *v, op.span),
            OpKind::Condition(c) => {
                let c = self.scalar_bool(fr, *c, op.span, "a `while` condition")?;
                Ok(Flow::Cond(c))
            }
            OpKind::Unreachable => Err(self.internal("reached `unreachable`", op.span)),
            _ => {
                let ins: Vec<_> = if probing {
                    let at = |v: ValueId| crate::probe::num(fr.values[v.0 as usize].as_ref());
                    op.kind.operands().into_iter().map(at).collect()
                } else {
                    Vec::new()
                };
                let v = self.simple(f, fr, op);
                if probing {
                    crate::probe::values(op, &ins, v.as_ref().ok().and_then(|v| crate::probe::num(Some(v))));
                }
                let v = v?;
                fr.values[op.result.0 as usize] = Some(v);
                Ok(Flow::Next)
            }
        }
    }

    fn if_op(&mut self, func: FuncId, f: &'m Function, fr: &mut Frame, op: &'m Op) -> R<Flow> {
        let OpKind::If {
            cond,
            then_region,
            else_region,
        } = &op.kind
        else {
            return Ok(Flow::Next);
        };
        let c = self.scalar_bool(fr, *cond, op.span, "the condition of `if`")?;
        let r = if c { then_region } else { else_region };
        let flow = self.block(func, f, fr, r, op.span)?;
        if crate::probe::on() {
            let way = if matches!(flow, Flow::Return(_)) { " returns" } else { "" };
            crate::probe::hit(format!("w if {c}{way}"));
        }
        self.finish_region_op(fr, op, flow)
    }

    /// `match value { … }` (Stage G2): the first arm whose pattern matches
    /// runs, with the fields it binds. The scrutinee, taken when this is its
    /// last read, gives its fields up when it has one owner. Out of line:
    /// `op` runs for every op, and enum programs are the rare ones.
    #[inline(never)]
    fn match_op(&mut self, func: FuncId, f: &'m Function, fr: &mut Frame, op: &'m Op) -> R<Flow> {
        let OpKind::Match { value, arms } = &op.kind else {
            return Ok(Flow::Next);
        };
        let v = self.get(fr, *value, op.span)?;
        let mut chosen = None;
        'arms: for arm in arms {
            for p in &arm.patterns {
                if self.alt_matches(p, &v, op.span)? {
                    chosen = Some(arm);
                    break 'arms;
                }
            }
        }
        let Some(arm) = chosen else {
            return Err(self.no_arm(&v, op.span));
        };
        if crate::probe::on() {
            let p = arm.patterns.iter().find(|p| matches!(self.alt_matches(p, &v, op.span), Ok(true)));
            let p = match p {
                Some(ArmPattern::Int(_)) => "n",
                Some(ArmPattern::Range { start: Some(_), end: Some(_) }) => "a..b",
                Some(ArmPattern::Range { start: Some(_), .. }) => "a..",
                Some(ArmPattern::Range { .. }) => "..b",
                Some(ArmPattern::Bool(_)) => "bool",
                _ => "_",
            };
            let ty = crate::probe::ty(&f.values[value.0 as usize]);
            crate::probe::hit(format!("w match {ty} takes {p}"));
            if let Some(crate::probe::Num::Int(_, n)) = crate::probe::num(Some(&v)) {
                if n >= 1 << 63 {
                    crate::probe::hit(format!("w match {ty} takes {p} with a value >=2^63"));
                }
            }
        }
        let carried = match &v {
            Value::Enum(e) => e.ty.clone().filter(|t| t.flags & crate::carried::OPEN != 0),
            _ => None,
        };
        bind_arm(fr, arm, v);
        if let Some(t) = carried {
            self.match_bindings(fr, arm, &t, op.span)?;
        }
        if self.sound.is_some() {
            for (_, b) in &arm.binds {
                self.sound_value(f, fr, *b, "a binding of `match`", op.span);
            }
        }
        let flow = self.block(func, f, fr, &arm.body, op.span)?;
        self.finish_region_op(fr, op, flow)
    }

    /// True if alternative `p` matches `v`. A value of another kind than
    /// `p` expects, possible only in untyped code, is an error where typed
    /// code would get one while compiling (Stage G2b).
    fn alt_matches(&self, p: &ArmPattern, v: &Value, at: Span) -> R<bool> {
        match p {
            ArmPattern::Wild => Ok(true),
            ArmPattern::Variant { def, variant } => match v {
                Value::Enum(e) if e.def == *def => Ok(e.variant == *variant),
                _ => Err(self.wrong_kind(&format!("a `{}`", self.m.def_name(*def)), v, at)),
            },
            ArmPattern::Int(n) => Ok(self.match_int(v, &[Some(*n)], at)? == *n),
            ArmPattern::Range { start, end } => {
                let x = self.match_int(v, &[*start, *end], at)?;
                Ok(start.is_none_or(|s| x >= s) && end.is_none_or(|e| x < e))
            }
            ArmPattern::Bool(b) => match v {
                Value::Tensor(t) if t.as_bool().is_some() => Ok(t.as_bool() == Some(*b)),
                _ => Err(self.wrong_kind("a `bool`", v, at)),
            },
            ArmPattern::Str(s) => match v {
                Value::Str(x) => Ok(x.as_str() == s),
                _ => Err(self.wrong_kind("a `str`", v, at)),
            },
        }
    }

    /// The integer an integer or range pattern tests. A pattern number the
    /// value's type can't hold is an error, as it is while compiling in
    /// typed code (decision 146); a weak value has no type to hold to.
    fn match_int(&self, v: &Value, numbers: &[Option<i128>], at: Span) -> R<i128> {
        let Value::Tensor(t) = v else {
            return Err(self.wrong_kind("an integer", v, at));
        };
        let Some(x) = t.as_int() else {
            return Err(self.wrong_kind("an integer", v, at));
        };
        if !t.weak {
            if let ElemType::Num(d) = t.dtype() {
                let (lo, hi) = crate::value::int_range(d);
                if let Some(n) = numbers.iter().flatten().find(|n| !(lo..=hi).contains(*n)) {
                    let f = Fail::new(format!(
                        "the pattern `{n}` doesn't fit `{}`, which holds {lo} to {hi}",
                        d.as_str()
                    ));
                    return Err(self.fail(f, at));
                }
            }
        }
        Ok(x)
    }

    /// A value of another kind than a pattern expects.
    #[cold]
    #[inline(never)]
    fn wrong_kind(&self, wanted: &str, v: &Value, at: Span) -> Stop {
        let shown = type_text(v, &|d| self.m.def_name(d).to_owned());
        self.fail(
            Fail::new(format!("this `match` matches {wanted}, not `{shown}`")),
            at,
        )
    }

    /// No arm matched: the arms' coverage, which the checker and the
    /// verifier both require, makes this unreachable; kept as a backstop.
    #[cold]
    #[inline(never)]
    fn no_arm(&self, v: &Value, at: Span) -> Stop {
        let shown = type_text(v, &|d| self.m.def_name(d).to_owned());
        self.fail(
            Fail::new(format!("no arm of this `match` matches `{shown}`")),
            at,
        )
    }

    /// The value an op with a region gives: what its region yielded, or `()`.
    #[inline(never)]
    fn finish_region_op(&mut self, fr: &mut Frame, op: &Op, flow: Flow) -> R<Flow> {
        match flow {
            Flow::Return(v) => Ok(Flow::Return(v)),
            Flow::Yield(v) => {
                fr.values[op.result.0 as usize] = Some(v.unwrap_or(Value::Unit));
                Ok(Flow::Next)
            }
            Flow::Next | Flow::Cond(_) => {
                Err(self.internal("a region ended without `yield`", op.span))
            }
        }
    }

    fn for_op(&mut self, func: FuncId, f: &'m Function, fr: &mut Frame, op: &'m Op) -> R<Flow> {
        let OpKind::For { range, var, body } = &op.kind else {
            return Ok(Flow::Next);
        };
        // Over a list: each item as it was when the loop started, since the
        // list is a value (decision 168).
        if Self::is_list(fr, *range) {
            let Value::List(items) = self.get(fr, *range, op.span)? else {
                return Err(self.internal("a list loop without a list", op.span));
            };
            for i in 0..items.items.len() {
                let item = items.items.get(i).unwrap_or(Value::Unit);
                fr.values[var.0 as usize] = Some(self.read_list(fr, *var, &items, item, op.span)?);
                if self.sound.is_some() {
                    self.sound_value(f, fr, *var, "the variable of `for`", op.span);
                }
                match self.block(func, f, fr, body, op.span)? {
                    Flow::Return(v) => return Ok(Flow::Return(v)),
                    Flow::Yield(_) => {}
                    _ => return Err(self.internal("a loop body ended without `yield`", op.span)),
                }
            }
            fr.values[op.result.0 as usize] = Some(Value::Unit);
            return Ok(Flow::Next);
        }
        let (lo, hi, dtype) = self.loop_bounds(f, fr, *range, *var, op.span)?;
        if crate::probe::on() {
            let t = dtype.as_str();
            let (least, most) = crate::value::int_range(dtype);
            let n = (hi - lo).max(0);
            let steps = if n > 2 { "3 or more".to_owned() } else { n.to_string() };
            crate::probe::hit(format!("w for {t} steps={steps}"));
            if n > 0 && hi - 1 == most {
                crate::probe::hit(format!("w for {t} to the last number"));
            }
            if n > 0 && lo == least && least < 0 {
                crate::probe::hit(format!("w for {t} from the least"));
            }
            if lo < 1 << 63 && hi > 1 << 63 {
                crate::probe::hit(format!("w for {t} across 2^63, {n} steps"));
            } else if n > 0 && lo >= 1 << 63 {
                crate::probe::hit(format!("w for {t} above 2^63"));
            }
        }
        let mut i = lo;
        while i < hi {
            let Ok(step) = Tensor::integer(dtype, i) else {
                return Err(self.internal("a loop's variable can't hold its value", op.span));
            };
            fr.values[var.0 as usize] = Some(Value::Tensor(step));
            if self.sound.is_some() {
                self.sound_value(f, fr, *var, "the variable of `for`", op.span);
            }
            match self.block(func, f, fr, body, op.span)? {
                Flow::Return(v) => {
                    if crate::probe::on() {
                        crate::probe::hit("w for returns".to_owned());
                    }
                    return Ok(Flow::Return(v));
                }
                Flow::Yield(_) => {}
                _ => return Err(self.internal("a loop body ended without `yield`", op.span)),
            }
            i += 1;
        }
        fr.values[op.result.0 as usize] = Some(Value::Unit);
        Ok(Flow::Next)
    }

    #[inline(never)]
    fn loop_bounds(
        &mut self,
        f: &Function,
        fr: &mut Frame,
        range: ValueId,
        var: ValueId,
        at: Span,
    ) -> R<(i128, i128, Dtype)> {
        let r = self.get(fr, range, at)?;
        let Value::Range(bounds) = r else {
            return Err(self.fail(Fail::new("a `for` loop runs over a range"), at));
        };
        let lo = bounds.start.unwrap_or(0);
        let Some(hi) = bounds.end else {
            return Err(self.fail(Fail::new("a `for` loop needs a range with an end"), at));
        };
        let known = f.values.get(var.0 as usize);
        let dtype = match known.and_then(|ty| Self::dtype_of(ty, &fr.env)) {
            Some(ElemType::Num(d)) if !is_float(d) => d,
            // Its type isn't known, so it has its bounds' (decision 297).
            _ => match bounds.types {
                [Some(a), Some(b)] if a != b => {
                    return Err(self.fail(
                        Fail::new(format!(
                            "the bounds of this range have different types: `{}` and `{}`",
                            a.as_str(),
                            b.as_str()
                        )),
                        at,
                    ));
                }
                [Some(d), _] | [_, Some(d)] => d,
                _ => Dtype::I64,
            },
        };
        // Checked once, before the first step (decision 298).
        let (least, most) = crate::value::int_range(dtype);
        if lo < hi && (lo < least || hi - 1 > most) {
            let (what, bad) = if lo < least || lo > most {
                ("starts at", lo)
            } else {
                ("goes to", hi - 1)
            };
            return Err(self.fail(
                Fail::new(format!(
                    "this range {what} {bad}, which the loop's variable can't hold: it is of type `{}`, which holds {least} to {most}",
                    dtype.as_str()
                )),
                at,
            ));
        }
        Ok((lo, hi, dtype))
    }

    fn while_op(&mut self, func: FuncId, f: &'m Function, fr: &mut Frame, op: &'m Op) -> R<Flow> {
        let OpKind::While { cond, body } = &op.kind else {
            return Ok(Flow::Next);
        };
        loop {
            match self.block(func, f, fr, cond, op.span)? {
                Flow::Cond(true) => {}
                Flow::Cond(false) => break,
                Flow::Return(v) => return Ok(Flow::Return(v)),
                _ => {
                    return Err(
                        self.internal("a `while` condition ended without `condition`", op.span)
                    );
                }
            }
            match self.block(func, f, fr, body, op.span)? {
                Flow::Return(v) => return Ok(Flow::Return(v)),
                Flow::Yield(_) => {}
                _ => return Err(self.internal("a loop body ended without `yield`", op.span)),
            }
        }
        fr.values[op.result.0 as usize] = Some(Value::Unit);
        Ok(Flow::Next)
    }

    /// `a && b` or `a || b` whose left side's rank wasn't known statically.
    fn logic_op(&mut self, func: FuncId, f: &'m Function, fr: &mut Frame, op: &'m Op) -> R<Flow> {
        let OpKind::LogicThen {
            op: logic,
            lhs,
            rhs,
        } = &op.kind
        else {
            return Ok(Flow::Next);
        };
        let l = self.get(fr, *lhs, op.span)?;
        let and = *logic == Logic::And;
        if let Some(b) = l.tensor().and_then(Tensor::as_bool) {
            if b != and {
                fr.values[op.result.0 as usize] = Some(Value::Tensor(Tensor::bool(b)));
                return Ok(Flow::Next);
            }
        }
        let flow = self.block(func, f, fr, rhs, op.span)?;
        let r = match flow {
            Flow::Yield(Some(v)) => v,
            Flow::Return(v) => return Ok(Flow::Return(v)),
            _ => {
                return Err(
                    self.internal("a short-circuit's region ended without a value", op.span)
                );
            }
        };
        let v = self.logic_finish(l, r, and, op.span)?;
        fr.values[op.result.0 as usize] = Some(v);
        Ok(Flow::Next)
    }

    #[inline(never)]
    fn logic_finish(&mut self, l: Value, r: Value, and: bool, at: Span) -> R<Value> {
        let symbol = if and { "&&" } else { "||" };
        let (Value::Tensor(lt), Value::Tensor(rt)) = (&l, &r) else {
            return Err(self.fail(Fail::new(format!("`{symbol}` needs `bool` operands")), at));
        };
        if lt.shape().is_empty() {
            // The left side short-circuited; the right side must be a scalar
            // too (decision 74).
            return match rt.as_bool() {
                Some(b) => Ok(Value::Tensor(Tensor::bool(b))),
                None => Err(self.fail(
                    Fail::new(format!(
                        "the right side of `{symbol}` must be a scalar `bool` when the left side is one, but it is `{}`",
                        crate::value::tensor_type_text(rt)
                    )),
                    at,
                )),
            };
        }
        let op = if and { BinOp::And } else { BinOp::Or };
        ops::binary(op, lt, rt)
            .map(Value::Tensor)
            .map_err(|e| self.fail(e, at))
    }

    fn return_op(
        &mut self,
        f: &'m Function,
        fr: &mut Frame,
        v: Option<ValueId>,
        at: Span,
    ) -> R<Flow> {
        let value = match v {
            Some(v) => self.get(fr, v, at)?,
            None => Value::Unit,
        };
        let value = self.check_return(f, fr, value, at)?;
        if self.sound.is_some() {
            self.sound_return(f, fr, &value, at);
        }
        Ok(Flow::Return(value))
    }

    #[inline(never)]
    fn check_return(
        &mut self,
        f: &'m Function,
        fr: &mut Frame,
        value: Value,
        at: Span,
    ) -> R<Value> {
        if f.ret == Ty::Unit {
            return Ok(value);
        }
        let shown = type_text(&value, &|d| self.m.def_name(d).to_owned());
        let mut deferred = Vec::new();
        match self.conform(value, &f.ret, &mut fr.env, &mut deferred) {
            Ok(v) => {
                self.deferred(deferred, &fr.env, &format!("the result of `{}`", f.name))
                    .map_err(|e| self.fail(e, at))?;
                Ok(v)
            }
            Err(e) => {
                let fail = self.mismatch(
                    e,
                    &format!("the result of `{}`", f.name),
                    &f.ret,
                    &shown,
                    &fr.env,
                );
                Err(self.fail(fail, at))
            }
        }
    }

    /// A call of a function of the module, or of a method found by name.
    #[inline(never)]
    fn call_op(&mut self, fr: &mut Frame, op: &'m Op) -> R<Flow> {
        let (func, args) = match &op.kind {
            OpKind::Call { func, args } => {
                let mut vals = Vec::with_capacity(args.len());
                for a in args {
                    vals.push(self.get(fr, *a, op.span)?);
                }
                (*func, vals)
            }
            OpKind::CallMethod { base, name, args } => {
                let (func, vals) = self.method_call(fr, *base, name, args, op.span)?;
                // Found by name, so no `check.call` could go before it: the
                // same check here (Stage G3b2, decision 192).
                let refs: Vec<&Value> = vals.iter().collect();
                self.check_args(func, &refs)
                    .map_err(|e| self.fail(e, op.span))?;
                (func, vals)
            }
            _ => return Ok(Flow::Next),
        };
        // A function gives out an item it read as its `T`, or of a size only
        // this call's type says.
        let claims = self.claims(fr, op.result);
        let from = if claims {
            Self::open_argument(&args)
        } else {
            None
        };
        let mut v = self.invoke(func, args, op.span, Some(op.span))?;
        if claims {
            let name = &self.m.function(func).name;
            v = self.match_item(fr, op.result, v, op.span, |this| {
                this.result_of(name, from.as_ref())
            })?;
        }
        fr.values[op.result.0 as usize] = Some(v);
        Ok(Flow::Next)
    }

    /// A method of a value whose type wasn't known statically: found by
    /// name, its arguments paired by position, then by label.
    fn method_call(
        &mut self,
        fr: &mut Frame,
        base: ValueId,
        name: &str,
        args: &[(Option<String>, ValueId)],
        at: Span,
    ) -> R<(FuncId, Vec<Value>)> {
        let receiver = self.get(fr, base, at)?;
        let Value::Layer(agg) = &receiver else {
            let shown = type_text(&receiver, &|d| self.m.def_name(d).to_owned());
            return Err(self.fail(Fail::new(format!("`{shown}` has no method `{name}`")), at));
        };
        let layer = self.m.layer_of(agg.def);
        let Some(func) = layer.and_then(|l| l.method(name)) else {
            let lname = self.m.def_name(agg.def);
            return Err(self.fail(
                Fail::new(format!("layer `{lname}` has no method `{name}`")),
                at,
            ));
        };
        let callee = self.m.function(func);
        let names: Vec<&str> = callee
            .params
            .iter()
            .skip(1)
            .map(|p| p.name.as_str())
            .collect();
        let mut slots: Vec<Option<Value>> = vec![None; names.len()];
        let mut next = 0;
        for (label, v) in args {
            let v = self.get(fr, *v, at)?;
            let i = match label {
                None => {
                    next += 1;
                    next - 1
                }
                Some(l) => match names.iter().position(|n| n == l) {
                    Some(i) => i,
                    None => {
                        return Err(self.fail(
                            Fail::new(format!("`{}` has no parameter `{l}`", callee.name)),
                            at,
                        ));
                    }
                },
            };
            match slots.get_mut(i) {
                Some(slot) if slot.is_none() => *slot = Some(v),
                _ => {
                    return Err(self.fail(
                        Fail::new(format!(
                            "the arguments don't fit `{}`'s parameters",
                            callee.name
                        )),
                        at,
                    ));
                }
            }
        }
        let mut out = vec![receiver.clone()];
        for (i, s) in slots.into_iter().enumerate() {
            match s {
                Some(v) => out.push(v),
                None => {
                    return Err(self.fail(
                        Fail::new(format!("`{}` needs `{}`", callee.name, names[i])),
                        at,
                    ));
                }
            }
        }
        Ok((func, out))
    }

    // ----- Values -----

    /// The value `v`: moved out of the frame on its last use (the op
    /// running now is its last reader), shared otherwise. A part that moved
    /// out of a list or map can get here as an item, and stops the run.
    fn get(&self, fr: &mut Frame, v: ValueId, at: Span) -> R<Value> {
        let own = fr.moves.takes(fr.at, v);
        let found = match fr.values.get_mut(v.0 as usize) {
            Some(x) if own => x.take(),
            Some(x) => x.clone(),
            None => None,
        };
        match found {
            Some(Value::Moved(_)) => Err(self.fail(Fail::moved(), at)),
            Some(x) => Ok(x),
            None => Err(self.internal(&format!("value %{} is used before it has one", v.0), at)),
        }
    }

    fn take(&self, fr: &mut Frame, v: ValueId, at: Span) -> R<Value> {
        match fr.values.get_mut(v.0 as usize).and_then(Option::take) {
            Some(Value::Moved(_)) => Err(self.fail(Fail::moved(), at)),
            Some(x) => Ok(x),
            None => Err(self.internal(&format!("value %{} is used before it has one", v.0), at)),
        }
    }

    fn tensor(&self, fr: &mut Frame, v: ValueId, at: Span, what: &str) -> R<Tensor> {
        match self.get(fr, v, at)? {
            Value::Tensor(t) => Ok(t),
            other => {
                let shown = type_text(&other, &|d| self.m.def_name(d).to_owned());
                Err(self.fail(
                    Fail::new(format!("{what} must be a tensor, not `{shown}`")),
                    at,
                ))
            }
        }
    }

    fn scalar_bool(&self, fr: &mut Frame, v: ValueId, at: Span, what: &str) -> R<bool> {
        let t = self.tensor(fr, v, at, what)?;
        t.as_bool().ok_or_else(|| {
            self.fail(
                Fail::new(format!(
                    "{what} must be a scalar `bool`, not `{}`",
                    crate::value::tensor_type_text(&t)
                )),
                at,
            )
        })
    }

    fn moves(&mut self, func: FuncId) -> Rc<Moves> {
        let i = func.0 as usize;
        if let Some(Some(m)) = self.moves.get(i) {
            return m.clone();
        }
        let m = Rc::new(if self.moving {
            moves::analyze(self.m.function(func), self.m)
        } else {
            Moves::none()
        });
        if let Some(slot) = self.moves.get_mut(i) {
            *slot = Some(m.clone());
        }
        m
    }

    /// The element type a type names, in this call: `None` when it isn't
    /// known (a weak result).
    fn dtype_of(ty: &Ty, env: &Env) -> Option<ElemType> {
        match ty {
            Ty::Tensor(t) => match t.dtype {
                Dt::Known(e) => Some(e),
                Dt::Param(d) => env.dtypes.get(&d).copied(),
                _ => None,
            },
            _ => None,
        }
    }

    /// A number computed here (a size, a length) as the op's type: converted
    /// when it is known, weak when not.
    fn number(&self, n: i128, ty: &Ty, env: &Env, at: Span) -> R<Value> {
        let t = Tensor::i64(i64::try_from(n).unwrap_or(i64::MAX));
        match Self::dtype_of(ty, env) {
            Some(e) => adopt(&t.with_weak(true), e)
                .map(Value::Tensor)
                .map_err(|f| self.fail(f, at)),
            None => weak_as(t.with_weak(true), ty)
                .map(Value::Tensor)
                .map_err(|f| self.fail(f, at)),
        }
    }

    // ----- The ops without regions -----

    #[inline(never)]
    #[allow(clippy::too_many_lines)]
    fn simple(&mut self, f: &'m Function, fr: &mut Frame, op: &'m Op) -> R<Value> {
        let at = op.span;
        let fail = |s: &Self, e: Fail| s.fail(e, at);
        match &op.kind {
            OpKind::Const(c) => self.constant(c, &op.ty, &fr.env, at),
            OpKind::GlobalGet(g) => {
                let gl = &self.m.globals[g.0 as usize];
                let v = self.globals[g.0 as usize].clone().ok_or_else(|| {
                    self.internal(
                        &format!("constant `{}` used before it is computed", gl.name),
                        at,
                    )
                })?;
                if !gl.untyped {
                    return Ok(v);
                }
                let Value::Tensor(mut t) = v else {
                    return Ok(v);
                };
                t.weak = t.dtype() != ElemType::Bool;
                match Self::dtype_of(&op.ty, &fr.env) {
                    // An untyped constant takes each use's type, as a weak
                    // value does.
                    Some(e) => adopt(&t, e).map(Value::Tensor).map_err(|e| fail(self, e)),
                    // A `bool` is never weak.
                    None => weak_as(t, &op.ty)
                        .map(Value::Tensor)
                        .map_err(|e| fail(self, e)),
                }
            }
            OpKind::Dim { value, axis } => {
                let t = self.tensor(fr, *value, at, "a size's source")?;
                let r = i64::try_from(t.rank()).unwrap_or(0);
                let a = if *axis < 0 { axis + r } else { *axis };
                let size = usize::try_from(a)
                    .ok()
                    .and_then(|a| t.shape().get(a).copied())
                    .ok_or_else(|| self.internal("a size's axis is out of range", at))?;
                self.number(size as i128, &op.ty, &fr.env, at)
            }
            OpKind::DimUnbound { name, layer } => {
                let whose = if layer.is_empty() {
                    String::new()
                } else {
                    format!(" of `{layer}`")
                };
                Err(fail(
                    self,
                    Fail::new(format!(
                        "the size `{name}`{whose} isn't known here: nothing passed in has it as a dimension of its own"
                    )),
                ))
            }
            OpKind::Unary(u, x) => {
                let t = self.tensor(fr, *x, at, "an operand")?;
                let mut v = ops::unary(*u, &t)
                    .map(Value::Tensor)
                    .map_err(|e| fail(self, e))?;
                self.record(Diff::Unary(*u), &[&t], &mut v, at)?;
                Ok(v)
            }
            OpKind::Binary(b, x, y) => {
                if Self::is_record(fr, *x) || Self::is_record(fr, *y) {
                    return self.record_binary(fr, op, *b, *x, *y);
                }
                if Self::is_text(fr, *x) || Self::is_text(fr, *y) {
                    return self.text_binary(fr, op, *b, *x, *y);
                }
                let what = format!("an operand of `{}`", b.symbol());
                let (l, r) = (
                    self.tensor(fr, *x, at, &what)?,
                    self.tensor(fr, *y, at, &what)?,
                );
                let mut v = ops::binary(*b, &l, &r)
                    .map(Value::Tensor)
                    .map_err(|e| fail(self, e))?;
                self.record(Diff::Binary(*b), &[&l, &r], &mut v, at)?;
                Ok(v)
            }
            OpKind::Adapt(x) => {
                // An adaptive local's weak value takes this use's type, as
                // an untyped constant's does at `global.get` (decision 128).
                let mut t = self.tensor(fr, *x, at, "an adaptive local")?;
                t.weak = t.dtype() != ElemType::Bool;
                let weak = t;
                match Self::dtype_of(&op.ty, &fr.env) {
                    Some(e) => adopt(&weak, e)
                        .map(Value::Tensor)
                        .map_err(|e| fail(self, e)),
                    None => weak_as(weak, &op.ty)
                        .map(Value::Tensor)
                        .map_err(|e| fail(self, e)),
                }
            }
            OpKind::Convert(x) if matches!(op.ty, Ty::Str) => {
                // `str(x)`: `print`'s text of one value (decision 108). Of a
                // type variable's value it lowers to `format` (decision 175).
                let v = self.get(fr, *x, at)?;
                format::str_of(&v, self.m)
                    .map(|s| Value::Str(Rc::new(s)))
                    .map_err(|e| fail(self, e))
            }
            OpKind::Convert(x) => {
                let t = self.tensor(fr, *x, at, "a conversion's operand")?;
                match Self::dtype_of(&op.ty, &fr.env) {
                    Some(e) => {
                        let mut v = convert(&t, e)
                            .map(Value::Tensor)
                            .map_err(|e| fail(self, e))?;
                        self.record(Diff::Convert, &[&t], &mut v, at)?;
                        Ok(v)
                    }
                    None => Ok(Value::Tensor(t)),
                }
            }
            OpKind::Array(items) => {
                // Items of unknown type, in untyped code: a `[…]` holding
                // anything but tensors is a list (decision 160, decided
                // when the program runs).
                let listed = items
                    .iter()
                    .any(|v| !matches!(fr.values.get(v.0 as usize), Some(Some(Value::Tensor(_)))));
                if listed {
                    let mut vals = Vec::with_capacity(items.len());
                    for v in items {
                        vals.push(self.get(fr, *v, at)?);
                    }
                    return self
                        .new_list(&Site::Dynamic, vals)
                        .map_err(|e| self.fail(e, at));
                }
                let mut ts = Vec::with_capacity(items.len());
                for v in items {
                    ts.push(self.tensor(fr, *v, at, "an array item")?);
                }
                let mut v = stack(&ts, Self::dtype_of(&op.ty, &fr.env))
                    .map(Value::Tensor)
                    .map_err(|e| fail(self, e))?;
                let inputs: Vec<&Tensor> = ts.iter().collect();
                self.record(Diff::Stack, &inputs, &mut v, at)?;
                Ok(v)
            }
            OpKind::Range { start, end } => {
                let mut r = RangeVal::default();
                for (k, v) in [start, end].into_iter().enumerate() {
                    let Some(v) = v else { continue };
                    let t = self.tensor(fr, *v, at, "a range's bound")?;
                    let n = t.as_int().ok_or_else(|| {
                        self.fail(Fail::new("a range's bounds must be integers"), at)
                    })?;
                    *(if k == 0 { &mut r.start } else { &mut r.end }) = Some(n);
                    r.types[k] = match t.dtype() {
                        ElemType::Num(d) if !t.weak => Some(d),
                        _ => None,
                    };
                }
                Ok(Value::Range(Rc::new(r)))
            }
            OpKind::Index { base, indices }
                if fr.moves.has(op.result, PLACE_OUT) && indices.len() == 1 =>
            {
                self.place_out_index(fr, op, *base, indices[0])
            }
            OpKind::Index { base, indices } => {
                if Self::is_text(fr, *base) {
                    return self.text_index(fr, *base, indices, at);
                }
                if Self::is_list(fr, *base) {
                    return self.list_index(fr, op.result, *base, indices, at);
                }
                if Self::is_map(fr, *base) {
                    return self.map_index(fr, op.result, *base, indices, at);
                }
                let t = self.tensor(fr, *base, at, "an indexed value")?;
                let mut items = Vec::with_capacity(indices.len());
                for i in indices {
                    items.push(self.get(fr, *i, at)?);
                }
                let mut v = index::index(&t, &items)
                    .map(Value::Tensor)
                    .map_err(|e| fail(self, e))?;
                self.record(Diff::Index(&items), &[&t], &mut v, at)?;
                Ok(v)
            }
            OpKind::IndexSet {
                base,
                indices,
                value,
            } => {
                let b = self.get(fr, *base, at)?;
                if let Value::List(l) = b {
                    return self.list_index_set(fr, l, indices, *value, at);
                }
                if let Value::Map(m) = b {
                    return self.map_index_set(fr, op, m, indices, *value, at);
                }
                let Value::Tensor(b) = b else {
                    return Err(fail(self, Fail::new("only a tensor can be indexed")));
                };
                let b = index::writable(b);
                let mut items = Vec::with_capacity(indices.len());
                for i in indices {
                    items.push(self.get(fr, *i, at)?);
                }
                let given = self.tensor(fr, *value, at, "an assigned value")?;
                let v = store_as(&given, b.dtype()).map_err(|e| fail(self, e))?;
                // The base's shape and mark, without holding its storage:
                // holding it would force a copy (C10).
                let base = self.tape.is_some().then(|| b.metadata());
                let mut copied = false;
                let out =
                    index::index_set(b, &items, &v, &mut copied).map_err(|e| fail(self, e))?;
                if copied {
                    self.stats.copies += 1;
                }
                let mut out = Value::Tensor(out);
                if let Some(base) = base {
                    self.record(Diff::IndexSet(&items), &[&base, &given], &mut out, at)?;
                }
                Ok(out)
            }
            OpKind::Field { base, name, index } if fr.moves.has(op.result, PLACE_OUT) => {
                self.place_out(fr, op, *base, name)
            }
            OpKind::Field { base, name, index } if fr.moves.has(op.result, FIELD_OUT) => {
                self.field_out(fr, *base, name, *index, at)
            }
            OpKind::Field { base, name, index } => {
                let b = self.get(fr, *base, at)?;
                // `x.T` is a transpose: an op, recorded like one.
                let transposed = match &b {
                    Value::Tensor(t) if name == "T" && self.tape.is_some() => Some(t.clone()),
                    _ => None,
                };
                let mut v = self.field(b, name, *index, at)?;
                if let Some(x) = transposed {
                    let args = [Value::Tensor(x)];
                    if let Value::Tensor(x) = &args[0] {
                        self.record(
                            Diff::Builtin(Builtin::Transpose, &args, &[]),
                            &[x],
                            &mut v,
                            at,
                        )?;
                    }
                }
                Ok(v)
            }
            OpKind::FieldSet {
                base,
                name,
                index,
                value,
            } => {
                let b = self.get(fr, *base, at)?;
                let v = self.get(fr, *value, at)?;
                let v = self.field_set(b, name, *index, v, &op.ty, at)?;
                self.settled(fr.func, op, v)
            }
            OpKind::EnumNew {
                def,
                variant,
                fields,
            } => self.enum_new_op(fr, *def, *variant, fields, op),
            OpKind::StructNew { def, fields }
            | OpKind::LayerNew {
                def,
                members: fields,
            } => {
                let mut vals = Vec::with_capacity(fields.len());
                for v in fields {
                    vals.push(self.get(fr, *v, at)?);
                }
                let layer = matches!(op.kind, OpKind::LayerNew { .. });
                let v = self.construct(*def, vals, layer, at)?;
                self.settled(fr.func, op, v)
            }
            OpKind::Builtin {
                func:
                    b @ (Builtin::ReadText
                    | Builtin::ReadBytes
                    | Builtin::WriteText
                    | Builtin::WriteBytes),
                args,
                ..
            } => self.file_op(fr, op, *b, args),
            OpKind::Builtin {
                func: Builtin::Format,
                args,
                ..
            } => {
                // One interpolated value with its spec (decision 112).
                let v = match args.first() {
                    Some(a) => self.get(fr, *a, at)?,
                    None => Value::Unit,
                };
                let spec = match args.get(1).map(|a| self.get(fr, *a, at)).transpose()? {
                    Some(Value::Str(s)) => s,
                    _ => Rc::new(String::new()),
                };
                format::interpolate(&v, &spec, self.m)
                    .map(|s| Value::Str(Rc::new(s)))
                    .map_err(|e| fail(self, e))
            }
            OpKind::Builtin {
                func:
                    b @ (Builtin::Push
                    | Builtin::Pop
                    | Builtin::Insert
                    | Builtin::Remove
                    | Builtin::Last
                    | Builtin::Concat
                    | Builtin::Chars
                    | Builtin::Get
                    | Builtin::Has
                    | Builtin::Keys
                    | Builtin::Values),
                args,
                ..
            } => {
                // Taken, not borrowed: a list or map held once changes in
                // place.
                let mut vals = Vec::with_capacity(args.len());
                for v in args {
                    vals.push(self.get(fr, *v, at)?);
                }
                self.check_container(*b, vals.first(), at)?;
                if matches!(vals.first(), Some(Value::Map(_))) {
                    return self.map_builtin(*b, (fr.func, op.result), vals, at);
                }
                if let (Builtin::Last, Some(Value::List(l))) = (*b, vals.first()) {
                    let Some(v) = l.items.get(l.items.len().wrapping_sub(1)) else {
                        return Err(fail(self, Fail::new("`last` of an empty list")));
                    };
                    return self.read_list(fr, op.result, l, v, at);
                }
                self.list_builtin(*b, vals, fr.func, op)
                    .map_err(|e| fail(self, e))
            }
            OpKind::ListNew(items) => {
                let mut vals = Vec::with_capacity(items.len());
                for v in items {
                    vals.push(self.get(fr, *v, at)?);
                }
                self.new_list(self.site(fr.func, op), vals)
                    .map_err(|e| self.fail(e, at))
            }
            OpKind::MapNew(items) => {
                let mut vals = Vec::with_capacity(items.len());
                for v in items {
                    vals.push(self.get(fr, *v, at)?);
                }
                self.map_new(fr.func, op, vals)
                    .map_err(|e| self.fail(e, at))
            }
            OpKind::CheckCall { func, args } => self.check_call_op(fr, op, *func, args),
            OpKind::Builtin {
                func: Builtin::PrintText,
                args,
                ..
            } => {
                let x = match args.first() {
                    Some(v) => self.get(fr, *v, at)?,
                    None => Value::Unit,
                };
                self.print_text(&x, at)
            }
            OpKind::Builtin {
                func: b,
                args,
                options,
            } => {
                let mut vals = Vec::with_capacity(args.len());
                for v in args {
                    vals.push(self.get(fr, *v, at)?);
                }
                let mut opts = Vec::with_capacity(options.len());
                for (o, v) in options {
                    opts.push((*o, self.get(fr, *v, at)?));
                }
                let call = builtins::Call {
                    func: *b,
                    args: &vals,
                    options: &opts,
                    dtype: Self::dtype_of(&op.ty, &fr.env),
                };
                let mut v = builtins::call(&call, &mut self.rng).map_err(|e| fail(self, e))?;
                if self.tape.is_some() {
                    let inputs: Vec<&Tensor> = vals.iter().filter_map(Value::tensor).collect();
                    self.record(Diff::Builtin(*b, &vals, &opts), &inputs, &mut v, at)?;
                }
                if *b == Builtin::Len {
                    if let Some(n) = v.tensor().and_then(Tensor::as_int) {
                        return self.number(n, &op.ty, &fr.env, at);
                    }
                }
                Ok(v)
            }
            OpKind::Print(items) => {
                let mut vals = Vec::with_capacity(items.len());
                for (_, v) in items {
                    vals.push(self.get(fr, *v, at)?);
                }
                let pairs: Vec<(Option<&str>, &Value)> = items
                    .iter()
                    .zip(&vals)
                    .map(|((l, _), v)| (l.as_deref(), v))
                    .collect();
                let line = format::print_line(&pairs, self.m).map_err(|e| self.fail(e, at))?;
                writeln!(self.out, "{line}").map_err(output_error)?;
                Ok(Value::Unit)
            }
            OpKind::Grad { loss, wrt } => self.grad_op(f, fr, *loss, *wrt, at),
            OpKind::Check {
                value,
                reason: reason @ (CheckReason::DroppedTail | CheckReason::DroppedReturn),
            } => {
                let v = self.get(fr, *value, at)?;
                self.dropped(f, v, *reason, at)
            }
            OpKind::Check { value, reason } => {
                let v = self.get(fr, *value, at)?;
                self.check_op(fr, op, v, *reason, at)
            }
            OpKind::LocalGet(s) => {
                let last = fr.moves.has(op.result, LAST_READ);
                let slot = fr.slots.get_mut(s.0 as usize);
                let v = if last {
                    slot.and_then(Option::take)
                } else {
                    slot.and_then(|x| x.clone())
                };
                v.ok_or_else(|| {
                    self.internal(&format!("slot {} read before it is written", s.0), at)
                })
            }
            OpKind::LocalSet(s, v) => {
                let val = self.get(fr, *v, at)?;
                if let Some(slot) = fr.slots.get_mut(s.0 as usize) {
                    *slot = Some(val);
                }
                Ok(Value::Unit)
            }
            _ => {
                let _ = f;
                Err(self.internal("an op with a region reached the simple path", at))
            }
        }
    }

    /// A value a function without `->` drops, which must be `()` (decision
    /// 126): anything else is an error worded as the compile error for the
    /// same code with types, with the hint to write `-> _`.
    #[inline(never)]
    fn dropped(&self, f: &Function, v: Value, reason: CheckReason, at: Span) -> R<Value> {
        if matches!(v, Value::Unit) {
            return Ok(Value::Unit);
        }
        let shown = type_text(&v, &|d| self.m.def_name(d).to_owned());
        // A method is `Layer.method` in the IR; the source calls it `method`.
        let name = f.name.rsplit('.').next().unwrap_or(&f.name);
        let fail = if reason == CheckReason::DroppedTail {
            Fail::new(format!(
                "`{name}` has no `->`, but its body ends with a value of type `{shown}`"
            ))
            .hint("add `-> _` to the signature to return it, or end the body with `;`")
        } else {
            Fail::new(format!(
                "`{name}` has no `->`, so `return` takes no value, but this is a value of type `{shown}`"
            ))
            .hint("add `-> _` to the signature to return it")
        };
        Err(self.fail(fail, at))
    }

    // ----- Text (decisions 105, 106, 113, 114) -----

    /// True if `v` holds a `str` now.
    fn is_text(fr: &Frame, v: ValueId) -> bool {
        matches!(fr.values.get(v.0 as usize), Some(Some(Value::Str(_))))
    }

    /// True if `v` holds a list now.
    fn is_list(fr: &Frame, v: ValueId) -> bool {
        matches!(fr.values.get(v.0 as usize), Some(Some(Value::List(_))))
    }

    /// An error unless `first` is what `b`, a function of a list, a map or a
    /// `str`, takes first. Untyped code can give it anything.
    #[inline]
    fn check_container(&self, b: Builtin, first: Option<&Value>, at: Span) -> R<()> {
        let (fits, takes) = match b {
            Builtin::Get | Builtin::Has | Builtin::Keys | Builtin::Values => {
                (matches!(first, Some(Value::Map(_))), "a map")
            }
            Builtin::Remove => (
                matches!(first, Some(Value::List(_) | Value::Map(_))),
                "a list or a map",
            ),
            Builtin::Chars => (matches!(first, Some(Value::Str(_))), "a `str`"),
            _ => (matches!(first, Some(Value::List(_))), "a list"),
        };
        if fits {
            return Ok(());
        }
        let got = first.unwrap_or(&Value::Unit);
        let got = type_text(got, &|d| self.m.def_name(d).to_owned());
        let name = b.name();
        Err(self.fail(
            Fail::new(format!("`{name}` takes {takes}, not `{got}`")),
            at,
        ))
    }

    /// The list functions (decisions 162, 165, 168, 184). A list held once
    /// changes in place; a shared one is copied first, and
    /// `Stats::copies` counts it.
    #[inline(never)]
    fn list_builtin(
        &mut self,
        b: Builtin,
        args: Vec<Value>,
        func: FuncId,
        op: &Op,
    ) -> Result<Value, Fail> {
        let name = b.name();
        let mut args = args.into_iter();
        if b == Builtin::Chars {
            let Some(Value::Str(s)) = args.next() else {
                return Err(Fail::new("`chars` takes a `str`"));
            };
            let items = s
                .chars()
                .map(|c| Value::Str(Rc::new(c.to_string())))
                .collect();
            return Ok(Value::List(Rc::new(ListVal::new(items, self.types.text()))));
        }
        let Some(Value::List(mut list)) = args.next() else {
            return Err(Fail::new(format!("`{name}` takes a list first")));
        };
        let len = list.items.len();
        let index = |v: Option<Value>, top: usize| -> Result<usize, Fail> {
            let i = v
                .as_ref()
                .and_then(Value::tensor)
                .and_then(Tensor::as_int)
                .ok_or_else(|| Fail::new(format!("`{name}` takes an integer index")))?;
            usize::try_from(i).ok().filter(|&i| i < top).ok_or_else(|| {
                Fail::new(format!(
                    "index {i} is out of range for a list of length {len}"
                ))
            })
        };
        if Rc::strong_count(&list) > 1 {
            self.stats.copies += 1;
        }
        match b {
            Builtin::Push => {
                let x = args.next().unwrap_or(Value::Unit);
                // What the list carries after the change, decided before
                // it is written: a clash leaves it as it was (decision 193).
                let (x, elem) = if self.site(func, op).can_push(&list, &x) {
                    (x, None)
                } else {
                    self.list_add(&list, x, len, name)?
                };
                let l = Rc::make_mut(&mut list);
                l.changed();
                if let Some(e) = elem {
                    self.retype(l, e)?;
                }
                l.push(x);
            }
            Builtin::Pop => {
                if len == 0 {
                    return Err(Fail::new("`pop` of an empty list"));
                }
                let l = Rc::make_mut(&mut list);
                l.changed();
                l.pop();
            }
            Builtin::Insert => {
                // Up to the end: `insert(xs, len(xs), x)` appends.
                let i = index(args.next(), len + 1)?;
                let x = args.next().unwrap_or(Value::Unit);
                let (x, elem) = self.list_add(&list, x, i, name)?;
                let l = Rc::make_mut(&mut list);
                l.changed();
                if let Some(e) = elem {
                    self.retype(l, e)?;
                }
                l.insert(i, x);
            }
            Builtin::Remove => {
                let i = index(args.next(), len)?;
                let l = Rc::make_mut(&mut list);
                l.changed();
                l.remove(i);
            }
            Builtin::Concat => {
                let Some(Value::List(other)) = args.next() else {
                    return Err(Fail::new("`concat` takes two lists"));
                };
                let elem = self.list_join(&list, &other)?;
                let other_weak = other.elem.flags & crate::carried::WEAK != 0;
                let mut more = crate::value::list::take_items(other);
                let l = Rc::make_mut(&mut list);
                l.changed();
                let start = l.items.len();
                self.retype(l, Rc::clone(&elem))?;
                // The other side's weak numbers take the joined type too.
                if other_weak && elem.flags & crate::carried::HAS_DT != 0 {
                    for (i, it) in more.values_mut().iter_mut().enumerate() {
                        if misfits::holds_weak(it) {
                            let v = std::mem::replace(it, Value::Unit);
                            *it = self.convert(v, &elem, checks::Spot::Item(start + i))?;
                        }
                    }
                }
                l.append(more);
            }
            _ => {
                return Err(Fail::new(format!(
                    "internal error: `{name}` isn't a list function"
                )));
            }
        }
        Ok(Value::List(list))
    }

    /// `xs[i]`, an item, or `xs[a..b]`, a new list (decision 184); an index
    /// or a bound out of range is an error.
    #[inline(never)]
    fn list_index(
        &mut self,
        fr: &mut Frame,
        id: ValueId,
        base: ValueId,
        indices: &[ValueId],
        at: Span,
    ) -> R<Value> {
        let Value::List(list) = self.get(fr, base, at)? else {
            return Err(self.internal("a list index without a list", at));
        };
        let [i] = indices else {
            return Err(self.fail(Fail::new("a list takes one index or one range"), at));
        };
        let n = list.items.len();
        let bound = |v: Option<i128>, default: usize| -> Option<usize> {
            match v {
                None => Some(default),
                Some(x) => usize::try_from(x).ok().filter(|&x| x <= n),
            }
        };
        match self.get(fr, *i, at)? {
            Value::Range(bounds) => {
                let (lo, hi) = (bounds.start, bounds.end);
                let (Some(a), Some(b)) = (bound(lo, 0), bound(hi, n)) else {
                    return Err(self.fail(
                        Fail::new(format!(
                            "the slice {}..{} is out of range for a list of length {n}",
                            lo.map(|x| x.to_string()).unwrap_or_default(),
                            hi.map(|x| x.to_string()).unwrap_or_default()
                        )),
                        at,
                    ));
                };
                if a > b {
                    return Err(self.fail(
                        Fail::new(format!("the slice {a}..{b} ends before it starts")),
                        at,
                    ));
                }
                // A list as a whole, so it may keep an open size.
                Ok(Value::List(Rc::new(ListVal::with_items(
                    list.items.slice(a..b),
                    Rc::clone(&list.elem),
                ))))
            }
            v => {
                let k = v.tensor().and_then(Tensor::as_int);
                match k.and_then(|k| usize::try_from(k).ok()).filter(|&k| k < n) {
                    Some(k) => {
                        let v = list.items.get(k).unwrap_or(Value::Unit);
                        self.read_list(fr, id, &list, v, at)
                    }
                    None => Err(self.fail(self.bad_list_index(&v, k, n), at)),
                }
            }
        }
    }

    /// A list index that isn't an item: not an integer (untyped code can
    /// pass any value), or out of range.
    fn bad_list_index(&self, index: &Value, k: Option<i128>, n: usize) -> Fail {
        match k {
            None => Fail::new(format!(
                "an index must be an integer, not `{}`",
                type_text(index, &|d| self.m.def_name(d).to_owned())
            )),
            Some(k) => Fail::new(format!(
                "index {k} is out of range for a list of length {n}"
            )),
        }
    }

    /// `xs[i] = v`: the list with item `i` replaced, in place when held
    /// once (decision 162).
    #[inline(never)]
    fn list_index_set(
        &mut self,
        fr: &mut Frame,
        mut list: Rc<ListVal>,
        indices: &[ValueId],
        value: ValueId,
        at: Span,
    ) -> R<Value> {
        let [i] = indices else {
            return Err(self.fail(Fail::new("a list takes one index"), at));
        };
        let n = list.items.len();
        let index = self.get(fr, *i, at)?;
        let k = index.tensor().and_then(Tensor::as_int);
        let Some(k) = k.and_then(|k| usize::try_from(k).ok()).filter(|&k| k < n) else {
            return Err(self.fail(self.bad_list_index(&index, k, n), at));
        };
        let v = self.get(fr, value, at)?;
        let (v, elem) = self
            .list_add(&list, v, k, "xs[i] = …")
            .map_err(|e| self.fail(e, at))?;
        if Rc::strong_count(&list) > 1 {
            self.stats.copies += 1;
        }
        let l = Rc::make_mut(&mut list);
        l.changed();
        if let Some(e) = elem {
            self.retype(l, e).map_err(|e| self.fail(e, at))?;
        }
        l.set(k, v);
        // It may have moved out before, as in `xs[0] = u8(xs[0])`, and a list that
        // gains its type with an item out can't pack until the item is back.
        l.items.pack(&l.elem);
        Ok(Value::List(list))
    }

    /// `a + b`, `a == b`, `a < b`, … with a `str` on a side. `+` appends to
    /// the left side: in place when it has one owner, which `analyze`
    /// arranges for chains and for `s = s + …` (decision 106); otherwise
    /// the left side is copied first, and `Stats::copies` counts it.
    /// Comparisons are by bytes: code-point order (decision 114).
    #[inline(never)]
    fn text_binary(
        &mut self,
        fr: &mut Frame,
        op: &Op,
        b: BinOp,
        x: ValueId,
        y: ValueId,
    ) -> R<Value> {
        let at = op.span;
        let l = self.get(fr, x, at)?;
        let r = self.get(fr, y, at)?;
        let (mut l, r) = match (l, r) {
            (Value::Str(l), Value::Str(r)) => (l, r),
            // Only gradual code gets here: the checker never lets a `str`
            // meet a number. The types come from the values in hand (the
            // left one may have been taken out of its frame slot).
            (l, r) => {
                let name = |v: &Value| type_text(v, &|d| self.m.def_name(d).to_owned());
                return Err(self.fail(
                    Fail::new(format!(
                        "`{}` needs two `str` values, not `{}` and `{}`",
                        b.symbol(),
                        name(&l),
                        name(&r)
                    )),
                    at,
                ));
            }
        };
        let truth = match b {
            BinOp::Add => {
                if Rc::strong_count(&l) > 1 {
                    self.stats.copies += 1;
                }
                Rc::make_mut(&mut l).push_str(&r);
                return Ok(Value::Str(l));
            }
            BinOp::Eq => l == r,
            BinOp::Ne => l != r,
            BinOp::Lt => l.as_bytes() < r.as_bytes(),
            BinOp::Gt => l.as_bytes() > r.as_bytes(),
            BinOp::Le => l.as_bytes() <= r.as_bytes(),
            BinOp::Ge => l.as_bytes() >= r.as_bytes(),
            other => {
                return Err(self.fail(
                    Fail::new(format!("`{}` doesn't apply to `str`", other.symbol())),
                    at,
                ));
            }
        };
        Ok(Value::Tensor(Tensor::bool(truth)))
    }

    /// `s[i]`, the byte at offset `i` as a `u8`, or `s[a..b]`, the `str`
    /// between two character boundaries (decisions 105 and 113). The rules
    /// and messages are the checker's (`efe_check::text`).
    #[inline(never)]
    fn text_index(
        &mut self,
        fr: &mut Frame,
        base: ValueId,
        indices: &[ValueId],
        at: Span,
    ) -> R<Value> {
        let Value::Str(s) = self.get(fr, base, at)? else {
            return Err(self.internal("a `str` index without a `str`", at));
        };
        let [i] = indices else {
            return Err(self.fail(
                Fail::new(format!(
                    "a `str` takes one index or one range, not {}",
                    indices.len()
                )),
                at,
            ));
        };
        match self.get(fr, *i, at)? {
            Value::Range(bounds) => {
                let lo = bounds.start.unwrap_or(0);
                let hi = bounds.end.unwrap_or(s.len() as i128);
                if let Some((message, hint)) = efe_check::text::slice_error(&s, Some(lo), Some(hi))
                {
                    let mut f = Fail::new(message);
                    if let Some(h) = hint {
                        f = f.hint(h);
                    }
                    return Err(self.fail(f, at));
                }
                // Both offsets are boundaries within the text.
                let part = usize::try_from(lo)
                    .ok()
                    .zip(usize::try_from(hi).ok())
                    .and_then(|(lo, hi)| s.get(lo..hi))
                    .unwrap_or("");
                Ok(Value::Str(Rc::new(part.to_owned())))
            }
            Value::Tensor(t) => {
                let Some(n) = t.as_int() else {
                    return Err(self.fail(Fail::new("an index must be an integer"), at));
                };
                if let Some(message) = efe_check::text::byte_error(&s, n) {
                    return Err(self.fail(Fail::new(message), at));
                }
                let byte = usize::try_from(n)
                    .ok()
                    .and_then(|n| s.as_bytes().get(n).copied())
                    .unwrap_or(0);
                Ok(Value::Tensor(Tensor::scalar(Data::U8(vec![byte]))))
            }
            other => {
                let shown = type_text(&other, &|d| self.m.def_name(d).to_owned());
                Err(self.fail(
                    Fail::new(format!("an index must be an integer, not `{shown}`")),
                    at,
                ))
            }
        }
    }

    /// A literal of the op's type: weak when the type isn't known (C4).
    fn constant(&self, c: &Const, ty: &Ty, env: &Env, at: Span) -> R<Value> {
        let dtype = Self::dtype_of(ty, env);
        let t = match c {
            Const::Bool(b) => Tensor::bool(*b),
            Const::Str(s) => return Ok(Value::Str(Rc::new(s.clone()))),
            Const::Unit => return Ok(Value::Unit),
            Const::Int(n) => match dtype {
                Some(ElemType::Num(d)) if is_float(d) => {
                    float_literal(&n.to_string(), d).map_err(|e| self.fail(e, at))?
                }
                Some(ElemType::Num(d)) => Tensor::integer(d, *n).map_err(|bad| {
                    let (lo, hi) = crate::value::int_range(d);
                    self.fail(
                        Fail::new(format!(
                            "the literal {bad} doesn't fit `{}`, which holds {lo} to {hi}",
                            d.as_str()
                        )),
                        at,
                    )
                })?,
                // `sqrt(1 / 4)`: a whole number of a weak float type is a
                // float (decision 267).
                None if is_weak_float(ty) => crate::parse::decimal(&n.to_string(), Dtype::F64)
                    .ok_or_else(|| {
                        self.fail(
                            Fail::new(format!("the literal {n} is too large for any float type")),
                            at,
                        )
                    })?
                    .with_weak(true),
                Some(ElemType::Bool) | None => {
                    // A weak integer is an `i64`, or a `u64` above that.
                    let value = if let Ok(v) = i64::try_from(*n) {
                        Tensor::i64(v)
                    } else if let Ok(v) = u64::try_from(*n) {
                        Tensor::U64(v, Default::default())
                    } else {
                        return Err(self.fail(
                            Fail::new(format!("the literal {n} is too large for any integer type")),
                            at,
                        ));
                    };
                    value.with_weak(dtype.is_none())
                }
            },
            Const::Float(text) => match dtype {
                Some(ElemType::Num(d)) if is_float(d) => {
                    float_literal(text, d).map_err(|e| self.fail(e, at))?
                }
                _ => {
                    // Past `f64`, no float type holds it (as an integer
                    // literal past `u64` fits no integer type).
                    crate::parse::decimal(text, Dtype::F64)
                        .ok_or_else(|| {
                            self.fail(
                                Fail::new(format!(
                                    "the literal {text} is too large for any float type"
                                )),
                                at,
                            )
                        })?
                        .with_weak(true)
                }
            },
        };
        Ok(Value::Tensor(t))
    }

    fn field(&self, b: Value, name: &str, index: Option<u32>, at: Span) -> R<Value> {
        match b {
            Value::Struct(a) | Value::Layer(a) => {
                let i = match index {
                    Some(i) => Some(i as usize),
                    None => self.field_position(a.def, name),
                };
                let def = a.def;
                // A struct held only here gives its field up; a shared one
                // shares it (C10).
                let got = match (i, Rc::try_unwrap(a)) {
                    (Some(i), Ok(mut agg)) if i < agg.fields.len() => {
                        Some(std::mem::replace(&mut agg.fields[i], Value::Unit))
                    }
                    (Some(i), Err(a)) => a.fields.get(i).cloned(),
                    _ => None,
                };
                match got {
                    Some(Value::Moved(_)) => Err(self.moved(name, at)),
                    Some(v) => Ok(v),
                    None => Err(self.fail(
                        Fail::new(format!("`{}` has no field `{name}`", self.m.def_name(def))),
                        at,
                    )),
                }
            }
            Value::Tensor(t) if name == "T" => {
                let call = builtins::Call {
                    func: Builtin::Transpose,
                    args: &[Value::Tensor(t)],
                    options: &[],
                    dtype: None,
                };
                let mut rng = Rng::new(0);
                builtins::call(&call, &mut rng).map_err(|e| self.fail(e, at))
            }
            other => {
                let shown = type_text(&other, &|d| self.m.def_name(d).to_owned());
                Err(self.fail(Fail::new(format!("`{shown}` has no field `{name}`")), at))
            }
        }
    }

    /// `v` checked against field `i` (`name`) of struct or layer `def`.
    fn field_by_name(
        &self,
        def: DefId,
        layer: bool,
        i: usize,
        name: &str,
        v: Value,
        at: Span,
    ) -> R<Value> {
        let ty = if layer {
            self.m
                .layer_of(def)
                .and_then(|l| l.members.get(i))
                .map(|m| m.ty.clone())
        } else {
            self.m
                .struct_of(def)
                .and_then(|s| s.fields.get(i))
                .map(|f| f.ty.clone())
        };
        let Some(ty) = ty else { return Ok(v) };
        let shown = type_text(&v, &|d| self.m.def_name(d).to_owned());
        let mut env = Env::default();
        let mut deferred = Vec::new();
        let what = format!("field `{name}` of `{}`", self.m.def_name(def));
        self.check_carried(&v, &ty, CheckReason::Field, &mut env, Some(&what))
            .map_err(|e| self.fail(e, at))?;
        match self.conform(v, &ty, &mut env, &mut deferred) {
            Ok(v) => Ok(v),
            Err(e) => {
                let fail = self.mismatch(e, &what, &ty, &shown, &env);
                Err(self.fail(fail, at))
            }
        }
    }

    fn field_position(&self, def: DefId, name: &str) -> Option<usize> {
        self.m
            .struct_of(def)
            .and_then(|s| s.fields.iter().position(|f| f.name == name))
            .or_else(|| self.m.layer_of(def).and_then(|l| l.member_index(name)))
    }

    /// `base` with one member replaced. A member whose declared type names a
    /// size of the struct or layer that `ty`, the result's static type,
    /// leaves unknown must agree with the others, as when the value was
    /// built: one fresh binding for all of them (decision 253).
    fn field_set(
        &self,
        b: Value,
        name: &str,
        index: Option<u32>,
        v: Value,
        ty: &Ty,
        at: Span,
    ) -> R<Value> {
        let (mut agg, layer) = match b {
            Value::Struct(a) => (a, false),
            Value::Layer(a) => (a, true),
            other => {
                let shown = type_text(&other, &|d| self.m.def_name(d).to_owned());
                return Err(self.fail(Fail::new(format!("`{shown}` has no field `{name}`")), at));
            }
        };
        let i = index
            .map(|i| i as usize)
            .or_else(|| self.field_position(agg.def, name));
        // A field found by name, of a value whose type wasn't known
        // statically, is checked against its declared type, carried types
        // included (Stage G3b2, decision 192); one found statically was
        // checked by the checker or a `check` op.
        let v = match (index, i) {
            (None, Some(i)) => self.field_by_name(agg.def, layer, i, name, v, at)?,
            _ => v,
        };
        let v = match i {
            Some(i) if self.sizes_open(agg.def, layer, i, ty) => {
                self.agree_with_others(&agg, layer, i, v, at)?
            }
            _ => v,
        };
        let a = Rc::make_mut(&mut agg);
        match i.and_then(|i| a.fields.get_mut(i)) {
            Some(slot) => *slot = v,
            None => return Err(self.fail(Fail::new(format!("no field `{name}`")), at)),
        }
        Ok(if layer {
            Value::Layer(agg)
        } else {
            Value::Struct(agg)
        })
    }

    /// `v`, built or written by `op`: a generic struct whose type arguments
    /// the op's type doesn't fix has fields that agree on them, and keeps its
    /// declaration's `where` clause.
    #[inline]
    fn settled(&self, func: FuncId, op: &Op, v: Value) -> R<Value> {
        let v = match self.site(func, op) {
            Site::Settled => v,
            _ => self.fields_agree(v).map_err(|e| self.fail(e, op.span))?,
        };
        self.held_to_bounds(v, op.span)
    }

    /// `v`, a struct or an enum just built or written, held to the `where`
    /// clause of its declaration (decision 263). A declaration without one
    /// costs the lookup of its layout.
    #[inline]
    fn held_to_bounds(&self, v: Value, at: Span) -> R<Value> {
        let bounds = match &v {
            Value::Struct(a) => self.m.struct_of(a.def).map(|s| &s.bounds),
            Value::Enum(e) => self.m.enum_of(e.def).map(|e| &e.bounds),
            _ => None,
        };
        if bounds.is_some_and(|b| !b.is_empty()) {
            self.check_bounds(&v).map_err(|e| self.fail(e, at))?;
        }
        Ok(v)
    }

    /// True if member `i` of `def` is declared with a size of `def`'s that
    /// `ty`, a static type of the whole value, doesn't fix.
    fn sizes_open(&self, def: DefId, layer: bool, i: usize, ty: &Ty) -> bool {
        let (dims, member) = if layer {
            match self.m.layer_of(def) {
                Some(l) => (&l.dims, l.members.get(i).map(|m| &m.ty)),
                None => return false,
            }
        } else {
            match self.m.struct_of(def) {
                Some(s) => (&s.dims, s.fields.get(i).map(|f| &f.ty)),
                None => return false,
            }
        };
        let Some(member) = member else { return false };
        dims.iter().enumerate().any(|(k, d)| {
            let known = matches!(ty, Ty::Struct { dims, .. }
                if dims.get(k).is_some_and(|x| *x != Dim::Unknown));
            !known && names_size(member, *d)
        })
    }

    /// `v`, about to be written to member `i` of `agg`, checked with the
    /// other members that are declared with sizes: a shape, or a carried
    /// type, each.
    #[inline(never)]
    fn agree_with_others(&self, agg: &Agg, layer: bool, i: usize, v: Value, at: Span) -> R<Value> {
        let mut env = Env::default();
        let mut deferred = Vec::new();
        for (k, other) in agg.fields.iter().enumerate() {
            if k == i || !self.sized(agg.def, layer, k) {
                continue;
            }
            self.member(
                agg.def,
                layer,
                k,
                other.clone(),
                &mut env,
                &mut deferred,
                at,
            )?;
        }
        let v = self.member(agg.def, layer, i, v, &mut env, &mut deferred, at)?;
        self.members_agree(agg.def, layer, deferred, &env, at)?;
        Ok(v)
    }

    /// True if member `i` of `def` is declared with any of `def`'s sizes.
    fn sized(&self, def: DefId, layer: bool, i: usize) -> bool {
        self.sizes_open(def, layer, i, &Ty::Unknown)
    }

    /// A field read after a move left it empty: a fault of the move
    /// analysis, never of the program.
    fn moved(&self, name: &str, at: Span) -> Stop {
        self.internal(&format!("field `{name}` read after it was moved"), at)
    }

    /// A [`FIELD_OUT`] read: the field moves out of the struct value `base`,
    /// whose only other reader, a `field_set` of the same field, refills it.
    #[inline(never)]
    fn field_out(
        &mut self,
        fr: &mut Frame,
        base: ValueId,
        name: &str,
        index: Option<u32>,
        at: Span,
    ) -> R<Value> {
        let i = index.map(|i| i as usize);
        let keeps = self.sound.is_some();
        let types = &self.types;
        let got = match fr.values.get_mut(base.0 as usize) {
            Some(Some(Value::Struct(a) | Value::Layer(a))) => i.and_then(|i| {
                Rc::make_mut(a)
                    .fields
                    .get_mut(i)
                    .map(|f| leave(f, keeps, types))
            }),
            _ => None,
        };
        match got {
            Some(Value::Moved(_)) => Err(self.moved(name, at)),
            Some(v) => Ok(v),
            None => Err(self.internal(&format!("no field `{name}` to move out"), at)),
        }
    }

    /// A [`PLACE_OUT`] read, the end of `local.get $s` and `field`s: the field
    /// moves out of the struct in slot `s`, which the assignment after it
    /// refills. Copies the structs on the way down only where shared.
    #[inline(never)]
    fn place_out(&mut self, fr: &mut Frame, op: &Op, base: ValueId, name: &str) -> R<Value> {
        let at = op.span;
        // The struct read so far: dropped first, so the slot's is unshared.
        drop(self.take(fr, base, at)?);
        let moves = Rc::clone(&fr.moves);
        let Some((s, path)) = moves.place(op.result) else {
            return Err(self.internal("a moved field without its path", at));
        };
        let (last, down) = path
            .split_last()
            .ok_or_else(|| self.internal("an empty field path", at))?;
        let Step::Field(last) = *last else {
            return Err(self.internal("a field path ending in an index", at));
        };
        let keeps = fr.moves.has(op.result, CHECKED) || self.sound.is_some();
        let types = &self.types;
        let got = match Self::walk_place(fr, *s, down) {
            Some(Value::Struct(a) | Value::Layer(a)) => {
                let place = Rc::make_mut(a).fields.get_mut(last);
                place.map(|f| leave(f, keeps, types))
            }
            _ => None,
        };
        match got {
            Some(Value::Moved(_)) => Err(self.moved(name, at)),
            Some(v) => Ok(v),
            None => Err(self.internal(&format!("no field `{name}` to move out"), at)),
        }
    }

    /// The value at the field path `down` inside slot `s`, each struct on
    /// the way unshared (copied only where shared).
    fn walk_place<'v>(
        fr: &'v mut Frame,
        s: efe_ir::SlotId,
        down: &[Step],
    ) -> Option<&'v mut Value> {
        let mut cur = fr.slots.get_mut(s.0 as usize).and_then(Option::as_mut);
        for step in down {
            cur = match (cur, step) {
                (Some(Value::Struct(a) | Value::Layer(a)), Step::Field(i)) => {
                    Rc::make_mut(a).fields.get_mut(*i)
                }
                _ => None,
            };
        }
        cur
    }

    /// A [`PLACE_OUT`] read of a list item (decision 190), the end of
    /// `local.get $s`, `field`s and one `index`: the item moves out of the
    /// list in slot `s`, which the assignment after it refills, so a list
    /// inside a list changes in place (`xs[i] = push(xs[i], v)`). An index
    /// out of range is the error a plain read gives.
    #[inline(never)]
    fn place_out_index(
        &mut self,
        fr: &mut Frame,
        op: &Op,
        base: ValueId,
        key: ValueId,
    ) -> R<Value> {
        let at = op.span;
        let key_value = self.get(fr, key, at)?;
        let k = key_value.tensor().and_then(Tensor::as_int);
        // The list read so far: dropped first, so the slot's is unshared.
        drop(self.take(fr, base, at)?);
        let moves = Rc::clone(&fr.moves);
        let Some((s, path)) = moves.place(op.result) else {
            return Err(self.internal("a moved item without its path", at));
        };
        let down = path.split_last().map_or(&[][..], |(_, d)| d);
        let checked = fr.moves.has(op.result, CHECKED);
        // A map's value moves out the same way (Stage G3c).
        if let Some(Value::Map(map)) = Self::walk_place(fr, *s, down) {
            let mut map = std::mem::take(map);
            let out = self.map_place_out(
                (fr.func, op.result),
                &mut map,
                &key_value,
                None,
                checked,
                at,
            );
            let from = Kept::Map(Rc::clone(&map.key), Rc::clone(&map.val));
            let flags = map.val.flags;
            if let Some(Value::Map(slot)) = Self::walk_place(fr, *s, down) {
                *slot = map;
            }
            return self.read_item(fr, op.result, flags, out?, at, |this| this.item_of(&from));
        }
        let Some(Value::List(list)) = Self::walk_place(fr, *s, down) else {
            return Err(self.internal("a moved item outside a list", at));
        };
        let n = list.items.len();
        let Some(i) = k.and_then(|k| usize::try_from(k).ok()).filter(|&i| i < n) else {
            let f = self.bad_list_index(&key_value, k, n);
            return Err(self.fail(f, at));
        };
        if Rc::strong_count(list) > 1 {
            self.stats.copies += 1;
        }
        let l = Rc::make_mut(list);
        l.changed();
        let elem = Rc::clone(&l.elem);
        // A check may convert the list's untyped numbers, this item too.
        let was = if checked && elem.flags & crate::carried::WEAK != 0 {
            let item = l.items.get(i).unwrap_or(Value::Unit);
            Was::new(self.types.of_value(&item), self.types.leaves(&item))
        } else {
            Was::default()
        };
        let item = l.take(i, was);
        match item {
            Value::Moved(_) => Err(self.internal("a list item read after it was moved", at)),
            v => self.read_item(fr, op.result, elem.flags, v, at, |this| {
                this.item_of(&Kept::List(elem.clone()))
            }),
        }
    }

    /// A struct or layer from its fields, each checked against its declared
    /// type; the struct's or layer's sizes must agree across them. One
    /// binding of those sizes, made afresh here, serves every field, and
    /// what a list, map or generic value carries counts too (decision 253).
    #[inline(never)]
    fn construct(&mut self, def: DefId, vals: Vec<Value>, layer: bool, at: Span) -> R<Value> {
        let mut env = Env::default();
        let mut deferred = Vec::new();
        let mut fields = Vec::with_capacity(vals.len());
        for (i, v) in vals.into_iter().enumerate() {
            fields.push(self.member(def, layer, i, v, &mut env, &mut deferred, at)?);
        }
        self.members_agree(def, layer, deferred, &env, at)?;
        let agg = Rc::new(Agg {
            def,
            fields: fields.into(),
        });
        Ok(if layer {
            Value::Layer(agg)
        } else {
            Value::Struct(agg)
        })
    }

    /// `v` checked against member `i` of struct or layer `def`, binding the
    /// declaration's sizes in `env`: the value itself, then the sizes in
    /// the type it carries. A list's or map's items are never walked.
    #[allow(clippy::too_many_arguments)]
    fn member(
        &self,
        def: DefId,
        layer: bool,
        i: usize,
        v: Value,
        env: &mut Env,
        deferred: &mut Vec<(Poly, i64)>,
        at: Span,
    ) -> R<Value> {
        let m: &'_ Module = self.m;
        let declared = if layer {
            m.layer_of(def)
                .and_then(|l| l.members.get(i))
                .map(|x| (&x.name, &x.ty))
        } else {
            m.struct_of(def)
                .and_then(|s| s.fields.get(i))
                .map(|f| (&f.name, &f.ty))
        };
        let Some((name, ty)) = declared else {
            return Ok(v);
        };
        // What the message shows, should there be one: the value is moved on.
        let shown = v.clone();
        let done = match self.conform(v, ty, env, deferred) {
            Ok(v) => match self.carried_sizes(&v, ty, env, deferred) {
                None => return Ok(v),
                Some(carried) => (Fail::new(""), carried),
            },
            Err(e) => (e, type_text(&shown, &|d| m.def_name(d).to_owned())),
        };
        let what = if layer { "member" } else { "field" };
        let what = format!("{what} `{name}` of `{}`", m.def_name(def));
        Err(self.fail(self.mismatch(done.0, &what, ty, &done.1, env), at))
    }

    /// The sizes `def`'s members wrote as arithmetic, now that `env` binds
    /// what it can.
    fn members_agree(
        &self,
        def: DefId,
        layer: bool,
        deferred: Vec<(Poly, i64)>,
        env: &Env,
        at: Span,
    ) -> R<()> {
        if deferred.is_empty() {
            return Ok(());
        }
        let what = if layer { "member" } else { "field" };
        let what = format!("the {what}s of `{}`", self.m.def_name(def));
        self.deferred(deferred, env, &what)
            .map_err(|e| self.fail(e, at))
    }

    /// `enum.new`: its fields' values, then the value. Out of line, as the
    /// rest of the enum paths are.
    #[inline(never)]
    fn enum_new_op(
        &mut self,
        fr: &mut Frame,
        def: DefId,
        variant: u32,
        fields: &[ValueId],
        op: &Op,
    ) -> R<Value> {
        let at = op.span;
        if let Site::Nullary(value) = self.site(fr.func, op) {
            return Ok(Value::Enum(Rc::clone(value)));
        }
        let mut vals = Fields::slots(fields.len());
        for (dest, v) in vals.iter_mut().zip(fields) {
            *dest = self.get(fr, *v, at)?;
        }
        self.construct_enum(def, variant, vals, self.site(fr.func, op), at)
    }

    /// `Shape.Circle(r: …)` (Stage G2): each field conforms to its declared
    /// type, as a struct's do, so an enum value's fields always have them
    /// and a typed use checks only which enum it is.
    #[inline(never)]
    fn construct_enum(
        &self,
        def: DefId,
        variant: u32,
        mut fields: Fields,
        site: &Site,
        at: Span,
    ) -> R<Value> {
        let layout = self.m.enum_of(def);
        let v = layout.and_then(|l| l.variants.get(variant as usize));
        let owner = || {
            format!(
                "{}.{}",
                self.m.def_name(def),
                v.map_or("?", |v| v.name.as_str())
            )
        };
        let mut env = Env::default();
        let mut deferred = Vec::new();
        for (i, slot) in fields.iter_mut().enumerate() {
            let val = std::mem::replace(slot, Value::Unit);
            let field = v.and_then(|v| v.fields.get(i));
            let ty = field.map_or(Ty::Unknown, |f| f.ty.clone());
            let shown = type_text(&val, &|d| self.m.def_name(d).to_owned());
            match self.conform(val, &ty, &mut env, &mut deferred) {
                Ok(val) => *slot = val,
                Err(e) => {
                    let name = field.map_or("?", |f| f.name.as_str());
                    let fail = self.mismatch(
                        e,
                        &format!("field `{name}` of `{}`", owner()),
                        &ty,
                        &shown,
                        &env,
                    );
                    return Err(self.fail(fail, at));
                }
            }
        }
        if !deferred.is_empty() {
            self.deferred(deferred, &env, &format!("the fields of `{}`", owner()))
                .map_err(|e| self.fail(e, at))?;
        }
        let loose = match site {
            Site::Partial(_, loose) => *loose,
            Site::Dynamic => 0,
            _ => crate::carried::LOOSE,
        };
        let ty = self
            .enum_carried(def, variant, site, loose, &mut fields)
            .map_err(|e| self.fail(e, at))?;
        let built = Value::Enum(Rc::new(EnumVal {
            def,
            variant,
            fields,
            ty,
        }));
        self.held_to_bounds(built, at)
    }

    /// True if `v` holds an enum or a struct now.
    fn is_record(fr: &Frame, v: ValueId) -> bool {
        matches!(
            fr.values.get(v.0 as usize),
            Some(Some(
                Value::Enum(_) | Value::Struct(_) | Value::List(_) | Value::Map(_)
            ))
        )
    }

    /// `a == b` or `a != b` with an enum or a struct on a side (decision
    /// 149); any other operator is an error, as the checker reports.
    #[inline(never)]
    fn record_binary(
        &mut self,
        fr: &mut Frame,
        op: &Op,
        b: BinOp,
        x: ValueId,
        y: ValueId,
    ) -> R<Value> {
        let at = op.span;
        let l = self.get(fr, x, at)?;
        let r = self.get(fr, y, at)?;
        let name = |v: &Value| type_text(v, &|d| self.m.def_name(d).to_owned());
        if !matches!(b, BinOp::Eq | BinOp::Ne) {
            let bad = if matches!(l, Value::Enum(_) | Value::Struct(_) | Value::List(_)) {
                &l
            } else {
                &r
            };
            return Err(self.fail(
                Fail::new(format!("`{}` doesn't apply to `{}`", b.symbol(), name(bad))),
                at,
            ));
        }
        let same = self.records_equal(&l, &r).map_err(|e| self.fail(e, at))?;
        Ok(Value::Tensor(Tensor::bool(same == (b == BinOp::Eq))))
    }

    /// `a == b` on enums and structs: the same variant and equal fields, with
    /// numbers compared as `==` compares them (so a `NaN` field is never
    /// equal, even to itself). With a work list, so a list of any length
    /// compares in constant stack (decision 145). A field holding a tensor,
    /// possible only in untyped code, is an error naming it, as the checker
    /// reports in typed code.
    pub(crate) fn records_equal(&self, l: &Value, r: &Value) -> Result<bool, Fail> {
        let top = type_text(l, &|d| self.m.def_name(d).to_owned());
        // Each pair, with the field it is: its owner's name and the field's.
        let mut work: Vec<Pair<'_>> = vec![(l, r, None)];
        while let Some((a, b, field)) = work.pop() {
            match (a, b) {
                (Value::Enum(p), Value::Enum(q)) if p.def == q.def => {
                    if p.variant != q.variant {
                        return Ok(false);
                    }
                    let v = self
                        .m
                        .enum_of(p.def)
                        .and_then(|e| e.variants.get(p.variant as usize));
                    let owner = format!(
                        "{}.{}",
                        self.m.def_name(p.def),
                        v.map_or("?", |v| v.name.as_str())
                    );
                    for (i, (x, y)) in p.fields.iter().zip(q.fields.iter()).enumerate().rev() {
                        let n = v
                            .and_then(|v| v.fields.get(i))
                            .map_or("?", |f| f.name.as_str());
                        work.push((x, y, Some((owner.clone(), n.to_owned()))));
                    }
                }
                (Value::Struct(p), Value::Struct(q)) if p.def == q.def => {
                    let owner = self.m.def_name(p.def).to_owned();
                    for (i, (x, y)) in p.fields.iter().zip(q.fields.iter()).enumerate().rev() {
                        let n = self
                            .m
                            .struct_of(p.def)
                            .and_then(|s| s.fields.get(i))
                            .map_or("?", |f| f.name.as_str());
                        work.push((x, y, Some((owner.clone(), n.to_owned()))));
                    }
                }
                (Value::Str(p), Value::Str(q)) => {
                    if p != q {
                        return Ok(false);
                    }
                }
                // Maps by their pairs, in any order (decision 202).
                (Value::Map(p), Value::Map(q)) => {
                    if p.len() != q.len() {
                        return Ok(false);
                    }
                    // Every key is looked up before a value is compared. The
                    // values then follow in the left map's order: the last one
                    // added to the work is the next (decision 310).
                    let start = work.len();
                    for (k, x) in p.iter() {
                        match q.get(k) {
                            Some(y) => work.push((x, y, field.clone())),
                            None => return Ok(false),
                        }
                    }
                    work[start..].reverse();
                }
                // Lists by their items (decision 183).
                (Value::List(p), Value::List(q)) => {
                    if p.items.len() != q.items.len() {
                        return Ok(false);
                    }
                    use crate::value::list::Items;
                    match (&p.items, &q.items) {
                        (Items::Values(p), Items::Values(q)) => {
                            for (x, y) in p.iter().zip(q).rev() {
                                work.push((x, y, field.clone()));
                            }
                        }
                        (Items::I64(p), Items::I64(q)) => {
                            if p != q {
                                return Ok(false);
                            }
                        }
                        (Items::U8(p), Items::U8(q)) => {
                            if p != q {
                                return Ok(false);
                            }
                        }
                        // Stored in two ways, so one side holds only numbers.
                        (p, q) => {
                            for (x, y) in p.iter().zip(q.iter()) {
                                if !self.leaves_equal(&x, &y, field.as_ref(), &top)? {
                                    return Ok(false);
                                }
                            }
                        }
                    }
                }
                (a, b) => {
                    if !self.leaves_equal(a, b, field.as_ref(), &top)? {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }

    /// [`Self::records_equal`] for a pair with nothing to take apart on both
    /// sides: two numbers, or an error. `field` is the field they are and `top`
    /// the type of what the program compared, which an error names. A part that
    /// moved out ends up here, also one in a list compared with a packed one.
    fn leaves_equal(
        &self,
        a: &Value,
        b: &Value,
        field: Option<&(String, String)>,
        top: &str,
    ) -> Result<bool, Fail> {
        match (a, b) {
            (Value::Moved(_), _) | (_, Value::Moved(_)) => Err(Fail::moved()),
            (Value::Tensor(p), Value::Tensor(q))
                if p.shape().is_empty() && q.shape().is_empty() =>
            {
                Ok(ops::binary(BinOp::Eq, p, q)?.as_bool() == Some(true))
            }
            (Value::Tensor(_), Value::Tensor(_)) => {
                let (owner, f) = field.map_or(("", ""), |(o, f)| (o, f));
                let whose = if owner == top {
                    "its field".to_owned()
                } else {
                    format!("the field of `{owner}`")
                };
                Err(Fail::new(format!(
                    "`==` doesn't apply to `{top}`: {whose} `{f}` is a tensor"
                )))
            }
            (a, b) => {
                let name = |v: &Value| type_text(v, &|d| self.m.def_name(d).to_owned());
                Err(Fail::new(format!(
                    "`==` compares two values of one type, not `{}` and `{}`",
                    name(a),
                    name(b)
                )))
            }
        }
    }

    /// `print_text(x)` (decision 93): a `u8` scalar or row, decoded as
    /// UTF-8 with U+FFFD for each ill-formed subpart, then a line break. A
    /// weak integer takes `u8` (an error when it doesn't fit).
    #[inline(never)]
    fn print_text(&mut self, x: &Value, at: Span) -> R<Value> {
        let Value::Tensor(t) = x else {
            return Err(self.fail(Fail::new("`print_text` prints a `u8` tensor of bytes"), at));
        };
        let t = if t.weak {
            adopt(t, ElemType::Num(Dtype::U8)).map_err(|e| self.fail(e, at))?
        } else {
            t.clone()
        };
        let Data::U8(bytes) = &*t.data() else {
            let f = Fail::new(format!(
                "`print_text` prints bytes, a `u8` tensor, not `{}`",
                tensor_type_text(&t)
            ))
            .hint("convert it to bytes first, as in `u8(x)`");
            return Err(self.fail(f, at));
        };
        if t.rank() > 1 {
            let f = Fail::new(format!(
                "`print_text` prints a scalar or a row of bytes, not `{}`",
                tensor_type_text(&t)
            ))
            .hint("print one row at a time, as in `print_text(x[0])`");
            return Err(self.fail(f, at));
        }
        let text = crate::text::decode(bytes);
        writeln!(self.out, "{text}").map_err(output_error)?;
        Ok(Value::Unit)
    }

    fn check_op(
        &mut self,
        fr: &mut Frame,
        op: &Op,
        v: Value,
        reason: CheckReason,
        at: Span,
    ) -> R<Value> {
        let (ty, env) = (&op.ty, &mut fr.env);
        let shown = type_text(&v, &|d| self.m.def_name(d).to_owned());
        // What the value carries first, as it came: a weak float meeting a
        // `list[u8]` is a mismatch, not a conversion (decision 197). Then
        // `conform`, which converts what fits.
        if let Err(e) = self.check_carried(&v, ty, reason, env, None) {
            // An item is named by what takes it, looked up only now.
            let e = match reason {
                CheckReason::Item => {
                    let what = self.item_name(fr.func, op.result);
                    self.check_carried(&v, ty, reason, &mut fr.env, Some(&what))
                        .err()
                        .unwrap_or(e)
                }
                _ => e,
            };
            return Err(self.fail(e, at));
        }
        let v = if fr.params.is_empty() {
            v
        } else {
            self.check_params(fr, op, v, reason)
                .map_err(|e| self.fail(e, at))?
        };
        let env = &mut fr.env;
        let mut deferred = Vec::new();
        match self.conform(v, ty, env, &mut deferred) {
            Ok(v) => Ok(v),
            Err(e) => {
                let what = self.checked_name(fr.func, op.result, reason);
                // A number an item's type can't hold: which item, as a call
                // names its argument (decision 268).
                let e = if reason == CheckReason::Item && !e.message.is_empty() {
                    let mut want = String::new();
                    write_ty(&mut want, ty, &ModuleNames(self.m));
                    Fail {
                        message: format!("{what} can't become `{want}`: {}", e.message),
                        hint: e.hint,
                    }
                } else {
                    e
                };
                let mut fail = self.mismatch(e, &what, ty, &shown, env);
                if reason == CheckReason::Loaded {
                    fail = fail.hint(
                        "annotate what the file holds, then convert or reshape it, \
                         as in `let x: tensor[u8; 60000, 28, 28] = load_idx(…);` and then \
                         `reshape(x, 60000, 784)`",
                    );
                }
                if reason == CheckReason::LoadedBytes {
                    fail = fail.hint(
                        "a file's length is known only when it is read: annotate \
                         `tensor[u8; _]` to take any length",
                    );
                }
                Err(self.fail(fail, at))
            }
        }
    }

    /// What a `check`'s message calls the value it checks.
    #[cold]
    fn checked_name(&self, func: FuncId, v: ValueId, reason: CheckReason) -> String {
        match reason {
            CheckReason::Field => "this field's value".to_owned(),
            CheckReason::Return => "the returned value".to_owned(),
            CheckReason::Annotation => "this value".to_owned(),
            CheckReason::Item => self.item_name(func, v),
            CheckReason::Loaded => "the data `load_idx` read".to_owned(),
            CheckReason::LoadedBytes => "the data `load_bytes` read".to_owned(),
            CheckReason::ScalarLogic => {
                "the right side of a short-circuit, beside a scalar left side,".to_owned()
            }
            // `dropped` handles these before `check_op`.
            CheckReason::DroppedTail | CheckReason::DroppedReturn => "the dropped value".to_owned(),
        }
    }

    // ----- Checking values against types -----

    /// `v` checked against `ty`, binding in `env` what isn't bound yet (a
    /// size, a rank, an element type). A weak value takes the type's element
    /// type. A size written as arithmetic of names not bound yet goes to
    /// `deferred`, with the size it has.
    fn conform(
        &self,
        v: Value,
        ty: &Ty,
        env: &mut Env,
        deferred: &mut Vec<(Poly, i64)>,
    ) -> Result<Value, Fail> {
        crate::work::compared();
        match (ty, v) {
            // A type variable may be any value: one function serves every
            // type (Stage G3a), and the checker checked each use.
            (Ty::Unknown | Ty::Error | Ty::Never | Ty::Param(_) | Ty::Hole(_), v) => Ok(v),
            // A part that moved out is held to the type it left (decision 292).
            (ty, Value::Moved(was)) => {
                if let Some(t) = was.ty() {
                    self.fit(ty, t, env, deferred, &mut checks::Binds::new(), 0)
                        .map_err(|_| Fail::new(""))?;
                }
                Ok(Value::Moved(was))
            }
            (Ty::Tensor(tt), Value::Tensor(t)) => {
                let t = match tt.dtype {
                    Dt::Known(e) => self.element(t, e)?,
                    Dt::Param(d) => match env.dtypes.get(&d).copied() {
                        Some(e) => self.element(t, e)?,
                        None => {
                            let t = t.settled();
                            env.dtypes.insert(d, t.dtype());
                            t
                        }
                    },
                    Dt::Var(_) | Dt::Unknown | Dt::Weak(_) => t,
                };
                self.shape(&tt.shape, t.shape(), env, deferred)?;
                Ok(Value::Tensor(t))
            }
            (Ty::Struct { def, dims, args }, Value::Struct(a)) if a.def == *def => {
                let layout = self
                    .m
                    .struct_of(*def)
                    .ok_or_else(|| Fail::new("unknown struct"))?;
                let (mut inner, mut inner_deferred) = (env.of_elements(), Vec::new());
                // A field a conversion changed (a weak number reaching a
                // known type, decision 197) is rebuilt into a new struct.
                let mut changed: Option<Fields> = None;
                let mut fields = layout.fields.iter().zip(a.fields.iter()).enumerate();
                let fit = fields.try_for_each(|(k, (f, val))| {
                    // A field of type `T` is checked as the type argument.
                    let fty = subst_params(&f.ty, &layout.type_params, args);
                    let new = self.conform(val.clone(), &fty, &mut inner, &mut inner_deferred)?;
                    if checks::differs(val, &new) {
                        changed.get_or_insert_with(|| a.fields.clone())[k] = new;
                    }
                    Ok(())
                });
                env.dtypes = std::mem::take(&mut inner.dtypes);
                fit?;
                for (k, var) in layout.dims.iter().enumerate() {
                    if let (Some(&size), Some(dim)) = (inner.dims.get(var), dims.get(k)) {
                        self.dim(dim, size, env, deferred)?;
                    }
                }
                Ok(match changed {
                    Some(fields) => Value::Struct(Rc::new(Agg { def: a.def, fields })),
                    None => Value::Struct(a),
                })
            }
            // An enum value's fields conformed when it was built, so only
            // the enum is checked: no walk down a list (decision 145). One
            // carrying weak numbers converts to what the type knows
            // (decision 197).
            (Ty::Enum { def, .. }, Value::Enum(e)) if e.def == *def => {
                if e.ty
                    .as_ref()
                    .is_some_and(|t| t.flags & crate::carried::WEAK != 0)
                {
                    let target = self.types.target_in(ty, env.stands());
                    self.convert(Value::Enum(e), &target, checks::Spot::Whole)
                } else {
                    Ok(Value::Enum(e))
                }
            }
            // A list is checked as a list, at the same cost at any size; its
            // items aren't walked (the carried checks compare its element
            // type). One carrying weak numbers converts (decision 197).
            (Ty::Map { .. }, Value::Map(map)) => {
                if (map.key.flags | map.val.flags) & crate::carried::WEAK != 0 {
                    let target = self.types.target_in(ty, env.stands());
                    self.convert(Value::Map(map), &target, checks::Spot::Whole)
                } else {
                    Ok(Value::Map(map))
                }
            }
            (Ty::List { .. }, Value::List(l)) => {
                if l.elem.flags & crate::carried::WEAK != 0 {
                    let target = self.types.target_in(ty, env.stands());
                    self.convert(Value::List(l), &target, checks::Spot::Whole)
                } else {
                    Ok(Value::List(l))
                }
            }
            (Ty::Layer { def, own }, Value::Layer(a)) if a.def == *def => {
                if *own {
                    if let Some(layout) = self.m.layer_of(*def) {
                        for (m, val) in layout.members.iter().zip(a.fields.iter()) {
                            self.conform(val.clone(), &m.ty, env, deferred)?;
                        }
                    }
                }
                Ok(Value::Layer(a))
            }
            (Ty::Str, v @ Value::Str(_))
            | (Ty::Unit, v @ Value::Unit)
            | (Ty::Range, v @ Value::Range(..)) => Ok(v),
            _ => Err(Fail::new("")),
        }
    }

    /// `t` as element type `e`: a weak value takes it, anything else must
    /// have it.
    fn element(&self, t: Tensor, e: ElemType) -> Result<Tensor, Fail> {
        if t.dtype() == e && !t.weak {
            return Ok(t);
        }
        if t.weak {
            // Only a type of its kind, as typed code gives a literal one
            // (Stage G3b2, decision 197): a weak integer any number type, a
            // weak float a float type. `let b: bool = u(300)` and `let n:
            // i64 = u(2.5)` fail here as they fail to compile typed.
            let float = |e: ElemType| matches!(e, ElemType::Num(d) if is_float(d));
            let kind_fits = match t.dtype() {
                ElemType::Bool => e == ElemType::Bool,
                _ if t.is_float() => float(e),
                _ => matches!(e, ElemType::Num(_)),
            };
            if !kind_fits {
                return Err(Fail::new(""));
            }
            return adopt(&t, e);
        }
        Err(Fail::new(""))
    }

    fn shape(
        &self,
        want: &efe_check::ty::Shape,
        got: &[usize],
        env: &mut Env,
        deferred: &mut Vec<(Poly, i64)>,
    ) -> Result<(), Fail> {
        let (p, s) = (want.prefix.len(), want.suffix.len());
        match want.rest {
            None if got.len() != p => return Err(Fail::new("")),
            Some(_) if got.len() < p + s => return Err(Fail::new("")),
            _ => {}
        }
        for (d, &n) in want.prefix.iter().zip(got) {
            self.dim(d, to_i64(n), env, deferred)?;
        }
        let tail = &got[got.len() - s..];
        for (d, &n) in want.suffix.iter().zip(tail) {
            self.dim(d, to_i64(n), env, deferred)?;
        }
        if let Some(Rest::Param(r)) = want.rest {
            let middle = got[p..got.len() - s].to_vec();
            match env.rests.get(&r) {
                Some(bound) if *bound != middle => return Err(Fail::new("")),
                Some(_) => {}
                None => {
                    env.rests.insert(r, middle);
                }
            }
        }
        Ok(())
    }

    fn dim(
        &self,
        want: &Dim,
        got: i64,
        env: &mut Env,
        deferred: &mut Vec<(Poly, i64)>,
    ) -> Result<(), Fail> {
        let Dim::Known(p) = want else {
            return Ok(());
        };
        if let Some(Atom::Name(d)) = p.as_atom() {
            if matches!(self.kind(d), DefKind::DimVar { .. }) {
                return match env.dims.get(&d) {
                    Some(&bound) if bound != got => Err(Fail::new("")),
                    Some(_) => Ok(()),
                    None => {
                        env.dims.insert(d, got);
                        Ok(())
                    }
                };
            }
        }
        match self.eval(p, env) {
            SizeValue::Is(n) if n == got => Ok(()),
            SizeValue::Is(_) | SizeValue::TooLarge => Err(Fail::new("")),
            SizeValue::Unknown => {
                deferred.push((p.clone(), got));
                Ok(())
            }
        }
    }

    /// The deferred sizes, now that every argument bound what it could.
    fn deferred(&self, deferred: Vec<(Poly, i64)>, env: &Env, what: &str) -> Result<(), Fail> {
        for (p, got) in deferred {
            let n = match self.eval(&p, env) {
                SizeValue::Unknown => continue,
                SizeValue::Is(n) if n == got => continue,
                SizeValue::Is(n) => n.to_string(),
                SizeValue::TooLarge => "past the largest size".to_owned(),
            };
            let mut text = String::new();
            p.write(&mut text, &|a| self.atom_name(a));
            return Err(Fail::new(format!(
                "the sizes of {what} don't agree: `{text}` should be {n}{}, but it is {got}",
                bindings(&p, env, self.m)
            )));
        }
        Ok(())
    }

    fn kind(&self, d: DefId) -> DefKind {
        self.m
            .defs
            .get(d.0 as usize)
            .map_or(DefKind::BuiltinType, |x| x.kind)
    }

    /// What a size comes to, from the constants and the sizes that `env` binds. With one
    /// that nothing has bound it is unknown, whatever the rest of it is.
    fn eval(&self, p: &Poly, env: &Env) -> SizeValue {
        p.value(
            &mut |atom| match atom {
                Atom::Name(d) => match self.kind(d) {
                    DefKind::DimVar { .. } => env.dims.get(&d).map(|n| i128::from(*n)),
                    DefKind::Const => self.global_int(d),
                    _ => None,
                },
                Atom::Fresh(_) => None,
            },
            &|atom| self.atom_name(atom),
        )
    }

    fn atom_name(&self, atom: Atom) -> String {
        match atom {
            Atom::Name(d) => self.m.def_name(d).to_owned(),
            Atom::Fresh(_) => "_".to_owned(),
        }
    }

    fn global_int(&self, d: DefId) -> Option<i128> {
        let g = self.m.global_of(d)?;
        let v = self.globals.get(g.0 as usize)?.as_ref()?;
        v.tensor().and_then(Tensor::as_int)
    }

    /// The message for a value of type `shown` that doesn't fit `ty`.
    fn mismatch(&self, e: Fail, what: &str, ty: &Ty, shown: &str, env: &Env) -> Fail {
        if !e.message.is_empty() {
            return e;
        }
        let mut want = String::new();
        write_ty(&mut want, ty, &ModuleNames(self.m));
        let mut bound = String::new();
        // Another layer of the same declaration, whose sizes no type shows.
        if let Ty::Layer { def, own: true } = ty {
            if shown == self.m.def_name(*def) {
                let sizes: Vec<String> = self
                    .m
                    .layer_of(*def)
                    .into_iter()
                    .flat_map(|l| &l.dims)
                    .filter_map(|d| {
                        let n = env.dims.get(d)?;
                        Some(format!("{} = {n}", self.m.def_name(*d)))
                    })
                    .collect();
                return Fail::new(format!(
                    "{what} should be a `{want}` with the sizes of this one ({}), but its sizes \
                     are others",
                    sizes.join(", ")
                ));
            }
        }
        let mut names: Vec<(String, i64)> = Vec::new();
        each_size(ty, &mut |d| {
            for a in d.poly().into_iter().flat_map(Poly::atoms) {
                if let Atom::Name(def) = a {
                    if let Some(n) = env.dims.get(&def) {
                        let name = self.m.def_name(def).to_owned();
                        if !names.iter().any(|(x, _)| *x == name) {
                            names.push((name, *n));
                        }
                    }
                }
            }
        });
        let mut with: Vec<String> = names.iter().map(|(n, v)| format!("{n} = {v}")).collect();
        if let Ty::Tensor(t) = ty {
            // The element type another argument settled, where this value
            // doesn't have it (decision 268).
            let held = shown.trim_start_matches("tensor[").split([';', ']']).next();
            if let Dt::Param(d) = t.dtype {
                if let Some(e) = env.dtypes.get(&d).filter(|e| Some(e.as_str()) != held) {
                    with.insert(0, format!("{} = {}", self.m.def_name(d), e.as_str()));
                }
            }
        }
        // Inside a list or another type that carries it, always.
        for t in parts(ty).filter(|_| checks::carries(ty)) {
            let Ty::Tensor(t) = t else { continue };
            let Dt::Param(d) = t.dtype else { continue };
            if let Some(e) = env.dtypes.get(&d) {
                let bound = format!("{} = {}", self.m.def_name(d), e.as_str());
                if !with.contains(&bound) {
                    with.insert(0, bound);
                }
            }
        }
        if !with.is_empty() {
            bound = format!(" (with {})", with.join(", "));
        }
        Fail::new(format!(
            "{what} should be `{want}`{bound}, but it is `{shown}`"
        ))
    }
}

/// Calls `f` with every size written in `ty`.
fn each_size(ty: &Ty, f: &mut impl FnMut(&Dim)) {
    for ty in parts(ty) {
        match ty {
            Ty::Tensor(t) => t
                .shape
                .prefix
                .iter()
                .chain(&t.shape.suffix)
                .for_each(&mut *f),
            Ty::Struct { dims, .. } => dims.iter().for_each(&mut *f),
            _ => {}
        }
    }
}

/// True if `ty` names the type parameter `p`.
fn names_type(ty: &Ty, p: DefId) -> bool {
    parts(ty).any(|t| matches!(t, Ty::Param(q) if *q == p))
}

/// Takes the value in `place`, leaving that it moved, with its type and the
/// untyped numbers that not every type can hold if `keeps`.
fn leave(place: &mut Value, keeps: bool, types: &Types<'_>) -> Value {
    let was = if keeps {
        Was::new(types.of_value(place), types.leaves(place))
    } else {
        Was::default()
    };
    std::mem::replace(place, Value::Moved(was))
}

/// True if `ty` has a size written with the variable `d`.
pub(crate) fn names_size(ty: &Ty, d: DefId) -> bool {
    let names = |x: &Dim| {
        x.poly()
            .is_some_and(|p| p.atoms().any(|a| a == Atom::Name(d)))
    };
    parts(ty).any(|ty| match ty {
        Ty::Tensor(t) => t.shape.prefix.iter().chain(&t.shape.suffix).any(names),
        Ty::Struct { dims, .. } => dims.iter().any(names),
        _ => false,
    })
}

/// `B = 3, T = 5` for the sizes `p` names that `env` binds, as ` (with …)`.
fn bindings(p: &Poly, env: &Env, m: &Module) -> String {
    let parts: Vec<String> = p
        .atoms()
        .filter_map(|a| match a {
            Atom::Name(d) => env.dims.get(&d).map(|n| format!("{} = {n}", m.def_name(d))),
            Atom::Fresh(_) => None,
        })
        .collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!(" (with {})", parts.join(", "))
    }
}

struct ModuleNames<'m>(&'m Module);

impl Names for ModuleNames<'_> {
    fn def_name(&self, def: DefId) -> String {
        self.0.def_name(def).to_owned()
    }

    fn var_text(&self, _var: u32) -> String {
        "_".to_owned()
    }
}

fn to_i64(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn output_error(e: std::io::Error) -> Stop {
    if e.kind() == std::io::ErrorKind::BrokenPipe {
        Stop::OutputClosed
    } else {
        Stop::Output(e)
    }
}

/// True for `{float}`, a float no context typed.
fn is_weak_float(ty: &Ty) -> bool {
    matches!(ty, Ty::Tensor(t) if t.dtype == Dt::Weak(efe_check::ty::WeakKind::Float))
}

/// The weak number `t` as the weak type `ty`: an integer where a float is
/// printed becomes one (decision 267), except one `/` computed, which typed
/// code refuses while compiling.
fn weak_as(t: Tensor, ty: &Ty) -> Result<Tensor, Fail> {
    if !is_weak_float(ty) || !t.is_int() {
        return Ok(t);
    }
    if t.idiv {
        return Err(crate::value::idiv_as_float("a float"));
    }
    Ok(crate::value::convert(&t, ElemType::Num(Dtype::F64))?.with_weak(true))
}

/// A literal of float type `d`: its exact decimal rounded once, directly to
/// that type (decisions 246 and 247). The checker has kept every literal of a
/// known float type within range (decision 79); one whose type comes from a
/// dtype variable is checked here, with the same rule (decision 85).
fn float_literal(text: &str, d: Dtype) -> Result<Tensor, Fail> {
    crate::parse::decimal(text, d).ok_or_else(|| {
        Fail::new(format!(
            "the literal {text} doesn't fit `{}`, whose largest finite value is {}",
            d.as_str(),
            crate::value::largest_finite(d)
        ))
    })
}

/// A value stored into a tensor of element type `e`: the same type, or a
/// weak value or a scalar of the same kind, converted.
fn store_as(v: &Tensor, e: ElemType) -> Result<Tensor, Fail> {
    if v.dtype() == e && !v.weak {
        return Ok(v.clone());
    }
    let same_kind = match e {
        ElemType::Bool => v.dtype() == ElemType::Bool,
        ElemType::Num(d) if is_float(d) => v.is_float() || (v.weak && v.is_int()),
        ElemType::Num(_) => v.is_int(),
    };
    if v.weak || (v.shape().is_empty() && same_kind) {
        if !same_kind {
            return Err(Fail::new(format!(
                "a `{}` can't be stored in a tensor of `{}`",
                crate::value::tensor_type_text(v),
                e.as_str()
            )));
        }
        return adopt(v, e);
    }
    Err(Fail::new(format!(
        "a `{}` can't be stored in a tensor of `{}`",
        crate::value::tensor_type_text(v),
        e.as_str()
    )))
}

/// `[a, b, …]`: the items stacked along a new first dimension.
fn stack(items: &[Tensor], dtype: Option<ElemType>) -> Result<Tensor, Fail> {
    let Some(first) = items.first() else {
        let d = dtype.unwrap_or(ElemType::Num(Dtype::F32));
        return Ok(Tensor::new(vec![0], Data::filled(d, 0, false)));
    };
    // At most 64 dimensions (decision 194): untyped `l = [l]` from a number
    // stops here instead of growing without limit.
    if first.rank() + 1 > efe_parser::MAX_RANK {
        return Err(builtins::rank_limit(first.rank() + 1).hint(
            "a `[…]` of tensors adds a dimension; for a list of them, start from a list, as in `[\"x\"]`",
        ));
    }
    let all_weak = items.iter().all(|t| t.weak);
    let target = match dtype {
        Some(d) => d,
        None if all_weak => {
            if items.iter().any(Tensor::is_float) {
                ElemType::Num(Dtype::F64)
            } else {
                ElemType::Num(Dtype::I64)
            }
        }
        None => items
            .iter()
            .find(|t| !t.weak)
            .map_or(first.dtype(), Tensor::dtype),
    };
    let mut parts = Vec::with_capacity(items.len());
    for t in items {
        if t.shape() != first.shape() {
            return Err(Fail::new(format!(
                "the items of an array must have one shape, but these are {} and {}",
                crate::value::shape_text(first.shape()),
                crate::value::shape_text(t.shape())
            )));
        }
        parts.push(if t.dtype() == target {
            t.clone()
        } else {
            store_as(t, target)?
        });
    }
    let mut shape = vec![items.len()];
    shape.extend(first.shape());
    // The items may share one large tensor (`[a, a]`): count and allocate
    // fallibly.
    let total = crate::value::element_count(&shape)?;
    let starts: Vec<usize> = (0..items.len()).map(|i| i * first.len()).collect();
    let mut data = Data::try_filled(target, total, false, &shape)?;
    for (i, p) in parts.iter().enumerate() {
        data.scatter_blocks(&starts[i..=i], first.len(), &p.data(), first.len().max(1));
    }
    let mut t = Tensor::new(shape, data);
    t.weak = all_weak && dtype.is_none() && target != ElemType::Bool;
    Ok(t)
}

/// The address of a local of this call, as a number: how deep the stack is.
/// Stacks grow down on every platform the toolchain targets, so a lower
/// address is deeper; were one to grow up, the difference would saturate to
/// 0 and the guard would never stop a run.
#[inline(never)]
fn stack_address() -> usize {
    let here = 0u8;
    std::hint::black_box(&here) as *const u8 as usize
}

/// A size in whole MiB, or KiB below that or between: `60 MiB`, `256 KiB`.
fn bytes_text(n: usize) -> String {
    const MIB: usize = 1024 * 1024;
    if n >= MIB && n % MIB == 0 {
        format!("{} MiB", n / MIB)
    } else {
        format!("{} KiB", n / 1024)
    }
}

/// Two values `==` compares, with the field they are: its owner's name
/// (`P` or `Shape.Circle`) and the field's.
type Pair<'v> = (&'v Value, &'v Value, Option<(String, String)>);

/// Defines an arm's binds from the matched value's fields: moved out when
/// the value has one owner, shared otherwise.
fn bind_arm(fr: &mut Frame, arm: &MatchArm, v: Value) {
    if arm.binds.is_empty() {
        return;
    }
    let Value::Enum(e) = v else {
        return;
    };
    match Rc::try_unwrap(e) {
        Ok(mut owned) => {
            for (i, b) in &arm.binds {
                let field = owned
                    .fields
                    .get_mut(*i as usize)
                    .map_or(Value::Unit, |f| std::mem::replace(f, Value::Unit));
                fr.values[b.0 as usize] = Some(field);
            }
        }
        Err(shared) => {
            for (i, b) in &arm.binds {
                fr.values[b.0 as usize] = Some(
                    shared
                        .fields
                        .get(*i as usize)
                        .cloned()
                        .unwrap_or(Value::Unit),
                );
            }
        }
    }
}

/// `ty` with each type parameter in `params` replaced by the argument at
/// its place; with no arguments given, left as it is (any value fits it).
fn subst_params(ty: &Ty, params: &[DefId], args: &[Ty]) -> Ty {
    match ty {
        Ty::Param(p) => params
            .iter()
            .position(|q| q == p)
            .and_then(|i| args.get(i))
            .cloned()
            .unwrap_or(Ty::Unknown),
        Ty::Enum { .. } | Ty::Struct { .. } | Ty::List { .. } | Ty::Map { .. } => {
            ty.map_type_args(|a| subst_params(a, params, args))
        }
        other => other.clone(),
    }
}
