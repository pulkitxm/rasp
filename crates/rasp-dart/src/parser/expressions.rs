use super::Parser;
use super::kinds::{
    ASSIGNMENT, BITWISE_OR, CASCADE, CONDITIONAL, EQUALITY, MULTIPLICATIVE, POSTFIX, RELATIONAL,
    SELECTOR, is_binary_operator, is_identifier, precedence,
};
use super::lookahead::{Place, TypeShape, place};
use crate::Result;
use crate::ast::{
    ArgumentList, AsExpression, AssignmentExpression, AwaitExpression, BinaryExpression,
    CascadeExpression, ConditionalExpression, ConstructorName, DotShorthandInvocation,
    DotShorthandPropertyAccess, FunctionExpressionInvocation, FunctionReference,
    ImportPrefixReference, IndexExpression, InstanceCreationExpression, IsExpression,
    MethodInvocation, NamedArgument, NamedType, Node, NodeId, PostfixExpression, PrefixExpression,
    PrefixedIdentifier, PropertyAccess, SimpleIdentifier, SuperExpression, ThisExpression,
    ThrowExpression,
};
use crate::token::{TokenId, TokenKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Constant {
    No,
    Implicit,
    Explicit,
    Number,
}

#[derive(Clone, Copy)]
struct Send {
    name: NodeId,
    type_arguments: Option<NodeId>,
    argument_list: Option<NodeId>,
}

type Pending = Option<NodeId>;

impl Parser {
    pub(super) fn expression(&mut self) -> Result<NodeId> {
        self.any_expression(true)
    }

    pub(super) fn expression_without_cascade(&mut self) -> Result<NodeId> {
        self.any_expression(false)
    }

    pub(super) fn value(&mut self) -> Result<NodeId> {
        let expression = self.expression()?;
        self.check_value(expression)?;
        Ok(expression)
    }

    fn value_without_cascade(&mut self) -> Result<NodeId> {
        let expression = self.expression_without_cascade()?;
        self.check_value(expression)?;
        Ok(expression)
    }

    pub(super) fn check_value(&self, expression: NodeId) -> Result<()> {
        if let Node::SuperExpression(node) = self.ast.node(expression) {
            return self.fail_at(
                node.super_keyword,
                "missing selector such as '.identifier' or '[0]'",
            );
        }
        Ok(())
    }

    fn any_expression(&mut self, cascades: bool) -> Result<NodeId> {
        self.nested(|parser| {
            if parser.features.patterns && parser.looks_like_outer_pattern_equals(parser.here()) {
                return parser.pattern_assignment(cascades);
            }
            if parser.at(TokenKind::KwThrow) {
                let throw_keyword = parser.bump();
                let expression = parser.any_expression(cascades)?;
                return Ok(parser.add(ThrowExpression {
                    throw_keyword,
                    expression,
                }));
            }
            parser.precedence(ASSIGNMENT, cascades, Constant::No)
        })
    }

    pub(super) fn precedence(
        &mut self,
        least: u8,
        cascades: bool,
        constant: Constant,
    ) -> Result<NodeId> {
        self.nested(|parser| {
            let node = if matches!(parser.kind(), TokenKind::Period)
                || (parser.at(TokenKind::KwConst) && parser.next_kind() == TokenKind::Period)
            {
                parser.dot_shorthand(constant)?
            } else {
                parser.unary(cascades, constant)?
            };
            let (node, pending) = parser.pending_type_arguments(node, constant)?;
            parser.operators(node, pending, least, cascades, constant)
        })
    }

    fn dot_shorthand(&mut self, constant: Constant) -> Result<NodeId> {
        self.require(self.features.dot_shorthands, self.cursor, "dot-shorthands")?;
        let const_keyword = self.eat(TokenKind::KwConst);
        let period = self.expect(TokenKind::Period)?;
        let send = self.send(true, constant)?;
        if let Some(const_keyword) = const_keyword {
            return self.const_dot_shorthand(const_keyword, period, send);
        }
        Ok(match send.argument_list {
            Some(argument_list) => self.add(DotShorthandInvocation {
                period,
                member_name: send.name,
                type_arguments: send.type_arguments,
                argument_list,
            }),
            None => self.add(DotShorthandPropertyAccess {
                period,
                property_name: send.name,
            }),
        })
    }

    fn const_dot_shorthand(
        &mut self,
        const_keyword: TokenId,
        period: TokenId,
        send: Send,
    ) -> Result<NodeId> {
        let Some(argument_list) = send.argument_list else {
            return self.fail("expected to find '('");
        };
        Ok(self.add(crate::ast::DotShorthandConstructorInvocation {
            const_keyword: Some(const_keyword),
            period,
            constructor_name: send.name,
            type_arguments: send.type_arguments,
            argument_list,
        }))
    }

    fn pending_type_arguments(
        &mut self,
        node: NodeId,
        constant: Constant,
    ) -> Result<(NodeId, Pending)> {
        let bang = self.at(TokenKind::Bang);
        let open = if bang {
            self.past(self.here())
        } else {
            self.here()
        };
        if self.kind_at(open) != TokenKind::Lt || self.method_type_arguments_at(open).is_none() {
            return Ok((node, None));
        }
        let function = if bang { self.postfix(node) } else { node };
        let start = self.cursor;
        let type_arguments = self.type_argument_list()?;
        if self.at(TokenKind::OpenParen) {
            return Ok((function, Some(type_arguments)));
        }
        let instantiated = self.at(TokenKind::Period)
            && self.is_constructor_name(self.next_of(self.cursor))
            && self.kind_after(self.next_of(self.cursor)) == TokenKind::OpenParen;
        if constant != Constant::No && !instantiated {
            return self.fail_at(
                start,
                "this expression can't be used as a constant pattern without parentheses",
            );
        }
        let named = matches!(
            self.ast.node(function),
            Node::SimpleIdentifier(_) | Node::PrefixedIdentifier(_)
        );
        self.require(
            self.features.constructor_tearoffs || (instantiated && named),
            start,
            "constructor-tearoffs",
        )?;
        self.check_value(function)?;
        let reference = self.add(FunctionReference {
            function,
            type_arguments: Some(type_arguments),
        });
        Ok((reference, None))
    }

    fn postfix(&mut self, operand: NodeId) -> NodeId {
        let operator = self.bump();
        self.add(PostfixExpression { operand, operator })
    }

    fn operator_precedence(&mut self) -> Result<u8> {
        let kind = self.kind();
        let next = self.next_kind();
        if kind == TokenKind::Bang {
            let selector = matches!(
                next,
                TokenKind::Period
                    | TokenKind::Question
                    | TokenKind::OpenParen
                    | TokenKind::OpenBracket
                    | TokenKind::QuestionPeriod
            );
            return Ok(if selector { SELECTOR } else { POSTFIX });
        }
        if kind == TokenKind::Question
            && next == TokenKind::OpenBracket
            && !self.is_conditional(self.here())?
        {
            return Ok(SELECTOR);
        }
        Ok(precedence(kind))
    }

    pub(super) fn is_conditional(&mut self, question: Place) -> Result<bool> {
        let start = self.past(question).token;
        self.remembered(question.token, |parser| {
            parser.cursor = start;
            _ = parser.expression_without_cascade()?;
            if parser.eat(TokenKind::Colon).is_none() {
                return Ok(false);
            }
            _ = parser.expression_without_cascade()?;
            Ok(true)
        })
    }

    fn check_constant(&self, constant: Constant, least: u8, level: u8) -> Result<Constant> {
        if constant == Constant::No || level < least || level >= SELECTOR {
            return Ok(constant);
        }
        if constant == Constant::Explicit || level <= MULTIPLICATIVE {
            return self.fail("this expression can't be used as a constant pattern");
        }
        Ok(Constant::No)
    }

    fn ends_constant(&self, constant: Constant, level: u8) -> bool {
        constant != Constant::No
            && match self.kind() {
                TokenKind::Bang => level == POSTFIX || self.next_kind() == TokenKind::Question,
                TokenKind::KwAs => true,
                _ => false,
            }
    }

    fn operators(
        &mut self,
        first: NodeId,
        pending: Pending,
        least: u8,
        cascades: bool,
        constant: Constant,
    ) -> Result<NodeId> {
        let mut node = first;
        let mut pending = pending;
        let mut constant = constant;
        let mut level = self.operator_precedence()?;
        let mut compared = 0;
        if self.ends_constant(constant, level) {
            return Ok(node);
        }
        constant = self.check_constant(constant, least, level)?;
        while level >= least {
            node = match level {
                CASCADE => {
                    if !cascades {
                        return Ok(node);
                    }
                    self.cascade(node)?
                }
                ASSIGNMENT => self.assignment(node, cascades)?,
                POSTFIX => {
                    if !self.at(TokenKind::Bang) {
                        self.check_assignable(node, self.cursor)?;
                    }
                    self.postfix(node)
                }
                SELECTOR => {
                    let selected = self.selector(node, pending.take(), constant)?;
                    pending = selected.1;
                    selected.0
                }
                CONDITIONAL => self.conditional(node)?,
                _ if self.at(TokenKind::KwIs) => self.is_expression(node)?,
                _ if self.at(TokenKind::KwAs) => self.as_expression(node)?,
                _ => {
                    if matches!(level, EQUALITY | RELATIONAL) {
                        if compared == level {
                            return self.fail(
                                "a comparison expression can't be an operand of another \
                                 comparison expression",
                            );
                        }
                        compared = level;
                    }
                    self.binary(node, level, cascades)?
                }
            };
            let following = self.operator_precedence()?;
            if self.ends_constant(constant, following) {
                break;
            }
            constant = self.check_constant(constant, least, following)?;
            if following > level {
                break;
            }
            level = following;
        }
        Ok(node)
    }

    fn check_assignable(&self, node: NodeId, at: TokenId) -> Result<()> {
        match self.ast.node(node) {
            Node::SimpleIdentifier(_)
            | Node::PrefixedIdentifier(_)
            | Node::PropertyAccess(_)
            | Node::IndexExpression(_) => Ok(()),
            _ => self.fail_at(at, "missing selector such as '.identifier' or '[0]'"),
        }
    }

    fn starts_with_dot_shorthand(&self, node: NodeId) -> bool {
        let mut node = Some(node);
        while let Some(id) = node {
            node = match self.ast.node(id) {
                Node::DotShorthandConstructorInvocation(_)
                | Node::DotShorthandInvocation(_)
                | Node::DotShorthandPropertyAccess(_) => return true,
                Node::PropertyAccess(access) => access.target,
                Node::IndexExpression(access) => access.target,
                Node::MethodInvocation(call) => call.target,
                Node::FunctionExpressionInvocation(call) => Some(call.function),
                Node::FunctionReference(reference) => Some(reference.function),
                Node::PostfixExpression(postfix) => Some(postfix.operand),
                _ => None,
            };
        }
        false
    }

    fn assignment(&mut self, left_hand_side: NodeId, cascades: bool) -> Result<NodeId> {
        self.check_assignable(left_hand_side, self.cursor)?;
        if self.starts_with_dot_shorthand(left_hand_side) {
            return self.fail("illegal assignment to non-assignable expression");
        }
        let operator = self.bump();
        let right_hand_side = self.any_expression(cascades)?;
        self.check_value(right_hand_side)?;
        Ok(self.add(AssignmentExpression {
            left_hand_side,
            operator,
            right_hand_side,
        }))
    }

    fn conditional(&mut self, condition: NodeId) -> Result<NodeId> {
        self.check_value(condition)?;
        let question = self.bump();
        let then_expression = self.value_without_cascade()?;
        let colon = self.expect(TokenKind::Colon)?;
        let else_expression = self.value_without_cascade()?;
        Ok(self.add(ConditionalExpression {
            condition,
            question,
            then_expression,
            colon,
            else_expression,
        }))
    }

    fn binary(&mut self, left_operand: NodeId, level: u8, cascades: bool) -> Result<NodeId> {
        if matches!(
            self.kind(),
            TokenKind::QuestionQuestion | TokenKind::AmpAmp | TokenKind::BarBar
        ) {
            self.check_value(left_operand)?;
        }
        let operator = self.bump();
        let right_operand = self.precedence(level + 1, cascades, Constant::No)?;
        self.check_value(right_operand)?;
        Ok(self.add(BinaryExpression {
            left_operand,
            operator,
            right_operand,
        }))
    }

    fn is_expression(&mut self, expression: NodeId) -> Result<NodeId> {
        self.check_value(expression)?;
        let is_operator = self.bump();
        let not_operator = self.eat(TokenKind::Bang);
        let ty = self.tested_type()?;
        Ok(self.add(IsExpression {
            expression,
            is_operator,
            not_operator,
            ty,
        }))
    }

    fn as_expression(&mut self, expression: NodeId) -> Result<NodeId> {
        self.check_value(expression)?;
        let as_operator = self.bump();
        let ty = self.tested_type()?;
        Ok(self.add(AsExpression {
            expression,
            as_operator,
            ty,
        }))
    }

    fn tested_type(&mut self) -> Result<NodeId> {
        let shape = self.tested_type_shape()?;
        let ty = self.type_not_void(&shape)?;
        if matches!(self.kind(), TokenKind::KwIs | TokenKind::KwAs) {
            return self.unexpected();
        }
        Ok(ty)
    }

    pub(super) fn tested_type_shape(&mut self) -> Result<TypeShape> {
        use TokenKind as T;
        let shape = self.type_here(true);
        let Some(question) = shape.question else {
            return Ok(shape);
        };
        let next = self.kind_at(shape.end);
        let nullable = match next {
            T::CloseParen
            | T::CloseBrace
            | T::CloseBracket
            | T::Question
            | T::QuestionQuestion
            | T::Comma
            | T::Semicolon
            | T::Colon
            | T::KwIs
            | T::KwAs
            | T::PeriodPeriod
            | T::BarBar
            | T::AmpAmp
            | T::Eof => true,
            T::OpenBrace | T::KwWhen => !self.is_conditional(question)?,
            _ => false,
        };
        Ok(if nullable {
            shape
        } else {
            shape.without_question()
        })
    }

    fn selector(
        &mut self,
        node: NodeId,
        pending: Pending,
        constant: Constant,
    ) -> Result<(NodeId, Pending)> {
        match self.kind() {
            TokenKind::Period | TokenKind::QuestionPeriod => {
                let access = self.access(Some(node), constant)?;
                self.pending_type_arguments(access, constant)
            }
            TokenKind::OpenParen | TokenKind::OpenBracket => {
                self.arguments_or_indexes(node, pending, false)
            }
            TokenKind::Question => self.arguments_or_indexes(node, pending, true),
            TokenKind::Bang => Ok((self.postfix(node), None)),
            _ => self.unexpected(),
        }
    }

    fn starts_anonymous_method(&self, id: TokenId) -> bool {
        self.features.anonymous_methods
            && match self.kind_of(id) {
                TokenKind::OpenBrace | TokenKind::Arrow => true,
                TokenKind::OpenParen => matches!(
                    self.kind_of(self.after_group(id)),
                    TokenKind::OpenBrace | TokenKind::Arrow
                ),
                _ => false,
            }
    }

    fn access(&mut self, target: Option<NodeId>, constant: Constant) -> Result<NodeId> {
        let operator = self.bump();
        if self.starts_anonymous_method(self.cursor) {
            return self.unsupported(self.cursor, "anonymous methods are not supported");
        }
        let send = self.send(true, constant)?;
        Ok(self.member_access(target, operator, send))
    }

    fn member_access(&mut self, target: Option<NodeId>, operator: TokenId, send: Send) -> NodeId {
        let Some(argument_list) = send.argument_list else {
            if let Some(prefix) = target
                && self.kind_of(operator) == TokenKind::Period
                && matches!(self.ast.node(prefix), Node::SimpleIdentifier(_))
            {
                return self.add(PrefixedIdentifier {
                    prefix,
                    period: operator,
                    identifier: send.name,
                });
            }
            return self.add(PropertyAccess {
                target,
                operator,
                property_name: send.name,
            });
        };
        if send.type_arguments.is_none()
            && let Some(ty) = target.and_then(|target| self.instantiated_type(target))
        {
            let constructor_name = self.add(ConstructorName {
                ty,
                period: Some(operator),
                name: Some(send.name),
            });
            return self.add(InstanceCreationExpression {
                keyword: None,
                constructor_name,
                argument_list,
            });
        }
        self.add(MethodInvocation {
            target,
            operator: Some(operator),
            method_name: send.name,
            type_arguments: send.type_arguments,
            argument_list,
        })
    }

    fn identifier_token(&self, node: NodeId) -> Option<TokenId> {
        match self.ast.node(node) {
            Node::SimpleIdentifier(SimpleIdentifier { token }) => Some(*token),
            _ => None,
        }
    }

    fn instantiated_type(&mut self, node: NodeId) -> Option<NodeId> {
        let Node::FunctionReference(reference) = *self.ast.node(node) else {
            return None;
        };
        let (import_prefix, name) = match *self.ast.node(reference.function) {
            Node::SimpleIdentifier(identifier) => (None, identifier.token),
            Node::PrefixedIdentifier(prefixed) => {
                let name = self.identifier_token(prefixed.prefix)?;
                let identifier = self.identifier_token(prefixed.identifier)?;
                let prefix = self.add(ImportPrefixReference {
                    name,
                    period: prefixed.period,
                });
                (Some(prefix), identifier)
            }
            _ => return None,
        };
        Some(self.add(NamedType {
            import_prefix,
            name,
            type_arguments: reference.type_arguments,
            question: None,
        }))
    }

    fn call(&mut self, function: NodeId, type_arguments: Pending, argument_list: NodeId) -> NodeId {
        match *self.ast.node(function) {
            Node::SimpleIdentifier(_) => self.add(MethodInvocation {
                target: None,
                operator: None,
                method_name: function,
                type_arguments,
                argument_list,
            }),
            Node::PrefixedIdentifier(node) => self.add(MethodInvocation {
                target: Some(node.prefix),
                operator: Some(node.period),
                method_name: node.identifier,
                type_arguments,
                argument_list,
            }),
            Node::PropertyAccess(node) => self.add(MethodInvocation {
                target: node.target,
                operator: Some(node.operator),
                method_name: node.property_name,
                type_arguments,
                argument_list,
            }),
            Node::DotShorthandPropertyAccess(node) => self.add(DotShorthandInvocation {
                period: node.period,
                member_name: node.property_name,
                type_arguments,
                argument_list,
            }),
            _ => self.add(FunctionExpressionInvocation {
                function,
                type_arguments,
                argument_list,
            }),
        }
    }

    fn arguments_or_indexes(
        &mut self,
        first: NodeId,
        pending: Pending,
        checked: bool,
    ) -> Result<(NodeId, Pending)> {
        let mut node = first;
        let mut pending = pending;
        loop {
            let null_aware =
                self.at(TokenKind::Question) && self.next_kind() == TokenKind::OpenBracket;
            if self.at(TokenKind::OpenParen) {
                let argument_list = self.arguments()?;
                node = self.call(node, pending.take(), argument_list);
            } else if self.at(TokenKind::OpenBracket)
                || (null_aware && (checked || !self.is_conditional(self.here())?))
            {
                node = self.index(Some(node), None)?;
            } else {
                return Ok((node, pending));
            }
            (node, pending) = self.pending_type_arguments(node, Constant::No)?;
        }
    }

    fn index(&mut self, target: Option<NodeId>, period: Option<TokenId>) -> Result<NodeId> {
        let question = self.eat(TokenKind::Question);
        let left_bracket = self.expect(TokenKind::OpenBracket)?;
        let index = self.with_functions(true, Self::value)?;
        let right_bracket = self.expect(TokenKind::CloseBracket)?;
        Ok(self.add(IndexExpression {
            target,
            period,
            question,
            left_bracket,
            index,
            right_bracket,
        }))
    }

    fn cascade(&mut self, target: NodeId) -> Result<NodeId> {
        let mark = self.mark();
        while matches!(
            self.kind(),
            TokenKind::PeriodPeriod | TokenKind::QuestionPeriodPeriod
        ) {
            if self.at(TokenKind::QuestionPeriodPeriod) && self.mark() > mark {
                return self
                    .fail("the '?..' cascade operator must be first in the cascade sequence");
            }
            let section = self.cascade_section()?;
            self.stack.push(section);
        }
        let cascade_sections = self.finish_list(mark);
        Ok(self.add(CascadeExpression {
            target,
            cascade_sections,
        }))
    }

    fn cascade_section(&mut self) -> Result<NodeId> {
        let (mut node, mut pending) = if self.next_kind() == TokenKind::OpenBracket {
            let operator = self.bump();
            let index = self.index(None, Some(operator))?;
            self.pending_type_arguments(index, Constant::No)?
        } else {
            (self.access(None, Constant::No)?, None)
        };
        loop {
            let start = self.cursor;
            match self.kind() {
                TokenKind::Period | TokenKind::QuestionPeriod => {
                    node = self.access(Some(node), Constant::No)?;
                }
                TokenKind::Bang => node = self.postfix(node),
                _ => {}
            }
            if pending.is_none() && self.at(TokenKind::Lt) {
                (node, pending) = self.pending_type_arguments(node, Constant::No)?;
            }
            (node, pending) = self.arguments_or_indexes(node, pending, false)?;
            if self.cursor == start {
                break;
            }
        }
        if precedence(self.kind()) != ASSIGNMENT {
            return Ok(node);
        }
        self.assignment(node, false)
    }

    fn looks_like_operand_after(&self, keyword: TokenId, unary: bool) -> bool {
        use TokenKind as T;
        let first = self.next_of(keyword);
        let kind = self.kind_of(first);
        if !is_identifier(kind) {
            return kind == T::KwNull;
        }
        let second = self.next_of(first);
        let next = self.kind_of(second);
        if next == T::OpenParen {
            let after = self.kind_of(self.after_group(second));
            return is_binary_operator(after)
                || matches!(
                    after,
                    T::Semicolon
                        | T::Period
                        | T::Comma
                        | T::PeriodPeriod
                        | T::Question
                        | T::QuestionPeriod
                        | T::CloseParen
                );
        }
        is_binary_operator(next)
            || matches!(next, T::Period | T::CloseParen | T::CloseBracket)
            || (unary && matches!(next, T::Comma | T::Semicolon))
    }

    pub(super) fn looks_like_await_or_yield_statement(&self) -> bool {
        self.looks_like_operand_after(self.cursor, false)
    }

    fn unary(&mut self, cascades: bool, constant: Constant) -> Result<NodeId> {
        use TokenKind as T;
        match self.kind() {
            T::KwAwait => {
                if self.is_plain_sync() && !self.looks_like_operand_after(self.cursor, true) {
                    return self.primary(Constant::No);
                }
                let await_keyword = self.bump();
                let expression = self.precedence(POSTFIX, cascades, Constant::No)?;
                self.check_value(expression)?;
                Ok(self.add(AwaitExpression {
                    await_keyword,
                    expression,
                }))
            }
            T::Bang | T::Tilde | T::Minus | T::PlusPlus | T::MinusMinus => {
                self.prefix(cascades, constant)
            }
            _ => self.primary(constant),
        }
    }

    fn prefix(&mut self, cascades: bool, constant: Constant) -> Result<NodeId> {
        use TokenKind as T;
        let kind = self.kind();
        let refused = match kind {
            T::Bang | T::Tilde => constant != Constant::No,
            T::Minus => constant == Constant::Explicit,
            _ => false,
        };
        if refused {
            return self.fail("this expression can't be used as a constant pattern");
        }
        let operator = self.bump();
        let inner = if kind == T::Minus && constant != Constant::No {
            Constant::Number
        } else {
            Constant::No
        };
        let operand = self.precedence(POSTFIX, cascades, inner)?;
        match kind {
            T::PlusPlus | T::MinusMinus => self.check_assignable(operand, operator)?,
            T::Bang => self.check_value(operand)?,
            _ => {}
        }
        Ok(self.add(PrefixExpression { operator, operand }))
    }

    fn primary(&mut self, constant: Constant) -> Result<NodeId> {
        use TokenKind as T;
        let kind = self.kind();
        match kind {
            T::Integer
            | T::Hexadecimal
            | T::Double
            | T::String
            | T::Hash
            | T::KwTrue
            | T::KwFalse
            | T::KwNull => self.literal(constant),
            T::OpenParen => self.parenthesized_or_function(constant),
            T::OpenBracket | T::Index => self.list_literal(None, None),
            T::OpenBrace => self.set_or_map_literal(None, None),
            T::Lt => self.generic_literal(None),
            T::KwThis => {
                let this_keyword = self.bump();
                let this = self.add(ThisExpression { this_keyword });
                self.immediate_call(this)
            }
            T::KwSuper => {
                let super_keyword = self.bump();
                if self.at(T::QuestionPeriod) {
                    return self.fail("the operator '?.' can't be used with 'super'");
                }
                let node = self.add(SuperExpression { super_keyword });
                self.immediate_call(node)
            }
            T::KwNew => self.new_expression(),
            T::KwConst => {
                if constant == Constant::Explicit {
                    return self.fail("duplicate 'const' keyword in constant expression");
                }
                self.const_expression()
            }
            T::KwAssert => {
                let token = self.bump();
                let function = self.add(SimpleIdentifier { token });
                let parts = self.assert_arguments()?;
                let argument_list = parts.into_argument_list(self);
                Ok(self.add(FunctionExpressionInvocation {
                    function,
                    type_arguments: None,
                    argument_list,
                }))
            }
            T::KwSwitch if self.features.patterns => self.switch_expression(),
            _ => {
                let send = self.send(false, constant)?;
                Ok(match send.argument_list {
                    None => send.name,
                    Some(argument_list) => self.call(send.name, send.type_arguments, argument_list),
                })
            }
        }
    }

    fn immediate_call(&mut self, function: NodeId) -> Result<NodeId> {
        if !self.at(TokenKind::OpenParen) {
            return Ok(function);
        }
        let argument_list = self.arguments()?;
        Ok(self.call(function, None, argument_list))
    }

    fn send(&mut self, selector: bool, constant: Constant) -> Result<Send> {
        if constant == Constant::Number && !selector {
            return self.fail("only negation of a numeric literal is supported here");
        }
        let name = if selector {
            self.selector_name()?
        } else {
            self.expression_name()?
        };
        let called = self.type_arguments_at(self.here()).is_some_and(|angles| {
            !angles.recovered && self.kind_at(angles.end) == TokenKind::OpenParen
        });
        let type_arguments = if called {
            Some(self.type_argument_list()?)
        } else {
            None
        };
        if constant == Constant::Explicit
            && !matches!(
                self.kind(),
                TokenKind::Period | TokenKind::OpenParen | TokenKind::Lt
            )
        {
            return self.fail("this expression can't be used as a constant pattern");
        }
        let argument_list = if self.at(TokenKind::OpenParen) {
            Some(self.arguments()?)
        } else {
            None
        };
        Ok(Send {
            name,
            type_arguments,
            argument_list,
        })
    }

    pub(super) fn arguments(&mut self) -> Result<NodeId> {
        self.with_functions(true, |parser| {
            let left_parenthesis = parser.expect(TokenKind::OpenParen)?;
            let mark = parser.mark();
            let mut named = false;
            while !parser.at(TokenKind::CloseParen) {
                let argument = if parser.next_kind() == TokenKind::Colon {
                    named = true;
                    parser.named_argument()?
                } else {
                    if named {
                        parser.require(
                            parser.features.named_arguments_anywhere,
                            parser.cursor,
                            "named-arguments-anywhere",
                        )?;
                    }
                    parser.value()?
                };
                parser.stack.push(argument);
                if parser.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
            let right_parenthesis = parser.expect(TokenKind::CloseParen)?;
            let arguments = parser.finish_list(mark);
            Ok(parser.add(ArgumentList {
                left_parenthesis,
                arguments,
                right_parenthesis,
            }))
        })
    }

    fn named_argument(&mut self) -> Result<NodeId> {
        let name = self.scoped_name()?;
        let colon = self.expect(TokenKind::Colon)?;
        let argument_expression = self.value()?;
        Ok(self.add(NamedArgument {
            name,
            colon,
            argument_expression,
        }))
    }

    pub(super) fn looks_like_function_body_after(&self, open: TokenId) -> bool {
        super::kinds::starts_function_body(self.kind_at(place(self.after_group(open))))
    }

    pub(super) fn relational_operand(&mut self) -> Result<NodeId> {
        self.precedence(BITWISE_OR, false, Constant::No)
    }
}
