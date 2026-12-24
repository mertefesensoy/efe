//! Decision 208. The allocator is process-wide. Keep exactly one test in
//! this binary and no other work on its measurement thread.
//!
//! cargo test --release -p efe_interp --test footprint -- --nocapture
//! EFE_FOOTPRINT_REPORT=cons selects one baseline case without a size gate.
//! Both modes check the output and exact return to baseline after drop.
#![deny(unsafe_code, unsafe_op_in_unsafe_fn)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::{self, Write};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

struct Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static ZEROED: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);

fn grow(bytes: usize) {
    let old = LIVE.fetch_add(bytes, SeqCst);
    PEAK.fetch_max(old.wrapping_add(bytes), SeqCst);
}

// SAFETY: System owns every block. Forward pointers and layouts unchanged.
// These callbacks only use atomics and non-panicking arithmetic. They never
// allocate, format, lock, or unwind. A failed allocation changes no counter.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, SeqCst);
        // SAFETY: the caller supplied a valid nonzero layout.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            grow(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ZEROED.fetch_add(1, SeqCst);
        // SAFETY: same allocation contract, including zero initialization.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            grow(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        // SAFETY: p is a live System block with this exact layout.
        unsafe { System.dealloc(p, layout) };
        LIVE.fetch_sub(layout.size(), SeqCst);
    }

    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        REALLOCS.fetch_add(1, SeqCst);
        // SAFETY: p and layout describe the original System block. The
        // caller guarantees a valid new size with unchanged alignment.
        let new = unsafe { System.realloc(p, layout, size) };
        if !new.is_null() {
            if size >= layout.size() {
                grow(size - layout.size());
            } else {
                LIVE.fetch_sub(layout.size() - size, SeqCst);
            }
        }
        new
    }
}

struct Case {
    name: &'static str,
    decl: &'static str,
    ty: &'static str,
    build: &'static str,
    check: &'static str,
    limit: Option<usize>,
}

const CASES: &[Case] = &[
    Case {
        name: "cons",
        decl: "enum Chain { Cons(head: i64, tail: Chain), Nil }",
        ty: "Chain",
        build: "let mut xs = Chain.Nil;
                for i in 0..n { xs = Chain.Cons(head: i, tail: xs); }",
        check: "match xs {
                    Chain.Cons(head, ..) => head == n - 1,
                    Chain.Nil => false,
                }",
        limit: Some(64 * 1_000_000),
    },
    Case {
        name: "ints",
        decl: "",
        ty: "list[i64]",
        build: "let mut xs: list[i64] = [];
                for i in 0..n { xs = push(xs, i); }",
        check: "len(xs) == n && last(xs) == n - 1",
        limit: Some(16_000_000),
    },
    Case {
        name: "options",
        decl: "",
        ty: "list[Option[i64]]",
        build: "let mut xs: list[Option[i64]] = [];
                for i in 0..n { xs = push(xs, Option.Some(v: i)); }",
        check: "len(xs) == n && last(xs) == Option.Some(v: n - 1)",
        limit: None,
    },
    Case {
        name: "pairs",
        decl: "struct Pair { a: i64; b: i64; }",
        ty: "list[Pair]",
        build: "let mut xs: list[Pair] = [];
                for i in 0..n { xs = push(xs, Pair(a: i, b: i + 1)); }",
        check: "len(xs) == n && last(xs).a == n - 1 && last(xs).b == n",
        limit: None,
    },
    Case {
        name: "map",
        decl: "",
        ty: "map[i64, i64]",
        build: "let mut xs: map[i64, i64] = [:];
                for i in 0..n { xs[i] = i; }",
        check: "len(xs) == n && xs[n - 1] == n - 1",
        limit: None,
    },
    // Decision 223: one byte per item, however the list is made.
    Case {
        name: "bytes",
        decl: "",
        ty: "list[u8]",
        build: "let mut xs: list[u8] = [];
                for i in 0..n { xs = push(xs, u8(i % 256)); }",
        check: "len(xs) == n && last(xs) == u8((n - 1) % 256)",
        limit: Some(2_000_000),
    },
    Case {
        name: "bytes-slice",
        decl: "",
        ty: "list[u8]",
        build: "let mut all: list[u8] = [0];
                for i in 0..n { all = push(all, u8(i % 256)); }
                let xs = all[1..];",
        check: "len(xs) == n && last(xs) == u8((n - 1) % 256)",
        limit: Some(2_000_000),
    },
    Case {
        name: "bytes-concat",
        decl: "",
        ty: "list[u8]",
        build: "let mut all: list[u8] = [];
                for i in 0..n { all = push(all, u8(i % 256)); }
                let xs = concat(all[..n / 2], all[n / 2..]);",
        check: "len(xs) == n && last(xs) == u8((n - 1) % 256)",
        limit: Some(2_000_000),
    },
    Case {
        name: "bytes-tensor",
        decl: "",
        ty: "list[u8]",
        build: "let xs = bytes_to_list(expand(7_u8, n));",
        check: "len(xs) == n && last(xs) == 7",
        limit: Some(2_000_000),
    },
    Case {
        name: "bytes-untyped",
        decl: "fn u(x) -> _ { x }",
        ty: "list[u8]",
        build: "let mut all = u([]);
                for i in 0..n { all = push(all, 7); }
                let xs: list[u8] = all;",
        check: "len(xs) == n && last(xs) == 7",
        limit: Some(2_000_000),
    },
    Case {
        name: "bytes-gained",
        decl: "fn u(x) -> _ { x }",
        ty: "list[_]",
        build: "let mut xs: list[_] = [];
                for i in 0..n { xs = push(xs, u(7)); }
                xs[0] = u8(xs[0]);",
        check: "len(xs) == n && last(xs) == 7",
        limit: Some(2_000_000),
    },
];

// Process counters are observations only. Sample outside the peak window.
// Warm-up also initializes any process-query machinery before the baseline.
#[cfg(windows)]
fn process_bytes() -> Option<i64> {
    let query = format!(
        "(Get-Process -Id {}).PrivateMemorySize64",
        std::process::id()
    );
    let result = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &query])
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    std::str::from_utf8(&result.stdout)
        .ok()?
        .trim()
        .parse()
        .ok()
}

#[cfg(target_os = "linux")]
fn process_bytes() -> Option<i64> {
    let s = std::fs::read_to_string("/proc/self/smaps_rollup").ok()?;
    let kb = |key| {
        s.lines()
            .find_map(|line| line.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse::<i64>()
            .ok()
    };
    Some((kb("Private_Clean:")? + kb("Private_Dirty:")?) * 1024)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn process_bytes() -> Option<i64> {
    None
}

#[derive(Default)]
struct Sample {
    before: usize,
    held: usize,
    peak: usize,
    after: usize,
    process_before: Option<i64>,
    process_held: Option<i64>,
}

// Empty print lines delimit the build and drop. Each marker has identical
// interpreter bookkeeping. The fixed buffer keeps output off the heap.
#[derive(Default)]
struct Probe {
    sample: Sample,
    markers: usize,
    output: [u8; 32],
    used: usize,
    start: usize,
}

impl Write for Probe {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        for &byte in bytes {
            if byte == b'\n' && self.start == self.used {
                match self.markers {
                    0 => {
                        let _ = process_bytes();
                    }
                    3 => {
                        self.sample.process_before = process_bytes();
                        self.sample.before = LIVE.load(SeqCst);
                        PEAK.store(self.sample.before, SeqCst);
                    }
                    4 => {
                        self.sample.held = LIVE.load(SeqCst);
                        self.sample.peak = PEAK.load(SeqCst);
                        self.sample.process_held = process_bytes();
                    }
                    5 => self.sample.after = LIVE.load(SeqCst),
                    _ => {}
                }
                self.markers += 1;
            } else {
                self.output[self.used] = byte;
                self.used += 1;
                if byte == b'\n' {
                    self.start = self.used;
                }
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn measure(case: &Case, n: usize) -> Sample {
    let Case {
        decl,
        ty,
        build,
        check,
        ..
    } = case;
    // Warm the very same functions, including move analysis, type caches
    // and the call stack. The last use moves xs into consume, whose frame
    // drops it. Printing n last keeps the argument live at all three marks.
    let source = format!(
        "{decl}
        fn build(n: i64) -> {ty} {{
            {build}
            xs
        }}
        fn consume(xs: {ty}, n: i64) {{
            print({check});
        }}
        fn sample(n: i64) {{
            print();
            let xs = build(n);
            print();
            consume(xs, n);
            print();
            print(n);
        }}
        fn main() {{
            sample(3);
            sample({n});
        }}"
    );
    let m = efe_ir::lower_source(&source).unwrap_or_else(|| panic!("invalid fixture: {source}"));
    assert!(efe_ir::verify(&m).is_empty());
    let mut probe = Probe::default();
    let stats = efe_interp::run(&m, &mut probe, &efe_interp::Options::default()).unwrap();
    assert_eq!(stats.copies, 0);
    assert_eq!(probe.markers, 6);
    assert_eq!(
        &probe.output[..probe.used],
        format!("true\n3\ntrue\n{n}\n").as_bytes()
    );
    probe.sample
}

// Exercise growth, shrink and release before trusting the counter. Keep
// this in the same test so no other test can perturb a reading.
fn check_counter() {
    let before = LIVE.load(SeqCst);
    PEAK.store(before, SeqCst);
    let mut v = std::hint::black_box(vec![0_u8; 128]);
    assert_eq!(LIVE.load(SeqCst), before + v.capacity());
    v.reserve_exact(512);
    let high = before + v.capacity();
    assert_eq!(LIVE.load(SeqCst), high);
    v.shrink_to_fit();
    assert_eq!(LIVE.load(SeqCst), before + v.capacity());
    assert_eq!(PEAK.load(SeqCst), high);
    drop(v);
    assert_eq!(LIVE.load(SeqCst), before);
}

fn allocation_calls() -> [usize; 3] {
    [
        ALLOCS.load(SeqCst),
        ZEROED.load(SeqCst),
        REALLOCS.load(SeqCst),
    ]
}

#[derive(Default)]
struct TrainingProbe {
    window: [Option<[usize; 3]>; 2],
    output: Vec<u8>,
    line_start: usize,
}

impl Write for TrainingProbe {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        for &byte in bytes {
            let at_blank = byte == b'\n' && self.output.len() == self.line_start;
            if let Some(slot) = self
                .window
                .iter_mut()
                .find(|slot| at_blank && slot.is_none())
            {
                *slot = Some(allocation_calls());
                continue;
            }
            self.output.push(byte);
            if byte == b'\n' {
                self.line_start = self.output.len();
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn training_allocations() {
    // Use the actual quick program, warm 10 steps, then count 100 complete
    // steps. The same empty print at both boundaries adds no net calls.
    let source = include_str!("../../../examples/tiny_transformer.efe");
    let corpus = std::env::var("EFE_FOOTPRINT_CORPUS")
        .expect("point EFE_FOOTPRINT_CORPUS to the absolute Tiny Shakespeare dataset path");
    let point = "    while step < steps && !done {\n";
    assert_eq!(source.matches(point).count(), 1);
    let source = source
        .replace("let QUICK = false;", "let QUICK = true;")
        .replace("data/tinyshakespeare.txt", &efe_lexer::escape(&corpus))
        .replace(
            point,
            &format!("{point}        if step == 10 || step == 110 {{ print(); }}\n"),
        );
    let module = efe_ir::lower_source(&source).expect("instrumented example lowers");
    assert!(efe_ir::verify(&module).is_empty());
    let mut probe = TrainingProbe {
        output: Vec::with_capacity(4096),
        ..Default::default()
    };
    efe_interp::run(&module, &mut probe, &efe_interp::Options::default()).unwrap();
    let [Some(first), Some(last)] = probe.window else {
        panic!("missing training markers")
    };
    let [alloc, zeroed, realloc] = std::array::from_fn(|i| last[i] - first[i]);
    let output = String::from_utf8(probe.output).unwrap();
    assert!(output.contains("trained steps: 300 "), "{output}");
    print!("{output}");
    println!(
        "training steps=100 alloc={alloc} zeroed={zeroed} realloc={realloc} total={}",
        alloc + zeroed + realloc
    );
}

fn run() {
    check_counter();
    let report = std::env::var("EFE_FOOTPRINT_REPORT").ok();
    if report.as_deref() == Some("training") {
        training_allocations();
        return;
    }
    let full = report.is_some() || !cfg!(debug_assertions);
    let n = if full { 1_000_000 } else { 64 };
    let mut ran = false;
    let mut passed = true;
    for case in CASES {
        let selected = match report.as_deref() {
            Some(name) => name == case.name,
            None => case.limit.is_some(),
        };
        if !selected {
            continue;
        }
        ran = true;
        let s = measure(case, n);
        let live = s
            .held
            .checked_sub(s.before)
            .expect("live count fell during build");
        let peak = s.peak.checked_sub(s.before).unwrap();
        let process = match (s.process_before, s.process_held) {
            (Some(a), Some(b)) => (b - a).to_string(),
            _ => "unavailable".to_owned(),
        };
        println!(
            "{} n={n} before={} live={live} peak={peak} after={} process_delta={process}",
            case.name, s.before, s.after
        );
        assert_eq!(
            s.after, s.before,
            "{} leaked or freed baseline storage",
            case.name
        );
        assert!(peak >= live && live > 0);
        if full && report.is_none() {
            let limit = case.limit.unwrap();
            if live > limit {
                eprintln!("{}: {live} live bytes exceed {limit}", case.name);
                passed = false;
            }
        }
    }
    assert!(ran, "unknown EFE_FOOTPRINT_REPORT case");
    assert!(passed, "G3d live allocation limits exceeded");
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "local G3d memory review, run explicitly with --ignored"
)]
fn footprint() {
    let result = std::thread::Builder::new()
        .stack_size(efe_interp::STACK_SIZE)
        .spawn(run)
        .unwrap()
        .join();
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
