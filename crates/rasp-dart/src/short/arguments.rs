use super::arena::{ChunkId, RuleId, narrow};
use super::cost;
use super::ext;
use super::rule::Rule;
use super::visitor::Visitor;
use crate::ast::{Ast, Node, NodeId};
use crate::token::TokenId;

#[derive(Debug)]
pub(super) struct ArgumentListVisitor<'n> {
    left: TokenId,
    right: TokenId,
    all: &'n [NodeId],
    arguments: ArgumentSublist<'n>,
    functions: Option<(&'n [NodeId], ArgumentSublist<'n>)>,
}

impl<'n> ArgumentListVisitor<'n> {
    pub(super) fn new(ast: &Ast, left: TokenId, right: TokenId, all: &'n [NodeId]) -> Self {
        let (before, functions) = match contiguous_functions(ast, all) {
            None => (all, None),
            Some((start, end)) => (
                &all[..start],
                Some((
                    &all[start..end],
                    ArgumentSublist::new(ast, all, &all[end..]),
                )),
            ),
        };
        Self {
            left,
            right,
            all,
            arguments: ArgumentSublist::new(ast, all, before),
            functions,
        }
    }

    pub(super) fn has_block_arguments(&self) -> bool {
        !self.arguments.blocks.is_empty() || self.functions.is_some()
    }

    pub(super) fn visit(&self, visitor: &mut Visitor<'_>) {
        let is_single = self.all.len() == 1 && !ext::is_named_argument(visitor.ast, self.all[0]);
        if is_single {
            visitor.builder.start_span();
        }
        visitor.builder.start_span();
        visitor.token(self.left);
        self.arguments.visit(visitor);
        visitor.builder.end_span();

        if let Some((functions, after)) = &self.functions {
            if functions.first() == self.all.first() {
                visitor.solo_zero_split();
            } else {
                visitor.solo_split();
            }
            for (i, &argument) in functions.iter().enumerate() {
                if i > 0 {
                    visitor.space();
                }
                visitor.visit(argument);
                visitor.write_comma_after(argument);
            }
            visitor.builder.start_span();
            after.visit(visitor);
            visitor.builder.end_span();
        }
        visitor.token(self.right);
        if is_single {
            visitor.builder.end_span();
        }
    }
}

fn is_all_named(ast: &Ast, arguments: &[NodeId]) -> bool {
    arguments
        .iter()
        .all(|&argument| ext::is_named_argument(ast, argument))
}

fn is_named_arrow(ast: &Ast, argument: NodeId) -> bool {
    let Node::NamedArgument(named) = ast.node(argument) else {
        return false;
    };
    let Node::FunctionExpression(function) = ast.node(named.argument_expression) else {
        return false;
    };
    matches!(ast.node(function.body), Node::ExpressionFunctionBody(_))
}

fn contiguous_functions(ast: &Ast, arguments: &[NodeId]) -> Option<(usize, usize)> {
    let mut range: Option<(usize, usize)> = None;
    for (i, &argument) in arguments.iter().enumerate() {
        if !is_block_function(ast, argument) {
            continue;
        }
        let start = match range {
            None => i,
            Some((start, end)) if end == i => start,
            Some(_) => return None,
        };
        range = Some((start, i + 1));
    }
    let (start, end) = range?;
    if is_all_named(ast, arguments) && (start > 0 || end < arguments.len()) {
        return None;
    }
    if is_all_named(ast, &arguments[start..end])
        && arguments[..start]
            .iter()
            .chain(&arguments[end..])
            .any(|&argument| is_named_arrow(ast, argument))
    {
        return None;
    }
    Some((start, end))
}

fn is_block_function(ast: &Ast, argument: NodeId) -> bool {
    let mut expression = ext::argument_expression(ast, argument);
    match ast.node(expression) {
        Node::MethodInvocation(call) => {
            return is_valid_wrapping_target(ast, call.target)
                && is_only_block_function(ast, call.argument_list);
        }
        Node::InstanceCreationExpression(creation) => {
            return is_only_block_function(ast, creation.argument_list);
        }
        Node::FunctionExpressionInvocation(call) => {
            if !ext::argument_list(ast, call.argument_list).is_empty() {
                return false;
            }
            expression = call.function;
        }
        _ => {}
    }
    while let Node::ParenthesizedExpression(parenthesized) = ast.node(expression) {
        expression = parenthesized.expression;
    }
    let Node::FunctionExpression(function) = ast.node(expression) else {
        return false;
    };
    let Node::BlockFunctionBody(body) = ast.node(function.body) else {
        return false;
    };
    let Node::Block(block) = ast.node(body.block) else {
        return false;
    };
    ext::can_split(ast, ast.list(block.statements), block.right_bracket)
}

fn is_only_block_function(ast: &Ast, argument_list: NodeId) -> bool {
    match ext::argument_list(ast, argument_list) {
        &[only] => is_block_function(ast, only),
        _ => false,
    }
}

fn is_valid_wrapping_target(ast: &Ast, target: Option<NodeId>) -> bool {
    let mut target = target;
    while let Some(expression) = target {
        match ast.node(expression) {
            Node::PropertyAccess(access) if access.target.is_some() => target = access.target,
            Node::PrefixedIdentifier(_) | Node::SimpleIdentifier(_) => return true,
            _ => return false,
        }
    }
    true
}

#[derive(Debug)]
struct ArgumentSublist<'n> {
    all: &'n [NodeId],
    positional: &'n [NodeId],
    named: &'n [NodeId],
    blocks: Vec<(NodeId, TokenId)>,
    leading_blocks: usize,
    trailing_blocks: usize,
}

#[derive(Clone, Copy, Debug)]
struct Group<'n> {
    arguments: &'n [NodeId],
    rule: RuleId,
    block_rule: Option<RuleId>,
    is_positional: bool,
}

impl<'n> ArgumentSublist<'n> {
    fn new(ast: &Ast, all: &'n [NodeId], arguments: &'n [NodeId]) -> Self {
        let (positional, named) = split_argument_list(ast, arguments);
        let mut blocks: Vec<(NodeId, TokenId)> = arguments
            .iter()
            .filter_map(|&argument| Some((argument, block_token(ast, argument)?)))
            .collect();
        let is_block = |argument: &&NodeId| blocks.iter().any(|(block, _)| block == *argument);
        let mut leading_blocks = 0;
        let mut trailing_blocks = 0;
        if !blocks.is_empty() {
            leading_blocks = arguments.iter().take_while(is_block).count();
            if leading_blocks != arguments.len() {
                trailing_blocks = arguments.iter().rev().take_while(is_block).count();
            }
            if leading_blocks != blocks.len() {
                leading_blocks = 0;
            }
            if trailing_blocks != blocks.len() {
                trailing_blocks = 0;
            }
        }
        if leading_blocks == 0 && trailing_blocks == 0 {
            blocks.clear();
        }
        Self {
            all,
            positional,
            named,
            blocks,
            leading_blocks,
            trailing_blocks,
        }
    }

    fn visit(&self, visitor: &mut Visitor<'_>) {
        let block_rule = (!self.blocks.is_empty())
            .then(|| visitor.builder.add_rule(Rule::simple(cost::SPLIT_BLOCKS)));
        let positional_rule = self.visit_positional(visitor, block_rule);
        self.visit_named(visitor, block_rule, positional_rule);
    }

    fn visit_positional(
        &self,
        visitor: &mut Visitor<'_>,
        block_rule: Option<RuleId>,
    ) -> Option<RuleId> {
        if self.positional.is_empty() {
            return None;
        }
        let leading = self.leading_blocks.min(self.positional.len());
        let trailing = self.trailing_blocks.saturating_sub(self.named.len());
        let rule = visitor.builder.add_rule(Rule::positional(
            block_rule,
            narrow(self.positional.len()),
            narrow(leading),
            narrow(trailing),
        ));
        self.visit_arguments(
            visitor,
            Group {
                arguments: self.positional,
                rule,
                block_rule,
                is_positional: true,
            },
        );
        Some(rule)
    }

    fn visit_named(
        &self,
        visitor: &mut Visitor<'_>,
        block_rule: Option<RuleId>,
        positional_rule: Option<RuleId>,
    ) {
        if self.named.is_empty() {
            return;
        }
        let leading = self.leading_blocks.saturating_sub(self.positional.len());
        let trailing = self.trailing_blocks.min(self.named.len());
        let rule =
            visitor
                .builder
                .add_rule(Rule::named(block_rule, narrow(leading), narrow(trailing)));
        if let Some(positional) = positional_rule {
            visitor
                .builder
                .arena
                .add_named_constraints(positional, rule);
        }
        self.visit_arguments(
            visitor,
            Group {
                arguments: self.named,
                rule,
                block_rule,
                is_positional: false,
            },
        );
    }

    fn visit_arguments(&self, visitor: &mut Visitor<'_>, group: Group<'n>) {
        visitor.builder.start_existing_rule(group.rule);
        let space = group.arguments.first() != self.all.first();
        let mut previous_split = visitor.builder.split(true, space);
        visitor
            .builder
            .arena
            .before_argument(group.rule, previous_split);
        if group.is_positional {
            visitor
                .builder
                .start_span_costing(cost::POSITIONAL_ARGUMENTS);
        }
        for (i, &argument) in group.arguments.iter().enumerate() {
            self.visit_argument(visitor, &group, argument, previous_split);
            if i + 1 < group.arguments.len() {
                previous_split = visitor.split();
                visitor
                    .builder
                    .arena
                    .before_argument(group.rule, previous_split);
            }
        }
        if group.is_positional {
            visitor.builder.end_span();
        }
        visitor.builder.end_rule();
    }

    fn visit_argument(
        &self,
        visitor: &mut Visitor<'_>,
        group: &Group<'n>,
        argument: NodeId,
        previous_split: ChunkId,
    ) {
        let block = self.blocks.iter().find(|(block, _)| *block == argument);
        let named = match visitor.ast.node(argument) {
            Node::NamedArgument(named) => Some(*named),
            _ => None,
        };
        let is_nested = self.all.len() > 1
            || self
                .all
                .first()
                .is_some_and(|&first| matches!(visitor.ast.node(first), Node::RecordLiteral(_)));
        let nests_blocks = block.is_none() && is_nested;
        let hides_inner_rules = block.is_some() || (!is_nested && named.is_none());
        if let (Some(&(_, bracket)), Some(block_rule)) = (block, group.block_rule) {
            visitor.before_block(bracket, block_rule, Some(previous_split));
        }
        if nests_blocks {
            visitor.builder.start_block_argument_nesting();
        }
        if hides_inner_rules {
            visitor
                .builder
                .arena
                .rule_mut(group.rule)
                .splits_on_inner_rules = false;
        }
        match named {
            Some(named) => visitor.visit_named_node(
                named.name,
                named.colon,
                named.argument_expression,
                Some(group.rule),
            ),
            None => visitor.visit(argument),
        }
        if hides_inner_rules {
            visitor
                .builder
                .arena
                .rule_mut(group.rule)
                .splits_on_inner_rules = true;
        }
        if nests_blocks {
            visitor.builder.end_block_argument_nesting();
        }
        visitor.write_comma_after(argument);
    }
}

fn split_argument_list<'n>(ast: &Ast, arguments: &'n [NodeId]) -> (&'n [NodeId], &'n [NodeId]) {
    let start = arguments
        .iter()
        .position(|&argument| ext::is_named_argument(ast, argument))
        .unwrap_or(arguments.len());
    let (positional, named) = arguments.split_at(start);
    if is_all_named(ast, named) {
        (positional, named)
    } else {
        (&[], arguments)
    }
}

fn block_token(ast: &Ast, argument: NodeId) -> Option<TokenId> {
    let expression = ext::argument_expression(ast, argument);
    match ast.node(expression) {
        Node::ListLiteral(list) => Some(list.left_bracket),
        Node::RecordLiteral(record) => Some(record.left_parenthesis),
        Node::SetOrMapLiteral(set) => Some(set.left_bracket),
        _ if ext::is_multiline_string(ast, expression) => Some(ast.begin(expression)),
        _ => None,
    }
}
