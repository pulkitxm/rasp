use super::Linter;
use super::names::is_just_underscores;
use crate::ast::{Node, NodeId};
use crate::options::Version;
use crate::token::{TokenId, TokenKind};

const PATTERNS: Version = Version::new(3, 0);

impl Linter<'_> {
    fn braces(&mut self, place: &str, statement: NodeId) {
        if !matches!(self.ast.node(statement), Node::Block(_)) {
            self.report_node(
                "curly_braces_in_flow_control_structures",
                statement,
                format!("Statements in {place} should be enclosed in a block."),
            );
        }
    }

    fn is_whole_case(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let case = ast.parent(node).map(|parent| ast.node(parent));
        let Some(Node::SwitchPatternCase(case)) = case else {
            return false;
        };
        let statements = ast.list(case.statements);
        statements.last() == Some(&node)
            && statements
                .iter()
                .all(|&statement| matches!(ast.node(statement), Node::EmptyStatement(_)))
    }

    pub(super) fn statements(&mut self, node: NodeId) {
        let ast = self.ast;
        match ast.node(node) {
            Node::DoStatement(statement) => self.braces("a do", statement.body),
            Node::ForStatement(statement) => self.braces("a for", statement.body),
            Node::WhileStatement(statement) => self.braces("a while", statement.body),
            Node::IfStatement(_) => self.if_statement(node),
            Node::EmptyStatement(_) if !self.is_whole_case(node) => {
                self.report_node("empty_statements", node, "Unnecessary empty statement.")
            }
            Node::CatchClause(clause) => {
                let is_ignored = clause
                    .exception_parameter
                    .is_some_and(|parameter| is_just_underscores(ast.text(parameter)));
                if !is_ignored
                    && let Node::Block(block) = ast.node(clause.body)
                    && block.statements.is_empty()
                    && !ast.has_comments_before(block.right_bracket)
                {
                    self.report_node("empty_catches", clause.body, "Empty catch block.");
                }
            }
            Node::BreakStatement(statement) => {
                let target = self.jump_target(node, statement.label, true);
                self.jump(node, "break", target);
                if statement.label.is_none() {
                    self.last_break(node);
                }
            }
            Node::ContinueStatement(statement) => {
                let target = self.jump_target(node, statement.label, false);
                self.jump(node, "continue", target);
            }
            Node::ReturnStatement(_) => self.jump(node, "return", None),
            _ => {}
        }
    }

    fn if_statement(&mut self, node: NodeId) {
        let ast = self.ast;
        let Node::IfStatement(statement) = ast.node(node) else {
            return;
        };
        let Some(alternative) = statement.else_statement else {
            let is_alternative = ast.parent(node).is_some_and(|parent| {
                matches!(ast.node(parent), Node::IfStatement(outer) if outer.else_statement == Some(node))
            });
            if is_alternative
                || ast.line(ast.offset(node)) != ast.line(ast.end_offset(statement.then_statement))
            {
                self.braces("an if", statement.then_statement);
            }
            self.null_check_assignment(node, statement.expression, statement.then_statement);
            return;
        };
        self.braces("an if", statement.then_statement);
        if !matches!(ast.node(alternative), Node::IfStatement(_)) {
            self.braces("an if", alternative);
        }
        if matches!(ast.node(alternative), Node::EmptyStatement(_)) {
            self.report_node(
                "avoid_empty_else",
                alternative,
                "Empty statements are not allowed in an 'else' clause.",
            );
        }
    }

    fn assignment_target(&self, statement: NodeId) -> Option<NodeId> {
        match self.ast.node(statement) {
            Node::ExpressionStatement(statement) => match self.ast.node(statement.expression) {
                Node::AssignmentExpression(assignment) => Some(assignment.left_hand_side),
                _ => None,
            },
            Node::Block(block) => match self.ast.list(block.statements) {
                &[only] => self.assignment_target(only),
                _ => None,
            },
            _ => None,
        }
    }

    fn path(&self, node: NodeId) -> Option<String> {
        let ast = self.ast;
        match ast.node(node) {
            Node::SimpleIdentifier(_) => Some(ast.text(node).to_owned()),
            Node::ParenthesizedExpression(node) => self.path(node.expression),
            Node::PrefixedIdentifier(node) => Some(format!(
                "{}.{}",
                self.path(node.prefix)?,
                self.path(node.identifier)?
            )),
            Node::PropertyAccess(node) => Some(format!(
                "{}.{}",
                self.path(node.target?)?,
                self.path(node.property_name)?
            )),
            _ => None,
        }
    }

    fn null_check_assignment(&mut self, node: NodeId, condition: NodeId, then: NodeId) {
        let ast = self.ast;
        let Node::BinaryExpression(check) = ast.node(self.unparenthesized(condition)) else {
            return;
        };
        if ast.kind(check.operator) != TokenKind::EqEq {
            return;
        }
        let checked = if self.is_null(check.right_operand) {
            check.left_operand
        } else if self.is_null(check.left_operand) {
            check.right_operand
        } else {
            return;
        };
        let target = self
            .assignment_target(then)
            .and_then(|target| self.path(target));
        if target.is_some() && target == self.path(checked) {
            self.report_node(
                "prefer_conditional_assignment",
                node,
                "The 'if' statement could be replaced by a null-aware assignment.",
            );
        }
    }

    fn jump_target(&self, node: NodeId, label: Option<NodeId>, is_break: bool) -> Option<NodeId> {
        let ast = self.ast;
        let label = label.map(|label| ast.text(label));
        let mut next = ast.parent(node);
        while let Some(ancestor) = next {
            let is_target = match ast.node(ancestor) {
                Node::BlockFunctionBody(_) | Node::ExpressionFunctionBody(_) => return None,
                Node::LabeledStatement(statement) => {
                    let has_label = label.is_some_and(|label| {
                        ast.list(statement.labels)
                            .iter()
                            .any(|&found| ast.text(found).trim_end_matches([':', ' ']) == label)
                    });
                    if has_label {
                        return Some(statement.statement);
                    }
                    false
                }
                Node::DoStatement(_) | Node::ForStatement(_) | Node::WhileStatement(_) => true,
                Node::SwitchStatement(statement) => {
                    if let Some(label) = label {
                        let member = ast.list(statement.members).iter().find(|&&member| {
                            let labels = match ast.node(member) {
                                Node::SwitchCase(member) => member.labels,
                                Node::SwitchPatternCase(member) => member.labels,
                                Node::SwitchDefault(member) => member.labels,
                                _ => return false,
                            };
                            ast.list(labels)
                                .iter()
                                .any(|&found| ast.text(found).trim_end_matches([':', ' ']) == label)
                        });
                        if let Some(&member) = member {
                            return Some(member);
                        }
                    }
                    is_break
                }
                _ => false,
            };
            if is_target && label.is_none() {
                return Some(ancestor);
            }
            next = ast.parent(ancestor);
        }
        None
    }

    fn jump(&mut self, node: NodeId, kind: &str, target: Option<NodeId>) {
        let ast = self.ast;
        let mut in_function = false;
        let mut passed_target = false;
        let mut child = node;
        let mut next = ast.parent(node);
        while let Some(ancestor) = next {
            if let Node::TryStatement(statement) = ast.node(ancestor) {
                if statement.finally_block == Some(child) && !in_function && !passed_target {
                    self.report_node(
                        "control_flow_in_finally",
                        node,
                        format!("Use of '{kind}' in a 'finally' clause."),
                    );
                }
                return;
            }
            in_function |= matches!(
                ast.node(ancestor),
                Node::BlockFunctionBody(_) | Node::ExpressionFunctionBody(_)
            );
            passed_target |= target == Some(ancestor);
            child = ancestor;
            next = ast.parent(ancestor);
        }
    }

    pub(super) fn expressions(&mut self, node: NodeId) {
        let ast = self.ast;
        self.string_escapes(node);
        match ast.node(node) {
            Node::InstanceCreationExpression(creation) => {
                match creation.keyword.map(|keyword| ast.kind(keyword)) {
                    Some(TokenKind::KwNew) => {
                        self.report_node("unnecessary_new", node, "Unnecessary 'new' keyword.");
                    }
                    Some(TokenKind::KwConst) => self.nested_const(node),
                    _ => {}
                }
                self.new_name(creation.constructor_name);
            }
            Node::MethodInvocation(call) if ast.text(call.method_name) == "new" => self
                .report_node(
                    "unnecessary_constructor_name",
                    call.method_name,
                    "Unnecessary '.new' constructor name.",
                ),
            Node::DotShorthandConstructorInvocation(creation)
                if creation.const_keyword.is_some() =>
            {
                self.nested_const(node);
            }
            Node::ListLiteral(literal) if literal.const_keyword.is_some() => {
                self.nested_const(node);
            }
            Node::SetOrMapLiteral(literal) if literal.const_keyword.is_some() => {
                self.nested_const(node);
            }
            Node::RecordLiteral(literal) if literal.const_keyword.is_some() => {
                self.nested_const(node);
            }
            Node::StringInterpolation(string) => {
                for &element in ast.list(string.elements) {
                    self.interpolation(element);
                }
            }
            Node::CascadeExpression(cascade)
                if cascade.cascade_sections.len() == 1
                    && ast.parent(node).is_some_and(|parent| {
                        matches!(ast.node(parent), Node::ExpressionStatement(_))
                    }) =>
            {
                self.report_node(
                    "avoid_single_cascade_in_expression_statements",
                    node,
                    "Unnecessary cascade expression.",
                );
            }
            Node::BinaryExpression(binary) => {
                self.binary(binary.left_operand, binary.operator, binary.right_operand);
            }
            Node::ConditionalExpression(_) => self.conditional(node),
            Node::IsExpression(is) if is.not_operator.is_none() => self.negated_is(node),
            Node::ThrowExpression(throw) => {
                self.rethrow(node, throw.expression);
                self.throw_in_finally(node);
            }
            _ => {}
        }
    }

    fn new_name(&mut self, constructor: NodeId) {
        let ast = self.ast;
        let Node::ConstructorName(constructor) = ast.node(constructor) else {
            return;
        };
        let name = match (constructor.name, ast.node(constructor.ty)) {
            (Some(name), _) => ast.end(name),
            (None, Node::NamedType(ty)) => ty.name,
            _ => return,
        };
        if ast.lexeme(name) == "new" {
            self.report_token(
                "unnecessary_constructor_name",
                name,
                "Unnecessary '.new' constructor name.",
            );
        }
    }

    pub(super) fn is_const_context(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let is_const = |keyword: Option<TokenId>| {
            keyword.is_some_and(|keyword| ast.kind(keyword) == TokenKind::KwConst)
        };
        let mut next = ast.parent(node);
        while let Some(ancestor) = next {
            let found = match ast.node(ancestor) {
                Node::Annotation(_) | Node::EnumConstantArguments(_) | Node::SwitchCase(_) => {
                    return true;
                }
                Node::ConstantPattern(pattern) => return pattern.const_keyword.is_some(),
                Node::VariableDeclarationList(list) => return is_const(list.keyword),
                Node::DotShorthandConstructorInvocation(creation) => {
                    is_const(creation.const_keyword)
                }
                Node::InstanceCreationExpression(creation) => is_const(creation.keyword),
                Node::RecordLiteral(literal) => is_const(literal.const_keyword),
                Node::ListLiteral(literal) => is_const(literal.const_keyword),
                Node::SetOrMapLiteral(literal) => is_const(literal.const_keyword),
                Node::SwitchExpressionCase(_) => return false,
                Node::ArgumentList(_)
                | Node::ForElement(_)
                | Node::IfElement(_)
                | Node::InterpolationExpression(_)
                | Node::MapLiteralEntry(_)
                | Node::NamedArgument(_)
                | Node::RecordLiteralNamedField(_)
                | Node::NullAwareElement(_)
                | Node::SpreadElement(_)
                | Node::VariableDeclaration(_) => false,
                other if other.is_expression() => false,
                _ => return false,
            };
            if found {
                return true;
            }
            next = ast.parent(ancestor);
        }
        false
    }

    fn nested_const(&mut self, node: NodeId) {
        if self.is_const_context(node) {
            self.report_node("unnecessary_const", node, "Unnecessary 'const' keyword.");
        }
    }

    fn interpolation(&mut self, element: NodeId) {
        let ast = self.ast;
        let Node::InterpolationExpression(interpolation) = ast.node(element) else {
            return;
        };
        let Some(bracket) = interpolation.right_bracket else {
            return;
        };
        let is_simple = match ast.node(interpolation.expression) {
            Node::SimpleIdentifier(_) => !ast.text(interpolation.expression).contains('$'),
            Node::ThisExpression(_) => true,
            _ => false,
        };
        let continues = ast
            .lexeme(ast.next(bracket))
            .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        if is_simple && !continues {
            self.report_node(
                "unnecessary_brace_in_string_interps",
                element,
                "Unnecessary braces in a string interpolation.",
            );
        }
    }

    fn binary(&mut self, left: NodeId, operator: TokenId, right: NodeId) {
        let ast = self.ast;
        match ast.kind(operator) {
            TokenKind::Plus if ast.is_string_literal(left) && ast.is_string_literal(right) => {
                self.report_token(
                    "prefer_adjacent_string_concatenation",
                    operator,
                    "String literals shouldn't be concatenated by the '+' operator.",
                );
            }
            TokenKind::QuestionQuestion => {
                if let Some(operand) = [right, left].into_iter().find(|&node| self.is_null(node)) {
                    self.report_node(
                        "unnecessary_null_in_if_null_operators",
                        operand,
                        "Unnecessary use of '??' with 'null'.",
                    );
                }
            }
            _ => {}
        }
    }

    pub(super) fn same_code(&self, left: NodeId, right: NodeId) -> bool {
        let ast = self.ast;
        let (mut a, mut b) = (ast.begin(left), ast.begin(right));
        let (last_a, last_b) = (ast.end(left), ast.end(right));
        loop {
            if ast.lexeme(a) != ast.lexeme(b) || (a == last_a) != (b == last_b) {
                return false;
            }
            if a == last_a {
                return true;
            }
            a = ast.next(a);
            b = ast.next(b);
        }
    }

    fn conditional(&mut self, node: NodeId) {
        let ast = self.ast;
        let Node::ConditionalExpression(conditional) = ast.node(node) else {
            return;
        };
        let Node::BinaryExpression(check) = ast.node(conditional.condition) else {
            return;
        };
        let value = match ast.kind(check.operator) {
            TokenKind::EqEq => conditional.else_expression,
            TokenKind::BangEq => conditional.then_expression,
            _ => return,
        };
        let checked = if matches!(ast.node(check.left_operand), Node::NullLiteral(_)) {
            check.right_operand
        } else if matches!(ast.node(check.right_operand), Node::NullLiteral(_)) {
            check.left_operand
        } else {
            return;
        };
        if self.same_code(checked, value) {
            self.report_node(
                "prefer_if_null_operators",
                node,
                "Use the '??' operator rather than '?:' when testing for 'null'.",
            );
        }
    }

    fn negated_is(&mut self, node: NodeId) {
        let ast = self.ast;
        let Some(parent) = ast.parent(node) else {
            return;
        };
        if let Node::ParenthesizedExpression(_) = ast.node(parent)
            && let Some(outer) = ast.parent(parent)
            && let Node::PrefixExpression(prefix) = ast.node(outer)
            && ast.kind(prefix.operator) == TokenKind::Bang
        {
            self.report_node(
                "prefer_is_not_operator",
                outer,
                "Use the 'is!' operator rather than negating the value of the 'is' operator.",
            );
        }
    }

    fn rethrow(&mut self, node: NodeId, thrown: NodeId) {
        let ast = self.ast;
        let Node::SimpleIdentifier(_) = ast.node(self.unparenthesized(thrown)) else {
            return;
        };
        let is_nested = ast.parent(node).is_some_and(|parent| {
            let parent = ast.node(parent);
            parent.is_expression()
                || matches!(
                    parent,
                    Node::ArgumentList(_)
                        | Node::ExpressionFunctionBody(_)
                        | Node::NamedArgument(_)
                )
        });
        if is_nested {
            return;
        }
        let name = ast.text(self.unparenthesized(thrown));
        let mut next = ast.parent(node);
        while let Some(ancestor) = next {
            if let Node::CatchClause(clause) = ast.node(ancestor) {
                if clause
                    .exception_parameter
                    .is_some_and(|parameter| ast.text(parameter) == name)
                {
                    self.report_node(
                        "use_rethrow_when_possible",
                        node,
                        "Use 'rethrow' to rethrow a caught exception.",
                    );
                }
                return;
            }
            next = ast.parent(ancestor);
        }
    }

    fn throw_in_finally(&mut self, node: NodeId) {
        const RULE: &str = "throw_in_finally";
        let ast = self.ast;
        if !self.is_enabled(RULE) {
            return;
        }
        let mut child = node;
        while let Some(parent) = ast.parent(child) {
            match ast.node(parent) {
                Node::BlockFunctionBody(_) | Node::ExpressionFunctionBody(_) => return,
                Node::TryStatement(statement) => {
                    if statement.finally_block == Some(child) {
                        self.report_node(RULE, node, "Use of 'throw' in 'finally' block.");
                    }
                    return;
                }
                _ => child = parent,
            }
        }
    }

    fn last_break(&mut self, node: NodeId) {
        let ast = self.ast;
        let statements = match ast.parent(node).map(|parent| ast.node(parent)) {
            Some(Node::SwitchCase(member)) => member.statements,
            Some(Node::SwitchPatternCase(member)) => member.statements,
            Some(Node::SwitchDefault(member)) => member.statements,
            _ => return,
        };
        let statements = ast.list(statements);
        if self.language_version >= PATTERNS
            && statements.len() > 1
            && statements.last() == Some(&node)
        {
            self.report_node("unnecessary_breaks", node, "Unnecessary 'break' statement.");
        }
    }
}
