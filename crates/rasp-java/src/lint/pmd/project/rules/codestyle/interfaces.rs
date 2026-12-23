use super::classes::is_class_or_interface;
use super::list;
use crate::ast::Id;
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::types::Ty;
use crate::lint::pmd::{File, Violation, tree};

const RULE: Kind = ("UnnecessaryInterfaceDeclaration", 4);

pub(super) fn repeated(options: &mut Options<'_>) -> Check {
    let allowed = list(options, "allowedInterfaces", "java.io.Serializable");
    Box::new(move |file, found| {
        for (_, class) in tree::classes(file) {
            if !is_class_or_interface(class) || class.implements.is_empty() {
                continue;
            }
            let types = file.types();
            let declared = class.extends.iter().chain(&class.implements);
            let declared: Vec<(Id, Ty)> = declared.map(|ty| (*ty, types.type_of(*ty))).collect();
            for (at, one) in declared.iter().enumerate() {
                for other in declared.iter().take(at) {
                    compare(file, &allowed, *one, *other, found);
                    compare(file, &allowed, *other, *one, found);
                }
            }
        }
    })
}

fn compare(
    file: &File<'_>,
    allowed: &[String],
    (node, above): (Id, Ty),
    (_, ty): (Id, Ty),
    found: &mut Vec<Violation>,
) {
    let types = file.types();
    if !types.is_type_a(ty, above) {
        return;
    }
    let shown = types.print(above);
    if allowed.contains(&shown) {
        return;
    }
    let provider = types.print(ty);
    let message =
        format!("Unnecessary interface declaration '{shown}', already provided by '{provider}'.");
    report(file, found, RULE, tree::span(file, node), message);
}
