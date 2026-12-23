use super::{Edits, Owners};
use crate::ast::{Node, NodeId};
use crate::lint::fix::{Edit, is_word};
use crate::lint::{Finding, Linter};
use crate::token::{TokenId, TokenKind};

const OPENING: [TokenKind; 1] = [TokenKind::Lt];
const CLOSING: [TokenKind; 3] = [TokenKind::Gt, TokenKind::GtGt, TokenKind::GtGtGt];
const FARTHEST: usize = 1_000;
const SHORTENING: [TokenKind; 3] = [
    TokenKind::Question,
    TokenKind::QuestionPeriod,
    TokenKind::QuestionPeriodPeriod,
];
const OPERATORS: &str = "!%&*+-./<=>?^|~";

fn run_together(left: &str, right: &str) -> bool {
    left.ends_with(|c| OPERATORS.contains(c))
        && right.starts_with(|c| OPERATORS.contains(c) || matches!(c, '[' | '(' | '{'))
        && !(left.ends_with('!') && right.starts_with(['!', '(']))
}

impl Linter<'_> {
    pub(super) fn without_parentheses(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let node = owners.exact(ast, finding, |node| {
            matches!(node, Node::ParenthesizedExpression(_))
        })?;
        let Node::ParenthesizedExpression(outer) = ast.node(node) else {
            return None;
        };
        if matches!(ast.node(outer.expression), Node::ParenthesizedExpression(_))
            || !self.keeps_its_meaning(node, outer.expression)
            || self.becomes_a_block(node, outer.expression)
            || self.becomes_generic(
                [ast.begin(outer.expression), ast.end(outer.expression)],
                [outer.left_parenthesis, outer.right_parenthesis],
            )
        {
            return None;
        }
        let source = ast.source.as_str();
        let (start, end) = (finding.start as usize, finding.end as usize);
        let (before, inside, after) = (
            &source[..start],
            &source[start + 1..end - 1],
            &source[end..],
        );
        if run_together(before, inside) || run_together(inside, after) {
            return None;
        }
        let gap = if before.ends_with(is_word) { " " } else { "" };
        Some(vec![
            Edit::replace(finding.start, finding.start + 1, gap),
            Edit::delete(finding.end - 1, finding.end),
        ])
    }

    fn can_be_called(&self, inner: NodeId) -> bool {
        matches!(
            self.ast.node(inner),
            Node::FunctionExpressionInvocation(_)
                | Node::IndexExpression(_)
                | Node::MethodInvocation(_)
                | Node::SimpleIdentifier(_)
                | Node::ThisExpression(_)
        ) && !self.is_type(inner)
            && !self.has(inner, &SHORTENING)
    }

    fn can_have_a_selector(&self, inner: NodeId) -> bool {
        let ast = self.ast;
        let is_whole = match ast.node(inner) {
            Node::AdjacentStrings(_)
            | Node::BooleanLiteral(_)
            | Node::DoubleLiteral(_)
            | Node::FunctionExpressionInvocation(_)
            | Node::IndexExpression(_)
            | Node::InstanceCreationExpression(_)
            | Node::IntegerLiteral(_)
            | Node::ListLiteral(_)
            | Node::MethodInvocation(_)
            | Node::NullLiteral(_)
            | Node::PrefixedIdentifier(_)
            | Node::PropertyAccess(_)
            | Node::SetOrMapLiteral(_)
            | Node::SimpleIdentifier(_)
            | Node::SimpleStringLiteral(_)
            | Node::StringInterpolation(_)
            | Node::ThisExpression(_) => true,
            Node::PostfixExpression(postfix) => ast.kind(postfix.operator) == TokenKind::Bang,
            _ => false,
        };
        is_whole && !self.is_type(inner) && !self.has(inner, &SHORTENING)
    }

    fn has(&self, node: NodeId, kinds: &[TokenKind]) -> bool {
        let ast = self.ast;
        let end = ast.end(node);
        std::iter::successors(Some(ast.begin(node)), |&token| {
            (token != end).then(|| ast.next(token))
        })
        .any(|token| kinds.contains(&ast.kind(token)))
    }

    pub(super) fn becomes_generic(&self, places: [TokenId; 2], removed: [TokenId; 2]) -> bool {
        let [first, last] = places;
        self.meets(last, &OPENING, false, removed) && self.meets(first, &CLOSING, true, removed)
    }

    fn meets(&self, from: TokenId, wanted: &[TokenKind], on: bool, removed: [TokenId; 2]) -> bool {
        use TokenKind as Kind;
        let ast = self.ast;
        let step = |token| {
            if on {
                ast.next(token)
            } else {
                ast.previous(token)
            }
        };
        let mut depth = 0;
        for token in std::iter::successors(Some(from), |&token| Some(step(token))).take(FARTHEST) {
            if removed.contains(&token) {
                continue;
            }
            let kind = ast.kind(token);
            let (enters, leaves) = match kind {
                Kind::OpenBrace | Kind::OpenBracket | Kind::OpenParen => (on, !on),
                Kind::CloseBrace | Kind::CloseBracket | Kind::CloseParen => (!on, on),
                _ => (false, false),
            };
            if enters {
                depth += 1;
            } else if leaves {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
            } else if depth == 0 {
                let starts_an_operand = matches!(
                    ast.kind(ast.previous(token)),
                    Kind::Comma | Kind::OpenBrace | Kind::OpenBracket | Kind::OpenParen
                );
                if wanted.contains(&kind) && !starts_an_operand {
                    return true;
                }
                let can_be_in_a_type = kind.is_keyword()
                    || OPENING.contains(&kind)
                    || CLOSING.contains(&kind)
                    || matches!(
                        kind,
                        Kind::Comma | Kind::Identifier | Kind::Period | Kind::Question
                    );
                if !can_be_in_a_type {
                    return false;
                }
            }
        }
        true
    }

    fn becomes_a_block(&self, node: NodeId, inner: NodeId) -> bool {
        let ast = self.ast;
        let is_block_like = matches!(
            ast.kind(ast.begin(inner)),
            TokenKind::OpenBrace | TokenKind::KwSwitch
        );
        is_block_like
            && std::iter::successors(ast.parent(node), |&node| ast.parent(node))
                .take_while(|&above| ast.begin(above) == ast.begin(node))
                .any(|node| matches!(ast.node(node), Node::ExpressionStatement(_)))
    }

    fn keeps_its_meaning(&self, node: NodeId, inner: NodeId) -> bool {
        let ast = self.ast;
        let Some(parent) = ast.parent(node) else {
            return false;
        };
        match ast.node(parent) {
            Node::AssignmentExpression(assignment) if assignment.left_hand_side == node => false,
            Node::FunctionExpressionInvocation(call) if call.function == node => {
                self.can_be_called(inner)
            }
            Node::CascadeExpression(cascade) if cascade.target == node => {
                self.can_have_a_selector(inner)
            }
            Node::IndexExpression(index) if index.target == Some(node) => {
                self.can_have_a_selector(inner)
            }
            Node::MethodInvocation(call) if call.target == Some(node) => {
                self.can_have_a_selector(inner)
            }
            Node::PostfixExpression(_) | Node::PropertyAccess(_) => self.can_have_a_selector(inner),
            Node::ArgumentList(list) if list.arguments.len() == 1 => true,
            Node::ArgumentList(_)
            | Node::ConstructorFieldInitializer(_)
            | Node::ListLiteral(_)
            | Node::MapLiteralEntry(_)
            | Node::NamedArgument(_)
            | Node::RecordLiteral(_)
            | Node::RecordLiteralNamedField(_)
            | Node::SetOrMapLiteral(_)
            | Node::VariableDeclaration(_) => !self.has(inner, &[&OPENING[..], &CLOSING].concat()),
            _ => true,
        }
    }
}
