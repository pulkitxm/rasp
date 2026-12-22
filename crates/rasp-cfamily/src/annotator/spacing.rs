/*! Spaces between tokens, ported from `clang/lib/Format/TokenAnnotator.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use super::TokenAnnotator;
use crate::annotating_parser::{
    can_be_objc_selector_component, is_keyword_with_condition, starts_with_init_statement,
};
use crate::kinds::{Kind, Kw, ObjC, Pp, Prec, TT};
use crate::line::{Line, LineType};
use crate::style::{
    BitFieldColonSpacingStyle, BracedListStyle, FormatStyle, LanguageKind, LanguageStandard,
    PointerAlignmentStyle, SpaceAroundPointerQualifiersStyle, SpaceBeforeParensStyle,
    SpaceInEmptyBracesStyle, SpacesInAnglesStyle, SpacesInParensStyle,
};
use crate::token::{BlockKind, FormatToken, OptTok, Tok, same_tok};

fn space_required_for_array_initializer_l_square(l_square: Tok<'_>, style: &FormatStyle) -> bool {
    style.spaces_in_container_literals
        || (style.is_proto()
            && style.cpp11_braced_list_style == BracedListStyle::Block
            && l_square.ends_sequence((Kind::LSquare, Kind::Colon, TT::SelectorName)))
}

fn is_compound_literal(tok: Tok<'_>) -> bool {
    if tok.is_not(Kind::LParen) {
        return false;
    }
    let Some(r_paren) = tok.matching() else {
        return false;
    };
    r_paren
        .nxt()
        .is_some_and(|next| next.is(Kind::LBrace) && next.is(BlockKind::BracedInit))
}

impl TokenAnnotator<'_> {
    fn space_required_before_parens(&self, right: Tok<'_>) -> bool {
        let style = self.style;
        if style.space_before_parens == SpaceBeforeParensStyle::Always {
            return true;
        }
        if right.is(TT::OverloadedOperatorLParen)
            && style.space_before_parens_options.after_overloaded_operator
        {
            return true;
        }
        style
            .space_before_parens_options
            .before_non_empty_parentheses
            && right.parameter_count.get() > 0
    }

    fn should_add_spaces_in_angles(&self, right: Tok<'_>) -> bool {
        match self.style.spaces_in_angles {
            SpacesInAnglesStyle::Always => true,
            SpacesInAnglesStyle::Leave => right.has_whitespace_before(),
            SpacesInAnglesStyle::Never => false,
        }
    }

    fn space_required_between<'a>(&self, line: Line<'a>, left: Tok<'a>, right: Tok<'a>) -> bool {
        let style = self.style;
        if left.is(Kind::KwReturn) && right.is_none_of((Kind::Semi, Kind::RParen, Kind::Hashhash)) {
            return true;
        }
        if left.is(Kind::KwThrow) && right.is(Kind::LParen) && right.matching().is(TT::CastRParen) {
            return true;
        }
        if style.objc_space_after_property
            && line.is(LineType::ObjCProperty)
            && left.is(ObjC::Property)
        {
            return true;
        }
        if right.is(Kind::Hashhash) {
            return left.is(Kind::Hash);
        }
        if left.is_one_of((Kind::Hashhash, Kind::Hash)) {
            return right.is(Kind::Hash);
        }
        if style.spaces_in_parens == SpacesInParensStyle::Custom {
            if left.is(Kind::LParen) && right.is(Kind::RParen) {
                return style.spaces_in_parens_options.in_empty_parentheses;
            }
            if style.spaces_in_parens_options.except_double_parentheses
                && left.is(Kind::RParen)
                && right.is(Kind::RParen)
                && let Some(inner_l_paren) = left.matching()
                && same_tok(inner_l_paren.prev(), right.matching())
            {
                inner_l_paren.spaces_required_before.set(0);
                return false;
            }
            let left_paren = if left.is(Kind::LParen) {
                Some(left)
            } else if right.is(Kind::RParen) {
                right.matching()
            } else {
                None
            };
            if left_paren.is_some_and(|left_paren| {
                left_paren.is(TT::ConditionLParen)
                    || left_paren.prev().is_some_and(is_keyword_with_condition)
            }) {
                return style.spaces_in_parens_options.in_conditional_statements;
            }
        }

        if left.is(Kind::KwAuto)
            && right.is_one_of((TT::LambdaLBrace, TT::FunctionLBrace, TT::FunctionTypeLParen))
        {
            return true;
        }

        if left.is(Kind::KwAuto) && right.is_one_of((Kind::LParen, Kind::LBrace)) {
            return false;
        }

        let before_left = left.prev();

        if right.is(Kind::LParen) && left.is(Kind::KwCoAwait) && before_left.is(Kind::KwOperator) {
            return false;
        }
        if left.is_one_of((Kind::KwCoAwait, Kind::KwCoYield, Kind::KwCoReturn))
            && right.is_none_of((Kind::Semi, Kind::RParen))
        {
            return true;
        }

        if left.is(Kind::LParen) || right.is(Kind::RParen) {
            return if right.is(TT::CastRParen) || left.matching().is(TT::CastRParen) {
                style.spaces_in_parens_options.in_cstyle_casts
            } else {
                style.spaces_in_parens_options.other
            };
        }
        if right.is_one_of((Kind::Semi, Kind::Comma)) {
            return false;
        }
        if right.is(Kind::Less) && line.is(LineType::ObjCDecl) {
            let is_lightweight_generic = right
                .matching()
                .is_some_and(|matching| matching.nxt().is(Kind::Colon));
            return !is_lightweight_generic && style.objc_space_before_protocol_list;
        }
        if right.is(Kind::Less) && left.is(Kind::KwTemplate) {
            return style.space_after_template_keyword;
        }
        if left.is_one_of((Kind::Exclaim, Kind::Tilde)) {
            return false;
        }
        if left.is(Kind::At)
            && right.is_one_of((
                Kind::Identifier,
                Kind::StringLiteral,
                Kind::CharConstant,
                Kind::NumericConstant,
                Kind::LParen,
                Kind::LBrace,
                Kind::KwTrue,
                Kind::KwFalse,
            ))
        {
            return false;
        }
        if left.is(Kind::Colon) {
            return left.is_none_of((TT::ObjCSelector, TT::ObjCMethodExpr));
        }
        if left.is(Kind::Coloncolon) {
            return false;
        }
        if left.is(Kind::Less) || right.is_one_of((Kind::Greater, Kind::Less)) {
            if style.is_text_proto()
                || (style.language == LanguageKind::Proto
                    && (left.is(TT::DictLiteral) || right.is(TT::DictLiteral)))
            {
                if left.is(Kind::Less) && right.is(Kind::Greater) {
                    return false;
                }
                return style.cpp11_braced_list_style == BracedListStyle::Block;
            }
            if right.is_not(TT::OverloadedOperatorLParen) {
                return false;
            }
        }
        if right.is(Kind::Ellipsis) {
            return left.kind.get().is_literal()
                || (left.is(Kind::Identifier) && before_left.is(Kind::KwCase));
        }
        if left.is(Kind::LSquare) && right.is(Kind::Amp) {
            return style.spaces_in_square_brackets;
        }
        if right.is(TT::PointerOrReference) {
            return self.space_required_before_pointer(line, left, right);
        }
        if right.is(TT::FunctionTypeLParen)
            && left.is_not(Kind::LParen)
            && (left.is_not(TT::PointerOrReference)
                || (self.token_pointer_or_reference_alignment(left)
                    != PointerAlignmentStyle::Right
                    && !line.is_multi_variable_decl_stmt.get()))
        {
            return true;
        }
        if left.is(TT::PointerOrReference) {
            return self.space_required_after_pointer(line, left, right);
        }
        if left.is(Kind::Ellipsis) && before_left.is_some_and(FormatToken::is_pointer_or_reference)
        {
            return style.pointer_alignment != PointerAlignmentStyle::Right;
        }

        if right.is(Kind::Star) && left.is(Kind::LParen) {
            return false;
        }
        if left.is(Kind::Star) && right.is_pointer_or_reference() {
            return false;
        }
        if right.is_pointer_or_reference()
            && let Some(result) = self.space_in_conversion_operator(left)
        {
            return result;
        }
        if left.is(Kind::LSquare) {
            return (left.is(TT::ArrayInitializerLSquare)
                && right.is_not(Kind::RSquare)
                && space_required_for_array_initializer_l_square(left, style))
                || (left.is_one_of((
                    TT::ArraySubscriptLSquare,
                    TT::StructuredBindingLSquare,
                    TT::LambdaLSquare,
                )) && style.spaces_in_square_brackets
                    && right.is_not(Kind::RSquare));
        }
        if right.is(Kind::RSquare) {
            return right.matching().is_some_and(|matching| {
                (matching.is(TT::ArrayInitializerLSquare)
                    && space_required_for_array_initializer_l_square(matching, style))
                    || (style.spaces_in_square_brackets
                        && matching.is_one_of((
                            TT::ArraySubscriptLSquare,
                            TT::StructuredBindingLSquare,
                            TT::LambdaLSquare,
                        )))
            });
        }
        if right.is(Kind::LSquare)
            && right.is_none_of((
                TT::ObjCMethodExpr,
                TT::LambdaLSquare,
                TT::DesignatedInitializerLSquare,
                TT::StructuredBindingLSquare,
                TT::AttributeLSquare,
            ))
            && left.is_none_of((Kind::NumericConstant, TT::DictLiteral))
            && !(left.is_not(Kind::RSquare)
                && style.space_before_square_brackets
                && right.is(TT::ArraySubscriptLSquare))
        {
            return false;
        }
        if (left.is(Kind::LBrace) && left.is_not(BlockKind::Block))
            || (right.is(Kind::RBrace) && right.matching().is_some_not(BlockKind::Block))
        {
            return style.cpp11_braced_list_style == BracedListStyle::Block
                || style.spaces_in_parens_options.other;
        }
        if left.is(TT::BlockComment) {
            return !left.text.get().ends_with("=*/");
        }

        if left.is(TT::TemplateCloser) && right.is(TT::AttributeLSquare) {
            return true;
        }
        if right.is(Kind::LParen) {
            return self.space_required_before_l_paren(line, left, right);
        }
        if left.is(Kind::At) && right.is_not(ObjC::None) {
            return false;
        }
        if right.is(TT::UnaryOperator) {
            return left.is_none_of((Kind::LParen, Kind::LSquare, Kind::At))
                && (left.is_not(Kind::Colon) || left.is_not(TT::ObjCMethodExpr));
        }
        if (left.is_one_of((Kind::Identifier, Kind::Greater, Kind::RSquare, Kind::RParen))
            || left.is_type_name(&self.lang))
            && right.is(Kind::LBrace)
            && right.next_non_comment().is_some()
            && right.is_not(BlockKind::Block)
        {
            return false;
        }
        if left.is(Kind::Period) || right.is(Kind::Period) {
            return false;
        }
        if right.is(Kind::Hash)
            && left.is(Kind::Identifier)
            && matches!(
                left.text.get(),
                "L" | "u" | "U" | "u8" | "LR" | "uR" | "UR" | "u8R"
            )
        {
            return false;
        }
        if left.is(TT::TemplateCloser)
            && left
                .matching()
                .is_some_and(|matching| matching.prev().is((Kind::Period, Kind::Coloncolon)))
        {
            return false;
        }
        if left.is(TT::TemplateCloser) && right.is(Kind::LSquare) {
            return false;
        }
        if left.is(Kind::LBrace) && left.ends_sequence((TT::DictLiteral, Kind::At)) {
            return false;
        }
        if right.is(Kind::RBrace)
            && right
                .matching()
                .is_some_and(|matching| matching.ends_sequence((TT::DictLiteral, Kind::At)))
        {
            return false;
        }
        if right.is(TT::TrailingAnnotation)
            && right.is_one_of((Kind::Amp, Kind::Ampamp))
            && left.is_one_of((Kind::KwConst, Kind::KwVolatile))
            && right.nxt().is_none_or(|next| next.is(Kind::Semi))
        {
            return self.token_reference_alignment() != PointerAlignmentStyle::Left;
        }

        true
    }

    fn space_required_before_pointer<'a>(
        &self,
        line: Line<'a>,
        left: Tok<'a>,
        right: Tok<'a>,
    ) -> bool {
        let style = self.style;
        if left.is(Kind::RParen) && line.might_be_function_decl.get() {
            let Some(l_paren) = left.matching() else {
                return true;
            };
            if l_paren.previous_non_comment().is_none() || left.is_not(TT::TypeDeclarationParen) {
                return true;
            }
        }
        if matches!(
            style.space_around_pointer_qualifiers,
            SpaceAroundPointerQualifiersStyle::After | SpaceAroundPointerQualifiersStyle::Both
        ) && (left.is(TT::AttributeRParen) || left.can_be_pointer_or_reference_qualifier())
        {
            return true;
        }
        if left.kind.get().is_literal() {
            return true;
        }
        if left.is_type_or_identifier(&self.lang)
            && right
                .nxt()
                .is_some_and(|next| next.nxt().is(TT::RangeBasedForLoopColon))
        {
            return self.token_pointer_or_reference_alignment(right) != PointerAlignmentStyle::Left;
        }
        left.is_none_of((TT::PointerOrReference, Kind::LParen))
            && (self.token_pointer_or_reference_alignment(right) != PointerAlignmentStyle::Left
                || (line.is_multi_variable_decl_stmt.get()
                    && (left.nesting_level.get() == 0
                        || (left.nesting_level.get() == 1 && starts_with_init_statement(line)))))
    }

    fn space_required_after_pointer<'a>(
        &self,
        line: Line<'a>,
        left: Tok<'a>,
        right: Tok<'a>,
    ) -> bool {
        let style = self.style;
        let before_left = left.prev();
        if matches!(
            style.space_around_pointer_qualifiers,
            SpaceAroundPointerQualifiersStyle::Before | SpaceAroundPointerQualifiersStyle::Both
        ) && right.can_be_pointer_or_reference_qualifier()
        {
            return true;
        }
        if right.kind.get().is_literal() {
            return true;
        }
        if right.is(TT::BlockComment) {
            return true;
        }
        if right.is_one_of((
            Kw::Override,
            Kw::Final,
            Kind::KwNoexcept,
            TT::RequiresClause,
        )) && right.is_not(TT::StartOfName)
        {
            return true;
        }
        if right.is(Kind::LBrace) && right.is(BlockKind::Block) {
            return true;
        }
        if before_left.is_some_and(|tok| tok.is_type_or_identifier(&self.lang))
            && right.nxt().is(TT::RangeBasedForLoopColon)
        {
            return self.token_pointer_or_reference_alignment(left) != PointerAlignmentStyle::Right;
        }
        if right.is_one_of((
            TT::PointerOrReference,
            TT::ArraySubscriptLSquare,
            Kind::LParen,
        )) {
            return false;
        }
        if self.token_pointer_or_reference_alignment(left) == PointerAlignmentStyle::Right {
            return false;
        }
        let line_nesting_level = line.first.nesting_level.get();
        if line.is_multi_variable_decl_stmt.get()
            && (left.nesting_level.get() == line_nesting_level
                || (left.nesting_level.get() == line_nesting_level.wrapping_add(1)
                    && starts_with_init_statement(line)))
        {
            return false;
        }
        let Some(before_left) = before_left else {
            return false;
        };
        if before_left.is(Kind::Coloncolon) {
            if left.is_not(Kind::Star) {
                return false;
            }
            if !right.starts_sequence((Kind::Identifier, Kind::RParen)) {
                return true;
            }
            return right
                .nxt()
                .and_then(FormatToken::matching)
                .is_none_or_not(TT::FunctionTypeLParen);
        }
        before_left.is_none_of((Kind::LParen, Kind::LSquare))
    }

    fn space_in_conversion_operator(&self, left: Tok<'_>) -> Option<bool> {
        let style = self.style;
        let mut cursor = Some(left);
        while let Some(previous) = cursor
            && previous.is_not(Kind::KwOperator)
        {
            if previous.is(Kind::Identifier) || previous.is_type_name(&self.lang) {
                cursor = previous.previous_non_comment();
                continue;
            }
            if previous.is(TT::TemplateCloser)
                && let Some(opener) = previous.matching()
            {
                cursor = opener.previous_non_comment();
                continue;
            }
            if previous.is(Kind::Coloncolon) {
                cursor = previous.previous_non_comment();
                continue;
            }
            break;
        }
        let previous = cursor?;
        if previous.ends_sequence((Kind::KwOperator,)) {
            return Some(style.pointer_alignment != PointerAlignmentStyle::Left);
        }
        if previous.is_one_of((Kind::KwConst, Kind::KwVolatile)) {
            return Some(
                style.pointer_alignment != PointerAlignmentStyle::Left
                    || matches!(
                        style.space_around_pointer_qualifiers,
                        SpaceAroundPointerQualifiersStyle::After
                            | SpaceAroundPointerQualifiersStyle::Both
                    ),
            );
        }
        None
    }

    fn space_required_before_l_paren<'a>(
        &self,
        line: Line<'a>,
        left: Tok<'a>,
        right: Tok<'a>,
    ) -> bool {
        let style = self.style;
        let options = &style.space_before_parens_options;
        let before_left = left.prev();
        if line.might_be_function_decl.get() && right.is(TT::FunctionDeclarationLParen) {
            if self.space_required_before_parens(right) {
                return true;
            }
            return if line.might_be_function_definition() {
                options.after_function_definition_name
            } else {
                options.after_function_declaration_name
            };
        }
        if left.is(TT::TemplateCloser) && right.is_not(TT::FunctionTypeLParen) {
            return self.space_required_before_parens(right);
        }
        if left.is_one_of((TT::RequiresClause, TT::RequiresClauseInARequiresExpression)) {
            return options.after_requires_in_clause || self.space_required_before_parens(right);
        }
        if left.is(TT::RequiresExpression) {
            return options.after_requires_in_expression
                || self.space_required_before_parens(right);
        }
        if left.is_one_of((TT::AttributeRParen, TT::AttributeRSquare)) {
            return true;
        }
        if left.is(TT::ForEachMacro) {
            return options.after_foreach_macros || self.space_required_before_parens(right);
        }
        if left.is(TT::IfMacro) {
            return options.after_if_macros || self.space_required_before_parens(right);
        }
        if style.space_before_parens == SpaceBeforeParensStyle::Custom
            && left.is_placement_operator()
            && right.is_not(TT::OverloadedOperatorLParen)
            && !(line.might_be_function_decl.get() && left.is(TT::FunctionDeclarationName))
        {
            return options.after_placement_operator || right.matching().is(TT::CastRParen);
        }
        if line.is(LineType::ObjCDecl) {
            return true;
        }
        if left.is(Kind::Semi) {
            return true;
        }
        if left.is_one_of((
            Pp::Elif,
            Kind::KwFor,
            Kind::KwWhile,
            Kind::KwSwitch,
            Kind::KwCase,
            TT::ForEachMacro,
            TT::ObjCForIn,
        )) || left.is_if_with(!line.is(LineType::PreprocessorDirective))
            || right.is(TT::ConditionLParen)
        {
            return options.after_control_statements || self.space_required_before_parens(right);
        }

        if right.is(TT::OverloadedOperatorLParen) {
            return self.space_required_before_parens(right);
        }

        if !line.is(LineType::PreprocessorDirective)
            && left.is(Kind::RSquare)
            && left.matching().is(TT::LambdaLSquare)
        {
            return options.after_function_definition_name
                || self.space_required_before_parens(right);
        }
        if before_left.is_none_or_not((Kind::Period, Kind::Arrow)) {
            if left.is_one_of((Kind::KwTry, Kw::UuExcept, Kind::KwCatch)) {
                return options.after_control_statements
                    || self.space_required_before_parens(right);
            }
            if left.is_placement_operator()
                || (left.is(Kind::RSquare)
                    && left
                        .matching()
                        .is_some_and(|matching| matching.prev().is(Kind::KwDelete)))
            {
                return style.space_before_parens != SpaceBeforeParensStyle::Never
                    || self.space_required_before_parens(right);
            }
        }
        if left.is(Kind::KwSizeof) && is_compound_literal(right) {
            return true;
        }
        if !line.is(LineType::PreprocessorDirective)
            && (left.has_ident.get() || left.is(Kind::RParen))
        {
            return self.space_required_before_parens(right);
        }
        false
    }

    pub(super) fn space_required_before<'a>(&self, line: Line<'a>, right: Tok<'a>) -> bool {
        let style = self.style;
        let Some(left) = right.prev() else {
            return false;
        };

        if left.finalized.get() {
            return right.has_whitespace_before();
        }

        if right.has_ident.get() && left.has_ident.get() {
            return true;
        }

        if left.is(Kind::Star) && right.is(Kind::Comment) {
            return true;
        }

        if left.is(Kind::LBrace) && right.is(Kind::RBrace) && left.children.borrow().is_empty() {
            if left.is(BlockKind::Block) {
                return style.space_in_empty_braces != SpaceInEmptyBracesStyle::Never;
            }
            if style.cpp11_braced_list_style != BracedListStyle::Block {
                return style.spaces_in_parens == SpacesInParensStyle::Custom
                    && style.spaces_in_parens_options.in_empty_parentheses;
            }
            return style.space_in_empty_braces == SpaceInEmptyBracesStyle::Always;
        }

        let language_specific = if self.is_cpp {
            self.space_required_before_cpp(line, left, right)
        } else if style.is_proto() {
            self.space_required_before_proto(left, right)
        } else {
            None
        };
        if let Some(result) = language_specific {
            return result;
        }

        if left.is(TT::ImplicitStringLiteral) {
            return right.has_whitespace_before();
        }
        if line.is(LineType::ObjCMethodDecl) {
            if left.is(TT::ObjCMethodSpecifier) {
                return style.objc_space_after_method_declaration_prefix;
            }
            if left.is(Kind::RParen)
                && left.is_not(TT::AttributeRParen)
                && can_be_objc_selector_component(right)
            {
                return false;
            }
        }
        if line.is(LineType::ObjCProperty) && (right.is(Kind::Equal) || left.is(Kind::Equal)) {
            return false;
        }

        if right.is_one_of((TT::TrailingReturnArrow, TT::LambdaArrow))
            || left.is_one_of((TT::TrailingReturnArrow, TT::LambdaArrow))
        {
            return true;
        }
        if left.is(Kind::Comma)
            && right.is_not(TT::OverloadedOperatorLParen)
            && (left.children.borrow().is_empty() || !left.macro_parent.get())
        {
            return true;
        }
        if right.is(Kind::Comma) {
            return false;
        }
        if right.is(TT::ObjCBlockLParen) {
            return true;
        }
        if right.is(TT::CtorInitializerColon) {
            return style.space_before_ctor_initializer_colon;
        }
        if right.is(TT::InheritanceColon) && !style.space_before_inheritance_colon {
            return false;
        }
        if right.is(TT::EnumUnderlyingTypeColon) && !style.space_before_enum_underlying_type_colon {
            return false;
        }
        if right.is(TT::RangeBasedForLoopColon) && !style.space_before_range_based_for_loop_colon {
            return false;
        }
        if left.is(TT::BitFieldColon) {
            return matches!(
                style.bit_field_colon_spacing,
                BitFieldColonSpacingStyle::Both | BitFieldColonSpacingStyle::After
            );
        }
        if right.is(Kind::Colon) {
            return self.space_required_before_colon(left, right);
        }
        if (left.is_one_of((Kind::Minus, Kind::Minusminus))
            && right.is_one_of((Kind::Minus, Kind::Minusminus)))
            || (left.is_one_of((Kind::Plus, Kind::Plusplus))
                && right.is_one_of((Kind::Plus, Kind::Plusplus)))
        {
            return true;
        }
        if left.is(TT::UnaryOperator) {
            if left.is(Kind::Amp) && right.is(Kind::RSquare) {
                return style.spaces_in_square_brackets;
            }
            if left.is_not(Kind::Exclaim) {
                return false;
            }
            if left.text.get() == "!" {
                return style.space_after_logical_not;
            }
            return right.is_one_of((Kind::Coloncolon, TT::UnaryOperator))
                || (right.is(Kind::LParen) && style.space_before_parens_options.after_not);
        }

        if left.is(TT::CastRParen) {
            return style.space_after_cstyle_cast
                || right.is_one_of((TT::BinaryOperator, TT::SelectorName));
        }

        if left.is(Kind::Greater) && right.is(Kind::Greater) {
            if style.is_text_proto()
                || (style.language == LanguageKind::Proto && left.is(TT::DictLiteral))
            {
                return style.cpp11_braced_list_style == BracedListStyle::Block;
            }
            return right.is(TT::TemplateCloser)
                && left.is(TT::TemplateCloser)
                && (style.standard < LanguageStandard::Cpp11
                    || self.should_add_spaces_in_angles(right));
        }
        if right.is_one_of((Kind::Arrow, Kind::Arrowstar, Kind::Periodstar))
            || left.is_one_of((Kind::Arrow, Kind::Period, Kind::Arrowstar, Kind::Periodstar))
            || (right.is(Kind::Period) && right.is_not(TT::DesignatedInitializerPeriod))
        {
            return false;
        }
        if !style.space_before_assignment_operators
            && left.is_not(TT::TemplateCloser)
            && right.precedence() == Prec::Assignment
        {
            return false;
        }
        if right.is(Kind::Coloncolon) && left.is(Kind::Identifier) {
            return left.is_possible_macro(true) && right.has_whitespace_before();
        }
        if right.is(Kind::Coloncolon)
            && left.is_none_of((Kind::LBrace, Kind::Comment, Kind::LParen))
        {
            return (left.is(TT::TemplateOpener)
                && (style.standard < LanguageStandard::Cpp11
                    || self.should_add_spaces_in_angles(right)))
                || left.is_none_of((
                    Kind::LParen,
                    Kind::RParen,
                    Kind::LSquare,
                    Kind::KwUuSuper,
                    TT::TemplateOpener,
                    TT::TemplateCloser,
                ))
                || (left.is(Kind::LParen) && style.spaces_in_parens_options.other);
        }
        if left.is(TT::TemplateOpener) != right.is(TT::TemplateCloser) {
            return self.should_add_spaces_in_angles(right);
        }
        if left.is(Kind::RParen)
            && left.is_not(TT::TypeDeclarationParen)
            && right.is(TT::PointerOrReference)
            && right.is_one_of((Kind::Amp, Kind::Ampamp))
        {
            return true;
        }
        if right.is(TT::StructuredBindingLSquare) {
            return left.is_none_of((Kind::Amp, Kind::Ampamp))
                || self.token_reference_alignment() != PointerAlignmentStyle::Right;
        }
        if right.nxt().is(TT::StructuredBindingLSquare)
            && right.is_one_of((Kind::Amp, Kind::Ampamp))
        {
            return self.token_reference_alignment() != PointerAlignmentStyle::Left;
        }
        if (right.is(TT::BinaryOperator) && left.is_not(Kind::LParen))
            || (left.is_one_of((TT::BinaryOperator, TT::EnumEqual, TT::ConditionalExpr))
                && right.is_not(Kind::RParen))
        {
            return true;
        }
        if right.is(TT::TemplateOpener)
            && left.is(Kind::RParen)
            && left.matching().is(TT::OverloadedOperatorLParen)
        {
            return false;
        }
        if right.is(Kind::Less) && left.is_not(Kind::LParen) && line.is(LineType::ImportStatement) {
            return true;
        }
        if right.is(TT::TrailingUnaryOperator) {
            return false;
        }
        if left.is(TT::RegexLiteral) {
            return false;
        }
        self.space_required_between(line, left, right)
    }

    fn space_required_before_cpp<'a>(
        &self,
        line: Line<'a>,
        left: Tok<'a>,
        right: Tok<'a>,
    ) -> Option<bool> {
        let style = self.style;
        let before_left = left.prev();
        if left.is(TT::OverloadedOperator)
            && right.is_one_of((TT::TemplateOpener, TT::TemplateCloser))
        {
            return Some(true);
        }
        if right.is(Kind::Period) && left.is(Kind::NumericConstant) {
            return Some(true);
        }
        if left.is(Kw::Import)
            && right.is_one_of((Kind::Less, Kind::Ellipsis))
            && before_left.is_none_or(|tok| tok.is(Kind::KwExport))
        {
            return Some(true);
        }
        if left.is(Kw::Import) && right.is(TT::ModulePartitionColon) {
            return Some(true);
        }

        if right.is(TT::AfterPPDirective) {
            return Some(true);
        }

        if left.is(Kind::Identifier) && right.is(TT::ModulePartitionColon) {
            return Some(false);
        }
        if left.is(TT::ModulePartitionColon) && right.is(Kind::Identifier) {
            return Some(false);
        }
        if left.is(Kind::Ellipsis) && right.is(Kind::Identifier) && line.first.is(Kw::Import) {
            return Some(false);
        }
        if left.is_one_of((TT::AttributeRParen, TT::AttributeMacro)) && right.is(Kind::Coloncolon) {
            return Some(true);
        }

        if left.is(Kind::KwOperator) {
            return Some(right.is(Kind::Coloncolon) || style.space_after_operator_keyword);
        }
        if right.is(Kind::LBrace)
            && right.is(BlockKind::BracedInit)
            && !left.opens_scope()
            && style.space_before_cpp11_braced_list
        {
            return Some(true);
        }
        if left.is(Kind::Less) && left.is(TT::OverloadedOperator) && right.is(TT::TemplateOpener) {
            return Some(true);
        }
        if left.is(Kind::Identifier) && right.is(Kind::NumericConstant) {
            return Some(!right.text.get().starts_with('.'));
        }
        if left.has_ident.get() && right.kind.get().is_literal() {
            return Some(true);
        }
        None
    }

    fn space_required_before_proto<'a>(&self, left: Tok<'a>, right: Tok<'a>) -> Option<bool> {
        if right.is(Kind::Period)
            && !left.prev().is(Kind::Period)
            && left.is_one_of((Kw::Optional, Kw::Required, Kw::Repeated, Kw::Extend))
        {
            return Some(true);
        }
        if right.is(Kind::LParen) && left.is_one_of((Kw::Returns, Kw::Option)) {
            return Some(true);
        }
        if right.is_one_of((Kind::LBrace, Kind::Less)) && left.is(TT::SelectorName) {
            return Some(true);
        }
        if left.is(Kind::Slash) || right.is(Kind::Slash) {
            return Some(false);
        }
        if left.matching().is(TT::ProtoExtensionLSquare)
            && right.is_one_of((Kind::LBrace, Kind::Less))
        {
            return Some(self.style.cpp11_braced_list_style == BracedListStyle::Block);
        }
        if left.is(Kind::Percent) {
            return Some(false);
        }
        if left.is(Kind::NumericConstant) && right.is(Kind::Percent) {
            return Some(right.has_whitespace_before());
        }
        None
    }

    fn space_required_before_colon(&self, left: Tok<'_>, right: Tok<'_>) -> bool {
        let style = self.style;
        if right.is(TT::CaseLabelColon) {
            return style.space_before_case_colon;
        }
        if right.is(TT::GotoLabelColon) {
            return false;
        }
        if right.next_non_comment().is_none() {
            return false;
        }
        if right.is_one_of((TT::ObjCSelector, TT::ObjCMethodExpr)) {
            return false;
        }
        if left.is(Kind::Question) {
            return false;
        }
        if right.is(TT::InlineASMColon) && left.is(Kind::Coloncolon) {
            return false;
        }
        if right.is(TT::DictLiteral) {
            return style.spaces_in_container_literals;
        }
        if right.is(TT::AttributeColon) {
            return false;
        }
        if right.is(TT::GenericSelectionColon) {
            return false;
        }
        if right.is(TT::BitFieldColon) {
            return matches!(
                style.bit_field_colon_spacing,
                BitFieldColonSpacingStyle::Both | BitFieldColonSpacingStyle::Before
            );
        }
        true
    }
}
