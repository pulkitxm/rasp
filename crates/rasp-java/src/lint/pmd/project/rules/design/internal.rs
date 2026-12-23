use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

use crate::ast::{Class, ClassKind, Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::errorprone::list;
use crate::lint::pmd::expressions::{field_access, variable_access};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::testing::is_test_class;
use crate::lint::pmd::types::{ClassId, MethodId, Variable, access};
use crate::lint::pmd::typing::declared_nodes;
use crate::lint::pmd::{File, Violation, tree};

const INTERNAL: Kind = ("InternalApiUsage", 1);

const LISTED_PACKAGE: &str = "com.google.common.";
const LISTED: &str = include_str!("../../../../../../data/internal.txt");
const MARKS: [&str; 2] = ["TestOnly", "VisibleForTesting"];
const STATUSES: [&str; 4] = ["internal", "deprecated", "experimental", "overrideOnly"];

struct Used {
    node: Id,
    kind: &'static str,
    name: String,
    owner: ClassId,
    declaration: Option<Id>,
    is_shared: bool,
}

struct Usages<'f, 's> {
    file: &'f File<'s>,
    nodes: BTreeMap<ClassId, Id>,
}

fn listed() -> &'static HashSet<&'static str> {
    static NAMES: OnceLock<HashSet<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| LISTED.lines().collect())
}

pub(super) fn used(options: &mut Options<'_>) -> Check {
    drop(list(options, "ownPackages", ""));
    let reported = list(options, "reportedStatuses", "internal,overrideOnly");
    if !reported
        .iter()
        .all(|word| STATUSES.contains(&word.as_str()))
    {
        options.refuse("reportedStatuses");
    }
    Box::new(|file, found| {
        let package = super::packages::own_package(file);
        let is_listed = package.starts_with(LISTED_PACKAGE);
        if !is_listed && !MARKS.iter().any(|mark| file.source.contains(mark)) {
            return;
        }
        let usages = Usages {
            file,
            nodes: declared_nodes(file),
        };
        for (id, _) in file.nodes() {
            if let Some(used) = usages.used(id) {
                usages.check(&used, found);
            }
        }
    })
}

impl Usages<'_, '_> {
    fn used(&self, id: Id) -> Option<Used> {
        let file = self.file;
        let types = file.types();
        let is_constructor = matches!(file.data(id), Data::NewClass { .. });
        if is_constructor || tree::called(file, id).is_some() {
            let method = types.call(id).sig.sym;
            if method == MethodId::UNRESOLVED {
                return None;
            }
            let method = types.method(method);
            return Some(Used {
                node: id,
                kind: if is_constructor {
                    "Constructor"
                } else {
                    "Method"
                },
                name: if is_constructor {
                    "new".to_owned()
                } else {
                    method.name
                },
                owner: method.owner,
                declaration: method
                    .declaration
                    .filter(|id| tree::method(file, *id).is_some()),
                is_shared: method.flags & access::VISIBILITY == 0,
            });
        }
        if field_access(file, id).is_none() && variable_access(file, id).is_none() {
            return None;
        }
        let Some(Variable::Field { field, .. }) = types.reference(id) else {
            return None;
        };
        let field = types.field(field);
        Some(Used {
            node: id,
            kind: "Field",
            name: field.name,
            owner: field.owner,
            declaration: field.declaration,
            is_shared: field.flags & access::VISIBILITY == 0,
        })
    }

    fn check(&self, used: &Used, found: &mut Vec<Violation>) {
        let file = self.file;
        let owner = self.nodes.get(&used.owner).copied();
        let is_own = owner.is_some_and(|owner| self.top(owner) == self.top(used.node));
        let class = file.types().class(used.owner);
        let member = format!("{}#{}", class.binary, used.name);
        let is_listed = |name: &str| owner.is_none() && listed().contains(name);
        let parts = [
            (
                used.kind,
                &used.name,
                used.declaration,
                used.is_shared && is_listed(&member),
            ),
            ("Class", &class.simple, owner, is_listed(&class.binary)),
        ];
        for (kind, name, declaration, is_listed) in parts {
            let is_restricted = is_listed
                || declaration.is_some_and(|id| {
                    is_marked(file, id, "TestOnly")
                        || !is_own && is_marked(file, id, "VisibleForTesting")
                });
            if is_restricted && !self.is_in_test(used.node) {
                let message =
                    format!("Do not use internal APIs. {kind} '{name}' is restricted to tests.");
                let span = tree::span(file, tree::outermost(file, used.node));
                report(file, found, INTERNAL, span, message);
            }
        }
    }

    fn top(&self, id: Id) -> Option<Id> {
        let is_class = |above: &Id| tree::class(self.file, *above).is_some();
        let above = self.file.ancestors(id).filter(is_class).last();
        above.or_else(|| Some(id).filter(is_class))
    }

    fn is_in_test(&self, id: Id) -> bool {
        let file = self.file;
        file.ancestors(id).any(|above| {
            tree::class(file, above).is_some_and(|class| {
                is_declaration(class) && is_test_class(file, &self.nodes, above, class)
            })
        })
    }
}

const fn is_declaration(class: &Class<'_>) -> bool {
    matches!(class.kind, ClassKind::Class | ClassKind::Interface) && !tree::is_anonymous(class)
}

fn is_marked(file: &File<'_>, declaration: Id, mark: &str) -> bool {
    let annotations = tree::modifiers(file, declaration).map(|id| tree::annotations(file, id));
    let is_mark = |annotation: &Id| match file.data(*annotation) {
        Data::Annotation { ty, .. } => tree::simple_name(file, *ty) == Some(mark),
        _ => false,
    };
    annotations.is_some_and(|all| all.iter().any(is_mark))
}
