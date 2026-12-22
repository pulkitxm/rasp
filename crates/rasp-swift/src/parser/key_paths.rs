use super::expressions::PatternContext;
use super::{PResult, Parser, TokenSpec};
use crate::syntax::{Raw, SyntaxKind, TokenKind};

const OPTIONAL_COMPONENT_TOKENS: [TokenKind; 5] = [
    TokenKind::PrefixOperator,
    TokenKind::BinaryOperator,
    TokenKind::PostfixOperator,
    TokenKind::PostfixQuestionMark,
    TokenKind::ExclamationMark,
];

impl<'a> Parser<'a> {
    pub(super) fn parse_key_path_expression(
        &mut self,
        pattern: PatternContext,
    ) -> PResult<Raw<'a>> {
        let backslash = self.expect(TokenKind::Backslash, "'\\'")?;
        let root = if self.at_prefix(".") {
            None
        } else {
            Some(self.parse_simple_type(false, true)?)
        };
        let mut components = Vec::new();
        let mut may_be_after_type_name = true;
        loop {
            if self.at(TokenSpec::from(TokenKind::LeftSquare).on_same_line())
                || may_be_after_type_name
                    && self.at(TokenKind::Period)
                    && self.peek_at(TokenKind::LeftSquare)
            {
                components.push(self.parse_key_path_subscript_component(pattern)?);
                may_be_after_type_name = false;
                continue;
            }
            let optional_count = self.optional_component_count(may_be_after_type_name);
            if optional_count > 0 {
                for _ in 0..optional_count {
                    components
                        .push(self.parse_key_path_optional_component(may_be_after_type_name)?);
                    may_be_after_type_name = false;
                }
                continue;
            }
            if !self.at(TokenKind::Period) {
                break;
            }
            let previous = components.last().copied().or(root).unwrap_or(backslash);
            components.push(self.parse_key_path_property_component(previous)?);
        }
        let components = self.collection(SyntaxKind::KeyPathComponentList, &components);
        Ok(self.layout(
            SyntaxKind::KeyPathExpr,
            &[Some(backslash), root, Some(components)],
        ))
    }

    fn optional_component_count(&self, may_be_after_type_name: bool) -> usize {
        if self.at(OPTIONAL_COMPONENT_TOKENS) {
            count_optional_components(self.current.text(), may_be_after_type_name)
        } else {
            0
        }
    }

    fn key_path_component(&self, period: Option<Raw<'a>>, component: Raw<'a>) -> Raw<'a> {
        self.layout(SyntaxKind::KeyPathComponent, &[period, Some(component)])
    }

    fn parse_key_path_subscript_component(&mut self, pattern: PatternContext) -> PResult<Raw<'a>> {
        let period = self.consume_if(TokenKind::Period);
        let children = self.parse_subscript_arguments(pattern)?.map(Some);
        let component = self.layout(SyntaxKind::KeyPathSubscriptComponent, &children);
        Ok(self.key_path_component(period, component))
    }

    fn parse_key_path_optional_component(
        &mut self,
        may_be_after_type_name: bool,
    ) -> PResult<Raw<'a>> {
        if self.at_prefix(".") && !may_be_after_type_name {
            return self.error("unexpected '.' in key path");
        }
        let period = self.consume_if_prefix(".", TokenKind::Period);
        let mark = match self.consume_if_prefix("!", TokenKind::ExclamationMark) {
            Some(mark) => mark,
            None => self.expect_prefix("?", TokenKind::PostfixQuestionMark)?,
        };
        let component = self.layout(SyntaxKind::KeyPathOptionalComponent, &[Some(mark)]);
        Ok(self.key_path_component(period, component))
    }

    fn parse_key_path_property_component(&mut self, previous: Raw<'a>) -> PResult<Raw<'a>> {
        let (period, decl_name, generics) = self.parse_dotted_name(Some(previous))?;
        let component = self.layout(
            SyntaxKind::KeyPathPropertyComponent,
            &[Some(decl_name), generics],
        );
        Ok(self.key_path_component(Some(period), component))
    }
}

fn count_optional_components(text: &str, may_be_after_type_name: bool) -> usize {
    let mut may_be_after_type_name = may_be_after_type_name;
    let mut count = 0;
    let mut last_was_dot = false;
    for byte in text.bytes() {
        match byte {
            b'.' if !may_be_after_type_name => break,
            b'.' if !last_was_dot => last_was_dot = true,
            b'!' | b'?' => {
                may_be_after_type_name = false;
                last_was_dot = false;
                count += 1;
            }
            _ => return 0,
        }
    }
    count
}
