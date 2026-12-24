use super::cursor::{Cursor, LexResult};
use super::diagnostic::{DiagnosticKind, LexingDiagnostic};
use super::state::{State, StateTransition};
use super::unicode::is_unprintable_ascii;
use crate::syntax::{Keyword, TokenKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RegexLexResult {
    Continue,
    Done,
    NotARegex,
    Unterminated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RegexLexemeKind {
    OpeningPounds,
    OpeningSlash,
    Pattern,
    ClosingSlash,
    ClosingPounds,
}

impl RegexLexemeKind {
    fn at(index: u8, has_pounds: bool) -> Self {
        match index + u8::from(!has_pounds) {
            0 => Self::OpeningPounds,
            1 => Self::OpeningSlash,
            2 => Self::Pattern,
            3 => Self::ClosingSlash,
            _ => Self::ClosingPounds,
        }
    }

    const fn token_kind(self) -> TokenKind {
        match self {
            Self::OpeningPounds | Self::ClosingPounds => TokenKind::RegexPoundDelimiter,
            Self::OpeningSlash | Self::ClosingSlash => TokenKind::RegexSlash,
            Self::Pattern => TokenKind::RegexLiteralPattern,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegexLiteralLexemes {
    start: usize,
    open_pounds: usize,
    pattern_length: usize,
    close_pounds: usize,
    pattern_error: Option<LexingDiagnostic>,
    count: u8,
}

impl RegexLiteralLexemes {
    const fn starting_at(start: usize) -> Self {
        Self {
            start,
            open_pounds: 0,
            pattern_length: 0,
            close_pounds: 0,
            pattern_error: None,
            count: 0,
        }
    }

    const fn has_pounds(&self) -> bool {
        self.open_pounds > 0
    }

    fn last_kind(&self) -> Option<RegexLexemeKind> {
        let last = self.count.checked_sub(1)?;
        Some(RegexLexemeKind::at(last, self.has_pounds()))
    }

    const fn end_position(&self, kind: RegexLexemeKind) -> usize {
        let pattern_start = self.start + self.open_pounds + 1;
        let pattern_end = pattern_start + self.pattern_length;
        match kind {
            RegexLexemeKind::OpeningPounds => pattern_start - 1,
            RegexLexemeKind::OpeningSlash => pattern_start,
            RegexLexemeKind::Pattern => pattern_end,
            RegexLexemeKind::ClosingSlash => pattern_end + 1,
            RegexLexemeKind::ClosingPounds => pattern_end + 1 + self.close_pounds,
        }
    }

    const fn record_open_pounds(&mut self, count: usize) {
        self.open_pounds = count;
        self.count += 1;
    }

    const fn record_open_slash(&mut self) {
        self.count += 1;
    }

    const fn record_pattern_ending_at(&mut self, end: usize) {
        self.pattern_length = end - self.end_position(RegexLexemeKind::OpeningSlash);
        self.count += 1;
    }

    const fn record_close_slash_ending_at(&mut self, end: usize) {
        self.record_pattern_ending_at(end - 1);
        self.count += 1;
    }

    const fn record_close_pounds(&mut self, count: usize) {
        if count > 0 {
            self.close_pounds = count;
            self.count += 1;
        }
    }

    fn record_pattern_error(&mut self, kind: DiagnosticKind, position: usize) {
        self.pattern_error
            .get_or_insert(LexingDiagnostic::new(kind, position));
    }
}

#[derive(Debug)]
struct RegexLiteralLexer<'a> {
    cursor: Cursor<'a>,
    must_be_regex: bool,
    first_newline: Option<usize>,
    group_depth: usize,
    custom_character_class_depth: usize,
    last_unescaped_space_or_tab: Option<usize>,
    last_newline_end: Option<usize>,
    candidate_close_slash_end: Option<usize>,
    lexemes: RegexLiteralLexemes,
}

impl<'a> RegexLiteralLexer<'a> {
    const fn new(cursor: Cursor<'a>, must_be_regex: bool) -> Self {
        Self {
            cursor,
            must_be_regex,
            first_newline: None,
            group_depth: 0,
            custom_character_class_depth: 0,
            last_unescaped_space_or_tab: None,
            last_newline_end: None,
            candidate_close_slash_end: None,
            lexemes: RegexLiteralLexemes::starting_at(cursor.position),
        }
    }

    const fn is_multiline(&self) -> bool {
        self.first_newline.is_some()
    }

    fn lex_pattern_character(&mut self, escaped: bool) -> RegexLexResult {
        let position = self.cursor.position;
        let Some(scalar) = self.cursor.advance_scalar() else {
            if let Some(first_newline) = self.first_newline {
                self.cursor.position = first_newline;
            }
            return RegexLexResult::Unterminated;
        };
        match scalar {
            '\n' | '\r' if !self.is_multiline() => {
                self.cursor.position = position;
                return RegexLexResult::Unterminated;
            }
            '\n' | '\r' => self.last_newline_end = Some(self.cursor.position),
            '\\' if !escaped => return self.lex_pattern_character(true),
            '(' if !escaped && self.custom_character_class_depth == 0 => self.group_depth += 1,
            ')' if !escaped && self.custom_character_class_depth == 0 => {
                if self.group_depth == 0 && !self.must_be_regex {
                    return RegexLexResult::NotARegex;
                }
                self.group_depth = self.group_depth.saturating_sub(1);
            }
            '[' if !escaped => self.custom_character_class_depth += 1,
            ']' if !escaped => {
                self.custom_character_class_depth =
                    self.custom_character_class_depth.saturating_sub(1);
            }
            '\0' => self
                .lexemes
                .record_pattern_error(DiagnosticKind::NulCharacter, position),
            _ if is_unprintable_ascii(scalar) && !(self.is_multiline() && scalar == '\t') => self
                .lexemes
                .record_pattern_error(DiagnosticKind::UnprintableAsciiCharacter, position),
            ' ' | '\t' if !escaped => self.last_unescaped_space_or_tab = Some(position),
            _ => {}
        }
        RegexLexResult::Continue
    }

    fn try_eat_ending(&mut self) -> Option<RegexLexResult> {
        let slash_begin = self.cursor.position;
        let mut end = self.cursor;
        if !end.advance_matching(b'/') {
            return None;
        }
        let slash_end = end.position;
        self.candidate_close_slash_end = Some(slash_end);
        if self.lexemes.has_pounds() {
            end.advance_while_byte(|byte| byte == b'#');
        }
        let close_pounds = end.position - slash_end;
        if close_pounds < self.lexemes.open_pounds {
            return None;
        }
        self.check_closing_delimiter_is_on_new_line(slash_begin);
        if close_pounds == 0 {
            if matches!(end.peek(), Some(b'*' | b'/')) {
                return Some(RegexLexResult::Unterminated);
            }
            if let Some(space) = self.last_unescaped_space_or_tab
                && space + 1 == slash_begin
            {
                if !self.must_be_regex {
                    return Some(RegexLexResult::NotARegex);
                }
                self.lexemes
                    .record_pattern_error(DiagnosticKind::SpaceAtEndOfRegexLiteral, space);
            }
        }
        self.lexemes.record_close_slash_ending_at(slash_end);
        self.lexemes.record_close_pounds(close_pounds);
        self.cursor.position = end.position;
        Some(RegexLexResult::Done)
    }

    fn check_closing_delimiter_is_on_new_line(&mut self, slash_begin: usize) {
        let is_blank = |line: &[u8]| line.iter().all(|byte| matches!(byte, b' ' | b'\t'));
        if let Some(line_start) = self.last_newline_end
            && !(self.cursor.bytes().get(line_start..slash_begin)).is_some_and(is_blank)
        {
            self.lexemes.record_pattern_error(
                DiagnosticKind::MultilineRegexClosingNotOnNewline,
                slash_begin,
            );
        }
    }

    fn lex_opening_delimiter(&mut self) -> Option<RegexLexResult> {
        let start = self.cursor.position;
        self.cursor.advance_while_byte(|byte| byte == b'#');
        let open_pounds = self.cursor.position - start;
        if open_pounds > 0 {
            self.lexemes.record_open_pounds(open_pounds);
        }
        let follows_block_comment_star = self.cursor.previous() == b'*';
        if !self.cursor.advance_matching(b'/') {
            return Some(RegexLexResult::NotARegex);
        }
        self.lexemes.record_open_slash();
        if self.lexemes.has_pounds() {
            self.enter_multiline_mode_before_newline();
            return None;
        }
        match self.cursor.peek() {
            Some(b' ' | b'\t') if self.must_be_regex => self.lexemes.record_pattern_error(
                DiagnosticKind::SpaceAtStartOfRegexLiteral,
                self.cursor.position,
            ),
            Some(b' ' | b'\t' | b'*' | b'/') => return Some(RegexLexResult::NotARegex),
            _ => {}
        }
        follows_block_comment_star.then_some(RegexLexResult::NotARegex)
    }

    fn enter_multiline_mode_before_newline(&mut self) {
        let mut newline = self.cursor;
        newline.advance_while_byte(|byte| byte == b' ' || byte == b'\t');
        if newline.is_at_newline() {
            self.first_newline = Some(newline.position);
            self.cursor.position = newline.position;
        }
    }

    fn lex_until_result(&mut self) -> RegexLexResult {
        if let Some(result) = self.lex_opening_delimiter() {
            return result;
        }
        loop {
            if let Some(result) = self.try_eat_ending() {
                return result;
            }
            let result = self.lex_pattern_character(false);
            if result != RegexLexResult::Continue {
                return result;
            }
        }
    }

    fn lex(mut self) -> Option<RegexLiteralLexemes> {
        match self.lex_until_result() {
            RegexLexResult::Done => Some(self.lexemes),
            RegexLexResult::Unterminated if self.must_be_regex => Some(self.finish_unterminated()),
            _ => None,
        }
    }

    fn finish_unterminated(mut self) -> RegexLiteralLexemes {
        if self.lexemes.last_kind() == Some(RegexLexemeKind::OpeningSlash) {
            if let Some((slash_end, close_pounds)) = self.infer_closing_delimiter() {
                self.lexemes.record_close_slash_ending_at(slash_end);
                self.lexemes.record_close_pounds(close_pounds);
            } else {
                self.lexemes.record_pattern_ending_at(self.cursor.position);
            }
        }
        self.lexemes
    }

    fn infer_closing_delimiter(&self) -> Option<(usize, usize)> {
        let end = self.cursor.position;
        let pattern_start = self.lexemes.end_position(RegexLexemeKind::OpeningSlash);
        if !self.lexemes.has_pounds() || end <= pattern_start {
            return None;
        }
        match self.cursor.previous() {
            b'/' => Some((end, 0)),
            b'#' => {
                let slash_end = self.candidate_close_slash_end?;
                self.cursor
                    .bytes()
                    .get(slash_end..end)?
                    .iter()
                    .all(|byte| *byte == b'#')
                    .then_some((slash_end, end - slash_end))
            }
            _ => None,
        }
    }
}

impl<'a> Cursor<'a> {
    fn is_in_regex_literal_position(&self) -> bool {
        let Some(previous) = self.previous_token_kind else {
            return true;
        };
        match previous {
            TokenKind::LeftAngle
            | TokenKind::LeftBrace
            | TokenKind::LeftParen
            | TokenKind::LeftSquare
            | TokenKind::PrefixOperator
            | TokenKind::PrefixAmpersand
            | TokenKind::BinaryOperator
            | TokenKind::Equal
            | TokenKind::Semicolon
            | TokenKind::Comma
            | TokenKind::Colon
            | TokenKind::InfixQuestionMark
            | TokenKind::PoundIf
            | TokenKind::PoundElse
            | TokenKind::PoundElseif
            | TokenKind::PoundEndif
            | TokenKind::Unknown => true,
            TokenKind::Keyword => !matches!(
                self.previous_keyword,
                Some(
                    Keyword::True
                        | Keyword::False
                        | Keyword::CapAny
                        | Keyword::Nil
                        | Keyword::SelfKw
                        | Keyword::CapSelf
                        | Keyword::Super
                )
            ),
            _ => false,
        }
    }

    fn scan_regex_literal(self, must_be_regex: bool) -> Option<RegexLiteralLexemes> {
        RegexLiteralLexer::new(self, must_be_regex).lex()
    }

    fn try_scan_operator_as_regex_literal(
        self,
        operator_start: &Self,
        operator_end: &Self,
        prefer_regex_over_binary_operator: bool,
    ) -> Option<RegexLiteralLexemes> {
        if operator_start.is_left_bound()
            || matches!(
                self.previous_keyword,
                Some(Keyword::Func | Keyword::Operator)
            )
        {
            return None;
        }
        let looks_like_binary_operator = !operator_end.is_right_bound(false);
        if !looks_like_binary_operator {
            return self.scan_regex_literal(false);
        }
        if !prefer_regex_over_binary_operator && !operator_start.is_in_regex_literal_position() {
            return None;
        }
        let may_be_unapplied_operator = matches!(
            self.previous_token_kind,
            Some(
                TokenKind::LeftParen
                    | TokenKind::LeftSquare
                    | TokenKind::Comma
                    | TokenKind::Colon
                    | TokenKind::ColonColon
            )
        );
        self.scan_regex_literal(prefer_regex_over_binary_operator || !may_be_unapplied_operator)
    }

    pub(super) fn lex_regex_literal(&mut self) -> Option<LexResult<'a>> {
        let lexemes = self.scan_regex_literal(true)?;
        Some(self.start_regex_literal(lexemes))
    }

    pub(super) fn try_lex_operator_as_regex_literal(
        &mut self,
        operator_start: &Self,
        slash: usize,
        prefer_regex_over_binary_operator: bool,
    ) -> Option<LexResult<'a>> {
        let mut regex_start = *operator_start;
        regex_start.position = slash;
        let lexemes = regex_start.try_scan_operator_as_regex_literal(
            operator_start,
            self,
            prefer_regex_over_binary_operator,
        )?;
        if slash == operator_start.position {
            return Some(self.start_regex_literal(lexemes));
        }
        self.position = slash;
        Some(
            Self::classify_operator_token(operator_start, &regex_start)
                .with_transition(StateTransition::PushRegexLexemes { index: 0, lexemes }),
        )
    }

    fn start_regex_literal(&mut self, lexemes: RegexLiteralLexemes) -> LexResult<'a> {
        self.lex_regex_lexeme(0, &lexemes)
            .with_transition(StateTransition::PushRegexLexemes { index: 1, lexemes })
    }

    pub(super) fn lex_in_regex_literal(
        &mut self,
        index: u8,
        lexemes: &'a RegexLiteralLexemes,
    ) -> LexResult<'a> {
        let next = index + 1;
        self.lex_regex_lexeme(index, lexemes)
            .with_transition(if next == lexemes.count {
                StateTransition::Pop
            } else {
                StateTransition::Replace(State::InRegexLiteral {
                    index: next,
                    lexemes,
                })
            })
    }

    fn lex_regex_lexeme(&mut self, index: u8, lexemes: &RegexLiteralLexemes) -> LexResult<'a> {
        let kind = RegexLexemeKind::at(index, lexemes.has_pounds());
        self.position = lexemes.end_position(kind);
        LexResult::new(kind.token_kind()).with_error(
            lexemes
                .pattern_error
                .filter(|_| kind == RegexLexemeKind::Pattern),
        )
    }
}
