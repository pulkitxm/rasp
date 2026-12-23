use crate::ast::{Data, Id};
use crate::lint::pmd::File;
use crate::lint::pmd::expressions::field_access;
use crate::lint::pmd::types::{NameKind, Variable, access};

pub(super) fn class_types<'f>(file: &'f File<'_>) -> impl Iterator<Item = Id> + 'f {
    file.nodes()
        .filter(|(id, node)| {
            matches!(
                node.data,
                Data::Identifier { .. }
                    | Data::MemberSelect { .. }
                    | Data::ParameterizedType { .. }
            ) && !is_base(file, *id)
                && is_type(file, *id)
        })
        .map(|(id, _)| id)
}

fn is_base(file: &File<'_>, id: Id) -> bool {
    let above = file.parent(id).map(|above| file.data(above));
    matches!(above, Some(Data::ParameterizedType { ty, .. }) if *ty == id)
}

pub(super) fn is_type(file: &File<'_>, id: Id) -> bool {
    file.types().is_type(id) || file.types().name_kind(id) == NameKind::Type
}

pub(super) fn is_own_field(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    let Some(Variable::Field { field, .. }) = types.reference(id) else {
        return false;
    };
    match file.data(id) {
        Data::Identifier { .. } => types.field(field).flags & access::STATIC == 0,
        _ => field_access(file, id).is_some_and(|(expr, _)| {
            matches!(
                file.data(expr),
                Data::Identifier {
                    name: "this" | "super"
                }
            )
        }),
    }
}

pub(super) const fn is_loop(data: &Data<'_>) -> bool {
    matches!(
        data,
        Data::For { .. } | Data::ForEach { .. } | Data::While { .. } | Data::DoWhile { .. }
    )
}

pub(super) fn dotted(file: &File<'_>, name: Id) -> String {
    let mut parts = Vec::new();
    let mut at = Some(name);
    while let Some(id) = at {
        at = match file.data(id) {
            Data::MemberSelect { expr, name } => {
                parts.push(*name);
                Some(*expr)
            }
            Data::Identifier { name } => {
                parts.push(*name);
                None
            }
            Data::AnnotatedType { ty, .. } => Some(*ty),
            _ => None,
        };
    }
    parts.reverse();
    parts.join(".")
}

pub(super) fn is_marked_unused(name: &str) -> bool {
    name.starts_with("ignored") || name.starts_with("unused") || name == "_"
}
