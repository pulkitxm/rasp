use super::metrics::{self, Paths};
use super::number;
use crate::ast::{Class, ClassKind, Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::accessors::Fields;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Visibility};

const DATA: Kind = ("DataClass", 3);
const GOD: Kind = ("GodClass", 3);

const FEW: usize = 3;
const MANY: usize = 5;
const HIGH: usize = 31;
const VERY_HIGH: usize = 47;

#[derive(Debug, Default)]
struct Surface {
    accessors: usize,
    fields: usize,
    operations: usize,
    services: usize,
}

impl Surface {
    fn new(file: &File<'_>, class: &Class<'_>) -> Self {
        let mut surface = Self::default();
        let mut fields = None;
        for &member in &class.members {
            match file.data(member) {
                Data::Method(method) if !method.constructor => {
                    let fields = fields.get_or_insert_with(|| Fields::new(file, class));
                    let is_accessor = fields.is_accessor(file, method);
                    let is_visible = tree::visibility(file, member) != Visibility::Private;
                    surface.accessors += usize::from(is_accessor);
                    surface.operations += usize::from(is_visible);
                    surface.services += usize::from(is_visible && !is_accessor);
                }
                Data::Variable(variable) if !variable.enum_constant => {
                    let is_public = tree::visibility(file, member) == Visibility::Public;
                    surface.fields += usize::from(is_public);
                }
                _ => {}
            }
        }
        surface
    }

    fn is_data(&self, complexity: usize) -> bool {
        let data = self.accessors + self.fields;
        self.services * 3 < self.operations.max(1)
            && (data > FEW && complexity < HIGH || data > MANY && complexity < VERY_HIGH)
    }
}

pub(super) fn data(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        let totals = metrics::cyclomatic(file, Paths::default());
        for (id, class) in tree::classes(file) {
            if tree::is_interface(class) {
                continue;
            }
            let (complexity, _) = totals.of_operations(file, class);
            let surface = Surface::new(file, class);
            if surface.is_data(complexity) {
                let message = format!(
                    "The class '{}' is suspected to be a Data Class (WOC={}, NOPA={}, NOAM={}, WMC={})",
                    class.name,
                    percentage(surface.services, surface.operations),
                    number(surface.fields),
                    number(surface.accessors),
                    number(complexity)
                );
                report(file, found, DATA, tree::name_span(file, id), message);
            }
        }
    })
}

#[expect(
    clippy::integer_division,
    reason = "the division is meant to round down"
)]
fn percentage(part: usize, whole: usize) -> String {
    let whole = whole.max(1);
    let rounded = (200_000 * part + whole) / (2 * whole);
    format!("{}.{:03}%", rounded / 1000, rounded % 1000)
}

pub(super) fn god(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        let totals = metrics::cyclomatic(file, Paths::default());
        let is_complex = |class: &Class<'_>| {
            class.kind == ClassKind::Class
                && !tree::is_anonymous(class)
                && totals.of_operations(file, class).0 >= VERY_HIGH
        };
        let classes: Vec<(Id, &Class<'_>)> = tree::classes(file)
            .filter(|(_, class)| is_complex(class))
            .collect();
        if classes.is_empty() {
            return;
        }
        let foreign = metrics::foreign_accesses(file);
        for (id, class) in classes {
            if foreign.of(id) <= MANY {
                continue;
            }
            let (related, pairs) = metrics::cohesion(file, id, class);
            if related * 3 < pairs.max(1) {
                let message = format!(
                    "Possible God Class (WMC={}, ATFD={}, TCC={})",
                    number(totals.of_operations(file, class).0),
                    number(foreign.of(id)),
                    percentage(related, pairs)
                );
                report(file, found, GOD, tree::name_span(file, id), message);
            }
        }
    })
}
