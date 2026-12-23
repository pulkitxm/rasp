use super::list;
use crate::ast::{Flags, Id, Variable};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::codestyle::{CAMEL, CONSTANT, Convention, check_name};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::Kind;
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::typing::is_annotated;
use crate::lint::pmd::{File, Violation};

const RULE: Kind = ("FieldNamingConventions", 1);
const UTILITY: &str = "lombok.experimental.UtilityClass";

struct FieldNames {
    public_constants: Convention,
    constants: Convention,
    enum_constants: Convention,
    finals: Convention,
    statics: Convention,
    others: Convention,
    exclusions: Vec<String>,
}

pub(super) fn names(options: &mut Options<'_>) -> Check {
    let names = FieldNames {
        public_constants: Convention::read(options, "publicConstantPattern", CONSTANT),
        constants: Convention::read(options, "constantPattern", CONSTANT),
        enum_constants: Convention::read(options, "enumConstantPattern", CONSTANT),
        finals: Convention::read(options, "finalFieldPattern", CAMEL),
        statics: Convention::read(options, "staticFieldPattern", CAMEL),
        others: Convention::read(options, "defaultFieldPattern", CAMEL),
        exclusions: list(
            options,
            "exclusions",
            "serialVersionUID,serialPersistentFields",
        ),
    };
    Box::new(move |file, found| {
        for (id, variable) in tree::variables(file) {
            names.check(file, id, variable, found);
        }
    })
}

impl FieldNames {
    fn check(&self, file: &File<'_>, id: Id, variable: &Variable<'_>, found: &mut Vec<Violation>) {
        let role = tree::role(file, id);
        let name = variable.name;
        let (kind, convention) = match role {
            Role::EnumConstant => ("enum constant", &self.enum_constants),
            Role::Field if !self.exclusions.iter().any(|one| one == name) => self.field(file, id),
            _ => return,
        };
        let span = tree::declared_span(file, id);
        check_name(file, found, RULE, span, (kind, name, convention));
    }

    fn field(&self, file: &File<'_>, id: Id) -> (&'static str, &Convention) {
        let flags = tree::effective(file, id);
        let is_final = flags.contains(Flags::FINAL);
        let is_static = flags.contains(Flags::STATIC);
        let is_public = flags.contains(Flags::PUBLIC);
        let kind = match (is_final, is_static) {
            (true, true) if is_public => "public constant",
            (true, true) => "constant",
            (true, false) => "final field",
            (false, true) => "static field",
            (false, false) => "field",
        };
        let is_static = is_static
            || tree::enclosing_class(file, id)
                .is_some_and(|class| is_annotated(file, class, &[UTILITY]));
        let convention = match (is_final, is_static) {
            (true, true) if is_public => &self.public_constants,
            (true, true) => &self.constants,
            (true, false) => &self.finals,
            (false, true) => &self.statics,
            (false, false) => &self.others,
        };
        (kind, convention)
    }
}
