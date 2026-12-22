mod accessor_method_name;
mod ascii_identifiers;
mod binary_operator_parameter_name;
mod block_forwarding;
mod block_parameter_name;
mod class_and_module_camel_case;
mod constant_name;
mod file_name;
mod heredoc_delimiter_case;
mod heredoc_delimiter_naming;
mod inclusive_language;
mod memoized_instance_variable_name;
mod method_name;
mod method_parameter_name;
mod predicate_method;
mod predicate_prefix;
mod rescued_exceptions_variable_name;
mod variable_name;
mod variable_number;

use crate::cop::CopDef;

pub static COPS: &[&CopDef] = &[
    &accessor_method_name::COP,
    &ascii_identifiers::COP,
    &block_forwarding::COP,
    &block_parameter_name::COP,
    &class_and_module_camel_case::COP,
    &constant_name::COP,
    &file_name::COP,
    &heredoc_delimiter_case::COP,
    &heredoc_delimiter_naming::COP,
    &inclusive_language::COP,
    &memoized_instance_variable_name::COP,
    &method_name::COP,
    &method_parameter_name::COP,
    &binary_operator_parameter_name::COP,
    &predicate_method::COP,
    &predicate_prefix::COP,
    &rescued_exceptions_variable_name::COP,
    &variable_name::COP,
    &variable_number::COP,
];
