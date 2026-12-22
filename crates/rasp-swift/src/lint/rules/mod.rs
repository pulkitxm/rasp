mod balanced_xctest_lifecycle;
mod blanket_disable_command;
mod closure_body_length;
mod comma;
mod contains_over_filter_count;
mod contains_over_filter_is_empty;
mod contains_over_first_not_nil;
mod contains_over_range_nil_comparison;
mod convenience_type;
mod discouraged_assert;
mod discouraged_default_parameter;
mod discouraged_direct_init;
mod duplicate_conditions;
mod duplicate_enum_cases;
mod empty_collection_literal;
mod empty_count;
mod empty_string;
mod empty_xctest_method;
mod enum_case_associated_values_count;
mod explicit_acl;
mod explicit_enum_raw_value;
mod explicit_top_level_acl;
mod explicit_type_interface;
mod extension_access_modifier;
mod fatal_error_message;
mod file_name;
mod file_name_no_space;
mod file_types_order;
mod final_test_case;
mod first_where;
mod flatmap_over_map_reduce;
mod for_where;
mod force_cast;
mod force_try;
mod force_unwrapping;
mod function_default_parameter_at_end;
mod ibinspectable_in_extension;
mod ids;
mod implicit_getter;
mod implicitly_unwrapped_optional;
mod incompatible_concurrency_annotation;
mod invalid_swiftlint_command;
mod is_disjoint;
mod last_where;
mod legacy_hashing;
mod legacy_random;
mod legacy_swiftui_aspect_ratio;
mod line_length;
mod lower_acl_than_parent;
mod missing_docs;
mod modifier_order;
mod nimble_operator;
mod no_extension_access_modifier;
mod no_fallthrough_only;
mod no_grouping_extension;
mod non_optional_string_data_conversion;
mod non_overridable_class_declaration;
mod one_declaration_per_file;
mod overridden_super_call;
mod override_in_extension;
mod prefer_nimble;
mod prefer_type_checking;
mod prefixed_toplevel_constant;
mod private_action;
mod private_outlet;
mod private_subject;
mod private_swiftui_state;
mod prohibited_interface_builder;
mod prohibited_super_call;
mod quick_discouraged_call;
mod quick_discouraged_focused_test;
mod quick_discouraged_pending_test;
mod raw_value_for_camel_cased_codable_enum;
mod reduce_boolean;
mod redundant_final;
mod redundant_nil_coalescing;
mod redundant_objc_attribute;
mod required_deinit;
mod required_enum_case;
mod shorthand_optional_binding;
mod single_test_class;
mod sorted_first_last;
mod static_operator;
mod static_over_final_class;
mod strict_fileprivate;
mod strong_iboutlet;
mod superfluous_disable_command;
mod test_case_accessibility;
mod trailing_whitespace;
mod type_contents_order;
mod unavailable_function;
mod unneeded_override;
mod unowned_variable_capture;
mod untyped_error_in_catch;
mod unused_control_flow_label;
mod unused_enumerated;
mod weak_delegate;
mod xct_specific_matcher;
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
    balanced_xctest_lifecycle::RULE,
    blanket_disable_command::RULE,
    closure_body_length::RULE,
    comma::RULE,
    contains_over_filter_count::RULE,
    contains_over_filter_is_empty::RULE,
    contains_over_first_not_nil::RULE,
    contains_over_range_nil_comparison::RULE,
    convenience_type::RULE,
    discouraged_assert::RULE,
    discouraged_default_parameter::RULE,
    discouraged_direct_init::RULE,
    duplicate_conditions::RULE,
    duplicate_enum_cases::RULE,
    empty_collection_literal::RULE,
    empty_count::RULE,
    empty_string::RULE,
    empty_xctest_method::RULE,
    enum_case_associated_values_count::RULE,
    explicit_acl::RULE,
    explicit_enum_raw_value::RULE,
    explicit_top_level_acl::RULE,
    explicit_type_interface::RULE,
    extension_access_modifier::RULE,
    fatal_error_message::RULE,
    file_name::RULE,
    file_name_no_space::RULE,
    file_types_order::RULE,
    final_test_case::RULE,
    first_where::RULE,
    flatmap_over_map_reduce::RULE,
    for_where::RULE,
    force_cast::RULE,
    force_try::RULE,
    force_unwrapping::RULE,
    function_default_parameter_at_end::RULE,
    ibinspectable_in_extension::RULE,
    implicit_getter::RULE,
    implicitly_unwrapped_optional::RULE,
    incompatible_concurrency_annotation::RULE,
    invalid_swiftlint_command::RULE,
    is_disjoint::RULE,
    last_where::RULE,
    legacy_hashing::RULE,
    legacy_random::RULE,
    legacy_swiftui_aspect_ratio::RULE,
    line_length::RULE,
    lower_acl_than_parent::RULE,
    missing_docs::RULE,
    modifier_order::RULE,
    nimble_operator::RULE,
    no_extension_access_modifier::RULE,
    no_fallthrough_only::RULE,
    no_grouping_extension::RULE,
    non_optional_string_data_conversion::RULE,
    non_overridable_class_declaration::RULE,
    one_declaration_per_file::RULE,
    overridden_super_call::RULE,
    override_in_extension::RULE,
    prefer_nimble::RULE,
    prefer_type_checking::RULE,
    prefixed_toplevel_constant::RULE,
    private_action::RULE,
    private_outlet::RULE,
    private_subject::RULE,
    private_swiftui_state::RULE,
    prohibited_interface_builder::RULE,
    prohibited_super_call::RULE,
    quick_discouraged_call::RULE,
    quick_discouraged_focused_test::RULE,
    quick_discouraged_pending_test::RULE,
    raw_value_for_camel_cased_codable_enum::RULE,
    reduce_boolean::RULE,
    redundant_final::RULE,
    redundant_nil_coalescing::RULE,
    redundant_objc_attribute::RULE,
    required_deinit::RULE,
    required_enum_case::RULE,
    shorthand_optional_binding::RULE,
    single_test_class::RULE,
    sorted_first_last::RULE,
    static_operator::RULE,
    static_over_final_class::RULE,
    strict_fileprivate::RULE,
    strong_iboutlet::RULE,
    superfluous_disable_command::RULE,
    test_case_accessibility::RULE,
    trailing_whitespace::RULE,
    type_contents_order::RULE,
    unavailable_function::RULE,
    unneeded_override::RULE,
    unowned_variable_capture::RULE,
    untyped_error_in_catch::RULE,
    unused_control_flow_label::RULE,
    unused_enumerated::RULE,
    weak_delegate::RULE,
    xct_specific_matcher::RULE,
    xctfail_message::RULE,
    yoda_condition::RULE,
];
