use super::super::super::errorprone;
use super::super::Build;

pub(super) const BUILDS: &[(&str, Build)] = &[
    ("AssignmentInOperand", errorprone::assignments_in_operands),
    ("AvoidCatchingGenericException", errorprone::generic_catches),
];
