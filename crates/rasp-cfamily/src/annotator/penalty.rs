/*! Penalties for breaking before a token, ported from `clang/lib/Format/TokenAnnotator.cpp` of
LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use super::TokenAnnotator;
use crate::kinds::{Kind, Prec, TT};
use crate::line::{Line, LineType};
use crate::style::{BracedListStyle, LanguageKind};
use crate::token::{FormatToken, OptTok, Tok};

impl TokenAnnotator<'_> {
    pub(super) fn split_penalty(
        &self,
        line: Line<'_>,
        right: Tok<'_>,
        in_function_decl: bool,
    ) -> u32 {
        let style = self.style;
        let Some(left) = right.prev() else {
            return 0;
        };

        if left.is(Kind::Semi) {
            return 0;
        }

        if style.language == LanguageKind::Proto {
            if right.is(Kind::LSquare) {
                return 1;
            }
            if right.is(Kind::Period) {
                return 500;
            }
        }

        if right.is(Kind::Identifier) && right.nxt().is(TT::DictLiteral) {
            return 1;
        }
        if right.is(Kind::LSquare) {
            if left.is(Kind::RSquare) {
                return 200;
            }
            if right.is(TT::LambdaLSquare) && left.is(Kind::Equal) {
                return 35;
            }
            if right.is_none_of((
                TT::ObjCMethodExpr,
                TT::LambdaLSquare,
                TT::ArrayInitializerLSquare,
                TT::DesignatedInitializerLSquare,
                TT::AttributeLSquare,
            )) {
                return 500;
            }
        }

        if left.is(Kind::Coloncolon) {
            return style.penalty_break_scope_resolution;
        }
        if right.is_one_of((
            TT::StartOfName,
            TT::FunctionDeclarationName,
            Kind::KwOperator,
        )) {
            if line.starts_with((Kind::KwFor,)) && right.part_of_multi_variable_decl_stmt.get() {
                return 3;
            }
            if left.is(TT::StartOfName) {
                return 110;
            }
            if in_function_decl && right.nesting_level.get() == 0 {
                return style.penalty_return_type_on_its_own_line;
            }
            return 200;
        }
        if right.is(TT::PointerOrReference) {
            return 190;
        }
        if right.is(TT::LambdaArrow) {
            return 110;
        }
        if left.is(Kind::Equal) && right.is(Kind::LBrace) {
            return 160;
        }
        if left.is(TT::CastRParen) {
            return 100;
        }
        if left.is_one_of((Kind::KwClass, Kind::KwStruct, Kind::KwUnion)) {
            return 5000;
        }
        if left.is(Kind::Comment) {
            return 1000;
        }

        if left.is_one_of((
            TT::RangeBasedForLoopColon,
            TT::InheritanceColon,
            TT::CtorInitializerColon,
        )) {
            return 2;
        }

        if right.is_member_access() {
            let penalty = style.penalty_break_before_member_access;
            return if right
                .next_operator
                .get()
                .and_then(FormatToken::prev)
                .is_some_and(FormatToken::closes_scope)
            {
                penalty.min(35)
            } else {
                penalty
            };
        }

        if right.is(TT::TrailingAnnotation) && right.nxt().is_none_or_not(Kind::LParen) {
            if line.starts_with((TT::ObjCMethodSpecifier,)) {
                return 10;
            }
            let base = if left.is(Kind::RParen) { 100 } else { 120 };
            let is_short_annotation = right.text.get().len() < 10;
            return if is_short_annotation { base + 50 } else { base };
        }

        if line.starts_with((Kind::KwFor,)) && left.is(Kind::Equal) {
            return 4;
        }

        if right.is(TT::SelectorName) {
            return 0;
        }
        if left.is(Kind::Colon) {
            if left.is(TT::ObjCMethodExpr) {
                return if line.might_be_function_decl.get() {
                    50
                } else {
                    500
                };
            }
            if left.is(TT::ObjCSelector) {
                return 500;
            }
        }

        if line.is(LineType::ObjCDecl)
            && left.is(Kind::LParen)
            && left.prev().is((Kind::Identifier, Kind::Greater))
        {
            return 500;
        }

        if left.is(Kind::LParen) && style.penalty_break_open_parenthesis != 0 {
            return style.penalty_break_open_parenthesis;
        }
        if left.is(Kind::LParen) && in_function_decl && style.align_after_open_bracket {
            return 100;
        }
        if left.is(Kind::LParen)
            && left.prev().is_some_and(|previous| {
                previous.is_one_of((Kind::KwFor, Kind::KwUGeneric)) || previous.is_if()
            })
        {
            return 1000;
        }
        if left.is(Kind::Equal) && in_function_decl {
            return 110;
        }
        if right.is(Kind::RBrace) {
            return 1;
        }
        if left.is(TT::TemplateOpener) {
            return 100;
        }
        if left.opens_scope() {
            if !style.align_after_open_bracket
                && (left.parameter_count.get() <= 1 || style.allow_all_arguments_on_next_line)
            {
                return 0;
            }
            if left.is(Kind::LBrace) && style.cpp11_braced_list_style == BracedListStyle::Block {
                return 19;
            }
            return if left.parameter_count.get() > 1 {
                style.penalty_break_before_first_call_parameter
            } else {
                19
            };
        }

        self.split_penalty_around_operator(left, right)
    }

    fn split_penalty_around_operator(&self, left: Tok<'_>, right: Tok<'_>) -> u32 {
        let style = self.style;
        if left.is(TT::UnaryOperator) {
            return 60;
        }
        if left.is_one_of((Kind::Plus, Kind::Comma))
            && left.prev().is_some_and(FormatToken::is_label_string)
            && (left.next_operator.get().is_some() || left.operator_index.get() != 0)
        {
            return 50;
        }
        if right.is(Kind::Plus)
            && left.is_label_string()
            && (right.next_operator.get().is_some() || right.operator_index.get() != 0)
        {
            return 25;
        }
        if left.is(Kind::Comma) {
            return 1;
        }
        if right.is(Kind::Lessless)
            && left.is_label_string()
            && (right.next_operator.get().is_some() || right.operator_index.get() != 1)
        {
            return 25;
        }
        if right.is(Kind::Lessless) {
            if left.is_not(Kind::RParen) || right.operator_index.get() > 0 {
                return 2;
            }
            return 1;
        }
        if left.closes_template_declaration.get() {
            return style.penalty_break_template_declaration;
        }
        if left.closes_requires_clause.get() {
            return 0;
        }
        if left.is(TT::ConditionalExpr) {
            return Prec::Conditional as u32;
        }
        let mut level = left.precedence();
        if level == Prec::Unknown {
            level = right.precedence();
        }
        if level == Prec::Assignment {
            return style.penalty_break_assignment;
        }
        if level != Prec::Unknown {
            return level as u32;
        }
        3
    }
}
