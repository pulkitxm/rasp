use super::expressions::{ExprFlavor, PatternContext};
use super::{PResult, Parser};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

impl<'a> Parser<'a> {
    pub(super) fn parse_if_expression(&mut self) -> PResult<Raw<'a>> {
        self.deeper(|parser| parser.parse_if_expression_inside())
    }

    fn parse_if_expression_inside(&mut self) -> PResult<Raw<'a>> {
        let if_keyword = self.expect(Keyword::If, "'if'")?;
        if self.at(TokenKind::LeftBrace) {
            return self.expected("condition in 'if' statement");
        }
        let conditions = self.parse_condition_list()?;
        let body = self.parse_code_block(true)?;
        let else_keyword = self.consume_if(Keyword::Else);
        let else_body = if else_keyword.is_none() {
            None
        } else if self.at(Keyword::If) {
            Some(self.parse_if_expression()?)
        } else {
            Some(self.parse_code_block(true)?)
        };
        Ok(self.layout(
            SyntaxKind::IfExpr,
            &[
                Some(if_keyword),
                Some(conditions),
                Some(body),
                else_keyword,
                else_body,
            ],
        ))
    }

    pub(super) fn parse_switch_expression(&mut self) -> PResult<Raw<'a>> {
        let switch_keyword = self.expect(Keyword::Switch, "'switch'")?;
        if self.at(TokenKind::LeftBrace) {
            return self.expected("expression in 'switch' statement");
        }
        let subject = self.parse_expression(ExprFlavor::StmtCondition, PatternContext::None)?;
        let left_brace = self.expect(TokenKind::LeftBrace, "'{' in 'switch' statement")?;
        let cases = self.parse_switch_cases()?;
        let right_brace = self.expect(TokenKind::RightBrace, "'}' to end 'switch' statement")?;
        Ok(self.layout(
            SyntaxKind::SwitchExpr,
            &[
                Some(switch_keyword),
                Some(subject),
                Some(left_brace),
                Some(cases),
                Some(right_brace),
            ],
        ))
    }

    fn parse_switch_cases(&mut self) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        while !self.at([TokenKind::EndOfFile, TokenKind::RightBrace])
            && !self.at_end_of_if_config_clause_body()
        {
            elements.push(if self.at_start_of_switch_case() {
                self.parse_switch_case()?
            } else if self.at(TokenKind::PoundIf) {
                self.parse_pound_if_directive(|parser| parser.parse_switch_cases().map(Some))?
            } else {
                return self.error(
                    "all statements inside a switch must be covered by a 'case' or 'default'",
                );
            });
        }
        Ok(self.collection(SyntaxKind::SwitchCaseList, &elements))
    }

    fn parse_switch_case(&mut self) -> PResult<Raw<'a>> {
        let attribute = if let Some(at_sign) = self.consume_if(TokenKind::AtSign) {
            let name = self.expect_identifier(false, false)?;
            let name = self.layout(SyntaxKind::IdentifierType, &[None, Some(name), None]);
            Some(self.layout(
                SyntaxKind::Attribute,
                &[Some(at_sign), Some(name), None, None, None],
            ))
        } else {
            None
        };
        let label = if let Some(default_keyword) = self.consume_if(Keyword::Default) {
            let colon = self.expect(TokenKind::Colon, "':' after 'default'")?;
            self.layout(
                SyntaxKind::SwitchDefaultLabel,
                &[Some(default_keyword), Some(colon)],
            )
        } else {
            self.parse_switch_case_label()?
        };
        let statements = self.parse_code_block_item_list(true, |parser| {
            parser.at((TokenKind::RightBrace, [Keyword::Case, Keyword::Default]))
                || parser.at_end_of_if_config_clause_body()
                || parser.at_start_of_conditional_switch_cases()
        })?;
        Ok(self.layout(
            SyntaxKind::SwitchCase,
            &[attribute, Some(label), Some(statements)],
        ))
    }

    fn parse_switch_case_label(&mut self) -> PResult<Raw<'a>> {
        let case_keyword = self.expect(Keyword::Case, "'case' or 'default'")?;
        let mut case_items = Vec::new();
        let mut keep_going = true;
        while keep_going {
            let (pattern, where_clause) = self.parse_guarded_case_pattern()?;
            let trailing_comma = self.consume_if(TokenKind::Comma);
            keep_going = trailing_comma.is_some();
            case_items.push(self.layout(
                SyntaxKind::SwitchCaseItem,
                &[Some(pattern), where_clause, trailing_comma],
            ));
        }
        let colon = self.expect(TokenKind::Colon, "':' after 'case'")?;
        let case_items = self.collection(SyntaxKind::SwitchCaseItemList, &case_items);
        Ok(self.layout(
            SyntaxKind::SwitchCaseLabel,
            &[Some(case_keyword), Some(case_items), Some(colon)],
        ))
    }

    fn parse_guarded_case_pattern(&mut self) -> PResult<(Raw<'a>, Option<Raw<'a>>)> {
        let pattern = self.parse_matching_pattern(PatternContext::Matching)?;
        let Some(where_keyword) = self.consume_if(Keyword::Where) else {
            return Ok((pattern, None));
        };
        let condition = self.parse_expression(ExprFlavor::Basic, PatternContext::None)?;
        let where_clause = self.layout(
            SyntaxKind::WhereClause,
            &[Some(where_keyword), Some(condition)],
        );
        Ok((pattern, Some(where_clause)))
    }
}
