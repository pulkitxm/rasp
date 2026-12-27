/*! The parser that adds fake parentheses around binary expressions by operator precedence,
ported from `clang/lib/Format/TokenAnnotator.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::budget::{is_spent, is_too_deep_to_lay_out};
use crate::kinds::{Kind, Prec, TT};
use crate::line::Line;
use crate::style::{BreakBinaryOperationsStyle, FormatStyle};
use crate::token::{FormatToken, OptTok, Tok};

const COMMA: i32 = Prec::Comma as i32;
const ASSIGNMENT: i32 = Prec::Assignment as i32;
const CONDITIONAL: i32 = Prec::Conditional as i32;
const LOGICAL_OR: i32 = Prec::LogicalOr as i32;
const ADDITIVE: i32 = Prec::Additive as i32;
const POINTER_TO_MEMBER: i32 = Prec::PointerToMember as i32;
const UNARY_OPERATOR: i32 = POINTER_TO_MEMBER + 1;
const ARROW_AND_PERIOD: i32 = POINTER_TO_MEMBER + 2;

pub(crate) struct ExpressionParser<'a, 's> {
    style: &'s FormatStyle,
    line: Line<'a>,
    current: Option<Tok<'a>>,
    precedence: Option<i32>,
    joins_operators: bool,
}

struct Level<'a> {
    precedence: i32,
    start: Tok<'a>,
    latest_operator: Option<Tok<'a>>,
    operator_index: u32,
}

impl<'a, 's> ExpressionParser<'a, 's> {
    pub(crate) fn new(style: &'s FormatStyle, line: Line<'a>) -> Self {
        let operations = &style.break_binary_operations;
        Self {
            style,
            line,
            current: Some(line.first),
            precedence: None,
            joins_operators: operations.per_operator.is_empty()
                && operations.default == BreakBinaryOperationsStyle::OnePerLine,
        }
    }

    pub(crate) fn parse(&mut self, precedence: i32) {
        if is_too_deep_to_lay_out() {
            self.current = None;
            return;
        }
        self.skip_returns();
        let Some(mut start) = self.current else {
            return;
        };
        if precedence > ARROW_AND_PERIOD {
            return;
        }
        if precedence == CONDITIONAL {
            self.parse_conditional_expr();
            return;
        }
        if precedence == UNARY_OPERATOR {
            self.parse_unary_operator();
            return;
        }
        if precedence > CONDITIONAL && precedence < UNARY_OPERATOR && !self.joins_operators {
            self.parse_binary_operators(precedence);
            return;
        }

        let mut latest_operator: Option<Tok<'a>> = None;
        let mut operator_index = 0_u32;
        while self.current.is_some() {
            if precedence == ARROW_AND_PERIOD {
                self.skip_returns();
            } else {
                self.parse(precedence + 1);
            }
            let Some(current) = self.current else {
                break;
            };

            let mut current_precedence = self.current_precedence(current);
            if current_precedence > CONDITIONAL
                && current_precedence < POINTER_TO_MEMBER
                && self.joins_operators
            {
                current_precedence = ADDITIVE;
            }

            if precedence == current_precedence && current.is(TT::SelectorName) {
                if latest_operator.is_some() {
                    self.add_fake_parenthesis(start, Prec::from_level(precedence), None);
                }
                start = current;
            }

            if (current.closes_scope()
                && (current.matching().is_some() || current.is(TT::TemplateString)))
                || (current_precedence != -1 && current_precedence < precedence)
                || (current_precedence == CONDITIONAL
                    && precedence == ASSIGNMENT
                    && current.is(Kind::Colon))
            {
                break;
            }

            if current.opens_scope()
                || current.is_one_of((TT::RequiresClause, TT::RequiresClauseInARequiresExpression))
            {
                self.parse_scope();
            } else {
                if current_precedence == precedence {
                    if let Some(latest) = latest_operator {
                        latest.next_operator.set(Some(current));
                    }
                    latest_operator = Some(current);
                    current.operator_index.set(operator_index);
                    operator_index += 1;
                }
                self.next(precedence > 0);
            }
        }

        if latest_operator.is_some() && (self.current.is_some() || precedence > 0) {
            self.enclose(start, precedence);
        }
    }

    fn parse_binary_operators(&mut self, lowest: i32) {
        let mut open: Vec<Level<'a>> = Vec::new();
        loop {
            self.skip_returns();
            let Some(mut start) = self.current else {
                break;
            };
            self.parse_unary_operator();
            let Some(current) = self.current else {
                break;
            };
            let found = self.current_precedence(current);
            if (current.closes_scope()
                && (current.matching().is_some() || current.is(TT::TemplateString)))
                || (found != -1 && found < lowest)
            {
                break;
            }
            let precedence = if found == -1 {
                POINTER_TO_MEMBER
            } else {
                found.min(POINTER_TO_MEMBER)
            };
            while let Some(level) = open.pop_if(|level| level.precedence > precedence) {
                start = level.start;
                self.close(&level);
            }
            if open
                .last()
                .is_none_or(|level| level.precedence < precedence)
            {
                open.push(Level {
                    precedence,
                    start,
                    latest_operator: None,
                    operator_index: 0,
                });
            }
            if current.opens_scope()
                || current.is_one_of((TT::RequiresClause, TT::RequiresClauseInARequiresExpression))
            {
                self.parse_scope();
                continue;
            }
            if found == precedence
                && let Some(level) = open.last_mut()
            {
                if let Some(latest) = level.latest_operator.replace(current) {
                    latest.next_operator.set(Some(current));
                }
                current.operator_index.set(level.operator_index);
                level.operator_index += 1;
            }
            self.next(true);
        }
        for level in open.iter().rev() {
            self.close(level);
        }
    }

    fn close(&self, level: &Level<'a>) {
        if level.latest_operator.is_some() {
            self.enclose(level.start, level.precedence);
        }
    }

    fn enclose(&self, start: Tok<'a>, precedence: i32) {
        let end = start
            .prev()
            .is((TT::RequiresClause, TT::RequiresClauseInARequiresExpression))
            .then(|| self.requires_clause_end());
        self.add_fake_parenthesis(start, Prec::from_level(precedence), end);
    }

    fn parse_scope(&mut self) {
        while let Some(inner) = self.current
            && (!inner.closes_scope() || inner.opens_scope())
        {
            self.next(true);
            self.parse(0);
        }
        self.next(true);
    }

    fn skip_returns(&mut self) {
        while let Some(current) = self.current
            && (current.is(Kind::KwReturn)
                || (current.is(Kind::Colon)
                    && current.is_one_of((TT::ObjCMethodExpr, TT::DictLiteral))))
        {
            self.next(true);
        }
    }

    fn current_precedence(&mut self, current: Tok<'a>) -> i32 {
        let precedence = self
            .precedence
            .unwrap_or_else(|| self.precedence_of(current));
        self.precedence = Some(precedence);
        precedence
    }

    fn requires_clause_end(&self) -> Tok<'a> {
        let mut end = self.current.unwrap_or_else(|| self.line.last());
        while !end.closes_requires_clause.get()
            && let Some(previous) = end.prev()
        {
            end = previous;
        }
        end
    }

    fn precedence_of(&self, current: Tok<'a>) -> i32 {
        if current.is(TT::ConditionalExpr) {
            return CONDITIONAL;
        }
        if current.is(TT::SelectorName)
            && current.next_non_comment().is_some_and(|next| {
                next.is(TT::DictLiteral) || (self.style.is_proto() && next.is(Kind::Less))
            })
        {
            return ASSIGNMENT;
        }
        if current.is(TT::LambdaArrow) {
            return COMMA;
        }
        if current.is(TT::FatArrow) {
            return ASSIGNMENT;
        }
        if current.is_one_of((Kind::Semi, TT::InlineASMColon, TT::SelectorName))
            || (current.is(Kind::Comment) && current.next_non_comment().is(TT::SelectorName))
        {
            return 0;
        }
        if current.is(TT::RangeBasedForLoopColon) {
            return COMMA;
        }
        if current.is_one_of((TT::BinaryOperator, Kind::Comma)) {
            return current.precedence() as i32;
        }
        if current.is_one_of((Kind::Period, Kind::Arrow)) && current.is_not(TT::TrailingReturnArrow)
        {
            return ARROW_AND_PERIOD;
        }
        -1
    }

    fn add_fake_parenthesis(&self, start: Tok<'a>, precedence: Prec, end: Option<Tok<'a>>) {
        if start.macro_parent.get() {
            return;
        }
        start.fake_l_parens.borrow_mut().push(precedence);
        if precedence > Prec::Unknown {
            start.starts_binary_expression.set(true);
        }
        if let Some(end) = end.or_else(|| self.current.and_then(FormatToken::previous_non_comment))
        {
            end.fake_r_parens.set(end.fake_r_parens.get() + 1);
            if precedence > Prec::Unknown {
                end.ends_binary_expression.set(true);
            }
        }
    }

    fn parse_unary_operator(&mut self) {
        let mut tokens: Vec<Tok<'a>> = Vec::new();
        while let Some(current) = self.current
            && current.is(TT::UnaryOperator)
        {
            tokens.push(current);
            self.next(true);
        }
        self.parse(ARROW_AND_PERIOD);
        for &token in tokens.iter().rev() {
            self.add_fake_parenthesis(token, Prec::Unknown, None);
        }
    }

    fn parse_conditional_expr(&mut self) {
        while self.current.is_some_and(FormatToken::is_trailing_comment) {
            self.next(true);
        }
        let Some(start) = self.current else {
            return;
        };
        self.parse(LOGICAL_OR);
        if self.current.is_none_or_not(Kind::Question) {
            return;
        }
        self.next(true);
        self.parse(ASSIGNMENT);
        if self.current.is_none_or_not(TT::ConditionalExpr) {
            return;
        }
        self.next(true);
        self.parse(ASSIGNMENT);
        self.add_fake_parenthesis(start, Prec::Conditional, None);
    }

    fn next(&mut self, skip_past_leading_comments: bool) {
        self.precedence = None;
        self.current = self
            .current
            .and_then(FormatToken::nxt)
            .filter(|_| !is_spent());
        while let Some(current) = self.current
            && (current.newlines_before.get() == 0 || skip_past_leading_comments)
            && current.is_trailing_comment()
        {
            self.current = current.nxt();
        }
    }
}
