use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::{Formatter, Linter, dart, project_formatter, rust, take_unusable};
use crate::fmt::{LeftAlone, turns_ktlint_off};
use crate::skipped::Skipped;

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
        Linter::Ktlint => {
            let (disabled, needed) = files.into_iter().partition(|file| turns_ktlint_off(file));
            leave_out(disabled, "left out by .editorconfig");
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
        _ => false,
    }
}
