/*! Reading of tokens, comments and macro calls and the output of lines, ported from
`clang/lib/Format/UnwrappedLineParser.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::mem;

use rustc_hash::FxHashSet;

use crate::budget::is_too_deep_to_parse;
use crate::kinds::{Kind, Pp, TT};
use crate::line::{UnwrappedLine, UnwrappedLineNode};
use crate::macro_reconstructor::{MacroCallReconstructor, token_key};
use crate::style::{BraceBreakingStyle, PPDirectiveIndentStyle, ReflowCommentsStyle};
use crate::token::{FormatToken, MacroRole, Tok, continues_line_comment};

use super::{BranchKind, IncludeGuardState, Target, UnwrappedLineParser, include_guard_state};

const MAX_EXPANSION_DEPTH: usize = 64;
const MAX_MACRO_WORK: usize = 1_000_000;

fn definition_call(tok: Tok<'_>) -> Option<Tok<'_>> {
    tok.macro_ctx
        .borrow()
        .as_ref()
        .filter(|ctx| ctx.role == MacroRole::Hidden)
        .and_then(|ctx| ctx.expanded_from.first().copied())
}

fn expansion_depth(tok: Tok<'_>) -> usize {
    std::iter::successors(definition_call(tok), |call| definition_call(call))
        .take(MAX_EXPANSION_DEPTH)
        .count()
}

fn contains_expansion(line: &UnwrappedLine<'_>) -> bool {
    line.tokens.iter().any(|node| {
        node.tok.macro_ctx.borrow().is_some() || node.children.iter().any(contains_expansion)
    })
}

fn push_tokens<'a>(nodes: &[UnwrappedLineNode<'a>], into: &mut Vec<Tok<'a>>) {
    for node in nodes {
        into.push(node.tok);
        for child in &node.children {
            push_tokens(&child.tokens, into);
        }
    }
}

const fn is_first_non_comment_on_line(
    first_non_comment_on_line: bool,
    tok: &FormatToken<'_>,
    previous_was_comment: bool,
) -> bool {
    (previous_was_comment && first_non_comment_on_line)
        || tok.has_unescaped_newline.get()
        || tok.is_first.get()
}

#[derive(Clone, Copy)]
pub(super) struct CommentColumn<'a> {
    first: Tok<'a>,
    last: Tok<'a>,
    min: Tok<'a>,
    count: usize,
    is_settled: bool,
}

const MOST_COPIED_TOKENS: usize = 256;

#[derive(Clone, Copy)]
struct Place {
    position: usize,
    directives: usize,
}

impl<'a> UnwrappedLineParser<'a, '_> {
    pub(super) fn add_unwrapped_line(&mut self) {
        self.finish_line(false);
    }

    pub(super) fn add_unwrapped_line_keeping_level(&mut self) {
        self.finish_line(true);
    }

    fn take_line(&mut self) -> UnwrappedLine<'a> {
        let count = self.line.tokens.len();
        let tokens = if count > MOST_COPIED_TOKENS {
            mem::take(&mut self.line.tokens)
        } else {
            let mut tokens = Vec::with_capacity(count);
            tokens.append(&mut self.line.tokens);
            tokens
        };
        let mut line = self.line.clone();
        line.tokens = tokens;
        line
    }

    fn finish_line(&mut self, keep_level: bool) {
        if self.line.tokens.is_empty() {
            return;
        }
        if self.has_repeated_tokens {
            remove_repeated_tokens(&mut self.line, &mut FxHashSet::default());
        }
        let closes_whitesmiths_block = self.line.matching_opening_block_line_index.is_some()
            && self.style.break_before_braces == BraceBreakingStyle::Whitesmiths;

        if !self.parsing_pp_directive()
            && !self.in_expansion
            && !self.unexpanded.is_empty()
            && contains_expansion(&self.line)
        {
            self.finish_expanded_line();
        } else {
            let line = self.take_line();
            self.current_lines_mut().push(line);
        }
        self.line.matching_opening_block_line_index = None;
        self.line.first_start_column = 0;
        self.line.is_continuation = false;
        self.line.seen_decltype_auto = false;
        self.line.is_module_or_import_decl = false;

        if closes_whitesmiths_block && !keep_level {
            self.decrease_level();
        }
        if self.target == Target::Lines && !self.preprocessor_directives.is_empty() {
            self.lines.append(&mut self.preprocessor_directives);
        }
        self.format_tok.previous.set(None);
    }

    fn finish_expanded_line(&mut self) {
        let line = self.take_line();
        let mut reconstruct = self
            .reconstruct
            .take()
            .unwrap_or_else(|| MacroCallReconstructor::new(line.level));
        reconstruct.add_line(&line, &self.unexpanded);
        self.current_expanded_lines.push(line);
        if !reconstruct.finished() {
            self.reconstruct = Some(reconstruct);
            return;
        }
        let mut reconstructed = reconstruct.take_result();
        if self.has_repeated_tokens {
            remove_repeated_tokens(&mut reconstructed, &mut FxHashSet::default());
        }
        let mut expanded = mem::take(&mut self.current_expanded_lines);
        match reconstructed.tokens.first() {
            Some(first) => {
                self.expanded_lines.insert(token_key(first.tok), expanded);
                self.lines.push(reconstructed);
            }
            None => self.lines.append(&mut expanded),
        }
    }

    pub(super) fn is_on_new_line(&self, tok: &FormatToken<'a>) -> bool {
        (self.line.in_pp_directive || tok.has_unescaped_newline.get())
            && tok.newlines_before.get() > 0
    }

    fn continues_line_comment_section(&self, tok: Tok<'a>) -> bool {
        let nodes = &self.line.tokens;
        let (Some(first), Some(last)) = (nodes.first(), nodes.last()) else {
            return false;
        };
        if self.style.reflow_comments != ReflowCommentsStyle::Always
            || !tok.is_line_comment()
            || !last.tok.is_line_comment()
        {
            return false;
        }

        let text = tok.text.get();
        let content = text
            .strip_prefix("//")
            .or_else(|| text.strip_prefix("/*"))
            .unwrap_or(text);
        if self.comment_pragmas.is_match(content) {
            return false;
        }

        let known = self.comment_column.get().filter(|known| {
            known.first.same(first.tok)
                && known
                    .count
                    .checked_sub(1)
                    .and_then(|index| nodes.get(index))
                    .is_some_and(|node| node.tok.same(known.last))
        });
        let mut column = known.unwrap_or(CommentColumn {
            first: first.tok,
            last: first.tok,
            min: first.tok,
            count: 0,
            is_settled: false,
        });
        for node in nodes.get(column.count..).unwrap_or_default() {
            if column.is_settled {
                break;
            }
            if column.count > 0 && column.last.is(Kind::LBrace) && node.tok.is_line_comment() {
                column.min = column.last;
                column.is_settled = true;
                break;
            }
            column.last = node.tok;
            column.count += 1;
            if node.tok.newlines_before.get() > 0 {
                column.min = node.tok;
            }
        }
        self.comment_column.set(Some(column));
        let min_column_token = if column.last.is(Kind::LBrace) {
            column.last
        } else {
            column.min
        };

        continues_line_comment(tok, Some(last.tok), Some(min_column_token))
    }

    pub(super) fn flush_comments(&mut self, newline_before_next: bool) {
        let just_comments = self.line.tokens.is_empty();
        if !self.comments_before_next_token.is_empty() {
            let mut comments = mem::take(&mut self.comments_before_next_token);
            for tok in comments.drain(..) {
                let continues = self.continues_line_comment_section(tok);
                tok.continues_line_comment_section.set(continues);
                if self.is_on_new_line(tok) && just_comments && !continues {
                    self.add_unwrapped_line();
                }
                self.push_token(tok);
            }
            self.comments_before_next_token = comments;
        }
        if newline_before_next && just_comments {
            self.add_unwrapped_line();
        }
    }

    pub(super) fn next_token(&mut self) {
        self.next_token_with_level(0);
    }

    pub(super) fn next_token_with_level(&mut self, level_difference: i32) {
        if self.eof() {
            return;
        }
        self.flush_comments(self.is_on_new_line(self.format_tok));
        let previous = self.format_tok;
        self.saw_a_comma |= previous.is(Kind::Comma);
        self.push_token(previous);
        self.read_token(level_difference);
        self.format_tok.previous.set(Some(previous));
    }

    fn distribute_comments(&mut self, comments: &[Tok<'a>], next: Option<Tok<'a>>) {
        if comments.is_empty() {
            return;
        }
        let mut should_push_comments_in_current_line = true;
        let start_of_trail = next.and_then(|next| {
            comments
                .iter()
                .skip(1)
                .position(|tok| tok.original_column.get() == next.original_column.get())
                .map(|before| before + 1)
        });
        for (index, tok) in comments.iter().enumerate() {
            let continues =
                start_of_trail != Some(index) && self.continues_line_comment_section(tok);
            tok.continues_line_comment_section.set(continues);
            if !continues && (self.is_on_new_line(tok) || tok.is_first.get()) {
                should_push_comments_in_current_line = false;
            }
            if should_push_comments_in_current_line {
                self.push_token(tok);
            } else {
                self.comments_before_next_token.push(tok);
            }
        }
    }

    pub(super) fn read_token(&mut self, level_difference: i32) {
        let mut comments: Vec<Tok<'a>> = Vec::new();
        let mut previous_was_comment = false;
        let mut first_non_comment_on_line = false;
        loop {
            self.format_tok = self.tokens.next_token();
            while self.format_tok.is_one_of((
                TT::ConflictStart,
                TT::ConflictEnd,
                TT::ConflictAlternative,
            )) {
                match self.format_tok.get_type() {
                    TT::ConflictStart => self.conditional_compilation_start(false),
                    TT::ConflictAlternative => self.conditional_compilation_alternative(),
                    _ => self.conditional_compilation_end(),
                }
                self.format_tok = self.tokens.next_token();
                self.format_tok.must_break_before.set(true);
                self.format_tok.must_break_before_finalized.set(true);
            }

            first_non_comment_on_line = is_first_non_comment_on_line(
                first_non_comment_on_line,
                self.format_tok,
                previous_was_comment,
            );
            previous_was_comment = self.format_tok.is(Kind::Comment);

            while !self.line.in_pp_directive
                && self.format_tok.is(Kind::Hash)
                && first_non_comment_on_line
            {
                self.distribute_comments(&comments, Some(self.format_tok));
                comments.clear();
                self.read_pp_directive(level_difference);
                previous_was_comment = self.format_tok.is(Kind::Comment);
                first_non_comment_on_line = is_first_non_comment_on_line(
                    first_non_comment_on_line,
                    self.format_tok,
                    previous_was_comment,
                );
            }

            let is_unreachable = !self.line.in_pp_directive
                && self
                    .pp_stack
                    .last()
                    .is_some_and(|branch| branch.kind == BranchKind::Unreachable);
            if !is_unreachable {
                if self.format_tok.is(Kind::Identifier)
                    && !self.line.in_pp_directive
                    && self.macro_work < MAX_MACRO_WORK
                    && self.macros.defined(self.format_tok.text.get())
                    && !is_too_deep_to_parse()
                {
                    self.expand_macro_call();
                }
                if self.format_tok.is_not(Kind::Comment) {
                    self.distribute_comments(&comments, Some(self.format_tok));
                    return;
                }
                comments.push(self.format_tok);
            }
            if self.eof() {
                break;
            }
        }
        self.distribute_comments(&comments, None);
    }

    fn read_pp_directive(&mut self, level_difference: i32) {
        let switch_to_preprocessor_lines = !self.line.tokens.is_empty();
        let state = self.enter_line_state(switch_to_preprocessor_lines);
        self.line.level = self.line.level.wrapping_add_signed(level_difference);
        if self.style.indent_pp_directives == PPDirectiveIndentStyle::BeforeHash
            && self.pp_branch_level > 0
        {
            self.line.level = self.line.level.wrapping_add_signed(self.pp_branch_level);
        }
        self.line.level = self.line.level.wrapping_sub(self.line.unbraced_body_level);
        self.flush_comments(self.is_on_new_line(self.format_tok));
        let is_end_if = self.tokens.peek_next_token().is(Pp::Endif);
        self.parse_pp_directive();
        if is_end_if
            && self.include_guard == IncludeGuardState::Defined
            && self.pp_branch_level == -1
            && include_guard_state(self.style.indent_pp_directives) == IncludeGuardState::Inited
            && (self.eof()
                || (self.format_tok.is(Kind::Comment)
                    && self.tokens.peek_next_non_comment().is(Kind::Eof)))
        {
            self.include_guard = IncludeGuardState::Found;
        }
        self.leave_line_state(state);
    }

    fn expand_macro_call(&mut self) {
        let id = self.format_tok;
        let name = id.text.get();
        let place = self.place();

        let pre_call = mem::take(&mut self.line);
        let old_in_expansion = mem::replace(&mut self.in_expansion, true);
        let mut args = self.parse_macro_call();
        self.in_expansion = old_in_expansion;
        let unexpanded_line = mem::replace(&mut self.line, pre_call);
        self.macro_work += unexpanded_line.tokens.len();
        let mut spelled: Vec<Tok<'a>> =
            unexpanded_line.tokens.iter().map(|node| node.tok).collect();

        let is_object_like = self.macros.object_like(name);
        if is_object_like
            && args
                .as_ref()
                .is_some_and(|args| !self.macros.has_arity(name, args.len()))
        {
            args = None;
            spelled.truncate(1);
            self.go_back(place);
            if self.eof() {
                self.tokens.next_token();
            } else {
                self.next_token();
            }
        }
        let is_defined = match &args {
            Some(args) => self.macros.has_arity(name, args.len()),
            None => is_object_like,
        };
        let is_expandable = is_defined && expansion_depth(id) < MAX_EXPANSION_DEPTH;
        if is_expandable {
            self.unexpanded.insert(token_key(id), spelled.into());
            let expansion = self.macros.expand(id, args.as_deref());
            self.macro_work += expansion.len();
            if !expansion.is_empty() {
                self.format_tok = self.tokens.insert_tokens(&expansion);
            }
        } else {
            self.go_back(place);
            self.format_tok = id;
        }
    }

    fn place(&self) -> Place {
        Place {
            position: self.tokens.position(),
            directives: self.preprocessor_directives.len(),
        }
    }

    fn go_back(&mut self, place: Place) {
        self.has_repeated_tokens = true;
        self.tokens.set_position(place.position);
        self.preprocessor_directives.truncate(place.directives);
    }

    fn parse_macro_call(&mut self) -> Option<Vec<Vec<Tok<'a>>>> {
        self.next_token();
        if self.format_tok.is_not(Kind::LParen) {
            return None;
        }
        let place = self.place();
        let tok = self.format_tok;
        self.next_token();
        let mut args = Vec::new();
        let mut arg_start = self.line.tokens.len();
        let mut parens = 0u32;
        loop {
            match self.format_tok.kind.get() {
                Kind::LParen => {
                    parens += 1;
                    self.next_token();
                }
                Kind::RParen if parens > 0 => {
                    parens -= 1;
                    self.next_token();
                }
                Kind::RParen => {
                    args.push(self.tokens_of_line_from(arg_start));
                    self.next_token();
                    return Some(args);
                }
                Kind::Comma if parens == 0 => {
                    args.push(self.tokens_of_line_from(arg_start));
                    self.next_token();
                    arg_start = self.line.tokens.len();
                }
                _ => self.next_token(),
            }
            if self.eof() {
                break;
            }
        }
        self.line.tokens.truncate(1);
        self.go_back(place);
        self.format_tok = tok;
        None
    }

    fn tokens_of_line_from(&self, start: usize) -> Vec<Tok<'a>> {
        let mut tokens = Vec::new();
        push_tokens(
            self.line.tokens.get(start..).unwrap_or_default(),
            &mut tokens,
        );
        tokens
    }

    pub(super) fn push_token(&mut self, tok: Tok<'a>) {
        self.line.tokens.push(UnwrappedLineNode::new(tok));
        if self.at_end_of_pp_line {
            tok.must_break_before.set(true);
            tok.must_break_before_finalized.set(true);
            tok.first_after_pp_line.set(true);
            self.at_end_of_pp_line = false;
        }
    }
}

fn remove_repeated_tokens(line: &mut UnwrappedLine<'_>, seen: &mut FxHashSet<usize>) {
    line.tokens.reverse();
    line.tokens.retain_mut(|node| {
        for child in node.children.iter_mut().rev() {
            remove_repeated_tokens(child, seen);
        }
        node.children.retain(|child| !child.tokens.is_empty());
        seen.insert(token_key(node.tok))
    });
    line.tokens.reverse();
}
