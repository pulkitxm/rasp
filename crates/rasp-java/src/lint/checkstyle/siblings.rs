use super::whitespace::Sheet;
use crate::ast::{Data, Id};
use crate::lint::File;
use crate::token::TokenKind;

pub(super) fn token_after_switch(sheet: &Sheet<'_, '_>, switch: Id) -> Option<u32> {
    let file = sheet.file;
    let mut child = switch;
    loop {
        let parent = file.parent(child)?;
        let is_lambda = matches!(file.data(child), Data::Lambda { .. });
        let after = || file.next(file.ast[child].end).map(|token| token.start);
        let start = |index: usize| sheet.token(index).map(|token| token.start);
        let sibling = match file.data(parent) {
            Data::Parenthesized { .. } if is_header(file, parent) => None,
            Data::Parenthesized { .. } => after().filter(|_| !is_lambda),
            &Data::Binary { left, right, .. } if left == child => start(sheet.operator_of(right)),
            &Data::Conditional {
                condition, then, ..
            } if condition == child => start(sheet.operator_of(then)),
            &Data::Conditional { then, .. } if then == child => after().filter(|_| !is_lambda),
            &Data::InstanceOf { target, .. } => start(
                sheet
                    .pattern_anchor(target)
                    .unwrap_or_else(|| sheet.operator_of(target)),
            ),
            Data::MemberSelect { .. } => {
                file.previous(file.ast[parent].end).map(|token| token.start)
            }
            Data::Binary { .. }
            | Data::Conditional { .. }
            | Data::TypeCast { .. }
            | Data::Unary { .. }
            | Data::Assignment { .. }
            | Data::CompoundAssignment { .. }
            | Data::Lambda { .. } => {
                child = parent;
                continue;
            }
            Data::Variable(variable) => is_whole(file, parent, variable.modifiers)
                .then(|| separator(file, file.ast[parent].end))
                .flatten(),
            Data::ExpressionStatement { .. } if is_last_in_for(file, parent) => after(),
            Data::For { .. } | Data::ForEach { .. } | Data::Method(_) => after(),
            _ => None,
        };
        return sibling;
    }
}

fn is_header(file: &File<'_>, parenthesized: Id) -> bool {
    file.parent(parenthesized).is_some_and(|parent| {
        matches!(
            file.data(parent),
            Data::If { .. }
                | Data::While { .. }
                | Data::DoWhile { .. }
                | Data::Switch { .. }
                | Data::SwitchExpression { .. }
                | Data::Synchronized { .. }
        )
    })
}

fn separator(file: &File<'_>, end: u32) -> Option<u32> {
    let semicolon = file
        .previous(end)
        .filter(|token| token.kind == TokenKind::Semicolon);
    semicolon
        .or_else(|| file.next(end))
        .map(|token| token.start)
}

fn is_whole(file: &File<'_>, variable: Id, modifiers: Id) -> bool {
    let shares = |id: &Id| {
        *id != variable
            && matches!(file.data(*id), Data::Variable(other) if other.modifiers == modifiers)
    };
    file.parent(variable)
        .is_some_and(|parent| match file.data(parent) {
            Data::Class(class) => !class.members.iter().any(shares),
            Data::For { init, .. } => init.last() == Some(&variable),
            Data::Try { .. } => true,
            _ => false,
        })
}

fn is_last_in_for(file: &File<'_>, statement: Id) -> bool {
    file.parent(statement).is_some_and(|parent| {
        matches!(file.data(parent), Data::For { init, update, .. }
            if init.last() == Some(&statement) || update.last() == Some(&statement))
    })
}
