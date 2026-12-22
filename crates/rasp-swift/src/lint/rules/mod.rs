mod comma;
mod cyclomatic_complexity;
mod file_length;
mod function_body_length;
mod function_name_whitespace;
mod function_parameter_count;
mod generic_type_name;
mod identifier_name;
mod ids;
mod inclusive_language;
mod large_tuple;
mod line_length;
mod mark;
mod nesting;
mod orphaned_doc_comment;
mod todo;
mod trailing_whitespace;
mod type_body_length;
mod type_name;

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
    cyclomatic_complexity::RULE,
    file_length::RULE,
    function_body_length::RULE,
    function_name_whitespace::RULE,
    function_parameter_count::RULE,
    generic_type_name::RULE,
    identifier_name::RULE,
    inclusive_language::RULE,
    large_tuple::RULE,
    line_length::RULE,
    mark::RULE,
    nesting::RULE,
    orphaned_doc_comment::RULE,
    todo::RULE,
    trailing_whitespace::RULE,
    type_body_length::RULE,
    type_name::RULE,
];
