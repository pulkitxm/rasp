use super::Docs;
use super::tree::is_blank;
use crate::ast::{Data, Id};
use crate::lint::{File, Finding};
use crate::token::TokenKind;

pub(super) fn is_javadoc(text: &str) -> bool {
    text.starts_with("/**") && text.len() > 4
}

pub(super) fn location(file: &File<'_>, docs: &Docs, found: &mut Vec<Finding>) {
    for comment in docs.valid() {
        let Some(comment) = file.lexed.comments.get(comment) else {
            continue;
        };
        let text = file.text(comment.start + 3, comment.end - 2);
        let mut lines = text.split_inclusive('\n');
        let first = lines.next().unwrap_or_default();
        if !first.ends_with('\n') {
            continue;
        }
        let is_empty = |line: &str| is_blank(line.trim_start().trim_start_matches('*'));
        let second = lines.next().unwrap_or_default();
        if !is_blank(first.trim_start_matches('*')) || is_empty(second) && !is_empty_doc(text) {
            let message = "Start the text of the comment on the second line".to_owned();
            found.push(file.finding("JavadocContentLocation", comment.start, message));
        }
    }
}

fn is_empty_doc(text: &str) -> bool {
    text.chars().all(|c| c.is_whitespace() || c == '*')
}

pub(super) fn position(file: &File<'_>, docs: &Docs, found: &mut Vec<Finding>) {
    for (index, comment) in file.lexed.comments.iter().enumerate() {
        if is_javadoc(file.text(comment.start, comment.end)) && !docs.is_valid(index) {
            let message = "Put the comment directly before a declaration".to_owned();
            found.push(file.finding("InvalidJavadocPosition", comment.start, message));
        }
    }
}

pub(super) fn plain(file: &File<'_>, docs: &Docs, found: &mut Vec<Finding>) {
    let mut exempt: Vec<(u32, u32)> = Vec::new();
    for (id, node) in file.nodes() {
        if let Some(range) = unfinished(file, id, node.end) {
            exempt.push(range);
        }
    }
    exempt.sort_unstable();
    for (index, comment) in file.lexed.comments.iter().enumerate() {
        let text = file.text(comment.start, comment.end);
        if !text.starts_with("/*") || docs.is_valid(index) {
            continue;
        }
        let mut lines = text.split('\n').skip(1).peekable();
        let mut starred = true;
        while let Some(line) = lines.next() {
            let line = line.trim_start();
            starred &= line.starts_with('*') || (lines.peek().is_none() && line.starts_with("*/"));
        }
        let before = exempt.partition_point(|(start, _)| *start < comment.start);
        let is_exempt = before
            .checked_sub(1)
            .and_then(|at| exempt.get(at))
            .is_some_and(|(_, end)| comment.end <= *end);
        if !starred && !is_exempt {
            let message = "Start every line of the comment with an asterisk".to_owned();
            found.push(file.finding(
                "MultilineCommentLeadingAsteriskPresence",
                comment.start,
                message,
            ));
        }
    }
}

fn unfinished(file: &File<'_>, id: Id, end: u32) -> Option<(u32, u32)> {
    let from = match file.data(id) {
        Data::DoWhile { condition, .. } => file.ast[*condition].end,
        Data::Method(method) if method.body.is_none() && !method.compact => {
            let start = method.params.last().map_or_else(
                || {
                    let ty = method
                        .return_type
                        .map_or(file.ast[method.modifiers].end, |ty| file.ast[ty].end);
                    ty.max(file.ast[id].start)
                },
                |param| file.ast[*param].end,
            );
            start
        }
        _ => return None,
    };
    let close = file
        .tokens(from, end)
        .iter()
        .find(|token| token.kind == TokenKind::RightParen)?;
    Some((close.start, end))
}
