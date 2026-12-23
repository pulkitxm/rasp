use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::support::{literal_kind, number};
use crate::ast::{BinaryOp, Data, Id, LiteralKind, UnaryOp};
use crate::lint::pmd::expressions::{declared_type, field_access, variable_access};
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::{File, Violation};

const ARRAYS: Kind = ("AvoidArrayLoops", 3);
const LISTS: Kind = ("UseArraysAsList", 3);
const OBJECTS: &str = "java.lang.Object[]";

fn bare(file: &File<'_>, id: Id) -> Id {
    match file.data(id) {
        Data::ExpressionStatement { expr } => tree::strip(file, *expr),
        _ => tree::strip(file, id),
    }
}

fn is_numeric_literal(file: &File<'_>, id: Id) -> bool {
    matches!(
        literal_kind(file, id),
        Some(LiteralKind::Int | LiteralKind::Long | LiteralKind::Float | LiteralKind::Double)
    )
}

fn is_whole(file: &File<'_>, id: Id, wanted: i32) -> bool {
    let id = tree::strip(file, id);
    literal_kind(file, id) == Some(LiteralKind::Int) && number(file, id) == Some(wanted)
}

fn is_one(file: &File<'_>, id: Id) -> bool {
    let id = tree::strip(file, id);
    is_numeric_literal(file, id) && number(file, id) == Some(1)
}

#[derive(Debug, Default)]
struct Sorted(Vec<u32>);

impl Sorted {
    fn new(mut starts: Vec<u32>) -> Self {
        starts.sort_unstable();
        Self(starts)
    }

    fn count(&self, (start, end): Span) -> usize {
        let before = |at: u32| self.0.partition_point(|start| *start < at);
        before(end).saturating_sub(before(start))
    }
}

pub(super) fn between_arrays(file: &File<'_>, found: &mut Vec<Violation>) {
    let leaving = OnceCell::new();
    let copies = OnceCell::new();
    for (id, node) in file.nodes() {
        let body = match &node.data {
            Data::For { update, body, .. } => {
                if !update.iter().any(|update| steps(file, *update)) {
                    continue;
                }
                *body
            }
            Data::While { body, .. } | Data::DoWhile { body, .. } => *body,
            _ => continue,
        };
        let is_plain = matches!(
            file.data(body),
            Data::Block { .. } | Data::ExpressionStatement { .. }
        );
        if is_plain
            && copies
                .get_or_init(|| array_copies(file))
                .count(tree::span(file, body))
                == 1
            && leaving
                .get_or_init(|| jumps(file))
                .count(tree::span(file, id))
                == 0
        {
            let message = "Arrays.copyOf or System.arraycopy are more efficient";
            report(file, found, ARRAYS, tree::span(file, id), message);
        }
    }
}

fn steps(file: &File<'_>, update: Id) -> bool {
    let mut has_step = false;
    file.ast.walk(update, &mut |id, _| {
        has_step |= match file.data(id) {
            Data::Unary { op, .. } => tree::writes(*op),
            Data::CompoundAssignment {
                op: BinaryOp::Plus | BinaryOp::Minus,
                target,
                value,
            } => is_one(file, *value) || is_one(file, *target),
            _ => false,
        };
        !has_step
    });
    has_step
}

fn jumps(file: &File<'_>) -> Sorted {
    let leaves = |id: Id| match file.data(id) {
        Data::Continue { .. } | Data::Throw { .. } | Data::Return { .. } => true,
        Data::Break { .. } => !matches!(
            file.parent(id).map(|above| file.data(above)),
            Some(Data::Case { rule: false, .. })
        ),
        _ => false,
    };
    let starts = file.nodes().filter(|(id, _)| leaves(*id));
    Sorted::new(starts.map(|(_, node)| node.start).collect())
}

struct Names<'s> {
    in_fields: HashSet<&'s str>,
    in_methods: BTreeMap<&'s str, Sorted>,
}

impl<'s> Names<'s> {
    fn new(file: &File<'s>) -> Self {
        let mut in_fields = HashSet::new();
        let mut in_methods: BTreeMap<&'s str, Vec<u32>> = BTreeMap::new();
        let fields = tree::nearest(file, |id, data| {
            matches!(data, Data::Variable(variable) if !variable.enum_constant)
                && tree::role(file, id) == Role::Field
        });
        for (id, variable) in tree::variables(file) {
            let is_number = !variable.enum_constant
                && variable
                    .init
                    .is_some_and(|init| is_numeric_literal(file, tree::strip(file, init)));
            if !is_number {
                continue;
            }
            if tree::lookup(&fields, id).is_some() {
                _ = in_fields.insert(variable.name);
            }
            let start = tree::name_span(file, id).0;
            in_methods.entry(variable.name).or_default().push(start);
        }
        let in_methods = in_methods.into_iter();
        Self {
            in_fields,
            in_methods: in_methods
                .map(|(name, starts)| (name, Sorted::new(starts)))
                .collect(),
        }
    }

    fn has(&self, name: &str, method: Option<Span>) -> bool {
        self.in_fields.contains(name)
            || method.is_some_and(|method| {
                self.in_methods
                    .get(name)
                    .is_some_and(|starts| starts.count(method) > 0)
            })
    }
}

fn array_copies(file: &File<'_>) -> Sorted {
    let names = OnceCell::new();
    let is_copy = |data: &Data<'_>, id: Id| {
        let Data::Assignment { target, value } = data else {
            return false;
        };
        let sides = [*target, *value].map(|side| tree::strip(file, side));
        if !sides.iter().all(|side| is_simple_element(file, *side)) {
            return false;
        }
        let names = names.get_or_init(|| Names::new(file));
        let method = file
            .ancestors(id)
            .filter(|above| tree::method(file, *above).is_some_and(|method| !method.constructor))
            .last()
            .map(|method| tree::span(file, method));
        let counters = loop_variables(file, id);
        let [target, value] = sides.map(|side| {
            let is_index = |name: &&str| counters.contains(name) || !names.has(name, method);
            let all = index_names(file, side).into_iter();
            all.filter(is_index).collect::<BTreeSet<&str>>()
        });
        target == value
    };
    let copies = file.nodes().filter(|(id, node)| is_copy(&node.data, *id));
    Sorted::new(copies.map(|(id, _)| tree::span(file, id).0).collect())
}

fn is_simple_element(file: &File<'_>, id: Id) -> bool {
    let is_involved = |id: &Id| {
        matches!(
            file.data(*id),
            Data::ArrayAccess { .. } | Data::MethodInvocation { .. }
        )
    };
    matches!(file.data(id), Data::ArrayAccess { .. })
        && !tree::descendants(file, id, true).iter().any(is_involved)
}

fn index_names<'s>(file: &File<'s>, element: Id) -> Vec<&'s str> {
    let Data::ArrayAccess { expr, index } = file.data(element) else {
        return Vec::new();
    };
    let index = tree::strip(file, *index);
    if let Some(name) = variable_access(file, index) {
        let has_named_array = variable_access(file, tree::strip(file, *expr)).is_some();
        return if has_named_array {
            vec![name]
        } else {
            Vec::new()
        };
    }
    if !matches!(
        file.data(index),
        Data::Binary { .. } | Data::InstanceOf { .. }
    ) {
        return Vec::new();
    }
    let inside = tree::descendants(file, index, true).into_iter();
    let names = inside.filter(|id| !is_measured(file, *id));
    names.filter_map(|id| variable_access(file, id)).collect()
}

fn is_measured(file: &File<'_>, id: Id) -> bool {
    tree::parent(file, id)
        .and_then(|above| field_access(file, above))
        .is_some_and(|(_, name)| name == "length")
}

fn loop_variables<'s>(file: &File<'s>, id: Id) -> Vec<&'s str> {
    let mut names = Vec::new();
    for above in file.ancestors(id) {
        if let Data::For { init, .. } = file.data(above) {
            let declared = init.iter().filter_map(|init| tree::variable(file, *init));
            names.extend(declared.map(|variable| variable.name));
        }
    }
    names
}

pub(super) fn into_lists(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let body = match &node.data {
            Data::For { body, .. } if counts_through_array(file, id) => *body,
            Data::ForEach { expr, body, .. } => {
                let array = tree::strip(file, *expr);
                if !is_object_array(file, array) {
                    continue;
                }
                *body
            }
            _ => continue,
        };
        let children = child_statements(file, body);
        if children
            .iter()
            .any(|child| matches!(file.data(*child), Data::If { .. }))
        {
            continue;
        }
        let is_indexed = matches!(node.data, Data::For { .. });
        for child in children {
            let Data::ExpressionStatement { expr } = file.data(child) else {
                continue;
            };
            let call = tree::strip(file, *expr);
            if adds_element(file, call, is_indexed) {
                let message = "Use asList instead of tight loops";
                report(file, found, LISTS, tree::location(file, call), message);
            }
        }
    }
}

fn is_object_array(file: &File<'_>, id: Id) -> bool {
    variable_access(file, id).is_some() && file.types().is_a(id, OBJECTS)
}

fn counts_through_array(file: &File<'_>, id: Id) -> bool {
    let Data::For {
        init,
        condition,
        update,
        ..
    } = file.data(id)
    else {
        return false;
    };
    let is_start = |init: &Id| {
        tree::variable(file, *init)
            .and_then(|variable| variable.init)
            .is_some_and(|init| is_whole(file, init, 0))
    };
    let is_int = init.first().is_some_and(|init| {
        declared_type(file, *init)
            .is_some_and(|ty| matches!(file.data(ty), Data::PrimitiveType { name: "int" }))
    });
    let is_step = |update: &Id| match file.data(bare(file, *update)) {
        Data::Unary { op, .. } => matches!(op, UnaryOp::PreIncrement | UnaryOp::PostIncrement),
        Data::CompoundAssignment {
            op: BinaryOp::Plus,
            target,
            value,
        } => is_whole(file, *value, 1) || is_whole(file, *target, 1),
        _ => false,
    };
    if !is_int || !init.iter().any(is_start) || !update.iter().any(is_step) {
        return false;
    }
    let limits = condition
        .as_ref()
        .map_or(update.as_slice(), std::slice::from_ref);
    limits.iter().any(|limit| {
        let mut inside = tree::descendants(file, *limit, true);
        if condition.is_none() {
            inside.push(*limit);
        }
        inside.into_iter().any(|id| {
            field_access(file, id)
                .is_some_and(|(array, name)| name == "length" && is_object_array(file, array))
        })
    })
}

fn child_statements(file: &File<'_>, body: Id) -> Vec<Id> {
    match file.data(body) {
        Data::Block { statements, .. } => statements.clone(),
        Data::If {
            then, otherwise, ..
        } => std::iter::once(*then).chain(*otherwise).collect(),
        Data::Labeled { body, .. }
        | Data::For { body, .. }
        | Data::ForEach { body, .. }
        | Data::While { body, .. }
        | Data::DoWhile { body, .. } => vec![*body],
        _ => Vec::new(),
    }
}

fn adds_element(file: &File<'_>, call: Id, is_indexed: bool) -> bool {
    let Some((_, "add", [value])) = tree::called(file, call) else {
        return false;
    };
    let value = tree::strip(file, *value);
    let is_element = if is_indexed {
        let Data::ArrayAccess { expr, index } = file.data(value) else {
            return false;
        };
        let counters = loop_variables(file, call);
        [*expr, *index].into_iter().any(|part| {
            variable_access(file, tree::strip(file, part))
                .is_some_and(|name| counters.contains(&name))
        })
    } else {
        variable_access(file, value).is_some_and(|name| is_loop_element(file, call, name))
    };
    is_element && file.types().matches(call, "java.util.List#add(_)")
}

fn is_loop_element(file: &File<'_>, id: Id, name: &str) -> bool {
    file.ancestors(id).any(|above| {
        matches!(file.data(above), Data::ForEach { variable, .. }
            if tree::variable(file, *variable).is_some_and(|variable| variable.name == name))
    })
}
