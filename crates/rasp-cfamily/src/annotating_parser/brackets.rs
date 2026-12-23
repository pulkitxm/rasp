/*! The bracket parsers of the token annotator, ported from
`clang/lib/Format/TokenAnnotator.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use super::{
    AnnotatingParser, ContextType, can_be_objc_selector_component, is_cpp_attribute,
    is_lambda_parameter_list,
};
use crate::kinds::{Kind, Kw, ObjC, Prec, TT, bin_op_precedence};
use crate::line::ScopeType;
use crate::style::{ArrayInitializerAlignmentStyle, LanguageKind};
use crate::token::{BlockKind, FormatToken, OptTok, PackingKind, Tok, same_tok};

pub(super) fn get_scope_type(tok: &FormatToken<'_>) -> ScopeType {
    match tok.get_type() {
        TT::ClassLBrace | TT::StructLBrace | TT::UnionLBrace => ScopeType::Class,
        TT::EnumLBrace => ScopeType::Enum,
        TT::CompoundRequirementLBrace => ScopeType::CompoundRequirement,
        _ => ScopeType::Other,
    }
}

fn update_parameter_count<'a>(left: Tok<'a>, current: Tok<'a>) {
    if current.is(Kind::LBrace) && current.is(BlockKind::Block) {
        left.block_parameter_count
            .set(left.block_parameter_count.get().wrapping_add(1));
    }
    if current.is(Kind::Comma) {
        left.parameter_count
            .set(left.parameter_count.get().wrapping_add(1));
        left.role
            .borrow_mut()
            .get_or_insert_default()
            .commas
            .borrow_mut()
            .push(current);
    } else if left.parameter_count.get() == 0 && current.is_not(Kind::Comment) {
        left.parameter_count.set(1);
    }
}

impl<'a> AnnotatingParser<'a, '_> {
    pub(super) fn parse_angle(&mut self) -> bool {
        let Some(current) = self.current else {
            return false;
        };
        let Some(left) = current.prev() else {
            return false;
        };
        if self.non_template_less.contains(&std::ptr::from_ref(left)) {
            return false;
        }

        let before_less = left.prev();
        if let Some(before_less) = before_less {
            if before_less.kind.get().is_literal() {
                return false;
            }
            if before_less.is(Kind::RBrace) {
                return false;
            }
            if before_less.is(Kind::RParen)
                && !self.outer_contexts.is_empty()
                && !before_less.matching().is(TT::OverloadedOperatorLParen)
            {
                return false;
            }
            if before_less.is(Kind::KwOperator) && current.is(Kind::LParen) {
                return false;
            }
        }

        left.parent_bracket.set(self.context().kind);
        self.push_context(Kind::Less, 12);
        let result = self.parse_angle_contents(left, before_less);
        self.pop_context();
        result
    }

    fn parse_angle_contents(&mut self, left: Tok<'a>, before_less: Option<Tok<'a>>) -> bool {
        self.context_mut().is_expression = false;
        if before_less.is_some_not(Kind::KwTemplate) {
            self.context_mut().role = ContextType::TemplateArgument;
        }

        let mut seen_ternary_operator = false;
        let mut maybe_angles = true;
        while let Some(current) = self.current {
            let parent_context = self.outer_contexts.last();
            let in_expr = parent_context.is_some_and(|parent| parent.is_expression);
            let in_first_argument =
                parent_context.is_some_and(|parent| parent.in_static_assert_first_argument);
            if current.is(Kind::Greater) {
                let next = current.nxt();
                if current.is_not(TT::TemplateCloser) {
                    if let Some(next) = next
                        && next.is(Kind::Greater)
                        && left.parent_bracket.get() != Kind::Less
                        && current.start_of_non_whitespace()
                            == next.start_of_non_whitespace().wrapping_sub(1)
                    {
                        return false;
                    }
                    if in_expr
                        && seen_ternary_operator
                        && next.is_none_or_not((Kind::LParen, Kind::LBrace))
                    {
                        return false;
                    }
                    if !maybe_angles {
                        return false;
                    }
                    if in_first_argument && next.is((Kind::Minus, Kind::Identifier)) {
                        return false;
                    }
                }
                left.matching_paren.set(Some(current));
                current.matching_paren.set(Some(left));
                if self.style.is_text_proto()
                    || (self.style.language == LanguageKind::Proto
                        && before_less.is((TT::SelectorName, TT::DictLiteral)))
                {
                    current.set_type(TT::DictLiteral);
                } else {
                    current.set_type(TT::TemplateCloser);
                    current.len.set(1);
                }
                if next.is_some_and(|next| next.kind.get().is_literal()) {
                    return false;
                }
                self.next();
                return true;
            }
            if before_less.is(TT::TemplateName) {
                self.next();
                continue;
            }
            if current.is_one_of((Kind::RParen, Kind::RSquare, Kind::RBrace)) {
                return false;
            }
            let previous = current.prev();
            if maybe_angles
                && in_expr
                && !self.line.starts_with((Kind::KwTemplate,))
                && previous.is(TT::BinaryOperator)
                && previous.is((Kind::Pipepipe, Kind::Ampamp))
            {
                maybe_angles = false;
            }
            if previous.is((Kind::Question, Kind::Colon)) && !self.style.is_proto() {
                seen_ternary_operator = true;
            }
            update_parameter_count(left, current);
            if self.style.language == LanguageKind::Proto
                && let Some(previous) = current.previous_non_comment()
                && (current.is(Kind::Colon)
                    || (current.is_one_of((Kind::LBrace, Kind::Less))
                        && previous.is_not(Kind::Colon)))
            {
                previous.set_type(TT::SelectorName);
            }
            if !self.consume_token() {
                return false;
            }
        }
        false
    }

    fn parse_untouchable_parens(&mut self) -> bool {
        while let Some(current) = self.current {
            current.finalized.set(true);
            match current.kind.get() {
                Kind::LParen => {
                    self.next();
                    if !self.parse_untouchable_parens() {
                        return false;
                    }
                    continue;
                }
                Kind::RParen => {
                    self.next();
                    return true;
                }
                _ => {}
            }
            self.next();
        }
        false
    }

    pub(super) fn parse_parens(&mut self, is_if: bool) -> bool {
        let Some(opening_paren) = self.current.and_then(FormatToken::prev) else {
            return false;
        };
        opening_paren.parent_bracket.set(self.context().kind);
        self.push_context(Kind::LParen, 1);
        let result = self.parse_parens_contents(opening_paren, is_if);
        self.pop_context();
        result
    }

    fn set_paren_context(&mut self, opening_paren: Tok<'a>) {
        let before = opening_paren.prev();
        if opening_paren.is(TT::OverloadedOperatorLParen) {
            let mut operator = Some(opening_paren);
            while let Some(tok) = operator
                && tok.is_not(Kind::KwOperator)
            {
                operator = tok.prev();
            }
            self.context_mut().is_expression = operator
                .and_then(FormatToken::prev)
                .is((Kind::Period, Kind::Arrow));
        } else if before.is_some_and(|before| {
            before.is_one_of((
                Kind::KwNoexcept,
                Kind::KwExplicit,
                Kind::KwWhile,
                Kind::LParen,
                Kind::Comma,
                TT::CastRParen,
                TT::BinaryOperator,
            )) || before.is_if()
        }) {
            self.context_mut().is_expression = true;
        } else if is_lambda_parameter_list(opening_paren) {
            opening_paren.set_type(TT::LambdaDefinitionLParen);
            self.context_mut().is_expression = false;
        } else if opening_paren.is(TT::RequiresExpressionLParen) {
            self.context_mut().is_expression = false;
        } else if before.is(Kind::KwUGeneric) {
            let context = self.context_mut();
            context.role = ContextType::C11GenericSelection;
            context.is_expression = true;
        } else if before.is_some_and(|before| before.text.get() == "Q_PROPERTY") {
            let context = self.context_mut();
            context.role = ContextType::QtProperty;
            context.is_expression = false;
        } else if self.line.in_pp_directive.get() && before.is_none_or_not(Kind::Identifier) {
            self.context_mut().is_expression = true;
        } else if self
            .outer_contexts
            .last()
            .is_some_and(|parent| parent.caret_found)
        {
            self.context_mut().is_expression = false;
        } else if before.is(TT::ForEachMacro) {
            let context = self.context_mut();
            context.role = ContextType::ForEachMacro;
            context.is_expression = false;
        } else if before
            .and_then(FormatToken::matching)
            .is((TT::ObjCBlockLParen, TT::FunctionTypeLParen))
        {
            self.context_mut().is_expression = false;
        } else if !self.line.must_be_declaration.get()
            && (!self.line.in_pp_directive.get()
                || (self.line.in_macro_body.get() && !self.scopes.is_empty()))
        {
            self.context_mut().is_expression = !before.is((Kind::KwFor, Kind::KwCatch));
        }
    }

    fn parse_parens_contents(&mut self, opening_paren: Tok<'a>, is_if: bool) -> bool {
        let previous_non_comment = opening_paren.previous_non_comment();
        let before = opening_paren.prev();

        let is_for_range = matches!(
            self.outer_contexts.as_slice(),
            [parent] if parent.colon_is_for_range_expr
        );
        self.context_mut().colon_is_for_range_expr = is_for_range;

        if before.is(TT::UntouchableMacroFunc) {
            opening_paren.finalized.set(true);
            return self.parse_untouchable_parens();
        }

        let starts_objc_selector = before
            .is_some_and(|selector| selector.is(ObjC::Selector) && selector.prev().is(Kind::At));

        self.set_paren_context(opening_paren);

        if let Some(previous) = previous_non_comment
            && opening_paren.is(TT::Unknown)
        {
            if previous.is_attribute() {
                opening_paren.set_type(TT::AttributeLParen);
            } else if previous.is_one_of((
                TT::TypenameMacro,
                Kind::KwDecltype,
                Kind::KwTypeof,
                Kind::KwTransformTypeTrait,
                Kind::KwUAtomic,
            )) {
                opening_paren.set_type(TT::TypeDeclarationParen);
                if previous.is_one_of((Kind::KwDecltype, Kind::KwTypeof)) {
                    self.context_mut().is_expression = true;
                }
            }
        }

        if starts_objc_selector {
            opening_paren.set_type(TT::ObjCSelector);
        }

        let is_static_assert = previous_non_comment.is(Kind::KwStaticAssert);
        if is_static_assert {
            self.context_mut().in_static_assert_first_argument = true;
        }

        let mut might_be_function_type = self
            .outer_contexts
            .last()
            .is_none_or(|parent| !parent.is_expression);
        let mut probably_function_type = self
            .current
            .is_some_and(|tok| tok.is_pointer_or_reference() || tok.is(Kind::Caret));
        let mut has_multiple_lines = false;
        let mut has_multiple_parameters_on_a_line = false;
        let mut might_be_objc_for_range_loop = before.is(Kind::KwFor);
        let mut possible_objc_for_in: Option<Tok<'a>> = None;
        while let Some(current) = self.current {
            let Some(previous) = current.prev() else {
                return false;
            };
            let before_previous = previous.prev();
            if previous.is(TT::PointerOrReference)
                && before_previous.is((Kind::LParen, Kind::Coloncolon))
            {
                probably_function_type = true;
            }
            if current.is(Kind::Comma) {
                might_be_function_type = false;
            }
            if previous.is(TT::BinaryOperator) {
                self.context_mut().is_expression = true;
            }
            if current.is(Kind::RParen) {
                if previous.is(TT::PointerOrReference)
                    && (before_previous.is_tok(opening_paren)
                        || before_previous.is(Kind::Coloncolon))
                {
                    might_be_function_type = true;
                }
                if opening_paren.is_not(TT::CppCastLParen)
                    && might_be_function_type
                    && probably_function_type
                    && let Some(next) = current.nxt()
                    && (next.is(Kind::LParen)
                        || (next.is(Kind::LSquare)
                            && (self.line.must_be_declaration.get()
                                || previous_non_comment
                                    .is_some_and(|tok| tok.is_type_name(&self.lang)))))
                {
                    opening_paren.set_type(if opening_paren.nxt().is(Kind::Caret) {
                        TT::ObjCBlockLParen
                    } else {
                        TT::FunctionTypeLParen
                    });
                }
                opening_paren.matching_paren.set(Some(current));
                current.matching_paren.set(Some(opening_paren));

                if current.nxt().is(Kind::LBrace) && before.is(Kind::LParen) {
                    let mut tok = Some(opening_paren);
                    while let Some(inner) = tok
                        && !inner.same(current)
                    {
                        if inner.is(TT::BinaryOperator) && inner.is_pointer_or_reference() {
                            inner.set_type(TT::PointerOrReference);
                        }
                        tok = inner.nxt();
                    }
                }

                if starts_objc_selector {
                    current.set_type(TT::ObjCSelector);
                    let context = self.context();
                    if let Some(name) = context.first_objc_selector_name {
                        name.longest_objc_selector_name
                            .set(context.longest_objc_selector_name);
                    }
                }

                if opening_paren.is(TT::AttributeLParen) {
                    current.set_type(TT::AttributeRParen);
                }
                if opening_paren.is(TT::TypeDeclarationParen) {
                    current.set_type(TT::TypeDeclarationParen);
                }

                opening_paren.packing_kind.set(if !has_multiple_lines {
                    PackingKind::Inconclusive
                } else if has_multiple_parameters_on_a_line {
                    PackingKind::BinPacked
                } else {
                    PackingKind::OnePerLine
                });

                self.next();
                return true;
            }
            if current.is_one_of((Kind::RSquare, Kind::RBrace)) {
                return false;
            }

            if current.is(Kind::LBrace) && opening_paren.is(TT::ObjCBlockLParen) {
                opening_paren.set_type(TT::Unknown);
            }
            if current.is(Kind::Comma)
                && let Some(next) = current.nxt()
                && !next.has_unescaped_newline.get()
                && !next.is_trailing_comment()
            {
                has_multiple_parameters_on_a_line = true;
            }
            let probably_function_type_l_paren =
                current.is(Kind::LParen) && current.nxt().is((Kind::Star, Kind::Amp, Kind::Caret));
            if (previous.is_one_of((Kind::KwConst, Kind::KwAuto))
                || previous.is_type_name(&self.lang))
                && !(current.is(Kind::LBrace)
                    || (current.is(Kind::LParen) && !probably_function_type_l_paren))
            {
                self.context_mut().is_expression = false;
            }
            if current.is_one_of((Kind::Semi, Kind::Colon)) {
                might_be_objc_for_range_loop = false;
                if let Some(tok) = possible_objc_for_in.take() {
                    tok.set_type(TT::Unknown);
                }
            }
            if is_if && current.is(Kind::Semi) {
                let mut tok = opening_paren.nxt();
                while let Some(inner) = tok
                    && !inner.same(current)
                    && inner.is_none_of((Kind::Equal, Kind::LParen, Kind::LBrace))
                {
                    if inner.is_pointer_or_reference() {
                        inner.set_finalized_type(TT::PointerOrReference);
                    }
                    tok = inner.nxt();
                }
            }
            if might_be_objc_for_range_loop && current.is(Kw::In) {
                possible_objc_for_in = Some(current);
                current.set_type(TT::ObjCForIn);
            }
            if current.is(Kind::Comma) {
                if is_static_assert {
                    self.context_mut().in_static_assert_first_argument = false;
                } else {
                    self.context_mut().can_be_expression = true;
                }
            }

            if !self.consume_token() {
                return false;
            }
            update_parameter_count(opening_paren, current);
            if self
                .current
                .is_some_and(|tok| tok.has_unescaped_newline.get())
            {
                has_multiple_lines = true;
            }
        }
        false
    }

    pub(super) fn parse_square(&mut self) -> bool {
        let Some(current) = self.current else {
            return false;
        };
        let Some(left) = current.prev() else {
            return false;
        };
        let context = self.context();
        left.parent_bracket.set(context.kind);
        let parent = left.previous_non_comment();

        let cpp_array_templates = self.is_cpp
            && parent.is(TT::TemplateCloser)
            && (context.can_be_expression
                || context.is_expression
                || context.role == ContextType::TemplateArgument);

        let is_inner_square = context.in_cpp11_attribute_specifier;
        let is_cpp11_attribute_specifier = is_cpp_attribute(self.is_cpp, left) || is_inner_square;

        let inside_inline_asm = self.line.starts_with((Kind::KwAsm,));
        let is_cpp_structured_binding = left.is_cpp_structured_binding(self.is_cpp);
        let starts_objc_method_expr = !is_cpp_structured_binding
            && !inside_inline_asm
            && !cpp_array_templates
            && self.is_cpp
            && !is_cpp11_attribute_specifier
            && context.can_be_expression
            && left.is_not(TT::LambdaLSquare)
            && current.is_none_of((Kind::LBrace, Kind::RSquare))
            && (!parent.is(Kind::Comma) || context.kind != Kind::LBrace)
            && parent.is_none_or(|parent| {
                parent.is_one_of((
                    Kind::Colon,
                    Kind::LSquare,
                    Kind::LParen,
                    Kind::KwReturn,
                    Kind::KwThrow,
                )) || parent.is_unary_operator()
                    || parent.is_one_of((TT::ObjCForIn, TT::CastRParen))
                    || bin_op_precedence(parent.kind.get()) > Prec::Unknown
            });

        let mut binding_increase = 1;
        if is_cpp_structured_binding {
            left.set_type(TT::StructuredBindingLSquare);
        } else if left.is(TT::Unknown) {
            if starts_objc_method_expr {
                left.set_type(TT::ObjCMethodExpr);
            } else if inside_inline_asm {
                left.set_type(TT::InlineASMSymbolicNameLSquare);
            } else if is_cpp11_attribute_specifier {
                if !is_inner_square {
                    left.set_type(TT::AttributeLSquare);
                    if let Some(previous) = left.prev() {
                        previous.ends_cpp_attribute_group.set(false);
                    }
                }
            } else if self.is_cpp
                && context.kind == Kind::LBrace
                && parent.is((Kind::LBrace, Kind::Comma))
            {
                left.set_type(TT::DesignatedInitializerLSquare);
            } else if current.is(Kind::RSquare) && parent.is(TT::TemplateCloser) {
                left.set_type(TT::ArraySubscriptLSquare);
            } else if self.style.is_proto() {
                left.set_type(TT::ArrayInitializerLSquare);
                if !left.ends_sequence((Kind::LSquare, Kind::NumericConstant, Kind::Equal))
                    && !left.ends_sequence((Kind::LSquare, Kind::NumericConstant, Kind::Identifier))
                    && !left.ends_sequence((Kind::LSquare, Kind::Colon, TT::SelectorName))
                {
                    left.set_type(TT::ProtoExtensionLSquare);
                    binding_increase = 10;
                }
            } else if !cpp_array_templates
                && parent.is((
                    TT::BinaryOperator,
                    TT::TemplateCloser,
                    Kind::At,
                    Kind::Comma,
                    Kind::LParen,
                    Kind::LSquare,
                    Kind::Question,
                    Kind::Colon,
                    Kind::KwReturn,
                    Kind::KwDefault,
                ))
            {
                left.set_type(TT::ArrayInitializerLSquare);
            } else {
                binding_increase = 10;
                left.set_type(TT::ArraySubscriptLSquare);
            }
        }

        self.push_context(Kind::LSquare, binding_increase);
        let context = self.context_mut();
        context.is_expression = true;
        context.colon_is_objc_method_expr = starts_objc_method_expr;
        context.in_cpp11_attribute_specifier = is_cpp11_attribute_specifier;
        let result = self.parse_square_contents(
            left,
            parent,
            starts_objc_method_expr,
            is_cpp11_attribute_specifier,
            is_inner_square,
        );
        self.pop_context();
        result
    }

    fn parse_square_contents(
        &mut self,
        left: Tok<'a>,
        parent: Option<Tok<'a>>,
        mut starts_objc_method_expr: bool,
        is_cpp11_attribute_specifier: bool,
        is_inner_square: bool,
    ) -> bool {
        let mut colon_found = false;
        while let Some(current) = self.current {
            if current.is(Kind::RSquare) {
                let previous = current.prev();
                if is_cpp11_attribute_specifier && !is_inner_square {
                    current.set_type(TT::AttributeRSquare);
                    current.ends_cpp_attribute_group.set(true);
                }
                if (current.nxt().is(Kind::LParen)
                    || previous.is_some_and(|previous| previous.prev().is_tok(left)))
                    && left.is(TT::ObjCMethodExpr)
                {
                    starts_objc_method_expr = false;
                    left.set_type(TT::Unknown);
                }
                if starts_objc_method_expr && !same_tok(previous, Some(left)) {
                    current.set_type(TT::ObjCMethodExpr);
                    if !colon_found
                        && let Some(previous) = previous
                        && previous.is(TT::Unknown)
                        && can_be_objc_selector_component(previous)
                    {
                        previous.set_type(TT::SelectorName);
                    }
                    if let Some(parent) = parent
                        && parent.is(TT::PointerOrReference)
                    {
                        parent.overwrite_fixed_type(TT::BinaryOperator);
                    }
                }
                left.matching_paren.set(Some(current));
                current.matching_paren.set(Some(left));
                if let Some(name) = self.context().first_objc_selector_name {
                    left.parameter_count
                        .set(name.objc_selector_name_parts.get());
                } else if let Some(previous) = current.previous_non_comment()
                    && previous.is(TT::SelectorName)
                {
                    previous.objc_selector_name_parts.set(1);
                    self.context_mut().first_objc_selector_name = Some(previous);
                }
                let context = self.context();
                if let Some(name) = context.first_objc_selector_name {
                    name.longest_objc_selector_name
                        .set(context.longest_objc_selector_name);
                    if left.block_parameter_count.get() > 1 {
                        name.longest_objc_selector_name.set(0);
                    }
                }
                self.next();
                return true;
            }
            if current.is_one_of((Kind::RParen, Kind::RBrace)) {
                return false;
            }
            if current.is(Kind::Colon) {
                if is_cpp11_attribute_specifier
                    && current.ends_sequence((Kind::Colon, Kind::Identifier, Kind::KwUsing))
                {
                    current.set_type(TT::AttributeColon);
                } else if !self.line.in_pragma_directive.get()
                    && left.is_one_of((TT::ArraySubscriptLSquare, TT::DesignatedInitializerLSquare))
                {
                    left.set_type(TT::ObjCMethodExpr);
                    starts_objc_method_expr = true;
                    self.context_mut().colon_is_objc_method_expr = true;
                    if let Some(parent) = parent
                        && parent.is(Kind::RParen)
                    {
                        parent.set_type(TT::CastRParen);
                    }
                }
                colon_found = true;
            }
            if current.is(Kind::Comma) && left.is(TT::ObjCMethodExpr) && !colon_found {
                left.set_type(TT::ArrayInitializerLSquare);
            }
            if !self.consume_token() {
                return false;
            }
            update_parameter_count(left, current);
        }
        false
    }

    fn could_be_in_struct_array_initializer(&self) -> bool {
        matches!(
            self.outer_contexts.as_slice(),
            [.., outer, middle]
                if self.context().kind == Kind::LBrace
                    && middle.kind == Kind::LBrace
                    && outer.kind != Kind::LBrace
        )
    }

    pub(super) fn parse_brace(&mut self) -> bool {
        let Some(current) = self.current else {
            return true;
        };
        let Some(opening_brace) = current.prev() else {
            return true;
        };
        let context = self.context_mut();
        opening_brace.parent_bracket.set(context.kind);
        if context.caret_found {
            opening_brace.overwrite_fixed_type(TT::ObjCBlockLBrace);
        }
        context.caret_found = false;

        self.push_context(Kind::LBrace, 1);
        let result = self.parse_brace_contents(opening_brace);
        self.pop_context();
        result
    }

    fn set_dict_literal(&mut self, opening_brace: Tok<'a>) {
        opening_brace.set_type(TT::DictLiteral);
        if let Some(scope) = self.scopes.last_mut() {
            *scope = get_scope_type(opening_brace);
        }
    }

    fn parse_brace_contents(&mut self, opening_brace: Tok<'a>) -> bool {
        let context = self.context_mut();
        context.colon_is_dict_literal = true;
        if opening_brace.is(BlockKind::BracedInit) {
            context.is_expression = true;
        }

        let mut comma_count = 0_u32;
        while let Some(current) = self.current {
            if current.is(Kind::RBrace) {
                self.scopes.pop();
                opening_brace.matching_paren.set(Some(current));
                current.matching_paren.set(Some(opening_brace));
                if self.style.align_array_of_structures != ArrayInitializerAlignmentStyle::None
                    && opening_brace.parent_bracket.get() == Kind::LBrace
                    && self.could_be_in_struct_array_initializer()
                    && comma_count > 0
                {
                    self.context_mut().role = ContextType::StructArrayInitializer;
                }
                self.next();
                return true;
            }
            if current.is_one_of((Kind::RParen, Kind::RSquare)) {
                return false;
            }
            update_parameter_count(opening_brace, current);
            if current.is_one_of((Kind::Colon, Kind::LBrace, Kind::Less)) {
                if (current.is(Kind::Colon)
                    && (!self.context().colon_is_dict_literal || !self.is_cpp))
                    || self.style.is_proto()
                {
                    self.set_dict_literal(opening_brace);
                    if let Some(previous) = current.previous_non_comment()
                        && (previous.has_ident.get() || previous.is(Kind::StringLiteral))
                    {
                        previous.set_type(TT::SelectorName);
                    }
                }
                if current.is(Kind::Colon) && opening_brace.is(TT::Unknown) {
                    self.set_dict_literal(opening_brace);
                }
            }
            let mut is_braced_list_comma = false;
            if current.is(Kind::Comma) {
                is_braced_list_comma = opening_brace.is(BlockKind::BracedInit);
                comma_count += 1;
            }
            if !self.consume_token() {
                return false;
            }
            if is_braced_list_comma {
                self.context_mut().is_expression = true;
            }
        }
        true
    }

    pub(super) fn parse_conditional(&mut self) -> bool {
        while let Some(current) = self.current {
            if current.is(Kind::Colon) && current.is(TT::Unknown) {
                current.set_type(TT::ConditionalExpr);
                self.next();
                return true;
            }
            if current.is(Kind::RBrace) {
                return false;
            }
            if !self.consume_token() {
                return false;
            }
        }
        false
    }

    pub(super) fn parse_template_declaration(&mut self) -> bool {
        let Some(less) = self.current else {
            return false;
        };
        if less.is_not(Kind::Less) {
            return false;
        }
        less.set_type(TT::TemplateOpener);
        self.next();

        self.template_declaration_depth += 1;
        let well_formed = self.parse_angle();
        self.template_declaration_depth -= 1;
        if !well_formed {
            return false;
        }

        if self.template_declaration_depth == 0
            && let Some(closer) = self.current.and_then(FormatToken::prev)
        {
            closer.closes_template_declaration.set(true);
        }
        true
    }
}
