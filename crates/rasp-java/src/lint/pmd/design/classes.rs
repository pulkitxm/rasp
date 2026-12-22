use crate::ast::{ClassKind, Data, Flags, Id};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Visibility};
use crate::lint::pmd::typing::{annotation, is_annotated};
use crate::lint::pmd::utility::is_utility;
use crate::lint::pmd::{File, Violation};
use std::collections::{BTreeMap, BTreeSet};

const ABSTRACT: Kind = ("AbstractClassWithoutAnyMethod", 1);
const ERROR: Kind = ("DoNotExtendJavaLangError", 3);
const PRIVATE_CONSTRUCTORS: Kind = ("ClassWithOnlyPrivateConstructorsShouldBeFinal", 1);
const PROTECTED: Kind = ("ProtectedMemberInFinalClass", 3);
const UTILITY: Kind = ("InstantiableUtilityClass", 3);

pub fn abstract_without_method(file: &File<'_>, found: &mut Vec<Violation>) {
    let generated = [
        "com.google.auto.value.AutoValue",
        "lombok.AllArgsConstructor",
        "lombok.NoArgsConstructor",
        "lombok.RequiredArgsConstructor",
    ];
    let is_method = |id: &Id| matches!(file.data(*id), Data::Method(_));
    for (id, class) in tree::classes(file) {
        if tree::is_regular_class(class)
            && tree::explicit(file, id, Flags::ABSTRACT)
            && class.extends.is_none()
            && !class.members.iter().any(is_method)
            && !is_annotated(file, id, &generated)
        {
            let message = "No abstract method which means that the keyword is most likely used to prevent instantiation. Use a private or protected constructor instead.";
            report(file, found, ABSTRACT, tree::name_span(file, id), message);
        }
    }
}

pub fn extends_error(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, class) in tree::classes(file) {
        if let Some(ty) = class
            .extends
            .filter(|ty| file.types().is_a(*ty, "java.lang.Error"))
        {
            let message = "Exceptions should not extend java.lang.Error";
            report(file, found, ERROR, tree::span(file, ty), message);
        }
    }
}

pub fn protected_in_final_class(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, class) in tree::classes(file) {
        if !tree::is_regular_class(class) || !tree::explicit(file, id, Flags::FINAL) {
            continue;
        }
        for member in &class.members {
            let counts = match file.data(*member) {
                Data::Method(method) if method.constructor => true,
                Data::Method(_) => types.overridden(*member).is_none(),
                Data::Class(_) => true,
                Data::Variable(_) => tree::is_first_declarator(file, *member),
                _ => false,
            };
            if counts && tree::visibility(file, *member) == Visibility::Protected {
                let span = tree::name_span(file, *member);
                let message = "Avoid protected members in a final class. Change to private or package access.";
                report(file, found, PROTECTED, span, message);
            }
        }
    }
}

pub fn instantiable_utility_class(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, class) in tree::classes(file) {
        if class.kind != ClassKind::Class || !is_utility(file, id, class) {
            continue;
        }
        let mut constructors = class
            .members
            .iter()
            .filter(|member| tree::method(file, **member).is_some_and(|method| method.constructor))
            .peekable();
        let is_open = if constructors.peek().is_some() {
            constructors.any(|member| tree::visibility(file, *member) != Visibility::Private)
        } else {
            tree::visibility(file, id) != Visibility::Private
                && !annotation(file, id, &["lombok.NoArgsConstructor"])
                    .is_some_and(|annotation| has_private_access(file, annotation))
                && !is_annotated(file, id, &["lombok.experimental.UtilityClass"])
        };
        if is_open {
            let message = "All members are static. Consider adding a private no-args constructor to prevent instantiation.";
            report(file, found, UTILITY, tree::name_span(file, id), message);
        }
    }
}

fn has_private_access(file: &File<'_>, annotation: Id) -> bool {
    let Data::Annotation { args, .. } = file.data(annotation) else {
        return false;
    };
    args.iter().any(|arg| {
        matches!(file.data(*arg), Data::Assignment { target, value }
        if matches!(file.data(*target), Data::Identifier { name: "access" })
            && matches!(
                tree::stripped(file, *value),
                Data::Identifier { name: "PRIVATE" } | Data::MemberSelect { name: "PRIVATE", .. }
            ))
    })
}

pub fn only_private_constructors(file: &File<'_>, found: &mut Vec<Violation>) {
    let generated = [
        "lombok.AllArgsConstructor",
        "lombok.NoArgsConstructor",
        "lombok.RequiredArgsConstructor",
    ];
    let mut extended = None;
    for (id, class) in tree::classes(file) {
        if !tree::is_regular_class(class)
            || tree::effective(file, id).contains(Flags::FINAL)
            || is_annotated(file, id, &["lombok.Value"])
        {
            continue;
        }
        let constructors = class
            .members
            .iter()
            .filter(|member| tree::method(file, **member).is_some_and(|method| method.constructor));
        let mut count = 0;
        let is_closed = constructors
            .inspect(|_| count += 1)
            .all(|member| tree::visibility(file, *member) == Visibility::Private);
        let is_hidden = count > 0 || tree::visibility(file, id) == Visibility::Private;
        if !is_closed || !is_hidden {
            continue;
        }
        let is_generated = annotation(file, id, &generated)
            .is_some_and(|annotation| !has_private_access(file, annotation));
        let extended = extended.get_or_insert_with(|| parents(file));
        if !is_generated && !extended.contains(&id) {
            let message = "This class has only private constructors and may be final";
            let span = tree::name_span(file, id);
            report(file, found, PRIVATE_CONSTRUCTORS, span, message);
        }
    }
}

fn parents(file: &File<'_>) -> BTreeSet<Id> {
    let types = file.types();
    let mut named: BTreeMap<&str, Vec<Id>> = BTreeMap::new();
    let mut nodes = BTreeMap::new();
    for (id, class) in tree::classes(file) {
        named.entry(class.name).or_default().push(id);
        if let Some(class) = types.declared_class(id) {
            nodes.insert(class, id);
        }
    }
    let mut parents = BTreeSet::new();
    for (_, node) in file.nodes() {
        let ty = match &node.data {
            Data::Class(class) => class.extends,
            Data::NewClass {
                ty, body: Some(_), ..
            } => Some(*ty),
            _ => None,
        };
        let Some(ty) = ty else {
            continue;
        };
        let class = types.class_of(types.type_of(ty));
        if let Some(node) = class.and_then(|class| nodes.get(&class)) {
            parents.insert(*node);
        } else if class.is_none_or(|class| types.class(class).is_unresolved)
            && let Data::Identifier { name } = file.data(ty)
        {
            parents.extend(named.get(name).into_iter().flatten());
        }
    }
    parents
}
