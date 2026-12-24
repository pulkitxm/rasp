mod assignments;
mod collections;
mod comparisons;
mod conditions;
mod exceptions;
mod instances;
mod invocations;
mod literals;
mod loops;
mod methods;
mod operators;
mod overrides;
mod resources;
mod results;
mod settings;

use super::{Rule, singletons};
pub(super) use assignments::chosen_loggers;
pub(super) use comparisons::objects;
pub(super) use exceptions::{empty_catches, generic_catches};
pub(super) use instances::unreachable_classes;
pub(super) use literals::all_octal_values;
pub(super) use loops::chosen_branching_as_last;
pub(super) use operators::assignments_in_operands;
pub(super) use resources::chosen_unclosed;
pub(super) use results::{PURE, is_pure};
pub(super) use settings::list;

pub(super) const RULES: &[Rule] = &[
    assignments::float_indices,
    assignments::idempotent,
    assignments::loggers,
    assignments::to_static_fields,
    collections::type_mismatch,
    comparisons::broken_null_check,
    comparisons::not_a_number,
    comparisons::references,
    comparisons::unused_null_check,
    conditions::labeled_in_switch,
    conditions::misplaced_null_check,
    conditions::unconditional_if,
    exceptions::caught_generic,
    exceptions::empty_catch,
    exceptions::extends_throwable,
    exceptions::instanceof_in_catch,
    exceptions::return_from_finally,
    instances::unreachable_class,
    invocations::invocations,
    literals::octal_escapes,
    literals::octal_values,
    loops::branching_as_last,
    loops::jumbled_incrementer,
    methods::calls,
    methods::clone_by_constructor,
    methods::declarations,
    methods::equals_names,
    methods::non_static_initializer,
    methods::single_method_singleton,
    operators::assignment_in_operand,
    operators::multiple_unary,
    overrides::clone_without_interface,
    overrides::equals_and_hash_code,
    resources::unclosed,
    results::unused,
    singletons::new_instances,
];
