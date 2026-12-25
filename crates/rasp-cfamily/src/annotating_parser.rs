/*! The first half of the token annotator: bracket matching, token types and the
entry points of the annotation, ported from `clang/lib/Format/TokenAnnotator.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

mod brackets;
mod consume;
mod token_type;

use rustc_hash::FxHashSet;

use crate::annotator::TokenAnnotator;
use crate::budget::is_spent;
use crate::expression_parser::ExpressionParser;
use crate::kinds::{Kind, LangOpts, TT};
use crate::lexer::is_clang_format_off;
use crate::line::{Line, LineType, ScopeType};
use crate::numbers::saturate;
use crate::scopes::Scopes;
use crate::style::{
    ArrayInitializerAlignmentStyle, AttributeBreakingStyle, FormatStyle, PPDirectiveIndentStyle,
};
use crate::token::{FormatToken, OptTok, Tok};

pub(crate) fn must_break_after_attributes(tok: &FormatToken<'_>, style: &FormatStyle) -> bool {
    match style.break_after_attributes {
        AttributeBreakingStyle::Always => true,
        AttributeBreakingStyle::Never => false,
        AttributeBreakingStyle::Leave | AttributeBreakingStyle::LeaveAll => {
            tok.newlines_before.get() > 0
        }
    }
}

pub(crate) fn starts_with_init_statement(line: Line<'_>) -> bool {
    line.starts_with((Kind::KwFor,))
        || line.starts_with((Kind::KwIf,))
        || line.starts_with((Kind::KwSwitch,))
}

pub(crate) const fn can_be_objc_selector_component(tok: &FormatToken<'_>) -> bool {
    tok.has_ident.get()
}

pub(crate) fn is_lambda_parameter_list(left: Tok<'_>) -> bool {
    let mut left = left;
    if let Some(previous) = left.prev()
        && previous.is(Kind::Greater)
        && let Some(opener) = previous.matching()
        && opener.is(TT::TemplateOpener)
    {
        left = opener;
    }
    left.prev().is_some_and(|previous| {
        previous.is(Kind::RSquare) && previous.matching().is(TT::LambdaLSquare)
    })
}

pub(crate) fn is_keyword_with_condition(tok: &FormatToken<'_>) -> bool {
    tok.is_one_of((
        Kind::KwIf,
        Kind::KwFor,
        Kind::KwWhile,
        Kind::KwSwitch,
        Kind::KwConstexpr,
        Kind::KwCatch,
    ))
}

pub(crate) fn is_cpp_attribute(is_cpp: bool, tok: &FormatToken<'_>) -> bool {
    if !is_cpp || !tok.starts_sequence((Kind::LSquare, Kind::LSquare)) {
        return false;
    }
    if tok.prev().is((Kind::At, Kind::LSquare)) {
        return false;
    }
    let Some(first) = tok.nxt().and_then(FormatToken::nxt) else {
        return false;
    };
    if first.starts_sequence((Kind::KwUsing, Kind::Identifier, Kind::Colon)) {
        return true;
    }
    if first.is_not(Kind::Identifier) {
        return false;
    }
    let mut attribute = Some(first);
    while let Some(current) = attribute
        && !current.starts_sequence((Kind::RSquare, Kind::RSquare))
    {
        if current.is(Kind::Colon)
            || current.starts_sequence((Kind::Identifier, Kind::Identifier))
            || current.starts_sequence((Kind::RParen, Kind::Identifier))
        {
            return false;
        }
        if current.is(Kind::Ellipsis) {
            return true;
        }
        attribute = current.nxt();
    }
    attribute.is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ContextType {
    #[default]
    Unknown,
    CtorInitializer,
    ForEachMacro,
    InheritanceList,
    StructArrayInitializer,
    TemplateArgument,
    C11GenericSelection,
    QtProperty,
}

struct Context<'a> {
    kind: Kind,
    binding_strength: u32,
    is_expression: bool,
    longest_objc_selector_name: u32,
    colon_is_for_range_expr: bool,
    colon_is_dict_literal: bool,
    colon_is_objc_method_expr: bool,
    first_objc_selector_name: Option<Tok<'a>>,
    first_start_of_name: Option<Tok<'a>>,
    can_be_expression: bool,
    caret_found: bool,
    in_cpp11_attribute_specifier: bool,
    in_static_assert_first_argument: bool,
    role: ContextType,
}

impl Context<'_> {
    const fn new(kind: Kind, binding_strength: u32, is_expression: bool) -> Self {
        Self {
            kind,
            binding_strength,
            is_expression,
            longest_objc_selector_name: 0,
            colon_is_for_range_expr: false,
            colon_is_dict_literal: false,
            colon_is_objc_method_expr: false,
            first_objc_selector_name: None,
            first_start_of_name: None,
            can_be_expression: true,
            caret_found: false,
            in_cpp11_attribute_specifier: false,
            in_static_assert_first_argument: false,
            role: ContextType::Unknown,
        }
    }
}

pub(crate) struct AnnotatingParser<'a, 'r> {
    outer_contexts: Vec<Context<'a>>,
    current_context: Context<'a>,
    style: &'r FormatStyle,
    line: Line<'a>,
    current: Option<Tok<'a>>,
    auto_found: bool,
    is_cpp: bool,
    lang: LangOpts,
    scopes: &'r mut Scopes,
    non_template_less: FxHashSet<*const FormatToken<'a>>,
    template_declaration_depth: u32,
}

impl<'a, 'r> AnnotatingParser<'a, 'r> {
    pub(crate) fn new(
        style: &'r FormatStyle,
        lang: LangOpts,
        line: Line<'a>,
        scopes: &'r mut Scopes,
    ) -> Self {
        let parser = Self {
            outer_contexts: Vec::with_capacity(8),
            current_context: Context::new(Kind::Unknown, 1, false),
            style,
            line,
            current: Some(line.first),
            auto_found: false,
            is_cpp: style.is_cpp(),
            lang,
            scopes,
            non_template_less: FxHashSet::default(),
            template_declaration_depth: 0,
        };
        parser.reset_token_metadata();
        parser
    }

    const fn context(&self) -> &Context<'a> {
        &self.current_context
    }

    const fn context_mut(&mut self) -> &mut Context<'a> {
        &mut self.current_context
    }

    fn push_context(&mut self, kind: Kind, increase: u32) {
        let parent = self.context();
        let context = Context::new(
            kind,
            parent.binding_strength + increase,
            parent.is_expression,
        );
        let parent = std::mem::replace(&mut self.current_context, context);
        self.outer_contexts.push(parent);
    }

    fn pop_context(&mut self) {
        let is_struct_array = self.style.align_array_of_structures
            != ArrayInitializerAlignmentStyle::None
            && self.context().role == ContextType::StructArrayInitializer;
        if let Some(parent) = self.outer_contexts.pop() {
            self.current_context = parent;
        }
        if is_struct_array {
            self.context_mut().role = ContextType::StructArrayInitializer;
        }
    }

    fn next(&mut self) {
        let Some(current) = self.current else {
            return;
        };
        current
            .nesting_level
            .set(saturate(self.outer_contexts.len()));
        current
            .binding_strength
            .set(self.context().binding_strength);
        self.modify_context(current);
        self.determine_token_type(current);
        self.current = current.nxt().filter(|_| !is_spent());
        self.reset_token_metadata();
    }

    fn reset_token_metadata(&self) {
        let Some(current) = self.current else {
            return;
        };
        if !current.is_type_finalized()
            && current.is_none_of((
                TT::LambdaLSquare,
                TT::LambdaLBrace,
                TT::AttributeMacro,
                TT::IfMacro,
                TT::ForEachMacro,
                TT::TypenameMacro,
                TT::FunctionLBrace,
                TT::ImplicitStringLiteral,
                TT::InlineASMBrace,
                TT::FatArrow,
                TT::LambdaArrow,
                TT::NamespaceMacro,
                TT::OverloadedOperator,
                TT::RegexLiteral,
                TT::TemplateString,
                TT::ObjCStringLiteral,
                TT::UntouchableMacroFunc,
                TT::StatementAttributeLikeMacro,
                TT::FunctionLikeOrFreestandingMacro,
                TT::ClassLBrace,
                TT::EnumLBrace,
                TT::RecordLBrace,
                TT::StructLBrace,
                TT::UnionLBrace,
                TT::RequiresClause,
                TT::RequiresClauseInARequiresExpression,
                TT::RequiresExpression,
                TT::RequiresExpressionLParen,
                TT::RequiresExpressionLBrace,
                TT::CompoundRequirementLBrace,
                TT::BracedListLBrace,
                TT::FunctionLikeMacro,
            ))
        {
            current.set_type(TT::Unknown);
        }
        *current.role.borrow_mut() = None;
        current.matching_paren.set(None);
        current.fake_l_parens.borrow_mut().clear();
        current.fake_r_parens.set(0);
    }
}

pub(crate) fn max_nesting_depth(line: Line<'_>) -> u32 {
    let mut result = 0;
    let mut tok = Some(line.first);
    while let Some(current) = tok {
        result = result.max(current.nesting_level.get());
        tok = current.nxt();
    }
    result
}

pub(crate) fn skip_name_qualifier(tok: Tok<'_>) -> Option<Tok<'_>> {
    if tok.is_not(Kind::Identifier) {
        return None;
    }
    let mut tok = tok.next_non_comment()?;
    if tok.is(Kind::Coloncolon) {
        return tok.next_non_comment();
    }
    if tok.is(TT::TemplateOpener) {
        tok = tok.matching()?.next_non_comment()?;
    }
    if tok.is(Kind::Coloncolon) {
        tok.next_non_comment()
    } else {
        None
    }
}

pub(crate) fn get_function_name<'a>(line: Line<'a>) -> Option<(Tok<'a>, Tok<'a>)> {
    let mut name: Option<Tok<'a>> = None;
    let mut next = line.first_non_comment();
    while let Some(mut tok) = next {
        if tok.is(TT::AttributeLSquare) {
            next = tok.matching()?.next_non_comment();
            continue;
        }
        if let Some(name) = name {
            if tok.is(Kind::LParen) && tok.is(TT::Unknown) && tok.matching().is_some() {
                return Some((name, tok));
            }
            return None;
        }
        if tok.is_one_of((
            Kind::KwFriend,
            Kind::KwInline,
            Kind::KwVirtual,
            Kind::KwConstexpr,
            Kind::KwConsteval,
            Kind::KwExplicit,
        )) {
            next = tok.next_non_comment();
            continue;
        }
        if tok.is(Kind::KwTemplate) {
            tok = tok.next_non_comment()?;
            if tok.is_not(TT::TemplateOpener) {
                return None;
            }
            next = tok.matching()?.next_non_comment();
            continue;
        }
        if tok.is(Kind::Coloncolon) {
            tok = tok.nxt()?;
        }
        while let Some(unqualified) = skip_name_qualifier(tok) {
            tok = unqualified;
        }
        if tok.is(Kind::Tilde) {
            tok = tok.nxt()?;
        }
        if tok.is_not(Kind::Identifier) || tok.is_not(TT::Unknown) {
            return None;
        }
        name = Some(tok);
        next = tok.next_non_comment();
    }
    None
}

pub(crate) fn is_ctor_or_dtor_name(tok: &FormatToken<'_>) -> bool {
    let mut previous = tok.prev();
    if let Some(tilde) = previous
        && tilde.is(Kind::Tilde)
    {
        previous = tilde.prev();
    }
    let Some(mut previous) = previous else {
        return false;
    };
    if !previous.ends_sequence((Kind::Coloncolon, Kind::Identifier))
        && !previous.ends_sequence((Kind::Coloncolon, TT::TemplateCloser))
    {
        return false;
    }
    if let Some(closer) = previous.prev()
        && closer.is(TT::TemplateCloser)
        && let Some(opener) = closer.matching()
    {
        previous = opener;
    }
    previous
        .prev()
        .is_some_and(|class_name| class_name.text.get() == tok.text.get())
}

impl TokenAnnotator<'_> {
    const fn scope_stack(&mut self, in_macro_body: bool) -> &mut Scopes {
        if in_macro_body {
            &mut self.macro_body_scopes
        } else {
            &mut self.scopes
        }
    }

    pub fn set_comment_line_levels(&self, lines: &[Line<'_>]) {
        let mut next_non_comment_line: Option<Line<'_>> = None;
        for &line in lines.iter().rev() {
            let column = line.first.original_column.get();
            if let Some(next_line) = next_non_comment_line
                && next_line.first.newlines_before.get() < 2
                && line.is_comment()
                && !is_clang_format_off(line.first.text.get())
                && next_line.first.original_column.get() == column
            {
                let is_directive_or_import = next_line.is(LineType::PreprocessorDirective)
                    || next_line.is(LineType::ImportStatement);
                if is_directive_or_import {
                    line.line_type.set(LineType::CommentAbovePPDirective);
                }
                let indent_width = self.style.indent_width;
                if next_line.first.finalized.get()
                    && indent_width > 0
                    && column.is_multiple_of(indent_width)
                {
                    line.level.set(column / indent_width);
                } else if is_directive_or_import
                    && matches!(
                        self.style.indent_pp_directives,
                        PPDirectiveIndentStyle::None | PPDirectiveIndentStyle::AfterHash
                    )
                {
                    line.level.set(0);
                } else {
                    line.level.set(next_line.level.get());
                }
            } else {
                next_non_comment_line = line.first.is_not(Kind::RBrace).then_some(line);
            }
            self.set_comment_line_levels(&line.children.borrow());
        }
    }

    pub fn annotate(&mut self, line: Line<'_>) {
        let in_macro_body = line.in_macro_body.get();
        if !in_macro_body {
            self.macro_body_scopes.clear();
        }

        let style = self.style;
        let lang = self.lang;
        let line_type =
            AnnotatingParser::new(style, lang, line, self.scope_stack(in_macro_body)).parse_line();
        line.line_type.set(line_type);

        let children = line.children.borrow();
        if !children.is_empty() {
            self.scope_stack(in_macro_body).push(ScopeType::Other);
            let in_requires_expression = line.is(LineType::RequiresExpression);
            for child in children.iter() {
                if in_requires_expression
                    && child.first.is_none_of((
                        Kind::KwTypename,
                        Kind::KwRequires,
                        TT::CompoundRequirementLBrace,
                    ))
                {
                    child.line_type.set(LineType::SimpleRequirement);
                }
                self.annotate(child);
            }
            self.scope_stack(in_macro_body).pop();
        }
        drop(children);

        if max_nesting_depth(line) > 50 {
            line.line_type.set(LineType::Invalid);
        }
        if line.is(LineType::Invalid) {
            return;
        }

        ExpressionParser::new(style, line).parse(0);

        if self.is_cpp
            && let Some((name, opening_paren)) = get_function_name(line)
            && (self.scope_stack(in_macro_body).last() == Some(ScopeType::Class)
                || line.ends_with((TT::FunctionLBrace,))
                || is_ctor_or_dtor_name(name))
        {
            name.set_finalized_type(TT::CtorDtorDeclName);
            opening_paren.set_finalized_type(TT::FunctionDeclarationLParen);
        }

        if line.starts_with((TT::ObjCMethodSpecifier,)) {
            line.line_type.set(LineType::ObjCMethodDecl);
        } else if line.starts_with((TT::ObjCDecl,)) {
            line.line_type.set(LineType::ObjCDecl);
        } else if line.starts_with((TT::ObjCProperty,)) {
            line.line_type.set(LineType::ObjCProperty);
        }

        let first = line.first;
        first.spaces_required_before.set(1);
        first.can_break_before.set(first.must_break_before.get());
    }
}
