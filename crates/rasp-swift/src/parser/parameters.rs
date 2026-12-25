use super::look::Look;
use super::{PResult, Parser};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

pub(super) const SIMPLE_TYPE_SPECIFIERS: [Keyword; 8] = [
    Keyword::Inout,
    Keyword::UuShared,
    Keyword::UuOwned,
    Keyword::Isolated,
    Keyword::UConst,
    Keyword::Borrowing,
    Keyword::Consuming,
    Keyword::Sending,
];

const PARAMETER_MODIFIERS: [Keyword; 2] = [Keyword::UConst, Keyword::Isolated];

impl<'a> Parser<'a> {
    fn parse_parameter_names(&mut self) -> PResult<(Option<Raw<'a>>, Option<Raw<'a>>)> {
        let first_name = self.parse_argument_label_if_present()?;
        let second_name = self.parse_argument_label_if_present()?;
        Ok((first_name, second_name))
    }

    fn parse_argument_label_if_present(&mut self) -> PResult<Option<Raw<'a>>> {
        if self.at_argument_label(true) {
            self.parse_argument_label().map(Some)
        } else {
            Ok(None)
        }
    }

    pub(super) fn parse_function_parameter(&mut self) -> PResult<Raw<'a>> {
        let attributes = self.parse_attribute_list()?;
        let modifiers = self.parse_parameter_modifiers(false);
        self.reject_misplaced_specifiers()?;
        if self.at_unnamed_parameter_type() {
            return self.expected("parameter name and ':'");
        }
        let (first_name, second_name) = self.parse_parameter_names()?;
        let Some(first_name) = first_name else {
            return self.expected("parameter name");
        };
        let colon = self.expect(TokenKind::Colon, "':' in parameter")?;
        let parameter_type = self.parse_type()?;
        let ellipsis = self.consume_if_contextual_punctuator("...", Some(TokenKind::Ellipsis));
        let default_value = self.parse_default_value_if_present()?;
        let trailing_comma = self.consume_if(TokenKind::Comma);
        Ok(self.layout(
            SyntaxKind::FunctionParameter,
            &[
                Some(attributes),
                Some(modifiers),
                Some(first_name),
                second_name,
                Some(colon),
                Some(parameter_type),
                ellipsis,
                default_value,
                trailing_comma,
            ],
        ))
    }

    fn parse_default_value_if_present(&mut self) -> PResult<Option<Raw<'a>>> {
        if self.at(TokenKind::Equal) || self.at_contextual_punctuator("==") {
            self.parse_initializer_clause().map(Some)
        } else {
            Ok(None)
        }
    }

    pub(super) fn parse_closure_parameter(&mut self) -> PResult<Raw<'a>> {
        let attributes = self.parse_attribute_list()?;
        let modifiers = self.parse_parameter_modifiers(true);
        self.reject_misplaced_specifiers()?;
        let (first_name, second_name) = self.parse_parameter_names()?;
        let Some(first_name) = first_name else {
            return self.expected("parameter name");
        };
        let colon = self.consume_if(TokenKind::Colon);
        let parameter_type = match (colon, self.lookahead().can_parse_type()) {
            (Some(_), true) => Some(self.parse_type()?),
            (Some(_), false) => return self.expected("type in parameter"),
            (None, true) => return self.expected("':' in parameter"),
            (None, false) => None,
        };
        let ellipsis = self.consume_if_contextual_punctuator("...", Some(TokenKind::Ellipsis));
        let trailing_comma = self.consume_if(TokenKind::Comma);
        Ok(self.layout(
            SyntaxKind::ClosureParameter,
            &[
                Some(attributes),
                Some(modifiers),
                Some(first_name),
                second_name,
                colon,
                parameter_type,
                ellipsis,
                trailing_comma,
            ],
        ))
    }

    pub(super) fn parse_enum_case_parameter(&mut self) -> PResult<Raw<'a>> {
        let modifiers = self.parse_parameter_modifiers(false);
        self.reject_misplaced_specifiers()?;
        let (names, colon) = if self.starts_parameter_name(false, false) {
            let names = self.parse_parameter_names()?;
            (
                names,
                Some(self.expect(TokenKind::Colon, "':' in parameter")?),
            )
        } else {
            ((None, None), None)
        };
        let parameter_type = self.parse_type()?;
        let default_value = self.parse_default_value_if_present()?;
        let trailing_comma = self.consume_if(TokenKind::Comma);
        Ok(self.layout(
            SyntaxKind::EnumCaseParameter,
            &[
                Some(modifiers),
                names.0,
                names.1,
                colon,
                Some(parameter_type),
                default_value,
                trailing_comma,
            ],
        ))
    }

    pub(super) fn parse_parameter_modifiers(&mut self, is_closure: bool) -> Raw<'a> {
        let mut elements = Vec::new();
        while let Some(modifier) = self.find(PARAMETER_MODIFIERS)
            && !self.starts_parameter_name(is_closure, false)
        {
            let name = self.eat(modifier);
            elements.push(self.layout(SyntaxKind::DeclModifier, &[Some(name), None]));
        }
        self.collection(SyntaxKind::DeclModifierList, &elements)
    }

    fn reject_misplaced_specifiers(&self) -> PResult<()> {
        if self.at_misplaced_specifier() {
            return self.error("specifier must be placed before the parameter type");
        }
        Ok(())
    }

    pub(super) fn parse_parameter_clause(
        &mut self,
        clause_kind: SyntaxKind,
        list_kind: SyntaxKind,
        mut parse_parameter: impl FnMut(&mut Self) -> PResult<Raw<'a>>,
    ) -> PResult<Raw<'a>> {
        let left_paren = self.expect(TokenKind::LeftParen, "'(' to start parameter clause")?;
        let mut elements = Vec::new();
        let mut keep_going = true;
        while keep_going && !self.at([TokenKind::EndOfFile, TokenKind::RightParen]) {
            let parameter = parse_parameter(self)?;
            keep_going = parameter.children().last().is_some_and(Option::is_some);
            elements.push(parameter);
        }
        let right_paren = self.expect(TokenKind::RightParen, "')' to end parameter clause")?;
        let parameters = self.collection(list_kind, &elements);
        Ok(self.layout(
            clause_kind,
            &[Some(left_paren), Some(parameters), Some(right_paren)],
        ))
    }
}

impl Look<'_> {
    fn at_unnamed_parameter_type(&self) -> bool {
        let mut lookahead = self.lookahead();
        self.current
            .text()
            .starts_with(|first: char| first.is_ascii_uppercase())
            && lookahead.can_parse_type()
            && lookahead.at([TokenKind::Comma, TokenKind::RightParen])
    }

    fn at_misplaced_specifier(&self) -> bool {
        !self.starts_parameter_name(false, false)
            && self.can_have_parameter_specifier()
            && self.at(SIMPLE_TYPE_SPECIFIERS)
    }
}
