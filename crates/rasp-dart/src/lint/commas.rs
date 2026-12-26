use super::Linter;
use crate::ast::{Node, NodeId, ParameterKind};
use crate::options::Version;
use crate::token::{TokenId, TokenKind};

const RULE: &str = "require_trailing_commas";
const TALL_STYLE: Version = Version::new(3, 7);

impl Linter<'_> {
    pub(super) fn trailing_comma(&mut self, node: NodeId) {
        if self.language_version >= TALL_STYLE || !self.is_enabled(RULE) {
            return;
        }
        let ast = self.ast;
        let last = |list| ast.list(list).last().copied();
        let (open, close, last, place) = match ast.node(node) {
            Node::ArgumentList(list) => (
                list.left_parenthesis,
                list.right_parenthesis,
                last(list.arguments),
                None,
            ),
            Node::AssertInitializer(assertion) => (
                assertion.left_parenthesis,
                assertion.right_parenthesis,
                assertion.message.or(Some(assertion.condition)),
                None,
            ),
            Node::AssertStatement(assertion) => (
                assertion.left_parenthesis,
                assertion.right_parenthesis,
                assertion.message.or(Some(assertion.condition)),
                None,
            ),
            Node::FormalParameterList(list) if !self.is_of_extension_type(node) => (
                list.left_parenthesis,
                list.right_parenthesis,
                last(list.parameters),
                list.right_delimiter,
            ),
            Node::ListLiteral(literal) => (
                literal.left_bracket,
                literal.right_bracket,
                last(literal.elements),
                None,
            ),
            Node::SetOrMapLiteral(literal) => (
                literal.left_bracket,
                literal.right_bracket,
                last(literal.elements),
                None,
            ),
            _ => return,
        };
        let Some(last) = last else {
            return;
        };
        if ast.kind(ast.next(ast.end(last))) != TokenKind::Comma
            && !self.is_one_line(open, close)
            && !self.may_miss_a_comma(last)
        {
            self.report_token(
                RULE,
                place.unwrap_or(close),
                "Missing a required trailing comma.",
            );
        }
    }

    fn is_of_extension_type(&self, list: NodeId) -> bool {
        let ast = self.ast;
        let Some(primary) = ast.parent(list) else {
            return false;
        };
        matches!(ast.node(primary), Node::PrimaryConstructorDeclaration(_))
            && ast
                .parent(primary)
                .is_some_and(|owner| matches!(ast.node(owner), Node::ExtensionTypeDeclaration(_)))
    }

    fn is_one_line(&self, first: TokenId, last: TokenId) -> bool {
        let ast = self.ast;
        ast.line(ast.token(first).offset) == ast.line(ast.token(last).end)
    }

    fn may_miss_a_comma(&self, last: NodeId) -> bool {
        let ast = self.ast;
        let kind = match ast.node(last) {
            Node::RegularFormalParameter(parameter) => Some(parameter.kind),
            Node::FieldFormalParameter(parameter) => Some(parameter.kind),
            Node::SuperFormalParameter(parameter) => Some(parameter.kind),
            _ => None,
        };
        if kind.is_some_and(ParameterKind::is_named)
            || self.is_one_line(ast.begin(last), ast.end(last))
        {
            return false;
        }
        match ast.node(last) {
            Node::FunctionExpression(function) => {
                matches!(ast.node(function.body), Node::BlockFunctionBody(_))
            }
            Node::FunctionExpressionInvocation(call) => {
                let (open, _, close) = ast.argument_list(call.argument_list);
                matches!(ast.node(call.function), Node::FunctionExpression(_))
                    && self.is_one_line(open, close)
            }
            Node::SetOrMapLiteral(_) | Node::ListLiteral(_) => true,
            _ => ast.is_string_literal(last),
        }
    }
}
