/*! Token consumption, preprocessor directives and whole lines of the token annotator, ported
from `clang/lib/Format/TokenAnnotator.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use super::brackets::get_scope_type;
use super::{
    AnnotatingParser, ContextType, can_be_objc_selector_component, must_break_after_attributes,
    starts_with_init_statement,
};
use crate::budget::is_too_deep_to_lay_out;
use crate::kinds::{Kind, Kw, Pp, TT};
use crate::line::Line;
use crate::line::{LineType, ScopeType};
use crate::style::LanguageKind;
use crate::token::{FormatToken, OptTok, Tok};

impl<'a> AnnotatingParser<'a, '_> {
    pub(super) fn consume_token(&mut self) -> bool {
        if is_too_deep_to_lay_out() {
            self.next();
            return false;
        }
        let Some(tok) = self.current else {
            return false;
        };
        if tok.is(Kind::Comment) {
            self.next();
            return true;
        }
        let previous = tok.previous_non_comment();
        if self.is_cpp
            && previous.is(TT::AttributeRSquare)
            && tok.is_one_of((
                Kind::KwIf,
                Kind::KwSwitch,
                Kind::KwCase,
                Kind::KwDefault,
                Kind::KwFor,
                Kind::KwWhile,
            ))
            && must_break_after_attributes(tok, self.style)
        {
            tok.must_break_before.set(true);
        }
        self.next();
        match tok.kind.get() {
            Kind::Plus | Kind::Minus => {
                if previous.is_none() && self.line.must_be_declaration.get() {
                    tok.set_type(TT::ObjCMethodSpecifier);
                }
            }
            Kind::Colon => {
                let Some(previous) = previous else {
                    return false;
                };
                if !tok.is_type_finalized() {
                    self.consume_colon(tok, previous);
                }
            }
            Kind::KwIf => {
                if self.current.is((Kind::KwConstexpr, Kind::Identifier)) {
                    self.next();
                }
                return self.consume_condition(true);
            }
            Kind::KwWhile => return self.consume_condition(false),
            Kind::KwFor => {
                if self.is_cpp && self.current.is(Kind::KwCoAwait) {
                    self.next();
                }
                self.context_mut().colon_is_for_range_expr = true;
                if self.current.is_none_or_not(Kind::LParen) {
                    return false;
                }
                self.next();
                return self.parse_parens(false);
            }
            Kind::LParen => return self.consume_l_paren(tok, previous),
            Kind::LSquare => return self.parse_square(),
            Kind::LBrace => {
                if self.is_cpp {
                    if tok.is(TT::RequiresExpressionLBrace) {
                        self.line.line_type.set(LineType::RequiresExpression);
                    }
                } else if self.style.is_text_proto()
                    && let Some(previous) = previous
                    && previous.is_not(TT::DictLiteral)
                {
                    previous.set_type(TT::SelectorName);
                }
                self.scopes.push(get_scope_type(tok));
                return self.parse_brace();
            }
            Kind::Less => {
                if self.parse_angle() {
                    tok.set_type(TT::TemplateOpener);
                    if self.style.is_text_proto()
                        || (self.style.language == LanguageKind::Proto
                            && previous.is((TT::SelectorName, TT::DictLiteral)))
                    {
                        tok.set_type(TT::DictLiteral);
                        if let Some(previous) = previous
                            && previous.is_not(TT::DictLiteral)
                        {
                            previous.set_type(TT::SelectorName);
                        }
                    }
                } else {
                    tok.set_type(TT::BinaryOperator);
                    self.non_template_less.insert(std::ptr::from_ref(tok));
                    self.current = Some(tok);
                    self.next();
                }
            }
            Kind::RParen | Kind::RSquare => return false,
            Kind::RBrace => {
                self.scopes.pop();
                if previous.is_some() {
                    return false;
                }
            }
            Kind::Greater => {
                if !self.style.is_text_proto() && tok.is(TT::Unknown) {
                    tok.set_type(TT::BinaryOperator);
                }
                if previous.is(TT::TemplateCloser) {
                    tok.spaces_required_before.set(1);
                }
            }
            Kind::KwOperator => {
                if !self.style.is_proto() && !self.consume_conversion_function(tok) {
                    self.consume_overloaded_operator();
                }
            }
            Kind::Question => {
                self.parse_conditional();
            }
            Kind::KwTemplate => {
                self.parse_template_declaration();
            }
            Kind::Comma => self.consume_comma(tok),
            Kind::Identifier => {
                if tok.is_one_of((Kw::UuHasInclude, Kw::UuHasIncludeNext)) {
                    self.parse_has_include();
                }
                if self.is_cpp
                    && let Some(next) = tok.next_non_comment()
                    && next.is(Kind::LParen)
                    && previous.is((
                        Kind::KwUuCdecl,
                        Kind::KwUuStdcall,
                        Kind::KwUuFastcall,
                        Kind::KwUuThiscall,
                        Kind::KwUuRegcall,
                        Kind::KwUuVectorcall,
                    ))
                {
                    tok.set_finalized_type(TT::FunctionDeclarationName);
                    next.set_finalized_type(TT::FunctionDeclarationLParen);
                }
                if self.style.allow_break_before_qt_property
                    && self.context().role == ContextType::QtProperty
                    && tok.is_qt_property()
                {
                    tok.set_finalized_type(TT::QtProperty);
                }
            }
            Kind::Arrow => {
                if tok.is_not(TT::LambdaArrow) && previous.is(Kind::KwNoexcept) {
                    tok.set_type(TT::TrailingReturnArrow);
                }
            }
            Kind::Equal if self.scopes.last() == Some(ScopeType::Enum) => {
                tok.set_finalized_type(TT::EnumEqual);
            }
            _ => {}
        }
        true
    }

    fn consume_condition(&mut self, is_if: bool) -> bool {
        if self.current.is(Kind::LParen) {
            self.next();
            return self.parse_parens(is_if);
        }
        true
    }

    fn consume_colon(&mut self, tok: Tok<'a>, previous: Tok<'a>) {
        let line = self.line;
        let context = self.context();
        if line.first.is(Kind::KwAsm) {
            tok.set_type(TT::InlineASMColon);
        } else if context.colon_is_dict_literal || self.style.is_proto() {
            tok.set_type(TT::DictLiteral);
            if self.style.is_text_proto() {
                previous.set_type(TT::SelectorName);
            }
        } else if context.colon_is_objc_method_expr || line.starts_with((TT::ObjCMethodSpecifier,))
        {
            tok.set_type(TT::ObjCMethodExpr);
            let before_previous = previous.prev();
            let is_unknown_identifier_in_method_declaration = line
                .starts_with((TT::ObjCMethodSpecifier,))
                && previous.is(Kind::Identifier)
                && previous.is(TT::Unknown);
            if before_previous.is_none_or(|before| {
                !(before.is(TT::CastRParen)
                    || (before.is(TT::ObjCMethodExpr) && before.is(Kind::Colon)))
                    || before.is(Kind::RSquare)
            }) || context.longest_objc_selector_name == 0
                || is_unknown_identifier_in_method_declaration
            {
                previous.set_type(TT::SelectorName);
                let context = self.context_mut();
                let first = match context.first_objc_selector_name {
                    None => {
                        context.first_objc_selector_name = Some(previous);
                        previous
                    }
                    Some(first) => {
                        if previous.column_width.get() > context.longest_objc_selector_name {
                            context.longest_objc_selector_name = previous.column_width.get();
                        }
                        first
                    }
                };
                previous
                    .parameter_index
                    .set(first.objc_selector_name_parts.get());
                first
                    .objc_selector_name_parts
                    .set(first.objc_selector_name_parts.get() + 1);
            }
        } else if context.colon_is_for_range_expr {
            tok.set_type(TT::RangeBasedForLoopColon);
            let mut token = Some(previous);
            while let Some(current) = token
                && current.is_none_of((Kind::Semi, Kind::LParen))
            {
                if current.is_pointer_or_reference() {
                    current.set_finalized_type(TT::PointerOrReference);
                }
                token = current.prev();
            }
        } else if context.role == ContextType::C11GenericSelection {
            tok.set_type(TT::GenericSelectionColon);
            if previous.is_pointer_or_reference() {
                previous.set_finalized_type(TT::PointerOrReference);
            }
        } else if self.current.is(Kind::NumericConstant)
            || (previous.is(TT::StartOfName) && self.scopes.last() == Some(ScopeType::Class))
        {
            tok.set_type(TT::BitFieldColon);
        } else if self.outer_contexts.is_empty()
            && line.first_non_comment().is_none_or_not((
                Kind::KwEnum,
                Kind::KwCase,
                Kind::KwDefault,
            ))
            && !line.starts_with((Kind::KwTypedef, Kind::KwEnum))
        {
            if previous.is_one_of((Kind::RParen, Kind::KwNoexcept))
                || previous.closes_requires_clause.get()
            {
                tok.set_type(TT::CtorInitializerColon);
            } else if previous.is(Kind::KwTry) {
                if previous
                    .previous_non_comment()
                    .is((Kind::RParen, Kind::KwNoexcept))
                {
                    tok.set_type(TT::CtorInitializerColon);
                }
            } else {
                tok.set_type(TT::InheritanceColon);
                if previous.is_access_specifier_keyword() {
                    line.line_type.set(LineType::AccessModifier);
                }
            }
        } else if can_be_objc_selector_component(previous)
            && let Some(next) = tok.next_non_comment()
            && (next.is_one_of((Kind::RParen, Kind::Comma))
                || (can_be_objc_selector_component(next) && next.nxt().is(Kind::Colon)))
        {
            tok.set_type(TT::ObjCSelector);
        }
    }

    fn consume_l_paren(&mut self, tok: Tok<'a>, previous: Option<Tok<'a>>) -> bool {
        if let Some(previous) = previous
            && previous.is(Kind::RParen)
            && let Some(opener) = previous.matching()
            && opener.is(TT::OverloadedOperatorLParen)
        {
            previous.set_type(TT::OverloadedOperator);
            opener.set_type(TT::OverloadedOperator);
            tok.set_type(TT::OverloadedOperatorLParen);
        }

        if !self.parse_parens(false) {
            return false;
        }
        let line = self.line;
        if line.must_be_declaration.get()
            && self.outer_contexts.is_empty()
            && !self.context().is_expression
            && !line.starts_with((TT::ObjCProperty,))
            && !line.starts_with((Kind::LParen,))
            && tok.is_none_of((TT::TypeDeclarationParen, TT::RequiresExpressionLParen))
            && previous.is_none_or(|previous| {
                !previous.is_attribute()
                    && previous.is_none_of((TT::RequiresClause, TT::BinaryOperator))
            })
        {
            line.might_be_function_decl.set(true);
            tok.might_be_function_decl_paren.set(true);
        }
        true
    }

    fn consume_conversion_function(&self, tok: Tok<'a>) -> bool {
        if !self.is_cpp {
            return false;
        }
        let Some(current) = self.current else {
            return false;
        };
        if !current.has_ident.get()
            || current.is_placement_operator()
            || current.is(Kind::KwCoAwait)
            || current.word.get().kind.punctuator().is_some()
        {
            return false;
        }
        let l_paren = if current.starts_sequence((
            Kind::KwDecltype,
            Kind::LParen,
            Kind::KwAuto,
            Kind::RParen,
        )) {
            current
                .nxt()
                .and_then(FormatToken::nxt)
                .and_then(FormatToken::nxt)
                .and_then(FormatToken::nxt)
        } else {
            let mut l_paren = current.nxt();
            while let Some(token) = l_paren
                && token.is_not(Kind::LParen)
            {
                if token.is_pointer_or_reference() {
                    token.set_finalized_type(TT::PointerOrReference);
                }
                l_paren = token.nxt();
            }
            l_paren
        };
        if let Some(l_paren) = l_paren
            && l_paren.is(Kind::LParen)
        {
            if !self.context().is_expression {
                tok.set_finalized_type(TT::FunctionDeclarationName);
                l_paren.set_finalized_type(TT::FunctionDeclarationLParen);
            }
            return true;
        }
        false
    }

    fn consume_overloaded_operator(&mut self) {
        while let Some(current) = self.current
            && current.is_none_of((Kind::LParen, Kind::Semi, Kind::RParen, Kind::RBrace))
        {
            if current.is_one_of((Kind::Star, Kind::Amp)) {
                current.set_type(TT::PointerOrReference);
            }
            let Some(next) = current.next_non_comment() else {
                break;
            };
            if next.is(Kind::Less) {
                self.next();
            } else {
                self.consume_token();
            }
            let Some(current) = self.current else {
                break;
            };
            let Some(previous) = current.previous_non_comment() else {
                break;
            };
            if current.is(Kind::Comma) && previous.is_not(Kind::KwOperator) {
                break;
            }
            if previous.is_one_of((
                TT::BinaryOperator,
                TT::UnaryOperator,
                Kind::Comma,
                Kind::Arrow,
            )) || (!previous.is_type_finalized() && previous.is_pointer_or_reference())
                || previous.text.get().starts_with("\"\"")
            {
                previous.set_type(TT::OverloadedOperator);
                if current.is_one_of((Kind::Less, Kind::Greater)) {
                    break;
                }
            }
        }
        if let Some(current) = self.current {
            if current.is(Kind::LParen) {
                current.set_type(TT::OverloadedOperatorLParen);
            }
            if let Some(previous) = current.prev()
                && previous.is(TT::BinaryOperator)
            {
                previous.set_type(TT::OverloadedOperator);
            }
        }
    }

    fn consume_comma(&mut self, tok: Tok<'a>) {
        let context = self.context();
        match context.role {
            ContextType::CtorInitializer => tok.set_type(TT::CtorInitializerComma),
            ContextType::InheritanceList => tok.set_type(TT::InheritanceComma),
            _ => {
                if let Some(name) = context.first_start_of_name
                    && (self.outer_contexts.is_empty() || starts_with_init_statement(self.line))
                {
                    name.part_of_multi_variable_decl_stmt.set(true);
                    self.line.is_multi_variable_decl_stmt.set(true);
                }
            }
        }
        if context.role == ContextType::ForEachMacro {
            self.context_mut().is_expression = true;
        }
    }

    fn parse_include_directive(&mut self) {
        if self.current.is(Kind::Less) {
            self.next();
            while let Some(current) = self.current {
                if current.is_not(Kind::Comment) && !current.text.get().starts_with("//") {
                    current.set_type(TT::ImplicitStringLiteral);
                }
                self.next();
            }
        }
    }

    fn keep_paths_in_angles(&self) {
        let mut is_inside = false;
        let mut at = self.current;
        while let Some(tok) = at {
            if is_inside {
                tok.set_finalized_type(TT::ImplicitStringLiteral);
            }
            if tok.is(Kind::Less) {
                is_inside = true;
            } else if tok.is(Kind::Greater) {
                is_inside = false;
            }
            at = tok.nxt();
        }
    }

    fn keep_paths_in_arguments(&self) {
        let mut at = self.current;
        while let Some(tok) = at {
            at = tok.nxt();
            if !tok.is(Kind::Less) || !tok.prev().is((Kind::LParen, Kind::Comma)) {
                continue;
            }
            let mut names_a_file = false;
            let mut end = tok.nxt().filter(|name| !name.has_whitespace_before());
            while let Some(part) = end
                && part.is_not(Kind::Greater)
            {
                let is_part = part.has_ident.get()
                    || part.is_one_of((
                        Kind::Slash,
                        Kind::Period,
                        Kind::Minus,
                        Kind::Minusminus,
                        Kind::Plus,
                        Kind::Plusplus,
                        Kind::NumericConstant,
                    ));
                names_a_file |= part.is_one_of((Kind::Slash, Kind::Period));
                end = part
                    .nxt()
                    .filter(|next| is_part && !next.has_whitespace_before());
            }
            if let Some(end) = end
                && names_a_file
            {
                let mut part = tok.nxt();
                while let Some(inner) = part {
                    inner.set_finalized_type(TT::ImplicitStringLiteral);
                    part = inner.nxt().filter(|_| !std::ptr::eq(inner, end));
                }
                at = end.nxt();
            }
        }
    }

    fn parse_warning_or_error(&mut self) {
        self.next();
        self.next();
        while let Some(current) = self.current {
            current.set_type(TT::ImplicitStringLiteral);
            self.next();
        }
    }

    fn parse_pragma(&mut self) {
        self.next();
        if self.current.is((Kw::Mark, Kw::Option, Kw::Region)) {
            let is_mark_or_region = self.current.is((Kw::Mark, Kw::Region));
            self.next();
            self.next();
            while let Some(current) = self.current {
                if is_mark_or_region || current.prev().is(TT::BinaryOperator) {
                    current.set_type(TT::ImplicitStringLiteral);
                }
                self.next();
            }
        }
    }

    fn parse_has_include(&mut self) {
        if self.current.is_none_or_not(Kind::LParen) {
            return;
        }
        self.next();
        self.parse_include_directive();
        self.next();
    }

    fn parse_preprocessor_directive(&mut self) -> LineType {
        let mut line_type = LineType::PreprocessorDirective;
        self.next();
        let Some(directive) = self.current else {
            return line_type;
        };
        if directive.is(Kind::NumericConstant) {
            directive.spaces_required_before.set(1);
            return line_type;
        }
        if !directive.has_ident.get() {
            return line_type;
        }
        self.keep_paths_in_arguments();
        match directive.word.get().pp {
            Pp::Include | Pp::IncludeNext | Pp::Import => {
                self.next();
                self.parse_include_directive();
                self.keep_paths_in_angles();
                line_type = LineType::ImportStatement;
            }
            Pp::Error | Pp::Warning => self.parse_warning_or_error(),
            Pp::Pragma => self.parse_pragma(),
            Pp::If | Pp::Elif => {
                self.context_mut().is_expression = true;
                self.next();
                if let Some(current) = self.current {
                    current.spaces_required_before.set(1);
                }
                self.parse_line();
            }
            Pp::Embed => {
                self.next();
                self.keep_paths_in_angles();
            }
            _ => {}
        }
        while let Some(tok) = self.current {
            self.next();
            if tok.is(Kind::LParen) {
                self.parse_parens(false);
            } else if tok.is_one_of((Kw::UuHasInclude, Kw::UuHasIncludeNext)) {
                self.parse_has_include();
            }
        }
        line_type
    }

    pub(crate) fn parse_line(&mut self) -> LineType {
        let Some(first) = self.current else {
            return LineType::Invalid;
        };
        let line = self.line;
        self.non_template_less.clear();
        if !line.in_macro_body.get() && first.is(Kind::Hash) {
            return self.parse_preprocessor_directive();
        }
        if line.in_macro_body.get() {
            self.keep_paths_in_arguments();
        }

        if first.is(Pp::Import)
            && first
                .nxt()
                .is((Kind::StringLiteral, Kind::Identifier, Kind::KwStatic))
        {
            self.next();
            self.parse_include_directive();
            return LineType::ImportStatement;
        }

        if first.is(Kind::Less) && ends_with_greater(line) {
            self.parse_include_directive();
            return LineType::ImportStatement;
        }

        if self.style.language == LanguageKind::Proto
            && line.level.get() == 0
            && first.is_one_of((Kw::Option, Kw::Package))
        {
            self.next();
            if self.current.is(Kind::Identifier) {
                while self.current.is_some() {
                    self.next();
                }
                return LineType::ImportStatement;
            }
        }

        let mut keyword_virtual_found = false;
        while let Some(current) = self.current {
            if current.is(Kind::KwVirtual) {
                keyword_virtual_found = true;
            }
            if !self.consume_token() {
                return LineType::Invalid;
            }
        }
        let line_type = line.line_type.get();
        if matches!(
            line_type,
            LineType::AccessModifier | LineType::RequiresExpression | LineType::SimpleRequirement
        ) {
            return line_type;
        }
        if keyword_virtual_found {
            return LineType::VirtualFunctionDecl;
        }

        if line.starts_with((TT::ObjCMethodSpecifier,)) {
            let context = self.context();
            if let Some(name) = context.first_objc_selector_name {
                name.longest_objc_selector_name
                    .set(context.longest_objc_selector_name);
            }
            return LineType::ObjCMethodDecl;
        }

        if self
            .outer_contexts
            .iter()
            .chain([self.context()])
            .any(|context| context.role == ContextType::StructArrayInitializer)
        {
            return LineType::ArrayOfStructInitializer;
        }

        LineType::Other
    }
}

fn ends_with_greater(line: Line<'_>) -> bool {
    let last = line.last();
    let code = if last.is(Kind::Comment) {
        last.previous_non_comment()
    } else {
        Some(last)
    };
    code.is(Kind::Greater)
}
