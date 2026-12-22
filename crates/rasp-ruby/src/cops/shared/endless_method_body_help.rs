use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

#[must_use]
pub fn is_endless_method_body(cx: &Cx<'_>, body: Node<'_>, adds_parentheses: bool) -> bool {
    let is_statement = body.is_any(&[
        Kind::Begin,
        Kind::Kwbegin,
        Kind::Rescue,
        Kind::Ensure,
        Kind::Masgn,
    ]);
    !(is_statement
        || is_low_precedence_body(body)
        || ends_with_omitted_hash_value(body)
        || ends_with_anonymous_argument(body)
        || (body.is_assignment() && assigned_value(body).is_some_and(is_multiple_values))
        || is_command_disallowed(body)
        || (!adds_parentheses && is_command_body_outside_statement(cx, body)))
}

fn is_low_precedence_body(body: Node<'_>) -> bool {
    match body.kind() {
        Kind::MatchPattern | Kind::MatchPatternP | Kind::WhilePost | Kind::UntilPost => true,
        Kind::And | Kind::Or => body.is_semantic_operator(),
        Kind::If | Kind::While | Kind::Until => body.is_modifier_form(),
        _ => false,
    }
}

fn is_multiple_values(node: Node<'_>) -> bool {
    node.is(Kind::Array) && !node.is_bracketed()
}

fn ends_with_omitted_hash_value(body: Node<'_>) -> bool {
    body.descendants()
        .any(|n| n.is(Kind::Pair) && n.is_value_omission() && n.end_pos() == body.end_pos())
}

fn ends_with_anonymous_argument(body: Node<'_>) -> bool {
    body.descendants().any(|argument| {
        let is_anonymous = match argument.kind() {
            Kind::ForwardedRestarg | Kind::ForwardedKwrestarg => true,
            Kind::BlockPass => argument.child(0).is_none(),
            _ => false,
        };
        is_anonymous && argument.end_pos() == body.end_pos()
    })
}

fn is_keyword_block(node: Node<'_>) -> bool {
    node.is_any_block() && node.is_keywords()
}

#[must_use]
pub fn is_do_end_block(node: Node<'_>) -> bool {
    is_keyword_block(node) && !node.send_node().is_some_and(Node::is_lambda_literal)
}

fn is_command_disallowed(body: Node<'_>) -> bool {
    (body.is_assignment() && assigned_value(body).is_some_and(is_command_call))
        || (body.is_any_def() && body.is_endless() && body.body().is_some_and(is_command_call))
        || is_do_end_block_in_command_argument(body)
        || is_negated_command_call(body)
        || body
            .each_node()
            .any(|node| is_keyword_block(node) && node.send_node().is_some_and(is_command_call))
}

fn is_command_body_outside_statement(cx: &Cx<'_>, body: Node<'_>) -> bool {
    let Some(def) = body.parent().filter(|_| is_command_call(body)) else {
        return false;
    };
    if is_command_position(def) {
        return false;
    }
    argument_receiving_call(def).is_none_or(|call| cx.ruby < 40 || call.arguments().len() != 1)
}

fn is_command_position(def: Node<'_>) -> bool {
    let Some(parent) = def.parent() else {
        return true;
    };
    if parent.is(Kind::Masgn) {
        return false;
    }
    if parent.is_any(&[Kind::Begin, Kind::Kwbegin, Kind::Rescue, Kind::Ensure])
        || parent.is_assignment()
    {
        return true;
    }
    let is_def = |node: Option<Node<'_>>| node.is_some_and(|node| node.same(def));
    if parent.is_call() && parent.is_assignment_method() {
        return is_def(parent.last_argument());
    }
    match parent.kind() {
        Kind::Resbody
        | Kind::When
        | Kind::InPattern
        | Kind::While
        | Kind::Until
        | Kind::For
        | Kind::Class
        | Kind::Module
        | Kind::Sclass
        | Kind::Block
        | Kind::Numblock
        | Kind::Itblock => is_def(parent.body()),
        Kind::If => !parent.is_ternary() && !is_def(parent.condition()),
        Kind::Case | Kind::CaseMatch => is_def(parent.else_branch()),
        _ => false,
    }
}

fn argument_receiving_call(def: Node<'_>) -> Option<Node<'_>> {
    def.parent()
        .filter(|call| call.is_call() && call.arguments().iter().any(|arg| arg.same(def)))
}

fn is_do_end_block_in_command_argument(body: Node<'_>) -> bool {
    body.parent()
        .and_then(argument_receiving_call)
        .is_some_and(|call| !call.is_parenthesized())
        && body.each_node().any(is_do_end_block)
}

fn assigned_value(node: Node<'_>) -> Option<Node<'_>> {
    let mut node = node;
    while node.is_assignment() || node.is(Kind::Rescue) {
        node = if node.is(Kind::Rescue) {
            node.body()?
        } else {
            node.last_child().node()?
        };
    }
    Some(node)
}

#[must_use]
pub fn is_command_call(node: Node<'_>) -> bool {
    let Some(node) = node.send_node().or(Some(node)) else {
        return false;
    };
    match node.kind() {
        Kind::Return => node.has_arguments(),
        Kind::Send | Kind::Csend | Kind::Super | Kind::Yield => {
            node.has_arguments()
                && !node.is_parenthesized()
                && !node.is_operator_method()
                && !node.is_setter_method()
        }
        _ => false,
    }
}

fn is_negated_command_call(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.is_prefix_bang() && node.receiver().is_some_and(is_command_call)
}
