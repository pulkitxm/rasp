mod branches;
mod classes;
mod expressions;
mod overriding;

use super::Rule;

pub(super) const RULES: &[Rule] = &[
    branches::boolean_returns,
    classes::abstract_without_method,
    classes::instantiable_utility_class,
    classes::only_private_constructors,
    classes::protected_in_final_class,
    expressions::logic_inversion,
    expressions::simplified_ternary,
    overriding::useless,
];
