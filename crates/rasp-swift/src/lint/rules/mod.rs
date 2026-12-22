mod comma;
mod duplicate_imports;
mod empty_enum_arguments;
mod empty_parameters;
mod empty_parentheses_with_trailing_closure;
mod ids;
mod implicit_optional_initialization;
mod legacy_cggeometry_functions;
mod legacy_constant;
mod legacy_constructor;
mod legacy_nsgeometry_functions;
mod line_length;
mod private_over_fileprivate;
mod redundant_discardable_let;
mod redundant_void_return;
mod syntactic_sugar;
mod trailing_whitespace;
mod unneeded_break_in_switch;
mod unneeded_synthesized_initializer;
mod unused_closure_parameter;
mod void_return;

use super::file::File;
use super::options::{Options, Severity};
use super::report::Report;

pub use ids::RULE_IDS;

pub const SUPERFLUOUS_DISABLE_COMMAND: &str = "superfluous_disable_command";

pub type Check = fn(&File<'_>, &Options, &mut Report<'_, '_>);

pub struct Rule {
    pub id: &'static str,
    pub aliases: &'static [&'static str],
    pub severity: Severity,
    pub is_default: bool,
    pub check: Check,
}

impl Rule {
    pub const fn warning(id: &'static str, check: Check) -> Self {
        Self {
            id,
            aliases: &[],
            severity: Severity::Warning,
            is_default: true,
            check,
        }
    }

    pub const fn error(id: &'static str, check: Check) -> Self {
        Self {
            severity: Severity::Error,
            ..Self::warning(id, check)
        }
    }

    pub const fn with_aliases(self, aliases: &'static [&'static str]) -> Self {
        Self { aliases, ..self }
    }

    pub fn identifiers(&self) -> Vec<&'static str> {
        std::iter::once(self.id)
            .chain(self.aliases.iter().copied())
            .collect()
    }

    pub fn is_named(&self, name: &str) -> bool {
        self.id == name || self.aliases.contains(&name)
    }
}

pub static RULES: &[Rule] = &[
    comma::RULE,
    duplicate_imports::RULE,
    empty_enum_arguments::RULE,
    empty_parameters::RULE,
    empty_parentheses_with_trailing_closure::RULE,
    implicit_optional_initialization::RULE,
    legacy_cggeometry_functions::RULE,
    legacy_constant::RULE,
    legacy_constructor::RULE,
    legacy_nsgeometry_functions::RULE,
    line_length::RULE,
    private_over_fileprivate::RULE,
    redundant_discardable_let::RULE,
    redundant_void_return::RULE,
    syntactic_sugar::RULE,
    trailing_whitespace::RULE,
    unneeded_break_in_switch::RULE,
    unneeded_synthesized_initializer::RULE,
    unused_closure_parameter::RULE,
    void_return::RULE,
];
