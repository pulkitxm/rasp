use crate::ast::{Class, ClassKind, Data, Flags, Id, LiteralKind, Method};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::expressions::variable_access;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::testing::is_void;
use crate::lint::pmd::tree::{self, Role, Visibility};
use crate::lint::pmd::types::{Ty, access};
use crate::lint::pmd::typing::is_exactly;
use crate::lint::pmd::{File, Violation, literal};
use std::collections::BTreeSet;

const FIELD: Kind = ("NonSerializableClass", 3);

const LIST: &str = "serialPersistentFields";
const LIST_TYPE: &str = "java.io.ObjectStreamField[]";
const SERIALIZABLE: &str = "java.io.Serializable";

pub(super) fn fields(options: &mut Options<'_>) -> Check {
    let is_strict = options.flag("checkAbstractTypes", false);
    Box::new(move |file, found| check(file, is_strict, found))
}

fn check(file: &File<'_>, is_strict: bool, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, class) in tree::classes(file) {
        if !tree::is_anonymous(class)
            && !matches!(class.kind, ClassKind::Annotation | ClassKind::Implicit)
        {
            check_lists(file, id, found);
        }
        if !types.inherits(id, SERIALIZABLE)
            || types.inherits(id, "java.io.Externalizable")
            || is_manual(file, class)
        {
            continue;
        }
        let persistent = persistent(file, id);
        for (field, name) in own_fields(file, class) {
            let is_listed = persistent
                .as_ref()
                .is_none_or(|persistent| persistent.contains(name));
            let flags = tree::effective(file, field);
            if !is_listed || flags.contains(Flags::STATIC) || flags.contains(Flags::TRANSIENT) {
                continue;
            }
            let ty = types.type_of(field);
            if is_lost(file, ty, is_strict) || has_lost_element(file, ty, is_strict) {
                let owner = types
                    .declared_class(id)
                    .map_or_else(String::new, |class| types.class(class).binary);
                let ty = types.print(ty);
                let message = format!(
                    "The field '{name}' of serializable class '{owner}' is of non-serializable type '{ty}'."
                );
                let span = tree::declared_span(file, field);
                report(file, found, FIELD, span, message);
            }
        }
    }
}

fn own_fields<'f>(file: &'f File<'_>, class: &'f Class<'_>) -> impl Iterator<Item = (Id, &'f str)> {
    class.members.iter().filter_map(|member| {
        let variable = tree::variable(file, *member)?;
        (tree::role(file, *member) == Role::Field).then_some((*member, variable.name))
    })
}

fn lists(file: &File<'_>, class: Id) -> Vec<Id> {
    let mut found: Vec<Id> = tree::descendants(file, class, false)
        .into_iter()
        .filter(|id| {
            tree::variable(file, *id).is_some_and(|variable| variable.name == LIST)
                && tree::role(file, *id) == Role::Field
        })
        .collect();
    found.sort_by_key(|id| tree::name_span(file, *id).0);
    found
}

fn is_proper(file: &File<'_>, list: Id) -> bool {
    let flags = tree::effective(file, list);
    tree::visibility(file, list) == Visibility::Private
        && flags.contains(Flags::STATIC)
        && flags.contains(Flags::FINAL)
        && file.types().is_a(list, LIST_TYPE)
}

fn check_lists(file: &File<'_>, class: Id, found: &mut Vec<Violation>) {
    for list in lists(file, class) {
        if !is_proper(file, list) {
            let message = format!(
                "The field '{LIST}' should be private static final with type '{LIST_TYPE}'."
            );
            let span = tree::declared_span(file, list);
            report(file, found, FIELD, span, message);
        }
    }
}

fn persistent(file: &File<'_>, class: Id) -> Option<BTreeSet<String>> {
    let list = lists(file, class)
        .into_iter()
        .rfind(|list| is_proper(file, *list))?;
    let init = tree::variable(file, list)?.init;
    let strings = init.map_or_else(BTreeSet::new, |init| strings(file, init));
    if !strings.is_empty() {
        return Some(strings);
    }
    let referred = init
        .map(|init| tree::strip(file, init))
        .filter(|init| variable_access(file, *init).is_some())
        .and_then(|init| file.types().declaration(init))
        .and_then(|declaration| tree::variable(file, declaration)?.init);
    Some(referred.map_or(strings, |init| self::strings(file, init)))
}

fn strings(file: &File<'_>, root: Id) -> BTreeSet<String> {
    let mut inside = tree::descendants(file, root, false);
    inside.push(root);
    let text = |id: Id| match file.data(id) {
        Data::Literal {
            kind: LiteralKind::String | LiteralKind::TextBlock,
        } => {
            let node = &file.ast[id];
            Some(literal::string(file.text(node.start, node.end)))
        }
        _ => None,
    };
    inside.into_iter().filter_map(text).collect()
}

fn is_manual(file: &File<'_>, class: &Class<'_>) -> bool {
    let has = |is: &dyn Fn(&Method<'_>) -> bool| {
        class
            .members
            .iter()
            .filter_map(|member| tree::method(file, *member))
            .any(|method| !method.constructor && is(method))
    };
    let streams = |name: &str, stream: &str| {
        has(&|method| {
            method.name == name
                && is_void(file, method)
                && matches!(method.params.as_slice(), [param]
                    if file.types().is_a(*param, stream))
        })
    };
    let replaces = |name: &str| {
        has(&|method| {
            method.name == name
                && method.params.is_empty()
                && method
                    .return_type
                    .is_some_and(|ty| is_exactly(file, ty, "java.lang.Object"))
        })
    };
    streams("writeObject", "java.io.ObjectOutputStream")
        && streams("readObject", "java.io.ObjectInputStream")
        || replaces("writeReplace") && replaces("readResolve")
}

fn is_lost(file: &File<'_>, ty: Ty, is_strict: bool) -> bool {
    let types = file.types();
    if ty.is_primitive() || types.is_unresolved(ty) || types.is_kind_of(ty, SERIALIZABLE) {
        return false;
    }
    if is_strict {
        return true;
    }
    let is_abstract = types.class_of(ty).is_some_and(|class| {
        types.class(class).flags & (access::INTERFACE | access::ABSTRACT) != 0
    });
    !is_abstract && ty != Ty::OBJECT && !types.is_type_variable(ty)
}

fn has_lost_element(file: &File<'_>, ty: Ty, is_strict: bool) -> bool {
    let types = file.types();
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        let is_container = types.class_of(ty).is_some()
            && (types.is_kind_of(ty, "java.util.Collection")
                || types.is_kind_of(ty, "java.util.Map"));
        if !is_container {
            continue;
        }
        for argument in types.arguments(ty).iter().copied() {
            if types.class_of(argument).is_none() {
                continue;
            }
            if is_lost(file, argument, is_strict) {
                return true;
            }
            pending.push(argument);
        }
    }
    false
}
