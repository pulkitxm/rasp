/*! Alignment of consecutive tokens, ported from `clang/lib/Format/WhitespaceManager.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use super::{Change, Layout, increment_change_spaces};
use crate::budget::{is_spent, is_too_deep_to_lay_out};
use crate::kinds::{Kind, Pp, Prec, TT};
use crate::numbers::saturate;
use crate::style::{
    AlignConsecutiveStyle, EscapedNewlineAlignmentStyle, FormatStyle, PointerAlignmentStyle,
    ReferenceAlignmentStyle, TrailingCommentsAlignmentKinds,
};
use crate::token::{FormatToken, OptTok, Tok, same_tok};

type Level = (u32, u32, u32);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Strategy {
    Normal,
    Macro,
    CaseBody,
    CaseColon,
}

#[derive(Clone, Copy)]
struct Rules<'s> {
    style: &'s FormatStyle,
    strategy: Strategy,
    acs: AlignConsecutiveStyle,
    right_justify: bool,
}

#[derive(Default)]
struct Sequence {
    width_left: u32,
    width_anchor: u32,
    width_right: u32,
    start: usize,
    end: usize,
    matches: Vec<usize>,
}

impl Sequence {
    fn align(&mut self, rules: &Rules<'_>, changes: &mut [Change<'_>]) {
        if self.start > 0 && self.start < self.end {
            align_token_sequence(
                rules,
                self.start,
                self.end,
                self.width_left.wrapping_add(self.width_anchor),
                &self.matches,
                changes,
            );
        }
        self.width_left = 0;
        self.width_anchor = 0;
        self.width_right = 0;
        self.start = 0;
        self.end = 0;
        self.matches.clear();
    }
}

fn align_token_sequence(
    rules: &Rules<'_>,
    start: usize,
    end: usize,
    column: u32,
    matches: &[usize],
    changes: &mut [Change<'_>],
) {
    let style = rules.style;
    let mut matches = matches;
    let mut original_match_column = 0_u32;
    let mut shift = 0_i32;
    let mut outer: Option<Level> = None;
    let mut fixed: Option<Level> = None;

    for index in start..end {
        if let Some((first, rest)) = matches.split_first()
            && *first < index
        {
            matches = rest;
        }
        let is_match = matches.first() == Some(&index);
        let Some(change) = changes.get_mut(index) else {
            return;
        };
        let level = change.indent_and_nesting_level();
        if fixed.is_some_and(|fixed| level < fixed) {
            fixed = None;
        }
        if fixed.is_none() && outer.is_some_and(|outer| level < outer) {
            outer = None;
        }

        if let Some(outer) = outer
            && fixed.is_none()
            && change.newlines_before != 0
            && level > outer
            && change.indented_from_column < original_match_column
        {
            fixed = Some(level);
        }

        let inside_nested_scope = outer.is_some_and(|outer| {
            level > outer
                || (level == outer && change.indented_from_column >= original_match_column)
        });

        if change.newlines_before > 0 && !inside_nested_scope {
            shift = 0;
        }

        if is_match {
            original_match_column = change.start_of_token_column;
            let width = if rules.right_justify {
                change.token_length
            } else {
                0
            };
            shift = column
                .wrapping_sub(width)
                .wrapping_sub(change.start_of_token_column)
                .cast_signed();
            outer = Some(level);
            fixed = None;
        }

        if shift == 0 {
            continue;
        }

        if is_match
            || (outer.is_some()
                && fixed.is_none()
                && change.newlines_before > 0
                && inside_nested_scope)
        {
            change.indented_from_column = change.indented_from_column.wrapping_add_signed(shift);
            increment_change_spaces(changes, index, shift);
        }

        if (style.pointer_alignment == PointerAlignmentStyle::Right
            || style.reference_alignment == ReferenceAlignmentStyle::Right)
            && changes.get(index).is_some_and(|change| {
                change.spaces != 0
                    && change
                        .tok
                        .is_none_of((Kind::Equal, Kind::RParen, TT::TemplateCloser))
            })
        {
            let reference_not_right_aligned = !matches!(
                style.reference_alignment,
                ReferenceAlignmentStyle::Right | ReferenceAlignmentStyle::Pointer
            );
            for previous in (0..index).rev() {
                let Some(tok) = changes.get(previous).map(|change| change.tok) else {
                    break;
                };
                if tok.is_not(TT::PointerOrReference) {
                    break;
                }
                if tok.is_not(Kind::Star) {
                    if reference_not_right_aligned {
                        continue;
                    }
                } else if style.pointer_alignment != PointerAlignmentStyle::Right {
                    continue;
                }
                increment_change_spaces(changes, previous + 1, shift.wrapping_neg());
                increment_change_spaces(changes, previous, shift);
            }
        }
    }
}

fn is_case_label(tok: Option<Tok<'_>>) -> bool {
    tok.is((Kind::KwCase, Kind::KwDefault))
}

fn skip_comments(tok: Tok<'_>, across_comments: bool) -> Option<Tok<'_>> {
    if tok.is(Kind::Comment) && across_comments {
        tok.next_non_comment()
    } else {
        Some(tok)
    }
}

fn alignment_kind(rules: &Rules<'_>, tok: Tok<'_>, next: Option<&Change<'_>>) -> (bool, bool) {
    match rules.strategy {
        Strategy::CaseBody => {
            let Some(body) = next else {
                return (false, false);
            };
            if body.newlines_before == 0 {
                return (true, false);
            }
            (
                false,
                is_case_label(skip_comments(body.tok, rules.acs.across_comments)),
            )
        }
        Strategy::CaseColon => {
            let Some(next) = next else {
                return (true, false);
            };
            if next.newlines_before == 0 || tok.nxt().is_some_and(FormatToken::is_trailing_comment)
            {
                return (true, false);
            }
            (
                is_case_label(skip_comments(next.tok, rules.acs.across_comments)),
                false,
            )
        }
        Strategy::Normal | Strategy::Macro => (true, false),
    }
}

fn width_right_of(
    changes: &[Change<'_>],
    index_to_align: usize,
    width_start: u32,
    anchor_width: u32,
) -> u32 {
    let mut width_right = 0_u32;
    let mut current = anchor_width;
    let mut paren_to_encounter: Option<Tok<'_>> = None;
    for (index, change) in changes.iter().enumerate().skip(index_to_align + 1) {
        if change.newlines_before != 0
            && paren_to_encounter.is_none()
            && change.aligned_to.is_none()
        {
            break;
        }
        let tok = change.tok;
        if tok.matching().is_some() {
            if tok.is_one_of((
                Kind::LParen,
                Kind::LBrace,
                Kind::LSquare,
                TT::TemplateOpener,
            )) && paren_to_encounter.is_none()
            {
                if changes
                    .get(index + 1)
                    .is_some_and(|next| next.newlines_before == 0)
                {
                    paren_to_encounter = tok.matching();
                }
            } else if same_tok(paren_to_encounter, tok.matching()) {
                paren_to_encounter = None;
            }
        }

        if change.newlines_before != 0 {
            width_right = width_right.max(current);
            if change.indented_from_column < width_start {
                break;
            }
            current = change.spaces.cast_unsigned().wrapping_sub(width_start);
        } else {
            current = current.wrapping_add_signed(change.spaces);
        }

        if !change.is_inside_token {
            current = current.wrapping_add(change.token_length);
        }
    }
    width_right.max(current)
}

fn align_tokens<'a, F>(
    rules: &Rules<'_>,
    matches: &F,
    changes: &mut [Change<'a>],
    start_at: usize,
) -> usize
where
    F: Fn(&Change<'a>, Option<&Change<'a>>) -> bool,
{
    let acs = rules.acs;
    let end = changes.len();
    if is_too_deep_to_lay_out() {
        return end;
    }
    let mut sequence = Sequence::default();
    let level = changes
        .get(start_at)
        .map_or((0, 0, 0), Change::indent_and_nesting_level);
    let mut commas_before_last_match = 0_u32;
    let mut commas_before_match = 0_u32;
    let mut matching_column: Option<u32> = None;
    let mut line_is_comment = true;

    let loop_end = if rules.strategy == Strategy::CaseBody {
        end.saturating_sub(1)
    } else {
        end
    };
    let mut index = start_at;
    while index < loop_end && !is_spent() {
        let Some(change) = changes.get(index) else {
            break;
        };
        let change_level = change.indent_and_nesting_level();
        if change_level < level {
            break;
        }
        let tok = change.tok;

        if change.newlines_before != 0 {
            let indented_from_column = change.indented_from_column;
            commas_before_match = 0;
            sequence.end = index;
            let empty_line_break = change.newlines_before > 1 && !acs.across_empty_lines;
            let no_match_break =
                matching_column.is_none() && !(line_is_comment && acs.across_comments);
            if empty_line_break || no_match_break {
                sequence.align(rules, changes);
            }
            if matching_column.is_some_and(|column| indented_from_column < column) {
                matching_column = None;
            }
            line_is_comment = true;
        }

        if tok.is_not(Kind::Comment) {
            line_is_comment = false;
        }

        if rules.strategy == Strategy::Normal {
            if tok.is(Kind::Comma) {
                commas_before_match = commas_before_match.wrapping_add(1);
            } else if change_level > level {
                index = align_tokens(rules, matches, changes, index);
                continue;
            }
        }

        let next = changes.get(index + 1);
        let is_match = changes
            .get(index)
            .is_some_and(|change| matches(change, next));
        if !is_match {
            index += 1;
            continue;
        }

        let index_to_align = if rules.strategy == Strategy::CaseBody {
            index + 1
        } else {
            index
        };
        let (align_the_token, shift_alignment) = alignment_kind(rules, tok, next);
        let starts_no_line = changes
            .get(index_to_align)
            .is_some_and(|change| change.newlines_before == 0);
        if !align_the_token && !shift_alignment {
            index += 1;
            continue;
        }

        if (starts_no_line && matching_column.is_some())
            || commas_before_match != commas_before_last_match
        {
            sequence.matches.push(index_to_align);
            sequence.align(rules, changes);
        }

        let (Some(change), Some(to_align)) = (changes.get(index), changes.get(index_to_align))
        else {
            break;
        };
        commas_before_last_match = commas_before_match;
        matching_column = Some(if align_the_token {
            to_align.start_of_token_column
        } else {
            u32::MAX
        });

        if sequence.start == 0 && align_the_token {
            sequence.start = index_to_align;
        }

        let mut change_width_left = to_align.start_of_token_column;
        let mut change_width_anchor = 0_u32;
        let mut change_width_right = 0_u32;
        if align_the_token {
            let mut anchor_width = 0_u32;
            if rules.right_justify {
                if acs.pad_operators {
                    change_width_anchor = to_align.token_length;
                } else {
                    change_width_left = change_width_left.wrapping_add(to_align.token_length);
                }
            } else {
                anchor_width = to_align.token_length;
            }
            change_width_right = width_right_of(
                changes,
                index_to_align,
                change_width_left.wrapping_add(change_width_anchor),
                anchor_width,
            );
        } else {
            change_width_left = change
                .start_of_token_column
                .wrapping_add(change.token_length)
                .wrapping_add(1);
        }

        let new_left = change_width_left.max(sequence.width_left);
        let new_anchor = change_width_anchor.max(sequence.width_anchor);
        let new_right = change_width_right.max(sequence.width_right);
        let column_limit = rules.style.column_limit;
        if column_limit != 0
            && column_limit < new_left.wrapping_add(new_anchor).wrapping_add(new_right)
        {
            sequence.align(rules, changes);
            sequence.start = if align_the_token { index_to_align } else { 0 };
            sequence.width_left = change_width_left;
            sequence.width_anchor = change_width_anchor;
            sequence.width_right = change_width_right;
        } else {
            sequence.width_left = new_left;
            sequence.width_anchor = new_anchor;
            sequence.width_right = new_right;
        }
        if align_the_token {
            sequence.matches.push(index_to_align);
        }
        index += 1;
    }

    if is_spent() {
        return end;
    }
    sequence.end = index;
    if sequence.start > 0 {
        let rest_of_line = changes
            .iter()
            .skip(index)
            .take_while(|change| change.newlines_before == 0);
        sequence.end += rest_of_line.count();
    }
    sequence.align(rules, changes);
    index
}

fn is_first_or_last_on_line(change: &Change<'_>, next: Option<&Change<'_>>) -> bool {
    change.newlines_before > 0 || next.is_some_and(|next| next.newlines_before > 0)
}

fn matches_macro(tok: Tok<'_>) -> bool {
    if tok.spaces_required_before.get() == 0 {
        return false;
    }
    let Some(mut current) = tok.prev() else {
        return false;
    };
    if current.is(Kind::RParen) {
        let Some(paren) = current.matching() else {
            return false;
        };
        if paren.spaces_required_before.get() > 0 {
            return false;
        }
        let Some(previous) = paren.prev() else {
            return false;
        };
        current = previous;
    } else if current
        .nxt()
        .is_none_or(|next| next.spaces_required_before.get() != 1)
    {
        return false;
    }
    current.ends_sequence((Kind::Identifier, Pp::Define))
}

fn matches_assignment(style: &FormatStyle, change: &Change<'_>, next: Option<&Change<'_>>) -> bool {
    if is_first_or_last_on_line(change, next) {
        return false;
    }
    let acs = &style.align_consecutive_assignments;
    let tok = change.tok;
    if acs.enum_assignments && tok.is(TT::EnumEqual) {
        return true;
    }
    if !acs.enabled {
        return false;
    }
    if acs.align_compound {
        tok.precedence() == Prec::Assignment
            && tok.previous_non_comment().is_none_or_not(Kind::KwOperator)
    } else {
        tok.is(Kind::Equal) && tok.previous_non_comment().is_none_or_not(Kind::KwOperator)
    }
}

fn matches_declaration(style: &FormatStyle, tok: Tok<'_>) -> bool {
    if tok.is(TT::FunctionTypeLParen) {
        return style.align_consecutive_declarations.align_function_pointers;
    }
    if tok.is(TT::FunctionDeclarationName) {
        return style
            .align_consecutive_declarations
            .align_function_declarations;
    }
    if tok.is_not(TT::StartOfName) {
        return false;
    }
    if tok.prev().is(TT::StatementAttributeLikeMacro) {
        return false;
    }
    let mut current = tok.nxt();
    while let Some(next) = current {
        current = next.nxt();
        if next.is(Kind::Comment) {
            continue;
        }
        if next.is(TT::PointerOrReference) {
            return false;
        }
        if !next.has_ident.get() {
            break;
        }
        if next.is_one_of((
            TT::StartOfName,
            TT::FunctionDeclarationName,
            Kind::KwOperator,
        )) {
            return false;
        }
    }
    true
}

fn starts_conditional(tok: Tok<'_>) -> bool {
    tok.fake_l_parens.borrow().last() == Some(&Prec::Conditional)
}

fn is_wrapped_operand(change: &Change<'_>) -> bool {
    if change.newlines_before == 0 {
        return false;
    }
    let previous = change.tok.previous_non_comment();
    previous.is(TT::ConditionalExpr) && previous.is(Kind::Colon) && !starts_conditional(change.tok)
}

fn ends_scope(tok: Tok<'_>) -> bool {
    let mut tok = tok;
    if tok.is(Kind::Semi) {
        let Some(previous) = tok.previous_non_comment() else {
            return false;
        };
        tok = previous;
    }
    if tok.is(Kind::RParen) {
        let Some(paren) = tok.matching() else {
            return false;
        };
        let Some(previous) = paren.previous_non_comment() else {
            return false;
        };
        tok = previous;
        if tok.is(TT::DoWhile) {
            let Some(previous) = tok.previous_non_comment() else {
                return true;
            };
            tok = previous;
        }
    }
    if tok.is_not(Kind::RBrace) {
        return false;
    }
    while let Some(previous) = tok.prev()
        && previous.is(Kind::RBrace)
    {
        tok = previous;
    }
    tok.newlines_before.get() > 0
}

fn spelling_column(code: &str, offset: u32) -> u32 {
    let Some(text) = code.as_bytes().get(..offset as usize) else {
        return 1;
    };
    let length = text
        .iter()
        .rev()
        .take_while(|byte| !matches!(byte, b'\n' | b'\r'))
        .count();
    saturate(length).wrapping_add(1)
}

impl<'a> Layout<'a, '_> {
    fn align<F>(
        &mut self,
        strategy: Strategy,
        acs: AlignConsecutiveStyle,
        right_justify: bool,
        matches: F,
    ) where
        F: Fn(&Change<'a>, Option<&Change<'a>>) -> bool,
    {
        let rules = Rules {
            style: self.style,
            strategy,
            acs,
            right_justify,
        };
        align_tokens(&rules, &matches, &mut self.changes, 0);
    }

    pub(super) fn align_consecutive_macros(&mut self) {
        let acs = self.style.align_consecutive_macros;
        if acs.enabled {
            self.align(Strategy::Macro, acs, false, |change, _| {
                matches_macro(change.tok)
            });
        }
    }

    pub(super) fn align_consecutive_assignments(&mut self) {
        let style = self.style;
        let acs = style.align_consecutive_assignments;
        if acs.enabled || acs.enum_assignments {
            self.align(Strategy::Normal, acs, true, |change, next| {
                matches_assignment(style, change, next)
            });
        }
    }

    pub(super) fn align_consecutive_bit_fields(&mut self) {
        let acs = self.style.align_consecutive_bit_fields;
        if acs.enabled {
            self.align(Strategy::Normal, acs, false, |change, next| {
                change.tok.is(TT::BitFieldColon) && !is_first_or_last_on_line(change, next)
            });
        }
    }

    pub(super) fn align_consecutive_short_case_statements(&mut self, is_expr: bool) {
        let option = self.style.align_consecutive_short_case_statements;
        let allowed = if is_expr {
            self.style.allow_short_case_expression_on_a_single_line
        } else {
            self.style.allow_short_case_labels_on_a_single_line
        };
        if !option.enabled || !allowed {
            return;
        }
        let (label, align_label) = if is_expr {
            (TT::CaseLabelArrow, option.align_case_arrows)
        } else {
            (TT::CaseLabelColon, option.align_case_colons)
        };
        let acs = AlignConsecutiveStyle {
            across_comments: option.across_comments,
            across_empty_lines: option.across_empty_lines,
            ..AlignConsecutiveStyle::default()
        };
        let strategy = if align_label {
            Strategy::CaseColon
        } else {
            Strategy::CaseBody
        };
        self.align(strategy, acs, false, |change, _| change.tok.is(label));
    }

    pub(super) fn align_consecutive_declarations(&mut self) {
        let style = self.style;
        let acs = style.align_consecutive_declarations;
        if acs.enabled {
            self.align(Strategy::Normal, acs, false, |change, _| {
                matches_declaration(style, change.tok)
            });
        }
    }

    pub(super) fn align_chained_conditionals(&mut self) {
        let is_conditional = |tok: Option<Tok<'_>>| tok.is(TT::ConditionalExpr);
        if !self.changes.iter().any(|change| {
            is_conditional(Some(change.tok))
                || change.newlines_before > 0 && is_conditional(change.tok.previous_non_comment())
        }) {
            return;
        }
        let acs = AlignConsecutiveStyle::default();
        if self.style.break_before_ternary_operators {
            self.align(Strategy::Normal, acs, false, |change, _| {
                let tok = change.tok;
                tok.is(TT::ConditionalExpr)
                    && ((tok.is(Kind::Question) && change.newlines_before == 0)
                        || (tok.is(Kind::Colon)
                            && tok.nxt().is_some_and(|next| !starts_conditional(next))))
            });
        } else {
            for change in &mut self.changes {
                if is_wrapped_operand(change) {
                    change.start_of_token_column = change.start_of_token_column.wrapping_sub(2);
                }
            }
            self.align(Strategy::Normal, acs, false, |change, next| {
                (change.tok.is(TT::ConditionalExpr)
                    && change.tok.is(Kind::Question)
                    && next
                        .is_some_and(|next| next.newlines_before == 0 && !next.is_trailing_comment))
                    || is_wrapped_operand(change)
            });
        }
    }

    pub(super) fn align_trailing_comments(&mut self) {
        let style = self.style;
        let options = style.align_trailing_comments;
        if options.kind == TrailingCommentsAlignmentKinds::Never {
            return;
        }
        let size = self.changes.len();
        let column_limit = style.column_limit;
        let mut min_column = 0_i32;
        let mut max_column = i32::MAX;
        let mut newlines = 0_i32;
        let mut start_of_sequence = 0;
        let mut break_before_next = false;
        let mut is_in_pp = self
            .changes
            .first()
            .is_some_and(|change| change.tok.is(Kind::Hash));
        let newline_threshold = if options.kind == TrailingCommentsAlignmentKinds::Always {
            options.over_empty_lines.wrapping_add(1).cast_signed()
        } else {
            1
        };

        for index in 0..size {
            let Some(change) = self.changes.get(index) else {
                break;
            };
            if change.start_of_block_comment.is_some() {
                continue;
            }
            let tok = change.tok;
            let newlines_before = change.newlines_before;
            let is_trailing_comment = change.is_trailing_comment;
            if newlines_before != 0 {
                newlines = newlines.wrapping_add_unsigned(newlines_before);
                let was_in_pp = is_in_pp;
                is_in_pp = tok.is(Kind::Hash)
                    || (is_in_pp && is_trailing_comment)
                    || change.continues_pp_directive;
                if is_in_pp != was_in_pp && !options.align_pp_and_not_pp {
                    self.align_comments(start_of_sequence, index, min_column.cast_unsigned());
                    min_column = 0;
                    max_column = i32::MAX;
                    start_of_sequence = index;
                    newlines = 0;
                }
            }
            if !is_trailing_comment {
                continue;
            }

            let Some(change) = self.changes.get(index) else {
                break;
            };
            let token_length = change.token_length;

            if options.kind == TrailingCommentsAlignmentKinds::Leave {
                let original_spaces = change
                    .range_end
                    .wrapping_sub(change.range_start)
                    .wrapping_sub(tok.last_newline_offset.get());
                let restored_line_length = change
                    .start_of_token_column
                    .wrapping_add(token_length)
                    .wrapping_add(original_spaces);
                if restored_line_length >= column_limit && column_limit > 0 {
                    break;
                }
                let spaces = if newlines_before > 0 {
                    tok.original_column.get()
                } else {
                    original_spaces
                };
                self.set_spaces(index, spaces);
                continue;
            }

            let change_min_column = change.start_of_token_column.cast_signed();
            let mut change_max_column = if !change.create_replacement {
                change_min_column
            } else if column_limit == 0 {
                i32::MAX
            } else if column_limit >= token_length {
                (column_limit - token_length).cast_signed()
            } else {
                change_min_column
            };

            if self
                .changes
                .get(index + 1)
                .is_some_and(|next| next.continues_pp_directive)
                && change_max_column >= 2
            {
                change_max_column -= 2;
            }

            let mut was_aligned_with_start_of_next_line = false;
            if newlines_before >= 1
                && let Some((change, following)) = self
                    .changes
                    .get_mut(index..)
                    .and_then(<[_]>::split_first_mut)
                && let Some(next_end) = following
                    .iter()
                    .find(|next| next.tok.is_not(Kind::Comment))
                    .map(|next| next.range_end)
            {
                let comment_column = spelling_column(self.code, change.range_end);
                let next_column = spelling_column(self.code, next_end);
                if change.aligned_to.is_none() {
                    change.aligned_to = tok.get_previous(Kind::Comment);
                }
                was_aligned_with_start_of_next_line = comment_column == next_column
                    || comment_column == next_column.wrapping_add(style.indent_width);
            }

            let previous = index
                .checked_sub(1)
                .and_then(|before| self.changes.get(before));
            if newlines_before == 0 && previous.is_some_and(|change| ends_scope(change.tok)) {
                self.align_comments(start_of_sequence, index, min_column.cast_unsigned());
                min_column = 0;
                max_column = i32::MAX;
                start_of_sequence = index + 1;
            } else if break_before_next
                || newlines > newline_threshold
                || (change_min_column > max_column || change_max_column < min_column)
                || (newlines_before == 1
                    && previous.is_some_and(|change| !change.is_trailing_comment))
                || was_aligned_with_start_of_next_line
            {
                self.align_comments(start_of_sequence, index, min_column.cast_unsigned());
                min_column = change_min_column;
                max_column = change_max_column;
                start_of_sequence = index;
            } else {
                min_column = min_column.max(change_min_column);
                max_column = max_column.min(change_max_column);
            }
            break_before_next = index == 0
                || newlines_before > 1
                || (newlines_before == 1 && start_of_sequence == index);
            newlines = 0;
        }
        self.align_comments(start_of_sequence, size, min_column.cast_unsigned());
    }

    fn align_comments(&mut self, start: usize, end: usize, column: u32) {
        for index in start..end {
            let Some(change) = self.changes.get(index) else {
                break;
            };
            let mut shift = 0_i32;
            if change.is_trailing_comment {
                shift = column
                    .wrapping_sub(change.start_of_token_column)
                    .cast_signed();
            }
            if let Some(block_comment) = change
                .start_of_block_comment
                .and_then(|start| self.changes.get(start))
            {
                shift = block_comment
                    .start_of_token_column
                    .wrapping_add_signed(change.indentation_offset)
                    .wrapping_sub(change.start_of_token_column)
                    .cast_signed();
            }
            if shift <= 0 {
                continue;
            }
            let spaces = change.spaces.wrapping_add(shift);
            self.set_spaces(index, spaces.cast_unsigned());
        }
    }

    pub(super) fn align_escaped_newlines(&mut self) {
        let align = self.style.align_escaped_newlines;
        if align == EscapedNewlineAlignmentStyle::DontAlign {
            return;
        }
        let with_last_line = align == EscapedNewlineAlignmentStyle::LeftWithLastLine;
        let align_left = align == EscapedNewlineAlignmentStyle::Left || with_last_line;
        let max_column = self.style.column_limit;
        let initial_end_of_line = if align_left { 0 } else { max_column };
        let mut max_end_of_line = initial_end_of_line;
        let mut start_of_macro = 0;
        for index in 1..self.changes.len() {
            let Some(change) = self.changes.get(index) else {
                break;
            };
            if change.newlines_before == 0 && (!with_last_line || change.tok.is_not(Kind::Eof)) {
                continue;
            }
            let in_pp_directive = change.continues_pp_directive;
            let backslash_column = change.previous_end_of_token_column.wrapping_add(2);
            if in_pp_directive
                || (with_last_line && (max_column == 0 || backslash_column <= max_column))
            {
                max_end_of_line = max_end_of_line.max(backslash_column);
            }
            if !in_pp_directive {
                self.align_macro_newlines(start_of_macro + 1, index, max_end_of_line);
                max_end_of_line = initial_end_of_line;
                start_of_macro = index;
            }
        }
        self.align_macro_newlines(start_of_macro + 1, self.changes.len(), max_end_of_line);
    }

    fn align_macro_newlines(&mut self, start: usize, end: usize, column: u32) {
        for change in self.changes.iter_mut().take(end).skip(start) {
            if change.newlines_before > 0 {
                let is_too_long = change.previous_end_of_token_column.wrapping_add(1) > column;
                change.escaped_newline_column = if is_too_long { 0 } else { column };
            }
        }
    }
}
