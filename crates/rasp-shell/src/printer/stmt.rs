use super::{Printer, Space};
use crate::ast::{
    ArithmExpr, Command, Comment, LoopBody, LoopForm, Redirect, Stmt, Word, WordPart, stmts_end,
};
use crate::pos::Pos;
use crate::token::Token;

#[derive(Default)]
struct HdocSpan<'a> {
    first: Option<&'a Redirect>,
    end: u32,
    words: Vec<&'a Word>,
}

impl<'a> HdocSpan<'a> {
    fn index(&mut self, expr: &'a ArithmExpr) {
        match expr {
            ArithmExpr::Word(word) => self.words.push(word),
            ArithmExpr::Binary(expr) => {
                self.index(&expr.x);
                self.index(&expr.y);
            }
            ArithmExpr::Unary(expr) => self.index(&expr.x),
            ArithmExpr::Paren(expr) => self.index(&expr.x),
            ArithmExpr::Flags(expr) => self.words.extend(&expr.x),
            ArithmExpr::Call(expr) => {
                for arg in &expr.args {
                    self.index(arg);
                }
            }
        }
    }

    fn visit(&mut self, stmt: &'a Stmt) -> bool {
        match &stmt.cmd {
            Some(Command::Binary(cmd)) => return self.visit(&cmd.x) && self.visit(&cmd.y),
            Some(Command::Call(call)) => {
                for assign in &call.assigns {
                    let elems = assign.array.iter().flat_map(|array| &array.elems);
                    for index in assign
                        .index
                        .iter()
                        .chain(elems.clone().filter_map(|elem| elem.index.as_ref()))
                    {
                        self.index(index);
                    }
                    self.words.extend(&assign.value);
                    self.words
                        .extend(elems.filter_map(|elem| elem.value.as_ref()));
                }
                self.words.extend(&call.args);
            }
            Some(_) => return false,
            None => {}
        }
        for redir in &stmt.redirs {
            self.words.push(&redir.word);
            if redir.is_hdoc() {
                self.first = self.first.or(Some(redir));
                self.end = self.end.max(redir.close_pos().line());
            }
        }
        true
    }
}

fn hdocs_end_before(stmt: &Stmt, closing: Pos) -> bool {
    let mut span = HdocSpan::default();
    if !span.visit(stmt) {
        return false;
    }
    let Some(first) = span.first else {
        return false;
    };
    let body = first.body().map_or_else(|| first.close_pos(), Word::pos);
    let mut line = first.op_pos.line();
    for word in span.words {
        let pos = word.pos();
        if pos.after(first.op_pos) && body.after(pos) {
            line += word.end().line() - pos.line();
        }
    }
    line + 1 == body.line() && span.end + 1 == closing.line()
}

fn is_guard(stmt: &Stmt) -> bool {
    let Some(Command::Call(call)) = &stmt.cmd else {
        return false;
    };
    let Some([WordPart::Lit(lit)]) = call.args.first().map(|word| word.parts.as_slice()) else {
        return false;
    };
    matches!(
        lit.value.as_str(),
        "exit" | "return" | "shift" | "break" | "continue"
    )
}

impl<'a> Printer<'a> {
    pub(super) fn stmt(&mut self, stmt: &'a Stmt) {
        self.wrote_semi = false;
        if stmt.negated {
            self.spaced("!", stmt.position);
        }
        let mut redirs = stmt.redirs.as_slice();
        if let Some(cmd) = &stmt.cmd {
            redirs = self.command(cmd, redirs);
            self.advance(cmd.end());
        }
        self.inc_level();
        for redir in redirs {
            if self.wants_newline(redir.op_pos, true) {
                self.escaped_newline();
            }
            self.redirect(redir);
            if redir.is_hdoc() {
                self.hdocs.push(redir);
            }
        }
        self.separator(stmt);
        self.dec_level();
    }

    fn separator(&mut self, stmt: &Stmt) {
        let moved = stmt.semicolon.is_valid() && stmt.semicolon.line() > self.line;
        if !(moved || stmt.background || stmt.coprocess || stmt.disown) {
            return;
        }
        if moved {
            self.escaped_newline();
        } else if !self.style.minify {
            self.put_space();
        }
        self.raw(if stmt.background {
            "&"
        } else if stmt.coprocess {
            "|&"
        } else if stmt.disown {
            "&|"
        } else {
            ";"
        });
        self.wrote_semi = true;
        self.space = Space::Required;
    }

    fn redirect(&mut self, redir: &'a Redirect) {
        if self.space == Space::Required {
            self.space_pad(redir.pos());
        }
        if let Some(fd) = &redir.fd {
            self.lit(&fd.value);
        }
        self.raw(redir.op.text());
        let glued = match redir.word.parts.first() {
            Some(WordPart::Proc(_)) => true,
            Some(WordPart::Lit(lit)) => redir.op == Token::Hdoc && lit.value.starts_with('-'),
            _ => false,
        };
        if glued
            || (self.style.space_redirects && !matches!(redir.op, Token::DplIn | Token::DplOut))
        {
            self.put_space();
        } else {
            self.space = Space::Required;
        }
        self.word(&redir.word);
    }

    pub(super) fn redirects_until(&mut self, redirs: &'a [Redirect], pos: Pos) -> &'a [Redirect] {
        let mut rest = redirs;
        while let Some((redir, after)) = rest.split_first() {
            if redir.pos().after(pos) || redir.is_hdoc() {
                break;
            }
            self.redirect(redir);
            rest = after;
        }
        rest
    }

    pub(super) fn stmt_list(&mut self, stmts: &'a [Stmt], last: &'a [Comment]) {
        let separated = self.want_newline
            || stmts
                .first()
                .is_some_and(|stmt| stmt.position.line() > self.line);
        for (at, stmt) in stmts.iter().enumerate() {
            let pos = stmt.position;
            let end = stmt.cmd.as_ref().map(Command::end);
            let mut inner = Vec::new();
            let mut trailing = None;
            for comment in &stmt.comments {
                if !comment.hash.after(pos) {
                    self.add_comments([comment]);
                } else if end.is_none_or(|end| comment.end().after(end)) {
                    trailing = Some(comment);
                    break;
                } else {
                    inner.push(comment);
                }
            }
            if at > 0 && self.stays_on_line(stmt) {
                self.want_newline = false;
                if !self.wrote_semi {
                    self.byte(b';');
                    self.space = Space::Required;
                }
            }
            if self.must_newline || !self.style.minify || self.space == Space::Required {
                self.newlines(pos);
            }
            self.advance(pos);
            self.add_comments(inner);
            self.stmt(stmt);
            if let Some(comment) = trailing {
                self.escaped_newline_if_wanted(comment.hash);
                self.advance(comment.hash);
                self.add_comments([comment]);
            }
            self.want_newline = true;
        }
        if stmts.len() == 1 && !separated {
            self.want_newline = false;
        }
        self.add_comments(last);
    }

    fn stays_on_line(&self, stmt: &Stmt) -> bool {
        !self.style.minify
            && !self.must_newline
            && stmt.position.line() == self.line
            && is_guard(stmt)
    }

    fn force_newline(&self, stmts: &[Stmt], last: &[Comment], closing: Pos) -> bool {
        let [stmt] = stmts else {
            return !stmts.is_empty();
        };
        let ends_before = closing.line() > self.line
            && stmts_end(stmts, last).line() < closing.line()
            && !hdocs_end_before(stmt, closing);
        ends_before
            || !self.comments.is_empty()
            || (!self.style.minify
                && stmt
                    .comments
                    .first()
                    .is_some_and(|comment| comment.hash.line() < self.line))
    }

    pub(super) fn block_newline(&self, stmts: &[Stmt], last: &[Comment], closing: Pos) -> bool {
        let Some(first) = stmts.first() else {
            return false;
        };
        self.style.block_next_line
            && !self.style.minify
            && (self.force_newline(stmts, last, closing)
                || self.want_newline
                || first.position.line() > self.line)
    }

    pub(super) const fn keep_block_newline(&self, start: u32, pos: Pos) -> bool {
        !self.style.minify && self.line > start && pos.line() > self.line
    }

    pub(super) fn loop_body(&mut self, start: u32, body: &'a LoopBody) {
        if self.block_newline(&body.stmts, &body.last, body.done_pos)
            || self.keep_block_newline(start, body.do_pos)
        {
            self.want_newline = true;
        }
        let do_pos = match body.stmts.first() {
            Some(stmt) if body.form == LoopForm::Short => stmt.position,
            _ => body.do_pos,
        };
        self.semi_or_newline("do", do_pos);
        self.nested_stmts(&body.stmts, &body.last, body.done_pos);
        self.semi_reserved("done", body.done_pos);
    }

    pub(super) fn nested_stmts(&mut self, stmts: &'a [Stmt], last: &'a [Comment], closing: Pos) {
        self.inc_level();
        if self.force_newline(stmts, last, closing) {
            self.want_newline = true;
        }
        self.stmt_list(stmts, last);
        if closing.is_valid() {
            self.flush_comments();
        }
        self.dec_level();
    }
}
