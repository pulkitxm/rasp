use std::path::{Path, PathBuf};

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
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
            files.retain(|file| !needed.contains(file));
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

pub(super) fn is_left_alone(formatter: Formatter, path: &Path) -> bool {
    match formatter {
        Formatter::Ktlint => turns_ktlint_off(path) || !project_formatter::formats_kotlin(path),
        Formatter::SwiftFormat => {
            swift::leaves_alone(path) || has_line(path, "// swift-format-ignore-file")
        }
        Formatter::Rustfmt => rust::leaves_alone(path) || has_line(path, "#![rustfmt::skip]"),
        Formatter::Rubocop => rubocop_leaves_out(path, None),
        _ => false,
    }
}

fn has_line(path: &Path, wanted: &str) -> bool {
    crate::engine::read_text(path).is_ok_and(|text| text.lines().any(|line| line.trim() == wanted))
}

fn rubocop_leaves_out(path: &Path, root: Option<&Path>) -> bool {
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    let config = path
        .ancestors()
        .skip(1)
        .find(|dir| dir.join(ruby::CONFIG).is_file());
    let listed = config.and_then(|dir| {
        let text = crate::engine::read_text(dir.join(ruby::CONFIG)).ok()?;
        let config: Value = serde_yaml_ng::from_str(&text).ok()?;
        let patterns = config.get("AllCops")?.get("Exclude")?.as_sequence()?;
        Some(globs(patterns.iter().filter_map(Value::as_str)))
    });
    let set = match (listed, root) {
        (Some(set), _) => set,
        (None, Some(_)) => globs(RUBOCOP_LEAVES_OUT.into_iter()),
        (None, None) => return false,
    };
    let Some(dir) = config.or(root) else {
        return false;
    };
    set.is_match(&path) || path.strip_prefix(dir).is_ok_and(|rel| set.is_match(rel))
}

fn globs<'a>(patterns: impl Iterator<Item = &'a str>) -> GlobSet {
    let mut set = GlobSetBuilder::new();
    for glob in patterns.filter_map(|pattern| {
        GlobBuilder::new(pattern)
            .literal_separator(true)
            .build()
            .ok()
    }) {
        _ = set.add(glob);
    }
    set.build().unwrap_or_default()
}
