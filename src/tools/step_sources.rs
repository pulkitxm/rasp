use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use rayon::prelude::*;
use regex::Regex;

use super::tidy_sources::compile;

static READS: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"(?:^|[^\w.]|\\n)(?:source\b|\.["']?[ \t])"#));

const SPACE: &str = "\u{0}";

pub(super) fn may_read_others(text: &str) -> bool {
    text.lines().any(|line| READS.is_match(line)) || text.contains(".\\\n")
}

pub(super) fn read_by_steps(root: &Path, workflows: &[PathBuf]) -> Option<BTreeSet<PathBuf>> {
    let mut named = BTreeSet::new();
    let mut queue = workflows.to_vec();
    while let Some(file) = queue.pop() {
        let Ok(bytes) = std::fs::read(&file) else {
            continue;
        };
        let text = joined(&bytes);
        if text.contains("source-path") {
            return None;
        }
        for line in text.lines().filter(|line| READS.is_match(line)) {
            for name in names(line) {
                let path = root.join(name);
                if named.insert(path.clone()) && path.is_file() {
                    queue.push(path);
                }
            }
        }
    }
    Some(named)
}

fn joined(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .replace("\\\n", " ")
        .replace("\\ ", SPACE)
}

pub(super) struct Links<'a>(HashMap<&'a str, Vec<&'a String>>);

impl<'a> Links<'a> {
    pub(super) fn read(root: &Path, scripts: &'a [String]) -> Self {
        let mut named: HashMap<&str, Vec<&String>> = HashMap::new();
        for script in scripts {
            let name = script.rsplit('/').next().unwrap_or(script);
            named.entry(name).or_default().push(script);
        }
        let reads = |script: &'a String| {
            let text = joined(&std::fs::read(root.join(script)).unwrap_or_default());
            let lines = text.lines().filter(|line| READS.is_match(line));
            let read: BTreeSet<&String> = lines
                .flat_map(|line| line.split(['"', '\'']).chain(line.split(is_divider)))
                .map(|word| tail(&word.replace(SPACE, " ")))
                .flat_map(|tail| {
                    let name = tail.rsplit('/').next().unwrap_or(&tail);
                    let alike = named.get(name).into_iter().flatten().copied();
                    alike
                        .filter(|script| Path::new(script).ends_with(&tail))
                        .collect::<Vec<_>>()
                })
                .collect();
            (!read.is_empty()).then(|| (script.as_str(), Vec::from_iter(read)))
        };
        Self(scripts.par_iter().filter_map(reads).collect())
    }

    pub(super) fn beside(&self, chunk: &[String]) -> BTreeSet<String> {
        let own: BTreeSet<&String> = chunk.iter().collect();
        let mut beside = BTreeSet::new();
        let mut queue: Vec<&str> = chunk.iter().map(String::as_str).collect();
        while let Some(script) = queue.pop() {
            for read in self.0.get(script).into_iter().flatten() {
                if !own.contains(read) && beside.insert((*read).clone()) {
                    queue.push(read);
                }
            }
        }
        beside
    }
}

fn is_divider(c: char) -> bool {
    c.is_whitespace() || "\"'`;&|()<>={}".contains(c)
}

fn tail(word: &str) -> String {
    let parts = word.rsplit('/');
    let mut kept: Vec<&str> = parts
        .take_while(|part| !matches!(*part, "" | "." | "..") && !part.contains('$'))
        .collect();
    kept.reverse();
    kept.join("/")
}

fn names(line: &str) -> BTreeSet<String> {
    let words = line.split(is_divider);
    let quoted = line.split(['"', '\'']);
    words
        .chain(quoted)
        .map(|word| word.replace(SPACE, " "))
        .flat_map(|word| {
            let shorter: Vec<String> = word
                .match_indices('/')
                .filter_map(|(at, _)| Some(word.get(at + 1..)?.to_owned()))
                .collect();
            std::iter::once(word).chain(shorter)
        })
        .filter(|name| !name.is_empty())
        .collect()
}

pub(super) fn options_read_others(options: &str) -> bool {
    options.split_whitespace().any(|word| {
        word.strip_prefix("--").map_or_else(
            || word.starts_with('-') && word.contains(['x', 'P']),
            |long| {
                let name = long.split('=').next().unwrap_or(long);
                !name.is_empty()
                    && ["external-sources", "rcfile", "source-path"]
                        .iter()
                        .any(|option| option.starts_with(name))
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{Links, may_read_others, options_read_others, read_by_steps};

    #[test]
    fn every_way_a_step_names_a_script_is_seen() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("ci/my dir")).unwrap();
        for name in ["ci/env.sh", "ci/my dir/env.sh"] {
            std::fs::write(root.join(name), "a=1\n").unwrap();
        }
        let file = root.join("w.yml");
        for (text, name) in [
            ("run: . ./ci/env.sh", "./ci/env.sh"),
            ("run: source ci/env.sh", "ci/env.sh"),
            ("run: \"set -e\\n. ./ci/env.sh\"", "./ci/env.sh"),
            ("run: |\n  x && . \\\r\n    ci/env.sh\r\n", "ci/env.sh"),
            ("  . \"$GITHUB_WORKSPACE/ci/env.sh\"", "ci/env.sh"),
            ("  . \"${DIR}/ci/env.sh\"", "ci/env.sh"),
            ("  . \"$(dirname \"$0\")/ci/env.sh\"", "ci/env.sh"),
            ("  # shellcheck source=ci/env.sh\n  . \"$X\"", "ci/env.sh"),
            ("  . \"ci/my dir/env.sh\"", "ci/my dir/env.sh"),
            ("  . ci/my\\ dir/env.sh", "ci/my dir/env.sh"),
            ("  . ci/later.sh", "ci/later.sh"),
        ] {
            std::fs::write(&file, text).unwrap();
            let found = read_by_steps(root, std::slice::from_ref(&file)).unwrap();
            assert!(found.contains(&root.join(name)), "{text}: {found:?}");
        }
        std::fs::write(&file, "- run: ./ci/env.sh v1.2 a.b\n").unwrap();
        let found = read_by_steps(root, std::slice::from_ref(&file)).unwrap();
        assert!(found.is_empty(), "{found:?}");
        std::fs::write(&file, "# shellcheck source-path=ci\n. env.sh\n").unwrap();
        assert!(read_by_steps(root, &[file]).is_none());
    }

    #[test]
    fn a_script_read_by_a_script_of_a_step_is_seen() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("w.yml"), "run: . ./a.sh\n").unwrap();
        std::fs::write(root.join("a.sh"), ". ./b.sh\n").unwrap();
        std::fs::write(root.join("b.sh"), ". ./a.sh\n. ./c.sh\n").unwrap();
        let found = read_by_steps(root, &[root.join("w.yml")]).unwrap();
        for name in ["./a.sh", "./b.sh", "./c.sh"] {
            assert!(found.contains(&root.join(name)), "{name}: {found:?}");
        }
    }

    #[test]
    fn scripts_are_linked_by_the_end_of_the_path_they_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let scripts = ["a/lib.sh", "b/lib.sh", "b/my env.sh", "c/lib.sh", "run.sh"];
        for script in &scripts[..4] {
            std::fs::create_dir_all(root.join(script).parent().unwrap()).unwrap();
            std::fs::write(root.join(script), "x=1\n").unwrap();
        }
        std::fs::write(root.join("a/lib.sh"), "\\. \"$D/my env.sh\"\n").unwrap();
        let scripts = scripts.map(str::to_owned);
        for (text, expected) in [
            (". ./a/lib.sh", &["a/lib.sh", "b/my env.sh"][..]),
            (". ../x//b/lib.sh", &["b/lib.sh"]),
            (". \"$D/c/lib.sh\"", &["c/lib.sh"]),
            (". ${D}/c/lib.sh", &["c/lib.sh"]),
            (". \"$(pwd)/b/lib.sh\"\r\n", &["b/lib.sh"]),
            (". b/my\\ env.sh", &["b/my env.sh"]),
            ("# shellcheck source=c/lib.sh\n. $X", &["c/lib.sh"]),
            (
                ". ../lib.sh",
                &["a/lib.sh", "b/lib.sh", "b/my env.sh", "c/lib.sh"],
            ),
            ("./a/lib.sh", &[]),
        ] {
            std::fs::write(root.join("run.sh"), text).unwrap();
            let links = Links::read(root, &scripts);
            let beside = links.beside(&scripts[4..]);
            assert_eq!(Vec::from_iter(beside), expected, "{text}");
        }
    }

    #[test]
    fn a_script_without_a_source_command_reads_no_other() {
        for text in [
            ". ./a.sh",
            "x; . a",
            "\\. \"$NVM_DIR/nvm.sh\"",
            "command . a",
            "'.' a",
            "\tsource a",
            "# shellcheck source=a",
            ".\\\n a",
        ] {
            assert!(may_read_others(text), "{text:?}");
        }
        for text in ["", "echo a.b", "./a.sh --x", "ls ..", "cd ../a"] {
            assert!(!may_read_others(text), "{text:?}");
        }
    }

    #[test]
    fn options_that_read_other_files_are_told_apart() {
        for options in [
            "-x",
            "-ax",
            "-e SC1091 --external-sources",
            "--ext",
            "--rcfile=a",
            "--rcfile a",
            "-P lib",
        ] {
            assert!(options_read_others(options), "{options}");
        }
        for options in ["", "-e SC2034", "--severity=error", "-s bash", "--"] {
            assert!(!options_read_others(options), "{options}");
        }
    }
}
