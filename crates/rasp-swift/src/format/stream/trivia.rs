use super::{TokenStreamCreator, tokens_at};
use crate::format::comment::{Comment, CommentKind};
use crate::format::config::Indent;
use crate::format::token::{BreakKind, NewlineBehavior, Token};
use crate::format::verbatim::{IndentingBehavior, Verbatim};
use crate::syntax::*;

struct TrailingComment<'a> {
    is_line_comment: bool,
    tokens: Vec<Token<'a>>,
}

struct LeadingTriviaState {
    is_start_of_file: bool,
    requires_next_newline: bool,
    leading_indent: Option<Indent>,
}

impl<'a> TokenStreamCreator<'a> {
    pub fn visit_token(&mut self, token: TokenSyntax<'a>) -> VisitorContinueKind {
        let before_tokens = tokens_at(&mut self.before, token).map_or_default(std::mem::take);
        let closing_scope_start = before_tokens
            .iter()
            .position(|token| !opens_scope(token))
            .unwrap_or(before_tokens.len());
        self.append_tokens(before_tokens.iter().take(closing_scope_start).cloned());
        self.extract_leading_trivia(token, &before_tokens);
        self.append_tokens(before_tokens.into_iter().skip(closing_scope_start));

        if !self.ignored_tokens.contains(&token.id()) {
            self.append_syntax(token.text());
        }

        self.append_trailing_trivia(token);
        self.append_after_tokens_and_trailing_comments(token);
        VisitorContinueKind::SkipChildren
    }

    pub fn append_trailing_trivia(&mut self, token: TokenSyntax<'a>) {
        let (trailing_trivia, _) = partition_trailing_trivia(token.trailing_trivia());
        let Some(last_index) = trailing_trivia
            .iter()
            .rposition(|piece| matches!(piece, TriviaPiece::UnexpectedText(_)))
        else {
            return;
        };
        let mut text = String::new();
        for piece in trailing_trivia.iter().take(last_index + 1) {
            piece.write_to(&mut text);
        }
        self.append_token(Token::Verbatim(Verbatim::new(
            &text,
            IndentingBehavior::None,
        )));
    }

    pub fn append_after_tokens_and_trailing_comments(&mut self, token: TokenSyntax<'a>) {
        let TrailingComment {
            is_line_comment,
            tokens,
        } = self.after_tokens_for_trailing_comment(token);
        let mut line_comment_tokens = if is_line_comment {
            tokens
        } else {
            self.append_tokens(tokens);
            Vec::new()
        };

        let after_tokens =
            tokens_at(&mut self.after_reversed, token).map_or_default(std::mem::take);
        for after_token in after_tokens.into_iter().rev() {
            if must_follow_line_comment(&after_token) {
                self.append_tokens(std::mem::take(&mut line_comment_tokens));
            }
            self.append_token(after_token);
        }
        self.append_tokens(line_comment_tokens);
    }

    fn after_tokens_for_trailing_comment(&self, token: TokenSyntax<'a>) -> TrailingComment<'a> {
        if token.token_kind() == TokenKind::Shebang {
            return TrailingComment {
                is_line_comment: false,
                tokens: Vec::new(),
            };
        }
        let (_, trailing_comments) = partition_trailing_trivia(token.trailing_trivia());
        let first_piece = trailing_comments
            .first()
            .or_else(|| self.table.next_leading_trivia(token).first());
        match first_piece {
            Some(TriviaPiece::LineComment(text)) => TrailingComment {
                is_line_comment: true,
                tokens: vec![
                    Token::Space {
                        size: self.config.spaces_before_end_of_line_comments,
                        flexible: true,
                    },
                    Token::Comment {
                        comment: Comment::new(CommentKind::Line, None, text),
                        was_end_of_line: true,
                    },
                ],
            },
            Some(TriviaPiece::BlockComment(text)) => TrailingComment {
                is_line_comment: false,
                tokens: vec![
                    Token::Space {
                        size: 1,
                        flexible: true,
                    },
                    Token::Comment {
                        comment: Comment::new(CommentKind::Block, None, text),
                        was_end_of_line: false,
                    },
                    Token::brk(BreakKind::Same, 0),
                ],
            },
            _ => TrailingComment {
                is_line_comment: false,
                tokens: Vec::new(),
            },
        }
    }

    fn extract_leading_trivia(&mut self, token: TokenSyntax<'a>, before_tokens: &[Token<'a>]) {
        let previous_trailing_trivia = self.table.previous_trailing_trivia(token);
        let (_, previous_trailing_comments) =
            partition_trailing_trivia(previous_trailing_trivia.unwrap_or(&[]));
        let mut trivia: Vec<_> = previous_trailing_comments
            .iter()
            .chain(token.leading_trivia())
            .copied()
            .collect();
        if token.token_kind() == TokenKind::EndOfFile {
            let cutoff = trivia.iter().rposition(|piece| !piece.is_newline());
            trivia.truncate(cutoff.map_or(0, |index| index + 1));
        }

        let mut state = LeadingTriviaState {
            is_start_of_file: previous_trailing_trivia.is_none(),
            requires_next_newline: false,
            leading_indent: None,
        };
        for (index, piece) in trivia.iter().enumerate() {
            let is_trailing_comment = index == 0
                && !state.is_start_of_file
                && matches!(
                    piece,
                    TriviaPiece::LineComment(_) | TriviaPiece::BlockComment(_)
                )
                && token
                    .previous_token()
                    .is_none_or(|previous| previous.token_kind() != TokenKind::Shebang);
            match *piece {
                TriviaPiece::LineComment(text) => {
                    if !is_trailing_comment {
                        self.append_line_comment(CommentKind::Line, text, &mut state);
                    }
                    state.requires_next_newline = true;
                    state.leading_indent = None;
                }
                TriviaPiece::BlockComment(text) => {
                    let is_standalone_leading_comment =
                        state.leading_indent.is_some() || state.is_start_of_file;
                    if !is_trailing_comment {
                        let is_followed_by_spaces =
                            matches!(trivia.get(index + 1), Some(TriviaPiece::Spaces(_)));
                        self.append_leading_comment(CommentKind::Block, text, &mut state);
                        self.append_token(Token::brk(
                            BreakKind::Same,
                            usize::from(is_followed_by_spaces),
                        ));
                    }
                    state.requires_next_newline =
                        !is_trailing_comment && is_standalone_leading_comment;
                    state.leading_indent = None;
                }
                TriviaPiece::DocLineComment(text) => {
                    self.append_line_comment(CommentKind::DocLine, text, &mut state);
                    state.requires_next_newline = true;
                }
                TriviaPiece::DocBlockComment(text) => {
                    self.append_line_comment(CommentKind::DocBlock, text, &mut state);
                    state.requires_next_newline = false;
                }
                TriviaPiece::Newlines(count)
                | TriviaPiece::CarriageReturns(count)
                | TriviaPiece::CarriageReturnLineFeeds(count) => {
                    self.append_leading_newlines(count, before_tokens, &mut state);
                }
                TriviaPiece::UnexpectedText(text) => {
                    self.append_token(Token::Verbatim(Verbatim::new(
                        text,
                        IndentingBehavior::None,
                    )));
                    let is_byte_order_mark = text == "\u{feff}";
                    state.requires_next_newline = !is_byte_order_mark;
                    state.is_start_of_file &= is_byte_order_mark;
                    state.leading_indent = None;
                }
                TriviaPiece::Backslashes(_)
                | TriviaPiece::Formfeeds(_)
                | TriviaPiece::Pounds(_)
                | TriviaPiece::VerticalTabs(_) => state.leading_indent = None,
                TriviaPiece::Spaces(count) => {
                    state.start_indentation(Indent::Spaces(count));
                }
                TriviaPiece::Tabs(count) => state.start_indentation(Indent::Tabs(count)),
            }
        }
    }

    fn append_leading_comment(
        &mut self,
        kind: CommentKind,
        text: &str,
        state: &mut LeadingTriviaState,
    ) {
        self.append_token(Token::Comment {
            comment: Comment::new(kind, state.leading_indent.take(), text),
            was_end_of_line: false,
        });
        state.is_start_of_file = false;
    }

    fn append_line_comment(
        &mut self,
        kind: CommentKind,
        text: &str,
        state: &mut LeadingTriviaState,
    ) {
        self.append_leading_comment(kind, text, state);
        self.append_newlines(NewlineBehavior::SOFT);
    }

    fn append_leading_newlines(
        &mut self,
        mut count: usize,
        before_tokens: &[Token<'a>],
        state: &mut LeadingTriviaState,
    ) {
        if self.config.indent_blank_lines
            && state
                .leading_indent
                .is_some_and(|indent| indent.count() > 0)
        {
            state.requires_next_newline = true;
            if !self.config.respects_existing_line_breaks {
                count += 1;
            }
        }
        state.leading_indent = Some(Indent::Spaces(0));
        if state.is_start_of_file {
            return;
        }
        if count > 1
            || state.requires_next_newline
            || (self.config.respects_existing_line_breaks
                && self.is_discretionary_newline_allowed(before_tokens))
        {
            self.append_newlines(NewlineBehavior::Soft {
                count,
                discretionary: true,
            });
        }
    }

    fn is_discretionary_newline_allowed(&self, before_tokens: &[Token<'a>]) -> bool {
        is_break_more_recent_than_nonbreaking_content(before_tokens)
            .or_else(|| is_break_more_recent_than_nonbreaking_content(&self.tokens))
            .unwrap_or(true)
    }

    pub fn append_formatter_ignored(&mut self, node: Syntax<'a>) {
        let mut node_text = node.description();
        if let Some(first_token) = node.first_token() {
            let before_tokens =
                tokens_at(&mut self.before, first_token).map_or_default(std::mem::take);
            self.extract_leading_trivia(first_token, &before_tokens);
            if let Some(before) = tokens_at(&mut self.before, first_token) {
                *before = before_tokens;
            }
            let leading_trivia_length: usize = first_token
                .leading_trivia()
                .iter()
                .map(|piece| piece.byte_len())
                .sum();
            node_text.drain(..leading_trivia_length);
        }

        let next_leading_trivia = node.last_token().map_or(&[] as Trivia<'a>, |token| {
            self.table.next_leading_trivia(token)
        });
        if let Some(piece @ (TriviaPiece::LineComment(_) | TriviaPiece::BlockComment(_))) =
            next_leading_trivia.first()
        {
            piece.write_to(&mut node_text);
        }

        self.append_token(Token::Verbatim(Verbatim::new(
            &node_text,
            IndentingBehavior::FirstLine,
        )));
        self.append_token(Token::brk(BreakKind::Same, 0));
    }
}

impl LeadingTriviaState {
    fn start_indentation(&mut self, indent: Indent) {
        if self.leading_indent == Some(Indent::Spaces(0)) {
            self.leading_indent = Some(indent);
        }
    }
}

const fn opens_scope(token: &Token<'_>) -> bool {
    matches!(
        token,
        Token::Open(_)
            | Token::Break {
                kind: BreakKind::Open(_)
                    | BreakKind::Continue
                    | BreakKind::Same
                    | BreakKind::Contextual,
                ..
            }
    )
}

const fn must_follow_line_comment(token: &Token<'_>) -> bool {
    match token {
        Token::Break {
            kind: BreakKind::Close { must_break },
            ..
        } => *must_break,
        Token::Break { .. } | Token::PrinterControl(_) => true,
        _ => false,
    }
}

fn is_break_more_recent_than_nonbreaking_content(tokens: &[Token<'_>]) -> Option<bool> {
    tokens.iter().rev().find_map(|token| match token {
        Token::Break {
            newlines:
                NewlineBehavior::Elective {
                    ignores_discretionary: true,
                },
            ..
        }
        | Token::Comment { .. }
        | Token::Space { .. }
        | Token::Syntax(_)
        | Token::Verbatim(_) => Some(false),
        Token::Break { .. } => Some(true),
        _ => None,
    })
}

fn partition_trailing_trivia(trivia: Trivia<'_>) -> (Trivia<'_>, Trivia<'_>) {
    let pivot = trivia
        .iter()
        .position(|piece| {
            !piece.is_space_or_tab() && !matches!(piece, TriviaPiece::UnexpectedText(_))
        })
        .unwrap_or(trivia.len());
    trivia.split_at(pivot)
}
