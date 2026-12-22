mod classes;
mod expressions;

use super::Rule;

pub(super) const RULES: &[Rule] = &[
    classes::abstract_without_method,
    classes::instantiable_utility_class,
    classes::protected_in_final_class,
    expressions::logic_inversion,
    expressions::simplified_ternary,
];
