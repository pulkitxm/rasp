use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize as _;
use serde_yaml_ng::Value as Yaml;

use super::tidy_sources::compile;
use super::tool_key::contents;

static READS: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"(?:^|[^\w.]|\\n)(?:source\b|\.["']?[ \t])"#));

const SPACE: char = '\u{0}';

const QUOTE: char = '\u{1}';

const DOUBLE: char = '\u{2}';

const LONGEST_PATH: usize = 4096;

const LARGEST_SCRIPT: u64 = 16 * 1024 * 1024;

const MOST_NAMES: usize = 20_000;

const MOST_LINKS: usize = 1000;

pub(super) fn read_by_steps(root: &Path, workflows: &[PathBuf]) -> Option<BTreeSet<PathBuf>> {
    let mut named = BTreeSet::new();
    let mut queue = Vec::new();
    let mut size_left = LARGEST_SCRIPT;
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
                if named.len() > MOST_NAMES {
                    return None;
                }
                let size = std::fs::metadata(&path)
                    .ok()
                    .filter(std::fs::Metadata::is_file);
                size_left = size_left.checked_sub(size.map_or(0, |script| script.len()))?;
                queue.extend(read(&path));
            }
        }
    }
    Some(named)
}

pub(super) fn read(path: &Path) -> Option<String> {
    let is_small = std::fs::metadata(path).is_ok_and(|meta| meta.len() <= LARGEST_SCRIPT);
    let bytes = contents(path).filter(|_| is_small)?;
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

pub(super) fn links_through(
    root: &Path,
    real_root: &Path,
    folders: &BTreeSet<String>,
    paths: &BTreeSet<String>,
) -> Option<BTreeSet<PathBuf>> {
    let mut links = BTreeSet::new();
    for path in paths {
        links.extend(looked_up(root, real_root, path, folders));
        if links.len() > MOST_LINKS {
            return None;
        }
    }
    Some(links)
}

fn looked_up(
    root: &Path,
    real_root: &Path,
    word: &str,
    folders: &BTreeSet<String>,
) -> Vec<PathBuf> {
    let mut links = Vec::new();
    if !word.contains(['.', '/']) {
        return links;
    }
    for end in ends(word).filter(|end| !end.contains(|c: char| ";&|<>(){}$*\0".contains(c))) {
        let end = end.trim_start_matches('/');
        let mut missing = Vec::new();
        let mut is_there = false;
        for folder in folders {
            let plain = settled(folder, end);
            if plain.is_empty() || plain == *folder {
                continue;
            }
            let path = root.join(folder).join(end);
            let Ok(real) = std::fs::canonicalize(&path) else {
                missing.push(path);
                continue;
            };
            is_there |= !real.is_dir();
            if real != real_root.join(plain) {
                links.push(path);
            }
        }
        if is_there {
            break;
        }
        links.append(&mut missing);
    }
    links
}

fn arguments(line: &str) -> impl Iterator<Item = String> {
    READS.find_iter(line).map(|command| {
        let mut quote = None;
        let mut argument = String::new();
        let rest = line.get(command.end()..).unwrap_or("").trim_start();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' if quote != Some('\'') => argument.extend(chars.next()),
                c if quote == Some(c) => quote = None,
                '"' | '\'' if quote.is_none() => quote = Some(c),
                c if quote.is_none() && (c.is_whitespace() || ";&|()<>".contains(c)) => break,
                c => argument.push(c),
            }
        }
        argument.replace(SPACE, " ")
    })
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
        .map(str::to_owned)
        .chain(arguments(line))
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
    use super::{options_read_others, read_by_steps};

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
            ("  . ./ci/\"my dir\"/env.sh; x", "./ci/my dir/env.sh"),
            ("  source './ci'/my\" \"dir/env.sh", "./ci/my dir/env.sh"),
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
        let found = read_by_steps(dir.path(), &[dir.path().join("w.yml")]).unwrap();
        assert!(found.contains(&dir.path().join("./a/lib.sh")));
        assert!(found.len() < 4096, "{}", found.len());
        let many: Vec<String> = (0..30_000).map(|at| format!(". ./{at}.sh\n")).collect();
        std::fs::write(dir.path().join("w.yml"), many.concat()).unwrap();
        assert!(read_by_steps(dir.path(), &[dir.path().join("w.yml")]).is_none());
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
