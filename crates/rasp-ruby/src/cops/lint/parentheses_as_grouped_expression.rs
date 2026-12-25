use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    incompatible: &["Style/RedundantParentheses"],
    make: |_| Box::new(ParenthesesAsGroupedExpression),
    ..CopDef::new("Lint/ParenthesesAsGroupedExpression")
};

struct ParenthesesAsGroupedExpression;

fn has_several_expressions<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    if !node.is(Kind::Begin) {
        return false;
    }
    let Some(expression) = node.node(0) else {
        return true;
    };
    node.child_count() > 1
        || cx
            .tokens_within(node)
            .iter()
            .any(|token| token.is_semicolon() && !expression.range().contains(token.range(cx.src)))
}

fn innermost(node: Node<'_>) -> Option<Node<'_>> {
    let mut node = node;
    while node.is(Kind::Begin) && node.child_count() == 1 {
        node = node.node(0)?;
    }
    Some(node)
}

fn is_assigning(node: Node<'_>) -> bool {
    node.is_assignment() || (node.is_call() && node.is_assignment_method())
}

fn assigns_several_values(node: Node<'_>) -> bool {
    node.is(Kind::Masgn)
        || (is_assigning(node)
            && node
                .last_child()
                .node()
                .is_some_and(|value| value.is(Kind::Array) && !value.is_bracketed()))
}

fn is_keyword_operator(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::And | Kind::Or => node.is_semantic_operator(),
        Kind::Rescue | Kind::MatchPatternP => true,
        Kind::Send => node.is_prefix_not(),
        _ => false,
    }
}

fn is_command_call(node: Node<'_>) -> bool {
    let call = if node.is_any_block() {
        node.send_node()
    } else {
        Some(node)
    };
    call.is_some_and(|call| {
        (call.is_call() || call.is_any(&[Kind::Super, Kind::Yield]))
            && call.has_arguments()
            && !call.is_parenthesized()
            && !call.is_operator_method()
    })
}

fn is_command_value(node: Option<Node<'_>>) -> bool {
    node.is_some_and(|node| is_command_call(node) || is_command_operand(node))
}

fn is_command_operand(node: Node<'_>) -> bool {
    if is_assigning(node) {
        return is_command_value(node.last_child().node());
    }
    if node.is(Kind::Send) && node.is_prefix_bang() {
        return is_command_value(node.receiver());
    }
    let mut first = node;
    while let Some(receiver) = first.receiver().filter(|_| first.is_call()) {
        first = receiver;
    }
    first.is_any_block() && first.is_keywords() && is_command_call(first)
}

fn is_valid_argument<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    node.is_any_block()
        || node.is_call()
        || node.kind().is_operator_keyword()
        || node.kind().is_range()
        || node.is(Kind::Hash)
        || (node.is(Kind::If) && node.is_ternary())
        || has_several_expressions(cx, node)
        || innermost(node).is_some_and(|inner| {
            assigns_several_values(inner)
                || is_keyword_operator(inner)
                || (inner.is_any(&[Kind::If, Kind::While, Kind::Until]) && inner.is_modifier_form())
                || is_command_operand(inner)
        })
}

impl<'a> Cop<'a> for ParenthesesAsGroupedExpression {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(argument) = node.first_argument() else {
            return;
        };
        let Some(selector) = node.loc_selector() else {
            return;
        };
        if node.arguments().len() != 1
            || node.is_parenthesized()
            || !argument.is_parenthesized_call()
            || !argument.source().starts_with('(')
            || argument.begin_pos() <= selector.end_pos()
            || node.is_operator_method()
            || node.is_setter_method()
            || is_valid_argument(cx, argument)
        {
            return;
        }
        let space = selector.end().with_end(argument.begin_pos());
        let message = format!("`{}` interpreted as grouped expression.", argument.source());
        cx.add(space, message, |fix| fix.remove(space));
    }
}
