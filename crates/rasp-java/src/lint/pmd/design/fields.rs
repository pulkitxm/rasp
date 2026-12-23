use crate::ast::{Data, Flags, Id};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::{Variable, access};
use crate::lint::pmd::typing::{is_annotated, is_zero};
use crate::lint::pmd::{File, Violation};

const CONSTANT: Kind = ("FinalFieldCouldBeStatic", 3);

pub(super) fn constant_instance_field(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, variable) in tree::variables(file) {
        let Some(init) = variable.init else {
            continue;
        };
        let flags = tree::effective(file, id);
        if tree::role(file, id) != Role::Field
            || !flags.contains(Flags::FINAL)
            || flags.contains(Flags::STATIC)
            || !is_shareable(file, init)
        {
            continue;
        }
        let is_utility = tree::enclosing_class(file, id)
            .is_some_and(|owner| is_annotated(file, owner, &["lombok.experimental.UtilityClass"]));
        if !is_utility && !is_annotated(file, id, &["lombok.Builder.Default"]) && !is_lock(file, id)
        {
            let message = format!("The final field {} could be made static", variable.name);
            report(
                file,
                found,
                CONSTANT,
                tree::declared_span(file, id),
                message,
            );
        }
    }
}

fn is_static_field(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    match types.reference(id) {
        Some(Variable::Field { field, .. }) => types.field(field).flags & access::STATIC != 0,
        _ => false,
    }
}

fn is_instance_field(file: &File<'_>, id: Id) -> bool {
    let is_field = matches!(file.data(id), Data::Identifier { .. })
        && matches!(file.types().reference(id), Some(Variable::Field { .. }));
    is_field && !is_static_field(file, id)
}

fn is_constant(file: &File<'_>, id: Id) -> bool {
    file.types()
        .constant(id)
        .is_some_and(|folded| folded.is_constant)
}

fn is_shareable(file: &File<'_>, init: Id) -> bool {
    let types = file.types();
    let mut pending = vec![init];
    while let Some(id) = pending.pop() {
        let id = tree::strip(file, id);
        let data = file.data(id);
        let is_filled = matches!(data, Data::NewArray { ty: None, initializers: Some(values), .. }
            if !values.is_empty());
        let is_allowed = matches!(
            data,
            Data::Literal { .. } | Data::MemberSelect { name: "class", .. }
        ) || !is_filled
            && is_constant(file, id)
            && !is_instance_field(file, id)
            && !tree::descendants(file, id, true)
                .into_iter()
                .any(|id| is_instance_field(file, id));
        if is_allowed {
            continue;
        }
        let is_static = match data {
            Data::MemberSelect {
                expr,
                name: "length",
            } if types
                .component(types.type_of(tree::strip(file, *expr)))
                .is_some() =>
            {
                let array = tree::strip(file, *expr);
                is_static_field(file, array)
                    && types
                        .declaration(array)
                        .and_then(|array| tree::variable(file, array)?.init)
                        .is_some_and(|init| is_constant(file, init))
            }
            Data::Identifier { .. } | Data::MemberSelect { .. } => is_static_field(file, id),
            Data::NewArray {
                ty: Some(_),
                initializers: Some(values),
                ..
            } => values.is_empty(),
            Data::NewArray {
                ty: Some(_),
                dimensions,
                ..
            } => dimensions.iter().all(|size| is_zero(file, *size)),
            Data::Binary { left, right, .. } => {
                pending.extend([*left, *right]);
                true
            }
            Data::InstanceOf { expr, .. } => {
                pending.push(*expr);
                true
            }
            _ => false,
        };
        if !is_static {
            return false;
        }
    }
    true
}

fn is_lock(file: &File<'_>, field: Id) -> bool {
    file.types().usages(field).iter().any(|usage| {
        let is_locked = file
            .ancestors(tree::outermost(file, *usage))
            .take(2)
            .any(|above| {
                matches!(file.data(above), Data::Synchronized { expr: lock, .. }
                    if tree::strip(file, *lock) == *usage)
            });
        is_locked && is_in_instance(file, *usage)
    })
}

fn is_in_instance(file: &File<'_>, id: Id) -> bool {
    let is_member = |above: &Id| {
        file.parent(*above)
            .is_some_and(|owner| matches!(file.data(owner), Data::Class(_)))
    };
    let member = file.ancestors(id).find(is_member);
    member.is_some_and(|member| match file.data(member) {
        Data::Block { is_static, .. } => !is_static,
        _ => !tree::effective(file, member).contains(Flags::STATIC),
    })
}
