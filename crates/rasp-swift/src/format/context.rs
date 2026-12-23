use super::config::Configuration;
use super::mask::RuleMask;
use super::rules::{DoNotUseSemicolons, FormatRule, NoParensAroundConditions};
use crate::arena::Arena;
use crate::location::SourceLocations;
use crate::syntax::Syntax;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repair {
    KeepSemicolons,
    KeepParentheses,
    IndentInterpolations,
    KeepRanges,
}

impl Repair {
    pub const ALL: [Self; 4] = [
        Self::KeepSemicolons,
        Self::KeepParentheses,
        Self::IndentInterpolations,
        Self::KeepRanges,
    ];

    pub fn attempts() -> impl Iterator<Item = &'static [Self]> {
        Self::ALL
            .iter()
            .map(std::slice::from_ref)
            .chain([Self::ALL.as_slice()])
    }

    fn disables(self, rule: &str) -> bool {
        match self {
            Self::KeepSemicolons => rule == DoNotUseSemicolons::NAME,
            Self::KeepParentheses => rule == NoParensAroundConditions::NAME,
            Self::IndentInterpolations | Self::KeepRanges => false,
        }
    }
}

#[derive(Debug)]
pub struct Context<'a> {
    pub arena: &'a Arena,
    pub config: &'a Configuration,
    pub locations: SourceLocations,
    pub mask: RuleMask,
    pub repairs: &'static [Repair],
}

impl<'a> Context<'a> {
    pub fn new(
        arena: &'a Arena,
        config: &'a Configuration,
        source: &str,
        source_file: Syntax<'a>,
        repairs: &'static [Repair],
    ) -> Self {
        let locations = SourceLocations::new(source);
        let mask = RuleMask::new(source_file, source);
        Self {
            arena,
            config,
            locations,
            mask,
            repairs,
        }
    }

    pub fn is_enabled(&self, rule: &str) -> bool {
        self.config.rules.get(rule) == Some(&true)
            && !self.repairs.iter().any(|repair| repair.disables(rule))
    }

    pub fn is_ignored(&self, rule: &str, node: Syntax<'a>) -> bool {
        !self.mask.is_empty() && self.mask.is_disabled(rule, node.start_position())
    }
}
