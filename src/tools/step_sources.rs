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

const SPACE: char = '\u{0}';

const QUOTE: char = '\u{1}';

const DOUBLE: char = '\u{2}';

const LONGEST_PATH: usize = 4096;

const LARGEST_SCRIPT: u64 = 16 * 1024 * 1024;

const MOST_NAMES: usize = 20_000;

pub(super) fn may_read_others(text: &str) -> bool {
    text.lines().any(|line| READS.is_match(line)) || text.contains(".\\\n")
}

pub(super) fn read_by_steps(root: &Path, workflows: &[PathBuf]) -> Option<BTreeSet<PathBuf>> {
    let mut named = BTreeSet::new();
    let mut queue = Vec::new();
    for text in workflows.iter().filter_map(|file| read(file)) {
        queue.extend(scalars(&text)?);
        queue.push(text);
    }
    while let Some(text) = queue.pop() {
        if text.contains("source-path") {
            return None;
        }
        for word in reading_lines(&joined(&text)).flat_map(words) {
            for end in ends(&word) {
                let path = root.join(end);
                if !named.insert(path.clone()) {
                    continue;
                }
                let script = std::fs::metadata(&path)
                    .ok()
                    .filter(std::fs::Metadata::is_file);
                if named.len() > MOST_NAMES
                    || script
                        .as_ref()
                        .is_some_and(|script| script.len() > LARGEST_SCRIPT)
                {
                    return None;
                }
                queue.extend(script.and_then(|_| read(&path)));
            }
        }
    }
    Some(named)
}

fn read(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn scalars(text: &str) -> Option<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut found = Vec::new();
    for document in serde_yaml_ng::Deserializer::from_str(text) {
        let mut queue = vec![Yaml::deserialize(document).ok()?];
        while let Some(value) = queue.pop() {
            match value {
                Yaml::String(text) => found.push(text),
                Yaml::Sequence(values) => queue.extend(values),
                Yaml::Mapping(entries) => queue.extend(entries.into_iter().map(|(_, value)| value)),
                Yaml::Tagged(tagged) => queue.push(tagged.value),
                _ => {}
            }
        }
    }
    Some(found)
}

fn joined(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace("\\\n", "")
        .replace("\\ ", &SPACE.to_string())
}

fn reading_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| READS.is_match(line))
}

const ALIKE: usize = 64;

struct Index<'a>(HashMap<&'a str, Vec<&'a String>>);

impl<'a> Index<'a> {
    fn new(scripts: &'a [String]) -> Self {
        let mut sorted: Vec<&String> = scripts.iter().collect();
        sorted.sort();
        let mut by_end: HashMap<&str, Vec<&String>> = HashMap::new();
        for script in sorted {
            let starts = script.match_indices('/').map(|(at, _)| at + 1);
            for end in std::iter::once(0).chain(starts) {
                let end = script.get(end..).unwrap_or(script);
                by_end.entry(end).or_default().push(script);
            }
        }
        Self(by_end)
    }

    fn whole(&self, path: &str) -> Option<&'a String> {
        let found = self.0.get(path)?;
        let at = found.binary_search_by(|script| script.as_str().cmp(path));
        found.get(at.ok()?).copied()
    }

    fn alike(&self, script: &str, word: &str) -> Vec<&'a String> {
        let name = word.rsplit('/').next().unwrap_or(word);
        if !ends(name).any(|name| self.0.contains_key(name)) {
            return Vec::new();
        }
        let Some(found) = ends(word).find_map(|end| self.0.get(settled("", end).as_str())) else {
            return Vec::new();
        };
        if found.len() <= ALIKE {
            return found.clone();
        }
        let own = folder(script);
        let mut named: Vec<&String> = ends(word)
            .flat_map(|end| [settled(own, end), settled("", end)])
            .filter_map(|path| self.whole(&path))
            .collect();
        named.extend(nearest(found, own));
        named
    }
}

fn nearest<'a>(found: &[&'a String], own: &str) -> Vec<&'a String> {
    let mut near = own;
    while !near.is_empty() {
        let inside = format!("{near}/");
        let start = found.partition_point(|script| **script < inside);
        let within = found.get(start..).unwrap_or_default().iter().copied();
        let within: Vec<&String> = within
            .take_while(|script| script.starts_with(&inside))
            .take(ALIKE)
            .collect();
        if !within.is_empty() {
            return within;
        }
        near = folder(near);
    }
    found.iter().copied().take(ALIKE).collect()
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn settled(own: &str, path: &str) -> String {
    let mut parts = Vec::new();
    for part in own.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." => _ = parts.pop(),
            part => parts.push(part),
        }
    }
    parts.join("/")
}

struct Reads<'a> {
    scripts: Vec<&'a String>,
    links: Vec<PathBuf>,
}

pub(super) struct Links<'a>(HashMap<&'a str, Reads<'a>>);

impl<'a> Links<'a> {
    pub(super) fn read(root: &Path, scripts: &'a [String]) -> Self {
        let index = Index::new(scripts);
        let real_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let reads = |script: &'a String| {
            let text = joined(&read(&root.join(script)).unwrap_or_default());
            let words: BTreeSet<String> = reading_lines(&text).flat_map(words).collect();
            let mut found: BTreeSet<&String> = words
                .iter()
                .flat_map(|word| index.alike(script, word))
                .collect();
            let named: BTreeSet<&str> = words.iter().flat_map(|word| ends(word)).collect();
            let mut links = BTreeSet::new();
            for (own, name) in ["", folder(script)]
                .iter()
                .flat_map(|own| named.iter().map(move |name| (own, name)))
            {
                let path = Path::new(own).join(name.trim_start_matches('/'));
                if std::fs::symlink_metadata(root.join(&path)).is_err() {
                    continue;
                }
                let real = std::fs::canonicalize(root.join(&path)).ok();
                if real.as_ref() == Some(&real_root.join(settled(own, name))) {
                    continue;
                }
                let real = real
                    .as_ref()
                    .and_then(|real| real.strip_prefix(&real_root).ok());
                let real = real.map(|real| real.to_string_lossy().replace('\\', "/"));
                found.extend(real.and_then(|real| index.whole(&real)));
                _ = links.insert(root.join(path));
            }
            let reads = Reads {
                scripts: Vec::from_iter(found),
                links: Vec::from_iter(links),
            };
            (!reads.scripts.is_empty() || !reads.links.is_empty())
                .then_some((script.as_str(), reads))
        };
        Self(scripts.par_iter().filter_map(reads).collect())
    }

    pub(super) fn through(&self) -> impl Iterator<Item = (&'a str, &[PathBuf])> {
        let through = self.0.iter();
        through.map(|(script, reads)| (*script, reads.links.as_slice()))
    }

    pub(super) fn beside(&self, chunk: &[String]) -> Vec<String> {
        let own: BTreeSet<&String> = chunk.iter().collect();
        let mut seen = BTreeSet::new();
        let mut beside = Vec::new();
        let mut queue: VecDeque<&str> = chunk.iter().map(String::as_str).collect();
        while let Some(script) = queue.pop_front() {
            let reads = self.0.get(script).map(|reads| reads.scripts.iter());
            for read in reads.into_iter().flatten().copied() {
                if !own.contains(read) && seen.insert(read) {
                    beside.push(read.clone());
                    queue.push_back(read);
                }
            }
        }
        beside
    }
}

fn words(line: &str) -> BTreeSet<String> {
    let escaped = line
        .replace("\\'", &QUOTE.to_string())
        .replace("\\\"", &DOUBLE.to_string())
        .replace(['"', '\'', '\\'], "");
    let bare = line.replace(['"', '\'', '\\'], "");
    let ends_command = |c: char| ";&|)}".contains(c);
    let divided = |c: char| c.is_whitespace() || "\"'`;&|()<>={}".contains(c);
    let loose = bare
        .split_whitespace()
        .map(|word| word.trim_end_matches(ends_command));
    line.split(divided)
        .chain(line.split(['"', '\'']))
        .chain(line.split('"'))
        .chain(line.split('\''))
        .chain(bare.split(divided))
        .chain(escaped.split(divided))
        .chain(loose)
        .map(|word| {
            let word = word.replace(SPACE, " ").replace(QUOTE, "'");
            word.replace(DOUBLE, "\"").trim().to_owned()
        })
        .filter(|word| !word.is_empty())
        .collect()
}

fn ends(word: &str) -> impl Iterator<Item = &str> {
    let starts = word.match_indices(['/', '=']).map(|(at, _)| at + 1);
    std::iter::once(0)
        .chain(starts)
        .filter_map(|at| word.get(at..))
        .filter(|end| !end.is_empty() && end.len() <= LONGEST_PATH)
}

pub(super) fn options_read_others(options: &str) -> bool {
    options.split_whitespace().any(|word| {
        word.strip_prefix("--").map_or_else(
            || word.starts_with('-') && word.contains(['x', 'P']),
            |long| {
                let name = long.split('=').next().unwrap_or(long);
                !name.is_empty()
                    && ["external-sources", "files-from", "rcfile", "source-path"]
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
            ("\u{feff}run: >\n  source\n  ci/env.sh", "ci/env.sh"),
            ("run: !x >\n  source\n  ci/env.sh", "ci/env.sh"),
            ("  . \"$D/ci/env.sh\" && tar xf /dev/urandom", "ci/env.sh"),
        ] {
            std::fs::write(&file, text).unwrap();
            let found = read_by_steps(root, std::slice::from_ref(&file)).unwrap();
            assert!(found.contains(&root.join(name)), "{text}: {found:?}");
        }
        std::fs::write(&file, "- run: ./ci/env.sh v1.2 a.b\n").unwrap();
        let found = read_by_steps(root, std::slice::from_ref(&file)).unwrap();
        assert!(found.is_empty(), "{found:?}");
        std::fs::write(&file, "# shellcheck source-path=ci\n. env.sh\n").unwrap();
        assert!(read_by_steps(root, std::slice::from_ref(&file)).is_none());
        std::fs::write(&file, "a: 1\na: 2\nrun: >\n  source\n  ci/env.sh\n").unwrap();
        assert!(read_by_steps(root, &[file]).is_none());
    }

    #[test]
    fn a_long_line_stays_small() {
        let dir = tempfile::tempdir().unwrap();
        let line = format!(
            ". ./a/lib.sh '). {}'\n",
            "<a href=/x/y>b</a>".repeat(60_000)
        );
        std::fs::write(dir.path().join("run.sh"), &line).unwrap();
        std::fs::write(dir.path().join("w.yml"), format!("run: {line}")).unwrap();
        let scripts = ["a/lib.sh", "run.sh"].map(str::to_owned);
        let links = Links::read(dir.path(), &scripts);
        assert_eq!(links.beside(&scripts[1..]), ["a/lib.sh"]);
        let found = read_by_steps(dir.path(), &[dir.path().join("w.yml")]).unwrap();
        assert!(found.contains(&dir.path().join("./a/lib.sh")));
        assert!(found.len() < 4096, "{}", found.len());
        let many: Vec<String> = (0..30_000).map(|at| format!(". ./{at}.sh\n")).collect();
        std::fs::write(dir.path().join("w.yml"), many.concat()).unwrap();
        assert!(read_by_steps(dir.path(), &[dir.path().join("w.yml")]).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_script_behind_a_link_is_linked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for folder in ["a", "b"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
            std::fs::write(root.join(folder).join("common.sh"), "x=1\n").unwrap();
        }
        std::os::unix::fs::symlink("a/common.sh", root.join("env.sh")).unwrap();
        std::os::unix::fs::symlink("b", root.join("lib")).unwrap();
        std::os::unix::fs::symlink("gone.sh", root.join("later.sh")).unwrap();
        let scripts = ["a/common.sh", "b/common.sh", "run.sh"].map(str::to_owned);
        for (text, expected, through) in [
            (". ./env.sh", &["a/common.sh"][..], &["env.sh"][..]),
            (
                ". ./lib/common.sh",
                &["a/common.sh", "b/common.sh"],
                &["lib/common.sh"],
            ),
            (". ./later.sh", &[], &["later.sh"]),
            (". ./a/common.sh", &["a/common.sh"], &[]),
        ] {
            std::fs::write(root.join("run.sh"), text).unwrap();
            let links = Links::read(root, &scripts);
            assert_eq!(links.beside(&scripts[2..]), expected, "{text}");
            let found: Vec<_> = links.through().flat_map(|(_, links)| links).collect();
            let through: Vec<_> = through.iter().map(|link| root.join(link)).collect();
            assert_eq!(found, through.iter().collect::<Vec<_>>(), "{text}");
        }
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
            (". ./it\\'s.sh", &["it's.sh"]),
            (". /c/lib.sh", &["c/lib.sh"]),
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
        scripts.extend(["lib.sh", "p7/sub/run.sh", "p7/sub/lib.sh"].map(str::to_owned));
        std::fs::create_dir_all(dir.path().join("p7/sub")).unwrap();
        std::fs::write(dir.path().join("p7/sub/run.sh"), ". ../lib.sh\n").unwrap();
        let links = Links::read(dir.path(), &scripts);
        assert_eq!(
            links.beside(&scripts[91..92]),
            ["lib.sh", "p7/lib.sh", "p7/sub/lib.sh"]
        );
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
            "--files-from=list",
        ] {
            assert!(options_read_others(options), "{options}");
        }
        for options in [
            "",
            "-e SC2034",
            "--severity=error",
            "--format=gcc",
            "-s bash",
            "--",
        ] {
            assert!(!options_read_others(options), "{options}");
        }
    }
}
