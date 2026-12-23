use crate::ast::{Class, ClassKind, Data, Id, Method};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::testing::{is_jupiter_class, is_jupiter_method};
use crate::lint::pmd::tree::{self, Visibility};
use crate::lint::pmd::typing::{declared_nodes, is_annotated};
use crate::lint::pmd::{File, Violation};

const AFTER: Kind = ("UnitTestShouldUseAfterAnnotation", 3);
const BEFORE: Kind = ("UnitTestShouldUseBeforeAnnotation", 3);
const PRIVATE: Kind = ("JUnitJupiterTestShouldBePackagePrivate", 3);
const SUITE: Kind = ("JUnit4SuitesShouldUseSuiteAnnotation", 3);
const TEST: Kind = ("UnitTestShouldUseTestAnnotation", 3);

const TESTS: &[&str] = &[
    "org.junit.Test",
    "org.junit.jupiter.api.Test",
    "org.testng.annotations.Test",
];
const SPECIAL_TESTS: &[&str] = &[
    "org.junit.jupiter.api.RepeatedTest",
    "org.junit.jupiter.api.TestFactory",
    "org.junit.jupiter.api.TestTemplate",
    "org.junit.jupiter.params.ParameterizedTest",
];
const CLEANING: &[&str] = &[
    "org.junit.After",
    "org.junit.jupiter.api.AfterEach",
    "org.junit.jupiter.api.AfterAll",
    "org.testng.annotations.AfterClass",
    "org.testng.annotations.AfterMethod",
];
const PREPARING: &[&str] = &[
    "org.junit.Before",
    "org.junit.jupiter.api.BeforeEach",
    "org.junit.jupiter.api.BeforeAll",
    "org.testng.annotations.BeforeMethod",
    "org.testng.annotations.BeforeClass",
];

fn declared<'f, 's>(
    file: &'f File<'s>,
    class: &'f Class<'s>,
) -> impl Iterator<Item = (Id, &'f Method<'s>)> {
    let methods = class
        .members
        .iter()
        .filter_map(|id| Some((*id, tree::method(file, *id)?)));
    methods.filter(|(_, method)| !method.constructor)
}

pub(super) fn tear_down(file: &File<'_>, found: &mut Vec<Violation>) {
    let message = "Apply the correct annotation if this method is used to clean up the tests";
    unannotated(file, "tearDown", CLEANING, (AFTER, message), found);
}

pub(super) fn set_up(file: &File<'_>, found: &mut Vec<Violation>) {
    let message = "Apply the correct annotation if this method is used to set up the tests";
    unannotated(file, "setUp", PREPARING, (BEFORE, message), found);
}

fn unannotated(
    file: &File<'_>,
    name: &str,
    expected: &[&str],
    (rule, message): (Kind, &str),
    found: &mut Vec<Violation>,
) {
    for (_, class) in tree::classes(file) {
        let is_wanted = |id: Id, method: &Method<'_>| {
            method.name == name && method.params.is_empty() && !is_annotated(file, id, expected)
        };
        let mut wanted = declared(file, class)
            .filter(|(id, method)| is_wanted(*id, method))
            .peekable();
        if wanted.peek().is_some()
            && declared(file, class).any(|(id, _)| is_annotated(file, id, TESTS))
        {
            for (id, _) in wanted {
                report(file, found, rule, tree::name_span(file, id), message);
            }
        }
    }
}

pub(super) fn without_annotation(options: &mut Options<'_>) -> Check {
    let pattern = options.pattern("testClassPattern", "Test");
    Box::new(move |file, found| {
        for (id, class) in tree::classes(file) {
            let is_declared = matches!(class.kind, ClassKind::Class | ClassKind::Interface)
                && !class.name.is_empty();
            if !is_declared
                || !pattern.finds(class.name)
                    && !file.types().is_class_a(id, "junit.framework.TestCase")
            {
                continue;
            }
            for (id, method) in declared(file, class) {
                if method.name.starts_with("test")
                    && tree::visibility(file, id) == Visibility::Public
                    && !is_annotated(file, id, TESTS)
                    && !is_annotated(file, id, SPECIAL_TESTS)
                {
                    let message = "Unit tests should use the @Test annotation or wont be run. In case of JUnit Jupiter, test methods might use @RepeatedTest, @TestFactory, @TestTemplate or @ParameterizedTest annotations instead.";
                    report(file, found, TEST, tree::name_span(file, id), message);
                }
            }
        }
    })
}

pub(super) fn suite_methods(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, method) in tree::methods(file) {
        let Some(ty) = method.return_type.filter(|_| method.name == "suite") else {
            continue;
        };
        if matches!(file.data(ty), Data::ArrayType { .. })
            || !types.is_a(ty, "junit.framework.Test")
        {
            continue;
        }
        let adapts = |id: Id| {
            matches!(file.data(id), Data::Return { expr: Some(expr) }
                if types.is_a(tree::strip(file, *expr), "junit.framework.JUnit4TestAdapter"))
        };
        if !tree::descendants(file, id, true).into_iter().any(adapts) {
            let message = "JUnit 4 indicates test suites via annotations, not the suite method.";
            report(file, found, SUITE, tree::name_span(file, id), message);
        }
    }
}

pub(super) fn visible_jupiter_tests(file: &File<'_>, found: &mut Vec<Violation>) {
    let mut nodes = None;
    let message = "JUnit 5 tests should be package-private.";
    for (id, class) in tree::classes(file) {
        let is_visible = |id: Id| {
            matches!(
                tree::visibility(file, id),
                Visibility::Public | Visibility::Protected
            )
        };
        if is_visible(id)
            && is_jupiter_class(
                file,
                nodes.get_or_insert_with(|| declared_nodes(file)),
                id,
                class,
            )
        {
            report(file, found, PRIVATE, tree::name_span(file, id), message);
        }
        if tree::is_interface(class) {
            continue;
        }
        for (id, _) in declared(file, class) {
            if is_visible(id) && is_jupiter_method(file, id) {
                report(file, found, PRIVATE, tree::name_span(file, id), message);
            }
        }
    }
}
