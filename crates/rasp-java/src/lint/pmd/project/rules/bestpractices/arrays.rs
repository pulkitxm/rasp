use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::expressions::accessed;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Visibility};
use crate::lint::pmd::{File, Violation};

use super::nodes::is_own_field;

const STORED: Kind = ("ArrayIsStoredDirectly", 3);

pub(super) fn stored_directly(options: &mut Options<'_>) -> Check {
    let allows_private = options.flag("allowPrivate", true);
    Box::new(move |file, found| {
        for (id, method) in tree::methods(file) {
            if method.compact
                || method.body.is_none()
                || allows_private && tree::visibility(file, id) == Visibility::Private
            {
                continue;
            }
            let types = file.types();
            for param in &method.params {
                if types.component(types.type_of(*param)).is_some() {
                    stored(file, *param, found);
                }
            }
        }
    })
}

fn stored(file: &File<'_>, param: Id, found: &mut Vec<Violation>) {
    for usage in file.types().usages(param).iter() {
        if tree::is_written(file, *usage) {
            return;
        }
        let Some(assignment) = tree::parent(file, *usage) else {
            continue;
        };
        let (Data::Assignment { target, value } | Data::CompoundAssignment { target, value, .. }) =
            file.data(assignment)
        else {
            continue;
        };
        if tree::strip(file, *value) == *usage && is_own_field(file, tree::strip(file, *target)) {
            let name = accessed(file, *usage).unwrap_or_default();
            let message = format!("The user-supplied array '{name}' is stored directly.");
            report(
                file,
                found,
                STORED,
                tree::location(file, assignment),
                message,
            );
        }
    }
}
