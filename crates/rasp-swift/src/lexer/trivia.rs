use super::cursor::{Cursor, TriviaLexingMode, TriviaResult, UnknownCharacters};
use super::diagnostic::{DiagnosticKind, LexingDiagnostic};
use super::unicode::{is_operator_start, is_valid_identifier_start};
use crate::arena::Arena;
use crate::syntax::{Trivia, TriviaPiece};

const SINGLE_SPACE: Trivia<'static> = &[TriviaPiece::Spaces(1)];
const SINGLE_NEWLINE: Trivia<'static> = &[TriviaPiece::Newlines(1)];

pub fn parse_trivia<'a>(arena: &'a Arena, text: &'a str, _leading: bool) -> Trivia<'a> {
    match text {
        "" => &[],
        " " => SINGLE_SPACE,
        "\n" => SINGLE_NEWLINE,
        _ => match newlines_before_spaces(text) {
            Some((0, spaces)) => arena.slice(&[TriviaPiece::Spaces(spaces)]),
            Some((newlines, 0)) => arena.slice(&[TriviaPiece::Newlines(newlines)]),
            Some((newlines, spaces)) => {
                arena.slice(&[TriviaPiece::Newlines(newlines), TriviaPiece::Spaces(spaces)])
            }
            None => arena.slice(&trivia_pieces(text)),
        },
    }
}

fn newlines_before_spaces(text: &str) -> Option<(usize, usize)> {
    let newlines = text.bytes().take_while(|byte| *byte == b'\n').count();
    text.bytes()
        .skip(newlines)
        .all(|byte| byte == b' ')
        .then_some((newlines, text.len() - newlines))
}

fn trivia_pieces(text: &str) -> Vec<TriviaPiece<'_>> {
    let mut pieces = Vec::with_capacity(8);
    let mut cursor = Cursor::new(text);
    while let Some(byte) = cursor.peek() {
        let start = cursor.position;
        if let Some(piece) = cursor.lex_trivia_piece(byte) {
            pieces.push(piece);
            continue;
        }
        cursor.advance_scalar();
        cursor.advance_until_byte(starts_trivia_piece);
        if let Some(TriviaPiece::UnexpectedText(previous)) = pieces.last_mut() {
            *previous = cursor.text_from(start - previous.len());
        } else {
            pieces.push(TriviaPiece::UnexpectedText(cursor.text_from(start)));
        }
    }
    pieces
}

const fn starts_trivia_piece(byte: u8) -> bool {
    matches!(
        byte,
        b' ' | b'\n' | b'\r' | b'\t' | 0x0B | 0x0C | b'/' | b'#' | b'<' | b'>'
    )
}

#[derive(Clone, Copy, Debug)]
enum ConflictMarker {
    Normal,
    Perforce,
}

impl ConflictMarker {
    const fn introducer(self) -> &'static str {
        match self {
            Self::Normal => "<<<<<<< ",
            Self::Perforce => ">>>> ",
        }
    }

    const fn terminator(self) -> &'static str {
        match self {
            Self::Normal => ">>>>>>> ",
            Self::Perforce => "<<<<\n",
        }
    }
}

impl<'a> Cursor<'a> {
    fn lex_trivia_piece(&mut self, byte: u8) -> Option<TriviaPiece<'a>> {
        Some(match byte {
            b'\n' => TriviaPiece::Newlines(self.advance_over_run(byte)),
            b' ' => TriviaPiece::Spaces(self.advance_over_run(byte)),
            b'\t' => TriviaPiece::Tabs(self.advance_over_run(byte)),
            0x0B => TriviaPiece::VerticalTabs(self.advance_over_run(byte)),
            0x0C => TriviaPiece::Formfeeds(self.advance_over_run(byte)),
            b'#' => TriviaPiece::Pounds(self.advance_over_run(byte)),
            b'\\' => TriviaPiece::Backslashes(self.advance_over_run(byte)),
            b'\r' => self.lex_carriage_return(),
            b'/' if self.is_at(1, b'/') => self.lex_line_comment(),
            b'/' if self.is_at(1, b'*') => self.lex_block_comment(),
            b'<' | b'>' => {
                let start = self.position;
                if !self.try_lex_conflict_marker() {
                    return None;
                }
                TriviaPiece::UnexpectedText(self.text_from(start))
            }
            _ => return None,
        })
    }

    fn advance_over_run(&mut self, byte: u8) -> usize {
        let start = self.position;
        self.advance_while_byte(|next| next == byte);
        self.position - start
    }

    fn lex_carriage_return(&mut self) -> TriviaPiece<'a> {
        let start = self.position;
        if self.is_at(1, b'\n') {
            let mut count = 0;
            while self.is_at(0, b'\r') && self.is_at(1, b'\n') {
                self.position += 2;
                count += 1;
            }
            return TriviaPiece::CarriageReturnLineFeeds(count);
        }
        while self.is_at(0, b'\r') && !self.is_at(1, b'\n') {
            self.position += 1;
        }
        TriviaPiece::CarriageReturns(self.position - start)
    }

    fn lex_line_comment(&mut self) -> TriviaPiece<'a> {
        let start = self.position;
        let is_doc_comment = self.is_at(2, b'/');
        self.advance_to_end_of_line();
        let contents = self.text_from(start);
        if is_doc_comment {
            TriviaPiece::DocLineComment(contents)
        } else {
            TriviaPiece::LineComment(contents)
        }
    }

    fn lex_block_comment(&mut self) -> TriviaPiece<'a> {
        let start = self.position;
        let is_doc_comment =
            self.is_at(2, b'*') && self.peek_at(3).is_some_and(|byte| byte != b'/');
        self.advance_to_end_of_slash_star_comment();
        let contents = self.text_from(start);
        if is_doc_comment {
            TriviaPiece::DocBlockComment(contents)
        } else {
            TriviaPiece::BlockComment(contents)
        }
    }

    pub(super) fn lex_trivia(&mut self, mode: TriviaLexingMode) -> TriviaResult {
        if mode == TriviaLexingMode::EscapedNewlineInMultiLineStringLiteral {
            return self.lex_escaped_newline_in_multi_line_string_literal();
        }
        let mut result = TriviaResult::default();
        while let Some(byte) = self.peek() {
            match byte {
                b' ' | b'\t' | 0x0B | 0x0C => self.position += 1,
                b'\n' | b'\r' if mode == TriviaLexingMode::Normal => {
                    result.contains_newline = true;
                    self.position += 1;
                }
                b'/' if self.is_at(1, b'/') => self.advance_to_end_of_line(),
                b'/' if self.is_at(1, b'*') => {
                    let comment = self.advance_to_end_of_slash_star_comment();
                    result.contains_newline |= comment.contains_newline;
                    result.error = result.error.or(comment.error);
                }
                b'<' | b'>' => {
                    let start = self.position;
                    if !self.try_lex_conflict_marker() {
                        break;
                    }
                    result.error = Some(LexingDiagnostic::new(
                        DiagnosticKind::SourceConflictMarker,
                        start,
                    ));
                }
                b'\n' | b'\r' | b'!'..=0x7E => break,
                _ if self.starts_with("\u{FEFF}") => self.position += '\u{FEFF}'.len_utf8(),
                _ => match self.lex_unexpected_characters() {
                    Some(error) => result.error = result.error.or(Some(error)),
                    None => break,
                },
            }
        }
        result
    }

    fn lex_unexpected_characters(&mut self) -> Option<LexingDiagnostic> {
        let start = self.position;
        if self
            .peek_scalar()
            .is_some_and(|scalar| is_valid_identifier_start(scalar) || is_operator_start(scalar))
        {
            return None;
        }
        match self.lex_unknown() {
            UnknownCharacters::Trivia(error) => Some(error),
            UnknownCharacters::LexemeContents(_) => {
                self.position = start;
                None
            }
        }
    }

    fn lex_escaped_newline_in_multi_line_string_literal(&mut self) -> TriviaResult {
        self.advance_matching(b'\\');
        self.advance_while_byte(|byte| byte == b'#');
        self.advance_while_byte(|byte| byte == b' ' || byte == b'\t');
        let is_at_carriage_return = self.advance_matching(b'\r');
        let is_at_line_feed = self.advance_matching(b'\n');
        TriviaResult {
            contains_newline: is_at_carriage_return || is_at_line_feed,
            error: None,
        }
    }

    fn advance_to_end_of_slash_star_comment(&mut self) -> TriviaResult {
        let start = self.position;
        self.position += 2;
        let mut depth = 1;
        let mut contains_newline = false;
        while depth > 0 {
            self.advance_until_byte(|byte| {
                byte == b'*' || byte == b'/' || byte == b'\n' || byte == b'\r'
            });
            let Some(byte) = self.peek() else {
                return TriviaResult {
                    contains_newline,
                    error: Some(LexingDiagnostic::new(
                        DiagnosticKind::UnterminatedBlockComment,
                        start,
                    )),
                };
            };
            self.position += 1;
            match byte {
                b'*' => depth -= usize::from(self.advance_matching(b'/')),
                b'/' => depth += usize::from(self.advance_matching(b'*')),
                _ => contains_newline = true,
            }
        }
        TriviaResult {
            contains_newline,
            error: None,
        }
    }

    fn try_lex_conflict_marker(&mut self) -> bool {
        if !matches!(self.previous(), b'\n' | b'\r' | 0) {
            return false;
        }
        let end = [ConflictMarker::Normal, ConflictMarker::Perforce]
            .into_iter()
            .find(|marker| self.starts_with(marker.introducer()))
            .and_then(|marker| self.find_conflict_end(marker));
        let Some(end) = end else {
            return false;
        };
        *self = self.restarted_at(end);
        self.advance_to_end_of_line();
        true
    }

    fn find_conflict_end(&self, marker: ConflictMarker) -> Option<usize> {
        let terminator = marker.terminator();
        let first = terminator.bytes().next();
        let mut rest = *self;
        rest.position += marker.introducer().len();
        while !rest.is_at_end_of_file() {
            rest.advance_until_byte(|byte| Some(byte) == first);
            if rest.starts_with(terminator) && matches!(rest.previous(), b'\n' | b'\r') {
                return Some(rest.position + terminator.len());
            }
            rest.position += 1;
        }
        None
    }
}
