use crate::ast::{Class, ClassKind, Data, Flags, Id, Method};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role, Visibility};
use crate::lint::pmd::types::{MethodId, access};
use crate::lint::pmd::{File, utility};

const PUBLIC: Kind = ("PublicMemberInNonPublicType", 3);
const STATIC: Kind = ("MutableStaticState", 3);

pub(super) fn mutable_static(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (id, _) in tree::first_declarators(file, Role::Field) {
            let flags = tree::effective(file, id);
            if flags.contains(Flags::STATIC)
                && !flags.contains(Flags::PRIVATE)
                && !flags.contains(Flags::FINAL)
            {
                let span = tree::name_span(file, id);
                report(
                    file,
                    found,
                    STATIC,
                    span,
                    "Do not use non-final non-private static fields",
                );
            }
        }
    })
}

pub(super) fn public_in_non_public(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (id, node) in file.nodes() {
            let (span, name) = match &node.data {
                Data::Method(method) => (tree::name_span(file, id), method.name),
                Data::Variable(variable) if tree::role(file, id) == Role::Field => {
                    (tree::declared_span(file, id), variable.name)
                }
                Data::Class(class) if class.kind != ClassKind::Record => {
                    (tree::name_span(file, id), class.name)
                }
                _ => continue,
            };
            if is_misleading(file, id) && !is_needed(file, id) {
                let message = format!("Public member '{name}' declared in a non-public type");
                report(file, found, PUBLIC, span, message);
            }
        }
    })
}

fn is_misleading(file: &File<'_>, id: Id) -> bool {
    let Some((owner, class)) =
        tree::enclosing_class(file, id).and_then(|owner| Some((owner, tree::class(file, owner)?)))
    else {
        return false;
    };
    let mut around = std::iter::once(owner).chain(
        file.ancestors(owner)
            .filter(|above| tree::class(file, *above).is_some()),
    );
    tree::visibility(file, id) == Visibility::Public
        && !tree::is_interface(class)
        && around.any(|class| tree::visibility(file, class) != Visibility::Public)
}

fn is_needed(file: &File<'_>, id: Id) -> bool {
    let Some(method) = tree::method(file, id).filter(|method| !method.constructor) else {
        return false;
    };
    let types = file.types();
    let overrides_public = types.overridden(id).is_some_and(|above| {
        above.sym == MethodId::UNRESOLVED || types.method(above.sym).flags & access::PUBLIC != 0
    });
    let owner = tree::enclosing_class(file, id).and_then(|owner| tree::class(file, owner));
    overrides_public || owner.is_some_and(|owner| is_main(file, owner, id, method))
}

fn is_main(file: &File<'_>, class: &Class<'_>, id: Id, method: &Method<'_>) -> bool {
    utility::is_main(file, class, id, method)
        && (!method.params.is_empty()
            || tree::explicit(file, id, Flags::STATIC)
            || !inherits_main(file, id))
}

fn inherits_main(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    let owner = file.ancestors(id).find(|above| {
        tree::class(file, *above).is_some_and(|class| {
            !tree::is_anonymous(class)
                && matches!(class.kind, ClassKind::Class | ClassKind::Interface)
        })
    });
    let Some(owner) = owner.and_then(|owner| types.declared_class(owner)) else {
        return false;
    };
    let takes_strings = |params: &[_]| match params {
        [param] => types
            .component(*param)
            .is_some_and(|ty| types.is_exactly(ty, "java.lang.String")),
        _ => false,
    };
    let above = types.supertypes(types.declared_type(owner));
    above
        .iter()
        .filter_map(|ty| types.class_of(*ty))
        .flat_map(|class| types.declared_methods(class))
        .any(|(method, params)| {
            let info = types.method(method);
            info.name == "main" && info.flags & access::STATIC == 0 && takes_strings(&params)
        })
}
