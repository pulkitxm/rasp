/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use crate::limit;
use crate::proto::{TokenId, TokenKind, Tokens};

type Paragraph = Vec<TokenId>;

pub(super) struct Leading {
    comments: HashMap<TokenId, Paragraph>,
}

struct Tracker<'t> {
    tokens: &'t Tokens<'t>,
    leading: HashMap<TokenId, Paragraph>,
    tracked: Vec<Paragraph>,
    current: Paragraph,
    previous: Option<TokenId>,
    first_on_same_line: bool,
}

impl Leading {
    pub(super) fn new(tokens: &Tokens<'_>) -> Self {
        let mut tracker = Tracker {
            tokens,
            leading: HashMap::new(),
            tracked: Vec::new(),
            current: Vec::new(),
            previous: None,
            first_on_same_line: false,
        };
        for token in tokens.ids() {
            if limit::step() {
                break;
            }
            match tokens.kind(token) {
                TokenKind::Comment => tracker.comment(token),
                TokenKind::Space => tracker.space(token),
                _ => tracker.other(token),
            }
        }
        Self {
            comments: tracker.leading,
        }
    }

    pub(super) fn text(&self, tokens: &Tokens<'_>, token: TokenId) -> String {
        let mut output = String::new();
        for part in self.comments.get(&token).into_iter().flatten() {
            let text = tokens.text(*part);
            if let Some(line) = text.strip_prefix("//") {
                output.push_str(line);
            } else if let Some(block) = text.strip_prefix("/*") {
                push_block(&mut output, block.strip_suffix("*/").unwrap_or(block));
            } else {
                output.push_str(text);
            }
        }
        output
    }
}

fn push_block(output: &mut String, block: &str) {
    for (index, line) in block.split_inclusive('\n').enumerate() {
        if index == 0 {
            output.push_str(line);
            continue;
        }
        let line = line.trim_start_matches(|c: char| c != '\n' && c.is_whitespace());
        output.push_str(line.strip_prefix('*').unwrap_or(line));
    }
}

impl Tracker<'_> {
    fn on_one_line(&self, before: TokenId, after: TokenId) -> bool {
        !self.between(before, after).contains(&b'\n')
    }

    fn newlines(&self, before: TokenId, after: TokenId) -> usize {
        let parts = self.between(before, after).split(|byte| *byte == b'\n');
        parts.count().saturating_sub(1)
    }

    fn between(&self, before: TokenId, after: TokenId) -> &[u8] {
        let start = self.tokens.leaf_span(before).end.saturating_sub(1);
        let end = self.tokens.leaf_span(after).start;
        let text = self.tokens.source().as_bytes();
        text.get(start..end).unwrap_or_default()
    }

    fn close(&mut self) {
        let paragraph = std::mem::take(&mut self.current);
        if paragraph
            .iter()
            .any(|token| self.tokens.kind(*token) == TokenKind::Comment)
        {
            self.tracked.push(paragraph);
        }
    }

    fn comment(&mut self, token: TokenId) {
        if !self.tokens.text(token).starts_with("//") {
            self.close();
            self.current.push(token);
            self.close();
            return;
        }
        self.current.push(token);
        if self.current.len() > 1 {
            return;
        }
        if self
            .previous
            .is_some_and(|previous| self.on_one_line(previous, token))
        {
            self.close();
            self.first_on_same_line = true;
        }
    }

    fn space(&mut self, token: TokenId) {
        let Some(last) = self.current.last() else {
            return;
        };
        if !self.tokens.text(token).ends_with('\n') {
            return;
        }
        if self.tokens.text(*last).ends_with('\n') {
            self.close();
        } else {
            self.current.push(token);
        }
    }

    fn donates(&self, previous: Option<TokenId>, token: TokenId) -> bool {
        let Some(previous) = previous else {
            return false;
        };
        if self.first_on_same_line {
            return true;
        }
        let Some(first) = self.tracked.first() else {
            return false;
        };
        let (Some(start), Some(end)) = (first.first(), first.last()) else {
            return false;
        };
        self.newlines(previous, *start) < 2
            && (self.tracked.len() > 1
                || matches!(self.tokens.text(token), ")" | "]" | "}")
                || self.newlines(*end, token) > 1)
    }

    fn other(&mut self, token: TokenId) {
        self.close();
        let previous = self.previous.replace(token);
        if self.tracked.is_empty() {
            return;
        }
        if self.donates(previous, token) {
            self.tracked.remove(0);
        }
        if let Some(last) = self.tracked.pop()
            && last
                .last()
                .is_some_and(|end| self.newlines(*end, token) == 1)
        {
            self.leading.insert(token, last);
        }
        self.first_on_same_line = false;
        self.tracked.clear();
    }
}
