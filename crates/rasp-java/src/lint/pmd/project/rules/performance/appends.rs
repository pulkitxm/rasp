use super::support::{declarators, method_name, receiver, statement_after};
use crate::ast::{Data, Id};
use crate::lint::pmd::expressions::{accessed, is_same_variable};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::Variable;
use crate::lint::pmd::{File, Violation};

const RULE: Kind = ("ConsecutiveAppendsShouldReuse", 3);
const MESSAGE: &str = "StringBuffer (or StringBuilder).append is called consecutively without reusing the target variable.";

pub(super) fn separate(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        match &node.data {
            Data::ExpressionStatement { .. } if tree::is_statement(file, id) => {
                let is_separate = appended(file, id).is_some_and(|variable| {
                    statement_after(file, id)
                        .and_then(|next| appended(file, next))
                        .is_some_and(|next| is_same_variable(variable, next))
                });
                if is_separate {
                    report(file, found, RULE, tree::span(file, id), MESSAGE);
                }
            }
            Data::Variable(variable) if tree::role(file, id) == Role::Local => {
                let is_built = variable
                    .init
                    .is_some_and(|init| is_append(file, tree::strip(file, init)));
                let is_continued = is_built
                    && statement_after(file, id)
                        .and_then(|next| appended(file, next))
                        .is_some_and(|next| matches!(next, Variable::Local(next) if next == id));
                if is_continued {
                    let first = declarators(file, id).first().copied().unwrap_or(id);
                    report(file, found, RULE, tree::name_span(file, first), MESSAGE);
                }
            }
            _ => {}
        }
    }
}

fn appended(file: &File<'_>, statement: Id) -> Option<Variable> {
    let Data::ExpressionStatement { expr } = file.data(statement) else {
        return None;
    };
    let expr = tree::strip(file, *expr);
    let target = match file.data(expr) {
        Data::MethodInvocation { .. } => chain_start(file, expr)?,
        Data::Assignment { target, value } | Data::CompoundAssignment { target, value, .. } => {
            _ = chain_start(file, tree::strip(file, *value))?;
            tree::strip(file, *target)
        }
        _ => return None,
    };
    _ = accessed(file, target)?;
    file.types().reference(target)
}

fn chain_start(file: &File<'_>, id: Id) -> Option<Id> {
    let mut at = id;
    while is_append(file, at) {
        at = receiver(file, at)?;
    }
    (at != id).then_some(at)
}

fn is_append(file: &File<'_>, id: Id) -> bool {
    if method_name(file, id) != Some("append") {
        return false;
    }
    let types = file.types();
    let call = types.call(id);
    if call.is_failed {
        return false;
    }
    let owner = types.declared_type(types.method(call.sig.sym).owner);
    types.is_exactly(owner, "java.lang.StringBuffer")
        || types.is_exactly(owner, "java.lang.StringBuilder")
}
