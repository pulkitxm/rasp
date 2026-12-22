mod attributes;
mod blanket_disable_command;
mod closure_end_indentation;
mod closure_spacing;
mod collection_alignment;
mod comma;
mod comma_inheritance;
mod conditional_returns_on_newline;
mod contains_over_filter_count;
mod contains_over_filter_is_empty;
mod contains_over_first_not_nil;
mod contains_over_range_nil_comparison;
mod contrasted_opening_brace;
mod discouraged_assert;
mod discouraged_direct_init;
mod duplicate_conditions;
mod duplicate_enum_cases;
mod empty_collection_literal;
mod empty_count;
mod empty_string;
mod expiring_todo;
mod fatal_error_message;
mod file_header;
mod first_where;
mod flatmap_over_map_reduce;
mod for_where;
mod force_cast;
mod force_try;
mod force_unwrapping;
mod ids;
mod implicit_getter;
mod implicitly_unwrapped_optional;
mod indentation_width;
mod invalid_swiftlint_command;
mod is_disjoint;
mod last_where;
mod legacy_hashing;
mod legacy_random;
mod legacy_swiftui_aspect_ratio;
mod let_var_whitespace;
mod line_length;
mod literal_expression_end_indentation;
mod local_doc_comment;
mod multiline_arguments;
mod multiline_arguments_brackets;
mod multiline_call_arguments;
mod multiline_function_chains;
mod multiline_literal_brackets;
mod multiline_parameters;
mod multiline_parameters_brackets;
mod no_empty_block;
mod no_fallthrough_only;
mod non_optional_string_data_conversion;
mod number_separator;
mod operator_usage_whitespace;
mod period_spacing;
mod prefer_type_checking;
mod private_swiftui_state;
mod reduce_boolean;
mod redundant_nil_coalescing;
mod redundant_objc_attribute;
mod shorthand_optional_binding;
mod sorted_enum_cases;
mod sorted_first_last;
mod sorted_imports;
mod static_operator;
mod static_over_final_class;
mod strict_fileprivate;
mod superfluous_disable_command;
mod superfluous_else;
mod switch_case_on_newline;
mod trailing_closure;
mod trailing_whitespace;
mod unneeded_override;
mod unowned_variable_capture;
mod untyped_error_in_catch;
mod unused_control_flow_label;
mod unused_enumerated;
mod vertical_parameter_alignment_on_call;
mod vertical_whitespace_between_cases;
mod vertical_whitespace_closing_braces;
mod vertical_whitespace_opening_braces;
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
    attributes::RULE,
    blanket_disable_command::RULE,
    closure_end_indentation::RULE,
    closure_spacing::RULE,
    collection_alignment::RULE,
    comma::RULE,
    comma_inheritance::RULE,
    conditional_returns_on_newline::RULE,
    contains_over_filter_count::RULE,
    contains_over_filter_is_empty::RULE,
    contains_over_first_not_nil::RULE,
    contains_over_range_nil_comparison::RULE,
    contrasted_opening_brace::RULE,
    discouraged_assert::RULE,
    discouraged_direct_init::RULE,
    duplicate_conditions::RULE,
    duplicate_enum_cases::RULE,
    empty_collection_literal::RULE,
    empty_count::RULE,
    empty_string::RULE,
    expiring_todo::RULE,
    fatal_error_message::RULE,
    file_header::RULE,
    first_where::RULE,
    flatmap_over_map_reduce::RULE,
    for_where::RULE,
    force_cast::RULE,
    force_try::RULE,
    force_unwrapping::RULE,
    implicit_getter::RULE,
    implicitly_unwrapped_optional::RULE,
    indentation_width::RULE,
    invalid_swiftlint_command::RULE,
    is_disjoint::RULE,
    last_where::RULE,
    legacy_hashing::RULE,
    legacy_random::RULE,
    legacy_swiftui_aspect_ratio::RULE,
    let_var_whitespace::RULE,
    line_length::RULE,
    literal_expression_end_indentation::RULE,
    local_doc_comment::RULE,
    multiline_arguments::RULE,
    multiline_arguments_brackets::RULE,
    multiline_call_arguments::RULE,
    multiline_function_chains::RULE,
    multiline_literal_brackets::RULE,
    multiline_parameters::RULE,
    multiline_parameters_brackets::RULE,
    no_empty_block::RULE,
    no_fallthrough_only::RULE,
    non_optional_string_data_conversion::RULE,
    number_separator::RULE,
    operator_usage_whitespace::RULE,
    period_spacing::RULE,
    prefer_type_checking::RULE,
    private_swiftui_state::RULE,
    reduce_boolean::RULE,
    redundant_nil_coalescing::RULE,
    redundant_objc_attribute::RULE,
    shorthand_optional_binding::RULE,
    sorted_enum_cases::RULE,
    sorted_first_last::RULE,
    sorted_imports::RULE,
    static_operator::RULE,
    static_over_final_class::RULE,
    strict_fileprivate::RULE,
    superfluous_disable_command::RULE,
    superfluous_else::RULE,
    switch_case_on_newline::RULE,
    trailing_closure::RULE,
    trailing_whitespace::RULE,
    unneeded_override::RULE,
    unowned_variable_capture::RULE,
    untyped_error_in_catch::RULE,
    unused_control_flow_label::RULE,
    unused_enumerated::RULE,
    vertical_parameter_alignment_on_call::RULE,
    vertical_whitespace_between_cases::RULE,
    vertical_whitespace_closing_braces::RULE,
    vertical_whitespace_opening_braces::RULE,
    xctfail_message::RULE,
    yoda_condition::RULE,
];
