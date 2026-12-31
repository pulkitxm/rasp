use super::{BASH, BASH_ZSH, Lang, NOT_POSIX, Parser, Slip, ZSH, fail, follow_err, quote, show};
use crate::ast::{Assign, BinaryCmd, CallExpr, Command, Comment, Redirect, Stmt, Word, WordPart};
use crate::error::{ParseError, Res, quoted};
use crate::pos::Pos;
use crate::token::Token;

const fn starts_word(tok: Token) -> bool {
    matches!(
        tok,
        Token::DollBrace
            | Token::DollDblParen
            | Token::DollParen
            | Token::Dollar
            | Token::CmdIn
            | Token::AssgnParen
            | Token::CmdOut
            | Token::SglQuote
            | Token::DollSglQuote
            | Token::DblQuote
            | Token::DollDblQuote
            | Token::DollBrack
            | Token::GlobQuest
            | Token::GlobStar
            | Token::GlobPlus
            | Token::GlobAt
            | Token::GlobExcl
    )
}

fn join(op_pos: Pos, op: Token, mut x: Stmt, y: Stmt) -> Stmt {
    let mut joined = Stmt::at(x.position);
    joined.comments = std::mem::take(&mut x.comments);
    joined.cmd = Some(Command::Binary(Box::new(BinaryCmd { op_pos, op, x, y })));
    joined
}

impl Parser<'_> {
    pub(crate) fn follow_stmts(
        &mut self,
        left: &str,
        lpos: Pos,
        stops: &'static [&'static str],
    ) -> Res<(Vec<Stmt>, Vec<Comment>)> {
        let may_be_empty = matches!(self.lang, Lang::Zsh | Lang::Mksh);
        if !self.is_loose() && self.got(Token::Semicolon)? {
            if may_be_empty {
                return Ok((Vec::new(), Vec::new()));
            }
            return Err(follow_err(lpos, left, "a statement list"));
        }
        let (stmts, last) = self.stmt_list(stops)?;
        if stmts.is_empty() && !may_be_empty {
            return Err(follow_err(lpos, left, "a statement list"));
        }
        Ok((stmts, last))
    }

    fn at_list_end(&self, stops: &[&str]) -> Res<bool> {
        match self.tok {
            Token::LitWord => {
                if stops.contains(&self.val.as_str()) {
                    return Ok(true);
                }
                if self.val == "}" {
                    return Err(self.cur_err("`}` can only be used to close a block"));
                }
            }
            Token::RightParen => return Ok(self.quote == quote::SUB_CMD),
            Token::Backquote => return Ok(self.backquote_end()),
            Token::DblSemicolon | Token::SemiAnd | Token::DblSemiAnd | Token::SemiOr => {
                if self.quote == quote::SWITCH_CASE {
                    return Ok(true);
                }
                return Err(self.cur_err(format!(
                    "{} can only be used in a case clause",
                    show(self.tok)
                )));
            }
            _ => {}
        }
        Ok(false)
    }

    pub(crate) fn stmt_list(
        &mut self,
        stops: &'static [&'static str],
    ) -> Res<(Vec<Stmt>, Vec<Comment>)> {
        let old_stops = std::mem::replace(&mut self.stops, stops);
        let mut stmts = Vec::new();
        if let Err(error) = self.fill_stmts(stops, &mut stmts) {
            self.finished.append(&mut stmts);
            return Err(error);
        }
        self.stops = old_stops;
        let split =
            if self.tok == Token::LitWord && matches!(self.val.as_str(), "elif" | "else" | "fi") {
                self.aligned_coms_start()
            } else {
                self.acc_coms.len()
            };
        let rest = self.acc_coms.split_off(split);
        let last = std::mem::replace(&mut self.acc_coms, rest);
        Ok((stmts, last))
    }

    fn fill_stmts(&mut self, stops: &'static [&'static str], stmts: &mut Vec<Stmt>) -> Res<()> {
        let unsep_ends = std::mem::take(&mut self.unsep_ends);
        let mut got_end = true;
        while self.tok != Token::Eof {
            let new_line = self.got(Token::Newl)?;
            if !new_line && !got_end && unsep_ends {
                break;
            }
            if self.is_loose() {
                if stops.contains(&"}") {
                    self.split_closing_brace();
                }
                self.wants_statement(new_line || got_end);
                if self.ends_a_list() || (!new_line && !got_end) {
                    break;
                }
            }
            if self.at_list_end(stops)? {
                break;
            }
            if !new_line && !got_end {
                return Err(self.cur_err("statements must be separated by &, ; or a newline"));
            }
            if self.tok == Token::Eof {
                break;
            }
            let Some(stmt) = self.get_stmt(true, false, false)? else {
                if self.is_loose() {
                    break;
                }
                return Err(self.invalid_stmt_start());
            };
            got_end = stmt.semicolon.is_valid();
            stmts.push(stmt);
        }
        Ok(())
    }

    pub(crate) fn aligned_coms_start(&self) -> usize {
        let col = self.pos.col();
        let aligned = self
            .acc_coms
            .iter()
            .rev()
            .take_while(|comment| comment.hash.col() == col)
            .count();
        self.acc_coms.len() - aligned
    }

    pub(crate) fn invalid_stmt_start(&self) -> ParseError {
        let why = match self.tok {
            Token::Semicolon
            | Token::And
            | Token::Or
            | Token::AndAnd
            | Token::OrOr
            | Token::AndPipe
            | Token::AndBang => "can only immediately follow a statement",
            Token::RightParen => "can only be used to close a subshell",
            _ => "is not a valid start for a statement",
        };
        self.cur_err(format!("{} {why}", show(self.tok)))
    }

    pub(crate) fn do_redirect(&mut self, stmt: &mut Stmt) -> Res<()> {
        let fd = self.get_lit()?;
        self.opened(self.pos);
        if let Some(fd) = &fd
            && fd.value.starts_with('{')
        {
            self.check_lang(fd.pos, BASH_ZSH, "`{varname}` redirects")?;
        }
        let op = self.tok;
        let op_pos = self.pos;
        let feature = format!("{} redirects", show(op));
        match op {
            Token::RdrAll | Token::AppAll => self.check_lang(op_pos, NOT_POSIX, &feature)?,
            Token::AppClob | Token::RdrAllClob | Token::AppAllClob => {
                self.check_lang(op_pos, ZSH, &feature)?;
            }
            _ => {}
        }
        self.next()?;
        let mut redir = Redirect {
            op_pos,
            op,
            fd,
            word: Word::default(),
            hdoc: None,
        };
        if redir.is_hdoc() {
            let old = std::mem::replace(&mut self.quote, quote::HDOC_WORD);
            self.forbid_nested = true;
            redir.word = self.follow_word(op, op_pos)?;
            self.queue_hdoc(&mut redir);
            stmt.redirs.push(redir);
            self.quote = old;
            self.forbid_nested = false;
            if self.tok == Token::Newl {
                self.got_line_com(stmt);
                self.do_heredocs()?;
            }
            self.closed();
            return Ok(());
        }
        if op == Token::WordHdoc {
            self.check_lang(op_pos, NOT_POSIX, "herestrings")?;
        }
        redir.word = self.follow_word(op, op_pos)?;
        stmt.redirs.push(redir);
        self.closed();
        Ok(())
    }

    fn redirects(&mut self, stmt: &mut Stmt) -> Res<()> {
        while self.peek_redir() {
            self.do_redirect(stmt)?;
        }
        Ok(())
    }

    fn got_line_com(&mut self, stmt: &mut Stmt) {
        if self
            .acc_coms
            .first()
            .is_some_and(|comment| comment.hash == self.line_com)
        {
            stmt.comments.push(self.acc_coms.remove(0));
        }
    }

    pub(crate) fn get_stmt(
        &mut self,
        read_end: bool,
        bin_cmd: bool,
        fn_body: bool,
    ) -> Res<Option<Stmt>> {
        let open_nodes = self.open_nodes;
        self.enter_node()?;
        let mut stmt = Stmt::at(self.pos);
        self.split_not();
        if self.got_rsrv("!")?.is_some() {
            stmt.negated = true;
            if self.stop_token() {
                return Err(fail(stmt.position, "`!` cannot form a statement alone"));
            }
            if self.got_rsrv("!")?.is_some() {
                return Err(fail(
                    stmt.position,
                    "cannot negate a command multiple times",
                ));
            }
        }
        let Some(mut stmt) = self.stmt_pipe(stmt, false)? else {
            self.open_nodes = open_nodes;
            return Ok(None);
        };
        while matches!(self.tok, Token::AndAnd | Token::OrOr) {
            if bin_cmd {
                self.open_nodes = open_nodes;
                return Ok(Some(stmt));
            }
            self.enter_node()?;
            let op = self.tok;
            let op_pos = self.pos;
            self.next()?;
            _ = self.got(Token::Newl)?;
            let Some(y) = self.get_stmt(false, true, false)? else {
                return Err(follow_err(op_pos, op.text(), "a statement"));
            };
            stmt = join(op_pos, op, stmt, y);
        }
        if read_end {
            self.stmt_separator(&mut stmt)?;
        }
        if !bin_cmd && !fn_body {
            self.got_line_com(&mut stmt);
        }
        self.open_nodes = open_nodes;
        Ok(Some(stmt))
    }

    fn stmt_separator(&mut self, stmt: &mut Stmt) -> Res<()> {
        match self.tok {
            Token::Semicolon => {}
            Token::And => stmt.background = true,
            Token::OrAnd => stmt.coprocess = true,
            Token::AndPipe | Token::AndBang => stmt.disown = true,
            _ => return Ok(()),
        }
        stmt.semicolon = self.pos;
        self.next()
    }

    pub(crate) fn stmt_pipe(&mut self, mut stmt: Stmt, bin_cmd: bool) -> Res<Option<Stmt>> {
        stmt.comments = std::mem::take(&mut self.acc_coms);
        self.opened(self.pos);
        self.redirects(&mut stmt)?;
        self.closed();
        let early_redirs = !stmt.redirs.is_empty();
        self.stmt_command(&mut stmt)?;
        if stmt.cmd.is_none() && stmt.redirs.is_empty() {
            let mut comments = std::mem::take(&mut stmt.comments);
            comments.append(&mut self.acc_coms);
            self.acc_coms = comments;
            return Ok(None);
        }
        if early_redirs
            && stmt
                .cmd
                .as_ref()
                .is_some_and(|cmd| !matches!(cmd, Command::Call(_)))
        {
            self.check_lang(stmt.position, ZSH, "redirects before compound commands")?;
        }
        self.redirects(&mut stmt)?;
        let open_nodes = self.open_nodes;
        while matches!(self.tok, Token::Or | Token::OrAnd) {
            if bin_cmd || (self.tok == Token::OrAnd && self.lang == Lang::Mksh) {
                break;
            }
            self.enter_node()?;
            let op = self.tok;
            let op_pos = self.pos;
            self.next()?;
            _ = self.got(Token::Newl)?;
            let mut next = Stmt::at(self.pos);
            next.negated = self.is_loose() && self.got_rsrv("!")?.is_some();
            let Some(y) = self.stmt_pipe(next, true)? else {
                return Err(follow_err(op_pos, op.text(), "a statement"));
            };
            let negated = std::mem::take(&mut stmt.negated);
            stmt = join(op_pos, op, stmt, y);
            stmt.negated = negated;
        }
        self.open_nodes = open_nodes;
        Ok(Some(stmt))
    }

    fn stmt_command(&mut self, stmt: &mut Stmt) -> Res<()> {
        match self.tok {
            Token::LitWord => {
                if self.got_block(stmt)? {
                    return Ok(());
                }
                self.reserved_or_call(stmt)
            }
            Token::Backquote if self.backquote_end() => Ok(()),
            tok if starts_word(tok) || matches!(tok, Token::Backquote | Token::Lit) => {
                if self.got_block(stmt)? {
                    return Ok(());
                }
                self.opened(self.pos);
                if self.has_valid_ident() {
                    self.call_expr(stmt, None, true)?;
                } else {
                    let word = Word {
                        parts: self.word_parts()?,
                    };
                    if !self.is_loose() && self.got(Token::LeftParen)? {
                        return Err(fail(word.pos(), "invalid func name"));
                    }
                    self.call_expr(stmt, Some(word), false)?;
                }
                self.closed();
                Ok(())
            }
            Token::LeftParen if self.r == ')' && !self.is_loose() => {
                _ = self.rune();
                let pos = self.pos;
                self.next()?;
                if self.is_word("{") {
                    self.check_lang(pos, ZSH, "anonymous functions")?;
                }
                self.func_decl(stmt, pos, (false, true), Vec::new())
            }
            Token::LeftParen => self.subshell(stmt),
            Token::DblLeftParen => self.arithm_cmd(stmt),
            _ => Ok(()),
        }
    }

    fn reserved_or_call(&mut self, stmt: &mut Stmt) -> Res<()> {
        let feature = self.reserved(stmt)?;
        if stmt.cmd.is_some() {
            return Ok(());
        }
        self.opened(self.pos);
        if self.has_valid_ident() {
            self.call_expr(stmt, None, true)?;
            self.closed();
            return Ok(());
        }
        let name = self.new_literal(self.pos, self.val.as_str());
        self.next()?;
        let names_function = !self.is_loose() || super::loose::names_function(&name.value);
        if names_function && self.tok == Token::LeftParen && (!self.is_zsh() || self.r == ')') {
            let paren = self.pos;
            self.next()?;
            if !self.skip_parameters()? {
                self.slip(Slip::CallParen, paren);
                self.tok = Token::LeftParen;
                self.pos = paren;
                let parts = vec![WordPart::Lit(name)];
                stmt.cmd = Some(Command::Call(Box::new(CallExpr {
                    assigns: Vec::new(),
                    args: vec![Word { parts }],
                })));
                self.closed();
                return Ok(());
            }
            self.follow(name.pos, "foo(", Token::RightParen)?;
            if !self.valid_func_name(&name.value) {
                return Err(fail(name.pos, "invalid func name"));
            }
            self.func_decl(stmt, name.pos, (false, true), vec![name])?;
            self.closed();
            return Ok(());
        }
        if let Some(feature) = feature
            && stmt.redirs.is_empty()
        {
            self.check_lang(name.pos, NOT_POSIX, feature)?;
        }
        let mut word = Word {
            parts: vec![WordPart::Lit(name)],
        };
        if self.is_zsh() && !self.spaced {
            word.parts.append(&mut self.word_parts()?);
        }
        self.call_expr(stmt, Some(word), false)?;
        self.closed();
        Ok(())
    }

    pub(crate) fn valid_func_name(&self, name: &str) -> bool {
        match self.lang {
            Lang::Posix => crate::lexer::valid_name(name),
            Lang::Mksh => !name.contains(['*', '?', '[', ']']),
            _ => true,
        }
    }

    fn reserved(&mut self, stmt: &mut Stmt) -> Res<Option<&'static str>> {
        let posix = self.lang == Lang::Posix;
        match self.val.as_str() {
            "if" => self.if_clause(stmt)?,
            "while" | "until" => self.while_clause(stmt)?,
            "select" if posix => return Ok(Some("`select` loops")),
            "for" | "select" => self.for_clause(stmt)?,
            "foreach" if self.is_zsh() => self.for_clause(stmt)?,
            "repeat" if self.is_zsh() => self.repeat_clause(stmt)?,
            "end" if self.is_zsh() => {
                return Err(self.cur_err("`end` can only be used to end a `foreach`"));
            }
            "case" => self.case_clause(stmt)?,
            "}" | "then" | "elif" | "else" | "fi" | "do" | "done" | "esac" | "!" => {
                if stmt.redirs.is_empty() || self.is_zsh() {
                    self.misplaced(stmt.negated)?;
                }
            }
            "[[" | "]]" if posix => {
                if stmt.redirs.is_empty() {
                    self.check_lang(self.pos, NOT_POSIX, "`[[ ]]` tests")?;
                }
            }
            "[[" => self.test_clause(stmt)?,
            "]]" => return Err(self.cur_err("`]]` can only be used to close a test")),
            "let" if !posix => {
                self.opened(self.pos);
                self.let_clause(stmt)?;
                self.closed();
            }
            "function" if posix => return Ok(Some("`function` declarations")),
            "function" => {
                self.opened(self.pos);
                self.keyword_func(stmt)?;
                self.closed();
            }
            "declare" | "local" | "export" | "readonly" | "typeset" | "nameref" => {
                if self.is_decl_keyword() {
                    self.opened(self.pos);
                    self.decl_clause(stmt, Vec::new())?;
                    self.closed();
                }
            }
            "time" if !posix => self.time_clause(stmt)?,
            "coproc" if self.lang.is_bash() => self.coproc_clause(stmt)?,
            "@test" if self.lang == Lang::Bats => {
                self.opened(self.pos);
                self.test_decl(stmt)?;
                self.closed();
            }
            _ => {}
        }
        Ok(None)
    }

    fn misplaced(&self, negated: bool) -> Res<()> {
        let val = self.val.as_str();
        let usage = match val {
            "}" => "to close a block",
            "then" | "elif" | "else" => "in an `if`",
            "fi" => "to end an `if`",
            "do" => "in a loop",
            "done" => "to end a loop",
            "esac" => "to end a `case`",
            _ if negated => return Ok(()),
            _ => "in full statements",
        };
        Err(self.cur_err(format!("{} can only be used {usage}", quoted(val))))
    }

    pub(crate) fn is_decl_keyword(&self) -> bool {
        match self.val.as_str() {
            "declare" => self.lang.is_bash() || self.is_zsh(),
            "local" | "export" | "readonly" | "typeset" | "nameref" => self.lang != Lang::Posix,
            _ => false,
        }
    }

    fn unexpected_in_call(&self, args: &[Word]) -> ParseError {
        if let Some(cmd) = args.first().and_then(Word::lit)
            && super::clause::is_compound(Token::LitWord, &cmd)
        {
            let feature = format!("the {} builtin", quoted(&cmd));
            if let Err(err) = self.check_lang(self.pos, BASH, &feature) {
                return err;
            }
        }
        self.cur_err(format!(
            "a command can only contain words and redirects; encountered {}",
            show(self.tok)
        ))
    }

    fn call_expr(&mut self, stmt: &mut Stmt, word: Option<Word>, assign: bool) -> Res<()> {
        let mut assigns = Vec::new();
        let mut args: Vec<Word> = word.into_iter().collect();
        if assign {
            assigns.push(self.get_assign(true)?);
        }
        loop {
            let is_lit = matches!(self.tok, Token::LitWord | Token::Lit);
            if is_lit && args.is_empty() && self.has_valid_ident() {
                assigns.push(self.get_assign(true)?);
                continue;
            }
            if self.tok == Token::LitWord && args.is_empty() && self.is_decl_keyword() {
                check_inline_assigns(&assigns)?;
                return self.decl_clause(stmt, assigns);
            }
            match self.tok {
                Token::RightParen if self.quote != quote::SUB_CMD && !self.is_loose() => {
                    return Err(self.unexpected_in_call(&args));
                }
                _ if self.stop_token() => break,
                Token::LeftParen | Token::DblLeftParen if self.is_loose() => {
                    self.slip(Slip::CallParen, self.pos);
                    break;
                }
                Token::LitWord => {
                    let mut word = Word {
                        parts: vec![WordPart::Lit(self.cur_lit()?)],
                    };
                    if self.is_zsh() && !self.spaced {
                        word.parts.append(&mut self.word_parts()?);
                    }
                    args.push(word);
                }
                Token::DblLeftParen => {
                    return Err(self.cur_err("`((` can only be used to open an arithmetic cmd"));
                }
                tok if starts_word(tok)
                    || matches!(tok, Token::Lit | Token::Backquote)
                    || (tok == Token::LeftParen && self.is_zsh() && self.r != ')') =>
                {
                    let parts = self.word_parts()?;
                    args.push(Word { parts });
                }
                _ if self.peek_redir() => self.do_redirect(stmt)?,
                _ => return Err(self.unexpected_in_call(&args)),
            }
        }
        if !args.is_empty() && !self.is_loose() {
            check_inline_assigns(&assigns)?;
        }
        stmt.cmd = Some(Command::Call(Box::new(CallExpr { assigns, args })));
        Ok(())
    }
}

fn check_inline_assigns(assigns: &[Assign]) -> Res<()> {
    assigns
        .iter()
        .find(|assign| assign.index.is_some() || assign.array.is_some())
        .map_or(Ok(()), |assign| {
            Err(fail(assign.pos(), "inline variables cannot be arrays"))
        })
}
