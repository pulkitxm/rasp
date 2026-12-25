use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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
        self.part(answer(Command::new(binary).args(args).current_dir(dir)))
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
        let is_yaml = |path: &&PathBuf| {
            path.extension()
                .is_some_and(|ext| ext == "yml" || ext == "yaml")
        };
        let mut queue: Vec<PathBuf> = self.candidates.iter().filter(is_yaml).cloned().collect();
        while let Some(path) = queue.pop() {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if text.contains("<%") {
                return None;
            }
            let serde_yaml_ng::Value::Mapping(map) = serde_yaml_ng::from_str(&text).ok()? else {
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
        let Some(code) = ruby_file(dir, reference) else {
            return Some(());
        };
        let folder = code.parent().and_then(|folder| folder.canonicalize().ok());
        let own = dir.canonicalize().is_ok_and(|dir| {
            folder
                .as_ref()
                .is_some_and(|folder| dir.starts_with(folder))
        });
        if self.required_code(code) {
            return None;
        }
        let Some(folder) = folder.filter(|_| !own) else {
            return Some(());
        };
        let beside = ignore::WalkBuilder::new(folder)
            .standard_filters(false)
            .follow_links(true)
            .build()
            .flatten()
            .map(ignore::DirEntry::into_path)
            .filter(|path| {
                path.extension()
                    .is_some_and(|ext| ["rb", "yml", "yaml"].iter().any(|read| ext == *read))
            });
        self.files(beside);
        Some(())
    }

    fn required_code(&mut self, named: PathBuf) -> bool {
        let mut loads_more = false;
        let mut found = vec![named];
        let mut next = 0;
        while let Some(path) = found.get(next).cloned() {
            next += 1;
            let text = std::fs::read(&path).unwrap_or_default();
            let folder = path.parent().unwrap_or_else(|| Path::new(""));
            let text = String::from_utf8_lossy(&text);
            loads_more |= loads_unnamed_code(&text, folder);
            for name in required_beside(&text) {
                let code = ruby_file(folder, name).and_then(|code| code.canonicalize().ok());
                found.extend(code.filter(|code| !found.contains(code)));
            }
        }
        self.files(found);
        loads_more
    }

    pub(crate) fn env(&mut self, prefixes: &[&str]) {
        let mut env: Vec<String> = std::env::vars()
            .filter(|(key, _)| prefixes.iter().any(|prefix| key.starts_with(prefix)))
            .map(|(key, value)| format!("{key}={value}"))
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
            if let Ok(bytes) = std::fs::read(&candidate) {
                if reject(&candidate, &bytes) {
                    return None;
                }
                self.parts.push(format!(
                    "{}={:x}",
                    candidate.display(),
                    XxHash3_128::oneshot(&bytes)
                ));
            }
        }
        let parts: Vec<&str> = self.parts.iter().map(String::as_str).collect();
        Some(crate::cache::namespace(name, &parts))
    }
}

pub(crate) fn answer(command: &mut Command) -> Option<String> {
    let output = command
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let told = [&output.stdout, &output.stderr].map(|part| String::from_utf8_lossy(part));
    Some(told.concat())
}

const RUBY_CODE: [&str; 2] = ["require", "plugins"];

fn ruby_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let named = [dir.join(format!("{name}.rb")), dir.join(name)];
    named.into_iter().find(|path| path.is_file())
}

const MOST_FOLDERS: usize = 8;

fn pattern(text: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(text).expect("the pattern is valid")
}

static LOADS_BY_CODE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"\bDir\b|\bautoload\b|\$LOAD_PATH|\$:|\b__dir__\b|\b__FILE__\b",
        r"|\b(?:File|IO)\.(?:binread|exist|foreach|open|read)|\.read(?:lines)?\b",
        r"|\binject_defaults!|\bload_(?:file|yaml)|\bopen[ \t]*\(",
        r#"|\b(?:load|open)[ \t]*\(?[ \t]*['"]|(?m:^|[;{|&=(])[ \t]*load\b"#,
        r#"|\brequire(?:_relative)?\b[ \t(]*(?:[^\s'"(_]|"[^"\n]*#\{)"#,
        r#"|\brequire(?:_relative)?\b[ \t(]*(?:'[^'\n]*'|"[^"\n]*")[ \t]*[+%]"#,
    ))
});
static COMMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^[ \t]*#[^\n]*"));
static REQUIRED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"\brequire[ \t(]*['"]([^'"\n]+)['"]"#));

fn loads_unnamed_code(code: &str, folder: &Path) -> bool {
    let is_beside = |name: &str| {
        folder
            .ancestors()
            .take(MOST_FOLDERS)
            .any(|dir| ruby_file(dir, name).is_some())
    };
    LOADS_BY_CODE.is_match(&COMMENT.replace_all(code, ""))
        || REQUIRED
            .captures_iter(code)
            .filter_map(|found| found.get(1))
            .any(|name| is_beside(name.as_str()))
}

fn required_beside(code: &str) -> impl Iterator<Item = &str> {
    code.split("require_relative").skip(1).filter_map(|after| {
        let after = after.trim_start_matches([' ', '\t', '(']);
        let quote = after.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
        after.get(1..)?.split(quote).next()
    })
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
            "# These cops load quickly\n  # and read Dir\nMSG = 'Do not load it with `open`.'\n",
        ] {
            assert!(caches(named), "{named}");
        }
        for unnamed in [
            "Dir[File.join(__dir__, 'cops', '*.rb')].each { |file| require file }\n",
            "require File.expand_path('beside', __dir__)\n",
            "load \"#{__dir__}/beside.rb\"\n",
            "require \"#{__dir__}/beside\"\n",
            "require 'beside'\n",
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
