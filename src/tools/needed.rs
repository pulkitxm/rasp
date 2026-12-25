use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde_yaml_ng::Value;

use super::{Formatter, Linter, dart, java, project_formatter, ruby, rust, take_unusable};
use crate::fmt::{LeftAlone, turns_ktlint_off};
use crate::skipped::Skipped;

const RUBOCOP_LEAVES_OUT: [&str; 4] = ["node_modules/**/*", "tmp/**/*", "vendor/**/*", ".git/**/*"];

pub(super) fn to_lint(
    root: &Path,
    (linter, options): (Linter, &java::JavaLint),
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
        Linter::Java => {
            let excluded: HashSet<PathBuf> = java::left_out(root, &files, options);
            let (excluded, needed) = files.into_iter().partition(|file| excluded.contains(file));
            leave_out(excluded, java::LEFT_OUT);
            needed
        }
        _ => files,
    }
}

pub(super) fn formatted_here(formatter: Formatter, path: &Path) -> Result<(), LeftAlone> {
    match formatter {
        Formatter::Ktlint => project_formatter::kotlin_by_ktlint(path),
        _ => Ok(()),
    }
}

pub(super) fn is_left_alone(formatter: Formatter, path: &Path) -> bool {
    match formatter {
        Formatter::Ktlint => turns_ktlint_off(path),
        Formatter::Rubocop => rubocop_leaves_out(path, None),
        _ => false,
    }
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
        (Some(config), Some(_)) => ruby::project(&path) != Some(config),
        (Some(_), None) => false,
        (None, root) => {
            let project = ruby::project(&path);
            ruby::has_user_config()
                || root
                    .as_deref()
                    .is_some_and(|root| project.is_some_and(|project| project != root))
        }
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
    use super::{by_default, listed, ruby_glob};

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
