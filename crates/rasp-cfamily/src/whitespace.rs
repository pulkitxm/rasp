/*! Whitespace changes around tokens, ported from `clang/lib/Format/WhitespaceManager.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

mod alignment;
mod array_initializers;

use std::cell::RefCell;

use crate::budget::{self, is_spent};
use crate::kinds::{Kind, Prec, TT};
use crate::numbers::saturate;
use crate::replacements::{Replacement, ReplacementError, Replacements};
use crate::style::{FormatStyle, UseTabStyle};
use crate::token::{Decision, MacroRole, OptTok, Tok};

pub struct WhitespaceManager<'a, 's> {
    pub code: &'a str,
    pub style: &'s FormatStyle,
    pub use_crlf: bool,
    changes: RefCell<Vec<Change<'a>>>,
    replaces: RefCell<Replacements>,
}

struct Around {
    previous_line_postfix: Box<str>,
    current_line_prefix: Box<str>,
}

struct Change<'a> {
    tok: Tok<'a>,
    aligned_to: Option<Tok<'a>>,
    around: Option<Box<Around>>,
    start_of_block_comment: Option<u32>,
    range_start: u32,
    range_end: u32,
    start_of_token_column: u32,
    indented_from_column: u32,
    newlines_before: u32,
    spaces: i32,
    token_length: u32,
    previous_end_of_token_column: u32,
    escaped_newline_column: u32,
    indentation_offset: i32,
    conditionals_level: u32,
    create_replacement: bool,
    continues_pp_directive: bool,
    is_inside_token: bool,
    is_trailing_comment: bool,
}

struct ChangeSpec<'a, 'p> {
    create_replacement: bool,
    range: (u32, u32),
    spaces: i32,
    start_of_token_column: u32,
    indented_from_column: u32,
    newlines_before: u32,
    previous_line_postfix: &'p str,
    current_line_prefix: &'p str,
    aligned_to: Option<Tok<'a>>,
    continues_pp_directive: bool,
    is_inside_token: bool,
}

impl<'a> Change<'a> {
    fn new(tok: Tok<'a>, spec: &ChangeSpec<'a, '_>) -> Self {
        Self {
            tok,
            aligned_to: spec.aligned_to,
            around: (!spec.previous_line_postfix.is_empty()
                || !spec.current_line_prefix.is_empty())
            .then(|| {
                Box::new(Around {
                    previous_line_postfix: spec.previous_line_postfix.into(),
                    current_line_prefix: spec.current_line_prefix.into(),
                })
            }),
            start_of_block_comment: None,
            range_start: spec.range.0,
            range_end: spec.range.1,
            start_of_token_column: spec.start_of_token_column,
            indented_from_column: spec.indented_from_column,
            newlines_before: spec.newlines_before,
            spaces: spec.spaces,
            token_length: 0,
            previous_end_of_token_column: 0,
            escaped_newline_column: 0,
            indentation_offset: 0,
            conditionals_level: 0,
            create_replacement: spec.create_replacement,
            continues_pp_directive: spec.continues_pp_directive,
            is_inside_token: spec.is_inside_token,
            is_trailing_comment: false,
        }
    }

    fn previous_line_postfix(&self) -> &str {
        self.around
            .as_ref()
            .map_or("", |around| &around.previous_line_postfix)
    }

    fn current_line_prefix(&self) -> &str {
        self.around
            .as_ref()
            .map_or("", |around| &around.current_line_prefix)
    }

    fn indent_and_nesting_level(&self) -> (u32, u32, u32) {
        (
            self.tok.indent_level.get(),
            self.tok.nesting_level.get(),
            self.conditionals_level,
        )
    }

    fn indent_level(&self) -> u32 {
        let Some(aligned_to) = self.aligned_to else {
            return self.tok.indent_level.get();
        };
        let line_start = line_start(aligned_to);
        line_start
            .indent_level
            .get()
            .max(line_start.applied_indent_level.get())
    }
}

fn line_start(tok: Tok<'_>) -> Tok<'_> {
    let mut result = tok;
    while result.decision.get() != Decision::Break
        && let Some(previous) = result.prev()
    {
        result = previous;
    }
    result
}

fn is_unchangeable(tok: Tok<'_>) -> bool {
    tok.finalized.get()
        || tok
            .macro_ctx
            .borrow()
            .as_ref()
            .is_some_and(|ctx| ctx.role == MacroRole::ExpandedArg)
}

fn set_change_spaces(changes: &mut [Change<'_>], start: usize, spaces: u32) {
    let Some((first, following)) = changes.get_mut(start..).and_then(<[_]>::split_first_mut) else {
        return;
    };
    let column_change = spaces.wrapping_sub(first.spaces.cast_unsigned());
    if column_change == 0 {
        return;
    }
    first.spaces = first.spaces.wrapping_add_unsigned(column_change);
    first.start_of_token_column = first.start_of_token_column.wrapping_add(column_change);
    for change in following {
        change.previous_end_of_token_column = change
            .previous_end_of_token_column
            .wrapping_add(column_change);
        if change.newlines_before > 0 {
            break;
        }
        change.start_of_token_column = change.start_of_token_column.wrapping_add(column_change);
    }
}

fn increment_change_spaces(changes: &mut [Change<'_>], start: usize, delta: i32) {
    if let Some(change) = changes.get(start) {
        let spaces = change.spaces.wrapping_add(delta);
        set_change_spaces(changes, start, spaces.cast_unsigned());
    }
}

impl<'a, 's> WhitespaceManager<'a, 's> {
    pub fn new(code: &'a str, style: &'s FormatStyle, use_crlf: bool) -> Self {
        Self {
            code,
            style,
            use_crlf,
            changes: RefCell::default(),
            replaces: RefCell::default(),
        }
    }

    pub fn expect(&self, changes: usize) {
        self.changes.borrow_mut().reserve_exact(changes);
    }

    pub fn use_crlf(&self) -> bool {
        self.use_crlf
    }

    pub fn input_uses_crlf(text: &str, default_to_crlf: bool) -> bool {
        let mut line_feeds = 0_usize;
        let mut carriage_returns = 0_usize;
        for byte in text.bytes() {
            line_feeds += usize::from(byte == b'\n');
            carriage_returns += usize::from(byte == b'\r') * 2;
        }
        if line_feeds == carriage_returns {
            default_to_crlf
        } else {
            carriage_returns > line_feeds
        }
    }

    pub fn replace_whitespace(
        &self,
        tok: Tok<'a>,
        newlines: u32,
        spaces: u32,
        start_of_token_column: u32,
        aligned_to: Option<Tok<'a>>,
        in_pp_directive: bool,
        indented_from_column: u32,
    ) {
        if is_unchangeable(tok) {
            return;
        }
        tok.decision.set(if newlines > 0 {
            Decision::Break
        } else {
            Decision::Continue
        });
        self.changes.borrow_mut().push(Change::new(
            tok,
            &ChangeSpec {
                create_replacement: true,
                range: (tok.ws_start.get(), tok.ws_end.get()),
                spaces: spaces.cast_signed(),
                start_of_token_column,
                indented_from_column,
                newlines_before: newlines,
                previous_line_postfix: "",
                current_line_prefix: "",
                aligned_to,
                continues_pp_directive: in_pp_directive && !tok.is_first.get(),
                is_inside_token: false,
            },
        ));
    }

    pub fn add_untouchable_token(&self, tok: Tok<'a>, in_pp_directive: bool) {
        if is_unchangeable(tok) {
            return;
        }
        self.changes.borrow_mut().push(Change::new(
            tok,
            &ChangeSpec {
                create_replacement: false,
                range: (tok.ws_start.get(), tok.ws_end.get()),
                spaces: 0,
                start_of_token_column: tok.original_column.get(),
                indented_from_column: 0,
                newlines_before: tok.newlines_before.get(),
                previous_line_postfix: "",
                current_line_prefix: "",
                aligned_to: None,
                continues_pp_directive: in_pp_directive && !tok.is_first.get(),
                is_inside_token: false,
            },
        ));
    }

    pub fn add_replacement(&self, replacement: Replacement) -> Result<(), ReplacementError> {
        self.replaces.borrow_mut().add(replacement)
    }

    pub fn replace_whitespace_in_token(
        &self,
        tok: Tok<'a>,
        offset: u32,
        replace_chars: u32,
        previous_postfix: &str,
        current_prefix: &str,
        in_pp_directive: bool,
        newlines: u32,
        spaces: i32,
    ) {
        if is_unchangeable(tok) {
            return;
        }
        let start = tok.start_of_non_whitespace().wrapping_add(offset);
        self.changes.borrow_mut().push(Change::new(
            tok,
            &ChangeSpec {
                create_replacement: true,
                range: (start, start.wrapping_add(replace_chars)),
                spaces,
                start_of_token_column: spaces.max(0).cast_unsigned(),
                indented_from_column: 0,
                newlines_before: newlines,
                previous_line_postfix: previous_postfix,
                current_line_prefix: current_prefix,
                aligned_to: Some(tok),
                continues_pp_directive: in_pp_directive && !tok.is_first.get(),
                is_inside_token: true,
            },
        ));
    }

    pub fn generate_replacements(&self) -> Replacements {
        let mut changes = self.changes.take();
        if !changes.is_empty() {
            changes.sort_by_key(|change| (change.range_start, change.range_end));
            let mut layout = Layout {
                code: self.code,
                style: self.style,
                changes,
                has_conditional: false,
            };
            let passes: [fn(&mut Layout<'a, 's>); 11] = [
                Layout::calculate_line_break_information,
                Layout::align_consecutive_macros,
                |layout| layout.align_consecutive_short_case_statements(true),
                |layout| layout.align_consecutive_short_case_statements(false),
                Layout::align_consecutive_declarations,
                Layout::align_consecutive_bit_fields,
                Layout::align_consecutive_assignments,
                Layout::align_chained_conditionals,
                Layout::align_trailing_comments,
                Layout::align_escaped_newlines,
                Layout::align_array_initializers,
            ];
            for pass in passes {
                if budget::spent().is_some() {
                    return Replacements::default();
                }
                pass(&mut layout);
            }
            self.generate_changes(&layout.changes);
        }
        self.replaces.take()
    }

    fn generate_changes(&self, changes: &[Change<'a>]) {
        let mut text = String::new();
        let mut previous: Option<&Change<'a>> = None;
        for change in changes {
            if let Some(last) = previous.replace(change)
                && last.range_start == change.range_start
                && (last.range_end != last.range_start || change.range_end == change.range_start)
            {
                continue;
            }
            if is_spent() {
                return;
            }
            if !change.create_replacement {
                continue;
            }
            let indent_level = change.indent_level();
            let spaces = change.spaces.max(0).cast_unsigned();
            change
                .tok
                .applied_indent_level
                .set(if change.aligned_to.is_some() {
                    indent_level
                } else {
                    spaces.checked_div(self.style.indent_width).unwrap_or(0)
                });
            if let Some(text) = self.plain_text(change) {
                self.store_replacement(change.range_start, change.range_end, text);
                continue;
            }
            text.clear();
            text.push_str(change.previous_line_postfix());
            if change.continues_pp_directive {
                self.append_escaped_newline_text(&mut text, change);
            } else {
                self.append_newline_text(&mut text, change);
            }
            let whitespace_start_column = change
                .start_of_token_column
                .cast_signed()
                .max(change.spaces)
                .cast_unsigned()
                .wrapping_sub(spaces);
            self.append_indent_text(
                &mut text,
                indent_level,
                spaces,
                whitespace_start_column,
                change.aligned_to.is_some(),
            );
            text.push_str(change.current_line_prefix());
            self.store_replacement(change.range_start, change.range_end, &text);
        }
    }

    fn plain_text(&self, change: &Change<'a>) -> Option<&'static str> {
        let is_plain = change.newlines_before == 0 && change.around.is_none();
        match change.spaces {
            ..=0 if is_plain => Some(""),
            1 if is_plain
                && matches!(self.style.use_tab, UseTabStyle::Never | UseTabStyle::Always) =>
            {
                Some(" ")
            }
            _ => None,
        }
    }

    fn store_replacement(&self, start: u32, end: u32, text: &str) {
        let Some(original) = self.code.get(start as usize..end as usize) else {
            return;
        };
        if original == text {
            return;
        }
        let _ = self.replaces.borrow_mut().add(Replacement {
            offset: start,
            length: end - start,
            text: text.to_owned(),
        });
    }

    fn append_newline_text(&self, text: &mut String, change: &Change<'a>) {
        if change.newlines_before == 0 {
            return;
        }
        let newline = if self.use_crlf { "\r\n" } else { "\n" };
        text.push_str(newline);
        if change.tok.has_form_feed_before.get() && !change.is_inside_token {
            text.push('\x0c');
        }
        for _ in 1..change.newlines_before {
            text.push_str(newline);
        }
    }

    fn append_escaped_newline_text(&self, text: &mut String, change: &Change<'a>) {
        let column = change.escaped_newline_column;
        let mut spaces = column
            .wrapping_sub(change.previous_end_of_token_column)
            .wrapping_sub(1)
            .cast_signed()
            .max(1);
        for _ in 0..change.newlines_before {
            budget::push_repeated(text, spaces.cast_unsigned(), ' ');
            text.push_str(if self.use_crlf { "\\\r\n" } else { "\\\n" });
            spaces = column.wrapping_sub(1).cast_signed().max(0);
        }
    }

    fn append_indent_text(
        &self,
        text: &mut String,
        indent_level: u32,
        mut spaces: u32,
        whitespace_start_column: u32,
        is_aligned: bool,
    ) {
        let tab_width = self.style.tab_width;
        match self.style.use_tab {
            UseTabStyle::Never => budget::push_repeated(text, spaces, ' '),
            UseTabStyle::Always => {
                if tab_width != 0 {
                    let first_tab_width = tab_width - whitespace_start_column % tab_width;
                    if spaces < first_tab_width || spaces == 1 {
                        budget::push_repeated(text, spaces, ' ');
                        return;
                    }
                    spaces -= first_tab_width;
                    text.push('\t');
                    budget::push_repeated(text, spaces / tab_width, '\t');
                    budget::push_repeated(text, spaces % tab_width, ' ');
                } else if spaces == 1 {
                    text.push(' ');
                }
            }
            UseTabStyle::ForIndentation => {
                if whitespace_start_column == 0 {
                    let indentation = indent_level.wrapping_mul(self.style.indent_width);
                    spaces = self.append_tab_indent(text, spaces, indentation);
                }
                budget::push_repeated(text, spaces, ' ');
            }
            UseTabStyle::ForContinuationAndIndentation => {
                if whitespace_start_column == 0 {
                    spaces = self.append_tab_indent(text, spaces, spaces);
                }
                budget::push_repeated(text, spaces, ' ');
            }
            UseTabStyle::AlignWithSpaces => {
                if whitespace_start_column == 0 {
                    let indentation = if is_aligned {
                        indent_level.wrapping_mul(self.style.indent_width)
                    } else {
                        spaces
                    };
                    spaces = self.append_tab_indent(text, spaces, indentation);
                }
                budget::push_repeated(text, spaces, ' ');
            }
        }
    }

    fn append_tab_indent(&self, text: &mut String, spaces: u32, indentation: u32) -> u32 {
        let indentation = indentation.min(spaces);
        let Some(tabs) = indentation.checked_div(self.style.tab_width) else {
            return spaces;
        };
        budget::push_repeated(text, tabs, '\t');
        spaces - tabs * self.style.tab_width
    }
}

struct Layout<'a, 's> {
    code: &'a str,
    style: &'s FormatStyle,
    changes: Vec<Change<'a>>,
    has_conditional: bool,
}

impl Layout<'_, '_> {
    fn set_spaces(&mut self, start: usize, spaces: u32) {
        set_change_spaces(&mut self.changes, start, spaces);
    }

    fn calculate_line_break_information(&mut self) {
        self.calculate_token_lengths();
        self.calculate_offsets_and_levels();
    }

    fn calculate_token_lengths(&mut self) {
        let code = self.code.as_bytes();
        let changes = &mut self.changes;
        if let Some(first) = changes.first_mut() {
            first.previous_end_of_token_column = 0;
        }
        let mut last_outside_token = 0;
        let mut follows_trailing_comment = true;
        for index in 0..changes.len().saturating_sub(1) {
            let Some([previous, change]) = changes.get_mut(index..index + 2) else {
                break;
            };
            let whitespace_start = change.range_start;
            let previous_whitespace_end = previous.range_end;
            let text = code
                .get(previous_whitespace_end as usize..whitespace_start as usize)
                .unwrap_or_default();
            let prefix_length = saturate(previous.current_line_prefix().len());
            let previous_length =
                if let Some(position) = text.iter().position(|byte| *byte == b'\n') {
                    saturate(position).wrapping_add(prefix_length)
                } else {
                    let length = whitespace_start
                        .wrapping_sub(previous_whitespace_end)
                        .wrapping_add(saturate(change.previous_line_postfix().len()))
                        .wrapping_add(prefix_length);
                    if previous.is_inside_token {
                        length
                    } else {
                        length.min(previous.tok.column_width.get())
                    }
                };
            let is_trailing_comment = (change.newlines_before > 0
                || change.tok.is(Kind::Eof)
                || (change.is_inside_token && change.tok.is(Kind::Comment)))
                && previous.tok.is(Kind::Comment)
                && (previous.newlines_before == 0 || follows_trailing_comment)
                && whitespace_start != previous_whitespace_end;
            let continues_token = previous.is_inside_token && previous.newlines_before == 0;
            let previous_spaces = previous.spaces.cast_unsigned();

            previous.token_length = previous_length;
            previous.is_trailing_comment = is_trailing_comment;
            follows_trailing_comment = is_trailing_comment;
            if !continues_token {
                last_outside_token = index;
            } else if let Some(outside) = changes.get_mut(last_outside_token) {
                outside.token_length = outside
                    .token_length
                    .wrapping_add(previous_length)
                    .wrapping_add(previous_spaces);
            }
            if let Some([previous, change]) = changes.get_mut(index..index + 2) {
                change.previous_end_of_token_column = previous
                    .start_of_token_column
                    .wrapping_add(previous.token_length);
            }
        }
        if let Some(last) = changes.last_mut() {
            last.token_length = 0;
            last.is_trailing_comment = last.tok.is(Kind::Comment);
        }
    }

    fn calculate_offsets_and_levels(&mut self) {
        let is_conditional = |tok: Option<Tok<'_>>| tok.is(TT::ConditionalExpr);
        let mut has_conditional = false;
        let mut last_tok: Option<(Tok<'_>, bool)> = None;
        let mut last_block_comment: Option<(usize, u32)> = None;
        let mut scopes: Vec<bool> = Vec::new();
        let mut level = 0_u32;
        for (index, change) in self.changes.iter_mut().enumerate() {
            if change.is_inside_token && change.newlines_before == 0 {
                change.is_trailing_comment = false;
            }
            change.start_of_block_comment = None;
            change.indentation_offset = 0;
            if change.tok.is(Kind::Comment) {
                if change.tok.is(TT::LineComment) || !change.is_inside_token {
                    last_block_comment = Some((index, change.start_of_token_column));
                } else if let Some((start, column)) = last_block_comment {
                    change.start_of_block_comment = Some(saturate(start));
                    change.indentation_offset = change
                        .start_of_token_column
                        .wrapping_sub(column)
                        .cast_signed();
                }
            } else {
                last_block_comment = None;
            }
            let tok = change.tok;
            if !has_conditional {
                let follows_conditional = match last_tok {
                    Some((last, follows)) if last.same(tok) => follows,
                    Some((last, follows))
                        if last.is(Kind::Comment)
                            && tok.prev().is_some_and(|previous| previous.same(last)) =>
                    {
                        follows
                    }
                    _ => is_conditional(tok.previous_non_comment()),
                };
                last_tok = Some((tok, follows_conditional));
                has_conditional =
                    is_conditional(Some(tok)) || change.newlines_before > 0 && follows_conditional;
            }
            for (index, precedence) in tok.fake_l_parens.borrow().iter().rev().enumerate() {
                let is_nested_conditional = *precedence == Prec::Conditional
                    && !(index == 0
                        && tok.prev().is(TT::ConditionalExpr)
                        && tok.prev().is(Kind::Colon));
                if is_nested_conditional {
                    level += 1;
                }
                scopes.push(is_nested_conditional);
            }
            change.conditionals_level = level;
            for _ in 0..tok.fake_r_parens.get() {
                match scopes.pop() {
                    Some(true) => level -= 1,
                    Some(false) => {}
                    None => break,
                }
            }
        }
        self.has_conditional = has_conditional;
    }
}
