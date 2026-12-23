use super::Docs;
use super::tree::is_space;
use crate::ast::{Data, Id, Method};
use crate::lint::{File, Finding};
use crate::token::{Keyword, Token, TokenKind};

pub(crate) fn is_javadoc(text: &str) -> bool {
    text.starts_with("/**") && text.len() > 4
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let text = rest?;
        let Some(at) = text.find(['\n', '\r']) else {
            rest = None;
            return Some(text);
        };
        let (line, next) = text.split_at_checked(at)?;
        rest = next.strip_prefix("\r\n").or_else(|| next.get(1..));
        Some(line)
    })
}

pub(super) fn location(file: &File<'_>, docs: &Docs, found: &mut Vec<Finding>) {
    for comment in docs.valid() {
        let Some(comment) = file.lexed.comments.get(comment) else {
            continue;
        };
        let text = file.text(comment.start + 3, comment.end - 2);
        if !text.contains(['\n', '\r']) {
            continue;
        }
        if !has_empty_lines(text, false) {
            let message = "Start the text of the comment on the second line".to_owned();
            found.push(file.finding("JavadocContentLocation", comment.start, message));
        }
    }
}

pub(crate) fn has_empty_lines(text: &str, wants_first: bool) -> bool {
    let mut lines = text.split('\n');
    let first = lines.next().unwrap_or_default();
    let second = lines.next().unwrap_or_default();
    if wants_first {
        !is_empty(first) || is_empty(text)
    } else {
        is_empty(first) && (!is_empty(second) || is_empty(text))
    }
}

fn is_empty(text: &str) -> bool {
    text.chars().all(|c| is_space(c) || c == '*')
}

pub(super) fn position(file: &File<'_>, docs: &Docs, found: &mut Vec<Finding>) {
    for (index, comment) in file.lexed.comments.iter().enumerate() {
        if is_javadoc(file.text(comment.start, comment.end)) && !docs.is_valid(index) {
            let message = "Put the comment directly before a declaration".to_owned();
            found.push(file.finding("InvalidJavadocPosition", comment.start, message));
        }
    }
}

pub(in super::super) fn starless(file: &File<'_>, found: &mut Vec<Finding>) {
    without_stars(file, &Docs::new(file), &[], found);
}

pub(super) fn plain(file: &File<'_>, docs: &Docs, found: &mut Vec<Finding>) {
    let mut exempt: Vec<(u32, u32)> = Vec::new();
    for (id, node) in file.nodes() {
        exempt.extend(
            unfinished(file, id, node.start, node.end)
                .into_iter()
                .flatten(),
        );
    }
    exempt.sort_unstable();
    without_stars(file, docs, &exempt, found);
}

fn without_stars(file: &File<'_>, docs: &Docs, exempt: &[(u32, u32)], found: &mut Vec<Finding>) {
    for (index, comment) in file.lexed.comments.iter().enumerate() {
        let text = file.text(comment.start, comment.end);
        if !text.starts_with("/*") || docs.is_valid(index) {
            continue;
        }
        let mut lines = lines(text).skip(1).peekable();
        let mut starred = true;
        while let Some(line) = lines.next() {
            let line = line.trim_start_matches(is_space);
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

fn unfinished(file: &File<'_>, id: Id, start: u32, end: u32) -> [Option<(u32, u32)>; 3] {
    let closing = || {
        let tokens = file.tokens(start, end);
        let close = tokens
            .iter()
            .rev()
            .find(|token| token.kind == TokenKind::RightParen);
        close.map(|token| (token.end, end))
    };
    match file.data(id) {
        Data::DoWhile { .. } => [closing(), None, None],
        Data::ExpressionStatement { expr } if is_constructor_call(file, *expr) => {
            [closing(), None, None]
        }
        Data::Method(method) if method.body.is_none() && !method.compact => {
            let tail = after_parameters(file, id, method, end);
            let default = method.default_value.map(|value| file.ast[value].end);
            let throws = method.throws.last().map(|ty| file.ast[*ty].end);
            let until = |from: u32| {
                let next = file.next(from).filter(|token| {
                    matches!(
                        token.kind,
                        TokenKind::Keyword(Keyword::Throws | Keyword::Default)
                            | TokenKind::Semicolon
                    )
                });
                next.map(|token| (from, token.start))
            };
            [tail, throws, default].map(|from| from.and_then(until))
        }
        _ => [None; 3],
    }
}

fn after_parameters(file: &File<'_>, id: Id, method: &Method<'_>, end: u32) -> Option<u32> {
    let last = method.params.last().or(method.receiver.as_ref());
    let from = last.map_or(file.ast[id].start, |param| file.ast[*param].end);
    let mut tokens = file.tokens(from, end).iter().peekable();
    let close = if last.is_some() {
        tokens.find(|token| token.kind == TokenKind::RightParen)?
    } else {
        let is_close = |token: &&Token| token.kind == TokenKind::RightParen;
        loop {
            if tokens.next()?.kind == TokenKind::LeftParen && tokens.peek().is_some_and(is_close) {
                break tokens.next()?;
            }
        }
    };
    let brackets = [TokenKind::LeftBracket, TokenKind::RightBracket];
    let last = tokens
        .take_while(|token| brackets.contains(&token.kind))
        .last();
    Some(last.unwrap_or(close).end)
}

fn is_constructor_call(file: &File<'_>, expr: Id) -> bool {
    let Data::MethodInvocation { select, .. } = file.data(expr) else {
        return false;
    };
    match file.data(*select) {
        Data::Identifier { name, .. } | Data::MemberSelect { name, .. } => {
            matches!(*name, "this" | "super")
        }
        _ => false,
    }
}
