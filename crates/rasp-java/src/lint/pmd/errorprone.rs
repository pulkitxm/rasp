mod conditions;
mod exceptions;
mod literals;
mod loops;
mod methods;
mod operators;

use super::Rule;

pub(super) const RULES: &[Rule] = &[
    conditions::labeled_in_switch,
    conditions::misplaced_null_check,
    conditions::unconditional_if,
    exceptions::empty_catch,
    exceptions::instanceof_in_catch,
    exceptions::return_from_finally,
    literals::octal_escapes,
    literals::octal_values,
    loops::branching_as_last,
    loops::jumbled_incrementer,
    methods::declarations,
    methods::calls,
    methods::non_static_initializer,
    methods::single_method_singleton,
    operators::assignment_in_operand,
    operators::multiple_unary,
];
