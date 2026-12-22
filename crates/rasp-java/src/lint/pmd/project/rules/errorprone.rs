mod branches;
mod calls;
mod constructors;
mod exceptions;
mod finalizers;
mod literals;
mod logging;
mod names;
mod nulls;
mod serialization;
mod shared;
mod testing;
mod usages;
mod varargs;

use super::super::super::errorprone;
use super::super::Build;

pub(super) const BUILDS: &[(&str, Build)] = &[
    ("AssertEqualsArgumentOrder", |_| {
        Box::new(calls::assertion_order)
    }),
    ("AssignmentInOperand", errorprone::assignments_in_operands),
    ("AvoidAssertAsIdentifier", |_| Box::new(|_, _| {})),
    (
        "AvoidBranchingStatementAsLastInLoop",
        errorprone::chosen_branching_as_last,
    ),
    ("AvoidCallingFinalize", |_| Box::new(finalizers::called)),
    ("AvoidCatchingGenericException", errorprone::generic_catches),
    ("AvoidCatchingNPE", |_| Box::new(exceptions::null_pointers)),
    ("AvoidCatchingThrowable", |_| {
        Box::new(exceptions::throwables)
    }),
    ("AvoidDuplicateLiterals", literals::duplicates),
    ("AvoidEnumAsIdentifier", |_| Box::new(|_, _| {})),
    ("AvoidFieldNameMatchingMethodName", |_| {
        Box::new(names::fields_like_methods)
    }),
    ("AvoidFieldNameMatchingTypeName", |_| {
        Box::new(names::fields_like_types)
    }),
    ("AvoidLiteralsInIfCondition", literals::in_conditions),
    ("AvoidLosingExceptionInformation", |_| {
        Box::new(exceptions::lost_information)
    }),
    ("AvoidUsingOctalValues", errorprone::all_octal_values),
    ("CallSuperFirst", |_| Box::new(usages::super_first)),
    ("CallSuperLast", |_| Box::new(usages::super_last)),
    ("CheckSkipResult", |_| Box::new(calls::skipped)),
    ("CloseResource", errorprone::chosen_unclosed),
    ("CompareObjectsWithEquals", errorprone::objects),
    ("ConfusingArgumentToVarargsMethod", |_| {
        Box::new(varargs::confusing)
    }),
    ("ConstructorCallsOverridableMethod", |_| {
        Box::new(constructors::overridable_calls)
    }),
    ("DetachedTestCase", |_| Box::new(testing::detached)),
    ("DoNotHardCodeSDCard", |_| Box::new(literals::sd_card)),
    ("DoNotTerminateVM", |_| Box::new(calls::terminations)),
    ("DoNotThrowExceptionInFinally", |_| {
        Box::new(exceptions::thrown_in_finally)
    }),
    ("DontImportSun", |_| Box::new(calls::sun_imports)),
    ("EmptyCatchBlock", errorprone::empty_catches),
    ("FinalizeDoesNotCallSuperFinalize", |_| {
        Box::new(finalizers::forgotten)
    }),
    ("FinalizeOnlyCallsSuperFinalize", |_| {
        Box::new(finalizers::useless)
    }),
    ("FinalizeOverloaded", |_| Box::new(finalizers::overloaded)),
    ("FinalizeShouldBeProtected", |_| {
        Box::new(finalizers::visible)
    }),
    ("IdenticalConditionalBranches", |_| {
        Box::new(branches::identical)
    }),
    ("InvalidLogMessageFormat", |_| Box::new(logging::formats)),
    ("JUnitJupiterTestNoPrivateModifier", |_| {
        Box::new(testing::private_tests)
    }),
    ("JUnitSpelling", |_| Box::new(testing::spelling)),
    ("JUnitStaticSuite", |_| Box::new(testing::suites)),
    ("LongLiteralEndingWithLowercaseL", |_| {
        Box::new(literals::lowercase_long)
    }),
    ("MethodWithSameNameAsEnclosingClass", |_| {
        Box::new(names::methods_like_classes)
    }),
    ("MissingSerialVersionUID", |_| {
        Box::new(usages::serial_versions)
    }),
    (
        "MissingStaticMethodInNonInstantiatableClass",
        errorprone::unreachable_classes,
    ),
    ("MoreThanOneLogger", |_| Box::new(usages::loggers)),
    ("NonSerializableClass", serialization::fields),
    ("NullAssignment", |_| Box::new(nulls::assigned)),
    ("ProperLogger", errorprone::chosen_loggers),
    ("ReplaceJavaUtilCalendar", |_| Box::new(usages::calendars)),
    ("ReplaceJavaUtilDate", |_| Box::new(usages::dates)),
    ("SimpleDateFormatNeedsLocale", |_| {
        Box::new(calls::date_formats)
    }),
    ("StaticEJBFieldShouldBeFinal", |_| {
        Box::new(usages::bean_fields)
    }),
    ("StringBufferInstantiationWithChar", |_| {
        Box::new(calls::buffers_with_char)
    }),
    ("TestClassWithoutTestCases", testing::without_tests),
    ("UnnecessaryBooleanAssertion", |_| {
        Box::new(calls::boolean_assertions)
    }),
    ("UnnecessaryCaseChange", |_| Box::new(calls::case_changes)),
    ("UnsupportedJdkApiUsage", |_| Box::new(calls::internal_api)),
    ("UseCorrectExceptionLogging", |_| {
        Box::new(exceptions::logged)
    }),
    ("UseProperClassLoader", |_| Box::new(calls::class_loaders)),
    ("UselessOperationOnImmutable", |_| {
        Box::new(calls::on_immutable)
    }),
    ("UselessPureMethodCall", |_| {
        Box::new(calls::pure_statements)
    }),
    ("WrongTestAnnotation", testing::wrong_annotations),
];
