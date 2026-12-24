use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use regex::Regex;
use serde_yaml_ng::Value;

use super::{Formatter, Linter, dart, project_formatter, ruby, rust, swift, take_unusable};
use crate::fmt::turns_ktlint_off;
use crate::skipped::Skipped;

const RUBOCOP_LEAVES_OUT: [&str; 4] = ["node_modules/**/*", "tmp/**/*", "vendor/**/*", ".git/**/*"];

pub(super) fn to_lint(
    root: &Path,
    linter: Linter,
    mut files: Vec<PathBuf>,
    skipped: &mut Vec<Skipped>,
) -> Vec<PathBuf> {
    skipped.extend(take_unusable(root, linter, &mut files));
    let mut leave_out = |files: Vec<PathBuf>, reason: &str| {
        skipped.extend(
            files
                .iter()
                .map(|file| Skipped::by_design(&crate::engine::relative(root, file), reason)),
        );
    };
    match linter {
        Linter::Clippy => {
            let (packaged, outside): (Vec<_>, Vec<_>) =
                files.into_iter().partition(|file| rust::in_package(file));
            skipped.extend(rust::outside_a_package(root, &outside));
            let (templates, needed): (Vec<_>, Vec<_>) = packaged
                .into_iter()
                .partition(|file| rust::in_template(file));
            skipped.extend(rust::in_a_template(root, &templates));
            needed
        }
        Linter::Dart => {
            let needed = dart::in_scope(root, &files);
            let in_scope: HashSet<&PathBuf> = needed.iter().collect();
            files.retain(|file| !in_scope.contains(file));
            leave_out(files, "left out by analysis_options.yaml");
            needed
        }
        Linter::Rubocop => {
            let (excluded, needed) = files
                .into_iter()
                .partition(|file| rubocop_leaves_out(file, Some(root)));
            leave_out(excluded, "left out by RuboCop");
            needed
        }
        Linter::Ktlint => {
            let (disabled, needed) = files.into_iter().partition(|file| turns_ktlint_off(file));
            leave_out(disabled, "left out by .editorconfig");
            needed
        }
        _ => files,
    }
}

pub(super) fn is_left_alone(formatter: Formatter, path: &Path, text: Option<&str>) -> bool {
    let starts_with = |wanted: &str, before: &[&str]| {
        text.map_or_else(
            || crate::engine::read_text(path).is_ok_and(|text| opens_with(&text, wanted, before)),
            |text| opens_with(text, wanted, before),
        )
    };
    match formatter {
        Formatter::Ktlint => turns_ktlint_off(path) || !project_formatter::formats_kotlin(path),
        Formatter::SwiftFormat => {
            swift::leaves_alone(path) || starts_with("// swift-format-ignore-file", &["//"])
        }
        Formatter::Rustfmt => {
            rust::leaves_alone(path) || starts_with("#![rustfmt::skip]", &["//", "#!"])
        }
        Formatter::Rubocop => rubocop_leaves_out(path, None),
        _ => false,
    }
}

fn opens_with(text: &str, wanted: &str, before: &[&str]) -> bool {
    text.trim_start_matches('\u{feff}')
        .lines()
        .take_while(|line| {
            line.trim().is_empty() || before.iter().any(|sign| line.starts_with(sign))
        })
        .any(|line| line.trim_end() == wanted)
}

fn rubocop_leaves_out(path: &Path, root: Option<&Path>) -> bool {
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    let mut configs = ruby::config_folders(&path);
    let config = configs.next();
    if configs.next().is_some() {
        return false;
    }
    if let (Some(config), Some(root)) = (config, root)
        && !ruby::has_gemfile(config)
        && !std::path::absolute(root).is_ok_and(|root| root.starts_with(config))
    {
        return false;
    }
    let Some(rel) = config
        .or(root)
        .and_then(|dir| path.strip_prefix(dir).ok())
        .map(crate::slash::path)
    else {
        return false;
    };
    excludes(config).iter().any(|(literal, glob)| {
        *literal == rel || glob.as_ref().is_some_and(|glob| glob.is_match(&rel))
    })
}

type Excludes = Arc<[(String, Option<Regex>)]>;

fn excludes(config: Option<&Path>) -> Excludes {
    static KNOWN: LazyLock<Mutex<HashMap<Option<PathBuf>, Excludes>>> =
        LazyLock::new(Mutex::default);
    Arc::clone(
        KNOWN
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(config.map(Path::to_path_buf))
            .or_insert_with(|| {
                config
                    .map_or_else(
                        || Some(by_default()),
                        |dir| {
                            crate::engine::read_text(dir.join(ruby::CONFIG))
                                .ok()
                                .and_then(|text| listed(&text))
                        },
                    )
                    .unwrap_or_default()
                    .into_iter()
                    .map(|pattern| {
                        let pattern = pattern.strip_prefix("./").unwrap_or(&pattern).to_owned();
                        let glob = ruby_glob(&pattern);
                        (pattern, glob)
                    })
                    .collect()
            }),
    )
}

fn by_default() -> Vec<String> {
    RUBOCOP_LEAVES_OUT.map(str::to_owned).to_vec()
}

fn listed(text: &str) -> Option<Vec<String>> {
    if text.contains("<%") {
        return None;
    }
    let config: Value = serde_yaml_ng::from_str(text).ok()?;
    let Some(patterns) = config.get("AllCops").and_then(|cops| cops.get("Exclude")) else {
        let is_alone = ["inherit_from", "inherit_gem"]
            .iter()
            .all(|key| config.get(key).is_none());
        return is_alone.then(by_default);
    };
    Some(
        patterns
            .as_sequence()?
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
    )
}

fn ruby_glob(pattern: &str) -> Option<Regex> {
    if pattern.contains(['[', '\\', '{', '}']) {
        return None;
    }
    let mut regex = String::from("^");
    let mut parts = pattern.split('/').peekable();
    while let Some(part) = parts.next() {
        if part == "**" && parts.peek().is_some() {
            regex.push_str("(?:[^/.][^/]*/)*");
            continue;
        }
        for (at, char) in part.char_indices() {
            match (char, at) {
                ('*', 0) => regex.push_str("(?:[^/.][^/]*)?"),
                ('*', _) => regex.push_str("[^/]*"),
                ('?', 0) => regex.push_str("[^/.]"),
                ('?', _) => regex.push_str("[^/]"),
                _ => regex.push_str(&regex::escape(char.encode_utf8(&mut [0; 4]))),
            }
        }
        if parts.peek().is_some() {
            regex.push('/');
        }
    }
    regex.push('$');
    Regex::new(&regex).ok()
}

#[cfg(test)]
mod tests {
    use super::{by_default, listed, opens_with, ruby_glob};

    #[test]
    fn the_defaults_of_rubocop_hold_only_while_nothing_can_replace_them() {
        assert_eq!(listed("AllCops:\n  NewCops: enable\n"), Some(by_default()));
        assert_eq!(listed(""), Some(by_default()));
        for unknown in [
            "inherit_from: base.yml\n",
            "inherit_gem:\n  a: b.yml\n",
            "AllCops:\n  Exclude: <%= paths %>\n",
            "AllCops:\n  Exclude: a.rb\n",
            "AllCops: [\n",
        ] {
            assert_eq!(listed(unknown), None, "{unknown}");
        }
        assert_eq!(
            listed("inherit_from: base.yml\nAllCops:\n  Exclude:\n    - a.rb\n"),
            Some(vec!["a.rb".to_owned()])
        );
    }

    #[test]
    fn a_marker_counts_only_before_the_first_code() {
        let marker = "#![rustfmt::skip]";
        let before = ["//", "#!"];
        for (text, wanted) in [
            ("#![rustfmt::skip]\n", true),
            (
                "\u{feff}// a\r\n\r\n#![allow(dead_code)]\r\n#![rustfmt::skip]\r\n",
                true,
            ),
            ("fn a() {}\n#![rustfmt::skip]\n", false),
            ("/*\n#![rustfmt::skip]\n*/\n", false),
            (" #![rustfmt::skip]\n", false),
        ] {
            assert_eq!(opens_with(text, marker, &before), wanted, "{text}");
        }
    }

    #[test]
    fn a_ruby_glob_matches_what_rubocop_leaves_out() {
        for (pattern, path, wanted) in [
            ("db/schema.rb", "db/schema.rb", true),
            ("db/**/*", "db/a/b.rb", true),
            ("gen/**/*", "gen/b.rb", true),
            ("**/gen/*.rb", "a/b/gen/c.rb", true),
            ("**/gen/*.rb", "gen/c.rb", true),
            ("bin/*", "bin/rails", true),
            ("a?.rb", "ab.rb", true),
            ("db/**", "db/schema.rb", true),
            ("db/**", "db/migrate/x.rb", false),
            ("**/*", ".x.rb", false),
            ("**/*", ".a/x.rb", false),
            ("**/*", "a/.x.rb", false),
            ("?x.rb", ".x.rb", false),
            ("gen/*", "gen/a/b.rb", false),
            ("a.rb", "axrb", false),
            ("gen", "gen/a.rb", false),
            ("a/**b/c", "a/x/b/c", false),
            ("{a,b}.rb", "a.rb", false),
        ] {
            let matched = ruby_glob(pattern).is_some_and(|glob| glob.is_match(path));
            assert_eq!(matched, wanted, "{pattern} on {path}");
        }
    }
}
