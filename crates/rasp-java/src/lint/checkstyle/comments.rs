use super::Rule;
use super::indentation::mark;
use crate::ast::{ClassKind, Data, Id};
use crate::lint::{File, Finding};
use crate::token::{Keyword, Token, TokenKind};
use std::collections::{HashMap, HashSet};

pub(super) const RULES: &[Rule] = &[comments];

fn comments(file: &File<'_>, found: &mut Vec<Finding>) {
    check(file, true, true, found);
}

pub(super) fn check(file: &File<'_>, lines: bool, blocks: bool, found: &mut Vec<Finding>) {
    let comments = &file.lexed.comments;
    if comments.is_empty() {
        return;
    }
    let ends = Ends::new(file);
    let mut wrong = Vec::new();
    let mut group = None;
    let mut columns = HashSet::new();
    for (index, comment) in comments.iter().enumerate().rev() {
        let is_line = file.text(comment.start, comment.end).starts_with("//");
        let is_followed = comments
            .get(index + 1)
            .is_some_and(|after| file.line(after.start) == file.line(comment.start));
        if is_followed || !(if is_line { lines } else { blocks }) {
            continue;
        }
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
    switches: HashMap<u32, u32>,
    labels: HashSet<u32>,
    annotation_arrays: HashMap<u32, bool>,
    inner_arrays: HashSet<u32>,
    goes_on: HashSet<u32>,
    nested_arrays: HashSet<u32>,
    arguments: HashMap<u32, u32>,
    free: HashSet<u32>,
}

impl<'a, 's> Ends<'a, 's> {
    #[expect(
        clippy::too_many_lines,
        reason = "one flat table of cases reads best in one place"
    )]
    fn new(file: &'a File<'s>) -> Self {
        let mut before = HashMap::new();
        let mut arguments = HashMap::new();
        let mut switches = HashMap::new();
        let mut labels = HashSet::new();
        let mut annotation_arrays = HashMap::new();
        let mut goes_on = HashSet::new();
        let mut nested_arrays = HashSet::new();
        let mut free = HashSet::new();
        for (id, node) in file.nodes() {
            if let Data::Block { statements, .. } | Data::Case { statements, .. } = &node.data {
                for pair in statements.windows(2) {
                    if let [block, _] = pair
                        && let Data::Block { .. } = file.data(*block)
                    {
                        let close = file.previous(file.ast[*block].end);
                        goes_on.extend(close.map(|close| close.start));
                    }
                }
            }
            let children = match &node.data {
                Data::Block { statements, .. } => statements,
                Data::Class(class) => &class.members,
                Data::Switch { selector, cases } | Data::SwitchExpression { selector, cases } => {
                    let open = file.next(file.ast[*selector].end);
                    switches.extend(open.map(|open| (open.start, node.start)));
                    for pair in cases.windows(2) {
                        if let [case, next] = pair {
                            _ = before.insert(file.ast[*next].start, *case);
                        }
                    }
                    if let Some(first) = cases.first()
                        && let Data::Case { rule: false, .. } = file.data(*first)
                    {
                        _ = labels.insert(file.ast[*first].start);
                    }
                    cases
                }
                Data::MethodInvocation { select, args, .. } => {
                    let last = args.last().unwrap_or(select);
                    let close = file.ast[*last].end;
                    let close = file.tokens(close, node.end).last();
                    let start = match file.data(*select) {
                        Data::MemberSelect { expr, .. } => file.next(file.ast[*expr].end),
                        _ => file.next(file.ast[*select].start),
                    };
                    let name = file.previous(file.ast[*select].end);
                    let start = start
                        .filter(|_| name.is_some_and(|name| name.kind == TokenKind::Identifier));
                    if let (Some(close), Some(start)) = (close, start) {
                        let first = args.first().map_or(close.start, |first| mark(file, *first));
                        _ = arguments.insert(start.start, first);
                        if !args.is_empty() {
                            _ = arguments.insert(close.start, first);
                        }
                    }
                    continue;
                }
                Data::DoWhile { body, .. } => {
                    if !matches!(file.data(*body), Data::Block { .. }) {
                        continue;
                    }
                    let close = file.previous(file.ast[*body].end);
                    goes_on.extend(close.map(|close| close.start));
                    continue;
                }
                Data::NewArray { ty: None, .. }
                    if file
                        .parent(id)
                        .is_some_and(|id| matches!(file.data(id), Data::NewArray { .. })) =>
                {
                    _ = nested_arrays.insert(node.start);
                    continue;
                }
                Data::NewArray { ty: None, .. } => {
                    let is_annotation = |id: Id| matches!(file.data(id), Data::Annotation { .. });
                    let is_named = match file.parent(id) {
                        Some(parent) if is_annotation(parent) => false,
                        Some(parent) if file.parent(parent).is_some_and(is_annotation) => true,
                        _ => continue,
                    };
                    let close = file.previous(node.end);
                    let types = file.ancestors(id).filter_map(|id| match file.data(id) {
                        Data::Class(class) => Some(class),
                        _ => None,
                    });
                    if types
                        .last()
                        .is_none_or(|top| node.end <= file.ast[top.modifiers].end)
                    {
                        free.extend(close.map(|close| close.start));
                        continue;
                    }
                    _ = annotation_arrays.insert(node.start, is_named);
                    continue;
                }
                Data::Module { .. } => {
                    free.extend(file.previous(node.end).map(|token| token.start));
                    continue;
                }
                _ => continue,
            };
            let close = file
                .previous(node.end)
                .filter(|token| token.kind == TokenKind::RightBrace);
            if let (Some(close), Some(last)) = (close, children.last()) {
                _ = before.insert(close.start, *last);
            }
        }
        let mut braces = HashMap::new();
        let mut inner_arrays = HashSet::new();
        let mut open: Vec<u32> = Vec::new();
        for token in &file.lexed.tokens {
            match token.kind {
                TokenKind::LeftBrace => {
                    let is_array = |at: &u32| annotation_arrays.contains_key(at);
                    if is_array(&token.start)
                        && let Some(outer) = open.iter().rev().find(|at| !is_array(at))
                        && file.line_index(*outer) == file.line_index(token.start)
                    {
                        _ = inner_arrays.insert(token.start);
                    }
                    open.push(token.start);
                }
                TokenKind::RightBrace => braces.extend(open.pop().map(|open| (token.start, open))),
                TokenKind::Keyword(Keyword::Else | Keyword::Catch | Keyword::Finally) => {
                    goes_on.extend(file.previous(token.start).map(|before| before.start));
                }
                _ => {}
            }
        }
        Self {
            file,
            before,
            braces,
            switches,
            labels,
            annotation_arrays,
            inner_arrays,
            goes_on,
            nested_arrays,
            arguments,
            free,
        }
    }

    fn fits(&self, comment: u32, next: Token, column: usize) -> bool {
        let file = self.file;
        if file.line_index(comment) == file.line_index(next.start) {
            return true;
        }
        if self.free.contains(&next.start) {
            return true;
        }
        let line = line_column(file, next.start);
        let last = self.before.get(&next.start).copied();
        match next.kind {
            TokenKind::RightBrace => self.fits_end(comment, next, last, column),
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
                        None if self.is_joined_default(case) => column == line,
                        None | Some((_, Data::Block { .. })) => {
                            column >= line.max(self.label_column(case))
                        }
                        Some((id, _)) => {
                            column == line || column == line_column(file, file.ast[id].start)
                        }
                    },
                    _ => column == line || self.is_below(comment, column),
                },
                None if self.labels.contains(&next.start) => column == line,
                None => column == line || self.is_below(comment, column),
            },
            _ => column == line || self.argument_column(next) == Some(column),
        }
    }

    fn fits_end(&self, comment: u32, brace: Token, last: Option<Id>, column: usize) -> bool {
        let file = self.file;
        let line = line_column(file, brace.start);
        let before = file.previous(comment);
        let end = before.map_or(0, |token| token.end);
        let open = self.braces.get(&brace.start).copied().unwrap_or_default();
        let is_near = file.line_index(end) + 1 == file.line_index(comment);
        let is_on_line_of_open =
            before.is_none_or(|token| file.line_index(token.start) == file.line_index(open));
        let follows_comma = before.is_some_and(|token| token.kind == TokenKind::Comma);
        let goes_on = file
            .next(brace.end)
            .is_some_and(|token| file.line_index(token.start) == file.line_index(brace.start));
        if let Some(is_named) = self.annotation_arrays.get(&open) {
            if is_on_line_of_open && self.inner_arrays.contains(&open) {
                return column >= line || !is_near;
            }
            let next = file.next(brace.end).map(|token| token.kind);
            let goes_on = goes_on && !is_named && next == Some(TokenKind::RightParen);
            return goes_on && column == line
                || !follows_comma && !is_near
                || column == line_column(file, end);
        }
        let constant = last.filter(|id| match file.data(*id) {
            Data::Variable(variable) => variable.enum_constant,
            _ => false,
        });
        let ends_constants =
            constant.is_some() && before.is_some_and(|token| token.kind == TokenKind::Semicolon);
        let separator = if ends_constants { before } else { None };
        let separator = separator.and_then(|token| file.previous(token.start));
        let follows_comma =
            follows_comma || separator.is_some_and(|token| token.kind == TokenKind::Comma);
        let is_far_constant = constant.is_some() && is_on_line_of_open && !ends_constants;
        if (follows_comma || is_far_constant) && !is_near {
            return column == line_column(file, end);
        }
        if let Some(constant) = constant.filter(|_| ends_constants && !follows_comma)
            && !(is_on_line_of_open && is_near)
        {
            return column == line_column(file, file.ast[constant].start);
        }
        if is_near && before.is_some_and(|token| self.ends_list_on_line(token, constant)) {
            return column >= line;
        }
        if is_on_line_of_open {
            if let Some(switch) = self.switches.get(&open) {
                if file.line_index(*switch) + 1 == file.line_index(comment) {
                    return self.is_below(comment, column);
                }
                match last.map(|id| file.data(id)) {
                    None => return column >= line,
                    Some(Data::Case { rule: false, .. }) => return true,
                    Some(_) => return self.follows_statement(comment, last, line, column),
                }
            }
            let ends_with_type = last.is_some_and(|id| {
                file.ast[id].end == end
                    && match file.data(id) {
                        Data::Method(method) => {
                            method.return_type.is_some() && !self.is_annotation_element(id)
                        }
                        Data::Class(_) => true,
                        _ => false,
                    }
            });
            if !ends_with_type {
                let is_empty = before.is_none_or(|token| token.start == open);
                return column >= line || last.is_none() && !is_near && !is_empty;
            }
        }
        if let Some(Data::Case {
            rule: false,
            statements,
            ..
        }) = last.map(|id| file.data(id))
        {
            return self.follows_group(comment, statements, line, column);
        }
        let goes_on = goes_on && self.goes_on.contains(&brace.start);
        goes_on && column == line || self.follows_statement(comment, last, line, column)
    }

    fn ends_list_on_line(&self, before: Token, constant: Option<Id>) -> bool {
        let file = self.file;
        let mut token = Some(before);
        while let Some(TokenKind::Comma | TokenKind::Semicolon) = token.map(|token| token.kind) {
            token = token.and_then(|token| file.previous(token.start));
        }
        let Some(open) = token.and_then(|token| self.braces.get(&token.start)) else {
            return false;
        };
        file.line_index(*open) == file.line_index(before.start)
            && match constant {
                Some(_) => file.is_first_on_line(*open),
                None => self.nested_arrays.contains(open),
            }
    }

    fn is_annotation_element(&self, id: Id) -> bool {
        let class = self.file.parent(id).map(|class| self.file.data(class));
        matches!(class, Some(Data::Class(class)) if class.kind == ClassKind::Annotation)
    }

    fn is_below(&self, comment: u32, column: usize) -> bool {
        let file = self.file;
        file.previous(comment).is_some_and(|token| {
            file.line_index(token.start) + 1 == file.line_index(comment)
                && column == line_column(file, token.start)
        })
    }

    fn is_joined_default(&self, case: Id) -> bool {
        let file = self.file;
        let start = file.ast[case].start;
        let is_default = file
            .next(start)
            .is_some_and(|token| token.kind == TokenKind::Keyword(Keyword::Default));
        let before = file.previous(start);
        let follows_label = before.is_some_and(|token| file.token_text(token) == ":");
        let end = before.map_or(0, |token| token.end);
        is_default && (follows_label || self.has_comment(start, end))
    }

    fn label_column(&self, case: Id) -> usize {
        let file = self.file;
        let has_statements = |id: Id| matches!(file.data(id), Data::Case { statements, .. } if !statements.is_empty());
        let start = |id: Id| file.ast[id].start;
        let cases = file.parent(case).map(|parent| file.data(parent));
        let Some(Data::Switch { cases, .. } | Data::SwitchExpression { cases, .. }) = cases else {
            return raw_column(file, start(case));
        };
        let at = cases.iter().position(|id| *id == case).unwrap_or_default();
        let first = cases
            .get(..at)
            .unwrap_or_default()
            .iter()
            .rev()
            .take_while(|id| !has_statements(**id))
            .filter(|id| {
                has_statements(case) || file.line_index(start(**id)) == file.line_index(start(case))
            })
            .last();
        raw_column(file, start(*first.unwrap_or(&case)))
    }

    fn argument_column(&self, token: Token) -> Option<usize> {
        let first = self.arguments.get(&token.start)?;
        Some(raw_column(self.file, *first))
    }

    fn follows_group(&self, comment: u32, group: &[Id], line: usize, column: usize) -> bool {
        let file = self.file;
        let end = file.previous(comment).map_or(0, |token| token.start);
        let first = group.first().map_or(end, |id| match file.data(*id) {
            Data::ExpressionStatement { expr } => mark(file, *expr),
            _ => file.ast[*id].start,
        });
        let is_led_by_comment = !matches!(
            group.first().map(|id| file.data(*id)),
            Some(
                Data::ExpressionStatement { .. }
                    | Data::Variable(_)
                    | Data::Labeled { .. }
                    | Data::Class(_)
            )
        );
        let above = if is_led_by_comment {
            self.comment_lines_above(first)
        } else {
            0
        };
        if file.line_index(first) + above == file.line_index(end) {
            column >= line || file.line_index(end) + 1 != file.line_index(comment)
        } else {
            self.follows_end(comment, end, column)
        }
    }

    fn comment_lines_above(&self, at: u32) -> usize {
        let file = self.file;
        let after = file.previous(at).map_or(0, |token| token.end);
        let comments = &file.lexed.comments;
        let from = comments.partition_point(|comment| comment.start < after);
        comments
            .iter()
            .skip(from)
            .take_while(|comment| comment.start < at)
            .filter(|comment| file.is_first_on_line(comment.start))
            .map(|comment| file.line_index(comment.end - 1) - file.line_index(comment.start) + 1)
            .sum()
    }

    fn first_comment(&self, comment: u32, after: u32) -> Option<u32> {
        let comments = &self.file.lexed.comments;
        let first = comments.partition_point(|other| other.start < after);
        let first = comments.get(first).map(|first| first.start);
        first.filter(|first| *first < comment)
    }

    fn has_comment(&self, comment: u32, after: u32) -> bool {
        self.first_comment(comment, after).is_some()
    }

    fn follows_end(&self, comment: u32, end: u32, column: usize) -> bool {
        let file = self.file;
        file.line_index(end) + 1 != file.line_index(comment) || column == line_column(file, end)
    }

    fn follows_statement(
        &self,
        comment: u32,
        last: Option<Id>,
        line: usize,
        column: usize,
    ) -> bool {
        let file = self.file;
        let end = file.previous(comment).map_or(0, |token| token.start);
        let Some(id) = last else {
            return self.follows_end(comment, end, column);
        };
        let node = &file.ast[id];
        let is_split = file.line_index(node.start) != file.line_index(end);
        let is_result = matches!(node.data, Data::Return { .. } | Data::Throw { .. });
        let is_cut = is_split && is_result && self.has_comment(comment, end);
        if self.has_start(id) && !is_cut {
            return column == line_column(file, node.start);
        }
        if matches!(node.data, Data::Block { .. }) && !is_split {
            return column >= line || file.line_index(end) + 1 != file.line_index(comment);
        }
        let is_prefix = match node.data {
            Data::ExpressionStatement { expr } => matches!(file.data(expr), Data::Unary { .. }),
            _ => false,
        };
        if is_split && !is_prefix {
            self.follows_end(comment, end, column)
        } else {
            column == line_column(file, end)
        }
    }

    fn has_start(&self, id: Id) -> bool {
        let file = self.file;
        match file.data(id) {
            Data::Labeled { .. }
            | Data::Case { .. }
            | Data::Assert { .. }
            | Data::Block { .. }
            | Data::Synchronized { .. }
            | Data::Break { .. }
            | Data::Continue { .. } => false,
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

fn raw_column(file: &File<'_>, at: u32) -> usize {
    let start = file.line_start(file.line_index(at));
    u32::try_from(start).map_or(0, |start| file.text(start, at).chars().count())
}

fn line_column(file: &File<'_>, at: u32) -> usize {
    let text = file.line_text(file.line_index(at));
    text.chars().take_while(|c| c.is_whitespace()).count()
}
