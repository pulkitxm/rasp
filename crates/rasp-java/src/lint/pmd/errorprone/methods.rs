use crate::ast::{Class, ClassKind, Data, Flags, Id, LiteralKind, Method};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::typing::{is_annotated, is_exactly};
use crate::lint::pmd::{File, Violation};

const CLONE_PUBLIC: Kind = ("CloneMethodMustBePublic", 3);
const CLONE_TYPE: Kind = ("CloneMethodReturnTypeMustMatchClassName", 3);
const CLONE_CONSTRUCTOR: Kind = ("ProperCloneImplementation", 2);
const EQUALS_NAME: Kind = ("SuspiciousEqualsMethodName", 2);
const EQUALS_NULL: Kind = ("EqualsNull", 1);
const FINALIZER: Kind = ("EmptyFinalizer", 3);
const GET_CLASS: Kind = ("InstantiationToGetClass", 4);
const HASH_CODE: Kind = ("SuspiciousHashcodeMethodName", 3);
const INITIALIZER: Kind = ("NonStaticInitializer", 3);
const SINGLETON: Kind = ("SingleMethodSingleton", 2);

pub(super) fn declarations(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in tree::methods(file) {
        if method.constructor || !method.params.is_empty() {
            continue;
        }
        match method.name {
            "clone" => clone_method(file, found, id, method),
            "finalize" => finalizer(file, found, id, method),
            name if name != "hashCode" && name.to_lowercase() == "hashcode" => {
                let is_int = method
                    .return_type
                    .is_some_and(|ty| matches!(file.data(ty), Data::PrimitiveType { name: "int" }));
                if is_int {
                    let message =
                        "The method name and return type are suspiciously close to hashCode()";
                    report(file, found, HASH_CODE, tree::name_span(file, id), message);
                }
            }
            _ => {}
        }
    }
}

fn clone_method(file: &File<'_>, found: &mut Vec<Violation>, id: Id, method: &Method<'_>) {
    let span = tree::name_span(file, id);
    if !tree::effective(file, id).contains(Flags::PUBLIC) {
        let message = "clone() method must be public if the class implements Cloneable";
        report(file, found, CLONE_PUBLIC, span, message);
    }
    let returned = method
        .return_type
        .and_then(|ty| tree::simple_name(file, ty));
    let owner = file.ancestors(id).find_map(|above| {
        let class = tree::class(file, above)?;
        is_class_or_interface(class).then_some(class.name)
    });
    if let (Some(returned), Some(owner)) = (returned, owner)
        && returned != owner
    {
        let message = "The return type of the clone() method must be the class name when implements Cloneable";
        report(file, found, CLONE_TYPE, span, message);
    }
}

const fn is_class_or_interface(class: &Class<'_>) -> bool {
    matches!(class.kind, ClassKind::Class | ClassKind::Interface) && !class.name.is_empty()
}

fn finalizer(file: &File<'_>, found: &mut Vec<Violation>, id: Id, method: &Method<'_>) {
    let Some(body) = method.body else {
        return;
    };
    let in_class = file
        .parent(id)
        .and_then(|owner| tree::class(file, owner))
        .is_some_and(is_class_or_interface);
    let is_final = |id: Id| tree::explicit(file, id, Flags::FINAL);
    let counts = || {
        !is_final(id)
            || file.ancestors(id).any(|above| {
                is_final(above) && tree::class(file, above).is_some_and(is_class_or_interface)
            })
    };
    if in_class && tree::block(file, body).is_some_and(<[_]>::is_empty) && counts() {
        let span = tree::span(file, body);
        report(file, found, FINALIZER, span, "Avoid empty finalize methods");
    }
}

pub(super) fn calls(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        let Some((target, name, args)) = tree::called(file, id) else {
            continue;
        };
        let span = || tree::location(file, id);
        if name == "equals" {
            if let [arg] = args
                && tree::is_literal(file, *arg, LiteralKind::Null)
            {
                let message = "Avoid using equals() to compare against null";
                report(file, found, EQUALS_NULL, span(), message);
            }
        } else if name == "getClass"
            && target
                .is_some_and(|target| matches!(tree::stripped(file, target), Data::NewClass { .. }))
        {
            let message = "Avoid instantiating an object just to call getClass() on it; use the .class public member instead";
            report(file, found, GET_CLASS, span(), message);
        }
    }
}

pub(super) fn non_static_initializer(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, class) in tree::classes(file) {
        if tree::is_anonymous(class) {
            continue;
        }
        for member in &class.members {
            if let Data::Block {
                is_static: false, ..
            } = file.data(*member)
            {
                let span = tree::span(file, *member);
                let message = "Non-static initializers are confusing";
                report(file, found, INITIALIZER, span, message);
            }
        }
    }
}

pub(super) fn single_method_singleton(file: &File<'_>, found: &mut Vec<Violation>) {
    let is_accessor = |id: Id| {
        tree::method(file, id)
            .is_some_and(|method| method.name == "getInstance" && !method.constructor)
    };
    if file.nodes().filter(|(id, _)| is_accessor(*id)).count() < 2 {
        return;
    }
    for (id, class) in tree::classes(file) {
        if !is_class_or_interface(class) {
            continue;
        }
        let inside = tree::descendants(file, id, false).into_iter();
        if inside.filter(|id| is_accessor(*id)).count() > 1 {
            let message = "Class contains multiple getInstance methods. Please review.";
            report(file, found, SINGLETON, tree::name_span(file, id), message);
        }
    }
}

pub(super) fn clone_by_constructor(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in tree::methods(file) {
        let is_clone = method.name == "clone"
            && method.params.is_empty()
            && !tree::explicit(file, id, Flags::STATIC)
            && !tree::effective(file, id).contains(Flags::ABSTRACT);
        let owner = tree::enclosing_class(file, id).filter(|_| is_clone);
        let Some((owner, class)) = owner.and_then(|id| Some((id, tree::class(file, id)?))) else {
            continue;
        };
        if class.name.is_empty() || tree::effective(file, owner).contains(Flags::FINAL) {
            continue;
        }
        let creates_same = tree::descendants(file, id, false).into_iter().any(|id| {
            matches!(file.data(id), Data::NewClass { ty, body: None, .. }
                if tree::simple_name(file, *ty) == Some(class.name))
        });
        if creates_same {
            let message = "Object clone() should be implemented with super.clone()";
            let span = tree::name_span(file, id);
            report(file, found, CLONE_CONSTRUCTOR, span, message);
        }
    }
}

pub(super) fn equals_names(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in tree::methods(file) {
        let takes_object = || {
            let types = method.params.iter();
            types
                .filter_map(|param| tree::variable(file, *param)?.ty)
                .any(|ty| is_exactly(file, ty, "java.lang.Object"))
        };
        let is_boolean = || {
            method
                .return_type
                .is_some_and(|ty| matches!(file.data(ty), Data::PrimitiveType { name: "boolean" }))
        };
        let arity = method.params.len();
        let is_suspicious = match method.name {
            _ if method.constructor => false,
            "equals" => {
                (arity == 1 && !takes_object())
                    || !is_boolean()
                    || (arity == 2
                        && takes_object()
                        && !is_annotated(file, id, &["java.lang.Override"]))
            }
            "equal" => arity == 1 && takes_object(),
            _ => false,
        };
        if is_suspicious {
            let message =
                "The method name and parameter number are suspiciously close to equals(Object)";
            report(file, found, EQUALS_NAME, tree::name_span(file, id), message);
        }
    }
}
