use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

use rustc_hash::FxHashSet;
use twox_hash::XxHash3_128;

use super::kotlin;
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

#[derive(Clone)]
pub(crate) struct Key {
    parts: Vec<String>,
    binaries: Vec<(PathBuf, String)>,
    candidates: BTreeSet<PathBuf>,
    watched: Vec<(PathBuf, Mark)>,
    whole_run: bool,
}

impl Key {
    pub(crate) fn new(settings: String) -> Self {
        Self {
            parts: vec![settings],
            binaries: Vec::new(),
            candidates: BTreeSet::new(),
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
        let path = std::env::var_os(tool.env)
            .map(PathBuf::from)
            .or_else(|| tool.installed_path().ok())?;
        self.binary(&path)
    }

    pub(crate) fn binary(&mut self, path: &Path) -> Option<()> {
        let stamp = stamp(path)?;
        self.binaries.push((path.to_path_buf(), stamp.clone()));
        self.part(Some(stamp))
    }

    pub(crate) fn java(&mut self) -> Option<()> {
        self.binary(kotlin::java()?)?;
        self.part(kotlin::java_version().map(ToOwned::to_owned))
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
        let is_yaml = |path: &&PathBuf| {
            path.extension()
                .is_some_and(|ext| ext == "yml" || ext == "yaml")
        };
        let mut queue: Vec<PathBuf> = self.candidates.iter().filter(is_yaml).cloned().collect();
        while let Some(path) = queue.pop() {
            let Some(text) = rasp_write::own_text(&path) else {
                continue;
            };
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
                    if reference.contains("://") || reference.contains(['*', '?', '[', '{']) {
                        return None;
                    }
                    if reference.starts_with("package:") {
                        continue;
                    }
                    if RUBY_CODE.contains(key) {
                        self.ruby_code(dir, &reference)?;
                    }
                    let target = dir.join(&reference);
                    if self.candidates.insert(target.clone()) {
                        queue.push(target);
                    }
                }
            }
        }
        Some(())
    }

    fn ruby_code(&mut self, dir: &Path, reference: &str) -> Option<()> {
        let Some(code) = ruby_file(dir, reference).and_then(|code| code.canonicalize().ok()) else {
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
                        queue.extend(code.filter_map(|path| path.canonicalize().ok()));
                    }
                }
                Loads::Beside | Loads::Elsewhere => return None,
            }
            let own = path.parent().unwrap_or_else(|| Path::new(""));
            let named = ruby_loads::required_beside(&text);
            let named = named.filter_map(|name| ruby_file(own, name)?.canonicalize().ok());
            queue.extend(named);
            for name in ruby_loads::required(&text) {
                let above = path.ancestors().skip(1).take(MOST_FOLDERS);
                queue.extend(above.filter_map(|dir| ruby_file(dir, name)?.canonicalize().ok()));
            }
        }
        self.files(read);
        let is_read = |path: &PathBuf| ["rb", "yml", "yaml"].iter().any(|ext| is(path, ext));
        self.files(
            beside
                .into_iter()
                .filter(|path| finds_others || is_read(path)),
        );
        Some(())
    }

    pub(crate) fn env(&mut self, prefixes: &[&str]) {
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
        for candidate in &self.candidates {
            let bytes = match contents(candidate) {
                Some(bytes) => bytes,
                None if matches!(candidate.try_exists(), Ok(false)) => continue,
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

pub(crate) fn contents(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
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
    named.into_iter().find(|path| path.is_file())
}

fn reference(item: &serde_yaml_ng::Value) -> Option<String> {
    let path = item.as_str().or_else(|| {
        let (_, settings) = item.as_mapping()?.iter().next()?;
        settings.get("require_path")?.as_str()
    });
    path.map(str::to_owned)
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
    use super::Key;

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
    fn inherited_files_that_cannot_be_named_turn_the_cache_off() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".rubocop.yml");
        let follows = |text: &str| {
            std::fs::write(&config, text).unwrap();
            let mut key = Key::new(String::new());
            key.file(config.clone());
            key.follow_yaml(&["inherit_from"]).is_some()
        };
        assert!(follows("inherit_from: base.yml\n"));
        assert!(!follows("inherit_from: cops/*.yml\n"));
        assert!(!follows(
            "<% if true %>\ninherit_from: base.yml\n<% end %>\n"
        ));
        std::fs::write(dir.path().join("base"), "inherit_from: cops/*.yml\n").unwrap();
        assert!(!follows("inherit_from: base\n"));
    }
}
