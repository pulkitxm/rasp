use super::comment::Comment;
use super::verbatim::Verbatim;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupBreakStyle {
    Consistent,
    Inconsistent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenBreakKind {
    Block,
    Continuation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakKind {
    Open(OpenBreakKind),
    Close { must_break: bool },
    Continue,
    Same,
    Reset,
    Contextual,
}

impl BreakKind {
    pub const OPEN: Self = Self::Open(OpenBreakKind::Block);
    pub const CLOSE: Self = Self::Close { must_break: true };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewlineBehavior {
    Elective { ignores_discretionary: bool },
    Soft { count: usize, discretionary: bool },
    Hard { count: usize },
    Escaped,
}

impl NewlineBehavior {
    pub const ELECTIVE: Self = Self::Elective {
        ignores_discretionary: false,
    };
    pub const SOFT: Self = Self::Soft {
        count: 1,
        discretionary: false,
    };
    pub const HARD: Self = Self::Hard { count: 1 };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrinterControlKind {
    DisableBreaking { allow_discretionary: bool },
    EnableBreaking,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token<'a> {
    Syntax(&'a str),
    Open(GroupBreakStyle),
    Close,
    Break {
        kind: BreakKind,
        size: usize,
        newlines: NewlineBehavior,
    },
    Space {
        size: usize,
        flexible: bool,
    },
    Comment {
        comment: Comment,
        was_end_of_line: bool,
    },
    Verbatim(Verbatim),
    PrinterControl(PrinterControlKind),
    CommaDelimitedRegionStart,
    CommaDelimitedRegionEnd {
        is_collection: bool,
        has_trailing_comma: bool,
        is_single_element: bool,
    },
    ContextualBreakingStart,
    ContextualBreakingEnd,
    EnableFormatting(Option<usize>),
    DisableFormatting(usize),
}

impl Token<'_> {
    pub const OPEN: Self = Self::Open(GroupBreakStyle::Inconsistent);
    pub const SPACE: Self = Self::Space {
        size: 1,
        flexible: false,
    };
    pub const BREAK: Self = Self::brk(BreakKind::Continue, 1);

    pub const fn space(size: usize) -> Self {
        Self::Space {
            size,
            flexible: false,
        }
    }

    pub const fn brk(kind: BreakKind, size: usize) -> Self {
        Self::Break {
            kind,
            size,
            newlines: NewlineBehavior::ELECTIVE,
        }
    }

    pub const fn break_newlines(kind: BreakKind, newlines: NewlineBehavior) -> Self {
        Self::Break {
            kind,
            size: 1,
            newlines,
        }
    }
}
