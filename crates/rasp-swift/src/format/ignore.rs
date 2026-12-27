use std::path::{Path, PathBuf};

use super::config_file::{SWIFT_FORMAT_FILENAME, standardized};
use crate::characters::characters;
use crate::lint::scope::with_slashes;

pub const SWIFT_FORMAT_IGNORE_FILENAME: &str = ".swift-format-ignore";

pub fn is_ignored(path: &Path) -> Result<bool, PathBuf> {
    let Some(file) = standardized(path) else {
        return Ok(false);
    };
    let mut should_ignore = false;
    for directory in directories_with_ignore_files(&file).into_iter().rev() {
        let list = directory.join(SWIFT_FORMAT_IGNORE_FILENAME);
        let Some(content) = rasp_write::own_file(&list) else {
            if rasp_write::is_there(&list) {
                return Err(list);
            }
            continue;
        };
        let Ok(content) = String::from_utf8(content) else {
            continue;
        };
        let Ok(relative_path) = file.strip_prefix(directory) else {
            continue;
        };
        let relative_path = with_slashes(relative_path);
        for pattern in ignore_patterns(&content) {
            if pattern.matches(&relative_path) {
                should_ignore = !pattern.is_negation;
            }
        }
    }
    Ok(should_ignore)
}

fn directories_with_ignore_files(file: &Path) -> Vec<&Path> {
    let mut directories = Vec::new();
    for directory in file.ancestors().skip(1) {
        if rasp_write::may_exist(&directory.join(SWIFT_FORMAT_IGNORE_FILENAME)) {
            directories.push(directory);
        }
        if rasp_write::may_exist(&directory.join(SWIFT_FORMAT_FILENAME)) {
            break;
        }
    }
    directories
}

fn ignore_patterns(content: &str) -> impl Iterator<Item = GitIgnorePattern<'_>> {
    content
        .split(|c| matches!(c, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}'))
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .filter_map(GitIgnorePattern::new)
}

#[derive(Clone, Copy, Debug)]
struct GitIgnorePattern<'a> {
    is_negation: bool,
    is_directory_only: bool,
    match_pattern: &'a str,
}

impl<'a> GitIgnorePattern<'a> {
    fn new(pattern: &'a str) -> Option<Self> {
        let without_negation = pattern.strip_prefix('!');
        let pattern = without_negation.unwrap_or(pattern);
        let without_slash = pattern.strip_suffix('/');
        let match_pattern = without_slash.unwrap_or(pattern);
        (!match_pattern.is_empty()).then_some(Self {
            is_negation: without_negation.is_some(),
            is_directory_only: without_slash.is_some(),
            match_pattern,
        })
    }

    fn matches(&self, path: &str) -> bool {
        if self.is_directory_only {
            path.match_indices('/')
                .filter_map(|(index, _)| path.get(..index))
                .any(|directory| advanced_match(directory, self.match_pattern))
        } else {
            advanced_match(path, self.match_pattern)
        }
    }
}

fn advanced_match(path: &str, pattern: &str) -> bool {
    if let Some(absolute_pattern) = pattern.strip_prefix('/') {
        simple_match(path, absolute_pattern)
    } else if pattern.contains("**") {
        double_asterisk_match(path, pattern)
    } else if pattern.contains('/') {
        simple_match(path, pattern)
    } else {
        let filename = path.rsplit('/').next().unwrap_or(path);
        simple_match(filename, pattern)
    }
}

fn double_asterisk_match(path: &str, pattern: &str) -> bool {
    let mut parts = pattern.split("**");
    let (Some(prefix), Some(suffix), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let suffix = suffix.strip_prefix('/').unwrap_or(suffix);
    if prefix.is_empty() {
        return path.ends_with(suffix) || simple_match(path, suffix);
    }
    let prefix = prefix.strip_suffix('/').unwrap_or(prefix);
    let Some(remainder) = path
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return false;
    };
    suffix.is_empty()
        || simple_match(remainder, suffix)
        || remainder
            .match_indices('/')
            .filter_map(|(index, _)| remainder.get(index + 1..))
            .any(|rest| simple_match(rest, suffix))
}

fn simple_match(path: &str, pattern: &str) -> bool {
    if pattern.contains(['*', '?']) {
        glob_match(path, pattern)
    } else {
        path == pattern
    }
}

fn glob_match(path: &str, pattern: &str) -> bool {
    let mut reaches_start = true;
    let mut reached: Vec<_> = characters(path)
        .map(|character| (character, false))
        .collect();
    for expected in characters(pattern) {
        let mut reaches_previous = reaches_start;
        if expected == "*" {
            for (character, is_reached) in &mut reached {
                *is_reached |= reaches_previous && *character != "/";
                reaches_previous = *is_reached;
            }
        } else {
            for (character, is_reached) in &mut reached {
                let is_match = if expected == "?" {
                    *character != "/"
                } else {
                    *character == expected
                };
                reaches_previous = std::mem::replace(is_reached, reaches_previous && is_match);
            }
            reaches_start = false;
        }
    }
    reached
        .last()
        .map_or(reaches_start, |(_, is_reached)| *is_reached)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(pattern: &str, path: &str) -> bool {
        GitIgnorePattern::new(pattern).is_some_and(|pattern| pattern.matches(path))
    }

    #[test]
    fn names_match_the_last_component_only() {
        assert!(matches("a.swift", "x/y/a.swift"));
        assert!(matches("*.swift", "x/y/a.swift"));
        assert!(matches("?.swift", "x/a.swift"));
        assert!(!matches("x", "x/a.swift"));
        assert!(!matches("??.swift", "x/a.swift"));
    }

    #[test]
    fn directory_patterns_match_every_file_below() {
        assert!(matches("build/", "build/a.swift"));
        assert!(matches("build/", "x/build/y/a.swift"));
        assert!(!matches("build/", "x/build"));
        assert!(matches("x/build/", "x/build/a.swift"));
        assert!(!matches("x/build/", "y/x/build/a.swift"));
        assert!(matches("/x/", "x/a.swift"));
        assert!(!matches("/x/", "y/x/a.swift"));
    }

    #[test]
    fn single_stars_stop_at_slashes() {
        assert!(matches("x/*.swift", "x/a.swift"));
        assert!(!matches("x/*.swift", "x/y/a.swift"));
        assert!(!matches("x*a.swift", "x/a.swift"));
        assert!(matches("/x/*/a*c?.swift", "x/y/abcd.swift"));
    }

    #[test]
    fn double_stars_cross_slashes() {
        assert!(matches("**", "x/a.swift"));
        assert!(matches("**/a.swift", "x/y/a.swift"));
        assert!(matches("**/a.swift", "x/ba.swift"));
        assert!(!matches("**/*.swift", "x/a.swift"));
        assert!(matches("x/**", "x/y/a.swift"));
        assert!(matches("x/**/a*", "x/y/z/ab.swift"));
        assert!(!matches("x/**/a*", "y/x/z/ab.swift"));
        assert!(!matches("x/**/y/**", "x/y/a.swift"));
    }

    #[test]
    fn comments_and_empty_patterns_are_skipped() {
        let patterns: Vec<_> = ignore_patterns(" # a\n\n!\n/\n!/\n !b/ \r\nc")
            .map(|p| (p.match_pattern, p.is_negation, p.is_directory_only))
            .collect();
        assert_eq!(patterns, [("b", true, true), ("c", false, false)]);
    }

    #[test]
    fn the_closest_ignore_file_has_the_last_word() {
        let root = std::env::temp_dir().join(format!("rasp-swift-ignore-{}", std::process::id()));
        let nested = root.join("a/b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(root.join(SWIFT_FORMAT_IGNORE_FILENAME), "a/b/x*\ny.swift\n").unwrap();
        std::fs::write(nested.join(SWIFT_FORMAT_IGNORE_FILENAME), "!x1.swift\n").unwrap();
        assert_eq!(is_ignored(&nested.join("x1.swift")), Ok(false));
        assert_eq!(is_ignored(&nested.join("x2.swift")), Ok(true));
        assert_eq!(is_ignored(&nested.join("../y.swift")), Ok(true));
        std::fs::write(nested.join(SWIFT_FORMAT_FILENAME), "{}").unwrap();
        assert_eq!(is_ignored(&nested.join("x2.swift")), Ok(false));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
