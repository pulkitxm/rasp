use super::shared::dotted;
use crate::ast::{Class, ClassKind, Data, Flags, Id, Method};
use crate::lint::checkstyle::project::{Options, Pattern};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::testing::{
    JUNIT4, JUPITER, NESTED, TESTNG, has_tests, is_junit3, is_junit3_method, is_junit4_method,
    is_jupiter_method, is_void,
};
use crate::lint::pmd::tree::{self, Visibility};
use crate::lint::pmd::typing::{declared_nodes, is_annotated};
use crate::lint::pmd::{File, Violation};

const ANNOTATION: Kind = ("WrongTestAnnotation", 1);
const DETACHED: Kind = ("DetachedTestCase", 3);
const EMPTY: Kind = ("TestClassWithoutTestCases", 3);
const HIDDEN: Kind = ("JUnitJupiterTestNoPrivateModifier", 3);
const SPELLING: Kind = ("JUnitSpelling", 3);
const SUITE: Kind = ("JUnitStaticSuite", 3);

const NAMES: &str = "^(?:.*\\.)?Test[^\\.]*$|^(?:.*\\.)?.*Tests?$|^(?:.*\\.)?.*TestCase$";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Framework {
    Jupiter,
    JUnit4,
    TestNg,
}

impl Framework {
    const ALL: [Self; 3] = [Self::Jupiter, Self::JUnit4, Self::TestNg];

    const fn name(self) -> &'static str {
        match self {
            Self::Jupiter => "JUnit Jupiter",
            Self::JUnit4 => "JUnit 4",
            Self::TestNg => "TestNG",
        }
    }

    const fn annotations(
        self,
    ) -> (
        &'static [&'static str],
        &'static str,
        &'static [&'static str],
    ) {
        match self {
            Self::Jupiter => (
                JUPITER,
                "org.junit.jupiter.api",
                &["BeforeEach", "BeforeAll", "AfterEach", "AfterAll"],
            ),
            Self::JUnit4 => (
                JUNIT4,
                "org.junit",
                &["Before", "BeforeClass", "After", "AfterClass"],
            ),
            Self::TestNg => (
                TESTNG,
                "org.testng.annotations",
                &[
                    "AfterClass",
                    "AfterGroups",
                    "AfterMethod",
                    "AfterSuite",
                    "AfterTest",
                    "BeforeClass",
                    "BeforeGroups",
                    "BeforeMethod",
                    "BeforeSuite",
                    "BeforeTest",
                ],
            ),
        }
    }

    fn owns(self, file: &File<'_>, ty: Id) -> bool {
        let Some(simple) = tree::simple_name(file, ty) else {
            return false;
        };
        let (tests, package, others) = self.annotations();
        let is_a = |name: &str| file.types().is_a(ty, name);
        tests
            .iter()
            .any(|name| name.ends_with(simple) && is_a(name))
            || others.contains(&simple) && is_a(&format!("{package}.{simple}"))
    }
}

pub(super) fn wrong_annotations(options: &mut Options<'_>) -> Check {
    let names = options.words("testFrameworks", "jUnitJupiter");
    let mut allowed = Vec::new();
    for name in names {
        match name.as_str() {
            "jUnitJupiter" => allowed.push(Framework::Jupiter),
            "jUnit4" => allowed.push(Framework::JUnit4),
            "testNG" => allowed.push(Framework::TestNg),
            _ => options.refuse("testFrameworks"),
        }
    }
    Box::new(move |file, found| annotations(file, &allowed, found))
}

fn annotations(file: &File<'_>, allowed: &[Framework], found: &mut Vec<Violation>) {
    let wanted: Vec<&str> = allowed.iter().map(|framework| framework.name()).collect();
    let wanted = wanted.join(", ");
    for (id, node) in file.nodes() {
        let Data::Annotation { ty, .. } = node.data else {
            continue;
        };
        for framework in Framework::ALL {
            if allowed.contains(&framework) || !framework.owns(file, ty) {
                continue;
            }
            let types = file.types();
            let binary = types
                .class_of(types.type_of(ty))
                .map_or_else(|| dotted(file, ty), |class| types.class(class).binary);
            let message = format!(
                "The annotation {binary} is from {}, your codebase is using {wanted}.",
                framework.name()
            );
            report(file, found, ANNOTATION, tree::span(file, id), message);
        }
    }
}

type Owned<'f, 's> = (Id, &'f Method<'s>);

fn declarations<'f, 's>(file: &'f File<'s>) -> impl Iterator<Item = (Id, &'f Class<'s>)> {
    let is_wanted = |class: &Class<'_>| {
        matches!(class.kind, ClassKind::Class | ClassKind::Interface) && !class.name.is_empty()
    };
    tree::classes(file).filter(move |(_, class)| is_wanted(class))
}

fn methods<'f, 's>(
    file: &'f File<'s>,
    class: &'f Class<'s>,
) -> impl Iterator<Item = Owned<'f, 's>> {
    class.members.iter().filter_map(|member| {
        let method = tree::method(file, *member)?;
        (!method.constructor).then_some((*member, method))
    })
}

pub(super) fn detached(file: &File<'_>, found: &mut Vec<Violation>) {
    let is_test = |(id, method): Owned<'_, '_>| {
        let is_junit = !tree::effective(file, id).contains(Flags::STATIC)
            && method.body.is_some()
            && (is_jupiter_method(file, id)
                || is_junit4_method(file, id)
                || is_junit3_method(file, id, method));
        is_junit || is_annotated(file, id, TESTNG)
    };
    let hidden = [
        Flags::STATIC,
        Flags::PRIVATE,
        Flags::PROTECTED,
        Flags::ABSTRACT,
    ];
    for (_, class) in declarations(file) {
        if !methods(file, class).any(is_test) {
            continue;
        }
        for (id, method) in methods(file, class) {
            let flags = tree::effective(file, id);
            if method.params.is_empty()
                && is_void(file, method)
                && !hidden.iter().any(|flag| flags.contains(*flag))
                && tree::annotations(file, method.modifiers).is_empty()
            {
                let message = "Probable detached JUnit test case.";
                report(file, found, DETACHED, tree::name_span(file, id), message);
            }
        }
    }
}

pub(super) fn private_tests(file: &File<'_>, found: &mut Vec<Violation>) {
    let nodes = declared_nodes(file);
    let message = "JUnit tests cannot be private";
    for (id, class) in declarations(file) {
        let is_test = tree::visibility(file, id) == Visibility::Private
            && class.kind == ClassKind::Class
            && !tree::explicit(file, id, Flags::ABSTRACT)
            && tree::effective(file, id).contains(Flags::STATIC)
            && has_tests(file, &nodes, id, &[JUPITER]);
        if is_test {
            report(file, found, HIDDEN, tree::name_span(file, id), message);
        }
    }
    for (id, method) in tree::methods(file) {
        if !method.constructor
            && tree::visibility(file, id) == Visibility::Private
            && is_jupiter_method(file, id)
        {
            report(file, found, HIDDEN, tree::name_span(file, id), message);
        }
    }
}

pub(super) fn spelling(file: &File<'_>, found: &mut Vec<Violation>) {
    let is_wrong = |name: &str| {
        ["setUp", "tearDown"]
            .iter()
            .any(|wanted| name != *wanted && name.eq_ignore_ascii_case(wanted))
    };
    for (id, class) in declarations(file) {
        for (method_id, method) in methods(file, class) {
            if method.params.is_empty() && is_wrong(method.name) && is_junit3(file, id, class) {
                let message =
                    "You may have misspelled a JUnit framework method (setUp or tearDown)";
                let span = tree::name_span(file, method_id);
                report(file, found, SPELLING, span, message);
            }
        }
    }
}

pub(super) fn suites(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, class) in declarations(file) {
        let suite = methods(file, class)
            .find(|(_, method)| method.name == "suite" && method.params.is_empty());
        let Some((method, _)) = suite.filter(|_| is_junit3(file, id, class)) else {
            continue;
        };
        if tree::visibility(file, method) != Visibility::Public
            || !tree::effective(file, method).contains(Flags::STATIC)
        {
            let message = "You have a suite() method that is not both public and static, so JUnit wont call it to get your TestSuite.  Is that what you wanted to do?";
            report(file, found, SUITE, tree::name_span(file, method), message);
        }
    }
}

pub(super) fn without_tests(options: &mut Options<'_>) -> Check {
    let is_disabled = options.given("testClassPattern").is_some_and(str::is_empty);
    let pattern = options.pattern("testClassPattern", NAMES);
    let pattern = (!is_disabled).then_some(pattern);
    Box::new(move |file, found| empty_classes(file, pattern.as_ref(), found))
}

fn empty_classes(file: &File<'_>, pattern: Option<&Pattern>, found: &mut Vec<Violation>) {
    let nodes = declared_nodes(file);
    for (id, class) in declarations(file) {
        let is_empty = if is_junit3(file, id, class) {
            !methods(file, class).any(|(id, method)| {
                method.name.starts_with("test")
                    && is_void(file, method)
                    && tree::visibility(file, id) == Visibility::Public
            })
        } else if is_annotated(file, id, NESTED) {
            !has_tests(file, &nodes, id, &[JUPITER])
        } else {
            is_named_like_test(file, id, class, pattern)
                && !has_tests(file, &nodes, id, &[JUNIT4, JUPITER, TESTNG])
        };
        if is_empty {
            let name = class.name;
            let message =
                format!("The class '{name}' might be a test class, but it contains no test cases.");
            report(file, found, EMPTY, tree::name_span(file, id), message);
        }
    }
}

fn is_named_like_test(
    file: &File<'_>,
    id: Id,
    class: &Class<'_>,
    pattern: Option<&Pattern>,
) -> bool {
    let Some(pattern) = pattern else {
        return false;
    };
    let types = file.types();
    class.kind == ClassKind::Class
        && !tree::explicit(file, id, Flags::ABSTRACT)
        && types
            .declared_class(id)
            .and_then(|class| types.class(class).canonical)
            .is_some_and(|name| pattern.finds(&name))
}
