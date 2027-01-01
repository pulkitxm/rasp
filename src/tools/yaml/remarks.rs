use oxc_formatter_yaml::yaml_parser::ast::Root;

use super::check::Found;
use super::config::{Comments, Rules};
use super::tokens::{Kind, Token};

pub(super) fn comments(
    source: &str,
    tokens: &[Token],
    options: &Comments,
    found: &mut Found<'_>,
) {
    let mut before: Option<Token> = None;
    for token in tokens {
        if token.kind == Kind::Comment {
            let gap = before.and_then(|last| source.get(last.end..token.start));
            let is_after_a_header = before.is_some_and(|last| last.kind == Kind::BlockHeader);
            if let Some(gap) = gap
                && !gap.contains('\n')
                && !is_after_a_header
                && gap.len() < options.min_spaces_from_content
            {
                found.place("yaml/comments", token.start, || {
                    format!(
                        "too few spaces before the comment: {}, expected at least {}",
                        gap.len(),
                        options.min_spaces_from_content
                    )
                });
            }
            let text = source.get(token.start..token.end).unwrap_or_default();
            if options.require_starting_space && !starts_well(text, token.start, options) {
                let signs = text.len() - text.trim_start_matches('#').len();
                found.place("yaml/comments", token.start + signs, || {
                    "the comment does not start with a space".to_owned()
                });
            }
        }
        before = Some(*token);
    }
}

fn starts_well(comment: &str, start: usize, options: &Comments) -> bool {
    let text = comment.trim_start_matches('#');
    text.is_empty()
        || text.starts_with(char::is_whitespace)
        || (options.ignore_shebangs && start == 0 && text.starts_with('!'))
}

pub(super) fn comments_indentation(source: &str, tokens: &[Token], found: &mut Found<'_>) {
    let starts: Vec<usize> = tokens
        .iter()
        .filter(|token| token.kind == Kind::Comment)
        .map(|token| token.start)
        .collect();
    let mut group: Vec<(usize, usize)> = Vec::new();
    let mut before = 0;
    let mut start = 0;
    for line in source.split_inclusive('\n') {
        let text = line.trim_start_matches(' ');
        let indent = line.len() - text.len();
        if text.starts_with('#') && starts.binary_search(&(start + indent)).is_ok() {
            group.push((start + indent, indent));
        } else if !text.trim_end().is_empty() {
            check_group(&group, before, indent, found);
            group.clear();
            before = indent;
        }
        start += line.len();
    }
    check_group(&group, before, 0, found);
}

fn check_group(group: &[(usize, usize)], before: usize, after: usize, found: &mut Found<'_>) {
    let mut allowed = before.max(after);
    for (start, indent) in group {
        if *indent == after {
            allowed = after;
        } else if *indent != allowed {
            found.place("yaml/comments-indentation", *start, || {
                format!("the comment is indented by {indent} spaces, expected are {after}")
            });
        }
    }
}

pub(super) fn markers(source: &str, root: &Root<'_>, rules: &Rules, found: &mut Found<'_>) {
    let wants_start = rules.document_start.options.present;
    let wants_end = rules.document_end.options.present;
    for (at, document) in root.children.iter().enumerate() {
        let content = document.body.content.as_ref();
        let start = document.directives_end_marker;
        if start.is_none() && content.is_none() {
            continue;
        }
        match (start, content) {
            (Some(marker), _) if !wants_start => {
                found.report("yaml/document-start", marker, || {
                    "the document start `---` is not allowed".to_owned()
                });
            }
            (None, Some(content)) if wants_start => {
                found.place("yaml/document-start", content.span.start as usize, || {
                    "the document has no start `---`".to_owned()
                });
            }
            _ => {}
        }
        match document.document_end_marker {
            Some(marker) if !wants_end => {
                found.report("yaml/document-end", marker, || {
                    "the document end `...` is not allowed".to_owned()
                });
            }
            None if wants_end => {
                let next = root.children.get(at + 1);
                let place = next
                    .and_then(|next| next.directives_end_marker)
                    .map_or_else(|| start_of_last_line(source), |next| next.start as usize);
                found.place("yaml/document-end", place, || {
                    "the document has no end `...`".to_owned()
                });
            }
            _ => {}
        }
    }
}

fn start_of_last_line(source: &str) -> usize {
    let text = source.strip_suffix('\n').unwrap_or(source);
    text.rfind('\n').map_or(0, |at| at + 1)
}
