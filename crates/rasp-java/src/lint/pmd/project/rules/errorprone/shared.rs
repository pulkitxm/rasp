use crate::ast::{Data, Id};
use crate::lint::pmd::File;
use crate::lint::pmd::report::Span;
use crate::lint::pmd::tree;

pub(super) fn receiver(file: &File<'_>, call: Id) -> Option<Id> {
    let (target, ..) = tree::called(file, call)?;
    target.map(|target| tree::strip(file, target))
}

pub(super) fn is_on_super(file: &File<'_>, call: Id) -> bool {
    receiver(file, call).is_some_and(|target| tree::is_super(file, target))
}

pub(super) fn calls_super(file: &File<'_>, expression: Option<Id>, name: &str) -> bool {
    expression
        .map(|expression| tree::strip(file, expression))
        .is_some_and(|call| {
            is_on_super(file, call)
                && tree::called(file, call).is_some_and(|(_, called, _)| called == name)
        })
}

pub(super) fn operand(file: &File<'_>, statement: Id) -> Option<Id> {
    match file.data(statement) {
        Data::ExpressionStatement { expr }
        | Data::Throw { expr }
        | Data::Yield { expr }
        | Data::ForEach { expr, .. }
        | Data::Synchronized { expr, .. } => Some(*expr),
        Data::Return { expr } => *expr,
        Data::If { condition, .. }
        | Data::While { condition, .. }
        | Data::DoWhile { condition, .. }
        | Data::Assert { condition, .. } => Some(*condition),
        Data::For { condition, .. } => *condition,
        Data::Switch { selector, .. } => Some(*selector),
        _ => None,
    }
}

pub(super) fn is_statement_call(file: &File<'_>, call: Id) -> bool {
    tree::parent(file, call).is_some_and(|above| tree::is_statement(file, above))
}

pub(super) fn declared_name(file: &File<'_>, ty: Id, name: u32) -> Option<Id> {
    let mut ty = tree::written_type(file, ty, name);
    while let Data::AnnotatedType { ty: inner, .. } = file.data(ty) {
        ty = *inner;
    }
    let is_named = matches!(
        file.data(ty),
        Data::Identifier { .. } | Data::MemberSelect { .. } | Data::ParameterizedType { .. }
    );
    is_named.then_some(ty)
}

pub(super) fn dotted(file: &File<'_>, name: Id) -> String {
    match file.data(name) {
        Data::Identifier { name } => (*name).to_owned(),
        Data::MemberSelect { expr, name } => format!("{}.{name}", dotted(file, *expr)),
        _ => String::new(),
    }
}

pub(super) fn is_negative(file: &File<'_>, literal: Id) -> bool {
    let (start, end) = tree::span(file, tree::strip(file, literal));
    file.text(start, end).starts_with('-')
}

pub(super) fn unsigned(file: &File<'_>, literal: Id) -> Span {
    let (start, end) = tree::span(file, literal);
    let last = file.tokens(start, end).last();
    (last.map_or(start, |last| last.start), end)
}
