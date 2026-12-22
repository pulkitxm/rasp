use super::{Arg, Posix, Simple};
use crate::ast::{Command, Stmt, TestExpr};
use crate::lint::words::closes_test;
use crate::token::Token;

const BINARY: &[&str] = &[
    "=", "==", "!=", "<", ">", "<=", ">=", "=~", "-eq", "-ne", "-lt", "-le", "-gt", "-ge", "-nt",
    "-ot", "-ef",
];

fn is_unary(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next() == Some('-')
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.next().is_none()
}

pub(super) struct Operands<'s> {
    words: &'s [Arg],
    at: usize,
    pub(super) unary: Vec<usize>,
    pub(super) binary: Vec<usize>,
    pub(super) plain: Vec<usize>,
}

pub(super) fn operands(words: &[Arg]) -> Operands<'_> {
    let mut operands = Operands {
        words,
        at: 0,
        unary: Vec::new(),
        binary: Vec::new(),
        plain: Vec::new(),
    };
    operands.run();
    operands
}

pub(super) fn bracket_words(simple: &Simple) -> Option<&[Arg]> {
    let [open, words @ .., close] = simple.words.as_slice() else {
        return None;
    };
    (open.text.as_deref() == Some("[")
        && open.stop == open.start + 1
        && close.text.as_deref().is_some_and(closes_test))
    .then_some(words)
}

impl Operands<'_> {
    fn text(&self, at: usize) -> Option<&str> {
        self.words.get(at)?.text.as_deref()
    }

    fn joins(&self, at: usize) -> bool {
        matches!(self.text(at), Some("-a" | "-o"))
    }

    fn closes(&self, at: usize) -> bool {
        self.joins(at) || self.text(at) == Some(")")
    }

    fn term(&mut self) {
        while matches!(self.text(self.at), Some("!" | "(")) && self.at + 1 < self.words.len() {
            self.at += 1;
        }
        let operator = self.text(self.at).is_some_and(is_unary);
        let binary = self
            .text(self.at + 1)
            .is_some_and(|text| BINARY.contains(&text));
        if operator && self.at + 1 < self.words.len() && !self.closes(self.at + 1) && !binary {
            self.unary.push(self.at);
            self.at += 2;
        } else if binary && self.at + 2 < self.words.len() {
            self.binary.push(self.at + 1);
            self.at += 3;
        } else {
            self.plain.push(self.at);
            self.at += 1;
        }
    }

    fn run(&mut self) {
        while self.at < self.words.len() {
            self.term();
            while self.text(self.at) == Some(")") {
                self.at += 1;
            }
            if !self.joins(self.at) {
                return;
            }
            self.at += 1;
        }
    }
}

impl Posix<'_, '_, '_> {
    fn unary_operator(&mut self, text: &str, span: (usize, usize)) {
        let (code, sh_only) = match text {
            "-v" => (3016, false),
            "-a" => (3017, false),
            "-o" => (3062, false),
            "-R" => (3063, false),
            "-N" => (3064, false),
            "-k" => (3065, true),
            "-G" => (3066, true),
            "-O" => (3067, true),
            _ => return,
        };
        let message = format!("POSIX sh has no `{text}` test.");
        if sh_only {
            self.only_sh(code, span, message);
        } else {
            self.all(code, span, message);
        }
    }

    fn binary_operator(&mut self, text: &str, span: (usize, usize)) {
        match text {
            "==" => self.not_busybox(3014, span, "POSIX sh compares text with `=`, not `==`."),
            "=~" => self.all(3015, span, "POSIX sh has no `=~`."),
            "<" | ">" | "<=" | ">=" => {
                self.only_sh(3012, span, format!("POSIX sh has no `{text}` test."));
            }
            _ => {}
        }
    }

    pub(super) fn bracket_test(&mut self, stmt: &Stmt) {
        let Some(simple) = Simple::new(stmt, self.tree.src) else {
            return;
        };
        match simple.name() {
            Some("[") if matches!(&stmt.cmd, Some(Command::Call(call)) if call.assigns.is_empty()) =>
            {
                self.brackets(stmt, &simple);
            }
            Some("test") => match simple.args() {
                [operator, _] => {
                    if let Some(text) = &operator.text {
                        self.unary_operator(text, simple.span());
                    }
                }
                [_, operator, _] => {
                    if let Some(text) = &operator.text {
                        self.binary_operator(text, simple.span());
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn brackets(&mut self, stmt: &Stmt, simple: &Simple) {
        let Some(words) = bracket_words(simple) else {
            return;
        };
        let operands = operands(words);
        for word in operands.unary.iter().filter_map(|at| words.get(*at)) {
            if let Some(text) = &word.text {
                self.unary_operator(text, word.span());
            }
        }
        for word in operands.binary.iter().filter_map(|at| words.get(*at)) {
            if let Some(text) = &word.text {
                self.binary_operator(text, word.span());
            }
        }
        for redir in &stmt.redirs {
            let at = redir.op_pos.offset() as usize;
            if at < simple.words.last().map_or(0, |close| close.start)
                && matches!(redir.op, Token::RdrIn | Token::RdrOut)
            {
                let len = if self.text(at + 1, at + 2) == "=" {
                    2
                } else {
                    1
                };
                self.binary_operator("<", (at, at + len));
            }
        }
    }

    pub(super) fn test(&mut self, expr: &TestExpr) {
        match expr {
            TestExpr::Binary(test) => {
                let from = test.x.end().offset() as usize;
                let between = self.text(from, test.y.pos().offset() as usize);
                let Some(raw) = between.split_whitespace().find(|text| *text != "\\") else {
                    return;
                };
                let start = from + between.find(raw).unwrap_or_default();
                let operator = raw.replace(['\\', '"', '\''], "");
                self.binary_operator(&operator, (start, start + raw.len()));
            }
            TestExpr::Unary(test) => {
                let at = test.op_pos.offset() as usize;
                let operator = self.text(at, at + 2);
                self.unary_operator(operator, (at, at + 2));
            }
            _ => {}
        }
    }
}
