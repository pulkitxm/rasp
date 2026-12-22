use crate::ast::{ClassKind, Data, Flags, Id};
use crate::lint::pmd::names::Names;
use crate::lint::pmd::overriding::Overriding;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Visibility};
use crate::lint::pmd::utility::Utility;
use crate::lint::pmd::{File, Violation};
use std::collections::{BTreeMap, BTreeSet};

const ABSTRACT: Kind = ("AbstractClassWithoutAnyMethod", 1);
const PRIVATE_CONSTRUCTORS: Kind = ("ClassWithOnlyPrivateConstructorsShouldBeFinal", 1);
const PROTECTED: Kind = ("ProtectedMemberInFinalClass", 3);
const UTILITY: Kind = ("InstantiableUtilityClass", 3);

pub fn abstract_without_method(file: &File<'_>, found: &mut Vec<Violation>) {
    let generated = Names::new(
        file,
        &[
            "com.google.auto.value.AutoValue",
            "lombok.AllArgsConstructor",
            "lombok.NoArgsConstructor",
            "lombok.RequiredArgsConstructor",
        ],
    );
    let is_method = |id: &Id| matches!(file.data(*id), Data::Method(_));
    for (id, class) in tree::classes(file) {
        if tree::is_regular_class(class)
            && tree::explicit(file, id, Flags::ABSTRACT)
            && class.extends.is_none()
            && !class.members.iter().any(is_method)
            && !generated.annotates(file, id)
        {
            let message = "No abstract method which means that the keyword is most likely used to prevent instantiation. Use a private or protected constructor instead.";
            report(file, found, ABSTRACT, tree::name_span(file, id), message);
        }
    }
}

pub fn protected_in_final_class(file: &File<'_>, found: &mut Vec<Violation>) {
    let overriding = Overriding::new(file);
    for (id, class) in tree::classes(file) {
        if !tree::is_regular_class(class) || !tree::explicit(file, id, Flags::FINAL) {
            continue;
        }
        for member in &class.members {
            let counts = match file.data(*member) {
                Data::Method(method) if method.constructor => true,
                Data::Method(_) => !overriding.is_override(file, *member),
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
    let utility = Utility::new(file);
    let lombok_utility = Names::new(file, &["lombok.experimental.UtilityClass"]);
    let lombok_constructor = Names::new(file, &["lombok.NoArgsConstructor"]);
    for (id, class) in tree::classes(file) {
        if class.kind != ClassKind::Class || !utility.is_utility(file, id, class) {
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
                && !lombok_constructor
                    .annotation(file, id)
                    .is_some_and(|annotation| has_private_access(file, annotation))
                && !lombok_utility.annotates(file, id)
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
    let value = Names::new(file, &["lombok.Value"]);
    let generated = Names::new(
        file,
        &[
            "lombok.AllArgsConstructor",
            "lombok.NoArgsConstructor",
            "lombok.RequiredArgsConstructor",
        ],
    );
    let mut extended = None;
    for (id, class) in tree::classes(file) {
        if !tree::is_regular_class(class)
            || tree::effective(file, id).contains(Flags::FINAL)
            || value.annotates(file, id)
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
        let is_generated = generated
            .annotation(file, id)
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
    let mut nested: BTreeMap<(Option<Id>, &str), Id> = BTreeMap::new();
    for (id, class) in tree::classes(file) {
        nested
            .entry((tree::enclosing_class(file, id), class.name))
            .or_insert(id);
    }
    let mut parents = BTreeSet::new();
    for (id, node) in file.nodes() {
        let ty = match &node.data {
            Data::Class(class) => class.extends,
            Data::NewClass {
                ty, body: Some(_), ..
            } => Some(*ty),
            _ => None,
        };
        let Some(mut ty) = ty else {
            continue;
        };
        let mut path = Vec::new();
        loop {
            match file.data(ty) {
                Data::MemberSelect { expr, name } => {
                    path.push(*name);
                    ty = *expr;
                }
                Data::ParameterizedType { ty: raw, .. } | Data::AnnotatedType { ty: raw, .. } => {
                    ty = *raw;
                }
                Data::Identifier { name } => {
                    path.push(*name);
                    break;
                }
                _ => break,
            }
        }
        let mut names = path.into_iter().rev();
        let Some(first) = names.next() else {
            continue;
        };
        let around = tree::enclosing_class(file, id);
        let mut scopes = std::iter::successors(around, |id| tree::enclosing_class(file, *id))
            .map(Some)
            .chain([None]);
        let start = scopes.find_map(|scope| nested.get(&(scope, first)).copied());
        if start.is_none() && names.len() == 0 {
            let same = nested.iter().filter(|((_, name), _)| *name == first);
            parents.extend(same.map(|(_, id)| *id));
            continue;
        }
        let class = names.try_fold(start, |class, name| {
            class.map(|class| nested.get(&(Some(class), name)).copied())
        });
        parents.extend(class.flatten());
    }
    parents
}
