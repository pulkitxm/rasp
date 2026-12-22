use std::borrow::Cow;
use std::cell::Cell;
use std::fmt;

use memchr::memchr_iter;

use crate::syntax::span::{BytePos, Span};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Edition {
    Edition2015,
    Edition2018,
    Edition2021,
    Edition2024,
}

thread_local! {
    static EDITION: Cell<Edition> = const { Cell::new(Edition::Edition2015) };
}

pub(crate) fn current_edition() -> Edition {
    EDITION.get()
}

pub(crate) fn set_edition(edition: Edition) {
    EDITION.set(edition);
}

#[derive(Clone, Debug)]
pub(crate) struct Diag {
    pub(crate) span: Span,
    pub(crate) message: Cow<'static, str>,
}

impl Diag {
    pub(crate) fn new(span: Span, message: impl Into<Cow<'static, str>>) -> Box<Self> {
        Box::new(Self {
            span,
            message: message.into(),
        })
    }
}

pub(crate) type PResult<T> = Result<T, Box<Diag>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LineAndColumn {
    pub(crate) line: usize,
    pub(crate) column: usize,
}

impl fmt::Display for LineAndColumn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

pub(crate) struct ParseSess {
    source: String,
    line_starts: Vec<u32>,
}

impl ParseSess {
    pub(crate) fn new(text: &str) -> Self {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let source = if text.contains("\r\n") {
            text.replace("\r\n", "\n")
        } else {
            text.to_owned()
        };
        let line_starts = std::iter::once(0)
            .chain(memchr_iter(b'\n', source.as_bytes()).map(|index| index as u32 + 1))
            .collect();
        Self {
            source,
            line_starts,
        }
    }

    pub(crate) fn source(&self) -> &str {
        &self.source
    }

    pub(crate) fn snippet(&self, span: Span) -> Option<&str> {
        self.source.get(span.lo().to_usize()..span.hi().to_usize())
    }

    pub(crate) fn line(&self, pos: BytePos) -> usize {
        self.line_starts.partition_point(|start| *start <= pos.0)
    }

    pub(crate) fn line_text(&self, line: usize) -> &str {
        let start = line
            .checked_sub(1)
            .and_then(|index| self.line_starts.get(index));
        start
            .and_then(|start| self.source.get(*start as usize..))
            .and_then(|rest| rest.split('\n').next())
            .unwrap_or_default()
    }

    pub(crate) fn line_and_column(&self, pos: BytePos) -> LineAndColumn {
        let line = self.line(pos);
        let start = line
            .checked_sub(1)
            .and_then(|index| self.line_starts.get(index))
            .copied()
            .unwrap_or_default();
        let column = self
            .snippet(Span::new(BytePos(start), pos))
            .map_or(0, |before| before.chars().count());
        LineAndColumn {
            line,
            column: column + 1,
        }
    }
}
