/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod comment;
mod decl;
mod expr;
mod literal;
mod options;
mod order;
mod path;

pub(super) use order::{Rank, rank};

use super::doc::{Doc, Gap, When};
use super::keyword::Keyword;
use super::token::{TokenId, TokenKind, Tokens};
use super::tree::File;
use super::trivia::{Attached, Run, Scope, Trivia, is_newline};

#[derive(Debug, Clone, Copy, Default)]
struct Comments {
    line_to_block: bool,
    trailing_on_new_line: bool,
    pair_leading: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct Context {
    comments: Comments,
    indent_strings: bool,
    path_is_value: bool,
}

struct Printer<'f, 'a> {
    tokens: &'f Tokens<'a>,
    trivia: Trivia,
    doc: Doc<'a>,
    pending: Vec<TokenId>,
    context: Context,
}

struct Close {
    comments: Run,
    trailing: Run,
}

pub(super) fn print(file: &File<'_>) -> String {
    let tokens = &file.tokens;
    let mut printer = Printer {
        tokens,
        trivia: Trivia::new(tokens),
        doc: Doc::default(),
        pending: Vec::new(),
        context: Context::default(),
    };
    let scope = printer.trivia.take_scope(None);
    if file.decls.is_empty() && !scope.has_comments(tokens) {
        return String::new();
    }
    printer.file(&file.decls, &scope);
    let length = tokens.source().len();
    printer
        .doc
        .render(length.saturating_add(length.div_ceil(8)))
}

impl<'a> Printer<'_, 'a> {
    fn indented(&mut self, body: impl FnOnce(&mut Self)) {
        let open = self.doc.open_indent();
        body(self);
        self.doc.close(open);
    }

    fn grouped(&mut self, body: impl FnOnce(&mut Self)) {
        let open = self.doc.open_group();
        self.indented(|printer| {
            printer.doc.line(1, When::Broken);
            body(printer);
        });
        self.doc.line(1, When::Broken);
        self.doc.close(open);
    }

    fn gap(&mut self, gap: Gap) {
        self.doc.gap(gap);
    }

    fn token(&mut self, id: TokenId, gap: Gap) {
        let text = self.tokens.text(id);
        self.token_as(id, gap, text);
    }

    fn token_as(&mut self, id: TokenId, gap: Gap, text: &'a str) {
        let attached = self.trivia.token(id);
        if let Some(attached) = attached {
            self.hold(attached.leading);
        }
        if !text.is_empty() {
            if attached.is_some() {
                self.flush(gap);
            } else {
                self.gap(gap);
            }
            self.doc.text(text);
        }
        if let Some(attached) = attached {
            self.trailing(attached.trailing);
        }
    }

    fn optional(&mut self, id: Option<TokenId>, gap: Gap) {
        if let Some(id) = id {
            self.token(id, gap);
        }
    }

    fn token_without_trailing(&mut self, id: TokenId, gap: Gap) -> Run {
        self.open_as(id, gap, self.tokens.text(id))
    }

    fn open_as(&mut self, id: TokenId, gap: Gap, text: &'a str) -> Run {
        let trailing = self.commented_trailing(id);
        if trailing.is_empty() {
            self.token_as(id, gap, text);
            return Run::default();
        }
        if let Some(attached) = self.trivia.token(id) {
            self.hold(attached.leading);
        }
        self.flush(gap);
        self.doc.text(text);
        trailing
    }

    fn hold(&mut self, run: Run) {
        self.pending.extend(run.ids());
    }

    fn hold_slots(&mut self, scope: &Scope, from: usize) {
        for slot in scope.slots.iter().skip(from) {
            self.hold(*slot);
        }
    }

    fn pending_has_comments(&self) -> bool {
        self.pending
            .iter()
            .any(|id| self.tokens.kind(*id) == TokenKind::Comment)
    }

    fn commented_trailing(&self, id: TokenId) -> Run {
        self.trivia
            .token(id)
            .map(|attached| attached.trailing)
            .filter(|run| run.has_comment(self.tokens))
            .unwrap_or_default()
    }

    fn has_leading_comment(&self, id: TokenId) -> bool {
        self.trivia
            .token(id)
            .is_some_and(|attached| attached.leading.has_comment(self.tokens))
    }

    fn close_comments(&self, id: TokenId) -> Close {
        let Attached { leading, trailing } = self.trivia.token(id).unwrap_or_default();
        if leading.has_comment(self.tokens) {
            Close {
                comments: leading,
                trailing,
            }
        } else {
            Close {
                comments: Run::default(),
                trailing: Run::default(),
            }
        }
    }

    fn close(&mut self, id: TokenId, text: &'a str, close: &Close) {
        if close.comments.is_empty() {
            self.token_as(id, Gap::Newline, text);
        } else {
            self.gap(Gap::Newline);
            self.doc.text(text);
            self.trailing(close.trailing);
        }
    }

    fn scope_has_comments(&self, bracket: TokenId) -> bool {
        let commented = |run: Run| run.has_comment(self.tokens);
        let (open, close) = self.tokens.ends(bracket);
        if !self.commented_trailing(open).is_empty() || self.has_leading_comment(close) {
            return true;
        }
        let mut children = self.tokens.children(bracket);
        while let Some(id) = children.next(self.tokens) {
            if let Some(attached) = self.trivia.token(id)
                && (commented(attached.leading) || commented(attached.trailing))
            {
                return true;
            }
        }
        false
    }

    fn is_line_comment(&self, id: TokenId) -> bool {
        self.tokens.is(id, Keyword::LineComment)
    }

    fn is_newline(&self, id: TokenId) -> bool {
        is_newline(self.tokens, id)
    }
}
