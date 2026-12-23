use super::{BASH_MKSH, Lang, MKSH, Parser, ZSH, fail, quote};
use crate::ast::{
    ArithmExp, CmdSubst, DblQuoted, ExtGlob, Lit, ProcSubst, SglQuoted, SubstForm, Word, WordPart,
};
use crate::error::Res;
use crate::lexer::{EOF, ESC_NEWL, plain_text};
use crate::pos::Pos;
use crate::token::Token;

impl Parser<'_> {
    pub(crate) fn get_word(&mut self) -> Res<Option<Word>> {
        let parts = self.word_parts()?;
        Ok((!parts.is_empty()).then_some(Word { parts }))
    }

    pub(crate) fn get_lit(&mut self) -> Res<Option<Lit>> {
        if !self.tok.is_lit() {
            return Ok(None);
        }
        self.cur_lit().map(Some)
    }

    pub(crate) fn cur_lit(&mut self) -> Res<Lit> {
        let lit = self.new_literal(self.pos, self.val.clone());
        self.next()?;
        Ok(lit)
    }

    pub(crate) fn word_parts(&mut self) -> Res<Vec<WordPart>> {
        let old = std::mem::replace(&mut self.word_cont, true);
        let mut parts = Vec::new();
        loop {
            self.enter_node()?;
            let part = self.word_part()?;
            self.leave_node();
            let Some(part) = part else {
                break;
            };
            if let (Some(WordPart::Lit(lit)), WordPart::Cmd(subst)) = (parts.last_mut(), &part)
                && lit.value == "$"
                && subst.form == SubstForm::Backquotes
            {
                "\\$".clone_into(&mut lit.value);
            }
            parts.push(part);
            if self.spaced {
                break;
            }
        }
        self.word_cont = old;
        Ok(parts)
    }

    fn ensure_no_nested(&self, pos: Pos) -> Res<()> {
        if self.forbid_nested {
            return Err(fail(pos, "expansions not allowed in heredoc words"));
        }
        Ok(())
    }

    fn word_part(&mut self) -> Res<Option<WordPart>> {
        match self.tok {
            Token::Lit | Token::LitWord | Token::LitRedir => {
                self.cur_lit().map(|lit| Some(WordPart::Lit(lit)))
            }
            Token::DollBrace => {
                self.ensure_no_nested(self.pos)?;
                self.brace_expansion()
            }
            Token::DollDblParen | Token::DollBrack => {
                self.ensure_no_nested(self.pos)?;
                self.arithm_expansion().map(Some)
            }
            Token::DollParen => {
                self.ensure_no_nested(self.pos)?;
                let subst = self.cmd_subst()?;
                Ok(Some(WordPart::Cmd(Box::new(subst))))
            }
            Token::Dollar => {
                let Some(param) = self.param_exp()? else {
                    let lit = self.new_literal(self.pos, "$".to_owned());
                    self.next()?;
                    return Ok(Some(WordPart::Lit(lit)));
                };
                self.ensure_no_nested(param.dollar)?;
                Ok(Some(WordPart::Param(Box::new(param))))
            }
            Token::AssgnParen | Token::CmdIn | Token::CmdOut => self.proc_subst().map(Some),
            Token::SglQuote | Token::DollSglQuote => self.sgl_quoted().map(Some),
            Token::DblQuote | Token::DollDblQuote => {
                if self.quote == quote::DBL_QUOTES {
                    return Ok(None);
                }
                self.dbl_quoted().map(Some)
            }
            Token::Backquote => {
                if self.backquote_end() {
                    return Ok(None);
                }
                self.ensure_no_nested(self.pos)?;
                self.backquotes().map(Some)
            }
            Token::LeftParen if self.lang == Lang::Zsh && self.r != ')' => {
                self.zsh_glob_qualifier().map(Some)
            }
            Token::GlobQuest
            | Token::GlobStar
            | Token::GlobPlus
            | Token::GlobAt
            | Token::GlobExcl => self.ext_glob().map(Some),
            _ => Ok(None),
        }
    }

    fn brace_expansion(&mut self) -> Res<Option<WordPart>> {
        let reply = self.r == '|';
        if !matches!(self.r, '|' | ' ' | '\t' | '\n') {
            return Ok(self
                .param_exp()?
                .map(|param| WordPart::Param(Box::new(param))));
        }
        if reply {
            self.check_lang(self.pos, BASH_MKSH, "`${|stmts;}`")?;
        }
        self.check_lang(self.pos, BASH_MKSH, "`${ stmts;}`")?;
        let left = self.pos;
        let old = self.pre_nested(quote::SUB_CMD_BRACES);
        _ = self.rune();
        self.next()?;
        let (stmts, last) = self.stmt_list(&["}"])?;
        self.post_nested(old);
        let right = self.matched_rsrv(left, Token::DollBrace, Token::RightBrace)?;
        Ok(Some(WordPart::Cmd(Box::new(CmdSubst {
            left,
            right,
            form: if reply {
                SubstForm::ReplyVar
            } else {
                SubstForm::TempFile
            },
            stmts,
            last,
        }))))
    }

    fn arithm_expansion(&mut self) -> Res<WordPart> {
        let open = self.tok;
        let left = self.pos;
        let bracket = open == Token::DollBrack;
        let old = self.pre_nested(quote::ARITHM_EXPR);
        self.next()?;
        let unsigned = self.got(Token::Hash)?;
        if unsigned {
            self.check_lang(left, MKSH, "unsigned expressions")?;
        }
        let x = self.follow_arithm(open, left)?;
        let right = if bracket {
            if self.tok != Token::RightBrack {
                return Err(self.arithm_matching_err(left, Token::DollBrack, Token::RightBrack));
            }
            self.post_nested(old);
            let right = self.pos;
            self.next()?;
            right
        } else {
            self.arithm_end(Token::DollDblParen, left, old)?
        };
        Ok(WordPart::Arithm(Box::new(ArithmExp {
            left,
            right,
            bracket,
            unsigned,
            x,
        })))
    }

    fn proc_subst(&mut self) -> Res<WordPart> {
        let op = self.tok;
        let op_pos = self.pos;
        if op == Token::AssgnParen {
            self.check_lang(op_pos, ZSH, "`=(` process substitutions")?;
        }
        self.ensure_no_nested(op_pos)?;
        let old = self.pre_nested(quote::SUB_CMD);
        self.next()?;
        let (stmts, last) = self.stmt_list(&[])?;
        self.post_nested(old);
        let rparen = self.matched(op_pos, op, Token::RightParen)?;
        Ok(WordPart::Proc(Box::new(ProcSubst {
            op_pos,
            rparen,
            op,
            stmts,
            last,
        })))
    }

    fn sgl_quoted(&mut self) -> Res<WordPart> {
        let left = self.pos;
        let dollar = self.tok == Token::DollSglQuote;
        let mut r = self.r;
        self.new_lit(r);
        loop {
            match r {
                '\\' if dollar => _ = self.rune(),
                '\'' => {
                    let right = self.next_pos();
                    let value = self.end_lit();
                    _ = self.rune();
                    self.next()?;
                    return Ok(WordPart::Single(SglQuoted {
                        left,
                        right,
                        dollar,
                        value,
                    }));
                }
                ESC_NEWL => self.lit.push_str("\\\n"),
                EOF => {
                    self.tok = Token::Eof;
                    return Err(self.quote_err(left, Token::SglQuote));
                }
                _ => {}
            }
            r = self.rune_after(plain_text);
        }
    }

    fn backquotes(&mut self) -> Res<WordPart> {
        let left = self.pos;
        let old = self.pre_nested(quote::SUB_CMD_BCKQUO);
        let in_quotes = old.quote == quote::DBL_QUOTES;
        self.open_bquotes += 1;
        if in_quotes {
            self.open_bquote_dbls += 1;
        }
        _ = self.rune();
        self.next()?;
        let (stmts, last) = self.stmt_list(&[])?;
        if self.tok == Token::Backquote && self.last_bquote_esc + 1 < self.open_bquotes {
            self.tok = Token::Eof;
            return Err(self.quote_err(left, Token::Backquote));
        }
        self.drop_nested_hdocs()?;
        self.post_nested(old);
        self.open_bquotes -= 1;
        if in_quotes {
            self.open_bquote_dbls -= 1;
        }
        _ = self.rune();
        let right = self.closed_quote(left, Token::Backquote)?;
        Ok(WordPart::Cmd(Box::new(CmdSubst {
            left,
            right,
            form: SubstForm::Backquotes,
            stmts,
            last,
        })))
    }

    fn ext_glob(&mut self) -> Res<WordPart> {
        let op = self.tok;
        let op_pos = self.pos;
        self.check_lang(op_pos, BASH_MKSH, "extended globs")?;
        let mut depth = 1;
        let mut r = self.r;
        let start = (self.bsp, self.r, self.w, self.line, self.col);
        self.new_lit(r);
        loop {
            match r {
                EOF => break,
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            r = self.rune();
        }
        let value = self.end_lit();
        let word = if self.wide && value.contains(['$', '`', '"', '\'', '\\']) {
            self.pattern_word(start)?
        } else {
            None
        };
        let pattern = self.new_literal(op_pos.add_col(2), value);
        _ = self.rune();
        self.next()?;
        if depth != 0 {
            return Err(self.matching_err(op_pos, op, Token::RightParen));
        }
        Ok(WordPart::Glob(ExtGlob {
            op_pos,
            op,
            pattern,
            word,
        }))
    }

    fn pattern_word(
        &self,
        (bsp, r, w, line, col): (usize, char, u32, u32, u32),
    ) -> Res<Option<Word>> {
        let end = self.bsp.saturating_sub(1);
        let src = self.src.get(..end).unwrap_or_default();
        let mut parser = Parser::new(src, self.lang, self.max_nodes - self.open_nodes, self.plain);
        parser.wide = true;
        parser.loose = self.loose;
        (parser.bsp, parser.w, parser.line, parser.col) = (bsp, w, line, col);
        parser.r = r;
        parser.quote = quote::PARAM_EXP_EXP;
        match parser.next().and_then(|()| parser.get_word()) {
            Err(error) if error.is_too_deep() => Err(error),
            Err(_) => Ok(None),
            Ok(word) => Ok(word.filter(|_| parser.tok == Token::Eof)),
        }
    }

    pub(crate) fn cmd_subst(&mut self) -> Res<CmdSubst> {
        let left = self.pos;
        let old = self.pre_nested(quote::SUB_CMD);
        self.next()?;
        let (stmts, last) = self.stmt_list(&[])?;
        self.post_nested(old);
        let right = self.matched(left, Token::DollParen, Token::RightParen)?;
        Ok(CmdSubst {
            left,
            right,
            form: SubstForm::Parens,
            stmts,
            last,
        })
    }

    fn dbl_quoted(&mut self) -> Res<WordPart> {
        let left = self.pos;
        let dollar = self.tok == Token::DollDblQuote;
        let old = std::mem::replace(&mut self.quote, quote::DBL_QUOTES);
        self.next()?;
        let parts = self.word_parts()?;
        self.quote = old;
        let right = self.closed_quote(left, Token::DblQuote)?;
        Ok(WordPart::Double(DblQuoted {
            left,
            right,
            dollar,
            parts,
        }))
    }
}
