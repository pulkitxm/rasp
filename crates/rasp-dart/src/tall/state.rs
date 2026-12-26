#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct State {
    pub value: u8,
    pub cost: u8,
}

const fn state(value: u8, cost: u8) -> State {
    State { value, cost }
}

pub(super) const UNSPLIT: State = state(0, 0);
pub(super) const SPLIT: State = state(255, 1);

pub(super) const ASSIGN_BLOCK_OR_HEADLINE_RIGHT: State = state(1, 0);
pub(super) const ASSIGN_BLOCK_LEFT: State = state(2, 1);

pub(super) const OLD_ASSIGN_BLOCK_LEFT: State = state(1, 1);
pub(super) const OLD_ASSIGN_BLOCK_RIGHT: State = state(2, 0);
pub(super) const OLD_ASSIGN_AT_OPERATOR: State = state(3, 1);

pub(super) const CASE_BLOCK_BODY: State = state(1, 0);
pub(super) const CASE_BEFORE_BODY: State = state(2, 1);
pub(super) const CASE_BEFORE_WHEN_AND_BODY: State = state(3, 1);

pub(super) const CHAIN_BLOCK_TRAILING_CALL: State = state(1, 0);
pub(super) const CHAIN_AFTER_PROPERTIES: State = state(2, 1);

pub(super) const CLAUSE_BETWEEN: State = state(1, 1);

pub(super) const CONSTRUCTOR_BEFORE_INITIALIZERS: State = state(1, 1);
pub(super) const CONSTRUCTOR_BETWEEN_INITIALIZERS: State = state(2, 2);

pub(super) const IF_CASE_BEFORE_WHEN: State = state(1, 1);
pub(super) const IF_CASE_BEFORE_CASE: State = state(2, 1);
pub(super) const IF_CASE_BEFORE_BOTH: State = state(3, 1);

pub(super) const LIST_ELEMENT_COMMA: State = state(1, 0);

pub(super) const TYPE_BEFORE_CLAUSES: State = state(1, 1);
pub(super) const TYPE_INLINE_CLAUSES: State = state(2, 1);
pub(super) const TYPE_BETWEEN_CLAUSES: State = state(3, 1);

pub(super) const BOUND_INSIDE: State = state(1, 1);
pub(super) const BOUND_BEFORE_EXTENDS: State = state(2, 1);

pub(super) const TYPE_TEST_BLOCK_EXPRESSION: State = state(1, 1);

pub(super) const VARIABLE_BETWEEN: State = state(1, 1);
pub(super) const VARIABLE_AFTER_TYPE: State = state(2, 2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shapes(u8);

impl Shapes {
    pub const ALL: Self = Self(15);
    pub const INLINE: Self = Self(1);
    pub const BLOCK: Self = Self(2);
    pub const INLINE_OR_BLOCK: Self = Self(3);
    pub const BLOCK_OR_HEADLINE: Self = Self(6);
    pub const INLINE_OR_OTHER: Self = Self(9);

    pub fn any_if(condition: bool) -> Self {
        if condition { Self::ALL } else { Self::INLINE }
    }

    pub fn contains(self, shape: Shape) -> bool {
        self.0 & (1 << shape as u8) != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    Inline,
    Block,
    Headline,
    Other,
}

impl Shape {
    pub fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Inline, _) => other,
            (_, Self::Inline) => self,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShapeMode {
    Merge,
    Block,
    BeforeHeadline,
    AfterHeadline,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Indent {
    None,
    Assignment,
    Block,
    Cascade,
    ControlFlowClause,
    Expression,
    Grouping,
    Infix,
    Initializer,
    InitializerWithOptionalParameter,
}

impl Indent {
    pub fn spaces(self) -> u32 {
        match self {
            Self::None | Self::Grouping => 0,
            Self::Block | Self::Cascade | Self::Initializer => 2,
            Self::InitializerWithOptionalParameter => 3,
            Self::Assignment | Self::ControlFlowClause | Self::Expression | Self::Infix => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Whitespace {
    None,
    Space,
    Newline,
    BlankLine,
}

impl Whitespace {
    pub fn has_newline(self) -> bool {
        matches!(self, Self::Newline | Self::BlankLine)
    }
}
