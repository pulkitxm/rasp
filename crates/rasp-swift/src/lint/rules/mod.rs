mod class_delegate_protocol;
mod comma;
mod compiler_protocol_init;
mod computed_accessors_order;
mod deployment_target;
mod duplicated_key_in_dictionary_literal;
mod for_where;
mod force_cast;
mod force_try;
mod ids;
mod implicit_getter;
mod line_length;
mod multiple_closures_with_trailing_closure;
mod no_fallthrough_only;
mod non_optional_string_data_conversion;
mod optional_data_string_conversion;
mod protocol_property_accessors_order;
mod redundant_string_enum_value;
mod shorthand_operator;
mod static_over_final_class;
mod trailing_whitespace;
mod unused_optional_binding;
mod unused_setter_value;
mod xctfail_message;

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
    class_delegate_protocol::RULE,
    comma::RULE,
    compiler_protocol_init::RULE,
    computed_accessors_order::RULE,
    deployment_target::RULE,
    duplicated_key_in_dictionary_literal::RULE,
    for_where::RULE,
    force_cast::RULE,
    force_try::RULE,
    implicit_getter::RULE,
    line_length::RULE,
    multiple_closures_with_trailing_closure::RULE,
    no_fallthrough_only::RULE,
    non_optional_string_data_conversion::RULE,
    optional_data_string_conversion::RULE,
    protocol_property_accessors_order::RULE,
    redundant_string_enum_value::RULE,
    shorthand_operator::RULE,
    static_over_final_class::RULE,
    trailing_whitespace::RULE,
    unused_optional_binding::RULE,
    unused_setter_value::RULE,
    xctfail_message::RULE,
];
