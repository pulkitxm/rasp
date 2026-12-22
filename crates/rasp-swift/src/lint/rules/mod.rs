mod accessibility_label_for_image;
mod accessibility_trait_for_button;
mod anonymous_argument_in_multiline_closure;
mod array_init;
mod async_without_await;
mod blanket_disable_command;
mod comma;
mod contains_over_filter_count;
mod contains_over_filter_is_empty;
mod contains_over_first_not_nil;
mod contains_over_range_nil_comparison;
mod direct_return;
mod discarded_notification_center_observer;
mod discouraged_assert;
mod discouraged_direct_init;
mod discouraged_none_name;
mod discouraged_object_literal;
mod discouraged_optional_boolean;
mod discouraged_optional_collection;
mod duplicate_conditions;
mod duplicate_enum_cases;
mod empty_collection_literal;
mod empty_count;
mod empty_string;
mod explicit_init;
mod fallthrough;
mod fatal_error_message;
mod first_where;
mod flatmap_over_map_reduce;
mod for_where;
mod force_cast;
mod force_try;
mod force_unwrapping;
mod identical_operands;
mod ids;
mod implicit_getter;
mod implicit_return;
mod implicitly_unwrapped_optional;
mod invalid_swiftlint_command;
mod is_disjoint;
mod joined_default_parameter;
mod last_where;
mod legacy_hashing;
mod legacy_multiple;
mod legacy_objc_type;
mod legacy_random;
mod legacy_swiftui_aspect_ratio;
mod legacy_uigraphics_function;
mod line_length;
mod no_fallthrough_only;
mod no_magic_numbers;
mod non_optional_string_data_conversion;
mod nslocalizedstring_key;
mod nslocalizedstring_require_bundle;
mod object_literal;
mod optional_enum_case_matching;
mod pattern_matching_keywords;
mod prefer_asset_symbols;
mod prefer_condition_list;
mod prefer_key_path;
mod prefer_self_in_static_references;
mod prefer_self_type_over_type_of_self;
mod prefer_type_checking;
mod prefer_zero_over_explicit_init;
mod private_swiftui_state;
mod reduce_boolean;
mod reduce_into;
mod redundant_nil_coalescing;
mod redundant_objc_attribute;
mod redundant_self;
mod redundant_type_annotation;
mod return_value_from_void_function;
mod self_binding;
mod shorthand_argument;
mod shorthand_optional_binding;
mod sorted_first_last;
mod static_operator;
mod static_over_final_class;
mod strict_fileprivate;
mod superfluous_disable_command;
mod toggle_bool;
mod trailing_whitespace;
mod unhandled_throwing_task;
mod unneeded_escaping;
mod unneeded_override;
mod unneeded_parentheses_in_closure_argument;
mod unneeded_throws_rethrows;
mod unowned_variable_capture;
mod untyped_error_in_catch;
mod unused_control_flow_label;
mod unused_enumerated;
mod unused_parameter;
mod variable_shadowing;
mod xctfail_message;
mod yoda_condition;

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
    accessibility_label_for_image::RULE,
    accessibility_trait_for_button::RULE,
    anonymous_argument_in_multiline_closure::RULE,
    array_init::RULE,
    async_without_await::RULE,
    blanket_disable_command::RULE,
    comma::RULE,
    contains_over_filter_count::RULE,
    contains_over_filter_is_empty::RULE,
    contains_over_first_not_nil::RULE,
    contains_over_range_nil_comparison::RULE,
    direct_return::RULE,
    discarded_notification_center_observer::RULE,
    discouraged_assert::RULE,
    discouraged_direct_init::RULE,
    discouraged_none_name::RULE,
    discouraged_object_literal::RULE,
    discouraged_optional_boolean::RULE,
    discouraged_optional_collection::RULE,
    duplicate_conditions::RULE,
    duplicate_enum_cases::RULE,
    empty_collection_literal::RULE,
    empty_count::RULE,
    empty_string::RULE,
    explicit_init::RULE,
    fallthrough::RULE,
    fatal_error_message::RULE,
    first_where::RULE,
    flatmap_over_map_reduce::RULE,
    for_where::RULE,
    force_cast::RULE,
    force_try::RULE,
    force_unwrapping::RULE,
    identical_operands::RULE,
    implicit_getter::RULE,
    implicit_return::RULE,
    implicitly_unwrapped_optional::RULE,
    invalid_swiftlint_command::RULE,
    is_disjoint::RULE,
    joined_default_parameter::RULE,
    last_where::RULE,
    legacy_hashing::RULE,
    legacy_multiple::RULE,
    legacy_objc_type::RULE,
    legacy_random::RULE,
    legacy_swiftui_aspect_ratio::RULE,
    legacy_uigraphics_function::RULE,
    line_length::RULE,
    no_fallthrough_only::RULE,
    no_magic_numbers::RULE,
    non_optional_string_data_conversion::RULE,
    nslocalizedstring_key::RULE,
    nslocalizedstring_require_bundle::RULE,
    object_literal::RULE,
    optional_enum_case_matching::RULE,
    pattern_matching_keywords::RULE,
    prefer_asset_symbols::RULE,
    prefer_condition_list::RULE,
    prefer_key_path::RULE,
    prefer_self_in_static_references::RULE,
    prefer_self_type_over_type_of_self::RULE,
    prefer_type_checking::RULE,
    prefer_zero_over_explicit_init::RULE,
    private_swiftui_state::RULE,
    reduce_boolean::RULE,
    reduce_into::RULE,
    redundant_nil_coalescing::RULE,
    redundant_objc_attribute::RULE,
    redundant_self::RULE,
    redundant_type_annotation::RULE,
    return_value_from_void_function::RULE,
    self_binding::RULE,
    shorthand_argument::RULE,
    shorthand_optional_binding::RULE,
    sorted_first_last::RULE,
    static_operator::RULE,
    static_over_final_class::RULE,
    strict_fileprivate::RULE,
    superfluous_disable_command::RULE,
    toggle_bool::RULE,
    trailing_whitespace::RULE,
    unhandled_throwing_task::RULE,
    unneeded_escaping::RULE,
    unneeded_override::RULE,
    unneeded_parentheses_in_closure_argument::RULE,
    unneeded_throws_rethrows::RULE,
    unowned_variable_capture::RULE,
    untyped_error_in_catch::RULE,
    unused_control_flow_label::RULE,
    unused_enumerated::RULE,
    unused_parameter::RULE,
    variable_shadowing::RULE,
    xctfail_message::RULE,
    yoda_condition::RULE,
];
