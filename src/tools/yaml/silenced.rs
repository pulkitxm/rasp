use std::collections::BTreeSet;

use oxc_formatter_yaml::yaml_parser::Span;
use rustc_hash::FxHashMap;

use super::SYNTAX;
use super::check::Problem;
use super::config::IDS;
use super::key::slice;
use crate::diagnostic::LineIndex;

#[derive(Default)]
struct Silence {
    switches: Vec<(usize, bool, Vec<&'static str>)>,
    lines: FxHashMap<usize, Vec<&'static str>>,
}

pub(super) fn drop_silenced(
    source: &str,
    comments: impl Iterator<Item = Span>,
    problems: &mut Vec<Problem>,
) {
    if problems.is_empty() || !source.contains("yamllint ") {
        return;
    }
    let lines = LineIndex::new(source);
    let mut silence = Silence::default();
    for comment in comments {
        let line = lines.line_of(comment.start as usize);
        let text = slice(source, comment).trim_start_matches('#').trim();
        let Some((what, rules)) = directive(text) else {
            continue;
        };
        match what {
            "disable-file" if line == 0 => {
                problems.retain(|problem| problem.rule == SYNTAX);
                return;
            }
            "disable" | "enable" => silence.switches.push((line, what == "disable", rules)),
            "disable-line" => {
                let start = lines.start_of(line + 1).unwrap_or_default();
                let before = source.get(start..comment.start as usize);
                let is_alone = before.is_some_and(|before| before.trim().is_empty());
                let silent = silence.lines.entry(line + usize::from(is_alone));
                silent.or_default().extend(rules);
            }
            _ => {}
        }
    }
    let mut switches = silence.switches.into_iter().peekable();
    let mut off: BTreeSet<&str> = BTreeSet::new();
    problems.retain(|problem| {
        let line = lines.line_of(problem.start);
        while let Some((_, is_off, rules)) = switches.next_if(|(at, ..)| *at <= line) {
            if is_off {
                off.extend(rules);
            } else {
                off.retain(|rule| !rules.contains(rule));
            }
        }
        let on_this_line = silence.lines.get(&line);
        !off.contains(problem.rule)
            && on_this_line.is_none_or(|rules| !rules.contains(&problem.rule))
    });
}

fn directive(comment: &str) -> Option<(&str, Vec<&'static str>)> {
    let mut words = comment.strip_prefix("yamllint ")?.split_ascii_whitespace();
    let what = words.next()?;
    let named: Vec<&str> = words
        .filter_map(|word| word.strip_prefix("rule:"))
        .collect();
    let rules = IDS
        .iter()
        .copied()
        .filter(|id| *id != SYNTAX)
        .filter(|id| named.is_empty() || named.contains(&name_in_yamllint(id)))
        .collect();
    Some((what, rules))
}

fn name_in_yamllint(id: &str) -> &str {
    match id.trim_start_matches("yaml/") {
        "duplicate-keys" => "key-duplicates",
        "duplicate-anchors" | "unused-anchors" => "anchors",
        name => name,
    }
}
