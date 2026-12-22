/*! Required and allowed line breaks, ported from `clang/lib/Format/TokenAnnotator.cpp` of
LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use super::{TokenAnnotator, starts_next_parameter};
use crate::kinds::{Kind, Kw, ObjC, Prec, TT};
use crate::line::{Line, LineType};
use crate::style::{
    AttributeBreakingStyle, BinPackParametersStyle, BinaryOperatorStyle, BracedListStyle,
    BreakBeforeConceptDeclarationsStyle, BreakBeforeInlineASMColonStyle,
    BreakBeforeNoexceptSpecifierStyle, BreakConstructorInitializersStyle,
    BreakInheritanceListStyle, BreakTemplateDeclarationsStyle, LanguageKind,
    PackConstructorInitializersStyle, PointerAlignmentStyle, RequiresClausePositionStyle,
    ShortBlockStyle, ShortLambdaStyle, ShortRecordStyle,
};
use crate::token::{BlockKind, FormatToken, OptTok, Tok};

fn is_allman_brace(tok: Tok<'_>) -> bool {
    tok.is(Kind::LBrace)
        && tok.is(BlockKind::Block)
        && tok.is_none_of((TT::ObjCBlockLBrace, TT::LambdaLBrace, TT::DictLiteral))
}

fn is_function_argument(tok: Tok<'_>) -> bool {
    tok.matching()
        .is_some_and(|matching| matching.nxt().is((Kind::Comma, Kind::RParen, Kind::RBrace)))
}

fn is_empty_lambda_allowed(tok: Tok<'_>, short_lambda_option: ShortLambdaStyle) -> bool {
    tok.children.borrow().is_empty() && short_lambda_option != ShortLambdaStyle::None
}

fn is_allman_lambda_brace(tok: Tok<'_>) -> bool {
    tok.is(Kind::LBrace)
        && tok.is(BlockKind::Block)
        && tok.is_none_of((TT::ObjCBlockLBrace, TT::DictLiteral))
}

impl TokenAnnotator<'_> {
    pub(super) fn must_break_before<'a>(&self, line: Line<'a>, right: Tok<'a>) -> bool {
        let style = self.style;
        if right.newlines_before.get() > 1
            && style.max_empty_lines_to_keep > 0
            && (!style.remove_empty_lines_in_unwrapped_lines || right.same(line.first))
        {
            return true;
        }

        let Some(left) = right.prev() else {
            return false;
        };

        if style.break_function_declaration_parameters
            && line.might_be_function_decl.get()
            && !line.might_be_function_definition()
            && left.might_be_function_decl_paren.get()
            && left.parameter_count.get() > 0
        {
            return true;
        }

        if style.break_function_definition_parameters
            && line.might_be_function_decl.get()
            && line.might_be_function_definition()
            && left.might_be_function_decl_paren.get()
            && left.parameter_count.get() > 0
        {
            return true;
        }

        if style.pack_parameters.bin_pack == BinPackParametersStyle::AlwaysOnePerLine
            && line.might_be_function_decl.get()
            && !left.opens_scope()
            && starts_next_parameter(right, style)
        {
            return true;
        }

        let before_left = left.prev();
        let after_right = right.nxt();

        if style.break_adjacent_string_literals
            && (self.is_cpp || style.is_proto())
            && left.is_string_literal()
            && right.is_string_literal()
        {
            return true;
        }

        if line.starts_with((Kind::KwAsm,))
            && right.is(TT::InlineASMColon)
            && style.break_before_inline_asm_colon == BreakBeforeInlineASMColonStyle::Always
        {
            return true;
        }

        if style.java_script_wrap_imports || !line.is(LineType::ImportStatement) {
            let before_closing_brace = if left
                .is_one_of((Kind::LBrace, TT::ArrayInitializerLSquare))
                && left.is_not(BlockKind::Block)
                && let Some(matching) = left.matching()
            {
                matching.prev()
            } else if right
                .matching()
                .is((Kind::LBrace, TT::ArrayInitializerLSquare))
            {
                Some(left)
            } else {
                None
            };
            if before_closing_brace
                .is_some_and(|tok| tok.is(Kind::Comma) || tok.is_trailing_comment())
            {
                return true;
            }
        }

        if right.is(Kind::Comment) {
            return left.is_none_of((BlockKind::BracedInit, TT::CtorInitializerColon))
                && right.newlines_before.get() > 0
                && right.has_unescaped_newline.get();
        }
        if left.is_trailing_comment() {
            return true;
        }
        if left.is_unterminated_literal.get() {
            return true;
        }

        if before_left.is(Kind::Lessless)
            && left.is(Kind::StringLiteral)
            && right.is(Kind::Lessless)
            && after_right.is(Kind::StringLiteral)
        {
            return right.newlines_before.get() > 0;
        }

        if right.is(TT::RequiresClause)
            && matches!(
                style.requires_clause_position,
                RequiresClausePositionStyle::OwnLine
                    | RequiresClausePositionStyle::OwnLineWithBrace
                    | RequiresClausePositionStyle::WithFollowing
            )
        {
            return true;
        }
        if left.closes_template_declaration.get()
            && left
                .matching()
                .is_some_and(|matching| matching.nesting_level.get() == 0)
        {
            if right.is(Kind::KwConcept) {
                return style.break_before_concept_declarations
                    == BreakBeforeConceptDeclarationsStyle::Always;
            }
            return style.break_template_declarations == BreakTemplateDeclarationsStyle::Yes
                || (style.break_template_declarations == BreakTemplateDeclarationsStyle::Leave
                    && right.newlines_before.get() > 0);
        }
        if left.closes_requires_clause.get() {
            match style.requires_clause_position {
                RequiresClausePositionStyle::OwnLine
                | RequiresClausePositionStyle::WithPreceding => {
                    return right.is_not(Kind::Semi);
                }
                RequiresClausePositionStyle::OwnLineWithBrace => {
                    return right.is_none_of((Kind::Semi, Kind::LBrace));
                }
                RequiresClausePositionStyle::WithFollowing
                | RequiresClausePositionStyle::SingleLine => {}
            }
        }
        if self.must_break_at_initializers(left, right) {
            return true;
        }
        if right.is(Kind::StringLiteral) && right.text.get().starts_with("R\"") {
            return right.is_multiline.get() && right.newlines_before.get() > 0;
        }
        if (left.is(Kind::LBrace) || (left.is(Kind::Less) && before_left.is(Kind::Equal)))
            && right.nesting_level.get() == 1
            && style.language == LanguageKind::Proto
        {
            return true;
        }
        if right.is(TT::InlineASMBrace) {
            return right.has_unescaped_newline.get();
        }

        if (is_allman_brace(left) || is_allman_brace(right))
            && let Some(result) = self.must_break_at_allman_brace(line, right)
        {
            return result;
        }

        if left.is(TT::ObjCBlockLBrace)
            && style.allow_short_blocks_on_a_single_line == ShortBlockStyle::Never
        {
            return true;
        }

        if left.is_one_of((TT::AttributeRParen, TT::AttributeMacro)) && right.is(TT::ObjCDecl) {
            return true;
        }

        if left.is(TT::LambdaLBrace) {
            let short_lambda_option = style.allow_short_lambdas_on_a_single_line;
            if is_function_argument(left) && short_lambda_option == ShortLambdaStyle::Inline {
                return false;
            }

            if short_lambda_option == ShortLambdaStyle::None
                || short_lambda_option == ShortLambdaStyle::Inline
                || (!left.children.borrow().is_empty()
                    && short_lambda_option == ShortLambdaStyle::Empty)
            {
                return true;
            }
        }

        if style.brace_wrapping.before_lambda_body
            && right.is(TT::LambdaLBrace)
            && (left.is_pointer_or_reference() || left.is(TT::TemplateCloser))
        {
            return true;
        }

        if right.is(TT::ProtoExtensionLSquare) {
            return true;
        }

        if style.is_proto()
            && right.is(TT::SelectorName)
            && right.is_not(Kind::RSquare)
            && let Some(after_right) = after_right
        {
            if left.is(Kind::At) {
                return false;
            }
            let mut l_brace = Some(after_right);
            if after_right.is(Kind::Colon) {
                l_brace = after_right.nxt();
                if l_brace.is(Kind::At) {
                    l_brace = l_brace
                        .and_then(FormatToken::nxt)
                        .and_then(FormatToken::nxt);
                }
            }
            if l_brace.is_some_and(|l_brace| {
                (l_brace.is(Kind::LBrace)
                    && (l_brace.is(TT::DictLiteral) || l_brace.nxt().is(Kind::RBrace)))
                    || l_brace.is_one_of((TT::ArrayInitializerLSquare, Kind::Less))
            }) && left.parameter_count.get() == 0
            {
                return true;
            }

            if left.is_one_of((Kind::RBrace, Kind::Greater, Kind::RSquare)) {
                return true;
            }
        }

        if style.break_after_attributes == AttributeBreakingStyle::LeaveAll
            && left.is(TT::AttributeRSquare)
            && right.newlines_before.get() > 0
        {
            line.return_type_wrapped.set(true);
            return true;
        }

        false
    }

    fn must_break_at_initializers(&self, left: Tok<'_>, right: Tok<'_>) -> bool {
        let style = self.style;
        let packing = style.pack_constructor_initializers;
        let breaking = style.break_constructor_initializers;
        if packing == PackConstructorInitializersStyle::Never {
            if breaking == BreakConstructorInitializersStyle::BeforeColon
                && (left.is(TT::CtorInitializerComma) || right.is(TT::CtorInitializerColon))
            {
                return true;
            }

            if breaking == BreakConstructorInitializersStyle::AfterColon
                && left.is_one_of((TT::CtorInitializerColon, TT::CtorInitializerComma))
            {
                return true;
            }

            if breaking == BreakConstructorInitializersStyle::AfterComma
                && left.is(TT::CtorInitializerComma)
            {
                return true;
            }
        }
        if matches!(
            packing,
            PackConstructorInitializersStyle::Never | PackConstructorInitializersStyle::BinPack
        ) && breaking == BreakConstructorInitializersStyle::BeforeComma
            && right.is_one_of((TT::CtorInitializerComma, TT::CtorInitializerColon))
        {
            return true;
        }
        if packing == PackConstructorInitializersStyle::NextLineOnly {
            if matches!(
                breaking,
                BreakConstructorInitializersStyle::BeforeColon
                    | BreakConstructorInitializersStyle::BeforeComma
            ) && right.is(TT::CtorInitializerColon)
            {
                return true;
            }

            if breaking == BreakConstructorInitializersStyle::AfterColon
                && left.is(TT::CtorInitializerColon)
            {
                return true;
            }
        }
        if style.break_inheritance_list == BreakInheritanceListStyle::BeforeComma
            && right.is(TT::InheritanceComma)
        {
            return true;
        }
        style.break_inheritance_list == BreakInheritanceListStyle::AfterComma
            && left.is(TT::InheritanceComma)
    }

    fn must_break_at_allman_brace<'a>(&self, line: Line<'a>, right: Tok<'a>) -> Option<bool> {
        let style = self.style;
        let wrapping = &style.brace_wrapping;
        let after_access_specifier = line
            .first_non_comment()
            .filter(|tok| tok.is(Kw::Internal) || tok.is_access_specifier_keyword())
            .and_then(FormatToken::nxt);

        if wrapping.after_enum {
            if line.starts_with((Kind::KwEnum,))
                || line.starts_with((Kind::KwTypedef, Kind::KwEnum))
                || line.starts_with((Kind::KwExport, Kind::KwEnum))
            {
                return Some(true);
            }
            if after_access_specifier.is(Kind::KwEnum) {
                return Some(true);
            }
        }

        if wrapping.after_class
            && (after_access_specifier.is(Kw::Interface) || line.starts_with((Kw::Interface,)))
        {
            return Some(true);
        }

        if right.is_not(TT::FunctionLBrace) {
            return Some(
                style.allow_short_record_on_a_single_line == ShortRecordStyle::Never
                    && ((line.starts_with((Kind::KwClass,)) && wrapping.after_class)
                        || (line.starts_with((Kind::KwStruct,)) && wrapping.after_struct)
                        || (line.starts_with((Kind::KwUnion,)) && wrapping.after_union)),
            );
        }
        None
    }

    pub(super) fn can_break_before<'a>(&self, line: Line<'a>, right: Tok<'a>) -> bool {
        let style = self.style;
        let Some(left) = right.prev() else {
            return false;
        };

        if right.is(Kind::RBrace) {
            return right.matching().is_some_and(|matching| {
                matching.is(BlockKind::Block) || right.is_block_indented_init_r_brace(style)
            });
        }

        if right.is(Kind::RParen) {
            return self.can_break_before_r_paren(right);
        }

        if left.is_one_of((Kind::RParen, TT::TrailingAnnotation))
            && right.is(TT::TrailingAnnotation)
            && style.break_before_close_bracket_function
        {
            return false;
        }

        if right.is(TT::TemplateCloser) {
            return style.break_before_template_closer;
        }

        if left.is_one_of((Kind::At, ObjC::Interface)) {
            return false;
        }
        if right.is(TT::PointerOrReference) {
            return line.is_multi_variable_decl_stmt.get()
                || (self.token_pointer_or_reference_alignment(right)
                    == PointerAlignmentStyle::Right
                    && !right.nxt().is((TT::FunctionDeclarationName, Kind::KwConst)));
        }
        if left.is(Kind::Hashhash) || right.is(Kind::Hashhash) {
            return false;
        }
        if right.is_one_of((
            TT::StartOfName,
            TT::FunctionDeclarationName,
            TT::ClassHeadName,
            TT::QtProperty,
            Kind::KwOperator,
        )) {
            return true;
        }
        if left.is(TT::PointerOrReference) {
            return false;
        }
        if right.is_trailing_comment() {
            return left.is(BlockKind::BracedInit)
                || (left.is(TT::CtorInitializerColon)
                    && right.newlines_before.get() > 0
                    && style.break_constructor_initializers
                        == BreakConstructorInitializersStyle::AfterColon);
        }
        if left.is(Kind::Question) && right.is(Kind::Colon) {
            return false;
        }
        if right.is_one_of((TT::ConditionalExpr, Kind::Question)) {
            return style.break_before_ternary_operators;
        }
        if left.is_one_of((TT::ConditionalExpr, Kind::Question)) {
            return !style.break_before_ternary_operators;
        }
        if left.is(TT::InheritanceColon) {
            return style.break_inheritance_list == BreakInheritanceListStyle::AfterColon;
        }
        if right.is(TT::InheritanceColon) {
            return style.break_inheritance_list != BreakInheritanceListStyle::AfterColon;
        }
        if right.is(TT::ObjCMethodExpr)
            && right.is_not(Kind::RSquare)
            && left.is_not(TT::SelectorName)
        {
            return true;
        }

        if right.is(Kind::Colon)
            && right.is_none_of((
                TT::CtorInitializerColon,
                TT::InlineASMColon,
                TT::BitFieldColon,
            ))
        {
            return false;
        }
        if left.is(Kind::Colon) && left.is_one_of((TT::ObjCSelector, TT::ObjCMethodExpr)) {
            return true;
        }
        if left.is(Kind::Colon) && left.is(TT::DictLiteral) {
            if style.is_proto() {
                if !style.always_break_before_multiline_strings && right.is_string_literal() {
                    return false;
                }
                if (right.is_one_of((Kind::LBrace, Kind::Less)) && right.is(TT::DictLiteral))
                    || right.is(TT::ArrayInitializerLSquare)
                {
                    return false;
                }
            }
            return true;
        }
        if right.is(Kind::RSquare) && right.matching().is(TT::ProtoExtensionLSquare) {
            return false;
        }
        if right.is(TT::SelectorName)
            || (right.is(Kind::Identifier) && right.nxt().is(TT::ObjCMethodExpr))
        {
            return left.is_not(Kind::Period);
        }
        if left.is(Kind::RParen) && line.is(LineType::ObjCProperty) {
            return true;
        }
        if right.is(Kind::KwConcept) {
            return style.break_before_concept_declarations
                != BreakBeforeConceptDeclarationsStyle::Never;
        }
        if right.is(TT::RequiresClause) {
            return true;
        }
        if left.closes_template_declaration.get() {
            return style.break_template_declarations != BreakTemplateDeclarationsStyle::Leave
                || right.newlines_before.get() > 0;
        }
        if left.is(TT::FunctionAnnotationRParen) {
            return true;
        }
        if left.closes_requires_clause.get() {
            return true;
        }
        if right.is_one_of((
            TT::RangeBasedForLoopColon,
            TT::OverloadedOperatorLParen,
            TT::OverloadedOperator,
        )) {
            return false;
        }
        if left.is(TT::RangeBasedForLoopColon) {
            return true;
        }
        if left.is(TT::TemplateCloser) && right.is(TT::TemplateOpener) {
            return true;
        }
        if (left.is(Kind::Greater) && right.is(Kind::Greater))
            || (left.is(Kind::Less) && right.is(Kind::Less))
        {
            return false;
        }
        if right.is(TT::BinaryOperator)
            && style.break_before_binary_operators != BinaryOperatorStyle::None
            && (style.break_before_binary_operators == BinaryOperatorStyle::All
                || right.precedence() != Prec::Assignment)
        {
            return true;
        }
        if left.is_one_of((TT::TemplateCloser, TT::UnaryOperator, Kind::KwOperator)) {
            return false;
        }
        if left.is(Kind::Equal)
            && right.is_none_of((Kind::KwDefault, Kind::KwDelete))
            && line.is(LineType::VirtualFunctionDecl)
            && left.nesting_level.get() == 0
        {
            return false;
        }
        if left.is(Kind::Equal)
            && right.is(Kind::LBrace)
            && style.cpp11_braced_list_style == BracedListStyle::Block
        {
            return false;
        }
        if left.is(TT::AttributeLParen)
            || (left.is(Kind::LParen) && left.is(TT::TypeDeclarationParen))
        {
            return false;
        }
        if left.is(Kind::LParen) && left.prev().is((TT::BinaryOperator, TT::CastRParen)) {
            return false;
        }
        if right.is(TT::ImplicitStringLiteral) {
            return false;
        }

        if right.is(Kind::RSquare) && right.matching().is(TT::LambdaLSquare) {
            return false;
        }

        if left.is(TT::TrailingAnnotation) {
            return right.is_none_of((
                Kind::LBrace,
                Kind::Semi,
                Kind::Equal,
                Kind::LParen,
                Kind::Less,
                Kind::Coloncolon,
            ));
        }

        if right.is_attribute() {
            return true;
        }

        if right.is(TT::AttributeLSquare) {
            return true;
        }

        if left.is(Kind::Identifier) && right.is(Kind::StringLiteral) {
            return true;
        }

        if right.is(Kind::Identifier) && right.nxt().is(TT::DictLiteral) {
            return true;
        }

        self.can_break_before_operand(left, right)
    }

    fn can_break_before_r_paren(&self, right: Tok<'_>) -> bool {
        let style = self.style;
        let Some(matching) = right.matching() else {
            return false;
        };
        let mut next = right.nxt();
        if next.is(Kind::RParen) {
            next = next.and_then(FormatToken::nxt);
        }
        if next.is(Kind::LParen) {
            return false;
        }
        let Some(previous) = matching.prev() else {
            return false;
        };
        if previous.is_if() {
            return style.break_before_close_bracket_if;
        }
        if previous.is_loop() {
            return style.break_before_close_bracket_loop;
        }
        if previous.is(Kind::KwSwitch) {
            return style.break_before_close_bracket_switch;
        }
        style.break_before_close_bracket_function
    }

    fn can_break_before_operand(&self, left: Tok<'_>, right: Tok<'_>) -> bool {
        let style = self.style;
        let breaking = style.break_constructor_initializers;
        if left.is(TT::CtorInitializerColon) {
            return matches!(
                breaking,
                BreakConstructorInitializersStyle::AfterColon
                    | BreakConstructorInitializersStyle::AfterComma
            ) && (!right.is_trailing_comment() || right.newlines_before.get() > 0);
        }
        if right.is(TT::CtorInitializerColon) {
            return !matches!(
                breaking,
                BreakConstructorInitializersStyle::AfterColon
                    | BreakConstructorInitializersStyle::AfterComma
            );
        }
        if left.is(TT::CtorInitializerComma)
            && breaking == BreakConstructorInitializersStyle::BeforeComma
        {
            return false;
        }
        if right.is(TT::CtorInitializerComma)
            && breaking == BreakConstructorInitializersStyle::BeforeComma
        {
            return true;
        }
        if left.is(TT::InheritanceComma)
            && style.break_inheritance_list == BreakInheritanceListStyle::BeforeComma
        {
            return false;
        }
        if right.is(TT::InheritanceComma)
            && style.break_inheritance_list == BreakInheritanceListStyle::BeforeComma
        {
            return true;
        }
        if left.is(TT::ArrayInitializerLSquare) {
            return true;
        }
        if right.is(Kind::KwTypename) && left.is_not(Kind::KwConst) {
            return true;
        }
        if (left.is_binary_operator() || left.is(TT::BinaryOperator))
            && left.is_none_of((Kind::Arrowstar, Kind::Lessless))
            && style.break_before_binary_operators != BinaryOperatorStyle::All
            && (style.break_before_binary_operators == BinaryOperatorStyle::None
                || left.precedence() == Prec::Assignment)
        {
            return true;
        }
        if left.is(TT::AttributeLSquare) && right.is(Kind::LSquare) {
            return false;
        }
        if left.is(Kind::RSquare) && right.is(TT::AttributeRSquare) {
            return false;
        }

        let short_lambda_option = style.allow_short_lambdas_on_a_single_line;
        if style.brace_wrapping.before_lambda_body && right.is(TT::LambdaLBrace) {
            if is_allman_lambda_brace(left) {
                return !is_empty_lambda_allowed(left, short_lambda_option);
            }
            if is_allman_lambda_brace(right) {
                return !is_empty_lambda_allowed(right, short_lambda_option);
            }
        }

        if right.is(Kind::KwNoexcept) && right.is(TT::TrailingAnnotation) {
            return match style.allow_break_before_noexcept_specifier {
                BreakBeforeNoexceptSpecifierStyle::Never => false,
                BreakBeforeNoexceptSpecifierStyle::Always => true,
                BreakBeforeNoexceptSpecifierStyle::OnlyWithParen => right.nxt().is(Kind::LParen),
            };
        }

        left.is_one_of((
            Kind::Comma,
            Kind::Coloncolon,
            Kind::Semi,
            Kind::LBrace,
            Kind::KwClass,
            Kind::KwStruct,
            Kind::Comment,
        )) || right.is_member_access()
            || right.is_one_of((
                TT::TrailingReturnArrow,
                TT::LambdaArrow,
                Kind::Lessless,
                Kind::Colon,
                Kind::LSquare,
                Kind::At,
            ))
            || (left.is(Kind::RParen) && right.is_one_of((Kind::Identifier, Kind::KwConst)))
            || (left.is(Kind::LParen) && right.is_not(Kind::RParen))
            || (left.is(TT::TemplateOpener) && right.is_not(TT::TemplateCloser))
    }
}
