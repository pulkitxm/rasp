use super::{BASH, BASH_MKSH, Lang, MKSH, NOT_POSIX, Parser, ZSH, fail, follow_err_exp, quote};
use crate::ast::{
    ArithmExpr, DblQuoted, Expansion, Lit, OptState, ParamExp, ParamPrefix, Replace, Slice, Word,
    WordPart,
};
use crate::error::{Res, quoted};
use crate::lexer::{
    EOF, ESC_NEWL, MASK, NO_BYTE, is_name_char, is_name_start, is_number, is_single_param,
    valid_name,
};
use crate::pos::Pos;
use crate::token::Token;

impl Parser<'_> {
    pub(crate) fn param_exp(&mut self) -> Res<Option<ParamExp>> {
        let old = std::mem::replace(&mut self.quote, quote::RUNE_BY_RUNE);
        let mut pe = ParamExp {
            dollar: self.pos,
            short: self.tok == Token::Dollar,
            ..ParamExp::default()
        };
        let odd = self.is_plain(pe.dollar) || (self.loose && self.odd_param());
        if odd && !pe.short {
            self.loose_param(&mut pe, old)?;
            return Ok(Some(pe));
        }
        if !pe.short && self.r == '(' {
            self.check_lang(pe.dollar, ZSH, "parameter expansion flags")?;
            pe.flags = Some(self.zsh_flags()?);
        }
        if self.lang == Lang::Zsh {
            self.zsh_param_prefixes(&mut pe);
        }
        self.param_prefix(&mut pe)?;
        if !self.param_name(&mut pe)? {
            self.quote = old;
            return Ok(None);
        }
        if pe.short {
            let digit = self.val.len() == 1 && is_number(&self.val);
            if self.lang == Lang::Zsh && self.r == '[' && !digit {
                self.pos = self.next_pos();
                _ = self.rune();
                pe.index = Some(self.either_index()?);
            }
            self.quote = old;
            self.next()?;
            return Ok(Some(pe));
        }
        self.param_subscripts(&mut pe)?;
        let tok_rune = self.r;
        self.pos = self.next_pos();
        self.tok = self.param_token(self.r);
        if self.tok == Token::RightBrace {
            pe.rbrace = self.pos;
            self.quote = old;
            self.next()?;
            return Ok(Some(pe));
        }
        if self.tok != Token::Eof
            && matches!(
                pe.prefix,
                ParamPrefix::Length | ParamPrefix::Width | ParamPrefix::IsSet
            )
        {
            return Err(self.cur_err("cannot combine multiple parameter expansion operators"));
        }
        if self.param_operator(&mut pe, tok_rune, old)? {
            return Ok(Some(pe));
        }
        if !matches!(self.tok, Token::Eof | Token::RightBrace) {
            self.tok = self.param_token(self.r);
        }
        self.quote = old;
        pe.rbrace = self.matched(pe.dollar, Token::DollBrace, Token::RightBrace)?;
        Ok(Some(pe))
    }

    fn zsh_param_prefixes(&mut self, pe: &mut ParamExp) {
        loop {
            let r = self.r;
            if !matches!(r, '=' | '~' | '^') {
                return;
            }
            let (next, after) = self.peek_two();
            let doubled = char::from(next) == r && next != NO_BYTE;
            let check = if doubled { after } else { next };
            if check == NO_BYTE || check == b'}' {
                return;
            }
            if pe.short && !matches!(check, b'=' | b'~' | b'^') && !is_name_start(check) {
                return;
            }
            if doubled {
                _ = self.rune();
            }
            _ = self.rune();
            let state = if doubled { OptState::Off } else { OptState::On };
            match r {
                '=' => pe.split = state,
                '~' => pe.glob_subst = state,
                _ => pe.rc_expand = state,
            }
        }
    }

    fn param_prefix(&mut self, pe: &mut ParamExp) -> Res<()> {
        if pe.short && self.lang != Lang::Zsh {
            return Ok(());
        }
        let r = self.r;
        match r {
            '#' if self.param_name_start(pe.short) => pe.prefix = ParamPrefix::Length,
            '%' if !pe.short && self.param_name_start(false) => {
                self.check_lang(pe.dollar, MKSH, "`${%foo}`")?;
                pe.prefix = ParamPrefix::Width;
            }
            '!' if !pe.short && self.param_name_start(false) => {
                self.check_lang(pe.dollar, BASH_MKSH, "`${!foo}`")?;
                pe.prefix = ParamPrefix::Excl;
            }
            '+' if self.param_name_start(pe.short) => {
                self.check_lang(pe.dollar, ZSH, "`${+foo}`")?;
                pe.prefix = ParamPrefix::IsSet;
            }
            _ => {}
        }
        Ok(())
    }

    fn param_name_start(&mut self, short: bool) -> bool {
        let next = self.peek();
        let starts = (next != NO_BYTE && is_name_start(next))
            || (!short && (next == b'"' || next == NO_BYTE));
        if starts {
            _ = self.rune();
        }
        starts
    }

    fn param_subscripts(&mut self, pe: &mut ParamExp) -> Res<()> {
        if self.r != '[' {
            return Ok(());
        }
        let pos = self.next_pos();
        self.check_lang(pos, NOT_POSIX, "arrays")?;
        if self.lang != Lang::Zsh
            && let Some(param) = &pe.param
            && !valid_name(&param.value)
        {
            return Err(fail(pos, "cannot index a special parameter name"));
        }
        self.pos = pos;
        _ = self.rune();
        pe.index = Some(self.either_index()?);
        while self.r == '[' {
            let pos = self.next_pos();
            self.check_lang(pos, ZSH, "multiple subscripts")?;
            self.pos = pos;
            _ = self.rune();
            pe.subscripts.push(self.either_index()?);
        }
        Ok(())
    }

    fn param_operator(&mut self, pe: &mut ParamExp, tok_rune: char, old: u32) -> Res<bool> {
        match self.tok {
            Token::Slash | Token::DblSlash => {
                self.check_lang(self.pos, NOT_POSIX, "search and replace")?;
                let all = self.tok == Token::DblSlash;
                self.quote = quote::PARAM_EXP_REPL;
                self.next()?;
                let orig = self.get_word()?;
                self.quote = quote::PARAM_EXP_EXP;
                let with = if self.got(Token::Slash)? {
                    self.get_word()?
                } else {
                    None
                };
                pe.repl = Some(Replace { all, orig, with });
            }
            Token::Colon => {
                if self.lang == Lang::Zsh && (self.r == '&' || self.r.is_ascii_alphabetic()) {
                    self.zsh_modifiers(pe)?;
                    self.quote = old;
                    self.next()?;
                    return Ok(true);
                }
                self.param_slice(pe, old)?;
                return Ok(true);
            }
            Token::Caret | Token::DblCaret | Token::Comma | Token::DblComma => {
                self.check_lang(self.pos, BASH, "this expansion operator")?;
                pe.exp = Some(self.param_exp_exp()?);
            }
            Token::At | Token::Star => self.param_names(pe)?,
            Token::Plus
            | Token::ColPlus
            | Token::Minus
            | Token::ColMinus
            | Token::Quest
            | Token::ColQuest
            | Token::Assgn
            | Token::ColAssgn
            | Token::Perc
            | Token::DblPerc
            | Token::Hash
            | Token::DblHash
            | Token::ColHash
            | Token::ColPipe
            | Token::ColStar => pe.exp = Some(self.param_exp_exp()?),
            Token::Eof => {}
            _ if is_name_char(tok_rune) => {
                let what = pe.param.as_ref().map_or_else(
                    || "nested parameter expansion".to_owned(),
                    |param| quoted(&param.value),
                );
                return Err(self.cur_err(format!("{what} cannot be followed by a word")));
            }
            _ => {
                let text = quoted(&tok_rune.to_string());
                return Err(
                    self.cur_err(format!("not a valid parameter expansion operator: {text}"))
                );
            }
        }
        Ok(false)
    }

    fn param_names(&mut self, pe: &mut ParamExp) -> Res<()> {
        let excl = pe.prefix == ParamPrefix::Excl;
        if self.tok == Token::Star && !excl {
            return Err(self.cur_err("not a valid parameter expansion operator: `*`"));
        }
        if excl && self.r == '}' {
            let feature = format!("`${{!foo{}}}`", self.tok.text());
            self.check_lang(pe.dollar, BASH, &feature)?;
            pe.names = Some(self.tok);
            return self.next();
        }
        if self.tok == Token::At {
            self.check_lang(self.pos, BASH_MKSH, "this expansion operator")?;
        }
        pe.exp = Some(self.param_exp_exp()?);
        Ok(())
    }

    fn zsh_modifiers(&mut self, pe: &mut ParamExp) -> Res<()> {
        let mut pos = self.next_pos();
        self.new_lit(self.r);
        loop {
            match self.r {
                EOF => {
                    self.tok = Token::Eof;
                    return Err(self.matching_err(pe.dollar, Token::DollBrace, Token::RightBrace));
                }
                '}' => {
                    let value = self.end_lit();
                    pe.modifiers.push(self.new_literal(pos, value));
                    pe.rbrace = self.next_pos();
                    _ = self.rune();
                    return Ok(());
                }
                ':' => {
                    let value = self.end_lit();
                    pe.modifiers.push(self.new_literal(pos, value));
                    _ = self.rune();
                    pos = self.next_pos();
                    self.new_lit(self.r);
                }
                _ => {}
            }
            _ = self.rune();
        }
    }

    fn param_slice(&mut self, pe: &mut ParamExp, old: u32) -> Res<()> {
        self.check_lang(self.pos, NOT_POSIX, "slicing")?;
        let mut slice = Slice::default();
        let mut colon = self.pos;
        self.quote = quote::PARAM_EXP_SLICE;
        self.next()?;
        if self.tok != Token::Colon {
            slice.offset = Some(self.follow_arithm(Token::Colon, colon)?);
        }
        colon = self.pos;
        if self.got(Token::Colon)? {
            slice.length = Some(self.follow_arithm(Token::Colon, colon)?);
        }
        pe.slice = Some(slice);
        self.quote = old;
        pe.rbrace = self.pos;
        self.matched_arithm(pe.dollar, Token::DollBrace, Token::RightBrace)
    }

    fn nested_param(&mut self, pe: &ParamExp) -> Res<Option<WordPart>> {
        if pe.short {
            return Ok(None);
        }
        let mut quote_pos = None;
        if self.r == '"' {
            quote_pos = Some(self.next_pos());
            _ = self.rune();
        }
        let opener = self.peek();
        let left = match (self.r, opener) {
            ('$', b'{') => Token::DollBrace,
            ('$', b'(') => Token::DollParen,
            ('$', _) => return Ok(None),
            _ if quote_pos.is_some() => {
                return Err(fail(pe.dollar, "invalid nested parameter expansion"));
            }
            _ => return Ok(None),
        };
        self.pos = self.next_pos();
        self.check_lang(self.pos, ZSH, "nested parameter expansions")?;
        _ = self.rune();
        _ = self.rune();
        self.tok = left;
        let part = if left == Token::DollBrace {
            self.enter_node()?;
            let part = self.param_exp()?;
            self.leave_node();
            part.map(|part| WordPart::Param(Box::new(part)))
        } else {
            Some(WordPart::Cmd(Box::new(self.cmd_subst()?)))
        };
        let (Some(quote_pos), Some(inner)) = (quote_pos, &part) else {
            return Ok(part);
        };
        _ = inner;
        if self.r != '"' {
            self.tok = self.param_token(self.r);
            if self.tok == Token::Illegal {
                return Err(fail(pe.dollar, "invalid nested parameter expansion"));
            }
            return Err(self.quote_err(quote_pos, Token::DblQuote));
        }
        let right = self.next_pos();
        _ = self.rune();
        Ok(part.map(|part| {
            WordPart::Double(DblQuoted {
                left: quote_pos,
                right,
                dollar: false,
                parts: vec![part],
            })
        }))
    }

    fn param_name(&mut self, pe: &mut ParamExp) -> Res<bool> {
        if let Some(nested) = self.nested_param(pe)? {
            pe.nested = Some(nested);
            return Ok(true);
        }
        let pos = self.next_pos();
        match self.r {
            '?' | '-' if pe.prefix == ParamPrefix::Length && self.peek() != b'}' => {
                pe.prefix = ParamPrefix::None;
                pe.param = Some(Lit {
                    pos: pos.add_col(-1),
                    end: pos,
                    value: "#".to_owned(),
                });
            }
            '?' | '-' | '@' | '*' | '#' | '!' | '$' => {
                let value = self.r.to_string();
                _ = self.rune();
                pe.param = Some(self.new_literal(pos, value));
            }
            r if pe.short && is_single_param(r) => {
                self.val = r.to_string();
                _ = self.rune();
                pe.param = Some(self.new_literal(pos, self.val.clone()));
            }
            _ => {
                self.new_lit(self.r);
                while self.names(self.r) || self.r == ESC_NEWL || (self.r == MASK && !pe.short) {
                    _ = self.rune();
                }
                self.val = self.end_lit();
                if !is_number(&self.val) && !self.name_ok(&self.val) {
                    if pe.short {
                        return Ok(false);
                    }
                    if self.lang == Lang::Zsh && self.val.is_empty() {
                        return Ok(true);
                    }
                    return Err(fail(pos, "invalid parameter name"));
                }
                pe.param = Some(self.new_literal(pos, self.val.clone()));
            }
        }
        Ok(true)
    }

    fn param_exp_exp(&mut self) -> Res<Expansion> {
        let op = self.tok;
        if matches!(op, Token::ColHash | Token::ColPipe | Token::ColStar) {
            let feature = format!("${{name{}arg}}", op.text());
            self.check_lang(self.pos, ZSH, &feature)?;
        }
        self.quote = quote::PARAM_EXP_EXP;
        self.next()?;
        if op == Token::At {
            if !self.tok.is_lit() {
                return Err(self.cur_err("@ expansion operator requires a literal"));
            }
            match self.val.as_str() {
                "a" | "k" | "u" | "A" | "E" | "K" | "L" | "P" | "U" => {
                    self.check_lang(self.pos, BASH, "this expansion operator")?;
                }
                "#" => self.check_lang(self.pos, MKSH, "this expansion operator")?,
                "Q" => {}
                val => {
                    let text = format!("invalid @ expansion operator {}", quoted(val));
                    return Err(self.cur_err(text));
                }
            }
        }
        let word = self.get_word()?;
        Ok(Expansion { op, word })
    }

    pub(crate) fn either_index(&mut self) -> Res<ArithmExpr> {
        let lpos = self.pos;
        if self.lang == Lang::Zsh {
            return self.zsh_subscript(lpos);
        }
        let old = std::mem::replace(&mut self.quote, quote::PARAM_EXP_ARITHM);
        let expr = self.index_expr(lpos)?;
        let expr = self.more_index(expr)?;
        self.quote = old;
        self.matched_arithm(lpos, Token::LeftBrack, Token::RightBrack)?;
        Ok(expr)
    }

    pub(super) fn index_expr(&mut self, lpos: Pos) -> Res<ArithmExpr> {
        self.next()?;
        if matches!(self.tok, Token::Star | Token::At) {
            self.tok.text().clone_into(&mut self.val);
            self.tok = Token::LitWord;
        }
        if self.wide && self.tok == Token::RightBrack {
            let empty = self.new_literal(self.pos, String::new());
            return Ok(ArithmExpr::Word(Word {
                parts: vec![WordPart::Lit(empty)],
            }));
        }
        self.follow_arithm(Token::LeftBrack, lpos)
    }

    fn zsh_subscript(&mut self, lpos: Pos) -> Res<ArithmExpr> {
        let mut flags = None;
        let mut paren = None;
        if self.r == '(' {
            let mut lit = self.zsh_flags()?;
            if super::zsh::subscript_flags_valid(&lit.value) {
                flags = Some(lit);
            } else {
                lit.value = format!("({})", lit.value);
                lit.pos = lit.pos.add_col(-1);
                lit.end = lit.end.add_col(1);
                paren = Some(lit);
            }
        }
        let old = std::mem::replace(&mut self.quote, quote::ZSH_SUBSCRIPT);
        let old_depth = std::mem::replace(&mut self.zsh_sub_depth, 0);
        self.next()?;
        let mut word = self.get_word()?;
        self.quote = old;
        self.zsh_sub_depth = old_depth;
        self.matched_arithm(lpos, Token::LeftBrack, Token::RightBrack)?;
        if let Some(paren) = paren {
            let mut parts = word.map_or_else(Vec::new, |word| word.parts);
            if let Some(WordPart::Lit(first)) = parts.first_mut() {
                first.value.insert_str(0, &paren.value);
                first.pos = paren.pos;
            } else {
                parts.insert(0, WordPart::Lit(paren));
            }
            word = Some(Word { parts });
        }
        if let Some(flags) = flags {
            return Ok(ArithmExpr::Flags(Box::new(crate::ast::FlagsArithm {
                flags,
                x: word,
            })));
        }
        word.map(ArithmExpr::Word)
            .ok_or_else(|| follow_err_exp(lpos, Token::LeftBrack.text()))
    }
}
