use crate::ast::{BinaryOp, Data, LiteralKind, UnaryOp};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation};

const INVERSION: Kind = ("LogicInversion", 3);
const TERNARY: Kind = ("SimplifiedTernary", 3);

pub(super) fn logic_inversion(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, node) in file.nodes() {
        let Data::Unary {
            op: UnaryOp::Not,
            expr,
        } = node.data
        else {
            continue;
        };
        let compares = matches!(
            tree::stripped(file, expr),
            Data::Binary {
                op: BinaryOp::Equal
                    | BinaryOp::NotEqual
                    | BinaryOp::Less
                    | BinaryOp::LessEqual
                    | BinaryOp::Greater
                    | BinaryOp::GreaterEqual,
                ..
            }
        );
        if compares {
            let message = "Use opposite operator instead of the logic complement operator.";
            report(file, found, INVERSION, tree::span(file, expr), message);
        }
    }
}

pub(super) fn simplified_ternary(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Data::Conditional {
            condition,
            then,
            otherwise,
        } = node.data
        else {
            continue;
        };
        let has = |kind| {
            [condition, then, otherwise]
                .iter()
                .any(|part| tree::is_literal(file, *part, kind))
        };
        if has(LiteralKind::Boolean) && !has(LiteralKind::Null) {
            let span = tree::location(file, id);
            let message = "This conditional expression can be simplified with || or &&";
            report(file, found, TERNARY, span, message);
        }
    }
}
