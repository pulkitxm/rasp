use crate::arena::Arena;
use crate::ast::{BinaryOp, Data, Id, LiteralKind};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};

const BOOLEANS: Kind = ("SimplifyBooleanExpressions", 3);
const COLLAPSIBLE: Kind = ("CollapsibleIfStatements", 3);
const DENSITY: Kind = ("SwitchDensity", 3);
const NESTED: Kind = ("AvoidDeeplyNestedIfStmts", 3);

pub(super) fn deeply_nested(options: &mut Options<'_>) -> Check {
    let limit = super::positive(options, "problemDepth", 3);
    Box::new(move |file, found| {
        let mut depths: Arena<usize> = vec![0; file.ast.len()].into();
        file.ast.walk(file.root, &mut |id, above| {
            let outer = above.map_or(0, |above| depths[above]);
            let depth = outer + above.map_or(0, |above| nesting(file, above, id));
            depths[id] = depth;
            let is_too_deep = matches!(file.data(id), Data::If { .. }) && depth + 1 == limit;
            if is_too_deep {
                let message = "Deeply nested if..then statements are hard to read";
                report(file, found, NESTED, tree::span(file, id), message);
            }
            !is_too_deep
        });
    })
}

fn nesting(file: &File<'_>, above: Id, id: Id) -> usize {
    let Data::If {
        then, otherwise, ..
    } = file.data(above)
    else {
        return 0;
    };
    let is_else_if = matches!(file.data(id), Data::If { .. });
    usize::from(id == *then || *otherwise == Some(id) && !is_else_if)
}

pub(super) fn collapsible(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (_, node) in file.nodes() {
            let Data::If {
                then,
                otherwise: None,
                ..
            } = &node.data
            else {
                continue;
            };
            let inner = match tree::block(file, *then) {
                Some([only]) => *only,
                _ => *then,
            };
            if matches!(
                file.data(inner),
                Data::If {
                    otherwise: None,
                    ..
                }
            ) {
                let message = "This if statement could be combined with its parent";
                report(file, found, COLLAPSIBLE, tree::span(file, inner), message);
            }
        }
    })
}

pub(super) fn compared_to_boolean(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (_, node) in file.nodes() {
            let Data::Binary { op, left, right } = &node.data else {
                continue;
            };
            if !matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
                continue;
            }
            for side in [*left, *right] {
                if tree::is_literal(file, side, LiteralKind::Boolean) {
                    let message = "Avoid unnecessary comparisons in boolean expressions";
                    let literal = tree::strip(file, side);
                    report(
                        file,
                        found,
                        BOOLEANS,
                        tree::location(file, literal),
                        message,
                    );
                }
            }
        }
    })
}

pub(super) fn switch_density(options: &mut Options<'_>) -> Check {
    let limit = super::positive(options, "minimum", 10);
    Box::new(move |file, found| {
        for (id, node) in file.nodes() {
            let (Data::Switch { cases, .. } | Data::SwitchExpression { cases, .. }) = &node.data
            else {
                continue;
            };
            let labels: usize = cases.iter().map(|case| label_count(file, *case)).sum();
            let statements = statement_count(file, id);
            let is_dense = statements >= limit.saturating_mul(labels);
            if is_dense && (labels > 0 || statements > 0) {
                let message = "A high ratio of statements to labels in a switch statement.  Consider refactoring.";
                report(file, found, DENSITY, tree::location(file, id), message);
            }
        }
    })
}

fn label_count(file: &File<'_>, case: Id) -> usize {
    let Data::Case { labels, .. } = file.data(case) else {
        return 0;
    };
    let is_constant = |label: &Id| matches!(file.data(*label), Data::ConstantCaseLabel { .. });
    if labels.iter().all(is_constant) {
        labels.len()
    } else {
        1
    }
}

fn statement_count(file: &File<'_>, root: Id) -> usize {
    let mut count = 0;
    file.ast.walk(root, &mut |id, above| {
        count += usize::from(above.is_some() && is_statement(file, id));
        above.is_none() || !tree::is_boundary(file, id)
    });
    count
}

fn is_statement(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Variable(_) => {
            matches!(
                tree::role(file, id),
                Role::Local | Role::ForInit | Role::ForEach | Role::Resource
            ) && tree::is_first_declarator(file, id)
        }
        Data::Class(class) => !tree::is_anonymous(class) && !tree::is_nested(file, id),
        Data::ExpressionStatement { .. } => {
            tree::is_statement(file, id) || is_first_of_list(file, id)
        }
        Data::Block { .. }
        | Data::EmptyStatement
        | Data::If { .. }
        | Data::While { .. }
        | Data::DoWhile { .. }
        | Data::For { .. }
        | Data::ForEach { .. }
        | Data::Labeled { .. }
        | Data::Switch { .. }
        | Data::Synchronized { .. }
        | Data::Try { .. }
        | Data::Return { .. }
        | Data::Throw { .. }
        | Data::Break { .. }
        | Data::Continue { .. }
        | Data::Yield { .. }
        | Data::Assert { .. } => true,
        _ => false,
    }
}

fn is_first_of_list(file: &File<'_>, id: Id) -> bool {
    match file.parent(id).map(|above| file.data(above)) {
        Some(Data::For { init, update, .. }) => {
            init.first() == Some(&id) || update.first() == Some(&id)
        }
        _ => false,
    }
}
