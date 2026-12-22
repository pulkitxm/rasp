mod conditions;
mod exceptions;
mod instances;
mod literals;
mod loops;
mod methods;
mod operators;
mod results;

use super::{Rule, singletons};

pub(super) const RULES: &[Rule] = &[
    conditions::labeled_in_switch,
    conditions::misplaced_null_check,
    conditions::unconditional_if,
    exceptions::caught_generic,
    exceptions::empty_catch,
    exceptions::instanceof_in_catch,
    exceptions::return_from_finally,
    exceptions::extends_throwable,
    instances::unreachable_class,
    literals::octal_escapes,
    literals::octal_values,
    loops::branching_as_last,
    loops::jumbled_incrementer,
    methods::clone_by_constructor,
    methods::declarations,
    methods::equals_names,
    methods::calls,
    methods::non_static_initializer,
    methods::single_method_singleton,
    operators::assignment_in_operand,
    operators::multiple_unary,
    results::unused,
    singletons::new_instances,
];
