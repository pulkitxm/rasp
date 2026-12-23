use crate::ast::{Data, Id, Method};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::testing::{
    is_assertion_owner, is_configuring_method, is_junit_method, is_junit4_method, is_nested_class,
    is_test_method, is_testng_method,
};
use crate::lint::pmd::typing::annotation;
use crate::lint::pmd::{File, Violation, tree};

use super::nodes::is_loop;

const ASSERT: Kind = ("AssertStatementInTest", 3);
const EXPECTED: Kind = ("JUnitUseExpected", 3);
const FLOW: Kind = ("ControlFlowInTest", 3);
const MESSAGE: Kind = ("UnitTestAssertionsShouldIncludeMessage", 3);
const MISSING: Kind = ("UnitTestShouldIncludeAssert", 3);
const TOO_MANY: Kind = ("UnitTestContainsTooManyAsserts", 3);

const BARE: [&str; 12] = [
    "_#assertEquals(_,_)",
    "_#assertTrue(_)",
    "_#assertFalse(_)",
    "_#assertSame(_,_)",
    "_#assertNotSame(_,_)",
    "_#assertNull(_)",
    "_#assertNotNull(_)",
    "_#assertArrayEquals(_,_)",
    "_#assertThat(_,_)",
    "_#fail()",
    "_#assertEquals(float,float,float)",
    "_#assertEquals(double,double,double)",
];
const SOFT: [&str; 3] = [
    "org.assertj.core.api.StandardSoftAssertionsProvider",
    "org.assertj.core.api.Java6StandardSoftAssertionsProvider",
    "org.assertj.core.api.AbstractSoftAssertions",
];

fn tests<'f, 's>(file: &'f File<'s>) -> impl Iterator<Item = (Id, &'f Method<'s>, Id)> {
    tree::methods(file).filter_map(|(id, method)| {
        let body = method.body.filter(|_| is_test_method(file, id, method))?;
        Some((id, method, body))
    })
}

pub(super) fn assert_statements(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in tree::methods(file) {
        let Some(body) = method.body else {
            continue;
        };
        if !is_test_method(file, id, method) && !is_configuring_method(file, id, method) {
            continue;
        }
        for id in tree::descendants(file, body, false) {
            if matches!(file.data(id), Data::Assert { .. }) {
                let message = "Assert statements should not be used in test code.";
                report(file, found, ASSERT, tree::span(file, id), message);
            }
        }
    }
}

pub(super) fn control_flow(options: &mut Options<'_>) -> Check {
    let allows_loops = options.flag("allowLoops", true);
    Box::new(move |file, found| {
        for (_, _, body) in tests(file) {
            file.ast.walk(body, &mut |id, _| {
                let data = file.data(id);
                if is_control_flow(data) || !allows_loops && is_loop(data) {
                    let message = "Control flow in a test can obscure its assertions";
                    report(file, found, FLOW, tree::location(file, id), message);
                }
                !matches!(data, Data::Class(_))
            });
        }
    })
}

const fn is_control_flow(data: &Data<'_>) -> bool {
    match data {
        Data::If { .. }
        | Data::Conditional { .. }
        | Data::Switch { .. }
        | Data::SwitchExpression { .. }
        | Data::Throw { .. } => true,
        Data::Try {
            resources, catches, ..
        } => resources.is_empty() || !catches.is_empty(),
        _ => false,
    }
}

pub(super) fn use_expected(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in tree::methods(file) {
        let Some(body) = method.body.filter(|_| is_junit_method(file, id, method)) else {
            continue;
        };
        for id in tree::descendants(file, body, false) {
            if is_failing_try(file, id) {
                let message = "In JUnit4, use the @Test(expected) annotation to denote tests that should throw exceptions";
                report(file, found, EXPECTED, tree::span(file, id), message);
            }
        }
    }
}

fn is_failing_try(file: &File<'_>, id: Id) -> bool {
    let Data::Try { block, catches, .. } = file.data(id) else {
        return false;
    };
    let last = tree::block(file, *block).and_then(<[Id]>::last);
    let fails = last.is_some_and(|last| match file.data(*last) {
        Data::Throw { .. } => true,
        Data::ExpressionStatement { expr } => {
            matches!(tree::called(file, *expr), Some((_, "fail", _)))
        }
        _ => false,
    });
    fails
        && catches.iter().any(|catch| {
            matches!(file.data(*catch), Data::Catch { block, .. }
                if tree::block(file, *block).is_some_and(<[Id]>::is_empty))
        })
}

pub(super) fn without_message(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, _) in file.nodes() {
        let Some((_, name, _)) = tree::called(file, id) else {
            continue;
        };
        if (name.starts_with("assert") || name == "fail")
            && is_assertion_owner(file, types.call(id).sig.owner)
            && BARE.iter().any(|signature| types.matches(id, signature))
        {
            let message = "Unit test assertions should include a message";
            report(file, found, MESSAGE, tree::location(file, id), message);
        }
    }
}

fn is_soft(file: &File<'_>, call: Id) -> bool {
    let owner = file.types().call(call).sig.owner;
    SOFT.iter()
        .any(|name| file.types().is_subtype_of(owner, name))
}

fn is_assertion(file: &File<'_>, call: Id, extra: &[String]) -> bool {
    let Some((target, name, _)) = tree::called(file, call) else {
        return false;
    };
    let expects = |target: Id| {
        let target = tree::strip(file, target);
        file.types()
            .is_a(target, "org.junit.rules.ExpectedException")
    };
    extra.iter().any(|known| known == name)
        || name.starts_with("check")
        || name.starts_with("verify")
        || matches!(name, "fail" | "failWith")
        || matches!(name, "assertAll" | "assertSoftly")
        || name.starts_with("assert") && !is_soft(file, call)
        || name == "expect" && target.is_some_and(expects)
}

pub(super) fn too_many_asserts(options: &mut Options<'_>) -> Check {
    let most = options.number("maximumAsserts", 1);
    if most == 0 {
        options.refuse("maximumAsserts");
    }
    let extra = options.words("extraAssertMethodNames", "");
    Box::new(move |file, found| {
        for (id, _, body) in tests(file) {
            let calls = tree::descendants(file, body, false).into_iter();
            if calls
                .filter(|call| is_assertion(file, *call, &extra))
                .count()
                > most
            {
                let message = format!("Unit tests should not contain more than {most} assert(s).");
                report(file, found, TOO_MANY, tree::name_span(file, id), message);
            }
        }
    })
}

pub(super) fn without_assert(options: &mut Options<'_>) -> Check {
    let extra = options.words("extraAssertMethodNames", "");
    Box::new(move |file, found| {
        for (id, _, body) in tests(file) {
            if is_expecting(file, id) {
                continue;
            }
            let is_softly_checked = file
                .parent(id)
                .is_some_and(|class| extends_softly(file, class) || has_soft_rule(file, class));
            let asserts = |call: Id| {
                is_assertion(file, call, &extra)
                    || is_softly_checked
                        && tree::called(file, call).is_some()
                        && is_soft(file, call)
            };
            let mut inside = tree::descendants(file, body, false);
            let lambdas: Vec<Id> = inside
                .iter()
                .filter(|id| matches!(file.data(**id), Data::Lambda { .. }))
                .flat_map(|id| tree::descendants(file, *id, false))
                .collect();
            inside.extend(lambdas);
            if !inside.into_iter().any(asserts) {
                let message = "This unit test should include assert() or fail()";
                report(file, found, MISSING, tree::name_span(file, id), message);
            }
        }
    })
}

fn is_expecting(file: &File<'_>, id: Id) -> bool {
    let Some(modifiers) = tree::modifiers(file, id) else {
        return false;
    };
    let expects = |annotation: &Id| {
        let Data::Annotation { args, .. } = file.data(*annotation) else {
            return false;
        };
        args.iter().any(|arg| {
            matches!(file.data(*arg), Data::Assignment { target, .. }
                if matches!(tree::simple_name(file, *target), Some("expected" | "expectedExceptions")))
        })
    };
    if is_testng_method(file, id) {
        return tree::annotations(file, modifiers).iter().any(expects);
    }
    is_junit4_method(file, id)
        && annotation(file, id, &["org.junit.Test"]).is_some_and(|annotation| expects(&annotation))
}

fn extends_softly(file: &File<'_>, class: Id) -> bool {
    let mut at = Some(class);
    while let Some(class) = at {
        let extension = annotation(file, class, &["org.junit.jupiter.api.extension.ExtendWith"]);
        if extension.is_some_and(|extension| names_soft_extension(file, extension)) {
            return true;
        }
        at = tree::enclosing_class(file, class).filter(|_| is_nested_class(file, class));
    }
    false
}

fn names_soft_extension(file: &File<'_>, extension: Id) -> bool {
    const SOFTLY: &str = "org.assertj.core.api.junit.jupiter.SoftAssertionsExtension";
    let inside = tree::descendants(file, extension, true);
    inside.iter().any(|id| {
        matches!(file.data(*id), Data::MemberSelect { expr, name: "class" }
            if file.types().is_a(*expr, SOFTLY))
    })
}

fn has_soft_rule(file: &File<'_>, class: Id) -> bool {
    const SOFTLY: &str = "org.assertj.core.api.JUnitSoftAssertions";
    let members = tree::class(file, class).map_or(&[][..], |class| class.members.as_slice());
    members.iter().any(|member| {
        let ty = tree::variable(file, *member).and_then(|field| field.ty);
        ty.is_some_and(|ty| file.types().is_a(ty, SOFTLY))
            && annotation(file, *member, &["org.junit.Rule"]).is_some()
    })
}
