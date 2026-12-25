mod access_modifier_declarations;
mod accessor_grouping;
mod alias;
mod ambiguous_endless_method_definition;
mod and_or;
mod arguments_forwarding;
mod array_coercion;
mod array_first_last;
mod array_intersect;
mod array_intersect_with_single_element;
mod array_join;
mod ascii_comments;
mod attr;
mod auto_resource_cleanup;
mod bare_percent_literals;
mod begin_block;
mod bisected_attr_accessor;
mod bitwise_predicate;
mod block_comments;
pub(crate) mod block_delimiters;
mod case_equality;
mod case_like_if;
mod character_literal;
mod class_and_module_children;
mod class_check;
mod class_equality_comparison;
mod class_methods;
mod class_methods_definitions;
mod class_vars;
mod collection_compact;
mod collection_methods;
mod collection_querying;
mod colon_method_call;
mod colon_method_definition;
mod combinable_defined;
mod combinable_loops;
mod command_literal;
mod comment_annotation;
mod commented_keyword;
mod comparable_between;
mod comparable_clamp;
mod concat_array_literals;
mod conditional_assignment;
mod constant_visibility;
mod copyright;
mod data_inheritance;
mod date_time;
mod def_with_parentheses;
mod dig_chain;
mod dir;
mod dir_empty;
mod directive_scope;
mod disable_cops_within_source_code_directive;
mod document_dynamic_eval_definition;
mod documentation;
mod documentation_method;
mod double_negation;
mod each_for_simple_loop;
mod each_with_object;
mod empty_block_parameter;
mod empty_case_condition;
mod empty_class_definition;
mod empty_else;
mod empty_heredoc;
mod empty_lambda_parameter;
mod empty_literal;
mod empty_method;
mod empty_string_inside_interpolation;
mod encoding;
mod end_block;
mod endless_method;
mod env_home;
mod eval_with_location;
mod even_odd;
mod exact_regexp_match;
mod expand_path_arguments;
mod explicit_block_argument;
mod exponential_notation;
mod fetch_env_var;
mod file_empty;
mod file_null;
mod file_open;
mod file_read;
mod file_touch;
mod file_write;
mod float_division;
mod for_cop;
mod format_string;
mod format_string_token;
mod frozen_string_literal_comment;
mod global_std_stream;
mod global_vars;
mod guard_clause;
mod hash_as_last_array_item;
mod hash_conversion;
mod hash_each_methods;
mod hash_except;
mod hash_fetch_chain;
mod hash_like_case;
mod hash_lookup_method;
mod hash_slice;
mod hash_syntax;
mod hash_transform_keys;
mod hash_transform_values;
mod identical_conditional_branches;
mod if_inside_else;
mod if_unless_modifier;
mod if_unless_modifier_of_if_unless;
mod if_with_boolean_literal_branches;
mod if_with_semicolon;
mod implicit_runtime_error;
mod in_pattern_then;
mod infinite_loop;
mod inline_comment;
mod inverse_methods;
mod invertible_unless_condition;
mod ip_addresses;
mod it_assignment;
mod it_block_parameter;
mod keyword_arguments_merging;
mod keyword_parameters_order;
mod lambda;
mod lambda_call;
mod line_end_concatenation;
mod magic_comment_format;
mod map_compact_with_conditional_block;
mod map_into_array;
mod map_join;
mod map_to_hash;
mod map_to_set;
mod method_call_with_args_parentheses;
mod method_call_without_args_parentheses;
mod method_called_on_do_end_block;
mod method_def_parentheses;
mod min_max;
mod min_max_comparison;
mod missing_else;
mod missing_respond_to_missing;
mod mixin_grouping;
mod mixin_usage;
mod module_function;
mod module_member_existence_check;
mod multiline_block_chain;
mod multiline_if_modifier;
mod multiline_if_then;
mod multiline_in_pattern_then;
mod multiline_memoization;
mod multiline_method_signature;
mod multiline_ternary_operator;
mod multiline_when_then;
pub(super) mod multiple_comparison;
mod mutable_constant;
mod negated_if;
mod negated_if_else_condition;
mod negated_unless;
mod negated_while;
mod negative_array_index;
mod nested_file_dirname;
mod nested_modifier;
mod nested_parenthesized_calls;
mod nested_ternary_operator;
mod next;
mod nil_comparison;
mod nil_lambda;
mod non_nil_check;
mod not;
mod numbered_parameters;
mod numbered_parameters_limit;
mod numeric_literal_prefix;
mod numeric_literals;
mod numeric_predicate;
mod object_then;
mod one_class_per_file;
mod one_line_conditional;
mod open_struct_use;
mod operator_method_call;
mod option_hash;
mod optional_arguments;
mod optional_boolean_parameter;
mod or_assignment;
mod parallel_assignment;
mod parentheses_around_condition;
mod partition_instead_of_double_select;
mod percent_literal_delimiters;
mod percent_q_literals;
mod perl_backrefs;
mod predicate_with_kind;
mod preferred_hash_methods;
mod proc;
mod quoted_symbols;
mod raise_args;
mod random_with_offset;
mod reduce_to_hash;
mod redundant_argument;
mod redundant_array_constructor;
mod redundant_array_flatten;
mod redundant_assignment;
mod redundant_begin;
mod redundant_capital_w;
mod redundant_condition;
mod redundant_conditional;
mod redundant_constant_base;
mod redundant_current_directory_in_path;
mod redundant_double_splat_hash_braces;
mod redundant_each;
mod redundant_exception;
mod redundant_fetch_block;
mod redundant_file_extension_in_require;
mod redundant_filter_chain;
mod redundant_format;
mod redundant_freeze;
mod redundant_heredoc_delimiter_quotes;
mod redundant_initialize;
mod redundant_interpolation;
mod redundant_interpolation_unfreeze;
mod redundant_line_continuation;
mod redundant_min_max_by;
mod redundant_parentheses;
mod redundant_percent_q;
mod redundant_regexp_argument;
mod redundant_regexp_character_class;
mod redundant_regexp_constructor;
mod redundant_regexp_escape;
mod redundant_return;
mod redundant_self;
mod redundant_self_assignment;
mod redundant_self_assignment_branch;
mod redundant_sort;
mod redundant_sort_by;
mod redundant_string_escape;
mod redundant_struct_keyword_init;
mod regexp_literal;
mod require_order;
mod rescue_modifier;
mod rescue_standard_error;
mod return_nil;
mod return_nil_in_predicate_method_definition;
mod reverse_find;
mod safe_navigation;
mod safe_navigation_chain_length;
mod sample;
mod select_by_kind;
mod select_by_range;
mod select_by_regexp;
mod self_assignment;
mod semicolon;
mod send;
mod send_with_literal_method_name;
mod signal_exception;
mod single_argument_dig;
mod single_line_block_params;
mod single_line_do_end_block;
mod single_line_methods;
mod slicing_with_range;
mod sole_nested_conditional;
mod special_global_vars;
mod stabby_lambda_parentheses;
mod static_class;
mod stderr_puts;
mod string_chars;
mod string_concatenation;
mod string_hash_keys;
mod string_literals;
mod string_literals_in_interpolation;
mod string_methods;
mod strip;
mod struct_inheritance;
mod super_arguments;
mod super_with_args_parentheses;
mod swap_values;
mod symbol_array;
mod symbol_literal;
mod symbol_proc;
mod tally_method;
mod ternary_parentheses;
mod time_now;
mod top_level_method_definition;
mod trailing_body_on_class;
mod trailing_body_on_method_definition;
mod trailing_body_on_module;
mod trailing_comma_in_arguments;
mod trailing_comma_in_array_literal;
mod trailing_comma_in_block_args;
mod trailing_comma_in_hash_literal;
mod trailing_method_end_statement;
mod trailing_underscore_variable;
mod trivial_accessors;
mod unless_else;
mod unless_logical_operators;
mod unpack_first;
mod variable_interpolation;
mod when_then;
mod while_until_do;
mod while_until_modifier;
mod word_array;
mod yaml_file_read;
mod yoda_condition;
mod yoda_expression;
mod zero_length_predicate;

use crate::cop::CopDef;

pub static COPS: &[&CopDef] = &[
    &access_modifier_declarations::COP,
    &accessor_grouping::COP,
    &alias::COP,
    &ambiguous_endless_method_definition::COP,
    &and_or::COP,
    &arguments_forwarding::COP,
    &array_coercion::COP,
    &array_first_last::COP,
    &array_intersect::COP,
    &array_intersect_with_single_element::COP,
    &array_join::COP,
    &ascii_comments::COP,
    &attr::COP,
    &auto_resource_cleanup::COP,
    &bare_percent_literals::COP,
    &begin_block::COP,
    &bisected_attr_accessor::COP,
    &bitwise_predicate::COP,
    &block_comments::COP,
    &block_delimiters::COP,
    &case_equality::COP,
    &case_like_if::COP,
    &character_literal::COP,
    &class_and_module_children::COP,
    &class_check::COP,
    &class_equality_comparison::COP,
    &class_methods::COP,
    &class_methods_definitions::COP,
    &class_vars::COP,
    &collection_compact::COP,
    &collection_methods::COP,
    &collection_querying::COP,
    &colon_method_call::COP,
    &colon_method_definition::COP,
    &combinable_defined::COP,
    &combinable_loops::COP,
    &command_literal::COP,
    &comment_annotation::COP,
    &commented_keyword::COP,
    &comparable_between::COP,
    &comparable_clamp::COP,
    &concat_array_literals::COP,
    &conditional_assignment::COP,
    &constant_visibility::COP,
    &copyright::COP,
    &data_inheritance::COP,
    &date_time::COP,
    &def_with_parentheses::COP,
    &dig_chain::COP,
    &dir::COP,
    &dir_empty::COP,
    &directive_scope::COP,
    &disable_cops_within_source_code_directive::COP,
    &documentation_method::COP,
    &documentation::COP,
    &document_dynamic_eval_definition::COP,
    &double_negation::COP,
    &each_for_simple_loop::COP,
    &each_with_object::COP,
    &empty_block_parameter::COP,
    &empty_case_condition::COP,
    &empty_class_definition::COP,
    &empty_else::COP,
    &empty_heredoc::COP,
    &empty_lambda_parameter::COP,
    &empty_literal::COP,
    &empty_method::COP,
    &empty_string_inside_interpolation::COP,
    &endless_method::COP,
    &encoding::COP,
    &end_block::COP,
    &env_home::COP,
    &eval_with_location::COP,
    &even_odd::COP,
    &exact_regexp_match::COP,
    &expand_path_arguments::COP,
    &explicit_block_argument::COP,
    &exponential_notation::COP,
    &fetch_env_var::COP,
    &file_empty::COP,
    &file_null::COP,
    &file_open::COP,
    &file_read::COP,
    &file_touch::COP,
    &file_write::COP,
    &float_division::COP,
    &for_cop::COP,
    &format_string::COP,
    &format_string_token::COP,
    &frozen_string_literal_comment::COP,
    &global_std_stream::COP,
    &global_vars::COP,
    &guard_clause::COP,
    &hash_as_last_array_item::COP,
    &hash_conversion::COP,
    &hash_each_methods::COP,
    &hash_except::COP,
    &hash_fetch_chain::COP,
    &hash_like_case::COP,
    &hash_lookup_method::COP,
    &hash_slice::COP,
    &hash_syntax::COP,
    &hash_transform_keys::COP,
    &hash_transform_values::COP,
    &identical_conditional_branches::COP,
    &if_inside_else::COP,
    &if_unless_modifier::COP,
    &if_unless_modifier_of_if_unless::COP,
    &if_with_boolean_literal_branches::COP,
    &if_with_semicolon::COP,
    &implicit_runtime_error::COP,
    &in_pattern_then::COP,
    &infinite_loop::COP,
    &reduce_to_hash::COP,
    &inverse_methods::COP,
    &inline_comment::COP,
    &invertible_unless_condition::COP,
    &ip_addresses::COP,
    &it_assignment::COP,
    &it_block_parameter::COP,
    &keyword_arguments_merging::COP,
    &keyword_parameters_order::COP,
    &lambda::COP,
    &lambda_call::COP,
    &line_end_concatenation::COP,
    &magic_comment_format::COP,
    &map_into_array::COP,
    &map_join::COP,
    &map_to_hash::COP,
    &map_to_set::COP,
    &method_call_without_args_parentheses::COP,
    &method_call_with_args_parentheses::COP,
    &min_max_comparison::COP,
    &module_member_existence_check::COP,
    &multiline_in_pattern_then::COP,
    &numbered_parameters::COP,
    &one_class_per_file::COP,
    &open_struct_use::COP,
    &operator_method_call::COP,
    &partition_instead_of_double_select::COP,
    &redundant_array_constructor::COP,
    &redundant_array_flatten::COP,
    &redundant_assignment::COP,
    &redundant_constant_base::COP,
    &redundant_current_directory_in_path::COP,
    &redundant_double_splat_hash_braces::COP,
    &redundant_each::COP,
    &redundant_fetch_block::COP,
    &redundant_file_extension_in_require::COP,
    &redundant_filter_chain::COP,
    &redundant_format::COP,
    &redundant_heredoc_delimiter_quotes::COP,
    &redundant_initialize::COP,
    &redundant_interpolation_unfreeze::COP,
    &redundant_line_continuation::COP,
    &redundant_min_max_by::COP,
    &redundant_regexp_argument::COP,
    &redundant_regexp_constructor::COP,
    &redundant_self_assignment::COP,
    &redundant_self_assignment_branch::COP,
    &redundant_struct_keyword_init::COP,
    &require_order::COP,
    &reverse_find::COP,
    &safe_navigation_chain_length::COP,
    &single_line_do_end_block::COP,
    &sole_nested_conditional::COP,
    &static_class::COP,
    &map_compact_with_conditional_block::COP,
    &method_called_on_do_end_block::COP,
    &method_def_parentheses::COP,
    &min_max::COP,
    &missing_else::COP,
    &missing_respond_to_missing::COP,
    &mixin_grouping::COP,
    &mixin_usage::COP,
    &module_function::COP,
    &multiline_block_chain::COP,
    &multiline_if_then::COP,
    &multiline_if_modifier::COP,
    &multiline_method_signature::COP,
    &multiline_memoization::COP,
    &multiline_ternary_operator::COP,
    &multiline_when_then::COP,
    &multiple_comparison::COP,
    &mutable_constant::COP,
    &negated_if::COP,
    &negated_if_else_condition::COP,
    &negated_unless::COP,
    &negated_while::COP,
    &negative_array_index::COP,
    &nested_file_dirname::COP,
    &nested_modifier::COP,
    &nested_parenthesized_calls::COP,
    &nested_ternary_operator::COP,
    &next::COP,
    &nil_comparison::COP,
    &nil_lambda::COP,
    &non_nil_check::COP,
    &not::COP,
    &numbered_parameters_limit::COP,
    &numeric_literals::COP,
    &numeric_literal_prefix::COP,
    &numeric_predicate::COP,
    &object_then::COP,
    &one_line_conditional::COP,
    &or_assignment::COP,
    &option_hash::COP,
    &optional_arguments::COP,
    &optional_boolean_parameter::COP,
    &parallel_assignment::COP,
    &parentheses_around_condition::COP,
    &percent_literal_delimiters::COP,
    &percent_q_literals::COP,
    &perl_backrefs::COP,
    &predicate_with_kind::COP,
    &preferred_hash_methods::COP,
    &proc::COP,
    &quoted_symbols::COP,
    &raise_args::COP,
    &random_with_offset::COP,
    &redundant_argument::COP,
    &redundant_begin::COP,
    &redundant_capital_w::COP,
    &redundant_condition::COP,
    &redundant_conditional::COP,
    &redundant_exception::COP,
    &redundant_freeze::COP,
    &redundant_interpolation::COP,
    &redundant_parentheses::COP,
    &redundant_percent_q::COP,
    &redundant_regexp_character_class::COP,
    &redundant_regexp_escape::COP,
    &redundant_return::COP,
    &redundant_self::COP,
    &redundant_sort::COP,
    &redundant_sort_by::COP,
    &redundant_string_escape::COP,
    &regexp_literal::COP,
    &rescue_modifier::COP,
    &rescue_standard_error::COP,
    &return_nil::COP,
    &return_nil_in_predicate_method_definition::COP,
    &safe_navigation::COP,
    &sample::COP,
    &select_by_kind::COP,
    &select_by_range::COP,
    &select_by_regexp::COP,
    &self_assignment::COP,
    &semicolon::COP,
    &send::COP,
    &send_with_literal_method_name::COP,
    &signal_exception::COP,
    &single_argument_dig::COP,
    &single_line_block_params::COP,
    &single_line_methods::COP,
    &slicing_with_range::COP,
    &special_global_vars::COP,
    &stabby_lambda_parentheses::COP,
    &stderr_puts::COP,
    &string_chars::COP,
    &string_concatenation::COP,
    &string_hash_keys::COP,
    &string_literals::COP,
    &string_literals_in_interpolation::COP,
    &string_methods::COP,
    &strip::COP,
    &struct_inheritance::COP,
    &super_arguments::COP,
    &super_with_args_parentheses::COP,
    &swap_values::COP,
    &symbol_array::COP,
    &symbol_literal::COP,
    &symbol_proc::COP,
    &tally_method::COP,
    &ternary_parentheses::COP,
    &time_now::COP,
    &top_level_method_definition::COP,
    &trailing_body_on_class::COP,
    &trailing_body_on_method_definition::COP,
    &trailing_body_on_module::COP,
    &trailing_comma_in_arguments::COP,
    &trailing_comma_in_array_literal::COP,
    &trailing_comma_in_block_args::COP,
    &trailing_comma_in_hash_literal::COP,
    &trailing_method_end_statement::COP,
    &trailing_underscore_variable::COP,
    &trivial_accessors::COP,
    &unless_else::COP,
    &unless_logical_operators::COP,
    &unpack_first::COP,
    &variable_interpolation::COP,
    &when_then::COP,
    &while_until_do::COP,
    &while_until_modifier::COP,
    &word_array::COP,
    &yaml_file_read::COP,
    &yoda_condition::COP,
    &yoda_expression::COP,
    &zero_length_predicate::COP,
];
