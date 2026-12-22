use super::location::SourceLocations;
use crate::syntax::Syntax;

#[derive(Clone, Debug)]
pub struct RuleMask;

impl RuleMask {
    pub fn new(_node: Syntax<'_>, _locations: &SourceLocations) -> Self {
        todo!()
    }

    pub fn is_disabled(&self, _rule: &str, _line: usize) -> bool {
        todo!()
    }
}
