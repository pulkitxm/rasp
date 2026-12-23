use crate::ast::{ClassKind, Data, Flags, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::expressions::{
    accessed, declared_type, field_access, is_same_variable, variable_access,
};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::{Ty, Variable, access};
use crate::lint::pmd::{File, Violation};
use std::collections::BTreeSet;

const FLOAT_LOOP: Kind = ("DontUseFloatTypeForLoopIndices", 3);
const IDEMPOTENT: Kind = ("IdempotentOperations", 3);
const LOGGER: Kind = ("ProperLogger", 3);
const STATIC: Kind = ("AssignmentToNonFinalStatic", 3);

pub(super) fn to_static_fields(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, method) in tree::methods(file) {
        if !method.constructor || method.compact {
            continue;
        }
        for id in tree::descendants(file, id, true) {
            let is_name = matches!(
                file.data(id),
                Data::Identifier { .. } | Data::MemberSelect { .. }
            );
            if !is_name || !tree::is_written(file, id) || accessed(file, id).is_none() {
                continue;
            }
            let Some(Variable::Field { field, .. }) = types.reference(id) else {
                continue;
            };
            let field = types.field(field);
            if field.flags & (access::STATIC | access::FINAL) == access::STATIC {
                let message = format!(
                    "Possible unsafe assignment to non-final static field '{}' in a constructor.",
                    field.name
                );
                report(file, found, STATIC, tree::location(file, id), message);
            }
        }
    }
}

pub(super) fn idempotent(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Data::Assignment { target, value } = &node.data else {
            continue;
        };
        if tree::parent_data(file, id).is_some_and(|above| matches!(above, Data::Annotation { .. }))
        {
            continue;
        }
        if is_same_reference(file, *target, *value) {
            let message = "Avoid idempotent operations (like assigning a variable to itself).";
            report(file, found, IDEMPOTENT, tree::location(file, id), message);
        }
    }
}

pub(super) fn is_same_reference(file: &File<'_>, left: Id, right: Id) -> bool {
    let mut pair = (tree::strip(file, left), tree::strip(file, right));
    loop {
        let (left, right) = pair;
        let (Some(name), Some(other)) = (accessed(file, left), accessed(file, right)) else {
            return is_this(file, left) && is_this(file, right);
        };
        let types = file.types();
        let is_same = name == other
            && types
                .reference(left)
                .zip(types.reference(right))
                .is_some_and(|(left, right)| is_same_variable(left, right));
        if !is_same {
            return false;
        }
        let is_own = |expr: Id| matches!(file.data(expr), Data::Identifier { name: "this" });
        match (field_access(file, left), field_access(file, right)) {
            (Some((left, _)), Some((right, _))) => pair = (left, right),
            (Some((expr, _)), None) | (None, Some((expr, _))) => return is_own(expr),
            (None, None) => return true,
        }
    }
}

fn is_this(file: &File<'_>, id: Id) -> bool {
    matches!(
        file.data(id),
        Data::Identifier { name: "this" } | Data::MemberSelect { name: "this", .. }
    )
}

pub(super) fn float_indices(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, node) in file.nodes() {
        let Data::For { init, update, .. } = &node.data else {
            continue;
        };
        let inside = |roots: &[Id], is: &dyn Fn(Id) -> bool| {
            roots
                .iter()
                .any(|root| is(*root) || tree::descendants(file, *root, true).into_iter().any(is))
        };
        let declares =
            |id: Id| tree::variable(file, id).is_some() && types.type_of(id) == Ty::FLOAT;
        let reads = |id: Id| variable_access(file, id).is_some() && types.type_of(id) == Ty::FLOAT;
        if inside(init, &declares) || inside(update, &reads) {
            let message = "Dont use floating point for loop indices. If you must use floating point, use double.";
            report(file, found, FLOAT_LOOP, tree::span(file, id), message);
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Logger<'n> {
    constant: &'n str,
    field: &'n str,
    class: &'n str,
}

const COMMONS: Logger<'_> = Logger {
    constant: "LOG",
    field: "log",
    class: "org.apache.commons.logging.Log",
};

pub(super) fn loggers(file: &File<'_>, found: &mut Vec<Violation>) {
    improper_loggers(file, COMMONS, found);
}

pub(crate) fn chosen_loggers(options: &mut Options<'_>) -> Check {
    let mut read =
        |name: &'static str, default: &'static str| options.text(name, default).trim().to_owned();
    let constant = read("staticLoggerName", COMMONS.constant);
    let field = read("loggerName", COMMONS.field);
    let class = read("loggerClass", COMMONS.class);
    Box::new(move |file, found| {
        let logger = Logger {
            constant: &constant,
            field: &field,
            class: &class,
        };
        improper_loggers(file, logger, found);
    })
}

fn improper_loggers(file: &File<'_>, logger: Logger<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for members in file.nodes().filter_map(|(_, node)| match &node.data {
        Data::Class(class) => Some(class.members.as_slice()),
        _ => None,
    }) {
        for run in tree::runs(file, members) {
            let Some((first, ty)) = run.first().and_then(|first| {
                let is_field = tree::role(file, *first) == Role::Field;
                let ty = declared_type(file, *first).filter(|_| is_field)?;
                Some((*first, ty))
            }) else {
                continue;
            };
            let is_named_type = !matches!(
                file.data(ty),
                Data::ArrayType { .. } | Data::PrimitiveType { .. }
            );
            if is_named_type
                && types.is_declared_a(types.type_of(ty), logger.class)
                && is_improper(file, run, logger)
            {
                let message =
                    "Logger should be defined private static final and have the correct class";
                report(file, found, LOGGER, tree::name_span(file, first), message);
            }
        }
    }
}

fn is_improper(file: &File<'_>, run: &[Id], logger: Logger<'_>) -> bool {
    let Some(first) = run.first().copied() else {
        return false;
    };
    let flags = tree::effective(file, first);
    if !flags.contains(Flags::PRIVATE) || !flags.contains(Flags::FINAL) {
        return true;
    }
    let is_static = flags.contains(Flags::STATIC);
    let wanted = if is_static {
        logger.constant
    } else {
        logger.field
    };
    let variables = || run.iter().filter_map(|id| tree::variable(file, *id));
    if variables().any(|variable| variable.name != wanted) || names_other_class(file, run) {
        return true;
    }
    !is_static
        && variables().any(|variable| variable.init.is_none())
        && !file
            .ancestors(first)
            .filter_map(|above| tree::class(file, above))
            .filter(|class| !matches!(class.kind, ClassKind::Enum | ClassKind::Record))
            .flat_map(|class| &class.members)
            .any(|member| is_set_by_constructor(file, *member, logger.field))
}

fn names_other_class(file: &File<'_>, run: &[Id]) -> bool {
    let mut owners: [BTreeSet<&str>; 2] = [BTreeSet::new(), BTreeSet::new()];
    let first = run.first().into_iter();
    for class in first
        .flat_map(|first| file.ancestors(*first))
        .filter_map(|above| tree::class(file, above))
        .filter(|class| !tree::is_anonymous(class))
    {
        _ = match class.kind {
            ClassKind::Class | ClassKind::Interface => owners[0].insert(class.name),
            ClassKind::Enum => owners[1].insert(class.name),
            _ => false,
        };
    }
    let is_other = |name: &str| {
        owners
            .iter()
            .any(|owners| owners.iter().any(|owner| *owner != name))
    };
    let mut inside = run.iter().flat_map(|id| tree::descendants(file, *id, true));
    inside.any(|id| {
        let (Data::MethodInvocation { args, .. } | Data::NewClass { args, .. }) = file.data(id)
        else {
            return false;
        };
        args.iter().any(|arg| {
            let Data::MemberSelect {
                expr,
                name: "class",
            } = tree::stripped(file, *arg)
            else {
                return false;
            };
            !matches!(file.data(*expr), Data::ArrayType { .. })
                && tree::simple_name(file, *expr).is_some_and(is_other)
        })
    })
}

fn is_set_by_constructor(file: &File<'_>, member: Id, field: &str) -> bool {
    let is_constructor =
        tree::method(file, member).is_some_and(|method| method.constructor && !method.compact);
    if !is_constructor {
        return false;
    }
    let inside = tree::descendants(file, member, true);
    let parameters: BTreeSet<&str> = inside
        .iter()
        .filter(|id| tree::role(file, **id) == Role::Parameter)
        .filter_map(|id| tree::variable(file, *id))
        .map(|parameter| parameter.name)
        .collect();
    inside.iter().any(|id| {
        let Data::Assignment { target, value } = file.data(*id) else {
            return false;
        };
        let sides = [tree::strip(file, *target), tree::strip(file, *value)];
        let fields = sides.map(|side| field_access(file, side).map(|(_, name)| name));
        let variables = sides.map(|side| variable_access(file, side));
        let first = |names: [Option<&str>; 2]| names.into_iter().flatten().next() == Some(field);
        (first(fields) || first(variables))
            && accessed(file, sides[1]).is_some_and(|name| parameters.contains(name))
    })
}
