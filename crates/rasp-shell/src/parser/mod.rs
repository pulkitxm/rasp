mod arithm;
mod assign;
mod clause;
mod compound;
mod param;
mod stmt;
mod test;
mod word;
mod zsh;

use std::cell::OnceCell;
use std::rc::Rc;

use crate::ast::{Comment, File, HdocBody, Lit, Redirect, Stmt, Word, WordPart};
use crate::error::{ParseError, Res, quoted};
use crate::lexer::{EOF, ESC_NEWL};
use crate::pos::Pos;
use crate::token::Token;
use compact_str::CompactString;

pub(crate) const MAX_NESTING: u32 = 10_000;
const LARGEST_LEAD: u8 = 0xf4;

pub(crate) mod quote {
    pub(crate) const NO_STATE: u32 = 1;
    pub(crate) const RUNE_BY_RUNE: u32 = 1 << 1;
    pub(crate) const SUB_CMD: u32 = 1 << 2;
    pub(crate) const SUB_CMD_BCKQUO: u32 = 1 << 3;
    pub(crate) const SUB_CMD_BRACES: u32 = 1 << 4;
    pub(crate) const DBL_QUOTES: u32 = 1 << 5;
    pub(crate) const HDOC_WORD: u32 = 1 << 6;
    pub(crate) const HDOC_BODY: u32 = 1 << 7;
    pub(crate) const HDOC_BODY_TABS: u32 = 1 << 8;
    pub(crate) const ARITHM_EXPR: u32 = 1 << 9;
    pub(crate) const ARITHM_EXPR_LET: u32 = 1 << 10;
    pub(crate) const ARITHM_EXPR_CMD: u32 = 1 << 11;
    pub(crate) const TEST_EXPR: u32 = 1 << 12;
    pub(crate) const TEST_EXPR_REGEXP: u32 = 1 << 13;
    pub(crate) const SWITCH_CASE: u32 = 1 << 14;
    pub(crate) const PARAM_EXP_ARITHM: u32 = 1 << 15;
    pub(crate) const ZSH_SUBSCRIPT: u32 = 1 << 16;
    pub(crate) const PARAM_EXP_SLICE: u32 = 1 << 17;
    pub(crate) const PARAM_EXP_REPL: u32 = 1 << 18;
    pub(crate) const PARAM_EXP_EXP: u32 = 1 << 19;
    pub(crate) const ARRAY_ELEMS: u32 = 1 << 20;

    pub(crate) const ALL_KEEP_SPACES: u32 = RUNE_BY_RUNE
        | PARAM_EXP_REPL
        | DBL_QUOTES
        | HDOC_BODY
        | HDOC_BODY_TABS
        | PARAM_EXP_EXP
        | ZSH_SUBSCRIPT;
    pub(crate) const ALL_REG_TOKENS: u32 = NO_STATE
        | SUB_CMD
        | SUB_CMD_BCKQUO
        | SUB_CMD_BRACES
        | HDOC_WORD
        | SWITCH_CASE
        | ARRAY_ELEMS
        | TEST_EXPR;
    pub(crate) const ALL_ARITHM_EXPR: u32 =
        ARITHM_EXPR | ARITHM_EXPR_LET | ARITHM_EXPR_CMD | PARAM_EXP_ARITHM | PARAM_EXP_SLICE;
    pub(crate) const ALL_PARAM_EXP: u32 =
        PARAM_EXP_ARITHM | PARAM_EXP_SLICE | PARAM_EXP_REPL | PARAM_EXP_EXP;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Bash,
    Posix,
    Mksh,
    Bats,
    Zsh,
}

impl Lang {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Posix => "posix",
            Self::Mksh => "mksh",
            Self::Bats => "bats",
            Self::Zsh => "zsh",
        }
    }

    pub(crate) const fn is_bash(self) -> bool {
        matches!(self, Self::Bash | Self::Bats)
    }
}

pub(crate) const BASH: &[Lang] = &[Lang::Bash];
pub(crate) const BASH_MKSH: &[Lang] = &[Lang::Bash, Lang::Mksh];
pub(crate) const BASH_ZSH: &[Lang] = &[Lang::Bash, Lang::Zsh];
pub(crate) const NOT_POSIX: &[Lang] = &[Lang::Bash, Lang::Mksh, Lang::Zsh];
pub(crate) const MKSH: &[Lang] = &[Lang::Mksh];
pub(crate) const ZSH: &[Lang] = &[Lang::Zsh];

pub(crate) struct PendingHdoc {
    pos: Pos,
    op: Token,
    stop: String,
    quoted: bool,
    body: Rc<OnceCell<HdocBody>>,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent lexer flag"
)]
pub(crate) struct Parser<'s> {
    pub(crate) src: &'s str,
    pub(crate) bsp: usize,
    pub(crate) r: char,
    pub(crate) w: u32,
    pub(crate) line: u32,
    pub(crate) col: u32,
    pub(crate) spaced: bool,
    pub(crate) tok: Token,
    pub(crate) val: String,
    pub(crate) esc_newl_pos: Pos,
    pub(crate) esc_newl_end: Option<u32>,
    pub(crate) pos: Pos,
    pub(crate) quote: u32,
    pub(crate) eql_offs: Option<usize>,
    pub(crate) naked_index: bool,
    pub(crate) zsh_sub_depth: u32,
    pub(crate) zsh_brace_depth: u32,
    pub(crate) zsh_rbrace: Pos,
    pub(crate) zsh_split: bool,
    pub(crate) zsh_kept_rbrace: Pos,
    pub(crate) lang: Lang,
    pub(crate) forbid_nested: bool,
    pub(crate) buried_hdocs: usize,
    pub(crate) heredocs: Vec<PendingHdoc>,
    pub(crate) hdoc_stops: Vec<Option<String>>,
    pub(crate) hdoc_close_pos: Pos,
    pub(crate) open_nodes: u32,
    pub(crate) max_nodes: u32,
    pub(crate) open_bquotes: u32,
    pub(crate) open_bquote_dbls: u32,
    pub(crate) last_bquote_esc: u32,
    pub(crate) rx_open_parens: i32,
    pub(crate) word_cont: bool,
    pub(crate) acc_coms: Vec<Comment>,
    pub(crate) comments: Vec<(Pos, Pos)>,
    pub(crate) finished: Vec<Stmt>,
    pub(crate) stops: &'static [&'static str],
    pub(crate) unsep_ends: bool,
    pub(crate) line_com: Pos,
    pub(crate) lit: String,
    pub(crate) lit_active: bool,
}

pub(crate) struct Saved {
    pub(crate) quote: u32,
    buried_hdocs: usize,
    zsh_brace_depth: u32,
    word_cont: bool,
    naked_index: bool,
    acc_coms: Vec<Comment>,
}

pub(crate) fn parse(src: &str, lang: Lang, max_nodes: u32) -> Res<File> {
    if u32::try_from(src.len()).is_err()
        || (src.as_bytes().contains(&LARGEST_LEAD) && src.contains([EOF, ESC_NEWL]))
    {
        return Err(ParseError::new(
            Pos::NONE,
            "the file is too large or holds reserved code points".to_owned(),
        ));
    }
    let mut parser = Parser::new(src, lang, max_nodes);
    _ = parser.rune();
    parser.next()?;
    let (stmts, last) = parser.stmt_list(&[])?;
    parser.do_heredocs()?;
    Ok(File {
        stmts,
        last,
        comments: parser.comments,
    })
}

pub(crate) fn before_error(src: &str, lang: Lang, max_nodes: u32) -> File {
    let mut parser = Parser::new(src, lang, max_nodes);
    _ = parser.rune();
    let read = parser.next().and_then(|()| parser.stmt_list(&[]));
    let mut stmts = read.map_or_else(|_| std::mem::take(&mut parser.finished), |(stmts, _)| stmts);
    stmts.sort_by_key(|stmt| stmt.position.offset());
    stmts.dedup_by_key(|stmt| stmt.position.offset());
    File {
        stmts,
        last: Vec::new(),
        comments: parser.comments,
    }
}

impl<'s> Parser<'s> {
    const fn new(src: &'s str, lang: Lang, max_nodes: u32) -> Self {
        Self {
            src,
            bsp: 0,
            r: '\0',
            w: 0,
            line: 1,
            col: 1,
            spaced: false,
            tok: Token::Illegal,
            val: String::new(),
            esc_newl_pos: Pos::NONE,
            esc_newl_end: None,
            pos: Pos::NONE,
            quote: quote::NO_STATE,
            eql_offs: Some(0),
            naked_index: false,
            zsh_sub_depth: 0,
            zsh_brace_depth: 0,
            zsh_rbrace: Pos::NONE,
            zsh_split: false,
            zsh_kept_rbrace: Pos::NONE,
            lang,
            forbid_nested: false,
            buried_hdocs: 0,
            heredocs: Vec::new(),
            hdoc_stops: Vec::new(),
            hdoc_close_pos: Pos::NONE,
            open_nodes: 0,
            max_nodes,
            open_bquotes: 0,
            open_bquote_dbls: 0,
            last_bquote_esc: 0,
            rx_open_parens: 0,
            word_cont: false,
            acc_coms: Vec::new(),
            comments: Vec::new(),
            finished: Vec::new(),
            stops: &[],
            unsep_ends: false,
            line_com: Pos::NONE,
            lit: String::new(),
            lit_active: false,
        }
    }

    pub(crate) fn enter_node(&mut self) -> Res<()> {
        self.open_nodes += 1;
        if self.open_nodes > self.max_nodes {
            let levels = self.max_nodes;
            let limit = if levels < MAX_NESTING {
                " under this memory limit"
            } else {
                ""
            };
            return Err(ParseError::too_deep(
                self.pos,
                format!("nesting is deeper than {levels} levels{limit}"),
            ));
        }
        Ok(())
    }

    pub(crate) const fn leave_node(&mut self) {
        self.open_nodes -= 1;
    }

    pub(crate) fn pre_nested(&mut self, quote: u32) -> Saved {
        let saved = Saved {
            quote: self.quote,
            buried_hdocs: self.buried_hdocs,
            zsh_brace_depth: self.zsh_brace_depth,
            word_cont: self.word_cont,
            naked_index: self.naked_index,
            acc_coms: std::mem::take(&mut self.acc_coms),
        };
        self.buried_hdocs = self.heredocs.len();
        self.quote = quote;
        self.zsh_brace_depth = 0;
        self.word_cont = false;
        self.naked_index = false;
        saved
    }

    pub(crate) fn post_nested(&mut self, saved: Saved) {
        self.quote = saved.quote;
        self.buried_hdocs = saved.buried_hdocs;
        self.zsh_brace_depth = saved.zsh_brace_depth;
        self.word_cont = saved.word_cont;
        self.naked_index = saved.naked_index;
        let mut coms = saved.acc_coms;
        coms.append(&mut self.acc_coms);
        self.acc_coms = coms;
    }

    pub(crate) fn new_literal(&self, pos: Pos, value: impl Into<CompactString>) -> Lit {
        Lit {
            pos,
            end: self.lit_end(pos),
            value: value.into(),
        }
    }

    pub(crate) fn lit_word(&self, pos: Pos, value: impl Into<CompactString>) -> Word {
        Word {
            parts: vec![WordPart::Lit(self.new_literal(pos, value))],
        }
    }

    pub(crate) fn queue_hdoc(&mut self, redir: &mut Redirect) {
        let (stop, quoted) = unquoted_word(&redir.word);
        let body = Rc::new(OnceCell::new());
        redir.hdoc = Some(Rc::clone(&body));
        self.heredocs.push(PendingHdoc {
            pos: redir.pos(),
            op: redir.op,
            stop,
            quoted,
            body,
        });
    }

    pub(crate) fn do_heredocs(&mut self) -> Res<()> {
        if self.heredocs.len() <= self.buried_hdocs {
            return Ok(());
        }
        let hdocs = self.heredocs.split_off(self.buried_hdocs);
        _ = self.rune();
        let old = self.quote;
        for (at, hdoc) in hdocs.into_iter().enumerate() {
            self.quote = if hdoc.op == Token::DashHdoc {
                quote::HDOC_BODY_TABS
            } else {
                quote::HDOC_BODY
            };
            self.hdoc_stops.push(Some(hdoc.stop.clone()));
            if at > 0 && self.r == '\n' {
                _ = self.rune();
            }
            let start = self.bsp.saturating_sub(self.w as usize);
            let word = if hdoc.quoted {
                self.quoted_hdoc_word()
            } else {
                self.next()?;
                self.get_word()?
            };
            let close_pos = if self.hdoc_stops.pop().flatten().is_none() {
                self.hdoc_close_pos
            } else {
                self.unclosed_hdoc(&hdoc)?;
                self.split_end_mark(&hdoc, start)?;
                Pos::NONE
            };
            drop(hdoc.body.set(HdocBody { word, close_pos }));
        }
        self.quote = old;
        Ok(())
    }

    pub(crate) fn drop_nested_hdocs(&mut self) -> Res<()> {
        for hdoc in self.heredocs.split_off(self.buried_hdocs) {
            self.unclosed_hdoc(&hdoc)?;
        }
        Ok(())
    }

    fn split_end_mark(&self, hdoc: &PendingHdoc, start: usize) -> Res<()> {
        let text = self.src.get(start..).unwrap_or_default();
        let joined = text.replace("\\\r\n", "").replace("\\\n", "");
        let is_mark = |line: &str| {
            let line = if hdoc.op == Token::DashHdoc {
                line.trim_start_matches('\t')
            } else {
                line
            };
            line == hdoc.stop
        };
        if !hdoc.quoted && joined.lines().any(is_mark) {
            return Err(fail(
                hdoc.pos,
                format!(
                    "the end mark {} of this here-document is joined to a line that ends with a backslash",
                    quoted(&hdoc.stop)
                ),
            ));
        }
        Ok(())
    }

    fn unclosed_hdoc(&self, hdoc: &PendingHdoc) -> Res<()> {
        if self.lang == Lang::Mksh {
            return Err(fail(
                hdoc.pos,
                format!("unclosed here-document {}", quoted(&hdoc.stop)),
            ));
        }
        Ok(())
    }

    pub(crate) fn got(&mut self, tok: Token) -> Res<bool> {
        if self.tok != tok {
            return Ok(false);
        }
        self.next()?;
        Ok(true)
    }

    pub(crate) fn is_word(&self, val: &str) -> bool {
        self.tok == Token::LitWord && self.val == val
    }

    pub(crate) fn got_rsrv(&mut self, val: &str) -> Res<Option<Pos>> {
        if !self.is_word(val) {
            return Ok(None);
        }
        let pos = self.pos;
        if self.zsh_split && self.zsh_kept_rbrace.is_valid() {
            return Err(fail(
                self.zsh_kept_rbrace,
                "`}` ending a word before a closing `}` must be quoted or escaped",
            ));
        }
        self.next()?;
        Ok(Some(pos))
    }

    pub(crate) fn follow_rsrv(&mut self, lpos: Pos, left: &str, val: &str) -> Res<Pos> {
        self.got_rsrv(val)?
            .ok_or_else(|| follow_err(lpos, left, &quoted(val)))
    }

    pub(crate) fn follow(&mut self, lpos: Pos, left: &str, tok: Token) -> Res<()> {
        if self.got(tok)? {
            return Ok(());
        }
        Err(follow_err(lpos, left, &quoted(tok.text())))
    }

    pub(crate) fn follow_word(&mut self, tok: Token, pos: Pos) -> Res<Word> {
        self.get_word()?
            .ok_or_else(|| follow_err(pos, tok.text(), "a word"))
    }

    pub(crate) fn stmt_end(&mut self, pos: Pos, start: &str, end: &str) -> Res<Pos> {
        self.got_rsrv(end)?.ok_or_else(|| {
            fail(
                pos,
                format!("{} statement must end with {}", quoted(start), quoted(end)),
            )
        })
    }

    pub(crate) fn quote_err(&self, lpos: Pos, quote: Token) -> ParseError {
        fail(
            lpos,
            format!(
                "reached {} without closing quote {}",
                show(self.tok),
                quoted(quote.text())
            ),
        )
    }

    pub(crate) fn matching_err(&self, lpos: Pos, left: Token, right: Token) -> ParseError {
        fail(
            lpos,
            format!(
                "reached {} without matching {} with {}",
                show(self.tok),
                quoted(left.text()),
                quoted(right.text())
            ),
        )
    }

    pub(crate) fn closed_quote(&mut self, lpos: Pos, quote: Token) -> Res<Pos> {
        let pos = self.pos;
        if self.got(quote)? {
            return Ok(pos);
        }
        Err(self.quote_err(lpos, quote))
    }

    pub(crate) fn matched_rsrv(&mut self, lpos: Pos, left: Token, right: Token) -> Res<Pos> {
        self.got_rsrv(right.text())?
            .ok_or_else(|| self.matching_err(lpos, left, right))
    }

    pub(crate) fn matched(&mut self, lpos: Pos, left: Token, right: Token) -> Res<Pos> {
        let pos = self.pos;
        if self.got(right)? {
            return Ok(pos);
        }
        Err(self.matching_err(lpos, left, right))
    }

    pub(crate) fn cur_err(&self, text: impl Into<String>) -> ParseError {
        fail(self.pos, text)
    }

    pub(crate) fn check_lang(&self, pos: Pos, langs: &[Lang], feature: &str) -> Res<()> {
        let lang = if self.lang == Lang::Bats {
            Lang::Bash
        } else {
            self.lang
        };
        if langs.contains(&lang) {
            return Ok(());
        }
        let names: Vec<&str> = langs.iter().map(|lang| lang.name()).collect();
        let article = if feature.ends_with('s') { "are" } else { "is" };
        Err(ParseError::other_dialect(
            pos,
            format!(
                "{feature} {article} a {} feature; tried parsing as {}",
                names.join("/"),
                self.lang.name()
            ),
        ))
    }

    pub(crate) const fn backquote_end(&self) -> bool {
        self.last_bquote_esc < self.open_bquotes
    }

    pub(crate) const fn peek_redir(&self) -> bool {
        matches!(
            self.tok,
            Token::LitRedir
                | Token::RdrOut
                | Token::AppOut
                | Token::RdrIn
                | Token::RdrInOut
                | Token::DplIn
                | Token::DplOut
                | Token::RdrClob
                | Token::AppClob
                | Token::Hdoc
                | Token::DashHdoc
                | Token::WordHdoc
                | Token::RdrAll
                | Token::RdrAllClob
                | Token::AppAll
                | Token::AppAllClob
        )
    }

    pub(crate) fn stop_token(&self) -> bool {
        match self.tok {
            Token::Eof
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
            | Token::RightParen => true,
            Token::Backquote => self.backquote_end(),
            Token::LitWord => self.lang == Lang::Zsh && self.val == "}",
            _ => false,
        }
    }
}

pub(crate) fn show(tok: Token) -> String {
    if tok.is_real() {
        quoted(tok.text())
    } else {
        tok.text().to_owned()
    }
}

pub(crate) fn fail(pos: Pos, text: impl Into<String>) -> ParseError {
    ParseError::new(pos, text.into())
}

pub(crate) fn follow_err(pos: Pos, left: &str, right: &str) -> ParseError {
    fail(pos, format!("{} must be followed by {right}", quoted(left)))
}

pub(crate) fn follow_err_exp(pos: Pos, left: &str) -> ParseError {
    follow_err(pos, left, "an expression")
}

pub(crate) fn unquoted_word(word: &Word) -> (String, bool) {
    let mut buf = String::new();
    let mut quoted = false;
    for part in &word.parts {
        quoted |= unquoted_part(&mut buf, part, false);
    }
    (buf, quoted)
}

fn unquoted_part(buf: &mut String, part: &WordPart, in_quotes: bool) -> bool {
    match part {
        WordPart::Lit(lit) => {
            let mut quoted = false;
            let mut chars = lit.value.chars().peekable();
            while let Some(c) = chars.next() {
                let escapes = c == '\\'
                    && (!in_quotes || matches!(chars.peek(), Some('$' | '`' | '"' | '\\')));
                if escapes {
                    buf.extend(chars.next());
                    quoted = true;
                } else {
                    buf.push(c);
                }
            }
            quoted
        }
        WordPart::Single(part) => {
            buf.push_str(&part.value);
            true
        }
        WordPart::Double(part) => {
            for part in &part.parts {
                _ = unquoted_part(buf, part, true);
            }
            true
        }
        _ => false,
    }
}
