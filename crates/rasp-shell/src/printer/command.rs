use super::word::starts_with_lparen;
use super::{Printer, Space, split_comments};
use crate::ast::{
    BinaryCmd, Block, CaseClause, CaseItem, Command, Comment, FuncDecl, IfClause, Loop, Redirect,
    Subshell, TestClause, TestExpr, Word, WordIter, stmts_pos,
};
use crate::pos::Pos;
use crate::token::Token;

impl<'a> Printer<'a> {
    pub(super) fn command(&mut self, cmd: &'a Command, redirs: &'a [Redirect]) -> &'a [Redirect] {
        self.advance(cmd.pos());
        let start = match redirs.first() {
            Some(redir) if self.settle_padding && cmd.pos().after(redir.pos()) => redir.pos(),
            _ => cmd.pos(),
        };
        self.space_pad(start);
        match cmd {
            Command::Call(cmd) => return self.call(&cmd.assigns, &cmd.args, redirs),
            Command::Block(cmd) => self.block(cmd),
            Command::Try(cmd) => {
                self.block(&cmd.body);
                self.spaced("always", cmd.always_pos);
                self.advance(cmd.always.lbrace);
                self.space_pad(cmd.always.lbrace);
                self.block(&cmd.always);
            }
            Command::If(cmd) => {
                self.spaced("if", cmd.position);
                self.if_clause(cmd);
            }
            Command::Subshell(cmd) => self.subshell(cmd),
            Command::While(cmd) => {
                self.spaced(if cmd.until { "until" } else { "while" }, cmd.while_pos);
                let start = self.line;
                self.nested_stmts(&cmd.cond, &cmd.cond_last, Pos::NONE);
                self.loop_body(start, &cmd.body);
            }
            Command::For(cmd) => {
                self.raw(if cmd.select { "select " } else { "for " });
                let start = self.line;
                match &cmd.header {
                    Loop::Words(iter) => self.word_iter(iter),
                    Loop::CStyle(header) => self.c_style_loop(header),
                }
                self.loop_body(start, &cmd.body);
            }
            Command::Repeat(cmd) => {
                self.raw("repeat ");
                let start = self.line;
                self.word(&cmd.count);
                self.loop_body(start, &cmd.body);
            }
            Command::Binary(cmd) => self.binary(cmd),
            Command::Func(cmd) => self.func(cmd),
            Command::Case(cmd) => self.case(cmd),
            Command::Test(cmd) => self.test_clause(cmd),
            _ => self.clause(cmd),
        }
        redirs
    }

    fn clause(&mut self, cmd: &'a Command) {
        match cmd {
            Command::Arithm(cmd) => {
                self.raw("((");
                if cmd.unsigned {
                    self.byte(b'#');
                    self.arithm_space(Some(&cmd.x));
                }
                self.arithm_expr(Some(&cmd.x), false, false);
                self.raw("))");
            }
            Command::Decl(cmd) => {
                if !cmd.assigns.is_empty() {
                    self.assigns(&cmd.assigns);
                    self.escaped_newline_if_wanted(cmd.variant.pos);
                }
                self.spaced(&cmd.variant.value, cmd.variant.pos);
                self.assigns(&cmd.args);
            }
            Command::Time(cmd) => {
                self.spaced("time", cmd.time);
                if cmd.posix_format {
                    self.spaced("-p", cmd.time);
                }
                if let Some(stmt) = &cmd.stmt {
                    self.stmt(stmt);
                }
            }
            Command::Coproc(cmd) => {
                self.spaced("coproc", cmd.coproc);
                if let Some(name) = &cmd.name {
                    self.put_space();
                    self.word(name);
                }
                self.put_space();
                self.stmt(&cmd.stmt);
            }
            Command::Let(cmd) => {
                self.spaced("let", cmd.let_pos);
                let saved = std::mem::replace(&mut self.in_let, true);
                for expr in &cmd.exprs {
                    self.put_space();
                    self.arithm_expr(Some(expr), true, false);
                }
                self.in_let = saved;
            }
            Command::TestDecl(cmd) => {
                self.spaced("@test", cmd.position);
                self.put_space();
                self.word(&cmd.description);
                self.put_space();
                self.stmt(&cmd.body);
            }
            _ => {}
        }
    }

    fn call(
        &mut self,
        assigns: &'a [crate::ast::Assign],
        args: &'a [Word],
        redirs: &'a [Redirect],
    ) -> &'a [Redirect] {
        self.assigns(assigns);
        let Some((name, rest)) = args.split_at_checked(1) else {
            return redirs;
        };
        let mut redirs = redirs;
        if let Some(name) = name.first() {
            redirs = self.redirects_until(redirs, name.pos());
        }
        self.words(name);
        if let Some(second) = rest.first() {
            redirs = self.redirects_until(redirs, second.pos());
            self.words(rest);
        }
        redirs
    }

    fn block(&mut self, block: &'a Block) {
        self.byte(b'{');
        self.wrote_semi = true;
        self.space = Space::Required;
        self.want_newline |= self.style.func_next_line;
        self.nested_stmts(&block.stmts, &block.last, block.rbrace);
        self.semi_reserved("}", block.rbrace);
    }

    fn subshell(&mut self, cmd: &'a Subshell) {
        self.byte(b'(');
        self.space = Space::NotRequired;
        let may_be_arithmetic = cmd.may_be_arithmetic();
        if let Some(first) = cmd.stmts.first()
            && starts_with_lparen(first)
            && !may_be_arithmetic
        {
            if cmd.lparen.line() == first.position.line() && cmd.stmts.len() == 1 {
                self.space = Space::Required;
            } else if self.style.minify {
                self.must_newline = true;
            }
        }
        let start = stmts_pos(&cmd.stmts, &cmd.last);
        if !self.settle_padding {
            self.space_pad(start);
        } else if let Some(first) = cmd.stmts.first()
            && first.position.line() == cmd.lparen.line()
        {
            self.space_pad(first.position);
        }
        self.nested_stmts(&cmd.stmts, &cmd.last, cmd.rparen);
        if cmd.stmts.is_empty() && !self.right_paren_newline(cmd.rparen) {
            self.put_space();
        }
        if may_be_arithmetic && !self.right_paren_newline(cmd.rparen) {
            self.end_reserved(")");
            return;
        }
        self.closing_paren(&cmd.stmts, cmd.rparen);
    }

    fn binary(&mut self, cmd: &'a BinaryCmd) {
        let nested = self.nested_binary;
        let y_binary = matches!(cmd.y.cmd, Some(Command::Binary(_)));
        self.nested_binary = nested && matches!(cmd.x.cmd, Some(Command::Binary(_)));
        self.stmt(&cmd.x);
        let mut coms: Vec<&Comment> = cmd.y.comments.iter().collect();
        let same_line = self.style.minify || cmd.y.position.line() <= self.line;
        let indent = if same_line {
            self.spaced_token(cmd.op, cmd.op_pos);
            self.last_level > self.level
        } else {
            !nested
        };
        if indent {
            self.inc_level();
        }
        if !same_line {
            let lead = split_comments(&mut coms, cmd.y.position);
            self.binary_line_break(cmd, lead);
        }
        self.advance(cmd.y.position);
        self.add_comments(coms);
        self.nested_binary = (nested || indent) && y_binary;
        self.stmt(&cmd.y);
        if indent {
            self.dec_level();
        }
    }

    fn binary_line_break(&mut self, cmd: &'a BinaryCmd, lead: Vec<&'a Comment>) {
        if !self.style.binary_next_line {
            self.spaced_token(cmd.op, cmd.op_pos);
            self.advance(cmd.op_pos);
            self.add_comments(lead);
            self.newline(Pos::NONE);
            return;
        }
        if self.hdocs.is_empty() {
            self.escaped_newline();
        }
        self.spaced_token(cmd.op, cmd.op_pos);
        if !lead.is_empty() {
            self.space = Space::NotRequired;
            self.newline(cmd.y.position);
            self.add_comments(lead);
            self.newline(Pos::NONE);
        }
    }

    fn func(&mut self, cmd: &'a FuncDecl) {
        if cmd.rsrv_word {
            self.spaced("function", Pos::NONE);
        }
        for name in &cmd.names {
            self.spaced(&name.value, Pos::NONE);
        }
        if !cmd.rsrv_word || cmd.parens {
            self.raw("()");
            self.space = Space::NotRequired;
        }
        let brace_next_line = match &cmd.body.cmd {
            Some(Command::Block(block)) => {
                self.block_newline(&block.stmts, &block.last, block.rbrace)
            }
            _ => false,
        };
        if self.style.func_next_line || brace_next_line {
            self.dedent_unused();
            self.newline(Pos::NONE);
            self.want_newline |= brace_next_line;
        } else if !cmd.parens || !self.style.minify {
            self.put_space();
        }
        self.advance(cmd.body.position);
        self.add_comments(&cmd.body.comments);
        self.stmt(&cmd.body);
        self.words(&cmd.args);
    }

    fn word_iter(&mut self, iter: &'a WordIter) {
        for (at, name) in iter.names.iter().enumerate() {
            if at > 0 {
                self.put_space();
                self.escaped_newline_if_wanted(name.pos);
            }
            self.lit(&name.value);
        }
        if iter.lparen.is_valid() {
            self.spaced(" (", Pos::NONE);
            self.space = Space::NotRequired;
            let (mut coms, after) = self.hold_comments(iter.lparen, iter.rparen);
            self.inc_level();
            for word in &iter.items {
                self.held_separate(word.pos(), &mut coms);
                self.word(word);
            }
            self.closing_comments(coms);
            self.dec_level();
            if iter.items.is_empty() && !self.right_paren_newline(iter.rparen) {
                self.put_space();
            }
            self.right_paren(iter.rparen);
            self.comments.extend(after);
        } else if iter.in_pos.is_valid() {
            self.spaced(" in", Pos::NONE);
            self.words(&iter.items);
        }
    }

    fn if_clause(&mut self, cmd: &'a IfClause) {
        let start = self.line;
        self.nested_stmts(&cmd.cond, &cmd.cond_last, Pos::NONE);
        let end = cmd.els.as_ref().map_or(cmd.fi_pos, |els| els.position);
        if self.block_newline(&cmd.then, &cmd.then_last, end)
            || self.keep_block_newline(start, cmd.then_pos)
        {
            self.want_newline = true;
        }
        self.semi_or_newline("then", cmd.then_pos);
        self.nested_stmts(&cmd.then, &cmd.then_last, end);
        match &cmd.els {
            None => self.add_comments(&cmd.last),
            Some(els) if els.then_pos.is_valid() => {
                self.add_comments(&cmd.last);
                self.semi_reserved("elif", els.position);
                self.if_clause(els);
                return;
            }
            Some(els) => {
                let mut coms: Vec<&Comment> = cmd.last.iter().collect();
                let before = split_comments(&mut coms, els.position);
                self.add_comments(before);
                self.semi_reserved("else", els.position);
                self.add_comments(coms);
                self.nested_stmts(&els.then, &els.then_last, cmd.fi_pos);
                self.add_comments(&els.last);
            }
        }
        self.semi_reserved("fi", cmd.fi_pos);
    }

    fn patterns(&mut self, words: &'a [Word]) {
        let mut indented = false;
        for (at, word) in words.iter().enumerate() {
            if at > 0 {
                self.spaced_token(Token::Or, Pos::NONE);
            }
            if self.wants_newline(word.pos(), true) {
                if !indented {
                    self.inc_level();
                    indented = true;
                }
                self.escaped_newline();
            } else {
                self.space_pad(word.pos());
            }
            self.word(word);
        }
        if indented {
            self.dec_level();
        }
    }

    fn case(&mut self, cmd: &'a CaseClause) {
        self.raw("case ");
        self.word(&cmd.word);
        self.raw(" in");
        self.advance(cmd.in_pos);
        self.space = Space::Required;
        if self.style.case_indent {
            self.inc_level();
        }
        if cmd.items.is_empty() {
            self.must_newline = true;
        }
        let keep_parens = !self.style.minify && cmd.items.iter().all(|item| item.lparen.is_valid());
        let mut items = cmd.items.iter().peekable();
        while let Some(item) = items.next() {
            let last = items.peek().is_none();
            self.case_item(cmd, item, (keep_parens, last));
        }
        self.add_comments(&cmd.last);
        if self.style.case_indent {
            self.flush_comments();
            self.dec_level();
        }
        self.semi_reserved("esac", cmd.esac);
    }

    fn case_item(&mut self, cmd: &CaseClause, item: &'a CaseItem, (parens, last): (bool, bool)) {
        let mut coms: Vec<&Comment> = item.comments.iter().collect();
        let before = split_comments(&mut coms, item.pos());
        self.add_comments(before);
        let first = item.patterns.first();
        let parens = parens || first.and_then(Word::lit).as_deref() == Some("esac");
        let pos = if parens {
            item.pos()
        } else {
            first.map_or(Pos::NONE, Word::pos)
        };
        self.newlines(pos);
        self.space_pad(pos);
        if parens {
            self.byte(b'(');
        }
        self.patterns(&item.patterns);
        self.byte(b')');
        self.space = if !self.style.minify || parens {
            Space::Required
        } else {
            Space::NotRequired
        };
        self.nested_stmts(&item.stmts, &item.last, item.op_pos);
        self.level += 1;
        if !self.style.minify || !last {
            if self.wants_newline(item.op_pos, false) {
                self.newlines(item.op_pos);
                self.want_newline = true;
            }
            self.spaced_token(item.op, item.op_pos);
            self.advance(item.op_pos);
            self.wrote_semi = true;
        } else if item.stmts.is_empty() {
            if parens && !self.wants_newline(cmd.esac, false) {
                self.put_space();
            }
            self.wrote_semi = true;
        }
        self.add_comments(coms);
        self.flush_comments();
        self.level -= 1;
    }

    fn test_clause(&mut self, cmd: &'a TestClause) {
        self.raw("[[");
        self.space = Space::Required;
        let (mut coms, after) = self.hold_comments(cmd.left, cmd.right);
        self.inc_level();
        self.test_expr(&cmd.x, &mut coms);
        self.dec_level();
        if !coms.is_empty() {
            self.add_comments(coms);
            self.newlines(cmd.right);
        }
        self.spaced("]]", cmd.right);
        self.comments.extend(after);
    }

    fn test_expr(&mut self, expr: &'a TestExpr, coms: &mut Vec<&'a Comment>) {
        self.held_separate(expr.pos(), coms);
        self.test_same_line(expr, coms);
    }

    fn test_same_line(&mut self, expr: &'a TestExpr, coms: &mut Vec<&'a Comment>) {
        self.advance(expr.pos());
        match expr {
            TestExpr::Word(word) => self.word(word),
            TestExpr::Binary(expr) => {
                self.test_same_line(&expr.x, coms);
                if matches!(expr.op, Token::AndAnd | Token::OrOr) {
                    if self.style.binary_next_line && self.wants_newline(expr.y.pos(), false) {
                        self.held_newlines(expr.y.pos(), coms);
                    } else {
                        self.put_space();
                    }
                    self.raw(expr.op.text());
                    self.space = Space::Required;
                    self.test_expr(&expr.y, coms);
                } else {
                    self.put_space();
                    self.raw(expr.op.text());
                    self.put_space();
                    self.test_same_line(&expr.y, coms);
                }
            }
            TestExpr::Unary(expr) => {
                self.raw(expr.op.text());
                self.put_space();
                self.test_same_line(&expr.x, coms);
            }
            TestExpr::Paren(expr) => {
                self.byte(b'(');
                self.space = Space::NotRequired;
                self.test_expr(&expr.x, coms);
                self.byte(b')');
            }
        }
        self.advance(expr.end());
    }
}
