/*! Enums and records, ported from `clang/lib/Format/UnwrappedLineParser.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::kinds::{Kind, Kw, TT};
use crate::style::{BraceBreakingStyle, LanguageKind};
use crate::token::{BlockKind, OptTok, Tok};

use super::blocks::should_break_before_brace;
use super::{UnwrappedLineParser, has_lowercase};

fn is_non_macro_identifier(tok: Tok<'_>) -> bool {
    tok.is(Kind::Identifier) && has_lowercase(tok)
}

impl<'a> UnwrappedLineParser<'a, '_> {
    pub(super) fn parse_enum(&mut self) -> bool {
        let initial_token = self.format_tok;
        if self.format_tok.is(Kind::KwEnum) {
            self.next_token();
        }

        if self.style.language == LanguageKind::Proto && self.format_tok.is(Kind::Equal) {
            return false;
        }

        if self.is_cpp {
            if self.format_tok.is_one_of((Kind::KwClass, Kind::KwStruct)) {
                self.next_token();
            }
            while self.format_tok.is(Kind::LSquare) {
                if !self.handle_cpp_attributes() {
                    return false;
                }
            }
        }

        while self.format_tok.has_ident.get()
            || self.format_tok.is_one_of((
                Kind::Colon,
                Kind::Coloncolon,
                Kind::Less,
                Kind::Greater,
                Kind::Comma,
                Kind::Question,
                Kind::LSquare,
            ))
        {
            if self.format_tok.is(Kind::Colon) {
                self.format_tok
                    .set_finalized_type(TT::EnumUnderlyingTypeColon);
            }
            self.next_token();
            if self.format_tok.is(Kind::LParen) {
                self.parse_parens(TT::Unknown, false);
            }
            if self.format_tok.is(Kind::Identifier) {
                self.next_token();
                if self.is_cpp && self.format_tok.is(Kind::Identifier) {
                    return false;
                }
            }
        }

        if self.format_tok.is_not(Kind::LBrace) {
            return true;
        }
        self.format_tok.set_finalized_type(TT::EnumLBrace);
        self.format_tok.block_kind.set(BlockKind::Block);

        if self.style.language == LanguageKind::Proto {
            self.parse_block(true, 1, true, true, None, false);
            return true;
        }

        let manage_whitesmiths_braces =
            self.style.break_before_braces == BraceBreakingStyle::Whitesmiths;
        let is_short = self.style.allow_short_enums_on_a_single_line;

        if !is_short
            && should_break_before_brace(
                self.style,
                initial_token,
                self.tokens.peek_next_token().is(Kind::RBrace),
            )
        {
            self.add_unwrapped_line();
            if manage_whitesmiths_braces {
                self.increase_level();
            }
        }
        self.next_token();
        if !is_short {
            self.add_unwrapped_line();
            if !manage_whitesmiths_braces {
                self.increase_level();
            }
        }
        let opening_line_index = self.current_lines().len().checked_sub(1);
        let has_error = !self.parse_braced_list(false, true);
        if !is_short && !manage_whitesmiths_braces {
            self.decrease_level();
        }
        if has_error {
            if self.format_tok.is(Kind::Semi) {
                self.next_token();
            }
            self.add_unwrapped_line();
        }
        self.set_previous_r_brace_type(TT::EnumRBrace);
        if manage_whitesmiths_braces {
            self.line.matching_opening_block_line_index = opening_line_index;
        }
        true
    }

    pub(super) fn parse_record(&mut self) {
        let initial_token = self.format_tok;
        self.next_token();

        let mut class_name: Option<Tok<'a>> = None;
        let mut is_derived = false;
        while self.format_tok.is_one_of((
            Kind::Identifier,
            Kind::Coloncolon,
            Kind::Hashhash,
            Kind::KwAlignas,
            Kind::LSquare,
        )) || self.format_tok.is_attribute()
        {
            if self.format_tok.is(Kind::LSquare) && self.handle_cpp_attributes() {
                continue;
            }
            let previous = self.format_tok;
            self.next_token();
            match self.format_tok.kind.get() {
                Kind::LParen => {
                    if !is_non_macro_identifier(previous) || previous.prev().is_tok(initial_token) {
                        self.parse_parens(TT::Unknown, false);
                    }
                }
                Kind::Coloncolon | Kind::Hashhash => {}
                _ => {
                    if class_name.is_none()
                        && previous.is(Kind::Identifier)
                        && previous.is_not(TT::AttributeMacro)
                        && (previous.text.get().len() == 1 || has_lowercase(previous))
                    {
                        class_name = Some(previous);
                    }
                }
            }
        }

        if self.format_tok.is_one_of((Kind::Colon, Kind::Less))
            && !self.parse_base_clause(&mut class_name, &mut is_derived)
        {
            return;
        }

        if self.format_tok.is(Kind::LBrace) {
            if self.parse_list_initialization(class_name, is_derived) {
                return;
            }
            if let Some(class_name) = class_name {
                class_name.set_finalized_type(TT::ClassHeadName);
            }
            let (open_brace_type, closing_brace_type) = match initial_token.kind.get() {
                Kind::KwClass => (TT::ClassLBrace, TT::ClassRBrace),
                Kind::KwStruct => (TT::StructLBrace, TT::StructRBrace),
                Kind::KwUnion => (TT::UnionLBrace, TT::UnionRBrace),
                _ => (TT::RecordLBrace, TT::RecordRBrace),
            };
            self.format_tok.set_finalized_type(open_brace_type);
            if should_break_before_brace(
                self.style,
                initial_token,
                self.tokens.peek_next_token().is(Kind::RBrace),
            ) {
                self.add_unwrapped_line();
            }
            let add_levels = if self.style.indent_access_modifiers {
                2
            } else {
                1
            };
            self.parse_block(true, add_levels, false, true, None, false);
            self.set_previous_r_brace_type(closing_brace_type);
        }
    }

    fn parse_list_initialization(&mut self, class_name: Option<Tok<'a>>, is_derived: bool) -> bool {
        let Some(class_name) = class_name else {
            return false;
        };
        if is_derived {
            return false;
        }
        self.format_tok
            .previous_non_comment()
            .is_some_and(|previous| {
                !previous.same(class_name)
                    && previous.is(Kind::Identifier)
                    && previous.is_not(Kw::Final)
            })
            && self.try_to_parse_braced_list()
    }

    fn parse_base_clause(
        &mut self,
        class_name: &mut Option<Tok<'a>>,
        is_derived: &mut bool,
    ) -> bool {
        let mut angle_nesting_level = 0i32;
        loop {
            if self.format_tok.is(Kind::Less) {
                angle_nesting_level += 1;
            } else if self.format_tok.is(Kind::Greater) {
                angle_nesting_level -= 1;
            }

            if angle_nesting_level == 0 {
                if self.format_tok.is(Kind::Colon) {
                    *is_derived = true;
                } else if !*is_derived
                    && self.format_tok.is(Kind::Identifier)
                    && self.format_tok.prev().is(Kind::Coloncolon)
                {
                    *class_name = Some(self.format_tok);
                } else if self.format_tok.is(Kind::LParen)
                    && self.format_tok.prev().is_some_and(is_non_macro_identifier)
                {
                    return true;
                }
            }
            if self.format_tok.is(Kind::LBrace) {
                if angle_nesting_level == 0
                    && self.parse_list_initialization(*class_name, *is_derived)
                {
                    return false;
                }
                self.calculate_brace_types(true);
                if !self.try_to_parse_braced_list() {
                    return true;
                }
            }
            let mut is_consumed = false;
            if self.format_tok.is(Kind::LSquare) {
                if self.format_tok.prev().is_none_or(|previous| {
                    previous.is_not(Kind::RParen) && !previous.is_type_or_identifier(&self.lang)
                }) {
                    is_consumed = !self.try_to_parse_lambda();
                } else {
                    self.parse_square(false);
                    is_consumed = true;
                }
            }
            if !is_consumed {
                if self.format_tok.is(Kind::Semi) {
                    return false;
                }
                self.next_token();
            }
            if self.eof() {
                return true;
            }
        }
    }
}
