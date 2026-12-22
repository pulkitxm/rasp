use super::type_anchor;
use crate::ast::{Data, Flags, Id, Variable};
use crate::lint::{File, Finding};
use crate::token::TokenKind;
use std::collections::HashMap;

const ALLOWED: usize = 3;

fn is_counted(file: &File<'_>, id: Id) -> bool {
    !matches!(file.data(id), Data::Variable(_) | Data::EmptyStatement)
}

fn opens_scope(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Block { .. } | Data::Synchronized { .. } => true,
        Data::Labeled { body, .. } => matches!(file.data(*body), Data::Block { .. }),
        _ => false,
    }
}

fn anchor(file: &File<'_>, id: Id, variable: &Variable<'_>) -> u32 {
    let modifiers = &file.ast[variable.modifiers];
    match variable.ty {
        Some(ty) if modifiers.start == modifiers.end => type_anchor(file, ty),
        _ => file.ast[id].start,
    }
}

fn is_final(file: &File<'_>, variable: &Variable<'_>) -> bool {
    matches!(file.data(variable.modifiers),
        Data::Modifiers { flags, .. } if flags.contains(Flags::FINAL))
}

pub(super) fn usage_distance(file: &File<'_>, found: &mut Vec<Finding>) {
    let mut uses: HashMap<&str, Vec<u32>> = HashMap::new();
    for token in &file.lexed.tokens {
        if matches!(token.kind, TokenKind::Identifier | TokenKind::Underscore) {
            let places = uses.entry(file.token_text(*token)).or_default();
            places.push(token.start);
        }
    }
    let mut counted: Vec<usize> = Vec::new();
    for (_, node) in file.nodes() {
        let (Data::Block { statements, .. } | Data::Case { statements, .. }) = &node.data else {
            continue;
        };
        counted.clear();
        let mut total = 0;
        for id in statements {
            counted.push(total);
            total += usize::from(is_counted(file, *id));
        }
        for (index, id) in statements.iter().enumerate() {
            let Data::Variable(variable) = file.data(*id) else {
                continue;
            };
            let end = file.ast[*id].end;
            let place = uses.get(variable.name).and_then(|places| {
                let next = places.partition_point(|at| *at < end);
                places.get(next).copied()
            });
            let Some(place) = place else {
                continue;
            };
            let user = statements.partition_point(|id| file.ast[*id].end <= place);
            let (Some(user_id), Some(before), Some(own)) =
                (statements.get(user), counted.get(user), counted.get(index))
            else {
                continue;
            };
            if before - own < ALLOWED || opens_scope(file, *user_id) || is_final(file, variable) {
                continue;
            }
            let redeclared = matches!(file.data(*user_id),
                Data::Variable(other) if file.offset_of(other.name) == Some(place));
            if !redeclared {
                let message = format!("Declare `{}` closer to its first use", variable.name);
                let at = anchor(file, *id, variable);
                found.push(file.token_finding("VariableDeclarationUsageDistance", at, message));
            }
        }
    }
}
