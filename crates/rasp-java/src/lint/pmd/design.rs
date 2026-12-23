mod branches;
mod classes;
mod expressions;
mod fields;
mod overriding;

pub(super) use overriding::useless_overriding;

use super::{Rule, conditionals};

pub(super) const RULES: &[Rule] = &[
    branches::boolean_returns,
    classes::abstract_without_method,
    classes::extends_error,
    classes::instantiable_utility_class,
    classes::only_private_constructors,
    classes::protected_in_final_class,
    conditionals::null_checks_with_instanceof,
    expressions::logic_inversion,
    expressions::simplified_ternary,
    fields::constant_instance_field,
    overriding::useless,
];
