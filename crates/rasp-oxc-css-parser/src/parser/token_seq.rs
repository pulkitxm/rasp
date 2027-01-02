use super::Parser;
use crate::{
    Syntax,
    ast::*,
    error::{Error, ErrorKind, PResult},
    pos::Span,
    tokenizer::{Place, Token, TokenWithSpan},
};
use rustc_hash::FxHashMap;

pub(super) type ReadParens<'a> = FxHashMap<Place, ReadParen<'a>>;

#[derive(Clone, Copy)]
pub(super) struct ReadParen<'a> {
    tokens: &'a [TokenWithSpan<'a>],
    closer: u32,
}

struct OpenParen {
    place: Place,
    first_token: usize,
    comments: (usize, usize),
}

struct ClosedParen {
    place: Place,
    tokens: std::ops::Range<usize>,
    closer: u32,
}

#[derive(Default)]
struct InnerParens {
    open: Vec<OpenParen>,
    closed: Vec<ClosedParen>,
}

impl<'a> Parser<'a> {
    // The raw `( <any-value> )` body of a <general-enclosed>: balanced tokens up
    // to the matching `)`. https://www.w3.org/TR/mediaqueries-4/#typedef-general-enclosed
    pub(super) fn parse_tokens_in_parens(&mut self) -> PResult<TokenSeq<'a>> {
        match self.parens_read_before() {
            Some(read) => Ok(read),
            None => self.read_tokens_in_parens(),
        }
    }

    fn read_tokens_in_parens(&mut self) -> PResult<TokenSeq<'a>> {
        let start = self.cursor.tokenizer.current_offset();
        let mut inner = InnerParens::default();
        let mut tokens = self.vec_with_capacity(1);
        let mut pairs = Vec::with_capacity(1);
        loop {
            match &self.cursor.peek()?.token {
                // A stray delimiter is a plain token in CSS, but the
                // preprocessor dialects give it real syntax (`$var`, Less
                // `^`), and their reference compilers reject it here.
                Token::Unknown(..) if self.syntax != Syntax::Css => {
                    let span = self.cursor.peek()?.span;
                    return Err(Error { kind: ErrorKind::UnknownToken, span });
                }
                // An interpolated string (`("min-width:#{$foo}")`) must be
                // consumed structurally - the tokenizer resumes the string
                // after each `#{...}` - but its pieces are still plain tokens.
                Token::StrTemplate(..) => {
                    self.consume_str_template_tokens_into(&mut tokens)?;
                    continue;
                }
                Token::Eof(..) => break,
                token => {
                    // TODO: a closer that does not match the open group (`@media (foo[) {}`) ends the scan with no error,
                    // and the caller's `expect_r_paren()` takes it as the outer `)`.
                    // css-syntax-3 keeps it inside the group, which then runs to EOF, so this is a parse error.
                    // Kept for now: the tokens round-trip, and Prettier accepts and prints it as written.
                    // To reject it, report `Unexpected` here as `parse_declaration_value_tokens` does.
                    if !crate::util::track_paired_token(token, &mut pairs) {
                        break;
                    }
                }
            }
            let token = self.cursor.bump()?;
            tokens.push(token);
            match token.token {
                Token::LParen(..) => inner.open.push(OpenParen {
                    place: self.cursor.tokenizer.place(),
                    first_token: tokens.len(),
                    comments: self.comments_seen(),
                }),
                Token::RParen(..) => {
                    if let Some(OpenParen { place, first_token, comments }) = inner.open.pop()
                        && comments == self.comments_seen()
                        && first_token + 1 < tokens.len()
                    {
                        let tokens = first_token..tokens.len() - 1;
                        inner.closed.push(ClosedParen { place, tokens, closer: token.span.start });
                    }
                }
                _ => {}
            }
        }
        let span = Span {
            start: tokens.first().map_or(start, |token| token.span.start),
            end: if let Some(last) = tokens.last() {
                last.span.end
            } else {
                self.cursor.peek()?.span.start
            },
        };
        let tokens = tokens.into_arena_slice();
        for ClosedParen { place, tokens: range, closer } in inner.closed {
            self.read_parens.insert(place, ReadParen { tokens: &tokens[range], closer });
        }
        Ok(TokenSeq { span, tokens })
    }

    fn comments_seen(&self) -> (usize, usize) {
        let tokenizer = &self.cursor.tokenizer;
        (tokenizer.comments_count(), tokenizer.state.line_comments_seen)
    }

    fn parens_read_before(&mut self) -> Option<TokenSeq<'a>> {
        if self.syntax == Syntax::Sass || self.cursor.cached_token.is_some() {
            return None;
        }
        let &ReadParen { tokens, closer } = self.read_parens.get(&self.cursor.tokenizer.place())?;
        let (first, last) = (tokens.first()?, tokens.last()?);
        #[cfg(test)]
        self.compare(tokens, closer);
        self.cursor.tokenizer.skip_to(closer);
        Some(TokenSeq { span: Span { start: first.span.start, end: last.span.end }, tokens })
    }

    #[cfg(test)]
    fn compare(&mut self, tokens: &[TokenWithSpan<'a>], closer: u32) {
        let (state, unread) = (self.cursor.tokenizer.state.clone(), self.cursor.tokenizer.unread);
        self.cursor.tokenizer.unread = usize::MAX;
        let seen = self.comments_seen();
        let again = self.read_tokens_in_parens().unwrap();
        assert!(again.tokens == tokens && seen == self.comments_seen());
        assert!(self.cursor.peek().is_ok_and(|token| token.span.start == closer));
        self.cursor.cached_token = None;
        self.cursor.tokenizer.state = state;
        self.cursor.tokenizer.unread = unread;
    }

    /// A raw statement prelude:
    /// everything up to the body's `{` (or the end of the statement),
    /// balancing pairs so interpolations and parens pass through.
    /// Stops (without consuming) at a top-level `{`,
    /// a statement boundary (`;`, EOF, indentation), or an unmatched closer;
    /// the caller decides whether the stop token is acceptable.
    pub(super) fn parse_raw_prelude_tokens(&mut self) -> PResult<TokenSeq<'a>> {
        let start = self.cursor.tokenizer.current_offset();
        let mut tokens = self.vec_with_capacity(4);
        let mut pairs: Vec<crate::util::PairedToken> = Vec::with_capacity(1);
        loop {
            match &self.cursor.peek()?.token {
                Token::Semicolon(..) | Token::LBrace(..) if pairs.is_empty() => break,
                Token::Dedent(..) | Token::Linebreak(..) | Token::Indent(..) | Token::Eof(..) => {
                    break;
                }
                // Interpolated strings must be consumed structurally
                // (the tokenizer resumes the string after each `#{...}`),
                // but their pieces are still plain tokens.
                Token::StrTemplate(..) => {
                    self.consume_str_template_tokens_into(&mut tokens)?;
                    continue;
                }
                token => {
                    if !crate::util::track_paired_token(token, &mut pairs) {
                        break;
                    }
                }
            }
            tokens.push(self.cursor.bump()?);
        }
        let span = Span {
            start: tokens.first().map_or(start, |token| token.span.start),
            end: tokens.last().map_or(start, |token| token.span.end),
        };
        Ok(TokenSeq { span, tokens: tokens.into_arena_slice() })
    }

    /// Consume a whole interpolated string (`"a#{expr}b"`) into `tokens` as
    /// its raw pieces. The tokenizer must be driven part-by-part - after each
    /// `#{...}` it resumes the string with `scan_string_template` - but every
    /// piece is still a plain token, so raw token sequences can hold it.
    pub(super) fn consume_str_template_tokens_into(
        &mut self,
        tokens: &mut oxc_allocator::Vec<'a, TokenWithSpan<'a>>,
    ) -> PResult<()> {
        let head = self.cursor.bump()?;
        let quote = self.source.as_bytes().get(head.span.start as usize).copied().unwrap_or(b'"');
        let mut tail = matches!(&head.token, Token::StrTemplate(template) if template.tail);
        tokens.push(head);
        while !tail {
            // Each non-tail part ends at `#{` with the `#` consumed, so the
            // interpolation opens with a bare `{` (like `SassInterpolatedStr`).
            let lbrace = self.cursor.bump()?;
            debug_assert!(matches!(lbrace.token, Token::LBrace(..)));
            tokens.push(lbrace);
            // the expression's tokens, balanced to the interpolation's `}`
            let mut depth = 0u32;
            loop {
                match &self.cursor.peek()?.token {
                    Token::Eof(..) => return Ok(()),
                    Token::StrTemplate(..) => {
                        self.consume_str_template_tokens_into(tokens)?;
                        continue;
                    }
                    Token::LBrace(..) | Token::HashLBrace(..) => depth += 1,
                    Token::RBrace(..) => {
                        if depth == 0 {
                            tokens.push(self.cursor.bump()?);
                            break;
                        }
                        depth -= 1;
                    }
                    _ => {}
                }
                tokens.push(self.cursor.bump()?);
            }
            let (template, span) = self.cursor.tokenizer.scan_string_template(quote)?;
            tail = template.tail;
            tokens.push(TokenWithSpan {
                token: Token::StrTemplate(crate::token::StrTemplateMeta {
                    escaped: template.escaped,
                    head: template.head,
                    tail: template.tail,
                }),
                span,
            });
        }
        Ok(())
    }
}
