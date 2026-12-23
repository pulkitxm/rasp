use crate::error::Res;
use crate::parser::{Lang, Parser, quote};
use crate::pos::Pos;
use crate::token::Token;

pub(crate) const EOF: char = '\u{10ffff}';
pub(crate) const ESC_NEWL: char = '\u{10fffe}';
pub(crate) const NO_BYTE: u8 = 0x80;
const PEEK_LIMIT: usize = 1024;

const fn is_reg_op(r: char) -> bool {
    matches!(
        r,
        ';' | '"' | '\'' | '(' | ')' | '$' | '|' | '&' | '>' | '<' | '`'
    )
}

const fn is_param_op(r: char) -> bool {
    matches!(
        r,
        '}' | '#'
            | '!'
            | ':'
            | '-'
            | '+'
            | '='
            | '?'
            | '%'
            | '['
            | ']'
            | '/'
            | '^'
            | ','
            | '@'
            | '*'
    )
}

const fn is_arithm_op(r: char) -> bool {
    matches!(
        r,
        '+' | '-'
            | '!'
            | '~'
            | '*'
            | '/'
            | '%'
            | '('
            | ')'
            | '^'
            | '<'
            | '>'
            | ':'
            | '='
            | ','
            | '?'
            | '|'
            | '&'
            | '['
            | ']'
            | '#'
            | '.'
    )
}

pub(crate) const fn is_single_param(r: char) -> bool {
    matches!(r, '@' | '*' | '#' | '$' | '?' | '!' | '-' | '0'..='9')
}

pub(crate) const fn is_name_char(r: char) -> bool {
    r.is_ascii_alphanumeric() || r == '_'
}

pub(crate) const fn is_name_start(byte: u8) -> bool {
    is_single_param(byte as char) || is_name_char(byte as char)
}

pub(crate) const MASK: char = '\u{1}';
const GLUED: [&str; 13] = [
    "if", "then", "elif", "else", "fi", "while", "until", "do", "done", "for", "select", "case",
    "esac",
];

pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| is_name_char(c) || c == MASK)
}

pub(crate) fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

const fn plain_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'/' | b'-' | b',' | b':' | b'%')
}

pub(crate) const fn plain_text(byte: u8) -> bool {
    matches!(byte, b' '..=b'~') && !matches!(byte, b'"' | b'\'' | b'\\' | b'`' | b'$')
}

enum Peeked {
    Byte(u8),
    End,
    Full,
}

impl Parser<'_> {
    pub(crate) fn names(&self, r: char) -> bool {
        is_name_char(r) || (self.wide && r.is_alphabetic())
    }

    pub(crate) fn name_ok(&self, name: &str) -> bool {
        valid_name(name)
            || (self.wide
                && !name.starts_with(|c: char| c.is_ascii_digit())
                && !name.is_empty()
                && name.chars().all(|r| self.names(r)))
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.src.as_bytes().get(at).copied()
    }

    pub(crate) fn rune(&mut self) -> char {
        if self.r == '\n' || self.r == ESC_NEWL {
            self.line += 1;
            self.col = 0;
        }
        self.col += self.w;
        let mut bquotes = 0;
        loop {
            let Some(b) = self.byte(self.bsp) else {
                self.bsp = self.src.len() + 1;
                self.r = EOF;
                self.w = 1;
                return EOF;
            };
            if b >= 0x80 {
                return self.wide_rune();
            }
            self.bsp += 1;
            match b {
                0 => {
                    self.col += 1;
                    continue;
                }
                b'\r' if self.peek() == b'\n' && !(self.wide && self.r == '\\') => {
                    self.col += 1;
                    continue;
                }
                b'\\' => {
                    if self.r != '\\' {
                        match self.peek_two() {
                            (b'\n', _) => return self.escaped_newline(1, bquotes),
                            (b'\r', b'\n') if !self.wide => {
                                return self.escaped_newline(2, bquotes);
                            }
                            _ => {}
                        }
                    }
                    if self.escaped_for_backquotes(bquotes) {
                        bquotes += 1;
                        self.col += 1;
                        continue;
                    }
                }
                b'`' => self.last_bquote_esc = bquotes,
                _ => {}
            }
            let r = char::from(b);
            if self.lit_active {
                self.lit.push(r);
            }
            self.w = 1;
            self.r = r;
            return r;
        }
    }

    pub(crate) fn rune_after(&mut self, plain: fn(u8) -> bool) -> char {
        let rest = self.src.get(self.bsp..).unwrap_or_default();
        let len = rest.bytes().take_while(|byte| plain(*byte)).count();
        if let Some(run) = rest.get(..len)
            && let Some(last) = run.chars().next_back()
        {
            if self.r == '\n' || self.r == ESC_NEWL {
                self.line += 1;
                self.col = 0;
            }
            self.col += self.w + offset(len) - 1;
            self.bsp += len;
            if self.lit_active {
                self.lit.push_str(run);
            }
            self.w = 1;
            self.r = last;
        }
        self.rune()
    }

    fn escaped_for_backquotes(&self, bquotes: u32) -> bool {
        if self.open_bquotes == 0 {
            return false;
        }
        match self.byte(self.bsp) {
            Some(b'$' | b'`' | b'\\') => bquotes < self.open_bquotes,
            Some(b'"') => bquotes < self.open_bquote_dbls,
            _ => false,
        }
    }

    fn wide_rune(&mut self) -> char {
        let r = self
            .src
            .get(self.bsp..)
            .and_then(|rest| rest.chars().next())
            .unwrap_or(char::REPLACEMENT_CHARACTER);
        if self.lit_active {
            self.lit.push(r);
        }
        self.bsp += r.len_utf8();
        self.w = width(r);
        self.r = r;
        r
    }

    fn escaped_newline(&mut self, w: u32, bquotes: u32) -> char {
        if self.r != ESC_NEWL {
            let start = offset(self.bsp).saturating_sub(1 + bquotes);
            self.esc_newl_pos = Pos::new(start, self.line, self.col.saturating_sub(bquotes));
        }
        self.col += w - 1;
        self.bsp += w as usize;
        self.esc_newl_end = Some(offset(self.bsp));
        self.w = w;
        self.r = ESC_NEWL;
        ESC_NEWL
    }

    pub(crate) fn peek(&self) -> u8 {
        self.byte(self.bsp).unwrap_or(NO_BYTE)
    }

    pub(crate) fn peek_two(&self) -> (u8, u8) {
        (self.peek(), self.byte(self.bsp + 1).unwrap_or(NO_BYTE))
    }

    pub(crate) fn plain_token(&self) -> bool {
        self.is_plain(self.pos)
    }

    fn plain_here(&self) -> bool {
        self.is_plain(self.next_pos())
    }

    pub(crate) fn is_plain(&self, pos: Pos) -> bool {
        self.plain_len(pos) == Some(0)
    }

    pub(crate) fn plain_sign(&self) -> bool {
        self.plain_len(self.pos).is_some_and(|len| len > 0)
    }

    fn sign_here(&self) -> Option<usize> {
        self.plain_len(self.next_pos()).filter(|len| *len > 0)
    }

    fn plain_len(&self, pos: Pos) -> Option<usize> {
        if self.plain.is_empty() {
            return None;
        }
        let at = pos.offset() as usize;
        let index = self.plain.binary_search_by_key(&at, |(at, _)| *at).ok()?;
        self.plain.get(index).map(|(_, len)| *len)
    }

    pub(crate) fn next_pos(&self) -> Pos {
        Pos::new(offset(self.bsp).saturating_sub(self.w), self.line, self.col)
    }

    pub(crate) fn lit_end(&self, pos: Pos) -> Pos {
        let end = if self.zsh_rbrace.is_valid() {
            self.zsh_rbrace
        } else {
            self.next_pos()
        };
        if self.esc_newl_end == Some(end.offset()) || self.r == ESC_NEWL {
            if pos.after(self.esc_newl_pos) {
                return pos;
            }
            return self.esc_newl_pos;
        }
        end
    }

    pub(crate) fn new_lit(&mut self, r: char) {
        self.lit.clear();
        self.lit_active = true;
        if r != EOF && r != ESC_NEWL {
            self.lit.push(r);
        }
    }

    pub(crate) fn end_lit(&mut self) -> String {
        self.lit_active = false;
        if self.r != EOF && self.r != ESC_NEWL {
            let len = self.lit.len().saturating_sub(self.w as usize);
            if self.lit.is_char_boundary(len) {
                self.lit.truncate(len);
            }
        }
        self.lit.clone()
    }

    fn next_keep_spaces(&mut self) -> Res<()> {
        let mut r = self.r;
        if self.quote & (quote::HDOC_BODY | quote::HDOC_BODY_TABS) == 0 {
            while r == ESC_NEWL {
                r = self.rune();
            }
        }
        self.pos = self.next_pos();
        match self.quote {
            quote::RUNE_BY_RUNE => self.tok = Token::Illegal,
            quote::DBL_QUOTES => match r {
                '`' | '"' | '$' => self.tok = self.dq_token(r),
                _ => self.advance_lit_dquote(r),
            },
            quote::ZSH_SUBSCRIPT => match r {
                '`' | '$' => self.tok = self.dq_token(r),
                ']' if self.zsh_sub_depth == 0 => {
                    _ = self.rune();
                    self.tok = Token::RightBrack;
                }
                _ => self.advance_lit_zsh_subscript(r),
            },
            quote::HDOC_BODY | quote::HDOC_BODY_TABS => match r {
                '`' | '$' if !self.at_expanding_stop() => self.tok = self.dq_token(r),
                _ => return self.advance_lit_hdoc(r),
            },
            quote::PARAM_EXP_REPL if r == '/' => {
                _ = self.rune();
                self.tok = Token::Slash;
            }
            quote::PARAM_EXP_REPL | quote::PARAM_EXP_EXP => match r {
                '}' => self.tok = self.param_token(r),
                '`' | '"' | '$' | '\'' => self.tok = self.reg_token(r),
                _ => self.advance_lit_other(r),
            },
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn next(&mut self) -> Res<()> {
        let mut trailing = None;
        loop {
            self.line_com = Pos::NONE;
            if self.zsh_split {
                self.zsh_split = false;
                self.zsh_kept_rbrace = Pos::NONE;
            }
            if self.zsh_rbrace.is_valid() {
                self.tok = Token::LitWord;
                "}".clone_into(&mut self.val);
                self.pos = self.zsh_rbrace;
                self.spaced = true;
                self.eql_offs = None;
                self.zsh_split = true;
                self.zsh_rbrace = Pos::NONE;
                break;
            }
            if self.r == EOF {
                self.tok = Token::Eof;
                break;
            }
            self.spaced = false;
            if self.quote & quote::ALL_KEEP_SPACES != 0 {
                self.next_keep_spaces()?;
                break;
            }
            let Some(r) = self.skip_space()? else {
                break;
            };
            let Some(hash) = self.next_token(r) else {
                break;
            };
            if trailing.is_none() && self.tok != Token::Newl {
                trailing = Some(hash);
            }
        }
        if let Some(hash) = trailing {
            self.line_com = hash;
        }
        Ok(())
    }

    fn skip_space(&mut self) -> Res<Option<char>> {
        let mut r = self.r;
        loop {
            match r {
                EOF => {
                    self.tok = Token::Eof;
                    return Ok(None);
                }
                ESC_NEWL => r = self.rune(),
                ' ' | '\t' | '\r' => {
                    self.spaced = true;
                    r = self.rune();
                }
                '\n' => {
                    if self.tok == Token::Newl {
                        r = self.rune();
                        continue;
                    }
                    self.spaced = true;
                    self.tok = Token::Newl;
                    if self.quote != quote::HDOC_WORD && self.heredocs.len() > self.buried_hdocs {
                        self.do_heredocs()?;
                    }
                    return Ok(None);
                }
                _ => return Ok(Some(r)),
            }
        }
    }

    fn next_token(&mut self, r: char) -> Option<Pos> {
        if self.lang == Lang::Zsh && self.zsh_word_start() {
            self.zsh_brace_depth = 0;
        }
        self.pos = self.next_pos();
        if self.quote == quote::TEST_EXPR_REGEXP && self.word_cont && self.spaced {
            self.quote = quote::TEST_EXPR;
        }
        if self.sign_end == Some(self.pos.offset()) {
            self.spaced = true;
        }
        if let Some(len) = self.sign_here() {
            self.next_sign(len);
            return None;
        }
        if self.quote & quote::ALL_REG_TOKENS != 0 {
            return self.next_regular(r);
        }
        if self.quote == quote::PARAM_EXP_ARITHM && r == '#' {
            self.advance_lit_other(r);
        } else if self.quote == quote::ARITHM_EXPR_LET && matches!(r, '|' | '&' | '<' | '>') {
            self.spaced = true;
            self.tok = self.reg_token(r);
        } else if self.quote & quote::ALL_ARITHM_EXPR != 0
            && is_arithm_op(r)
            && !(self.loose && r == '.')
        {
            self.tok = self.arithm_token(r);
        } else if self.quote & quote::ALL_PARAM_EXP != 0 && is_param_op(r) {
            self.tok = self.param_token(r);
        } else if self.quote == quote::TEST_EXPR_REGEXP {
            self.next_regexp(r);
        } else if is_reg_op(r) {
            self.tok = self.reg_token(r);
        } else {
            self.advance_lit_other(r);
        }
        None
    }

    fn next_sign(&mut self, len: usize) {
        let at = self.pos.offset() as usize;
        self.src
            .get(at..at + len)
            .unwrap_or_default()
            .clone_into(&mut self.val);
        while self.r != EOF && (self.next_pos().offset() as usize) < at + len {
            _ = self.rune();
        }
        self.sign_end = Some(self.next_pos().offset());
        self.spaced = true;
        self.tok = Token::LitWord;
        self.eql_offs = None;
    }

    fn next_regexp(&mut self, r: char) {
        match r {
            ';' | '"' | '\'' | '$' | '&' | '>' | '<' | '`' => self.tok = self.reg_token(r),
            ')' if self.rx_open_parens <= 0 => {
                self.tok = Token::RightParen;
                self.quote = quote::TEST_EXPR;
                _ = self.rune();
            }
            _ => self.advance_lit_re(r),
        }
    }

    fn next_regular(&mut self, r: char) -> Option<Pos> {
        match r {
            '<' if self.lang == Lang::Zsh && self.zsh_num_range() => self.advance_lit_none(r),
            ';' | '"' | '\'' | '(' | ')' | '$' | '|' | '&' | '>' | '<' | '`' => {
                self.tok = self.reg_token(r);
            }
            '#' if self.spaced || !self.word_cont => return Some(self.comment()),
            '[' if self.quote == quote::ARRAY_ELEMS
                && (self.spaced || matches!(self.tok, Token::LeftParen | Token::Newl))
                && !self.plain_here() =>
            {
                _ = self.rune();
                self.tok = Token::LeftBrack;
            }
            '=' if self.peek() == b'(' => {
                _ = self.rune();
                _ = self.rune();
                self.tok = Token::AssgnParen;
            }
            '=' if self.quote == quote::ARRAY_ELEMS && (!self.loose || self.closed_index()) => {
                _ = self.rune();
                self.tok = Token::Assgn;
            }
            '[' if self.plain_here() => {
                let double = self.rune() == '[';
                if double {
                    _ = self.rune();
                }
                self.tok = Token::LitWord;
                if double { "[[" } else { "[" }.clone_into(&mut self.val);
                self.eql_offs = None;
            }
            '!' | '{' if self.plain_here() => {
                _ = self.rune();
                self.tok = Token::LitWord;
                self.val = r.to_string();
                self.eql_offs = None;
            }
            '?' | '*' | '+' | '@' | '!' if self.extended_glob() => {
                self.tok = match r {
                    '?' => Token::GlobQuest,
                    '*' => Token::GlobStar,
                    '+' => Token::GlobPlus,
                    '@' => Token::GlobAt,
                    _ => Token::GlobExcl,
                };
                _ = self.rune();
                _ = self.rune();
            }
            _ => self.advance_lit_none(r),
        }
        None
    }

    fn comment(&mut self) -> Pos {
        let hash = self.pos;
        let mut r = self.rune();
        self.new_lit(r);
        loop {
            match r {
                '\n' | EOF => break,
                ESC_NEWL => {
                    self.lit.push_str("\\\n");
                    self.r = '\n';
                    self.w = 1;
                    break;
                }
                '`' if self.backquote_end() => break,
                _ => {}
            }
            r = self.rune_after(plain_text);
        }
        let text = self.end_lit();
        self.acc_coms.push(crate::ast::Comment { hash, text });
        hash
    }

    fn extended_glob(&self) -> bool {
        self.lang != Lang::Zsh && self.val != "function" && {
            let (first, second) = self.peek_two();
            first == b'(' && (second != b')' || (self.loose && self.r == '*'))
        }
    }

    fn take(&mut self, token: Token) -> Token {
        _ = self.rune();
        token
    }

    fn reg_token(&mut self, r: char) -> Token {
        match r {
            '\'' => self.take(Token::SglQuote),
            '"' => self.take(Token::DblQuote),
            '`' => Token::Backquote,
            '&' => self.and_token(),
            '|' => match self.rune() {
                '|' => self.take(Token::OrOr),
                '&' if self.lang != Lang::Posix => self.take(Token::OrAnd),
                _ => Token::Or,
            },
            '$' => self.dollar_token(),
            '(' => {
                let plain = self.plain_here();
                if self.rune() == '('
                    && !plain
                    && self.lang != Lang::Posix
                    && self.quote != quote::TEST_EXPR
                {
                    return self.take(Token::DblLeftParen);
                }
                Token::LeftParen
            }
            ')' => self.take(Token::RightParen),
            ';' => self.semi_token(),
            '<' => self.less_token(),
            _ => self.greater_token(),
        }
    }

    fn and_token(&mut self) -> Token {
        let zsh = self.lang == Lang::Zsh;
        match self.rune() {
            '&' => self.take(Token::AndAnd),
            '<' if self.wide && self.peek() != b'(' => {
                "&".clone_into(&mut self.val);
                Token::LitRedir
            }
            '>' => match self.rune() {
                '|' => self.take(Token::RdrAllClob),
                '!' if zsh => self.take(Token::RdrAllClob),
                '>' => match self.rune() {
                    '|' => self.take(Token::AppAllClob),
                    '!' if zsh => self.take(Token::AppAllClob),
                    _ => Token::AppAll,
                },
                _ => Token::RdrAll,
            },
            '|' if zsh => self.take(Token::AndPipe),
            '!' if zsh => self.take(Token::AndBang),
            _ => Token::And,
        }
    }

    fn dollar_token(&mut self) -> Token {
        match self.rune() {
            '\'' if self.lang != Lang::Posix => self.take(Token::DollSglQuote),
            '"' if self.lang.is_bash() || self.lang == Lang::Mksh => self.take(Token::DollDblQuote),
            _ => self.dollar_expansion(),
        }
    }

    fn dollar_expansion(&mut self) -> Token {
        match self.r {
            '{' => self.take(Token::DollBrace),
            '[' if self.lang.is_bash() => self.take(Token::DollBrack),
            '(' => {
                let plain = self.plain_here();
                if self.rune() == '(' && !plain {
                    return self.take(Token::DollDblParen);
                }
                Token::DollParen
            }
            _ => Token::Dollar,
        }
    }

    fn semi_token(&mut self) -> Token {
        match self.rune() {
            ';' => {
                if self.rune() == '&' && self.lang.is_bash() {
                    return self.take(Token::DblSemiAnd);
                }
                Token::DblSemicolon
            }
            '&' if self.lang != Lang::Posix => self.take(Token::SemiAnd),
            '|' if matches!(self.lang, Lang::Mksh | Lang::Zsh) => self.take(Token::SemiOr),
            _ => Token::Semicolon,
        }
    }

    fn less_token(&mut self) -> Token {
        match self.rune() {
            '<' => match self.rune() {
                '-' => self.take(Token::DashHdoc),
                '<' => self.take(Token::WordHdoc),
                _ => Token::Hdoc,
            },
            '>' => self.take(Token::RdrInOut),
            '&' => self.take(Token::DplIn),
            '(' if self.lang.is_bash() || self.lang == Lang::Zsh => self.take(Token::CmdIn),
            _ => Token::RdrIn,
        }
    }

    fn greater_token(&mut self) -> Token {
        let zsh = self.lang == Lang::Zsh;
        match self.rune() {
            '>' => match self.rune() {
                '|' => self.take(Token::AppClob),
                '!' if zsh => self.take(Token::AppClob),
                '&' if zsh => match self.rune() {
                    '|' | '!' => self.take(Token::AppAllClob),
                    _ => Token::AppAll,
                },
                _ => Token::AppOut,
            },
            '&' => match self.rune() {
                '|' | '!' if zsh => self.take(Token::RdrAllClob),
                _ => Token::DplOut,
            },
            '|' => self.take(Token::RdrClob),
            '!' if zsh => self.take(Token::RdrClob),
            '(' if self.lang.is_bash() || zsh => self.take(Token::CmdOut),
            _ => Token::RdrOut,
        }
    }

    fn dq_token(&mut self, r: char) -> Token {
        match r {
            '"' => self.take(Token::DblQuote),
            '`' => Token::Backquote,
            _ => {
                _ = self.rune();
                self.dollar_expansion()
            }
        }
    }

    fn doubled(&mut self, r: char, twice: Token, once: Token) -> Token {
        if self.rune() == r {
            return self.take(twice);
        }
        once
    }

    pub(crate) fn param_token(&mut self, r: char) -> Token {
        match r {
            '}' => self.take(Token::RightBrace),
            ':' => match self.rune() {
                '+' => self.take(Token::ColPlus),
                '-' => self.take(Token::ColMinus),
                '?' => self.take(Token::ColQuest),
                '=' => self.take(Token::ColAssgn),
                '#' => self.take(Token::ColHash),
                '|' => self.take(Token::ColPipe),
                '*' => self.take(Token::ColStar),
                _ => Token::Colon,
            },
            '+' => self.take(Token::Plus),
            '-' => self.take(Token::Minus),
            '?' => self.take(Token::Quest),
            '=' => self.take(Token::Assgn),
            '%' => self.doubled('%', Token::DblPerc, Token::Perc),
            '#' => self.doubled('#', Token::DblHash, Token::Hash),
            '!' => self.take(Token::ExclMark),
            ']' => self.take(Token::RightBrack),
            '/' => self.doubled('/', Token::DblSlash, Token::Slash),
            '^' => self.doubled('^', Token::DblCaret, Token::Caret),
            ',' => self.doubled(',', Token::DblComma, Token::Comma),
            '@' => self.take(Token::At),
            '*' => self.take(Token::Star),
            EOF => Token::Eof,
            _ => Token::Illegal,
        }
    }

    fn with_equals(&mut self, assign: Token, plain: Token) -> Token {
        if self.rune() == '=' {
            return self.take(assign);
        }
        plain
    }

    fn logical(&mut self, r: char, tokens: [Token; 4]) -> Token {
        let [bool_assign, twice, assign, once] = tokens;
        match self.rune() {
            c if c == r => {
                if self.rune() == '=' && self.lang == Lang::Zsh {
                    return self.take(bool_assign);
                }
                twice
            }
            '=' => self.take(assign),
            _ => once,
        }
    }

    fn shift(&mut self, r: char, tokens: [Token; 4]) -> Token {
        let [assign, twice, equal, once] = tokens;
        match self.rune() {
            c if c == r => self.with_equals(assign, twice),
            '=' => self.take(equal),
            _ => once,
        }
    }

    fn step(&mut self, r: char, tokens: [Token; 3]) -> Token {
        let [twice, assign, once] = tokens;
        match self.rune() {
            c if c == r => self.take(twice),
            '=' => self.take(assign),
            _ => once,
        }
    }

    fn arithm_token(&mut self, r: char) -> Token {
        match r {
            '!' => self.with_equals(Token::Nequal, Token::ExclMark),
            '=' => self.with_equals(Token::Equal, Token::Assgn),
            '~' => self.take(Token::Tilde),
            '(' => self.take(Token::LeftParen),
            ')' => self.take(Token::RightParen),
            '&' => self.logical(
                r,
                [
                    Token::AndBoolAssgn,
                    Token::AndAnd,
                    Token::AndAssgn,
                    Token::And,
                ],
            ),
            '|' => self.logical(
                r,
                [Token::OrBoolAssgn, Token::OrOr, Token::OrAssgn, Token::Or],
            ),
            '*' => self.logical(
                r,
                [Token::PowAssgn, Token::Power, Token::MulAssgn, Token::Star],
            ),
            '^' => self.logical(
                r,
                [
                    Token::XorBoolAssgn,
                    Token::DblCaret,
                    Token::XorAssgn,
                    Token::Caret,
                ],
            ),
            '<' => self.shift(
                r,
                [Token::ShlAssgn, Token::Hdoc, Token::Lequal, Token::RdrIn],
            ),
            '>' => self.shift(
                r,
                [Token::ShrAssgn, Token::AppOut, Token::Gequal, Token::RdrOut],
            ),
            '+' => self.step(r, [Token::AddAdd, Token::AddAssgn, Token::Plus]),
            '-' => self.step(r, [Token::SubSub, Token::SubAssgn, Token::Minus]),
            '%' => self.with_equals(Token::RemAssgn, Token::Perc),
            '/' => self.with_equals(Token::QuoAssgn, Token::Slash),
            '[' => self.take(Token::LeftBrack),
            ']' => self.take(Token::RightBrack),
            ',' => self.take(Token::Comma),
            '?' => self.take(Token::Quest),
            ':' => self.take(Token::Colon),
            '#' => self.take(Token::Hash),
            _ => self.take(Token::Period),
        }
    }

    fn is_lit_redir(&self) -> bool {
        let lit = self.lit.get(..self.lit.len().saturating_sub(1));
        let Some(lit) = lit else {
            return false;
        };
        let Some(inner) = lit.strip_prefix('{').and_then(|l| l.strip_suffix('}')) else {
            return is_number(lit);
        };
        if self.lang.is_bash()
            && let Some((name, index)) = inner
                .strip_suffix(']')
                .and_then(|inner| inner.split_once('['))
            && !name.is_empty()
            && !index.is_empty()
        {
            return valid_name(name);
        }
        valid_name(inner)
    }

    pub(crate) fn advance_lit_other(&mut self, first: char) {
        let mut tok = Token::LitWord;
        let mut rbrace_end = None;
        let mut rbrace = Pos::NONE;
        let arithm = self.quote & quote::ALL_ARITHM_EXPR != 0;
        let mut r = first;
        self.new_lit(r);
        while r != EOF {
            let stop = match r {
                '\\' => {
                    _ = self.rune();
                    false
                }
                '\'' | '"' | '`' | '$' => {
                    tok = Token::Lit;
                    true
                }
                '}' => {
                    if self.quote == quote::ARITHM_EXPR_LET {
                        rbrace_end = Some(self.lit.len());
                        rbrace = self.next_pos();
                    }
                    self.quote & quote::ALL_PARAM_EXP != 0
                }
                '/' => self.quote != quote::PARAM_EXP_EXP,
                ':' | '=' | '%' | '^' | ',' | '?' | '!' | '~' | '*' => arithm,
                '.' => self.lang != Lang::Zsh && arithm && !self.loose,
                '[' | ']' if self.lang != Lang::Posix && arithm => true,
                '[' | ']' | '+' | '-' | ' ' | '\t' | ';' | '&' | '>' | '<' | '|' | '(' | ')'
                | '\n' | '\r' => self.quote & quote::ALL_KEEP_SPACES == 0,
                _ => false,
            };
            if stop {
                break;
            }
            r = self.rune();
        }
        let mut val = self.end_lit();
        if rbrace_end == Some(val.len()) && self.lang == Lang::Zsh && self.zsh_word_end(self.r) {
            self.zsh_split_rbrace(&mut val, rbrace, None);
        }
        self.tok = tok;
        self.val = val;
    }

    fn zsh_num_range(&self) -> bool {
        let rest = self.src.as_bytes().get(self.bsp..).unwrap_or_default();
        let mut bytes = rest.iter().copied().skip_while(u8::is_ascii_digit);
        bytes.next() == Some(b'-') && bytes.find(|b| !b.is_ascii_digit()) == Some(b'>')
    }

    const fn zsh_braces(&self) -> bool {
        matches!(self.lang, Lang::Zsh)
            && self.quote & quote::ALL_REG_TOKENS & !(quote::SUB_CMD_BRACES | quote::ARRAY_ELEMS)
                != 0
    }

    const fn zsh_word_end(&self, r: char) -> bool {
        match r {
            ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | ')' | '<' | '>' | EOF => true,
            '`' => self.quote == quote::SUB_CMD_BCKQUO,
            _ => false,
        }
    }

    fn zsh_split_rbrace(&mut self, val: &mut String, rbrace: Pos, prev_end: Option<usize>) {
        if val.len() == 1 {
            self.zsh_split = !self.zsh_word_start();
            self.spaced = true;
            return;
        }
        if let Some(prev_end) = prev_end
            && prev_end + 1 == val.len()
            && (prev_end > 1 || !self.zsh_word_start())
        {
            self.zsh_kept_rbrace = self.pos.add_len(prev_end - 1);
        }
        self.zsh_rbrace = rbrace;
        _ = val.pop();
    }

    const fn zsh_word_start(&self) -> bool {
        matches!(
            self.tok,
            Token::Illegal
                | Token::Newl
                | Token::Semicolon
                | Token::And
                | Token::Or
                | Token::AndAnd
                | Token::OrOr
                | Token::OrAnd
                | Token::AndPipe
                | Token::AndBang
                | Token::DblSemicolon
                | Token::SemiAnd
                | Token::DblSemiAnd
                | Token::SemiOr
        ) || self.spaced
            || self.peek_redir()
    }

    fn advance_lit_none(&mut self, first: char) {
        self.eql_offs = None;
        let mut tok = Token::LitWord;
        let mut rbrace_end = None;
        let mut prev_end = None;
        let mut rbrace = Pos::NONE;
        let mut saw_brack = false;
        let mut r = first;
        self.new_lit(r);
        while r != EOF {
            match r {
                ' ' | '\t' | '\n' | '\r' | '&' | '|' | ';' | ')' | '(' => break,
                '\\' => _ = self.rune(),
                '<' if self.lang == Lang::Zsh && self.zsh_num_range() => {
                    while !matches!(self.rune(), '>' | EOF) {}
                }
                '>' | '<' => {
                    if self.peek() == b'(' {
                        tok = Token::Lit;
                    } else if self.is_lit_redir() && self.sign_here().is_none() {
                        tok = Token::LitRedir;
                    }
                    break;
                }
                '`' => {
                    if self.quote != quote::SUB_CMD_BCKQUO {
                        tok = Token::Lit;
                    }
                    break;
                }
                '"' | '\'' | '$' => {
                    tok = Token::Lit;
                    break;
                }
                '{' if self.loose && self.plain_here() => break,
                '?' | '*' | '+' | '@' | '!' => {
                    if self.extended_glob() {
                        tok = Token::Lit;
                        break;
                    }
                }
                '=' => {
                    if self.eql_offs.is_none() {
                        self.eql_offs = Some(self.lit.len().saturating_sub(1));
                    }
                }
                ']' | '}' if self.ends_glued() => {
                    _ = self.rune();
                    break;
                }
                '}' => {
                    if self.quote == quote::SUB_CMD_BRACES && self.lit.len() == 1 {
                        _ = self.rune();
                        break;
                    }
                    if self.zsh_braces() {
                        if self.zsh_brace_depth > 0 {
                            self.zsh_brace_depth -= 1;
                        } else {
                            prev_end = rbrace_end;
                            rbrace_end = Some(self.lit.len());
                            rbrace = self.next_pos();
                        }
                    }
                }
                '{' if self.zsh_braces() => self.zsh_brace_depth += 1,
                '[' if self.plain_here() && self.glued_keyword() => break,
                '[' => {
                    if !saw_brack && self.splits_index() {
                        tok = Token::Lit;
                        break;
                    }
                    saw_brack = true;
                }
                _ => {}
            }
            r = self.rune_after(plain_word);
        }
        let mut val = self.end_lit();
        if tok == Token::LitWord && rbrace_end == Some(val.len()) && self.r != '(' {
            self.zsh_split_rbrace(&mut val, rbrace, prev_end);
        }
        self.tok = tok;
        self.val = val;
    }

    fn next_plain(&self) -> bool {
        self.plain.binary_search(&(self.bsp, 0)).is_ok()
    }

    fn ends_glued(&self) -> bool {
        matches!(self.lit.as_str(), "]" | "]]" | "}") && self.next_plain()
            || self.wide && self.lit == "]]" && self.before_closing_backquote()
    }

    fn before_closing_backquote(&self) -> bool {
        let after = self.src.get(self.bsp..).unwrap_or_default();
        let escapes = after.bytes().take_while(|byte| *byte == b'\\').count();
        offset(escapes) < self.open_bquotes && after.as_bytes().get(escapes) == Some(&b'`')
    }

    fn glued_keyword(&self) -> bool {
        self.lit
            .strip_suffix('[')
            .is_some_and(|word| GLUED.contains(&word))
    }

    fn splits_index(&self) -> bool {
        self.lang != Lang::Posix
            && self
                .lit
                .get(..self.lit.len().saturating_sub(1))
                .is_some_and(|name| self.name_ok(name))
            && (self.naked_index || self.index_assign())
            && !self.plain_here()
            && (!self.loose || self.index_ends())
    }

    fn peek_at(&self, at: usize) -> Peeked {
        if at >= PEEK_LIMIT {
            return Peeked::Full;
        }
        self.byte(self.bsp + at).map_or(Peeked::End, Peeked::Byte)
    }

    fn closed_index(&self) -> bool {
        let at = self.next_pos().offset() as usize;
        self.src.get(..at).is_some_and(|text| text.ends_with(']'))
    }

    fn index_ends(&self) -> bool {
        let rest = self.src.as_bytes().get(self.bsp..).unwrap_or_default();
        let mut line = rest
            .iter()
            .take(PEEK_LIMIT)
            .take_while(|b| **b != b'\n')
            .peekable();
        let mut open = 1_usize;
        while let Some(b) = line.next() {
            match b {
                b'\\' => _ = line.next(),
                b'[' => open += 1,
                b']' if open > 1 => open -= 1,
                b']' => match line.next() {
                    Some(b'[') => {}
                    Some(b'=') => return true,
                    Some(b'+') => return line.peek() == Some(&&b'='),
                    _ => return self.naked_index,
                },
                _ => {}
            }
        }
        false
    }

    fn index_target(&self) -> bool {
        let rest = self.src.as_bytes().get(self.bsp..).unwrap_or_default();
        let mut closers = vec![b']'];
        let mut bytes = rest.iter().take(PEEK_LIMIT).copied().peekable();
        while let Some(byte) = bytes.next() {
            let quote = closers
                .last()
                .copied()
                .filter(|b| matches!(b, b'"' | b'\''));
            match byte {
                b'\\' if quote != Some(b'\'') => _ = bytes.next(),
                _ if closers.last() == Some(&byte) => {
                    _ = closers.pop();
                    if closers.is_empty() {
                        match bytes.next() {
                            Some(b'[') => closers.push(b']'),
                            Some(b'+') => return bytes.next() == Some(b'='),
                            next => return next == Some(b'='),
                        }
                    }
                }
                _ if quote == Some(b'\'') => {}
                b'$' => match bytes.peek() {
                    Some(b'(') => closers.push(b')'),
                    Some(b'{') => closers.push(b'}'),
                    _ => continue,
                },
                b'"' => closers.push(byte),
                _ if quote.is_some() => {}
                b'\'' | b'`' => closers.push(byte),
                b'(' if closers.len() > 1 => closers.push(b')'),
                b'[' => closers.push(b']'),
                _ => {}
            }
            if byte == b'$' {
                _ = bytes.next();
            }
        }
        false
    }

    fn index_assign(&self) -> bool {
        if self.wide {
            return self.index_target();
        }
        let mut at = 0;
        loop {
            match self.peek_at(at) {
                Peeked::Byte(b']') => break,
                Peeked::End
                | Peeked::Full
                | Peeked::Byte(b' ' | b'\t' | b'\r' | b'\n' | b'\\' | b'[' | b'{' | b'}') => {
                    return true;
                }
                Peeked::Byte(b) if is_reg_op(char::from(b)) => return true,
                Peeked::Byte(_) => at += 1,
            }
        }
        let mut next = self.after_continuations(&mut at);
        if matches!(next, Peeked::Byte(b'+')) {
            next = self.after_continuations(&mut at);
        }
        matches!(next, Peeked::Byte(b'=') | Peeked::Full)
    }

    fn after_continuations(&self, at: &mut usize) -> Peeked {
        *at += 1;
        while matches!(self.peek_at(*at), Peeked::Byte(b'\\')) {
            let mut following = self.peek_at(*at + 1);
            if matches!(following, Peeked::Byte(b'\r')) {
                following = self.peek_at(*at + 2);
                *at += 1;
            }
            match following {
                Peeked::Byte(b'\n') => *at += 2,
                Peeked::Full => return Peeked::Full,
                _ => return Peeked::Byte(b'\\'),
            }
        }
        self.peek_at(*at)
    }

    fn advance_lit_dquote(&mut self, first: char) {
        let mut tok = Token::LitWord;
        let mut r = first;
        self.new_lit(r);
        while r != EOF {
            match r {
                '"' => break,
                '\\' => _ = self.rune(),
                ESC_NEWL | '`' | '$' => {
                    tok = Token::Lit;
                    break;
                }
                _ => {}
            }
            r = self.rune_after(plain_text);
        }
        self.tok = tok;
        self.val = self.end_lit();
    }

    fn advance_lit_zsh_subscript(&mut self, first: char) {
        let mut tok = Token::LitWord;
        let mut r = first;
        self.new_lit(r);
        while r != EOF {
            match r {
                '\\' => _ = self.rune(),
                '[' => self.zsh_sub_depth += 1,
                ']' if self.zsh_sub_depth == 0 => break,
                ']' => self.zsh_sub_depth -= 1,
                ESC_NEWL | '`' | '$' => {
                    tok = Token::Lit;
                    break;
                }
                _ => {}
            }
            r = self.rune();
        }
        self.tok = tok;
        self.val = self.end_lit();
    }

    fn advance_lit_hdoc(&mut self, first: char) -> Res<()> {
        let mut last_tok = self.tok;
        let mut r = first;
        while r == ESC_NEWL {
            r = self.rune();
            last_tok = Token::Lit;
        }
        self.pos = self.next_pos();
        self.tok = Token::Lit;
        self.new_lit(r);
        while self.quote == quote::HDOC_BODY_TABS && r == '\t' {
            r = self.rune();
        }
        let mut line_start = self.lit.len().checked_sub(self.w as usize);
        let mut line_pos = self.next_pos();
        let mut fresh_line = true;
        loop {
            if std::mem::take(&mut fresh_line) && self.at_expanding_stop() {
                while !matches!(r, '\n' | EOF) {
                    r = self.rune();
                }
            }
            match r {
                ESC_NEWL | '$' => {
                    self.val = self.end_lit();
                    return Ok(());
                }
                '`' if !self.backquote_end() => {
                    self.val = self.end_lit();
                    return Ok(());
                }
                '\\' => _ = self.rune(),
                '`' | '\n' | EOF => {
                    if let Some(start) = line_start
                        && !(start == 0 && last_tok == Token::Lit)
                        && self.closes_hdoc(start, r)
                    {
                        self.close_hdoc(start, line_pos);
                        return Ok(());
                    }
                    if r != '\n' {
                        self.val = self.end_lit();
                        if self.val.is_empty() {
                            self.next()?;
                        }
                        return Ok(());
                    }
                    while self.quote == quote::HDOC_BODY_TABS && self.peek() == b'\t' {
                        _ = self.rune();
                    }
                    line_start = Some(self.lit.len());
                    r = self.rune();
                    line_pos = self.next_pos();
                    fresh_line = true;
                    continue;
                }
                _ => {}
            }
            r = self.rune_after(plain_text);
        }
    }

    fn at_expanding_stop(&self) -> bool {
        let stop = self.hdoc_stops.last().and_then(Option::as_deref);
        let Some(stop) = stop.filter(|stop| self.wide && stop.contains(['$', '`'])) else {
            return false;
        };
        let at = self.next_pos().offset() as usize;
        let tabs = self.quote == quote::HDOC_BODY_TABS;
        let before = self.src.get(..at).unwrap_or_default();
        let before = if tabs {
            before.trim_end_matches('\t')
        } else {
            before
        };
        let joined =
            |line: &str| line.bytes().rev().take_while(|byte| *byte == b'\\').count() % 2 == 1;
        before.strip_suffix('\n').is_some_and(|line| !joined(line))
            && self
                .src
                .get(at..)
                .and_then(|rest| rest.strip_prefix(stop))
                .is_some_and(|rest| {
                    rest.is_empty() || rest.starts_with('\n') || rest.starts_with("\r\n")
                })
    }

    fn closes_hdoc(&self, start: usize, r: char) -> bool {
        let line = self.lit.get(start..).unwrap_or_default();
        let line = if r == EOF {
            line
        } else {
            line.get(..line.len().saturating_sub(1)).unwrap_or_default()
        };
        let stop = self.hdoc_stops.last().and_then(Option::as_deref);
        line == stop.unwrap_or_default()
    }

    fn close_hdoc(&mut self, start: usize, line_pos: Pos) {
        self.val = self.end_lit();
        self.val.truncate(start);
        self.tok = if self.val.is_empty() {
            Token::Newl
        } else {
            Token::LitWord
        };
        if let Some(stop) = self.hdoc_stops.last_mut()
            && stop.take().is_some()
        {
            self.hdoc_close_pos = line_pos;
        }
    }

    pub(crate) fn quoted_hdoc_word(&mut self) -> Option<crate::ast::Word> {
        let mut r = self.r;
        self.new_lit(r);
        let pos = self.next_pos();
        while r != EOF {
            while self.quote == quote::HDOC_BODY_TABS && r == '\t' {
                r = self.rune();
            }
            let line_start = self.lit.len().checked_sub(self.w as usize);
            let line_pos = self.next_pos();
            loop {
                match r {
                    EOF | '\n' => break,
                    '`' if self.backquote_end() => break,
                    ESC_NEWL => {
                        self.lit.push_str("\\\n");
                        self.esc_newl_end = None;
                        break;
                    }
                    _ => {}
                }
                r = self.rune_after(plain_text);
            }
            let Some(start) = line_start else {
                r = self.rune();
                continue;
            };
            if self.closes_hdoc(start, r) {
                self.hdoc_close_pos = line_pos;
                if let Some(stop) = self.hdoc_stops.last_mut() {
                    *stop = None;
                }
                let mut val = self.end_lit();
                val.truncate(start);
                return (!val.is_empty()).then(|| self.lit_word(pos, val));
            }
            if r == '`' {
                break;
            }
            r = self.rune();
        }
        let val = self.end_lit();
        (!val.is_empty()).then(|| self.lit_word(pos, val))
    }

    fn advance_lit_re(&mut self, first: char) {
        let mut r = first;
        self.new_lit(r);
        loop {
            match r {
                '\\' => _ = self.rune(),
                '(' => self.rx_open_parens += 1,
                ')' => {
                    self.rx_open_parens -= 1;
                    if self.rx_open_parens < 0 {
                        return self.end_regexp(quote::TEST_EXPR);
                    }
                }
                ' ' | '\t' | '\r' | '\n' | ';' | '&' | '>' | '<' if self.rx_open_parens <= 0 => {
                    return self.end_regexp(quote::TEST_EXPR);
                }
                '"' | '\'' | '$' | '`' => {
                    self.tok = Token::Lit;
                    self.val = self.end_lit();
                    return;
                }
                EOF => return self.end_regexp(quote::NO_STATE),
                _ => {}
            }
            r = self.rune();
        }
    }

    fn end_regexp(&mut self, quote: u32) {
        self.tok = Token::LitWord;
        self.val = self.end_lit();
        self.quote = quote;
    }
}

const fn width(r: char) -> u32 {
    match r.len_utf8() {
        1 => 1,
        2 => 2,
        3 => 3,
        _ => 4,
    }
}

fn offset(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}
