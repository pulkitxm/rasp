use crate::ast::{Ast, Node, NodeId};
use crate::token::{CommentKind, TokenId, TokenKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BlockFormat {
    Function,
    Collection,
    Invocation,
    IndentedAdjacentStrings,
    UnindentedAdjacentStrings,
    None,
}

fn looks_like_class_name(name: &str) -> bool {
    if matches!(name, "bool" | "double" | "int" | "num") {
        return true;
    }
    let name = name.strip_prefix('_').unwrap_or(name);
    name.as_bytes().split_first().is_some_and(|(first, rest)| {
        first.is_ascii_uppercase() && rest.iter().any(u8::is_ascii_lowercase)
    })
}

fn starts_multiline(lexeme: &str) -> bool {
    let text = lexeme.strip_prefix('r').unwrap_or(lexeme);
    text.starts_with("'''") || text.starts_with("\"\"\"")
}

pub(crate) fn string_contents(lexeme: &str) -> &str {
    let text = lexeme.strip_prefix('r').unwrap_or(lexeme);
    ["'''", "\"\"\"", "'", "\""]
        .iter()
        .find_map(|quote| text.strip_prefix(quote)?.strip_suffix(quote))
        .unwrap_or("")
}

pub(crate) fn string_value(lexeme: &str) -> String {
    let mut text = string_contents(lexeme);
    let is_raw = lexeme.starts_with('r');
    let quotes = lexeme.trim_start_matches('r');
    if quotes.starts_with("'''") || quotes.starts_with("\"\"\"") {
        let first = text.find('\n').map_or(text.len(), |end| end + 1);
        if text[..first].ends_with('\n') && text[..first].trim().is_empty() {
            text = &text[first..];
        }
    }
    if is_raw {
        return text.to_owned();
    }
    unescape(text)
}

pub(crate) fn unescape(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_owned();
    }
    let mut value = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            value.push(c);
            continue;
        }
        let digits = match chars.next() {
            Some('x') => chars.by_ref().take(2).collect(),
            Some('u') if chars.as_str().starts_with('{') => {
                chars.by_ref().skip(1).take_while(|c| *c != '}').collect()
            }
            Some('u') => chars.by_ref().take(4).collect(),
            Some('n') => "a".to_owned(),
            Some('r') => "d".to_owned(),
            Some('f') => "c".to_owned(),
            Some('b') => "8".to_owned(),
            Some('t') => "9".to_owned(),
            Some('v') => "b".to_owned(),
            other => {
                value.extend(other);
                continue;
            }
        };
        value.extend(
            u32::from_str_radix(&digits, 16)
                .ok()
                .and_then(char::from_u32),
        );
    }
    value
}

impl Ast {
    pub(crate) fn has_comments_before(&self, token: TokenId) -> bool {
        self.token(token).comment_count > 0
    }

    pub(crate) fn has_comma_before(&self, token: TokenId) -> bool {
        self.kind(self.previous(token)) == TokenKind::Comma
    }

    pub(crate) fn has_line_comment_before(&self, token: TokenId) -> bool {
        self.comments_before(token)
            .iter()
            .any(|comment| comment.kind == CommentKind::SingleLine)
    }

    pub(crate) fn comma_after(&self, node: NodeId) -> Option<TokenId> {
        let next = self.next(self.end(node));
        if self.kind(next) == TokenKind::Comma {
            return Some(next);
        }
        let after = self.next(next);
        (self.kind(next) == TokenKind::Question && self.kind(after) == TokenKind::Comma)
            .then_some(after)
    }

    pub(crate) fn can_split(&self, elements: &[NodeId], right_bracket: TokenId) -> bool {
        !elements.is_empty() || self.has_comments_before(right_bracket)
    }

    pub(crate) fn contains_line_comments(
        &self,
        elements: &[NodeId],
        right_bracket: TokenId,
    ) -> bool {
        elements
            .iter()
            .any(|&element| self.has_line_comment_before(self.begin(element)))
            || self.has_line_comment_before(right_bracket)
    }

    pub(crate) fn argument_list(&self, list: NodeId) -> (TokenId, &[NodeId], TokenId) {
        match self.node(list) {
            Node::ArgumentList(node) => (
                node.left_parenthesis,
                self.list(node.arguments),
                node.right_parenthesis,
            ),
            _ => (self.begin(list), &[], self.end(list)),
        }
    }

    pub(crate) fn argument_list_can_split(&self, list: NodeId) -> bool {
        let (_, arguments, right_parenthesis) = self.argument_list(list);
        self.can_split(arguments, right_parenthesis)
    }

    pub(crate) fn has_non_empty_body(&self, node: NodeId) -> bool {
        let function = match self.node(node) {
            Node::MethodDeclaration(node) => return self.is_non_empty_block_body(node.body),
            Node::FunctionDeclarationStatement(node) => node.function_declaration,
            Node::FunctionDeclaration(_) => node,
            _ => return false,
        };
        let Node::FunctionDeclaration(declaration) = self.node(function) else {
            return false;
        };
        match self.node(declaration.function_expression) {
            Node::FunctionExpression(function) => self.is_non_empty_block_body(function.body),
            _ => false,
        }
    }

    fn is_non_empty_block_body(&self, body: NodeId) -> bool {
        let Node::BlockFunctionBody(body) = self.node(body) else {
            return false;
        };
        matches!(self.node(body.block), Node::Block(block) if !block.statements.is_empty())
    }

    pub(crate) fn is_control_flow_element(&self, node: NodeId) -> bool {
        matches!(self.node(node), Node::IfElement(_) | Node::ForElement(_))
    }

    pub(crate) fn spread_collection(&self, node: NodeId) -> Option<(TokenId, NodeId)> {
        let Node::SpreadElement(spread) = self.node(node) else {
            return None;
        };
        let (elements, right_bracket) = match self.node(spread.expression) {
            Node::ListLiteral(node) => (node.elements, node.right_bracket),
            Node::SetOrMapLiteral(node) => (node.elements, node.right_bracket),
            _ => return None,
        };
        self.can_split(self.list(elements), right_bracket)
            .then_some((spread.spread_operator, spread.expression))
    }

    pub(crate) fn is_multiline_string(&self, node: NodeId) -> bool {
        match self.node(node) {
            Node::SimpleStringLiteral(node) => starts_multiline(self.lexeme(node.literal)),
            Node::StringInterpolation(_) => starts_multiline(self.lexeme(self.begin(node))),
            _ => false,
        }
    }

    pub(crate) fn string_value(&self, node: NodeId) -> Option<String> {
        match self.node(node) {
            Node::SimpleStringLiteral(node) => Some(string_value(self.lexeme(node.literal))),
            Node::AdjacentStrings(node) => self
                .list(node.strings)
                .iter()
                .map(|&string| self.string_value(string))
                .collect(),
            _ => None,
        }
    }

    pub(crate) fn is_string_literal(&self, node: NodeId) -> bool {
        matches!(
            self.node(node),
            Node::SimpleStringLiteral(_) | Node::AdjacentStrings(_) | Node::StringInterpolation(_)
        )
    }

    pub(crate) fn argument_block_format(&self, node: NodeId) -> BlockFormat {
        match self.node(node) {
            Node::AdjacentStrings(_) if self.indents_adjacent_strings(node) => {
                BlockFormat::IndentedAdjacentStrings
            }
            Node::AdjacentStrings(_) => BlockFormat::UnindentedAdjacentStrings,
            Node::NamedArgument(argument) => self.block_format(argument.argument_expression),
            _ => self.block_format(node),
        }
    }

    pub(crate) fn block_format(&self, node: NodeId) -> BlockFormat {
        let splits = |elements, right_bracket, format| {
            if self.can_split(self.list(elements), right_bracket) {
                format
            } else {
                BlockFormat::None
            }
        };
        let invocation = |list| {
            if self.argument_list_can_split(list) {
                BlockFormat::Invocation
            } else {
                BlockFormat::None
            }
        };
        let collection = BlockFormat::Collection;
        match self.node(node) {
            Node::CascadeExpression(node)
                if node.cascade_sections.len() == 1 && self.can_block_split(node.target) =>
            {
                BlockFormat::Invocation
            }
            Node::FunctionExpression(function) => match self.node(function.body) {
                Node::BlockFunctionBody(body) => match self.node(body.block) {
                    Node::Block(block) => {
                        splits(block.statements, block.right_bracket, BlockFormat::Function)
                    }
                    _ => BlockFormat::None,
                },
                _ => BlockFormat::None,
            },
            Node::FunctionExpressionInvocation(node) => {
                if matches!(self.node(node.function), Node::FunctionExpression(_))
                    && self.block_format(node.function) == BlockFormat::Function
                {
                    BlockFormat::Function
                } else {
                    invocation(node.argument_list)
                }
            }
            Node::ListLiteral(node) => splits(node.elements, node.right_bracket, collection),
            Node::SetOrMapLiteral(node) => splits(node.elements, node.right_bracket, collection),
            Node::RecordLiteral(node) => splits(node.fields, node.right_parenthesis, collection),
            Node::SwitchExpression(node) => splits(node.cases, node.right_bracket, collection),
            Node::InstanceCreationExpression(node) => invocation(node.argument_list),
            Node::MethodInvocation(node) => invocation(node.argument_list),
            Node::SimpleStringLiteral(_) | Node::StringInterpolation(_)
                if self.is_multiline_string(node) =>
            {
                collection
            }
            Node::ParenthesizedExpression(node) => self.block_format(node.expression),
            Node::AwaitExpression(node) => self.block_format(node.expression),
            _ => BlockFormat::None,
        }
    }

    pub(crate) fn can_block_split(&self, node: NodeId) -> bool {
        match self.node(node) {
            Node::ConstantPattern(node) => self.can_block_split(node.expression),
            Node::ListPattern(node) => self.can_split(self.list(node.elements), node.right_bracket),
            Node::MapPattern(node) => self.can_split(self.list(node.elements), node.right_bracket),
            Node::ObjectPattern(node) => {
                self.can_split(self.list(node.fields), node.right_parenthesis)
            }
            Node::RecordPattern(node) => {
                self.can_split(self.list(node.fields), node.right_parenthesis)
            }
            _ => self.block_format(node) != BlockFormat::None,
        }
    }

    pub(crate) fn has_single_element(&self, node: NodeId) -> bool {
        let mut node = node;
        loop {
            node = match self.node(node) {
                Node::ParenthesizedExpression(node) => node.expression,
                Node::AwaitExpression(node) => node.expression,
                Node::PostfixExpression(node) => node.operand,
                _ => break,
            };
        }
        let single_argument = |list| self.argument_list(list).1.len() == 1;
        match self.node(node) {
            Node::MethodInvocation(node) => single_argument(node.argument_list),
            Node::InstanceCreationExpression(node) => single_argument(node.argument_list),
            Node::FunctionExpressionInvocation(node) => single_argument(node.argument_list),
            Node::ListLiteral(node) => node.elements.len() == 1,
            Node::SetOrMapLiteral(node) => node.elements.len() == 1,
            Node::RecordLiteral(node) => node.fields.len() == 1,
            _ => false,
        }
    }

    pub(crate) fn looks_like_static_call(&self, node: NodeId) -> bool {
        let Node::MethodInvocation(call) = self.node(node) else {
            return false;
        };
        let Some(mut target) = call.target else {
            return false;
        };
        if matches!(self.node(target), Node::SimpleIdentifier(_))
            && looks_like_class_name(self.text(call.method_name))
        {
            return true;
        }
        if let Node::PrefixedIdentifier(node) = self.node(target) {
            target = node.identifier;
        }
        matches!(self.node(target), Node::SimpleIdentifier(_))
            && looks_like_class_name(self.text(target))
    }

    pub(crate) fn cascade_allows_inline(&self, target: NodeId, sections: usize) -> bool {
        sections <= 1
            && !matches!(
                self.node(target),
                Node::ConditionalExpression(_)
                    | Node::BinaryExpression(_)
                    | Node::PrefixExpression(_)
                    | Node::AwaitExpression(_)
            )
    }

    fn string_siblings(&self, node: NodeId) -> Option<bool> {
        let is_other = |argument: NodeId| argument != node && self.is_string_literal(argument);
        let assertion = |condition: NodeId, message: Option<NodeId>| {
            Some(is_other(condition) || message.is_some_and(is_other))
        };
        match self.node(self.parent(node)?) {
            Node::ArgumentList(list) => {
                Some(self.list(list.arguments).iter().any(|&arg| is_other(arg)))
            }
            Node::AssertStatement(parent) => assertion(parent.condition, parent.message),
            Node::AssertInitializer(parent) => assertion(parent.condition, parent.message),
            _ => None,
        }
    }

    pub(crate) fn indents_adjacent_strings(&self, node: NodeId) -> bool {
        self.string_siblings(node).unwrap_or(true)
    }

    pub(crate) fn indents_adjacent_strings_3_7(&self, node: NodeId) -> bool {
        if let Some(indents) = self.string_siblings(node) {
            return indents;
        }
        let Some(parent) = self.parent(node) else {
            return true;
        };
        match self.node(parent) {
            Node::AssignmentExpression(parent) => parent.right_hand_side != node,
            Node::MapLiteralEntry(parent) => parent.value != node,
            Node::VariableDeclaration(_)
            | Node::NamedArgument(_)
            | Node::RecordLiteralNamedField(_)
            | Node::ExpressionFunctionBody(_) => false,
            _ => true,
        }
    }
}
