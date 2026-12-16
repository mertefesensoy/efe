//! `load_idx` (decision 58): every IDX element type, the check against the
//! `let` annotation, and each error. The files are written by the test, in
//! the system's temporary directory, and named by absolute paths with
//! forward slashes (which every system accepts), so the test never changes
//! the process's current directory.

mod common;

use common::{error, run};

/// A file in the temporary directory holding `bytes`, removed on drop.
struct File(std::path::PathBuf);

impl File {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("efe-idx-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).expect("write a test file");
        Self(path)
    }

    /// The path as a string literal can hold it.
    fn path(&self) -> String {
        self.0.to_str().expect("UTF-8 path").replace('\\', "/")
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// An IDX file: the header for `code` and `shape`, then `body`.
fn idx(code: u8, shape: &[u32], body: &[u8]) -> Vec<u8> {
    let mut b = vec![0, 0, code, u8::try_from(shape.len()).expect("rank")];
    for s in shape {
        b.extend_from_slice(&s.to_be_bytes());
    }
    b.extend_from_slice(body);
    b
}

fn load(path: &str, annotation: &str) -> String {
    format!("fn main() {{\n    let x{annotation} = load_idx(\"{path}\");\n    print(x);\n}}\n")
}

#[test]
fn every_element_type_reads_big_endian() {
    let u8s = File::new("u8", &idx(0x08, &[2, 3], &[0, 1, 2, 253, 254, 255]));
    let i8s = File::new("i8", &idx(0x09, &[3], &[0x80, 0xFF, 0x7F]));
    let i16s: Vec<u8> = [-300i16, 7, 32767]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect();
    let i16s = File::new("i16", &idx(0x0B, &[3], &i16s));
    let i32s: Vec<u8> = [-70000i32, 2_000_000_000]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect();
    let i32s = File::new("i32", &idx(0x0C, &[2], &i32s));
    let f32s: Vec<u8> = [0.5f32, -2.25, 1e-3]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect();
    let f32s = File::new("f32", &idx(0x0D, &[3], &f32s));
    let f64s: Vec<u8> = [0.1f64, -1e300]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect();
    let f64s = File::new("f64", &idx(0x0E, &[1, 2], &f64s));
    assert_eq!(
        run(&load(&u8s.path(), ": tensor[u8; 2, 3]")),
        "[[0, 1, 2], [253, 254, 255]]\n"
    );
    assert_eq!(
        run(&load(&i8s.path(), ": tensor[i8; 3]")),
        "[-128, -1, 127]\n"
    );
    assert_eq!(
        run(&load(&i16s.path(), ": tensor[i16; 3]")),
        "[-300, 7, 32767]\n"
    );
    assert_eq!(
        run(&load(&i32s.path(), ": tensor[i32; 2]")),
        "[-70000, 2000000000]\n"
    );
    assert_eq!(
        run(&load(&f32s.path(), ": tensor[f32; 3]")),
        "[0.5, -2.25, 0.001]\n"
    );
    assert_eq!(
        run(&load(&f64s.path(), ": tensor[f64; 1, 2]")),
        "[[0.1, -1e300]]\n"
    );
    // Unannotated, the value keeps what the file says (gradual).
    assert_eq!(run(&load(&i16s.path(), "")), "[-300, 7, 32767]\n");
    // A size variable in the annotation binds to the file's size.
    let src = format!(
        "fn count(x: tensor[u8; N, 3]) -> i64 {{\n    N\n}}\n\nfn main() {{\n    let x: tensor[u8; _, 3] = load_idx(\"{}\");\n    print(count(x));\n}}\n",
        u8s.path()
    );
    assert_eq!(run(&src), "2\n");
}

#[test]
fn the_annotation_is_checked_when_the_file_is_read() {
    let f = File::new("ann", &idx(0x08, &[2, 3], &[1, 2, 3, 4, 5, 6]));
    let e = error(&load(&f.path(), ": tensor[u8; 6]"));
    let lines: Vec<&str> = e.lines().collect();
    assert_eq!(
        lines[0],
        "runtime error: the data `load_idx` read should be `tensor[u8; 6]`, but it is `tensor[u8; 2, 3]`"
    );
    assert_eq!(lines[1], " --> t.efe:2:5");
    assert_eq!(
        lines.last(),
        Some(
            &"  = help: annotate what the file holds, then convert or reshape it, as in `let x: tensor[u8; 60000, 28, 28] = load_idx(…);` and then `reshape(x, 60000, 784)`"
        )
    );
    let e = error(&load(&f.path(), ": tensor[f32; 2, 3]"));
    assert!(
        e.starts_with("runtime error: the data `load_idx` read should be `tensor[f32; 2, 3]`, but it is `tensor[u8; 2, 3]`\n"),
        "{e}"
    );
}

#[test]
fn each_bad_file_is_a_clear_error() {
    let first = |src: String| error(&src).lines().next().unwrap_or("").to_owned();
    let dir = std::env::temp_dir();
    let missing = dir
        .join(format!("efe-idx-{}-missing", std::process::id()))
        .to_str()
        .expect("UTF-8")
        .replace('\\', "/");
    assert_eq!(
        first(load(&missing, "")),
        format!("runtime error: `load_idx` can't find `{missing}`")
    );
    let e = error(&load(&missing, ""));
    assert!(e.contains("  = help: a path is relative to the directory `efe run` runs in; the README shows how to download MNIST into `data/`\n"), "{e}");
    // A `.gz` path is refused whether or not the file exists.
    assert_eq!(
        first(load("data/train-images-idx3-ubyte.gz", "")),
        "runtime error: `load_idx` reads uncompressed IDX files, and `data/train-images-idx3-ubyte.gz` is gzip-compressed"
    );
    let bad = File::new("magic", &[1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(
        first(load(&bad.path(), "")),
        format!(
            "runtime error: `{}` isn't an IDX file: its magic number is 0x01020304",
            bad.path()
        )
    );
    let gz = File::new("gzip", &[0x1F, 0x8B, 8, 0, 0, 0, 0, 0]);
    let e = error(&load(&gz.path(), ""));
    assert!(
        e.contains("  = help: it is gzip-compressed: decompress it first (the README shows how)\n"),
        "{e}"
    );
    let code = File::new("code", &idx(0x0A, &[1], &[0]));
    assert!(first(load(&code.path(), "")).ends_with("its magic number is 0x00000A01"));
    let short = File::new("short", &idx(0x08, &[2, 3], &[1, 2, 3, 4]));
    assert_eq!(
        first(load(&short.path(), "")),
        format!(
            "runtime error: `{}` is truncated: its header says [2, 3] elements of 1 byte each, 18 bytes in all, but it has 16",
            short.path()
        )
    );
    let header = File::new("header", &[0, 0, 8, 3, 0, 0, 0, 2]);
    assert_eq!(
        first(load(&header.path(), "")),
        format!(
            "runtime error: `{}` is truncated: it ends inside the sizes of its 3 dimensions, after 8 bytes",
            header.path()
        )
    );
    let tiny = File::new("tiny", &[0, 0]);
    assert_eq!(
        first(load(&tiny.path(), "")),
        format!(
            "runtime error: `{}` is truncated: it has 2 bytes, too few for an IDX header",
            tiny.path()
        )
    );
    let long = File::new("long", &idx(0x08, &[2], &[1, 2, 3]));
    assert_eq!(
        first(load(&long.path(), "")),
        format!(
            "runtime error: `{}` has 1 byte more than the [2] elements its header says",
            long.path()
        )
    );
    // A header that asks for more than any machine holds is refused before
    // anything is allocated.
    let huge = File::new("huge", &idx(0x0E, &[65536, 65536, 65536, 65536], &[]));
    assert!(first(load(&huge.path(), "")).contains("multiply past what this machine can count"));
}
