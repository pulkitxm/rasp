use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::kind::Kind;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(IfWithBooleanLiteralBranches),
    ..CopDef::new("Style/IfWithBooleanLiteralBranches")
};

struct IfWithBooleanLiteralBranches;

const MSG_FOR_ELSIF: &str =
    "Use `else` instead of redundant `elsif` with boolean literal branches.";

fn is_double_negative(node: Node<'_>) -> bool {
    let is_negation = |n: Node<'_>| n.is(Kind::Send) && n.child_count() == 2 && n.is_method("!");
    is_negation(node) && node.receiver().is_some_and(is_negation)
}

fn is_boolean(cx: &Cx<'_>, condition: Option<Node<'_>>) -> bool {
    condition.is_some_and(|node| match node.kind() {
        Kind::Begin => is_boolean(cx, node.node(0)),
        Kind::Or => is_boolean(cx, node.lhs()) && is_boolean(cx, node.rhs()),
        Kind::And => is_boolean(cx, node.rhs()),
        Kind::Send => {
            !is_allowed_method(cx.config, node.method_name())
                && (node.is_comparison_method()
                    || node.is_predicate_method()
                    || is_double_negative(node))
        }
        _ => false,
    })
}

fn replacement(node: Node<'_>, condition: Node<'_>) -> String {
    let source = condition.source();
    let is_opposite = node.node(1).is_some_and(|branch| branch.is(Kind::False));
    let needs_parentheses = condition.kind().is_operator_keyword()
        || (condition.is(Kind::Send) && condition.is_comparison_method());
    match (is_opposite, needs_parentheses) {
        (true, true) => format!("!({source})"),
        (true, false) => format!("!{source}"),
        _ => source.to_owned(),
    }
}

impl<'a> Cop<'a> for IfWithBooleanLiteralBranches {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(condition), Some(first), Some(second)) =
            (node.node(0), node.node(1), node.node(2))
        else {
            return;
        };
        let is_booleans = matches!(
            (first.kind(), second.kind()),
            (Kind::True, Kind::False) | (Kind::False, Kind::True)
        );
        if !is_booleans
            || !is_boolean(cx, Some(condition))
            || node.parent().is_some_and(Node::is_elsif)
        {
            return;
        }
        let (range, keyword) = match node.loc_keyword() {
            Some(keyword) if !node.is_ternary() => (keyword, format!("`{}`", keyword.source())),
            _ => (
                condition.range().end().with_end(node.end_pos()),
                "ternary operator".to_owned(),
            ),
        };
        let message = if node.is_elsif() {
            MSG_FOR_ELSIF.to_owned()
        } else {
            format!("Remove redundant {keyword} with boolean literal branches.")
        };
        cx.add(range, message, |fix| {
            let replacement = replacement(node, condition);
            if node.is_elsif() {
                fix.insert_before(node, "else\n");
                fix.replace(node, format!("{}{replacement}", spaces(first.column())));
            } else {
                fix.replace(node, replacement);
            }
        });
    }
}
