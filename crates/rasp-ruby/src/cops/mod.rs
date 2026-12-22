mod bundler;
mod gemspec;
mod layout;
pub mod lint;
mod metrics;
mod migration;
mod names;
mod naming;
mod security;
pub(crate) mod shared;
mod style;

use crate::cop::CopDef;
use crate::directive::Registry;

#[derive(Clone, Copy, Debug)]
pub struct AllCops;

impl Registry for AllCops {
    fn names(&self) -> &[&'static str] {
        names::NAMES
    }
}

pub fn ported() -> impl Iterator<Item = &'static CopDef> {
    [
        bundler::COPS,
        gemspec::COPS,
        layout::COPS,
        lint::COPS,
        metrics::COPS,
        migration::COPS,
        naming::COPS,
        security::COPS,
        style::COPS,
    ]
    .into_iter()
    .flatten()
    .copied()
    .filter(|cop| cop.ported)
}

#[must_use]
pub fn names() -> &'static [&'static str] {
    names::NAMES
}

pub fn unported() -> impl Iterator<Item = &'static str> {
    names::NAMES
        .iter()
        .copied()
        .filter(|name| !ported().any(|cop| cop.name == *name))
}
