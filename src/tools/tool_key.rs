use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

use rustc_hash::FxHashSet;
use twox_hash::XxHash3_128;

use super::jvm;
use super::managed::Tool;
use super::ruby_loads::{self, Loads};
use crate::cache::{Mark, Quiet, mark};
use crate::child::Limits;

#[derive(Default)]
pub(super) struct Above {
    seen: FxHashSet<OsString>,
    pub(super) dirs: Vec<PathBuf>,
}

impl Above {
    pub(super) fn the(files: &[PathBuf]) -> Self {
        let mut above = Self::default();
        for file in files {
            if let Ok(file) = std::path::absolute(file)
                && let Some(folder) = file.parent()
            {
                above.add(folder);
            }
        }
        above
    }

    pub(super) fn add(&mut self, folder: &Path) {
        for dir in folder.ancestors() {
            if !self.seen.insert(dir.as_os_str().to_owned()) {
                break;
            }
            self.dirs.push(dir.to_path_buf());
        }
    }
}

const MOST_INHERITED: usize = 4096;
const MOST_SPELLINGS: usize = 256;

#[derive(Clone)]
struct Candidate(PathBuf);

impl PartialEq for Candidate {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_os_str() == other.0.as_os_str()
    }
}

impl Eq for Candidate {}

impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.as_os_str().cmp(other.0.as_os_str())
    }
}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Default)]
struct Candidates(BTreeSet<Candidate>);

impl Candidates {
    fn insert(&mut self, path: PathBuf) -> bool {
        self.0.insert(Candidate(path))
    }

    fn iter(&self) -> impl Iterator<Item = &PathBuf> {
        self.0.iter().map(|Candidate(path)| path)
    }

    fn len(&self) -> usize {
        self.0.len()
    }
}

impl Extend<PathBuf> for Candidates {
    fn extend<T: IntoIterator<Item = PathBuf>>(&mut self, paths: T) {
        self.0.extend(paths.into_iter().map(Candidate));
    }
}

#[derive(Clone)]
pub(crate) struct Key {
    parts: Vec<String>,
    binaries: Vec<(PathBuf, String)>,
    candidates: Candidates,
    watched: Vec<(PathBuf, Mark)>,
    whole_run: bool,
}

impl Key {
    pub(crate) fn new(settings: String) -> Self {
        Self {
            parts: vec![settings],
            binaries: Vec::new(),
            candidates: Candidates::default(),
            watched: Vec::new(),
            whole_run: false,
        }
    }

    pub(crate) const fn depends_on_every_file(&mut self) {
        self.whole_run = true;
    }

    pub(crate) const fn is_whole_run(&self) -> bool {
        self.whole_run
    }

    pub(crate) fn part(&mut self, part: Option<String>) -> Option<()> {
        self.parts.push(part?);
        Some(())
    }

    pub(crate) fn tool(&mut self, tool: &Tool) -> Option<()> {
        let path = crate::variables::path(tool.env).or_else(|| tool.installed_path().ok())?;
        self.binary(&path)
    }

    pub(crate) fn binary(&mut self, path: &Path) -> Option<()> {
        let stamp = stamp(path)?;
        self.binaries.push((path.to_path_buf(), stamp.clone()));
        self.part(Some(stamp))
    }

    pub(crate) fn java(&mut self) -> Option<()> {
        self.binary(jvm::java()?)?;
        self.part(jvm::java_version().map(ToOwned::to_owned))
    }

    pub(crate) fn watch(&mut self, path: PathBuf) {
        let mark = mark(&path);
        self.watched.push((path, mark));
    }

    pub(crate) fn quiet<'a>(&'a self, more: impl IntoIterator<Item = &'a PathBuf>) -> Quiet {
        let binaries = self.binaries.iter().map(|(path, _)| path);
        let watched = self.watched.iter().map(|(path, _)| path);
        Quiet::over(
            self.candidates
                .iter()
                .chain(binaries)
                .chain(watched)
                .chain(more),
        )
    }

    pub(crate) fn has_the_same_tools(&self) -> bool {
        self.binaries
            .iter()
            .all(|(path, before)| stamp(path).as_ref() == Some(before))
            && self
                .watched
                .iter()
                .all(|(path, before)| mark(path) == *before)
    }

    pub(crate) fn ancestors(&mut self, files: &[PathBuf], names: &[&str]) -> Option<()> {
        if names.is_empty() {
            return Some(());
        }
        let mut dirs = FxHashSet::default();
        for file in files {
            let absolute = crate::engine::absolute(file).ok()?;
            for dir in absolute.ancestors().skip(1) {
                if !dirs.insert(dir.as_os_str().to_owned()) {
                    break;
                }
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
        let shared = ["XDG_CONFIG_HOME", "APPDATA"].map(std::env::var_os);
        for config in shared.into_iter().flatten() {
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

    pub(crate) fn mentions(&self, texts: &[&str]) -> bool {
        self.candidates.iter().any(|path| {
            rasp_write::own_text(path)
                .is_some_and(|content| texts.iter().any(|text| content.contains(text)))
        })
    }

    pub(crate) fn follow_yaml(&mut self, keys: &[&str]) -> Option<()> {
        let has_ending = |path: &Path, endings: &[&str]| {
            path.extension()
                .is_some_and(|ext| endings.iter().any(|ending| ext == *ending))
        };
        let mut queue: Vec<PathBuf> = self
            .candidates
            .iter()
            .filter(|path| has_ending(path, &["yml", "yaml"]))
            .cloned()
            .collect();
        while let Some(path) = queue.pop() {
            let Some(text) = rasp_write::own_text(&path) else {
                continue;
            };
            if has_ending(&path, &["rb"]) {
                continue;
            }
            let read = serde_yaml_ng::from_str(&text).ok();
            let read = read.filter(|_| !text.contains("<%"))?;
            let serde_yaml_ng::Value::Mapping(map) = read else {
                continue;
            };
            let dir = path.parent().unwrap_or_else(|| Path::new("."));
            for key in keys {
                let references = match map.get(*key) {
                    Some(serde_yaml_ng::Value::String(one)) => vec![one.clone()],
                    Some(serde_yaml_ng::Value::Sequence(many)) => {
                        many.iter().filter_map(reference).collect()
                    }
                    _ => Vec::new(),
                };
                for reference in references {
                    if reference.contains("://") {
                        return None;
                    }
                    if reference.starts_with("package:") {
                        continue;
                    }
                    if RUBY_CODE.contains(key) {
                        self.ruby_code(dir, &reference)?;
                    }
                    let reference = match reference.strip_prefix('~') {
                        Some(below) => format!("{}{}", std::env::home_dir()?.display(), below),
                        None => reference,
                    };
                    let mut targets = referenced(dir, &reference)?;
                    targets.retain(|target| self.candidates.insert(target.clone()));
                    queue.extend(targets);
                }
            }
        }
        Some(())
    }

    fn ruby_code(&mut self, dir: &Path, reference: &str) -> Option<()> {
        let Some(code) =
            ruby_file(dir, reference).and_then(|code| rasp_write::canonicalize(&code).ok())
        else {
            return Some(());
        };
        let own = dir.canonicalize().ok();
        let folder = code
            .parent()
            .map(Path::to_path_buf)
            .filter(|folder| own.as_ref().is_none_or(|own| !own.starts_with(folder)));
        let beside: Vec<PathBuf> = folder.as_ref().map_or_default(|folder| {
            let mut walk = rasp_grep::ignore::WalkBuilder::new(folder);
            walk.standard_filters(false)
                .follow_links(true)
                .own()
                .into_iter()
                .map(rasp_grep::ignore::DirEntry::into_path)
                .collect()
        });
        let is = |path: &PathBuf, wanted: &str| path.extension().is_some_and(|ext| ext == wanted);
        let mut finds_others = false;
        let mut queue = vec![code];
        let mut read = BTreeSet::new();
        while let Some(path) = queue.pop() {
            if !read.insert(path.clone()) {
                continue;
            }
            let text = rasp_write::own_file(&path).unwrap_or_default();
            let text = String::from_utf8_lossy(&text);
            match ruby_loads::of(&text) {
                Loads::Named => {}
                Loads::Beside if folder.as_ref().is_some_and(|dir| path.starts_with(dir)) => {
                    if !finds_others {
                        finds_others = true;
                        let code = beside.iter().filter(|path| is(path, "rb"));
                        queue.extend(code.filter_map(|path| rasp_write::canonicalize(path).ok()));
                    }
                }
                Loads::Beside | Loads::Elsewhere => return None,
            }
            let own = path.parent().unwrap_or_else(|| Path::new(""));
            let named = ruby_loads::required_beside(&text);
            let named =
                named.filter_map(|name| rasp_write::canonicalize(&ruby_file(own, name)?).ok());
            queue.extend(named);
            for name in ruby_loads::required(&text) {
                let above = path.ancestors().skip(1).take(MOST_FOLDERS);
                queue.extend(
                    above.filter_map(|dir| rasp_write::canonicalize(&ruby_file(dir, name)?).ok()),
                );
            }
        }
        self.files(read);
        let is_read = |path: &PathBuf| ["rb", "yml", "yaml"].iter().any(|ext| is(path, ext));
        self.files(
            beside
                .into_iter()
                .filter(|path| is_read(path) || (finds_others && rasp_write::is_file(path))),
        );
        Some(())
    }

    pub(crate) fn env(&mut self, prefixes: &[&str]) {
        if prefixes.is_empty() {
            return;
        }
        let mut env: Vec<String> = std::env::vars_os()
            .filter_map(|(key, value)| {
                let key = key.to_str()?;
                prefixes
                    .iter()
                    .any(|prefix| key.starts_with(prefix))
                    .then(|| format!("{key}={}", value.as_encoded_bytes().escape_ascii()))
            })
            .collect();
        env.sort();
        self.parts.extend(env);
    }

    pub(crate) fn finish(&self, name: &str, reject: impl Fn(&Path, &[u8]) -> bool) -> Option<u128> {
        let mut parts = self.parts.clone();
        for candidate in self.candidates.iter() {
            let bytes = match contents(candidate) {
                Some(bytes) => bytes,
                None if is_missing(candidate) => continue,
                None => return None,
            };
            if reject(candidate, &bytes) {
                return None;
            }
            let digest = XxHash3_128::oneshot(&bytes);
            parts.push(format!("{}={digest:x}", candidate.display()));
        }
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        Some(crate::cache::namespace(name, &parts))
    }
}

fn is_missing(path: &Path) -> bool {
    rasp_write::metadata(path).is_err_and(|error| error.kind() == ErrorKind::NotFound)
}

pub(crate) fn contents(path: &Path) -> Option<Vec<u8>> {
    let meta = rasp_write::metadata(path).ok()?;
    match meta.len() {
        _ if !meta.is_file() => None,
        0 => Some(Vec::new()),
        _ => rasp_write::read(path).ok(),
    }
}

pub(crate) fn answer(command: &mut Command) -> Option<String> {
    let output = crate::child::output(command, None, Limits::per_file(1))
        .ok()
        .filter(|output| output.status.success())?;
    let told = [&output.stdout, &output.stderr].map(|part| String::from_utf8_lossy(part));
    Some(told.concat())
}

const MOST_FOLDERS: usize = 8;

const RUBY_CODE: [&str; 2] = ["require", "plugins"];

fn ruby_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let named = [dir.join(format!("{name}.rb")), dir.join(name)];
    named.into_iter().find(|path| rasp_write::is_file(path))
}

fn reference(item: &serde_yaml_ng::Value) -> Option<String> {
    let path = item.as_str().or_else(|| {
        let (_, settings) = item.as_mapping()?.iter().next()?;
        settings.get("require_path")?.as_str()
    });
    path.map(str::to_owned)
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

fn referenced(dir: &Path, reference: &str) -> Option<Vec<PathBuf>> {
    if !is_pattern(reference) {
        let named = [reference.to_owned(), format!("{reference}.rb")];
        return Some(named.map(|name| spelled_short(&dir.join(name))).into());
    }
    let paths = spelled_out(reference)?;
    let paths = paths.iter().flat_map(|reference| matching(dir, reference));
    Some(paths.map(|path| spelled_short(&path)).collect())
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

fn spelled_out(reference: &str) -> Option<Vec<String>> {
    let mut done = Vec::new();
    let mut open = vec![reference.to_owned()];
    while let Some(reference) = open.pop() {
        let parts = reference.rfind('{').and_then(|open| {
            let (before, rest) = reference.split_at(open);
            let (choices, after) = rest.strip_prefix('{')?.split_once('}')?;
            Some((before, choices, after))
        });
        let Some((before, choices, after)) = parts else {
            done.push(reference);
            continue;
        };
        let choices = choices.split(',').rev();
        open.extend(choices.map(|choice| format!("{before}{choice}{after}")));
        if done.len() + open.len() > MOST_SPELLINGS {
            return None;
        }
    }
    Some(done)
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
                .filter_map(|dir| rasp_write::list(dir).ok())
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
    use std::path::{Path, PathBuf};

    use super::{Key, referenced};

    fn loaded(root: &Path, name: &str, text: &str) -> Option<Vec<PathBuf>> {
        std::fs::write(root.join(name), text).unwrap();
        let mut key = Key::new(String::new());
        key.ruby_code(root, name)?;
        Some(key.candidates.iter().cloned().collect())
    }

    #[test]
    fn a_loaded_file_names_the_files_it_loads() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for name in ["cop.rb", "cops/a.rb", "cops/deep/b.rb", "cops/deep/b.yml"] {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        assert_eq!(
            loaded(
                &root,
                "cop.rb",
                "require 'json'\nrequire_relative 'cops/a'\n"
            ),
            Some(vec![root.join("cop.rb"), root.join("cops/a.rb")])
        );
        assert_eq!(
            loaded(
                &root,
                "cops/a.rb",
                "Dir[\"#{__dir__}/**/*.rb\"].each { require _1 }\n"
            ),
            Some(vec![
                root.join("cops/a.rb"),
                root.join("cops/deep/b.rb"),
                root.join("cops/deep/b.yml")
            ])
        );
        std::fs::write(root.join("cops/deep/words.txt"), "a\n").unwrap();
        let read = loaded(
            &root,
            "cops/a.rb",
            "YAML.load_file(\"#{__dir__}/deep/words.txt\")\n",
        );
        assert!(read.unwrap().contains(&root.join("cops/deep/words.txt")));
    }

    #[test]
    fn code_that_loads_files_from_elsewhere_has_no_key() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("in")).unwrap();
        std::fs::write(root.join("b.rb"), "").unwrap();
        for text in [
            "require './yy/y'\n",
            "require File.expand_path('../other/y', __dir__)\n",
            "load '~/y.rb'\n",
            "load 'yy/y.rb'\n",
            "$LOAD_PATH.unshift 'yy'; require 'y'\n",
            "require File.join(File.dirname(__dir__), 'yabs', 'y')\n",
            "File.read(\"#{__dir__}/../y.txt\")\n",
        ] {
            assert_eq!(loaded(&root, "in/x.rb", text), None, "{text}");
        }
        let own = root.join("in/x.rb");
        for text in [
            "%w[y].each { |f| require_relative \"yy/#{f}\" }\n",
            "require_relative \"yy/#{\"y\"}\"\n",
            "require_relative 'y' + 'z'\n",
            "require 'json'\n",
            "a = 1..2\n",
            "require \"set\" # a\n",
        ] {
            let found = loaded(&root, "in/x.rb", text);
            assert_eq!(found, Some(vec![own.clone()]), "{text}");
        }
        let above = "require_relative '../b' unless a\n";
        assert_eq!(
            loaded(&root, "in/x.rb", above),
            Some(vec![root.join("b.rb"), own])
        );
        let mut key = Key::new(String::new());
        std::fs::write(root.join("twice.yml"), "a: 1\na: 2\n").unwrap();
        key.file(root.join("twice.yml"));
        assert_eq!(key.follow_yaml(&["inherit_from"]), None);
    }

    #[test]
    fn folders_that_name_each_other_are_read_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let write = |name: &str, text: &str| {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("cop.rb", "require 'json'\n");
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
            .iter()
            .filter(|path| path.is_file())
            .cloned()
            .collect();
        found.sort();
        found.dedup_by_key(|path| path.canonicalize().unwrap());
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
            let mut found = referenced(root, pattern).unwrap();
            found.retain(|path| path.is_file());
            found.sort();
            let expected: Vec<_> = expected.iter().map(|name| root.join(name)).collect();
            assert_eq!(found, expected, "{pattern}");
        }
    }

    #[test]
    fn a_pattern_with_too_many_spellings_turns_the_cache_off() {
        let root = Path::new("/nowhere");
        let some = referenced(root, &"{a,b}".repeat(8));
        assert_eq!(some.map(|files| files.len()), Some(256));
        for many in [
            "{a,b}".repeat(9),
            "{a,b}".repeat(40),
            format!("{{{}}}", ",".repeat(300)),
        ] {
            assert_eq!(referenced(root, &many), None);
        }
    }

    #[test]
    fn code_beside_a_config_that_loads_files_it_does_not_name_turns_the_cache_off() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        write(".rubocop.yml", "require: ./ext.rb\n");
        write("beside.rb", "");
        let caches = |text: &str| {
            write("ext.rb", text);
            let mut key = Key::new(String::new());
            key.file(dir.path().join(".rubocop.yml"));
            key.follow_yaml(&["require"]).is_some()
        };
        for named in [
            "require_relative 'beside'\n",
            "require 'rubocop'\nmodule Cops; end\n",
            "require 'beside'\n",
            "# These cops load quickly\n  # and read Dir\nMSG = 'Do not load it with `open`.'\n",
        ] {
            assert!(caches(named), "{named}");
        }
        for unnamed in [
            "Dir[File.join(__dir__, 'cops', '*.rb')].each { |file| require file }\n",
            "require File.expand_path('beside', __dir__)\n",
            "load \"#{__dir__}/beside.rb\"\n",
            "require \"#{__dir__}/beside\"\n",
            "WORDS = File.read('words.txt')\n",
            "require __dir__ + '/beside'\n",
            "require_relative './' + 'beside'\n",
            "RuboCop::ConfigLoader.inject_defaults!('config/default.yml')\n",
            "RULES = Pathname.new(__FILE__).join('../default.yml')\n",
            "load path\n",
            "WORDS = YAML.load_file('words.yml')\n",
        ] {
            assert!(!caches(unnamed), "{unnamed}");
        }
        std::fs::create_dir_all(dir.path().join("lib")).unwrap();
        write(".rubocop.yml", "require: ./lib/deep.rb\n");
        write(
            "lib/deep.rb",
            "Dir[File.join(__dir__, '../cops/*.rb')].each { |file| require file }\n",
        );
        assert!(!caches(""));
        write("lib/deep.rb", "module Cops; end\n");
        assert!(caches(""));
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
