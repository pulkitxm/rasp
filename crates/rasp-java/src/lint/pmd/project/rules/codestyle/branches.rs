use crate::ast::{BinaryOp, Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::expressions::is_null;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;

const BLOCK: Kind = ("UnnecessaryBlock", 3);
const TERNARY: Kind = ("ConfusingTernary", 3);

#[derive(Clone, Copy, PartialEq, Eq)]
enum NullBranch {
    Any,
    Then,
    Else,
}

pub(super) fn confusing(options: &mut Options<'_>) -> Check {
    let ignores_chains = options.flag("ignoreElseIf", false);
    let branch = null_branch(options);
    Box::new(move |file, found| {
        for (id, node) in file.nodes() {
            let condition = match node.data {
                Data::If {
                    condition,
                    otherwise: Some(otherwise),
                    ..
                } => {
                    let is_if = |id: Id| matches!(file.data(id), Data::If { .. });
                    if ignores_chains && (is_if(otherwise) || file.parent(id).is_some_and(is_if)) {
                        continue;
                    }
                    condition
                }
                Data::Conditional { condition, .. } => condition,
                _ => continue,
            };
            if is_negative(file, condition, branch) {
                let message = "Avoid if (x != y) ..; else ..;";
                report(file, found, TERNARY, tree::location(file, id), message);
            }
        }
    })
}

fn null_branch(options: &mut Options<'_>) -> NullBranch {
    match options.given("nullCheckBranch").map(str::trim) {
        None | Some("any" | "Any") => NullBranch::Any,
        Some("then" | "Then") => NullBranch::Then,
        Some("else" | "Else") => NullBranch::Else,
        Some(_) => {
            options.refuse("nullCheckBranch");
            NullBranch::Any
        }
    }
}

fn is_negative(file: &File<'_>, condition: Id, branch: NullBranch) -> bool {
    let mut pending = vec![condition];
    while let Some(next) = pending.pop() {
        let Data::Binary { op, left, right } = tree::stripped(file, next) else {
            if tree::negated(file, next).is_none() {
                return false;
            }
            continue;
        };
        let compares_null = is_null(file, *left) || is_null(file, *right);
        let is_match = match op {
            BinaryOp::And | BinaryOp::Or => {
                pending.extend([*right, *left]);
                true
            }
            BinaryOp::NotEqual => !compares_null || branch == NullBranch::Then,
            BinaryOp::Equal => compares_null && branch == NullBranch::Else,
            _ => false,
        };
        if !is_match {
            return false;
        }
    }
    true
}

pub(super) fn unnecessary_blocks(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (id, node) in file.nodes() {
            let Data::Block { statements, .. } = &node.data else {
                continue;
            };
            let Some(around) = file.parent(id).and_then(|above| tree::block(file, above)) else {
                continue;
            };
            let is_declaration =
                |one: &Id| matches!(file.data(*one), Data::Variable(_) | Data::Class(_));
            if around.len() == 1 || !statements.iter().any(is_declaration) {
                let message = "This block isn't necessary.";
                report(file, found, BLOCK, tree::span(file, id), message);
            }
        }
    })
}
