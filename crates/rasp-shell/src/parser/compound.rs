use super::{BASH_ZSH, MKSH, NOT_POSIX, Parser, Slip, ZSH, follow_err, quote, show};
use crate::ast::{
    ArithmCmd, Block, CStyleLoop, CaseClause, CaseItem, Command, Comment, ForClause, IfClause,
    Loop, LoopBody, LoopForm, RepeatClause, Stmt, Subshell, TryClause, WhileClause, WordIter,
};
use crate::error::Res;
use crate::lexer::valid_name;
use crate::pos::Pos;
use crate::token::Token;

fn is_keyword(word: &str, zsh: bool) -> bool {
    match word {
        "!" | "[[" | "]]" | "case" | "coproc" | "do" | "done" | "elif" | "else" | "esac" | "fi"
        | "for" | "function" | "if" | "in" | "select" | "then" | "time" | "until" | "while"
        | "{" | "}" => true,
        "end" | "foreach" | "nocorrect" | "repeat" | "declare" | "export" | "float" | "integer"
        | "local" | "readonly" | "typeset" => zsh,
        _ => false,
    }
}

fn nest_ifs(mut clauses: Vec<IfClause>, fi_pos: Pos) -> Option<IfClause> {
    let mut nested: Option<IfClause> = None;
    while let Some(mut clause) = clauses.pop() {
        clause.fi_pos = fi_pos;
        clause.els = nested.map(Box::new);
        nested = Some(clause);
    }
    nested
}

impl Parser<'_> {
    pub(super) fn subshell(&mut self, stmt: &mut Stmt) -> Res<()> {
        let lparen = self.pos;
        self.opened(lparen);
        let old = self.pre_nested(quote::SUB_CMD);
        self.next()?;
        let (mut stmts, last) = self.follow_stmts("(", lparen, &[])?;
        self.post_nested(old);
        let rparen = self.matched(lparen, Token::LeftParen, Token::RightParen);
        let rparen = self.kept(rparen, &mut stmts)?;
        self.closed();
        stmt.cmd = Some(Command::Subshell(Box::new(Subshell {
            lparen,
            rparen,
            stmts,
            last,
        })));
        Ok(())
    }

    pub(super) fn arithm_cmd(&mut self, stmt: &mut Stmt) -> Res<()> {
        let mark = self.mark();
        let read = self.plain_arithm_cmd(stmt);
        let Some(mark) = mark.filter(|_| read.is_err()) else {
            return read;
        };
        self.back_to_command(&mark, Slip::NestedGroup, Token::LeftParen);
        self.subshell(stmt)
    }

    fn plain_arithm_cmd(&mut self, stmt: &mut Stmt) -> Res<()> {
        let left = self.pos;
        let old = self.pre_nested(quote::ARITHM_EXPR_CMD);
        self.next()?;
        let unsigned = self.got(Token::Hash)?;
        if unsigned {
            self.check_lang(left, MKSH, "unsigned expressions")?;
        }
        let x = self.follow_arithm(Token::DblLeftParen, left)?;
        let right = self.arithm_end(Token::DblLeftParen, left, old)?;
        stmt.cmd = Some(Command::Arithm(Box::new(ArithmCmd {
            left,
            right,
            unsigned,
            x,
        })));
        Ok(())
    }

    pub(super) fn got_block(&mut self, stmt: &mut Stmt) -> Res<bool> {
        let Some(body) = self.open_block()? else {
            return Ok(false);
        };
        if !self.is_word("always") {
            stmt.cmd = Some(Command::Block(Box::new(body)));
            return Ok(true);
        }
        let always_pos = self.pos;
        self.check_lang(always_pos, ZSH, "`always` blocks")?;
        self.next()?;
        while self.got(Token::Newl)? || self.got(Token::Semicolon)? {}
        let Some(always) = self.open_block()? else {
            return Err(follow_err(always_pos, "always", "`{`"));
        };
        stmt.cmd = Some(Command::Try(Box::new(TryClause {
            body,
            always_pos,
            always,
        })));
        Ok(true)
    }

    fn open_block(&mut self) -> Res<Option<Block>> {
        let lbrace = self.pos;
        if self.split_brace() || self.is_word("{") {
            self.next()?;
            return self.block_body(lbrace).map(Some);
        }
        if self.is_zsh() {
            return self.zsh_open_block(lbrace);
        }
        Ok(None)
    }

    pub(super) fn block_body(&mut self, lbrace: Pos) -> Res<Block> {
        self.opened(lbrace);
        let read = self.follow_stmts("{", lbrace, &["}"]);
        if read.is_err() && self.is_word("}") {
            self.slip(Slip::EmptyGroup, self.pos);
        }
        let (mut stmts, last) = read?;
        if !self.is_word("}") {
            self.slip(Slip::OpenGroup, self.pos);
        }
        let rbrace = self.matched_rsrv(lbrace, Token::LeftBrace, Token::RightBrace);
        let rbrace = self.kept(rbrace, &mut stmts)?;
        self.closed();
        Ok(Block {
            lbrace,
            rbrace,
            stmts,
            last,
        })
    }

    fn if_branch(&mut self, position: Pos, word: &str) -> Res<IfClause> {
        let (mut cond, cond_last) = self.follow_stmts(word, position, &["then"])?;
        let then_pos = self.follow_rsrv(position, &format!("{word} <cond>"), "then");
        self.unended(&then_pos, position, [Slip::IfWithoutThen, Slip::NoThen]);
        let then_pos = self.kept(then_pos, &mut cond)?;
        let is_first = word == "if";
        if is_first {
            self.opened(then_pos);
        }
        let then = self.follow_stmts("then", then_pos, &["fi", "elif", "else"]);
        let (then, then_last) = self.kept(then, &mut cond)?;
        if is_first {
            self.closed();
        }
        Ok(IfClause {
            position,
            then_pos,
            cond,
            cond_last,
            then,
            then_last,
            last: std::mem::take(&mut self.acc_coms),
            ..IfClause::default()
        })
    }

    pub(super) fn if_clause(&mut self, stmt: &mut Stmt) -> Res<()> {
        let open_nodes = self.open_nodes;
        let position = self.pos;
        self.opened(position);
        self.next()?;
        let mut clauses = vec![self.if_branch(position, "if")?];
        while self.is_word("elif") {
            self.enter_node()?;
            let position = self.pos;
            self.opened(position);
            self.next()?;
            let branch = self.if_branch(position, "elif");
            let branch = self.kept_branches(branch, &mut clauses)?;
            clauses.push(branch);
            self.closed();
        }
        if let Some(position) = self.got_rsrv("else")? {
            self.opened(position);
            let then = self.follow_stmts("else", position, &["fi"]);
            let (then, then_last) = self.kept_branches(then, &mut clauses)?;
            self.closed();
            clauses.push(IfClause {
                position,
                then,
                then_last,
                last: std::mem::take(&mut self.acc_coms),
                ..IfClause::default()
            });
        }
        let fi_pos = self.stmt_end(position, "if", "fi");
        self.unended(&fi_pos, position, [Slip::IfWithoutFi, Slip::NoFi]);
        let fi_pos = self.kept_branches(fi_pos, &mut clauses)?;
        self.closed();
        self.open_nodes = open_nodes;
        stmt.cmd = nest_ifs(clauses, fi_pos).map(|clause| Command::If(Box::new(clause)));
        Ok(())
    }

    fn kept_branches<T>(&mut self, read: Res<T>, clauses: &mut [IfClause]) -> Res<T> {
        if read.is_err() && self.is_loose() {
            for clause in clauses {
                self.finished.append(&mut clause.cond);
                self.finished.append(&mut clause.then);
            }
        }
        read
    }

    pub(super) fn while_clause(&mut self, stmt: &mut Stmt) -> Res<()> {
        let while_pos = self.pos;
        let until = self.val == "until";
        let word = if until { "until" } else { "while" };
        self.opened(while_pos);
        self.next()?;
        self.unsep_ends = self.is_zsh();
        let (mut cond, cond_last) = self.follow_stmts(word, while_pos, &["do"])?;
        self.unsep_ends = false;
        let body = self.loop_body(stmt, while_pos, word);
        let body = self.kept(body, &mut cond)?;
        self.closed();
        stmt.cmd = Some(Command::While(Box::new(WhileClause {
            while_pos,
            until,
            cond,
            cond_last,
            body,
        })));
        Ok(())
    }

    pub(super) fn for_clause(&mut self, stmt: &mut Stmt) -> Res<()> {
        let for_pos = self.pos;
        let word = match self.val.as_str() {
            "select" => "select",
            "foreach" => "foreach",
            _ => "for",
        };
        self.opened(for_pos);
        self.next()?;
        let header = self.loop_header(word, for_pos)?;
        let body = self.loop_body(stmt, for_pos, word)?;
        if matches!(header, Loop::CStyle(_)) {
            self.closed();
        }
        self.closed();
        stmt.cmd = Some(Command::For(Box::new(ForClause {
            for_pos,
            select: word == "select",
            header,
            body,
        })));
        Ok(())
    }

    pub(super) fn repeat_clause(&mut self, stmt: &mut Stmt) -> Res<()> {
        let repeat_pos = self.pos;
        self.next()?;
        let Some(count) = self.get_word()? else {
            return Err(follow_err(repeat_pos, "repeat", "a word"));
        };
        let body = self.loop_body(stmt, repeat_pos, "repeat")?;
        stmt.cmd = Some(Command::Repeat(Box::new(RepeatClause {
            repeat_pos,
            count,
            body,
        })));
        Ok(())
    }

    fn loop_body(&mut self, stmt: &mut Stmt, pos: Pos, word: &str) -> Res<LoopBody> {
        stmt.comments.append(&mut self.acc_coms);
        if self.is_zsh() {
            while self.got(Token::Semicolon)? || self.got(Token::Newl)? {}
        }
        let (form, do_pos) = if let Some(pos) = self.got_rsrv("{")? {
            self.check_lang(pos, NOT_POSIX, &format!("{word} loops with braces"))?;
            (LoopForm::Braces, pos)
        } else if let Some(pos) = self.got_rsrv("do")? {
            (LoopForm::Do, pos)
        } else if !self.is_zsh() {
            let header = if matches!(word, "while" | "until") {
                format!("{word} <cond>")
            } else {
                format!("{word} foo [in words]")
            };
            self.slip(Slip::NoDo, self.pos);
            return Err(follow_err(pos, &header, "`do`"));
        } else if word == "foreach" {
            (LoopForm::Foreach, Pos::NONE)
        } else {
            (LoopForm::Short, Pos::NONE)
        };
        let (start, end, stops): (_, _, &'static [&'static str]) = match form {
            LoopForm::Do => ("do", "done", &["done"]),
            LoopForm::Braces => ("{", "}", &["}"]),
            LoopForm::Foreach => ("foreach", "end", &["end"]),
            LoopForm::Short => return self.short_loop_body(stmt),
        };
        let (mut stmts, last) = self.follow_stmts(start, do_pos, stops)?;
        let done_pos = self.stmt_end(pos, word, end);
        if matches!(form, LoopForm::Do) {
            self.unended(&done_pos, do_pos, [Slip::DoWithoutDone, Slip::NoDone]);
        }
        let done_pos = self.kept(done_pos, &mut stmts)?;
        Ok(LoopBody {
            do_pos,
            done_pos,
            form,
            stmts,
            last,
        })
    }

    fn short_loop_body(&mut self, stmt: &mut Stmt) -> Res<LoopBody> {
        let mut body = LoopBody {
            do_pos: Pos::NONE,
            done_pos: Pos::NONE,
            form: LoopForm::Short,
            stmts: Vec::new(),
            last: Vec::new(),
        };
        if self.tok == Token::LitWord && self.stops.contains(&self.val.as_str()) {
            return Ok(body);
        }
        if let Some(mut inner) = self.get_stmt(false, false, true)? {
            stmt.comments.append(&mut inner.comments);
            body.stmts.push(inner);
        } else if matches!(self.tok, Token::And | Token::AndPipe | Token::AndBang) {
            return Err(self.invalid_stmt_start());
        }
        Ok(body)
    }

    fn loop_header(&mut self, word: &str, pos: Pos) -> Res<Loop> {
        if word != "for" {
            return self.word_iter(word, pos).map(Loop::Words);
        }
        if matches!(self.tok, Token::LeftParen | Token::DblLeftParen) {
            self.check_lang(self.pos, BASH_ZSH, "c-style fors")?;
        }
        if self.tok != Token::DblLeftParen {
            return self.word_iter(word, pos).map(Loop::Words);
        }
        let lparen = self.pos;
        self.opened(lparen);
        let old = self.pre_nested(quote::ARITHM_EXPR_CMD);
        self.next()?;
        let init = self.arithm_expr(false)?;
        let mut cond = None;
        if !self.got(Token::DblSemicolon)? {
            self.follow(self.pos, "expr", Token::Semicolon)?;
            cond = self.arithm_expr(false)?;
            self.follow(self.pos, "expr", Token::Semicolon)?;
        }
        let post = self.arithm_expr(false)?;
        let rparen = self.arithm_end(Token::DblLeftParen, lparen, old)?;
        _ = self.got(Token::Semicolon)?;
        _ = self.got(Token::Newl)?;
        Ok(Loop::CStyle(CStyleLoop {
            rparen,
            init,
            cond,
            post,
        }))
    }

    fn word_iter(&mut self, word: &str, pos: Pos) -> Res<WordIter> {
        let mut iter = WordIter::default();
        let Some(name) = self.get_lit()? else {
            return Err(follow_err(pos, word, "a literal"));
        };
        iter.names.push(name);
        while word != "select"
            && self.tok == Token::LitWord
            && valid_name(&self.val)
            && !is_keyword(&self.val, self.is_zsh())
        {
            self.check_lang(pos, ZSH, "multi-name for loops")?;
            iter.names.push(self.cur_lit()?);
        }
        if self.got(Token::Semicolon)? {
            _ = self.got(Token::Newl)?;
            return Ok(iter);
        }
        let new_line = self.got(Token::Newl)?;
        let zsh = self.is_zsh();
        if let Some(in_pos) = self.got_rsrv("in")? {
            iter.in_pos = in_pos;
            while !self.stop_token() {
                self.word_iter_item(&mut iter)?;
            }
            let semi = self.got(Token::Semicolon)?;
            let newl = self.got(Token::Newl)?;
            if zsh && !semi && !newl {
                let left = format!("{word} foo in words");
                return Err(follow_err(pos, &left, "`;` or a newline"));
            }
        } else if zsh && !new_line && self.tok == Token::LeftParen && self.r != ')' {
            iter.lparen = self.pos;
            self.next()?;
            while !matches!(self.tok, Token::RightParen | Token::Eof) {
                if !self.got(Token::Newl)? && !self.got(Token::Semicolon)? {
                    self.word_iter_item(&mut iter)?;
                }
            }
            iter.rparen = self.matched(iter.lparen, Token::LeftParen, Token::RightParen)?;
        } else if !self.is_word("do")
            && !(zsh && (new_line || self.tok == Token::LeftParen || self.is_word("{")))
        {
            let want = if zsh {
                "`in`, `(`, `do`, `{`, `;`, or a newline"
            } else {
                "`in`, `do`, `;`, or a newline"
            };
            self.slip(Slip::NoDo, self.pos);
            return Err(follow_err(pos, &format!("{word} foo"), want));
        }
        Ok(iter)
    }

    fn word_iter_item(&mut self, iter: &mut WordIter) -> Res<()> {
        let Some(word) = self.get_word()? else {
            return Err(self.cur_err("word list can only contain words"));
        };
        iter.items.push(word);
        Ok(())
    }

    pub(super) fn case_clause(&mut self, stmt: &mut Stmt) -> Res<()> {
        let case = self.pos;
        self.opened(case);
        self.next()?;
        let Some(word) = self.get_word()? else {
            return Err(follow_err(case, "case", "a word"));
        };
        _ = self.got(Token::Newl)?;
        let braces = self.got_rsrv("{")?;
        let in_pos = if let Some(pos) = braces {
            self.check_lang(case, MKSH, "`case i {`")?;
            pos
        } else {
            self.follow_rsrv(case, "case x", "in")?
        };
        let braces = braces.is_some();
        let end = if braces { "}" } else { "esac" };
        let mut items = Vec::new();
        let read = self.case_items(&mut items, end, if braces { &["}"] } else { &["esac"] });
        self.kept_items(read, &mut items)?;
        let last: Vec<Comment> = std::mem::take(&mut self.acc_coms);
        let esac = self.stmt_end(case, "case", end);
        let esac = self.kept_items(esac, &mut items)?;
        self.closed();
        stmt.cmd = Some(Command::Case(Box::new(CaseClause {
            case,
            in_pos,
            esac,
            braces,
            word,
            items,
            last,
        })));
        Ok(())
    }

    fn kept_items<T>(&mut self, read: Res<T>, items: &mut [CaseItem]) -> Res<T> {
        if read.is_err() && self.is_loose() {
            for item in items {
                self.finished.append(&mut item.stmts);
            }
        }
        read
    }

    fn case_items(
        &mut self,
        items: &mut Vec<CaseItem>,
        stop: &str,
        stops: &'static [&'static str],
    ) -> Res<()> {
        _ = self.got(Token::Newl)?;
        while self.tok != Token::Eof && !self.is_word(stop) {
            let mut item = CaseItem {
                op: Token::DblSemicolon,
                op_pos: Pos::NONE,
                lparen: Pos::NONE,
                comments: std::mem::take(&mut self.acc_coms),
                patterns: Vec::new(),
                stmts: Vec::new(),
                last: Vec::new(),
            };
            self.opened(self.pos);
            if self.tok == Token::LeftParen && (!self.is_zsh() || self.r != '#') {
                item.lparen = self.pos;
                self.next()?;
            }
            self.case_patterns(&mut item)?;
            let old = self.pre_nested(quote::SWITCH_CASE);
            self.next()?;
            (item.stmts, item.last) = self.stmt_list(stops)?;
            self.post_nested(old);
            if !matches!(
                self.tok,
                Token::DblSemicolon | Token::SemiAnd | Token::DblSemiAnd | Token::SemiOr
            ) {
                if self.is_word(stop) {
                    self.closed();
                }
                items.push(item);
                return Ok(());
            }
            self.closed();
            item.last.append(&mut self.acc_coms);
            item.op_pos = self.pos;
            item.op = self.tok;
            self.next()?;
            _ = self.got(Token::Newl)?;
            let rest = self.acc_coms.split_off(self.aligned_coms_start());
            let mut own = std::mem::replace(&mut self.acc_coms, rest);
            item.comments.append(&mut own);
            items.push(item);
        }
        Ok(())
    }

    fn case_patterns(&mut self, item: &mut CaseItem) -> Res<()> {
        while self.tok != Token::Eof {
            let Some(word) = self.get_word()? else {
                return Err(self.cur_err("case patterns must consist of words"));
            };
            item.patterns.push(word);
            if self.tok == Token::RightParen && item.lparen.is_valid() && self.is_zsh() {
                self.zsh_case_group(item)?;
            }
            if self.tok == Token::RightParen {
                return Ok(());
            }
            if !self.got(Token::Or)? {
                return Err(self.cur_err(format!(
                    "case patterns must be separated with {}",
                    show(Token::Or)
                )));
            }
        }
        if item.patterns.is_empty() {
            return Err(self.cur_err("case patterns must consist of words"));
        }
        Ok(())
    }
}
