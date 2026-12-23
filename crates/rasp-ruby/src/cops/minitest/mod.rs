mod assert_empty;
mod assert_empty_literal;
mod assert_equal;
mod assert_in_delta;
mod assert_includes;
mod assert_instance_of;
mod assert_kind_of;
mod assert_match;
mod assert_nil;
mod assert_operator;
mod assert_output;
mod assert_path_exists;
mod assert_predicate;
mod assert_raises_compound_body;
mod assert_raises_with_regexp_argument;
mod assert_respond_to;
mod assert_same;
mod assert_silent;
mod assert_truthy;
mod assert_with_expected_argument;
mod assertion_in_lifecycle_hook;
mod comparison_rule;
mod duplicate_test_run;
mod empty_line_before_assertion_methods;
mod empty_rule;
mod exploration;
mod focus;
mod global_expectations;
mod in_delta_rule;
mod instance_rule;
mod last_match;
mod lifecycle_hooks_order;
mod literal_as_actual_argument;
mod multiple_assertions;
mod nil_rule;
mod no_assertions;
mod no_test_cases;
mod non_executable_test_method;
mod non_public_test_method;
mod operator_rule;
mod path_rule;
mod predicate_rule;
mod preference;
mod redundant_message_argument;
mod refute_empty;
mod refute_equal;
mod refute_false;
mod refute_in_delta;
mod refute_includes;
mod refute_instance_of;
mod refute_kind_of;
mod refute_match;
mod refute_nil;
mod refute_operator;
mod refute_path_exists;
mod refute_predicate;
mod refute_respond_to;
mod refute_same;
mod return_in_test_method;
mod same_rule;
mod skip_ensure;
mod skip_without_reason;
mod target_rule;
mod test_file_name;
mod test_method_name;
mod unreachable_assertion;
mod unspecified_exception;
mod useless_assertion;

use crate::cop::CopDef;

pub static COPS: &[&CopDef] = &[
    &assert_empty::COP,
    &assert_empty_literal::COP,
    &assert_equal::COP,
    &assert_in_delta::COP,
    &assert_includes::COP,
    &assert_instance_of::COP,
    &assert_kind_of::COP,
    &assert_match::COP,
    &assert_nil::COP,
    &assert_operator::COP,
    &assert_output::COP,
    &assert_path_exists::COP,
    &assert_predicate::COP,
    &assert_raises_compound_body::COP,
    &assert_raises_with_regexp_argument::COP,
    &assert_respond_to::COP,
    &assert_same::COP,
    &assert_silent::COP,
    &assert_truthy::COP,
    &assert_with_expected_argument::COP,
    &assertion_in_lifecycle_hook::COP,
    &duplicate_test_run::COP,
    &empty_line_before_assertion_methods::COP,
    &focus::COP,
    &global_expectations::COP,
    &lifecycle_hooks_order::COP,
    &literal_as_actual_argument::COP,
    &multiple_assertions::COP,
    &no_assertions::COP,
    &no_test_cases::COP,
    &non_executable_test_method::COP,
    &non_public_test_method::COP,
    &redundant_message_argument::COP,
    &refute_empty::COP,
    &refute_equal::COP,
    &refute_false::COP,
    &refute_in_delta::COP,
    &refute_includes::COP,
    &refute_instance_of::COP,
    &refute_kind_of::COP,
    &refute_match::COP,
    &refute_nil::COP,
    &refute_operator::COP,
    &refute_path_exists::COP,
    &refute_predicate::COP,
    &refute_respond_to::COP,
    &refute_same::COP,
    &return_in_test_method::COP,
    &skip_ensure::COP,
    &skip_without_reason::COP,
    &test_file_name::COP,
    &test_method_name::COP,
    &unreachable_assertion::COP,
    &unspecified_exception::COP,
    &useless_assertion::COP,
];
