use std::collections::HashSet;

use super::Linter;
use super::inheritance::Supertype;
use super::libraries::Answer;
use super::values::Value;
use crate::Result;
use crate::ast::{Node, NodeId};
use crate::token::{TokenId, TokenKind};

const BOOL_COMPARISONS: &str = "no_literal_bool_comparisons";
const BOOL_LITERALS: &str = "avoid_bool_literals_in_conditional_expressions";
const CATCH_ALL: &str = "avoid_catches_without_on_clauses";
const CATCH_ERRORS: &str = "avoid_catching_errors";
const CONST_DECLARATIONS: &str = "prefer_const_declarations";
const EVEN: &str = "use_is_even_rather_than_modulo";
const IF_ELEMENTS: &str = "prefer_if_elements_to_conditional_expressions";
const LITERAL_CONDITIONS: &str = "literal_only_boolean_expressions";
const NULL_AWARE_CALLS: &str = "prefer_null_aware_method_calls";
const SELF_ASSIGNMENTS: &str = "no_self_assignments";
const STRING_BUFFERS: &str = "use_string_buffers";

impl Linter<'_> {
    pub(super) fn style(&mut self, node: NodeId) -> Result<()> {
        let ast = self.ast;
        match ast.node(node) {
            Node::AssertStatement(statement) if statement.message.is_none() => {
                self.message_of_assert(node);
            }
            Node::AssertInitializer(initializer) if initializer.message.is_none() => {
                self.message_of_assert(node);
            }
            Node::AssignmentExpression(assignment)
                if self.is_enabled(SELF_ASSIGNMENTS)
                    && ast.kind(assignment.operator) == TokenKind::Eq =>
            {
                let (left, right) = (assignment.left_hand_side, assignment.right_hand_side);
                if self.is_same_identifier(left, right) {
                    self.report_node(
                        SELF_ASSIGNMENTS,
                        node,
                        "The variable or property is being assigned to itself.",
                    );
                }
            }
            Node::ConditionalExpression(conditional) => {
                if self.is_enabled(IF_ELEMENTS) {
                    self.conditional_element(node);
                }
                if self.is_enabled(BOOL_LITERALS) {
                    let sides = [conditional.then_expression, conditional.else_expression];
                    self.bool_literal(node, sides);
                }
                if self.is_enabled(NULL_AWARE_CALLS)
                    && self.is_null_literal(conditional.else_expression)
                {
                    self.checked_call(conditional.condition, conditional.then_expression);
                }
            }
            Node::IfStatement(statement) => {
                if self.is_enabled(NULL_AWARE_CALLS) && statement.else_keyword.is_none() {
                    self.checked_statement(statement.expression, statement.then_statement);
                }
                if statement.case_clause.is_none() {
                    self.literal_condition(node, Some(statement.expression));
                }
            }
            Node::DoStatement(statement) => {
                self.literal_condition(node, Some(statement.condition));
                self.composed_strings(statement.body);
            }
            Node::WhileStatement(statement) => {
                let is_endless = matches!(ast.node(statement.condition), Node::BooleanLiteral(_))
                    && ast.text(statement.condition) == "true";
                if !is_endless {
                    self.literal_condition(node, Some(statement.condition));
                }
                self.composed_strings(statement.body);
            }
            Node::ForStatement(statement) => {
                let condition = match ast.node(statement.for_loop_parts) {
                    Node::ForPartsWithDeclarations(parts) => parts.condition,
                    Node::ForPartsWithExpression(parts) => parts.condition,
                    Node::ForPartsWithPattern(parts) => parts.condition,
                    _ => None,
                };
                self.literal_condition(node, condition);
                self.composed_strings(statement.body);
            }
            Node::WhenClause(clause) => self.literal_condition(node, Some(clause.expression)),
            Node::BinaryExpression(_) => {
                self.bool_comparison(node);
                self.modulo(node);
            }
            Node::CatchClause(clause) => {
                if let Some(ty) = clause.exception_type {
                    self.caught_error(node, ty)?;
                }
                if self.is_enabled(CATCH_ALL) && clause.on_keyword.is_none() {
                    self.catch_all(node)?;
                }
            }
            Node::FieldDeclaration(field) if field.static_keyword.is_some() => {
                self.constant_variables(field.fields);
            }
            Node::TopLevelVariableDeclaration(declaration) => {
                self.constant_variables(declaration.variables);
            }
            Node::VariableDeclarationStatement(statement) => {
                self.constant_variables(statement.variables);
            }
            _ => {}
        }
        Ok(())
    }

    fn message_of_assert(&mut self, node: NodeId) {
        self.report_node(
            "prefer_asserts_with_message",
            node,
            "Missing a message in an assert.",
        );
    }

    fn is_null_literal(&self, node: NodeId) -> bool {
        matches!(self.ast.node(node), Node::NullLiteral(_))
    }

    pub(super) fn is_same_identifier(&self, left: NodeId, right: NodeId) -> bool {
        let ast = self.ast;
        match (ast.node(left), ast.node(right)) {
            (Node::SimpleIdentifier(_), Node::SimpleIdentifier(_)) => {
                ast.text(left) == ast.text(right)
            }
            (Node::PrefixedIdentifier(one), Node::PrefixedIdentifier(other)) => {
                ast.text(one.prefix) == ast.text(other.prefix)
                    && ast.text(one.identifier) == ast.text(other.identifier)
            }
            _ => false,
        }
    }

    fn conditional_element(&mut self, node: NodeId) {
        let ast = self.ast;
        let mut element = node;
        let mut parent = ast.parent(node);
        while let Some(outer) = parent
            && matches!(ast.node(outer), Node::ParenthesizedExpression(_))
        {
            element = outer;
            parent = ast.parent(outer);
        }
        let is_element = match parent.map(|parent| ast.node(parent)) {
            Some(Node::ListLiteral(_) | Node::SetOrMapLiteral(_)) => true,
            Some(Node::IfElement(outer)) => {
                outer.then_element == element || outer.else_element == Some(element)
            }
            Some(Node::ForElement(outer)) => outer.body == element,
            _ => false,
        };
        if is_element {
            self.report_node(
                IF_ELEMENTS,
                element,
                "Use an 'if' element to conditionally add elements.",
            );
        }
    }

    fn bool_literal(&mut self, node: NodeId, sides: [NodeId; 2]) {
        let sides = sides.map(|side| self.unparenthesized(side));
        let is_literal = |side| matches!(self.ast.node(side), Node::BooleanLiteral(_));
        if !sides.into_iter().any(is_literal) {
            return;
        }
        let values = sides.map(|side| self.value(side));
        if values.contains(&None) {
            self.mark_uncertain(BOOL_LITERALS, node);
        } else if values.into_iter().flatten().all(|value| value.is("bool")) {
            self.report_node(
                BOOL_LITERALS,
                node,
                "Conditional expressions with a 'bool' literal can be simplified.",
            );
        }
    }

    fn checked_statement(&mut self, condition: NodeId, then: NodeId) {
        let ast = self.ast;
        let statement = match ast.node(then) {
            Node::Block(block) => match ast.list(block.statements) {
                &[only] => only,
                _ => return,
            },
            _ => then,
        };
        if let Node::ExpressionStatement(statement) = ast.node(statement) {
            self.checked_call(condition, statement.expression);
        }
    }

    fn checked_call(&mut self, condition: NodeId, value: NodeId) {
        let ast = self.ast;
        let (Node::BinaryExpression(condition), Node::FunctionExpressionInvocation(call)) =
            (ast.node(condition), ast.node(value))
        else {
            return;
        };
        let Node::PostfixExpression(target) = ast.node(call.function) else {
            return;
        };
        if ast.kind(condition.operator) == TokenKind::BangEq
            && self.is_null_literal(condition.right_operand)
            && ast.kind(target.operator) == TokenKind::Bang
            && self.same_code(target.operand, condition.left_operand)
        {
            self.report_node(
                NULL_AWARE_CALLS,
                value,
                "Use a null-aware invocation of the 'call' method rather than explicitly testing for 'null'.",
            );
        }
    }

    fn literal_condition(&mut self, node: NodeId, condition: Option<NodeId>) {
        if !self.is_enabled(LITERAL_CONDITIONS) {
            return;
        }
        match condition.map(|condition| self.has_only_literals(condition)) {
            Some(Some(true)) => self.report_node(
                LITERAL_CONDITIONS,
                node,
                "The Boolean expression has a constant value.",
            ),
            Some(None) => self.mark_uncertain(LITERAL_CONDITIONS, node),
            _ => {}
        }
    }

    fn has_only_literals(&self, node: NodeId) -> Option<bool> {
        let ast = self.ast;
        let node = self.unparenthesized(node);
        Some(match ast.node(node) {
            Node::StringInterpolation(_) | Node::AdjacentStrings(_) => {
                return self.is_constant(node);
            }
            Node::SimpleStringLiteral(_)
            | Node::BooleanLiteral(_)
            | Node::IntegerLiteral(_)
            | Node::DoubleLiteral(_)
            | Node::NullLiteral(_)
            | Node::ListLiteral(_)
            | Node::SetOrMapLiteral(_)
            | Node::RecordLiteral(_)
            | Node::SymbolLiteral(_) => true,
            Node::PrefixExpression(prefix) => return self.has_only_literals(prefix.operand),
            Node::BinaryExpression(binary) => {
                let left = self.has_only_literals(binary.left_operand);
                if left == Some(false) || ast.kind(binary.operator) == TokenKind::QuestionQuestion {
                    return left;
                }
                let right = self.has_only_literals(binary.right_operand);
                return if right == Some(false) {
                    right
                } else {
                    left.and(right)
                };
            }
            Node::IsExpression(is) => {
                let is_parameter = matches!(ast.node(is.ty), Node::NamedType(named)
                    if matches!(self.resolve(is.ty, ast.lexeme(named.name)),
                        Some(super::scope::Declaration::TypeParameter(_))));
                if is_parameter {
                    false
                } else {
                    return self.has_only_literals(is.expression);
                }
            }
            _ => false,
        })
    }

    fn bool_comparison(&mut self, node: NodeId) {
        let ast = self.ast;
        let Node::BinaryExpression(binary) = ast.node(node) else {
            return;
        };
        let is_checked = matches!(
            ast.kind(binary.operator),
            TokenKind::EqEq
                | TokenKind::BangEq
                | TokenKind::Bar
                | TokenKind::BarBar
                | TokenKind::Amp
                | TokenKind::AmpAmp
                | TokenKind::Caret
        );
        if !is_checked || !self.is_enabled(BOOL_COMPARISONS) {
            return;
        }
        let is_literal = |side| matches!(ast.node(side), Node::BooleanLiteral(_));
        let sides = [
            (binary.right_operand, binary.left_operand),
            (binary.left_operand, binary.right_operand),
        ];
        for (literal, other) in sides {
            if !is_literal(literal) {
                continue;
            }
            match self.value(other) {
                Some(value) if value.is("bool") => {
                    self.report_node(
                        BOOL_COMPARISONS,
                        literal,
                        "Unnecessary comparison to a boolean literal.",
                    );
                    return;
                }
                Some(_) => {}
                None => self.mark_uncertain(BOOL_COMPARISONS, node),
            }
        }
    }

    pub(super) fn integer(&self, node: NodeId) -> Option<u64> {
        let Node::IntegerLiteral(_) = self.ast.node(node) else {
            return None;
        };
        let text = self.ast.text(node).replace('_', "").to_ascii_lowercase();
        match text.strip_prefix("0x") {
            Some(digits) => u64::from_str_radix(digits, 16).ok(),
            None => text.parse().ok(),
        }
    }

    fn modulo(&mut self, node: NodeId) {
        let ast = self.ast;
        if !self.is_enabled(EVEN) {
            return;
        }
        let Node::BinaryExpression(comparison) = ast.node(node) else {
            return;
        };
        let Node::BinaryExpression(modulo) = ast.node(comparison.left_operand) else {
            return;
        };
        if ast.kind(comparison.operator) != TokenKind::EqEq
            || ast.kind(modulo.operator) != TokenKind::Percent
            || self.integer(modulo.right_operand) != Some(2)
        {
            return;
        }
        let name = match self.integer(comparison.right_operand) {
            Some(0) => "isEven",
            Some(1) => "isOdd",
            _ => return,
        };
        let in_constant_assert = self.ancestors(node).any(|ancestor| {
            matches!(ast.node(ancestor), Node::AssertInitializer(_))
                && ast.parent(ancestor).is_some_and(|constructor| {
                    matches!(ast.node(constructor), Node::ConstructorDeclaration(constructor)
                        if constructor.const_keyword.is_some())
                })
        });
        if in_constant_assert || self.is_const_context(node) {
            return;
        }
        match self.value(comparison.left_operand) {
            Some(value) if value.is("int") => {
                self.report_node(EVEN, node, format!("Use '{name}' rather than '% 2'."))
            }
            Some(_) => {}
            None => self.mark_uncertain(EVEN, node),
        }
    }

    fn composed_strings(&mut self, body: NodeId) {
        if !self.is_enabled(STRING_BUFFERS) {
            return;
        }
        let ast = self.ast;
        let mut names = HashSet::new();
        let mut open = vec![body];
        while let Some(node) = open.pop() {
            match ast.node(node) {
                Node::Block(block) => open.extend(ast.list(block.statements).iter().rev()),
                Node::ExpressionStatement(statement) => {
                    let value = self.unparenthesized(statement.expression);
                    if matches!(ast.node(value), Node::AssignmentExpression(_)) {
                        self.composed_string(value, &names);
                    }
                }
                Node::VariableDeclarationStatement(statement) => {
                    names.extend(self.variable_names(statement.variables));
                }
                _ => {}
            }
        }
    }

    fn composed_string(&mut self, node: NodeId, names: &HashSet<TokenId>) {
        const MESSAGE: &str = "Use a string buffer rather than '+' to compose strings.";
        let ast = self.ast;
        let Node::AssignmentExpression(assignment) = ast.node(node) else {
            return;
        };
        let (left, right) = (assignment.left_hand_side, assignment.right_hand_side);
        if !matches!(ast.node(left), Node::SimpleIdentifier(_)) {
            return;
        }
        let target = self.bindings().target(left);
        let place = match ast.kind(assignment.operator) {
            TokenKind::PlusEq if target.is_some_and(|target| names.contains(&target)) => return,
            TokenKind::PlusEq => node,
            TokenKind::Eq if self.starts_with_itself(right, left) => left,
            _ => return,
        };
        let is_string = |value: Value<'_>| value.is_core("String");
        let of_target = self.value(left).map(is_string);
        let of_value = self.value(right).map(is_string);
        let is_string = match (of_target, of_value) {
            (Some(is_string), _) => Some(is_string),
            (None, Some(false)) => Some(false),
            (None, _) => None,
        };
        match is_string {
            Some(true) => self.report_node(STRING_BUFFERS, place, MESSAGE),
            Some(false) => {}
            None => self.mark_uncertain(STRING_BUFFERS, node),
        }
    }

    fn starts_with_itself(&self, value: NodeId, name: NodeId) -> bool {
        let ast = self.ast;
        let mut value = value;
        loop {
            value = match ast.node(value) {
                Node::ParenthesizedExpression(inner) => inner.expression,
                Node::BinaryExpression(binary) if ast.kind(binary.operator) == TokenKind::Plus => {
                    binary.left_operand
                }
                Node::StringInterpolation(string) => match ast.list(string.elements) {
                    [first, second, ..] => {
                        let is_empty = matches!(ast.node(*first), Node::InterpolationString(_))
                            && ast.text(*first).trim_start_matches(['\'', '"']).is_empty();
                        match ast.node(*second) {
                            Node::InterpolationExpression(part) if is_empty => part.expression,
                            _ => return false,
                        }
                    }
                    _ => return false,
                },
                Node::SimpleIdentifier(_) => return ast.text(value) == ast.text(name),
                _ => return false,
            };
        }
    }

    fn caught_error(&mut self, node: NodeId, ty: NodeId) -> Result<()> {
        if !self.is_enabled(CATCH_ERRORS) {
            return Ok(());
        }
        match self.is_error(ty)? {
            Some(true) => {
                let name = self.ast.text(ty);
                let message = if name == "Error" {
                    "The type 'Error' should not be caught.".to_owned()
                } else {
                    format!(
                        "The type '{name}' should not be caught because it is a subclass of 'Error'."
                    )
                };
                self.report_node(CATCH_ERRORS, node, message);
            }
            Some(false) => {}
            None => self.mark_uncertain(CATCH_ERRORS, node),
        }
        Ok(())
    }

    fn catch_all(&mut self, node: NodeId) -> Result<()> {
        let ast = self.ast;
        let Node::CatchClause(clause) = ast.node(node) else {
            return Ok(());
        };
        let (Some(keyword), Some(Node::CatchClauseParameter(parameter))) = (
            clause.catch_keyword,
            clause
                .exception_parameter
                .map(|parameter| ast.node(parameter)),
        ) else {
            return Ok(());
        };
        match self.is_passed_on(clause.body, parameter.name)? {
            Answer::No => self.report_token(
                CATCH_ALL,
                keyword,
                "Catch clause should use 'on' to specify the type of exception being caught.",
            ),
            Answer::Unknown => self.mark_uncertain_token(CATCH_ALL, keyword),
            Answer::Yes => {}
        }
        Ok(())
    }

    fn is_passed_on(&mut self, body: NodeId, exception: TokenId) -> Result<Answer> {
        let ast = self.ast;
        let mut answer = Answer::No;
        let mut can_rethrow = true;
        let mut open = vec![body];
        let mut uses: Vec<u32> = self
            .bindings()
            .uses(exception)
            .iter()
            .map(|&node| ast.offset(node))
            .collect();
        uses.sort_unstable();
        let has_use = |node: NodeId| {
            let (start, end) = (ast.offset(node), ast.end_offset(node));
            let first = uses.partition_point(|&at| at < start);
            uses.get(first).is_some_and(|&at| at < end)
        };
        while let Some(node) = open.pop() {
            match ast.node(node) {
                Node::CatchClause(_) => can_rethrow = false,
                Node::RethrowExpression(_) => {
                    answer = if can_rethrow { Answer::Yes } else { Answer::No };
                }
                Node::ThrowExpression(_) if has_use(node) => answer = Answer::Yes,
                Node::MethodInvocation(call) if has_use(call.argument_list) => {
                    answer = answer.max(self.never_returns(node)?);
                }
                Node::FunctionExpressionInvocation(call) if has_use(call.argument_list) => {
                    answer = answer.max(Answer::Unknown);
                }
                Node::InstanceCreationExpression(creation) if has_use(creation.argument_list) => {
                    answer = answer.max(self.is_failed_future(node)?);
                }
                _ => {}
            }
            let start = open.len();
            ast.for_each_child(node, &mut |child| open.push(child));
            open[start..].reverse();
        }
        Ok(answer)
    }

    fn is_failed_future(&mut self, node: NodeId) -> Result<Answer> {
        let Some(created) = self
            .created(node)
            .filter(|created| created.constructor == Some("error"))
        else {
            return Ok(Answer::No);
        };
        Ok(
            match self.type_named(node, created.prefix, created.class)? {
                Supertype::Core("Future") => Answer::Yes,
                Supertype::Unknown => Answer::Unknown,
                _ => Answer::No,
            },
        )
    }

    fn never_returns(&mut self, node: NodeId) -> Result<Answer> {
        let ast = self.ast;
        let Node::MethodInvocation(call) = ast.node(node) else {
            return Ok(Answer::Unknown);
        };
        let name = ast.text(call.method_name);
        let value = self.value(node);
        if let Some(target) = call.target {
            if name == "completeError" {
                let class = self.value(target).and_then(|value| value.class);
                let is_other = class.is_some_and(|class| self.supertypes(class).next().is_none());
                return Ok(if is_other {
                    Answer::No
                } else {
                    Answer::Unknown
                });
            }
            if self.is_failed_future(node)? == Answer::Yes {
                return Ok(Answer::Yes);
            }
            let created = self.created(node);
            if let Some(created) = created {
                let class = created.class;
                if name == "reportError" && class == "FlutterError" {
                    let is_other = created.prefix.is_none()
                        && self
                            .top_level(class)
                            .is_some_and(|class| self.type_name_of(class).is_none());
                    return Ok(if is_other { Answer::No } else { Answer::Yes });
                }
                if name == "throwWithStackTrace"
                    && self.type_named(node, created.prefix, class)? == Supertype::Core("Error")
                {
                    return Ok(Answer::Yes);
                }
            }
            return Ok(value.map_or(Answer::Unknown, Self::is_never));
        }
        if let Some(value) = value {
            return Ok(Self::is_never(value));
        }
        if name == "print" && self.is_core_print(call.method_name)? {
            return Ok(Answer::No);
        }
        Ok(Answer::Unknown)
    }

    fn is_never(value: Value<'_>) -> Answer {
        if value.is("Never") {
            Answer::Yes
        } else {
            Answer::No
        }
    }

    fn constant_variables(&mut self, node: NodeId) {
        if !self.is_enabled(CONST_DECLARATIONS) {
            return;
        }
        let ast = self.ast;
        let Node::VariableDeclarationList(list) = ast.node(node) else {
            return;
        };
        if !self.is_final(list.keyword) {
            return;
        }
        let mut is_certain = true;
        for &variable in ast.list(list.variables) {
            let Node::VariableDeclaration(variable) = ast.node(variable) else {
                return;
            };
            let Some(value) = variable.initializer else {
                return;
            };
            match self.is_constant(value) {
                Some(false) => return,
                Some(true) => {}
                None => is_certain = false,
            }
        }
        if is_certain {
            self.report_node(
                CONST_DECLARATIONS,
                node,
                "Use 'const' for final variables initialized to a constant value.",
            );
        } else {
            self.mark_uncertain(CONST_DECLARATIONS, node);
        }
    }
}
