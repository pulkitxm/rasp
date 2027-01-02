use oxc_formatter_yaml::yaml_parser::ast::Root;

use super::check::Found;
use super::config::{Comments, Rules};
use super::spacing::below;
use super::tokens::{Kind, Token};

pub(super) fn comments(source: &str, tokens: &[Token], options: &Comments, found: &mut Found<'_>) {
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
                    below(gap.len(), "before `#`", options.min_spaces_from_content)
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
        || text.starts_with(' ')
        || (options.ignore_shebangs && start == 0 && text.starts_with('!'))
}

struct Remark {
    at: usize,
    indent: usize,
    is_after_text: bool,
}

pub(super) fn comments_indentation(source: &str, tokens: &[Token], found: &mut Found<'_>) {
    let before_each = std::iter::once(None).chain(tokens.iter().map(Some));
    let comments: Vec<(usize, bool)> = tokens
        .iter()
        .zip(before_each)
        .filter(|(token, _)| token.kind == Kind::Comment)
        .map(|(token, before)| {
            let is_after_text = before.is_some_and(|before| before.kind == Kind::BlockText);
            (token.start, is_after_text)
        })
        .collect();
    let mut group: Vec<Remark> = Vec::new();
    let mut before = 0;
    let mut start = 0;
    for line in source.split_inclusive('\n') {
        let text = line.trim_start_matches(' ');
        let indent = line.len() - text.len();
        let comment = comments
            .binary_search_by_key(&(start + indent), |(at, _)| *at)
            .ok()
            .and_then(|place| comments.get(place));
        if let Some((at, is_after_text)) = comment {
            group.push(Remark {
                at: *at,
                indent,
                is_after_text: *is_after_text,
            });
        } else if !text.trim_end().is_empty() {
            check_group(&group, before, indent, found);
            group.clear();
            before = indent;
        }
        start += line.len();
    }
    check_group(&group, before, 0, found);
}

fn check_group(group: &[Remark], before: usize, after: usize, found: &mut Found<'_>) {
    let mut allowed = (before > after).then_some(before);
    for remark in group {
        let indent = remark.indent;
        if indent != after && allowed != Some(indent) && !remark.is_after_text {
            found.place("yaml/comments-indentation", remark.at, || {
                format!("the comment is indented by {indent} spaces, expected are {after}")
            });
        }
        allowed = Some(indent);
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
                let before = source.get(..content.span.start as usize);
                let line = before.and_then(|before| before.rfind('\n'));
                let at = line.map_or(0, |end| end + 1);
                found.place("yaml/document-start", at, || {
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
