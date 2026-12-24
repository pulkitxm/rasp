use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use aho_corasick::AhoCorasick;

const LONGEST_LINE: usize = 1000;

pub(super) struct Sources {
    root: PathBuf,
    real_root: Option<PathBuf>,
    texts: HashMap<String, String>,
    names: Vec<(String, Vec<Named>)>,
    find_name: Option<AhoCorasick>,
    folders: HashMap<String, Vec<String>>,
}

impl Sources {
    pub(super) fn read(root: &Path, scripts: &[PathBuf]) -> Self {
        let mut texts = HashMap::new();
        let mut names: BTreeMap<String, Vec<Named>> = BTreeMap::new();
        for path in scripts {
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            if super::is_shader(&text) {
                continue;
            }
            let rel = crate::engine::relative(root, path);
            let name = rel.rsplit('/').next().unwrap_or(&rel);
            names.entry(unquoted(name)).or_default().push(Named {
                rel: rel.clone(),
                plain: unquoted(&rel),
            });
            drop(texts.insert(rel, unquoted(&text)));
        }
        let folders = texts
            .keys()
            .map(|rel| folder(rel).to_owned())
            .collect::<HashSet<String>>()
            .into_iter()
            .map(|dir| {
                let configured = configured_source_paths(root, &dir);
                (dir, configured)
            })
            .collect();
        Self {
            root: root.to_path_buf(),
            real_root: std::fs::canonicalize(root).ok(),
            texts,
            find_name: AhoCorasick::new(names.keys()).ok(),
            names: names.into_iter().collect(),
            folders,
        }
    }

    pub(super) fn of(&self, rels: &[String]) -> Vec<String> {
        let mut known: HashSet<String> = rels.iter().cloned().collect();
        let mut open: VecDeque<String> = rels.iter().cloned().collect();
        let mut sourced = Vec::new();
        while let Some(rel) = open.pop_front() {
            for other in self.named_in(&rel) {
                if known.insert(other.clone()) {
                    sourced.push(other.clone());
                    open.push_back(other);
                }
            }
        }
        sourced
    }

    fn named_in(&self, rel: &str) -> Vec<String> {
        let (Some(text), Some(find_name)) = (self.texts.get(rel), &self.find_name) else {
            return Vec::new();
        };
        let dir = folder(rel);
        let plain_dir = unquoted(dir);
        let mut bases = vec![String::new(), dir.to_owned()];
        bases.extend(source_paths(&self.root, dir, text));
        bases.extend(self.folders.get(dir).into_iter().flatten().cloned());
        let mut found = Vec::new();
        for name in find_name.find_overlapping_iter(text) {
            let Some(line) = sourcing_line(text, name.start()) else {
                continue;
            };
            let Some((name, scripts)) = self.names.get(name.pattern().as_usize()) else {
                continue;
            };
            let written = format!("{line}{name}");
            let path = path_at_the_end(&written);
            let mut resolved: Vec<String> = bases
                .iter()
                .filter_map(|base| joined(base, path))
                .filter(|path| self.texts.contains_key(path))
                .collect();
            if resolved.is_empty() {
                resolved = self.behind_a_link(&bases, path).into_iter().collect();
                let spelled = scripts
                    .iter()
                    .filter(|script| script.is_spelled(&written, &plain_dir));
                resolved.extend(spelled.map(|script| script.rel.clone()));
            }
            found.extend(resolved);
        }
        found
    }

    fn behind_a_link(&self, bases: &[String], path: &str) -> Option<String> {
        let real_root = self.real_root.as_deref()?;
        let path = path.trim_start_matches('/');
        bases.iter().find_map(|base| {
            let target = std::fs::canonicalize(self.root.join(base).join(path)).ok()?;
            let rel = crate::engine::relative(real_root, &target);
            self.texts.contains_key(&rel).then_some(rel)
        })
    }
}

fn folder(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn unquoted(text: &str) -> String {
    text.replace("\\\r\n", "")
        .replace("\\\n", "")
        .replace(['\\', '"', '\''], "")
}

struct Named {
    rel: String,
    plain: String,
}

impl Named {
    fn is_spelled(&self, written: &str, plain_dir: &str) -> bool {
        let is_end = |path: &str| {
            written
                .strip_suffix(path)
                .is_some_and(|before| before.is_empty() || before.ends_with(['/', '=', ' ', '\t']))
        };
        is_end(&self.plain)
            || self
                .plain
                .strip_prefix(plain_dir)
                .and_then(|below| below.strip_prefix('/'))
                .is_some_and(is_end)
    }
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static SOURCING: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?:^|[\s;&|(){!`])(?:\.|source)[ \t]|\bsource=")
        .expect("valid source pattern")
});

fn sourcing_line(text: &str, end: usize) -> Option<&str> {
    let line = text.get(text.floor_char_boundary(end.saturating_sub(LONGEST_LINE))..end)?;
    let line = line.rsplit('\n').next().unwrap_or(line);
    let is_whole_name = !line.ends_with(|c: char| c.is_alphanumeric() || "._-".contains(c));
    (is_whole_name && SOURCING.is_match(line)).then_some(line)
}

fn path_at_the_end(written: &str) -> &str {
    let is_outside = |c: char| c.is_whitespace() || ";&|()<>`={}$".contains(c);
    let Some((at, end)) = written.char_indices().rev().find(|(_, c)| is_outside(*c)) else {
        return written;
    };
    let path = written.get(at + end.len_utf8()..).unwrap_or_default();
    if end == '$' {
        path.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_')
    } else {
        path
    }
}

fn joined(base: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in base.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." => _ = parts.pop()?,
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static SOURCE_PATH: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\bsource-path=(\S+)").expect("valid source path pattern"));

fn source_paths(root: &Path, dir: &str, text: &str) -> Vec<String> {
    SOURCE_PATH
        .captures_iter(text)
        .filter_map(|found| {
            let path = found.get(1)?.as_str();
            if let Some(below) = path.strip_prefix("SCRIPTDIR") {
                return joined(dir, below);
            }
            let below = Path::new(path).strip_prefix(root);
            joined(
                "",
                &crate::slash::path(below.unwrap_or_else(|_| Path::new(path))),
            )
        })
        .collect()
}

fn configured_source_paths(root: &Path, dir: &str) -> Vec<String> {
    root.join(dir)
        .ancestors()
        .flat_map(|above| [".shellcheckrc", "shellcheckrc"].map(|name| above.join(name)))
        .find_map(|config| std::fs::read(config).ok())
        .map_or_else(Vec::new, |config| {
            source_paths(root, dir, &unquoted(&String::from_utf8_lossy(&config)))
        })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::Sources;

    fn sources(root: &Path, files: &[(&str, &str)]) -> Sources {
        let paths: Vec<_> = files
            .iter()
            .map(|(path, text)| {
                let path = root.join(path);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, text).unwrap();
                path
            })
            .collect();
        Sources::read(root, &paths)
    }

    #[test]
    fn a_sourced_script_is_found_however_its_path_is_written() {
        for (line, name, wanted) in [
            (". ./lib/a.sh\r\n", "a.sh", true),
            ("source lib/a.sh", "a.sh", true),
            ("source -- lib/a.sh", "a.sh", true),
            ("\\. \"$DIR/lib/a.sh\"", "a.sh", true),
            ("[ -f x ] && . \"$DIR/lib/my a.sh\"", "my a.sh", true),
            (". ./lib/my\\ a.sh # x", "my a.sh", true),
            (". $'./lib/a.sh' || exit 1", "a.sh", true),
            (
                ". \"$(dirname \"$0\" | tr -d '(x')/lib/a.sh\"",
                "a.sh",
                true,
            ),
            (". \"${BASH_SOURCE%/*}/../bin/lib/a.sh\"", "a.sh", false),
            (". `dirname $0`/lib/a.sh", "a.sh", true),
            ("# shellcheck source=lib/a.sh\n. \"$x\"", "a.sh", true),
            (
                "# shellcheck source=\"lib/my a.sh\"\n. \"$x\"",
                "my a.sh",
                true,
            ),
            (". ./lib/a=b.sh", "a=b.sh", true),
            (". './lib/$a.sh'", "$a.sh", true),
            (". ./b.sh; . ./lib/a.sh", "a.sh", true),
            ("x=`. ./lib/a.sh; a`", "a.sh", true),
            ("a). ./lib/a.sh;;", "a.sh", true),
            (". ./lib/\"my\"-\\a.sh", "my-a.sh", true),
            (". ./li\\\nb/a\\\n.sh", "a.sh", true),
            (". \\\n  ./lib/a.sh", "a.sh", true),
            (". ./a.sh", "a.sh", false),
            (". ./lib/data.sh", "a.sh", false),
            ("./lib/a.sh", "a.sh", false),
            ("bash lib/a.sh", "a.sh", false),
            ("resource lib/a.sh", "a.sh", false),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let lib = format!("lib/{name}");
            let sources = sources(dir.path(), &[("main.sh", line), (&lib, "")]);
            let found = sources.of(&["main.sh".to_owned()]);
            assert_eq!(found, if wanted { vec![lib] } else { vec![] }, "{line}");
        }
    }

    #[test]
    fn only_the_scripts_that_a_path_can_mean_are_found() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(".shellcheckrc"),
            "source-path=\"off/far\"\n",
        )
        .unwrap();
        let sources = sources(
            dir.path(),
            &[
                ("a.sh", ". ./lib/env.sh\n"),
                ("lib/env.sh", ". \"$DIR/../deep/more.sh\"\n"),
                ("deep/more.sh", ". ../a.sh\n"),
                ("old/env.sh", "echo old\n"),
                ("old/b.sh", ". \"$(dirname \"$0\")/env.sh\"\n"),
                ("off/far/far.sh", ""),
                ("near/far.sh", ""),
                ("c.sh", ". far.sh\n"),
            ],
        );
        let of = |rel: &str| sources.of(&[rel.to_owned()]);
        assert_eq!(of("a.sh"), ["lib/env.sh", "deep/more.sh"]);
        assert_eq!(of("old/b.sh"), ["old/env.sh"]);
        assert_eq!(of("c.sh"), ["off/far/far.sh"]);
    }
}
