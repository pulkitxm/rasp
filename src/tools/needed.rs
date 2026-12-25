use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::{Formatter, Linter, dart, project_formatter, rust, swift, take_unusable};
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

#[cfg(test)]
mod tests {
    use super::{rustfmt_skips, swift_ignores};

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
}
