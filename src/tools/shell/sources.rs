use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

const NEAREST: usize = 16;
const LONGEST_PATH: usize = 1000;

struct Script {
    path: PathBuf,
    sourced: Vec<String>,
}

pub(super) struct Sources {
    root: PathBuf,
    real_root: Option<PathBuf>,
    scripts: HashMap<String, Script>,
    by_name: HashMap<String, Vec<String>>,
}

impl Sources {
    pub(super) fn read(root: &Path, scripts: &[PathBuf]) -> Self {
        let mut sources = Self {
            root: root.to_path_buf(),
            real_root: std::fs::canonicalize(root).ok(),
            scripts: HashMap::new(),
            by_name: HashMap::new(),
        };
        for path in scripts {
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            if super::is_shader(&text) {
                continue;
            }
            let rel = crate::engine::relative(root, path);
            let name = rel.rsplit('/').next().unwrap_or(&rel).to_owned();
            sources.by_name.entry(name).or_default().push(rel.clone());
            let script = Script {
                path: path.clone(),
                sourced: sourced_paths(&text),
            };
            drop(sources.scripts.insert(rel, script));
        }
        sources
    }

    pub(super) fn of(&self, rels: &[String]) -> Vec<String> {
        let mut known: HashSet<&str> = rels.iter().map(String::as_str).collect();
        let mut open: VecDeque<&str> = rels.iter().map(String::as_str).collect();
        let mut sourced = Vec::new();
        while let Some(script) = open.pop_front().and_then(|rel| self.scripts.get(rel)) {
            for written in &script.sourced {
                for other in self.named(&script.path, written) {
                    if known.insert(other) {
                        sourced.push(other.to_owned());
                        open.push_back(other);
                    }
                }
            }
        }
        sourced
    }

    fn named(&self, from: &Path, written: &str) -> Vec<&str> {
        let below = without_parents(written);
        let dir = from.parent().unwrap_or(&self.root);
        let mut found: Vec<(&str, &Path)> = below
            .file_name()
            .and_then(|name| self.by_name.get(name.to_str()?))
            .into_iter()
            .flatten()
            .filter_map(|rel| Some((rel.as_str(), self.scripts.get(rel)?.path.as_path())))
            .filter(|(_, path)| path.ends_with(&below))
            .collect();
        if found.is_empty() {
            return self.behind_a_link(dir, written).into_iter().collect();
        }
        let from_root = self.root.join(&below);
        let climbs = Path::new(written)
            .components()
            .any(|part| part == Component::ParentDir);
        if !climbs && let Some(exact) = found.iter().find(|(_, path)| *path == from_root) {
            return vec![exact.0];
        }
        found.sort_by_cached_key(|(rel, path)| {
            let shared = path
                .components()
                .zip(dir.components())
                .take_while(|(a, b)| a == b)
                .count();
            (std::cmp::Reverse(shared), *rel)
        });
        found
            .into_iter()
            .map(|(rel, _)| rel)
            .take(NEAREST)
            .collect()
    }

    fn behind_a_link(&self, dir: &Path, written: &str) -> Option<&str> {
        let written = written.trim_start_matches('/');
        if written.is_empty() {
            return None;
        }
        [self.root.as_path(), dir].into_iter().find_map(|dir| {
            let target = std::fs::canonicalize(dir.join(written)).ok()?;
            let rel = crate::engine::relative(self.real_root.as_deref()?, &target);
            self.scripts
                .get_key_value(&rel)
                .map(|(rel, _)| rel.as_str())
        })
    }
}

fn without_parents(written: &str) -> PathBuf {
    let mut below = PathBuf::new();
    for part in Path::new(written).components() {
        match part {
            Component::Normal(part) => below.push(part),
            Component::ParentDir => _ = below.pop(),
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    below
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static SOURCES: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?m)(?:^|[\s;&|(){!`])\\?(?:\.|source)[ \t]+(?:--[ \t]+)?|\bsource=")
        .expect("valid source pattern")
});

fn sourced_paths(text: &str) -> Vec<String> {
    let mut paths: Vec<String> = SOURCES
        .find_iter(text)
        .filter_map(|start| text.get(start.end()..))
        .map(known_end_of_word)
        .filter(|path| !path.is_empty())
        .collect();
    paths.sort_unstable();
    paths.dedup();
    paths
}

fn known_end_of_word(text: &str) -> String {
    let mut known = String::new();
    let mut quote = None;
    let mut chars = text.chars().take(LONGEST_PATH).peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => break,
            '\'' | '"' if quote.is_none() => quote = Some(c),
            _ if quote == Some(c) => quote = None,
            _ if quote == Some('\'') => known.push(c),
            '\\' => match chars.next() {
                Some('\n') if known.is_empty() => {
                    while chars.next_if(|c| matches!(c, ' ' | '\t')).is_some() {}
                }
                Some('\n') | None => {}
                Some(next) => known.push(next),
            },
            '`' => {
                _ = chars.by_ref().find(|c| *c == '`');
                known.clear();
            }
            '$' => {
                match chars.peek() {
                    Some('(') => skip_nested(&mut chars, '(', ')'),
                    Some('{') => skip_nested(&mut chars, '{', '}'),
                    _ => {
                        _ = chars.next();
                        while chars
                            .next_if(|c| c.is_ascii_alphanumeric() || *c == '_')
                            .is_some()
                        {}
                    }
                }
                known.clear();
            }
            _ if quote.is_some() => known.push(c),
            ';' | '&' | '|' | ')' | '<' | '>' => break,
            _ if c.is_whitespace() => break,
            _ => known.push(c),
        }
    }
    known
}

fn skip_nested(chars: &mut impl Iterator<Item = char>, open: char, close: char) {
    let mut depth = 0_usize;
    for c in chars {
        if c == open {
            depth += 1;
        } else if c == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Sources, sourced_paths};

    #[test]
    fn the_known_end_of_a_sourced_path_is_read_however_it_is_written() {
        for (text, wanted) in [
            (". ./a.sh\r\n", &["./a.sh"][..]),
            ("source lib/a.sh", &["lib/a.sh"]),
            ("source -- lib/a.sh", &["lib/a.sh"]),
            ("[ -f x ] && . \"$DIR/my lib.sh\"", &["/my lib.sh"]),
            (". ./lib/my\\ lib.sh # x", &["./lib/my lib.sh"]),
            (". './my lib.sh'", &["./my lib.sh"]),
            (". \"$(dirname \"$(pwd)\")/a.sh\"", &["/a.sh"]),
            (". \"${BASH_SOURCE%/*}/../a.sh\"", &["/../a.sh"]),
            (". `dirname $0`/a.sh", &["/a.sh"]),
            ("# shellcheck source=lib/a.sh\n. \"$x\"", &["lib/a.sh"]),
            (". ./a.sh; . ./b.sh", &["./a.sh", "./b.sh"]),
            ("(. ./a.sh)", &["./a.sh"]),
            (". \\\n  ./é.sh", &["./é.sh"]),
            ("\\. \"$DIR/a.sh\"", &["/a.sh"]),
            ("x=`. ./a.sh; a`", &["./a.sh"]),
            ("a). ./a.sh;;", &["./a.sh"]),
            (". ./\"my\"-l\\ib.sh", &["./my-lib.sh"]),
            (". ./li\\\nb.sh", &["./lib.sh"]),
            (". $1", &[]),
            (". \"$1", &[]),
            ("bash lib/a.sh", &[]),
            ("resource a.sh", &[]),
            ("echo done. a.sh", &[]),
        ] {
            assert_eq!(sourced_paths(text), wanted, "{text}");
        }
    }

    #[test]
    fn only_scripts_that_a_sourced_path_can_mean_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut paths = Vec::new();
        for (path, text) in [
            ("a.sh", ". ./lib/common.sh\n"),
            ("lib/common.sh", ". \"$DIR/../deep/more.sh\"\n"),
            ("deep/more.sh", ". ../a.sh\n"),
            ("legacy/common.sh", "echo old\n"),
            ("legacy/b.sh", ". \"$(dirname \"$0\")/common.sh\"\n"),
        ] {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            paths.push(path);
        }
        let sources = Sources::read(root, &paths);
        assert_eq!(
            sources.of(&["a.sh".to_owned()]),
            ["lib/common.sh", "deep/more.sh"]
        );
        assert_eq!(
            sources.of(&["legacy/b.sh".to_owned()]),
            ["legacy/common.sh", "lib/common.sh", "deep/more.sh", "a.sh"]
        );
    }
}
