use super::File;
use super::tree;
use super::types::{NameKind, Variable};
use crate::ast::{BinaryOp, Data, Id, LiteralKind};

pub fn variable_access<'s>(file: &File<'s>, id: Id) -> Option<&'s str> {
    let Data::Identifier { name } = file.data(id) else {
        return None;
    };
    (file.types().name_kind(id) == NameKind::Variable).then_some(*name)
}

pub fn field_access<'s>(file: &File<'s>, id: Id) -> Option<(Id, &'s str)> {
    let Data::MemberSelect { expr, name } = file.data(id) else {
        return None;
    };
    let is_field = file.types().name_kind(id) == NameKind::Variable;
    is_field.then(|| (tree::strip(file, *expr), *name))
}

pub fn accessed<'s>(file: &File<'s>, id: Id) -> Option<&'s str> {
    variable_access(file, id).or_else(|| field_access(file, id).map(|(_, name)| name))
}

pub fn is_same_variable(left: Variable, right: Variable) -> bool {
    match (left, right) {
        (Variable::Local(left), Variable::Local(right)) => left == right,
        (Variable::Field { field: left, .. }, Variable::Field { field: right, .. }) => {
            left == right
        }
        _ => false,
    }
}

pub fn refers(file: &File<'_>, id: Id, variable: Id) -> bool {
    accessed(file, id).is_some() && file.types().declaration(id) == Some(variable)
}

pub fn constructor_call<'f>(file: &'f File<'_>, id: Id) -> Option<(Id, &'f [Id])> {
    let Data::NewClass { ty, args, .. } = file.data(id) else {
        return None;
    };
    let above = file
        .parent(id)
        .and_then(|above| tree::variable(file, above));
    let is_constant = above.is_some_and(|above| above.enum_constant);
    (!is_constant).then_some((*ty, args.as_slice()))
}

pub fn is_null(file: &File<'_>, id: Id) -> bool {
    tree::is_literal(file, id, LiteralKind::Null)
}

pub fn boolean(file: &File<'_>, id: Id) -> Option<bool> {
    let id = tree::strip(file, id);
    let (start, end) = tree::span(file, id);
    tree::is_literal(file, id, LiteralKind::Boolean).then(|| file.text(start, end) == "true")
}

pub fn equality(file: &File<'_>, id: Id) -> Option<(BinaryOp, Id, Id)> {
    match tree::stripped(file, id) {
        Data::Binary {
            op: op @ (BinaryOp::Equal | BinaryOp::NotEqual),
            left,
            right,
        } => Some((*op, tree::strip(file, *left), tree::strip(file, *right))),
        _ => None,
    }
}

pub fn compared_to_null(file: &File<'_>, id: Id) -> Option<Id> {
    let (_, left, right) = equality(file, id)?;
    if is_null(file, left) {
        Some(right)
    } else {
        is_null(file, right).then_some(left)
    }
}

pub fn within(file: &File<'_>, root: Id) -> Vec<Id> {
    let root = tree::strip(file, root);
    let mut all = vec![root];
    all.extend(tree::descendants(file, root, false));
    all
}

pub fn is_operand(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    types.is_expression(id) && !matches!(file.data(id), Data::Parenthesized { .. })
}

pub fn declared_type(file: &File<'_>, variable: Id) -> Option<Id> {
    let mut ty = tree::variable(file, variable)?.ty?;
    let (name, _) = tree::name_span(file, variable);
    while let Data::ArrayType { element } = file.data(ty) {
        if file.ast[ty].end <= name {
            break;
        }
        ty = *element;
    }
    Some(ty)
}
