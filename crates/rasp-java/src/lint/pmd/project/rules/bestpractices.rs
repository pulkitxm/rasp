mod arrays;
mod assignments;
mod calls;
mod classes;
mod frameworks;
mod imports;
mod internal;
mod loops;
mod nodes;
mod reassigning;
mod replacements;
mod switches;
mod tests;
mod varargs;

use super::super::{Build, Check};
use crate::lint::pmd::{File, Rule, Violation};

const fn never(_: &File<'_>, _: &mut Vec<Violation>) {}

fn plain(rule: Rule) -> Check {
    Box::new(rule)
}

pub(super) const BUILDS: &[(&str, Build)] = &[
    ("AbstractClassWithoutAbstractMethod", |_| {
        plain(classes::without_abstract_method)
    }),
    ("AccessorClassGeneration", |_| plain(never)),
    ("AccessorMethodGeneration", |_| plain(never)),
    ("ArrayIsStoredDirectly", arrays::stored_directly),
    ("AssertStatementInTest", |_| plain(tests::assert_statements)),
    ("AvoidPrintStackTrace", |_| plain(calls::print_stack_trace)),
    ("AvoidReassigningCatchVariables", |_| {
        plain(reassigning::catch_variables)
    }),
    ("AvoidReassigningLoopVariables", reassigning::loop_variables),
    ("AvoidReassigningParameters", |_| {
        plain(reassigning::parameters)
    }),
    ("ControlFlowInTest", tests::control_flow),
    ("EnumComparison", |_| plain(calls::enum_comparison)),
    ("ExhaustiveSwitchHasDefault", |_| {
        plain(switches::exhaustive_with_default)
    }),
    ("ForLoopVariableCount", loops::variable_count),
    ("ImplicitFunctionalInterface", |_| {
        plain(classes::implicit_functional)
    }),
    ("JUnit4SuitesShouldUseSuiteAnnotation", |_| {
        plain(frameworks::suite_methods)
    }),
    ("JUnitJupiterTestShouldBePackagePrivate", |_| {
        plain(frameworks::visible_jupiter_tests)
    }),
    ("JUnitUseExpected", |_| plain(tests::use_expected)),
    ("LabeledStatement", loops::labels),
    ("MethodReturnsInternalArray", |_| {
        plain(internal::exposed_arrays)
    }),
    ("OnDemandImport", imports::on_demand),
    ("RelianceOnDefaultCharset", |_| {
        plain(calls::default_charset)
    }),
    ("ReplaceEnumerationWithIterator", |_| {
        plain(replacements::enumerations)
    }),
    ("ReplaceHashtableWithMap", |_| {
        plain(replacements::hashtables)
    }),
    ("ReplaceJavaUtilVector", |_| plain(replacements::vectors)),
    ("SystemPrintln", |_| plain(calls::system_print)),
    ("TypeNameMismatch", |_| plain(classes::misplaced)),
    ("UnitTestAssertionsShouldIncludeMessage", |_| {
        plain(tests::without_message)
    }),
    ("UnitTestContainsTooManyAsserts", tests::too_many_asserts),
    ("UnitTestShouldIncludeAssert", tests::without_assert),
    ("UnitTestShouldUseAfterAnnotation", |_| {
        plain(frameworks::tear_down)
    }),
    ("UnitTestShouldUseBeforeAnnotation", |_| {
        plain(frameworks::set_up)
    }),
    (
        "UnitTestShouldUseTestAnnotation",
        frameworks::without_annotation,
    ),
    ("UnnecessaryVarargsArrayCreation", |_| {
        plain(varargs::explicit_arrays)
    }),
    ("UnnecessaryWarningSuppression", |_| {
        plain(classes::unnecessary_suppressions)
    }),
    ("UnusedAssignment", assignments::unused),
    ("UseEnumCollections", |_| {
        plain(replacements::enum_collections)
    }),
    ("UseTryWithResources", calls::explicit_close),
    ("UseVarargs", |_| plain(varargs::array_parameters)),
    ("WhileLoopWithLiteralBoolean", |_| {
        plain(loops::literal_conditions)
    }),
];
