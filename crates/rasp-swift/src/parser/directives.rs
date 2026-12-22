use super::expressions::{ExprFlavor, PatternContext};
use super::look::Look;
use super::{PResult, Parser, TokenSpec};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

impl Look<'_> {
    pub(super) fn at_end_of_if_config_clause_body(&self) -> bool {
        self.at([
            TokenKind::PoundElseif,
            TokenKind::PoundElse,
            TokenKind::PoundEndif,
        ]) || self.at_elif_typo()
    }

    fn at_elif_typo(&self) -> bool {
        if !self.at(TokenKind::Pound) || self.current.trailing_len > 0 {
            return false;
        }
        let identifier = TokenSpec::from(TokenKind::Identifier).on_same_line();
        let mut lookahead = self.lookahead();
        lookahead.skip_token();
        if !lookahead.at(identifier)
            || lookahead.current.text() != "elif"
            || lookahead.current.leading_len > 0
        {
            return false;
        }
        lookahead.skip_token();
        lookahead.at(identifier)
    }
}

impl<'a> Parser<'a> {
    fn check_no_remaining_token_on_line(&self) -> PResult<()> {
        if self.at_start_of_line() || self.at(TokenKind::EndOfFile) {
            return Ok(());
        }
        self.error("extra tokens following conditional compilation directive")
    }

    pub(super) fn parse_pound_if_directive(
        &mut self,
        mut parse_body: impl FnMut(&mut Self) -> PResult<Option<Raw<'a>>>,
    ) -> PResult<Raw<'a>> {
        self.check_nesting()?;
        let mut clauses = Vec::new();
        let mut pound_keyword = self.expect(TokenKind::PoundIf, "'#if'")?;
        let mut has_condition = true;
        loop {
            let condition = if has_condition {
                Some(self.parse_sequence_expression(
                    ExprFlavor::PoundIfDirective,
                    PatternContext::None,
                )?)
            } else {
                None
            };
            self.check_no_remaining_token_on_line()?;
            let elements = parse_body(self)?;
            clauses.push(self.layout(
                SyntaxKind::IfConfigClause,
                &[Some(pound_keyword), condition, elements],
            ));
            has_condition = self.at(TokenKind::PoundElseif);
            match self.consume_if([TokenKind::PoundElseif, TokenKind::PoundElse]) {
                Some(token) => pound_keyword = token,
                None => break,
            }
        }
        if self.at_elif_typo() {
            return self.error("use of unknown directive '#elif'; did you mean '#elseif'?");
        }
        let pound_endif = self.expect(
            TokenKind::PoundEndif,
            "'#endif' in conditional compilation block",
        )?;
        self.check_no_remaining_token_on_line()?;
        let clauses = self.collection(SyntaxKind::IfConfigClauseList, &clauses);
        Ok(self.layout(
            SyntaxKind::IfConfigDecl,
            &[Some(clauses), Some(pound_endif)],
        ))
    }

    pub(super) fn parse_pound_source_location_directive(&mut self) -> PResult<Raw<'a>> {
        let pound_source_location = self.consume_any_token();
        let left_paren = self.expect(
            TokenSpec::from(TokenKind::LeftParen).on_same_line(),
            "'(' in '#sourceLocation' directive",
        )?;
        let arguments = if self.at(TokenKind::RightParen) {
            None
        } else {
            Some(self.parse_pound_source_location_arguments()?)
        };
        let right_paren = self.expect(
            TokenKind::RightParen,
            "')' to end '#sourceLocation' directive",
        )?;
        self.check_no_remaining_token_on_line()?;
        Ok(self.layout(
            SyntaxKind::PoundSourceLocation,
            &[
                Some(pound_source_location),
                Some(left_paren),
                arguments,
                Some(right_paren),
            ],
        ))
    }

    fn parse_pound_source_location_arguments(&mut self) -> PResult<Raw<'a>> {
        let file_label = self.expect(Keyword::File, "'file'")?;
        let file_colon = self.expect(TokenKind::Colon, "':'")?;
        let file_name = self.parse_simple_string()?;
        let comma = self.expect(TokenKind::Comma, "','")?;
        let line_label = self.expect(Keyword::Line, "'line'")?;
        let line_colon = self.expect(TokenKind::Colon, "':'")?;
        let line_number = self.expect(TokenKind::IntegerLiteral, "line number")?;
        Ok(self.layout(
            SyntaxKind::PoundSourceLocationArguments,
            &[
                Some(file_label),
                Some(file_colon),
                Some(file_name),
                Some(comma),
                Some(line_label),
                Some(line_colon),
                Some(line_number),
            ],
        ))
    }
}
