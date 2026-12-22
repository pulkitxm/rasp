use indexmap::IndexMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::nil_methods::is_nil_method;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Or, Kind::And],
    autocorrect: true,
    make: |_| Box::new(SafeNavigationConsistency),
    ..CopDef::new("Lint/SafeNavigationConsistency")
};

struct SafeNavigationConsistency;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dot {
    Plain,
    Safe,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Truth {
    Truthy,
    Falsey,
    Unknown,
}

fn collect_operands<'a>(node: Node<'a>, out: &mut Vec<Node<'a>>) {
    for operand in [node.lhs(), node.rhs()].into_iter().flatten() {
        if operand.kind().is_operator_keyword() {
            collect_operands(operand, out);
        } else if operand.is_call() {
            out.push(operand);
        }
    }
}

fn consistent_parts<'a>(cx: &Cx<'a>, operands: &[Node<'a>]) -> Option<(Dot, usize)> {
    let position = |parent: Kind, is_safe: bool| {
        operands.iter().position(|operand| {
            operand.parent().is_some_and(|n| n.is(parent))
                && operand.is(Kind::Csend) == is_safe
                && (is_safe || !is_nil_method(cx, operand.method_name()))
        })
    };
    let safe_in_and = position(Kind::And, true);
    let safe_in_or = position(Kind::Or, true);
    let plain_in_and = position(Kind::And, false);
    let plain_in_or = position(Kind::Or, false);
    match (safe_in_and, safe_in_or) {
        (Some(and), Some(or)) if and < or => None,
        (Some(and), _) => {
            let first = plain_in_and.map_or(and, |plain| plain.min(and));
            Some((Dot::Plain, first + 1))
        }
        (None, Some(or)) => match (plain_in_or, plain_in_and) {
            (Some(plain), _) if plain < or => Some((Dot::Plain, plain + 1)),
            (Some(_), _) => Some((Dot::Safe, or + 1)),
            (None, Some(plain)) if plain < or => Some((Dot::Plain, or)),
            _ => None,
        },
        (None, None) => None,
    }
}

fn is_appropriate(operand: Node<'_>, dot: Dot) -> bool {
    match dot {
        Dot::Safe => operand.is_safe_navigation(),
        Dot::Plain => operand.is_dot() || operand.is_operator_method(),
    }
}

fn is_inside(node: Node<'_>, ancestor: Node<'_>) -> bool {
    node.ancestors().any(|n| n.same(ancestor))
}

fn logical_path<'a>(guard: Node<'a>, operand: Node<'a>) -> Option<Vec<(Node<'a>, Node<'a>)>> {
    let mut path = Vec::new();
    let mut child = guard;
    for node in guard.ancestors() {
        if !node.is(Kind::Begin) {
            if !node.kind().is_operator_keyword() {
                return None;
            }
            path.push((node, child));
        }
        if is_inside(operand, node) {
            return Some(path);
        }
        child = node;
    }
    None
}

fn deciding_truth(node: Node<'_>) -> Truth {
    if node.is(Kind::And) {
        Truth::Truthy
    } else {
        Truth::Falsey
    }
}

fn child_truth<'a>(node: Node<'a>, child: Node<'a>, truth: Truth) -> Option<Truth> {
    let deciding = deciding_truth(node);
    if truth == deciding {
        Some(deciding)
    } else {
        node.lhs()
            .is_some_and(|lhs| lhs.same(child))
            .then_some(Truth::Unknown)
    }
}

fn is_guaranteed_by<'a>(guard: Node<'a>, operand: Node<'a>) -> bool {
    let Some(path) = logical_path(guard, operand) else {
        return false;
    };
    let Some(((shared, _), nested)) = path.split_last() else {
        return false;
    };
    nested
        .iter()
        .rev()
        .try_fold(deciding_truth(*shared), |truth, &(node, child)| {
            child_truth(node, child, truth)
        })
        .is_some_and(|truth| !guard.is(Kind::Csend) || truth == Truth::Truthy)
}

fn needs_correction<'a>(operands: &[Node<'a>], index: usize, dot: Dot) -> bool {
    let operand = operands[index];
    !is_appropriate(operand, dot)
        && (dot == Dot::Safe
            || operands[..index]
                .iter()
                .any(|&guard| is_guaranteed_by(guard, operand)))
}

fn register<'a>(cx: &Cx<'a>, operand: Node<'a>, dot: Dot) {
    let (message, text) = match dot {
        Dot::Plain => ("Use `.` instead of unnecessary `&.`.", "."),
        Dot::Safe => ("Use `&.` for consistency with safe navigation.", "&."),
    };
    if operand.is_operator_method() {
        cx.offense(operand, message);
    } else if let Some(range) = operand.loc_dot() {
        cx.add(range, message, |fix| fix.replace(range, text));
    } else {
        cx.abort();
    }
}

impl<'a> Cop<'a> for SafeNavigationConsistency {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let mut operands = Vec::new();
        collect_operands(node, &mut operands);
        let mut groups: IndexMap<&str, Vec<Node<'a>>> = IndexMap::new();
        for operand in operands {
            let receiver = operand.receiver().map_or("", Node::source);
            groups.entry(receiver).or_default().push(operand);
        }
        for operands in groups.values() {
            let Some((dot, begin)) = consistent_parts(cx, operands) else {
                continue;
            };
            for index in begin..operands.len() {
                if needs_correction(operands, index, dot) {
                    register(cx, operands[index], dot);
                }
            }
        }
    }
}
