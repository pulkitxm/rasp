use super::Parser;
use super::expressions::Constant;
use super::kinds::is_identifier;
use crate::Result;
use crate::ast::{
    AdjacentStrings, ArgumentList, BooleanLiteral, CaseClause, ConstructorName, DoubleLiteral,
    ForElement, FunctionExpression, IfElement, ImportPrefixReference, InstanceCreationExpression,
    IntegerLiteral, InterpolationExpression, InterpolationString, ListLiteral, MapLiteralEntry,
    NamedType, NodeId, NullAwareElement, NullLiteral, ParenthesizedExpression, RecordLiteral,
    RecordLiteralNamedField, SetOrMapLiteral, SimpleStringLiteral, SpreadElement,
    StringInterpolation, SwitchExpression, SwitchExpressionCase, SymbolLiteral, ThisExpression,
};
use crate::token::{TokenId, TokenKind};

pub(super) struct Condition {
    pub(super) left_parenthesis: TokenId,
    pub(super) expression: NodeId,
    pub(super) case_clause: Option<NodeId>,
    pub(super) right_parenthesis: TokenId,
}

pub(super) struct AssertArguments {
    pub(super) left_parenthesis: TokenId,
    pub(super) condition: NodeId,
    pub(super) comma: Option<TokenId>,
    pub(super) message: Option<NodeId>,
    pub(super) right_parenthesis: TokenId,
}

impl AssertArguments {
    pub(super) fn into_argument_list(self, parser: &mut Parser) -> NodeId {
        let mark = parser.mark();
        parser.stack.push(self.condition);
        parser.stack.extend(self.message);
        let arguments = parser.finish_list(mark);
        parser.add(ArgumentList {
            left_parenthesis: self.left_parenthesis,
            arguments,
            right_parenthesis: self.right_parenthesis,
        })
    }
}

impl Parser {
    pub(super) fn literal(&mut self, constant: Constant) -> Result<NodeId> {
        use TokenKind as T;
        let kind = self.kind();
        if constant == Constant::Explicit {
            return self.fail("this expression can't be used as a constant pattern");
        }
        if constant == Constant::Number && !matches!(kind, T::Integer | T::Hexadecimal | T::Double)
        {
            return self.fail("only negation of a numeric literal is supported here");
        }
        if kind == T::String {
            return self.strings();
        }
        if kind == T::Hash {
            return self.symbol();
        }
        let literal = self.bump();
        Ok(match kind {
            T::Double => self.add(DoubleLiteral { literal }),
            T::KwTrue | T::KwFalse => self.add(BooleanLiteral { literal }),
            T::KwNull => self.add(NullLiteral { literal }),
            _ => self.add(IntegerLiteral { literal }),
        })
    }

    fn symbol(&mut self) -> Result<NodeId> {
        let pound_sign = self.bump();
        let mut components = Vec::new();
        if super::kinds::is_definable_operator(self.kind()) || self.at(TokenKind::KwVoid) {
            components.push(self.bump());
        } else {
            components.push(self.declared_name()?);
            while self.eat(TokenKind::Period).is_some() {
                components.push(self.declared_name()?);
            }
        }
        let components = self.ast.token_list(&components);
        Ok(self.add(SymbolLiteral {
            pound_sign,
            components,
        }))
    }

    pub(super) fn strings(&mut self) -> Result<NodeId> {
        self.with_functions(true, |parser| {
            let first = parser.string()?;
            if !parser.at(TokenKind::String) {
                return Ok(first);
            }
            let mark = parser.mark();
            parser.stack.push(first);
            while parser.at(TokenKind::String) {
                let string = parser.string()?;
                parser.stack.push(string);
            }
            let strings = parser.finish_list(mark);
            Ok(parser.add(AdjacentStrings { strings }))
        })
    }

    fn string(&mut self) -> Result<NodeId> {
        let first = self.expect(TokenKind::String)?;
        let mark = self.mark();
        while matches!(
            self.kind(),
            TokenKind::InterpolationIdentifier | TokenKind::InterpolationExpression
        ) {
            let left_bracket = self.bump();
            if self.mark() == mark {
                let part = self.add(InterpolationString { contents: first });
                self.stack.push(part);
            }
            let (expression, right_bracket) =
                if self.kind_of(left_bracket) == TokenKind::InterpolationExpression {
                    let expression = self.expression()?;
                    (expression, Some(self.expect(TokenKind::CloseBrace)?))
                } else if self.at(TokenKind::KwThis) {
                    let this_keyword = self.bump();
                    (self.add(ThisExpression { this_keyword }), None)
                } else {
                    (self.expression_name()?, None)
                };
            let interpolation = self.add(InterpolationExpression {
                left_bracket,
                expression,
                right_bracket,
            });
            self.stack.push(interpolation);
            let contents = self.expect(TokenKind::String)?;
            let part = self.add(InterpolationString { contents });
            self.stack.push(part);
        }
        if self.mark() == mark {
            return Ok(self.add(SimpleStringLiteral { literal: first }));
        }
        let elements = self.finish_list(mark);
        Ok(self.add(StringInterpolation { elements }))
    }

    pub(super) fn parenthesized_or_function(&mut self, constant: Constant) -> Result<NodeId> {
        if self.functions_allowed {
            let after = self.after_group(self.cursor);
            let kind = self.kind_of(after);
            let mistyped_modifier = (kind == TokenKind::Identifier || kind.is_keyword())
                && matches!(
                    self.kind_after(after),
                    TokenKind::Arrow | TokenKind::OpenBrace
                );
            if self.looks_like_function_body_after(self.cursor) || mistyped_modifier {
                return self.function_expression(None);
            }
        }
        self.with_functions(true, |parser| {
            parser.parenthesized_or_record(None, constant)
        })
    }

    fn function_expression(&mut self, type_parameters: Option<NodeId>) -> Result<NodeId> {
        let parameters = Some(self.closure_parameters()?);
        let body = self.closure_body()?;
        Ok(self.add(FunctionExpression {
            type_parameters,
            parameters,
            body,
        }))
    }

    fn parenthesized_or_record(
        &mut self,
        const_keyword: Option<TokenId>,
        constant: Constant,
    ) -> Result<NodeId> {
        let left_parenthesis = self.expect(TokenKind::OpenParen)?;
        let mark = self.mark();
        let mut separated = false;
        while !self.at(TokenKind::CloseParen) {
            let element = if self.next_kind() == TokenKind::Colon {
                separated = true;
                let name = self.scoped_name()?;
                let colon = self.bump();
                let field_expression = self.expression()?;
                self.add(RecordLiteralNamedField {
                    name,
                    colon,
                    field_expression,
                })
            } else {
                self.expression()?
            };
            self.stack.push(element);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
            separated = true;
        }
        let right_parenthesis = self.expect(TokenKind::CloseParen)?;
        let count = self.mark() - mark;
        let record = separated || count == 0 || const_keyword.is_some();
        if !record && let Some(expression) = self.stack.pop() {
            self.check_value(expression)?;
            return Ok(self.add(ParenthesizedExpression {
                left_parenthesis,
                expression,
                right_parenthesis,
            }));
        }
        self.require(self.features.records, left_parenthesis, "records")?;
        if count == 1 && !separated {
            return self.fail_at(
                right_parenthesis,
                "a record literal with exactly one positional field requires a trailing comma",
            );
        }
        if count == 0 && constant != Constant::No {
            return self.fail_at(
                left_parenthesis,
                "the empty record literal is not supported as a constant pattern",
            );
        }
        let fields = self.finish_list(mark);
        Ok(self.add(RecordLiteral {
            const_keyword,
            left_parenthesis,
            fields,
            right_parenthesis,
        }))
    }

    pub(super) fn condition(&mut self, allow_case: bool) -> Result<Condition> {
        let left_parenthesis = self.expect(TokenKind::OpenParen)?;
        let expression = self.value()?;
        let mut case_clause = None;
        if allow_case
            && self.features.patterns
            && let Some(case_keyword) = self.eat(TokenKind::KwCase)
        {
            let guarded_pattern = self.guarded_pattern()?;
            case_clause = Some(self.add(CaseClause {
                case_keyword,
                guarded_pattern,
            }));
        }
        let right_parenthesis = self.expect(TokenKind::CloseParen)?;
        Ok(Condition {
            left_parenthesis,
            expression,
            case_clause,
            right_parenthesis,
        })
    }

    pub(super) fn assert_arguments(&mut self) -> Result<AssertArguments> {
        self.with_functions(true, |parser| {
            let left_parenthesis = parser.expect(TokenKind::OpenParen)?;
            let condition = parser.expression()?;
            let mut comma = parser.eat(TokenKind::Comma);
            let mut message = None;
            if parser.at(TokenKind::CloseParen) {
                comma = None;
            } else if comma.is_some() {
                message = Some(parser.expression()?);
                _ = parser.eat(TokenKind::Comma);
            }
            let right_parenthesis = parser.expect(TokenKind::CloseParen)?;
            Ok(AssertArguments {
                left_parenthesis,
                condition,
                comma,
                message,
                right_parenthesis,
            })
        })
    }

    pub(super) fn generic_literal(&mut self, const_keyword: Option<TokenId>) -> Result<NodeId> {
        let end = self.past_type_parameters(self.here());
        match self.kind_at(end) {
            TokenKind::OpenParen if const_keyword.is_none() => {
                let type_parameters = self.type_parameters(false)?;
                if !self.looks_like_function_body_after(self.cursor) {
                    let after = self.after_group(self.cursor);
                    return self.unexpected_at(after);
                }
                self.function_expression(type_parameters)
            }
            TokenKind::OpenBrace => {
                let type_arguments = Some(self.type_argument_list()?);
                self.set_or_map_literal(const_keyword, type_arguments)
            }
            TokenKind::OpenBracket | TokenKind::Index => {
                let type_arguments = Some(self.type_argument_list()?);
                self.list_literal(const_keyword, type_arguments)
            }
            _ => self.unexpected(),
        }
    }

    pub(super) fn list_literal(
        &mut self,
        const_keyword: Option<TokenId>,
        type_arguments: Option<NodeId>,
    ) -> Result<NodeId> {
        if self.at(TokenKind::Index) {
            self.split_brackets();
        }
        let left_bracket = self.expect(TokenKind::OpenBracket)?;
        let mark = self.mark();
        self.elements(TokenKind::CloseBracket)?;
        let right_bracket = self.expect(TokenKind::CloseBracket)?;
        let elements = self.finish_list(mark);
        Ok(self.add(ListLiteral {
            const_keyword,
            type_arguments,
            left_bracket,
            elements,
            right_bracket,
        }))
    }

    pub(super) fn set_or_map_literal(
        &mut self,
        const_keyword: Option<TokenId>,
        type_arguments: Option<NodeId>,
    ) -> Result<NodeId> {
        let left_bracket = self.expect(TokenKind::OpenBrace)?;
        let mark = self.mark();
        self.elements(TokenKind::CloseBrace)?;
        let right_bracket = self.expect(TokenKind::CloseBrace)?;
        let elements = self.finish_list(mark);
        Ok(self.add(SetOrMapLiteral {
            const_keyword,
            type_arguments,
            left_bracket,
            elements,
            right_bracket,
        }))
    }

    fn elements(&mut self, close: TokenKind) -> Result<()> {
        let entries = close == TokenKind::CloseBrace;
        self.with_functions(true, |parser| {
            while !parser.at(close) {
                let element = parser.element(entries)?;
                parser.stack.push(element);
                if parser.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
            Ok(())
        })
    }

    fn null_aware_question(&mut self) -> Result<Option<TokenId>> {
        if self.at(TokenKind::QuestionPeriod) {
            _ = self.split(self.cursor, 1, TokenKind::Question, TokenKind::Period);
        }
        if !self.at(TokenKind::Question) {
            return Ok(None);
        }
        self.require(
            self.features.null_aware_elements,
            self.cursor,
            "null-aware-elements",
        )?;
        Ok(Some(self.bump()))
    }

    fn element(&mut self, entries: bool) -> Result<NodeId> {
        self.nested(|parser| match parser.kind() {
            TokenKind::KwIf => parser.if_element(entries),
            TokenKind::KwFor => parser.for_element(entries),
            TokenKind::KwAwait if parser.next_kind() == TokenKind::KwFor => {
                parser.for_element(entries)
            }
            TokenKind::PeriodPeriodPeriod | TokenKind::PeriodPeriodPeriodQuestion => {
                let spread_operator = parser.bump();
                let expression = parser.expression()?;
                Ok(parser.add(SpreadElement {
                    spread_operator,
                    expression,
                }))
            }
            _ => parser.plain_element(entries),
        })
    }

    fn plain_element(&mut self, entries: bool) -> Result<NodeId> {
        let question = self.null_aware_question()?;
        let value = self.expression()?;
        if entries && let Some(separator) = self.eat(TokenKind::Colon) {
            let value_question = self.null_aware_question()?;
            let entry_value = self.expression()?;
            return Ok(self.add(MapLiteralEntry {
                key_question: question,
                key: value,
                separator,
                value_question,
                value: entry_value,
            }));
        }
        Ok(match question {
            Some(question) => self.add(NullAwareElement { question, value }),
            None => value,
        })
    }

    fn if_element(&mut self, entries: bool) -> Result<NodeId> {
        let if_keyword = self.bump();
        let condition = self.condition(true)?;
        let then_element = self.element(entries)?;
        let else_keyword = self.eat(TokenKind::KwElse);
        let else_element = match else_keyword {
            Some(_) => Some(self.element(entries)?),
            None => None,
        };
        Ok(self.add(IfElement {
            if_keyword,
            left_parenthesis: condition.left_parenthesis,
            expression: condition.expression,
            case_clause: condition.case_clause,
            right_parenthesis: condition.right_parenthesis,
            then_element,
            else_keyword,
            else_element,
        }))
    }

    fn for_element(&mut self, entries: bool) -> Result<NodeId> {
        let await_keyword = self.eat(TokenKind::KwAwait);
        let for_keyword = self.bump();
        let left_parenthesis = self.expect(TokenKind::OpenParen)?;
        let for_loop_parts = self.for_loop_parts(await_keyword.is_some())?;
        let right_parenthesis = self.expect(TokenKind::CloseParen)?;
        let body = self.element(entries)?;
        Ok(self.add(ForElement {
            await_keyword,
            for_keyword,
            left_parenthesis,
            for_loop_parts,
            right_parenthesis,
            body,
        }))
    }

    pub(super) fn constructor_reference(&mut self) -> Result<NodeId> {
        let mut name = self.scoped_name()?;
        let mut import_prefix = None;
        if self.at(TokenKind::Period) {
            let period = self.bump();
            import_prefix = Some(self.add(ImportPrefixReference { name, period }));
            let node = self.constructor_name()?;
            name = self.first_token_of(node);
        }
        let type_arguments = self.type_arguments()?;
        let ty = self.add(NamedType {
            import_prefix,
            name,
            type_arguments,
            question: None,
        });
        let period = self.eat(TokenKind::Period);
        let name = match period {
            Some(_) => Some(self.constructor_name()?),
            None => None,
        };
        Ok(self.add(ConstructorName { ty, period, name }))
    }

    fn first_token_of(&self, identifier: NodeId) -> TokenId {
        match self.ast.node(identifier) {
            crate::ast::Node::SimpleIdentifier(node) => node.token,
            _ => self.cursor,
        }
    }

    pub(super) fn new_expression(&mut self) -> Result<NodeId> {
        let keyword = self.bump();
        self.creation(Some(keyword))
    }

    pub(super) fn creation(&mut self, keyword: Option<TokenId>) -> Result<NodeId> {
        let constructor_name = self.constructor_reference()?;
        let argument_list = self.arguments()?;
        Ok(self.add(InstanceCreationExpression {
            keyword,
            constructor_name,
            argument_list,
        }))
    }

    pub(super) fn const_expression(&mut self) -> Result<NodeId> {
        match self.next_kind() {
            TokenKind::OpenBracket | TokenKind::Index => {
                let const_keyword = Some(self.bump());
                self.list_literal(const_keyword, None)
            }
            TokenKind::OpenBrace => {
                let const_keyword = Some(self.bump());
                self.set_or_map_literal(const_keyword, None)
            }
            TokenKind::OpenParen => {
                let const_keyword = Some(self.bump());
                self.parenthesized_or_record(const_keyword, Constant::No)
            }
            TokenKind::Lt => {
                let const_keyword = Some(self.bump());
                self.generic_literal(const_keyword)
            }
            kind if is_identifier(kind) => self.new_expression(),
            _ => {
                _ = self.bump();
                self.unexpected()
            }
        }
    }

    pub(super) fn switch_expression(&mut self) -> Result<NodeId> {
        let switch_keyword = self.bump();
        self.with_functions(true, |parser| {
            let condition = parser.condition(false)?;
            let left_bracket = parser.expect(TokenKind::OpenBrace)?;
            let mark = parser.mark();
            while !parser.at(TokenKind::CloseBrace) {
                parser.functions_allowed = false;
                let guarded_pattern = parser.guarded_pattern()?;
                let arrow = parser.expect(TokenKind::Arrow)?;
                parser.functions_allowed = true;
                let expression = parser.expression()?;
                let case = parser.add(SwitchExpressionCase {
                    guarded_pattern,
                    arrow,
                    expression,
                });
                parser.stack.push(case);
                if parser.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
            let right_bracket = parser.expect(TokenKind::CloseBrace)?;
            let cases = parser.finish_list(mark);
            Ok(parser.add(SwitchExpression {
                switch_keyword,
                left_parenthesis: condition.left_parenthesis,
                expression: condition.expression,
                right_parenthesis: condition.right_parenthesis,
                left_bracket,
                cases,
                right_bracket,
            }))
        })
    }
}
