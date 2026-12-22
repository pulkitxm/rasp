mod catches;
mod declarations;
mod imports;
mod inlining;
mod lambdas;
mod naming;
mod parentheses;
mod qualifiers;
mod statements;

pub use parentheses::{Necessity, depth, needed, precedence};

use super::Rule;

pub(super) const RULES: &[Rule] = &[
    catches::extends_object,
    catches::identical,
    declarations::final_parameter_in_abstract_method,
    declarations::no_package,
    declarations::unnecessary_annotation_value,
    declarations::unnecessary_constructor,
    declarations::unnecessary_modifier,
    declarations::useless_qualified_this,
    imports::unnecessary,
    inlining::variables,
    lambdas::method_references,
    naming::classes,
    naming::dollar_signs,
    naming::methods,
    naming::package_case,
    naming::type_parameters,
    naming::variables,
    parentheses::useless,
    qualifiers::unnecessary,
    statements::braces,
    statements::empty_control_statement,
    statements::for_as_while,
    statements::unnecessary_return,
    statements::unnecessary_semicolon,
];
