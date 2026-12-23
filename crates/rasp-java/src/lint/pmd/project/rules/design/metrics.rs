mod cognitive;
mod cohesion;
mod paths;

use crate::ast::{BinaryOp, Class, ClassKind, Data, Id};
use crate::lint::pmd::accessors::word_after;
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::{Ty, Variable, access};
use crate::lint::pmd::{File, expressions};

pub(super) use cognitive::cognitive;
pub(super) use cohesion::cohesion;
pub(super) use paths::{Switches, paths};

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Paths {
    pub ignores_booleans: bool,
    pub counts_asserts: bool,
}

#[derive(Debug)]
pub(super) struct Totals(Vec<usize>);

impl Totals {
    fn new(
        file: &File<'_>,
        own: impl Fn(Id, &Data<'_>) -> usize,
        is_cut: impl Fn(Id) -> bool,
    ) -> Self {
        let mut totals = vec![0; file.ast.len()];
        let nodes: Vec<Id> = file.nodes().map(|(id, _)| id).collect();
        for id in nodes.into_iter().rev() {
            let Some(total) = totals.get_mut(id.0 as usize) else {
                continue;
            };
            *total += own(id, file.data(id));
            let total = *total;
            if let Some(above) = file.parent(id)
                && total > 0
                && !is_cut(id)
                && let Some(sum) = totals.get_mut(above.0 as usize)
            {
                *sum += total;
            }
        }
        Self(totals)
    }

    pub(super) fn of(&self, id: Id) -> usize {
        self.0.get(id.0 as usize).copied().unwrap_or(0)
    }

    pub(super) fn of_operations(&self, file: &File<'_>, class: &Class<'_>) -> (usize, usize) {
        operations(file, class)
            .map(|id| self.of(id))
            .fold((0, 0), |(sum, most), value| (sum + value, most.max(value)))
    }
}

pub(super) fn operations<'f>(file: &'f File<'_>, class: &'f Class<'_>) -> impl Iterator<Item = Id> {
    let members = class.members.iter().copied();
    members.filter(|id| tree::method(file, *id).is_some_and(|method| !method.compact))
}

pub(super) fn alternatives(file: &File<'_>, labels: &[Id]) -> usize {
    let is_default = |label: &Id| matches!(file.data(*label), Data::DefaultCaseLabel);
    if labels.is_empty() || labels.iter().any(is_default) {
        return 1;
    }
    let is_constant = |label: &&Id| matches!(file.data(**label), Data::ConstantCaseLabel { .. });
    labels.iter().filter(is_constant).count()
}

pub(super) fn cyclomatic(file: &File<'_>, options: Paths) -> Totals {
    let is_boundary = |id| tree::is_boundary(file, id);
    let operators = Totals::new(
        file,
        |_, data| {
            usize::from(matches!(
                data,
                Data::Binary {
                    op: BinaryOp::And | BinaryOp::Or,
                    ..
                }
            ))
        },
        is_boundary,
    );
    let decisions = |id: Id| {
        if options.ignores_booleans {
            0
        } else {
            boolean_paths(file, &operators, id)
        }
    };
    let own = |id: Id, data: &Data<'_>| match data {
        Data::Method(method) => usize::from(!method.compact),
        Data::If { condition, .. }
        | Data::While { condition, .. }
        | Data::DoWhile { condition, .. }
        | Data::Conditional { condition, .. } => 1 + decisions(*condition),
        Data::For { condition, .. } => 1 + condition.map_or(0, decisions),
        Data::ForEach { .. } | Data::Catch { .. } | Data::Throw { .. } => 1,
        Data::Assert { condition, .. } if options.counts_asserts => 2 + decisions(*condition),
        Data::Switch { selector, .. } | Data::SwitchExpression { selector, .. } => {
            decisions(*selector)
        }
        Data::Case { .. } => case_paths(file, id, options),
        _ => 0,
    };
    Totals::new(file, own, is_boundary)
}

fn case_paths(file: &File<'_>, case: Id, options: Paths) -> usize {
    let Data::Case {
        labels,
        rule,
        statements,
        ..
    } = file.data(case)
    else {
        return 0;
    };
    let is_default = |label: &Id| matches!(file.data(*label), Data::DefaultCaseLabel);
    if labels.is_empty() || labels.iter().any(is_default) {
        0
    } else if options.ignores_booleans {
        usize::from(!rule && !statements.is_empty())
    } else {
        alternatives(file, labels)
    }
}

fn boolean_paths(file: &File<'_>, operators: &Totals, expr: Id) -> usize {
    let mut pending = vec![expr];
    let mut count = 0;
    while let Some(expr) = pending.pop() {
        let expr = tree::strip(file, expr);
        if let Data::Conditional {
            condition,
            then,
            otherwise,
        } = file.data(expr)
        {
            count += 2;
            pending.extend([*condition, *then, *otherwise]);
        } else {
            count += operators.of(expr);
        }
    }
    count
}

pub(super) fn statements(file: &File<'_>, counts_imports: bool) -> Totals {
    let imports = match file.data(file.root) {
        Data::CompilationUnit {
            package, imports, ..
        } if counts_imports => {
            let is_import = |id: &&Id| matches!(file.data(**id), Data::Import { .. });
            imports.iter().filter(is_import).count() + usize::from(package.is_some())
        }
        _ => 0,
    };
    let own = |id: Id, data: &Data<'_>| match data {
        Data::Class(class) if tree::is_anonymous(class) => 0,
        Data::Class(class) => match class.kind {
            ClassKind::Class | ClassKind::Interface => 1 + imports,
            ClassKind::Enum | ClassKind::Annotation => 1,
            _ => 0,
        },
        Data::Method(method) => usize::from(!method.compact),
        Data::Variable(_) => usize::from(is_counted_declaration(file, id)),
        Data::If { otherwise, .. } => 1 + usize::from(otherwise.is_some()),
        Data::Try { finally, .. } => usize::from(finally.is_some()),
        Data::Block { .. } => usize::from(is_initializer(file, id)),
        Data::ExpressionStatement { .. } => usize::from(tree::is_statement(file, id)),
        Data::While { .. }
        | Data::DoWhile { .. }
        | Data::For { .. }
        | Data::Switch { .. }
        | Data::Case { .. }
        | Data::Synchronized { .. }
        | Data::Catch { .. }
        | Data::Throw { .. }
        | Data::Labeled { .. }
        | Data::Assert { .. }
        | Data::Return { .. }
        | Data::Break { .. }
        | Data::Continue { .. } => 1,
        _ => 0,
    };
    let is_cut = |id: Id| {
        file.parent(id).is_some_and(|above| {
            matches!(file.data(above), Data::Return { .. }) || tree::is_statement(file, above)
        })
    };
    Totals::new(file, own, is_cut)
}

fn is_counted_declaration(file: &File<'_>, id: Id) -> bool {
    matches!(
        tree::role(file, id),
        Role::Field | Role::Local | Role::ForEach | Role::Resource
    ) && tree::is_first_declarator(file, id)
}

fn is_initializer(file: &File<'_>, id: Id) -> bool {
    file.parent(id)
        .is_some_and(|above| matches!(file.data(above), Data::Class(_)))
}

pub(super) fn foreign_accesses(file: &File<'_>) -> Totals {
    let own = |id: Id, data: &Data<'_>| {
        usize::from(match data {
            Data::MethodInvocation { .. } => is_foreign_call(file, id),
            Data::MemberSelect { .. } => is_foreign_field(file, id),
            _ => false,
        })
    };
    Totals::new(file, own, |_| false)
}

fn is_foreign_call(file: &File<'_>, id: Id) -> bool {
    let Some((Some(target), name, args)) = tree::called(file, id) else {
        return false;
    };
    let is_this = matches!(
        tree::stripped(file, target),
        Data::Identifier { name: "this" } | Data::MemberSelect { name: "this", .. }
    );
    if is_this {
        return false;
    }
    let is_getter = word_after(name, "get").or_else(|| word_after(name, "is"));
    if args.is_empty() {
        is_getter.is_some() && file.types().call(id).sig.ret != Ty::VOID
    } else {
        word_after(name, "set").is_some()
    }
}

fn is_foreign_field(file: &File<'_>, id: Id) -> bool {
    let Some((qualifier, _)) = expressions::field_access(file, id) else {
        return false;
    };
    let types = file.types();
    let Some(Variable::Field { field, .. }) = types.reference(id) else {
        return false;
    };
    let info = types.field(field);
    let is_own = matches!(
        file.data(qualifier),
        Data::Identifier {
            name: "this" | "super"
        } | Data::MemberSelect {
            name: "this" | "super",
            ..
        }
    );
    let enclosing = tree::enclosing_class(file, id).and_then(|class| types.declared_class(class));
    info.flags & access::STATIC == 0 && !is_own && enclosing != Some(info.owner)
}
