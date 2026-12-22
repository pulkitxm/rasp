use super::cursor::TriviaLexingMode;
use super::regex::RegexLiteralLexemes;
use crate::arena::Arena;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringLiteralKind {
    SingleLine,
    MultiLine,
    SingleQuote,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State<'a> {
    Normal,
    PreferRegexOverBinaryOperator,
    AfterRawStringDelimiter {
        delimiter_length: usize,
    },
    InStringLiteral {
        kind: StringLiteralKind,
        delimiter_length: usize,
    },
    AfterStringLiteral {
        kind: StringLiteralKind,
        is_raw_string: bool,
    },
    AfterClosingStringQuote,
    InStringInterpolationStart {
        kind: StringLiteralKind,
    },
    InStringInterpolation {
        kind: StringLiteralKind,
        paren_count: usize,
    },
    InRegexLiteral {
        index: u8,
        lexemes: &'a RegexLiteralLexemes,
    },
}

impl State<'_> {
    pub(super) const fn leading_trivia_lexing_mode(self) -> Option<TriviaLexingMode> {
        match self {
            Self::Normal
            | Self::PreferRegexOverBinaryOperator
            | Self::InStringInterpolation {
                kind: StringLiteralKind::MultiLine,
                ..
            } => Some(TriviaLexingMode::Normal),
            Self::InStringInterpolation { .. } => Some(TriviaLexingMode::NoNewlines),
            _ => None,
        }
    }

    pub(super) const fn trailing_trivia_lexing_mode(self) -> Option<TriviaLexingMode> {
        match self {
            Self::Normal
            | Self::PreferRegexOverBinaryOperator
            | Self::InStringInterpolation { .. } => Some(TriviaLexingMode::NoNewlines),
            _ => None,
        }
    }

    pub(super) const fn should_pop_when_reaching_newline_in_trailing_trivia(self) -> bool {
        matches!(
            self,
            Self::InStringLiteral {
                kind: StringLiteralKind::SingleLine | StringLiteralKind::SingleQuote,
                ..
            }
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub enum StateTransition<'a> {
    Push(State<'a>),
    PushRegexLexemes {
        index: u8,
        lexemes: RegexLiteralLexemes,
    },
    Replace(State<'a>),
    Pop,
}

#[derive(Clone, Copy, Debug)]
struct StateEntry<'a> {
    state: State<'a>,
    below: StateStack<'a>,
    depth: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StateStack<'a> {
    top: Option<&'a StateEntry<'a>>,
}

impl<'a> StateStack<'a> {
    pub fn current_state(self) -> State<'a> {
        self.top.map_or(State::Normal, |entry| entry.state)
    }

    fn depth(self) -> usize {
        self.top.map_or(0, |entry| entry.depth)
    }

    fn below(self) -> Self {
        self.top.map_or(self, |entry| entry.below)
    }

    fn pushing(self, state: State<'a>, arena: &'a Arena) -> Self {
        Self {
            top: Some(arena.alloc(StateEntry {
                state,
                below: self,
                depth: self.depth() + 1,
            })),
        }
    }

    pub fn perform(&mut self, transition: StateTransition<'a>, arena: &'a Arena) {
        *self = match transition {
            StateTransition::Push(state) => self.pushing(state, arena),
            StateTransition::PushRegexLexemes { index, lexemes } => {
                let lexemes = arena.alloc(lexemes);
                self.pushing(State::InRegexLiteral { index, lexemes }, arena)
            }
            StateTransition::Replace(state) => self.below().pushing(state, arena),
            StateTransition::Pop => self.below(),
        };
    }

    pub fn has_progressed(self, other: Self) -> bool {
        self.depth() != other.depth() || self.current_state() != other.current_state()
    }
}
