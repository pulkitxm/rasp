use super::TokenStreamCreator;
use crate::format::comment::CommentKind;
use crate::format::token::{BreakKind, NewlineBehavior, Token};

impl<'a> TokenStreamCreator<'a> {
    pub fn append_newlines(&mut self, newlines: NewlineBehavior) {
        let last_break = self
            .last_break_index
            .and_then(|index| Some((index, self.tokens.get(index)?)));
        let Some((
            index,
            &Token::Break {
                kind,
                size,
                newlines: existing_newlines,
            },
        )) = last_break
        else {
            self.append_empty_break(BreakKind::Same, newlines);
            return;
        };

        if self.can_merge_newlines_into_last_break {
            self.tokens[index] = Token::Break {
                kind,
                size,
                newlines: merged_newlines(existing_newlines, newlines),
            };
            return;
        }

        let compatible_kind = match kind {
            BreakKind::Open(_) | BreakKind::Close { .. } | BreakKind::Reset | BreakKind::Same => {
                BreakKind::Same
            }
            BreakKind::Continue | BreakKind::Contextual => kind,
        };
        self.append_empty_break(compatible_kind, newlines);
    }

    fn append_empty_break(&mut self, kind: BreakKind, newlines: NewlineBehavior) {
        self.append_token(Token::Break {
            kind,
            size: 0,
            newlines,
        });
    }

    pub fn append_tokens(&mut self, tokens: impl IntoIterator<Item = Token<'a>>) {
        for token in tokens {
            self.append_token(token);
        }
    }

    pub fn append_syntax(&mut self, text: &'a str) {
        let previous = self.tokens.iter().rev().find(|token| takes_space(token));
        if let Some(Token::Syntax(previous)) = previous
            && would_merge(previous, text)
        {
            self.append_token(Token::SPACE);
        }
        self.append_token(Token::Syntax(text));
    }

    pub fn append_token(&mut self, token: Token<'a>) {
        if self
            .tokens
            .last()
            .is_some_and(|last| is_escaped_break(last))
            || (!self.tokens.is_empty() && is_escaped_break(&token))
        {
            self.last_break_index = Some(self.tokens.len());
            self.can_merge_newlines_into_last_break = false;
            self.tokens.push(token);
            return;
        }
        if self.merge_into_last_comment(&token) || self.merge_into_last_space(&token) {
            return;
        }

        match token {
            Token::Break { .. } => {
                self.last_break_index = Some(self.tokens.len());
                self.can_merge_newlines_into_last_break = true;
            }
            Token::Open(_) | Token::PrinterControl(_) | Token::ContextualBreakingStart => {}
            _ => self.can_merge_newlines_into_last_break = false,
        }
        self.tokens.push(token);
    }

    fn merge_into_last_comment(&mut self, token: &Token<'a>) -> bool {
        let Token::Comment { comment, .. } = token else {
            return false;
        };
        let [
            ..,
            Token::Comment {
                comment: previous,
                was_end_of_line: false,
            },
            Token::Break {
                kind: BreakKind::Same | BreakKind::Continue | BreakKind::Contextual,
                newlines: NewlineBehavior::Soft { count: 1, .. },
                ..
            },
        ] = self.tokens.as_mut_slice()
        else {
            return false;
        };
        if !matches!(comment.kind, CommentKind::DocLine | CommentKind::Line)
            || previous.kind != comment.kind
        {
            return false;
        }
        previous.add_text(&comment.text);
        self.tokens.pop();
        self.last_break_index = self
            .tokens
            .iter()
            .rposition(|token| matches!(token, Token::Break { .. }));
        self.can_merge_newlines_into_last_break = false;
        true
    }

    fn merge_into_last_space(&mut self, token: &Token<'a>) -> bool {
        let &Token::Space { size, flexible } = token else {
            return false;
        };
        let Some(Token::Space {
            size: last_size,
            flexible: last_flexible,
        }) = self.tokens.last_mut()
        else {
            return false;
        };
        if !flexible && !*last_flexible {
            return false;
        }
        *last_size = (*last_size).max(size);
        *last_flexible = true;
        true
    }
}

const fn takes_space(token: &Token<'_>) -> bool {
    matches!(
        token,
        Token::Syntax(_)
            | Token::Break { .. }
            | Token::Space { .. }
            | Token::Comment { .. }
            | Token::Verbatim(_)
    )
}

fn would_merge(previous: &str, next: &str) -> bool {
    let is_word = |character: char| character == '_' || character.is_alphanumeric();
    previous.ends_with(is_word) && next.starts_with(is_word)
}

pub const fn is_escaped_break(token: &Token<'_>) -> bool {
    matches!(
        token,
        Token::Break {
            newlines: NewlineBehavior::Escaped,
            ..
        }
    )
}

fn merged_newlines(lhs: NewlineBehavior, rhs: NewlineBehavior) -> NewlineBehavior {
    use NewlineBehavior::{Elective, Escaped, Hard, Soft};
    match (lhs, rhs) {
        (Elective { .. }, _) => rhs,
        (_, Elective { .. }) => lhs,
        (Escaped, _) => rhs,
        (_, Escaped) => lhs,
        (
            Soft {
                count: lhs_count,
                discretionary: lhs_discretionary,
            },
            Soft {
                count: rhs_count,
                discretionary: rhs_discretionary,
            },
        ) => Soft {
            count: match (lhs_discretionary, rhs_discretionary) {
                (true, true) => lhs_count + rhs_count,
                (true, false) => lhs_count,
                (false, true) => rhs_count,
                (false, false) => lhs_count.max(rhs_count),
            },
            discretionary: lhs_discretionary || rhs_discretionary,
        },
        (Soft { count: soft, .. }, Hard { count: hard })
        | (Hard { count: hard }, Soft { count: soft, .. }) => Hard {
            count: soft.max(hard),
        },
        (Hard { count: lhs_count }, Hard { count: rhs_count }) => Hard {
            count: lhs_count + rhs_count,
        },
    }
}
