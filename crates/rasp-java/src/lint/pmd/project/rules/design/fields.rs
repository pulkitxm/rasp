use crate::ast::{Data, Flags, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::dataflow::{Dataflow, is_private};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::typing::is_annotated;

const IMMUTABLE: Kind = ("ImmutableField", 3);

const GENERATING: &[&str] = &[
    "lombok.Builder",
    "lombok.Data",
    "lombok.Setter",
    "lombok.Value",
];
const WRITTEN: &[&str] = &[
    "lombok.Setter",
    "picocli.CommandLine.Option",
    "picocli.CommandLine.Parameters",
];

enum Writes {
    None,
    InConstructors,
    Elsewhere,
}

pub(super) fn immutable(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        let mut flow = None;
        for (id, variable) in tree::variables(file) {
            if !is_candidate(file, id) {
                continue;
            }
            let is_reported = match writes(file, id) {
                Writes::None => variable.init.is_some(),
                Writes::InConstructors => flow
                    .get_or_insert_with(|| Dataflow::new(file))
                    .is_set_once(file, id),
                Writes::Elsewhere => false,
            };
            if is_reported {
                let message = format!("Field '{}' may be declared final", variable.name);
                let span = tree::declared_span(file, id);
                report(file, found, IMMUTABLE, span, message);
            }
        }
    })
}

fn is_candidate(file: &File<'_>, id: Id) -> bool {
    let flags = tree::effective(file, id);
    tree::role(file, id) == Role::Field
        && ![Flags::VOLATILE, Flags::STATIC, Flags::FINAL]
            .iter()
            .any(|flag| flags.contains(*flag))
        && is_private(file, id)
        && !is_annotated(file, id, WRITTEN)
        && !tree::enclosing_class(file, id)
            .is_some_and(|owner| is_annotated(file, owner, GENERATING))
}

fn writes(file: &File<'_>, field: Id) -> Writes {
    let owner = tree::enclosing_class(file, field);
    let mut writes = Writes::None;
    for usage in file.types().usages(field).iter().copied() {
        if !tree::is_written(file, usage) {
            continue;
        }
        let is_scope = |above: &Id| match file.data(*above) {
            Data::Lambda { .. } | Data::Class(_) => true,
            Data::Method(method) => method.constructor && !method.compact,
            _ => false,
        };
        let scope = file.ancestors(usage).find(is_scope);
        let is_own = scope.is_some_and(|scope| {
            tree::method(file, scope).is_some() && tree::enclosing_class(file, scope) == owner
        });
        if !is_own {
            return Writes::Elsewhere;
        }
        writes = Writes::InConstructors;
    }
    writes
}
