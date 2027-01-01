//! Only on a throwaway branch: which of many random programs notice a planted fault. No search.
#![cfg(windows)]

mod backend_common;

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use backend_common::native::{Cases, start};
use backend_common::random::{Sample, compile_samples, each, seeds, wide_sample};

static RAN: AtomicU64 = AtomicU64::new(0);

/// stdout, stderr and the status.
type End = (Vec<u8>, Vec<u8>, i32);

fn store() -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("check_c_cache");
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn wanted(cases: &Cases, seed: u64, case: usize) -> End {
    let at = |what: &str| store().join(format!("{seed}.{case}.{what}"));
    if let Ok(status) = std::fs::read_to_string(at("status")) {
        return (std::fs::read(at("out")).unwrap(), std::fs::read(at("err")).unwrap(), status.parse().unwrap());
    }
    let end = start(cases.interpreter(case).stdout(Stdio::piped()).stderr(Stdio::piped())).end();
    std::fs::write(at("out"), &end.stdout).unwrap();
    std::fs::write(at("err"), &end.stderr).unwrap();
    std::fs::write(at("status"), end.status.code().unwrap().to_string()).unwrap();
    (end.stdout, end.stderr, end.status.code().unwrap())
}

#[test]
fn noticed_by() {
    let found = Mutex::new(BTreeMap::new());
    for few in seeds().chunks(4) {
        let samples: Vec<Sample> = few.iter().map(|&seed| wide_sample(seed)).collect();
        let Ok(texts) = catch_unwind(AssertUnwindSafe(|| compile_samples(&samples))) else {
            println!("BREAKS the compiler, seeds {few:?}");
            continue;
        };
        let numbers: Vec<u64> = (0..few.len() as u64).collect();
        each(&numbers, |n| {
            let (sample, text) = (&samples[n as usize], &texts[n as usize]);
            let got = catch_unwind(AssertUnwindSafe(|| look(sample, text)));
            let got = got.unwrap_or_else(|_| Some("BREAKS a check or the assembler".to_owned()));
            if let Some(got) = got {
                found.lock().unwrap().insert(sample.seed, got);
            }
        });
    }
    let found = found.into_inner().unwrap();
    for (seed, how) in &found {
        println!("SEED {seed}: {how}");
    }
    let list: Vec<u64> = found.keys().copied().collect();
    println!("RAN {} cases, each with an end on both sides", RAN.load(Ordering::Relaxed));
    println!("NOTICED by {} of {}: {list:?}", found.len(), seeds().len());
}

fn look(sample: &Sample, text: &str) -> Option<String> {
    let source = |which: &str| sample.files(which);
    let cases = Cases::of(&format!("check{}", sample.seed), text, &source);
    let (mut first, mut all) = (None, 0);
    for (case, what) in sample.cases.iter().enumerate() {
        let want = wanted(&cases, sample.seed, case);
        RAN.fetch_add(1, Ordering::Relaxed);
        let native = start(cases.native(case).stdout(Stdio::piped()).stderr(Stdio::piped()));
        let how = match native.finish(Duration::from_secs(5)) {
            Err(_) => "never ends".to_owned(),
            Ok(o) => {
                let status = o.status.code().unwrap_or(0);
                if (&o.stdout, &o.stderr, status) == (&want.0, &want.1, want.2) {
                    continue;
                }
                format!("status {status:#x} for {:#x}, stdout {}, stderr {}", want.2, o.stdout != want.0, o.stderr != want.1)
            }
        };
        all += 1;
        first.get_or_insert(format!("case {case} {what:?}: {how}"));
        if all > 5 {
            break;
        }
    }
    first.map(|f| format!("{all} cases, first {f}"))
}
