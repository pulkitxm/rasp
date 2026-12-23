use super::super::report::{Kind, report};
use super::super::tree;
use super::super::types::{MethodId, Ty};
use super::super::typing::is_exactly;
use super::super::{File, Violation};
use crate::ast::{Data, Id};
use crate::token::{Token, TokenKind};

const IDENTICAL: Kind = ("IdenticalCatchBranches", 3);
const OBJECT: Kind = ("ExtendsObject", 4);

pub(super) fn identical(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, node) in file.nodes() {
        let Data::Try { catches, .. } = &node.data else {
            continue;
        };
        let mut kinds: Vec<Id> = Vec::new();
        for catch in catches {
            let Some(same) = kinds
                .iter()
                .find(|kind| is_same(file, *catch, **kind) && calls_same(file, *catch, **kind))
            else {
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

fn calls_same(file: &File<'_>, one: Id, two: Id) -> bool {
    let calls = |catch: Id| {
        let inside = tree::descendants(file, catch, true).into_iter();
        let mut calls: Vec<Id> = inside
            .filter(|id| {
                matches!(
                    file.data(*id),
                    Data::MethodInvocation { .. } | Data::NewClass { .. }
                )
            })
            .collect();
        calls.sort_unstable();
        calls
    };
    let (calls, others) = (calls(one), calls(two));
    calls.len() == others.len()
        && calls
            .into_iter()
            .zip(others)
            .all(|(one, two)| overrides_same(file, one, two))
}

fn overrides_same(file: &File<'_>, one: Id, two: Id) -> bool {
    let types = file.types();
    let (one, two) = (types.call(one).sig, types.call(two).sig);
    if one.sym == two.sym {
        return true;
    }
    if one.sym == MethodId::UNRESOLVED || two.sym == MethodId::UNRESOLVED {
        return false;
    }
    let name = types.method(one.sym).name;
    let is_same = |(left, right): (&Ty, &Ty)| {
        let index = one.vars.iter().position(|param| param.var == *left);
        left == right
            || index
                .and_then(|index| two.vars.get(index))
                .is_some_and(|param| param.var == *right)
    };
    if types.method(two.sym).name != name
        || one.params.len() != two.params.len()
        || one.vars.len() != two.vars.len()
        || !one.params.iter().zip(two.params.iter()).all(is_same)
    {
        return false;
    }
    types.supertypes(two.owner).iter().any(|above| {
        types.is_assignable(one.owner, *above)
            && types.class_of(*above).is_some_and(|class| {
                let methods = types.declared_methods(class);
                methods.into_iter().any(|(method, params)| {
                    method == one.sym
                        || (params.is_empty() && one.params.is_empty())
                            && types.method(method).name == name
                })
            })
    })
}

pub(super) fn extends_object(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, class) in tree::classes(file) {
        if let Some(ty) = class
            .extends
            .filter(|ty| is_exactly(file, *ty, "java.lang.Object"))
        {
            let message = "No need to explicitly extend Object.";
            report(file, found, OBJECT, tree::span(file, ty), message);
        }
    }
}
