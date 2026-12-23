use super::shared::{calls_super, declared_name, operand};
use crate::ast::{Class, ClassKind, Flags, Id};
use crate::lint::pmd::expressions::constructor_call;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::typing::is_annotated;
use crate::lint::pmd::{File, Violation};

const CALENDAR: Kind = ("ReplaceJavaUtilCalendar", 3);
const DATE: Kind = ("ReplaceJavaUtilDate", 3);
const BEAN: Kind = ("StaticEJBFieldShouldBeFinal", 3);
const LOGGER: Kind = ("MoreThanOneLogger", 2);
const SERIAL: Kind = ("MissingSerialVersionUID", 3);
const SUPER_FIRST: Kind = ("CallSuperFirst", 3);
const SUPER_LAST: Kind = ("CallSuperLast", 3);

const LOGGERS: [&str; 4] = [
    "org.apache.log4j.Logger",
    "org.apache.logging.log4j.Logger",
    "java.util.logging.Logger",
    "org.slf4j.Logger",
];

const BEANS: [&str; 10] = [
    "javax.ejb.SessionBean",
    "jakarta.ejb.SessionBean",
    "javax.ejb.EJBHome",
    "jakarta.ejb.EJBHome",
    "javax.ejb.EJBLocalObject",
    "jakarta.ejb.EJBLocalObject",
    "javax.ejb.EJBLocalHome",
    "jakarta.ejb.EJBLocalHome",
    "javax.ejb.EJBObject",
    "jakarta.ejb.EJBObject",
];

const BEAN_ANNOTATIONS: &[&str] = &[
    "javax.ejb.Stateless",
    "jakarta.ejb.Stateless",
    "javax.ejb.Stateful",
    "jakarta.ejb.Stateful",
    "javax.ejb.Singleton",
    "jakarta.ejb.Singleton",
    "javax.ejb.MessageDriven",
    "jakarta.ejb.MessageDriven",
];

const ANDROID: [&str; 3] = [
    "android.app.Activity",
    "android.app.Application",
    "android.app.Service",
];
const STARTS: [&str; 8] = [
    "onCreate",
    "onConfigurationChanged",
    "onPostCreate",
    "onPostResume",
    "onRestart",
    "onRestoreInstanceState",
    "onResume",
    "onStart",
];
const ENDS: [&str; 6] = [
    "finish",
    "onDestroy",
    "onPause",
    "onSaveInstanceState",
    "onStop",
    "onTerminate",
];

pub(super) fn calendars(file: &File<'_>, found: &mut Vec<Violation>) {
    replaced(file, CALENDAR, "java.util.Calendar", found);
}

pub(super) fn dates(file: &File<'_>, found: &mut Vec<Violation>) {
    replaced(file, DATE, "java.util.Date", found);
}

fn replaced(file: &File<'_>, kind: Kind, name: &str, found: &mut Vec<Violation>) {
    let message = format!("Usage of {name} should be replaced with classes from java.time");
    for (id, _) in file.nodes() {
        let place = match constructor_call(file, id) {
            Some((ty, _)) => Some((ty, tree::location(file, id))),
            None => declaration(file, id),
        };
        if let Some((_, span)) = place.filter(|(ty, _)| file.types().is_a(*ty, name)) {
            report(file, found, kind, span, message.as_str());
        }
    }
}

fn declaration(file: &File<'_>, id: Id) -> Option<(Id, Span)> {
    let variable = tree::variable(file, id)?;
    let name = tree::name_span(file, id);
    let ty = declared_name(file, variable.ty.filter(|_| !variable.is_var)?, name.0)?;
    let span = match tree::role(file, id) {
        Role::Parameter | Role::RecordComponent => {
            let (start, end) = tree::span(file, id);
            (start, end.max(tree::declared_span(file, id).1))
        }
        Role::Pattern => tree::span(file, id),
        Role::Field | Role::Local | Role::ForInit if tree::is_first_declarator(file, id) => name,
        Role::Resource | Role::ForEach => name,
        _ => return None,
    };
    Some((ty, span))
}

const fn is_class_or_interface(class: &Class<'_>) -> bool {
    matches!(class.kind, ClassKind::Class | ClassKind::Interface) && !class.name.is_empty()
}

fn declarations<'f, 's>(file: &'f File<'s>) -> impl Iterator<Item = (Id, &'f Class<'s>)> {
    tree::classes(file).filter(|(_, class)| is_class_or_interface(class))
}

fn fields<'f>(file: &'f File<'_>, class: &'f Class<'_>) -> impl Iterator<Item = Id> {
    let is_field =
        |id: &Id| tree::variable(file, *id).is_some() && tree::role(file, *id) == Role::Field;
    class.members.iter().copied().filter(is_field)
}

pub(super) fn loggers(file: &File<'_>, found: &mut Vec<Violation>) {
    let is_logger = |id: &Id| {
        let ty = tree::variable(file, *id).and_then(|variable| variable.ty);
        let ty = ty.and_then(|ty| declared_name(file, ty, tree::name_span(file, *id).0));
        ty.is_some_and(|ty| LOGGERS.iter().any(|name| file.types().is_a(ty, name)))
    };
    for (id, class) in declarations(file) {
        let loggers = fields(file, class)
            .filter(|id| tree::is_first_declarator(file, *id))
            .filter(is_logger);
        if loggers.count() > 1 {
            let message = "Class contains more than one logger.";
            report(file, found, LOGGER, tree::name_span(file, id), message);
        }
    }
}

pub(super) fn serial_versions(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, class) in declarations(file) {
        if class.kind == ClassKind::Interface {
            continue;
        }
        let mut above = class.extends.iter().chain(&class.implements);
        let is_versioned = fields(file, class).any(|id| {
            tree::variable(file, id).is_some_and(|variable| variable.name == "serialVersionUID")
        });
        if !is_versioned && above.any(|ty| file.types().is_a(*ty, "java.io.Serializable")) {
            let message = "Classes implementing Serializable should set a serialVersionUID";
            report(file, found, SERIAL, tree::name_span(file, id), message);
        }
    }
}

pub(super) fn bean_fields(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, class) in declarations(file) {
        let is_bean = class.kind == ClassKind::Class
            && class
                .implements
                .iter()
                .any(|ty| BEANS.iter().any(|name| file.types().is_a(*ty, name)))
            || is_annotated(file, id, BEAN_ANNOTATIONS);
        if !is_bean {
            continue;
        }
        for field in fields(file, class).filter(|id| tree::is_first_declarator(file, *id)) {
            let flags = tree::effective(file, field);
            if flags.contains(Flags::STATIC) && !flags.contains(Flags::FINAL) {
                let message = "EJBs shouldnt have non-final static fields";
                report(file, found, BEAN, tree::name_span(file, field), message);
            }
        }
    }
}

pub(super) fn super_first(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, name) in lifecycle(file, &STARTS) {
        let first = body(file, id).first().copied();
        if !calls_enclosing(file, id, first) {
            let message = "super should be called at the start of the method";
            report(file, found, SUPER_FIRST, name, message);
        }
    }
}

pub(super) fn super_last(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, name) in lifecycle(file, &ENDS) {
        let last = body(file, id).last().copied();
        if !calls_enclosing(file, id, last) {
            let message = "super should be called at the end of the method";
            report(file, found, SUPER_LAST, name, message);
        }
    }
}

fn lifecycle(file: &File<'_>, names: &[&str]) -> Vec<(Id, Span)> {
    let is_android = |above: Id| {
        tree::class(file, above).is_some_and(is_class_or_interface)
            && ANDROID
                .iter()
                .any(|name| file.types().is_class_a(above, name))
    };
    tree::methods(file)
        .filter(|(_, method)| !method.constructor && names.contains(&method.name))
        .filter(|(id, _)| file.ancestors(*id).any(is_android))
        .map(|(id, _)| (id, tree::name_span(file, id)))
        .collect()
}

fn body<'f>(file: &'f File<'_>, method: Id) -> &'f [Id] {
    let body = tree::method(file, method).and_then(|method| method.body);
    body.and_then(|body| tree::block(file, body))
        .unwrap_or_default()
}

fn calls_enclosing(file: &File<'_>, method: Id, statement: Option<Id>) -> bool {
    let called = statement.and_then(|statement| operand(file, statement));
    std::iter::once(method)
        .chain(file.ancestors(method))
        .filter_map(|id| tree::method(file, id))
        .filter(|method| !method.constructor)
        .any(|method| calls_super(file, called, method.name))
}
