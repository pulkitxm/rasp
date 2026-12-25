/*! Lambdas, braced lists, parentheses and square brackets, ported from
`clang/lib/Format/UnwrappedLineParser.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::ops::Range;

use crate::budget::is_too_deep_to_parse;
use crate::kinds::{Kind, TT};
use crate::style::RemoveParenthesesStyle;
use crate::token::{
    BlockKind, OptTok, Tok, holds_an_angle, is_decltype, is_in_angles, may_name_a_macro,
    may_need_double_parentheses, starts_a_declaration, takes_a_type,
};

use super::UnwrappedLineParser;

fn codes_before(tok: Tok<'_>) -> impl Iterator<Item = &str> {
    std::iter::successors(tok.prev(), |tok| tok.prev())
        .filter(|tok| tok.is_not(Kind::Comment))
        .map(|tok| tok.text.get())
}

fn splits_template_arguments(context: &ParenContext<'_>) -> bool {
    let content: Vec<&str> = std::iter::successors(context.r_paren.prev(), |tok| tok.prev())
        .take_while(|tok| !std::ptr::eq(*tok, context.l_paren))
        .map(|tok| tok.text.get())
        .collect();
    holds_an_angle(content.into_iter().rev())
        && is_in_angles(codes_before(context.l_paren).map(Some))
}

struct ParenContext<'a> {
    l_paren: Tok<'a>,
    r_paren: Tok<'a>,
    previous: Tok<'a>,
    before_previous: Option<Tok<'a>>,
    is_kept: bool,
    seen_equal: bool,
}

impl<'a> UnwrappedLineParser<'a, '_> {
    fn code_before(&self, at: usize) -> impl Iterator<Item = Tok<'a>> {
        let before = self.all_tokens.get(..at).unwrap_or_default();
        let before = before.iter().rev().copied();
        before.filter(|tok| tok.is_not(Kind::Comment))
    }

    fn names_a_variable(&self, opens_at: usize) -> bool {
        let codes = self.code_before(opens_at).map(|tok| tok.text.get());
        starts_a_declaration(codes.map(|code| (!code.contains('"')).then_some(code)))
    }

    pub(super) fn try_to_parse_lambda(&mut self) -> bool {
        if !self.is_cpp {
            self.next_token();
            return false;
        }
        let l_square = self.format_tok;
        if !self.try_to_parse_lambda_introducer() {
            return false;
        }

        let mut arrow: Option<Tok<'a>> = None;
        let mut in_template_parameter_list = false;

        while self.format_tok.is_not(Kind::LBrace) {
            if self.format_tok.is_type_name(&self.lang) || self.format_tok.is_attribute() {
                self.next_token();
                continue;
            }
            match self.format_tok.kind.get() {
                Kind::LParen => {
                    self.parse_parens(TT::PointerOrReference, false);
                }
                Kind::LSquare => self.parse_square(false),
                Kind::Less => {
                    if self.format_tok.prev().is(Kind::RSquare) {
                        in_template_parameter_list = true;
                    }
                    self.next_token();
                }
                Kind::KwAuto
                | Kind::KwClass
                | Kind::KwStruct
                | Kind::KwUnion
                | Kind::KwTemplate
                | Kind::KwTypename
                | Kind::Amp
                | Kind::Star
                | Kind::KwConst
                | Kind::KwConstexpr
                | Kind::KwConsteval
                | Kind::Comma
                | Kind::Greater
                | Kind::Identifier
                | Kind::NumericConstant
                | Kind::Coloncolon
                | Kind::KwMutable
                | Kind::KwNoexcept
                | Kind::KwStatic => self.next_token(),
                Kind::Plus
                | Kind::Minus
                | Kind::Exclaim
                | Kind::Tilde
                | Kind::Slash
                | Kind::Percent
                | Kind::Lessless
                | Kind::Pipe
                | Kind::Pipepipe
                | Kind::Ampamp
                | Kind::Caret
                | Kind::Equalequal
                | Kind::Exclaimequal
                | Kind::Greaterequal
                | Kind::Lessequal
                | Kind::Question
                | Kind::Colon
                | Kind::Ellipsis
                | Kind::KwTrue
                | Kind::KwFalse => {
                    if arrow.is_none() && !in_template_parameter_list {
                        return true;
                    }
                    self.next_token();
                }
                Kind::Arrow => {
                    arrow = Some(self.format_tok);
                    self.next_token();
                }
                Kind::KwRequires => self.parse_requires_clause(),
                Kind::Equal => {
                    if !in_template_parameter_list {
                        return true;
                    }
                    self.next_token();
                }
                _ => return true,
            }
        }

        self.format_tok.set_finalized_type(TT::LambdaLBrace);
        l_square.set_finalized_type(TT::LambdaLSquare);
        if let Some(arrow) = arrow {
            arrow.set_finalized_type(TT::LambdaArrow);
        }

        let returns_decltype_auto = arrow.is_some()
            && self.format_tok.prev().is_some_and(|close| {
                let words: Vec<&str> = codes_before(self.format_tok).take(4).collect();
                close.is(Kind::RParen)
                    && words.starts_with(&[")", "auto", "("])
                    && words.last().is_some_and(|word| is_decltype(word))
            });
        self.nested_lambdas
            .push(self.line.seen_decltype_auto || returns_decltype_auto);
        self.parse_child_block();
        self.nested_lambdas.pop();

        true
    }

    fn try_to_parse_lambda_introducer(&mut self) -> bool {
        let left_square = self.format_tok;
        let previous = left_square.prev();
        self.next_token();
        if let Some(previous) = previous {
            let before_previous = previous.previous_non_comment();
            if previous.is(Kind::Star)
                && before_previous.is_some_and(|tok| tok.is_type_name(&self.lang))
            {
                return false;
            }
            if previous.closes_scope() {
                if previous.is_not(Kind::RParen) {
                    return false;
                }
                if before_previous.is_none_or_not((Kind::Greater, Kind::RParen)) {
                    return false;
                }
            }
            if previous.has_ident.get()
                && previous.is_none_of((
                    Kind::KwReturn,
                    Kind::KwCoAwait,
                    Kind::KwCoYield,
                    Kind::KwCoReturn,
                ))
            {
                return false;
            }
        }
        if left_square.is_cpp_structured_binding(self.is_cpp) {
            return false;
        }
        if self.format_tok.is(Kind::LSquare) || self.format_tok.kind.get().is_literal() {
            return false;
        }
        if self.format_tok.is(Kind::RSquare)
            && self.tokens.peek_next_non_comment().is(Kind::Greater)
        {
            return false;
        }
        self.parse_square(true);
        true
    }

    pub(super) fn try_to_parse_braced_list(&mut self) -> bool {
        if self.format_tok.is(BlockKind::Unknown) {
            self.calculate_brace_types(false);
        }
        if self.format_tok.is(BlockKind::Block) {
            return false;
        }
        self.next_token();
        self.parse_braced_list(false, false);
        true
    }

    pub(super) fn parse_braced_list(&mut self, is_angle_bracket: bool, is_enum: bool) -> bool {
        if is_too_deep_to_parse() {
            self.next_token();
            return false;
        }
        let mut has_error = false;
        let closer = if is_angle_bracket {
            Kind::Greater
        } else {
            Kind::RBrace
        };
        loop {
            if self.format_tok.is(closer) {
                if is_enum {
                    self.format_tok.block_kind.set(BlockKind::Block);
                    if !self.style.allow_short_enums_on_a_single_line {
                        self.add_unwrapped_line();
                    }
                }
                self.next_token();
                return !has_error;
            }
            match self.format_tok.kind.get() {
                Kind::LSquare => {
                    self.try_to_parse_lambda();
                }
                Kind::LParen => {
                    self.parse_parens(TT::Unknown, false);
                }
                Kind::LBrace => {
                    self.format_tok.block_kind.set(BlockKind::BracedInit);
                    if !is_angle_bracket
                        && let Some(previous) = self.format_tok.prev()
                        && previous.is(Kind::Greater)
                    {
                        previous.set_finalized_type(TT::TemplateCloser);
                    }
                    self.next_token();
                    self.parse_braced_list(false, false);
                }
                Kind::Less => {
                    self.next_token();
                    if is_angle_bracket {
                        self.parse_braced_list(true, false);
                    }
                }
                Kind::Semi => {
                    has_error = true;
                    if !is_enum {
                        return false;
                    }
                    self.next_token();
                }
                Kind::Comma => {
                    self.next_token();
                    if is_enum && !self.style.allow_short_enums_on_a_single_line {
                        self.add_unwrapped_line();
                    }
                }
                Kind::KwRequires => self.parse_requires_expression(),
                _ => self.next_token(),
            }
            if self.eof() {
                return false;
            }
        }
    }

    pub(super) fn parse_parens(
        &mut self,
        star_and_amp_token_type: TT,
        mut in_macro_call: bool,
    ) -> bool {
        if is_too_deep_to_parse() {
            self.next_token();
            return false;
        }
        let l_paren = self.format_tok;
        let previous = l_paren.prev();
        let opens_at = self.tokens.position();
        let mut seen_comma = false;
        let mut seen_equal = false;
        let mut might_be_fold_expr = false;
        let mut excess_less = 0u32;
        let is_argument_of_a_declaration = self.is_in_a_declaration;
        self.is_in_a_declaration = self.style.remove_parentheses != RemoveParenthesesStyle::Leave
            && previous.is_some()
            && self.names_a_variable(opens_at);
        let is_in_a_call = self.is_in_a_call;
        self.is_in_a_call |= previous.is_some_and(|name| may_name_a_macro(name.text.get()));
        let saw_a_comma = std::mem::take(&mut self.saw_a_comma);
        self.next_token();
        let might_be_stmt_expr = self.format_tok.is(Kind::LBrace);
        if !in_macro_call
            && previous.is_some_and(|name| {
                name.is(TT::FunctionLikeMacro)
                    || name.is(Kind::Identifier)
                        && (may_need_double_parentheses(name.text.get())
                            || self.defined_macros.contains(name.text.get()))
            })
        {
            in_macro_call = true;
        }
        in_macro_call |= self.is_in_a_macro_call;
        let is_in_a_macro_call = std::mem::replace(&mut self.is_in_a_macro_call, in_macro_call);
        loop {
            match self.format_tok.kind.get() {
                Kind::LParen => {
                    let token_type = if excess_less == 0 {
                        star_and_amp_token_type
                    } else {
                        TT::Unknown
                    };
                    if self.parse_parens(token_type, in_macro_call) {
                        seen_equal = true;
                    }
                }
                Kind::RParen => {
                    let r_paren = self.format_tok;
                    let may_declare = is_argument_of_a_declaration
                        && r_paren
                            .previous_non_comment()
                            .is((Kind::RParen, Kind::RSquare));
                    self.is_in_a_declaration = is_argument_of_a_declaration;
                    self.is_in_a_call = is_in_a_call;
                    self.is_in_a_macro_call = is_in_a_macro_call;
                    let holds_a_comma = std::mem::replace(&mut self.saw_a_comma, saw_a_comma);
                    let closes_at = self.tokens.position();
                    self.next_token();
                    if let Some(previous) = previous {
                        self.finish_parens(&ParenContext {
                            l_paren,
                            r_paren,
                            previous,
                            before_previous: self.code_before(opens_at).nth(1),
                            is_kept: might_be_stmt_expr
                                || might_be_fold_expr
                                || seen_comma
                                || in_macro_call
                                || may_declare
                                || self.has_other_code_beside(previous, opens_at, closes_at)
                                || self.hands_on_a_macro(&(opens_at..closes_at))
                                || is_in_a_call && holds_a_comma,
                            seen_equal,
                        });
                    }
                    return seen_equal;
                }
                Kind::RBrace => {
                    self.is_in_a_call = is_in_a_call;
                    self.is_in_a_macro_call = is_in_a_macro_call;
                    self.saw_a_comma |= saw_a_comma;
                    return seen_equal;
                }
                Kind::LSquare => {
                    self.try_to_parse_lambda();
                }
                Kind::LBrace => {
                    if !self.try_to_parse_braced_list() {
                        self.parse_child_block();
                    }
                }
                Kind::At => {
                    self.next_token();
                    if self.format_tok.is(Kind::LBrace) {
                        self.next_token();
                        self.parse_braced_list(false, false);
                    }
                }
                Kind::Comma => {
                    seen_comma = true;
                    self.next_token();
                }
                Kind::Ellipsis => {
                    might_be_fold_expr = true;
                    self.next_token();
                }
                Kind::Equal => {
                    seen_equal = true;
                    self.next_token();
                }
                Kind::KwRequires => self.parse_requires_expression(),
                Kind::Less => {
                    excess_less += 1;
                    self.next_token();
                }
                Kind::Greater => {
                    excess_less = excess_less.saturating_sub(1);
                    self.next_token();
                }
                Kind::Star | Kind::Amp | Kind::Ampamp => {
                    if star_and_amp_token_type != TT::Unknown && excess_less == 0 {
                        self.format_tok.set_finalized_type(star_and_amp_token_type);
                    }
                    self.next_token();
                }
                _ => self.next_token(),
            }
            if self.eof() {
                return seen_equal;
            }
        }
    }

    fn hands_on_a_macro(&self, range: &Range<usize>) -> bool {
        let places = &self.quoted_macros;
        places
            .get(places.partition_point(|&place| place < range.start))
            .is_some_and(|&place| place < range.end)
    }

    fn has_other_code_beside(&self, previous: Tok<'a>, opens_at: usize, closes_at: usize) -> bool {
        if self.style.remove_parentheses == RemoveParenthesesStyle::Leave {
            return false;
        }
        let is_code = |tok: &&Tok<'a>| tok.is_not(Kind::Comment);
        let tokens = |range| self.all_tokens.get(range).unwrap_or_default();
        let before = tokens(0..opens_at).iter().rev().find(is_code);
        let after = tokens(closes_at + 1..self.all_tokens.len())
            .iter()
            .find(is_code);
        before.is_some_and(|tok| !tok.same(previous))
            || after.is_some_and(|tok| !tok.same(self.format_tok))
    }

    fn finish_parens(&self, context: &ParenContext<'a>) {
        let ParenContext {
            l_paren,
            r_paren,
            previous,
            ..
        } = *context;
        if self.are_parens_optional(context) {
            l_paren.optional.set(true);
            r_paren.optional.set(true);
        } else if previous.is(TT::TypenameMacro) {
            l_paren.set_finalized_type(TT::TypeDeclarationParen);
            r_paren.set_finalized_type(TT::TypeDeclarationParen);
        } else if previous.is(Kind::Greater) && r_paren.prev().is_tok(l_paren) {
            previous.set_finalized_type(TT::TemplateCloser);
        } else if self.format_tok.is(Kind::LBrace)
            && previous.is(Kind::Amp)
            && previous.prev().is_none()
        {
            self.format_tok.block_kind.set(BlockKind::BracedInit);
        }
    }

    fn are_parens_optional(&self, context: &ParenContext<'a>) -> bool {
        let previous = context.previous;
        if self.style.remove_parentheses == RemoveParenthesesStyle::Leave
            || context.is_kept
            || self.line.in_macro_body
            || context
                .r_paren
                .previous_non_comment()
                .is_tok(context.l_paren)
        {
            return false;
        }
        let double_parens = previous.is(Kind::LParen) && self.format_tok.is(Kind::RParen);
        if double_parens {
            let is_excluded = context.before_previous.is_some_and(|tok| {
                takes_a_type(tok.text.get())
                    || (context.seen_equal
                        && (tok.is_one_of((Kind::KwIf, Kind::KwWhile))
                            || tok.ends_sequence((Kind::KwConstexpr, Kind::KwIf))))
            });
            return !is_excluded;
        }
        let comma_separated = previous.is_one_of((Kind::LParen, Kind::Comma))
            && self.format_tok.is_one_of((Kind::Comma, Kind::RParen));
        if comma_separated
            && !previous.ends_sequence((Kind::Comma, Kind::Ellipsis))
            && !(self.format_tok.is(Kind::Comma)
                && self.tokens.peek_next_token().is(Kind::Ellipsis))
        {
            return !splits_template_arguments(context);
        }
        let is_decltype_auto = self
            .nested_lambdas
            .last()
            .copied()
            .unwrap_or(self.is_decltype_auto_function);
        self.style.remove_parentheses == RemoveParenthesesStyle::ReturnStatement
            && !is_decltype_auto
            && previous.is_one_of((Kind::KwReturn, Kind::KwCoReturn))
            && self.format_tok.is(Kind::Semi)
    }

    pub(super) fn parse_square(&mut self, lambda_introducer: bool) {
        if is_too_deep_to_parse() {
            self.next_token();
            return;
        }
        if !lambda_introducer && self.try_to_parse_lambda() {
            return;
        }
        loop {
            match self.format_tok.kind.get() {
                Kind::LParen => {
                    self.parse_parens(TT::Unknown, false);
                }
                Kind::RSquare => {
                    self.next_token();
                    return;
                }
                Kind::RBrace => return,
                Kind::LSquare => self.parse_square(false),
                Kind::LBrace => {
                    if !self.try_to_parse_braced_list() {
                        self.parse_child_block();
                    }
                }
                Kind::At | Kind::Colon => {
                    self.next_token();
                    if self.format_tok.is(Kind::LBrace) {
                        self.next_token();
                        self.parse_braced_list(false, false);
                    }
                }
                _ => self.next_token(),
            }
            if self.eof() {
                return;
            }
        }
    }
}
