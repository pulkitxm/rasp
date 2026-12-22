mod block_based_kvo;
mod comma;
mod discouraged_direct_init;
mod duplicate_conditions;
mod duplicate_enum_cases;
mod ids;
mod is_disjoint;
mod legacy_hashing;
mod legacy_random;
mod legacy_swiftui_aspect_ratio;
mod line_length;
mod notification_center_detachment;
mod nsobject_prefer_isequal;
mod prefer_type_checking;
mod private_unit_test;
mod reduce_boolean;
mod redundant_objc_attribute;
mod redundant_sendable;
mod trailing_whitespace;
mod unneeded_override;
mod unused_control_flow_label;
mod unused_enumerated;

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
    block_based_kvo::RULE,
    comma::RULE,
    discouraged_direct_init::RULE,
    duplicate_conditions::RULE,
    duplicate_enum_cases::RULE,
    is_disjoint::RULE,
    legacy_hashing::RULE,
    legacy_random::RULE,
    legacy_swiftui_aspect_ratio::RULE,
    line_length::RULE,
    notification_center_detachment::RULE,
    nsobject_prefer_isequal::RULE,
    prefer_type_checking::RULE,
    private_unit_test::RULE,
    reduce_boolean::RULE,
    redundant_objc_attribute::RULE,
    redundant_sendable::RULE,
    trailing_whitespace::RULE,
    unneeded_override::RULE,
    unused_control_flow_label::RULE,
    unused_enumerated::RULE,
];
