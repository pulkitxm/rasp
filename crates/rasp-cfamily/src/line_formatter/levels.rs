/*! The indent of each level, ported from `clang/lib/Format/UnwrappedLineFormatter.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::kinds::{Kind, Kw, TT};
use crate::line::{Line, LineType};
use crate::style::{FormatStyle, IndentGotoLabelStyle, PPDirectiveIndentStyle};
use crate::token::OptTok;

pub(super) const MAX_LEVEL: u32 = 1 << 20;

pub(super) struct LevelIndentTracker<'s> {
    style: &'s FormatStyle,
    additional_indent: u32,
    indent_for_level: Vec<i32>,
    offset: i32,
    indent: u32,
}

impl<'s> LevelIndentTracker<'s> {
    pub(super) fn new(style: &'s FormatStyle, start_level: u32, additional_indent: u32) -> Self {
        let indent_for_level = (0..start_level.min(MAX_LEVEL))
            .map(|level| {
                style
                    .indent_width
                    .wrapping_mul(level)
                    .wrapping_add(additional_indent)
                    .cast_signed()
            })
            .collect();
        Self {
            style,
            additional_indent,
            indent_for_level,
            offset: 0,
            indent: 0,
        }
    }

    pub(super) fn indent(&self) -> u32 {
        self.indent
    }

    pub(super) fn next_line(&mut self, line: Line<'_>) {
        let style = self.style;
        self.offset = self.indent_offset(line);
        let level = line.level.get();
        if level > MAX_LEVEL {
            self.indent = 0;
            return;
        }
        let pp_level = line.pp_level.get();
        let level_count = level as usize + 1;
        if level_count > self.indent_for_level.len() {
            self.indent_for_level.resize(level_count, -1);
        }
        let in_pp_directive = line.in_pp_directive.get();
        let is_comment_above = line.is(LineType::CommentAbovePPDirective);
        let body_indent = level
            .wrapping_sub(pp_level)
            .wrapping_mul(style.indent_width);
        if style.indent_pp_directives == PPDirectiveIndentStyle::Leave
            && (in_pp_directive || is_comment_above)
        {
            self.indent = if line.in_macro_body.get() {
                body_indent.wrapping_add(self.additional_indent)
            } else {
                line.first.original_column.get()
            };
        } else if style.indent_pp_directives != PPDirectiveIndentStyle::None
            && (in_pp_directive
                || (style.indent_pp_directives == PPDirectiveIndentStyle::BeforeHash
                    && is_comment_above))
        {
            let pp_indent_width =
                u32::try_from(style.pp_indent_width).unwrap_or(style.indent_width);
            self.indent = if line.in_macro_body.get() {
                pp_level
                    .wrapping_mul(pp_indent_width)
                    .wrapping_add(body_indent)
            } else {
                level.wrapping_mul(pp_indent_width)
            }
            .wrapping_add(self.additional_indent);
        } else {
            if !in_pp_directive {
                self.indent_for_level.truncate(level_count);
            }
            self.indent = self.indent_of(level);
        }
        let indent = self.indent.wrapping_add_signed(self.offset);
        if !indent.cast_signed().is_negative() {
            self.indent = indent;
        }
        if line.is_continuation.get() {
            self.indent = level
                .wrapping_mul(style.indent_width)
                .wrapping_add(style.continuation_indent_width);
        }
    }

    pub(super) fn adjust_to_unmodified_line(&mut self, line: Line<'_>) {
        if line.in_pp_directive.get() || line.is_continuation.get() {
            return;
        }
        let Some(level_indent) = self.indent_for_level.get_mut(line.level.get() as usize) else {
            return;
        };
        if line.first.is(Kind::Comment) && *level_indent != -1 {
            return;
        }
        let mut indent = line.first.original_column.get().cast_signed();
        if indent.wrapping_sub(self.offset) >= 0 {
            indent = indent.wrapping_sub(self.offset);
        }
        *level_indent = indent;
    }

    fn indent_offset(&self, line: Line<'_>) -> i32 {
        let root = line.first;
        if self.style.indent_goto_labels == IndentGotoLabelStyle::HalfIndent
            && root.nxt().is(TT::GotoLabelColon)
        {
            return (self.style.indent_width / 2).wrapping_neg().cast_signed();
        }
        if line.is(LineType::AccessModifier)
            || root.is_access_specifier(false)
            || root.is_objc_access_specifier()
            || (root.is_one_of((Kw::Signals, Kw::Qsignals)) && root.nxt().is(Kind::Colon))
        {
            return if self.style.indent_access_modifiers {
                self.style.indent_width.wrapping_neg().cast_signed()
            } else {
                self.style.access_modifier_offset
            };
        }
        0
    }

    fn indent_of(&self, level: u32) -> u32 {
        let mut added = 0_u32;
        let known = self.indent_for_level.iter().take(level as usize + 1);
        for indent in known.rev() {
            if *indent != -1 {
                return indent.cast_unsigned().wrapping_add(added);
            }
            added = added.wrapping_add(self.style.indent_width);
        }
        added.wrapping_sub(self.style.indent_width)
    }
}
