use super::state::ParserState;
use crate::{
    error::Error,
    tokenizer::{TokenWithSpan, TokenizerState},
};
use rustc_hash::FxHashMap;
use std::{
    hash::{Hash, Hasher},
    panic::Location,
};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Attempt<'a> {
    site: &'static Location<'static>,
    argument: u32,
    pub(super) tokenizer: TokenizerState<'a>,
    pub(super) cached_token: Option<TokenWithSpan<'a>>,
    state: ParserState,
    pub(super) sass_pending_indents: u32,
}

pub(super) struct StartedAttempt<'a> {
    pub(super) attempt: Attempt<'a>,
    pub(super) comments_count: usize,
    pub(super) recoverable_errors_count: usize,
}

impl<'a> Attempt<'a> {
    pub(super) fn new(
        site: &'static Location<'static>,
        argument: u32,
        tokenizer: TokenizerState<'a>,
        cached_token: Option<TokenWithSpan<'a>>,
        state: ParserState,
        sass_pending_indents: u32,
    ) -> Self {
        Self { site, argument, tokenizer, cached_token, state, sass_pending_indents }
    }
}

impl Hash for Attempt<'_> {
    fn hash<H: Hasher>(&self, hasher: &mut H) {
        hasher.write_u32(self.tokenizer.offset());
        hasher.write_u32(self.site.line());
        hasher.write_u32(self.site.column());
    }
}

pub(super) type FailedAttempts<'a> = FxHashMap<Attempt<'a>, Error>;

#[cfg(test)]
mod tests;
