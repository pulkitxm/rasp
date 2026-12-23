use super::finals::{is_final_local, is_used};
use super::number;
use crate::ast::{Data, Id, UnaryOp};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::conditionals::is_getter;
use crate::lint::pmd::errorprone::PURE;
use crate::lint::pmd::expressions::{accessed, constructor_call, within};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::Ty;
use crate::lint::pmd::{File, Violation};
use std::collections::BTreeMap;

const PREMATURE: Kind = ("PrematureDeclaration", 3);
const DISTANCE: Kind = ("VariableDeclarationUsageDistance", 3);
const LARGEST: usize = 0x7fff_ffff;

struct Marks {
    effects: Vec<bool>,
    exits: Vec<bool>,
}

struct Statements<'f> {
    runs: Vec<&'f [Id]>,
    starts: Vec<u32>,
}

pub(super) fn premature(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        let marks = Marks::new(file);
        let mut writes = BTreeMap::new();
        for list in lists(file) {
            if let Some(statements) = Statements::new(file, list) {
                statements.find_premature(file, &marks, &mut writes, found);
            }
        }
    })
}

pub(super) fn distant(options: &mut Options<'_>) -> Check {
    let most = number(options, "maxDistance", 7, 1..=LARGEST);
    Box::new(move |file, found| {
        let marks = Marks::new(file);
        for list in lists(file) {
            if let Some(statements) = Statements::new(file, list) {
                statements.find_distant(file, &marks, most, found);
            }
        }
    })
}

fn lists<'f>(file: &'f File<'_>) -> impl Iterator<Item = &'f [Id]> {
    file.nodes().filter_map(|(_, node)| match &node.data {
        Data::Block { statements, .. }
        | Data::Case {
            rule: false,
            statements,
            ..
        } => Some(statements.as_slice()),
        _ => None,
    })
}

fn local(file: &File<'_>, id: Id) -> Option<Id> {
    if !matches!(file.data(id), Data::Identifier { .. }) {
        return None;
    }
    let variable = file.types().declaration(id)?;
    let is_local = !matches!(
        tree::role(file, variable),
        Role::Field | Role::EnumConstant | Role::RecordComponent | Role::Parameter
    );
    is_local.then_some(variable)
}

fn is_pure(file: &File<'_>, call: Id, name: &str, args: &[Id]) -> bool {
    let types = file.types();
    args.is_empty() && is_getter(name) && types.call(call).sig.ret != Ty::VOID
        || PURE.iter().any(|pattern| types.matches(call, pattern))
}

fn has_effect(file: &File<'_>, id: Id, throws: &[Option<Id>]) -> bool {
    match file.data(id) {
        Data::Assignment { target, .. }
        | Data::CompoundAssignment { target, .. }
        | Data::Unary {
            op:
                UnaryOp::PreIncrement
                | UnaryOp::PreDecrement
                | UnaryOp::PostIncrement
                | UnaryOp::PostDecrement,
            expr: target,
        } => local(file, tree::strip(file, *target)).is_none(),
        Data::MethodInvocation { .. } | Data::NewClass { .. } => {
            if tree::lookup(throws, id).is_some() {
                return false;
            }
            tree::called(file, id).map_or_else(
                || constructor_call(file, id).is_some(),
                |(_, name, args)| {
                    !matches!(name, "this" | "super") && !is_pure(file, id, name, args)
                },
            )
        }
        _ => false,
    }
}

fn mark(file: &File<'_>, marks: &mut [bool], from: Id) {
    let mut at = from;
    while !tree::is_boundary(file, at)
        && let Some(above) = file.parent(at)
        && let Some(mark) = marks.get_mut(above.0 as usize)
        && !*mark
    {
        *mark = true;
        at = above;
    }
}

fn is_marked(marks: &[bool], id: Id) -> bool {
    marks.get(id.0 as usize) == Some(&true)
}

impl Marks {
    fn new(file: &File<'_>) -> Self {
        let mut marks = Self {
            effects: vec![false; file.ast.len()],
            exits: vec![false; file.ast.len()],
        };
        let throws = tree::nearest(file, |_, data| matches!(data, Data::Throw { .. }));
        for (id, node) in file.nodes() {
            if matches!(node.data, Data::Return { .. } | Data::Throw { .. }) {
                mark(file, &mut marks.exits, id);
            } else if has_effect(file, id, &throws) {
                mark(file, &mut marks.effects, id);
                if let Some(own) = marks.effects.get_mut(id.0 as usize) {
                    *own = true;
                }
            }
        }
        marks
    }
}

fn is_movable(file: &File<'_>, marks: &Marks, variable: Id) -> bool {
    let init = tree::variable(file, variable).and_then(|variable| variable.init);
    let has_effect = init.is_some_and(|init| is_marked(&marks.effects, tree::strip(file, init)));
    !has_effect && is_used(file, variable)
}

impl<'f> Statements<'f> {
    fn new(file: &'f File<'_>, list: &'f [Id]) -> Option<Self> {
        if !list.iter().any(|id| tree::variable(file, *id).is_some()) {
            return None;
        }
        let runs: Vec<&[Id]> = tree::runs(file, list).collect();
        let start = |run: &&[Id]| run.first().map_or(0, |first| file.ast[*first].start);
        let starts = runs.iter().map(start).collect();
        Some(Self { runs, starts })
    }

    fn position(&self, at: u32) -> usize {
        self.starts
            .partition_point(|start| *start <= at)
            .saturating_sub(1)
    }

    fn is_declaration(&self, file: &File<'_>, at: usize) -> bool {
        let first = self.runs.get(at).and_then(|run| run.first());
        first.is_some_and(|first| tree::variable(file, *first).is_some())
    }

    fn following(&self, is: impl Fn(&[Id]) -> bool) -> Vec<usize> {
        let mut next = self.runs.len();
        let mut found = vec![next; self.runs.len()];
        for (at, run) in self.runs.iter().enumerate().rev() {
            if let Some(place) = found.get_mut(at) {
                *place = next;
            }
            if is(run) {
                next = at;
            }
        }
        found
    }

    fn after(&self, file: &File<'_>, at: usize, places: &[u32]) -> usize {
        let last = self.runs.get(at).and_then(|run| run.last());
        let end = last.map_or(0, |last| file.ast[*last].end);
        let next = places.partition_point(|place| *place < end);
        places
            .get(next)
            .map_or(self.runs.len(), |place| self.position(*place))
    }

    fn first_use(&self, file: &File<'_>, at: usize, variable: Id) -> usize {
        self.after(file, at, &positions(file, variable, |_| true))
    }

    fn declared(&self, file: &File<'_>) -> impl Iterator<Item = (usize, Id, Id)> {
        let declares = move |(at, _): &(usize, &&[Id])| self.is_declaration(file, *at);
        self.runs
            .iter()
            .enumerate()
            .filter(declares)
            .flat_map(|(at, run)| {
                let first = run.first().copied();
                run.iter()
                    .filter_map(move |variable| Some((at, first?, *variable)))
            })
    }

    fn find_premature(
        &self,
        file: &File<'_>,
        marks: &Marks,
        writes: &mut BTreeMap<Id, Vec<u32>>,
        found: &mut Vec<Violation>,
    ) {
        let effects = self.following(|run| run.iter().any(|id| is_marked(&marks.effects, *id)));
        let exits = self.following(|run| run.iter().any(|id| is_marked(&marks.exits, *id)));
        for (at, first, variable) in self.declared(file) {
            let exit = exits.get(at).copied().unwrap_or(self.runs.len());
            if exit == self.runs.len() || !is_movable(file, marks, variable) {
                continue;
            }
            let mut end = self.first_use(file, at, variable);
            let init = tree::variable(file, variable).and_then(|variable| variable.init);
            let mut references = init.map_or_else(Vec::new, |init| within(file, init));
            references.retain(|id| {
                accessed(file, *id).is_some() && file.types().reference(*id).is_some()
            });
            if !references.is_empty() {
                end = end.min(effects.get(at).copied().unwrap_or(end));
            }
            for reference in references {
                let Some(source) = local(file, reference) else {
                    continue;
                };
                let writes = writes.entry(source).or_insert_with(|| {
                    positions(file, source, |usage| tree::is_written(file, usage))
                });
                end = end.min(self.after(file, at, writes));
            }
            if exit < end {
                let name = tree::variable(file, variable).map_or("", |variable| variable.name);
                let message = format!("Declaration of '{name}' can be moved closer to its usages");
                report(
                    file,
                    found,
                    PREMATURE,
                    tree::name_span(file, first),
                    message,
                );
            }
        }
    }

    fn find_distant(
        &self,
        file: &File<'_>,
        marks: &Marks,
        most: usize,
        found: &mut Vec<Violation>,
    ) {
        let others = self.following(|run| {
            run.first()
                .is_some_and(|first| tree::variable(file, *first).is_none())
        });
        for (at, first, variable) in self.declared(file) {
            let Some(declared) = tree::variable(file, variable) else {
                continue;
            };
            if is_final_local(file, declared) || !is_movable(file, marks, variable) {
                continue;
            }
            let other = others.get(at).copied().unwrap_or(self.runs.len());
            let distance = 1 + self.first_use(file, at, variable).saturating_sub(other);
            if distance > most {
                let message = format!(
                    "Distance between declaration of '{}' and its first usage is {}, current threshold is {}",
                    declared.name,
                    grouped(distance),
                    grouped(most)
                );
                report(file, found, DISTANCE, tree::name_span(file, first), message);
            }
        }
    }
}

fn positions(file: &File<'_>, variable: Id, is: impl Fn(Id) -> bool) -> Vec<u32> {
    let usages = file.types().usages(variable);
    let mut places: Vec<u32> = usages
        .iter()
        .filter(|usage| is(**usage))
        .map(|usage| file.ast[*usage].start)
        .collect();
    places.sort_unstable();
    places
}

fn grouped(value: usize) -> String {
    let digits = value.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}
