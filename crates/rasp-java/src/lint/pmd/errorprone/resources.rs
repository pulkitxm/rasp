use crate::ast::{BinaryOp, Data, Id, Method, UnaryOp};
use crate::lint::pmd::expressions::{
    accessed, compared_to_null, constructor_call, equality, is_null, refers, variable_access,
    within,
};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::NameKind;
use crate::lint::pmd::{File, Violation};

use super::assignments::is_same_reference;
use super::settings::list;
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

const CLOSE: Kind = ("CloseResource", 3);

const TYPES: &str =
    "java.lang.AutoCloseable,java.sql.Connection,java.sql.Statement,java.sql.ResultSet";
const ALLOWED: &str = "java.io.ByteArrayOutputStream,java.io.ByteArrayInputStream,java.io.StringWriter,java.io.CharArrayWriter,java.util.stream.Stream,java.util.stream.IntStream,java.util.stream.LongStream,java.util.stream.DoubleStream";
const MANAGED: &str = "javax.servlet.ServletRequest#getReader(),javax.servlet.ServletResponse#getWriter(),javax.servlet.ServletResponse#getOutputStream(),javax.servlet.http.HttpServletRequest#getReader(),javax.servlet.http.HttpServletResponse#getWriter(),javax.servlet.http.HttpServletResponse#getOutputStream(),jakarta.servlet.ServletRequest#getReader(),jakarta.servlet.ServletResponse#getWriter(),jakarta.servlet.ServletResponse#getOutputStream(),jakarta.servlet.http.HttpServletRequest#getReader(),jakarta.servlet.http.HttpServletResponse#getWriter(),jakarta.servlet.http.HttpServletResponse#getOutputStream(),org.mockito.Mockito#mock(_*)";

type Scope<'w> = (&'w BTreeSet<Id>, &'w Wanted);

#[derive(Debug)]
struct Wanted {
    types: Vec<String>,
    allowed: Vec<String>,
    managed: Vec<String>,
    closers: Vec<String>,
    only_finally: bool,
}

static DEFAULT: LazyLock<Wanted> = LazyLock::new(|| Wanted::read(&mut Options::new(&[])));

impl Wanted {
    fn read(options: &mut Options<'_>) -> Self {
        let mut closers = list(options, "closeTargets", "");
        if options.flag("closeAsDefaultTarget", true) {
            closers.push("close".to_owned());
        }
        let managed = list(options, "allowedResourceMethodPatterns", MANAGED);
        if !managed.iter().all(|pattern| is_signature(pattern)) {
            options.refuse("allowedResourceMethodPatterns");
        }
        Self {
            types: list(options, "types", TYPES),
            allowed: list(options, "allowedResourceTypes", ALLOWED),
            managed,
            closers,
            only_finally: options.flag("closeNotInFinally", false),
        }
    }

    fn has_simple(&self, name: &str) -> bool {
        self.types
            .iter()
            .any(|ty| ty.rsplit('.').next() == Some(name))
    }

    fn has_closer(&self, name: &str) -> bool {
        self.closers.iter().any(|closer| closer == name)
    }
}

fn is_signature(pattern: &str) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '$' | '[' | ']');
    let (Some((owner, rest)), false) = (pattern.split_once('#'), pattern.contains("**")) else {
        return false;
    };
    let Some((name, params)) = rest.split_once('(') else {
        return false;
    };
    let is_name = |name: &str| !name.is_empty() && name.chars().all(is_word);
    let params = params.strip_suffix(')');
    is_name(owner)
        && is_name(name)
        && params.is_some_and(|params| {
            matches!(params, "" | "_*") || params.split(',').all(|param| is_name(param))
        })
}

pub fn unclosed(file: &File<'_>, found: &mut Vec<Violation>) {
    unclosed_as(file, &DEFAULT, found);
}

pub fn chosen_unclosed(options: &mut Options<'_>) -> Check {
    let wanted = Wanted::read(options);
    Box::new(move |file, found| unclosed_as(file, &wanted, found))
}

fn unclosed_as(file: &File<'_>, wanted: &Wanted, found: &mut Vec<Violation>) {
    let mut closing = None;
    let mut reported: BTreeMap<Id, BTreeSet<&str>> = BTreeMap::new();
    for (id, method) in tree::methods(file) {
        let Some(body) = method.body.filter(|_| !method.compact) else {
            continue;
        };
        for variable in tree::descendants(file, body, false) {
            let is_declared = tree::variable(file, variable).is_some()
                && !matches!(
                    tree::role(file, variable),
                    Role::Parameter
                        | Role::LambdaParameter
                        | Role::CatchParameter
                        | Role::Field
                        | Role::EnumConstant
                        | Role::RecordComponent
                );
            if is_declared && is_resource(file, variable, wanted) {
                let closing = closing.get_or_insert_with(|| closing_chains(file, wanted));
                let known = found.len();
                check(file, (id, method), variable, (closing, wanted), found);
                if found.len() > known {
                    let name = tree::variable(file, variable).map(|variable| variable.name);
                    reported.entry(id).or_default().extend(name);
                }
            }
        }
    }
    if wanted.only_finally {
        outside_finally(file, wanted, &reported, found);
    }
}

fn outside_finally(
    file: &File<'_>,
    wanted: &Wanted,
    reported: &BTreeMap<Id, BTreeSet<&str>>,
    found: &mut Vec<Violation>,
) {
    let mut events: Vec<Id> = tree::methods(file)
        .filter(|(_, method)| !method.compact)
        .map(|(id, _)| id)
        .collect();
    let closes = file.nodes().map(|(id, _)| id);
    events.extend(closes.filter(|id| is_close_target(file, *id, wanted)));
    events.sort_by_key(|id| (file.ast[*id].start, Reverse(file.ast[*id].end)));
    let blocks = tree::nearest(file, |id, _| {
        file.parent(id).is_some_and(
            |above| matches!(file.data(above), Data::Try { finally, .. } if *finally == Some(id)),
        )
    });
    let mut known = None;
    for id in events {
        if tree::method(file, id).is_some() {
            known = reported.get(&id);
            continue;
        }
        let Some((Some(target), ..)) = tree::called(file, id) else {
            continue;
        };
        let target = tree::strip(file, target);
        if let Some(name) = variable_access(file, target)
            && tree::lookup(&blocks, id).is_none()
            && !known.is_some_and(|known| known.contains(name))
        {
            let message = format!(
                "'{name}' is not closed within a finally block, thus might not be closed at all in case of exceptions"
            );
            report(file, found, CLOSE, tree::location(file, target), message);
        }
    }
}

fn check(
    file: &File<'_>,
    (id, method): (Id, &Method<'_>),
    variable: Id,
    scope @ (_, wanted): Scope<'_>,
    found: &mut Vec<Violation>,
) {
    let name = tree::variable(file, variable).map_or("", |variable| variable.name);
    let runtime = runtime_type(file, variable);
    let kind = allocation(file, variable, wanted).or(runtime);
    let span = tree::declared_span(file, variable);
    if wraps_closed_resource(file, variable) {
        let message = format!(
            "it is recommended to wrap resource '{name}' in try-with-resource declaration directly"
        );
        report(file, found, CLOSE, span, message);
        return;
    }
    if kind.is_some_and(|kind| is_allowed(file, kind, wanted)) {
        return;
    }
    if !wraps_parameter(file, variable, method, wanted) && !is_closed(file, variable, scope) {
        let name = type_name(file, variable, runtime);
        let message = format!("Ensure that resources like this {name} object are closed after use");
        report(file, found, CLOSE, span, message);
    } else if let Some(statement) = reassignment(file, variable, id, scope) {
        let message = format!("'{name}' is reassigned, but the original instance is not closed");
        report(file, found, CLOSE, tree::span(file, statement), message);
    }
}

fn initializer(file: &File<'_>, variable: Id) -> Option<Id> {
    let init = tree::variable(file, variable)?.init?;
    Some(tree::strip(file, init))
}

fn assigned_value(file: &File<'_>, variable: Id) -> Option<Id> {
    initializer(file, variable).or_else(|| {
        let usages = file.types().usages(variable);
        usages
            .iter()
            .find_map(|usage| match tree::parent_data(file, *usage) {
                Some(
                    Data::Assignment { target, value }
                    | Data::CompoundAssignment { target, value, .. },
                ) if tree::strip(file, *target) == *usage => Some(tree::strip(file, *value)),
                _ => None,
            })
    })
}

fn is_call(file: &File<'_>, id: Id) -> bool {
    tree::called(file, id).is_some()
}

fn runtime_type(file: &File<'_>, variable: Id) -> Option<Id> {
    let types = file.types();
    let init = initializer(file, variable);
    let is_known = init.is_some_and(|init| {
        !is_call(file, init)
            && !is_null(file, init)
            && types
                .symbol(types.type_of(init))
                .is_some_and(|symbol| !symbol.is_unresolved)
    });
    if is_known || types.is_inferred(variable) {
        init
    } else {
        let ty = tree::variable(file, variable)?.ty?;
        Some(tree::written_type(
            file,
            ty,
            tree::name_span(file, variable).0,
        ))
    }
}

fn is_closeable(file: &File<'_>, node: Id, wanted: &Wanted) -> bool {
    let ty = file.types().type_of(node);
    wanted
        .types
        .iter()
        .any(|name| file.types().is_subtype_of(ty, name))
}

fn has_resource_type(file: &File<'_>, node: Id, wanted: &Wanted) -> bool {
    let types = file.types();
    match types.symbol(types.type_of(node)) {
        Some(symbol) if symbol.is_unresolved => wanted.has_simple(&symbol.name),
        Some(_) => is_closeable(file, node, wanted),
        None => false,
    }
}

fn is_allowed(file: &File<'_>, node: Id, wanted: &Wanted) -> bool {
    let ty = file.types().type_of(node);
    wanted
        .allowed
        .iter()
        .any(|name| file.types().is_exactly(ty, name))
}

fn is_resource(file: &File<'_>, variable: Id, wanted: &Wanted) -> bool {
    let types = file.types();
    let is_wanted = has_resource_type(file, variable, wanted)
        || runtime_type(file, variable).is_some_and(|node| is_closeable(file, node, wanted));
    if !is_wanted {
        return false;
    }
    let enclosing = file.ancestors(variable).find(
        |above| matches!(file.data(*above), Data::Try { resources, .. } if !resources.is_empty()),
    );
    if enclosing.is_some_and(|above| closes_itself(file, above, variable)) {
        return false;
    }
    let is_cleaned = tree::modifiers(file, variable)
        .is_some_and(|modifiers| types.annotation(modifiers, "lombok.Cleanup").is_some());
    let is_managed = || {
        let Some(init) = initializer(file, variable) else {
            return false;
        };
        let first = constructor_call(file, init).and_then(|(_, args)| args.first().copied());
        types.matches(init, "java.nio.file.FileSystems#getDefault()")
            || comes_from_container(file, init, wanted)
            || first
                .is_some_and(|first| comes_from_container(file, tree::strip(file, first), wanted))
    };
    !is_cleaned && !is_managed()
}

fn comes_from_container(file: &File<'_>, call: Id, wanted: &Wanted) -> bool {
    wanted
        .managed
        .iter()
        .any(|signature| file.types().matches(call, signature))
}

fn closes_itself(file: &File<'_>, statement: Id, variable: Id) -> bool {
    let Data::Try { resources, .. } = file.data(statement) else {
        return false;
    };
    resources.iter().any(|resource| {
        let mut inside = tree::descendants(file, *resource, false);
        inside.push(*resource);
        inside.into_iter().any(|id| {
            id == variable || variable_access(file, id).is_some() && refers(file, id, variable)
        })
    })
}

fn allocation(file: &File<'_>, variable: Id, wanted: &Wanted) -> Option<Id> {
    let value = assigned_value(file, variable)?;
    let created = within(file, value)
        .into_iter()
        .rev()
        .find(|id| constructor_call(file, *id).is_some() && has_resource_type(file, *id, wanted))?;
    let (_, args) = constructor_call(file, created)?;
    let first = args
        .first()
        .map(|first| tree::strip(file, *first))
        .filter(|first| !is_call(file, *first) && has_resource_type(file, *first, wanted));
    Some(first.unwrap_or(created))
}

fn wrapped_variable(file: &File<'_>, variable: Id) -> Option<Id> {
    let init = initializer(file, variable)?;
    within(file, init)
        .into_iter()
        .find(|id| variable_access(file, *id).is_some() && !is_receiver(file, *id))
}

fn wraps_closed_resource(file: &File<'_>, variable: Id) -> bool {
    let Some(wrapped) =
        wrapped_variable(file, variable).and_then(|wrapped| file.types().declaration(wrapped))
    else {
        return false;
    };
    file.ancestors(wrapped)
        .any(|above| closes_itself(file, above, wrapped))
}

fn wraps_parameter(file: &File<'_>, variable: Id, method: &Method<'_>, wanted: &Wanted) -> bool {
    if let Some(wrapped) = wrapped_variable(file, variable) {
        let mut above = tree::parent(file, wrapped);
        if let Some(cast) = above.filter(|above| matches!(file.data(*above), Data::TypeCast { .. }))
        {
            above = tree::parent(file, cast);
        }
        let is_assigned = above.is_some_and(|above| {
            matches!(
                file.data(above),
                Data::Variable(_) | Data::Assignment { .. } | Data::CompoundAssignment { .. }
            )
        });
        return is_parameter(file, wrapped, method, (is_assigned, wanted));
    }
    let Some(pattern) = file
        .parent(variable)
        .filter(|above| matches!(file.data(*above), Data::BindingPattern { .. }))
        .filter(|_| tree::variable(file, variable).is_some_and(|variable| variable.ty.is_some()))
    else {
        return false;
    };
    let tested = match file.parent(pattern).map(|above| (above, file.data(above))) {
        Some((_, Data::InstanceOf { expr, .. })) => Some(*expr),
        Some((_, Data::PatternCaseLabel { .. })) => {
            file.ancestors(pattern)
                .find_map(|above| match file.data(above) {
                    Data::Switch { selector, .. } | Data::SwitchExpression { selector, .. } => {
                        Some(*selector)
                    }
                    _ => None,
                })
        }
        _ => None,
    };
    tested
        .map(|tested| tree::strip(file, tested))
        .filter(|tested| variable_access(file, *tested).is_some())
        .is_some_and(|tested| is_parameter(file, tested, method, (false, wanted)))
}

fn is_parameter(
    file: &File<'_>,
    access: Id,
    method: &Method<'_>,
    (is_assigned, wanted): (bool, &Wanted),
) -> bool {
    file.types().declaration(access).is_some_and(|variable| {
        method.params.contains(&variable)
            && (is_assigned || has_resource_type(file, variable, wanted))
    })
}

fn is_closed(file: &File<'_>, variable: Id, scope: Scope<'_>) -> bool {
    let block = file
        .ancestors(variable)
        .find(|above| match file.data(*above) {
            Data::Block { .. } => true,
            Data::Method(method) => method.constructor && !method.compact,
            _ => false,
        });
    block.is_some_and(|block| {
        around_usages(file, variable, block)
            .into_iter()
            .any(|(id, _)| closes_variable(file, id, variable, scope))
            || is_returned(file, variable, block)
    })
}

fn is_returned(file: &File<'_>, variable: Id, scope: Id) -> bool {
    let mut seen = BTreeSet::new();
    file.types().usages(variable).iter().any(|usage| {
        if variable_access(file, *usage).is_none() || is_receiver(file, *usage) {
            return false;
        }
        file.ancestors(*usage)
            .take_while(|above| {
                *above != scope && seen.insert(*above) && !tree::is_boundary(file, *above)
            })
            .any(|above| matches!(file.data(above), Data::Return { .. }))
    })
}

fn around_usages(file: &File<'_>, variable: Id, top: Id) -> Vec<(Id, bool)> {
    let usages = file.types().usages(variable);
    let mut known: BTreeMap<Id, Option<bool>> = BTreeMap::from([(top, Some(false))]);
    for id in usages.iter().copied().chain([variable]) {
        let mut path = Vec::new();
        let mut state = None;
        for id in std::iter::once(id).chain(file.ancestors(id)) {
            if let Some(is_hidden) = known.get(&id) {
                let is_entry = |is_hidden| is_hidden || id != top && tree::is_boundary(file, id);
                state = is_hidden.map(is_entry);
                break;
            }
            path.push(id);
        }
        for id in path.into_iter().rev() {
            known.insert(id, state);
            state = state.map(|is_hidden| is_hidden || tree::is_boundary(file, id));
        }
    }
    known.remove(&top);
    let mut around: Vec<(Id, bool)> = known
        .into_iter()
        .filter_map(|(id, is_hidden)| Some((id, is_hidden?)))
        .collect();
    around.sort_by_key(|(id, _)| (file.ast[*id].start, Reverse(file.ast[*id].end)));
    around
}

fn is_receiver(file: &File<'_>, id: Id) -> bool {
    let above = tree::parent(file, id);
    let is_select =
        above.is_some_and(|above| matches!(file.data(above), Data::MemberSelect { .. }));
    let call = above
        .filter(|_| is_select)
        .and_then(|above| file.parent(above));
    call.is_some_and(|call| {
        matches!(file.data(call), Data::MethodInvocation { select, .. } if Some(*select) == above)
    })
}

fn closes_variable(file: &File<'_>, statement: Id, variable: Id, scope: Scope<'_>) -> bool {
    let Data::Try {
        resources, finally, ..
    } = file.data(statement)
    else {
        return false;
    };
    let declared = file.line(tree::name_span(file, variable).0);
    if file.line(file.ast[statement].start) < declared
        || has_critical_between(file, variable, statement)
    {
        return false;
    }
    if !resources.is_empty() && closes_itself(file, statement, variable) {
        return true;
    }
    let Some(block) = finally else {
        return false;
    };
    around_usages(file, variable, *block)
        .into_iter()
        .any(|(id, is_hidden)| {
            !is_hidden && is_guarded_close(file, (*block, id), variable, scope.1)
                || is_closing_call(file, id, variable, scope.0)
                || is_closed_by_callee(file, id, variable, scope.1)
        })
}

fn is_statement(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Variable(_) => matches!(
            tree::role(file, id),
            Role::Local | Role::ForInit | Role::ForEach | Role::Resource
        ),
        Data::Class(_) => !tree::is_nested(file, id),
        Data::Block { .. } => !file
            .parent(id)
            .is_some_and(|above| tree::class(file, above).is_some()),
        Data::ExpressionStatement { .. } => !is_bare_expression(file, id),
        Data::If { .. }
        | Data::While { .. }
        | Data::DoWhile { .. }
        | Data::For { .. }
        | Data::ForEach { .. }
        | Data::Labeled { .. }
        | Data::Switch { .. }
        | Data::Synchronized { .. }
        | Data::Try { .. }
        | Data::Return { .. }
        | Data::Throw { .. }
        | Data::Break { .. }
        | Data::Continue { .. }
        | Data::Yield { .. }
        | Data::Assert { .. }
        | Data::EmptyStatement => true,
        _ => false,
    }
}

fn is_bare_expression(file: &File<'_>, id: Id) -> bool {
    match file.parent(id).map(|above| file.data(above)) {
        Some(Data::For { body, .. }) => *body != id,
        Some(Data::Case { rule, .. }) => *rule,
        _ => false,
    }
}

fn has_critical_between(file: &File<'_>, variable: Id, statement: Id) -> bool {
    if is_null_initialized(file, variable) {
        return false;
    }
    let declaration = std::iter::once(variable)
        .chain(file.ancestors(variable))
        .find(|id| is_statement(file, *id));
    let Some(declaration) = declaration else {
        return false;
    };
    let Some(above) = file.parent(declaration) else {
        return false;
    };
    if file.parent(statement) != Some(above) {
        return false;
    }
    let (Data::Block { statements, .. } | Data::Case { statements, .. }) = file.data(above) else {
        return false;
    };
    let place = |id: Id| statements.iter().position(|other| *other == id);
    let (Some(first), Some(last)) = (place(declaration), place(statement)) else {
        return false;
    };
    let between = statements.get(first + 1..last).unwrap_or_default();
    between.iter().any(|between| {
        let holds = |id: &Id| {
            let is_assignment = matches!(
                file.data(*id),
                Data::Assignment { .. } | Data::CompoundAssignment { .. }
            );
            is_assignment || tree::variable(file, *id).is_some() && is_statement(file, *id)
        };
        !holds(between) && !tree::descendants(file, *between, false).iter().any(holds)
    })
}

fn is_null_initialized(file: &File<'_>, variable: Id) -> bool {
    let Some(mut value) = initializer(file, variable) else {
        return false;
    };
    while let Data::TypeCast { expr, .. } = file.data(value) {
        value = tree::strip(file, *expr);
    }
    is_null(file, value)
}

fn is_call_on(file: &File<'_>, id: Id, variable: Id) -> bool {
    matches!(tree::called(file, id), Some((Some(target), _, _))
        if refers(file, tree::strip(file, target), variable))
}

fn is_guarded_close(
    file: &File<'_>,
    (block, call): (Id, Id),
    variable: Id,
    wanted: &Wanted,
) -> bool {
    if !is_call_on(file, call, variable) || !is_close_target(file, call, wanted) {
        return false;
    }
    let guard = file
        .ancestors(call)
        .take_while(|above| *above != block)
        .find_map(|above| match file.data(above) {
            Data::If { condition, .. } => Some(*condition),
            _ => None,
        });
    let Some(condition) = guard else {
        return true;
    };
    if let Some((BinaryOp::NotEqual, left, right)) = equality(file, condition)
        && (refers(file, left, variable) && is_null(file, right)
            || refers(file, right, variable) && is_null(file, left))
    {
        return true;
    }
    let condition = tree::strip(file, condition);
    let is_checked = matches!(tree::called(file, condition), Some((_, "nonNull", [arg]))
        if refers(file, tree::strip(file, *arg), variable));
    is_checked
        && file
            .types()
            .matches(condition, "java.util.Objects#nonNull(_)")
}

fn is_close_target(file: &File<'_>, call: Id, wanted: &Wanted) -> bool {
    let Some((target, name, _)) = tree::called(file, call) else {
        return false;
    };
    let owner = target
        .map(|target| tree::strip(file, target))
        .filter(|target| file.types().name_kind(*target) == NameKind::Type);
    owner.map_or_else(
        || wanted.has_closer(name),
        |owner| {
            let (start, end) = tree::span(file, owner);
            wanted.has_closer(&format!("{}.{name}", file.text(start, end)))
        },
    )
}

fn closing_chains(file: &File<'_>, wanted: &Wanted) -> BTreeSet<Id> {
    let mut closing = BTreeSet::new();
    for (id, _) in file.nodes() {
        if !is_close_target(file, id, wanted) {
            continue;
        }
        let mut call = id;
        while closing.insert(call) && is_receiver(file, call) {
            let Some(next) = tree::parent(file, call).and_then(|select| file.parent(select)) else {
                break;
            };
            call = next;
        }
    }
    closing
}

fn is_closing_call(file: &File<'_>, call: Id, variable: Id, closing: &BTreeSet<Id>) -> bool {
    if !closing.contains(&call) {
        return false;
    }
    let args = tree::called(file, call).map_or(&[][..], |(_, _, args)| args);
    args.iter().any(|arg| {
        let arg = tree::strip(file, *arg);
        refers(file, arg, variable)
            || !tree::is_boundary(file, arg)
                && tree::descendants(file, arg, false)
                    .into_iter()
                    .any(|id| refers(file, id, variable))
    })
}

fn is_closed_by_callee(file: &File<'_>, call: Id, variable: Id, wanted: &Wanted) -> bool {
    let Some((target, _, args)) = tree::called(file, call) else {
        return false;
    };
    let Some(at) = args
        .iter()
        .position(|arg| refers(file, tree::strip(file, *arg), variable))
    else {
        return false;
    };
    let types = file.types();
    let sig = types.call(call).sig;
    let method = types
        .method(sig.sym)
        .declaration
        .and_then(|id| tree::method(file, id));
    let params = if let Some(method) = method {
        method.params.as_slice()
    } else {
        let lambda = target
            .map(|target| tree::strip(file, target))
            .filter(|target| variable_access(file, *target).is_some())
            .and_then(|target| types.declaration(target))
            .and_then(|variable| assigned_value(file, variable));
        match lambda.map(|lambda| file.data(lambda)) {
            Some(Data::Lambda { params, .. }) => params.as_slice(),
            _ => return false,
        }
    };
    params.get(at).is_some_and(|param| {
        types.usages(*param).iter().any(|usage| {
            is_receiver(file, *usage)
                && file
                    .ancestors(*usage)
                    .find(|above| matches!(file.data(*above), Data::MethodInvocation { .. }))
                    .is_some_and(|call| is_close_target(file, call, wanted))
        })
    })
}

fn type_name(file: &File<'_>, variable: Id, node: Option<Id>) -> String {
    let types = file.types();
    let written = tree::variable(file, variable).and_then(|variable| variable.ty);
    let printed = |ty: Id| {
        let mut text = String::new();
        tree::print_type(file, ty, &mut text);
        text
    };
    match node {
        Some(node) if Some(node) == written => printed(node),
        Some(node) => match types.symbol(types.type_of(node)) {
            Some(symbol) => symbol.name,
            None => written.map_or_else(
                || {
                    tree::variable(file, variable)
                        .map_or("", |variable| variable.name)
                        .to_owned()
                },
                printed,
            ),
        },
        None => {
            let ty = types.type_of(variable);
            types
                .symbol(ty)
                .map_or_else(|| types.print(ty), |symbol| symbol.name)
        }
    }
}

fn reassignment(file: &File<'_>, variable: Id, method: Id, (closing, _): Scope<'_>) -> Option<Id> {
    let mut is_closed = false;
    let mut is_initialized = !is_null_initialized(file, variable);
    let mut first = initializer(file, variable);
    for (statement, is_hidden) in around_usages(file, variable, method) {
        if is_hidden {
            continue;
        }
        let Data::ExpressionStatement { expr } = file.data(statement) else {
            continue;
        };
        if is_bare_expression(file, statement) {
            continue;
        }
        let expr = tree::strip(file, *expr);
        if is_closing_call(file, expr, variable, closing) || is_call_on(file, expr, variable) {
            is_closed = true;
        }
        let (Data::Assignment { target, value } | Data::CompoundAssignment { target, value, .. }) =
            file.data(expr)
        else {
            continue;
        };
        let target = tree::strip(file, *target);
        if !refers(file, target, variable) {
            continue;
        }
        let is_lost = is_initialized
            && !is_closed
            && first.is_some_and(|first| !shares_condition(file, statement, first))
            && !is_in_null_check(file, statement, variable)
            && !within(file, *value).into_iter().any(|id| {
                variable_access(file, id).is_some() && is_same_reference(file, id, target)
            });
        if is_lost {
            return Some(statement);
        }
        is_closed = false;
        if !is_initialized {
            is_initialized = true;
            first = Some(expr);
        }
    }
    None
}

fn shares_condition(file: &File<'_>, statement: Id, expression: Id) -> bool {
    let conditions = |id: Id| {
        file.ancestors(id)
            .filter(|above| matches!(file.data(*above), Data::If { .. }))
    };
    let known: Vec<Id> = conditions(expression).collect();
    conditions(statement).any(|above| known.contains(&above))
}

fn is_in_null_check(file: &File<'_>, statement: Id, variable: Id) -> bool {
    let Some(Data::If { condition, .. }) = file
        .ancestors(statement)
        .nth(1)
        .map(|above| file.data(above))
    else {
        return false;
    };
    let mut tested = tree::strip(file, *condition);
    while let Data::Unary {
        op: UnaryOp::Not,
        expr,
    } = file.data(tested)
    {
        tested = tree::strip(file, *expr);
    }
    compared_to_null(file, tested)
        .is_some_and(|checked| accessed(file, checked).is_some() && refers(file, checked, variable))
}
