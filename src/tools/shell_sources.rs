use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use rasp_ci::shell::Script;
use regex::Regex;

const MAX_FILES: usize = 256;

#[expect(
    clippy::expect_used,
    reason = "the patterns are constants exercised by the tests"
)]
fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("the pattern compiles")
}

static SOURCING: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?m)(?:^|[\s;&|({`!])(?:source|\.)[ \t\\](?:\\\r?\n|[^\n])*|\bsource(?:-path)?=[^\n]*",
    )
});
static PATH: LazyLock<Regex> = LazyLock::new(|| pattern(r"[^\s\x22'`;&|(){}<>$=]+"));

fn named(root: &Path, text: &str, found: &mut BTreeSet<PathBuf>) {
    for line in SOURCING.find_iter(text) {
        for word in PATH.find_iter(line.as_str()) {
            let word = word.as_str();
            for path in [word, word.trim_start_matches('/')] {
                if path
                    .chars()
                    .any(|character| !matches!(character, '.' | '/'))
                {
                    _ = found.insert(root.join(path));
                }
            }
        }
    }
}

pub(super) fn sourced(root: &Path, scripts: &[Script]) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    for script in scripts {
        named(root, &script.text, &mut found);
    }
    let mut read = BTreeSet::new();
    while read.len() < MAX_FILES
        && let Some(path) = found.difference(&read).next().cloned()
    {
        if let Ok(text) = std::fs::read_to_string(&path) {
            named(root, &text, &mut found);
        }
        _ = read.insert(path);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<String> {
        let mut found = BTreeSet::new();
        named(Path::new("/r"), text, &mut found);
        found
            .iter()
            .map(|path| path.display().to_string())
            .collect()
    }

    #[test]
    fn sourced_files_are_named() {
        assert_eq!(found("echo a.sh; make"), Vec::<String>::new());
        for text in [
            ". ./lib/a.sh",
            "cd x && source lib/a.sh",
            "if . 'lib/a.sh'; then :; fi",
            ". \\\n  lib/a.sh",
            "# shellcheck source=lib/a.sh",
            ". \"$(dirname \"$0\")/lib/a.sh\"",
            "source \"${DIR}/lib/a.sh\"",
        ] {
            assert!(
                found(text)
                    .iter()
                    .any(|path| path.replace("/./", "/") == "/r/lib/a.sh"),
                "{text}: {:?}",
                found(text)
            );
        }
    }

    #[test]
    fn sourced_files_are_followed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.sh"), ". b.sh\n").unwrap();
        std::fs::write(dir.path().join("b.sh"), ". a.sh\n. c.sh\n").unwrap();
        let script = Script {
            text: ". a.sh".into(),
            dialect: None,
            excluded: &[],
        };
        let names: Vec<_> = sourced(dir.path(), &[script])
            .into_iter()
            .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
            .collect();
        assert_eq!(names, ["a.sh", "b.sh", "c.sh"]);
    }
}
