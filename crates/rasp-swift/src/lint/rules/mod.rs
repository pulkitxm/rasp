mod attribute_name_spacing;
mod blanket_disable_command;
mod block_based_kvo;
mod class_delegate_protocol;
mod closing_brace;
mod closure_parameter_position;
mod colon;
mod comma;
mod comment_spacing;
mod compiler_protocol_init;
mod computed_accessors_order;
mod contains_over_filter_count;
mod contains_over_filter_is_empty;
mod contains_over_first_not_nil;
mod contains_over_range_nil_comparison;
mod control_statement;
mod cyclomatic_complexity;
mod deployment_target;
mod discouraged_assert;
mod discouraged_direct_init;
mod duplicate_conditions;
mod duplicate_enum_cases;
mod duplicate_imports;
mod duplicated_key_in_dictionary_literal;
mod dynamic_inline;
mod empty_collection_literal;
mod empty_count;
mod empty_enum_arguments;
mod empty_parameters;
mod empty_parentheses_with_trailing_closure;
mod empty_string;
mod fatal_error_message;
mod file_length;
mod first_where;
mod flatmap_over_map_reduce;
mod for_where;
mod force_cast;
mod force_try;
mod force_unwrapping;
mod function_body_length;
mod function_name_whitespace;
mod function_parameter_count;
mod generic_type_name;
mod identifier_name;
mod ids;
mod implicit_getter;
mod implicit_optional_initialization;
mod implicitly_unwrapped_optional;
mod inclusive_language;
mod invalid_swiftlint_command;
mod invisible_character;
mod is_disjoint;
mod large_tuple;
mod last_where;
mod leading_whitespace;
mod legacy_cggeometry_functions;
mod legacy_constant;
mod legacy_constructor;
mod legacy_hashing;
mod legacy_nsgeometry_functions;
mod legacy_random;
mod legacy_swiftui_aspect_ratio;
mod line_length;
mod mark;
mod multiple_closures_with_trailing_closure;
mod nesting;
mod no_fallthrough_only;
mod no_space_in_method_call;
mod non_optional_string_data_conversion;
mod notification_center_detachment;
mod ns_number_init_as_function_reference;
mod nsobject_prefer_isequal;
mod opening_brace;
mod optional_data_string_conversion;
mod orphaned_doc_comment;
mod prefer_type_checking;
mod private_over_fileprivate;
mod private_swiftui_state;
mod private_unit_test;
mod protocol_property_accessors_order;
mod reduce_boolean;
mod redundant_discardable_let;
mod redundant_nil_coalescing;
mod redundant_objc_attribute;
mod redundant_sendable;
mod redundant_set_access_control;
mod redundant_string_enum_value;
mod redundant_void_return;
mod return_arrow_whitespace;
mod self_in_property_initialization;
mod shorthand_operator;
mod shorthand_optional_binding;
mod sorted_first_last;
mod statement_position;
mod static_operator;
mod static_over_final_class;
mod strict_fileprivate;
mod superfluous_disable_command;
mod switch_case_alignment;
mod syntactic_sugar;
mod todo;
mod trailing_comma;
mod trailing_newline;
mod trailing_semicolon;
mod trailing_whitespace;
mod type_body_length;
mod type_name;
mod unavailable_condition;
mod unneeded_break_in_switch;
mod unneeded_override;
mod unneeded_synthesized_initializer;
mod unowned_variable_capture;
mod untyped_error_in_catch;
mod unused_closure_parameter;
mod unused_control_flow_label;
mod unused_enumerated;
mod unused_optional_binding;
mod unused_setter_value;
mod valid_ibinspectable;
mod vertical_parameter_alignment;
mod vertical_whitespace;
mod void_function_in_ternary;
mod void_return;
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

pub fn is_known(identifier: &str) -> bool {
    RULE_IDS.contains(&identifier) || RULES.iter().any(|rule| rule.is_named(identifier))
}

pub static RULES: &[Rule] = &[
    attribute_name_spacing::RULE,
    blanket_disable_command::RULE,
    block_based_kvo::RULE,
    class_delegate_protocol::RULE,
    closing_brace::RULE,
    closure_parameter_position::RULE,
    colon::RULE,
    comma::RULE,
    comment_spacing::RULE,
    compiler_protocol_init::RULE,
    computed_accessors_order::RULE,
    contains_over_filter_count::RULE,
    contains_over_filter_is_empty::RULE,
    contains_over_first_not_nil::RULE,
    contains_over_range_nil_comparison::RULE,
    control_statement::RULE,
    cyclomatic_complexity::RULE,
    deployment_target::RULE,
    discouraged_assert::RULE,
    discouraged_direct_init::RULE,
    duplicate_conditions::RULE,
    duplicate_enum_cases::RULE,
    duplicate_imports::RULE,
    duplicated_key_in_dictionary_literal::RULE,
    dynamic_inline::RULE,
    empty_collection_literal::RULE,
    empty_count::RULE,
    empty_enum_arguments::RULE,
    empty_parameters::RULE,
    empty_parentheses_with_trailing_closure::RULE,
    empty_string::RULE,
    fatal_error_message::RULE,
    file_length::RULE,
    first_where::RULE,
    flatmap_over_map_reduce::RULE,
    for_where::RULE,
    force_cast::RULE,
    force_try::RULE,
    force_unwrapping::RULE,
    function_body_length::RULE,
    function_name_whitespace::RULE,
    function_parameter_count::RULE,
    generic_type_name::RULE,
    identifier_name::RULE,
    implicit_getter::RULE,
    implicit_optional_initialization::RULE,
    implicitly_unwrapped_optional::RULE,
    inclusive_language::RULE,
    invalid_swiftlint_command::RULE,
    invisible_character::RULE,
    is_disjoint::RULE,
    large_tuple::RULE,
    last_where::RULE,
    leading_whitespace::RULE,
    legacy_cggeometry_functions::RULE,
    legacy_constant::RULE,
    legacy_constructor::RULE,
    legacy_hashing::RULE,
    legacy_nsgeometry_functions::RULE,
    legacy_random::RULE,
    legacy_swiftui_aspect_ratio::RULE,
    line_length::RULE,
    mark::RULE,
    multiple_closures_with_trailing_closure::RULE,
    nesting::RULE,
    no_fallthrough_only::RULE,
    no_space_in_method_call::RULE,
    non_optional_string_data_conversion::RULE,
    notification_center_detachment::RULE,
    ns_number_init_as_function_reference::RULE,
    nsobject_prefer_isequal::RULE,
    opening_brace::RULE,
    optional_data_string_conversion::RULE,
    orphaned_doc_comment::RULE,
    prefer_type_checking::RULE,
    private_over_fileprivate::RULE,
    private_swiftui_state::RULE,
    private_unit_test::RULE,
    protocol_property_accessors_order::RULE,
    reduce_boolean::RULE,
    redundant_discardable_let::RULE,
    redundant_nil_coalescing::RULE,
    redundant_objc_attribute::RULE,
    redundant_sendable::RULE,
    redundant_set_access_control::RULE,
    redundant_string_enum_value::RULE,
    redundant_void_return::RULE,
    return_arrow_whitespace::RULE,
    self_in_property_initialization::RULE,
    shorthand_operator::RULE,
    shorthand_optional_binding::RULE,
    sorted_first_last::RULE,
    statement_position::RULE,
    static_operator::RULE,
    static_over_final_class::RULE,
    strict_fileprivate::RULE,
    superfluous_disable_command::RULE,
    switch_case_alignment::RULE,
    syntactic_sugar::RULE,
    todo::RULE,
    trailing_comma::RULE,
    trailing_newline::RULE,
    trailing_semicolon::RULE,
    trailing_whitespace::RULE,
    type_body_length::RULE,
    type_name::RULE,
    unavailable_condition::RULE,
    unneeded_break_in_switch::RULE,
    unneeded_override::RULE,
    unneeded_synthesized_initializer::RULE,
    unowned_variable_capture::RULE,
    untyped_error_in_catch::RULE,
    unused_closure_parameter::RULE,
    unused_control_flow_label::RULE,
    unused_enumerated::RULE,
    unused_optional_binding::RULE,
    unused_setter_value::RULE,
    valid_ibinspectable::RULE,
    vertical_parameter_alignment::RULE,
    vertical_whitespace::RULE,
    void_function_in_ternary::RULE,
    void_return::RULE,
    xctfail_message::RULE,
    yoda_condition::RULE,
];
