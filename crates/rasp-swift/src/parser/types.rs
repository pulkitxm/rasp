use super::attributes::AttributeArgumentMode;
use super::expressions::{ExprFlavor, PatternContext};
use super::look_skip::TYPE_ATTRIBUTES;
use super::parameters::SIMPLE_TYPE_SPECIFIERS;
use super::{PResult, Parser, TokenSpec, has_trailing_trivia};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

const OPTIONAL_MARKS: [TokenKind; 2] = [TokenKind::PostfixQuestionMark, TokenKind::ExclamationMark];

struct TypeModifiers<'a> {
    specifiers: Raw<'a>,
    attributes: Raw<'a>,
    late_specifiers: Raw<'a>,
}

impl<'a> Parser<'a> {
    pub fn parse_type(&mut self) -> PResult<Raw<'a>> {
        let Some(repeat_keyword) = self.consume_if(Keyword::Repeat) else {
            return self.parse_type_scalar();
        };
        let repetition_pattern = self.parse_type_scalar()?;
        Ok(self.layout(
            SyntaxKind::PackExpansionType,
            &[Some(repeat_keyword), Some(repetition_pattern)],
        ))
    }

    pub(super) fn parse_type_scalar(&mut self) -> PResult<Raw<'a>> {
        self.deeper(|parser| parser.parse_type_scalar_inside())
    }

    fn parse_type_scalar_inside(&mut self) -> PResult<Raw<'a>> {
        let modifiers = self.parse_type_attribute_list()?;
        let mut base = self.parse_simple_or_composition_type()?;
        if self.lookahead().can_parse_function_type_arrow() {
            base = self.parse_function_type_after_parameters(base)?;
        }
        Ok(match modifiers {
            Some(modifiers) => self.layout(
                SyntaxKind::AttributedType,
                &[
                    Some(modifiers.specifiers),
                    Some(modifiers.attributes),
                    Some(modifiers.late_specifiers),
                    Some(base),
                ],
            ),
            None => base,
        })
    }

    fn parse_function_type_after_parameters(&mut self, input: Raw<'a>) -> PResult<Raw<'a>> {
        if input.kind != SyntaxKind::TupleType {
            return self.error("the parameters of a function type need parentheses");
        }
        let effect_specifiers = self.parse_type_effect_specifiers()?;
        let return_clause = self.parse_function_return_clause(false)?;
        let &[left_paren, elements, right_paren] = input.children() else {
            unreachable!("a tuple type has three children")
        };
        Ok(self.layout(
            SyntaxKind::FunctionType,
            &[
                left_paren,
                elements,
                right_paren,
                effect_specifiers,
                Some(return_clause),
            ],
        ))
    }

    pub(super) fn parse_simple_or_composition_type(&mut self) -> PResult<Raw<'a>> {
        if let Some(each_keyword) = self.consume_if(Keyword::Each) {
            let pack = self.parse_simple_type(true, true)?;
            return Ok(self.layout(
                SyntaxKind::PackElementType,
                &[Some(each_keyword), Some(pack)],
            ));
        }
        let some_or_any = self.consume_if([Keyword::Some, Keyword::Any]);
        let is_constraint = some_or_any.is_some();
        let mut base = self.parse_simple_type(true, !is_constraint)?;
        if self.at_contextual_punctuator("&") {
            base = self.parse_composition_type(base, is_constraint)?;
        }
        if let Some(some_or_any) = some_or_any {
            base = self.parse_constrained_type(some_or_any, base)?;
        }
        if self.at_contextual_punctuator("&") {
            base = self.parse_composition_type(base, false)?;
        }
        Ok(base)
    }

    fn parse_constrained_type(
        &mut self,
        some_or_any: Raw<'a>,
        constraint: Raw<'a>,
    ) -> PResult<Raw<'a>> {
        if constraint.kind == SyntaxKind::CompositionType && self.at(OPTIONAL_MARKS) {
            return self.error("an optional composition type needs parentheses");
        }
        let constrained = self.layout(
            SyntaxKind::SomeOrAnyType,
            &[Some(some_or_any), Some(constraint)],
        );
        Ok(self.wrap_while_consuming_optional_sugar(constrained))
    }

    fn parse_composition_type(&mut self, first: Raw<'a>, is_constraint: bool) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        let mut element = first;
        loop {
            let ampersand = self.consume_if_contextual_punctuator("&", None);
            elements.push(self.layout(
                SyntaxKind::CompositionTypeElement,
                &[Some(element), ampersand],
            ));
            if ampersand.is_none() {
                break;
            }
            element = self.parse_simple_type(true, !is_constraint)?;
            if is_constraint && self.optional_sugar_binds_to_element() {
                element = self.wrap_while_consuming_optional_sugar(element);
            }
        }
        let elements = self.collection(SyntaxKind::CompositionTypeElementList, &elements);
        Ok(self.layout(SyntaxKind::CompositionType, &[Some(elements)]))
    }

    fn optional_sugar_binds_to_element(&self) -> bool {
        let mut lookahead = self.lookahead();
        lookahead.skip_any_sequence(OPTIONAL_MARKS) > 0
            && (lookahead.at_contextual_punctuator("&") || lookahead.at(TokenKind::Period))
    }

    fn wrap_while_consuming_optional_sugar(&mut self, base: Raw<'a>) -> Raw<'a> {
        let mut base = base;
        while self.at(OPTIONAL_MARKS) {
            base = self.parse_optional_sugar(base);
        }
        base
    }

    fn parse_optional_sugar(&mut self, wrapped_type: Raw<'a>) -> Raw<'a> {
        let kind = if self.at(TokenKind::PostfixQuestionMark) {
            SyntaxKind::OptionalType
        } else {
            SyntaxKind::ImplicitlyUnwrappedOptionalType
        };
        let mark = self.consume_any_token();
        self.layout(kind, &[Some(wrapped_type), Some(mark)])
    }

    pub(super) fn parse_attribute_name(&mut self) -> PResult<Raw<'a>> {
        self.parse_simple_type(true, false)
    }

    pub(super) fn parse_simple_type(
        &mut self,
        allow_member_types: bool,
        allow_trailing_optional: bool,
    ) -> PResult<Raw<'a>> {
        let tilde = self.consume_if_contextual_punctuator("~", Some(TokenKind::PrefixOperator));
        let base_type =
            self.parse_unsuppressed_simple_type(allow_member_types, allow_trailing_optional)?;
        Ok(match tilde {
            Some(tilde) => self.layout(SyntaxKind::SuppressedType, &[Some(tilde), Some(base_type)]),
            None => base_type,
        })
    }

    fn parse_unsuppressed_simple_type(
        &mut self,
        allow_member_types: bool,
        allow_trailing_optional: bool,
    ) -> PResult<Raw<'a>> {
        let mut base = self.parse_type_base()?;
        loop {
            if self.at(TokenKind::Period)
                && (allow_member_types || self.peek_at([Keyword::CapType, Keyword::CapProtocol]))
            {
                base = self.parse_member_or_metatype(base)?;
            } else if self.at(OPTIONAL_MARKS)
                && (allow_trailing_optional || self.peek_at(TokenKind::Period))
            {
                base = self.parse_optional_sugar(base);
            } else {
                return Ok(base);
            }
        }
    }

    fn parse_type_base(&mut self) -> PResult<Raw<'a>> {
        if self.is_at_module_selector() {
            return self.parse_type_identifier();
        }
        match self.current.kind {
            TokenKind::LeftParen => self.parse_tuple_type_body(),
            TokenKind::LeftSquare => self.parse_collection_type(),
            TokenKind::Wildcard => {
                let name = self.consume_any_token();
                Ok(self.layout(SyntaxKind::IdentifierType, &[None, Some(name), None]))
            }
            _ if self.at((TokenKind::Identifier, [Keyword::CapSelf, Keyword::CapAny])) => {
                self.parse_type_identifier()
            }
            _ => self.expected("type"),
        }
    }

    fn parse_member_or_metatype(&mut self, base: Raw<'a>) -> PResult<Raw<'a>> {
        let period = self.consume_member_period(Some(base))?;
        if !self.is_at_module_selector()
            && let Some(specifier) = self.consume_if([Keyword::CapType, Keyword::CapProtocol])
        {
            return Ok(self.layout(
                SyntaxKind::MetatypeType,
                &[Some(base), Some(period), Some(specifier)],
            ));
        }
        self.parse_member_type(base, period)
    }

    pub(super) fn parse_member_type(&mut self, base: Raw<'a>, period: Raw<'a>) -> PResult<Raw<'a>> {
        let module_selector = self.parse_module_selector_if_present()?;
        let name = self.parse_member_type_name(module_selector.is_some())?;
        let generics = self.parse_generic_arguments_if_present()?;
        Ok(self.layout(
            SyntaxKind::MemberType,
            &[
                Some(base),
                Some(period),
                module_selector,
                Some(name),
                generics,
            ],
        ))
    }

    fn parse_member_type_name(&mut self, has_module_selector: bool) -> PResult<Raw<'a>> {
        if !has_module_selector && let Some(name) = self.consume_if(Keyword::SelfKw) {
            return Ok(name);
        }
        self.expect_identifier(false, true)
    }

    pub(super) fn parse_type_identifier(&mut self) -> PResult<Raw<'a>> {
        let module_selector = self.parse_module_selector_if_present()?;
        if module_selector.is_none() && self.at(Keyword::CapAny) {
            return self.parse_any_type();
        }
        let name = if module_selector.is_none() {
            self.expect(
                (TokenKind::Identifier, Keyword::CapSelf, TokenKind::Wildcard),
                "type name",
            )?
        } else {
            self.expect_identifier(false, true)?
        };
        let generics = self.parse_generic_arguments_if_present()?;
        Ok(self.layout(
            SyntaxKind::IdentifierType,
            &[module_selector, Some(name), generics],
        ))
    }

    pub(super) fn parse_any_type(&mut self) -> PResult<Raw<'a>> {
        let name = self.expect(Keyword::CapAny, "'Any'")?;
        Ok(self.layout(SyntaxKind::IdentifierType, &[None, Some(name), None]))
    }

    fn parse_generic_arguments_if_present(&mut self) -> PResult<Option<Raw<'a>>> {
        if self.at_prefix("<") {
            self.parse_generic_arguments().map(Some)
        } else {
            Ok(None)
        }
    }

    pub(super) fn parse_generic_arguments(&mut self) -> PResult<Raw<'a>> {
        let left_angle = self.expect_prefix("<", TokenKind::LeftAngle)?;
        let mut arguments = Vec::new();
        let mut keep_going = true;
        while keep_going && !self.at_prefix(">") {
            let argument = self.parse_generic_argument_type()?;
            let trailing_comma = self.consume_if(TokenKind::Comma);
            keep_going = trailing_comma.is_some();
            arguments.push(self.layout(
                SyntaxKind::GenericArgument,
                &[Some(argument), trailing_comma],
            ));
        }
        let right_angle = self.expect_prefix(">", TokenKind::RightAngle)?;
        let arguments = self.collection(SyntaxKind::GenericArgumentList, &arguments);
        Ok(self.layout(
            SyntaxKind::GenericArgumentClause,
            &[Some(left_angle), Some(arguments), Some(right_angle)],
        ))
    }

    fn parse_generic_argument_type(&mut self) -> PResult<Raw<'a>> {
        if self.lookahead().can_parse_value_generic_argument() {
            Ok(self.parse_generic_value_literal())
        } else {
            self.parse_type()
        }
    }

    pub(super) fn parse_generic_value_literal(&mut self) -> Raw<'a> {
        let minus_sign =
            self.consume_if_contextual_punctuator("-", Some(TokenKind::PrefixOperator));
        let literal = self.consume_any_token();
        let literal = self.layout(SyntaxKind::IntegerLiteralExpr, &[Some(literal)]);
        match minus_sign {
            Some(minus_sign) => self.layout(
                SyntaxKind::PrefixOperatorExpr,
                &[Some(minus_sign), Some(literal)],
            ),
            None => literal,
        }
    }

    pub(super) fn parse_tuple_type_body(&mut self) -> PResult<Raw<'a>> {
        self.check_nesting()?;
        let left_paren = self.expect(TokenKind::LeftParen, "'(' to start tuple type")?;
        let mut elements = Vec::new();
        let mut keep_going = true;
        while keep_going && !self.at([TokenKind::EndOfFile, TokenKind::RightParen]) {
            let [first_name, second_name, colon] = self.parse_tuple_type_labels()?;
            let element_type = self.parse_type()?;
            let ellipsis = self.consume_if_contextual_punctuator("...", Some(TokenKind::Ellipsis));
            let trailing_comma = self.consume_if(TokenKind::Comma);
            keep_going = trailing_comma.is_some();
            elements.push(self.layout(
                SyntaxKind::TupleTypeElement,
                &[
                    None,
                    first_name,
                    second_name,
                    colon,
                    Some(element_type),
                    ellipsis,
                    trailing_comma,
                ],
            ));
        }
        let right_paren = self.expect(TokenKind::RightParen, "')' to end tuple type")?;
        let elements = self.collection(SyntaxKind::TupleTypeElementList, &elements);
        Ok(self.layout(
            SyntaxKind::TupleType,
            &[Some(left_paren), Some(elements), Some(right_paren)],
        ))
    }

    fn parse_tuple_type_labels(&mut self) -> PResult<[Option<Raw<'a>>; 3]> {
        if !self.starts_parameter_name(false, true) {
            return Ok([None; 3]);
        }
        if self.can_have_parameter_specifier() && self.at(SIMPLE_TYPE_SPECIFIERS) {
            return self.error("specifier must be placed before the type");
        }
        let first_name = self.parse_argument_label()?;
        if let Some(colon) = self.consume_if(TokenKind::Colon) {
            return Ok([Some(first_name), None, Some(colon)]);
        }
        if self.at_argument_label(true) && self.peek_at(TokenKind::Colon) {
            let second_name = self.parse_argument_label()?;
            let colon = self.expect(TokenKind::Colon, "':' in tuple type")?;
            return Ok([Some(first_name), Some(second_name), Some(colon)]);
        }
        self.expected("':' in tuple type")
    }

    pub(super) fn is_at_start_of_inline_array_type_body(&self) -> bool {
        self.lookahead().can_parse_start_of_inline_array_type_body()
    }

    pub(super) fn parse_collection_type(&mut self) -> PResult<Raw<'a>> {
        self.check_nesting()?;
        let left_square = self.expect(TokenKind::LeftSquare, "'['")?;
        if self.is_at_start_of_inline_array_type_body() {
            return self.parse_inline_array_type(left_square);
        }
        let first_type = self.parse_type()?;
        if let Some(colon) = self.consume_if(TokenKind::Colon) {
            let second_type = self.parse_type()?;
            let right_square = self.expect(TokenKind::RightSquare, "']' to end dictionary type")?;
            return Ok(self.layout(
                SyntaxKind::DictionaryType,
                &[
                    Some(left_square),
                    Some(first_type),
                    Some(colon),
                    Some(second_type),
                    Some(right_square),
                ],
            ));
        }
        let right_square = self.expect(TokenKind::RightSquare, "']' to end array type")?;
        Ok(self.layout(
            SyntaxKind::ArrayType,
            &[Some(left_square), Some(first_type), Some(right_square)],
        ))
    }

    pub(super) fn parse_inline_array_type(&mut self, left_square: Raw<'a>) -> PResult<Raw<'a>> {
        let count = self.parse_generic_argument_type()?;
        let separator = self.expect(TokenSpec::from(Keyword::Of).on_same_line(), "'of'")?;
        let element = self.parse_generic_argument_type()?;
        let right_square = self.expect(TokenKind::RightSquare, "']' to end inline array type")?;
        let [count, element] = [count, element]
            .map(|argument| self.layout(SyntaxKind::GenericArgument, &[Some(argument), None]));
        Ok(self.layout(
            SyntaxKind::InlineArrayType,
            &[
                Some(left_square),
                Some(count),
                Some(separator),
                Some(element),
                Some(right_square),
            ],
        ))
    }

    fn parse_nonisolated_type_specifier(&mut self) -> PResult<Raw<'a>> {
        let nonisolated_keyword = self.expect(Keyword::Nonisolated, "'nonisolated'")?;
        let argument =
            if self.at_attribute_or_specifier_argument(has_trailing_trivia(nonisolated_keyword)) {
                Some(self.parse_nonisolated_specifier_argument()?)
            } else if self.lookahead().can_parse_type_identifier(false) {
                None
            } else {
                return self.expected("'(nonsending)' after 'nonisolated'");
            };
        Ok(self.layout(
            SyntaxKind::NonisolatedTypeSpecifier,
            &[Some(nonisolated_keyword), argument],
        ))
    }

    fn parse_nonisolated_specifier_argument(&mut self) -> PResult<Raw<'a>> {
        let left_paren = self.expect(TokenKind::LeftParen, "'('")?;
        let nonsending_keyword = self.expect(Keyword::Nonsending, "'nonsending'")?;
        let right_paren = self.expect(TokenKind::RightParen, "')'")?;
        Ok(self.layout(
            SyntaxKind::NonisolatedSpecifierArgument,
            &[
                Some(left_paren),
                Some(nonsending_keyword),
                Some(right_paren),
            ],
        ))
    }

    fn at_nonisolated_type_specifier(&self) -> bool {
        self.at(Keyword::Nonisolated)
            && self.can_have_parameter_specifier()
            && !(self.peek_at(TokenKind::LeftParen) && self.peek().is_at_start_of_line)
    }

    fn parse_type_specifiers(&mut self) -> PResult<Vec<Raw<'a>>> {
        let mut specifiers = Vec::new();
        while self.can_have_parameter_specifier() {
            if let Some(specifier) = self.consume_if(SIMPLE_TYPE_SPECIFIERS) {
                specifiers.push(self.layout(SyntaxKind::SimpleTypeSpecifier, &[Some(specifier)]));
            } else if self.at_nonisolated_type_specifier() {
                specifiers.push(self.parse_nonisolated_type_specifier()?);
            } else {
                break;
            }
        }
        Ok(specifiers)
    }

    fn parse_type_attribute_list(&mut self) -> PResult<Option<TypeModifiers<'a>>> {
        let specifiers = self.parse_type_specifiers()?;
        let mut attributes = Vec::new();
        while self.at(TokenKind::AtSign) {
            attributes.push(self.parse_type_attribute()?);
        }
        let mut late_specifiers = Vec::new();
        if self.at_nonisolated_type_specifier() {
            late_specifiers.push(self.parse_nonisolated_type_specifier()?);
        }
        if specifiers.is_empty() && attributes.is_empty() && late_specifiers.is_empty() {
            return Ok(None);
        }
        Ok(Some(TypeModifiers {
            specifiers: self.collection(SyntaxKind::TypeSpecifierList, &specifiers),
            attributes: self.collection(SyntaxKind::AttributeList, &attributes),
            late_specifiers: self.collection(SyntaxKind::TypeSpecifierList, &late_specifiers),
        }))
    }

    fn parse_type_attribute(&mut self) -> PResult<Raw<'a>> {
        let builtin = self.unless_peek_module_selector(|look| {
            look.peek()
                .keyword
                .filter(|_| look.peek_at(TYPE_ATTRIBUTES))
        });
        match builtin {
            Some(Keyword::Differentiable) => self.parse_differentiable_attribute(),
            Some(Keyword::Isolated) => self
                .parse_attribute_with(AttributeArgumentMode::Required, |parser| {
                    parser.parse_isolated_attribute_arguments()
                }),
            Some(Keyword::Convention | Keyword::UOpaqueReturnTypeOf) | None => self
                .parse_attribute_with(AttributeArgumentMode::CustomAttribute, |parser| {
                    let arguments = parser.parse_argument_list_elements(
                        PatternContext::None,
                        ExprFlavor::Basic,
                        true,
                    )?;
                    Ok(parser.collection(SyntaxKind::LabeledExprList, &arguments))
                }),
            Some(_) => self.parse_attribute_without_arguments(),
        }
    }

    fn parse_attribute_without_arguments(&mut self) -> PResult<Raw<'a>> {
        let at_sign = self.expect(TokenKind::AtSign, "'@' in attribute")?;
        let attribute_name = self.parse_type()?;
        Ok(self.layout(
            SyntaxKind::Attribute,
            &[Some(at_sign), Some(attribute_name), None, None, None],
        ))
    }

    pub(super) fn parse_result_type(&mut self) -> PResult<Raw<'a>> {
        if self.at_prefix("<") && !self.current.is_editor_placeholder() {
            let generics = self.parse_generic_parameters()?;
            let base_type = self.parse_type()?;
            return Ok(self.layout(
                SyntaxKind::NamedOpaqueReturnType,
                &[Some(generics), Some(base_type)],
            ));
        }
        let mut result = self.parse_type()?;
        if self.at(TokenSpec::from(TokenKind::RightSquare).on_same_line()) {
            return self.error("unexpected ']' after type");
        }
        if self.at(TokenSpec::from(TokenKind::Colon).on_same_line()) {
            let mut lookahead = self.lookahead();
            lookahead.skip_token();
            if lookahead.can_parse_simple_type() {
                return self.error("unexpected ':' after type");
            }
            return Ok(result);
        }
        while self.at(OPTIONAL_MARKS.map(|mark| TokenSpec::from(mark).on_same_line())) {
            result = self.parse_optional_sugar(result);
        }
        Ok(result)
    }
}
