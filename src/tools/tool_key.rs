use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

use regex::Regex;
use twox_hash::XxHash3_128;

use super::managed::Tool;

const MOST_INHERITED: usize = 4096;

pub(crate) struct Key {
    parts: Vec<String>,
    candidates: BTreeSet<PathBuf>,
}

impl Key {
    pub(crate) fn new(settings: String) -> Self {
        Self {
            parts: vec![settings],
            candidates: BTreeSet::new(),
        }
    }

    pub(crate) fn part(&mut self, part: Option<String>) -> Option<()> {
        self.parts.push(part?);
        Some(())
    }

    pub(crate) fn tool(&mut self, tool: &Tool) -> Option<()> {
        let path = std::env::var_os(tool.env)
            .map(PathBuf::from)
            .or_else(|| tool.installed_path().ok())?;
        self.part(stamp(&path))
    }

    pub(crate) fn binary(&mut self, path: &Path) -> Option<()> {
        self.part(stamp(path))
    }

    pub(crate) fn probe(&mut self, binary: &Path, args: &[&str], dir: &Path) -> Option<()> {
        let output = crate::child::unlimited(Command::new(binary).args(args).current_dir(dir))
            .ok()
            .filter(|output| output.status.success())?;
        self.parts.push(format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
        Some(())
    }

    pub(crate) fn ancestors(&mut self, files: &[PathBuf], names: &[&str]) -> Option<()> {
        let mut dirs = BTreeSet::new();
        for file in files {
            let absolute = std::path::absolute(file).ok()?;
            let Some(parent) = absolute.parent() else {
                continue;
            };
            if !dirs.insert(parent.to_path_buf()) {
                continue;
            }
            for dir in parent.ancestors() {
                self.candidates
                    .extend(names.iter().map(|name| dir.join(name)));
            }
        }
        Some(())
    }

    pub(crate) fn home(&mut self, names: &[&str]) {
        if let Some(home) = std::env::home_dir() {
            self.candidates
                .extend(names.iter().map(|name| home.join(name)));
        }
        if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") {
            self.candidates.extend(
                names
                    .iter()
                    .filter_map(|name| name.strip_prefix(".config/"))
                    .map(|name| PathBuf::from(&config).join(name)),
            );
        }
    }

    pub(crate) fn file(&mut self, path: PathBuf) {
        _ = self.candidates.insert(path);
    }

    pub(crate) fn files(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        self.candidates.extend(paths);
    }

    pub(crate) fn follow_folders(
        &mut self,
        names: &[&str],
        folders: impl Fn(&Path) -> Vec<PathBuf>,
    ) -> Option<()> {
        let most = self.candidates.len() + MOST_INHERITED;
        let mut queue: Vec<PathBuf> = self.candidates.iter().cloned().collect();
        while let Some(path) = queue.pop() {
            if !path
                .file_name()
                .is_some_and(|file| names.iter().any(|name| file == *name))
            {
                continue;
            }
            for folder in folders(&path) {
                for candidate in folder
                    .ancestors()
                    .flat_map(|dir| names.iter().map(|name| dir.join(name)))
                {
                    if self.candidates.insert(candidate.clone()) {
                        queue.push(candidate);
                    }
                }
            }
            if self.candidates.len() > most {
                return None;
            }
        }
        Some(())
    }

    pub(crate) fn follow_yaml(&mut self, keys: &[&str]) -> Option<()> {
        let has_ending = |path: &Path, endings: &[&str]| {
            path.extension()
                .is_some_and(|ext| endings.iter().any(|ending| ext == *ending))
        };
        let mut queue: Vec<PathBuf> = self
            .candidates
            .iter()
            .filter(|path| has_ending(path, &["yml", "yaml", "rb"]) && !path.ends_with("gems.rb"))
            .cloned()
            .collect();
        let mut walked = BTreeSet::new();
        while let Some(path) = queue.pop() {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if has_ending(&path, &["rb"]) {
                let mut loaded = loaded_by(&path, &text, &mut walked)?;
                loaded.retain(|target| self.candidates.insert(target.clone()));
                queue.extend(loaded);
                continue;
            }
            if text.contains("<%") {
                return None;
            }
            let map = match serde_yaml_ng::from_str(&text) {
                Ok(serde_yaml_ng::Value::Mapping(map)) => map,
                Ok(_) => continue,
                Err(_) => return None,
            };
            let dir = path.parent().unwrap_or_else(|| Path::new("."));
            for key in keys {
                let references = match map.get(*key) {
                    Some(serde_yaml_ng::Value::String(one)) => vec![one.clone()],
                    Some(serde_yaml_ng::Value::Sequence(many)) => many
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_owned))
                        .collect(),
                    _ => Vec::new(),
                };
                for reference in references {
                    if reference.contains("://") {
                        return None;
                    }
                    if reference.starts_with("package:") {
                        continue;
                    }
                    let reference = match reference.strip_prefix('~') {
                        Some(below) => format!("{}{}", std::env::home_dir()?.display(), below),
                        None => reference,
                    };
                    let mut targets = referenced(dir, &reference);
                    targets.retain(|target| self.candidates.insert(target.clone()));
                    queue.extend(targets);
                }
            }
        }
        Some(())
    }

    pub(crate) fn env(&mut self, prefixes: &[&str]) {
        let mut env: Vec<String> = std::env::vars_os()
            .filter_map(|(key, value)| Some((key.into_string().ok()?, value)))
            .filter(|(key, _)| prefixes.iter().any(|prefix| key.starts_with(prefix)))
            .map(|(key, value)| format!("{key}={}", value.as_encoded_bytes().escape_ascii()))
            .collect();
        env.sort();
        self.parts.extend(env);
    }

    pub(crate) fn finish(
        mut self,
        name: &str,
        reject: impl Fn(&Path, &[u8]) -> bool,
    ) -> Option<u128> {
        for candidate in std::mem::take(&mut self.candidates) {
            let bytes = match std::fs::read(&candidate) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(_) => return None,
            };
            if reject(&candidate, &bytes) {
                return None;
            }
            self.parts.push(format!(
                "{}={:x}",
                candidate.display(),
                XxHash3_128::oneshot(&bytes)
            ));
        }
        let parts: Vec<&str> = self.parts.iter().map(String::as_str).collect();
        Some(crate::cache::namespace(name, &parts))
    }
}

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

static LOADS: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"(?m)\b(require_relative|require|load)\s*\(?\s*(?:"([^"\n#]+)"|'([^'\n]+)')\s*\)?[ \t]*(?:$|[;#\n]|(?:if|unless)\b)"#,
    )
});

static READS_FILES: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"\b(?:Dir|File|IO|Pathname|YAML|autoload|load|require|require_relative|__dir__|__FILE__)\b",
    )
});

static ELSEWHERE: LazyLock<Regex> = LazyLock::new(|| {
    compile(r#"\.\.(?:/|["'])|["']~|["']\./|dirname\W+(?:__dir__|File\b)|\.(?:dirname|parent)\b"#)
});

static CHANGES_THE_PATH: LazyLock<Regex> =
    LazyLock::new(|| compile(r"\$LOAD_PATH\b|\$(?::|LOADED_FEATURES\b)"));

const MOST_FILES: usize = 1000;

fn loaded_by(path: &Path, text: &str, walked: &mut BTreeSet<PathBuf>) -> Option<Vec<PathBuf>> {
    if CHANGES_THE_PATH.is_match(text) {
        return None;
    }
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut files = Vec::new();
    for found in LOADS.captures_iter(text) {
        let how = found.get(1)?.as_str();
        let name = found.get(2).or_else(|| found.get(3))?.as_str();
        if how == "require_relative" || Path::new(name).is_absolute() {
            let name = format!("{}.rb", name.strip_suffix(".rb").unwrap_or(name));
            files.push(spelled_short(&dir.join(name)));
        } else if how == "load" || name.starts_with(['.', '~']) {
            return None;
        }
    }
    let rest = LOADS.replace_all(text, "\n");
    if READS_FILES.is_match(&rest) {
        if ELSEWHERE.is_match(&rest) {
            return None;
        }
        if !dir.ancestors().any(|dir| walked.contains(dir)) {
            _ = walked.insert(dir.to_path_buf());
            let beside = files_below(dir)
                .filter(|entry| entry.file_type().is_some_and(|kind| !kind.is_dir()))
                .map(ignore::DirEntry::into_path);
            files.extend(beside.take(MOST_FILES + 1));
        }
    }
    (files.len() <= MOST_FILES).then_some(files)
}

fn files_below(dir: &Path) -> impl Iterator<Item = ignore::DirEntry> {
    ignore::WalkBuilder::new(dir)
        .standard_filters(false)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build()
        .filter_map(Result::ok)
}

fn is_pattern(part: &str) -> bool {
    part.contains(['*', '?', '[', '{'])
}

fn referenced(dir: &Path, reference: &str) -> Vec<PathBuf> {
    if !is_pattern(reference) {
        return [reference.to_owned(), format!("{reference}.rb")]
            .iter()
            .map(|name| spelled_short(&dir.join(name)))
            .collect();
    }
    spelled_out(reference)
        .iter()
        .flat_map(|reference| matching(dir, reference))
        .map(|path| spelled_short(&path))
        .collect()
}

fn spelled_short(path: &Path) -> PathBuf {
    path.components().fold(PathBuf::new(), |mut short, part| {
        let steps_back = part == Component::ParentDir
            && matches!(short.components().next_back(), Some(Component::Normal(_)));
        if steps_back {
            _ = short.pop();
        } else {
            short.push(part);
        }
        short
    })
}

fn spelled_out(reference: &str) -> Vec<String> {
    let parts = reference.rfind('{').and_then(|open| {
        let (before, rest) = reference.split_at(open);
        let (choices, after) = rest.strip_prefix('{')?.split_once('}')?;
        Some((before, choices, after))
    });
    let Some((before, choices, after)) = parts else {
        return vec![reference.to_owned()];
    };
    choices
        .split(',')
        .flat_map(|choice| spelled_out(&format!("{before}{choice}{after}")))
        .collect()
}

fn matching(dir: &Path, reference: &str) -> Vec<PathBuf> {
    let parts: Vec<&str> = reference.split('/').collect();
    let fixed = parts.iter().take_while(|part| !is_pattern(part)).count();
    let start = reference
        .split_inclusive('/')
        .take(fixed)
        .collect::<String>();
    let patterns = parts.get(fixed..).unwrap_or_default();
    patterns
        .iter()
        .enumerate()
        .fold(vec![dir.join(start)], |found, (index, part)| {
            let is_last = index + 1 == patterns.len();
            if *part == "**" && !is_last {
                return found.iter().flat_map(|dir| folders_below(dir)).collect();
            }
            let Ok(pattern) = globset::Glob::new(part) else {
                return Vec::new();
            };
            let pattern = pattern.compile_matcher();
            found
                .iter()
                .filter_map(|dir| std::fs::read_dir(dir).ok())
                .flatten()
                .flatten()
                .filter(|entry| pattern.is_match(entry.file_name()))
                .map(|entry| entry.path())
                .collect()
        })
}

fn folders_below(dir: &Path) -> Vec<PathBuf> {
    files_below(dir)
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_dir()))
        .map(ignore::DirEntry::into_path)
        .collect()
}

pub(crate) fn stamp(path: &Path) -> Option<String> {
    let path = std::fs::canonicalize(path).ok()?;
    let meta = std::fs::metadata(&path).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some(format!("{}:{}:{modified}", path.display(), meta.len()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{Key, loaded_by, referenced};

    #[test]
    fn a_loaded_file_names_the_files_it_loads() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for name in ["cop.rb", "cops/a.rb", "cops/deep/b.txt"] {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let loaded = |name: &str, text: &str| {
            let mut files = loaded_by(&root.join(name), text, &mut BTreeSet::new()).unwrap();
            files.sort();
            files
        };
        assert_eq!(
            loaded("cop.rb", "require 'json'\nrequire_relative 'cops/a'\n"),
            [root.join("cops/a.rb")]
        );
        assert_eq!(
            loaded(
                "cops/a.rb",
                "Dir[\"#{__dir__}/**/*.rb\"].each { require _1 }\n"
            ),
            [root.join("cops/a.rb"), root.join("cops/deep/b.txt")]
        );
    }

    #[test]
    fn code_that_loads_files_from_elsewhere_has_no_key() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("x.rb"), "").unwrap();
        let loaded = |text: &str| loaded_by(&root.join("x.rb"), text, &mut BTreeSet::new());
        for text in [
            "require './yy/y'\n",
            "require File.expand_path('../other/y', __dir__)\n",
            "load '~/y.rb'\n",
            "load 'yy/y.rb'\n",
            "$LOAD_PATH.unshift 'yy'; require 'y'\n",
            "require File.join(File.dirname(__dir__), 'yabs', 'y')\n",
            "File.read(\"#{__dir__}/../y.txt\")\n",
        ] {
            assert_eq!(loaded(text), None, "{text}");
        }
        let beside = Some(vec![root.join("x.rb")]);
        for text in [
            "%w[y].each { |f| require_relative \"yy/#{f}\" }\n",
            "require_relative \"yy/#{\"y\"}\"\n",
            "require_relative 'y' + 'z'\n",
        ] {
            assert_eq!(loaded(text), beside, "{text}");
        }
        for text in ["require 'json'\n", "a = 1..2\n", "require \"set\" # a\n"] {
            assert_eq!(loaded(text), Some(Vec::new()), "{text}");
        }
        let above = "require_relative '../b' unless a\n";
        assert_eq!(
            loaded(above),
            Some(vec![root.parent().unwrap().join("b.rb")])
        );
        let mut key = Key::new(String::new());
        std::fs::write(root.join("twice.yml"), "a: 1\na: 2\n").unwrap();
        key.file(root.join("twice.yml"));
        assert_eq!(key.follow_yaml(&["inherit_from"]), None);
    }

    #[test]
    fn folders_that_name_each_other_are_read_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |name: &str, text: &str| {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("cop.rb", "File.read(__FILE__)\n");
        write("base.yml", "require: ./cop.rb\n");
        for name in ["a", "b", "c"] {
            write(
                &format!("{name}/.rubocop.yml"),
                "inherit_from:\n  - ../base.yml\n  - ../*/.rubocop.yml\n",
            );
        }
        let mut key = Key::new(String::new());
        key.file(root.join("a/.rubocop.yml"));
        key.follow_yaml(&["inherit_from", "require"]).unwrap();
        let mut found: Vec<_> = key
            .candidates
            .into_iter()
            .filter(|path| path.is_file())
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                "a/.rubocop.yml",
                "b/.rubocop.yml",
                "base.yml",
                "c/.rubocop.yml",
                "cop.rb"
            ]
            .map(|name| root.join(name))
        );
    }

    #[test]
    fn a_pattern_finds_the_files_it_names_and_no_others() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for name in [
            "c/rubocop.yml",
            "c/rubocop_rails.yaml",
            "c/database.yml",
            "c/deep/er/rubocop.yml",
            "d/rubocop.yml",
        ] {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let absolute = root.display().to_string().replace('\\', "/");
        let everywhere = format!("{absolute}/**/rubocop.yml");
        for (pattern, expected) in [
            ("c/rubocop*", vec!["c/rubocop.yml", "c/rubocop_rails.yaml"]),
            ("{c,d}/rubocop.yml", vec!["c/rubocop.yml", "d/rubocop.yml"]),
            ("[d-f]/*.yml", vec!["d/rubocop.yml"]),
            (
                everywhere.as_str(),
                vec!["c/deep/er/rubocop.yml", "c/rubocop.yml", "d/rubocop.yml"],
            ),
            ("c/database.yml", vec!["c/database.yml"]),
        ] {
            let mut found = referenced(root, pattern);
            found.retain(|path| path.is_file());
            found.sort();
            let expected: Vec<_> = expected.iter().map(|name| root.join(name)).collect();
            assert_eq!(found, expected, "{pattern}");
        }
    }

    #[test]
    fn an_inherited_template_turns_the_cache_off() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".rubocop.yml");
        let follows = |text: &str| {
            std::fs::write(&config, text).unwrap();
            let mut key = Key::new(String::new());
            key.file(config.clone());
            key.follow_yaml(&["inherit_from"]).is_some()
        };
        let template = "<% if true %>\ninherit_from: base.yml\n<% end %>\n";
        assert!(follows("inherit_from: base.yml\n"));
        assert!(!follows(template));
        std::fs::write(dir.path().join("base"), template).unwrap();
        assert!(!follows("inherit_from: base\n"));
    }
}
