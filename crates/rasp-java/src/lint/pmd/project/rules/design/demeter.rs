use super::positive;
use crate::ast::{BinaryOp, Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::accessors::word_after;
use crate::lint::pmd::dataflow::Dataflow;
use crate::lint::pmd::expressions::{accessed, compared_to_null, field_access, variable_access};
use crate::lint::pmd::printing::print;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::{NameKind, Ty, Variable, access};

const DEMETER: Kind = ("LawOfDemeter", 3);

const TRUSTED: i64 = 0;
const ACCESSIBLE: i64 = 1;

const CONTAINERS: [&str; 4] = [
    "java.util.stream.Stream",
    "java.lang.Class",
    "org.w3c.dom.NodeList",
    "org.w3c.dom.NamedNodeMap",
];

#[derive(Debug, Default)]
struct Plan {
    more: i64,
    least: Option<i64>,
    from: Vec<Id>,
}

impl Plan {
    const fn known(degree: i64) -> Self {
        Self {
            more: 0,
            least: Some(degree),
            from: Vec::new(),
        }
    }

    fn of(expression: Id, more: i64) -> Self {
        Self {
            more,
            least: None,
            from: vec![expression],
        }
    }
}

struct Step {
    id: Id,
    plan: Plan,
    next: usize,
}

struct Degrees<'f, 's> {
    file: &'f File<'s>,
    flow: Dataflow,
    known: Vec<Option<i64>>,
}

pub(super) fn law(options: &mut Options<'_>) -> Check {
    let radius = positive(options, "trustRadius", 1);
    let foreign = i64::try_from(radius).map_or(i64::MAX, |radius| radius.saturating_add(1));
    Box::new(move |file, found| {
        let mut degrees = Degrees {
            file,
            flow: Dataflow::new(file),
            known: vec![None; file.ast.len()],
        };
        for (id, _) in file.nodes() {
            let (qualifier, name, start) = if let Some((qualifier, name)) = field_access(file, id) {
                (qualifier, name, "Access to field")
            } else if let Some((Some(qualifier), name, _)) = tree::called(file, id) {
                (qualifier, name, "Call to")
            } else {
                continue;
            };
            let qualifier = tree::strip(file, qualifier);
            if degrees.is_reported(id, qualifier, foreign) {
                let message = format!(
                    "{start} `{name}` on foreign value `{}` (degree {})",
                    print(file, qualifier, usize::MAX),
                    degrees.of(qualifier)
                );
                let span = tree::span(file, tree::outermost(file, id));
                report(file, found, DEMETER, span, message);
            }
        }
    })
}

impl Degrees<'_, '_> {
    fn is_reported(&mut self, id: Id, qualifier: Id, foreign: i64) -> bool {
        let file = self.file;
        if self.of(id) == foreign && !escapes(file, id) && !is_discarded(file, id) {
            let stored = tree::parent(file, id).filter(|above| {
                tree::variable(file, *above).is_some_and(|variable| !variable.enum_constant)
            });
            return stored.is_none_or(|variable| is_kept(file, variable));
        }
        if variable_access(file, qualifier).is_none() || self.of(qualifier) != foreign {
            return false;
        }
        let types = file.types();
        types.reference(qualifier).is_some()
            && !types
                .declaration(qualifier)
                .is_some_and(|variable| is_kept(file, variable))
    }

    fn of(&mut self, root: Id) -> i64 {
        let mut steps = Vec::new();
        let mut last = self.enter(root, &mut steps);
        while let Some(step) = steps.last_mut() {
            if let Some(degree) = last.take() {
                step.plan.least = Some(step.plan.least.map_or(degree, |least| least.max(degree)));
            }
            if let Some(from) = step.plan.from.get(step.next) {
                step.next += 1;
                let from = *from;
                last = self.enter(from, &mut steps);
                continue;
            }
            let degree = step.plan.more + step.plan.least.unwrap_or(TRUSTED);
            self.store(step.id, degree);
            drop(steps.pop());
            last = Some(degree);
        }
        last.unwrap_or(TRUSTED)
    }

    fn enter(&mut self, id: Id, steps: &mut Vec<Step>) -> Option<i64> {
        let id = tree::strip(self.file, id);
        if let Some(degree) = self.known.get(id.0 as usize).copied().flatten() {
            return Some(degree);
        }
        self.store(id, -1);
        steps.push(Step {
            id,
            plan: self.plan(id),
            next: 0,
        });
        None
    }

    fn store(&mut self, id: Id, degree: i64) {
        if let Some(known) = self.known.get_mut(id.0 as usize) {
            *known = Some(degree);
        }
    }

    fn plan(&self, id: Id) -> Plan {
        let file = self.file;
        if variable_access(file, id).is_some() {
            return self.variable(id);
        }
        if let Some((qualifier, _)) = field_access(file, id) {
            return field(file, id, qualifier);
        }
        match file.data(id) {
            Data::MethodInvocation { .. } => call(file, id),
            Data::ArrayAccess { expr, .. } => Plan::of(*expr, 0),
            Data::Identifier {
                name: "this" | "super",
            }
            | Data::MemberSelect {
                name: "this" | "super",
                ..
            } => Plan::known(TRUSTED),
            Data::MemberSelect { name: "class", .. } => Plan::known(ACCESSIBLE),
            _ if file.types().name_kind(id) == NameKind::Type => Plan::known(TRUSTED),
            _ => Plan::known(ACCESSIBLE),
        }
    }

    fn variable(&self, id: Id) -> Plan {
        let types = self.file.types();
        let field = match types.reference(id) {
            Some(Variable::Field { field, .. }) => Some(types.field(field)),
            _ => None,
        };
        let unknown = Plan::known(if field.is_some() { ACCESSIBLE } else { TRUSTED });
        let Some(declaration) = types.declaration(id) else {
            return unknown;
        };
        if let Some(reaching) = self.flow.reaching(id) {
            if reaching.is_partial {
                return unknown;
            }
            return self.defined(declaration, reaching.values);
        }
        if field.is_some_and(|field| field.flags & access::FINAL != 0) {
            return self.defined(declaration, final_values(self.file, declaration));
        }
        unknown
    }

    fn defined(&self, variable: Id, values: Vec<Id>) -> Plan {
        if values.is_empty() {
            return Plan::known(TRUSTED);
        }
        let file = self.file;
        match tree::role(file, variable) {
            Role::Parameter | Role::LambdaParameter => Plan::known(ACCESSIBLE),
            Role::ForEach => match tree::parent_data(file, variable) {
                Some(Data::ForEach { expr, .. }) => Plan::of(*expr, 0),
                _ => Plan::known(TRUSTED),
            },
            _ => Plan {
                more: 0,
                least: values.contains(&variable).then_some(TRUSTED),
                from: values
                    .into_iter()
                    .filter(|value| *value != variable)
                    .collect(),
            },
        }
    }
}

fn final_values(file: &File<'_>, field: Id) -> Vec<Id> {
    let mut values = Vec::new();
    for usage in file.types().usages(field).iter().copied() {
        match tree::parent(file, usage).map(|above| (above, file.data(above))) {
            Some((
                _,
                Data::Assignment { target, value } | Data::CompoundAssignment { target, value, .. },
            )) if tree::strip(file, *target) == usage => {
                values.push(*value);
            }
            Some((above, _)) if tree::is_written(file, usage) => values.push(above),
            _ => {}
        }
    }
    let variable = tree::variable(file, field).filter(|variable| !variable.enum_constant);
    values.extend(variable.and_then(|variable| variable.init));
    values
}

fn is_kept(file: &File<'_>, variable: Id) -> bool {
    let usages = file.types().usages(variable);
    !usages.iter().any(|usage| escapes(file, *usage))
}

fn escapes(file: &File<'_>, id: Id) -> bool {
    let Some(above) = tree::parent(file, id) else {
        return false;
    };
    let id = tree::outermost(file, id);
    match file.data(above) {
        Data::Return { .. } | Data::Throw { .. } => true,
        Data::MethodInvocation { args, .. } | Data::NewClass { args, .. } => args.contains(&id),
        _ => false,
    }
}

fn is_discarded(file: &File<'_>, id: Id) -> bool {
    tree::parent(file, id).is_some_and(|above| tree::is_statement(file, above))
}

fn field(file: &File<'_>, id: Id, qualifier: Id) -> Plan {
    let types = file.types();
    let own = || {
        let class = tree::enclosing_class(file, id).and_then(|class| types.declared_class(class));
        matches!(types.reference(id), Some(Variable::Field { field, .. })
            if Some(types.field(field).owner) == class)
    };
    if own() || is_pure_data(file, id) {
        Plan::known(ACCESSIBLE)
    } else {
        Plan::of(qualifier, 1)
    }
}

fn is_pure_data(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    let ty = types.type_of(id);
    let texts = [
        "java.lang.String",
        "java.lang.StringBuilder",
        "java.lang.StringBuffer",
    ];
    let is_tested = || {
        let Some(above) = tree::parent(file, id) else {
            return false;
        };
        match file.data(above) {
            Data::InstanceOf { .. } => true,
            Data::Binary {
                op: BinaryOp::Equal | BinaryOp::NotEqual,
                ..
            } => compared_to_null(file, above) == Some(id),
            _ => false,
        }
    };
    ty.is_primitive()
        || ty.unboxed() != ty
        || texts.iter().any(|name| types.is_exactly(ty, name))
        || is_tested()
}

fn call(file: &File<'_>, id: Id) -> Plan {
    let types = file.types();
    let found = types.call(id);
    let Some((Some(qualifier), name, args)) = tree::called(file, id) else {
        return Plan::known(ACCESSIBLE);
    };
    let qualifier = tree::strip(file, qualifier);
    let is_static = || types.method(found.sig.sym).flags & access::STATIC != 0;
    let is_own = matches!(
        file.data(qualifier),
        Data::Identifier {
            name: "this" | "super"
        }
    );
    if found.is_failed
        || is_static()
        || is_own
        || is_factory(file, qualifier)
        || has_type_ending(file, qualifier, "Builder")
        || is_pure_data(file, id)
    {
        return Plan::known(ACCESSIBLE);
    }
    let result = types.type_of(id);
    let is_getter = args.is_empty()
        && ["get", "is"]
            .iter()
            .any(|prefix| word_after(name, prefix).is_some())
        && found.sig.ret != Ty::VOID;
    let keeps = !is_getter
        || is_container(file, found.sig.owner)
        || is_container(file, result)
        || are_related(file, types.type_of(qualifier), result);
    Plan::of(qualifier, i64::from(!keeps))
}

fn is_factory(file: &File<'_>, qualifier: Id) -> bool {
    let name = accessed(file, qualifier);
    name.is_some_and(|name| name.ends_with("Factory") || name == "factory")
        || has_type_ending(file, qualifier, "Factory")
}

fn has_type_ending(file: &File<'_>, id: Id, suffix: &str) -> bool {
    let types = file.types();
    let ty = types.type_of(id);
    types.component(ty).is_none()
        && types
            .class_of(ty)
            .is_some_and(|class| types.class(class).simple.ends_with(suffix))
}

fn is_container(file: &File<'_>, ty: Ty) -> bool {
    let types = file.types();
    if types.component(ty).is_some() {
        return true;
    }
    let class = types.class_of(ty);
    class.is_some_and(|class| types.class(class).package == "java.util")
        || class.is_some() && CONTAINERS.iter().any(|name| types.is_kind_of(ty, name))
}

fn are_related(file: &File<'_>, left: Ty, right: Ty) -> bool {
    let types = file.types();
    if left.is_primitive() || right.is_primitive() {
        return left == right;
    }
    if types.is_same(left, right) {
        return true;
    }
    let above = types.supertypes(right);
    let mut shared = 0;
    let mut has_object = false;
    for ty in types.supertypes(left).iter() {
        if above.iter().any(|other| types.is_same(*ty, *other)) {
            shared += 1;
            has_object |= *ty == Ty::OBJECT;
        }
    }
    shared != 1 || !has_object
}
