mod ambiguous_assignment;
mod ambiguous_block_association;
mod ambiguous_operator;
mod ambiguous_operator_precedence;
mod ambiguous_range;
mod ambiguous_regexp_literal;
mod argument_mismatch;
mod array_literal_in_regexp;
mod assignment_in_condition;
mod big_decimal_new;
mod binary_operator_with_identical_operands;
mod boolean_symbol;
mod circular_argument_reference;
mod constant_definition_in_block;
mod constant_overwritten_in_rescue;
mod constant_reassignment;
mod constant_resolution;
mod cop_directive_syntax;
mod data_define_override;
mod debugger;
mod deprecated_class_methods;
mod deprecated_constants;
mod deprecated_open_ssl_constant;
mod deprecated_reference;
mod disjunctive_assignment_in_constructor;
mod duplicate_branch;
mod duplicate_case_condition;
mod duplicate_elsif_condition;
mod duplicate_hash_key;
mod duplicate_magic_comment;
mod duplicate_match_pattern;
mod duplicate_methods;
mod duplicate_regexp_character_class_element;
mod duplicate_require;
mod duplicate_rescue_exception;
mod duplicate_set_element;
mod each_with_object_argument;
mod else_layout;
mod empty_block;
mod empty_class;
mod empty_conditional_body;
mod empty_ensure;
mod empty_expression;
mod empty_file;
mod empty_in_pattern;
mod empty_interpolation;
mod empty_when;
mod ensure_return;
mod erb_new_arguments;
mod flip_flop;
mod float_comparison;
mod float_out_of_range;
mod format_parameter_mismatch;
mod hash_compare_by_identity;
mod hash_new_with_keyword_arguments_as_default;
mod heredoc_method_call_position;
mod identity_comparison;
mod implicit_string_concatenation;
mod incompatible_io_select_with_fiber_scheduler;
mod ineffective_access_modifier;
mod inherit_exception;
mod interpolation_check;
mod it_without_arguments_in_block;
mod lambda_without_literal_block;
mod literal_as_condition;
mod literal_assignment_in_condition;
mod literal_in_interpolation;
mod loop_cop;
mod misplaced_magic_comment;
mod missing_cop_enable_directive;
mod missing_super;
mod mixed_case_range;
mod mixed_regexp_capture_types;
mod multiple_comparison;
mod name_typo;
mod nested_method_definition;
mod nested_percent_literal;
mod next_without_accumulator;
mod no_return_in_begin_end_blocks;
mod non_atomic_file_operation;
mod non_deterministic_require_order;
mod non_local_exit_from_iterator;
mod number_conversion;
mod numbered_parameter_assignment;
mod numeric_operation_with_constant_result;
mod or_assignment_to_constant;
mod ordered_magic_comments;
mod out_of_range_regexp_ref;
mod parentheses_as_grouped_expression;
mod percent_string_array;
mod percent_symbol_array;
mod raise_exception;
mod rand_one;
pub mod redundant_cop_disable_directive;
mod redundant_cop_enable_directive;
mod redundant_dir_glob_sort;
mod redundant_regexp_quantifiers;
mod redundant_require_statement;
mod redundant_safe_navigation;
mod redundant_splat_expansion;
mod redundant_string_coercion;
mod redundant_type_conversion;
mod redundant_with_index;
mod redundant_with_object;
mod refinement_import_methods;
mod regexp_as_condition;
mod require_parentheses;
mod require_range_parentheses;
mod require_relative_self_path;
mod rescue_exception;
mod rescue_type;
mod return_in_void_context;
mod safe_navigation_chain;
mod safe_navigation_consistency;
mod safe_navigation_with_empty;
mod script_permission;
mod self_assignment;
mod send_with_mixin_argument;
mod shadowed_argument;
mod shadowed_exception;
mod shadowing_outer_local_variable;
mod shared_mutable_default;
mod struct_new_override;
mod super_argument_mismatch;
mod suppressed_exception;
mod suppressed_exception_in_number_conversion;
mod symbol_conversion;
pub(crate) mod syntax;
mod to_enum_arguments;
mod to_json;
mod top_level_return_with_argument;
mod trailing_comma_in_attribute_declaration;
mod triple_quotes;
mod underscore_prefixed_variable_name;
mod unescaped_bracket_in_regexp;
mod unexpected_block_arity;
mod unified_integer;
mod unmodified_reduce_accumulator;
mod unreachable_code;
mod unreachable_loop;
mod unreachable_pattern_branch;
mod unused_block_argument;
mod unused_method_argument;
mod unused_private_method;
mod uri_escape_unescape;
mod uri_regexp;
mod useless_access_modifier;
mod useless_assignment;
mod useless_constant_scoping;
mod useless_default_value_argument;
mod useless_defined;
mod useless_else_without_rescue;
mod useless_method_definition;
mod useless_numeric_operation;
mod useless_or;
mod useless_rescue;
mod useless_ruby2_keywords;
mod useless_setter_call;
mod useless_times;
mod void;

use crate::cop::CopDef;

pub static COPS: &[&CopDef] = &[
    &ambiguous_assignment::COP,
    &ambiguous_block_association::COP,
    &ambiguous_operator::COP,
    &ambiguous_operator_precedence::COP,
    &ambiguous_range::COP,
    &ambiguous_regexp_literal::COP,
    &argument_mismatch::COP,
    &array_literal_in_regexp::COP,
    &assignment_in_condition::COP,
    &big_decimal_new::COP,
    &binary_operator_with_identical_operands::COP,
    &boolean_symbol::COP,
    &circular_argument_reference::COP,
    &constant_definition_in_block::COP,
    &constant_overwritten_in_rescue::COP,
    &constant_reassignment::COP,
    &constant_resolution::COP,
    &cop_directive_syntax::COP,
    &data_define_override::COP,
    &debugger::COP,
    &deprecated_class_methods::COP,
    &deprecated_constants::COP,
    &deprecated_open_ssl_constant::COP,
    &deprecated_reference::COP,
    &disjunctive_assignment_in_constructor::COP,
    &duplicate_branch::COP,
    &duplicate_case_condition::COP,
    &duplicate_elsif_condition::COP,
    &duplicate_hash_key::COP,
    &duplicate_magic_comment::COP,
    &duplicate_match_pattern::COP,
    &duplicate_methods::COP,
    &duplicate_regexp_character_class_element::COP,
    &duplicate_require::COP,
    &duplicate_rescue_exception::COP,
    &duplicate_set_element::COP,
    &each_with_object_argument::COP,
    &else_layout::COP,
    &empty_block::COP,
    &empty_class::COP,
    &empty_conditional_body::COP,
    &empty_ensure::COP,
    &empty_expression::COP,
    &empty_file::COP,
    &empty_in_pattern::COP,
    &empty_interpolation::COP,
    &empty_when::COP,
    &ensure_return::COP,
    &shared_mutable_default::COP,
    &erb_new_arguments::COP,
    &flip_flop::COP,
    &float_comparison::COP,
    &float_out_of_range::COP,
    &format_parameter_mismatch::COP,
    &hash_compare_by_identity::COP,
    &hash_new_with_keyword_arguments_as_default::COP,
    &heredoc_method_call_position::COP,
    &identity_comparison::COP,
    &implicit_string_concatenation::COP,
    &incompatible_io_select_with_fiber_scheduler::COP,
    &ineffective_access_modifier::COP,
    &inherit_exception::COP,
    &interpolation_check::COP,
    &it_without_arguments_in_block::COP,
    &lambda_without_literal_block::COP,
    &literal_as_condition::COP,
    &literal_assignment_in_condition::COP,
    &literal_in_interpolation::COP,
    &loop_cop::COP,
    &misplaced_magic_comment::COP,
    &missing_cop_enable_directive::COP,
    &missing_super::COP,
    &mixed_case_range::COP,
    &mixed_regexp_capture_types::COP,
    &multiple_comparison::COP,
    &name_typo::COP,
    &nested_method_definition::COP,
    &nested_percent_literal::COP,
    &next_without_accumulator::COP,
    &no_return_in_begin_end_blocks::COP,
    &non_atomic_file_operation::COP,
    &non_deterministic_require_order::COP,
    &non_local_exit_from_iterator::COP,
    &number_conversion::COP,
    &numbered_parameter_assignment::COP,
    &numeric_operation_with_constant_result::COP,
    &or_assignment_to_constant::COP,
    &ordered_magic_comments::COP,
    &out_of_range_regexp_ref::COP,
    &parentheses_as_grouped_expression::COP,
    &percent_string_array::COP,
    &percent_symbol_array::COP,
    &raise_exception::COP,
    &rand_one::COP,
    &redundant_cop_disable_directive::COP,
    &redundant_cop_enable_directive::COP,
    &redundant_dir_glob_sort::COP,
    &redundant_regexp_quantifiers::COP,
    &redundant_require_statement::COP,
    &redundant_safe_navigation::COP,
    &redundant_splat_expansion::COP,
    &redundant_string_coercion::COP,
    &redundant_type_conversion::COP,
    &redundant_with_index::COP,
    &redundant_with_object::COP,
    &refinement_import_methods::COP,
    &regexp_as_condition::COP,
    &require_parentheses::COP,
    &require_range_parentheses::COP,
    &require_relative_self_path::COP,
    &rescue_exception::COP,
    &rescue_type::COP,
    &return_in_void_context::COP,
    &safe_navigation_consistency::COP,
    &safe_navigation_chain::COP,
    &safe_navigation_with_empty::COP,
    &script_permission::COP,
    &self_assignment::COP,
    &send_with_mixin_argument::COP,
    &shadowed_argument::COP,
    &shadowed_exception::COP,
    &shadowing_outer_local_variable::COP,
    &struct_new_override::COP,
    &super_argument_mismatch::COP,
    &suppressed_exception::COP,
    &suppressed_exception_in_number_conversion::COP,
    &symbol_conversion::COP,
    &syntax::COP,
    &to_enum_arguments::COP,
    &to_json::COP,
    &top_level_return_with_argument::COP,
    &trailing_comma_in_attribute_declaration::COP,
    &triple_quotes::COP,
    &underscore_prefixed_variable_name::COP,
    &unescaped_bracket_in_regexp::COP,
    &unexpected_block_arity::COP,
    &unified_integer::COP,
    &unmodified_reduce_accumulator::COP,
    &unreachable_code::COP,
    &unreachable_loop::COP,
    &unreachable_pattern_branch::COP,
    &unused_block_argument::COP,
    &unused_method_argument::COP,
    &unused_private_method::COP,
    &uri_escape_unescape::COP,
    &uri_regexp::COP,
    &useless_access_modifier::COP,
    &useless_assignment::COP,
    &useless_constant_scoping::COP,
    &useless_default_value_argument::COP,
    &useless_defined::COP,
    &useless_else_without_rescue::COP,
    &useless_method_definition::COP,
    &useless_numeric_operation::COP,
    &useless_or::COP,
    &useless_rescue::COP,
    &useless_ruby2_keywords::COP,
    &useless_setter_call::COP,
    &useless_times::COP,
    &void::COP,
];
