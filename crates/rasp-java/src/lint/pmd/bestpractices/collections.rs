use super::super::report::{Kind, report};
use super::super::tree;
use super::super::types::access;
use super::super::{File, Violation};
use crate::ast::{Class, Data, Id};

const RULE: Kind = ("LooseCoupling", 3);

pub(super) fn implementations(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, node) in file.nodes() {
        if !is_outermost(file, id, &node.data) || is_allowed(file, id) {
            continue;
        }
        let ty = types.type_of(id);
        let Some(class) = types.class_of(ty) else {
            continue;
        };
        let is_collection =
            types.is_kind_of(ty, "java.util.Collection") || types.is_kind_of(ty, "java.util.Map");
        if !is_collection
            || types.class(class).flags & access::INTERFACE != 0
            || types.is_subtype_of(ty, "java.util.Properties")
            || is_in_overriding_signature(file, id)
        {
            continue;
        }
        let name = tree::simple_name(file, id).unwrap_or_default();
        let message =
            format!("Avoid using implementation types like '{name}'; use the interface instead");
        report(file, found, RULE, tree::span(file, id), message);
    }
}

fn is_outermost(file: &File<'_>, id: Id, data: &Data<'_>) -> bool {
    let is_name = matches!(
        data,
        Data::Identifier { .. } | Data::MemberSelect { .. } | Data::ParameterizedType { .. }
    );
    if !is_name || !file.types().is_type(id) {
        return false;
    }
    let mut child = id;
    for above in file.ancestors(id) {
        match file.data(above) {
            Data::AnnotatedType { .. } => child = above,
            Data::ParameterizedType { ty, .. } => return *ty != child,
            Data::MemberSelect { .. } | Data::Annotation { .. } => return false,
            _ => return true,
        }
    }
    true
}

fn is_allowed(file: &File<'_>, id: Id) -> bool {
    let mut child = id;
    let mut is_array = false;
    for above in file.ancestors(id) {
        match file.data(above) {
            Data::AnnotatedType { .. } => child = above,
            Data::ArrayType { .. } if !is_array => {
                is_array = true;
                child = above;
            }
            Data::NewArray { .. } => return true,
            _ if is_array => return false,
            Data::NewClass { ty, .. } => return *ty == child,
            Data::TypeCast { .. }
            | Data::InstanceOf { .. }
            | Data::MemberSelect { .. }
            | Data::MemberReference { .. } => return true,
            Data::Class(class) => return extends(class, child),
            _ => return false,
        }
    }
    false
}

fn extends(class: &Class<'_>, ty: Id) -> bool {
    class.extends == Some(ty) || tree::is_interface(class) && class.implements.contains(&ty)
}

fn is_in_overriding_signature(file: &File<'_>, id: Id) -> bool {
    let owner = file.ancestors(id).find(|above| match file.data(*above) {
        Data::Method(method) => !method.constructor,
        Data::Block { .. } => true,
        _ => false,
    });
    owner.is_some_and(|owner| {
        tree::method(file, owner).is_some() && file.types().overridden(owner).is_some()
    })
}
