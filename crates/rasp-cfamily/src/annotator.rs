/*! Formatting decisions per token, ported from `clang/lib/Format/TokenAnnotator.cpp` of
LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

mod breaking;
mod debug;
mod declaration;
mod penalty;
mod spacing;

use crate::annotating_parser::must_break_after_attributes;
use crate::kinds::{Kind, LangOpts, TT};
use crate::line::{Line, LineType, ScopeType};
use crate::style::{
    ArrayInitializerAlignmentStyle, BinPackArgumentsStyle, BinPackParametersStyle,
    BraceWrappingAfterControlStatementStyle, BracedListStyle, BreakBeforeReturnTypeStyle,
    BreakConstructorInitializersStyle, BreakInheritanceListStyle, FormatStyle, LanguageKind,
    PointerAlignmentStyle, ReferenceAlignmentStyle, ReturnTypeBreakingStyle,
};
use crate::token::{BlockKind, FormatToken, OptTok, Tok};

pub use debug::debug_dump;
use declaration::{find_return_type_start, is_function_declaration_name};

pub struct TokenAnnotator<'s> {
    pub(crate) style: &'s FormatStyle,
    pub(crate) is_cpp: bool,
    pub(crate) lang: LangOpts,
    pub(crate) scopes: Vec<ScopeType>,
    pub(crate) macro_body_scopes: Vec<ScopeType>,
}

fn starts_next_parameter(current: &FormatToken<'_>, style: &FormatStyle) -> bool {
    let Some(previous) = current.prev() else {
        return false;
    };
    if current.is(TT::CtorInitializerComma)
        && style.break_constructor_initializers == BreakConstructorInitializersStyle::BeforeComma
    {
        return true;
    }
    if style.language == LanguageKind::Proto && current.is(TT::SelectorName) {
        return true;
    }
    if current.is(TT::QtProperty) {
        return true;
    }
    previous.is(Kind::Comma)
        && !current.is_trailing_comment()
        && ((previous.is_not(TT::CtorInitializerComma)
            || style.break_constructor_initializers
                != BreakConstructorInitializersStyle::BeforeComma)
            && (previous.is_not(TT::InheritanceComma)
                || style.break_inheritance_list != BreakInheritanceListStyle::BeforeComma))
}

fn annotate_operator_call_arguments(first_non_comment: Option<Tok<'_>>) {
    let mut cursor = first_non_comment;
    while let Some(tok) = cursor {
        if tok.is_not(Kind::KwOperator) {
            cursor = tok.nxt();
            continue;
        }
        let mut paren = tok.nxt();
        while let Some(current) = paren
            && current.is_not(TT::OverloadedOperatorLParen)
        {
            paren = current.nxt();
        }
        let Some(left_paren) = paren else {
            break;
        };
        let Some(right_paren) = left_paren.matching() else {
            break;
        };
        let mut argument = left_paren.nxt();
        while let Some(current) = argument
            && !current.same(right_paren)
        {
            argument = current.nxt();
            if current.is_not(Kind::Identifier) {
                continue;
            }
            let Some(next) = current.nxt() else {
                continue;
            };
            if !(next.is_pointer_or_reference() && next.nxt().is(Kind::Identifier)) {
                continue;
            }
            next.set_type(TT::BinaryOperator);
            argument = next.nxt();
        }
        cursor = argument.and_then(FormatToken::nxt);
    }
}

fn annotate_trailing_return_arrow(closing_paren: Tok<'_>) {
    let mut cursor = closing_paren.nxt();
    while let Some(tok) = cursor {
        if tok.is(TT::CtorInitializerColon) {
            break;
        }
        if tok.is(Kind::Arrow) {
            tok.overwrite_fixed_type(TT::TrailingReturnArrow);
            break;
        }
        cursor = tok.nxt();
        if tok.is_not(TT::TrailingAnnotation) {
            continue;
        }
        let Some(next) = tok.nxt().filter(|next| next.is(Kind::LParen)) else {
            continue;
        };
        let Some(matching) = next.matching() else {
            break;
        };
        cursor = matching.nxt();
    }
}

impl<'s> TokenAnnotator<'s> {
    pub fn new(style: &'s FormatStyle) -> Self {
        Self {
            style,
            is_cpp: style.is_cpp(),
            lang: LangOpts::new(style),
            scopes: Vec::new(),
            macro_body_scopes: Vec::new(),
        }
    }

    fn must_break_for_return_type(&self, line: Line<'_>) -> bool {
        if matches!(
            self.style.break_after_return_type,
            ReturnTypeBreakingStyle::TopLevel | ReturnTypeBreakingStyle::TopLevelDefinitions
        ) && line.level.get() > 0
        {
            return false;
        }
        match self.style.break_after_return_type {
            ReturnTypeBreakingStyle::None
            | ReturnTypeBreakingStyle::Automatic
            | ReturnTypeBreakingStyle::ExceptShortType => false,
            ReturnTypeBreakingStyle::All | ReturnTypeBreakingStyle::TopLevel => true,
            ReturnTypeBreakingStyle::AllDefinitions
            | ReturnTypeBreakingStyle::TopLevelDefinitions => line.might_be_function_definition(),
        }
    }

    fn must_break_before_return_type(&self, line: Line<'_>) -> bool {
        match self.style.break_before_return_type {
            BreakBeforeReturnTypeStyle::None => false,
            BreakBeforeReturnTypeStyle::All => true,
            BreakBeforeReturnTypeStyle::TopLevel => line.level.get() == 0,
            BreakBeforeReturnTypeStyle::AllDefinitions => line.might_be_function_definition(),
            BreakBeforeReturnTypeStyle::TopLevelDefinitions => {
                line.level.get() == 0 && line.might_be_function_definition()
            }
        }
    }

    pub fn calculate_formatting_information(&self, line: Line<'_>) {
        if line.computed.get() {
            return;
        }
        line.computed.set(true);

        for child in line.children.borrow().iter() {
            self.calculate_formatting_information(child);
        }

        let style = self.style;
        let first = line.first;
        first.total_length.set(if first.is_multiline.get() {
            style.column_limit
        } else {
            line.first_start_column
                .get()
                .wrapping_add(first.column_width.get())
        });
        if style.align_array_of_structures != ArrayInitializerAlignmentStyle::None
            && line.is(LineType::ArrayOfStructInitializer)
        {
            Self::calculate_array_initializer_column_list(line);
        }

        self.annotate_declaration(line);

        if first.is(TT::ElseLBrace) {
            first.can_break_before.set(true);
            first.must_break_before.set(true);
        }

        let mut in_function_decl = line.might_be_function_decl.get();
        let mut in_parameter_list = false;
        let mut cursor = first.nxt();
        while let Some(current) = cursor {
            if let Some(prev) = current.prev() {
                self.calculate_token(
                    line,
                    current,
                    prev,
                    &mut in_function_decl,
                    &mut in_parameter_list,
                );
            }
            cursor = current.nxt();
        }

        Self::calculate_unbreakable_tail_lengths(line);
        let mut indent_level = line.level.get();
        let mut cursor = Some(first);
        while let Some(current) = cursor {
            let role = current.role.borrow().clone();
            if let Some(role) = role {
                role.precompute_formatting_infos(current, style);
            }
            if current
                .matching()
                .is_some_and(|matching| matching.opens_block_or_block_type_list(style))
                && indent_level > 0
            {
                indent_level -= 1;
            }
            current.indent_level.set(indent_level);
            if current.opens_block_or_block_type_list(style) {
                indent_level += 1;
            }
            cursor = current.nxt();
        }
    }

    fn annotate_declaration(&self, line: Line<'_>) {
        let first_non_comment = line.first_non_comment();
        let mut seen_name = false;
        let mut line_is_function_declaration = false;
        let mut after_last_attribute = None;
        let mut closing_paren = None;

        let mut cursor = first_non_comment
            .filter(|tok| tok.is_not(Kind::KwUsing))
            .and_then(FormatToken::nxt);
        while let Some(tok) = cursor
            && tok.is_not(BlockKind::BracedInit)
        {
            if tok.is(TT::StartOfName) {
                seen_name = true;
            }
            if tok
                .prev()
                .is_some_and(|prev| prev.ends_cpp_attribute_group.get())
            {
                after_last_attribute = Some(tok);
            }
            let is_ctor_or_dtor = tok.is(TT::CtorDtorDeclName);
            if is_ctor_or_dtor
                || is_function_declaration_name(&self.lang, tok, line, &mut closing_paren)
            {
                if !is_ctor_or_dtor {
                    tok.set_finalized_type(TT::FunctionDeclarationName);
                }
                line_is_function_declaration = true;
                seen_name = true;
                if let Some(opening_paren) = closing_paren.and_then(FormatToken::matching)
                    && opening_paren.is(TT::Unknown)
                {
                    opening_paren.set_type(TT::FunctionDeclarationLParen);
                }
                break;
            }
            cursor = tok.nxt();
        }

        if self.is_cpp {
            if (line_is_function_declaration || first_non_comment.is(TT::CtorDtorDeclName))
                && line.ends_with((Kind::Semi, Kind::RBrace))
            {
                let mut cursor = line.last().prev();
                while let Some(tok) = cursor
                    && tok.is_not(Kind::RBrace)
                {
                    cursor = tok.prev();
                }
                if let Some(r_brace) = cursor
                    && let Some(l_brace) = r_brace.matching()
                    && l_brace.is(TT::Unknown)
                {
                    r_brace.block_kind.set(BlockKind::Block);
                    l_brace.block_kind.set(BlockKind::Block);
                    l_brace.set_finalized_type(TT::FunctionLBrace);
                }
            }

            if seen_name
                && let Some(after_last_attribute) = after_last_attribute
                && must_break_after_attributes(after_last_attribute, self.style)
            {
                after_last_attribute.must_break_before.set(true);
                if line_is_function_declaration {
                    line.return_type_wrapped.set(true);
                }
            }

            if !line_is_function_declaration {
                line.return_type_wrapped.set(false);
                annotate_operator_call_arguments(first_non_comment);
            } else if let Some(closing_paren) = closing_paren {
                annotate_trailing_return_arrow(closing_paren);
            }
        }

        if line.might_be_function_decl.get()
            && line_is_function_declaration
            && self.must_break_before_return_type(line)
            && let Some(return_type_start) = find_return_type_start(line)
            && !first_non_comment.is_tok(return_type_start)
            && return_type_start.is_none_of((
                TT::FunctionDeclarationName,
                TT::CtorDtorDeclName,
                Kind::Tilde,
            ))
        {
            return_type_start.must_break_before.set(true);
            line.return_type_wrapped.set(true);
        }
    }

    fn calculate_token<'a>(
        &self,
        line: Line<'a>,
        current: Tok<'a>,
        prev: Tok<'a>,
        in_function_decl: &mut bool,
        in_parameter_list: &mut bool,
    ) {
        let style = self.style;
        if current.is(TT::LineComment) {
            if prev.is(BlockKind::BracedInit) && prev.opens_scope() {
                current.spaces_required_before.set(
                    if style.cpp11_braced_list_style == BracedListStyle::AlignFirstComment
                        && !style.spaces_in_parens_options.other
                    {
                        0
                    } else {
                        1
                    },
                );
            } else {
                current
                    .spaces_required_before
                    .set(style.spaces_before_trailing_comments);
            }

            if !current.has_unescaped_newline.get() {
                let mut cursor = current.prev();
                while let Some(parameter) = cursor {
                    if parameter.is_one_of((Kind::Comment, Kind::RBrace)) {
                        break;
                    }
                    if let Some(previous) = parameter.prev()
                        && previous.is(Kind::Comma)
                    {
                        if previous.is_not(TT::CtorInitializerComma)
                            && parameter.has_unescaped_newline.get()
                        {
                            parameter.must_break_before.set(true);
                        }
                        break;
                    }
                    cursor = parameter.prev();
                }
            }
        } else if !current.finalized.get()
            && current.spaces_required_before.get() == 0
            && self.space_required_before(line, current)
        {
            current.spaces_required_before.set(1);
        }

        let child_ends_with_line_comment = prev
            .children
            .borrow()
            .last()
            .is_some_and(|child| child.last().is(TT::LineComment));
        if child_ends_with_line_comment {
            current.must_break_before.set(true);
        } else {
            current
                .must_break_before
                .set(current.must_break_before.get() || self.must_break_before(line, current));
            if !current.must_break_before.get()
                && *in_function_decl
                && current.is(TT::FunctionDeclarationName)
            {
                current
                    .must_break_before
                    .set(self.must_break_for_return_type(line));
            }
        }

        current.can_break_before.set(
            !line.is_module_or_import_decl.get()
                && (current.must_break_before.get() || self.can_break_before(line, current)),
        );

        if current.is(TT::FunctionDeclarationLParen) {
            *in_parameter_list = true;
        } else if current.is(Kind::RParen) {
            if current.matching().is(TT::FunctionDeclarationLParen) {
                *in_parameter_list = false;
            }
        } else if *in_parameter_list
            && current.ends_sequence((TT::AttributeMacro, TT::PointerOrReference))
        {
            current.can_break_before.set(false);
        }

        self.calculate_total_length(current, prev);
        self.break_after_packed_parameters(current, prev);

        if current.is(TT::ControlStatementLBrace) {
            if style.column_limit > 0
                && style.brace_wrapping.after_control_statement
                    == BraceWrappingAfterControlStatementStyle::MultiLine
                && line
                    .level
                    .get()
                    .wrapping_mul(style.indent_width)
                    .wrapping_add(line.last().total_length.get())
                    > style.column_limit
            {
                current.can_break_before.set(true);
                current.must_break_before.set(true);
            }
        } else if current.is(TT::CtorInitializerColon) {
            *in_function_decl = false;
        }

        let penalty = self.split_penalty(line, current, *in_function_decl);
        let binding_strength = current.binding_strength.get();
        let extra = if style.language == LanguageKind::ObjC
            && current.is(TT::SelectorName)
            && current.parameter_index.get() > 0
        {
            if current.parameter_index.get() == 1 {
                binding_strength.wrapping_mul(5)
            } else {
                0
            }
        } else {
            binding_strength.wrapping_mul(20)
        };
        current.split_penalty.set(penalty.wrapping_add(extra));
    }

    fn calculate_total_length<'a>(&self, current: Tok<'a>, prev: Tok<'a>) {
        let column_limit = self.style.column_limit;
        let children = prev.children.borrow();
        let mut child_size = 0;
        let mut child_must_break = false;
        if let [child] = children.as_slice() {
            let last_of_child = child.last();
            child_size = if last_of_child.is_trailing_comment() {
                column_limit
            } else {
                last_of_child.total_length.get().wrapping_add(1)
            };
            child_must_break = child.first.must_break_before.get();
        }
        let previous_length = prev.total_length.get();
        current.total_length.set(
            if current.must_break_before.get()
                || children.len() > 1
                || child_must_break
                || current.is_multiline.get()
            {
                previous_length.wrapping_add(column_limit)
            } else {
                previous_length
                    .wrapping_add(current.column_width.get())
                    .wrapping_add(child_size)
                    .wrapping_add(current.spaces_required_before.get())
            },
        );
    }

    fn break_after_packed_parameters<'a>(&self, current: Tok<'a>, prev: Tok<'a>) {
        let style = self.style;
        if !((style.pack_parameters.bin_pack == BinPackParametersStyle::UseBreakAfter
            && prev.might_be_function_decl_paren.get()
            && prev.parameter_count.get() > style.pack_parameters.break_after)
            || (style.pack_arguments.bin_pack == BinPackArgumentsStyle::UseBreakAfter
                && !prev.might_be_function_decl_paren.get()
                && prev.is_one_of((Kind::LParen, Kind::LBrace, TT::ArrayInitializerLSquare))
                && prev.parameter_count.get() > style.pack_arguments.break_after))
        {
            return;
        }
        let r_paren = prev.matching();
        let mut cursor = Some(current);
        while let Some(param) = cursor
            && !r_paren.is_tok(param)
        {
            if param.opens_scope() {
                cursor = param.matching().and_then(FormatToken::nxt);
                continue;
            }
            if starts_next_parameter(param, style) {
                param.must_break_before.set(true);
                param.can_break_before.set(true);
            }
            cursor = param.nxt();
        }
    }

    fn calculate_unbreakable_tail_lengths(line: Line<'_>) {
        let mut unbreakable_tail_length: u32 = 0;
        let mut cursor = Some(line.last());
        while let Some(current) = cursor {
            current.unbreakable_tail_length.set(unbreakable_tail_length);
            if current.can_break_before.get()
                || current.is_one_of((Kind::Comment, Kind::StringLiteral))
            {
                unbreakable_tail_length = 0;
            } else {
                unbreakable_tail_length = unbreakable_tail_length
                    .wrapping_add(current.column_width.get())
                    .wrapping_add(current.spaces_required_before.get());
            }
            cursor = current.prev();
        }
    }

    fn calculate_array_initializer_column_list(line: Line<'_>) {
        if line.first.same(line.last()) {
            return;
        }
        line.first.array_initializer_line_start.set(true);
        let mut cursor = Some(line.first);
        while let Some(current) = cursor
            && !current.same(line.last())
        {
            if current.is(Kind::LBrace) {
                current.is_array_initializer.set(true);
                if let Some(next) = current.nxt() {
                    next.must_break_before.set(true);
                }
                cursor = Self::calculate_initializer_column_list(line, current.nxt(), 1);
            } else {
                cursor = current.nxt();
            }
        }
    }

    fn calculate_initializer_column_list<'a>(
        line: Line<'a>,
        mut cursor: Option<Tok<'a>>,
        mut depth: u32,
    ) -> Option<Tok<'a>> {
        while let Some(current) = cursor
            && !current.same(line.last())
        {
            if current.is(Kind::LBrace) {
                depth = depth.wrapping_add(1);
            } else if current.is(Kind::RBrace) {
                depth = depth.wrapping_sub(1);
            }
            cursor = current.nxt();
            if depth == 2 && current.is_one_of((Kind::LBrace, Kind::Comma)) {
                let Some(next) = cursor else {
                    break;
                };
                next.starts_column.set(true);
            }
        }
        cursor
    }

    fn token_reference_alignment(&self) -> PointerAlignmentStyle {
        match self.style.reference_alignment {
            ReferenceAlignmentStyle::Pointer => self.style.pointer_alignment,
            ReferenceAlignmentStyle::Left => PointerAlignmentStyle::Left,
            ReferenceAlignmentStyle::Right => PointerAlignmentStyle::Right,
            ReferenceAlignmentStyle::Middle => PointerAlignmentStyle::Middle,
        }
    }

    fn token_pointer_or_reference_alignment(
        &self,
        pointer_or_reference: &FormatToken<'_>,
    ) -> PointerAlignmentStyle {
        if pointer_or_reference.is_one_of((Kind::Amp, Kind::Ampamp)) {
            return self.token_reference_alignment();
        }
        self.style.pointer_alignment
    }
}
