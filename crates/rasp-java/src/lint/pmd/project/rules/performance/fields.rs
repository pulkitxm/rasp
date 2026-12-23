use crate::ast::{Data, Flags, Id};
use crate::lint::pmd::expressions::{accessed, boolean, is_null};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::{Constant, Ty};
use crate::lint::pmd::typing::is_annotated;
use crate::lint::pmd::{File, Violation};

const RULE: Kind = ("RedundantFieldInitializer", 3);

pub(super) fn redundant_initializers(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, variable) in tree::variables(file) {
        let Some(init) = variable.init else {
            continue;
        };
        let is_changeable = tree::role(file, id) == Role::Field
            && !tree::effective(file, id).contains(Flags::FINAL);
        if !is_changeable || !is_default(file, id, tree::strip(file, init)) {
            continue;
        }
        let is_value = tree::enclosing_class(file, id)
            .is_some_and(|class| is_annotated(file, class, &["lombok.Value"]));
        if !is_value {
            let message = format!(
                "Avoid using redundant field initializer for '{}'",
                variable.name
            );
            report(file, found, RULE, tree::declared_span(file, id), message);
        }
    }
}

fn is_default(file: &File<'_>, id: Id, init: Id) -> bool {
    let types = file.types();
    let ty = types.type_of(id);
    if !ty.is_primitive() {
        return is_null(file, init);
    }
    if ty == Ty::BOOLEAN {
        return boolean(file, init) == Some(false);
    }
    let names_nothing = |id: &Id| {
        !matches!(
            file.data(*id),
            Data::Identifier { .. } | Data::MemberSelect { .. }
        ) || accessed(file, *id).is_none()
    };
    let is_zero = types.constant(init).is_some_and(|folded| {
        folded.is_constant
            && folded.value.is_number()
            && !matches!(folded.value, Constant::Bool(_))
            && folded.value.double() == 0.0
    });
    is_zero
        && names_nothing(&init)
        && tree::descendants(file, init, false)
            .iter()
            .all(names_nothing)
}
