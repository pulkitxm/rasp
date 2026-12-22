mod attribute_name_spacing;
mod attributes;
mod balanced_xctest_lifecycle;
mod blanket_disable_command;
mod block_based_kvo;
mod class_delegate_protocol;
mod closing_brace;
mod closure_body_length;
mod closure_end_indentation;
mod closure_parameter_position;
mod closure_spacing;
mod collection_alignment;
mod colon;
mod comma;
mod comma_inheritance;
mod comment_spacing;
mod compiler_protocol_init;
mod computed_accessors_order;
mod conditional_returns_on_newline;
mod contains_over_filter_count;
mod contains_over_filter_is_empty;
mod contains_over_first_not_nil;
mod contains_over_range_nil_comparison;
mod contrasted_opening_brace;
mod control_statement;
mod convenience_type;
mod cyclomatic_complexity;
mod deployment_target;
mod discouraged_assert;
mod discouraged_default_parameter;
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
mod empty_xctest_method;
mod enum_case_associated_values_count;
mod expiring_todo;
mod explicit_acl;
mod explicit_enum_raw_value;
mod explicit_top_level_acl;
mod explicit_type_interface;
mod extension_access_modifier;
mod fatal_error_message;
mod file_header;
mod file_length;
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
mod function_body_length;
mod function_default_parameter_at_end;
mod function_name_whitespace;
mod function_parameter_count;
mod generic_type_name;
mod ibinspectable_in_extension;
mod identifier_name;
mod ids;
mod implicit_getter;
mod implicit_optional_initialization;
mod implicitly_unwrapped_optional;
mod inclusive_language;
mod incompatible_concurrency_annotation;
mod indentation_width;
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
mod let_var_whitespace;
mod line_length;
mod literal_expression_end_indentation;
mod local_doc_comment;
mod lower_acl_than_parent;
mod mark;
mod missing_docs;
mod modifier_order;
mod multiline_arguments;
mod multiline_arguments_brackets;
mod multiline_call_arguments;
mod multiline_function_chains;
mod multiline_literal_brackets;
mod multiline_parameters;
mod multiline_parameters_brackets;
mod multiple_closures_with_trailing_closure;
mod nesting;
mod nimble_operator;
mod no_empty_block;
mod no_extension_access_modifier;
mod no_fallthrough_only;
mod no_grouping_extension;
mod no_space_in_method_call;
mod non_optional_string_data_conversion;
mod non_overridable_class_declaration;
mod notification_center_detachment;
mod ns_number_init_as_function_reference;
mod nsobject_prefer_isequal;
mod number_separator;
mod one_declaration_per_file;
mod opening_brace;
mod operator_usage_whitespace;
mod optional_data_string_conversion;
mod orphaned_doc_comment;
mod overridden_super_call;
mod override_in_extension;
mod period_spacing;
mod prefer_nimble;
mod prefer_type_checking;
mod prefixed_toplevel_constant;
mod private_action;
mod private_outlet;
mod private_over_fileprivate;
mod private_subject;
mod private_swiftui_state;
mod private_unit_test;
mod prohibited_interface_builder;
mod prohibited_super_call;
mod protocol_property_accessors_order;
mod quick_discouraged_call;
mod quick_discouraged_focused_test;
mod quick_discouraged_pending_test;
mod raw_value_for_camel_cased_codable_enum;
mod reduce_boolean;
mod redundant_discardable_let;
mod redundant_final;
mod redundant_nil_coalescing;
mod redundant_objc_attribute;
mod redundant_sendable;
mod redundant_set_access_control;
mod redundant_string_enum_value;
mod redundant_void_return;
mod required_deinit;
mod required_enum_case;
mod return_arrow_whitespace;
mod self_in_property_initialization;
mod shorthand_operator;
mod shorthand_optional_binding;
mod single_test_class;
mod sorted_enum_cases;
mod sorted_first_last;
mod sorted_imports;
mod statement_position;
mod static_operator;
mod static_over_final_class;
mod strict_fileprivate;
mod strong_iboutlet;
mod superfluous_disable_command;
mod superfluous_else;
mod switch_case_alignment;
mod switch_case_on_newline;
mod syntactic_sugar;
mod test_case_accessibility;
mod todo;
mod trailing_closure;
mod trailing_comma;
mod trailing_newline;
mod trailing_semicolon;
mod trailing_whitespace;
mod type_body_length;
mod type_contents_order;
mod type_name;
mod unavailable_condition;
mod unavailable_function;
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
mod vertical_parameter_alignment_on_call;
mod vertical_whitespace;
mod vertical_whitespace_between_cases;
mod vertical_whitespace_closing_braces;
mod vertical_whitespace_opening_braces;
mod void_function_in_ternary;
mod void_return;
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

pub fn is_known(identifier: &str) -> bool {
    RULE_IDS.contains(&identifier) || RULES.iter().any(|rule| rule.is_named(identifier))
}

pub static RULES: &[Rule] = &[
    attribute_name_spacing::RULE,
    attributes::RULE,
    balanced_xctest_lifecycle::RULE,
    blanket_disable_command::RULE,
    block_based_kvo::RULE,
    class_delegate_protocol::RULE,
    closing_brace::RULE,
    closure_body_length::RULE,
    closure_end_indentation::RULE,
    closure_parameter_position::RULE,
    closure_spacing::RULE,
    collection_alignment::RULE,
    colon::RULE,
    comma::RULE,
    comma_inheritance::RULE,
    comment_spacing::RULE,
    compiler_protocol_init::RULE,
    computed_accessors_order::RULE,
    conditional_returns_on_newline::RULE,
    contains_over_filter_count::RULE,
    contains_over_filter_is_empty::RULE,
    contains_over_first_not_nil::RULE,
    contains_over_range_nil_comparison::RULE,
    contrasted_opening_brace::RULE,
    control_statement::RULE,
    convenience_type::RULE,
    cyclomatic_complexity::RULE,
    deployment_target::RULE,
    discouraged_assert::RULE,
    discouraged_default_parameter::RULE,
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
    empty_xctest_method::RULE,
    enum_case_associated_values_count::RULE,
    expiring_todo::RULE,
    explicit_acl::RULE,
    explicit_enum_raw_value::RULE,
    explicit_top_level_acl::RULE,
    explicit_type_interface::RULE,
    extension_access_modifier::RULE,
    fatal_error_message::RULE,
    file_header::RULE,
    file_length::RULE,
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
    function_body_length::RULE,
    function_default_parameter_at_end::RULE,
    function_name_whitespace::RULE,
    function_parameter_count::RULE,
    generic_type_name::RULE,
    ibinspectable_in_extension::RULE,
    identifier_name::RULE,
    implicit_getter::RULE,
    implicit_optional_initialization::RULE,
    implicitly_unwrapped_optional::RULE,
    inclusive_language::RULE,
    incompatible_concurrency_annotation::RULE,
    indentation_width::RULE,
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
    let_var_whitespace::RULE,
    line_length::RULE,
    literal_expression_end_indentation::RULE,
    local_doc_comment::RULE,
    lower_acl_than_parent::RULE,
    mark::RULE,
    missing_docs::RULE,
    modifier_order::RULE,
    multiline_arguments::RULE,
    multiline_arguments_brackets::RULE,
    multiline_call_arguments::RULE,
    multiline_function_chains::RULE,
    multiline_literal_brackets::RULE,
    multiline_parameters::RULE,
    multiline_parameters_brackets::RULE,
    multiple_closures_with_trailing_closure::RULE,
    nesting::RULE,
    nimble_operator::RULE,
    no_empty_block::RULE,
    no_extension_access_modifier::RULE,
    no_fallthrough_only::RULE,
    no_grouping_extension::RULE,
    no_space_in_method_call::RULE,
    non_optional_string_data_conversion::RULE,
    non_overridable_class_declaration::RULE,
    notification_center_detachment::RULE,
    ns_number_init_as_function_reference::RULE,
    nsobject_prefer_isequal::RULE,
    number_separator::RULE,
    one_declaration_per_file::RULE,
    opening_brace::RULE,
    operator_usage_whitespace::RULE,
    optional_data_string_conversion::RULE,
    orphaned_doc_comment::RULE,
    overridden_super_call::RULE,
    override_in_extension::RULE,
    period_spacing::RULE,
    prefer_nimble::RULE,
    prefer_type_checking::RULE,
    prefixed_toplevel_constant::RULE,
    private_action::RULE,
    private_outlet::RULE,
    private_over_fileprivate::RULE,
    private_subject::RULE,
    private_swiftui_state::RULE,
    private_unit_test::RULE,
    prohibited_interface_builder::RULE,
    prohibited_super_call::RULE,
    protocol_property_accessors_order::RULE,
    quick_discouraged_call::RULE,
    quick_discouraged_focused_test::RULE,
    quick_discouraged_pending_test::RULE,
    raw_value_for_camel_cased_codable_enum::RULE,
    reduce_boolean::RULE,
    redundant_discardable_let::RULE,
    redundant_final::RULE,
    redundant_nil_coalescing::RULE,
    redundant_objc_attribute::RULE,
    redundant_sendable::RULE,
    redundant_set_access_control::RULE,
    redundant_string_enum_value::RULE,
    redundant_void_return::RULE,
    required_deinit::RULE,
    required_enum_case::RULE,
    return_arrow_whitespace::RULE,
    self_in_property_initialization::RULE,
    shorthand_operator::RULE,
    shorthand_optional_binding::RULE,
    single_test_class::RULE,
    sorted_enum_cases::RULE,
    sorted_first_last::RULE,
    sorted_imports::RULE,
    statement_position::RULE,
    static_operator::RULE,
    static_over_final_class::RULE,
    strict_fileprivate::RULE,
    strong_iboutlet::RULE,
    superfluous_disable_command::RULE,
    superfluous_else::RULE,
    switch_case_alignment::RULE,
    switch_case_on_newline::RULE,
    syntactic_sugar::RULE,
    test_case_accessibility::RULE,
    todo::RULE,
    trailing_closure::RULE,
    trailing_comma::RULE,
    trailing_newline::RULE,
    trailing_semicolon::RULE,
    trailing_whitespace::RULE,
    type_body_length::RULE,
    type_contents_order::RULE,
    type_name::RULE,
    unavailable_condition::RULE,
    unavailable_function::RULE,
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
    vertical_parameter_alignment_on_call::RULE,
    vertical_whitespace::RULE,
    vertical_whitespace_between_cases::RULE,
    vertical_whitespace_closing_braces::RULE,
    vertical_whitespace_opening_braces::RULE,
    void_function_in_ternary::RULE,
    void_return::RULE,
    weak_delegate::RULE,
    xct_specific_matcher::RULE,
    xctfail_message::RULE,
    yoda_condition::RULE,
];
