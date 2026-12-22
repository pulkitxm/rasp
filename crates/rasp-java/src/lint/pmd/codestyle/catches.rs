use super::super::names::Names;
use super::super::report::{Kind, report};
use super::super::tree;
use super::super::{File, Violation};
use crate::ast::{Data, Id};
use crate::token::{Token, TokenKind};

const IDENTICAL: Kind = ("IdenticalCatchBranches", 3);
const OBJECT: Kind = ("ExtendsObject", 4);

pub fn identical(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, node) in file.nodes() {
        let Data::Try { catches, .. } = &node.data else {
            continue;
        };
        let mut kinds: Vec<Id> = Vec::new();
        for catch in catches {
            let Some(same) = kinds.iter().find(|kind| is_same(file, *catch, **kind)) else {
                kinds.push(*catch);
                continue;
            };
            let mut caught = String::new();
            if let Data::Catch { param, .. } = file.data(*same)
                && let Some(ty) = tree::variable(file, *param).and_then(|param| param.ty)
            {
                tree::print_type(file, ty, &mut caught);
            }
            let message = format!("'catch' branch identical to '{caught}' branch");
            report(file, found, IDENTICAL, tree::span(file, *catch), message);
        }
    }
}

fn parts<'f, 's>(file: &'f File<'s>, catch: Id) -> Option<(&'s str, &'f [Token])> {
    let Data::Catch { param, block } = file.data(catch) else {
        return None;
    };
    let (start, end) = tree::span(file, *block);
    Some((tree::variable(file, *param)?.name, file.tokens(start, end)))
}

fn is_same(file: &File<'_>, one: Id, two: Id) -> bool {
    let (Some((name, tokens)), Some((other_name, others))) = (parts(file, one), parts(file, two))
    else {
        return false;
    };
    let mut last = None;
    tokens.len() == others.len()
        && tokens.iter().enumerate().all(|(index, token)| {
            let next = tokens.get(index + 1).map(|next| next.kind);
            let is_renamed = token.kind == TokenKind::Identifier
                && !matches!(last, Some(TokenKind::Dot | TokenKind::DoubleColon))
                && next != Some(TokenKind::LeftParen);
            last = Some(token.kind);
            let text = file.token_text(*token);
            let expected = if is_renamed && text == name {
                other_name
            } else {
                text
            };
            others
                .get(index)
                .is_some_and(|other| file.token_text(*other) == expected)
        })
}

pub fn extends_object(file: &File<'_>, found: &mut Vec<Violation>) {
    let object = Names::new(file, &["java.lang.Object"]);
    for (_, class) in tree::classes(file) {
        if let Some(ty) = class.extends.filter(|ty| object.refers(file, *ty)) {
            let message = "No need to explicitly extend Object.";
            report(file, found, OBJECT, tree::span(file, ty), message);
        }
    }
}
