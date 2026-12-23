mod arithm;
mod command;
mod out;
mod stmt;
mod word;

use crate::ast::{Comment, File, Redirect, WordPart};
use crate::options::Style;
use crate::parser::unquoted_word;
use crate::pos::Pos;
use crate::tabwriter::{Aligner, ESCAPE};
use crate::token::Token;
use out::Out;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Space {
    NotRequired,
    Required,
    Written,
}

#[derive(Clone, Copy, Default)]
struct LevelInc {
    inc: bool,
    borrowed: bool,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent printing state"
)]
struct Printer<'a> {
    out: Out,
    to: Option<usize>,
    nested: bool,
    style: Style,
    space: Space,
    want_newline: bool,
    must_newline: bool,
    wrote_semi: bool,
    comments: Vec<&'a Comment>,
    first_line: bool,
    line: u32,
    last_level: usize,
    level: usize,
    incs: Vec<LevelInc>,
    nested_binary: bool,
    keep_param_braces: bool,
    escape_newlines: bool,
    in_let: bool,
    settle_padding: bool,
    hdocs: Vec<&'a Redirect>,
}

pub(crate) fn print(file: &File, style: Style, settle_padding: bool, capacity: usize) -> Vec<u8> {
    let mut printer = Printer::new(
        Out::new(style.keep_padding, capacity + (capacity >> 3)),
        style,
    );
    printer.settle_padding = settle_padding;
    printer.space = Space::Written;
    printer.first_line = !style.minify;
    printer.stmt_list(&file.stmts, &file.last);
    printer.newline(Pos::NONE);
    printer.flush_heredocs();
    printer.flush_comments();
    let width = if style.indent == 0 { 8 } else { style.indent };
    let text = printer.out.buf;
    Aligner::new(width, style.indent == 0, text.len()).finish(&text)
}

fn split_comments<'a>(coms: &mut Vec<&'a Comment>, pos: Pos) -> Vec<&'a Comment> {
    let split = coms.iter().take_while(|com| pos.after(com.hash)).count();
    let rest = coms.split_off(split);
    std::mem::replace(coms, rest)
}

fn hdoc_needs_newline(redir: &Redirect) -> bool {
    let Some(body) = redir.body() else {
        return false;
    };
    if redir.close_pos().is_valid() {
        return false;
    }
    !matches!(body.parts.last(), Some(WordPart::Lit(lit)) if lit.value.ends_with('\n'))
}

impl<'a> Printer<'a> {
    const fn new(out: Out, style: Style) -> Self {
        Self {
            out,
            to: None,
            nested: false,
            style,
            space: Space::NotRequired,
            want_newline: false,
            must_newline: false,
            wrote_semi: false,
            comments: Vec::new(),
            first_line: false,
            line: 0,
            last_level: 0,
            level: 0,
            incs: Vec::new(),
            nested_binary: false,
            keep_param_braces: false,
            escape_newlines: false,
            in_let: false,
            settle_padding: false,
            hdocs: Vec::new(),
        }
    }

    fn raw(&mut self, text: &str) {
        self.out.write(self.to, text.as_bytes());
    }

    fn byte(&mut self, byte: u8) {
        self.out.write(self.to, &[byte]);
    }

    fn put_space(&mut self) {
        self.byte(b' ');
        self.space = Space::Written;
    }

    fn lit(&mut self, text: &str) {
        let plain_tabs = self.to.is_some();
        let special = |byte: &u8| matches!(byte, 0x0b | 0x0c) || (*byte == b'\t' && !plain_tabs);
        if !text.as_bytes().iter().any(special) {
            self.raw(text);
            return;
        }
        let mut escaped = Vec::with_capacity(text.len() + 8);
        for byte in text.as_bytes() {
            if special(byte) {
                escaped.extend([ESCAPE, *byte, ESCAPE]);
            } else {
                escaped.push(*byte);
            }
        }
        self.out.write(self.to, &escaped);
    }

    fn space_pad(&mut self, pos: Pos) {
        let starts_line =
            !self.nested && self.out.cols.as_ref().is_some_and(|cols| cols.line_start);
        if starts_line && self.style.indent == 0 {
            return;
        }
        if self.space == Space::Required {
            self.put_space();
        }
        if self.nested {
            return;
        }
        while self
            .out
            .cols
            .as_ref()
            .is_some_and(|cols| cols.column < pos.col())
        {
            self.byte(b' ');
        }
    }

    const fn wants_newline(&self, pos: Pos, escaping: bool) -> bool {
        if self.must_newline {
            return true;
        }
        if escaping && self.style.minify {
            return false;
        }
        self.want_newline || pos.line() > self.line
    }

    fn escaped_newline(&mut self) {
        if self.space == Space::Required {
            self.put_space();
        }
        self.raw("\\\n");
        self.line += 1;
        self.indent();
    }

    fn escaped_newline_if_wanted(&mut self, pos: Pos) {
        if self.wants_newline(pos, true) {
            self.inc_level();
            self.escaped_newline();
            self.dec_level();
        }
    }

    fn spaced(&mut self, text: &str, pos: Pos) {
        self.space_pad(pos);
        self.lit(text);
        self.space = Space::Required;
    }

    fn spaced_token(&mut self, token: Token, pos: Pos) {
        if self.style.minify {
            self.raw(token.text());
            self.space = Space::NotRequired;
            return;
        }
        self.space_pad(pos);
        self.raw(token.text());
        self.space = Space::Required;
    }

    fn end_reserved(&mut self, word: &str) {
        self.raw(word);
        self.space = Space::Required;
        self.wrote_semi = false;
    }

    fn semi(&mut self) {
        if !self.wrote_semi {
            self.byte(b';');
        }
    }

    fn semi_or_newline(&mut self, word: &str, pos: Pos) {
        if self.wants_newline(Pos::NONE, false) || !self.hdocs.is_empty() {
            self.dedent_unused();
            self.newline(pos);
        } else {
            self.semi();
            if !self.style.minify {
                self.put_space();
            }
            self.advance(pos);
        }
        self.end_reserved(word);
    }

    fn semi_reserved(&mut self, word: &str, pos: Pos) {
        if self.wants_newline(pos, false) {
            self.dedent_unused();
            self.newlines(pos);
        } else {
            self.semi();
            if !self.style.minify {
                self.space_pad(pos);
            }
        }
        self.end_reserved(word);
    }

    fn inc_level(&mut self) {
        let mut inc = LevelInc::default();
        if self.level <= self.last_level || self.incs.is_empty() {
            self.level += 1;
            inc.inc = true;
        } else if let Some(last) = self.incs.last_mut()
            && last.inc
        {
            last.inc = false;
            inc = LevelInc {
                inc: true,
                borrowed: true,
            };
        }
        self.incs.push(inc);
    }

    fn dec_level(&mut self) {
        let Some(inc) = self.incs.pop().filter(|inc| inc.inc) else {
            return;
        };
        if inc.borrowed && self.last_level < self.level {
            if let Some(last) = self.incs.last_mut() {
                last.inc = true;
            }
            return;
        }
        self.level -= 1;
    }

    fn dedent_unused(&mut self) {
        if self.last_level < self.level
            && let Some(last) = self.incs.last_mut()
            && last.inc
        {
            last.inc = false;
            self.level -= 1;
        }
    }

    fn indent(&mut self) {
        if self.style.minify {
            return;
        }
        self.last_level = self.level;
        if self.level == 0 {
            return;
        }
        if self.style.indent == 0 {
            self.byte(ESCAPE);
            for _ in 0..self.level {
                self.byte(b'\t');
            }
            self.byte(ESCAPE);
            return;
        }
        for _ in 0..self.style.indent * self.level {
            self.byte(b' ');
        }
    }

    const fn started_line(&mut self) {
        self.space = Space::Written;
        self.want_newline = false;
        self.must_newline = false;
    }

    fn newline(&mut self, pos: Pos) {
        self.flush_heredocs();
        self.flush_comments();
        self.line_break();
        self.started_line();
        self.advance(pos);
        self.indent();
    }

    fn newlines(&mut self, pos: Pos) {
        if self.first_line && self.comments.is_empty() {
            self.first_line = false;
            return;
        }
        if !self.wants_newline(pos, false) {
            return;
        }
        self.flush_heredocs();
        self.flush_comments();
        self.line_break();
        self.started_line();
        if pos.line() > self.line + 1 && !self.style.minify {
            self.byte(b'\n');
        }
        self.advance(pos);
        self.indent();
    }

    fn line_break(&mut self) {
        let moved = !self.style.minify && self.level != self.last_level;
        self.byte(if moved { 0x0c } else { b'\n' });
    }

    fn advance(&mut self, pos: Pos) {
        self.line = self.line.max(pos.line());
    }

    fn flush_heredocs(&mut self) {
        if self.hdocs.is_empty() {
            return;
        }
        let hdocs = std::mem::take(&mut self.hdocs);
        let mut coms = std::mem::take(&mut self.comments);
        if coms.first().is_some_and(|com| com.hash.line() == self.line) {
            let rest = coms.split_off(1);
            self.comments = std::mem::replace(&mut coms, rest);
            self.flush_comments();
        }
        let level = std::mem::replace(&mut self.level, self.last_level);
        for redir in hdocs {
            self.line += 1;
            self.byte(0x0c);
            self.started_line();
            self.heredoc(redir);
            if let Some(body) = redir.body() {
                self.advance(body.end());
            }
            self.space = Space::NotRequired;
        }
        self.level = level;
        self.comments = coms;
        self.must_newline = true;
    }

    fn heredoc(&mut self, redir: &'a Redirect) {
        let stop = unquoted_word(&redir.word, None).0;
        if redir.op != Token::DashHdoc || self.style.indent != 0 || self.style.minify {
            let to = self.to.take();
            self.hdoc_body(redir);
            self.lit(&stop);
            self.to = to;
            return;
        }
        if let Some(body) = redir.body() {
            let to = self.out.indented(self.to, self.level + 1);
            let mut nested = Printer::new(std::mem::take(&mut self.out), self.style);
            nested.to = Some(to);
            nested.nested = true;
            nested.line = body.pos().line();
            nested.hdoc_body(redir);
            self.out = nested.out;
        }
        self.indent();
        self.lit(&stop);
    }

    fn hdoc_body(&mut self, redir: &'a Redirect) {
        let Some(body) = redir.body() else {
            return;
        };
        match body.parts.as_slice() {
            [WordPart::Lit(lit)] if unquoted_word(&redir.word, None).1 => self.lit(&lit.value),
            parts => self.word_parts(parts, true),
        }
        if hdoc_needs_newline(redir) {
            self.byte(b'\n');
            self.line += 1;
        }
    }

    fn hold_heredocs(&mut self, print: impl FnOnce(&mut Self)) {
        let mut outer = std::mem::take(&mut self.hdocs);
        print(self);
        outer.append(&mut self.hdocs);
        self.hdocs = outer;
    }

    fn flush_comments(&mut self) {
        if self.comments.is_empty() {
            return;
        }
        self.flush_heredocs();
        for (at, com) in std::mem::take(&mut self.comments).into_iter().enumerate() {
            self.first_line = false;
            let line = com.hash.line();
            if self.must_newline || at > 0 || (line > self.line && self.line > 0) {
                self.line_break();
                if line > self.line + 1 {
                    self.byte(b'\n');
                }
                self.indent();
                self.space = Space::Written;
                self.space_pad(com.hash);
            } else if self.space == Space::Required {
                if self.style.keep_padding {
                    self.space_pad(com.hash);
                } else {
                    self.byte(0x0b);
                }
            } else if self.space != Space::Written {
                self.put_space();
            }
            self.advance(com.hash);
            self.byte(b'#');
            self.lit(com.text.trim_end());
            self.want_newline = true;
            self.must_newline = true;
        }
    }

    fn add_comments(&mut self, coms: impl IntoIterator<Item = &'a Comment>) {
        if !self.style.minify {
            self.comments.extend(coms);
            return;
        }
        for com in coms {
            let first = com.hash.col() == 1 && com.hash.line() == 1;
            if !first {
                continue;
            }
            let text = format!("#{}", com.text);
            if crate::lang::shebang(&text).is_some() {
                self.lit(text.trim_end());
                self.byte(b'\n');
                self.line += 1;
            }
        }
    }

    fn hold_comments(&mut self, left: Pos, right: Pos) -> (Vec<&'a Comment>, Vec<&'a Comment>) {
        let mut after = std::mem::take(&mut self.comments);
        self.comments = split_comments(&mut after, left);
        let held = split_comments(&mut after, right);
        (held, after)
    }

    fn held_separate(&mut self, pos: Pos, coms: &mut Vec<&'a Comment>) {
        if pos.line() > self.line {
            self.held_newlines(pos, coms);
            self.space_pad(pos);
        } else if self.space == Space::Required {
            self.put_space();
        }
    }

    fn held_newlines(&mut self, pos: Pos, coms: &mut Vec<&'a Comment>) {
        let before = split_comments(coms, pos);
        self.add_comments(before);
        self.newlines(pos);
    }

    fn closing_comments(&mut self, coms: impl IntoIterator<Item = &'a Comment>) {
        let mut coms = coms.into_iter().peekable();
        if coms.peek().is_some() {
            self.add_comments(coms);
            self.flush_comments();
        }
    }

    const fn right_paren_newline(&self, pos: Pos) -> bool {
        (!self.hdocs.is_empty() || !self.style.minify) && self.wants_newline(pos, false)
    }

    fn right_paren(&mut self, pos: Pos) {
        if self.right_paren_newline(pos) {
            self.dedent_unused();
            self.newlines(pos);
        }
        self.end_reserved(")");
    }
}
