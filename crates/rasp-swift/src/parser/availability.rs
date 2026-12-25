use super::look::LoopProgress;
use super::{PResult, Parser, TokenSpec};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

fn is_decimal(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}

impl<'a> Parser<'a> {
    pub(super) fn parse_availability_spec_list(&mut self) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        let mut progress = LoopProgress::default();
        loop {
            let argument = if self.at(TokenKind::Identifier) {
                self.parse_platform_version(false)?
            } else {
                self.parse_availability_spec()?
            };
            let trailing_comma = self.consume_if(TokenKind::Comma);
            if trailing_comma.is_none() && self.at_contextual_punctuator("||") {
                return self.error("expected ',' joining platforms in availability condition");
            }
            elements.push(self.availability_argument(argument, trailing_comma));
            if trailing_comma.is_none() || !self.has_progressed(&mut progress) {
                return Ok(self.collection(SyntaxKind::AvailabilityArgumentList, &elements));
            }
        }
    }

    fn availability_argument(&self, argument: Raw<'a>, trailing_comma: Option<Raw<'a>>) -> Raw<'a> {
        self.layout(
            SyntaxKind::AvailabilityArgument,
            &[Some(argument), trailing_comma],
        )
    }

    pub(super) fn parse_availability_argument_spec_list(&mut self) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        while let Some(entry) = self.parse_availability_argument_entry()? {
            let trailing_comma = self.consume_if(TokenKind::Comma);
            elements.push(self.availability_argument(entry, trailing_comma));
            if trailing_comma.is_none() {
                break;
            }
        }
        Ok(self.collection(SyntaxKind::AvailabilityArgumentList, &elements))
    }

    fn parse_availability_argument_entry(&mut self) -> PResult<Option<Raw<'a>>> {
        let keyword = self
            .find([
                Keyword::Message,
                Keyword::Renamed,
                Keyword::Introduced,
                Keyword::Deprecated,
                Keyword::Obsoleted,
                Keyword::Unavailable,
                Keyword::Noasync,
            ])
            .and_then(|spec: TokenSpec| spec.keyword);
        let entry = match keyword {
            Some(keyword @ (Keyword::Message | Keyword::Renamed)) => {
                let label = self.eat(keyword.into());
                let colon = self.expect(TokenKind::Colon, "':'")?;
                let value = self.parse_simple_string()?;
                self.availability_labeled_argument(label, colon, value)
            }
            Some(keyword @ (Keyword::Introduced | Keyword::Obsoleted)) => {
                let label = self.eat(keyword.into());
                let colon = self.expect(TokenKind::Colon, "':'")?;
                let value = self.parse_version_tuple()?;
                self.availability_labeled_argument(label, colon, value)
            }
            Some(Keyword::Deprecated) => {
                let label = self.eat(Keyword::Deprecated.into());
                match self.consume_if(TokenKind::Colon) {
                    Some(colon) => {
                        let value = self.parse_version_tuple()?;
                        self.availability_labeled_argument(label, colon, value)
                    }
                    None => label,
                }
            }
            Some(keyword) => self.eat(keyword.into()),
            None if self.at(TokenKind::Identifier) && self.peek_at(TokenKind::Comma) => {
                self.consume_any_token()
            }
            None if self.at(TokenKind::Identifier) || self.at_binary_star() => {
                self.parse_availability_spec()?
            }
            None => return Ok(None),
        };
        Ok(Some(entry))
    }

    fn at_binary_star(&self) -> bool {
        self.at(TokenKind::BinaryOperator) && self.current.text() == "*"
    }

    fn availability_labeled_argument(
        &self,
        label: Raw<'a>,
        colon: Raw<'a>,
        value: Raw<'a>,
    ) -> Raw<'a> {
        self.layout(
            SyntaxKind::AvailabilityLabeledArgument,
            &[Some(label), Some(colon), Some(value)],
        )
    }

    fn parse_availability_spec(&mut self) -> PResult<Raw<'a>> {
        match self.consume_if_contextual_punctuator("*", None) {
            Some(star) => Ok(star),
            None => self.parse_platform_version(false),
        }
    }

    pub(super) fn parse_platform_version(
        &mut self,
        allow_star_as_version_number: bool,
    ) -> PResult<Raw<'a>> {
        let platform = if allow_star_as_version_number && self.at_contextual_punctuator("*") {
            self.consume_any_token_as(TokenKind::Identifier)
        } else {
            self.expect(TokenKind::Identifier, "platform")?
        };
        if self.at_contextual_punctuator(">=") {
            return self.error("version comparison not needed");
        }
        let version = if self.at([TokenKind::IntegerLiteral, TokenKind::FloatLiteral]) {
            Some(self.parse_version_tuple()?)
        } else {
            None
        };
        Ok(self.layout(SyntaxKind::PlatformVersion, &[Some(platform), version]))
    }

    fn expect_decimal_integer_without_recovery(&mut self) -> PResult<Raw<'a>> {
        if !self.at(TokenKind::IntegerLiteral) || !is_decimal(self.current.text()) {
            return self.expected("integer literal in version tuple");
        }
        Ok(self.consume_any_token())
    }

    fn check_no_unexpected_version_tokens(&self) -> PResult<()> {
        if self.at([
            TokenKind::IntegerLiteral,
            TokenKind::FloatLiteral,
            TokenKind::Identifier,
            TokenKind::Period,
        ]) {
            return self.error("unexpected version component");
        }
        Ok(())
    }

    pub(super) fn parse_version_tuple(&mut self) -> PResult<Raw<'a>> {
        let mut components = Vec::new();
        let major_text = self
            .current
            .text()
            .split_once('.')
            .map(|(major, _)| major)
            .filter(|major| self.at(TokenKind::FloatLiteral) && is_decimal(major));
        let major = match major_text {
            Some(text) => {
                let major = self.consume_prefix(text, TokenKind::IntegerLiteral);
                while let Some(period) = self.consume_if(TokenKind::Period) {
                    let number = self.expect_decimal_integer_without_recovery()?;
                    components.push(
                        self.layout(SyntaxKind::VersionComponent, &[Some(period), Some(number)]),
                    );
                }
                major
            }
            None => self.expect_decimal_integer_without_recovery()?,
        };
        self.check_no_unexpected_version_tokens()?;
        let components = self.collection(SyntaxKind::VersionComponentList, &components);
        Ok(self.layout(SyntaxKind::VersionTuple, &[Some(major), Some(components)]))
    }
}
