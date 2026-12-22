mod blanket_disable_command;
mod comma;
mod contains_over_first_not_nil;
mod discouraged_assert;
mod discouraged_direct_init;
mod duplicate_conditions;
mod duplicate_enum_cases;
mod empty_count;
mod fatal_error_message;
mod first_where;
mod for_where;
mod force_cast;
mod force_try;
mod force_unwrapping;
mod ids;
mod implicit_getter;
mod implicitly_unwrapped_optional;
mod invalid_swiftlint_command;
mod is_disjoint;
mod legacy_hashing;
mod legacy_random;
mod legacy_swiftui_aspect_ratio;
mod line_length;
mod no_fallthrough_only;
mod non_optional_string_data_conversion;
mod prefer_type_checking;
mod private_swiftui_state;
mod reduce_boolean;
mod redundant_objc_attribute;
mod static_over_final_class;
mod superfluous_disable_command;
mod trailing_whitespace;
mod unneeded_override;
mod unowned_variable_capture;
mod unused_control_flow_label;
mod unused_enumerated;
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

    pub const fn opt_in(self) -> Self {
        Self {
            is_default: false,
            ..self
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
    blanket_disable_command::RULE,
    comma::RULE,
    contains_over_first_not_nil::RULE,
    discouraged_assert::RULE,
    discouraged_direct_init::RULE,
    duplicate_conditions::RULE,
    duplicate_enum_cases::RULE,
    empty_count::RULE,
    fatal_error_message::RULE,
    first_where::RULE,
    for_where::RULE,
    force_cast::RULE,
    force_try::RULE,
    force_unwrapping::RULE,
    implicit_getter::RULE,
    implicitly_unwrapped_optional::RULE,
    invalid_swiftlint_command::RULE,
    is_disjoint::RULE,
    legacy_hashing::RULE,
    legacy_random::RULE,
    legacy_swiftui_aspect_ratio::RULE,
    line_length::RULE,
    no_fallthrough_only::RULE,
    non_optional_string_data_conversion::RULE,
    prefer_type_checking::RULE,
    private_swiftui_state::RULE,
    reduce_boolean::RULE,
    redundant_objc_attribute::RULE,
    static_over_final_class::RULE,
    superfluous_disable_command::RULE,
    trailing_whitespace::RULE,
    unneeded_override::RULE,
    unowned_variable_capture::RULE,
    unused_control_flow_label::RULE,
    unused_enumerated::RULE,
    xctfail_message::RULE,
];
