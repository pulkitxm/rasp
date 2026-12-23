use crate::ast::{Class, ClassKind, Data, Flags, Id, Method};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::Ty;
use crate::lint::pmd::{File, Violation};

const CLONE: Kind = ("CloneMethodMustImplementCloneable", 3);
const COMPARABLE: Kind = ("OverrideBothEqualsAndHashCodeOnComparable", 3);
const OVERRIDE: Kind = ("OverrideBothEqualsAndHashcode", 3);

const GENERATING: [&str; 3] = ["lombok.EqualsAndHashCode", "lombok.Data", "lombok.Value"];

pub(super) fn equals_and_hash_code(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, class) in tree::classes(file) {
        let is_checked = matches!(class.kind, ClassKind::Class | ClassKind::Record);
        if !is_checked && !tree::is_anonymous(class) {
            continue;
        }
        let (equals, hash_code) = overridden(file, class);
        if equals.is_some() == hash_code.is_some() && !compares(file, class) {
            continue;
        }
        let mut add = |kind: Kind, method: Id, message: &str| {
            report(file, found, kind, tree::name_span(file, method), message);
        };
        if !file.types().inherits(id, "java.lang.Comparable") {
            if let (Some(method), None) | (None, Some(method)) = (equals, hash_code) {
                add(
                    OVERRIDE,
                    method,
                    "Ensure you override both equals() and hashCode()",
                );
            }
            continue;
        }
        if file.types().inherits(id, "java.lang.Enum") {
            continue;
        }
        let Some(compare_to) = members(file, class)
            .find(|(id, method)| is_compare_to(file, *id, method))
            .map(|(id, _)| id)
        else {
            continue;
        };
        match (equals, hash_code) {
            (None, None) => {
                let is_generated = GENERATING.iter().any(|name| {
                    let annotation = file.types().annotation(class.modifiers, name);
                    annotation.is_some()
                });
                if !is_generated && class.kind != ClassKind::Record {
                    let message = "When implementing Comparable, both equals() and hashCode() should be overridden";
                    add(COMPARABLE, compare_to, message);
                }
            }
            (None, Some(method)) => {
                let message = "When implementing Comparable, equals() should be overridden";
                add(COMPARABLE, method, message);
            }
            (Some(method), None) => {
                let message = "When implementing Comparable, hashCode() should be overridden";
                add(COMPARABLE, method, message);
            }
            _ => {}
        }
    }
}

fn members<'f, 's>(
    file: &'f File<'s>,
    class: &'f Class<'s>,
) -> impl Iterator<Item = (Id, &'f Method<'s>)> {
    let members = class.members.iter();
    members.filter_map(|id| {
        let method = tree::method(file, *id)?;
        (!method.constructor).then_some((*id, method))
    })
}

fn is_instance(file: &File<'_>, id: Id) -> bool {
    !tree::explicit(file, id, Flags::STATIC)
}

fn overridden<'s>(file: &File<'s>, class: &Class<'s>) -> (Option<Id>, Option<Id>) {
    let (mut equals, mut hash_code) = (None, None);
    for (id, method) in members(file, class) {
        match (method.name, method.params.as_slice()) {
            ("equals", [param])
                if is_instance(file, id) && file.types().type_of(*param) == Ty::OBJECT =>
            {
                equals = Some(id);
            }
            ("hashCode", []) if is_instance(file, id) => hash_code = Some(id),
            _ => continue,
        }
        if equals.is_some() && hash_code.is_some() {
            break;
        }
    }
    (equals, hash_code)
}

fn is_compare_to(file: &File<'_>, id: Id, method: &Method<'_>) -> bool {
    let is_int = |ty: Id| matches!(file.data(ty), Data::PrimitiveType { name: "int" });
    method.name == "compareTo"
        && method.params.len() == 1
        && method.return_type.is_some_and(is_int)
        && is_instance(file, id)
}

fn compares<'s>(file: &File<'s>, class: &Class<'s>) -> bool {
    members(file, class).any(|(id, method)| is_compare_to(file, id, method))
}

pub(super) fn clone_without_interface(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in tree::methods(file) {
        if method.name != "clone"
            || method.constructor
            || !method.params.is_empty()
            || !is_instance(file, id)
            || method.body.is_some_and(|body| only_refuses(file, body))
        {
            continue;
        }
        let Some(owner) = tree::enclosing_class(file, id) else {
            continue;
        };
        let is_plain = tree::class(file, owner).is_some_and(|class| {
            matches!(class.kind, ClassKind::Class | ClassKind::Interface)
                && !tree::is_anonymous(class)
        });
        if is_plain && !file.types().inherits(owner, "java.lang.Cloneable") {
            let message =
                "clone() method should be implemented only if implementing Cloneable interface";
            report(file, found, CLONE, tree::name_span(file, id), message);
        }
    }
}

fn only_refuses(file: &File<'_>, body: Id) -> bool {
    let mut throws = false;
    for id in tree::descendants(file, body, false) {
        match file.data(id) {
            Data::Return { .. } => return false,
            Data::Throw { expr } => {
                if !file
                    .types()
                    .is_a(*expr, "java.lang.CloneNotSupportedException")
                {
                    return false;
                }
                throws = true;
            }
            _ => {}
        }
    }
    throws
}
