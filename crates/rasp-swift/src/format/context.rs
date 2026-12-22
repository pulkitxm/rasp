use super::config::Configuration;
use super::location::SourceLocations;
use super::mask::RuleMask;
use super::rules::{DoNotUseSemicolons, FormatRule, NoParensAroundConditions};
use crate::arena::Arena;
use crate::syntax::Syntax;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repair {
    KeepSemicolons,
    KeepParentheses,
    IndentInterpolations,
}

impl Repair {
    pub const ALL: [Self; 3] = [
        Self::KeepSemicolons,
        Self::KeepParentheses,
        Self::IndentInterpolations,
    ];

    fn disables(self, rule: &str) -> bool {
        match self {
            Self::KeepSemicolons => rule == DoNotUseSemicolons::NAME,
            Self::KeepParentheses => rule == NoParensAroundConditions::NAME,
            Self::IndentInterpolations => false,
        }
    }
}

#[derive(Debug)]
pub struct Context<'a> {
    pub arena: &'a Arena,
    pub config: &'a Configuration,
    pub locations: SourceLocations,
    pub mask: RuleMask,
    pub repair: Option<Repair>,
}

impl<'a> Context<'a> {
    pub fn new(
        arena: &'a Arena,
        config: &'a Configuration,
        source: &str,
        source_file: Syntax<'a>,
        repair: Option<Repair>,
    ) -> Self {
        let locations = SourceLocations::new(source);
        let mask = RuleMask::new(source_file, source);
        Self {
            arena,
            config,
            locations,
            mask,
            repair,
        }
    }

    pub fn should_format(&self, rule: &str, node: Syntax<'a>) -> bool {
        self.config.rules.get(rule) == Some(&true)
            && !self.repair.is_some_and(|repair| repair.disables(rule))
            && !self.mask.is_disabled(rule, node.start_position())
    }
}
