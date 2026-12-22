use super::expressions::mark;
use crate::ast::{Data, Id};
use crate::lint::{File, Finding};
use crate::token::{Keyword, Token, TokenKind};
use std::collections::{HashMap, HashSet};

pub(super) fn comments(file: &File<'_>, found: &mut Vec<Finding>) {
    let comments = &file.lexed.comments;
    if comments.is_empty() {
        return;
    }
    let ends = Ends::new(file);
    let mut wrong = Vec::new();
    let mut group = None;
    let mut columns = HashSet::new();
    for comment in comments.iter().rev() {
        let Some(next) = file.next(comment.end) else {
            continue;
        };
        if group != Some(next.start) {
            group = Some(next.start);
            columns.clear();
        }
        let column = raw_column(file, comment.start);
        if columns.insert(column)
            && file.is_first_on_line(comment.start)
            && !ends.fits(comment.start, next, column)
        {
            let message = "Indent the comment like the code next to it".to_owned();
            wrong.push(file.finding("CommentsIndentation", comment.start, message));
        }
    }
    found.extend(wrong.into_iter().rev());
}

struct Ends<'a, 's> {
    file: &'a File<'s>,
    before: HashMap<u32, Id>,
    braces: HashMap<u32, u32>,
    names: HashSet<u32>,
    opens: HashMap<u32, u32>,
    module: Option<u32>,
}

impl<'a, 's> Ends<'a, 's> {
    fn new(file: &'a File<'s>) -> Self {
        let mut before = HashMap::new();
        let mut names = HashSet::new();
        let mut opens = HashMap::new();
        let mut module = None;
        for (_, node) in file.nodes() {
            let children = match &node.data {
                Data::Block { statements, .. } => statements,
                Data::Class(class) => &class.members,
                Data::Switch { cases, .. } | Data::SwitchExpression { cases, .. } => {
                    for pair in cases.windows(2) {
                        if let [case, next] = pair {
                            before.insert(file.ast[*next].start, *case);
                        }
                    }
                    cases
                }
                Data::MethodInvocation { args, .. } => {
                    if let (Some(first), Some(last)) = (args.first(), args.last())
                        && let Some(close) = file.next(file.ast[*last].end)
                        && file.is_first_on_line(close.start)
                    {
                        opens.insert(close.start, file.ast[*first].start);
                    }
                    continue;
                }
                Data::Module { .. } => {
                    module = file.previous(node.end).map(|token| token.start);
                    continue;
                }
                Data::Method(_) => {
                    names.insert(node.start);
                    continue;
                }
                Data::Variable(variable) if variable.enum_constant => {
                    names.insert(node.start);
                    continue;
                }
                _ => continue,
            };
            let close = file
                .previous(node.end)
                .filter(|token| token.kind == TokenKind::RightBrace);
            if let (Some(close), Some(last)) = (close, children.last()) {
                before.insert(close.start, *last);
            }
        }
        let mut braces = HashMap::new();
        let mut open = Vec::new();
        for token in &file.lexed.tokens {
            match token.kind {
                TokenKind::LeftBrace => open.push(token.start),
                TokenKind::RightBrace => braces.extend(open.pop().map(|open| (token.start, open))),
                _ => {}
            }
        }
        Self {
            file,
            before,
            braces,
            names,
            opens,
            module,
        }
    }

    fn fits(&self, comment: u32, next: Token, column: usize) -> bool {
        let file = self.file;
        if file.line_index(comment) == file.line_index(next.start) {
            return true;
        }
        if self.module == Some(next.start) {
            return true;
        }
        let line = line_column(file, next.start);
        let last = self.before.get(&next.start).copied();
        match next.kind {
            TokenKind::RightBrace => {
                let before = file.previous(comment);
                let open = self.braces.get(&next.start).copied().unwrap_or_default();
                if before.is_none_or(|token| file.line_index(token.start) == file.line_index(open))
                {
                    return column >= line;
                }
                if last.is_some_and(|id| matches!(file.data(id), Data::Case { rule: false, .. })) {
                    return column >= line;
                }
                let goes_on = file.next(next.end).is_some_and(|token| {
                    matches!(
                        token.kind,
                        TokenKind::Keyword(Keyword::Else | Keyword::Catch | Keyword::Finally)
                    )
                });
                goes_on && column == line || self.follows_statement(comment, last, column)
            }
            TokenKind::Keyword(Keyword::Case | Keyword::Default) => match last {
                Some(case) => match file.data(case) {
                    Data::Case {
                        rule: false,
                        statements,
                        ..
                    } => match statements.last().map(|id| (*id, file.data(*id))) {
                        Some((_, Data::ExpressionStatement { expr })) => {
                            column == line || column == line_column(file, mark(file, *expr))
                        }
                        None | Some((_, Data::Block { .. })) => column >= line,
                        Some((id, _)) => {
                            column == line || column == line_column(file, file.ast[id].start)
                        }
                    },
                    _ => column == line,
                },
                None => column == line,
            },
            _ => column == line || self.argument_column(next) == Some(column),
        }
    }

    fn argument_column(&self, token: Token) -> Option<usize> {
        let file = self.file;
        let inside = match token.kind {
            TokenKind::RightParen => {
                return self
                    .opens
                    .get(&token.start)
                    .map(|first| raw_column(file, *first));
            }
            TokenKind::Dot => open_after(file, file.next(token.end)?)?,
            _ if self.names.contains(&token.start) => return None,
            _ => open_after(file, token)?,
        };
        Some(raw_column(file, file.next(inside)?.start))
    }

    fn follows_statement(&self, comment: u32, last: Option<Id>, column: usize) -> bool {
        let file = self.file;
        let before = file.previous(comment);
        let end = before.map_or(0, |token| token.start);
        let Some(id) = last else {
            return column == line_column(file, end);
        };
        let node = &file.ast[id];
        let is_result = matches!(node.data, Data::Return { .. } | Data::Throw { .. });
        let comments = &file.lexed.comments;
        let after = comments.partition_point(|other| other.start < node.end);
        let after = comments.get(after).filter(|after| after.start < comment);
        let at = match after {
            Some(after) if is_result && file.line_index(node.start) != file.line_index(end) => {
                if file.is_first_on_line(after.start) {
                    return true;
                }
                end
            }
            _ if self.has_start(id) => node.start,
            _ => end,
        };
        column == line_column(file, at)
    }

    fn has_start(&self, id: Id) -> bool {
        let file = self.file;
        match file.data(id) {
            Data::Labeled { .. }
            | Data::Assert { .. }
            | Data::Block { .. }
            | Data::Synchronized { .. } => false,
            Data::Method(method) => method.return_type.is_some(),
            Data::Variable(_) => file
                .parent(id)
                .is_none_or(|parent| !matches!(file.data(parent), Data::Class(_))),
            Data::ExpressionStatement { expr } => match file.data(*expr) {
                Data::Unary { expr, .. } => file.ast[*expr].start == file.ast[id].start,
                Data::MethodInvocation { select, .. } => {
                    file.previous(file.ast[*select].end).is_none_or(|token| {
                        !matches!(
                            token.kind,
                            TokenKind::Keyword(Keyword::Super | Keyword::This)
                        )
                    })
                }
                _ => true,
            },
            _ => true,
        }
    }
}

fn open_after(file: &File<'_>, name: Token) -> Option<u32> {
    let open = file
        .next(name.end)
        .filter(|open| open.kind == TokenKind::LeftParen)?;
    matches!(name.kind, TokenKind::Identifier).then_some(open.end)
}

fn raw_column(file: &File<'_>, at: u32) -> usize {
    let start = file.line_start(file.line_index(at));
    u32::try_from(start).map_or(0, |start| file.text(start, at).chars().count())
}

fn line_column(file: &File<'_>, at: u32) -> usize {
    let text = file.line_text(file.line_index(at));
    text.chars().take_while(|c| c.is_whitespace()).count()
}
