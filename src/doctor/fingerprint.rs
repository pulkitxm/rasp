use std::collections::{HashMap, HashSet};
use std::path::Path;

use sha2::{Digest as _, Sha256};

use crate::diagnostic::Diagnostic;

fn normalize(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct Lines {
    of_line: HashMap<usize, usize>,
    texts: Vec<String>,
}

impl Lines {
    fn read(path: &Path, wanted: &HashSet<usize>) -> Self {
        let mut known = HashMap::from([(String::new(), 0)]);
        let source = crate::engine::read_text(path).unwrap_or_default();
        let of_line = source
            .lines()
            .zip(1..)
            .filter(|(_, number)| wanted.contains(number))
            .map(|(line, number)| {
                let next = known.len();
                (number, *known.entry(normalize(line)).or_insert(next))
            })
            .collect();
        let mut numbered: Vec<(usize, String)> =
            known.into_iter().map(|(text, at)| (at, text)).collect();
        numbered.sort_unstable_by_key(|(at, _)| *at);
        let texts = numbered.into_iter().map(|(_, text)| text).collect();
        Self { of_line, texts }
    }

    fn text(&self, line: usize) -> (usize, &str) {
        let at = self.of_line.get(&line).copied().unwrap_or_default();
        (at, self.texts.get(at).map_or("", String::as_str))
    }
}

fn hashed(rule: &str, path: &str, text: &str, symbol: &str) -> Sha256 {
    let mut hasher = Sha256::new();
    for part in [rule, path, text, symbol] {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    hasher
}

fn digest(mut hasher: Sha256, occurrence: usize) -> String {
    hasher.update(occurrence.to_string().as_bytes());
    let mut hex = crate::output::hex(&hasher.finalize());
    hex.truncate(16);
    hex
}

pub(crate) fn fingerprints(root: &Path, diagnostics: &[Diagnostic]) -> Vec<String> {
    let mut wanted: HashMap<&str, HashSet<usize>> = HashMap::new();
    for diagnostic in diagnostics {
        _ = wanted
            .entry(&diagnostic.path)
            .or_default()
            .insert(diagnostic.line);
    }
    let wanted: Vec<(&str, HashSet<usize>)> = wanted.into_iter().collect();
    let sources: HashMap<&str, Lines> = crate::engine::spread(&wanted, |(path, wanted)| {
        (*path, Lines::read(&root.join(path), wanted))
    })
    .into_iter()
    .collect();
    let mut seen: HashMap<(&str, &str, usize), (Sha256, usize)> = HashMap::new();
    diagnostics
        .iter()
        .map(|diagnostic| {
            let (rule, path) = (diagnostic.rule.as_str(), diagnostic.path.as_str());
            let (at, text) = sources
                .get(path)
                .map_or((0, ""), |lines| lines.text(diagnostic.line));
            let (hasher, occurrence) = seen
                .entry((rule, path, at))
                .or_insert_with(|| (hashed(rule, path, text, ""), 0));
            let fingerprint = digest(hasher.clone(), *occurrence);
            *occurrence += 1;
            fingerprint
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::Severity;

    fn at(line: usize) -> Diagnostic {
        Diagnostic {
            rule: "eslint/no-debugger".into(),
            severity: Severity::Error,
            path: "a.js".into(),
            line,
            column: 1,
            end_line: line,
            end_column: 2,
            message: String::new().into(),
            source: None,
            fixable: false,
            unsafe_fix: false,
        }
    }

    #[test]
    fn fingerprints_survive_moved_lines_and_count_repeats() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("a.js"),
            "debugger;\nlet a = 1;\n  debugger;\n",
        )
        .unwrap();
        let before = fingerprints(dir.path(), &[at(1), at(3)]);
        assert_eq!(before[0].len(), 16);
        assert_ne!(
            before[0], before[1],
            "the second identical line gets the next occurrence index"
        );
        std::fs::write(
            dir.path().join("a.js"),
            "let b = 2;\n\ndebugger;\nlet a = 1;\ndebugger;\n",
        )
        .unwrap();
        let after = fingerprints(dir.path(), &[at(3), at(5)]);
        assert_eq!(before, after);
    }

    #[test]
    fn a_fingerprint_is_the_hash_of_rule_path_line_and_repeat() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("a.js"),
            "\u{feff}let  a;\r\n\r\nlet a;\r\n  \u{e9}\t\u{e9}  ",
        )
        .unwrap();
        let text = crate::engine::read_text(dir.path().join("a.js")).unwrap();
        let lines: Vec<String> = text.lines().map(normalize).collect();
        let mut gone = at(2);
        gone.path = "gone.js".into();
        let mut other = at(1);
        other.rule = "eslint/no-unused-vars".into();
        let found = [
            at(1),
            at(3),
            at(0),
            at(2),
            at(9),
            at(4),
            at(4),
            other,
            gone.clone(),
            gone,
            at(3),
        ];
        let mut seen: Vec<(String, String, String)> = Vec::new();
        let expected: Vec<String> = found
            .iter()
            .map(|d| {
                let text = match (d.path.as_str(), d.line) {
                    ("a.js", 1..) => lines.get(d.line - 1).cloned().unwrap_or_default(),
                    _ => String::new(),
                };
                let key = (d.rule.to_string(), d.path.to_string(), text);
                let repeat = seen.iter().filter(|other| **other == key).count();
                let whole = format!("{}\0{}\0{}\0\0{repeat}", key.0, key.1, key.2);
                seen.push(key);
                crate::output::hex(&Sha256::digest(whole.as_bytes()))
                    .chars()
                    .take(16)
                    .collect()
            })
            .collect();
        assert_eq!(fingerprints(dir.path(), &found), expected);
    }

    #[test]
    fn many_findings_on_one_long_line_are_hashed_once() {
        let input = |count: usize| {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("a.js"), "debugger; ".repeat(10 * count)).unwrap();
            (dir, vec![at(1); count])
        };
        crate::growth::in_a_straight_line("findings", 20_000, input, |(dir, found)| {
            let prints = fingerprints(dir.path(), found);
            let distinct: HashSet<&String> = prints.iter().collect();
            assert_eq!(distinct.len(), found.len());
        });
    }
}
