use std::collections::BTreeSet;

use super::Found;
use crate::diagnostic::Severity;
use crate::style::plural;

const SITE_ROOT: &str = "unchecked/site-root";
const HOST: &str = "unchecked/host";

pub(super) fn site_link(path: String, line: usize, column: usize) -> Found {
    marker(SITE_ROOT, path, line, column)
}

pub(super) fn host(name: &str, path: String, line: usize, column: usize) -> Found {
    Found {
        message: name.into(),
        ..marker(HOST, path, line, column)
    }
}

fn marker(rule: &str, path: String, line: usize, column: usize) -> Found {
    Found {
        rule: rule.into(),
        severity: Severity::Off,
        path: path.into(),
        line,
        column,
        end_line: line,
        end_column: column,
        message: String::new().into(),
        has_fix: false,
        fixes: Vec::new(),
    }
}

pub(super) fn take(
    found: &mut Vec<Found>,
    mut level: impl FnMut(&str, &str) -> Option<Severity>,
) -> Vec<String> {
    let mut links = BTreeSet::new();
    found.retain(|item| match item.rule.as_str() {
        SITE_ROOT => {
            let rules = [
                "links/broken",
                "links/missing-file",
                "links/missing-fragment",
            ];
            if rules
                .iter()
                .any(|rule| level(rule, &item.path) != Some(Severity::Off))
            {
                _ = links.insert((item.path.clone(), item.line, item.column));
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
    warnings
}
