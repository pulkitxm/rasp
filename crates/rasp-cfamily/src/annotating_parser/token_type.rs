/*! The type of single tokens in the token annotator, ported from
`clang/lib/Format/TokenAnnotator.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use super::{AnnotatingParser, ContextType, can_be_objc_selector_component, is_cpp_attribute};
use crate::kinds::{Kind, Kw, LangOpts, ObjC, Prec, TT};
use crate::line::{LineType, ScopeType};
use crate::style::LanguageKind;
use crate::token::{BlockKind, FormatToken, OptTok, Tok, same_tok};

fn until_matching_paren(current: Tok<'_>) -> Option<Tok<'_>> {
    let mut paren_level = 0_i32;
    let mut tok = Some(current);
    while let Some(current) = tok {
        if current.is(Kind::LParen) {
            paren_level += 1;
        }
        if current.is(Kind::RParen) {
            paren_level -= 1;
        }
        if paren_level < 1 {
            break;
        }
        tok = current.nxt();
    }
    tok
}

fn is_deduction_guide(current: Tok<'_>) -> bool {
    let Some(previous) = current.prev() else {
        return false;
    };
    if previous.is_not(Kind::RParen)
        || !current.starts_sequence((Kind::Arrow, Kind::Identifier, Kind::Less))
    {
        return false;
    }
    let Some(name) = current.nxt() else {
        return false;
    };
    let mut template_closer = name.nxt();
    let mut nesting_level = 0_i32;
    while let Some(mut tok) = template_closer {
        if tok.is(Kind::LParen) {
            template_closer = until_matching_paren(tok);
            match template_closer {
                Some(paren) => tok = paren,
                None => break,
            }
        }
        if tok.is(Kind::Less) {
            nesting_level += 1;
        }
        if tok.is(Kind::Greater) {
            nesting_level -= 1;
        }
        if nesting_level < 1 {
            break;
        }
        template_closer = tok.nxt();
    }
    template_closer.and_then(FormatToken::nxt).is(Kind::Semi)
        && previous
            .matching()
            .and_then(FormatToken::prev)
            .is_some_and(|leading| leading.text.get() == name.text.get())
}

fn array_delete(tok: Tok<'_>) -> Option<Tok<'_>> {
    if tok.is_not(Kind::RSquare) {
        return None;
    }
    let tok = tok.previous_non_comment()?;
    if tok.is_not(Kind::LSquare) {
        return None;
    }
    let tok = tok.previous_non_comment()?;
    tok.is(Kind::KwDelete).then_some(tok)
}

fn is_non_variable_template(tok: Tok<'_>) -> bool {
    tok.is(TT::TemplateCloser)
        && tok
            .matching()
            .and_then(FormatToken::previous_non_comment)
            .is_some_not(TT::VariableTemplate)
}

fn is_qualified_pointer_or_reference(tok: Tok<'_>) -> bool {
    let mut tok = Some(tok);
    while let Some(current) = tok {
        if current.is(TT::AttributeRParen) {
            if let Some(attribute) = current.matching().and_then(FormatToken::prev)
                && attribute.is_attribute()
            {
                tok = attribute.prev();
                continue;
            }
        } else if current.is(TT::AttributeRSquare) {
            if let Some(before) = current.matching().and_then(FormatToken::prev) {
                tok = Some(before);
                continue;
            }
        } else if current.can_be_pointer_or_reference_qualifier() {
            tok = current.prev();
            continue;
        }
        break;
    }
    tok.is(TT::PointerOrReference)
}

fn is_chained_operator_amp_or_member(tok: Option<Tok<'_>>) -> bool {
    tok.is_none_or(|tok| {
        tok.is_one_of((
            Kind::Amp,
            Kind::Period,
            Kind::Arrow,
            Kind::Arrowstar,
            Kind::Periodstar,
        ))
    })
}

fn determine_unary_operator_by_usage(tok: Tok<'_>) -> bool {
    tok.previous_non_comment().is_none_or(|previous| {
        previous.is_one_of((
            TT::ConditionalExpr,
            Kind::LParen,
            Kind::Comma,
            Kind::Colon,
            Kind::Semi,
            Kind::Equal,
            Kind::Question,
            Kind::LSquare,
            Kind::LBrace,
            Kind::KwCase,
            Kind::KwCoAwait,
            Kind::KwCoReturn,
            Kind::KwCoYield,
            Kind::KwDelete,
            Kind::KwReturn,
            Kind::KwThrow,
        )) || previous.is_one_of((
            Kind::KwSizeof,
            TT::CastRParen,
            TT::UnaryOperator,
            TT::BinaryOperator,
        ))
    })
}

fn determine_plus_minus_caret_usage(tok: Tok<'_>) -> TT {
    if determine_unary_operator_by_usage(tok) || tok.previous_non_comment().is(Kind::At) {
        TT::UnaryOperator
    } else {
        TT::BinaryOperator
    }
}

fn determine_increment_usage(tok: Tok<'_>) -> TT {
    match tok.previous_non_comment() {
        Some(previous)
            if previous.is_not(TT::CastRParen)
                && previous.is_one_of((Kind::RParen, Kind::RSquare, Kind::Identifier)) =>
        {
            TT::TrailingUnaryOperator
        }
        _ => TT::UnaryOperator,
    }
}

impl<'a> AnnotatingParser<'a, '_> {
    fn assignment_starts_expression(&self, current: Tok<'a>) -> bool {
        if current.precedence() != Prec::Assignment {
            return false;
        }
        let first = self.line.first;
        if first.is_one_of((Kind::KwUsing, Kind::KwReturn)) {
            return false;
        }
        if first.is(Kind::KwTemplate) {
            if current.prev().is(Kind::KwOperator) {
                return false;
            }
            let Some(opener) = first.next_non_comment() else {
                return false;
            };
            if opener.is_not(TT::TemplateOpener) {
                return false;
            }
            if self.context().kind == Kind::Less {
                return current
                    .prev()
                    .and_then(FormatToken::prev)
                    .is_none_or_not((Kind::KwTypename, Kind::KwClass));
            }
            return opener
                .matching()
                .and_then(FormatToken::next_non_comment)
                .is_some_not((Kind::KwClass, Kind::KwEnum, Kind::KwStruct, Kind::KwUsing));
        }
        current.prev().is_none_or_not(Kind::KwOperator)
    }

    pub(super) fn modify_context(&mut self, current: Tok<'a>) {
        let before = current.prev();
        if self.assignment_starts_expression(current) {
            self.context_mut().is_expression = true;
            if !self.line.starts_with((TT::UnaryOperator,)) {
                let mut previous = before;
                while let Some(mut tok) = previous
                    && tok.prev().is_some_not((Kind::Comma, Kind::Semi))
                {
                    if tok.is_one_of((Kind::RSquare, Kind::RParen, Kind::Greater)) {
                        match tok.matching() {
                            Some(opener) => tok = opener,
                            None => break,
                        }
                    }
                    if tok.opens_scope() {
                        break;
                    }
                    if tok.is_one_of((TT::BinaryOperator, TT::UnaryOperator))
                        && tok.is_pointer_or_reference()
                        && tok.prev().is_some_not(Kind::Equal)
                    {
                        tok.set_type(TT::PointerOrReference);
                    }
                    previous = tok.prev();
                }
            }
        } else if current.is(Kind::Lessless) && before.is_none_or_not(Kind::KwOperator) {
            self.context_mut().is_expression = true;
        } else if current.is_one_of((Kind::KwReturn, Kind::KwThrow)) {
            self.context_mut().is_expression = true;
        } else if current.is(TT::TrailingReturnArrow) {
            self.context_mut().is_expression = false;
        } else if current.is_one_of((TT::LambdaArrow, Kw::Assert)) {
            self.context_mut().is_expression = false;
        } else if before.is(TT::CtorInitializerColon) {
            let context = self.context_mut();
            context.is_expression = true;
            context.role = ContextType::CtorInitializer;
        } else if before.is(TT::InheritanceColon) {
            self.context_mut().role = ContextType::InheritanceList;
        } else if current.is_one_of((Kind::RParen, Kind::Greater, Kind::Comma)) {
            let mut previous = before;
            while let Some(tok) = previous
                && tok.is_one_of((Kind::Star, Kind::Amp))
            {
                tok.set_type(TT::PointerOrReference);
                previous = tok.prev();
            }
            if self.line.must_be_declaration.get()
                && self
                    .outer_contexts
                    .first()
                    .unwrap_or(&self.current_context)
                    .role
                    != ContextType::CtorInitializer
            {
                self.context_mut().is_expression = false;
            }
        } else if current.is(Kind::KwNew) {
            self.context_mut().can_be_expression = false;
        } else if current.is(Kind::Semi)
            || (current.is(Kind::Exclaim) && before.is_some_not(Kind::KwOperator))
        {
            self.context_mut().is_expression = true;
        }
    }

    pub(super) fn determine_token_type(&mut self, current: Tok<'a>) {
        if current.is_not(TT::Unknown) {
            return;
        }
        let line = self.line;
        let before = current.prev();

        if self.is_start_of_name(current)
            && (!line.might_be_function_decl.get() || current.nesting_level.get() != 0)
        {
            self.context_mut().first_start_of_name = Some(current);
            current.set_type(TT::StartOfName);
        } else if current.is(Kind::Semi) {
            self.context_mut().first_start_of_name = None;
        } else if current.is_one_of((Kind::KwAuto, Kind::KwUuAutoType)) {
            self.auto_found = true;
        } else if current.is(Kind::Arrow)
            && self.auto_found
            && line.might_be_function_decl.get()
            && current.nesting_level.get() == 0
            && before.is_some_not((Kind::KwOperator, Kind::Identifier))
        {
            current.set_type(TT::TrailingReturnArrow);
        } else if current.is(Kind::Arrow)
            && before.is_some_and(|before| before.is(Kind::RBrace) && before.is(BlockKind::Block))
        {
            current.set_type(TT::TrailingReturnArrow);
        } else if is_deduction_guide(current) {
            current.set_type(TT::TrailingReturnArrow);
        } else if current.is_pointer_or_reference() {
            let context = self.context();
            let usage = self.determine_star_amp_usage(
                current,
                (context.can_be_expression && context.is_expression)
                    || context.in_static_assert_first_argument,
                context.role == ContextType::TemplateArgument,
            );
            current.set_type(usage);
        } else if current.is_one_of((Kind::Minus, Kind::Plus, Kind::Caret)) {
            current.set_type(determine_plus_minus_caret_usage(current));
            if current.is(TT::UnaryOperator) && current.is(Kind::Caret) {
                self.context_mut().caret_found = true;
            }
        } else if current.is_one_of((Kind::Minusminus, Kind::Plusplus)) {
            current.set_type(determine_increment_usage(current));
        } else if current.is_one_of((Kind::Exclaim, Kind::Tilde)) {
            current.set_type(TT::UnaryOperator);
        } else if current.is(Kind::Question) {
            current.set_type(TT::ConditionalExpr);
            if self.is_cpp {
                self.context_mut().is_expression = true;
            }
        } else if current.is_binary_operator()
            && before.is_none_or_not(Kind::LSquare)
            && current.is_not(Kind::Greater)
            && !self.style.is_text_proto()
        {
            current.set_type(TT::BinaryOperator);
        } else if current.is(Kind::Comment) {
            let text = current.text.get();
            if text.starts_with("/*") {
                if text.ends_with("*/") {
                    current.set_type(TT::BlockComment);
                } else {
                    current.kind.set(Kind::Unknown);
                }
            } else {
                current.set_type(TT::LineComment);
            }
        } else if current.is(Kind::LParen) {
            if self.l_paren_starts_cpp_cast(current) {
                current.set_type(TT::CppCastLParen);
            }
        } else if current.is(Kind::RParen) {
            self.determine_r_paren_type(current);
        } else if current.is(Kind::At)
            && let Some(next) = current.nxt()
        {
            match next.word.get().objc {
                ObjC::Interface | ObjC::Implementation | ObjC::Protocol => {
                    current.set_type(TT::ObjCDecl);
                }
                ObjC::Property => current.set_type(TT::ObjCProperty),
                _ => {}
            }
        } else if current.is(Kind::Period) {
            if current
                .previous_non_comment()
                .is((Kind::Comma, Kind::LBrace))
            {
                current.set_type(TT::DesignatedInitializerPeriod);
            }
        } else if can_be_objc_selector_component(current)
            && before.is_some_and(|before| {
                before.is(TT::CastRParen)
                    && before
                        .matching()
                        .and_then(FormatToken::prev)
                        .is(TT::ObjCMethodSpecifier)
            })
        {
            current.set_type(TT::SelectorName);
        } else if current.is_one_of((
            Kind::Identifier,
            Kind::KwConst,
            Kind::KwNoexcept,
            Kind::KwRequires,
        )) && before.is_some_not((
            Kind::Equal,
            Kind::At,
            TT::CtorInitializerComma,
            TT::CtorInitializerColon,
        )) && line.might_be_function_decl.get()
            && self.outer_contexts.is_empty()
        {
            current.set_type(TT::TrailingAnnotation);
        }
    }

    fn determine_r_paren_type(&self, current: Tok<'a>) {
        if self.r_paren_ends_cast(current) {
            current.set_type(TT::CastRParen);
        }
        let Some(opener) = current.matching() else {
            return;
        };
        if opener.is(TT::InlineASMParen) {
            current.set_type(TT::InlineASMParen);
        }
        if let Some(next) = current.nxt()
            && !next.is_binary_operator()
            && next.is_none_of((
                Kind::Semi,
                Kind::Colon,
                Kind::LBrace,
                Kind::LParen,
                Kind::Comma,
                Kind::Period,
                Kind::Arrow,
                Kind::Coloncolon,
                Kind::KwNoexcept,
            ))
            && opener.nxt().is_some_not(Kind::Caret)
            && let Some(before_paren) = opener.prev()
            && before_paren.is(Kind::Identifier)
            && before_paren.is_not(TT::TypenameMacro)
            && !before_paren
                .text
                .get()
                .bytes()
                .any(|byte| byte.is_ascii_lowercase())
            && before_paren.prev().is_none_or(|before| {
                before.closes_template_declaration.get() || before.closes_requires_clause.get()
            })
        {
            current.set_type(TT::FunctionAnnotationRParen);
        }
    }

    fn is_start_of_name(&self, tok: Tok<'a>) -> bool {
        let Some(before) = tok.prev() else {
            return false;
        };
        if tok.is_not(Kind::Identifier) || tok.is(TT::ClassHeadName) {
            return false;
        }
        if tok.ends_sequence((Kw::Final, TT::ClassHeadName)) {
            return false;
        }
        match tok.next_non_comment() {
            None => {
                if !self.line.in_macro_body.get() {
                    return false;
                }
            }
            Some(next) => {
                if next.is_pointer_or_reference()
                    || next.is_one_of((TT::ClassHeadName, Kind::StringLiteral))
                    || (self.line.in_pragma_directive.get() && next.is(Kind::Identifier))
                {
                    return false;
                }
            }
        }
        if before.is_one_of((Kw::Instanceof, Kw::As)) {
            return false;
        }

        let mut previous = tok.previous_non_comment();
        while let Some(qualifier) = previous
            && qualifier.is(Kind::KwConst)
        {
            previous = qualifier.previous_non_comment();
        }
        let Some(previous) = previous else {
            return false;
        };
        if previous.closes_requires_clause.get() {
            return false;
        }
        let is_pp_keyword = previous.is(Kind::Identifier) && previous.prev().is(Kind::Hash);

        if previous.is(TT::TemplateCloser) {
            return previous
                .matching()
                .and_then(FormatToken::prev)
                .is_some_not((Kind::Period, Kind::KwTemplate));
        }
        if (previous.is(Kind::RParen) && previous.is(TT::TypeDeclarationParen))
            || previous.is(TT::AttributeRParen)
        {
            return true;
        }
        if is_pp_keyword {
            return false;
        }
        if previous.is_one_of((Kind::Identifier, Kind::KwAuto))
            && !previous.ends_sequence((Kw::Import, Kind::KwExport))
            && previous.is_not(TT::StatementAttributeLikeMacro)
        {
            return true;
        }
        if previous.is(TT::PointerOrReference)
            || previous.ends_sequence((Kind::Coloncolon, TT::PointerOrReference))
        {
            return true;
        }
        previous.is_type_name(&self.lang)
    }

    fn l_paren_starts_cpp_cast(&self, tok: Tok<'a>) -> bool {
        self.is_cpp
            && tok.previous_non_comment().is_some_and(|left| {
                left.is(TT::TemplateCloser)
                    && left
                        .matching()
                        .and_then(FormatToken::previous_non_comment)
                        .is((
                            Kind::KwConstCast,
                            Kind::KwDynamicCast,
                            Kind::KwReinterpretCast,
                            Kind::KwStaticCast,
                        ))
            })
    }

    fn r_paren_ends_cast(&self, tok: Tok<'a>) -> bool {
        let (Some(l_paren), Some(before_r_paren)) = (tok.matching(), tok.prev()) else {
            return false;
        };
        if !self.is_cpp {
            return false;
        }
        if before_r_paren.same(l_paren) {
            return false;
        }
        let Some(after_r_paren) = tok.nxt() else {
            return false;
        };
        if l_paren.is_one_of((TT::OverloadedOperatorLParen, TT::FunctionTypeLParen)) {
            return false;
        }

        let left_of_parens = l_paren.previous_non_comment();
        if let Some(mut left) = left_of_parens {
            if left.is(Kind::RParen) && left.is_not(TT::CastRParen) {
                let Some(before) = left.matching().and_then(FormatToken::prev) else {
                    return false;
                };
                left = before;
            }
            if let Some(delete) = array_delete(left) {
                left = delete;
            }
            if left.has_ident.get() && left.prev().is(Kind::KwOperator) {
                return false;
            }
            if left.has_ident.get()
                && left.is_none_of((
                    TT::ObjCForIn,
                    Kind::KwReturn,
                    Kind::KwCase,
                    Kind::KwDelete,
                    Kind::KwThrow,
                ))
            {
                return false;
            }
            if left.is_one_of((
                Kind::At,
                Kind::RSquare,
                TT::OverloadedOperator,
                TT::TemplateCloser,
                Kind::Ellipsis,
            )) {
                return false;
            }
        }

        if after_r_paren.is(Kind::Question)
            || (after_r_paren.is(Kind::Ampamp) && !before_r_paren.is_type_name(&self.lang))
        {
            return false;
        }
        if after_r_paren.is_one_of((
            Kind::KwNoexcept,
            Kind::KwVolatile,
            Kind::KwConst,
            Kind::KwRequires,
            Kind::KwThrow,
            Kind::Arrow,
            Kw::Override,
            Kw::Final,
        )) || is_cpp_attribute(self.is_cpp, after_r_paren)
        {
            return false;
        }
        if after_r_paren.is_one_of((Kind::KwSizeof, Kind::KwAlignof))
            || (after_r_paren.kind.get().is_literal() && after_r_paren.is_not(Kind::StringLiteral))
        {
            return true;
        }

        if parens_are_type(before_r_paren, &self.lang)
            && after_r_paren.is_none_of((Kind::Equal, Kind::Semi, Kind::LBrace, Kind::Greater))
        {
            return true;
        }
        if left_of_parens.is_none() {
            return false;
        }

        let mut token = l_paren.nxt();
        while let Some(inner) = token
            && !inner.same(tok)
        {
            if inner.is(TT::BinaryOperator) {
                return false;
            }
            token = inner.nxt();
        }

        if after_r_paren.is_one_of((Kind::Identifier, Kind::KwThis)) {
            return true;
        }

        if after_r_paren.is(Kind::LParen) {
            let mut previous = Some(before_r_paren);
            while let Some(name) = previous
                && name.is(Kind::Identifier)
            {
                previous = name.prev();
                if let Some(coloncolon) = previous
                    && coloncolon.is(Kind::Coloncolon)
                {
                    previous = coloncolon.prev();
                }
                if same_tok(previous, Some(l_paren)) {
                    return true;
                }
            }
        }

        let Some(after_next) = after_r_paren.nxt() else {
            return false;
        };

        if self.style.language != LanguageKind::C
            && after_r_paren.is(Kind::LBrace)
            && after_r_paren.is(BlockKind::BracedInit)
        {
            return true;
        }

        let next_is_amp_or_star = after_r_paren.is_one_of((Kind::Amp, Kind::Star));
        if !(after_r_paren.is_unary_operator() || next_is_amp_or_star)
            || after_r_paren.is(Kind::Plus)
            || after_next.is_none_of((Kind::Identifier, Kind::NumericConstant))
        {
            return false;
        }
        if next_is_amp_or_star
            && (after_next.is(Kind::NumericConstant) || self.line.in_pp_directive.get())
        {
            return false;
        }
        if self.line.in_pp_directive.get() && after_r_paren.is(Kind::Minus) {
            return false;
        }

        if before_r_paren.is(Kind::RParen) {
            if before_r_paren.is(TT::CastRParen) {
                return false;
            }
            return before_r_paren
                .matching()
                .and_then(FormatToken::prev)
                .is_some_and(|previous| {
                    previous.is(Kind::RParen) && previous.matching().is(TT::FunctionTypeLParen)
                });
        }

        let mut previous = Some(before_r_paren);
        while let Some(inner) = previous
            && !inner.same(l_paren)
        {
            if inner.is_none_of((Kind::KwConst, Kind::Identifier, Kind::Coloncolon)) {
                return false;
            }
            previous = inner.prev();
        }
        true
    }

    fn determine_star_amp_usage(
        &self,
        tok: Tok<'a>,
        is_expression: bool,
        in_template_argument: bool,
    ) -> TT {
        let Some(previous) = tok.previous_non_comment() else {
            return TT::UnaryOperator;
        };
        if previous.is_type_name(&self.lang) {
            return TT::PointerOrReference;
        }
        if previous.is_placement_operator() && tok.is(Kind::Ampamp) {
            return TT::BinaryOperator;
        }
        let Some(next) = tok.next_non_comment() else {
            return TT::PointerOrReference;
        };
        if next.is(Kind::Greater) {
            return TT::PointerOrReference;
        }
        if in_template_argument && next.is(Kind::KwNoexcept) {
            return TT::BinaryOperator;
        }
        if next.is_one_of((
            Kind::Arrow,
            Kind::Equal,
            Kind::Comma,
            Kind::RParen,
            Kind::Semi,
            TT::RequiresClause,
        )) || (next.is(Kind::KwNoexcept) && !is_expression)
            || next.can_be_pointer_or_reference_qualifier()
            || (next.is(Kind::LBrace) && next.next_non_comment().is_none())
        {
            return TT::PointerOrReference;
        }
        if previous.is(Kind::Coloncolon) {
            return TT::PointerOrReference;
        }
        if previous.is(Kind::RParen) && previous.is(TT::TypeDeclarationParen) {
            return TT::PointerOrReference;
        }
        if determine_unary_operator_by_usage(tok) {
            return TT::UnaryOperator;
        }
        if next.is(Kind::LSquare) && next.is_not(TT::LambdaLSquare) {
            return TT::PointerOrReference;
        }
        if next.is(Kind::KwOperator) && !is_expression {
            return TT::PointerOrReference;
        }
        if previous.is(Kind::RBrace) && tok.is(Kind::Star) && previous.matching().is_none() {
            return TT::PointerOrReference;
        }
        if previous.ends_sequence((Kind::RSquare, Kind::LSquare, Kind::KwDelete)) {
            return TT::UnaryOperator;
        }
        if previous.kind.get().is_literal()
            || previous.is_one_of((
                Kind::RParen,
                Kind::RSquare,
                Kind::KwTrue,
                Kind::KwFalse,
                Kind::RBrace,
            ))
        {
            return TT::BinaryOperator;
        }

        let mut next_non_paren = Some(next);
        while let Some(paren) = next_non_paren
            && paren.is(Kind::LParen)
        {
            next_non_paren = paren.next_non_comment();
        }
        if next_non_paren.is_some_and(|tok| {
            tok.kind.get().is_literal()
                || tok.is_one_of((Kind::KwTrue, Kind::KwFalse))
                || tok.is_unary_operator()
        }) {
            return TT::BinaryOperator;
        }

        let next_is_identifier = next.kind.get().is_any_identifier();
        if in_template_argument && next_is_identifier {
            return TT::BinaryOperator;
        }
        if tok.is(Kind::Ampamp) && next.is_one_of((Kind::LParen, Kind::Star, Kind::Amp)) {
            return TT::BinaryOperator;
        }
        if next_is_identifier && let Some(after_next) = next.next_non_comment() {
            if after_next.is(Kind::Arrow) {
                return TT::BinaryOperator;
            }
            if after_next.is_pointer_or_reference() && !next.is_objc_lifetime_qualifier(self.style)
            {
                after_next.set_finalized_type(TT::BinaryOperator);
                return TT::BinaryOperator;
            }
        }
        if is_expression
            && !self.context().caret_found
            && self
                .line
                .first_non_comment()
                .is_none_or_not(TT::RequiresClauseInARequiresExpression)
        {
            return TT::BinaryOperator;
        }
        if self.scopes.last() == Some(&ScopeType::Class) {
            return TT::PointerOrReference;
        }
        if tok.is(Kind::Amp)
            && previous.kind.get().is_any_identifier()
            && is_chained_operator_amp_or_member(previous.previous_non_comment())
            && next_is_identifier
            && let Some(after_next) = next.next_non_comment()
            && (is_chained_operator_amp_or_member(Some(after_next)) || after_next.is(Kind::Semi))
        {
            return TT::BinaryOperator;
        }
        if self.line.is(LineType::SimpleRequirement)
            || self.scopes.last() == Some(&ScopeType::CompoundRequirement)
        {
            return TT::BinaryOperator;
        }
        TT::PointerOrReference
    }
}

fn parens_are_type(before_r_paren: Tok<'_>, lang: &LangOpts) -> bool {
    is_non_variable_template(before_r_paren)
        || before_r_paren.is(TT::TypeDeclarationParen)
        || before_r_paren.is_type_name(lang)
        || is_qualified_pointer_or_reference(before_r_paren)
}
