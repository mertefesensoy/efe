//! Only on a throwaway branch: what the random programs have, and what of it runs.

mod backend_common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use backend_common::random::{each, seeds, wide_sample};

#[test]
fn hashes() {
    let all = Mutex::new(BTreeMap::new());
    each(&seeds(), |seed| {
        all.lock().unwrap().insert(seed, wide_sample(seed).hash());
    });
    for (seed, hash) in all.into_inner().unwrap() {
        println!("HASH {seed} {hash:016x}");
    }
}

/// A message without its numbers.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    for c in text.chars() {
        let digit = c.is_ascii_digit() && !before.is_ascii_alphabetic() && !(before == 'N' && false);
        if digit {
            if before != '#' {
                out.push('#');
            }
            before = '#';
        } else if before == '#' && (c == '.' || c.is_ascii_digit()) {
        } else {
            out.push(c);
            before = c;
        }
    }
    out
}

#[derive(Default, Clone)]
struct Count {
    has: BTreeSet<u64>,
    first: BTreeSet<u64>,
    any: BTreeSet<u64>,
    cases: u64,
    hits: u64,
}

#[test]
fn counts() {
    let all: Mutex<BTreeMap<String, Count>> = Mutex::new(BTreeMap::new());
    let ends: Mutex<BTreeMap<String, (BTreeSet<u64>, u64)>> = Mutex::new(BTreeMap::new());
    let total = Mutex::new((0_u64, 0_u64, 0_u64));
    each(&seeds(), |seed| {
        let (forms, cases) = wide_sample(seed).probe();
        let mut all = all.lock().unwrap();
        for f in forms {
            all.entry(f).or_default().has.insert(seed);
        }
        for (n, (hits, end, out)) in cases.iter().enumerate() {
            for (key, k) in hits {
                let c = all.entry(key.clone()).or_default();
                if n == 0 {
                    c.first.insert(seed);
                }
                c.any.insert(seed);
                c.cases += 1;
                c.hits += k;
            }
            let mut t = total.lock().unwrap();
            t.0 += 1;
            t.1 += u64::from(end.is_empty());
            t.2 += u64::from(*out == 0);
            drop(t);
            let mut ends = ends.lock().unwrap();
            let e = ends.entry(plain(end.lines().next().unwrap_or(""))).or_default();
            e.0.insert(seed);
            e.1 += 1;
        }
    });
    let t = total.into_inner().unwrap();
    println!("TOTAL seeds {} cases {} fine {} without output {}", seeds().len(), t.0, t.1, t.2);
    for (k, c) in all.into_inner().unwrap() {
        println!("COUNT\t{k}\t{}\t{}\t{}\t{}\t{}", c.has.len(), c.first.len(), c.any.len(), c.cases, c.hits);
    }
    for (k, (s, n)) in ends.into_inner().unwrap() {
        println!("END\t{k}\t{}\t{n}", s.len());
    }
}
