mod declarations;
mod naming;
mod statements;

use super::Rule;

pub(super) const RULES: &[Rule] = &[
    declarations::final_parameter_in_abstract_method,
    declarations::no_package,
    declarations::unnecessary_annotation_value,
    declarations::unnecessary_constructor,
    declarations::unnecessary_modifier,
    declarations::useless_qualified_this,
    naming::classes,
    naming::dollar_signs,
    naming::methods,
    naming::package_case,
    naming::type_parameters,
    naming::variables,
    statements::braces,
    statements::empty_control_statement,
    statements::for_as_while,
    statements::unnecessary_return,
    statements::unnecessary_semicolon,
];
