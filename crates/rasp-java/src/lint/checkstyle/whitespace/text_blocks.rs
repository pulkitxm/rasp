use super::sheet::Sheet;
use crate::ast::{ClassKind, Data, Id};
use crate::lint::{File, Finding};
use crate::token::TokenKind;

const RULE: &str = "TextBlockGoogleStyleFormatting";

fn width(text: &str) -> usize {
    text.chars().count()
}

fn column(file: &File<'_>, at: u32) -> usize {
    let start = file.line_start(file.line_index(at));
    file.source.get(start..at as usize).map_or(0, width)
}

struct Line<'c, 'f, 's> {
    sheet: &'c Sheet<'f, 's>,
    line: usize,
}

impl Line<'_, '_, '_> {
    fn holds(&self, at: u32) -> bool {
        self.sheet.file.line_index(at) == self.line
    }

    fn holds_token(&self, index: usize) -> bool {
        let token = self.sheet.token(index);
        token.is_some_and(|token| self.holds(token.start))
    }

    fn holds_root(&self, id: Id) -> bool {
        let file = self.sheet.file;
        let node = &file.ast[id];
        let before = |id: Id| file.previous(file.ast[id].start);
        match &node.data {
            Data::Parenthesized { .. } | Data::ExpressionStatement { .. } => false,
            Data::Assignment { .. }
                if file
                    .parent(id)
                    .is_some_and(|parent| matches!(file.data(parent), Data::Annotation { .. })) =>
            {
                self.holds(node.start)
            }
            Data::MethodInvocation { select, .. } if self.sheet.is_constructor(*select) => {
                let name = file.token_index(file.ast[*select].end);
                self.holds_token(name.saturating_sub(1))
            }
            Data::NewArray {
                initializers: Some(_),
                ..
            } => {
                let close = file.token_index(node.end).saturating_sub(1);
                self.holds(node.start) || self.holds_token(self.sheet.partner(close))
            }
            Data::Variable(variable) => {
                let assign = variable.init.and_then(before);
                self.holds(node.start)
                    || !variable.enum_constant
                        && assign.is_some_and(|assign| self.holds(assign.start))
            }
            Data::Method(method) => {
                let keyword = method.default_value.and_then(before);
                self.holds(node.start) || keyword.is_some_and(|keyword| self.holds(keyword.start))
            }
            Data::Labeled { .. } => self.holds_token(file.token_index(node.start) + 1),
            Data::NewClass { .. }
                if file.parent(id).is_some_and(|parent| {
                    matches!(
                        file.data(parent),
                        Data::Variable(variable) if variable.enum_constant
                    )
                }) =>
            {
                false
            }
            _ => self.holds_token(self.sheet.operator_of(id)),
        }
    }

    fn follows_separator(&self, id: Id) -> bool {
        let file = self.sheet.file;
        let is_late = |list: &[Id]| list.first().is_some_and(|first| *first != id);
        let Some(parent) = file.parent(id) else {
            return false;
        };
        let in_list = match file.data(parent) {
            Data::MethodInvocation { args, .. } | Data::NewClass { args, .. } => is_late(args),
            Data::Annotation { .. } => true,
            Data::NewArray {
                initializers: Some(values),
                ..
            } => is_late(values),
            Data::ConstantCaseLabel { .. } => true,
            Data::Conditional { otherwise, .. } => return *otherwise == id,
            Data::Assert { detail, .. } => return *detail == Some(id),
            Data::ForEach { expr, .. } => return *expr == id,
            Data::Parenthesized { .. } => return true,
            Data::Binary { left, .. } if *left == id => {
                let holder = file.parent(parent).map(|holder| file.data(holder));
                return match holder {
                    Some(Data::Conditional { otherwise, .. }) => *otherwise == parent,
                    Some(Data::Parenthesized { .. }) => true,
                    _ => false,
                };
            }
            _ => false,
        };
        in_list
            && file.ancestors(parent).any(|holder| {
                matches!(file.data(holder), Data::Method(method) if !method.constructor)
                    && !file.parent(holder).is_some_and(|parent| {
                        matches!(
                            file.data(parent),
                            Data::Class(class) if class.kind == ClassKind::Annotation
                        )
                    })
            })
    }
}

fn check_starts(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    let file = sheet.file;
    for (id, node) in file.nodes() {
        if !matches!(node.data, Data::Literal { .. }) {
            continue;
        }
        let index = file.token_index(node.start);
        if index == 0
            || sheet.kind(index) != TokenKind::TextBlock
            || sheet.breaks_between(index - 1, index)
        {
            continue;
        }
        let line = Line {
            sheet,
            line: file.line_index(node.start),
        };
        let mut inline = line.follows_separator(id);
        for holder in file.ancestors(id) {
            if inline {
                break;
            }
            inline = line.holds_root(holder);
            if matches!(file.data(holder), Data::Block { .. } | Data::Class(_)) {
                break;
            }
        }
        if inline {
            let message = "Start a text block on its own line";
            sheet.report(found, RULE, node.start, message);
        }
    }
}

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    let file = sheet.file;
    check_starts(sheet, found);
    for (_, token, _) in sheet.tokens() {
        if token.kind != TokenKind::TextBlock {
            continue;
        }
        let open = column(file, token.start);
        let quotes = token.end.saturating_sub(3);
        if !file.is_first_on_line(quotes) {
            let message = "Put the closing quotes of a text block on their own line";
            sheet.report(found, RULE, quotes, message);
        }
        if column(file, quotes) != open {
            let message = "Align the closing quotes of a text block with the opening quotes";
            sheet.report(found, RULE, quotes, message);
        }
        let content = token.start.saturating_add(3).min(quotes);
        let shallow = file
            .text(content, quotes)
            .split('\n')
            .filter(|line| !line.trim().is_empty())
            .any(|line| width(line) - width(line.trim_start()) < open);
        if shallow {
            let message = "Indent the text at least as far as the opening quotes";
            sheet.report(found, RULE, content, message);
        }
    }
}
