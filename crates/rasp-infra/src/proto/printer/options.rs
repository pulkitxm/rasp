/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::tree::{CompactOption, CompactOptions};
use super::super::trivia::Scope;
use super::{Close, Gap, Printer};

impl Printer<'_, '_> {
    pub(super) fn compact_options(&mut self, options: Option<&CompactOptions>) {
        let Some(options) = options else { return };
        let (open, close) = self.tokens.ends(options.brackets);
        let scope = self.trivia.take_scope(Some(open));
        let entries = &options.entries;
        let commented = !self.commented_trailing(open).is_empty()
            || entries
                .first()
                .is_some_and(|item| self.has_leading_comment(item.value.path.start))
            || (0..entries.len()).any(|index| scope.slot(index).has_comment(self.tokens));
        let saved = self.context;
        match entries.as_slice() {
            [item] if !commented => {
                self.context.comments.line_to_block = true;
                self.token(open, Gap::Space);
                self.hold(scope.slot(0));
                self.option(&item.value, Gap::None, false);
                self.hold(scope.slot(1));
                self.flush(Gap::Inline);
                self.token(close, Gap::Inline);
            }
            [] if !commented => {
                self.token(open, Gap::Space);
                self.hold(scope.slot(0));
                self.token(close, Gap::None);
            }
            _ => self.broken_options(options, &scope),
        }
        self.context = saved;
    }

    fn broken_options(&mut self, options: &CompactOptions, scope: &Scope) {
        let (open, close) = self.tokens.ends(options.brackets);
        self.context.comments.trailing_on_new_line = true;
        self.context.comments.pair_leading = false;
        self.open_broken(open, Gap::Space);
        let comments = self.close_comments(close);
        self.indented(|printer| {
            printer.open_rest(open);
            let mut comma = None;
            for (index, item) in options.entries.iter().enumerate() {
                printer.separator(comma);
                printer.hold(scope.slot(index));
                printer.option(&item.value, scope.gap_before(index), true);
                comma = item.delimiter;
            }
            printer.hold(scope.slot(options.entries.len()));
            printer.before_close(&comments, scope);
        });
        self.flush(Gap::None);
        self.close(close, self.tokens.text(close), &comments);
    }

    fn option(&mut self, option: &CompactOption, gap: Gap, broken: bool) {
        self.path(Some(option.path), gap);
        if let Some(equals) = option.equals {
            self.token(equals, Gap::Space);
            let saved = self.context;
            self.context.indent_strings = true;
            self.context.path_is_value = broken;
            self.expr(&option.value, Gap::Space);
            self.context = saved;
        }
    }

    pub(super) fn before_close(&mut self, close: &Close, scope: &Scope) {
        if !close.comments.is_empty() {
            self.comments_before_close(close.comments, scope.blank_before_close);
        } else if self.pending_has_comments() {
            self.flush_slot();
        }
    }
}
