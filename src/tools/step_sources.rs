use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize as _;
use serde_yaml_ng::Value as Yaml;

use super::tidy_sources::compile;

static READS: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"(?:^|[^\w.]|\\n)(?:source\b|\.["']?[ \t])"#));

const SPACE: &str = "\u{0}";

pub(super) fn may_read_others(text: &str) -> bool {
    text.lines().any(|line| READS.is_match(line)) || text.contains(".\\\n")
}

pub(super) fn read_by_steps(root: &Path, workflows: &[PathBuf]) -> Option<BTreeSet<PathBuf>> {
    let mut named = BTreeSet::new();
    let mut queue: Vec<String> = workflows.iter().filter_map(|file| read(file)).collect();
    let steps: Vec<String> = queue.iter().flat_map(|text| scalars(text)).collect();
    queue.extend(steps);
    while let Some(text) = queue.pop() {
        if text.contains("source-path") {
            return None;
        }
        for name in reading_lines(&joined(&text)).flat_map(names).flatten() {
            let path = root.join(name);
            if named.insert(path.clone()) && path.is_file() {
                queue.extend(read(&path));
            }
        }
    }
    Some(named)
}

fn read(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn scalars(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for document in serde_yaml_ng::Deserializer::from_str(text) {
        let Ok(document) = Yaml::deserialize(document) else {
            break;
        };
        let mut queue = vec![document];
        while let Some(value) = queue.pop() {
            match value {
                Yaml::String(text) => found.push(text),
                Yaml::Sequence(values) => queue.extend(values),
                Yaml::Mapping(entries) => queue.extend(entries.into_iter().map(|(_, value)| value)),
                _ => {}
            }
        }
    }
    found
}

fn joined(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace("\\\n", "")
        .replace("\\ ", SPACE)
}

fn reading_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| READS.is_match(line))
}

const ALIKE: usize = 64;

pub(super) struct Links<'a>(HashMap<&'a str, Vec<&'a String>>);

impl<'a> Links<'a> {
    pub(super) fn read(root: &Path, scripts: &'a [String]) -> Self {
        let mut named: HashMap<&str, Vec<&String>> = HashMap::new();
        for script in scripts {
            let name = script.rsplit('/').next().unwrap_or(script);
            named.entry(name).or_default().push(script);
        }
        let reads = |script: &'a String| {
            let text = joined(&read(&root.join(script)).unwrap_or_default());
            let found: BTreeSet<&String> = reading_lines(&text)
                .flat_map(names)
                .flat_map(|ends| {
                    let mut ends = ends.iter().map(|end| alike(&named, script, end));
                    ends.find(|found| !found.is_empty()).unwrap_or_default()
                })
                .collect();
            (!found.is_empty()).then(|| (script.as_str(), Vec::from_iter(found)))
        };
        Self(scripts.par_iter().filter_map(reads).collect())
    }

    pub(super) fn beside(&self, chunk: &[String]) -> Vec<String> {
        let own: BTreeSet<&String> = chunk.iter().collect();
        let mut seen = BTreeSet::new();
        let mut beside = Vec::new();
        let mut queue: VecDeque<&str> = chunk.iter().map(String::as_str).collect();
        while let Some(script) = queue.pop_front() {
            for read in self.0.get(script).into_iter().flatten().copied() {
                if !own.contains(read) && seen.insert(read) {
                    beside.push(read.clone());
                    queue.push_back(read);
                }
            }
        }
        beside
    }
}

fn alike<'a>(named: &HashMap<&str, Vec<&'a String>>, script: &str, end: &str) -> Vec<&'a String> {
    let end = end.trim_start_matches("./");
    let name = end.rsplit('/').next().unwrap_or(end);
    let mut found: Vec<&String> = named
        .get(name)
        .into_iter()
        .flatten()
        .copied()
        .filter(|path| Path::new(path).ends_with(end))
        .collect();
    if found.len() > ALIKE {
        let shared = |path: &str| {
            let (path, own) = (Path::new(path).components(), Path::new(script).components());
            path.zip(own)
                .take_while(|(one, other)| one == other)
                .count()
        };
        let most = found.iter().map(|path| shared(path)).max();
        found.retain(|path| *path == end || Some(shared(path)) == most);
    }
    found
}

fn names(line: &str) -> Vec<Vec<String>> {
    let bare = line.replace(['"', '\'', '\\'], "");
    let ends_command = |c: char| ";&|)}".contains(c);
    let divided = |c: char| c.is_whitespace() || "\"'`;&|()<>={}".contains(c);
    let loose = bare
        .split_whitespace()
        .map(|word| word.trim_end_matches(ends_command));
    let words: BTreeSet<String> = line
        .split(divided)
        .chain(line.split(['"', '\'']))
        .chain(line.split('"'))
        .chain(line.split('\''))
        .chain(bare.split(divided))
        .chain(loose)
        .map(|word| word.replace(SPACE, " ").trim().to_owned())
        .collect();
    words
        .into_iter()
        .map(|word| {
            let shorter = word.match_indices(['/', '=']);
            let shorter = shorter.filter_map(|(at, _)| Some(word.get(at + 1..)?.to_owned()));
            let ends: Vec<String> = shorter.filter(|end| !end.is_empty()).collect();
            let whole = Some(word).filter(|word| !word.is_empty());
            whole.into_iter().chain(ends).collect()
        })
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
            ("run: \". ./ci/env.sh\\necho $port\"", "./ci/env.sh"),
            ("run: \". \\\"./ci/env.sh\\\"; echo\"", "./ci/env.sh"),
            ("run: \"\\x2e ./ci/env.sh\"", "./ci/env.sh"),
            ("run: >\n  true &&\n  source\n  ci/env.sh", "ci/env.sh"),
            ("  . ./ci/\"env\".sh", "./ci/env.sh"),
            ("  . ci/env\\.sh", "ci/env.sh"),
            ("  { . ci/env.sh; }", "ci/env.sh"),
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
        let scripts = [
            "a/lib.sh",
            "b/lib.sh",
            "b/my env.sh",
            "c/lib.sh",
            "it's.sh",
            "x=y.sh",
            "a&b(c).sh",
            "run.sh",
        ];
        for script in &scripts[..7] {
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
            (". \"$(dirname \"$0\")/../b/my env.sh\"", &["b/my env.sh"]),
            (". \"./it's.sh\"", &["it's.sh"]),
            (". ./x=y.sh", &["x=y.sh"]),
            ("# shellcheck source=x=y.sh\n. $X", &["x=y.sh"]),
            (". ./a\\&b\\(c\\).sh", &["a&b(c).sh"]),
            (". ./\"x=\"'y'.sh", &["x=y.sh"]),
            (". ./c/li\\\nb.sh", &["c/lib.sh"]),
        ] {
            std::fs::write(root.join("run.sh"), text).unwrap();
            let links = Links::read(root, &scripts);
            let mut beside = links.beside(&scripts[7..]);
            beside.sort();
            assert_eq!(beside, expected, "{text}");
        }
    }

    #[test]
    fn of_many_scripts_with_one_name_the_nearest_is_linked() {
        let dir = tempfile::tempdir().unwrap();
        let mut scripts: Vec<String> = (0..90).map(|at| format!("p{at}/lib.sh")).collect();
        scripts.extend(["lib.sh".to_owned(), "p7/sub/run.sh".to_owned()]);
        std::fs::create_dir_all(dir.path().join("p7/sub")).unwrap();
        std::fs::write(dir.path().join("p7/sub/run.sh"), ". ../lib.sh\n").unwrap();
        let links = Links::read(dir.path(), &scripts);
        assert_eq!(links.beside(&scripts[91..]), ["lib.sh", "p7/lib.sh"]);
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
