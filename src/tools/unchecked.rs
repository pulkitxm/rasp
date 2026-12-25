use std::collections::BTreeSet;

use super::Found;
use crate::diagnostic::Severity;
use crate::style::plural;

const SITE_ROOT: &str = "unchecked/site-root";
const DART_RULES: &str = "unchecked/dart-rules";
const DART_INCLUDE: &str = "dart/include_file_not_found";

pub(super) fn site_link(path: String, line: usize, column: usize) -> Found {
    marker(SITE_ROOT, path, line, column)
}

pub(super) fn dart_rules(found: Found) -> Found {
    Found {
        rule: DART_RULES.to_owned(),
        ..found
    }
}

pub(super) fn is_marker(item: &Found) -> bool {
    matches!(item.rule.as_str(), SITE_ROOT | DART_RULES)
}

fn marker(rule: &str, path: String, line: usize, column: usize) -> Found {
    Found {
        rule: rule.to_owned(),
        severity: Severity::Off,
        path,
        line,
        column,
        end_line: line,
        end_column: column,
        message: String::new(),
        fixes: Vec::new(),
    }
}

pub(super) fn take(
    found: &mut Vec<Found>,
    is_set: impl Fn(&str) -> bool,
    is_on: impl Fn(&str, &str) -> bool,
) -> Vec<String> {
    if is_set(DART_INCLUDE) {
        for item in found.iter_mut() {
            if item.rule == DART_RULES && !item.message.is_empty() {
                DART_INCLUDE.clone_into(&mut item.rule);
            }
        }
    }
    let mut links = BTreeSet::new();
    let mut options = BTreeSet::new();
    found.retain(|item| match item.rule.as_str() {
        SITE_ROOT => {
            let rules = [
                "links/broken",
                "links/missing-file",
                "links/missing-fragment",
            ];
            if rules.iter().any(|rule| is_on(rule, &item.path)) {
                _ = links.insert((item.path.clone(), item.line, item.column));
            }
            false
        }
        DART_RULES => {
            if is_on(DART_INCLUDE, &item.path) {
                _ = options.insert(item.path.clone());
            }
            false
        }
        _ => true,
    });
    let mut warnings = Vec::new();
    if let Some((path, line, _)) = links.first() {
        let (starts, were) = if links.len() == 1 {
            ("starts", "was")
        } else {
            ("start", "were")
        };
        warnings.push(format!(
            "{} {starts} at the root of a website, like the one at {path}:{line}, and {were} not checked; set `root_dir` in lychee.toml to the folder that the website starts from",
            plural(links.len(), "link")
        ));
    }
    if let Some(path) = options.first() {
        let more = match options.len() - 1 {
            0 => String::new(),
            more => format!(" (and {more} more)"),
        };
        warnings.push(format!(
            "{path}{more} includes the rules of a package that is not installed, so its Dart files were checked without them; run `dart pub get`"
        ));
    }
    warnings
}
