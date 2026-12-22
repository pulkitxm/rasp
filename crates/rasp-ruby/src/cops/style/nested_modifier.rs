use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::node::COMPARISON_OPERATORS;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::While, Kind::If, Kind::Until],
    autocorrect: true,
    make: |_| Box::new(NestedModifier),
    ..CopDef::new("Style/NestedModifier")
};

struct NestedModifier;

fn is_modifier(node: Node<'_>) -> bool {
    node.kind().is_basic_conditional() && node.is_modifier_form()
}

fn is_low_precedence(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::And | Kind::Or => node.is_semantic_operator(),
        Kind::If => node.is_ternary(),
        Kind::Send if node.is_prefix_not() => true,
        Kind::Csend | Kind::Yield | Kind::Super
            if node.has_arguments() && !node.is_parenthesized() && !node.is_operator_method() =>
        {
            true
        }
        _ => node.is_assignment(),
    }
}

fn operand(condition: Node<'_>) -> String {
    if !condition.is(Kind::Send) || !condition.has_arguments() || condition.is_operator_method() {
        return condition.source().to_owned();
    }
    let receiver = condition
        .receiver()
        .map_or_else(String::new, |receiver| format!("{}.", receiver.source()));
    let arguments: Vec<_> = condition
        .arguments()
        .into_iter()
        .map(Node::source)
        .collect();
    format!(
        "{receiver}{}({})",
        condition.method_name(),
        arguments.join(", ")
    )
}

fn left_operand(condition: Node<'_>, operator: &str) -> String {
    let text = operand(condition);
    if (condition.is(Kind::Or) && operator == "&&") || is_low_precedence(condition) {
        format!("({text})")
    } else {
        text
    }
}

fn right_operand(condition: Node<'_>, is_negated: bool) -> String {
    let text = operand(condition);
    let is_comparison = condition.children().any(|child| {
        child
            .sym()
            .is_some_and(|name| COMPARISON_OPERATORS.contains(&name))
    });
    let bang = if is_negated { "!" } else { "" };
    if (is_negated && condition.is(Kind::And))
        || condition.is(Kind::Or)
        || is_low_precedence(condition)
        || is_comparison
    {
        format!("{bang}({text})")
    } else {
        format!("{bang}{text}")
    }
}

fn combined_condition(outer: Node<'_>, inner: Node<'_>) -> Option<String> {
    let keyword = outer.keyword();
    let operator = if keyword == "if" { "&&" } else { "||" };
    Some(format!(
        "{keyword} {} {operator} {}",
        left_operand(outer.condition()?, operator),
        right_operand(inner.condition()?, keyword != inner.keyword())
    ))
}

impl<'a> Cop<'a> for NestedModifier {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(outer) = node.parent().filter(|outer| is_modifier(*outer)) else {
            return;
        };
        let Some(keyword) = node.loc_keyword().filter(|_| is_modifier(node)) else {
            return;
        };
        if cx.is_part_of_ignored_node(node) {
            return;
        }
        cx.add(keyword, "Avoid using nested modifiers.", |fix| {
            if node.is(Kind::If)
                && outer.is(Kind::If)
                && let Some(end) = outer.condition().map(Node::end_pos)
                && let Some(text) = combined_condition(outer, node)
            {
                fix.replace(keyword.with_end(end), text);
            }
        });
        cx.ignore_node(node);
    }
}
