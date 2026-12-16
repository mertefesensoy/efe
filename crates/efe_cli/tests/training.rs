//! The CI training test (decision 72): a 2-8-2 MLP written in the language
//! trains with SGD on a generated, deterministic, linearly separable
//! dataset (64 points in 2-D, two classes), read with `load_idx` from IDX
//! files the test writes. Run by the debug `efe` binary, as a user would.
//!
//! Within 200 steps the last printed loss must be at most 10% of the first,
//! and the training accuracy 100%. Measured headroom (Windows, rustc
//! 1.95.0, seeds 0 to 49): the worst ratio was 0.011, 9× under the
//! threshold, and the median 0.0013; every seed reached 100%. The test runs
//! seeds 0 to 4. `exp` and `ln` may differ in the last bit between systems,
//! so it asserts thresholds only, never exact losses.

use std::process::Command;

/// A file in the temporary directory, removed on drop.
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("efe-train-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).expect("write a test file");
        Self(path)
    }

    /// The path, with forward slashes, as a string literal holds it.
    fn literal(&self) -> String {
        self.0.to_str().expect("UTF-8 path").replace('\\', "/")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// 64 points: even ones around (1, 0.5) are class 0, odd ones around
/// (-1, -0.5) class 1, each moved by up to ±0.4 per coordinate (a 64-bit
/// LCG). The line x + y = 0 separates them with a margin of about 1.
fn dataset() -> (Vec<u8>, Vec<u8>) {
    let mut state: u64 = 0x2C3D;
    let mut next = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut points = vec![0, 0, 0x0D, 2];
    points.extend_from_slice(&64u32.to_be_bytes());
    points.extend_from_slice(&2u32.to_be_bytes());
    let mut labels = vec![0, 0, 0x08, 1];
    labels.extend_from_slice(&64u32.to_be_bytes());
    for i in 0..64 {
        let class = i % 2;
        let (bx, by) = if class == 0 { (1.0, 0.5) } else { (-1.0, -0.5) };
        for v in [bx + 0.8 * next() - 0.4, by + 0.8 * next() - 0.4] {
            points.extend_from_slice(&(v as f32).to_be_bytes());
        }
        labels.push(u8::try_from(class).expect("0 or 1"));
    }
    (points, labels)
}

const PROGRAM: &str = r#"layer Mlp {
    param W1: tensor[f32; 2, 8] = normal(2, 8, std: 1.0);
    param b1: tensor[f32; 8] = zeros(8);
    param W2: tensor[f32; 8, 2] = normal(8, 2, std: 0.5);
    param b2: tensor[f32; 2] = zeros(2);

    fn forward(self, x: tensor[f32; N, 2]) -> tensor[f32; N, 2] {
        relu(x @ self.W1 + self.b1) @ self.W2 + self.b2
    }
}

fn train_step(model: Mlp, x: tensor[f32; N, 2], y: tensor[u8; N], lr: f32) -> Mlp {
    let loss = cross_entropy(model.forward(x), y);
    model - lr * grad(loss, wrt: model)
}

fn loss_of(model: Mlp, x: tensor[f32; N, 2], y: tensor[u8; N]) -> f32 {
    cross_entropy(model.forward(x), y)
}

fn main() {
    let x: tensor[f32; 64, 2] = load_idx("POINTS");
    let y: tensor[u8; 64] = load_idx("LABELS");
    let mut model = Mlp();
    for step in 0..200 {
        if step % 50 == 0 {
            print("step", step, loss: loss_of(model, x, y));
        }
        model = train_step(model, x, y, 0.5);
    }
    let hits = argmax(model.forward(x), axis: 1) == i64(y);
    print("final", loss: loss_of(model, x, y), accuracy: mean(f32(hits)));
}
"#;

/// The number after `label` in `out`.
fn number_after(out: &str, label: &str) -> f64 {
    let at = out
        .find(label)
        .unwrap_or_else(|| panic!("no `{label}` in:\n{out}"))
        + label.len();
    out[at..]
        .split_whitespace()
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no number after `{label}` in:\n{out}"))
}

#[test]
fn an_mlp_learns_a_separable_dataset() {
    let (points, labels) = dataset();
    let points = Scratch::new("points-idx2-float", &points);
    let labels = Scratch::new("labels-idx1-ubyte", &labels);
    let program = PROGRAM
        .replace("POINTS", &points.literal())
        .replace("LABELS", &labels.literal());
    let file = Scratch::new("train.efe", program.as_bytes());
    for seed in 0..5 {
        let out = Command::new(env!("CARGO_BIN_EXE_efe"))
            .args(["run", &file.literal(), "--seed", &seed.to_string()])
            .output()
            .expect("run efe");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            out.status.code(),
            Some(0),
            "seed {seed}:\n{stdout}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let first = number_after(&stdout, "step 0 loss:");
        let last = number_after(&stdout, "final loss:");
        let accuracy = number_after(&stdout, "accuracy:");
        assert!(
            last <= 0.1 * first,
            "seed {seed}: the loss fell from {first} to {last}, not to 10% of it\n{stdout}"
        );
        assert!(
            (accuracy - 1.0).abs() < f64::EPSILON,
            "seed {seed}: training accuracy {accuracy}\n{stdout}"
        );
    }
}
