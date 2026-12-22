use std::cell::Cell;

use super::config::Configuration;
use super::location::SourceLocations;
use super::mask::RuleMask;
use crate::arena::Arena;
use crate::syntax::Syntax;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnyTestImportState {
    NotDetermined,
    ImportsATestLibrary,
    DoesNotImportATestLibrary,
}

#[derive(Debug)]
pub struct Context<'a> {
    pub arena: &'a Arena,
    pub config: &'a Configuration,
    pub imports_any_test_library: Cell<AnyTestImportState>,
    pub locations: SourceLocations,
    pub mask: RuleMask,
}

impl<'a> Context<'a> {
    pub fn new(
        arena: &'a Arena,
        config: &'a Configuration,
        source: &str,
        source_file: Syntax<'a>,
    ) -> Self {
        let locations = SourceLocations::new(source);
        let mask = RuleMask::new(source_file, &locations);
        Self {
            arena,
            config,
            imports_any_test_library: Cell::new(AnyTestImportState::NotDetermined),
            locations,
            mask,
        }
    }

    pub fn should_format(&self, rule: &str, node: Syntax<'a>) -> bool {
        let line = self.locations.line(node.start_position());
        !self.mask.is_disabled(rule, line) && self.config.rules.get(rule) == Some(&true)
    }
}
