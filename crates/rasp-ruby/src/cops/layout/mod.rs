mod access_modifier_indentation;
mod argument_alignment;
mod array_alignment;
mod assignment_indentation;
mod begin_end_alignment;
mod block_alignment;
mod block_end_newline;
mod case_indentation;
mod class_structure;
mod closing_heredoc_indentation;
mod closing_parenthesis_indentation;
mod comment_indentation;
mod condition_position;
mod def_end_alignment;
mod dot_position;
mod else_alignment;
mod empty_comment;
mod empty_line_after_guard_clause;
mod empty_line_after_magic_comment;
mod empty_line_after_multiline_condition;
mod empty_line_between_defs;
mod empty_lines;
mod empty_lines_after_module_inclusion;
mod empty_lines_around_access_modifier;
mod empty_lines_around_arguments;
mod empty_lines_around_attribute_accessor;
mod empty_lines_around_begin_body;
mod empty_lines_around_block_body;
mod empty_lines_around_class_body;
mod empty_lines_around_exception_handling_keywords;
mod empty_lines_around_method_body;
mod empty_lines_around_module_body;
mod end_alignment;
mod end_of_line;
mod extra_spacing;
mod first_argument_indentation;
mod first_array_element_indentation;
mod first_array_element_line_break;
mod first_hash_element_indentation;
mod first_hash_element_line_break;
mod first_method_argument_line_break;
mod first_method_parameter_line_break;
mod first_parameter_indentation;
mod hash_alignment;
mod heredoc_argument_closing_parenthesis;
mod heredoc_indentation;
mod indentation_consistency;
mod indentation_style;
mod indentation_width;
mod initial_indentation;
mod leading_comment_space;
mod leading_empty_lines;
mod line_continuation_leading_space;
mod line_continuation_spacing;
mod line_end_string_concatenation_indentation;
mod line_length;
mod multiline_array_brace_layout;
mod multiline_array_line_breaks;
mod multiline_assignment_layout;
mod multiline_block_layout;
mod multiline_hash_brace_layout;
mod multiline_hash_key_line_breaks;
mod multiline_method_argument_line_breaks;
mod multiline_method_call_brace_layout;
mod multiline_method_call_indentation;
mod multiline_method_definition_brace_layout;
mod multiline_method_parameter_line_breaks;
mod multiline_operation_indentation;
mod parameter_alignment;
mod redundant_line_break;
mod rescue_ensure_alignment;
mod single_line_block_chain;
mod space_after_colon;
mod space_after_comma;
mod space_after_method_name;
mod space_after_not;
mod space_after_semicolon;
mod space_around_block_parameters;
mod space_around_equals_in_parameter_default;
mod space_around_keyword;
mod space_around_method_call_operator;
mod space_around_operators;
mod space_before_block_braces;
mod space_before_brackets;
mod space_before_comma;
mod space_before_comment;
mod space_before_first_arg;
mod space_before_semicolon;
mod space_in_lambda_literal;
mod space_inside_array_literal_brackets;
mod space_inside_array_percent_literal;
mod space_inside_block_braces;
mod space_inside_hash_literal_braces;
mod space_inside_parens;
mod space_inside_percent_literal_delimiters;
mod space_inside_range_literal;
mod space_inside_reference_brackets;
mod space_inside_string_interpolation;
mod trailing_empty_lines;
mod trailing_whitespace;

use crate::cop::CopDef;

pub static COPS: &[&CopDef] = &[
    &access_modifier_indentation::COP,
    &argument_alignment::COP,
    &array_alignment::COP,
    &assignment_indentation::COP,
    &begin_end_alignment::COP,
    &block_alignment::COP,
    &block_end_newline::COP,
    &case_indentation::COP,
    &class_structure::COP,
    &closing_heredoc_indentation::COP,
    &closing_parenthesis_indentation::COP,
    &comment_indentation::COP,
    &condition_position::COP,
    &def_end_alignment::COP,
    &dot_position::COP,
    &else_alignment::COP,
    &empty_comment::COP,
    &empty_line_after_guard_clause::COP,
    &empty_line_after_magic_comment::COP,
    &empty_line_after_multiline_condition::COP,
    &empty_line_between_defs::COP,
    &empty_lines_after_module_inclusion::COP,
    &empty_lines_around_access_modifier::COP,
    &empty_lines_around_arguments::COP,
    &empty_lines_around_attribute_accessor::COP,
    &empty_lines_around_begin_body::COP,
    &empty_lines_around_block_body::COP,
    &empty_lines_around_class_body::COP,
    &empty_lines_around_exception_handling_keywords::COP,
    &empty_lines_around_method_body::COP,
    &empty_lines_around_module_body::COP,
    &empty_lines::COP,
    &end_alignment::COP,
    &end_of_line::COP,
    &extra_spacing::COP,
    &first_argument_indentation::COP,
    &first_array_element_indentation::COP,
    &first_array_element_line_break::COP,
    &first_hash_element_indentation::COP,
    &first_hash_element_line_break::COP,
    &first_method_argument_line_break::COP,
    &first_method_parameter_line_break::COP,
    &first_parameter_indentation::COP,
    &hash_alignment::COP,
    &heredoc_argument_closing_parenthesis::COP,
    &heredoc_indentation::COP,
    &indentation_consistency::COP,
    &indentation_style::COP,
    &indentation_width::COP,
    &initial_indentation::COP,
    &leading_comment_space::COP,
    &leading_empty_lines::COP,
    &line_continuation_leading_space::COP,
    &line_continuation_spacing::COP,
    &line_end_string_concatenation_indentation::COP,
    &line_length::COP,
    &multiline_array_brace_layout::COP,
    &multiline_array_line_breaks::COP,
    &multiline_assignment_layout::COP,
    &multiline_block_layout::COP,
    &multiline_hash_brace_layout::COP,
    &multiline_hash_key_line_breaks::COP,
    &multiline_method_argument_line_breaks::COP,
    &multiline_method_call_brace_layout::COP,
    &multiline_method_call_indentation::COP,
    &multiline_method_definition_brace_layout::COP,
    &multiline_method_parameter_line_breaks::COP,
    &multiline_operation_indentation::COP,
    &parameter_alignment::COP,
    &redundant_line_break::COP,
    &rescue_ensure_alignment::COP,
    &single_line_block_chain::COP,
    &space_after_colon::COP,
    &space_after_comma::COP,
    &space_after_method_name::COP,
    &space_after_not::COP,
    &space_after_semicolon::COP,
    &space_around_block_parameters::COP,
    &space_around_equals_in_parameter_default::COP,
    &space_around_keyword::COP,
    &space_around_method_call_operator::COP,
    &space_around_operators::COP,
    &space_before_block_braces::COP,
    &space_before_brackets::COP,
    &space_before_comma::COP,
    &space_before_comment::COP,
    &space_before_first_arg::COP,
    &space_before_semicolon::COP,
    &space_in_lambda_literal::COP,
    &space_inside_array_percent_literal::COP,
    &space_inside_array_literal_brackets::COP,
    &space_inside_block_braces::COP,
    &space_inside_hash_literal_braces::COP,
    &space_inside_parens::COP,
    &space_inside_percent_literal_delimiters::COP,
    &space_inside_range_literal::COP,
    &space_inside_reference_brackets::COP,
    &space_inside_string_interpolation::COP,
    &trailing_empty_lines::COP,
    &trailing_whitespace::COP,
];
