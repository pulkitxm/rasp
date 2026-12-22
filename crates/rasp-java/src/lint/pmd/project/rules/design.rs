mod classes;
mod complexity;
mod conditionals;
mod counts;
mod exceptions;
mod members;
mod metrics;

use super::super::Build;
use crate::lint::checkstyle::project::Options;

pub(super) const BUILDS: &[(&str, Build)] = &[
    ("AvoidDeeplyNestedIfStmts", conditionals::deeply_nested),
    ("AvoidRethrowingException", exceptions::rethrown),
    (
        "AvoidThrowingNewInstanceOfSameException",
        exceptions::wrapped_in_same_type,
    ),
    (
        "AvoidThrowingNullPointerException",
        exceptions::null_pointer_thrown,
    ),
    (
        "AvoidThrowingRawExceptionTypes",
        exceptions::raw_types_thrown,
    ),
    (
        "AvoidUncheckedExceptionsInSignatures",
        exceptions::unchecked_in_signature,
    ),
    ("CognitiveComplexity", complexity::cognitive),
    ("CollapsibleIfStatements", conditionals::collapsible),
    ("CouplingBetweenObjects", complexity::coupling),
    ("CyclomaticComplexity", complexity::cyclomatic),
    ("DataClass", classes::data),
    ("ExceptionAsFlowControl", exceptions::flow_control),
    ("ExcessiveImports", counts::imports),
    ("ExcessiveParameterList", counts::parameters),
    ("ExcessivePublicCount", counts::public_members),
    ("GodClass", classes::god),
    ("MutableStaticState", members::mutable_static),
    ("NPathComplexity", complexity::paths),
    ("NcssCount", complexity::statements),
    ("PublicMemberInNonPublicType", members::public_in_non_public),
    (
        "SignatureDeclareThrowsException",
        exceptions::general_exception_declared,
    ),
    (
        "SimplifyBooleanExpressions",
        conditionals::compared_to_boolean,
    ),
    ("SwitchDensity", conditionals::switch_density),
    ("TooManyFields", counts::fields),
    ("TooManyMethods", counts::methods),
    ("UseObjectForClearerAPI", counts::strings),
];

fn positive(options: &mut Options<'_>, name: &'static str, default: usize) -> usize {
    let number = options.number(name, default);
    if number == 0 {
        options.refuse(name);
    }
    number
}

fn number(value: usize) -> String {
    let digits = value.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}
