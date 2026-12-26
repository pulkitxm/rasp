use crate::ast::{Ast, Node, NodeId, NodeList};
use crate::token::{CommentKind, TokenId, TokenKind};

pub(super) fn has_comments_before(ast: &Ast, token: TokenId) -> bool {
    ast.token(token).comment_count > 0
}

pub(super) fn has_line_comment_before(ast: &Ast, token: TokenId) -> bool {
    ast.comments_before(token)
        .iter()
        .any(|comment| comment.kind == CommentKind::SingleLine)
}

pub(super) fn comma_after(ast: &Ast, node: NodeId) -> Option<TokenId> {
    let next = ast.next(ast.end(node));
    match ast.kind(next) {
        TokenKind::Comma => Some(next),
        TokenKind::Question if ast.kind(ast.next(next)) == TokenKind::Comma => Some(ast.next(next)),
        _ => None,
    }
}

pub(super) fn ends_with_comma(ast: &Ast, nodes: &[NodeId]) -> bool {
    nodes
        .last()
        .is_some_and(|&last| comma_after(ast, last).is_some())
}

pub(super) fn can_split(ast: &Ast, nodes: &[NodeId], right_bracket: TokenId) -> bool {
    !nodes.is_empty() || has_comments_before(ast, right_bracket)
}

pub(super) fn contains_line_comments(ast: &Ast, nodes: &[NodeId]) -> bool {
    nodes
        .iter()
        .any(|&node| has_line_comment_before(ast, ast.begin(node)))
}

pub(super) fn has_non_empty_body(ast: &Ast, node: NodeId) -> bool {
    let body = match ast.node(node) {
        Node::MethodDeclaration(method) => method.body,
        Node::FunctionDeclarationStatement(statement) => {
            return has_non_empty_body(ast, statement.function_declaration);
        }
        Node::FunctionDeclaration(function) => match ast.node(function.function_expression) {
            Node::FunctionExpression(expression) => expression.body,
            _ => return false,
        },
        _ => return false,
    };
    block_statements(ast, body).is_some_and(|statements| !statements.is_empty())
}

pub(super) fn block_statements(ast: &Ast, body: NodeId) -> Option<NodeList> {
    let Node::BlockFunctionBody(body) = ast.node(body) else {
        return None;
    };
    match ast.node(body.block) {
        Node::Block(block) => Some(block.statements),
        _ => None,
    }
}

pub(super) fn is_collection_literal(node: &Node) -> bool {
    matches!(
        node,
        Node::ListLiteral(_) | Node::RecordLiteral(_) | Node::SetOrMapLiteral(_)
    )
}

pub(super) fn is_control_flow_element(node: &Node) -> bool {
    matches!(node, Node::IfElement(_) | Node::ForElement(_))
}

pub(super) fn is_function_expression_body(ast: &Ast, node: NodeId) -> bool {
    let Some(parent) = ast.parent(node) else {
        return false;
    };
    matches!(ast.node(parent), Node::FunctionExpression(_))
        && !ast
            .parent(parent)
            .is_some_and(|outer| matches!(ast.node(outer), Node::FunctionDeclaration(_)))
}

pub(super) fn spread_collection_bracket(ast: &Ast, node: NodeId) -> Option<TokenId> {
    let Node::SpreadElement(spread) = ast.node(node) else {
        return None;
    };
    let (elements, left, right) = match ast.node(spread.expression) {
        Node::ListLiteral(list) => (list.elements, list.left_bracket, list.right_bracket),
        Node::SetOrMapLiteral(set) => (set.elements, set.left_bracket, set.right_bracket),
        _ => return None,
    };
    can_split(ast, ast.list(elements), right).then_some(left)
}

pub(super) fn argument_expression(ast: &Ast, argument: NodeId) -> NodeId {
    match ast.node(argument) {
        Node::NamedArgument(named) => named.argument_expression,
        _ => argument,
    }
}

pub(super) fn is_named_argument(ast: &Ast, argument: NodeId) -> bool {
    matches!(ast.node(argument), Node::NamedArgument(_))
}

pub(super) fn argument_list(ast: &Ast, node: NodeId) -> &[NodeId] {
    match ast.node(node) {
        Node::ArgumentList(list) => ast.list(list.arguments),
        _ => &[],
    }
}

pub(super) fn invocation_arguments<'a>(ast: &'a Ast, node: &Node) -> Option<&'a [NodeId]> {
    match node {
        Node::MethodInvocation(call) => Some(argument_list(ast, call.argument_list)),
        Node::InstanceCreationExpression(creation) => {
            Some(argument_list(ast, creation.argument_list))
        }
        Node::FunctionExpressionInvocation(call) => Some(argument_list(ast, call.argument_list)),
        _ => None,
    }
}

pub(super) fn is_string_literal(node: &Node) -> bool {
    matches!(
        node,
        Node::AdjacentStrings(_) | Node::SimpleStringLiteral(_) | Node::StringInterpolation(_)
    )
}

pub(super) fn is_multiline_string(ast: &Ast, node: NodeId) -> bool {
    if !matches!(
        ast.node(node),
        Node::SimpleStringLiteral(_) | Node::StringInterpolation(_)
    ) {
        return false;
    }
    let lexeme = ast.lexeme(ast.begin(node));
    let quoted = lexeme.strip_prefix('r').unwrap_or(lexeme);
    quoted.starts_with("'''") || quoted.starts_with("\"\"\"")
}

pub(super) fn is_trailing_comma_argument(ast: &Ast, node: NodeId) -> bool {
    let mut parent = ast.parent(node);
    if let Some(argument) = parent
        && is_named_argument(ast, argument)
    {
        parent = ast.parent(argument);
    }
    parent.is_some_and(|parent| ends_with_comma(ast, argument_list(ast, parent)))
}

fn identifier_name(ast: &Ast, node: NodeId) -> Option<&str> {
    match ast.node(node) {
        Node::SimpleIdentifier(identifier) => Some(ast.lexeme(identifier.token)),
        _ => None,
    }
}

pub(super) fn looks_like_static_call(ast: &Ast, node: NodeId) -> bool {
    let Node::MethodInvocation(call) = ast.node(node) else {
        return false;
    };
    let Some(target) = call.target else {
        return false;
    };
    let is_class = |node| identifier_name(ast, node).is_some_and(looks_like_class_name);
    match ast.node(target) {
        Node::SimpleIdentifier(_) => is_class(call.method_name) || is_class(target),
        Node::PrefixedIdentifier(prefixed) => is_class(prefixed.identifier),
        _ => false,
    }
}

fn looks_like_class_name(name: &str) -> bool {
    if matches!(name, "bool" | "double" | "int" | "num") {
        return true;
    }
    let public = name.strip_prefix('_').unwrap_or(name).as_bytes();
    public.first().is_some_and(u8::is_ascii_uppercase)
        && public[1..].iter().any(u8::is_ascii_lowercase)
}
