use super::tree::Tree;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Insertion {
    BeforeStart,
    AfterEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Replacement {
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
    pub insertion: Insertion,
    pub precedence: usize,
    pub start: usize,
    pub end: usize,
    pub text: &'static str,
}

pub(super) struct Edit {
    at: usize,
    width: usize,
    insertion: Insertion,
    depth: usize,
    text: &'static str,
}

impl Edit {
    pub(super) const fn head(at: usize, width: usize, text: &'static str, depth: usize) -> Self {
        Self {
            at,
            width,
            insertion: Insertion::AfterEnd,
            depth,
            text,
        }
    }

    pub(super) const fn tail(at: usize, width: usize, text: &'static str, depth: usize) -> Self {
        Self {
            at,
            width,
            insertion: Insertion::BeforeStart,
            depth,
            text,
        }
    }

    pub(super) fn quote((start, stop): (usize, usize), depth: usize) -> Vec<Self> {
        vec![
            Self::head(start, 0, "\"", depth),
            Self::tail(stop, 0, "\"", depth),
        ]
    }

    pub(super) fn place(&self, tree: &Tree<'_>, returns: Option<usize>) -> Replacement {
        let at = self.at - usize::from(returns == Some(self.at));
        let (line, column) = tree.position(at);
        let width = self.width;
        let replaced = match self.insertion {
            Insertion::AfterEnd => (at, at + width),
            Insertion::BeforeStart => (at - width, at),
        };
        let columns = tree.text(replaced).chars().count();
        let (column, end_column) = match self.insertion {
            Insertion::AfterEnd => (column, column + columns),
            Insertion::BeforeStart => (column.saturating_sub(columns), column),
        };
        let escapes = if width == 0 && tree.in_backquotes(at) {
            tree.escapes_before(at)
        } else {
            0
        };
        let (start, end) = (replaced.0 - escapes, replaced.1 - escapes);
        Replacement {
            line,
            column,
            end_line: line,
            end_column,
            insertion: self.insertion,
            precedence: self.depth,
            start,
            end,
            text: self.text,
        }
    }
}
