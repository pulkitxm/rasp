use super::ext;
use super::visitor::Visitor;
use crate::ast::{
    Block, CatchClause, DoStatement, ForEachPartsWithPattern, ForPartsWithDeclarations,
    ForPartsWithPattern, ForStatement, IfStatement, Node, NodeId, NodeList, SwitchStatement,
    TryStatement,
};
use crate::token::TokenId;

#[derive(Clone, Copy, Debug)]
struct ForTail {
    left_separator: TokenId,
    condition: Option<NodeId>,
    right_separator: TokenId,
    updaters: NodeList,
}

impl<'a> Visitor<'a> {
    pub(super) fn visit_statement(&mut self, id: NodeId, node: &'a Node) -> bool {
        match node {
            Node::Block(node) => self.visit_block(id, node),
            Node::ExpressionStatement(node) => {
                self.builder.nest_expression();
                self.visit(node.expression);
                self.token_opt(node.semicolon);
                self.builder.unnest();
            }
            Node::AssertStatement(node) => self.simple_statement(node.semicolon, |visitor| {
                visitor.token(node.assert_keyword);
                visitor.visit_assertion(
                    node.left_parenthesis,
                    (node.condition, node.message),
                    node.right_parenthesis,
                    false,
                );
            }),
            Node::BreakStatement(node) => self.simple_statement(node.semicolon, |visitor| {
                visitor.token(node.break_keyword);
                visitor.visit_after(Self::space, node.label);
            }),
            Node::ContinueStatement(node) => self.simple_statement(node.semicolon, |visitor| {
                visitor.token(node.continue_keyword);
                visitor.visit_after(Self::space, node.label);
            }),
            Node::ReturnStatement(node) => self.simple_statement(node.semicolon, |visitor| {
                visitor.token(node.return_keyword);
                visitor.visit_after(Self::space, node.expression);
            }),
            Node::YieldStatement(node) => self.simple_statement(node.semicolon, |visitor| {
                visitor.token(node.yield_keyword);
                visitor.token_opt(node.star);
                visitor.space();
                visitor.visit(node.expression);
            }),
            Node::VariableDeclarationStatement(node) => {
                self.simple_statement(node.semicolon, |visitor| visitor.visit(node.variables));
            }
            Node::PatternVariableDeclarationStatement(node) => {
                self.visit(node.declaration);
                self.token(node.semicolon);
            }
            Node::PatternVariableDeclaration(node) => {
                self.visit_metadata(node.metadata);
                self.builder.nest_expression();
                self.token(node.keyword);
                self.space();
                self.visit(node.pattern);
                self.visit_assignment(node.equals, node.expression, false);
                self.builder.unnest();
            }
            Node::DoStatement(node) => self.visit_do_statement(node),
            Node::EmptyStatement(node) => self.token(node.semicolon),
            Node::FunctionDeclarationStatement(node) => self.visit(node.function_declaration),
            Node::IfStatement(node) => self.visit_if_statement(node),
            Node::LabeledStatement(node) => {
                self.visit_metadata(node.labels);
                self.visit(node.statement);
            }
            Node::Label(node) => {
                self.token(node.name);
                self.token(node.colon);
            }
            Node::LabelReference(node) => self.token(node.name),
            Node::SwitchStatement(node) => self.visit_switch_statement(node),
            Node::TryStatement(node) => self.visit_try_statement(node),
            Node::CatchClause(node) => self.visit_catch_clause(node),
            Node::CatchClauseParameter(node) => self.token(node.name),
            Node::WhileStatement(node) => {
                self.builder.nest_expression();
                self.token(node.while_keyword);
                self.space();
                self.token(node.left_parenthesis);
                self.solo_zero_split();
                self.visit(node.condition);
                self.token(node.right_parenthesis);
                self.builder.unnest();
                self.visit_loop_body(node.body);
            }
            Node::ForStatement(node) => self.visit_for_statement(node),
            _ => return self.visit_for_parts(node),
        }
        true
    }

    fn visit_block(&mut self, id: NodeId, node: &Block) {
        if ext::can_split(self.ast, self.list(node.statements), node.right_bracket) {
            self.visit_body(node.left_bracket, node.statements, node.right_bracket);
            return;
        }
        self.token(node.left_bracket);
        if self.splits_empty_block(id) {
            self.newline();
        }
        self.token(node.right_bracket);
    }

    fn splits_empty_block(&self, id: NodeId) -> bool {
        let Some(parent) = self.ast.parent(id) else {
            return false;
        };
        match self.node(parent) {
            Node::IfStatement(statement) => {
                statement.else_statement.is_some() && statement.then_statement == id
            }
            Node::CatchClause(_) => match self.ast.parent(parent).map(|outer| self.node(outer)) {
                Some(Node::TryStatement(statement)) => {
                    statement.finally_block.is_some()
                        || self.list(statement.catch_clauses).last() != Some(&parent)
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn visit_do_statement(&mut self, node: &DoStatement) {
        self.builder.nest_expression();
        self.token(node.do_keyword);
        self.space();
        self.builder.unnest_later();
        self.visit(node.body);
        self.builder.nest_expression();
        self.space();
        self.token(node.while_keyword);
        self.space();
        self.token(node.left_parenthesis);
        self.solo_zero_split();
        self.visit(node.condition);
        self.token(node.right_parenthesis);
        self.token(node.semicolon);
        self.builder.unnest();
    }

    fn visit_if_statement(&mut self, node: &IfStatement) {
        self.visit_if_condition(
            (node.if_keyword, node.left_parenthesis),
            node.expression,
            node.case_clause,
            node.right_parenthesis,
        );
        let has_else = node.else_statement.is_some();
        self.visit_if_branch(node.then_statement, has_else);
        if let Some(else_statement) = node.else_statement {
            if matches!(self.node(node.then_statement), Node::Block(_)) {
                self.space();
            } else {
                self.newline();
            }
            self.token_opt(node.else_keyword);
            self.visit_if_branch(else_statement, has_else);
        }
    }

    fn visit_if_branch(&mut self, branch: NodeId, has_else: bool) {
        if matches!(self.node(branch), Node::Block(_) | Node::IfStatement(_)) {
            self.space();
            self.visit(branch);
            return;
        }
        self.visit_indented(branch, has_else);
    }

    fn visit_indented(&mut self, branch: NodeId, always_split: bool) {
        self.builder.indent(super::indent::BLOCK);
        self.builder.start_rule();
        if always_split {
            self.newline();
        } else {
            _ = self.builder.split(false, true);
        }
        self.visit(branch);
        self.builder.end_rule();
        self.builder.unindent();
    }

    fn visit_loop_body(&mut self, body: NodeId) {
        match self.node(body) {
            Node::EmptyStatement(_) => self.visit(body),
            Node::Block(_) => {
                self.space();
                self.visit(body);
            }
            _ => self.visit_indented(body, false),
        }
    }

    pub(super) fn visit_switch_value(
        &mut self,
        keyword: TokenId,
        left: TokenId,
        value: NodeId,
        right: TokenId,
    ) {
        self.builder.nest_expression();
        self.token(keyword);
        self.space();
        self.token(left);
        self.solo_zero_split();
        self.visit(value);
        self.token(right);
        self.space();
        self.builder.unnest();
    }

    fn visit_switch_statement(&mut self, node: &SwitchStatement) {
        self.visit_switch_value(
            node.switch_keyword,
            node.left_parenthesis,
            node.expression,
            node.right_parenthesis,
        );
        self.begin_body(node.left_bracket, false);
        let members = self.list(node.members);
        for &member in members {
            self.visit_switch_member(member);
        }
        if !members.is_empty() {
            self.newline();
        }
        self.end_body(node.right_bracket, !members.is_empty());
    }

    fn visit_switch_member(&mut self, member: NodeId) {
        let (labels, keyword, colon, statements) = match self.node(member) {
            Node::SwitchCase(node) => (node.labels, node.keyword, node.colon, node.statements),
            Node::SwitchPatternCase(node) => {
                (node.labels, node.keyword, node.colon, node.statements)
            }
            Node::SwitchDefault(node) => (node.labels, node.keyword, node.colon, node.statements),
            _ => return,
        };
        self.visit_metadata(labels);
        self.token(keyword);
        match self.node(member) {
            Node::SwitchCase(node) => {
                self.space();
                self.visit(node.expression);
            }
            Node::SwitchPatternCase(node) => {
                self.space();
                self.visit_case_pattern(node.guarded_pattern);
            }
            _ => {}
        }
        self.token(colon);
        if statements.is_empty() {
            self.newline();
            return;
        }
        self.builder.indent(super::indent::BLOCK);
        self.newline();
        self.visit_between(self.list(statements), Self::one_or_two_newlines);
        self.builder.unindent();
        self.one_or_two_newlines();
    }

    fn visit_case_pattern(&mut self, guarded_pattern: NodeId) {
        let Node::GuardedPattern(guarded) = self.node(guarded_pattern) else {
            return;
        };
        let Some(when_clause) = guarded.when_clause else {
            self.builder.indent(super::indent::BLOCK);
            self.visit(guarded.pattern);
            self.builder.unindent();
            return;
        };
        self.builder.start_rule();
        self.builder.nest_expression();
        self.builder.start_block_argument_nesting();
        self.visit(guarded.pattern);
        _ = self.split();
        self.visit_when_clause(when_clause);
        self.builder.end_block_argument_nesting();
        self.builder.unnest();
        self.builder.end_rule();
    }

    fn visit_try_statement(&mut self, node: &TryStatement) {
        self.token(node.try_keyword);
        self.space();
        self.visit(node.body);
        for &clause in self.list(node.catch_clauses) {
            self.space();
            self.visit(clause);
        }
        if node.finally_keyword.is_some() {
            self.token_after(Self::space, node.finally_keyword);
            self.space();
        }
        self.visit_opt(node.finally_block);
    }

    fn visit_catch_clause(&mut self, node: &CatchClause) {
        self.token_before(node.on_keyword, Self::space);
        self.visit_opt(node.exception_type);
        if node.catch_keyword.is_some() {
            if node.exception_type.is_some() {
                self.space();
            }
            self.token_opt(node.catch_keyword);
            self.space();
            self.token_opt(node.left_parenthesis);
            self.visit_opt(node.exception_parameter);
            self.token_before(node.comma, Self::space);
            self.visit_opt(node.stack_trace_parameter);
            self.token_opt(node.right_parenthesis);
        }
        self.space();
        self.visit(node.body);
    }

    fn visit_for_statement(&mut self, node: &ForStatement) {
        self.builder.nest_expression();
        self.token_before(node.await_keyword, Self::space);
        self.token(node.for_keyword);
        self.space();
        self.token(node.left_parenthesis);
        self.builder.start_rule();
        self.visit(node.for_loop_parts);
        self.token(node.right_parenthesis);
        self.builder.end_rule();
        self.builder.unnest();
        self.visit_loop_body(node.body);
    }

    fn visit_for_parts(&mut self, node: &'a Node) -> bool {
        match node {
            Node::ForPartsWithDeclarations(node) => self.visit_for_declarations(node),
            Node::ForPartsWithExpression(node) => {
                self.visit_opt(node.initialization);
                self.visit_for_tail(ForTail {
                    left_separator: node.left_separator,
                    condition: node.condition,
                    right_separator: node.right_separator,
                    updaters: node.updaters,
                });
            }
            Node::ForPartsWithPattern(node) => self.visit_for_pattern(node),
            Node::ForEachPartsWithDeclaration(node) => {
                self.visit_each_before(self.ast.metadata(node.loop_variable), Self::soft_split);
                self.visit(node.loop_variable);
                self.visit_in(node.in_keyword, node.iterable);
            }
            Node::ForEachPartsWithIdentifier(node) => {
                self.visit(node.identifier);
                self.visit_in(node.in_keyword, node.iterable);
            }
            Node::ForEachPartsWithPattern(node) => self.visit_for_each_pattern(node),
            Node::DeclaredIdentifier(node) => {
                self.modifier(node.keyword);
                self.visit_before(node.ty, Self::space);
                self.token(node.name);
            }
            _ => return false,
        }
        true
    }

    fn visit_in(&mut self, in_keyword: TokenId, iterable: NodeId) {
        self.solo_split();
        self.token(in_keyword);
        self.space();
        self.visit(iterable);
    }

    fn visit_for_each_pattern(&mut self, node: &ForEachPartsWithPattern) {
        self.builder.start_block_argument_nesting();
        self.visit_each_before(node.metadata, Self::soft_split);
        self.token(node.keyword);
        self.space();
        self.visit(node.pattern);
        self.builder.end_block_argument_nesting();
        self.visit_in(node.in_keyword, node.iterable);
    }

    fn visit_for_declarations(&mut self, node: &ForPartsWithDeclarations) {
        self.builder.nest_expression();
        self.builder.start_rule();
        if let Node::VariableDeclarationList(declaration) = self.node(node.variables) {
            self.visit_each_before(declaration.metadata, Self::soft_split);
            self.modifier(declaration.keyword);
            self.visit_before(declaration.ty, Self::space);
            self.visit_comma_separated(declaration.variables, Self::soft_split);
        }
        self.builder.end_rule();
        self.builder.unnest();
        self.visit_for_tail(ForTail {
            left_separator: node.left_separator,
            condition: node.condition,
            right_separator: node.right_separator,
            updaters: node.updaters,
        });
    }

    fn visit_for_pattern(&mut self, node: &ForPartsWithPattern) {
        self.builder.start_block_argument_nesting();
        self.builder.nest_expression();
        if let Node::PatternVariableDeclaration(declaration) = self.node(node.variables) {
            self.visit_each_before(declaration.metadata, Self::soft_split);
            self.token(declaration.keyword);
            self.space();
            self.visit(declaration.pattern);
            self.visit_assignment(declaration.equals, declaration.expression, false);
        }
        self.builder.unnest();
        self.builder.end_block_argument_nesting();
        self.visit_for_tail(ForTail {
            left_separator: node.left_separator,
            condition: node.condition,
            right_separator: node.right_separator,
            updaters: node.updaters,
        });
    }

    fn visit_for_tail(&mut self, tail: ForTail) {
        self.token(tail.left_separator);
        if tail.condition.is_some() {
            _ = self.split();
        }
        self.visit_opt(tail.condition);
        self.token(tail.right_separator);
        if !tail.updaters.is_empty() {
            _ = self.split();
            self.builder.start_rule();
            self.visit_comma_separated(tail.updaters, Self::soft_split);
            self.builder.end_rule();
        }
    }
}
