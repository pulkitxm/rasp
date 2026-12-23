use super::File;
use super::expressions::{field_access, is_same_variable, variable_access};
use super::tree;
use super::types::{Ty, Variable};
use crate::ast::{Data, Id};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Path<'s> {
    owner: Option<Variable>,
    segments: Vec<(&'s str, bool)>,
}

impl<'s> Path<'s> {
    pub(super) fn of(file: &File<'s>, id: Id) -> Option<Self> {
        let mut segments = Vec::new();
        let mut at = tree::strip(file, id);
        loop {
            if let Data::Identifier {
                name: "this" | "super",
            } = file.data(at)
            {
                let owner = None;
                return Some(Self { owner, segments });
            }
            if variable_access(file, at).is_some() {
                let owner = Some(file.types().reference(at)?);
                return Some(Self { owner, segments });
            }
            if let Some((expr, name)) = field_access(file, at) {
                segments.push((name, true));
                at = expr;
                continue;
            }
            let (Some(target), name, []) = tree::called(file, at)? else {
                return None;
            };
            if !is_getter(name) || file.types().call(at).sig.ret == Ty::VOID {
                return None;
            }
            segments.push((name, false));
            at = tree::strip(file, target);
        }
    }

    pub(super) fn matches(&self, file: &File<'s>, id: Id) -> bool {
        let mut at = tree::strip(file, id);
        for (wanted, is_field) in &self.segments {
            let next = if *is_field {
                field_access(file, at).filter(|(_, name)| name == wanted)
            } else {
                match tree::called(file, at) {
                    Some((Some(target), name, [])) if name == *wanted => {
                        Some((tree::strip(file, target), name))
                    }
                    _ => None,
                }
            };
            let Some((next, _)) = next else {
                return false;
            };
            at = next;
        }
        let is_owner = || match (file.types().reference(at), self.owner) {
            (Some(found), Some(owner)) => is_same_variable(found, owner),
            (None, None) => true,
            _ => false,
        };
        if variable_access(file, at).is_some() {
            return is_owner();
        }
        field_access(file, at).is_some_and(|(expr, _)| {
            matches!(file.data(expr), Data::Identifier { name: "this" }) && is_owner()
        })
    }
}

fn is_getter(name: &str) -> bool {
    let is_word = |prefix: &str| {
        name.strip_prefix(prefix)
            .and_then(|rest| rest.chars().next())
            .is_some_and(char::is_uppercase)
    };
    is_word("get") || is_word("is")
}
