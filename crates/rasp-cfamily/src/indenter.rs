/*! The continuation indenter, ported from `clang/lib/Format/ContinuationIndenter.cpp` of
LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::cell::OnceCell;

use crate::breakable_token::{
    BreakableBlockComment, BreakableLineCommentSection, BreakableStringLiteral, BreakableToken,
    matches_comment_pragma, switches_formatting,
};
use crate::budget::is_late;
use crate::comma_list::starts_next_parameter;
use crate::encoding::column_width_with_tabs;
use crate::kinds::{Kind, Kw, Pp, Prec, TT};
use crate::line::{Line, LineType};
use crate::macros::Gap;
use crate::numbers::saturate;
use crate::passes::internal_reformat;
use crate::posix_regex::PosixRegex;
use crate::presets::{llvm_style, predefined_style};
use crate::replacements::Replacement;
use crate::state::{Indentation, LineState, ParenStack, ParenState};
use crate::style::{
    BinPackArgumentsStyle, BinPackParametersStyle, BinPackStyle, BinaryOperatorStyle,
    BraceBreakingStyle, BracedListStyle, BreakBeforeConceptDeclarationsStyle,
    BreakBeforeInlineASMColonStyle, BreakBinaryOperationsStyle, BreakConstructorInitializersStyle,
    BreakInheritanceListStyle, BreakTemplateDeclarationsStyle, FormatStyle,
    LambdaBodyIndentationKind, LanguageKind, OperandAlignmentStyle, PPDirectiveIndentStyle,
    PackConstructorInitializersStyle, ReflowCommentsStyle, RequiresClausePositionStyle,
    RequiresExpressionIndentationKind, ReturnTypeBreakingStyle, UseTabStyle,
};
use crate::token::{Arenas, BlockKind, FormatToken, OptTok, PackingKind, Tok};
use crate::whitespace::WhitespaceManager;

const FIRST_BREAK_PENALTY: u32 = 15;
const SHORT_RETURN_TYPE_WIDTH: u32 = 6;
const LONG_PARAMETERS_WIDTH: u32 = 10;
const LESS_LESS_WIDTH: u32 = 3;

const STRING_PREFIXES: [&str; 6] = ["@\"", "\"", "u\"", "U\"", "u8\"", "L\""];

const fn should_indent_wrapped_selector_name(style: &FormatStyle, line_type: LineType) -> bool {
    style.indent_wrapped_function_names || matches!(line_type, LineType::ObjCMethodDecl)
}

fn should_unindent_next_operator(tok: &FormatToken<'_>) -> bool {
    tok.previous_non_comment().is_some_and(|previous| {
        previous.precedence() == Prec::Assignment
            || previous.is_one_of((Kind::KwReturn, TT::RequiresClause))
    })
}

fn length_to_matching_paren(tok: &FormatToken<'_>, stack: &ParenStack<'_>) -> u32 {
    let Some(mut end) = tok.matching() else {
        return 0;
    };
    let mut parens = stack.iter().rev().peekable();
    while let Some(next) = end.nxt() {
        if next.can_break_before.get() {
            break;
        }
        if next.closes_scope()
            && let Some(opener) = next.matching()
            && opener.is_one_of((Kind::LBrace, TT::ArrayInitializerLSquare, Kind::Less))
        {
            while parens.next_if(|paren| !paren.tok.is_tok(opener)).is_some() {}
            if parens
                .peek()
                .is_some_and(|paren| paren.break_before_closing_brace)
            {
                break;
            }
        }
        end = next;
    }
    end.total_length
        .get()
        .wrapping_sub(tok.total_length.get())
        .wrapping_add(1)
}

fn length_to_next_operator(tok: &FormatToken<'_>) -> u32 {
    tok.next_operator.get().map_or(0, |next| {
        next.total_length.get().wrapping_sub(tok.total_length.get())
    })
}

fn starts_segment_of_builder_type_call(tok: &FormatToken<'_>) -> bool {
    tok.is_member_access() && tok.prev().is_some_and(FormatToken::closes_scope)
}

fn is_alignable_binary_operator(tok: &FormatToken<'_>) -> bool {
    let has_two_operands = tok.operator_index.get() == 0 && tok.next_operator.get().is_none();
    tok.is(TT::BinaryOperator)
        && !has_two_operands
        && tok.precedence() > Prec::Conditional
        && tok.precedence() < Prec::PointerToMember
}

fn starts_next_operand(current: &FormatToken<'_>) -> bool {
    current
        .prev()
        .is_some_and(|previous| is_alignable_binary_operator(previous))
        && !current.is_trailing_comment()
}

fn chain_length(operator: &FormatToken<'_>) -> u32 {
    let mut index = operator.operator_index.get();
    let mut next = operator.next_operator.get();
    while let Some(tok) = next {
        index = tok.operator_index.get();
        next = tok.next_operator.get();
    }
    index.wrapping_add(2)
}

fn must_break_binary_operation(current: &FormatToken<'_>, style: &FormatStyle) -> bool {
    if !current.can_break_before.get() {
        return false;
    }
    let break_before = style.break_before_binary_operators != BinaryOperatorStyle::None;
    let operator = if break_before {
        if !is_alignable_binary_operator(current) {
            return false;
        }
        current
    } else {
        if !starts_next_operand(current) {
            return false;
        }
        let Some(previous) = current.prev() else {
            return false;
        };
        previous
    };
    let options = &style.break_binary_operations;
    let kind = operator.kind.get();
    if options.style_for_operator(kind) == BreakBinaryOperationsStyle::Never {
        return false;
    }
    let min_chain = options.min_chain_length_for_operator(kind);
    min_chain == 0 || chain_length(operator) >= min_chain
}

fn opens_proto_message_field(less: &FormatToken<'_>, style: &FormatStyle) -> bool {
    less.is(Kind::Less)
        && (style.is_text_proto()
            || (style.language == LanguageKind::Proto
                && (less.nesting_level.get() > 0 || less.prev().is(Kind::Equal))))
}

fn raw_string_delimiter(text: &str) -> Option<&str> {
    if text.len() < 5 || !text.starts_with("R\"") || !text.ends_with('"') {
        return None;
    }
    let l_paren = text.bytes().take(19).position(|byte| byte == b'(')?;
    let delimiter = text.get(2..l_paren)?;
    text.strip_suffix('"')?
        .strip_suffix(delimiter)?
        .ends_with(')')
        .then_some(delimiter)
}

fn canonical_raw_string_delimiter(style: &FormatStyle, language: LanguageKind) -> &str {
    style
        .raw_string_formats
        .iter()
        .find(|format| format.language == language)
        .map_or("", |format| format.canonical_delimiter.as_str())
}

struct RawStringStyles {
    styles: Vec<FormatStyle>,
    delimiters: Vec<(String, usize)>,
    enclosing_functions: Vec<(String, usize)>,
}

impl RawStringStyles {
    fn new(code_style: &FormatStyle) -> Self {
        let mut result = Self {
            styles: Vec::with_capacity(code_style.raw_string_formats.len()),
            delimiters: Vec::new(),
            enclosing_functions: Vec::new(),
        };
        for format in &code_style.raw_string_formats {
            let mut style = code_style
                .language_style(format.language)
                .or_else(|| predefined_style(&format.based_on_style, format.language))
                .unwrap_or_else(|| FormatStyle {
                    language: format.language,
                    ..llvm_style(LanguageKind::Cpp)
                });
            style.column_limit = code_style.column_limit;
            let index = result.styles.len();
            result.styles.push(style);
            let delimiters = format.delimiters.iter().cloned();
            result
                .delimiters
                .extend(delimiters.map(|delimiter| (delimiter, index)));
            let functions = format.enclosing_functions.iter().cloned();
            result
                .enclosing_functions
                .extend(functions.map(|function| (function, index)));
        }
        result
    }

    fn find(&self, names: &[(String, usize)], name: &str) -> Option<&FormatStyle> {
        let (_, index) = names.iter().find(|(known, _)| known == name)?;
        self.styles.get(*index)
    }

    fn for_delimiter(&self, delimiter: &str) -> Option<&FormatStyle> {
        self.find(&self.delimiters, delimiter)
    }

    fn for_enclosing_function(&self, function: &str) -> Option<&FormatStyle> {
        self.find(&self.enclosing_functions, function)
    }
}

fn is_plain_ascii(text: &str) -> bool {
    text.bytes().all(|byte| matches!(byte, b' '..=b'~'))
}

fn spelling_column(code: &str, offset: u32) -> u32 {
    let Some(before) = code.as_bytes().get(..offset as usize) else {
        return 1;
    };
    let width = before
        .iter()
        .rev()
        .take_while(|byte| !matches!(byte, b'\n' | b'\r'))
        .count();
    saturate(width).wrapping_add(1)
}

fn has_nested_block_inlined(
    previous: &FormatToken<'_>,
    current: &FormatToken<'_>,
    style: &FormatStyle,
) -> bool {
    previous.is_not(Kind::LParen)
        || previous.parameter_count.get() > 1
        || (style.brace_wrapping.before_lambda_body && current.is(TT::LambdaLSquare))
}

fn last_line_end_column(text: &str, start_column: u32, tab_width: u32) -> u32 {
    text.rfind('\n').map_or_else(
        || start_column.wrapping_add(column_width_with_tabs(text, start_column, tab_width)),
        |position| {
            let last_line = text.get(position..).unwrap_or(text);
            column_width_with_tabs(last_line, 0, tab_width)
        },
    )
}

fn enclosing_function_name<'a>(current: &FormatToken<'a>) -> &'a str {
    let Some(l_paren) = current.previous_non_comment() else {
        return "";
    };
    if l_paren.is_not(Kind::LParen) {
        return "";
    }
    let mut tok = l_paren.previous_non_comment();
    if let Some(closer) = tok
        && closer.is(TT::TemplateCloser)
    {
        tok = closer
            .matching()
            .and_then(FormatToken::previous_non_comment);
    }
    tok.filter(|tok| tok.is(Kind::Identifier))
        .map_or("", |tok| tok.text.get())
}

fn is_wrapped_conditional(tok: &FormatToken<'_>) -> bool {
    tok.is(TT::ConditionalExpr)
        && tok.is(Kind::Question)
        && (tok.must_break_before.get()
            || tok
                .next_non_comment()
                .is_some_and(|next| next.must_break_before.get()))
}

fn is_function_call_paren(tok: &FormatToken<'_>) -> bool {
    tok.is(Kind::LParen) && tok.parameter_count.get() > 0 && tok.prev().is(Kind::Identifier)
}

fn bin_packs_parameters(style: &FormatStyle) -> bool {
    matches!(
        style.pack_parameters.bin_pack,
        BinPackParametersStyle::BinPack | BinPackParametersStyle::UseBreakAfter
    )
}

fn packs_constructor_initializers_on_lines(style: &FormatStyle) -> bool {
    !matches!(
        style.pack_constructor_initializers,
        PackConstructorInitializersStyle::Never | PackConstructorInitializersStyle::BinPack
    )
}

fn packs_constructor_initializers_on_next_line(style: &FormatStyle) -> bool {
    matches!(
        style.pack_constructor_initializers,
        PackConstructorInitializersStyle::NextLine | PackConstructorInitializersStyle::NextLineOnly
    )
}

fn break_before_parameter_on_all_levels(state: &mut LineState<'_>) {
    for paren in &mut state.stack.outer {
        paren.break_before_parameter = true;
    }
    state.stack.top.break_before_parameter = true;
}

struct BrokenToken {
    penalty: u32,
    exceeded: bool,
    column: u32,
    break_inserted: bool,
}

pub struct ContinuationIndenter<'a, 's> {
    pub arenas: &'a Arenas<'a>,
    pub style: &'s FormatStyle,
    pub code: &'a str,
    pub whitespaces: &'s WhitespaceManager<'a, 's>,
    pub bin_pack: bool,
    comment_pragmas: OnceCell<PosixRegex>,
    raw_string_styles: OnceCell<RawStringStyles>,
}

impl<'a, 's> ContinuationIndenter<'a, 's> {
    pub const fn new(
        arenas: &'a Arenas<'a>,
        style: &'s FormatStyle,
        code: &'a str,
        whitespaces: &'s WhitespaceManager<'a, 's>,
        bin_pack_inconclusive_functions: bool,
    ) -> Self {
        Self {
            arenas,
            style,
            code,
            whitespaces,
            bin_pack: bin_pack_inconclusive_functions,
            comment_pragmas: OnceCell::new(),
            raw_string_styles: OnceCell::new(),
        }
    }

    fn comment_pragmas(&self) -> &PosixRegex {
        self.comment_pragmas
            .get_or_init(|| PosixRegex::cached(&self.style.comment_pragmas, false))
    }

    pub fn get_initial_state(
        &self,
        first_indent: u32,
        first_start_column: u32,
        line: Line<'a>,
        dry_run: bool,
    ) -> LineState<'a> {
        let style = self.style;
        let mut column = if first_start_column != 0 && line.first.newlines_before.get() == 0 {
            first_start_column
        } else {
            first_indent
        };
        if style.indent_pp_directives == PPDirectiveIndentStyle::AfterHash
            && matches!(
                line.line_type.get(),
                LineType::PreprocessorDirective | LineType::ImportStatement
            )
        {
            column = 0;
        }
        let mut paren = ParenState::new(
            None,
            Indentation::spaces(first_indent),
            first_indent,
            false,
            false,
        );
        if style.is_text_proto() {
            paren.avoid_bin_packing = true;
            paren.break_before_parameter = true;
            paren.align_colons = false;
        }
        let mut state = LineState {
            column,
            next_token: Some(line.first),
            no_continuation: false,
            start_of_line_level: 0,
            lowest_level_on_line: 0,
            start_of_string_literal: 0,
            no_line_break: false,
            stack: ParenStack::new(paren),
            ignore_stack_for_comparison: false,
            first_indent,
            line,
        };
        self.move_state_to_next_token(&mut state, dry_run, false);
        state
    }

    pub fn put_on_one_line(
        &self,
        line: Line<'a>,
        first_indent: u32,
        first_start_column: u32,
    ) -> bool {
        let start = if first_start_column != 0 && line.first.newlines_before.get() == 0 {
            first_start_column
        } else {
            first_indent
        };
        if !self.is_plain_on_one_line(line, start) {
            return false;
        }
        let continues_pp_directive = line.in_macro_body.get();
        let mut column = start.wrapping_add(line.first.column_width.get());
        let mut tok = line.first.nxt();
        while let Some(current) = tok {
            let spaces = current.spaces_required_before.get();
            column = column.wrapping_add(spaces);
            self.whitespaces.replace_whitespace(
                current,
                0,
                spaces,
                column,
                None,
                continues_pp_directive,
                0,
            );
            column = column.wrapping_add(current.column_width.get());
            tok = current.nxt();
        }
        true
    }

    fn is_plain_on_one_line(&self, line: Line<'a>, start: u32) -> bool {
        let style = self.style;
        let is_directive = matches!(
            line.line_type.get(),
            LineType::PreprocessorDirective | LineType::ImportStatement
        );
        if is_directive
            && matches!(
                style.indent_pp_directives,
                PPDirectiveIndentStyle::AfterHash | PPDirectiveIndentStyle::Leave
            )
        {
            return false;
        }
        let limit = style
            .column_limit
            .wrapping_sub(if line.in_pp_directive.get() { 2 } else { 0 });
        let mut column = start;
        let mut tok = Some(line.first);
        while let Some(current) = tok {
            if !current.same(line.first) {
                if current.must_break_before.get() {
                    return false;
                }
                column = column.wrapping_add(current.spaces_required_before.get());
            }
            column = column.wrapping_add(current.column_width.get());
            if current.is(Kind::Comment)
                || current.is(TT::ImplicitStringLiteral)
                || current.is_multiline.get()
                || !current.children.borrow().is_empty()
                || current
                    .role
                    .borrow()
                    .as_ref()
                    .is_some_and(|role| role.formats.borrow().len() > 1)
            {
                return false;
            }
            if current.is_string_literal()
                && (column.wrapping_add(current.unbreakable_tail_length.get()) > limit
                    || !style.raw_string_formats.is_empty()
                    || !is_plain_ascii(current.text.get()))
            {
                return false;
            }
            tok = current.nxt();
        }
        true
    }

    pub fn can_break(&self, state: &LineState<'a>) -> bool {
        let style = self.style;
        let Some(current) = state.next_token else {
            return false;
        };
        let Some(previous) = current.prev() else {
            return false;
        };
        let current_state = state.top();
        if !current.can_break_before.get()
            && !(current_state.break_before_closing_brace
                && current.closes_block_or_block_type_list(style))
        {
            return false;
        }
        if !current.must_break_before.get()
            && previous.is(Kind::LBrace)
            && previous.is_not(TT::DictLiteral)
            && previous.is(BlockKind::BracedInit)
            && previous
                .prev()
                .is((Kind::LBrace, Kind::LParen, Kind::Comma))
        {
            return false;
        }
        if previous.opens_scope()
            && previous.is_not(Kind::LBrace)
            && state.lowest_level_on_line < state.start_of_line_level
            && state.lowest_level_on_line < current.nesting_level.get()
        {
            return false;
        }
        if current.is_member_access() && current_state.contains_unwrapped_builder {
            return false;
        }

        if previous.is(Kind::LBrace)
            && let Some(parent) = state.stack.parent()
            && parent.nested_block_inlined
            && parent.has_multiple_nested_blocks
        {
            return style.is_cpp()
                && style.lambda_body_indentation == LambdaBodyIndentationKind::OuterScope;
        }

        if current.is(TT::FunctionDeclarationName) {
            if style.break_after_return_type == ReturnTypeBreakingStyle::None
                && state.column < SHORT_RETURN_TYPE_WIDTH
            {
                return false;
            }
            if style.break_after_return_type == ReturnTypeBreakingStyle::ExceptShortType
                && state.column.wrapping_sub(state.first_indent) < SHORT_RETURN_TYPE_WIDTH
            {
                return false;
            }
        }

        if current.is(Kind::RBrace) && current.is_block_indented_init_r_brace(style) {
            return current_state.break_before_closing_brace;
        }

        if (style.break_before_close_bracket_function
            || style.break_before_close_bracket_if
            || style.break_before_close_bracket_loop
            || style.break_before_close_bracket_switch)
            && current.is(Kind::RParen)
        {
            return current_state.break_before_closing_paren;
        }

        if style.break_before_template_closer && current.is(TT::TemplateCloser) {
            return current_state.break_before_closing_angle;
        }

        if current.is_none_of((TT::BinaryOperator, Kind::Comma))
            && (!style.brace_wrapping.before_lambda_body || current.is_not(TT::LambdaLBrace))
            && current_state.no_line_break_in_operand
        {
            return false;
        }

        if previous.is(Kind::LSquare) && previous.is(TT::ObjCMethodExpr) {
            return false;
        }

        if current.is(TT::ConditionalExpr)
            && previous.is(Kind::RParen)
            && previous
                .matching()
                .and_then(FormatToken::prev)
                .and_then(FormatToken::matching)
                .is(TT::LambdaLBrace)
        {
            return true;
        }

        !state.no_line_break && !current_state.no_line_break
    }

    pub fn must_break(&self, state: &LineState<'a>) -> bool {
        let style = self.style;
        let Some(current) = state.next_token else {
            return false;
        };
        let Some(previous) = current.prev() else {
            return false;
        };
        if current.kept_gap.get() == Some(Gap::Touching) {
            return false;
        }
        let current_state = state.top();
        if style.brace_wrapping.before_lambda_body
            && current.can_break_before.get()
            && current.is(TT::LambdaLBrace)
            && previous.is_not(TT::LineComment)
        {
            return length_to_matching_paren(current, &state.stack) > self.get_column_limit(state);
        }
        if current.must_break_before.get()
            || (current.is(TT::InlineASMColon)
                && (style.break_before_inline_asm_colon == BreakBeforeInlineASMColonStyle::Always
                    || (style.break_before_inline_asm_colon
                        == BreakBeforeInlineASMColonStyle::OnlyMultiline
                        && style.column_limit > 0)))
        {
            return true;
        }
        if current_state.break_before_closing_brace
            && (current.closes_block_or_block_type_list(style)
                || (current.is(Kind::RBrace) && current.is_block_indented_init_r_brace(style)))
        {
            return true;
        }
        if current_state.break_before_closing_paren && current.is(Kind::RParen) {
            return true;
        }
        if current_state.break_before_closing_angle && current.is(TT::TemplateCloser) {
            return true;
        }
        if style.language == LanguageKind::ObjC
            && style.objc_break_before_nested_block_param
            && current.objc_selector_name_parts.get() > 1
            && current.starts_sequence((TT::SelectorName, Kind::Colon, Kind::Caret))
        {
            return true;
        }
        if current_state.break_before_parameter
            && !current.is_trailing_comment()
            && current.is_none_of((Kind::RParen, Kind::RBrace))
            && (starts_next_parameter(current, style)
                || previous.is(Kind::Semi)
                || (previous.is(TT::TemplateCloser)
                    && current.is(TT::StartOfName)
                    && state.line.first.is_not(TT::AttributeLSquare)
                    && style.is_cpp()
                    && (previous.nesting_level.get() == 1 || bin_packs_parameters(style)))
                || (style.break_before_ternary_operators
                    && current.is(TT::ConditionalExpr)
                    && previous.is_not(Kind::Question))
                || (!style.break_before_ternary_operators && previous.is(TT::ConditionalExpr)))
        {
            return true;
        }
        if current_state.is_chained_conditional
            && ((style.break_before_ternary_operators
                && current.is(TT::ConditionalExpr)
                && current.is(Kind::Colon))
                || (!style.break_before_ternary_operators
                    && previous.is(TT::ConditionalExpr)
                    && previous.is(Kind::Colon)))
        {
            return true;
        }
        if ((previous.is(TT::DictLiteral) && previous.is(Kind::LBrace))
            || (previous.is(TT::ArrayInitializerLSquare) && previous.parameter_count.get() > 1)
            || opens_proto_message_field(previous, style))
            && style.column_limit > 0
            && length_to_matching_paren(previous, &state.stack)
                .wrapping_add(state.column)
                .wrapping_sub(1)
                > self.get_column_limit(state)
        {
            return true;
        }

        let break_constructor_initializers_token = if style.break_constructor_initializers
            == BreakConstructorInitializersStyle::AfterColon
        {
            previous
        } else {
            current
        };
        if style.break_constructor_initializers != BreakConstructorInitializersStyle::AfterComma
            && break_constructor_initializers_token.is(TT::CtorInitializerColon)
            && (state
                .column
                .wrapping_add(state.line.last().total_length.get())
                .wrapping_sub(previous.total_length.get())
                > self.get_column_limit(state)
                || current_state.break_before_parameter)
            && ((!current.is_trailing_comment() && style.column_limit > 0)
                || current.newlines_before.get() > 0)
        {
            return true;
        }

        if current.is(TT::ObjCMethodExpr)
            && previous.is_not(TT::SelectorName)
            && state.line.starts_with((TT::ObjCMethodSpecifier,))
        {
            return true;
        }
        if current.is(TT::SelectorName)
            && previous.is_not(Kind::At)
            && current_state.objc_selector_name_found
            && current_state.break_before_parameter
            && (style.objc_break_before_nested_block_param
                || !current.starts_sequence((TT::SelectorName, Kind::Colon, Kind::Caret)))
        {
            return true;
        }

        let new_line_column = self.get_new_line_column(state).total;
        if current.is_member_access()
            && style.column_limit != 0
            && state.column.wrapping_add(length_to_next_operator(current)) > style.column_limit
            && (state.column > new_line_column
                || current.nesting_level.get() < state.start_of_line_level)
        {
            return true;
        }

        if starts_segment_of_builder_type_call(current)
            && (current_state.call_continuation != 0 || current_state.break_before_parameter)
            && !(state.column <= new_line_column && previous.closes_scope_after_block())
        {
            return true;
        }

        if previous.closes_template_declaration.get()
            && current_state.break_before_parameter
            && current.can_break_before.get()
        {
            return true;
        }

        if state.line.first.is_not(Kind::KwEnum) && state.column <= new_line_column {
            return false;
        }

        if style.always_break_before_multiline_strings
            && (new_line_column
                == state
                    .first_indent
                    .wrapping_add(style.continuation_indent_width)
                || previous.is(Kind::Comma)
                || current.nesting_level.get() < 2)
            && previous.is_none_of((Kind::KwReturn, Kind::Lessless, Kind::At, Kw::Dollar))
            && previous.is_none_of((TT::InlineASMColon, TT::ConditionalExpr))
            && self.next_is_multiline_string(state)
        {
            return true;
        }

        if previous.is(TT::BinaryOperator) && current.can_break_before.get() {
            let precedence = previous.precedence();
            if precedence != Prec::Assignment
                && current_state.break_before_parameter
                && !current.is_trailing_comment()
            {
                let before_operator = previous.prev();
                if before_operator.is_some_and(|tok| tok.ends_binary_expression.get()) {
                    return true;
                }
                let is_comparison = matches!(
                    precedence,
                    Prec::Relational | Prec::Equality | Prec::Spaceship
                ) && before_operator.is_some_not(TT::BinaryOperator);
                if !is_comparison {
                    return true;
                }
            }
        } else if current.is(TT::BinaryOperator)
            && current.can_break_before.get()
            && current.precedence() != Prec::Assignment
            && current_state.break_before_parameter
        {
            return true;
        }

        if current.is(Kind::Lessless)
            && current.is_not(TT::OverloadedOperator)
            && current_state.break_before_parameter
            && current_state.first_less_less == 0
        {
            return true;
        }

        if current.nesting_level.get() == 0 && !current.is_trailing_comment() {
            if previous.closes_template_declaration.get() {
                if current.is(Kind::KwConcept) {
                    match style.break_before_concept_declarations {
                        BreakBeforeConceptDeclarationsStyle::Allowed => {}
                        BreakBeforeConceptDeclarationsStyle::Always => return true,
                        BreakBeforeConceptDeclarationsStyle::Never => return false,
                    }
                }
                if current.is(TT::RequiresClause) {
                    return !matches!(
                        style.requires_clause_position,
                        RequiresClausePositionStyle::SingleLine
                            | RequiresClausePositionStyle::WithPreceding
                    );
                }
                return style.break_template_declarations != BreakTemplateDeclarationsStyle::No
                    && (style.break_template_declarations
                        != BreakTemplateDeclarationsStyle::Leave
                        || current.newlines_before.get() > 0);
            }
            if previous.is(TT::FunctionAnnotationRParen)
                && !state.line.is(LineType::PreprocessorDirective)
            {
                return true;
            }
        }

        if current.is(TT::FunctionDeclarationName)
            && !state.line.return_type_wrapped.get()
            && previous.is_not(Kind::KwTemplate)
            && current_state.break_before_parameter
        {
            let mut tok = Some(previous);
            while let Some(mut before) = tok {
                if before.is(TT::LineComment) {
                    return false;
                }
                if before.is(TT::TemplateCloser) {
                    let Some(opener) = before.matching() else {
                        return false;
                    };
                    before = opener;
                }
                if before.first_after_pp_line.get() {
                    return false;
                }
                tok = before.prev();
            }
            return true;
        }

        if style.column_limit != 0
            && previous.is(BlockKind::Block)
            && previous.is(Kind::LBrace)
            && current.is_none_of((Kind::RBrace, Kind::Comment))
        {
            return true;
        }

        if current.is(Kind::Lessless) {
            let text = previous.text.get();
            if (previous.is(Kind::Identifier) && text == "endl")
                || (previous.kind.get().is_literal()
                    && (text.ends_with("\\n\"") || text == "'\\n'"))
            {
                return true;
            }
        }

        if previous.is(TT::BlockComment) && previous.is_multiline.get() {
            return true;
        }

        state.no_continuation
    }

    pub fn add_token_to_state(
        &self,
        state: &mut LineState<'a>,
        newline: bool,
        dry_run: bool,
        extra_spaces: u32,
    ) -> u32 {
        let Some(current) = state.next_token else {
            return 0;
        };
        let Some(previous) = current.prev() else {
            return self.move_state_to_next_token(state, dry_run, newline);
        };
        state.no_continuation = false;

        if current.is(TT::ImplicitStringLiteral)
            && (!previous.has_ident.get() || previous.word.get().pp == Pp::None)
        {
            let (start, end) = (current.ws_start.get(), current.ws_end.get());
            let breaks = current.last_newline_offset.get() != 0;
            let returns = || {
                let blank = self.code.as_bytes().get(start as usize..end as usize);
                blank.is_some_and(|blank| blank.contains(&b'\r'))
            };
            state.column = if breaks {
                spelling_column(self.code, end)
            } else if returns() {
                let width =
                    spelling_column(self.code, end).wrapping_sub(spelling_column(self.code, start));
                state.column.wrapping_add(width)
            } else {
                state.column.wrapping_add(end.wrapping_sub(start))
            };
            self.move_state_to_next_token(state, dry_run, false);
            return 0;
        }

        let mut penalty = 0;
        if newline {
            penalty = self.add_token_on_new_line(state, current, previous, dry_run);
        } else {
            self.add_token_on_current_line(state, current, previous, dry_run, extra_spaces);
        }
        self.move_state_to_next_token(state, dry_run, newline)
            .wrapping_add(penalty)
    }

    fn disallow_line_breaks(&self, current: Tok<'a>, previous: Tok<'a>) -> bool {
        let style = self.style;
        if !style.is_cpp() || style.lambda_body_indentation == LambdaBodyIndentationKind::OuterScope
        {
            return false;
        }
        if previous.is(TT::BlockComment) && current.spaces_required_before.get() == 0 {
            return false;
        }
        if current.is_one_of((Kind::Comment, Kind::LParen, TT::LambdaLSquare)) {
            return false;
        }
        let Some(before) = current.previous_non_comment() else {
            return false;
        };
        if before.is_not(Kind::LParen) || before.block_parameter_count.get() == 0 {
            return false;
        }
        if before.block_parameter_count.get() > 1 {
            return true;
        }
        let role = before.role.borrow();
        role.as_ref()
            .and_then(|role| role.last_comma())
            .and_then(FormatToken::next_non_comment)
            .is_some_not((TT::LambdaLSquare, Kind::LBrace, Kind::Caret))
    }

    fn is_opening_bracket(&self, tok: &FormatToken<'a>) -> bool {
        let style = self.style;
        if tok.is(Kind::LBrace)
            && tok.is_not(BlockKind::Block)
            && style.cpp11_braced_list_style != BracedListStyle::Block
        {
            return style.break_after_open_bracket_braced_list;
        }
        if tok.is_none_of((Kind::LParen, TT::TemplateOpener, Kind::LSquare)) {
            return false;
        }
        let Some(previous) = tok.prev() else {
            return true;
        };
        if previous.is_if() {
            return style.break_after_open_bracket_if;
        }
        if previous.is_loop() {
            return style.break_after_open_bracket_loop;
        }
        if previous.is(Kind::KwSwitch) {
            return style.break_after_open_bracket_switch;
        }
        style.break_after_open_bracket_function && previous.is_not(TT::CastRParen)
    }

    fn starts_simple_one_arg_list(&self, tok_after_l_paren: Tok<'a>, l_paren: Tok<'a>) -> bool {
        let tok = if tok_after_l_paren.is(Kind::Comment) {
            tok_after_l_paren.nxt().unwrap_or(tok_after_l_paren)
        } else {
            tok_after_l_paren
        };
        if tok
            .fake_l_parens
            .borrow()
            .last()
            .is_some_and(|precedence| *precedence > Prec::Unknown)
        {
            return false;
        }
        if tok.is(Kind::KwNew) || tok.starts_sequence((Kind::Coloncolon, Kind::KwNew)) {
            return true;
        }
        if tok.is(TT::UnaryOperator) {
            return true;
        }
        if l_paren
            .prev()
            .is_some_and(|tok| tok.is_if() || tok.is_loop() || tok.is(Kind::KwSwitch))
        {
            return false;
        }
        if l_paren.is_none_of((TT::FunctionDeclarationLParen, TT::LambdaDefinitionLParen))
            && !is_function_call_paren(l_paren)
        {
            return true;
        }
        if self.is_opening_bracket(tok) {
            return true;
        }
        tok.nxt().is_none_or(|next| {
            next.is_member_access()
                || next.is(TT::FunctionDeclarationLParen)
                || is_function_call_paren(next)
        })
    }

    fn add_token_on_current_line(
        &self,
        state: &mut LineState<'a>,
        current: Tok<'a>,
        previous: Tok<'a>,
        dry_run: bool,
        extra_spaces: u32,
    ) {
        let style = self.style;
        let line = state.line;
        if self.disallow_line_breaks(current, previous) {
            state.no_line_break = true;
        }

        if current.is(Kind::Equal)
            && (line.first.is(Kind::KwFor) || current.nesting_level.get() == 0)
            && state.top().variable_pos == 0
            && previous
                .prev()
                .is_none_or_not(TT::DesignatedInitializerPeriod)
        {
            let mut variable_pos = state.column;
            let mut tok = Some(previous);
            while let Some(before) = tok
                && variable_pos >= before.column_width.get()
            {
                variable_pos -= before.column_width.get();
                if before.spaces_required_before.get() != 0 {
                    break;
                }
                tok = before.prev();
            }
            let current_state = state.top_mut();
            current_state.variable_pos = variable_pos;
            if previous.part_of_multi_variable_decl_stmt.get() {
                current_state.last_space = variable_pos;
            }
        }

        let mut spaces = current
            .spaces_required_before
            .get()
            .wrapping_add(extra_spaces);

        let mut pp_column_correction = 0;
        if previous.same(line.first)
            && previous.is(Kind::Hash)
            && matches!(
                line.line_type.get(),
                LineType::PreprocessorDirective | LineType::ImportStatement
            )
        {
            if style.indent_pp_directives == PPDirectiveIndentStyle::AfterHash {
                spaces = spaces.wrapping_add(state.first_indent);
                if style.use_tab != UseTabStyle::Never {
                    pp_column_correction = 1;
                }
            } else if style.indent_pp_directives == PPDirectiveIndentStyle::Leave {
                spaces = spaces
                    .wrapping_add(current.original_column.get())
                    .wrapping_sub(previous.original_column.get())
                    .wrapping_sub(1);
            }
        }

        if !dry_run {
            let continue_pp_directive = line.in_macro_body.get() && current.is_not(TT::LineComment);
            self.whitespaces.replace_whitespace(
                current,
                0,
                spaces,
                state
                    .column
                    .wrapping_add(spaces)
                    .wrapping_sub(pp_column_correction),
                None,
                continue_pp_directive,
                0,
            );
        }

        let column = state.column;
        let first_indent = state.first_indent;
        let current_state = state.top_mut();
        if style.break_inheritance_list == BreakInheritanceListStyle::BeforeComma
            && current.is(TT::InheritanceColon)
        {
            current_state.no_line_break = true;
        }
        if style.break_inheritance_list == BreakInheritanceListStyle::AfterColon
            && previous.is(TT::InheritanceColon)
        {
            current_state.no_line_break = true;
        }

        if current.is(TT::SelectorName) && !current_state.objc_selector_name_found {
            let min_indent = first_indent
                .wrapping_add(style.continuation_indent_width)
                .max(current_state.indent.total);
            let first_colon_pos = column
                .wrapping_add(spaces)
                .wrapping_add(current.column_width.get());
            let longest = current.longest_objc_selector_name.get();
            if longest == 0 {
                current_state.align_colons = false;
            } else if min_indent.wrapping_add(longest) > first_colon_pos {
                current_state.colon_pos = min_indent.wrapping_add(longest);
            } else {
                current_state.colon_pos = first_colon_pos;
            }
        }

        if self.is_opening_bracket(previous)
            && column > self.get_new_line_column(state).total
            && !self.starts_simple_one_arg_list(current, previous)
        {
            state.top_mut().no_line_break = true;
        }

        let current_state = state.top_mut();
        if style.align_after_open_bracket
            && previous.opens_scope()
            && previous.is_none_of((TT::ObjCMethodExpr, TT::RequiresClause))
            && !(current.macro_parent.get() && previous.macro_parent.get())
            && (current.is_not(TT::LineComment)
                || (previous.is(BlockKind::BracedInit)
                    && style.cpp11_braced_list_style != BracedListStyle::FunctionCall))
        {
            current_state.indent = Indentation::spaces(column.wrapping_add(spaces));
            current_state.aligned_to = Some(previous);
        }
        if current_state.avoid_bin_packing && starts_next_parameter(current, style) {
            current_state.no_line_break = true;
        }
        if must_break_binary_operation(current, style) {
            current_state.no_line_break = true;
        }

        if starts_segment_of_builder_type_call(current)
            && column > self.get_new_line_column(state).total
        {
            state.top_mut().contains_unwrapped_builder = true;
        }

        if current.is_member_access()
            && previous.is(Kind::RParen)
            && previous.matching().is_some_and(|l_paren| {
                previous
                    .total_length
                    .get()
                    .wrapping_sub(l_paren.total_length.get())
                    > LONG_PARAMETERS_WIDTH
            })
        {
            state.top_mut().no_line_break = true;
        }

        self.disallow_breaks_in_operand(state, current);

        state.column = state.column.wrapping_add(spaces);
        self.update_last_space(state, current, previous);
    }

    fn disallow_breaks_in_operand(&self, state: &mut LineState<'a>, current: Tok<'a>) {
        let style = self.style;
        let Some(operator) = current.previous_non_comment() else {
            return;
        };
        if current.is(Kind::Comment)
            || !(operator.is_one_of((TT::BinaryOperator, Kind::Comma))
                || (operator.is(TT::ConditionalExpr) && operator.is(Kind::Colon)))
            || operator.is_one_of((TT::OverloadedOperator, TT::CtorInitializerComma))
            || matches!(
                operator.precedence(),
                Prec::Assignment | Prec::Relational | Prec::Spaceship
            )
        {
            return;
        }
        let break_before_operator = operator.must_break_before.get()
            || operator.is(Kind::Lessless)
            || (operator.is(TT::BinaryOperator)
                && style.break_before_binary_operators != BinaryOperatorStyle::None)
            || (operator.is(TT::ConditionalExpr) && style.break_before_ternary_operators);
        let has_two_operands = operator.operator_index.get() == 0
            && operator.next_operator.get().is_none()
            && operator.is_not(TT::ConditionalExpr);
        let current_state = state.top_mut();
        if (!break_before_operator
            && !(has_two_operands && style.align_operands != OperandAlignmentStyle::DontAlign))
            || (!current_state.last_operator_wrapped && break_before_operator)
        {
            current_state.no_line_break_in_operand = true;
        }
    }

    fn update_last_space(&self, state: &mut LineState<'a>, current: Tok<'a>, previous: Tok<'a>) {
        let style = self.style;
        let column = state.column;
        let current_state = state.top_mut();
        if current.is_not(Kind::Comment)
            && previous.is(Kind::LParen)
            && previous
                .prev()
                .is_some_and(|tok| tok.is(Kind::KwFor) || tok.is_if())
        {
            current_state.last_space = column;
            current_state.nested_block_indent = column;
        } else if current.is_none_of((Kind::Comment, Kind::Caret))
            && ((previous.is(Kind::Comma) && previous.is_not(TT::OverloadedOperator))
                || (previous.is(Kind::Colon) && previous.is(TT::ObjCMethodExpr)))
        {
            current_state.last_space = column;
        } else if previous.is(TT::CtorInitializerColon)
            && (!current.is_trailing_comment() || current.newlines_before.get() > 0)
            && style.break_constructor_initializers == BreakConstructorInitializersStyle::AfterColon
        {
            current_state.indent = Indentation::spaces(column);
            current_state.last_space = column;
        } else if previous.is_one_of((TT::ConditionalExpr, TT::CtorInitializerColon)) {
            current_state.last_space = column;
        } else if previous.is(TT::BinaryOperator)
            && ((previous.precedence() != Prec::Assignment
                && (previous.is_not(Kind::Lessless)
                    || previous.operator_index.get() != 0
                    || previous.next_operator.get().is_some()))
                || current.starts_binary_expression.get())
        {
            if style.break_before_binary_operators == BinaryOperatorStyle::None {
                current_state.last_space = column;
            }
        } else if previous.is(TT::InheritanceColon) {
            current_state.indent = Indentation::spaces(column);
            current_state.last_space = column;
        } else if previous.opens_scope()
            && previous
                .matching()
                .and_then(FormatToken::next_non_comment)
                .is_some_and(FormatToken::is_member_access)
            && let Some((parent, current_state)) = state.stack.parent_and_top()
            && parent.call_continuation == 0
        {
            current_state.last_space = column;
        }
    }

    fn add_token_on_new_line(
        &self,
        state: &mut LineState<'a>,
        current: Tok<'a>,
        previous: Tok<'a>,
        dry_run: bool,
    ) -> u32 {
        let style = self.style;
        let line = state.line;
        let mut penalty = 0_u32;
        let previous_non_comment = current.previous_non_comment();
        let next_non_comment = previous.next_non_comment().unwrap_or(current);
        let current_state = state.top_mut();
        if !current_state.contains_line_break {
            penalty += FIRST_BREAK_PENALTY;
        }
        current_state.contains_line_break = true;

        penalty = penalty.wrapping_add(current.split_penalty.get());

        if next_non_comment.is(Kind::Lessless)
            && state.top().first_less_less == 0
            && (state.column <= style.column_limit / 3 || state.top().break_before_parameter)
        {
            penalty = penalty.wrapping_add(style.penalty_break_first_less_less);
        }

        let new_line_column = self.get_new_line_column(state);
        let column = new_line_column.total;
        state.column = column;

        if column > state.first_indent {
            penalty = penalty.wrapping_add(
                style
                    .penalty_indented_whitespace
                    .wrapping_mul(column - state.first_indent),
            );
        }

        if current.is_not(TT::LambdaArrow) {
            state.top_mut().nested_block_indent = column;
        }

        self.update_continuation_columns(state, previous_non_comment, next_non_comment);
        self.update_break_before_parameter(
            state,
            current,
            previous,
            previous_non_comment,
            next_non_comment,
        );

        if !dry_run {
            let mut max_empty_lines_to_keep = style.max_empty_lines_to_keep.wrapping_add(1);
            if current.is(Kind::RBrace)
                && current
                    .matching()
                    .is_some_and(|l_brace| !l_brace.children.borrow().is_empty())
            {
                max_empty_lines_to_keep = 1;
            }
            let newlines = current
                .newlines_before
                .get()
                .min(max_empty_lines_to_keep)
                .max(1);
            let continue_pp_directive = line.in_pp_directive.get()
                && !line.is(LineType::ImportStatement)
                && current.is_not(TT::LineComment);
            self.whitespaces.replace_whitespace(
                current,
                newlines,
                column,
                column,
                state.top().aligned_to,
                continue_pp_directive,
                new_line_column.indented_from,
            );
        }

        let current_state = state.top_mut();
        if !current.is_trailing_comment() {
            current_state.last_space = column;
        }
        if current.is(Kind::Lessless) {
            current_state.last_space = current_state.last_space.wrapping_add(LESS_LESS_WIDTH);
        }

        state.start_of_line_level = current.nesting_level.get();
        state.lowest_level_on_line = current.nesting_level.get();

        self.propagate_break_to_parents(state, current);
        self.update_closing_breaks(state, current, previous, previous_non_comment);
        penalty
    }

    fn update_continuation_columns(
        &self,
        state: &mut LineState<'a>,
        previous_non_comment: Option<Tok<'a>>,
        next_non_comment: Tok<'a>,
    ) {
        let style = self.style;
        let column = state.column;
        let first_indent = state.first_indent;
        let line_type = state.line.line_type.get();
        let current_state = state.top_mut();
        if next_non_comment.is_member_access() {
            if current_state.call_continuation == 0 {
                current_state.call_continuation = column;
            }
        } else if next_non_comment.is(TT::SelectorName) {
            let longest = next_non_comment.longest_objc_selector_name.get();
            let width = next_non_comment.column_width.get();
            if !current_state.objc_selector_name_found {
                if longest == 0 {
                    current_state.align_colons = false;
                } else {
                    let indent = if should_indent_wrapped_selector_name(style, line_type) {
                        current_state
                            .indent
                            .total
                            .max(first_indent.wrapping_add(style.continuation_indent_width))
                    } else {
                        current_state.indent.total
                    };
                    current_state.colon_pos = indent.wrapping_add(longest.max(width));
                }
            } else if current_state.align_colons && current_state.colon_pos <= width {
                current_state.colon_pos = column.wrapping_add(width);
            }
        } else if previous_non_comment.is(Kind::Colon)
            && previous_non_comment.is((TT::ObjCMethodExpr, TT::DictLiteral))
            && let Some((parent, current_state)) = state.stack.parent_and_top()
        {
            parent.last_space = current_state
                .last_space
                .max(current_state.indent.total)
                .wrapping_add(style.continuation_indent_width);
        }
    }

    fn update_break_before_parameter(
        &self,
        state: &mut LineState<'a>,
        current: Tok<'a>,
        previous: Tok<'a>,
        previous_non_comment: Option<Tok<'a>>,
        next_non_comment: Tok<'a>,
    ) {
        let style = self.style;
        let current_state = state.top_mut();
        let record_keywords = (Kind::KwClass, Kind::KwStruct, Kind::KwUnion);
        match style.break_inheritance_list {
            BreakInheritanceListStyle::BeforeColon | BreakInheritanceListStyle::AfterComma => {
                if current.is(TT::InheritanceColon) || previous.is(TT::InheritanceComma) {
                    current_state.aligned_to = previous.get_previous(record_keywords);
                }
            }
            BreakInheritanceListStyle::BeforeComma => {
                if current.is_one_of((TT::InheritanceColon, TT::InheritanceComma)) {
                    current_state.aligned_to = previous.get_previous(record_keywords);
                }
            }
            BreakInheritanceListStyle::AfterColon => {
                if previous.is_one_of((TT::InheritanceColon, TT::InheritanceComma)) {
                    current_state.aligned_to = Some(previous);
                }
            }
        }

        if (previous_non_comment.is((Kind::Comma, Kind::Semi)) && !current_state.avoid_bin_packing)
            || previous.is(TT::BinaryOperator)
        {
            current_state.break_before_parameter = false;
        }
        if previous_non_comment
            .is_some_and(|tok| tok.is(TT::TemplateCloser) || tok.closes_requires_clause.get())
            && current.nesting_level.get() == 0
        {
            current_state.break_before_parameter = false;
        }
        if next_non_comment.is(Kind::Question) || previous_non_comment.is(Kind::Question) {
            current_state.break_before_parameter = true;
        }
        if current.is(TT::BinaryOperator) && current.can_break_before.get() {
            current_state.break_before_parameter = false;
            current_state.aligned_to = Some(current);
        }
        if current.is(TT::ConditionalExpr) {
            match style.align_operands {
                OperandAlignmentStyle::Align => {
                    current_state.aligned_to = if current.is(Kind::Question) {
                        current.get_previous(Kind::Equal)
                    } else {
                        current.get_previous(Kind::Question)
                    };
                }
                OperandAlignmentStyle::AlignAfterOperator => {
                    if current.is(Kind::Colon) {
                        current_state.aligned_to = current.get_previous(Kind::Question);
                    }
                }
                OperandAlignmentStyle::DontAlign => {}
            }
        }
    }

    fn propagate_break_to_parents(&self, state: &mut LineState<'a>, current: Tok<'a>) {
        let style = self.style;
        let is_r_brace = current.is(Kind::RBrace);
        let opener = current.matching();
        let nested_block_special_case = (!style.is_cpp()
            && is_r_brace
            && state
                .stack
                .parent()
                .is_some_and(|parent| parent.nested_block_inlined))
            || (style.language == LanguageKind::ObjC
                && is_r_brace
                && state.stack.parent().is_some()
                && !style.objc_break_before_nested_block_param)
            || opener.is(TT::RequiresExpressionLBrace);
        if nested_block_special_case {
            return;
        }
        let ParenStack { outer, top } = &mut state.stack;
        let mut levels = outer.len();
        if style.lambda_body_indentation == LambdaBodyIndentationKind::OuterScope
            && opener.is(TT::LambdaLBrace)
        {
            let mut opened = outer
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, paren)| paren.tok.is_some())
                .map(|(level, _)| level);
            let enclosing_level = if top.tok.is_some() {
                opened.next()
            } else {
                opened.nth(1)
            };
            levels = enclosing_level.unwrap_or(0);
        }
        for paren in outer.iter_mut().take(levels) {
            paren.break_before_parameter = true;
        }
    }

    fn update_closing_breaks(
        &self,
        state: &mut LineState<'a>,
        current: Tok<'a>,
        previous: Tok<'a>,
        previous_non_comment: Option<Tok<'a>>,
    ) {
        let style = self.style;
        let must_be_declaration = state.line.must_be_declaration.get();
        let current_state = state.top_mut();
        if let Some(before) = previous_non_comment {
            if before.is_none_of((Kind::Comma, Kind::Colon, Kind::Semi))
                && ((before.is_not(TT::TemplateCloser) && !before.closes_requires_clause.get())
                    || current.nesting_level.get() != 0)
                && before.is_none_of((TT::BinaryOperator, TT::FunctionAnnotationRParen))
                && current.is_not(TT::BinaryOperator)
                && !before.opens_scope()
                && (!style.brace_wrapping.before_lambda_body || current.is_not(TT::LambdaLBrace))
            {
                current_state.break_before_parameter = true;
            }

            if before.is_one_of((Kind::LBrace, TT::ArrayInitializerLSquare))
                || opens_proto_message_field(before, style)
            {
                current_state.break_before_closing_brace = true;
            }

            if before.is(Kind::LParen)
                && let Some(keyword) = before.prev()
            {
                current_state.break_before_closing_paren = if keyword.is_if() {
                    style.break_before_close_bracket_if
                } else if keyword.is_loop() {
                    style.break_before_close_bracket_loop
                } else if keyword.is(Kind::KwSwitch) {
                    style.break_before_close_bracket_switch
                } else {
                    style.break_before_close_bracket_function
                };
            }

            if before.is(TT::TemplateOpener) {
                current_state.break_before_closing_angle = style.break_before_template_closer;
            }
        }

        if current_state.avoid_bin_packing {
            let previous_is_breaking_ctor_initializer_colon = previous_non_comment
                .is(TT::CtorInitializerColon)
                && style.break_constructor_initializers
                    == BreakConstructorInitializersStyle::AfterColon;
            let allow_all_constructor_initializers_on_next_line =
                packs_constructor_initializers_on_next_line(style);
            if (previous.is_none_of((Kind::LParen, Kind::LBrace, TT::BinaryOperator))
                && !previous_is_breaking_ctor_initializer_colon)
                || (!style.allow_all_parameters_of_declaration_on_next_line && must_be_declaration)
                || (!style.allow_all_arguments_on_next_line && !must_be_declaration)
                || (!allow_all_constructor_initializers_on_next_line
                    && previous_is_breaking_ctor_initializer_colon)
                || previous.is(TT::DictLiteral)
            {
                current_state.break_before_parameter = true;
            }
            if previous_is_breaking_ctor_initializer_colon
                && allow_all_constructor_initializers_on_next_line
            {
                current_state.break_before_parameter = false;
            }
        }

        if must_break_binary_operation(current, style) {
            current_state.break_before_parameter = true;
        }
    }

    fn get_new_line_column(&self, state: &LineState<'a>) -> Indentation {
        let style = self.style;
        let Some(current) = state.next_token else {
            return Indentation::spaces(0);
        };
        let Some(previous) = current.prev() else {
            return Indentation::spaces(0);
        };
        let line = state.line;
        let current_state = state.top();
        let parent = state.stack.parent();
        let first_indent = Indentation::spaces(state.first_indent);
        let continued_indent =
            Indentation::spaces(current_state.last_space).max(current_state.indent);
        let continuation_indent = continued_indent + style.continuation_indent_width;
        let previous_non_comment = current.previous_non_comment();
        let next_non_comment = previous.next_non_comment().unwrap_or(current);

        if style.break_before_braces == BraceBreakingStyle::Whitesmiths
            && line.first.is(Kind::KwEnum)
        {
            return Indentation::spaces(
                style
                    .indent_width
                    .wrapping_mul(line.first.indent_level.get()),
            ) + style.indent_width;
        }

        if style.brace_wrapping.before_lambda_body
            && style.brace_wrapping.indent_braces
            && current.is(TT::LambdaLBrace)
        {
            let from = if style.lambda_body_indentation == LambdaBodyIndentationKind::Signature {
                current_state.indent
            } else {
                first_indent
            };
            return from + style.indent_width;
        }

        if next_non_comment.is(Kind::LBrace) && next_non_comment.is(BlockKind::Block) {
            if current.nesting_level.get() == 0
                || (style.lambda_body_indentation == LambdaBodyIndentationKind::OuterScope
                    && current.is(TT::LambdaLBrace))
            {
                return first_indent;
            }
            return current_state.indent;
        }
        if current.is(TT::LambdaArrow)
            && previous.is_one_of((
                Kind::KwNoexcept,
                Kind::KwMutable,
                Kind::KwConstexpr,
                Kind::KwConsteval,
                Kind::KwStatic,
                TT::AttributeRSquare,
            ))
        {
            return continuation_indent;
        }
        if let Some(parent) = parent {
            let parent_last_space = Indentation::spaces(parent.last_space);
            if current.is_one_of((Kind::RBrace, Kind::RSquare))
                || (current.is(Kind::Greater) && style.is_proto())
            {
                if current.closes_block_or_block_type_list(style) {
                    return Indentation::spaces(parent.nested_block_indent);
                }
                if let Some(opener) = current.matching()
                    && opener.is(BlockKind::BracedInit)
                {
                    let is_whole_value = match state.stack.outer.as_slice() {
                        [_] => opener.previous_non_comment().is(TT::StartOfName),
                        [_, value] => value.precedence == Prec::Assignment,
                        _ => false,
                    };
                    if is_whole_value {
                        return first_indent;
                    }
                    return parent_last_space;
                }
                return first_indent;
            }
            if current.is(Kind::RParen)
                && current
                    .nxt()
                    .is_none_or(|next| next.is_one_of((Kind::Semi, Kind::KwConst, Kind::LBrace)))
            {
                return parent_last_space;
            }
            if style.break_before_close_bracket_braced_list
                && current.is(Kind::RBrace)
                && current.matching().is(BlockKind::BracedInit)
            {
                return parent_last_space;
            }
            if (style.break_before_close_bracket_function
                || style.break_before_close_bracket_if
                || style.break_before_close_bracket_loop
                || style.break_before_close_bracket_switch)
                && current.is(Kind::RParen)
            {
                return parent_last_space;
            }
            if style.break_before_template_closer && current.is(TT::TemplateCloser) {
                return parent_last_space;
            }
        }
        if current.is(Kind::Identifier)
            && current.nxt().is_some_and(|next| {
                next.is(TT::DictLiteral)
                    || (style.is_proto() && next.is_one_of((Kind::Less, Kind::LBrace)))
            })
        {
            return current_state.indent;
        }
        if state.start_of_string_literal != 0 {
            if next_non_comment.is(TT::ObjCStringLiteral) {
                return Indentation::spaces(state.start_of_string_literal - 1);
            }
            if next_non_comment.is_string_literal() {
                return Indentation::spaces(state.start_of_string_literal);
            }
        }
        if next_non_comment.is(Kind::Lessless) && current_state.first_less_less != 0 {
            return Indentation::spaces(current_state.first_less_less);
        }
        if next_non_comment.is_member_access() {
            if current_state.call_continuation == 0 {
                return continuation_indent;
            }
            return Indentation::spaces(current_state.call_continuation);
        }
        if current_state.question_column != 0
            && ((next_non_comment.is(Kind::Colon) && next_non_comment.is(TT::ConditionalExpr))
                || previous.is(TT::ConditionalExpr))
        {
            let starts_conditional =
                |tok: Tok<'a>| tok.fake_l_parens.borrow().last() == Some(&Prec::Conditional);
            if ((next_non_comment.is(Kind::Colon)
                && next_non_comment.nxt().is_some_and(starts_conditional))
                || (previous.is(Kind::Colon) && starts_conditional(current)))
                && !current_state.is_wrapped_conditional
            {
                let mut indent = current_state.indent.total;
                if style.align_operands != OperandAlignmentStyle::DontAlign {
                    indent = indent.wrapping_sub(style.continuation_indent_width);
                }
                if style.break_before_ternary_operators && current_state.unindent_operator {
                    indent = indent.wrapping_sub(2);
                }
                return Indentation::spaces(indent);
            }
            return Indentation::spaces(current_state.question_column);
        }
        if previous.is(Kind::Comma) && current_state.variable_pos != 0 {
            return Indentation::spaces(current_state.variable_pos);
        }
        if current.is(TT::RequiresClause) {
            if style.indent_requires_clause {
                return current_state.indent + style.indent_width;
            }
            if matches!(
                style.requires_clause_position,
                RequiresClausePositionStyle::OwnLine
                    | RequiresClausePositionStyle::WithFollowing
                    | RequiresClausePositionStyle::OwnLineWithBrace
            ) {
                return current_state.indent;
            }
        }
        if next_non_comment.is_one_of((
            TT::CtorInitializerColon,
            TT::InheritanceColon,
            TT::InheritanceComma,
        )) {
            return Indentation::spaces(
                state
                    .first_indent
                    .wrapping_add(style.constructor_initializer_indent_width),
            );
        }
        if previous_non_comment.is_some_and(|before| {
            before.closes_template_declaration.get()
                || before.closes_requires_clause.get()
                || (before.is(TT::AttributeMacro)
                    && current.is_not(Kind::LParen)
                    && !current.ends_sequence((
                        TT::StartOfName,
                        TT::AttributeMacro,
                        TT::PointerOrReference,
                    )))
                || before.is_one_of((
                    TT::AttributeRParen,
                    TT::AttributeRSquare,
                    TT::FunctionAnnotationRParen,
                ))
        }) || (!style.indent_wrapped_function_names
            && next_non_comment.is_one_of((Kind::KwOperator, TT::FunctionDeclarationName)))
            || (line.return_type_wrapped.get()
                && previous_non_comment.is_some_and(FormatToken::is_return_type_prefix_specifier))
        {
            return continued_indent;
        }
        if next_non_comment.is(TT::SelectorName) {
            let width = next_non_comment.column_width.get();
            if !current_state.objc_selector_name_found {
                let mut min_indent = current_state.indent;
                if should_indent_wrapped_selector_name(style, line.line_type.get()) {
                    min_indent = min_indent.max(first_indent + style.continuation_indent_width);
                }
                let longest = next_non_comment.longest_objc_selector_name.get();
                return min_indent.add_padding(longest.max(width) - width);
            }
            if !current_state.align_colons {
                return current_state.indent;
            }
            if current_state.colon_pos > width {
                return Indentation::spaces(current_state.colon_pos - width);
            }
            return current_state.indent;
        }
        if next_non_comment.is(Kind::Colon) && next_non_comment.is(TT::ObjCMethodExpr) {
            return Indentation::spaces(current_state.colon_pos);
        }
        if next_non_comment.is(TT::ArraySubscriptLSquare) {
            if current_state.start_of_array_subscripts != 0 {
                return Indentation::spaces(current_state.start_of_array_subscripts);
            }
            return continuation_indent;
        }

        if line.in_pragma_directive.get()
            && line
                .first
                .nxt()
                .and_then(FormatToken::nxt)
                .is_some_and(|pragma_type| pragma_type.text.get() == "omp")
        {
            return current_state.indent + style.continuation_indent_width;
        }

        if next_non_comment.is(Kind::Identifier)
            && next_non_comment.fake_r_parens.get() == 0
            && next_non_comment.nxt().is(TT::ObjCMethodExpr)
        {
            return current_state.indent;
        }

        if next_non_comment.is_one_of((TT::StartOfName, TT::PointerOrReference))
            || previous.is_one_of((Kind::Coloncolon, Kind::Equal))
        {
            return continuation_indent;
        }
        if previous_non_comment.is(Kind::Colon)
            && previous_non_comment.is((TT::ObjCMethodExpr, TT::DictLiteral))
        {
            return continuation_indent;
        }
        if next_non_comment.is(TT::CtorInitializerComma) {
            return current_state.indent;
        }
        if previous_non_comment.is(TT::CtorInitializerColon)
            && style.break_constructor_initializers == BreakConstructorInitializersStyle::AfterColon
        {
            return current_state.indent;
        }
        if previous_non_comment.is(TT::InheritanceColon)
            && style.break_inheritance_list == BreakInheritanceListStyle::AfterColon
        {
            return current_state.indent;
        }
        if previous.is(Kind::RParen)
            && !current.is_binary_operator()
            && current.is_none_of((Kind::Colon, Kind::Comment))
        {
            return continuation_indent;
        }
        if current.is(TT::ProtoExtensionLSquare) {
            return current_state.indent;
        }
        if current_state.unindent_operator {
            if current.is_binary_operator() {
                return current_state.indent
                    - current.len.get()
                    - current.spaces_required_before.get();
            }
            if current.is(Kind::Comment) && next_non_comment.is_binary_operator() {
                return current_state.indent
                    - next_non_comment.len.get()
                    - next_non_comment.spaces_required_before.get();
            }
        }
        if current_state.indent.total == state.first_indent
            && previous_non_comment.is_some_not((Kind::RBrace, TT::CtorInitializerComma))
        {
            return current_state.indent + style.continuation_indent_width;
        }
        current_state.indent
    }

    fn move_state_to_next_token(
        &self,
        state: &mut LineState<'a>,
        dry_run: bool,
        newline: bool,
    ) -> u32 {
        let Some(current) = state.next_token else {
            return 0;
        };
        self.update_state_for_token(state, current, newline);

        let previous = current.previous_non_comment();
        if let Some(previous) = previous {
            if current.is_not(Kind::Comment)
                && !current.closes_requires_clause.get()
                && previous.is_one_of((Kind::LBrace, TT::ArrayInitializerLSquare))
                && previous.is_not(TT::DictLiteral)
                && let ParenStack { outer, top } = &mut state.stack
                && !top.has_multiple_nested_blocks
                && let Some(parent) = outer.last_mut()
            {
                let was_inlined = parent.nested_block_inlined;
                parent.nested_block_inlined = false;
                if was_inlined && newline {
                    for paren in outer {
                        paren.no_line_break = true;
                    }
                }
            }
            if previous.is_one_of((TT::BinaryOperator, TT::ConditionalExpr))
                || (previous.is_one_of((Kind::LParen, Kind::Comma, Kind::Colon))
                    && previous.is_none_of((
                        TT::DictLiteral,
                        TT::ObjCMethodExpr,
                        TT::CtorInitializerColon,
                    )))
            {
                state.top_mut().nested_block_inlined =
                    !newline && has_nested_block_inlined(previous, current, self.style);
            }
        }

        self.move_state_past_fake_l_parens(state, current, newline);
        self.move_state_past_scope_closer(state, current);
        let allow_break = !state.top().no_line_break && !state.top().no_line_break_in_operand;
        self.move_state_past_scope_opener(state, current, newline);
        self.move_state_past_fake_r_parens(state, current);

        if current.is(TT::ObjCStringLiteral) && state.start_of_string_literal == 0 {
            state.start_of_string_literal = state.column.wrapping_add(1);
        }
        if current.is_string_literal() && state.start_of_string_literal == 0 {
            state.start_of_string_literal = state.column;
        } else if current.is_none_of((Kind::Comment, Kind::Identifier, Kind::Hash))
            && !current.is_string_literal()
        {
            state.start_of_string_literal = 0;
        }

        state.column = state.column.wrapping_add(current.column_width.get());
        state.next_token = current.nxt();

        let mut penalty = self.handle_end_of_line(current, state, dry_run, allow_break, newline);

        if let Some(role) = current.role.borrow().as_ref() {
            role.format_from_token(state);
        }
        if let Some(previous) = previous
            && let Some(role) = previous.role.borrow().as_ref()
        {
            penalty =
                penalty.wrapping_add(role.format_after_token(state, self, dry_run, self.style));
        }
        penalty
    }

    fn update_state_for_token(&self, state: &mut LineState<'a>, current: Tok<'a>, newline: bool) {
        let style = self.style;
        let column = state.column;
        let first_indent = state.first_indent;
        if !current.opens_scope()
            && !current.closes_scope()
            && current.is_not(TT::PointerOrReference)
        {
            state.lowest_level_on_line =
                state.lowest_level_on_line.min(current.nesting_level.get());
        }

        let current_state = state.top_mut();
        if current.is_one_of((Kind::Comma, TT::BinaryOperator)) {
            current_state.no_line_break_in_operand = false;
        }
        if current.is(TT::InheritanceColon) {
            current_state.avoid_bin_packing = true;
        }
        if current.is(Kind::Lessless) && current.is_not(TT::OverloadedOperator) {
            if current_state.first_less_less == 0 {
                current_state.first_less_less = column;
            } else {
                current_state.last_operator_wrapped = newline;
            }
        }
        if current.is(TT::BinaryOperator) && current.is_not(Kind::Lessless) {
            current_state.last_operator_wrapped = newline;
        }
        if current.is(TT::ConditionalExpr) && current.prev().is_some_not(TT::ConditionalExpr) {
            current_state.last_operator_wrapped = newline;
        }
        if current.is(TT::ArraySubscriptLSquare) && current_state.start_of_array_subscripts == 0 {
            current_state.start_of_array_subscripts = column;
        }

        if is_wrapped_conditional(current) {
            current_state.is_wrapped_conditional = true;
        }
        if style.break_before_ternary_operators && current.is(Kind::Question) {
            current_state.question_column = column;
        }
        if !style.break_before_ternary_operators && current.is_not(Kind::Colon) {
            let mut previous = current.prev();
            while let Some(tok) = previous
                && tok.is_trailing_comment()
            {
                previous = tok.prev();
            }
            if previous.is(Kind::Question) {
                current_state.question_column = column;
            }
        }
        if current.is_member_access() {
            current_state.start_of_function_call = if current.next_operator.get().is_none() {
                0
            } else {
                column
            };
        }
        if current.is(TT::SelectorName) {
            current_state.objc_selector_name_found = true;
        }
        if current.is(TT::CtorInitializerColon) {
            if style.break_constructor_initializers == BreakConstructorInitializersStyle::AfterColon
            {
                current_state.indent = Indentation::spaces(
                    first_indent.wrapping_add(style.constructor_initializer_indent_width),
                );
                current_state.nested_block_indent = current_state.indent.total;
                if packs_constructor_initializers_on_lines(style) {
                    current_state.avoid_bin_packing = true;
                } else {
                    current_state.break_before_parameter = false;
                }
            } else {
                let width = if style.break_constructor_initializers
                    == BreakConstructorInitializersStyle::BeforeComma
                {
                    0
                } else {
                    2
                };
                current_state.indent = Indentation::spaces(column.wrapping_add(width));
                current_state.nested_block_indent = current_state.indent.total;
                if packs_constructor_initializers_on_lines(style) {
                    current_state.avoid_bin_packing = true;
                    current_state.break_before_parameter = style.column_limit > 0
                        && !packs_constructor_initializers_on_next_line(style);
                } else {
                    current_state.break_before_parameter = false;
                }
            }
        }
        if current.is(TT::InheritanceColon) {
            current_state.indent = Indentation::spaces(
                first_indent.wrapping_add(style.constructor_initializer_indent_width),
            );
        }
        if newline && current.is_one_of((TT::BinaryOperator, TT::ConditionalExpr)) {
            current_state.nested_block_indent = column
                .wrapping_add(current.column_width.get())
                .wrapping_add(1);
        }
        if current.is_one_of((TT::LambdaLSquare, TT::LambdaArrow)) {
            current_state.last_space = column;
        }
        if current.is(TT::RequiresExpression)
            && style.requires_expression_indentation == RequiresExpressionIndentationKind::Keyword
        {
            current_state.nested_block_indent = column;
        }
    }

    fn move_state_past_fake_l_parens(
        &self,
        state: &mut LineState<'a>,
        current: Tok<'a>,
        newline: bool,
    ) {
        let style = self.style;
        let fake_l_parens = current.fake_l_parens.borrow();
        if fake_l_parens.is_empty() {
            return;
        }
        let previous = current.previous_non_comment();
        let align_operands = style.align_operands != OperandAlignmentStyle::DontAlign;
        let mut skip_first_extra_indent = previous.is_some_and(|previous| {
            previous.opens_scope()
                || previous.is_one_of((Kind::Semi, Kind::KwReturn, TT::RequiresClause))
                || (previous.precedence() == Prec::Assignment && align_operands)
                || previous.is(TT::ObjCMethodExpr)
        });
        for (position, precedence) in fake_l_parens.iter().rev().copied().enumerate() {
            let current_state = state.top();
            let mut new_state = current_state.clone();
            new_state.tok = None;
            new_state.contains_line_break = false;
            new_state.last_operator_wrapped = true;
            new_state.is_chained_conditional = false;
            new_state.is_wrapped_conditional = false;
            new_state.unindent_operator = false;
            new_state.no_line_break =
                new_state.no_line_break || current_state.no_line_break_in_operand;
            new_state.precedence = precedence;

            if precedence > Prec::Comma {
                new_state.avoid_bin_packing = false;
            }

            if !current.is_trailing_comment()
                && (align_operands || precedence < Prec::Assignment)
                && (previous.is_none_or_not(Kind::KwReturn) || precedence > Prec::Unknown)
                && (style.align_after_open_bracket
                    || precedence > Prec::Comma
                    || current.nesting_level.get() == 0)
            {
                new_state.indent = Indentation::spaces(state.column)
                    .max(new_state.indent)
                    .max(Indentation::spaces(current_state.last_space));
            }

            if previous
                .is_some_and(|previous| previous.ends_sequence((Kind::LParen, Kind::KwUGeneric)))
                && let Some(parent) = state.stack.parent()
            {
                new_state.indent = parent.indent + style.continuation_indent_width;
            }

            if !newline
                && (should_unindent_next_operator(current)
                    || (precedence == Prec::Conditional
                        && previous.is(Kind::Question)
                        && previous.is(TT::ConditionalExpr)))
            {
                if style.align_operands == OperandAlignmentStyle::AlignAfterOperator {
                    new_state.unindent_operator = true;
                }
                if align_operands {
                    new_state.aligned_to = previous;
                }
            }

            if precedence > Prec::Unknown {
                new_state.last_space = new_state.last_space.max(state.column);
            }
            if precedence != Prec::Conditional
                && current.is_not(TT::UnaryOperator)
                && style.align_after_open_bracket
            {
                new_state.start_of_function_call = state.column;
            }

            if precedence == Prec::Conditional
                && previous.is(Kind::Colon)
                && previous.is(TT::ConditionalExpr)
                && position == 0
                && !current_state.is_wrapped_conditional
            {
                new_state.is_chained_conditional = true;
                new_state.unindent_operator = current_state.unindent_operator;
            } else if precedence == Prec::Conditional
                || (!skip_first_extra_indent
                    && precedence > Prec::Assignment
                    && !current.is_trailing_comment())
            {
                new_state.indent += style.continuation_indent_width;
            }
            if previous.is_some_and(|previous| !previous.opens_scope()) || precedence != Prec::Comma
            {
                new_state.break_before_parameter = false;
            }
            state.stack.push(new_state);
            skip_first_extra_indent = false;
        }
    }

    fn move_state_past_fake_r_parens(&self, state: &mut LineState<'a>, current: Tok<'a>) {
        for _ in 0..current.fake_r_parens.get() {
            if state.stack.parent().is_none() {
                break;
            }
            let variable_pos = state.top().variable_pos;
            state.stack.pop();
            state.top_mut().variable_pos = variable_pos;
        }

        if current.closes_requires_clause.get() && self.style.indent_requires_clause {
            let current_state = state.top_mut();
            current_state.last_space = current_state
                .last_space
                .wrapping_sub(self.style.indent_width);
        }
    }

    fn move_state_past_scope_opener(
        &self,
        state: &mut LineState<'a>,
        current: Tok<'a>,
        newline: bool,
    ) {
        let style = self.style;
        if !current.opens_scope() {
            return;
        }
        let matching = current.matching();
        if matching.is_some() && current.is(BlockKind::Block) {
            self.move_state_to_new_block(state, current, newline);
            return;
        }

        let ends_in_comma = matching
            .and_then(FormatToken::previous_non_comment)
            .is(Kind::Comma);
        let current_state = state.top();
        let column = state.column;
        let mut new_indent;
        let mut last_space = current_state.last_space;
        let avoid_bin_packing;
        let mut break_before_parameter = false;
        let mut nested_block_indent = current_state
            .start_of_function_call
            .max(current_state.nested_block_indent);
        let one_argument_per_line =
            style.pack_arguments.bin_pack == BinPackArgumentsStyle::OnePerLine;
        if current.is_one_of((Kind::LBrace, TT::ArrayInitializerLSquare))
            || opens_proto_message_field(current, style)
        {
            new_indent = if current.opens_block_or_block_type_list(style) {
                Indentation::spaces(
                    style
                        .indent_width
                        .wrapping_add(column.min(current_state.nested_block_indent)),
                )
            } else if current.is(Kind::LBrace) {
                let width = u32::try_from(style.braced_initializer_indent_width)
                    .unwrap_or(style.continuation_indent_width);
                Indentation::spaces(current_state.last_space) + width
            } else {
                Indentation::spaces(
                    current_state
                        .last_space
                        .wrapping_add(style.continuation_indent_width),
                )
            };
            avoid_bin_packing = ends_in_comma
                || current.is(TT::DictLiteral)
                || style.is_proto()
                || one_argument_per_line
                || current.next_non_comment().is((
                    TT::DesignatedInitializerPeriod,
                    TT::DesignatedInitializerLSquare,
                ));
            break_before_parameter = ends_in_comma;
            if current.parameter_count.get() > 1 {
                nested_block_indent = nested_block_indent.max(column.wrapping_add(1));
            }
        } else {
            new_indent = Indentation::spaces(
                current_state
                    .last_space
                    .max(current_state.start_of_function_call),
            ) + style.continuation_indent_width;

            if current.is(Kind::Less) && current.parent_bracket.get() == Kind::LParen {
                new_indent = new_indent.max(current_state.indent);
                last_space = last_space.max(current_state.indent.total);
            }

            let is_objc_decl = state.line.is(LineType::ObjCDecl);
            let must_be_declaration = state.line.must_be_declaration.get();
            let bin_pack_declaration = if is_objc_decl {
                match style.objc_bin_pack_protocol_list {
                    BinPackStyle::Auto => bin_packs_parameters(style),
                    BinPackStyle::Always => true,
                    BinPackStyle::Never => false,
                }
            } else {
                bin_packs_parameters(style)
            };
            let generic_selection = current.previous_non_comment().is(Kind::KwUGeneric);

            avoid_bin_packing = generic_selection
                || (must_be_declaration && !bin_pack_declaration)
                || (!must_be_declaration && one_argument_per_line)
                || (style.experimental_auto_detect_bin_packing
                    && (current.is(PackingKind::OnePerLine)
                        || (!self.bin_pack && current.is(PackingKind::Inconclusive))));

            if current.is(TT::ObjCMethodExpr)
                && let Some(matching) = matching
                && style.objc_break_before_nested_block_param
            {
                if style.column_limit != 0 {
                    if length_to_matching_paren(current, &state.stack).wrapping_add(column)
                        > self.get_column_limit(state)
                    {
                        break_before_parameter = true;
                    }
                } else {
                    let mut tok = Some(current);
                    while let Some(inner) = tok
                        && !inner.same(matching)
                    {
                        if inner.must_break_before.get()
                            || (inner.can_break_before.get() && inner.newlines_before.get() > 0)
                        {
                            break_before_parameter = true;
                            break;
                        }
                        tok = inner.nxt();
                    }
                }
            }
        }
        let no_line_break = current.children.borrow().is_empty()
            && current.is_none_of((TT::DictLiteral, TT::ArrayInitializerLSquare))
            && (current_state.no_line_break
                || current_state.no_line_break_in_operand
                || (current.is(TT::TemplateOpener) && current_state.contains_unwrapped_builder));
        let mut new_state = ParenState::new(
            Some(current),
            new_indent,
            last_space,
            avoid_bin_packing,
            no_line_break,
        );
        new_state.nested_block_indent = nested_block_indent;
        new_state.break_before_parameter = break_before_parameter;
        new_state.has_multiple_nested_blocks = current.block_parameter_count.get() > 1;

        if style.brace_wrapping.before_lambda_body && current.is(Kind::LParen) {
            let mut next = current.nxt();
            while let Some(tok) = next {
                if tok.is(TT::LambdaLSquare) {
                    new_state.has_multiple_nested_blocks = true;
                    break;
                }
                next = tok.nxt();
            }
        }

        new_state.is_inside_objc_array_literal =
            current.is(TT::ArrayInitializerLSquare) && current.prev().is(Kind::At);
        state.stack.push(new_state);
    }

    fn move_state_past_scope_closer(&self, state: &mut LineState<'a>, current: Tok<'a>) {
        if !current.closes_scope() {
            return;
        }
        if state.stack.parent().is_some()
            && (current.is_one_of((Kind::RParen, Kind::RSquare))
                || (current.is(Kind::RBrace) && !current.same(state.line.first))
                || current.is(TT::TemplateCloser)
                || (current.is(Kind::Greater) && current.is(TT::DictLiteral)))
        {
            state.stack.pop();
        }

        if state.top().break_before_parameter
            && let Some(scope_opener) = current.matching().and_then(FormatToken::prev)
            && scope_opener.is(TT::ObjCMethodExpr)
            && scope_opener.matching().is_some()
        {
            let necessary_space_in_line = length_to_matching_paren(scope_opener, &state.stack)
                .wrapping_add(scope_opener.total_length.get())
                .wrapping_sub(current.total_length.get())
                .wrapping_sub(1);
            if state
                .column
                .wrapping_add(current.column_width.get())
                .wrapping_add(necessary_space_in_line)
                <= self.style.column_limit
            {
                state.top_mut().break_before_parameter = false;
            }
        }

        if current.is(Kind::RSquare) && current.next_non_comment().is_some_not(Kind::LSquare) {
            state.top_mut().start_of_array_subscripts = 0;
        }
    }

    fn move_state_to_new_block(&self, state: &mut LineState<'a>, current: Tok<'a>, newline: bool) {
        let style = self.style;
        let is_lambda = current.is(TT::LambdaLBrace);
        if style.lambda_body_indentation == LambdaBodyIndentationKind::OuterScope
            && is_lambda
            && !state.line.might_be_function_decl.get()
        {
            let indent = if style.brace_wrapping.indent_braces {
                style.indent_width
            } else {
                0
            };
            state.top_mut().nested_block_indent = state.first_indent.wrapping_add(indent);
        }
        let nested_block_indent = state.top().nested_block_indent;
        let new_indent = nested_block_indent.wrapping_add(if current.is(TT::ObjCBlockLBrace) {
            style.objc_block_indent_width
        } else {
            style.indent_width
        });
        let no_line_break = style.brace_wrapping.before_lambda_body && !newline && is_lambda;
        let mut new_state = ParenState::new(
            Some(current),
            Indentation::spaces(new_indent),
            state.top().last_space,
            true,
            no_line_break,
        );
        new_state.nested_block_indent = nested_block_indent;
        new_state.break_before_parameter = true;
        state.stack.push(new_state);
    }

    fn reformat_raw_string_literal(
        &self,
        current: Tok<'a>,
        state: &mut LineState<'a>,
        raw_string_style: &FormatStyle,
        old_delimiter: &str,
        dry_run: bool,
        newline: bool,
    ) -> u32 {
        let style = self.style;
        let text = current.text.get();
        let start_column = state.column.wrapping_sub(current.column_width.get());
        let mut new_delimiter = canonical_raw_string_delimiter(style, raw_string_style.language);
        if new_delimiter.is_empty() {
            new_delimiter = old_delimiter;
        }
        let old_prefix_size = 3 + old_delimiter.len();
        let old_suffix_size = 2 + old_delimiter.len();
        let raw_text = text
            .get(old_prefix_size..text.len().saturating_sub(old_suffix_size))
            .unwrap_or("");
        if new_delimiter != old_delimiter && raw_text.contains(&format!("){new_delimiter}\"")) {
            new_delimiter = old_delimiter;
        }

        let new_prefix_size = saturate(3 + new_delimiter.len());
        let new_suffix_size = saturate(2 + new_delimiter.len());
        let first_start_column = start_column.wrapping_add(new_prefix_size);
        let content_starts_on_newline = text.as_bytes().get(old_prefix_size) == Some(&b'\n');
        let current_indent = if !newline && current.nxt().is(Kind::RParen) {
            state.top().nested_block_indent
        } else {
            state.top().indent.total
        };
        let next_start_column = if content_starts_on_newline {
            current_indent.wrapping_add(style.indent_width)
        } else {
            first_start_column
        };
        let last_start_column = if current.newlines_before.get() != 0 {
            start_column
        } else {
            current_indent
        };

        let (fixes, penalty) = internal_reformat(
            raw_string_style,
            raw_text,
            first_start_column,
            next_start_column,
            last_start_column,
            "<stdin>",
            None,
        );
        let Some(new_code) = fixes.apply(raw_text) else {
            return self.add_multiline_token(current, state);
        };
        if !dry_run {
            let token_start = current.loc.get();
            if new_delimiter != old_delimiter {
                let length = saturate(old_delimiter.len());
                let _ = self.whitespaces.add_replacement(Replacement {
                    offset: token_start.wrapping_add(2),
                    length,
                    text: new_delimiter.to_owned(),
                });
                let _ = self.whitespaces.add_replacement(Replacement {
                    offset: token_start
                        .wrapping_add(saturate(text.len()))
                        .wrapping_sub(1)
                        .wrapping_sub(length),
                    length,
                    text: new_delimiter.to_owned(),
                });
            }
            let origin = token_start.wrapping_add(saturate(old_prefix_size));
            for fix in fixes {
                let _ = self.whitespaces.add_replacement(Replacement {
                    offset: origin.wrapping_add(fix.offset),
                    ..fix
                });
            }
        }
        state.column = last_line_end_column(&new_code, first_start_column, style.tab_width)
            .wrapping_add(new_suffix_size);
        let prefix_excess_characters = first_start_column.saturating_sub(style.column_limit);
        if content_starts_on_newline || new_code.contains('\n') {
            break_before_parameter_on_all_levels(state);
        }
        penalty.wrapping_add(prefix_excess_characters.wrapping_mul(style.penalty_excess_character))
    }

    fn add_multiline_token(&self, current: Tok<'a>, state: &mut LineState<'a>) -> u32 {
        break_before_parameter_on_all_levels(state);
        let columns_used = state.column;
        state.column = current.last_line_column_width.get();
        self.style
            .penalty_excess_character
            .wrapping_mul(columns_used.saturating_sub(self.get_column_limit(state)))
    }

    fn handle_end_of_line(
        &self,
        current: Tok<'a>,
        state: &mut LineState<'a>,
        dry_run: bool,
        allow_break: bool,
        newline: bool,
    ) -> u32 {
        let mut penalty = 0;
        if !current.finalized.get()
            && let Some((delimiter, raw_string_style)) = self.raw_string_style(current, state)
        {
            penalty = self.reformat_raw_string_literal(
                current,
                state,
                &raw_string_style,
                delimiter,
                dry_run,
                newline,
            );
        } else if current.is_multiline.get() && current.is_not(TT::BlockComment) {
            penalty = self.add_multiline_token(current, state);
        } else if !state.line.is(LineType::ImportStatement)
            && let Some(token) = self.create_breakable_token(current, state, allow_break)
            && let Some(mut broken) =
                self.break_protruding_token(&token, current, state, true, false)
        {
            let mut strict = false;
            if broken.exceeded
                && let Some(strictly_broken) =
                    self.break_protruding_token(&token, current, state, true, true)
                && strictly_broken.penalty <= broken.penalty
            {
                strict = true;
                broken = strictly_broken;
            }
            if !dry_run {
                self.break_protruding_token(&token, current, state, false, strict);
            }
            penalty = broken.penalty;
            Self::apply_broken_token(&token, current, state, &broken);
        }
        let column_limit = self.get_column_limit(state);
        if state.column > column_limit {
            penalty = penalty.wrapping_add(
                self.style
                    .penalty_excess_character
                    .wrapping_mul(state.column - column_limit),
            );
        }
        penalty
    }

    fn raw_string_style(
        &self,
        current: Tok<'a>,
        state: &LineState<'a>,
    ) -> Option<(&'a str, FormatStyle)> {
        if self.style.raw_string_formats.is_empty() || !current.is_string_literal() {
            return None;
        }
        let delimiter = raw_string_delimiter(current.text.get())?;
        let styles = self
            .raw_string_styles
            .get_or_init(|| RawStringStyles::new(self.style));
        let mut found = styles.for_delimiter(delimiter);
        if found.is_none() && delimiter.is_empty() {
            found = styles.for_enclosing_function(enclosing_function_name(current));
        }
        let mut style = found?.clone();
        style.column_limit = self.get_column_limit(state);
        Some((delimiter, style))
    }

    fn create_breakable_token(
        &self,
        current: Tok<'a>,
        state: &LineState<'a>,
        allow_break: bool,
    ) -> Option<BreakableToken<'a, 's>> {
        let style = self.style;
        let line = state.line;
        let start_column = state.column.wrapping_sub(current.column_width.get());
        if current.is_string_literal() {
            if !style.break_string_literals
                || !allow_break
                || line.is(LineType::PreprocessorDirective)
                || current.is_unterminated_literal.get()
                || state.top().is_inside_objc_array_literal
                || current.is_quoted.get()
                || is_pragma_argument(current)
            {
                return None;
            }
            let text = current.text.get();
            let unbreakable_tail_length = if self.can_break(state) {
                0
            } else {
                current.unbreakable_tail_length.get()
            };
            let simple_prefix = if text.ends_with('"') {
                STRING_PREFIXES
                    .iter()
                    .find(|prefix| text.starts_with(**prefix))
            } else {
                None
            };
            let (prefix, postfix) = if let Some(prefix) = simple_prefix {
                (*prefix, "\"")
            } else if text.starts_with("_T(\"") && text.ends_with("\")") {
                ("_T(\"", "\")")
            } else {
                return None;
            };
            return Some(BreakableToken::StringLiteral(BreakableStringLiteral::new(
                current,
                start_column,
                prefix,
                postfix,
                unbreakable_tail_length,
                line.in_pp_directive.get(),
                style,
            )));
        }
        if current.is(TT::BlockComment) {
            if style.reflow_comments == ReflowCommentsStyle::Never || switches_formatting(current) {
                return None;
            }
            return Some(BreakableToken::BlockComment(BreakableBlockComment::new(
                current,
                start_column,
                current.original_column.get(),
                current.prev().is_none(),
                line.in_pp_directive.get(),
                style,
                self.whitespaces.use_crlf(),
            )));
        }
        if current.is(TT::LineComment) && current.prev().is_none_or_not(TT::ImplicitStringLiteral) {
            if style.reflow_comments == ReflowCommentsStyle::Never
                || switches_formatting(current)
                || matches_comment_pragma(current, self.comment_pragmas())
            {
                return None;
            }
            let mut comment = Some(current);
            while let Some(tok) = comment
                && tok.is(TT::LineComment)
            {
                if !tok.text.get().starts_with("//") && !tok.text.get().starts_with('#') {
                    return None;
                }
                comment = tok.nxt();
            }
            return Some(BreakableToken::LineCommentSection(
                BreakableLineCommentSection::new(current, start_column, style),
            ));
        }
        None
    }

    fn apply_broken_token(
        token: &BreakableToken<'a, 's>,
        current: Tok<'a>,
        state: &mut LineState<'a>,
        broken: &BrokenToken,
    ) {
        let start_column = state.column.wrapping_sub(current.column_width.get());
        state.column = broken.column;
        if broken.break_inserted {
            if current.is_not(TT::LineComment) {
                break_before_parameter_on_all_levels(state);
            }
            if current.is(TT::BlockComment) {
                state.no_continuation = true;
            }
            state.top_mut().last_space = start_column;
        }
        token.update_next_token(state);
    }

    fn break_protruding_token(
        &self,
        token: &BreakableToken<'a, 's>,
        current: Tok<'a>,
        state: &LineState<'a>,
        dry_run: bool,
        strict: bool,
    ) -> Option<BrokenToken> {
        let style = self.style;
        let mut column_limit = if current.is(TT::LineComment) {
            style.column_limit
        } else {
            self.get_column_limit(state)
        };
        if column_limit == 0 {
            column_limit = u32::MAX;
        }
        if current.unbreakable_tail_length.get() >= column_limit {
            return None;
        }
        let new_break_penalty = if current.is_string_literal() {
            style.penalty_break_string
        } else {
            style.penalty_break_comment
        };
        let excess_penalty = |columns: u32| {
            columns
                .wrapping_sub(column_limit)
                .wrapping_mul(style.penalty_excess_character)
        };
        let comment_pragmas = self.comment_pragmas();
        let whitespaces = self.whitespaces;
        let mut exceeded = false;
        let mut break_inserted = false;
        let mut reflow = false;
        let mut tail_offset = 0_u32;
        let mut content_start_column = token.content_start_column(0, false);
        let mut remaining_token_columns =
            token.remaining_length(0, tail_offset, content_start_column);
        if !dry_run {
            token.adapt_start_of_line(0, whitespaces);
        }

        let mut penalty = 0_u32;
        let end_index = token.line_count();
        for line_index in 0..end_index {
            let mut new_break_before = false;
            let mut try_reflow = reflow;
            while content_start_column.wrapping_add(remaining_token_columns) > column_limit {
                if is_late() {
                    return None;
                }
                let Some(split) = token.split(
                    line_index,
                    tail_offset,
                    column_limit,
                    content_start_column,
                    comment_pragmas,
                ) else {
                    if line_index < end_index - 1 {
                        penalty = penalty.wrapping_add(excess_penalty(
                            content_start_column.wrapping_add(remaining_token_columns),
                        ));
                    }
                    break;
                };

                if token.supports_reflow() {
                    let to_split_columns = token.range_length(
                        line_index,
                        tail_offset,
                        split.offset,
                        content_start_column,
                    );
                    let next_split = token.split(
                        line_index,
                        tail_offset.wrapping_add(split.end()),
                        column_limit,
                        content_start_column
                            .wrapping_add(to_split_columns)
                            .wrapping_add(1),
                        comment_pragmas,
                    );
                    let to_next_split_columns = match next_split {
                        None => {
                            token.remaining_length(line_index, tail_offset, content_start_column)
                        }
                        Some(next_split) => token.range_length(
                            line_index,
                            tail_offset,
                            split.end().wrapping_add(next_split.offset),
                            content_start_column,
                        ),
                    };
                    let columns = content_start_column
                        .wrapping_add(split.length_after_compression(to_next_split_columns));
                    let mut continue_on_line = columns <= column_limit;
                    let mut excess_characters_penalty = 0;
                    if !continue_on_line && !strict {
                        excess_characters_penalty = excess_penalty(columns);
                        if excess_characters_penalty < new_break_penalty {
                            exceeded = true;
                            continue_on_line = true;
                        }
                    }
                    if continue_on_line {
                        try_reflow = true;
                        if !dry_run {
                            token.compress_whitespace(line_index, tail_offset, split, whitespaces);
                        }
                        content_start_column = content_start_column
                            .wrapping_add(to_split_columns)
                            .wrapping_add(1);
                        penalty = penalty.wrapping_add(excess_characters_penalty);
                        tail_offset = tail_offset.wrapping_add(split.end());
                        remaining_token_columns =
                            token.remaining_length(line_index, tail_offset, content_start_column);
                        continue;
                    }
                }

                content_start_column = token.content_start_column(line_index, true);
                let new_remaining_token_columns = token.remaining_length(
                    line_index,
                    tail_offset.wrapping_add(split.end()),
                    content_start_column,
                );
                if new_remaining_token_columns >= remaining_token_columns {
                    break;
                }
                if !dry_run {
                    token.insert_break(line_index, tail_offset, split, whitespaces);
                }
                penalty = penalty.wrapping_add(new_break_penalty);
                tail_offset = tail_offset.wrapping_add(split.end());
                remaining_token_columns = new_remaining_token_columns;
                break_inserted = true;
                new_break_before = true;
            }

            let next_line_index = line_index + 1;
            if next_line_index == end_index {
                continue;
            }
            try_reflow |= new_break_before;
            if try_reflow {
                reflow = false;
                content_start_column = content_start_column
                    .wrapping_add(remaining_token_columns)
                    .wrapping_add(1);
                if let Some(split) = token.reflow_split(next_line_index, comment_pragmas) {
                    tail_offset = split.end();
                    remaining_token_columns =
                        token.remaining_length(next_line_index, tail_offset, content_start_column);
                    reflow = true;
                    if content_start_column.wrapping_add(remaining_token_columns) > column_limit {
                        match token.split(
                            next_line_index,
                            tail_offset,
                            column_limit,
                            content_start_column,
                            comment_pragmas,
                        ) {
                            None => reflow = false,
                            Some(split) => {
                                let columns =
                                    content_start_column.wrapping_add(token.range_length(
                                        next_line_index,
                                        tail_offset,
                                        split.offset,
                                        content_start_column,
                                    ));
                                if columns > column_limit
                                    && new_break_penalty < excess_penalty(columns)
                                {
                                    reflow = false;
                                }
                            }
                        }
                    }
                }
            }
            if reflow {
                if new_break_before {
                    penalty = penalty.wrapping_sub(new_break_penalty);
                }
                if !dry_run {
                    token.reflow(next_line_index, whitespaces);
                }
            } else {
                tail_offset = 0;
                content_start_column = token.content_start_column(next_line_index, false);
                remaining_token_columns =
                    token.remaining_length(next_line_index, tail_offset, content_start_column);
                if !dry_run {
                    token.adapt_start_of_line(next_line_index, whitespaces);
                }
            }
        }

        Some(BrokenToken {
            penalty,
            exceeded,
            column: content_start_column
                .wrapping_add(remaining_token_columns)
                .wrapping_sub(current.unbreakable_tail_length.get()),
            break_inserted,
        })
    }

    pub const fn get_column_limit(&self, state: &LineState<'a>) -> u32 {
        let reserved = if state.line.in_pp_directive.get() {
            2
        } else {
            0
        };
        self.style.column_limit.wrapping_sub(reserved)
    }

    fn next_is_multiline_string(&self, state: &LineState<'a>) -> bool {
        let style = self.style;
        let Some(current) = state.next_token else {
            return false;
        };
        if !current.is_string_literal() || current.is(TT::ImplicitStringLiteral) {
            return false;
        }
        if current.text.get().starts_with("R\"") {
            return false;
        }
        if current.is_multiline.get() {
            return true;
        }
        if current
            .next_non_comment()
            .is_some_and(FormatToken::is_string_literal)
        {
            return true;
        }
        style.column_limit != 0
            && style.break_string_literals
            && state
                .column
                .wrapping_add(current.column_width.get())
                .wrapping_add(current.unbreakable_tail_length.get())
                > style.column_limit
    }
}

fn is_pragma_argument(literal: Tok<'_>) -> bool {
    literal.prev().is_some_and(|paren| {
        paren.is(Kind::LParen)
            && paren
                .prev()
                .is_some_and(|name| name.text.get() == "_Pragma")
    })
}
