use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use regex::bytes::Regex;

use super::fnmatch::{expand_braces, matches};
use super::path::{basename, expand, extname, glob, slashes};
use super::store::ConfigStore;
use super::value::Value;
use super::{Config, ConfigError};

struct RubyFiles {
    extensions: Vec<String>,
    names: Vec<String>,
}

impl RubyFiles {
    fn new(config: &Config) -> Self {
        let include = config
            .all_cops()
            .get("Include")
            .map(Value::strings)
            .unwrap_or_default();
        let (extensions, names): (Vec<String>, Vec<String>) = include
            .into_iter()
            .partition(|pattern| pattern.starts_with("**/*."));
        Self {
            extensions: extensions
                .iter()
                .map(|text| text.replacen("**/*", "", 1))
                .collect(),
            names: names
                .iter()
                .map(|text| text.replacen("**/", "", 1))
                .collect(),
        }
    }
}

struct Walk<'a> {
    excluded: &'a [String],
    files: Vec<String>,
}

impl Walk<'_> {
    fn is_excluded(&self, dir: &str) -> bool {
        self.excluded
            .iter()
            .any(|pattern| matches(pattern, dir, true))
    }

    fn visit(&mut self, dir: &str) {
        for entry in rasp_write::folder_if_allowed(Path::new(dir)) {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = format!("{}/{name}", dir.trim_end_matches('/'));
            let target = if kind.is_symlink() {
                let Ok(target) = std::fs::metadata(&path) else {
                    continue;
                };
                target.file_type()
            } else {
                kind
            };
            if target.is_file() {
                self.files.push(path);
            } else if target.is_dir()
                && !self.is_excluded(&format!("{path}/"))
                && !(kind.is_symlink() && self.is_loop(dir, &path))
            {
                self.visit(&path);
            }
        }
    }

    fn is_loop(&self, dir: &str, link: &str) -> bool {
        let real = |path: &str| std::fs::canonicalize(path).map(|path| slashes(&path));
        let (Ok(link), Ok(dir)) = (real(link), real(dir)) else {
            return true;
        };
        self.is_excluded(&format!("{link}/")) || dir.starts_with(&link)
    }
}

impl ConfigStore {
    pub fn target_files(&self, arguments: &[PathBuf]) -> Result<Vec<PathBuf>, ConfigError> {
        let ruby = RubyFiles::new(&*self.for_pwd()?);
        let cwd = &self.context.cwd;
        if arguments.is_empty() {
            return Ok(self
                .files_in(cwd, &ruby)?
                .into_iter()
                .map(PathBuf::from)
                .collect());
        }
        let mut files: Vec<String> = Vec::new();
        for argument in arguments {
            let argument = slashes(argument);
            let absolute = expand(&argument, cwd);
            if Path::new(&absolute).is_dir() {
                files.extend(self.files_in(&absolute, &ruby)?);
            } else {
                files.extend(self.explicit(&argument, &ruby)?);
            }
        }
        let mut seen = BTreeSet::new();
        files.retain(|file| seen.insert(file.clone()));
        Ok(files.into_iter().map(PathBuf::from).collect())
    }

    fn files_in(&self, base: &str, ruby: &RubyFiles) -> Result<Vec<String>, ConfigError> {
        let config = self.for_dir(Path::new(base))?;
        let excluded = excluded_dirs(&config, base);
        let mut walk = Walk {
            excluded: &excluded,
            files: Vec::new(),
        };
        walk.visit(base);
        let hidden = basename(base).starts_with('.');
        let prefix = format!("{}/", base.trim_end_matches('/'));
        let mut files = Vec::new();
        for file in walk.files {
            let inside = file.strip_prefix(&prefix).unwrap_or(&file);
            let hidden_file = inside.starts_with('.') || inside.contains("/.");
            let path = Path::new(&file);
            let wanted = if hidden {
                self.is_ruby(&file, ruby)?
            } else {
                !config.file_excluded(path)
                    && ((!hidden_file && self.is_ruby(&file, ruby)?)
                        || config.file_to_include(path))
            };
            if wanted {
                files.push(file);
            }
        }
        files.sort_unstable();
        Ok(files)
    }

    fn explicit(&self, argument: &str, ruby: &RubyFiles) -> Result<Vec<String>, ConfigError> {
        let options = &self.context.options;
        let cwd = &self.context.cwd;
        let found = if argument.contains('*') {
            glob(argument, cwd)
        } else {
            vec![argument.to_owned()]
        };
        let mut files = Vec::new();
        for file in found.iter().map(|file| expand(file, cwd)) {
            let path = Path::new(&file);
            if (options.only_recognized_file_types || options.force_exclusion)
                && !self.is_ruby(&file, ruby)?
                && !self.for_pwd()?.file_to_include(path)
            {
                continue;
            }
            if path.is_dir() {
                continue;
            }
            if options.force_exclusion {
                let config = if options.ignore_parent_exclusion {
                    self.for_file(path)?
                } else {
                    self.for_pwd()?
                };
                if config.file_excluded(path) {
                    continue;
                }
            }
            files.push(file);
        }
        Ok(files)
    }

    fn is_ruby(&self, file: &str, ruby: &RubyFiles) -> Result<bool, ConfigError> {
        let extension = extname(file);
        if ruby.extensions.iter().any(|known| known == extension)
            || ruby.names.iter().any(|name| name == basename(file))
        {
            return Ok(true);
        }
        if !extension.is_empty() {
            return Ok(false);
        }
        let Some(line) = first_line(file).filter(|line| !line.is_empty()) else {
            return Ok(false);
        };
        let config = self.for_file(Path::new(file))?;
        if !line.windows(2).any(|pair| pair == b"#!") || std::str::from_utf8(&line).is_err() {
            return Ok(false);
        }
        let interpreters = config
            .all_cops()
            .get("RubyInterpreters")
            .map(Value::strings);
        let pattern = format!("#!.*({})", interpreters.unwrap_or_default().join("|"));
        Regex::new(&pattern)
            .map(|pattern| pattern.is_match(&line))
            .map_err(|error| ConfigError::Unsupported(format!("AllCops/RubyInterpreters: {error}")))
    }
}

fn first_line(file: &str) -> Option<Vec<u8>> {
    let mut line = Vec::new();
    let path = Path::new(file);
    let read = rasp_write::once_let_go(path, || {
        line.clear();
        BufReader::new(std::fs::File::open(path)?).read_until(b'\n', &mut line)
    });
    rasp_write::named(path, read).map(|_| line)
}

fn excluded_dirs(config: &Config, base: &str) -> Vec<String> {
    let exclude = config
        .all_cops()
        .get("Exclude")
        .and_then(Value::as_array)
        .unwrap_or_default();
    let patterns: Vec<String> = exclude
        .iter()
        .filter_map(Value::as_str)
        .filter(|pattern| pattern.ends_with("/**/*"))
        .map(|pattern| pattern.replacen(&format!("{base}/"), "", 1))
        .collect();
    expand_braces(&format!("{base}/{{{}}}", patterns.join(",")))
}
