use crate::ast::{Data, Id, Method};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::dataflow::Dataflow;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::typing::{is_annotated, is_exactly};
use crate::lint::pmd::{File, expressions, testing};

const FLOW: Kind = ("ExceptionAsFlowControl", 3);
const NEW_INSTANCE: Kind = ("AvoidThrowingNewInstanceOfSameException", 3);
const NULL_POINTER: Kind = ("AvoidThrowingNullPointerException", 1);
const RAW: Kind = ("AvoidThrowingRawExceptionTypes", 1);
const RETHROW: Kind = ("AvoidRethrowingException", 3);
const SIGNATURE: Kind = ("SignatureDeclareThrowsException", 3);
const UNCHECKED: Kind = ("AvoidUncheckedExceptionsInSignatures", 3);

const RAW_TYPES: [&str; 4] = [
    "java.lang.Throwable",
    "java.lang.Exception",
    "java.lang.Error",
    "java.lang.RuntimeException",
];
const CALLS_ITS_LAMBDA: [&str; 9] = [
    "java.lang.Iterable#forEach(_*)",
    "java.util.Iterator#forEachRemaining(_*)",
    "java.util.Map#forEach(_*)",
    "java.util.Optional#ifPresent(_*)",
    "java.util.Optional#ifPresentOrElse(_*)",
    "java.util.stream.Stream#_(_*)",
    "java.util.stream.IntStream#_(_*)",
    "java.util.stream.LongStream#_(_*)",
    "java.util.stream.DoubleStream#_(_*)",
];
const CONFIGURATION: [&str; 18] = [
    "org.junit.jupiter.api.BeforeEach",
    "org.junit.jupiter.api.BeforeAll",
    "org.junit.jupiter.api.AfterEach",
    "org.junit.jupiter.api.AfterAll",
    "org.junit.Before",
    "org.junit.BeforeClass",
    "org.junit.After",
    "org.junit.AfterClass",
    "org.testng.annotations.AfterClass",
    "org.testng.annotations.AfterGroups",
    "org.testng.annotations.AfterMethod",
    "org.testng.annotations.AfterSuite",
    "org.testng.annotations.AfterTest",
    "org.testng.annotations.BeforeClass",
    "org.testng.annotations.BeforeGroups",
    "org.testng.annotations.BeforeMethod",
    "org.testng.annotations.BeforeSuite",
    "org.testng.annotations.BeforeTest",
];

fn caught<'f>(file: &'f File<'_>, catch: Id) -> &'f [Id] {
    let Data::Catch { param, .. } = file.data(catch) else {
        return &[];
    };
    let Some(ty) = tree::variable(file, *param).and_then(|param| param.ty.as_ref()) else {
        return &[];
    };
    match file.data(*ty) {
        Data::UnionType { alternatives } => alternatives,
        _ => std::slice::from_ref(ty),
    }
}

fn only_rethrows(file: &File<'_>, catch: Id) -> bool {
    let Data::Catch { param, block } = file.data(catch) else {
        return false;
    };
    let mut block = *block;
    while let Some([only]) = tree::block(file, block) {
        if let Data::Throw { expr } = file.data(*only) {
            let expr = tree::strip(file, *expr);
            return tree::accessed(file, expr).is_some()
                && file.types().declaration(expr) == Some(*param);
        }
        block = *only;
    }
    false
}

pub(super) fn rethrown(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (_, node) in file.nodes() {
            let Data::Try { catches, .. } = &node.data else {
                continue;
            };
            for (index, catch) in catches.iter().enumerate() {
                let later = catches.get(index + 1..).unwrap_or_default();
                if only_rethrows(file, *catch) && !is_narrowed(file, *catch, later) {
                    let message = "A catch statement that catches an exception only to rethrow it should be avoided.";
                    report(file, found, RETHROW, tree::span(file, *catch), message);
                }
            }
        }
    })
}

fn is_narrowed(file: &File<'_>, catch: Id, later: &[Id]) -> bool {
    let types = file.types();
    caught(file, catch).iter().any(|own| {
        let own = types.type_of(*own);
        let mut above = later.iter().flat_map(|later| caught(file, *later));
        above.any(|above| types.is_assignable(own, types.type_of(*above)))
    })
}

pub(super) fn wrapped_in_same_type(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (_, node) in file.nodes() {
            if let Data::Catch { param, block } = &node.data
                && let Some(call) = wrapping_call(file, *param, *block)
            {
                let message = "A catch statement that catches an exception only to wrap it in a new instance of the same type of exception and throw it should be avoided";
                report(
                    file,
                    found,
                    NEW_INSTANCE,
                    tree::location(file, call),
                    message,
                );
            }
        }
    })
}

fn wrapping_call(file: &File<'_>, param: Id, block: Id) -> Option<Id> {
    let [only] = tree::block(file, block)? else {
        return None;
    };
    let Data::Throw { expr } = file.data(*only) else {
        return None;
    };
    let call = tree::strip(file, *expr);
    let Data::NewClass { ty, args, .. } = file.data(call) else {
        return None;
    };
    let param = tree::variable(file, param)?;
    let caught = param.ty.and_then(|ty| tree::simple_name(file, ty))?;
    let [arg] = args.as_slice() else {
        return None;
    };
    let mut passes_it = false;
    file.ast.walk(*arg, &mut |id, _| {
        passes_it |= expressions::variable_access(file, id) == Some(param.name);
        !passes_it
    });
    (tree::simple_name(file, *ty) == Some(caught) && passes_it).then_some(call)
}

pub(super) fn null_pointer_thrown(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        let types = file.types();
        let mut flow = None;
        for (id, node) in file.nodes() {
            let Data::Throw { expr } = &node.data else {
                continue;
            };
            let thrown = tree::strip(file, *expr);
            let is_reported = types.is_a(thrown, "java.lang.NullPointerException")
                || is_local(file, thrown)
                    && only_holds_null_pointer(
                        file,
                        flow.get_or_insert_with(|| Dataflow::new(file)),
                        thrown,
                    );
            if is_reported {
                let message = "Avoid throwing null pointer exceptions.";
                report(file, found, NULL_POINTER, tree::span(file, id), message);
            }
        }
    })
}

fn is_local(file: &File<'_>, expr: Id) -> bool {
    let declaration = tree::accessed(file, expr).and_then(|_| file.types().declaration(expr));
    declaration.is_some_and(|variable| {
        !matches!(
            tree::role(file, variable),
            Role::Field | Role::EnumConstant | Role::RecordComponent
        )
    })
}

fn only_holds_null_pointer(file: &File<'_>, flow: &Dataflow, thrown: Id) -> bool {
    flow.reaching(thrown).is_some_and(|reaching| {
        !reaching.is_partial
            && reaching.values.iter().all(|value| {
                file.data(*value).is_expression()
                    && is_exactly(file, *value, "java.lang.NullPointerException")
            })
    })
}

pub(super) fn raw_types_thrown(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        let throws = tree::nearest(file, |_, data| matches!(data, Data::Throw { .. }));
        for (id, node) in file.nodes() {
            let Data::NewClass { ty, .. } = &node.data else {
                continue;
            };
            if tree::lookup(&throws, id).is_some()
                && RAW_TYPES.iter().any(|name| is_exactly(file, *ty, name))
            {
                let name = tree::simple_name(file, *ty).unwrap_or_default();
                let message = format!("Avoid throwing raw exception type {name}.");
                report(file, found, RAW, tree::span(file, *ty), message);
            }
        }
    })
}

pub(super) fn unchecked_in_signature(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (_, method) in tree::methods(file) {
            for ty in &method.throws {
                if file.types().is_a(*ty, "java.lang.RuntimeException") {
                    let name = tree::simple_name(file, *ty).unwrap_or_default();
                    let message = format!(
                        "A method or constructor should not explicitly declare unchecked exception {name} in its 'throws' clause"
                    );
                    report(file, found, UNCHECKED, tree::span(file, *ty), message);
                }
            }
        }
    })
}

pub(super) fn general_exception_declared(options: &mut Options<'_>) -> Check {
    let ignores_junit = options.flag("IgnoreJUnitCompletely", false);
    Box::new(move |file, found| {
        for (id, method) in tree::methods(file) {
            let mut declared = method.throws.iter();
            if declared.any(|ty| is_exactly(file, *ty, "java.lang.Exception"))
                && !may_declare_any(file, id, method, ignores_junit)
                && let Some(span) = throws_span(file, method)
            {
                let message =
                    "A method/constructor should not explicitly throw java.lang.Exception";
                report(file, found, SIGNATURE, span, message);
            }
        }
    })
}

fn throws_span(file: &File<'_>, method: &Method<'_>) -> Option<Span> {
    let (first, _) = tree::span(file, *method.throws.first()?);
    let (_, end) = tree::span(file, *method.throws.last()?);
    Some((file.previous(first)?.start, end))
}

fn may_declare_any(file: &File<'_>, id: Id, method: &Method<'_>, ignores_junit: bool) -> bool {
    let in_junit3 = || testing::is_in_junit3_class(file, id);
    if ignores_junit && in_junit3() {
        return true;
    }
    !method.constructor
        && (testing::is_test_method(file, id, method)
            || is_annotated(file, id, &CONFIGURATION)
            || matches!(method.name, "setUp" | "tearDown") && in_junit3()
            || file.types().overridden(id).is_some())
}

pub(super) fn flow_control(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (id, node) in file.nodes() {
            if let Data::Throw { expr } = &node.data
                && let Some(catch) = catcher(file, id, *expr)
            {
                let line = super::number(file.line(node.start) as usize);
                let message = format!("Exception thrown at line {line} is caught in this block.");
                report(file, found, FLOW, tree::span(file, catch), message);
            }
        }
    })
}

fn catcher(file: &File<'_>, throw: Id, thrown: Id) -> Option<Id> {
    let thrown = file.types().type_of(thrown);
    let mut skipped = None;
    for above in file.ancestors(throw) {
        match file.data(above) {
            Data::Class(_) => return None,
            Data::Lambda { .. } if !is_called_by_receiver(file, above) => return None,
            Data::Catch { .. } => skipped = file.parent(above),
            Data::Try { catches, .. } if skipped != Some(above) => {
                let catches_it = |catch: &&Id| {
                    caught(file, **catch).iter().any(|ty| {
                        let types = file.types();
                        types.is_assignable(thrown, types.type_of(*ty))
                    })
                };
                if let Some(catch) = catches.iter().find(catches_it)
                    && !only_rethrows(file, *catch)
                {
                    return Some(*catch);
                }
            }
            _ => {}
        }
    }
    None
}

fn is_called_by_receiver(file: &File<'_>, lambda: Id) -> bool {
    tree::parent(file, lambda).is_some_and(|call| {
        tree::called(file, call).is_some_and(|(_, _, args)| {
            args.iter().any(|arg| tree::strip(file, *arg) == lambda)
                && CALLS_ITS_LAMBDA
                    .iter()
                    .any(|signature| file.types().matches(call, signature))
        })
    })
}
