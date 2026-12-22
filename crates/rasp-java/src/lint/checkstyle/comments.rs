use super::Rule;
use super::whitespace::Sheet;
use crate::ast::{Data, Id};
use crate::lint::{File, Finding};
use crate::token::{Keyword, Token, TokenKind};

pub(super) const RULES: &[Rule] = &[comments_indentation];

const RULE: &str = "CommentsIndentation";

pub(super) type Follows<'a> = &'a dyn Fn(u32) -> bool;

#[derive(Clone, Copy)]
pub(super) struct Scope<'a> {
    pub lines: bool,
    pub blocks: bool,
    pub follows: Option<Follows<'a>>,
}

enum Wanted {
    Anything,
    AtLeast(usize),
    OneOf(Vec<usize>),
}

impl Wanted {
    fn exactly(level: usize) -> Self {
        Self::OneOf(vec![level])
    }

    fn or(self, level: usize) -> Self {
        match self {
            Self::OneOf(mut levels) => {
                levels.push(level);
                Self::OneOf(levels)
            }
            other => other,
        }
    }

    fn accepts(&self, level: usize) -> bool {
        match self {
            Self::Anything => true,
            Self::AtLeast(least) => level >= *least,
            Self::OneOf(levels) => levels.contains(&level),
        }
    }

    fn describe(&self) -> String {
        match self {
            Self::Anything => String::new(),
            Self::AtLeast(level) => format!("at least {level}"),
            Self::OneOf(levels) => {
                let levels: Vec<String> = levels.iter().map(ToString::to_string).collect();
                levels.join(" or ")
            }
        }
    }
}

fn comments_indentation(file: &File<'_>, found: &mut Vec<Finding>) {
    let scope = Scope {
        lines: true,
        blocks: true,
        follows: None,
    };
    check(file, scope, found);
}

pub(super) fn check(file: &File<'_>, scope: Scope<'_>, found: &mut Vec<Finding>) {
    let comments = &file.lexed.comments;
    let mut places = None;
    for (index, comment) in comments.iter().enumerate() {
        if !file.is_first_on_line(comment.start) {
            continue;
        }
        let is_line = file.text(comment.start, comment.end).starts_with("//");
        if !(if is_line { scope.lines } else { scope.blocks }) {
            continue;
        }
        let line = file.line_index(comment.start);
        let after = comments.get(index + 1);
        if scope.follows.is_some()
            && after.is_some_and(|after| file.line_index(after.start) == line)
        {
            continue;
        }
        let Some(next) = file.next(comment.end) else {
            return;
        };
        if file.line_index(comment.start) == file.line_index(next.start) {
            continue;
        }
        let level = level_of(file, comment.start);
        let is_run = comments[index + 1..]
            .iter()
            .take_while(|other| other.start < next.start)
            .any(|other| level_of(file, other.start) == level);
        if is_run {
            continue;
        }
        let place = Place {
            file,
            at: comment.start,
            next,
            owners: places.get_or_insert_with(|| Owners::new(file)),
            follows: scope.follows,
        };
        let wanted = place.wanted();
        if !wanted.accepts(level) {
            let message = format!(
                "The comment is indented by {level}, the code next to it asks for {}",
                wanted.describe()
            );
            found.push(file.finding(RULE, comment.start, message));
        }
    }
}

fn level_of(file: &File<'_>, at: u32) -> usize {
    let start = file.line_start(file.line_index(at));
    file.source[start..at as usize].chars().count()
}

fn line_level(file: &File<'_>, at: u32) -> usize {
    let text = file.line_text(file.line_index(at));
    text.chars().take_while(|c| c.is_whitespace()).count()
}

struct Owners<'f, 's> {
    sheet: Sheet<'f, 's>,
    braces: Vec<(u32, Id)>,
    cases: Vec<(u32, Id)>,
    calls: Vec<(u32, Id)>,
    names: Vec<(u32, Id)>,
}

impl<'f, 's> Owners<'f, 's> {
    fn new(file: &'f File<'s>) -> Self {
        let mut owners = Self {
            sheet: Sheet::new(file),
            braces: Vec::new(),
            cases: Vec::new(),
            calls: Vec::new(),
            names: Vec::new(),
        };
        for (id, node) in file.nodes() {
            match &node.data {
                Data::Module { .. } => {
                    let last = file.previous(node.end);
                    owners
                        .braces
                        .push((last.map_or(node.end, |last| last.end), id));
                }
                Data::Block { .. }
                | Data::Class(_)
                | Data::Switch { .. }
                | Data::SwitchExpression { .. }
                | Data::NewArray {
                    initializers: Some(_),
                    ..
                } => owners.braces.push((node.end, id)),
                Data::Case { .. } => owners.cases.push((node.start, id)),
                Data::MethodInvocation { select, .. } => {
                    owners.calls.push((node.end, id));
                    let end = file.ast[*select].end;
                    let name = file.previous(end);
                    let dot = match file.data(*select) {
                        Data::MemberSelect { expr, .. } => file.next(file.ast[*expr].end),
                        _ => None,
                    };
                    let starts = name.into_iter().chain(dot).map(|token| (token.start, id));
                    owners.names.extend(starts);
                }
                _ => {}
            }
        }
        owners.braces.sort_by_key(|(at, _)| *at);
        owners.cases.sort_by_key(|(at, _)| *at);
        owners.calls.sort_by_key(|(at, _)| *at);
        owners.names.sort_by_key(|(at, _)| *at);
        owners
    }
}

fn owner(owners: &[(u32, Id)], at: u32) -> Option<Id> {
    let index = owners.binary_search_by_key(&at, |(at, _)| *at).ok()?;
    Some(owners[index].1)
}

struct Place<'f, 's> {
    file: &'f File<'s>,
    at: u32,
    next: Token,
    owners: &'f Owners<'f, 's>,
    follows: Option<Follows<'f>>,
}

impl Place<'_, '_> {
    fn wanted(&self) -> Wanted {
        let level = level_of(self.file, self.next.start);
        let code = Wanted::exactly(level);
        match self.next.kind {
            TokenKind::RightBrace => self.before_brace(level),
            TokenKind::RightParen => {
                let call = owner(&self.owners.calls, self.next.end);
                code.or(self.first_argument(call).unwrap_or(level))
            }
            TokenKind::Keyword(Keyword::Case | Keyword::Default) => {
                owner(&self.owners.cases, self.next.start)
                    .and_then(|case| self.before_case(case, level))
                    .unwrap_or(code)
            }
            _ => {
                let call = owner(&self.owners.names, self.next.start);
                code.or(self.first_argument(call).unwrap_or(level))
            }
        }
    }

    fn first_argument(&self, call: Option<Id>) -> Option<usize> {
        let call = call?;
        let Data::MethodInvocation { select, args, .. } = self.file.data(call) else {
            return None;
        };
        let sheet = &self.owners.sheet;
        if sheet.is_constructor(*select) {
            return None;
        }
        let token = match args.first() {
            Some(first) => sheet.token(sheet.operator_of(*first))?,
            None => self.file.previous(self.file.ast[call].end)?,
        };
        Some(level_of(self.file, token.start))
    }

    fn before_case(&self, case: Id, level: usize) -> Option<Wanted> {
        let cases = self.cases(self.file.parent(case)?)?;
        let at = cases.iter().position(|other| *other == case)?;
        let previous = cases[at.checked_sub(1)?];
        let Data::Case {
            rule, statements, ..
        } = self.file.data(previous)
        else {
            return None;
        };
        if *rule {
            return Some(match self.above() {
                Wanted::OneOf(levels) => Wanted::OneOf(levels).or(level),
                _ => Wanted::exactly(level),
            });
        }
        Some(match statements.last() {
            Some(last) if !matches!(self.file.data(*last), Data::Block { .. }) => {
                self.start_of(*last).or(level)
            }
            _ => Wanted::AtLeast(line_level(self.file, self.file.ast[previous].start)),
        })
    }

    fn cases(&self, switch: Id) -> Option<&[Id]> {
        match self.file.data(switch) {
            Data::Switch { cases, .. } | Data::SwitchExpression { cases, .. } => Some(cases),
            _ => None,
        }
    }

    fn before_brace(&self, level: usize) -> Wanted {
        let Some(owner) = owner(&self.owners.braces, self.next.end) else {
            return self.above();
        };
        let is_switch = self.cases(owner).is_some();
        if is_switch
            && self.follows.is_some()
            && let Some(wanted) = self.after_switch_brace(owner, level)
        {
            return if self.goes_on(owner) {
                wanted.or(level)
            } else {
                wanted
            };
        }
        if self.follows.is_some()
            && self.is_in_annotation(owner)
            && let Some(wanted) = self.after_annotation_brace(owner)
        {
            return if self.goes_on(owner) {
                wanted.or(level)
            } else {
                wanted
            };
        }
        if self.is_beside_the_brace(owner) {
            return Wanted::AtLeast(level);
        }
        if self
            .previous()
            .is_none_or(|token| token.kind == TokenKind::LeftBrace)
        {
            return if is_switch {
                self.start_of(owner)
            } else {
                Wanted::AtLeast(level)
            };
        }
        let content = match self.file.data(owner) {
            Data::Module { .. } => return Wanted::Anything,
            Data::Block { statements, .. } => self.after_statements(statements, level),
            Data::Class(class) => self.after_members(&class.members, level),
            Data::Switch { cases, .. } | Data::SwitchExpression { cases, .. } => {
                self.after_cases(cases, level)
            }
            _ => match self.previous() {
                Some(token) if token.kind == TokenKind::Comma => self.line_of(token.start),
                _ => self.above(),
            },
        };
        if self.goes_on(owner) {
            content.or(level)
        } else {
            content
        }
    }

    fn is_beside_the_brace(&self, owner: Id) -> bool {
        let file = self.file;
        let Some(last) = self.previous() else {
            return false;
        };
        let line = file.line_index(last.start);
        if line + 1 != file.line_index(self.at) {
            return false;
        }
        let open = match file.data(owner) {
            Data::Block { .. } | Data::NewArray { .. } => file.ast[owner].start,
            Data::Class(_) => {
                let sheet = &self.owners.sheet;
                let open = sheet.partner(file.token_index(self.next.start));
                sheet.token(open).map_or(0, |token| token.start)
            }
            _ => return false,
        };
        let is_simple = |id: &Id| match file.data(*id) {
            Data::Return { expr } => expr.is_none(),
            Data::Method(method) => method.constructor,
            Data::Block { .. }
            | Data::ExpressionStatement { .. }
            | Data::Variable(_)
            | Data::Throw { .. }
            | Data::Break { .. }
            | Data::Continue { .. }
            | Data::Yield { .. }
            | Data::Assert { .. }
            | Data::Labeled { .. }
            | Data::EmptyStatement => true,
            _ => false,
        };
        let is_simple = match file.data(owner) {
            Data::Block { statements, .. } => statements.last().is_none_or(is_simple),
            Data::Class(class) => class.members.last().is_none_or(is_simple),
            _ => true,
        };
        is_simple && file.line_index(open) == line
    }

    fn is_in_annotation(&self, array: Id) -> bool {
        let file = self.file;
        let is_annotation = |id: Id| matches!(file.data(id), Data::Annotation { .. });
        let mut above = Some(array);
        while let Some(id) = above.filter(|id| {
            matches!(
                file.data(*id),
                Data::NewArray { .. } | Data::Assignment { .. }
            )
        }) {
            above = file.parent(id);
        }
        above.is_some_and(is_annotation)
    }

    fn after_annotation_brace(&self, array: Id) -> Option<Wanted> {
        let file = self.file;
        let last = self.previous()?;
        let line = file.line_index(self.at);
        let is_beside = file.line_index(last.start) + 1 == line;
        if last.kind == TokenKind::LeftBrace && !is_beside {
            return Some(Wanted::Anything);
        }
        let is_short_annotation = |id: &Id| {
            let node = &file.ast[*id];
            matches!(node.data, Data::Annotation { .. })
                && file.line_index(node.start) == file.line_index(node.end.saturating_sub(1))
        };
        let ends_with_annotation = match file.data(array) {
            Data::NewArray {
                initializers: Some(all),
                ..
            } => all.last().is_some_and(is_short_annotation),
            _ => false,
        };
        let is_open_beside = file.line_index(file.ast[array].start) + 1 == line;
        (is_open_beside || ends_with_annotation).then(|| self.line_of(last.start))
    }

    fn after_switch_brace(&self, switch: Id, level: usize) -> Option<Wanted> {
        let file = self.file;
        let last = self.previous()?;
        let sheet = &self.owners.sheet;
        let close = file.token_index(self.next.start);
        let first = sheet.partner(close);
        let open = sheet.token(first)?;
        let line = file.line_index(open.start);
        let is_beside = line + 1 == file.line_index(self.at);
        if !is_beside && last.start != open.start {
            return None;
        }
        let start = file.token_index(u32::try_from(file.line_start(line)).unwrap_or(0));
        let is_inner = (start..first)
            .any(|index| sheet.kind(index) == TokenKind::LeftBrace && sheet.partner(index) > close);
        let is_first = file.is_first_on_line(open.start);
        if !is_beside || is_first || is_inner || self.is_in_case(switch) {
            return Some(Wanted::AtLeast(level));
        }
        let has_rules = self
            .cases(switch)?
            .last()
            .is_some_and(|case| self.is_rule(*case));
        (!has_rules).then(|| self.line_of(open.start))
    }

    fn is_rule(&self, case: Id) -> bool {
        matches!(self.file.data(case), Data::Case { rule: true, .. })
    }

    fn is_in_case(&self, id: Id) -> bool {
        let mut above = self.file.parent(id);
        while let Some(id) = above {
            match self.file.data(id) {
                Data::Case { rule, .. } => return !rule,
                Data::Block { .. } | Data::Class(_) => return false,
                _ => above = self.file.parent(id),
            }
        }
        false
    }

    fn goes_on(&self, owner: Id) -> bool {
        if let Some(follows) = self.follows {
            return follows(self.next.start);
        }
        let Some(after) = self.file.next(self.next.end) else {
            return false;
        };
        let parent = self.file.parent(owner);
        let is_in = |wanted: fn(&Data<'_>) -> bool| {
            parent.is_some_and(|parent| wanted(self.file.data(parent)))
        };
        match after.kind {
            TokenKind::Keyword(Keyword::Else | Keyword::Catch | Keyword::Finally) => true,
            TokenKind::Keyword(Keyword::While) => {
                is_in(|data| matches!(data, Data::DoWhile { .. }))
            }
            TokenKind::RightParen => {
                matches!(self.file.data(owner), Data::NewArray { .. })
                    && is_in(|data| matches!(data, Data::Annotation { .. }))
            }
            _ => false,
        }
    }

    fn after_statements(&self, statements: &[Id], level: usize) -> Wanted {
        let Some(last) = statements.last().copied() else {
            return self.above();
        };
        let is_own_kind = match self.file.data(last) {
            Data::Block { .. } => return self.group(statements, level),
            Data::Return { .. } | Data::Throw { .. } => {
                let end = self.file.ast[last].end;
                !self
                    .file
                    .lexed
                    .comments
                    .iter()
                    .any(|comment| comment.start >= end && comment.start < self.at)
            }
            Data::Synchronized { .. }
            | Data::Labeled { .. }
            | Data::Assert { .. }
            | Data::Yield { .. }
            | Data::Break { .. }
            | Data::Continue { .. } => false,
            Data::ExpressionStatement { expr } => match self.file.data(*expr) {
                Data::MethodInvocation { select, .. } => !matches!(
                    self.file.data(*select),
                    Data::Identifier { name } | Data::MemberSelect { name, .. }
                        if matches!(*name, "this" | "super")
                ),
                _ => true,
            },
            _ => true,
        };
        if is_own_kind {
            self.start_of(last)
        } else {
            self.whole(last)
        }
    }

    fn after_cases(&self, cases: &[Id], level: usize) -> Wanted {
        let Some(last) = cases.last().copied() else {
            return self.above();
        };
        match self.file.data(last) {
            Data::Case {
                rule: true,
                body: Some(body),
                ..
            } if self.is_block_below(last, *body) => Wanted::AtLeast(level),
            Data::Case { rule: true, .. } => self.whole(last),
            Data::Case { statements, .. } => self.group(statements, level),
            _ => self.above(),
        }
    }

    fn is_block_below(&self, case: Id, block: Id) -> bool {
        let line = |at: u32| self.file.line_index(at);
        let node = &self.file.ast[block];
        self.follows.is_some()
            && matches!(node.data, Data::Block { .. })
            && line(node.start) == line(node.end.saturating_sub(1))
            && line(node.start) + 1 == line(self.at)
            && line(node.start) > line(self.file.ast[case].start)
    }

    fn after_members(&self, members: &[Id], level: usize) -> Wanted {
        let file = self.file;
        let from = members.last().map_or(0, |last| file.ast[*last].end);
        let extra: Vec<Token> = file
            .tokens(from, self.at)
            .iter()
            .rev()
            .take_while(|token| matches!(token.kind, TokenKind::Semicolon | TokenKind::Comma))
            .copied()
            .collect();
        let Some(last) = members.last().copied() else {
            return match extra.get(1) {
                Some(token) => self.line_of(token.start),
                None => Wanted::AtLeast(level),
            };
        };
        if let Data::Variable(variable) = file.data(last)
            && variable.enum_constant
        {
            return match extra.as_slice() {
                [] => self.whole(last),
                [.., comma] if comma.kind == TokenKind::Comma => self.line_of(comma.start),
                [_] => self.start_of(last),
                [_, before, ..] => self.line_of(before.start),
            };
        }
        if let Some(before) = extra.get(1) {
            return self.line_of(before.start);
        }
        let is_own_kind = match file.data(last) {
            Data::Class(_) => true,
            Data::Method(method) => !method.constructor && !self.is_in_annotation_type(last),
            _ => false,
        };
        if is_own_kind {
            self.start_of(last)
        } else if extra.is_empty() {
            self.after_annotation_default(last, level)
                .unwrap_or_else(|| self.whole(last))
        } else {
            self.line_of(from.saturating_sub(1))
        }
    }

    fn is_in_annotation_type(&self, member: Id) -> bool {
        self.file.parent(member).is_some_and(|parent| {
            matches!(self.file.data(parent), Data::Class(class)
                if class.kind == crate::ast::ClassKind::Annotation)
        })
    }

    fn after_annotation_default(&self, member: Id, level: usize) -> Option<Wanted> {
        let node = &self.file.ast[member];
        let Data::Method(method) = &node.data else {
            return None;
        };
        let value = method.default_value?;
        let line = self.file.line_index(node.end.saturating_sub(1));
        let starts_there = self.file.line_index(self.file.ast[value].start) == line
            && self
                .file
                .line_text(line)
                .trim_start()
                .starts_with("default")
            && self.file.line_index(node.start) != line;
        starts_there.then(|| self.group(&[value], level))
    }

    fn group(&self, statements: &[Id], level: usize) -> Wanted {
        let file = self.file;
        let is_one_line = match (statements.first(), statements.last()) {
            (Some(first), Some(last)) => {
                file.line_index(file.ast[*first].start)
                    == file.line_index(file.ast[*last].end.saturating_sub(1))
            }
            _ => true,
        };
        match self.above() {
            Wanted::OneOf(_) if is_one_line => Wanted::AtLeast(level),
            wanted => wanted,
        }
    }

    fn whole(&self, id: Id) -> Wanted {
        let node = &self.file.ast[id];
        let is_one_line =
            self.file.line_index(node.start) == self.file.line_index(node.end.saturating_sub(1));
        if is_one_line {
            self.start_of(id)
        } else {
            self.above()
        }
    }

    fn above(&self) -> Wanted {
        let line = self.file.line_index(self.at);
        match self.previous() {
            Some(token) if self.file.line_index(token.end.saturating_sub(1)) + 1 == line => {
                self.line_of(token.end.saturating_sub(1))
            }
            _ => Wanted::Anything,
        }
    }

    fn start_of(&self, id: Id) -> Wanted {
        self.line_of(self.file.ast[id].start)
    }

    fn line_of(&self, at: u32) -> Wanted {
        Wanted::exactly(line_level(self.file, at))
    }

    fn previous(&self) -> Option<Token> {
        self.file.previous(self.at)
    }
}
