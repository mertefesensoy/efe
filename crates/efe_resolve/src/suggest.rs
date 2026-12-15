//! "Did you mean …?": the closest known name to a misspelt one.

/// Picks the candidate closest to `name`, or `None` if none is close enough.
///
/// - **Distance** is the Levenshtein edit distance over chars (insertions,
///   deletions and substitutions each cost 1), so `Wq` → `W_q` is 1 and `θ` counts
///   as one char.
/// - **Close enough** means a distance of at most `max(len, 3) / 3`, where `len`
///   is `name`'s length in chars: rustc's rule. So names of two to five chars
///   allow 1 edit, six to eight allow 2, and so on.
/// - **One-char names** allow no edits. Every other single letter is one edit
///   away, and one-letter names (`B`, `N`, `x`) are idiomatic, so "did you mean
///   `D`?" for `N` would be noise.
/// - **Case.** A candidate that differs only in letter case always qualifies.
/// - **Ties** go to the earliest candidate, so callers list candidates by
///   preference (innermost scope first, then outer scopes, then items in source
///   order, then built-ins). That keeps the hint deterministic.
pub(crate) fn closest<'c>(
    name: &str,
    candidates: impl IntoIterator<Item = &'c str>,
) -> Option<&'c str> {
    let len = name.chars().count();
    let limit = if len < 2 { 0 } else { len.max(3) / 3 };
    let lower = name.to_lowercase();
    let mut best: Option<(usize, &'c str)> = None;
    for candidate in candidates {
        if candidate == name {
            continue;
        }
        let distance = if candidate.to_lowercase() == lower {
            0
        } else {
            levenshtein(name, candidate)
        };
        if distance > limit {
            continue;
        }
        if best.is_none_or(|(d, _)| distance < d) {
            best = Some((distance, candidate));
        }
    }
    best.map(|(_, candidate)| candidate)
}

/// Levenshtein distance over chars, with two rows of `O(len(b))` memory.
fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, ca) in a.chars().enumerate() {
        cur[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let substitute = prev[j] + usize::from(ca != cb);
            cur[j + 1] = substitute.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_distance() {
        assert_eq!(levenshtein("Wq", "W_q"), 1);
        assert_eq!(levenshtein("softmx", "softmax"), 1);
        assert_eq!(levenshtein("kitten", "sitting"), 3);
        assert_eq!(levenshtein("θ", "θ₁"), 1, "chars, not bytes");
        assert_eq!(levenshtein("", "abc"), 3);
    }

    #[test]
    fn picks_the_closest_within_the_limit() {
        assert_eq!(closest("Wq", ["W_k", "W_q", "Wv"]), Some("W_q"));
        assert_eq!(closest("softmx", ["sigmoid", "softmax"]), Some("softmax"));
        assert_eq!(closest("config", ["Config"]), Some("Config"), "case only");
        assert_eq!(closest("totally_different", ["x", "y"]), None);
        assert_eq!(
            closest("x", ["x"]),
            None,
            "the name itself is never suggested"
        );
        assert_eq!(
            closest("N", ["D", "B"]),
            None,
            "no edits for one-char names"
        );
        assert_eq!(closest("n", ["N"]), Some("N"), "but case still counts");
    }

    #[test]
    fn ties_go_to_the_first_candidate() {
        assert_eq!(closest("ab", ["ax", "ay"]), Some("ax"));
        assert_eq!(closest("ab", ["ay", "ax"]), Some("ay"));
    }
}
