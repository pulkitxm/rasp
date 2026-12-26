use std::borrow::Cow;

use crate::ast::{
    ArithmExpr, Assign, Command, File, Loop, OptState, ParamExp, Redirect, Stmt, TestExpr, WordPart,
};
use crate::token::Token;
use crate::walk::{Node, Visitor, walk_stmts};

const MARK: u8 = 0xff;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Signature {
    pub(crate) code: Vec<u8>,
    pub(crate) comments: String,
}

#[derive(Default)]
struct Recorder {
    code: Vec<u8>,
    comments: String,
    keep_comments: bool,
    in_lit: bool,
    line_start: bool,
    frames: Vec<Frame>,
}

#[derive(Default, Clone, Copy)]
struct Frame {
    dashed: bool,
    cut: bool,
}

fn frame(node: Node<'_>) -> Frame {
    let Node::Heredoc(redir) = node else {
        return Frame::default();
    };
    let cut = match redir.body().and_then(|body| body.parts.last()) {
        Some(WordPart::Lit(lit)) => !lit.value.ends_with('\n'),
        Some(_) => true,
        None => false,
    };
    Frame {
        dashed: redir.op == Token::DashHdoc,
        cut: cut && !redir.close_pos().is_valid(),
    }
}

pub(crate) fn signature(file: &File, keep_comments: bool, size: usize) -> Signature {
    let mut recorder = Recorder {
        code: Vec::with_capacity(size.saturating_mul(3)),
        keep_comments,
        ..Recorder::default()
    };
    walk_stmts(&file.stmts, &file.last, &mut recorder);
    let mut comments: Vec<&str> = recorder.comments.split_terminator('\n').collect();
    comments.sort_unstable();
    Signature {
        comments: comments.join("\n"),
        code: recorder.code,
    }
}

const fn state(state: OptState) -> &'static str {
    match state {
        OptState::Unset => "",
        OptState::On => "on",
        OptState::Off => "off",
    }
}

const fn command_name(cmd: &Command) -> &'static str {
    match cmd {
        Command::Call(_) => "call",
        Command::If(_) => "if",
        Command::While(cmd) if cmd.until => "until",
        Command::While(_) => "while",
        Command::For(cmd) if cmd.select => "select",
        Command::For(_) => "for",
        Command::Repeat(_) => "repeat",
        Command::Case(_) => "case",
        Command::Block(_) => "block",
        Command::Try(_) => "try",
        Command::Subshell(_) => "subshell",
        Command::Binary(cmd) => cmd.op.text(),
        Command::Func(_) => "func",
        Command::Arithm(cmd) if cmd.unsigned => "unsigned",
        Command::Arithm(_) => "arithm",
        Command::Test(_) => "test",
        Command::Decl(_) => "decl",
        Command::Let(_) => "let",
        Command::Time(cmd) if cmd.posix_format => "time -p",
        Command::Time(_) => "time",
        Command::Coproc(_) => "coproc",
        Command::TestDecl(_) => "@test",
    }
}

impl Recorder {
    fn mark(&mut self, text: &str) {
        self.code.push(MARK);
        self.code.extend_from_slice(text.as_bytes());
        self.in_lit = false;
    }

    fn flags(&mut self, flags: &[bool]) {
        self.code
            .extend(flags.iter().map(|flag| if *flag { b'1' } else { b'0' }));
    }

    fn lit(&mut self, text: &str) {
        let text = self.without_tabs(text);
        if text.is_empty() {
            return;
        }
        if !self.in_lit {
            self.mark("lit ");
            self.in_lit = true;
        }
        self.code.extend_from_slice(text.as_bytes());
        let slashes = text.len() - text.trim_end_matches('\\').len();
        if slashes % 2 == 1 {
            self.code.push(b'\\');
        }
    }

    fn text(&mut self, text: &str) {
        let text = self.without_tabs(text);
        self.code.extend_from_slice(text.as_bytes());
    }

    fn without_tabs<'t>(&mut self, text: &'t str) -> Cow<'t, str> {
        if !self.frames.last().is_some_and(|frame| frame.dashed) {
            return Cow::Borrowed(text);
        }
        let mut out = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            out.push_str(if self.line_start {
                line.trim_start_matches('\t')
            } else {
                line
            });
            self.line_start = line.ends_with('\n');
        }
        Cow::Owned(out)
    }

    fn stmt(&mut self, stmt: &Stmt) {
        self.mark("stmt");
        self.flags(&[stmt.negated, stmt.background, stmt.coprocess, stmt.disown]);
    }

    fn command(&mut self, cmd: &Command) {
        self.mark(command_name(cmd));
        match cmd {
            Command::Func(cmd) => self.flags(&[cmd.rsrv_word, cmd.parens]),
            Command::For(cmd) => {
                if let Loop::Words(iter) = &cmd.header {
                    self.flags(&[iter.in_pos.is_valid(), iter.lparen.is_valid()]);
                }
            }
            _ => {}
        }
    }

    fn assign(&mut self, assign: &Assign) {
        self.mark("assign");
        self.flags(&[
            assign.append,
            assign.naked,
            assign.name.is_some(),
            assign.index.is_some(),
            assign.value.is_some(),
        ]);
    }

    fn redirect(&mut self, redir: &Redirect) {
        self.mark(redir.op.text());
        self.flags(&[redir.fd.is_some()]);
    }

    fn param(&mut self, param: &ParamExp) {
        self.mark("param");
        self.flags(&[
            param.short && !param.simple(),
            param.dollar.is_valid(),
            param.param.is_some(),
            param.nested.is_some(),
            param.index.is_some(),
            param.repl.as_ref().is_some_and(|replace| replace.all),
        ]);
        self.mark(match param.prefix {
            crate::ast::ParamPrefix::None => "",
            crate::ast::ParamPrefix::Excl => "!",
            crate::ast::ParamPrefix::Length => "#",
            crate::ast::ParamPrefix::Width => "%",
            crate::ast::ParamPrefix::IsSet => "+",
        });
        for option in [param.split, param.glob_subst, param.rc_expand] {
            self.mark(state(option));
        }
        self.mark(param.names.map_or("", Token::text));
        self.mark(param.exp.as_ref().map_or("", |exp| exp.op.text()));
    }

    fn part(&mut self, part: &WordPart) -> bool {
        match part {
            WordPart::Lit(lit) => {
                self.lit(&lit.value);
                return false;
            }
            WordPart::Single(part) => {
                self.mark(if part.dollar { "$'" } else { "'" });
                self.text(&part.value);
            }
            WordPart::Double(part) => self.mark(if part.dollar { "$\"" } else { "\"" }),
            WordPart::Param(part) => self.param(part),
            WordPart::Cmd(part) => self.mark(match part.form {
                crate::ast::SubstForm::Parens | crate::ast::SubstForm::Backquotes => "$(",
                crate::ast::SubstForm::TempFile => "${ ",
                crate::ast::SubstForm::ReplyVar => "${|",
            }),
            WordPart::Arithm(part) => self.mark(if part.unsigned { "$((#" } else { "$((" }),
            WordPart::Proc(part) => self.mark(part.op.text()),
            WordPart::Glob(part) => {
                self.mark(part.op.text());
                self.text(&part.pattern.value);
            }
        }
        true
    }

    fn arithm(&mut self, expr: &ArithmExpr) {
        match expr {
            ArithmExpr::Word(_) => self.mark("word"),
            ArithmExpr::Binary(expr) => {
                self.mark("binary");
                self.mark(expr.op.text());
            }
            ArithmExpr::Unary(expr) => {
                self.mark(if expr.post { "post" } else { "pre" });
                self.mark(expr.op.text());
            }
            ArithmExpr::Paren(_) => self.mark("paren"),
            ArithmExpr::Flags(_) => self.mark("flags"),
            ArithmExpr::Call(_) => self.mark("call"),
        }
    }

    fn test(&mut self, expr: &TestExpr) {
        match expr {
            TestExpr::Word(_) => self.mark("word"),
            TestExpr::Binary(expr) => self.mark(expr.op.text()),
            TestExpr::Unary(expr) => {
                self.mark("unary");
                self.mark(expr.op.text());
            }
            TestExpr::Paren(_) => self.mark("paren"),
        }
    }
}

impl Visitor for Recorder {
    fn enter(&mut self, node: Node<'_>) -> bool {
        let mut frame = frame(node);
        frame.dashed |= self.frames.last().is_some_and(|outer| outer.dashed);
        match node {
            Node::Comment(comment) => {
                if self.keep_comments {
                    self.comments.push_str(comment.text.trim_end());
                    self.comments.push('\n');
                }
                return false;
            }
            Node::Lit(lit) => {
                self.mark("name ");
                self.code.extend_from_slice(lit.value.as_bytes());
            }
            Node::Part(part) => {
                if !self.part(part) {
                    return false;
                }
                self.line_start = false;
            }
            Node::List(name) => self.mark(name),
            Node::Stmt(stmt) => self.stmt(stmt),
            Node::Command(cmd) => self.command(cmd),
            Node::Assign(assign) => self.assign(assign),
            Node::Array(_) => self.mark("array"),
            Node::Elem(elem) => {
                self.mark("elem");
                self.flags(&[elem.index.is_some(), elem.value.is_some()]);
            }
            Node::Redirect(redir) => self.redirect(redir),
            Node::Heredoc(_) => {
                self.mark("heredoc");
                self.line_start = true;
            }
            Node::Word(_) => self.mark("word"),
            Node::Arithm(expr) => self.arithm(expr),
            Node::Test(expr) => self.test(expr),
            Node::CaseItem(item) => self.mark(item.op.text()),
        }
        self.frames.push(frame);
        true
    }

    fn leave(&mut self) {
        if self.frames.pop().is_some_and(|frame| frame.cut) {
            self.lit("\n");
        }
        self.mark("");
        self.line_start = false;
    }
}
