/*! Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`. */

use std::borrow::Cow;
use std::cell::Cell;

pub(crate) use crate::config::options::Edition;
use crate::syntax::span::Span;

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
    #[expect(
        clippy::unnecessary_box_returns,
        reason = "a small error keeps every `Result` small"
    )]
    pub(crate) fn new(span: Span, message: impl Into<Cow<'static, str>>) -> Box<Self> {
        Box::new(Self {
            span,
            message: message.into(),
        })
    }
}

pub(crate) type PResult<T> = Result<T, Box<Diag>>;
