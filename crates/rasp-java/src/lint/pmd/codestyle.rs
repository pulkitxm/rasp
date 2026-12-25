mod catches;
mod declarations;
mod imports;
mod inlining;
mod lambdas;
mod naming;
mod parentheses;
mod qualifiers;
mod statements;

pub use declarations::annotation_values;
pub use inlining::{inlined_variables, returned_variables};
pub use lambdas::reference_candidates;
pub use naming::{
    CAMEL, CONSTANT, Convention, check_name, class_names, local_names, method_names,
    parameter_names, type_parameter_names,
};
pub use parentheses::{Necessity, depth, needed, precedence, useless_parentheses};
pub use qualifiers::unnecessary_qualifiers;
pub use statements::{braces_required, empty_bodies};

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
