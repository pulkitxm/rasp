use super::{MARKERS, is_marked, method_anchor, raw_column};
use crate::ast::{Class, ClassKind, Data, Id, Method};
use crate::lint::{File, Finding};
use crate::token::TokenKind;
use std::collections::HashMap;

fn classes<'f, 's>(file: &'f File<'s>) -> impl Iterator<Item = &'f Class<'s>> {
    file.nodes().filter_map(|(_, node)| match &node.data {
        Data::Class(class) => Some(&**class),
        _ => None,
    })
}

fn methods<'f, 's>(
    file: &'f File<'s>,
    class: &'f Class<'s>,
) -> impl Iterator<Item = (usize, Id, &'f Method<'s>)> {
    class
        .members
        .iter()
        .enumerate()
        .filter_map(|(index, id)| match file.data(*id) {
            Data::Method(method) => Some((index, *id, &**method)),
            _ => None,
        })
}

fn follows(file: &File<'_>, before: Id, id: Id) -> bool {
    let end = file.ast[before].end;
    file.previous(file.ast[id].start)
        .is_none_or(|token| token.end <= end)
}

pub(in super::super) fn overloads(file: &File<'_>, found: &mut Vec<Finding>) {
    for class in classes(file) {
        let is_constant = class.kind == ClassKind::Enum && class.name.is_empty();
        if class.kind == ClassKind::Annotation || is_constant {
            continue;
        }
        let mut last: HashMap<&str, usize> = HashMap::new();
        for (index, id, method) in methods(file, class) {
            if method.constructor {
                continue;
            }
            let Some(before) = last.insert(method.name, index) else {
                continue;
            };
            let previous = class.members.get(before);
            if before + 1 != index || !previous.is_some_and(|previous| follows(file, *previous, id))
            {
                let message = format!("Put the overloads of `{}` side by side", method.name);
                let at = method_anchor(file, id);
                found.push(file.token_finding("OverloadMethodsDeclarationOrder", at, message));
            }
        }
    }
}

pub(in super::super) fn constructors(file: &File<'_>, found: &mut Vec<Finding>) {
    for class in classes(file) {
        let mut last: Option<usize> = None;
        let mut split = false;
        for (index, id, method) in methods(file, class) {
            if !method.constructor {
                continue;
            }
            if let Some(before) = last {
                let previous = class.members.get(before);
                split |= before + 1 != index
                    || !previous.is_some_and(|previous| follows(file, *previous, id));
            }
            if split {
                let message = "Put the constructors side by side".to_owned();
                let at = method_anchor(file, id);
                found.push(file.token_finding("ConstructorsDeclarationGrouping", at, message));
            }
            last = Some(index);
        }
    }
}

pub(in super::super) fn accessors(file: &File<'_>, found: &mut Vec<Finding>) {
    for class in classes(file) {
        if class.kind != ClassKind::Record {
            continue;
        }
        let components: Vec<&str> = class
            .record_components
            .iter()
            .filter_map(|id| match file.data(*id) {
                Data::Variable(variable) => Some(variable.name),
                _ => None,
            })
            .collect();
        for (_, id, method) in methods(file, class) {
            if !method.constructor
                && method.params.is_empty()
                && components.contains(&method.name)
                && !is_marked(file, method.modifiers, &MARKERS)
            {
                let message = format!("Add `@Override` to the accessor `{}`", method.name);
                let at = method_anchor(file, id);
                found.push(file.token_finding("MissingOverrideOnRecordAccessor", at, message));
            }
        }
    }
}

pub(super) fn finalizers(file: &File<'_>, found: &mut Vec<Finding>) {
    for class in classes(file) {
        if class.kind == ClassKind::Annotation {
            continue;
        }
        for (_, id, method) in methods(file, class) {
            if !method.constructor
                && method.name == "finalize"
                && method.params.is_empty()
                && method.receiver.is_none()
            {
                let message = "Do not write a finalizer".to_owned();
                found.push(file.token_finding("NoFinalizer", method_anchor(file, id), message));
            }
        }
    }
}

fn last_token(file: &File<'_>, mut expr: Id) -> u32 {
    loop {
        expr = match file.data(expr) {
            Data::Unary { expr: inner, .. }
            | Data::TypeCast { expr: inner, .. }
            | Data::Binary { right: inner, .. }
            | Data::Assignment { value: inner, .. }
            | Data::CompoundAssignment { value: inner, .. }
            | Data::Conditional {
                otherwise: inner, ..
            } => *inner,
            _ => return file.ast[expr].end.saturating_sub(1),
        };
    }
}

fn declaration(file: &File<'_>, id: Id) -> Option<(Id, u32)> {
    match file.data(id) {
        Data::Variable(variable) if !variable.enum_constant => {
            let last = match variable.init {
                Some(init) => last_token(file, init),
                None => file.offset_of(variable.name)?,
            };
            Some((variable.modifiers, last))
        }
        _ => None,
    }
}

pub(super) fn multiple_variables(file: &File<'_>, found: &mut Vec<Finding>) {
    for (_, node) in file.nodes() {
        let (siblings, are_fields) = match &node.data {
            Data::Class(class) => (&class.members, true),
            Data::Block { statements, .. } | Data::Case { statements, .. } => (statements, false),
            _ => continue,
        };
        let mut reported = None;
        for pair in siblings.windows(2) {
            let [id, next] = *pair else {
                continue;
            };
            let (Some((modifiers, last)), Some((next_modifiers, _))) =
                (declaration(file, id), declaration(file, next))
            else {
                continue;
            };
            let (start, end) = (file.ast[id].start, file.ast[id].end);
            let next_start = file.ast[next].start;
            if reported == Some(start) {
                continue;
            }
            let message = if modifiers == next_modifiers {
                "Declare each variable in its own statement"
            } else {
                let last = if are_fields { end - 1 } else { last };
                let between = file.tokens(end, next_start).len();
                if file.line(last) != file.line(next_start) || between > 1 {
                    continue;
                }
                "Declare each variable on its own line"
            };
            reported = Some(start);
            found.push(file.token_finding(
                "MultipleVariableDeclarations",
                start,
                message.to_owned(),
            ));
        }
    }
}

fn after_parens(file: &File<'_>, at: u32) -> u32 {
    let mut depth = 0_usize;
    let mut index = file.token_index(at);
    while let Some(token) = file.lexed.tokens.get(index) {
        match token.kind {
            TokenKind::LeftParen => depth += 1,
            TokenKind::RightParen if depth > 1 => depth -= 1,
            TokenKind::RightParen => return token.end,
            _ if depth == 0 => return at,
            _ => {}
        }
        index += 1;
    }
    at
}

fn after_annotation(file: &File<'_>, at: u32) -> u32 {
    let mut end = at;
    while let Some(name) = file.next(end + 1) {
        end = name.end;
        match file.next(end) {
            Some(dot) if dot.kind == TokenKind::Dot => end = dot.start,
            _ => break,
        }
    }
    after_parens(file, end)
}

pub(super) fn array_style(file: &File<'_>, found: &mut Vec<Finding>) {
    for (_, node) in file.nodes() {
        let (name, is_method) = match &node.data {
            Data::Variable(variable) if variable.receiver_name.is_none() => (variable.name, false),
            Data::Method(method) if !method.compact => (method.name, true),
            _ => continue,
        };
        let Some(start) = file.offset_of(name) else {
            continue;
        };
        let mut at = start + u32::try_from(name.len()).unwrap_or_default();
        if is_method {
            at = after_parens(file, at);
        }
        while let Some(token) = file.next(at) {
            match token.kind {
                TokenKind::At => at = after_annotation(file, token.start),
                TokenKind::LeftBracket => {
                    if raw_column(file, token.start) > raw_column(file, start) {
                        let message = "Put the array brackets after the type".to_owned();
                        found.push(file.token_finding("ArrayTypeStyle", token.start, message));
                    }
                    at = file.next(token.end).map_or(token.end, |close| close.end);
                }
                _ => break,
            }
        }
    }
}
