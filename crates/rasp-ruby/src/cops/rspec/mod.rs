mod align_left_let_brace;
mod align_let_brace;
mod align_right_let_brace;
mod any_instance;
mod around_block;
mod be;
mod be_empty;
mod be_eq;
mod be_eql;
mod be_nil;
mod before_after_all;
mod call;
mod change_by_zero;
mod class_check;
mod contain_exactly;
mod context_method;
mod context_wording;
mod describe_class;
mod describe_method;
mod describe_symbol;
mod described_class;
mod described_class_module_wrapping;
mod description;
mod dialect;
mod discarded_matcher;
mod duplicated_metadata;
mod empty_example_group;
mod empty_hook;
mod empty_line_after_example;
mod empty_line_after_example_group;
mod empty_line_after_final_let;
mod empty_line_after_hook;
mod empty_line_after_shared_inclusion;
mod empty_line_after_subject;
mod empty_metadata;
mod empty_output;
mod eq;
mod example_length;
mod example_without_description;
mod example_wording;
mod excessive_docstring_spacing;
mod expect_actual;
mod expect_change;
mod expect_in_hook;
mod expect_in_let;
mod expect_output;
mod explicit_predicate;
mod final_end;
mod focus;
mod hook;
mod hook_argument;
mod hooks_before_examples;
mod identical_equality_assertion;
mod implicit_block_expectation;
mod implicit_expect;
mod implicit_subject;
mod include_examples;
mod indexed_let;
mod inflected_predicate;
mod instance_spy;
mod instance_variable;
mod is_expected_specify;
mod it_behaves_like;
mod iterated_expectation;
pub(crate) mod language;
mod leading_subject;
mod leaky_constant_declaration;
mod leaky_local_variable;
mod let_before_examples;
mod let_setup;
mod literal;
mod match_array;
mod match_with_simple_regex;
mod message_chain;
mod message_expectation;
mod message_spies;
mod metadata;
mod metadata_style;
mod missing_example_group_argument;
mod missing_expectation_target_method;
mod move_node;
mod multiple_describes;
mod multiple_expectations;
mod multiple_memoized_helpers;
mod multiple_subjects;
mod named_subject;
mod nested_groups;
mod no_expectation_example;
mod not_to_not;
mod output;
mod overwriting_setup;
mod pending;
mod pending_without_reason;
pub(in crate::cops) mod place;
mod predicate_matcher;
mod receive_counts;
mod receive_messages;
mod receive_never;
mod redundant_around;
mod redundant_predicate_matcher;
mod remove_const;
mod repeated;
mod repeated_description;
mod repeated_example;
mod repeated_example_group_body;
mod repeated_example_group_description;
mod repeated_include_example;
mod repeated_subject_call;
mod return_from_stub;
mod scattered_let;
mod scattered_setup;
mod scope;
mod shared_context;
mod shared_examples;
mod single_argument_message_chain;
mod skip_block_inside_example;
mod skip_or_pending;
mod sort_metadata;
mod spec_file_path_format;
mod spec_file_path_suffix;
mod stubbed_mock;
mod subject_declaration;
mod subject_stub;
mod subjects;
mod undescriptive_literals_description;
mod unspecified_exception;
mod variable;
mod variable_definition;
mod variable_name;
mod verified_double_reference;
mod verified_doubles;
mod void_expect;
mod wording;
mod yield_;

use crate::cop::CopDef;

pub const COPS: &[&CopDef] = &[
    &align_left_let_brace::COP,
    &align_right_let_brace::COP,
    &any_instance::COP,
    &around_block::COP,
    &be::COP,
    &be_empty::COP,
    &be_eq::COP,
    &be_eql::COP,
    &be_nil::COP,
    &before_after_all::COP,
    &change_by_zero::COP,
    &class_check::COP,
    &contain_exactly::COP,
    &context_method::COP,
    &context_wording::COP,
    &describe_class::COP,
    &describe_method::COP,
    &describe_symbol::COP,
    &described_class::COP,
    &described_class_module_wrapping::COP,
    &dialect::COP,
    &discarded_matcher::COP,
    &duplicated_metadata::COP,
    &empty_example_group::COP,
    &empty_hook::COP,
    &empty_line_after_example::COP,
    &empty_line_after_example_group::COP,
    &empty_line_after_final_let::COP,
    &empty_line_after_hook::COP,
    &empty_line_after_shared_inclusion::COP,
    &empty_line_after_subject::COP,
    &empty_metadata::COP,
    &empty_output::COP,
    &eq::COP,
    &example_length::COP,
    &example_without_description::COP,
    &example_wording::COP,
    &excessive_docstring_spacing::COP,
    &expect_actual::COP,
    &expect_change::COP,
    &expect_in_hook::COP,
    &expect_in_let::COP,
    &expect_output::COP,
    &focus::COP,
    &hook_argument::COP,
    &hooks_before_examples::COP,
    &identical_equality_assertion::COP,
    &implicit_block_expectation::COP,
    &implicit_expect::COP,
    &implicit_subject::COP,
    &include_examples::COP,
    &indexed_let::COP,
    &instance_spy::COP,
    &instance_variable::COP,
    &is_expected_specify::COP,
    &it_behaves_like::COP,
    &iterated_expectation::COP,
    &leading_subject::COP,
    &leaky_constant_declaration::COP,
    &leaky_local_variable::COP,
    &let_before_examples::COP,
    &let_setup::COP,
    &match_array::COP,
    &match_with_simple_regex::COP,
    &message_chain::COP,
    &message_expectation::COP,
    &message_spies::COP,
    &metadata_style::COP,
    &missing_example_group_argument::COP,
    &missing_expectation_target_method::COP,
    &multiple_describes::COP,
    &multiple_expectations::COP,
    &multiple_memoized_helpers::COP,
    &multiple_subjects::COP,
    &named_subject::COP,
    &nested_groups::COP,
    &no_expectation_example::COP,
    &not_to_not::COP,
    &output::COP,
    &overwriting_setup::COP,
    &pending::COP,
    &pending_without_reason::COP,
    &predicate_matcher::COP,
    &receive_counts::COP,
    &receive_messages::COP,
    &receive_never::COP,
    &redundant_around::COP,
    &redundant_predicate_matcher::COP,
    &remove_const::COP,
    &repeated_description::COP,
    &repeated_example::COP,
    &repeated_example_group_body::COP,
    &repeated_example_group_description::COP,
    &repeated_include_example::COP,
    &repeated_subject_call::COP,
    &return_from_stub::COP,
    &scattered_let::COP,
    &scattered_setup::COP,
    &shared_context::COP,
    &shared_examples::COP,
    &single_argument_message_chain::COP,
    &skip_block_inside_example::COP,
    &sort_metadata::COP,
    &spec_file_path_format::COP,
    &spec_file_path_suffix::COP,
    &stubbed_mock::COP,
    &subject_declaration::COP,
    &subject_stub::COP,
    &undescriptive_literals_description::COP,
    &unspecified_exception::COP,
    &variable_definition::COP,
    &variable_name::COP,
    &verified_double_reference::COP,
    &verified_doubles::COP,
    &void_expect::COP,
    &yield_::COP,
];
