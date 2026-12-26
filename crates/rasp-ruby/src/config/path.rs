use std::collections::HashSet;
use std::path::Path;

use super::ConfigError;
use super::fnmatch::{expand_braces, fnmatch, has_glob};
use super::value::{Regexp, Value};
use crate::ruby_regex::Regexp as Regex;

pub(crate) fn slashes(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        without_prefix(&text.replace('\\', "/"))
    } else {
        text.into_owned()
    }
}

fn without_prefix(path: &str) -> String {
    let Some(rest) = path.strip_prefix("//?/") else {
        return path.to_owned();
    };
    rest.strip_prefix("UNC/")
        .map_or_else(|| rest.to_owned(), |share| format!("//{share}"))
}

pub(super) fn is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.first() == Some(&b'/')
        || (bytes.len() > 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && bytes[2] == b'/')
}

pub(super) fn join(base: &str, path: &str) -> String {
    format!(
        "{}/{}",
        base.trim_end_matches('/'),
        path.trim_start_matches('/')
    )
}

pub(super) fn expand(path: &str, base: &str) -> String {
    let full = if is_absolute(path) {
        path.to_owned()
    } else {
        format!("{base}/{path}")
    };
    let is_share = cfg!(windows) && full.starts_with("//");
    let (drive, rest) = if is_share {
        ("/", &full[1..])
    } else {
        full.split_at(full.find('/').unwrap_or(0))
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    format!("{drive}/{}", parts.join("/"))
}

fn is_drive(path: &str) -> bool {
    matches!(path.as_bytes(), [letter, b':'] if letter.is_ascii_alphabetic())
}

pub(super) fn dirname(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(at) => {
            let dir = trimmed[..at].trim_end_matches('/');
            if dir.is_empty() {
                "/"
            } else if is_drive(dir) {
                &path[..3]
            } else {
                dir
            }
        }
        None if is_drive(trimmed) => path.get(..3).unwrap_or(path),
        None if trimmed.is_empty() && !path.is_empty() => "/",
        None => ".",
    }
}

pub(super) fn basename(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}

pub(super) fn extname(path: &str) -> &str {
    let name = basename(path);
    let stem = name.trim_start_matches('.');
    stem.rfind('.').map_or("", |at| &stem[at..])
}

pub(super) fn relative(path: &str, base: &str, cwd: &str) -> String {
    if let Some(rest) = path.strip_prefix(base) {
        let mut chars = rest.chars();
        chars.next();
        return chars.as_str().to_owned();
    }
    let path = expand(path, cwd);
    let base = expand(base, cwd);
    let path: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let base: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();
    let common = path.iter().zip(&base).take_while(|(a, b)| a == b).count();
    let mut parts = vec![".."; base.len() - common];
    parts.extend(&path[common..]);
    if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

pub(super) fn parents(start: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(start), |dir| {
        let parent = dirname(dir);
        (parent.len() < dir.len()).then_some(parent)
    })
}

pub(super) fn find_upwards<'a>(
    name: &str,
    start: &'a str,
    stop: Option<&str>,
) -> impl Iterator<Item = String> + use<'a> {
    let mut dirs = Vec::new();
    for dir in parents(start) {
        dirs.push(dir);
        if Some(dir) == stop {
            break;
        }
    }
    let name = name.to_owned();
    dirs.into_iter()
        .map(move |dir| join(dir, &name))
        .filter(|file| Path::new(file).exists())
}

fn hidden_file(path: &str) -> bool {
    path.rfind('/')
        .is_some_and(|at| path[at + 1..].starts_with('.'))
}

fn hidden_dir(path: &str) -> bool {
    dirname(path).split('/').any(|dir| dir.starts_with('.'))
}

fn string_matches(pattern: &str, path: &str, cwd: &str, with_hidden: bool) -> bool {
    if pattern == path {
        return true;
    }
    let expanded;
    let mut pattern = pattern;
    if has_glob(pattern) {
        if pattern.starts_with("..") {
            expanded = expand(pattern, cwd);
            pattern = &expanded;
        }
        if fnmatch(pattern, path, with_hidden) {
            return true;
        }
    }
    hidden_file(path) && fnmatch(pattern, path, true) && !hidden_dir(path)
}

#[derive(Debug)]
enum Pattern {
    Text(String),
    Regexp { regex: Regex, text: String },
}

impl Pattern {
    fn text(&self) -> &str {
        match self {
            Self::Text(text) | Self::Regexp { text, .. } => text,
        }
    }

    fn matches(&self, path: &str, cwd: &str) -> bool {
        self.matches_with(path, cwd, false)
    }

    fn matches_with(&self, path: &str, cwd: &str, with_hidden: bool) -> bool {
        match self {
            Self::Text(text) => string_matches(text, path, cwd, with_hidden),
            Self::Regexp { regex, .. } => regex.is_match(path),
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Patterns {
    exact: HashSet<String>,
    patterns: Vec<Pattern>,
}

impl Patterns {
    pub(super) fn new(value: &Value, place: &str) -> Result<Self, ConfigError> {
        let Value::Array(items) = value else {
            return Err(ConfigError::Invalid(format!(
                "{place} is not a list of patterns"
            )));
        };
        let mut out = Self::default();
        for item in items {
            match item {
                Value::Str(text) if has_glob(text) => {
                    out.patterns.push(Pattern::Text(text.clone()));
                }
                Value::Str(text) => {
                    out.exact.insert(text.clone());
                }
                Value::Regexp(regexp) => out.patterns.push(Pattern::Regexp {
                    regex: compile(regexp).map_err(|error| {
                        ConfigError::Unsupported(format!(
                            "the regular expression {} in {place}: {error}",
                            item.inspect()
                        ))
                    })?,
                    text: regexp.to_string(),
                }),
                _ => {}
            }
        }
        Ok(out)
    }

    pub(super) fn matches(&self, path: &str, cwd: &str) -> bool {
        self.exact.contains(path) || self.patterns.iter().any(|item| item.matches(path, cwd))
    }

    pub(super) fn matches_absolute(&self, path: &str, cwd: &str) -> bool {
        self.exact
            .iter()
            .any(|text| needs_absolute(text) && string_matches(text, path, cwd, false))
            || self
                .patterns
                .iter()
                .any(|item| needs_absolute(item.text()) && item.matches(path, cwd))
    }

    pub(super) fn matches_each(&self, relative: &str, absolute: &str, cwd: &str) -> bool {
        self.matches_some(relative, absolute, cwd, |_| true)
    }

    pub(super) fn matches_some(
        &self,
        relative: &str,
        absolute: &str,
        cwd: &str,
        relevant: impl Fn(&str) -> bool,
    ) -> bool {
        self.matches_with(relative, absolute, cwd, relevant, false)
    }

    pub(super) fn matches_hidden(&self, relative: &str, absolute: &str, cwd: &str) -> bool {
        self.matches_with(relative, absolute, cwd, |_| true, true)
    }

    fn matches_with(
        &self,
        relative: &str,
        absolute: &str,
        cwd: &str,
        relevant: impl Fn(&str) -> bool,
        with_hidden: bool,
    ) -> bool {
        let pick = |text: &str| {
            if needs_absolute(text) || relative.starts_with("..") {
                absolute
            } else {
                relative
            }
        };
        self.exact
            .iter()
            .any(|text| relevant(text) && string_matches(text, pick(text), cwd, with_hidden))
            || self.patterns.iter().any(|item| {
                relevant(item.text()) && item.matches_with(pick(item.text()), cwd, with_hidden)
            })
    }

    pub(super) fn may_match_hidden(&self) -> bool {
        self.exact.iter().any(|text| names_hidden(text))
            || self.patterns.iter().any(|item| match item {
                Pattern::Text(text) => names_hidden(text),
                Pattern::Regexp { .. } => true,
            })
    }
}

fn needs_absolute(pattern: &str) -> bool {
    is_absolute(pattern) || pattern.starts_with("..")
}

fn names_hidden(pattern: &str) -> bool {
    pattern.starts_with('.') || pattern.contains("/.")
}

fn compile(regexp: &Regexp) -> Result<Regex, String> {
    let flags: String = [
        (regexp.ignore_case, 'i'),
        (regexp.multiline, 'm'),
        (regexp.extended, 'x'),
    ]
    .into_iter()
    .filter_map(|(is_set, flag)| is_set.then_some(flag))
    .collect();
    Regex::compile(&regexp.source, &flags)
}

pub(super) fn glob(pattern: &str, cwd: &str) -> Vec<String> {
    let mut out = Vec::new();
    for pattern in expand_braces(pattern) {
        let (mut found, rest) = if is_absolute(&pattern) {
            let at = pattern.find('/').unwrap_or(0) + 1;
            (vec![pattern[..at].to_owned()], pattern[at..].to_owned())
        } else {
            (vec![String::new()], pattern)
        };
        let segments: Vec<&str> = rest.split('/').filter(|part| !part.is_empty()).collect();
        for (index, segment) in segments.iter().enumerate() {
            let last = index + 1 == segments.len() && !rest.ends_with('/');
            found = found
                .iter()
                .flat_map(|dir| glob_segment(dir, segment, last, cwd))
                .collect();
        }
        found.sort_by(|a, b| a.split('/').cmp(b.split('/')));
        found.dedup();
        out.append(&mut found);
    }
    out
}

fn glob_segment(dir: &str, segment: &str, last: bool, cwd: &str) -> Vec<String> {
    let place = |path: &str| expand(path, cwd);
    if segment == "**" && !last {
        let mut out = vec![dir.to_owned()];
        let mut at = 0;
        while at < out.len() {
            let parent = out[at].clone();
            let children = names(&place(&parent))
                .into_iter()
                .filter(|name| !name.starts_with('.'));
            let is_dir =
                |path: &String| std::fs::symlink_metadata(place(path)).is_ok_and(|m| m.is_dir());
            out.extend(
                children
                    .map(|name| format!("{parent}{name}/"))
                    .filter(is_dir),
            );
            at += 1;
        }
        return out;
    }
    let suffix = if last { "" } else { "/" };
    let candidates: Vec<String> = if has_glob(segment) {
        names(&place(dir))
            .into_iter()
            .filter(|name| fnmatch(segment, name, false))
            .collect()
    } else {
        vec![segment.replace('\\', "")]
    };
    candidates
        .into_iter()
        .map(|name| format!("{dir}{name}{suffix}"))
        .filter(|path| {
            let path = place(path);
            if last {
                Path::new(&path).exists()
            } else {
                Path::new(&path).is_dir()
            }
        })
        .collect()
}

pub(super) fn names(dir: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_unstable();
    names
}
