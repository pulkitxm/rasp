/*! Levels, braces and blocks, ported from `clang/lib/Format/UnwrappedLineParser.cpp` of LLVM
23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::annotator::TokenAnnotator;
use crate::budget::is_too_deep_to_parse;
use crate::kinds::{Kind, Pp, TT};
use crate::line::{AnnotatedLine, UnwrappedLine};
use crate::style::{BraceBreakingStyle, FormatStyle, LanguageKind, ShortRecordStyle};
use crate::token::is_a_declaration_with_a_scope;
use crate::token::{BlockKind, FormatToken, OptTok, Tok};
use crate::token_passes::starts_with_a_macro;

use super::statements::Attributes;
use super::{IfStmtKind, UnwrappedLineParser};

#[derive(Default)]
struct LevelState<'a> {
    if_l_brace: Option<Tok<'a>>,
    has_do_while: bool,
    has_label: bool,
    statement_count: u32,
}

struct BraceEntry<'a> {
    tok: Tok<'a>,
    previous: Option<Tok<'a>>,
}

struct RemovableBlock<'a> {
    l_brace: Tok<'a>,
    index: usize,
    initial_level: u32,
    followed_by_comment: bool,
    keep_braces: bool,
    if_l_brace: Option<Tok<'a>>,
}

impl<'a> UnwrappedLineParser<'a, '_> {
    fn preceded_by_comment_or_pp_directive(&self) -> bool {
        if self.lines.last().is_some_and(|line| line.in_pp_directive) {
            return true;
        }
        self.tokens.previous_token().is_some_and(|previous| {
            previous.is(Kind::Comment)
                && (previous.is_multiline.get() || previous.newlines_before.get() > 0)
        })
    }

    pub(super) fn parse_level(
        &mut self,
        opening_brace: Option<Tok<'a>>,
        mut if_kind: Option<&mut IfStmtKind>,
        if_left_brace: Option<&mut Option<Tok<'a>>>,
    ) -> bool {
        if is_too_deep_to_parse() {
            self.next_token();
            return false;
        }
        let in_requires_expression = opening_brace.is(TT::RequiresExpressionLBrace);
        let is_preceded_by_comment_or_pp_directive =
            !self.style.remove_braces_llvm || self.preceded_by_comment_or_pp_directive();
        let mut state = LevelState::default();
        let mut switch_label_encountered = false;

        loop {
            let tok = self.format_tok;
            if tok.is_attribute() {
                self.next_token();
                if self.format_tok.is(Kind::LParen) {
                    self.parse_parens(TT::Unknown, false);
                }
                if self.eof() {
                    return false;
                }
                continue;
            }
            let kind = if tok.is(TT::MacroBlockBegin) {
                Kind::LBrace
            } else if tok.is(TT::MacroBlockEnd) {
                Kind::RBrace
            } else {
                tok.kind.get()
            };
            match kind {
                Kind::Comment => {
                    self.next_token();
                    self.add_unwrapped_line();
                }
                Kind::LBrace => {
                    self.parse_level_l_brace(
                        opening_brace,
                        in_requires_expression,
                        if_kind.as_deref_mut(),
                        &mut state,
                    );
                }
                Kind::RBrace => {
                    if let Some(opening_brace) = opening_brace {
                        if !self.style.remove_braces_llvm
                            || self.line.in_pp_directive
                            || opening_brace
                                .is_none_of((TT::ControlStatementLBrace, TT::ElseLBrace))
                        {
                            return false;
                        }
                        if self.format_tok.is_not(Kind::RBrace)
                            || state.statement_count != 1
                            || state.has_label
                            || state.has_do_while
                            || is_preceded_by_comment_or_pp_directive
                            || self.preceded_by_comment_or_pp_directive()
                        {
                            return false;
                        }
                        let next = self.tokens.peek_next_token();
                        if next.is(Kind::Comment) && next.newlines_before.get() == 0 {
                            return false;
                        }
                        if let Some(if_left_brace) = if_left_brace {
                            *if_left_brace = state.if_l_brace;
                        }
                        return true;
                    }
                    self.next_token();
                    self.add_unwrapped_line();
                }
                Kind::KwDefault if !self.is_case_default() => self.parse_statement(),
                Kind::KwDefault | Kind::KwCase => {
                    if self.style.language == LanguageKind::Proto {
                        self.parse_level_default(opening_brace, if_kind.as_deref_mut(), &mut state);
                    } else {
                        if !switch_label_encountered
                            && (self.style.indent_case_labels
                                || (self.line.in_pp_directive && self.line.level == 1))
                        {
                            self.increase_level();
                        }
                        switch_label_encountered = true;
                        self.parse_statement();
                    }
                }
                Kind::LSquare if self.handle_cpp_attributes() => {}
                _ => self.parse_level_default(opening_brace, if_kind.as_deref_mut(), &mut state),
            }
            if self.eof() {
                return false;
            }
        }
    }

    fn is_case_default(&mut self) -> bool {
        let stored_position = self.tokens.position();
        let next = self.tokens.next_non_comment();
        self.format_tok = self.tokens.set_position(stored_position);
        next.is_one_of((Kind::Colon, Kind::Arrow))
    }

    fn parse_level_l_brace(
        &mut self,
        opening_brace: Option<Tok<'a>>,
        in_requires_expression: bool,
        if_kind: Option<&mut IfStmtKind>,
        state: &mut LevelState<'a>,
    ) {
        let tok = self.format_tok;
        if in_requires_expression {
            tok.set_finalized_type(TT::CompoundRequirementLBrace);
        } else if tok
            .prev()
            .is_some_and(|previous| previous.closes_requires_clause.get())
        {
            self.parse_level_default(opening_brace, if_kind, state);
            return;
        }
        if !in_requires_expression && tok.is_not(TT::MacroBlockBegin) {
            if self.try_to_parse_braced_list() {
                state.statement_count = state.statement_count.wrapping_add(1);
                return;
            }
            self.format_tok.set_finalized_type(TT::BlockLBrace);
        }
        let swallowed = self.swallowed_semicolons;
        self.parse_plain_block();
        self.count_statement(state, swallowed);
        self.add_unwrapped_line();
    }

    fn parse_level_default(
        &mut self,
        opening_brace: Option<Tok<'a>>,
        if_kind: Option<&mut IfStmtKind>,
        state: &mut LevelState<'a>,
    ) {
        let swallowed = self.swallowed_semicolons;
        self.parse_structural_element(
            opening_brace,
            if_kind,
            Some(&mut state.if_l_brace),
            Some(&mut state.has_do_while),
            Some(&mut state.has_label),
        );
        self.count_statement(state, swallowed);
    }

    fn count_statement(&self, state: &mut LevelState<'a>, swallowed: u32) {
        let semicolons = self.swallowed_semicolons.wrapping_sub(swallowed);
        state.statement_count = state
            .statement_count
            .wrapping_add(semicolons.saturating_add(1));
    }

    pub(super) fn calculate_brace_types(&mut self, expect_class_body: bool) {
        let stored_position = self.tokens.position();
        let format_tok = self.format_tok;
        let mut tok = format_tok;
        let mut previous = tok.prev();
        let mut l_brace_stack: Vec<BraceEntry<'a>> = Vec::new();

        loop {
            let mut next = self.tokens.next_non_comment();

            if !self.line.in_macro_body {
                while next.is(Kind::Hash) {
                    next = self.tokens.next_token();
                    if next.is_one_of((Pp::None, Pp::Define)) {
                        break;
                    }
                    loop {
                        next = self.tokens.next_token();
                        if next.has_unescaped_newline.get() || next.is(Kind::Eof) {
                            break;
                        }
                    }
                    while next.is(Kind::Comment) {
                        next = self.tokens.next_token();
                    }
                }
            }

            match tok.kind.get() {
                Kind::LBrace => {
                    tok.block_kind.set(BlockKind::Unknown);
                    l_brace_stack.push(BraceEntry { tok, previous });
                }
                Kind::RBrace => {
                    let depth = l_brace_stack.len();
                    if let Some(entry) = l_brace_stack.pop()
                        && entry.tok.is(BlockKind::Unknown)
                    {
                        let l_brace = entry.tok;
                        let mut probably_braced_list = false;
                        if self.style.language == LanguageKind::Proto {
                            probably_braced_list = next.is_one_of((Kind::Comma, Kind::RSquare));
                        } else if l_brace.is_not(TT::EnumLBrace) {
                            let next_is_objc_method = next.is_one_of((Kind::Plus, Kind::Minus))
                                && next.original_column.get() == 0;
                            probably_braced_list = l_brace.is(TT::BracedListLBrace)
                                || (self.is_cpp
                                    && (previous
                                        .is_some_and(|previous| previous.kind.get().is_literal())
                                        || next.is_one_of((Kind::LParen, Kind::Arrow))))
                                || next.is_one_of((
                                    Kind::Comma,
                                    Kind::Period,
                                    Kind::Colon,
                                    Kind::RParen,
                                    Kind::RSquare,
                                    Kind::Ellipsis,
                                ))
                                || (next.is(Kind::LBrace)
                                    && entry.previous.is((Kind::Identifier, Kind::Greater)))
                                || (next.is(Kind::Identifier)
                                    && previous.is_none_or_not((
                                        Kind::Semi,
                                        Kind::RBrace,
                                        Kind::LBrace,
                                    )))
                                || (next.is(Kind::Semi) && (!expect_class_body || depth != 1))
                                || (next.is_binary_operator() && !next_is_objc_method);

                            if next.is(Kind::LSquare) {
                                next = self.tokens.next_token();
                                probably_braced_list = next.is_not(Kind::LSquare);
                            }

                            if self.is_cpp
                                && self.line.in_macro_body
                                && !previous.is_tok(format_tok)
                                && format_tok.prev().is_none()
                                && next.is(Kind::Eof)
                                && previous.is_none_or_not((
                                    Kind::Semi,
                                    BlockKind::Block,
                                    Kind::Colon,
                                ))
                            {
                                probably_braced_list = true;
                            }
                        }
                        let block_kind = if probably_braced_list {
                            BlockKind::BracedInit
                        } else {
                            BlockKind::Block
                        };
                        tok.block_kind.set(block_kind);
                        l_brace.block_kind.set(block_kind);
                    }
                }
                Kind::Identifier if tok.is_not(TT::StatementMacro) => {}
                Kind::Identifier
                | Kind::At
                | Kind::Semi
                | Kind::KwIf
                | Kind::KwWhile
                | Kind::KwFor
                | Kind::KwSwitch
                | Kind::KwTry
                | Kind::KwUuTry => {
                    if let Some(entry) = l_brace_stack.last()
                        && entry.tok.is(BlockKind::Unknown)
                    {
                        entry.tok.block_kind.set(BlockKind::Block);
                    }
                }
                _ => {}
            }

            previous = Some(tok);
            tok = next;
            if tok.is(Kind::Eof) || l_brace_stack.is_empty() {
                break;
            }
        }

        for entry in &l_brace_stack {
            if entry.tok.is(BlockKind::Unknown) {
                entry.tok.block_kind.set(BlockKind::Block);
            }
        }

        self.format_tok = self.tokens.set_position(stored_position);
    }

    pub(super) fn set_previous_r_brace_type(&self, tt: TT) {
        if let Some(previous) = self.format_tok.previous_non_comment()
            && previous.is(Kind::RBrace)
        {
            previous.set_finalized_type(tt);
        }
    }

    fn compute_pp_hash(&self) -> u64 {
        let mut hash = 0u64;
        let mut combine = |value: u64| {
            hash ^= value
                .wrapping_add(0x9e37_79b9)
                .wrapping_add(hash << 6)
                .wrapping_add(hash >> 2);
        };
        for branch in &self.pp_stack {
            combine(branch.kind as u64);
            combine(branch.line as u64);
        }
        hash
    }

    fn might_fit_on_one_line(
        &self,
        parsed_line: &UnwrappedLine<'a>,
        opening_brace: Option<Tok<'a>>,
    ) -> bool {
        let column_limit = self.style.column_limit;
        if column_limit == 0 {
            return true;
        }
        let Some(last) = parsed_line.tokens.last() else {
            return true;
        };

        let saved_tokens: Vec<FormatToken<'a>> = parsed_line
            .tokens
            .iter()
            .map(|node| {
                let saved = FormatToken::default();
                saved.copy_from(node.tok);
                saved
            })
            .collect();

        let line = AnnotatedLine::new(self.arenas, parsed_line);
        let mut annotator = TokenAnnotator::new(self.style);
        annotator.annotate(line);
        annotator.calculate_formatting_information(line);

        let mut length = last.tok.total_length.get();
        if let Some(opening_brace) = opening_brace {
            if opening_brace.prev().is_some_and(|previous| {
                previous.total_length.get().wrapping_add(column_limit)
                    == opening_brace.total_length.get()
            }) {
                length = length.wrapping_sub(column_limit);
            }
            length = length.wrapping_sub(text_size(opening_brace) + 1);
        }

        if line.first.is(Kind::RBrace) {
            length = length.wrapping_sub(text_size(line.first) + 1);
        }

        for (node, saved) in parsed_line.tokens.iter().zip(&saved_tokens) {
            node.tok.copy_from(saved);
        }

        let level = line.level.get();
        line.release();

        level
            .wrapping_mul(self.style.indent_width)
            .wrapping_add(length)
            <= column_limit
    }

    pub(super) fn parse_plain_block(&mut self) {
        self.parse_block(false, 1, true, true, None, false);
    }

    pub(super) fn parse_block(
        &mut self,
        must_be_declaration: bool,
        add_levels: u32,
        munch_semi: bool,
        keep_braces: bool,
        if_kind: Option<&mut IfStmtKind>,
        unindent_whitesmiths_braces: bool,
    ) -> Option<Tok<'a>> {
        let tok = self.format_tok;
        let followed_by_comment = self.tokens.peek_next_token().is(Kind::Comment);
        let index = self.current_lines().len();
        let body = self.tokens.position() + 1;
        let macro_block = tok.is(TT::MacroBlockBegin);
        tok.block_kind.set(BlockKind::Block);

        let is_whitesmiths = self.style.break_before_braces == BraceBreakingStyle::Whitesmiths;
        if add_levels > 0 && is_whitesmiths {
            self.increase_level();
        }

        let pp_start_hash = self.compute_pp_hash();
        let initial_level = self.line.level;
        self.next_token_with_level(add_levels.cast_signed());

        if self.line.level > 300 {
            return None;
        }

        if macro_block && self.format_tok.is(Kind::LParen) {
            self.parse_parens(TT::Unknown, false);
        }

        let directive_count = if self.parsing_pp_directive() {
            0
        } else {
            self.preprocessor_directives.len()
        };
        self.add_unwrapped_line();
        let opening_line_index = self.current_lines().len().checked_sub(1 + directive_count);

        if unindent_whitesmiths_braces {
            self.decrease_level();
        }

        self.enter_declaration_scope(must_be_declaration);

        if add_levels > 0 {
            self.line.level = self
                .line
                .level
                .wrapping_add(add_levels - u32::from(is_whitesmiths));
        }

        let mut if_l_brace = None;
        let swallowed = self.swallowed_semicolons;
        let simple_block = self.parse_level(Some(tok), if_kind, Some(&mut if_l_brace));
        self.swallowed_semicolons = swallowed;

        if self.eof() {
            self.leave_declaration_scope();
            return if_l_brace;
        }

        let is_closed = if macro_block {
            self.format_tok.is(TT::MacroBlockEnd)
        } else {
            self.format_tok.is(Kind::RBrace)
        };
        if !is_closed {
            self.line.level = initial_level;
            self.format_tok.block_kind.set(BlockKind::Block);
            self.leave_declaration_scope();
            return if_l_brace;
        }

        if self.format_tok.is(Kind::RBrace) {
            self.format_tok.block_kind.set(BlockKind::Block);
            if tok.is(TT::NamespaceLBrace) {
                self.format_tok.set_finalized_type(TT::NamespaceRBrace);
            }
        }

        let is_function_r_brace = self.format_tok.is(Kind::RBrace)
            && tok.is(TT::FunctionLBrace)
            && !self.follows_a_directive(body - 1)
            && !starts_with_a_macro(
                tok.prev().or_else(|| self.last_code_token(body - 1)),
                |name| self.defined_macros.contains(name),
            );

        if simple_block
            && !self.tokens.peek_next_token().is(Kind::Semi)
            && !self.belongs_to_its_braces(body)
            && !self.follows_a_directive(body - 1)
            && !self
                .statements
                .may_be_several(&(body..self.tokens.position() + 1))
            && self.can_remove_braces(&RemovableBlock {
                l_brace: tok,
                index,
                initial_level,
                followed_by_comment,
                keep_braces,
                if_l_brace,
            })
        {
            tok.matching_paren.set(Some(self.format_tok));
            self.format_tok.matching_paren.set(Some(tok));
        }

        let pp_end_hash = self.compute_pp_hash();

        self.next_token_with_level(add_levels.cast_signed().wrapping_neg());

        if self.style.remove_semicolon && is_function_r_brace {
            while self.format_tok.is(Kind::Semi)
                && !self.follows_a_directive(self.tokens.position())
            {
                self.format_tok.optional.set(true);
                self.next_token();
            }
        }

        if macro_block && self.format_tok.is(Kind::LParen) {
            self.parse_parens(TT::Unknown, false);
        }

        self.line.level = initial_level;

        if self.format_tok.is(Kind::KwNoexcept) {
            self.next_token();
        }

        if self.format_tok.is(Kind::Arrow) {
            self.next_token();
            self.parse_statement();
        }

        if munch_semi && self.format_tok.is(Kind::Semi) {
            self.swallowed_semicolons = self.swallowed_semicolons.wrapping_add(1);
            self.next_token();
        }

        if pp_start_hash == pp_end_hash {
            self.line.matching_opening_block_line_index = opening_line_index;
            if let Some(opening_line_index) = opening_line_index {
                let closing_line_index = self.current_lines().len().checked_sub(1);
                if let Some(opening_line) = self.current_lines_mut().get_mut(opening_line_index) {
                    opening_line.matching_closing_block_line_index = closing_line_index;
                }
            }
        }

        self.leave_declaration_scope();
        if_l_brace
    }

    fn belongs_to_its_braces(&self, body: usize) -> bool {
        if self.is_at_an_attribute(body) {
            return true;
        }
        match self.attributes_before(body - 1) {
            Attributes::Others => true,
            Attributes::Hints => is_a_declaration_with_a_scope(self.codes_of_a_body(body)),
            Attributes::None => self.style.may_be_c && self.declares_a_name(body),
        }
    }

    fn last_code_token(&self, before: usize) -> Option<Tok<'a>> {
        let tokens = self.all_tokens.get(..before)?;
        let last = tokens.iter().rev().find(|tok| tok.is_not(Kind::Comment));
        last.copied()
    }

    fn can_remove_braces(&self, block: &RemovableBlock<'a>) -> bool {
        let tok = block.l_brace;
        let wrapped_opening_brace = tok.prev().is_none();
        if wrapped_opening_brace && block.followed_by_comment {
            return false;
        }
        let has_required_if_braces = block
            .if_l_brace
            .is_some_and(|if_l_brace| !if_l_brace.optional.get());
        if block.keep_braces && !has_required_if_braces {
            return false;
        }
        if tok.is_not(TT::ElseLBrace) || !has_required_if_braces {
            if self
                .last_code_token(self.tokens.position())
                .is_some_and(|previous| previous.is(Kind::RBrace) && !previous.optional.get())
            {
                return false;
            }
        }
        let lines = self.current_lines();
        if let Some(last_line) = lines.last()
            && last_line.level == block.initial_level.wrapping_add(1)
            && !self.might_fit_on_one_line(last_line, None)
        {
            return false;
        }
        if tok.is(TT::ElseLBrace) {
            return true;
        }
        let (index, opening_brace) = if wrapped_opening_brace {
            (block.index.checked_sub(1), None)
        } else {
            (Some(block.index), Some(tok))
        };
        index
            .and_then(|index| lines.get(index))
            .is_some_and(|line| self.might_fit_on_one_line(line, opening_brace))
    }

    pub(super) fn parse_child_block(&mut self) {
        let opening_brace = self.format_tok;
        opening_brace.block_kind.set(BlockKind::Block);
        self.next_token();
        let state = self.enter_line_state(false);
        self.enter_declaration_scope(false);
        self.increase_level();
        let swallowed = self.swallowed_semicolons;
        self.parse_level(Some(opening_brace), None, None);
        self.swallowed_semicolons = swallowed;
        self.flush_comments(self.is_on_new_line(self.format_tok));
        self.decrease_level();
        self.leave_declaration_scope();
        self.leave_line_state(state);
        self.next_token();
    }
}

fn text_size(tok: &FormatToken<'_>) -> u32 {
    u32::try_from(tok.text.get().len()).unwrap_or(0)
}

pub(super) fn should_break_before_brace(
    style: &FormatStyle,
    initial_token: &FormatToken<'_>,
    is_empty_block: bool,
) -> bool {
    let kind = if initial_token.is(TT::NamespaceMacro) {
        Kind::KwNamespace
    } else {
        initial_token.kind.get()
    };
    let wrapping = &style.brace_wrapping;
    let wrap_record_allowed = !is_empty_block
        || style.allow_short_record_on_a_single_line < ShortRecordStyle::Empty
        || wrapping.split_empty_record;
    match kind {
        Kind::KwNamespace => wrapping.after_namespace,
        Kind::KwClass => wrapping.after_class && wrap_record_allowed,
        Kind::KwUnion => wrapping.after_union && wrap_record_allowed,
        Kind::KwStruct => wrapping.after_struct && wrap_record_allowed,
        Kind::KwEnum => wrapping.after_enum,
        _ => false,
    }
}
