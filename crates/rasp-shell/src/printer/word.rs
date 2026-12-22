use super::{Printer, Space};
use crate::ast::{
    ArithmExpr, ArrayElem, ArrayExpr, Assign, CmdSubst, Command, Comment, DblQuoted, OptState,
    ParamExp, ParamPrefix, Stmt, SubstForm, Word, WordPart,
};
use crate::lexer::valid_name;
use crate::pos::Pos;
use crate::token::Token;
use crate::walk::{Node, Visitor, walk};

struct UnclosedHdoc(bool);

impl<'a> Visitor<'a> for UnclosedHdoc {
    fn enter(&mut self, node: Node<'a>) -> bool {
        if let Node::Redirect(redir) = node
            && redir.is_hdoc()
            && !redir.close_pos().is_valid()
        {
            self.0 = true;
        }
        !self.0
    }

    fn leave(&mut self) {}
}

fn has_unclosed_hdoc(stmt: &Stmt) -> bool {
    let mut found = UnclosedHdoc(false);
    walk(Node::Stmt(stmt), &mut found);
    found.0
}

pub(super) fn starts_with_lparen(stmt: &Stmt) -> bool {
    match &stmt.cmd {
        Some(Command::Binary(cmd)) => starts_with_lparen(&cmd.x),
        Some(Command::Subshell(_) | Command::Arithm(_)) => true,
        _ => false,
    }
}

fn ends_with_rparen(stmt: &Stmt) -> bool {
    if stmt.background || stmt.coprocess || stmt.disown || !stmt.redirs.is_empty() {
        return false;
    }
    match &stmt.cmd {
        Some(Command::Binary(cmd)) => ends_with_rparen(&cmd.y),
        Some(Command::Subshell(_) | Command::Arithm(_)) => true,
        _ => false,
    }
}

fn may_shorten(param: &ParamExp, next: Option<&WordPart>) -> bool {
    let Some(name) = param.param.as_ref().filter(|_| param.simple()) else {
        return false;
    };
    let next = match next {
        Some(WordPart::Lit(lit)) => lit.value.chars().next(),
        _ => None,
    };
    let name = name.value.as_str();
    if name.len() > 1 && !valid_name(name) {
        return false;
    }
    let joined = format!("{name}{}", next.unwrap_or(';'));
    !valid_name(&joined)
}

impl<'a> Printer<'a> {
    pub(super) fn word_parts(&mut self, parts: &'a [WordPart], quoted: bool) {
        if !quoted
            && parts
                .first()
                .is_some_and(|part| part.pos().line() > self.line)
        {
            self.escaped_newline();
        }
        let mut rest = parts.iter().peekable();
        while let Some(part) = rest.next() {
            let pos = part.pos();
            while quoted && pos.line() > self.line {
                self.quoted_line_break();
            }
            if !quoted {
                self.advance(pos);
            }
            self.word_part(part, rest.peek().copied());
            self.advance(part.end());
        }
    }

    fn quoted_line_break(&mut self) {
        self.raw("\\\n");
        self.out.continued(self.to);
        self.line += 1;
    }

    fn word_part(&mut self, part: &'a WordPart, next: Option<&WordPart>) {
        match part {
            WordPart::Lit(part) => {
                self.lit(&part.value);
                let slashes = part.value.len() - part.value.trim_end_matches('\\').len();
                if slashes % 2 == 1 {
                    self.byte(b'\\');
                }
            }
            WordPart::Single(part) => {
                self.raw(if part.dollar { "$'" } else { "'" });
                self.lit(&part.value);
                self.byte(b'\'');
                self.advance(part.right);
            }
            WordPart::Double(part) => self.dbl_quoted(part),
            WordPart::Cmd(part) => {
                self.advance(part.left);
                self.hold_heredocs(|printer| printer.cmd_subst(part));
            }
            WordPart::Param(part) => {
                let shorten = self.style.minify
                    && !self.keep_param_braces
                    && !part.short
                    && may_shorten(part, next);
                self.param_exp(part, part.short || shorten);
            }
            WordPart::Arithm(part) => {
                self.raw("$((");
                if part.unsigned {
                    self.byte(b'#');
                    self.arithm_space(Some(&part.x));
                }
                self.arithm_expr(Some(&part.x), false, false);
                self.raw("))");
            }
            WordPart::Glob(part) => {
                self.raw(part.op.text());
                self.lit(&part.pattern.value);
                self.byte(b')');
            }
            WordPart::Proc(part) => {
                self.raw(part.op.text());
                self.space = Space::NotRequired;
                self.hold_heredocs(|printer| {
                    printer.nested_stmts(&part.stmts, &part.last, part.rparen);
                    printer.right_paren(part.rparen);
                });
            }
        }
    }

    fn dbl_quoted(&mut self, quoted: &'a DblQuoted) {
        self.raw(if quoted.dollar { "$\"" } else { "\"" });
        self.word_parts(&quoted.parts, true);
        while self.line < quoted.right.line() {
            self.quoted_line_break();
        }
        self.byte(b'"');
    }

    pub(super) fn index(&mut self, index: &'a ArithmExpr) {
        self.byte(b'[');
        let saved = std::mem::replace(&mut self.escape_newlines, true);
        match index {
            ArithmExpr::Word(word) => self.nested_word(word),
            ArithmExpr::Flags(expr) => {
                self.byte(b'(');
                self.lit(&expr.flags.value);
                self.byte(b')');
                if let Some(word) = &expr.x {
                    self.nested_word(word);
                }
            }
            _ => {
                let comma =
                    matches!(index, ArithmExpr::Binary(binary) if binary.op == Token::Comma);
                self.arithm_expr(Some(index), self.in_let || comma, false);
            }
        }
        self.escape_newlines = saved;
        self.byte(b']');
    }

    fn nested_word(&mut self, word: &'a Word) {
        self.word_parts(&word.parts, true);
        self.space = Space::Required;
    }

    fn param_prefixes(&mut self, param: &ParamExp) {
        if let Some(flags) = &param.flags {
            self.byte(b'(');
            self.lit(&flags.value);
            self.byte(b')');
        }
        self.raw(match param.prefix {
            ParamPrefix::None => "",
            ParamPrefix::Length => "#",
            ParamPrefix::Width => "%",
            ParamPrefix::IsSet => "+",
            ParamPrefix::Excl => "!",
        });
        for (text, state) in [
            (["=", "=="], param.split),
            (["~", "~~"], param.glob_subst),
            (["^", "^^"], param.rc_expand),
        ] {
            let [on, off] = text;
            match state {
                OptState::Unset => {}
                OptState::On => self.raw(on),
                OptState::Off => self.raw(off),
            }
        }
    }

    fn param_exp(&mut self, param: &'a ParamExp, short: bool) {
        if param.naked_index() {
            if let Some(name) = &param.param {
                self.lit(&name.value);
            }
            if let Some(index) = &param.index {
                self.index(index);
            }
            return;
        }
        self.raw(if short { "$" } else { "${" });
        self.param_prefixes(param);
        if let Some(name) = &param.param {
            self.lit(&name.value);
        } else if let Some(nested) = &param.nested {
            let saved = std::mem::replace(&mut self.keep_param_braces, true);
            self.word_part(nested, None);
            self.keep_param_braces = saved;
        }
        for index in param.index.iter().chain(&param.subscripts) {
            self.index(index);
        }
        self.param_operation(param);
        if !short {
            self.byte(b'}');
        }
    }

    fn param_operation(&mut self, param: &'a ParamExp) {
        if !param.modifiers.is_empty() {
            for modifier in &param.modifiers {
                self.byte(b':');
                self.lit(&modifier.value);
            }
        } else if let Some(slice) = &param.slice {
            let saved = std::mem::replace(&mut self.escape_newlines, true);
            self.byte(b':');
            self.arithm_expr(slice.offset.as_ref(), true, true);
            if slice.length.is_some() {
                self.byte(b':');
                self.arithm_expr(slice.length.as_ref(), true, false);
            }
            self.escape_newlines = saved;
        } else if let Some(replace) = &param.repl {
            self.raw(if replace.all { "//" } else { "/" });
            if let Some(word) = &replace.orig {
                self.nested_word(word);
            }
            self.byte(b'/');
            if let Some(word) = &replace.with {
                self.nested_word(word);
            }
        } else if let Some(names) = param.names {
            self.raw(names.text());
        } else if let Some(exp) = &param.exp {
            self.raw(exp.op.text());
            if let Some(word) = &exp.word {
                self.nested_word(word);
            }
        }
    }

    fn cmd_subst(&mut self, subst: &'a CmdSubst) {
        if matches!(subst.form, SubstForm::TempFile | SubstForm::ReplyVar) {
            if subst.form == SubstForm::TempFile {
                self.raw("${");
                self.space = Space::Required;
            } else {
                self.raw("${|");
            }
            self.nested_stmts(&subst.stmts, &subst.last, subst.right);
            self.space = Space::NotRequired;
            self.semi_reserved("}", subst.right);
            return;
        }
        let backquotes = subst.form == SubstForm::Backquotes;
        if backquotes
            && subst.stmts.is_empty()
            && subst.right.line() == self.line
            && let [comment] = subst.last.as_slice()
        {
            self.raw("`#");
            self.lit(&comment.text);
            self.byte(b'`');
            return;
        }
        self.raw("$(");
        self.space = if subst.stmts.first().is_some_and(starts_with_lparen) {
            Space::Required
        } else {
            Space::NotRequired
        };
        if backquotes && subst.stmts.last().is_some_and(has_unclosed_hdoc) {
            self.want_newline = true;
        }
        self.nested_stmts(&subst.stmts, &subst.last, subst.right);
        self.closing_paren(&subst.stmts, subst.right);
    }

    pub(super) fn closing_paren(&mut self, stmts: &[Stmt], pos: Pos) {
        self.space = Space::NotRequired;
        if let [stmt] = stmts
            && ends_with_rparen(stmt)
            && !self.right_paren_newline(pos)
        {
            self.space = Space::Required;
        }
        self.space_pad(pos);
        self.right_paren(pos);
    }

    pub(super) fn word(&mut self, word: &'a Word) {
        self.word_parts(&word.parts, false);
        self.space = Space::Required;
    }

    pub(super) fn words(&mut self, words: &'a [Word]) {
        let mut indented = false;
        for word in words {
            let pos = word.pos();
            if pos.line() > self.line {
                if !indented {
                    self.inc_level();
                    indented = true;
                }
                self.escaped_newline();
            }
            self.space_pad(pos);
            self.word(word);
        }
        if indented {
            self.dec_level();
        }
    }

    fn array(&mut self, array: &'a ArrayExpr) {
        self.space = Space::NotRequired;
        self.byte(b'(');
        self.inc_level();
        for elem in &array.elems {
            self.array_elem(elem);
        }
        self.closing_comments(&array.last);
        self.dec_level();
        self.right_paren(array.rparen);
    }

    fn array_elem(&mut self, elem: &'a ArrayElem) {
        let pos = elem.pos();
        let mut coms: Vec<&Comment> = elem.comments.iter().collect();
        let before = super::split_comments(&mut coms, pos);
        self.add_comments(before);
        let bracket = if self.settle_padding && elem.index.is_some() {
            -1
        } else {
            0
        };
        self.held_separate(pos.add_col(bracket), &mut Vec::new());
        if let Some(index) = &elem.index {
            self.index(index);
            self.byte(b'=');
        }
        if let Some(value) = &elem.value {
            self.word(value);
        }
        self.add_comments(coms);
    }

    pub(super) fn assigns(&mut self, assigns: &'a [Assign]) {
        self.inc_level();
        for assign in assigns {
            let pos = assign.pos();
            if self.wants_newline(pos, true) {
                self.escaped_newline();
            } else {
                self.space_pad(pos);
            }
            if let Some(name) = &assign.name {
                self.lit(&name.value);
                if let Some(index) = &assign.index {
                    self.index(index);
                }
                if assign.append {
                    self.byte(b'+');
                }
                if !assign.naked {
                    self.byte(b'=');
                }
            }
            if let Some(value) = &assign.value {
                self.advance(value.pos());
                self.word(value);
            } else if let Some(array) = &assign.array {
                self.array(array);
            }
            self.space = Space::Required;
        }
        self.dec_level();
    }
}
