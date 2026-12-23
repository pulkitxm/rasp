use super::list;
use crate::ast::{Data, Flags, Id, Method};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::{Constant, NameKind};

const BOOLEAN: Kind = ("BooleanGetMethodName", 4);
const EMPTY: Kind = ("EmptyMethodInAbstractClassShouldBeAbstract", 1);
const NATIVE: Kind = ("AvoidUsingNativeCode", 2);
const RETURN: Kind = ("OnlyOneReturn", 3);

pub(super) fn native_libraries(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (id, _) in file.nodes() {
            let Some((Some(target), "loadLibrary", _)) = tree::called(file, id) else {
                continue;
            };
            let types = file.types();
            if types.name_kind(target) == NameKind::Type && types.is_a(target, "java.lang.System") {
                let message = "The use of native code is not recommended.";
                report(file, found, NATIVE, tree::location(file, id), message);
            }
        }
    })
}

fn result_type(file: &File<'_>, id: Id, method: &Method<'_>) -> Option<Id> {
    let (name, _) = tree::name_span(file, id);
    Some(tree::written_type(file, method.return_type?, name))
}

pub(super) fn boolean_getters(options: &mut Options<'_>) -> Check {
    let takes_parameters = options.flag("checkParameterizedMethods", false);
    let is_wrapped = options.flag("includeWrappedType", true);
    Box::new(move |file, found| {
        for (id, method) in tree::methods(file) {
            if method.constructor
                || !method.name.starts_with("get")
                || !takes_parameters && !method.params.is_empty()
            {
                continue;
            }
            let Some(mut ty) = result_type(file, id, method) else {
                continue;
            };
            while let Data::AnnotatedType { ty: inner, .. } = file.data(ty) {
                ty = *inner;
            }
            let is_boolean = match file.data(ty) {
                Data::PrimitiveType { name } => *name == "boolean",
                Data::ArrayType { .. } => false,
                _ => is_wrapped && file.types().is_a(ty, "java.lang.Boolean"),
            };
            if is_boolean && file.types().overridden(id).is_none() {
                let message =
                    "A getX() method which returns a boolean or Boolean should be named isX()";
                report(file, found, BOOLEAN, tree::name_span(file, id), message);
            }
        }
    })
}

pub(super) fn empty_in_abstract_class(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (id, class) in tree::classes(file) {
            if !tree::is_regular_class(class) || !tree::explicit(file, id, Flags::ABSTRACT) {
                continue;
            }
            for &member in &class.members {
                let is_wrong = tree::method(file, member).is_some_and(|method| {
                    !method.constructor
                        && !tree::explicit(file, member, Flags::FINAL)
                        && method.body.is_some_and(|body| does_nothing(file, body))
                });
                if is_wrong {
                    let message = "An empty method in an abstract class should be abstract instead";
                    report(file, found, EMPTY, tree::name_span(file, member), message);
                }
            }
        }
    })
}

fn does_nothing(file: &File<'_>, body: Id) -> bool {
    let statements = tree::block(file, body).unwrap_or_default();
    let is_statement = |id: &&Id| !matches!(file.data(**id), Data::EmptyStatement);
    let mut statements = statements.iter().filter(is_statement);
    match (statements.next(), statements.next()) {
        (None, _) => true,
        (Some(only), None) => match file.data(*only) {
            Data::Return { expr: Some(expr) } => is_nothing(file, tree::strip(file, *expr)),
            _ => false,
        },
        _ => false,
    }
}

#[expect(
    clippy::verbose_bit_mask,
    reason = "the mask reads better than a bit count"
)]
fn is_nothing(file: &File<'_>, id: Id) -> bool {
    if !matches!(file.data(id), Data::Literal { .. }) {
        return false;
    }
    let (start, end) = tree::span(file, id);
    let text = file.text(start, end);
    if text == "null" {
        return true;
    }
    let Some(folded) = file.types().constant(id) else {
        return false;
    };
    match folded.value {
        _ if text.starts_with('-') => false,
        Constant::Int(value) => value == 0,
        Constant::Long(value) => value & 0xffff_ffff == 0,
        Constant::Float(value) => value.abs() < 1.0,
        Constant::Double(value) => value.abs() < 1.0,
        Constant::Text(value) => value.is_empty(),
        _ => false,
    }
}

pub(super) fn several_returns(options: &mut Options<'_>) -> Check {
    let ignored = list(options, "ignoredMethodNames", "compareTo,equals");
    let allows_guards = options.flag("allowGuardIfs", false);
    Box::new(move |file, found| {
        for (_, method) in tree::methods(file) {
            let Some(body) = method.body.filter(|_| !method.constructor) else {
                continue;
            };
            if ignored.iter().any(|name| name == method.name) {
                continue;
            }
            let guarded = if allows_guards {
                guards_end(file, body)
            } else {
                0
            };
            let mut returns = tree::descendants(file, body, false);
            returns.retain(|id| matches!(file.data(*id), Data::Return { .. }));
            _ = returns.pop();
            for one in returns {
                let span = tree::span(file, one);
                if span.0 >= guarded {
                    let message = "A method should have only one exit point, and that should be the last statement in the method";
                    report(file, found, RETURN, span, message);
                }
            }
        }
    })
}

fn guards_end(file: &File<'_>, body: Id) -> u32 {
    let statements = tree::block(file, body).unwrap_or_default();
    let guards = statements.iter().take_while(|one| is_guard(file, **one));
    guards.last().map_or(0, |last| file.ast[*last].end)
}

fn is_guard(file: &File<'_>, statement: Id) -> bool {
    let Data::If {
        then,
        otherwise: None,
        ..
    } = file.data(statement)
    else {
        return false;
    };
    let only = match tree::block(file, *then) {
        Some([only]) => *only,
        Some(_) => return false,
        None => *then,
    };
    matches!(file.data(only), Data::Return { .. } | Data::Throw { .. })
}
