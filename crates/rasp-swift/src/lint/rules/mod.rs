mod attribute_name_spacing;
mod closing_brace;
mod closure_parameter_position;
mod colon;
mod comma;
mod comment_spacing;
mod control_statement;
mod ids;
mod invisible_character;
mod leading_whitespace;
mod line_length;
mod no_space_in_method_call;
mod opening_brace;
mod return_arrow_whitespace;
mod statement_position;
mod switch_case_alignment;
mod trailing_comma;
mod trailing_newline;
mod trailing_semicolon;
mod trailing_whitespace;
mod vertical_parameter_alignment;
mod vertical_whitespace;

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
    attribute_name_spacing::RULE,
    closing_brace::RULE,
    closure_parameter_position::RULE,
    colon::RULE,
    comma::RULE,
    comment_spacing::RULE,
    control_statement::RULE,
    invisible_character::RULE,
    leading_whitespace::RULE,
    line_length::RULE,
    no_space_in_method_call::RULE,
    opening_brace::RULE,
    return_arrow_whitespace::RULE,
    statement_position::RULE,
    switch_case_alignment::RULE,
    trailing_comma::RULE,
    trailing_newline::RULE,
    trailing_semicolon::RULE,
    trailing_whitespace::RULE,
    vertical_parameter_alignment::RULE,
    vertical_whitespace::RULE,
];
