use crate::ast::LocKey;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::reparse::is_correction;
use crate::cops::shared::rescue_node::is_rescue_modifier;
use crate::kind::Kind;
use crate::meaning::fingerprint;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Lvasgn],
    autocorrect: true,
    make: |_| Box::new(RedundantSelfAssignmentBranch),
    ..CopDef::new("Style/RedundantSelfAssignmentBranch")
};

const STATEMENT_BODIES: &[Kind] = &[
    Kind::Kwbegin,
    Kind::Def,
    Kind::Defs,
    Kind::Block,
    Kind::Numblock,
    Kind::Itblock,
    Kind::Class,
    Kind::Module,
    Kind::Sclass,
    Kind::Rescue,
    Kind::Ensure,
];

struct RedundantSelfAssignmentBranch;

fn is_statement<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    let is_node = |other: Option<Node<'a>>| other.is_some_and(|other| other.same(node));
    match parent.kind() {
        kind if STATEMENT_BODIES.contains(&kind) => true,
        Kind::Begin => parent.loc_begin().is_none(),
        Kind::Resbody => !is_rescue_modifier(cx, parent),
        Kind::If => !parent.is_ternary() && !is_node(parent.condition()),
        Kind::When | Kind::InPattern | Kind::While | Kind::Until | Kind::For => {
            is_node(parent.body())
        }
        Kind::Case | Kind::CaseMatch => is_node(parent.else_branch()),
        _ => false,
    }
}

fn is_multiple_statements(branch: Option<Node<'_>>) -> bool {
    branch.is_some_and(|branch| branch.is(Kind::Begin) && branch.child_count() > 0)
}

fn modifier_form<'a>(expression: Node<'a>, value: Option<Node<'a>>, keyword: &str) -> String {
    let condition = expression.condition().map_or("", Node::source);
    let heredoc = value
        .and_then(|value| {
            let end = value.loc(LocKey::HeredocEnd)?;
            Some(end.with_begin(value.end_pos()).source())
        })
        .unwrap_or_default();
    let value = value.map_or("nil", Node::source);
    format!("{value} {keyword} {condition}{heredoc}")
}

fn is_same_value<'a>(corrected: Node<'_>, begin: usize, value: Option<Node<'a>>) -> bool {
    let is_void = value.is_some_and(|value| {
        value.is_any(&[
            Kind::Return,
            Kind::Break,
            Kind::Next,
            Kind::Redo,
            Kind::Retry,
        ])
    });
    let assigned = corrected
        .each_node()
        .find(|found| found.is(Kind::Lvasgn) && found.begin_pos() == begin)
        .and_then(Node::expression);
    !is_void
        && match (assigned, value) {
            (Some(assigned), None) => assigned.is(Kind::Nil),
            (Some(assigned), Some(value)) => {
                fingerprint(Some(assigned)) == fingerprint(Some(value))
            }
            _ => false,
        }
}

impl<'a> Cop<'a> for RedundantSelfAssignmentBranch {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(expression) = node.expression().filter(|n| n.is(Kind::If)) else {
            return;
        };
        let (if_branch, else_branch) = (expression.if_branch(), expression.else_branch());
        if !is_statement(cx, node)
            || is_multiple_statements(if_branch)
            || is_multiple_statements(else_branch)
            || else_branch.is_some_and(Node::is_elsif)
        {
            return;
        }
        let itself = |branch: &Node<'_>| node.sym(0) == Some(branch.source());
        let (branch, value, keyword) = if let Some(branch) = if_branch.filter(itself) {
            (branch, else_branch, "unless")
        } else if let Some(branch) = else_branch.filter(itself) {
            (branch, if_branch, "if")
        } else {
            return;
        };
        cx.add(branch, "Remove the self-assignment branch.", |fix| {
            let modifier = modifier_form(expression, value, keyword);
            let is_heredoc_inside = value
                .and_then(|value| value.loc(LocKey::HeredocEnd))
                .is_none_or(|end| end.end_pos() <= expression.end_pos());
            let is_safe = is_heredoc_inside
                && is_correction(
                    cx,
                    |fix| fix.replace(expression, &modifier),
                    |corrected, _, moved| is_same_value(corrected, moved(node.begin_pos()), value),
                );
            if is_safe {
                fix.replace(expression, modifier);
            }
        });
    }
}
