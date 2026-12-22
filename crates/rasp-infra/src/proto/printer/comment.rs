/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::borrow::Cow;

use super::super::doc::When;
use super::super::token::{TokenId, TokenKind};
use super::super::trivia::Run;
use super::{Gap, Printer};

const TAB: usize = 8;
const BLANKS: [char; 2] = [' ', '\t'];

struct Spacing {
    gap: Gap,
    after: Gap,
    newlines: usize,
    blanks: bool,
    own_line: bool,
    previous: Option<Previous>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Previous {
    Line,
    Block,
}

impl Spacing {
    fn new(gap: Gap) -> Self {
        Self {
            gap,
            after: match gap {
                Gap::Space => Gap::Space,
                Gap::Preserve | Gap::PreserveTight | Gap::Inline => Gap::None,
                _ => Gap::Softline,
            },
            newlines: 0,
            blanks: false,
            own_line: false,
            previous: None,
        }
    }

    fn is_inline(&self) -> bool {
        matches!(
            self.gap,
            Gap::Space | Gap::Inline | Gap::Preserve | Gap::PreserveTight
        )
    }

    fn inherit(&self, base: Gap, spaced: bool) -> Gap {
        if spaced && matches!(self.gap, Gap::Preserve | Gap::PreserveTight) {
            Gap::Space
        } else {
            base
        }
    }

    fn separate(&self, base: Gap) -> Gap {
        if self.newlines >= 2 && !self.is_inline() {
            Gap::Blankline
        } else if self.previous == Some(Previous::Line) {
            Gap::Newline
        } else {
            base
        }
    }

    fn before(&self, is_line: bool) -> Gap {
        let spaced = self.blanks || self.newlines > 0;
        let forced = is_line && self.is_inline() && self.gap != Gap::PreserveTight;
        if self.previous.is_some() {
            let gap = self.separate(self.inherit(self.after, spaced));
            return if forced && gap == Gap::None {
                Gap::Space
            } else {
                gap
            };
        }
        match self.gap {
            _ if forced => Gap::Space,
            Gap::Inline => Gap::Space,
            Gap::PreserveTight => Gap::PreserveTight,
            gap => self.inherit(gap, spaced),
        }
    }

    fn finish(&self, pair: bool) -> Gap {
        let newline = self.gap == Gap::Newline;
        let line = self.previous == Some(Previous::Line);
        if newline && !line && self.newlines == 0 && self.own_line && pair {
            return Gap::Space;
        }
        self.separate(self.inherit(self.after, self.blanks))
    }
}

impl<'a> Printer<'_, 'a> {
    pub(super) fn flush(&mut self, gap: Gap) {
        let mut pending = std::mem::take(&mut self.pending);
        let mut spacing = Spacing::new(gap);
        for id in &pending {
            match self.tokens.kind(*id) {
                TokenKind::Space if self.is_newline(*id) => {
                    spacing.newlines += 1;
                    spacing.own_line = spacing.own_line || spacing.previous.is_none();
                }
                TokenKind::Space => spacing.blanks = true,
                TokenKind::Comment => {
                    let is_line = self.is_line_comment(*id);
                    self.gap(spacing.before(is_line));
                    spacing.newlines = 0;
                    spacing.blanks = false;
                    spacing.previous = Some(if is_line && !spacing.is_inline() {
                        Previous::Line
                    } else {
                        Previous::Block
                    });
                    if is_line && spacing.is_inline() {
                        self.line_as_block(*id);
                    } else {
                        self.comment(*id);
                    }
                }
                _ => {}
            }
        }
        if spacing.previous.is_some() {
            self.gap(spacing.finish(self.context.comments.pair_leading));
        } else {
            self.gap(gap);
        }
        pending.clear();
        self.pending = pending;
    }

    pub(super) fn trailing(&mut self, run: Run) {
        for id in run.ids() {
            if self.tokens.kind(id) != TokenKind::Comment {
                continue;
            }
            let is_line = self.is_line_comment(id);
            if !is_line && self.context.comments.trailing_on_new_line {
                self.gap(Gap::Newline);
            } else {
                self.gap(Gap::Space);
            }
            if is_line && self.context.comments.line_to_block {
                self.line_as_block(id);
            } else {
                self.comment(id);
                if is_line {
                    self.gap(Gap::Newline);
                }
            }
        }
    }

    pub(super) fn flush_slot(&mut self) {
        let newlines = self
            .pending
            .iter()
            .take_while(|id| self.tokens.kind(**id) != TokenKind::Comment)
            .filter(|id| self.is_newline(**id))
            .count();
        self.flush(if newlines >= 2 {
            Gap::Blankline
        } else {
            Gap::Newline
        });
    }

    pub(super) fn comments_before_close(&mut self, comments: Run, blank: bool) {
        let mut pending = std::mem::take(&mut self.pending);
        for id in pending.drain(..) {
            if self.tokens.kind(id) == TokenKind::Comment {
                self.gap(Gap::Newline);
                self.comment(id);
            }
        }
        self.pending = pending;
        let mut gap = if blank { Gap::Blankline } else { Gap::Newline };
        let mut newlines = 0;
        for id in comments.ids() {
            if self.is_newline(id) {
                newlines += 1;
            }
            if self.tokens.kind(id) != TokenKind::Comment {
                continue;
            }
            self.gap(if newlines >= 2 { Gap::Blankline } else { gap });
            self.comment(id);
            newlines = 0;
            gap = Gap::Newline;
        }
    }

    fn line_as_block(&mut self, id: TokenId) {
        let text = self.tokens.text(id).trim_end_matches(BLANKS);
        let body = text.strip_prefix("//").unwrap_or(text);
        self.doc.text(format!("/*{} */", body.replace("*/", "* /")));
    }

    fn comment(&mut self, id: TokenId) {
        let text = self.tokens.text(id).trim_end_matches(BLANKS);
        if self.is_line_comment(id) || !text.contains('\n') {
            self.doc.text(text);
        } else {
            self.block_comment(text);
        }
    }

    fn block_comment(&mut self, text: &'a str) {
        let mut lines = text.split('\n');
        let first = lines.next().unwrap_or_default();
        let mut lines: Vec<&'a str> = lines.collect();
        let style = Style::of(&lines);
        let standalone = lines
            .last()
            .is_some_and(|line| line.trim_matches(BLANKS) == "*/");
        if standalone {
            lines.pop();
        }
        self.doc.text(first.trim_end_matches(BLANKS));
        let mut breaks = 0;
        for line in lines {
            breaks += 1;
            if let Some(content) = style.line(line) {
                self.doc.line(breaks, When::Always);
                self.doc.text(content);
                breaks = 0;
            }
        }
        if standalone {
            self.doc.line(breaks + 1, When::Always);
            self.doc.text(style.closing());
        }
    }
}

enum Style {
    Prefixed(u8),
    Plain(usize),
}

impl Style {
    fn of(lines: &[&str]) -> Self {
        let mut prefix = None;
        let mut indent: Option<usize> = None;
        for line in lines {
            let trimmed = line.trim_start_matches(BLANKS);
            if trimmed == "*/" {
                continue;
            }
            if !trimmed.is_empty() {
                let own = visual_indent(line);
                indent = Some(indent.map_or(own, |indent| indent.min(own)));
            }
            let byte = trimmed.bytes().next().filter(u8::is_ascii_punctuation);
            prefix = match prefix {
                None => Some(byte),
                Some(seen) if seen == byte => Some(seen),
                Some(_) => Some(None),
            };
        }
        prefix
            .flatten()
            .map_or(Self::Plain(indent.unwrap_or_default()), Self::Prefixed)
    }

    fn line<'a>(&self, line: &'a str) -> Option<Cow<'a, str>> {
        let trimmed = line.trim_matches(BLANKS);
        if trimmed.is_empty() {
            return None;
        }
        match self {
            Self::Prefixed(_) => Some(Cow::Owned(format!(" {trimmed}"))),
            Self::Plain(indent) => {
                let line = unindent(line.trim_end_matches(BLANKS), *indent);
                Some(Cow::Owned(format!("   {line}")))
            }
        }
    }

    fn closing(&self) -> &'static str {
        match self {
            Self::Prefixed(b'*') => " */",
            _ => "*/",
        }
    }
}

fn advance(column: usize, c: char) -> Option<usize> {
    match c {
        ' ' => Some(column + 1),
        '\t' => Some(column + TAB - column % TAB),
        _ => None,
    }
}

fn visual_indent(line: &str) -> usize {
    let mut column = 0;
    for c in line.chars() {
        let Some(next) = advance(column, c) else {
            break;
        };
        column = next;
    }
    column
}

fn unindent(line: &str, indent: usize) -> Cow<'_, str> {
    let mut column = 0;
    let mut rest = line.chars();
    while column < indent {
        let mut ahead = rest.clone();
        let Some(next) = ahead.next().and_then(|c| advance(column, c)) else {
            break;
        };
        column = next;
        rest = ahead;
    }
    if column > indent {
        Cow::Owned(format!("{}{}", " ".repeat(column - indent), rest.as_str()))
    } else {
        Cow::Borrowed(rest.as_str())
    }
}
