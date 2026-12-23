use std::collections::HashSet;

use super::super::report::{Kind, report};
use super::super::tree::{self, Role};
use super::super::types::NameKind;
use super::super::{File, Violation};
use super::unused::is_marked_unused;
use crate::ast::{Data, Id};

const RULE: Kind = ("PreserveStackTrace", 3);
const DEEPEST: usize = 200;

const GETTERS: [&str; 5] = [
    "java.lang.Throwable#fillInStackTrace()",
    "java.lang.reflect.InvocationTargetException#getTargetException()",
    "java.lang.reflect.InvocationTargetException#getCause()",
    "java.security.PrivilegedActionException#getException()",
    "java.security.PrivilegedActionException#getCause()",
];

struct Search<'f, 's> {
    file: &'f File<'s>,
    visited: HashSet<Id>,
    depth: usize,
}

pub(super) fn lost(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, node) in file.nodes() {
        let Data::Catch { param, block } = node.data else {
            continue;
        };
        let Some(name) = tree::variable(file, param).map(|variable| variable.name) else {
            continue;
        };
        if is_marked_unused(name) {
            continue;
        }
        let mut search = Search {
            file,
            visited: HashSet::new(),
            depth: 0,
        };
        for id in tree::descendants(file, block, false) {
            if let Data::Throw { expr } = file.data(id) {
                let thrown = tree::strip(file, *expr);
                if !search.consumes(&[param], thrown, true) {
                    let message = format!(
                        "Thrown exception does not preserve the stack trace of exception '{name}' on all code paths"
                    );
                    report(file, found, RULE, tree::location(file, thrown), message);
                }
            }
        }
    }
}

impl Search<'_, '_> {
    fn consumes(&mut self, params: &[Id], expr: Id, may_be_self: bool) -> bool {
        if self.depth > DEEPEST {
            return false;
        }
        self.depth += 1;
        let consumed = self.consumes_here(params, expr, may_be_self);
        self.depth -= 1;
        consumed
    }

    fn consumes_here(&mut self, params: &[Id], expr: Id, may_be_self: bool) -> bool {
        let file = self.file;
        let mut expr = tree::strip(file, expr);
        let mut may_be_self = may_be_self;
        loop {
            match file.data(expr) {
                Data::TypeCast { expr: inner, .. } => expr = tree::strip(file, *inner),
                Data::NewClass { args, body, .. } => {
                    return body.is_some_and(|body| self.inits_cause(params, body))
                        || self.argument_consumes(params, args);
                }
                Data::MethodInvocation { args, .. } => {
                    if self.argument_consumes(params, args) {
                        return true;
                    }
                    let Some((Some(qualifier), ..)) = tree::called(file, expr) else {
                        return false;
                    };
                    may_be_self = GETTERS
                        .iter()
                        .any(|getter| file.types().matches(expr, getter));
                    expr = tree::strip(file, qualifier);
                }
                Data::Conditional {
                    condition,
                    then,
                    otherwise,
                } => {
                    let mut params = params.to_vec();
                    if let Data::InstanceOf { target, .. } = tree::stripped(file, *condition)
                        && let Data::BindingPattern { variable } = file.data(*target)
                    {
                        params.push(*variable);
                    }
                    return self.consumes(&params, *then, may_be_self)
                        && self.consumes(&params, *otherwise, may_be_self);
                }
                Data::Identifier { .. } => {
                    return self.variable_consumes(params, expr, may_be_self);
                }
                _ => return false,
            }
        }
    }

    fn variable_consumes(&mut self, params: &[Id], access: Id, may_be_self: bool) -> bool {
        let file = self.file;
        if file.types().name_kind(access) != NameKind::Variable {
            return false;
        }
        if file.types().reference(access).is_none() {
            return true;
        }
        let Some(declared) = file.types().declaration(access) else {
            return false;
        };
        if params.contains(&declared) {
            return may_be_self;
        }
        if matches!(
            tree::role(file, declared),
            Role::Parameter | Role::Field | Role::EnumConstant | Role::RecordComponent
        ) {
            return false;
        }
        if !self.visited.insert(declared) {
            return false;
        }
        let init = tree::variable(file, declared).and_then(|variable| variable.init);
        if init.is_some_and(|init| self.consumes(params, init, may_be_self)) {
            return true;
        }
        let usages = file.types().usages(declared);
        usages.iter().any(|usage| {
            self.is_assigned(params, declared, *usage) || self.chain_consumes(params, *usage)
        })
    }

    fn is_assigned(&mut self, params: &[Id], declared: Id, usage: Id) -> bool {
        let file = self.file;
        let Some(
            Data::Assignment { target, value } | Data::CompoundAssignment { target, value, .. },
        ) = tree::parent_data(file, usage)
        else {
            return false;
        };
        if tree::strip(file, *target) != usage {
            return false;
        }
        let mut parts = tree::descendants(file, *value, false);
        parts.push(*value);
        let is_own = |id: &Id| {
            tree::accessed(file, *id).is_some() && file.types().declaration(*id) == Some(declared)
        };
        !parts.iter().any(is_own) && self.consumes(params, *value, true)
    }

    #[expect(
        clippy::match_same_arms,
        reason = "arms are listed by meaning and keep their order"
    )]
    fn chain_consumes(&mut self, params: &[Id], usage: Id) -> bool {
        let file = self.file;
        let mut child = usage;
        for above in file.ancestors(usage) {
            match file.data(above) {
                Data::Parenthesized { .. } | Data::ArrayAccess { .. } => {}
                Data::MemberSelect { .. } | Data::MemberReference { .. } => {}
                Data::MethodInvocation { select, args, .. } if *select == child => {
                    if self.argument_consumes(params, args) {
                        return true;
                    }
                }
                Data::NewClass {
                    enclosing, args, ..
                } if *enclosing == Some(child) => {
                    if self.argument_consumes(params, args) {
                        return true;
                    }
                }
                _ => return false,
            }
            child = above;
        }
        false
    }

    fn inits_cause(&mut self, params: &[Id], body: Id) -> bool {
        let file = self.file;
        let Some(class) = tree::class(file, body) else {
            return false;
        };
        let members =
            class.members.iter().copied().filter(|member| {
                matches!(file.data(*member), Data::Block { .. } | Data::Variable(_))
            });
        for member in members {
            for id in tree::descendants(file, member, false) {
                if let Some((_, "initCause", args)) = tree::called(file, id)
                    && file.types().matches(id, "java.lang.Throwable#initCause(_)")
                    && self.argument_consumes(params, args)
                {
                    return true;
                }
            }
        }
        false
    }

    fn argument_consumes(&mut self, params: &[Id], args: &[Id]) -> bool {
        args.iter().any(|arg| self.consumes(params, *arg, true))
    }
}
