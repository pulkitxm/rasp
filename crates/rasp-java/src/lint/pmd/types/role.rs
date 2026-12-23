use super::source::Source;
use crate::ast::{Data, Id};
use crate::lint::File;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Role {
    #[default]
    Other,
    Expression,
    Type,
    Select,
    Target,
}

pub(super) fn role_of(file: &File<'_>, source: &Source<'_>, node: Id) -> Role {
    let data = file.data(node);
    let Some(parent) = file.parent(node) else {
        return Role::Other;
    };
    match data {
        Data::Identifier { .. } | Data::MemberSelect { .. } => {
            name_role(file, source.role_of(parent), parent, node)
        }
        Data::PrimitiveType { .. }
        | Data::ArrayType { .. }
        | Data::ParameterizedType { .. }
        | Data::AnnotatedType { .. }
        | Data::UnionType { .. }
        | Data::IntersectionType { .. }
        | Data::Wildcard { .. } => Role::Type,
        Data::Assignment { .. } if matches!(file.data(parent), Data::Annotation { .. }) => {
            Role::Other
        }
        Data::MethodInvocation { .. }
        | Data::NewClass { .. }
        | Data::NewArray { .. }
        | Data::ArrayAccess { .. }
        | Data::Lambda { .. }
        | Data::MemberReference { .. }
        | Data::Parenthesized { .. }
        | Data::Assignment { .. }
        | Data::CompoundAssignment { .. }
        | Data::Unary { .. }
        | Data::Binary { .. }
        | Data::Conditional { .. }
        | Data::TypeCast { .. }
        | Data::InstanceOf { .. }
        | Data::SwitchExpression { .. }
        | Data::Literal { .. } => Role::Expression,
        _ => Role::Other,
    }
}

#[expect(
    clippy::match_same_arms,
    reason = "arms are listed by meaning and keep their order"
)]
fn name_role(file: &File<'_>, above: Role, parent: Id, node: Id) -> Role {
    let when = |is_type| {
        if is_type {
            Role::Type
        } else {
            Role::Expression
        }
    };
    match file.data(parent) {
        Data::MemberSelect { name, .. } => match (above, *name) {
            (Role::Type, _) => Role::Type,
            (Role::Expression, "class" | "this" | "super") => Role::Type,
            (Role::Other, _) => Role::Other,
            _ => Role::Expression,
        },
        Data::MethodInvocation {
            select, type_args, ..
        } => {
            if *select == node {
                Role::Select
            } else {
                when(type_args.contains(&node))
            }
        }
        Data::NewClass { ty, type_args, .. } => when(*ty == node || type_args.contains(&node)),
        Data::NewArray { ty, .. } => when(*ty == Some(node)),
        Data::MemberReference {
            expr,
            type_args,
            is_new,
            ..
        } => when(*is_new && *expr == node || type_args.contains(&node)),
        Data::TypeCast { ty, .. } => when(*ty == node),
        Data::InstanceOf { target, .. } => when(*target == node),
        Data::Variable(variable) => {
            if variable.receiver_name == Some(node) {
                Role::Other
            } else {
                when(variable.ty == Some(node))
            }
        }
        Data::Method(method) => when(method.default_value != Some(node)),
        Data::Class(_)
        | Data::DeconstructionPattern { .. }
        | Data::TypeParameter { .. }
        | Data::ArrayType { .. }
        | Data::ParameterizedType { .. }
        | Data::AnnotatedType { .. }
        | Data::UnionType { .. }
        | Data::IntersectionType { .. }
        | Data::Wildcard { .. } => Role::Type,
        Data::Annotation { ty, .. } => when(*ty == node),
        Data::Assignment { target, .. } if above == Role::Other && *target == node => Role::Target,
        Data::Package { .. }
        | Data::Import { .. }
        | Data::Module { .. }
        | Data::Requires { .. }
        | Data::Exports { .. }
        | Data::Opens { .. }
        | Data::Uses { .. }
        | Data::Provides { .. } => Role::Other,
        _ => Role::Expression,
    }
}
