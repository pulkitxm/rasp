/*! Requires clauses and expressions, ported from `clang/lib/Format/UnwrappedLineParser.cpp` of
LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::mem;

use crate::kinds::{Kind, TT};
use crate::token::OptTok;

use super::UnwrappedLineParser;

const MAX_LOOKAHEAD: u32 = 50;

impl UnwrappedLineParser<'_, '_> {
    pub(super) fn parse_requires(&mut self, seen_equal: bool) -> bool {
        let is_clause = match self.tokens.peek_next_non_comment().kind.get() {
            Kind::LBrace => false,
            Kind::LParen => self.is_requires_clause(seen_equal),
            _ => true,
        };
        if is_clause {
            self.parse_requires_clause();
        } else {
            self.parse_requires_expression();
        }
        is_clause
    }

    fn is_requires_clause(&mut self, seen_equal: bool) -> bool {
        let Some(previous) = self.format_tok.previous_non_comment() else {
            return true;
        };
        if previous.is(TT::RequiresExpressionLBrace) {
            return true;
        }
        match previous.kind.get() {
            Kind::Greater
            | Kind::RParen
            | Kind::KwNoexcept
            | Kind::KwConst
            | Kind::Star
            | Kind::Amp => return true,
            Kind::Ampamp => {
                if previous.previous_non_comment().is(Kind::KwConst) || !seen_equal {
                    return true;
                }
            }
            _ => return previous.is_type_or_identifier(&self.lang),
        }

        let stored_position = self.tokens.position();
        let is_clause = !self.sees_parameter_list();
        self.format_tok = self.tokens.set_position(stored_position);
        is_clause
    }

    fn sees_parameter_list(&mut self) -> bool {
        let mut next = self.tokens.next_token();
        let mut lookahead = 0;
        let mut found_type = false;
        let mut last_was_colon_colon = false;
        let mut open_angles = 0i32;
        while lookahead < MAX_LOOKAHEAD {
            match next.kind.get() {
                Kind::KwVolatile | Kind::KwConst | Kind::Comma => {
                    if open_angles == 0 {
                        return true;
                    }
                }
                Kind::Eof => return false,
                Kind::Coloncolon => last_was_colon_colon = true,
                Kind::KwDecltype | Kind::Identifier => {
                    if found_type && !last_was_colon_colon && open_angles == 0 {
                        return true;
                    }
                    found_type = true;
                    last_was_colon_colon = false;
                }
                Kind::Less => open_angles += 1,
                Kind::Greater => open_angles -= 1,
                _ => {
                    if next.is_type_name(&self.lang) {
                        return true;
                    }
                }
            }
            lookahead += 1;
            next = self.tokens.next_token();
        }
        false
    }

    pub(super) fn parse_requires_clause(&mut self) {
        let in_requires_expression = self
            .format_tok
            .prev()
            .is_none_or(|previous| previous.is(TT::RequiresExpressionLBrace));
        self.format_tok
            .set_finalized_type(if in_requires_expression {
                TT::RequiresClauseInARequiresExpression
            } else {
                TT::RequiresClause
            });
        self.next_token();

        self.parse_constraint_expression();

        if !in_requires_expression && let Some(previous) = self.format_tok.prev() {
            previous.closes_requires_clause.set(true);
        }
    }

    pub(super) fn parse_requires_expression(&mut self) {
        self.format_tok.set_finalized_type(TT::RequiresExpression);
        self.next_token();

        if self.format_tok.is(Kind::LParen) {
            self.format_tok
                .set_finalized_type(TT::RequiresExpressionLParen);
            self.parse_parens(TT::Unknown, false);
        }

        if self.format_tok.is(Kind::LBrace) {
            self.format_tok
                .set_finalized_type(TT::RequiresExpressionLBrace);
            self.parse_child_block();
        }
    }

    fn parse_constraint_expression(&mut self) {
        let mut lambda_next_time_allowed = true;
        let mut top_level_parens_allowed = true;

        loop {
            let lambda_this_time_allowed = mem::replace(&mut lambda_next_time_allowed, false);

            match self.format_tok.kind.get() {
                Kind::KwRequires => self.parse_requires_expression(),
                Kind::LParen => {
                    if !top_level_parens_allowed {
                        return;
                    }
                    self.parse_parens(TT::BinaryOperator, false);
                    top_level_parens_allowed = false;
                }
                Kind::LSquare => {
                    if !lambda_this_time_allowed || !self.try_to_parse_lambda() {
                        return;
                    }
                }
                Kind::KwConst
                | Kind::Semi
                | Kind::KwClass
                | Kind::KwStruct
                | Kind::KwUnion
                | Kind::LBrace => return,
                Kind::Ampamp | Kind::Pipepipe => {
                    self.format_tok.set_finalized_type(TT::BinaryOperator);
                    self.next_token();
                    lambda_next_time_allowed = true;
                    top_level_parens_allowed = true;
                }
                Kind::Comma | Kind::Comment => {
                    lambda_next_time_allowed = lambda_this_time_allowed;
                    self.next_token();
                }
                Kind::KwSizeof
                | Kind::Greater
                | Kind::Greaterequal
                | Kind::Greatergreater
                | Kind::Less
                | Kind::Lessequal
                | Kind::Lessless
                | Kind::Equalequal
                | Kind::Exclaim
                | Kind::Exclaimequal
                | Kind::Plus
                | Kind::Minus
                | Kind::Star
                | Kind::Slash => {
                    lambda_next_time_allowed = true;
                    top_level_parens_allowed = true;
                    self.next_token();
                }
                Kind::NumericConstant | Kind::Coloncolon | Kind::KwTrue | Kind::KwFalse => {
                    top_level_parens_allowed = false;
                    self.next_token();
                }
                Kind::KwStaticCast
                | Kind::KwConstCast
                | Kind::KwReinterpretCast
                | Kind::KwDynamicCast => {
                    self.next_token();
                    if self.format_tok.is_not(Kind::Less) {
                        return;
                    }
                    self.next_token();
                    self.parse_braced_list(true, false);
                }
                _ => {
                    if !self.format_tok.has_ident.get() {
                        return;
                    }
                    if self.format_tok.prev().is_none_or_not((
                        Kind::Coloncolon,
                        Kind::Ampamp,
                        Kind::Pipepipe,
                        Kind::Exclaim,
                        Kind::KwRequires,
                        Kind::Equal,
                    )) {
                        return;
                    }
                    self.next_token();
                    if self.format_tok.is(Kind::Less) {
                        self.next_token();
                        self.parse_braced_list(true, false);
                    }
                    top_level_parens_allowed = false;
                }
            }
            if self.eof() {
                return;
            }
        }
    }
}
