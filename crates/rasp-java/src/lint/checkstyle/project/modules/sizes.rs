mod counts;
mod lengths;

use super::super::Build;

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("AnonInnerLength", lengths::anonymous_class),
    ("ExecutableStatementCount", counts::statements),
    ("FileLength", lengths::file),
    ("LambdaBodyLength", lengths::lambda),
    ("LineLength", lengths::line),
    ("MethodCount", counts::methods),
    ("MethodLength", lengths::method),
    ("OuterTypeNumber", counts::outer_types),
    ("ParameterNumber", counts::parameters),
    ("RecordComponentNumber", counts::record_components),
];
