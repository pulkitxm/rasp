use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde_yaml_ng::Value;

use super::{Formatter, Linter, dart, project_formatter, proto, ruby, rust, swift, take_unusable};
use crate::fmt::{LeftAlone, turns_ktlint_off};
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
    let files = match linter {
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
        Linter::Rubocop => {
            let (excluded, needed) = files
                .into_iter()
                .partition(|file| rubocop_leaves_out(file, Some(root)));
            leave_out(excluded, ruby::LEFT_OUT);
            needed
        }
        _ => files,
    };
    in_scope(root, linter, files, skipped)
}

pub(super) fn in_scope(
    root: &Path,
    linter: Linter,
    files: Vec<PathBuf>,
    skipped: &mut Vec<Skipped>,
) -> Vec<PathBuf> {
    let (needed, reason) = match linter {
        Linter::Dart => (
            dart::in_scope(root, &files),
            "left out by analysis_options.yaml",
        ),
        Linter::Swiftlint => (swift::in_scope(root, &files), "left out by .swiftlint.yml"),
        Linter::Ktlint => (with_ktlint(&files), "left out by .editorconfig"),
        Linter::Buf => (proto::in_scope(root, &files), "left out by buf.yaml"),
        _ => return files,
    };
    if needed.len() < files.len() {
        let known: HashSet<&PathBuf> = needed.iter().collect();
        skipped.extend(
            files
                .iter()
                .filter(|file| !known.contains(file))
                .map(|file| Skipped::by_design(&crate::engine::relative(root, file), reason)),
        );
    }
    needed
}

fn with_ktlint(files: &[PathBuf]) -> Vec<PathBuf> {
    let mut known = HashMap::new();
    files
        .iter()
        .filter(|file| {
            let is_named = std::path::absolute(file).is_ok_and(|file| {
                file.parent()
                    .is_some_and(|dir| names_ktlint(dir, &mut known))
            });
            !is_named || !turns_ktlint_off(file)
        })
        .cloned()
        .collect()
}

fn names_ktlint(dir: &Path, known: &mut HashMap<PathBuf, bool>) -> bool {
    if let Some(is_named) = known.get(dir) {
        return *is_named;
    }
    let is_named = std::fs::read(dir.join(".editorconfig"))
        .is_ok_and(|text| memchr::memmem::find(&text, b"ktlint").is_some())
        || dir
            .parent()
            .is_some_and(|parent| names_ktlint(parent, known));
    _ = known.insert(dir.to_path_buf(), is_named);
    is_named
}

pub(super) fn formatted_here(formatter: Formatter, path: &Path) -> Result<(), LeftAlone> {
    match formatter {
        Formatter::Ktlint => project_formatter::kotlin_by_ktlint(path),
        Formatter::SwiftFormat => swift::by_swift_format(path),
        _ => Ok(()),
    }
}

pub(super) fn is_left_alone(formatter: Formatter, path: &Path, text: Option<&str>) -> bool {
    let is_marked = |has_marker: fn(&str) -> bool| {
        text.map_or_else(
            || std::fs::read_to_string(path).is_ok_and(|text| has_marker(&text)),
            has_marker,
        )
    };
    match formatter {
        Formatter::Ktlint => turns_ktlint_off(path),
        Formatter::SwiftFormat => is_marked(swift_ignores),
        Formatter::Rustfmt => rust::leaves_alone(path) || is_marked(rustfmt_skips),
        Formatter::Rubocop => rubocop_leaves_out(path, None),
        _ => false,
    }
}

fn swift_ignores(text: &str) -> bool {
    let mut lines = text.lines();
    let is_marked = !text.starts_with(['\n', '\r'])
        && lines
            .by_ref()
            .take_while(|line| line.is_empty() || line.starts_with("//"))
            .any(|line| line == "// swift-format-ignore-file");
    is_marked && lines.any(|line| !line.trim().is_empty())
}

fn rustfmt_skips(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let is_plain = |line: &str| {
        let is_attribute = line.starts_with("#![")
            && line.ends_with(']')
            && !line.contains('"')
            && !line.contains("/*");
        let is_comment = line.starts_with("//") && !line.starts_with("///");
        line.is_empty() || is_attribute || is_comment
    };
    text.lines()
        .map(str::trim_end)
        .enumerate()
        .take_while(|(at, line)| is_plain(line) || (*at == 0 && line.starts_with("#!/")))
        .any(|(_, line)| line == "#![rustfmt::skip]")
}

fn rubocop_leaves_out(path: &Path, root: Option<&Path>) -> bool {
    let Some(path) = std::path::absolute(path).ok().filter(|path| {
        !path
            .components()
            .any(|part| part == std::path::Component::ParentDir)
    }) else {
        return false;
    };
    let root = root.and_then(|root| std::path::absolute(root).ok());
    let mut configs = ruby::config_folders(&path);
    let config = configs.next();
    let is_run_elsewhere = match (config, &root) {
        (Some(config), Some(root)) => config != root && !ruby::has_gemfile(config),
        (Some(_), None) => false,
        (None, _) => ruby::has_user_config(),
    };
    let Some(dir) = config.or(root.as_deref()) else {
        return false;
    };
    let has_project_inside = path
        .ancestors()
        .skip(1)
        .take_while(|folder| *folder != dir)
        .any(|folder| ruby::has_gemfile(folder) || folder.join(".git").exists());
    if configs.next().is_some()
        || is_run_elsewhere
        || has_project_inside
        || config.is_some_and(ruby::is_home)
        || ruby::has_other_settings(&path)
        || crate::slash::path(dir).contains(GLOB_SIGNS)
        || crate::slash::path(dir).contains(['*', '?'])
    {
        return false;
    }
    let Ok(rel) = path.strip_prefix(dir).map(crate::slash::path) else {
        return false;
    };
    excludes(config)
        .iter()
        .any(|pattern| ruby_glob(pattern, &rel))
}

type Excludes = Arc<[String]>;

fn excludes(config: Option<&Path>) -> Excludes {
    static KNOWN: LazyLock<Mutex<HashMap<Option<String>, Excludes>>> =
        LazyLock::new(Mutex::default);
    let text = match config.map(|dir| crate::engine::read_text(dir.join(ruby::CONFIG))) {
        Some(Err(_)) => return Arc::default(),
        Some(Ok(text)) => Some(text),
        None => None,
    };
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(excludes) = known.get(&text) {
        return Arc::clone(excludes);
    }
    let excludes: Excludes = text
        .as_deref()
        .map_or_else(|| Some(by_default()), listed)
        .unwrap_or_default()
        .into();
    drop(known.insert(text, Arc::clone(&excludes)));
    excludes
}

fn by_default() -> Vec<String> {
    RUBOCOP_LEAVES_OUT.map(str::to_owned).to_vec()
}

fn listed(text: &str) -> Option<Vec<String>> {
    if text.contains("<%") || text.contains("<<") {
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
            .filter_map(|pattern| match pattern {
                Value::String(pattern) => Some(pattern.clone()),
                _ => None,
            })
            .collect(),
    )
}

const GLOB_SIGNS: [char; 5] = ['[', ']', '{', '}', '\\'];

fn ruby_glob(pattern: &str, path: &str) -> bool {
    let pattern = pattern.strip_prefix("./").unwrap_or(pattern);
    if pattern == path {
        return true;
    }
    if pattern.contains(GLOB_SIGNS) {
        return false;
    }
    let mut parts: Vec<&str> = pattern.split('/').collect();
    parts.dedup_by(|next, part| *next == "**" && *part == "**");
    let names: Vec<&str> = path.split('/').collect();
    parts_match(&parts, &names)
}

fn parts_match(parts: &[&str], names: &[&str]) -> bool {
    let (Some((part, more)), Some((name, below))) = (parts.split_first(), names.split_first())
    else {
        return parts.is_empty() && names.is_empty();
    };
    if *part == "**" && !more.is_empty() {
        return parts_match(more, names) || (!name.starts_with('.') && parts_match(parts, below));
    }
    let is_hidden = name.starts_with('.') && part.starts_with(['*', '?']);
    !is_hidden && part_matches(part, name) && parts_match(more, below)
}

fn part_matches(part: &str, name: &str) -> bool {
    let mut signs = part.chars();
    let mut letters = name.chars();
    match signs.next() {
        None => name.is_empty(),
        Some('*') => {
            let more = signs.as_str().trim_start_matches('*');
            part_matches(more, name)
                || (letters.next().is_some() && part_matches(part, letters.as_str()))
        }
        Some(sign) => {
            letters
                .next()
                .is_some_and(|letter| sign == '?' || sign == letter)
                && part_matches(signs.as_str(), letters.as_str())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{by_default, listed, ruby_glob, rustfmt_skips, swift_ignores};

    #[test]
    fn the_defaults_of_rubocop_hold_only_while_nothing_can_replace_them() {
        assert_eq!(listed("AllCops:\n  NewCops: enable\n"), Some(by_default()));
        assert_eq!(listed(""), Some(by_default()));
        for unknown in [
            "inherit_from: base.yml\n",
            "inherit_gem:\n  a: b.yml\n",
            "AllCops:\n  Exclude: <%= paths %>\n",
            "AllCops:\n  Exclude: a.rb\n",
            "A: &b\n  Exclude: []\nAllCops:\n  <<: *b\n",
            "AllCops: [\n",
        ] {
            assert_eq!(listed(unknown), None, "{unknown}");
        }
        assert_eq!(
            listed("inherit_from: base.yml\nAllCops:\n  Exclude:\n    - a.rb\n"),
            Some(vec!["a.rb".to_owned()])
        );
        assert_eq!(
            listed("AllCops:\n  Exclude:\n    - !ruby/regexp /a/\n    - !ruby/sym a.rb\n"),
            Some(Vec::new())
        );
    }

    #[test]
    fn a_marker_counts_only_before_the_first_code() {
        for (text, wanted) in [
            ("#![rustfmt::skip]\n", true),
            (
                "\u{feff}// a\r\n\r\n#![allow(dead_code)]\r\n#![rustfmt::skip]\r\n",
                true,
            ),
            ("#!/usr/bin/env a\n#![rustfmt::skip]\n", true),
            ("fn a() {}\n#![rustfmt::skip]\n", false),
            ("/*\n#![rustfmt::skip]\n*/\n", false),
            ("#![doc = \"\n#![rustfmt::skip]\n\"]\n", false),
            ("#![allow(a)] /*\n#![rustfmt::skip]\n*/\n", false),
            ("/// a\n#![rustfmt::skip]\n", false),
            (" #![rustfmt::skip]\n", false),
        ] {
            assert_eq!(rustfmt_skips(text), wanted, "{text}");
        }
        for (text, wanted) in [
            ("// swift-format-ignore-file\nlet a=1\n", true),
            (
                "// a\r\n\r\n// swift-format-ignore-file\r\nlet a=1\r\n",
                true,
            ),
            ("\u{feff}// swift-format-ignore-file\nlet a=1\n", false),
            ("// swift-format-ignore-file \nlet a=1\n", false),
            ("// swift-format-ignore-file: A\nlet a=1\n", false),
            ("let a=1\n// swift-format-ignore-file\nlet b=1\n", false),
            ("// swift-format-ignore-file\n\n", false),
            ("\n// swift-format-ignore-file\nlet a=1\n", false),
        ] {
            assert_eq!(swift_ignores(text), wanted, "{text}");
        }
    }

    #[test]
    fn a_ruby_glob_matches_what_rubocop_leaves_out() {
        for (pattern, path, wanted) in [
            ("db/schema.rb", "db/schema.rb", true),
            ("./db/**/*", "db/a/b.rb", true),
            ("gen/**/*", "gen/b.rb", true),
            ("**/gen/*.rb", "a/b/gen/c.rb", true),
            ("**/gen/*.rb", "gen/c.rb", true),
            ("**/**/c.rb", "a/b/gen/c.rb", true),
            ("bin/*", "bin/rails", true),
            ("a?.rb", "ab.rb", true),
            ("*a*.rb", "xay.rb", true),
            ("db/**", "db/schema.rb", true),
            ("db/**", "db/migrate/x.rb", false),
            ("**/*", ".x.rb", false),
            ("**/*", ".a/x.rb", false),
            ("**/*", "a/.x.rb", false),
            ("**", ".x.rb", false),
            ("*.rb", ".x.rb", false),
            ("**gen/x.rb", ".gen/x.rb", false),
            ("*.*/**.rb", ".gen/a.rb", false),
            ("?x.rb", ".x.rb", false),
            ("gen/*", "gen/a/b.rb", false),
            ("a.rb", "axrb", false),
            ("gen", "gen/a.rb", false),
            ("a/**b/c", "a/x/b/c", false),
            ("{a,b}.rb", "a.rb", false),
        ] {
            assert_eq!(ruby_glob(pattern, path), wanted, "{pattern} on {path}");
        }
    }
}
