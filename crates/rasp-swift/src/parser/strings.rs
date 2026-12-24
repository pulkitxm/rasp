use super::expressions::{ExprFlavor, PatternContext};
use super::{PResult, Parser, TokenSpec};
use crate::lexer::parse_trivia;
use crate::syntax::{Raw, RawToken, SyntaxKind, TokenKind, Trivia, TriviaPiece, trivia_text};

const STRING_SEGMENT: [TokenSpec; 2] = [
    segment_spec(TokenKind::StringSegment),
    segment_spec(TokenKind::Identifier),
];

const INSUFFICIENT_INDENTATION: &str =
    "insufficient indentation of line in multi-line string literal";

const fn segment_spec(kind: TokenKind) -> TokenSpec {
    TokenSpec {
        kind,
        keyword: None,
        remapping: Some(TokenKind::StringSegment),
        allow_at_start_of_line: true,
    }
}

struct Quotes<'a> {
    opening: Raw<'a>,
    closing: Raw<'a>,
}

impl<'a> Parser<'a> {
    pub(super) fn parse_pound_delimiter(
        &mut self,
        kind: TokenKind,
        open_delimiter: Option<Raw<'a>>,
    ) -> PResult<Option<Raw<'a>>> {
        let delimiter = if self.at(kind) && self.current.leading_len == 0 {
            Some(self.consume_any_token())
        } else {
            None
        };
        if open_delimiter.map(token_text) != delimiter.map(token_text) {
            return self.error("the number of '#' does not match the opening delimiter");
        }
        Ok(delimiter)
    }

    pub(super) fn expect_without_leading_trivia(
        &mut self,
        kind: TokenKind,
        what: &str,
    ) -> PResult<Raw<'a>> {
        if self.current.leading_len > 0 {
            return self.expected(what);
        }
        self.expect(kind, what)
    }

    pub(super) fn parse_string_literal(&mut self) -> PResult<Raw<'a>> {
        let opening_pounds = self.consume_if(TokenKind::RawStringPoundDelimiter);
        let opening_quote = self.expect(
            [TokenKind::StringQuote, TokenKind::MultilineStringQuote],
            "string literal",
        )?;
        let segments = self.parse_string_segments(opening_pounds, opening_quote)?;
        let quote_kind = self.token_of(opening_quote)?.kind;
        let closing_quote =
            self.expect_without_leading_trivia(quote_kind, "end of string literal")?;
        let closing_pounds =
            self.parse_pound_delimiter(TokenKind::RawStringPoundDelimiter, opening_pounds)?;
        let quotes = Quotes {
            opening: opening_quote,
            closing: closing_quote,
        };
        let (segments, closing_quote) =
            self.post_process_string_literal(opening_pounds.is_some(), quotes, segments)?;
        let segments = self.collection(SyntaxKind::StringLiteralSegmentList, &segments);
        Ok(self.layout(
            SyntaxKind::StringLiteralExpr,
            &[
                opening_pounds,
                Some(opening_quote),
                Some(segments),
                Some(closing_quote),
                closing_pounds,
            ],
        ))
    }

    fn parse_string_segments(
        &mut self,
        opening_pounds: Option<Raw<'a>>,
        opening_quote: Raw<'a>,
    ) -> PResult<Vec<Raw<'a>>> {
        let mut segments = Vec::new();
        while self.current.leading_len == 0 {
            if let Some(content) = self.consume_if(STRING_SEGMENT) {
                segments.push(self.layout(SyntaxKind::StringSegment, &[Some(content)]));
            } else if self.at(TokenKind::Backslash) {
                segments.push(self.parse_expression_segment(opening_pounds, opening_quote)?);
            } else {
                break;
            }
        }
        Ok(segments)
    }

    fn parse_expression_segment(
        &mut self,
        opening_pounds: Option<Raw<'a>>,
        opening_quote: Raw<'a>,
    ) -> PResult<Raw<'a>> {
        let backslash = self.consume_any_token();
        let pounds =
            self.parse_pound_delimiter(TokenKind::RawStringPoundDelimiter, opening_pounds)?;
        let left_paren =
            self.expect_without_leading_trivia(TokenKind::LeftParen, "'(' in interpolation")?;
        let expressions =
            self.parse_argument_list_elements(PatternContext::None, ExprFlavor::Basic, true)?;
        if self.at_start_of_line()
            && self.token_of(opening_quote)?.kind != TokenKind::MultilineStringQuote
        {
            return self.expected("')' in string interpolation");
        }
        let right_paren = self.expect(TokenKind::RightParen, "')' in string interpolation")?;
        let expressions = self.collection(SyntaxKind::LabeledExprList, &expressions);
        Ok(self.layout(
            SyntaxKind::ExpressionSegment,
            &[
                Some(backslash),
                pounds,
                Some(left_paren),
                Some(expressions),
                Some(right_paren),
            ],
        ))
    }

    pub(super) fn parse_simple_string(&mut self) -> PResult<Raw<'a>> {
        let opening_quote = self.expect(
            [TokenKind::StringQuote, TokenKind::MultilineStringQuote],
            "string literal",
        )?;
        let mut segments = Vec::new();
        while self.current.leading_len == 0
            && let Some(content) = self.consume_if(STRING_SEGMENT)
        {
            segments.push(self.layout(SyntaxKind::StringSegment, &[Some(content)]));
        }
        let quote_kind = self.token_of(opening_quote)?.kind;
        let closing_quote = self.expect(quote_kind, "end of string literal")?;
        if self.at(TokenKind::RawStringPoundDelimiter) {
            return self.error("a raw string literal is not allowed here");
        }
        let quotes = Quotes {
            opening: opening_quote,
            closing: closing_quote,
        };
        let (segments, closing_quote) =
            self.post_process_string_literal(false, quotes, segments)?;
        let segments = self.collection(SyntaxKind::SimpleStringLiteralSegmentList, &segments);
        Ok(self.layout(
            SyntaxKind::SimpleStringLiteralExpr,
            &[Some(opening_quote), Some(segments), Some(closing_quote)],
        ))
    }

    fn post_process_string_literal(
        &self,
        is_raw: bool,
        quotes: Quotes<'a>,
        segments: Vec<Raw<'a>>,
    ) -> PResult<(Vec<Raw<'a>>, Raw<'a>)> {
        let opening = self.token_of(quotes.opening)?;
        if opening.kind != TokenKind::MultilineStringQuote {
            return Ok((segments, quotes.closing));
        }
        if !ends_with_newline(opening.trailing) {
            return self.error("multi-line string literal content must begin on a new line");
        }
        self.post_process_multiline_string_literal(is_raw, quotes.closing, segments)
    }

    fn post_process_multiline_string_literal(
        &self,
        is_raw: bool,
        closing_quote: Raw<'a>,
        mut segments: Vec<Raw<'a>>,
    ) -> PResult<(Vec<Raw<'a>>, Raw<'a>)> {
        let indentation = segments.pop().and_then(indentation_of_closing_quote);
        let Some(indentation) = indentation else {
            return self
                .error("multi-line string literal closing delimiter must begin on a new line");
        };
        self.reclassify_newline_of_last_segment(is_raw, &mut segments)?;
        self.post_process_middle_segments(&mut segments, indentation)?;
        let closing_quote = *self.token_of(closing_quote)?;
        let closing_quote = self.arena.raw_token(RawToken {
            leading: parse_trivia(self.arena, indentation, true),
            ..closing_quote
        });
        Ok((segments, closing_quote))
    }

    fn reclassify_newline_of_last_segment(
        &self,
        is_raw: bool,
        segments: &mut [Raw<'a>],
    ) -> PResult<()> {
        let Some(last) = segments.last_mut() else {
            return Ok(());
        };
        let Some(content) = string_segment_content(last) else {
            return self
                .error("multi-line string literal closing delimiter must begin on a new line");
        };
        if !content.trailing.is_empty() {
            if is_raw {
                return Ok(());
            }
            return self.error("escaped newline at the last line of a multi-line string literal");
        }
        let Some(newline) = newline_suffix(content.text) else {
            return self
                .error("multi-line string literal closing delimiter must begin on a new line");
        };
        let (text, newline) = content.text.split_at(content.text.len() - newline.len());
        *last = self.string_segment(RawToken {
            text,
            trailing: parse_trivia(self.arena, newline, false),
            ..content
        });
        Ok(())
    }

    fn token_of(&self, raw: Raw<'a>) -> PResult<&'a RawToken<'a>> {
        raw.token().map_or_else(|| self.expected("a token"), Ok)
    }

    fn string_segment(&self, content: RawToken<'a>) -> Raw<'a> {
        let content = self.arena.raw_token(content);
        self.layout(SyntaxKind::StringSegment, &[Some(content)])
    }

    fn post_process_middle_segments(
        &self,
        segments: &mut [Raw<'a>],
        indentation: &'a str,
    ) -> PResult<()> {
        let mut is_segment_on_new_line = true;
        for segment in segments {
            let Some(content) = string_segment_content(segment) else {
                if !has_sufficient_indentation(segment, indentation) {
                    return self.error(INSUFFICIENT_INDENTATION);
                }
                is_segment_on_new_line = false;
                continue;
            };
            let mut text = content.text;
            if is_segment_on_new_line {
                if let Some(stripped) = text.strip_prefix(indentation) {
                    text = stripped;
                    *segment = self.string_segment(RawToken {
                        text,
                        leading: parse_trivia(self.arena, indentation, true),
                        ..content
                    });
                } else if !is_empty_line(&content) {
                    return self.error(INSUFFICIENT_INDENTATION);
                }
            }
            is_segment_on_new_line =
                newline_suffix(text).is_some() || ends_with_newline(content.trailing);
        }
        Ok(())
    }
}

fn token_text<'a>(raw: Raw<'a>) -> Option<&'a str> {
    raw.token().map(|token| token.text)
}

fn string_segment_content<'a>(segment: Raw<'a>) -> Option<RawToken<'a>> {
    if segment.kind != SyntaxKind::StringSegment {
        return None;
    }
    (*segment.children().first()?)?.token().copied()
}

fn indentation_of_closing_quote(last_segment: Raw<'_>) -> Option<&str> {
    let content = string_segment_content(last_segment)?;
    content
        .text
        .bytes()
        .all(|byte| matches!(byte, b' ' | b'\t'))
        .then_some(content.text)
}

fn ends_with_newline(trivia: Trivia<'_>) -> bool {
    trivia.last().is_some_and(|piece| piece.is_newline())
}

fn newline_suffix(text: &str) -> Option<&str> {
    ["\r\n", "\n", "\r"]
        .into_iter()
        .find(|newline| text.ends_with(newline))
}

fn is_empty_line(content: &RawToken<'_>) -> bool {
    matches!(content.text, "" | "\r\n" | "\n" | "\r")
        && content
            .trailing
            .iter()
            .copied()
            .all(TriviaPiece::is_newline)
}

fn has_sufficient_indentation(node: Raw<'_>, indentation: &str) -> bool {
    let Some(token) = node.token() else {
        return node
            .children()
            .iter()
            .flatten()
            .all(|child| has_sufficient_indentation(child, indentation));
    };
    if !token.leading.iter().copied().any(TriviaPiece::is_newline) {
        return true;
    }
    let leading = trivia_text(token.leading);
    let last_line = leading.rsplit(['\n', '\r']).next();
    last_line.is_some_and(|line| line.starts_with(indentation))
}
