/*! Ported from `src/tools/rustfmt/src/missed_spans.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::bug;
use crate::bug::Cut;
use crate::comment::{CodeCharKind, CommentCodeSlices, is_last_comment_block, rewrite_comment};
use crate::config::StyleEdition;
use crate::count::Count;
use crate::shape::{Indent, Shape};
use crate::source_map::SnippetProvider;
use crate::syntax::span::{BytePos, Span};
use crate::utils::{count_newlines, last_line_width, mk_sp};
use crate::visitor::FmtVisitor;

struct SnippetStatus {
    line_start: usize,
    last_wspace: Option<usize>,
}

impl FmtVisitor<'_> {
    fn output_at_start(&self) -> bool {
        self.buffer.is_empty()
    }

    pub(crate) fn format_missing(&mut self, end: BytePos) {
        let missing_snippet = self.snippet(mk_sp(self.last_pos, end));
        if missing_snippet.trim() == ";" {
            self.push_str(";");
            self.last_pos = end;
            return;
        }
        self.format_missing_inner(end, |this, last_snippet, _| this.push_str(last_snippet));
    }

    pub(crate) fn format_missing_with_indent(&mut self, end: BytePos) {
        self.format_missing_indent(end, true);
    }

    pub(crate) fn format_missing_no_indent(&mut self, end: BytePos) {
        self.format_missing_indent(end, false);
    }

    fn format_missing_indent(&mut self, end: BytePos, should_indent: bool) {
        let config = self.config;
        self.format_missing_inner(end, |this, last_snippet, snippet| {
            this.push_str(last_snippet.trim_end());
            if last_snippet == snippet && !this.output_at_start() {
                this.push_str("\n");
            }
            if should_indent {
                let indent = this.block_indent.to_string(config);
                this.push_str(&indent);
            }
        });
    }

    fn format_missing_inner<F: Fn(&mut FmtVisitor<'_>, &str, &str)>(
        &mut self,
        end: BytePos,
        process_last_snippet: F,
    ) {
        let start = self.last_pos;

        if start == end {
            if !self.output_at_start() {
                process_last_snippet(self, "", "");
            }
            return;
        }

        if start > end {
            bug::report();
            return;
        }

        self.last_pos = end;
        let span = mk_sp(start, end);
        let snippet = self.snippet(span);

        if start == BytePos(0) && end.0 as usize == snippet.len() && snippet.trim().is_empty() {
            return;
        }

        if snippet.trim().is_empty() {
            self.push_vertical_spaces(count_newlines(snippet));
            process_last_snippet(self, "", snippet);
        } else {
            self.write_snippet(span, &process_last_snippet);
        }
    }

    fn push_vertical_spaces(&mut self, mut newline_count: usize) {
        let offset = self.buffer.chars().rev().take_while(|c| *c == '\n').count();
        let newline_upper_bound = self.config.blank_lines_upper_bound().saturating_add(1);
        let newline_lower_bound = self.config.blank_lines_lower_bound().saturating_add(1);

        if newline_count.plus(offset) > newline_upper_bound {
            if offset >= newline_upper_bound {
                newline_count = 0;
            } else {
                newline_count = newline_upper_bound.minus(offset);
            }
        } else if newline_count.plus(offset) < newline_lower_bound {
            if offset >= newline_lower_bound {
                newline_count = 0;
            } else {
                newline_count = newline_lower_bound.minus(offset);
            }
        }

        self.push_str(&bug::blank('\n', newline_count));
    }

    fn write_snippet(
        &mut self,
        span: Span,
        process_last_snippet: impl Fn(&mut FmtVisitor<'_>, &str, &str),
    ) {
        let snippet = self.snippet(span);
        let mut status = SnippetStatus {
            line_start: 0,
            last_wspace: None,
        };

        for (kind, offset, subslice) in CommentCodeSlices::new(snippet) {
            let newline_count = count_newlines(subslice);
            if CodeCharKind::Comment == kind {
                let before = mk_sp(
                    SnippetProvider::start_pos(),
                    span.lo() + BytePos::from_usize(offset),
                );
                let before = self.snippet(before);
                self.process_comment(&mut status, snippet, before, offset, subslice);
            } else if subslice.trim().is_empty() && newline_count > 0 {
                self.push_vertical_spaces(newline_count);
                status.line_start = offset.plus(subslice.len());
            } else {
                self.process_missing_code(&mut status, snippet, subslice, offset);
            }
        }

        let last_snippet = snippet.cut(status.line_start..);
        process_last_snippet(self, last_snippet, snippet);
    }

    fn process_comment(
        &mut self,
        status: &mut SnippetStatus,
        snippet: &str,
        big_snippet: &str,
        offset: usize,
        subslice: &str,
    ) {
        let last_char = big_snippet
            .chars()
            .rev()
            .find(|rev_c| ![' ', '\t'].contains(rev_c));

        let fix_indent = last_char.is_none_or(|rev_c| ['{', '\n'].contains(&rev_c));
        let mut on_same_line = false;

        let comment_indent = if fix_indent {
            if let Some('{') = last_char {
                self.push_str("\n");
            }
            let indent_str = self.block_indent.to_string(self.config);
            self.push_str(&indent_str);
            self.block_indent
        } else if self.config.style_edition() >= StyleEdition::Edition2024
            && !snippet.starts_with('\n')
        {
            on_same_line = true;
            self.push_str(" ");
            self.block_indent
        } else {
            self.push_str(" ");
            Indent::from_width(
                self.config,
                last_line_width(&self.buffer, self.config.tab_spaces()),
            )
        };

        let comment_shape = Shape::indented(comment_indent, self.config).comment(self.config);

        if on_same_line {
            match subslice.find('\n') {
                None => {
                    self.push_str(subslice);
                }
                Some(offset) if offset.plus(1) == subslice.len() => {
                    self.push_str(subslice.cut(..offset));
                }
                Some(offset) => {
                    let first_line = subslice.cut(..offset);
                    self.push_str(first_line);
                    self.push_str(&comment_indent.to_string_with_newline(self.config));

                    let other_lines = subslice.cut(offset.plus(1)..);
                    let comment_str =
                        rewrite_comment(other_lines, false, comment_shape, self.config)
                            .unwrap_or_else(|_| String::from(other_lines));
                    self.push_str(&comment_str);
                }
            }
        } else {
            let comment_str = rewrite_comment(subslice, false, comment_shape, self.config)
                .unwrap_or_else(|_| String::from(subslice));
            self.push_str(&comment_str);
        }

        status.last_wspace = None;
        status.line_start = offset.plus(subslice.len());

        if status.line_start <= snippet.len() {
            match snippet
                .cut(status.line_start..)
                .chars()
                .find(|c| !(*c == ' ' || *c == '\t'))
            {
                Some('\n' | '\r') => {
                    if !is_last_comment_block(subslice) {
                        self.push_str("\n");
                    }
                }
                _ => self.push_str("\n"),
            }
        }
    }

    fn process_missing_code(
        &mut self,
        status: &mut SnippetStatus,
        snippet: &str,
        subslice: &str,
        offset: usize,
    ) {
        for (mut i, c) in subslice.char_indices() {
            i = i.plus(offset);

            if c == '\n' {
                if let Some(lw) = status.last_wspace {
                    self.push_str(snippet.cut(status.line_start..lw));
                    self.push_str("\n");
                    status.last_wspace = None;
                } else {
                    self.push_str(snippet.cut(status.line_start..=i));
                }

                status.line_start = i.plus(1);
            } else if c.is_whitespace() && status.last_wspace.is_none() {
                status.last_wspace = Some(i);
            } else {
                status.last_wspace = None;
            }
        }

        let mut remaining = snippet.cut(status.line_start..subslice.len().plus(offset));
        status.line_start = subslice.len().plus(offset);

        remaining = remaining.trim();
        if !remaining.is_empty() {
            self.push_str(&self.block_indent.to_string(self.config));
        }

        self.push_str(remaining);
    }
}
