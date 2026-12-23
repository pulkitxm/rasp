/*! Ported from `compiler/rustc_parse/src/lexer/mod.rs` and `compiler/rustc_parse/src/lexer/tokentrees.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::mem;

use rustc_literal_escaper::{Mode, check_for_errors};
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

use crate::syntax::ast::AttrStyle;
use crate::syntax::ast::token::{self, CommentKind, IdentKind, Token, TokenKind};
use crate::syntax::ast::tokenstream::{DelimSpacing, DelimSpan, Spacing, TokenStream, TokenTree};
use crate::syntax::lexer::{
    self, Base, Cursor, DocStyle, FrontmatterAllowed, LiteralKind, is_horizontal_whitespace,
};
use crate::syntax::pretty::token_to_string;
use crate::syntax::session::{Diag, Edition, PResult, current_edition};
use crate::syntax::span::{BytePos, Span, Symbol};

const CONFUSABLE_EMOJI: [&str; 2] = ["\u{2795}", "\u{2796}"];

const MAX_NESTING: usize = 1000;

pub(crate) fn lex_file(src: &str) -> PResult<TokenStream> {
    let shebang_len = lexer::strip_shebang(src).unwrap_or(0);
    let mut lexer = Lexer {
        pos: BytePos::from_usize(shebang_len),
        src,
        cursor: Cursor::new(
            src.get(shebang_len..).unwrap_or_default(),
            FrontmatterAllowed::Yes,
        ),
        token: Token::dummy(),
        depth: 0,
    };
    let (_, stream) = lexer.lex_token_trees(false)?;
    Ok(stream)
}

struct Lexer<'src> {
    pos: BytePos,
    src: &'src str,
    cursor: Cursor<'src>,
    token: Token,
    depth: usize,
}

impl<'src> Lexer<'src> {
    fn lex_token_trees(&mut self, is_delimited: bool) -> PResult<(Spacing, TokenStream)> {
        let open_spacing = self.bump_minimal()?;
        let mut trees = Vec::new();
        loop {
            if self.token.kind.open_delim().is_some() {
                trees.push(self.lex_delimited()?);
            } else if self.token.kind.close_delim().is_some() {
                if is_delimited {
                    return Ok((open_spacing, TokenStream::new(trees)));
                }
                let delimiter = token_to_string(&self.token);
                return Err(Diag::new(
                    self.token.span,
                    format!("unexpected closing delimiter: `{delimiter}`"),
                ));
            } else if self.token.kind == token::Eof {
                if is_delimited {
                    return Err(Diag::new(
                        self.token.span,
                        "this file contains an unclosed delimiter",
                    ));
                }
                return Ok((open_spacing, TokenStream::new(trees)));
            } else {
                let (token, spacing) = self.bump()?;
                trees.push(TokenTree::Token(token, spacing));
            }
        }
    }

    fn lex_delimited(&mut self) -> PResult<TokenTree> {
        let open = self.token;
        self.depth = self.depth.plus(1);
        if self.depth > MAX_NESTING {
            return Err(Diag::new(open.span, "delimiters are nested too deeply"));
        }
        let (open_spacing, stream) = self.lex_token_trees(true)?;
        self.depth = self.depth.minus(1);
        let close = self.token;
        match open.kind.open_delim() {
            Some(delimiter) if close.kind.close_delim() == Some(delimiter) => {
                let close_spacing = self.bump_minimal()?;
                Ok(TokenTree::Delimited(
                    DelimSpan::from_pair(open.span, close.span),
                    DelimSpacing::new(open_spacing, close_spacing),
                    delimiter,
                    stream,
                ))
            }
            _ => Err(Diag::new(
                close.span,
                format!(
                    "mismatched closing delimiter: `{}`",
                    token_to_string(&close)
                ),
            )),
        }
    }

    fn bump(&mut self) -> PResult<(Token, Spacing)> {
        let (spacing, next) = loop {
            let (next, is_preceded_by_whitespace) = self.next_token()?;
            if is_preceded_by_whitespace {
                break (Spacing::Alone, next);
            } else if let Some(glued) = self.token.glue(&next) {
                self.token = glued;
            } else {
                break (spacing_before(&next), next);
            }
        };
        Ok((mem::replace(&mut self.token, next), spacing))
    }

    fn bump_minimal(&mut self) -> PResult<Spacing> {
        let (next, is_preceded_by_whitespace) = self.next_token()?;
        self.token = next;
        Ok(if is_preceded_by_whitespace {
            Spacing::Alone
        } else {
            spacing_before(&next)
        })
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the port keeps the functions of the original"
    )]
    fn next_token(&mut self) -> PResult<(Token, bool)> {
        let mut preceded_by_whitespace = false;
        loop {
            let str_before = self.cursor.as_str();
            let raw = self.cursor.advance_token();
            let start = self.pos;
            self.pos = start + BytePos(raw.len);
            let kind = match raw.kind {
                lexer::TokenKind::Whitespace
                | lexer::TokenKind::LineComment { doc_style: None }
                | lexer::TokenKind::BlockComment {
                    doc_style: None,
                    terminated: true,
                } => {
                    preceded_by_whitespace = true;
                    continue;
                }
                lexer::TokenKind::Frontmatter {
                    has_invalid_preceding_whitespace,
                    invalid_infostring,
                } => {
                    if has_invalid_preceding_whitespace
                        || invalid_infostring
                        || !is_valid_frontmatter(self.str_from(start))
                    {
                        return Err(Diag::new(self.span_from(start), "invalid frontmatter"));
                    }
                    preceded_by_whitespace = true;
                    continue;
                }
                lexer::TokenKind::LineComment {
                    doc_style: Some(style),
                } => {
                    let content = self.str_from(start + BytePos(3));
                    self.doc_comment(start, content, CommentKind::Line, style)?
                }
                lexer::TokenKind::BlockComment {
                    doc_style,
                    terminated,
                } => match doc_style {
                    Some(style) if terminated => {
                        let content = self.str_from_to(start + BytePos(3), self.pos - BytePos(2));
                        self.doc_comment(start, content, CommentKind::Block, style)?
                    }
                    _ => {
                        return Err(Diag::new(
                            self.span_from(start),
                            "unterminated block comment",
                        ));
                    }
                },
                lexer::TokenKind::Ident => self.ident(start),
                lexer::TokenKind::RawIdent => {
                    let name = nfc_normalize(self.str_from(start + BytePos(2)));
                    if !name.can_be_raw() {
                        return Err(Diag::new(
                            self.span_from(start),
                            format!("`{name}` cannot be a raw identifier"),
                        ));
                    }
                    token::Ident(name, IdentKind::Raw)
                }
                lexer::TokenKind::UnknownPrefix => {
                    self.check_unknown_prefix(start)?;
                    self.ident(start)
                }
                lexer::TokenKind::UnknownPrefixLifetime => {
                    self.check_unknown_prefix(start)?;
                    token::Lifetime(Symbol::intern(self.str_from(start)), IdentKind::Normal)
                }
                lexer::TokenKind::InvalidIdent
                    if !CONFUSABLE_EMOJI.contains(&self.str_from(start)) =>
                {
                    self.ident(start)
                }
                lexer::TokenKind::Literal {
                    kind: kind @ (LiteralKind::CStr { .. } | LiteralKind::RawCStr { .. }),
                    ..
                } if current_edition() < Edition::Edition2021 => {
                    let prefix_len = match kind {
                        LiteralKind::CStr { .. } => 1,
                        _ => 2,
                    };
                    self.rewind(start, str_before, prefix_len);
                    self.ident(start)
                }
                lexer::TokenKind::Literal { kind, suffix_start } => {
                    self.literal(start, start + BytePos(suffix_start), kind)?
                }
                lexer::TokenKind::GuardedStrPrefix => {
                    if current_edition() >= Edition::Edition2024 {
                        return Err(Diag::new(
                            self.span_from(start),
                            "reserved multi-hash token is forbidden",
                        ));
                    }
                    self.rewind(start, str_before, 1);
                    token::Pound
                }
                lexer::TokenKind::Lifetime { starts_with_number } => {
                    if starts_with_number {
                        return Err(Diag::new(
                            self.span_from(start),
                            "lifetimes cannot start with a number",
                        ));
                    }
                    token::Lifetime(nfc_normalize(self.str_from(start)), IdentKind::Normal)
                }
                lexer::TokenKind::RawLifetime if current_edition() < Edition::Edition2021 => {
                    self.rewind(start, str_before, 2);
                    token::Lifetime(nfc_normalize(self.str_from(start)), IdentKind::Normal)
                }
                lexer::TokenKind::RawLifetime => {
                    let name = Symbol::intern(self.str_from(start + BytePos(3)));
                    if self.cursor.as_str().starts_with('\'') || !name.can_be_raw() {
                        return Err(Diag::new(
                            self.span_from(start),
                            format!("`{name}` cannot be a raw lifetime"),
                        ));
                    }
                    token::Lifetime(nfc_normalize(&format!("'{name}")), IdentKind::Raw)
                }
                lexer::TokenKind::Unknown | lexer::TokenKind::InvalidIdent => {
                    let character = self.str_from(start).escape_debug().to_string();
                    return Err(Diag::new(
                        self.span_from(start),
                        format!("unknown start of token: {character}"),
                    ));
                }
                lexer::TokenKind::Semi => token::Semi,
                lexer::TokenKind::Comma => token::Comma,
                lexer::TokenKind::Dot => token::Dot,
                lexer::TokenKind::OpenParen => token::OpenParen,
                lexer::TokenKind::CloseParen => token::CloseParen,
                lexer::TokenKind::OpenBrace => token::OpenBrace,
                lexer::TokenKind::CloseBrace => token::CloseBrace,
                lexer::TokenKind::OpenBracket => token::OpenBracket,
                lexer::TokenKind::CloseBracket => token::CloseBracket,
                lexer::TokenKind::At => token::At,
                lexer::TokenKind::Pound => token::Pound,
                lexer::TokenKind::Tilde => token::Tilde,
                lexer::TokenKind::Question => token::Question,
                lexer::TokenKind::Colon => token::Colon,
                lexer::TokenKind::Dollar => token::Dollar,
                lexer::TokenKind::Eq => token::Eq,
                lexer::TokenKind::Bang => token::Bang,
                lexer::TokenKind::Lt => token::Lt,
                lexer::TokenKind::Gt => token::Gt,
                lexer::TokenKind::Minus => token::Minus,
                lexer::TokenKind::And => token::And,
                lexer::TokenKind::Or => token::Or,
                lexer::TokenKind::Plus => token::Plus,
                lexer::TokenKind::Star => token::Star,
                lexer::TokenKind::Slash => token::Slash,
                lexer::TokenKind::Caret => token::Caret,
                lexer::TokenKind::Percent => token::Percent,
                lexer::TokenKind::Eof => token::Eof,
            };
            return Ok((
                Token::new(kind, self.span_from(start)),
                preceded_by_whitespace,
            ));
        }
    }

    fn rewind(&mut self, start: BytePos, str_before: &'src str, len: u32) {
        self.pos = start + BytePos(len);
        self.cursor = Cursor::new(
            str_before.get(len as usize..).unwrap_or_default(),
            FrontmatterAllowed::No,
        );
    }

    fn ident(&self, start: BytePos) -> TokenKind {
        token::Ident(nfc_normalize(self.str_from(start)), IdentKind::Normal)
    }

    fn doc_comment(
        &self,
        start: BytePos,
        content: &str,
        kind: CommentKind,
        style: DocStyle,
    ) -> PResult<TokenKind> {
        if content.contains('\r') {
            return Err(Diag::new(
                self.span_from(start),
                "bare CR not allowed in doc-comment",
            ));
        }
        let style = match style {
            DocStyle::Outer => AttrStyle::Outer,
            DocStyle::Inner => AttrStyle::Inner,
        };
        Ok(token::DocComment(kind, style, Symbol::intern(content)))
    }

    fn check_unknown_prefix(&self, start: BytePos) -> PResult<()> {
        if current_edition() < Edition::Edition2021 {
            return Ok(());
        }
        let prefix = self.str_from(start);
        Err(Diag::new(
            self.span_from(start),
            format!("prefix `{prefix}` is unknown"),
        ))
    }

    fn literal(
        &self,
        start: BytePos,
        suffix_start: BytePos,
        kind: LiteralKind,
    ) -> PResult<TokenKind> {
        let (kind, symbol) = self.literal_kind_and_symbol(start, suffix_start, kind)?;
        let suffix = match self.str_from(suffix_start) {
            "" => None,
            "_" => {
                return Err(Diag::new(
                    self.span_from(suffix_start),
                    "underscore literal suffix is not allowed",
                ));
            }
            suffix => Some(Symbol::intern(suffix)),
        };
        Ok(TokenKind::lit(kind, symbol, suffix))
    }

    fn literal_kind_and_symbol(
        &self,
        start: BytePos,
        end: BytePos,
        kind: LiteralKind,
    ) -> PResult<(token::LitKind, Symbol)> {
        let error = |message| Err(Diag::new(Span::new(start, end), message));
        match kind {
            LiteralKind::Char { terminated: true } => {
                self.quoted(token::Char, Mode::Char, start, end, 1, 1)
            }
            LiteralKind::Byte { terminated: true } => {
                self.quoted(token::Byte, Mode::Byte, start, end, 2, 1)
            }
            LiteralKind::Str { terminated: true } => {
                self.quoted(token::Str, Mode::Str, start, end, 1, 1)
            }
            LiteralKind::ByteStr { terminated: true } => {
                self.quoted(token::ByteStr, Mode::ByteStr, start, end, 2, 1)
            }
            LiteralKind::CStr { terminated: true } => {
                self.quoted(token::CStr, Mode::CStr, start, end, 2, 1)
            }
            LiteralKind::RawStr {
                n_hashes: Some(hashes),
            } => {
                let count = u32::from(hashes);
                let kind = token::StrRaw(hashes);
                self.quoted(kind, Mode::RawStr, start, end, 2 + count, 1 + count)
            }
            LiteralKind::RawByteStr {
                n_hashes: Some(hashes),
            } => {
                let count = u32::from(hashes);
                let kind = token::ByteStrRaw(hashes);
                self.quoted(kind, Mode::RawByteStr, start, end, 3 + count, 1 + count)
            }
            LiteralKind::RawCStr {
                n_hashes: Some(hashes),
            } => {
                let count = u32::from(hashes);
                let kind = token::CStrRaw(hashes);
                self.quoted(kind, Mode::RawCStr, start, end, 3 + count, 1 + count)
            }
            LiteralKind::Char { .. } => error("unterminated character literal"),
            LiteralKind::Byte { .. } => error("unterminated byte constant"),
            LiteralKind::Str { .. } => error("unterminated double quote string"),
            LiteralKind::ByteStr { .. } => error("unterminated double quote byte string"),
            LiteralKind::CStr { .. } => error("unterminated C string"),
            LiteralKind::RawStr { .. }
            | LiteralKind::RawByteStr { .. }
            | LiteralKind::RawCStr { .. } => error("invalid raw string"),
            LiteralKind::Int {
                empty_int: true, ..
            } => error("no valid digits found for number"),
            LiteralKind::Int { base, .. } => {
                if matches!(base, Base::Binary | Base::Octal) {
                    let digits = self.str_from_to(start + BytePos(2), end);
                    let is_digit = |c: char| c == '_' || c.is_digit(base as u32);
                    if !digits.chars().all(is_digit) {
                        return error("invalid digit for the base of the literal");
                    }
                }
                Ok((token::Integer, Symbol::intern(self.str_from_to(start, end))))
            }
            LiteralKind::Float {
                empty_exponent: true,
                ..
            } => error("expected at least one digit in exponent"),
            LiteralKind::Float {
                base: Base::Decimal,
                ..
            } => Ok((token::Float, Symbol::intern(self.str_from_to(start, end)))),
            LiteralKind::Float { .. } => error("float literals must be decimal"),
        }
    }

    fn quoted(
        &self,
        kind: token::LitKind,
        mode: Mode,
        start: BytePos,
        end: BytePos,
        prefix_len: u32,
        postfix_len: u32,
    ) -> PResult<(token::LitKind, Symbol)> {
        let content_start = start + BytePos(prefix_len);
        let content = self.str_from_to(content_start, end - BytePos(postfix_len));
        let mut error = None;
        check_for_errors(content, mode, |range, escape_error| {
            if escape_error.is_fatal() && error.is_none() {
                let lo = content_start + BytePos::from_usize(range.start);
                let hi = content_start + BytePos::from_usize(range.end);
                error = Some(Diag::new(
                    Span::new(lo, hi),
                    "invalid character or escape in literal",
                ));
            }
        });
        match error {
            Some(error) => Err(error),
            None => Ok((kind, Symbol::intern(content))),
        }
    }

    fn span_from(&self, start: BytePos) -> Span {
        Span::new(start, self.pos)
    }

    fn str_from(&self, start: BytePos) -> &'src str {
        self.str_from_to(start, self.pos)
    }

    fn str_from_to(&self, start: BytePos, end: BytePos) -> &'src str {
        self.src
            .get(start.to_usize()..end.to_usize())
            .unwrap_or_default()
    }
}

fn spacing_before(next: &Token) -> Spacing {
    if next.is_punct() {
        Spacing::Joint
    } else if next.kind == token::Eof {
        Spacing::Alone
    } else {
        Spacing::JointHidden
    }
}

fn is_valid_frontmatter(text: &str) -> bool {
    let Some(text) = text.find("---").and_then(|start| text.get(start..)) else {
        return false;
    };
    let opening_len = text.len().minus(text.trim_start_matches('-').len());
    let Some((content, last_line)) = text.rsplit_once('\n') else {
        return false;
    };
    let content = content.split_once('\n').map_or("", |(_, content)| content);
    let after_close = last_line.trim_start_matches('-');
    let closing_len = last_line.len().minus(after_close.len());
    !content.contains('\r')
        && closing_len == opening_len
        && u8::try_from(opening_len).is_ok()
        && after_close
            .trim_matches(is_horizontal_whitespace)
            .is_empty()
}

fn nfc_normalize(text: &str) -> Symbol {
    match is_nfc_quick(text.chars()) {
        IsNormalized::Yes => Symbol::intern(text),
        _ => Symbol::intern(&text.nfc().collect::<String>()),
    }
}
