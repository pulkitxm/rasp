use super::File;
use super::tree::{self, Role};
use super::typing::{Enums, is_exhaustive_enum, is_on_this, truth};
use crate::ast::{BinaryOp, Data, Flags, Id};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use table::{Definition, Table};

mod rules;
mod table;

pub(super) use rules::{RULES, is_private, is_read, singular_fields};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Certainty {
    Yes,
    No,
    Unknown,
}

#[derive(Debug, Clone, Default)]
pub struct Reaching {
    pub values: Vec<Id>,
    pub has_initial_value: bool,
    pub is_partial: bool,
}

#[derive(Debug, Default)]
pub struct Dataflow {
    reaching: BTreeMap<Id, Definition>,
    falls: BTreeMap<Id, Certainty>,
    entries: Vec<Entry>,
    used: Vec<bool>,
    killers: Option<Killers>,
    ends: Vec<End>,
    replacing: BTreeSet<(Id, u32)>,
}

#[derive(Debug, Clone, Copy, Default)]
struct End {
    is_replaced: bool,
    is_kept: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub variable: Id,
    pub value: Id,
    pub is_formal: bool,
}

type Key = (Id, bool);
type Killers = HashMap<u32, BTreeSet<(Id, bool)>>;
type At = usize;

#[derive(Debug, Clone)]
struct Span {
    parent: Option<At>,
    exit: At,
    finally: Option<At>,
    catches: Vec<At>,
    table: Table,
    is_done: Certainty,
    targets: Vec<At>,
}

#[derive(Debug, Default)]
struct Targets<'s> {
    unnamed: Vec<At>,
    named: HashMap<&'s str, At>,
}

#[derive(Debug, Clone, Copy)]
struct Context<'c> {
    fields: &'c [(Id, bool)],
    is_static: bool,
    is_method: bool,
    is_compact: bool,
}

enum Task {
    Visit(Id),
    Leave(Id),
}

const VISITS_PER_NODE: usize = 64;

struct Pass<'f, 's> {
    file: &'f File<'s>,
    enums: Enums,
    spans: Vec<Span>,
    guarded: usize,
    breaks: Targets<'s>,
    continues: Targets<'s>,
    index: HashMap<(Key, Id), u32>,
    slots: HashMap<Key, usize>,
    visits_left: usize,
    result: Dataflow,
}

impl Dataflow {
    pub fn new(file: &File<'_>) -> Self {
        Self::run(file, None)
    }

    pub fn with_killers(file: &File<'_>) -> Self {
        Self::run(file, Some(Killers::new()))
    }

    fn run(file: &File<'_>, killers: Option<Killers>) -> Self {
        let mut pass = Pass {
            file,
            enums: Enums::new(file),
            spans: Vec::new(),
            guarded: 0,
            breaks: Targets::default(),
            continues: Targets::default(),
            index: HashMap::new(),
            slots: HashMap::new(),
            visits_left: file.ast.len().saturating_mul(VISITS_PER_NODE),
            result: Self {
                killers,
                ..Self::default()
            },
        };
        if let Data::CompilationUnit { types, .. } = file.data(file.root) {
            for id in types {
                let start = pass.push(None, Table::default());
                pass.class(*id, start);
                pass.spans.clear();
            }
        }
        pass.result
    }

    #[must_use]
    pub fn falls_through(&self, case: Id) -> Certainty {
        self.falls.get(&case).copied().unwrap_or(Certainty::No)
    }

    #[must_use]
    pub fn reaching(&self, reference: Id) -> Option<Reaching> {
        let found = self.reaching.get(&reference)?;
        let entries = found.values.iter();
        Some(Reaching {
            values: entries
                .filter_map(|entry| Some(self.entries.get(*entry as usize)?.value))
                .collect(),
            has_initial_value: found.has_initial_value,
            is_partial: found.has_initial_value || found.is_unknown,
        })
    }

    #[must_use]
    pub fn is_set_once(&self, file: &File<'_>, field: Id) -> bool {
        let is_default = |entry: &Entry| is_default(file, *entry) && entry.variable == field;
        let mut entries = self.entries.iter().zip(&self.ends);
        let mut replacing = self.replacing.range((field, 0)..=(field, u32::MAX));
        !entries.any(|(entry, end)| is_default(entry) && end.is_kept)
            && replacing.all(|(_, entry)| {
                let end = self.ends.get(*entry as usize);
                end.is_some_and(|end| !end.is_replaced)
            })
    }

    pub fn unused<'d>(&'d self, file: &'d File<'_>) -> impl Iterator<Item = Entry> + 'd {
        self.unused_with_killers(file).map(|(entry, _)| entry)
    }

    pub fn unused_with_killers<'d>(
        &'d self,
        file: &'d File<'_>,
    ) -> impl Iterator<Item = (Entry, Vec<Id>)> + 'd {
        let used = self.used.iter().copied().chain(std::iter::repeat(false));
        let is_default = move |entry: &Entry| {
            entry.variable == entry.value
                && !entry.is_formal
                && is_field(tree::role(file, entry.variable))
        };
        let entries = (0_u32..).zip(self.entries.iter().zip(used));
        entries
            .filter(move |(_, (entry, used))| !used && !is_default(entry))
            .map(|(at, (entry, _))| {
                let killers = self.killers.as_ref().and_then(|killers| killers.get(&at));
                let killers = killers.into_iter().flatten().map(|(value, _)| *value);
                (*entry, killers.collect())
            })
    }
}

const fn is_field(role: Role) -> bool {
    matches!(
        role,
        Role::Field | Role::EnumConstant | Role::RecordComponent
    )
}

fn is_default(file: &File<'_>, entry: Entry) -> bool {
    let init = tree::variable(file, entry.variable).and_then(|variable| variable.init);
    let value = init.map_or(entry.variable, |init| tree::strip(file, init));
    value == entry.value && is_field(tree::role(file, entry.variable))
}

fn is_same(left: Certainty, right: Certainty) -> Certainty {
    if left == right {
        left
    } else {
        Certainty::Unknown
    }
}

fn unite(into: &mut Vec<At>, other: &[At]) {
    for target in other {
        if let Err(place) = into.binary_search(target) {
            into.insert(place, *target);
        }
    }
}

impl<'f, 's> Pass<'f, 's> {
    fn push(&mut self, parent: Option<At>, table: Table) -> At {
        let at = self.spans.len();
        let exit = parent.and_then(|parent| self.spans.get(parent));
        let exit = exit.map_or(at, |parent| parent.exit);
        self.spans.push(Span {
            parent,
            exit,
            finally: None,
            catches: Vec::new(),
            table,
            is_done: Certainty::No,
            targets: Vec::new(),
        });
        at
    }

    fn table(&self, at: At) -> Table {
        self.spans
            .get(at)
            .map_or_else(Table::default, |span| span.table.clone())
    }

    fn fork(&mut self, at: At) -> At {
        let table = self.table(at);
        self.push(Some(at), table)
    }

    fn fork_empty(&mut self, at: At) -> At {
        self.push(Some(at), Table::default())
    }

    fn fork_away(&mut self, at: At) -> At {
        let table = self.table(at);
        self.push(None, table)
    }

    fn absorb(&mut self, into: At, other: At) -> At {
        if into == other {
            return into;
        }
        let Some(from) = self.spans.get(other) else {
            return into;
        };
        if from.table.is_empty() {
            return into;
        }
        let table = from.table.clone();
        let is_done = from.is_done;
        let targets = from.targets.clone();
        if let Some(span) = self.spans.get_mut(into) {
            span.table.merge(&table);
            span.is_done = is_same(span.is_done, is_done);
            unite(&mut span.targets, &targets);
        }
        into
    }

    fn definition(&self, at: At, key: Key) -> Option<&Definition> {
        let slot = self.slots.get(&key)?;
        self.spans.get(at)?.table.get(*slot)
    }

    fn define(&mut self, at: At, key: Key, definition: Definition) -> Option<Definition> {
        let next = self.slots.len();
        let slot = *self.slots.entry(key).or_insert(next);
        self.spans.get_mut(at)?.table.insert(slot, definition)
    }

    fn delete(&mut self, at: At, key: Key) {
        if let Some(slot) = self.slots.get(&key)
            && let Some(span) = self.spans.get_mut(at)
        {
            span.table.remove(*slot);
        }
    }

    fn assign(&mut self, at: At, key: Key, value: Id) -> Option<Definition> {
        let next = u32::try_from(self.result.entries.len()).unwrap_or(u32::MAX);
        let entry = *self.index.entry((key, value)).or_insert(next);
        if entry == next {
            self.result.entries.push(Entry {
                variable: key.0,
                value,
                is_formal: key.1,
            });
            self.result.used.push(false);
            self.result.ends.push(End::default());
        }
        let definition = Definition {
            values: [entry].into(),
            ..Definition::default()
        };
        let previous = self.define(at, key, definition);
        if let Some(previous) = previous.as_ref().filter(|_| !key.1) {
            self.replace(&previous.values, entry);
        }
        self.overwrite(previous.as_ref(), (value, false));
        previous
    }

    fn replace(&mut self, values: &[u32], by: u32) {
        for value in values {
            let at = *value as usize;
            if let Some(end) = self.result.ends.get_mut(at) {
                end.is_replaced = true;
            }
            if let Some(entry) = self.result.entries.get(at)
                && is_default(self.file, *entry)
            {
                self.result.replacing.insert((entry.variable, by));
            }
        }
    }

    fn overwrite(&mut self, previous: Option<&Definition>, killer: (Id, bool)) {
        let (Some(previous), Some(killers)) = (previous, &mut self.result.killers) else {
            return;
        };
        for killed in previous.values.iter() {
            if self.result.used.get(*killed as usize) == Some(&false) {
                killers.entry(*killed).or_default().insert(killer);
            }
        }
    }

    fn mark_used(&mut self, values: &[u32]) {
        for value in values {
            if let Some(used) = self.result.used.get_mut(*value as usize) {
                *used = true;
            }
        }
    }

    fn sink(&mut self, reference: Id, key: Key, found: &Definition) {
        let is_final_field = !key.1
            && is_field(tree::role(self.file, key.0))
            && tree::effective(self.file, key.0).contains(Flags::FINAL);
        if !is_final_field {
            let reaching = self.result.reaching.entry(reference).or_default();
            reaching.merge(found);
        }
    }

    fn read(&mut self, at: At, key: Key, reference: Option<Id>) {
        let Some(found) = self.definition(at, key).cloned() else {
            return;
        };
        self.mark_used(&found.values);
        if let Some(reference) = reference {
            self.sink(reference, key, &found);
        }
    }

    fn escape(&mut self, at: At, context: Context<'_>, only_static: bool, is_call: bool) {
        for (field, is_static) in context.fields {
            let key = (*field, false);
            if only_static && !is_static {
                continue;
            }
            let Some(found) = self.definition(at, key) else {
                continue;
            };
            let values = found.values.clone();
            if is_call {
                if !found.is_unknown {
                    let mut found = found.clone();
                    found.is_unknown = true;
                    self.define(at, key, found);
                }
            } else {
                self.define(at, key, initial());
                for value in values.iter() {
                    if let Some(end) = self.result.ends.get_mut(*value as usize) {
                        end.is_kept = true;
                    }
                }
            }
            self.mark_used(&values);
        }
    }

    fn leak_this(&mut self, at: At, context: Context<'_>) {
        let own: Vec<(Id, bool)> = context
            .fields
            .iter()
            .filter(|(_, is_static)| !is_static)
            .copied()
            .collect();
        let context = Context {
            fields: &own,
            ..context
        };
        self.escape(at, context, false, true);
    }

    fn declare_initial(&mut self, at: At, context: Context<'_>, only_static: bool) {
        for (field, is_static) in context.fields {
            if !only_static || *is_static {
                let previous = self.define(at, (*field, false), initial());
                self.overwrite(previous.as_ref(), (*field, true));
            }
        }
    }

    fn end_at(&mut self, at: At, target: At) -> At {
        if let Some(span) = self.spans.get_mut(at) {
            span.is_done = Certainty::Yes;
            unite(&mut span.targets, &[target]);
        }
        let mut around = (self.guarded > 0).then_some(at);
        while let Some(here) = around {
            let Some(span) = self.spans.get(here) else {
                break;
            };
            if let Some(finally) = span.finally {
                self.absorb(finally, at);
                break;
            }
            if here == target {
                break;
            }
            around = span.parent;
        }
        self.kill(at);
        at
    }

    fn kill(&mut self, at: At) {
        if let Some(span) = self.spans.get_mut(at) {
            span.table = Table::default();
        }
    }

    fn throw(&mut self, at: At, is_call: bool) -> At {
        if let Some(span) = self.spans.get_mut(at) {
            if !is_call {
                span.is_done = Certainty::Yes;
            }
            let exit = span.exit;
            unite(&mut span.targets, &[exit]);
        }
        let mut around = (self.guarded > 0).then_some(at);
        while let Some(here) = around {
            let Some(span) = self.spans.get(here) else {
                break;
            };
            let finally = span.finally;
            around = span.parent;
            for catch in span.catches.clone() {
                self.absorb(catch, at);
            }
            if let Some(finally) = finally {
                self.absorb(finally, at);
                return at;
            }
        }
        if !is_call {
            self.kill(at);
        }
        at
    }

    fn jump(&mut self, at: At, target: Option<At>) -> At {
        let Some(target) = target else {
            return at;
        };
        self.absorb(target, at);
        self.end_at(at, target)
    }

    fn labels(&self, statement: Id) -> Vec<&'s str> {
        let mut labels = Vec::new();
        let mut above = self.file.parent(statement);
        while let Some(id) = above
            && let Data::Labeled { label, .. } = self.file.data(id)
        {
            labels.push(*label);
            above = self.file.parent(id);
        }
        labels
    }

    fn breakable(
        &mut self,
        statement: Id,
        at: At,
        process: impl FnOnce(&mut Self, At) -> At,
    ) -> At {
        let labels = self.labels(statement);
        if labels.is_empty() {
            return process(self, at);
        }
        let exit = self.fork_empty(at);
        for label in &labels {
            self.breaks.named.insert(label, exit);
        }
        let end = process(self, at);
        for label in &labels {
            self.breaks.named.remove(label);
        }
        let end = self.absorb(end, exit);
        if let Some(span) = self.spans.get_mut(end) {
            span.targets.retain(|target| *target != exit);
        }
        end
    }

    fn list(&mut self, ids: &[Id], mut at: At, context: Context<'_>) -> At {
        for id in ids {
            at = self.visit(*id, at, context);
        }
        at
    }

    fn visit(&mut self, id: Id, at: At, context: Context<'_>) -> At {
        self.visits_left = self.visits_left.saturating_sub(1);
        let file = self.file;
        match file.data(id) {
            data if data.is_expression() => self.expression(id, at, context),
            Data::Class(_) => {
                self.class(id, at);
                at
            }
            Data::Variable(variable) => {
                let key = (id, false);
                match variable.init {
                    Some(init) if variable.enum_constant => {
                        if let Data::NewClass { args, body, .. } = file.data(init) {
                            let at = self.list(args, at, context);
                            if let Some(body) = body {
                                self.class(*body, at);
                            }
                            return at;
                        }
                        at
                    }
                    Some(init) => {
                        let at = self.visit(init, at, context);
                        self.assign(at, key, tree::strip(file, init));
                        at
                    }
                    None => {
                        let role = tree::role(file, id);
                        if !matches!(role, Role::Local | Role::ForInit) && !variable.enum_constant {
                            self.assign(at, key, id);
                        }
                        at
                    }
                }
            }
            Data::Block { statements, .. } => self.breakable(id, at, |pass, at| {
                let end = pass.list(statements, at, context);
                for statement in statements {
                    if matches!(file.data(*statement), Data::Variable(_)) {
                        pass.delete(end, (*statement, false));
                    }
                }
                end
            }),
            Data::ExpressionStatement { expr } => self.visit(*expr, at, context),
            Data::Labeled { body, .. } => self.visit(*body, at, context),
            Data::Switch { selector, cases } => self.switch(id, *selector, cases, at, context),
            Data::Case {
                labels,
                guard,
                statements,
                ..
            } => {
                let at = self.list(labels, at, context);
                let at = self.list(guard.as_slice(), at, context);
                self.list(statements, at, context)
            }
            Data::ConstantCaseLabel { expr } => self.visit(*expr, at, context),
            Data::If {
                condition,
                then,
                otherwise,
            } => self.breakable(id, at, |pass, at| {
                pass.conditional(at, *condition, *then, *otherwise, context)
            }),
            Data::While { condition, body } => {
                let parts = Loop {
                    condition: Some(*condition),
                    ..Loop::new(id, *body)
                };
                self.repeat(&parts, at, context)
            }
            Data::DoWhile { condition, body } => {
                let parts = Loop {
                    condition: Some(*condition),
                    checks_first: false,
                    ..Loop::new(id, *body)
                };
                self.repeat(&parts, at, context)
            }
            Data::For {
                init,
                condition,
                update,
                body,
            } => {
                let parts = Loop {
                    init,
                    condition: *condition,
                    update,
                    ..Loop::new(id, *body)
                };
                self.repeat(&parts, at, context)
            }
            Data::ForEach {
                variable,
                expr,
                body,
            } => {
                let parts = Loop {
                    init: &[*expr],
                    variable: Some(*variable),
                    ..Loop::new(id, *body)
                };
                self.repeat(&parts, at, context)
            }
            Data::Synchronized { expr, block } => self.breakable(id, at, |pass, at| {
                let at = pass.visit(*expr, at, context);
                let at = pass.visit(*block, at, context);
                pass.escape(at, context, context.is_static, false);
                at
            }),
            Data::Try {
                resources,
                block,
                catches,
                finally,
            } => {
                let parts = Try {
                    resources,
                    block: *block,
                    catches,
                    finally: *finally,
                };
                self.guard(id, &parts, at, context)
            }
            Data::Catch { param, block } => {
                self.assign(at, (*param, false), *param);
                let end = self.visit(*block, at, context);
                self.delete(end, (*param, false));
                end
            }
            Data::Break { label } => self.breakable(id, at, |pass, at| {
                let target = pass.target(&pass.breaks, *label);
                pass.jump(at, target)
            }),
            Data::Continue { label } => {
                let target = self.target(&self.continues, *label);
                self.jump(at, target)
            }
            Data::Yield { expr } => {
                self.visit(*expr, at, context);
                let target = self.target(&self.breaks, None);
                self.jump(at, target)
            }
            Data::Return { expr } => {
                self.list(expr.as_slice(), at, context);
                let exit = self.spans.get(at).map_or(at, |span| span.exit);
                self.end_at(at, exit)
            }
            Data::Throw { expr } => {
                self.visit(*expr, at, context);
                self.throw(at, false)
            }
            Data::Assert { condition, detail } => {
                let checked = self.fork(at);
                let checked = self.visit(*condition, checked, context);
                let checked = self.list(detail.as_slice(), checked, context);
                self.absorb(at, checked)
            }
            _ => at,
        }
    }

    fn target(&self, targets: &Targets<'s>, label: Option<&str>) -> Option<At> {
        let target = match label {
            Some(label) => targets.named.get(label),
            None => targets.unnamed.last(),
        };
        target.copied().filter(|at| *at < self.spans.len())
    }

    fn switch(&mut self, id: Id, selector: Id, cases: &[Id], at: At, context: Context<'_>) -> At {
        let file = self.file;
        let before = self.visit(selector, at, context);
        let exit = self.fork(before);
        self.breaks.unnamed.push(exit);
        for label in self.labels(id) {
            self.breaks.named.insert(label, exit);
        }
        let is_default = |label: &Id| matches!(file.data(*label), Data::DefaultCaseLabel);
        let has_default = cases.iter().any(|case| {
            matches!(file.data(*case), Data::Case { labels, .. } if labels.iter().any(is_default))
        });
        let is_total = has_default
            || matches!(file.data(id), Data::SwitchExpression { .. })
            || is_exhaustive_enum(file, &self.enums, id);
        let mut successors = Vec::new();
        let mut all_end = true;
        let mut current = before;
        for case in cases {
            let start = self.fork(before);
            if let Data::Case {
                rule: true, body, ..
            } = file.data(*case)
            {
                let end = self.list(body.as_slice(), start, context);
                let target = self.target(&self.breaks, None);
                current = self.jump(end, target);
                continue;
            }
            self.absorb(start, current);
            current = self.visit(*case, start, context);
            let (is_done, targets) = self
                .spans
                .get(current)
                .map_or((Certainty::Unknown, Vec::new()), |span| {
                    (span.is_done, span.targets.clone())
                });
            let falls = match is_done {
                Certainty::Yes => Certainty::No,
                Certainty::No => Certainty::Yes,
                Certainty::Unknown => Certainty::Unknown,
            };
            self.result.falls.insert(*case, falls);
            unite(&mut successors, &targets);
            all_end &= is_done == Certainty::Yes;
            if falls == Certainty::No {
                current = self.fork(before);
            }
        }
        self.breaks.unnamed.pop();
        let breaks_out = successors.contains(&exit);
        let is_done = if is_total && all_end && !breaks_out {
            Certainty::Yes
        } else if successors.is_empty() || successors == [exit] {
            Certainty::No
        } else {
            Certainty::Unknown
        };
        successors.retain(|target| *target != exit);
        self.absorb(exit, current);
        if let Some(span) = self.spans.get_mut(exit) {
            span.is_done = is_done;
            span.targets = successors;
        }
        exit
    }

    fn conditional(
        &mut self,
        mut before: At,
        condition: Id,
        then: Id,
        otherwise: Option<Id>,
        context: Context<'_>,
    ) -> At {
        let file = self.file;
        let mut ends = Vec::new();
        let mut link = Some((condition, then, otherwise));
        let mut last = None;
        while let Some((condition, then, otherwise)) = link.take() {
            let then_state = self.fork(before);
            let else_state = if otherwise.is_some() {
                self.fork(before)
            } else {
                before
            };
            self.link(before, condition, (then_state, else_state), true, context);
            ends.push(self.visit(then, then_state, context));
            before = else_state;
            last = otherwise.map(|otherwise| tree::strip(file, otherwise));
            link = match last.map(|last| file.data(last)) {
                Some(Data::If {
                    condition,
                    then,
                    otherwise,
                }) => Some((*condition, *then, *otherwise)),
                Some(Data::Conditional {
                    condition,
                    then,
                    otherwise,
                }) => Some((*condition, *then, Some(*otherwise))),
                _ => None,
            };
        }
        let end = self.list(last.as_slice(), before, context);
        ends.retain(|end| {
            self.spans
                .get(*end)
                .is_some_and(|span| !span.table.is_empty())
        });
        ends.reverse();
        while ends.len() > 1 {
            let pairs = ends.chunks(2);
            ends = pairs
                .filter_map(|pair| match *pair {
                    [one, two] => Some(self.absorb(one, two)),
                    [one] => Some(one),
                    _ => None,
                })
                .collect();
        }
        ends.pop()
            .map_or(end, |then_state| self.absorb(end, then_state))
    }

    fn link(
        &mut self,
        before: At,
        condition: Id,
        (mut on_true, mut on_false): (At, At),
        is_top: bool,
        context: Context<'_>,
    ) -> At {
        let mut pending = Vec::new();
        let mut at = tree::strip(self.file, condition);
        while let Data::Binary {
            op: op @ (BinaryOp::Or | BinaryOp::And),
            left,
            right,
        } = self.file.data(at)
        {
            if *op == BinaryOp::And {
                std::mem::swap(&mut on_true, &mut on_false);
            }
            pending.push((*op, *left, *right, on_true, on_false));
            at = tree::strip(self.file, *left);
        }
        let mut current = self.visit(at, before, context);
        if pending.is_empty() && is_top {
            self.absorb(on_true, current);
            self.absorb(on_false, current);
        }
        while let Some((op, left, right, decided, undecided)) = pending.pop() {
            self.absorb(decided, current);
            let value = truth(self.file, left);
            if value == Some(op == BinaryOp::Or) {
                self.record_dead(current, right);
                continue;
            }
            let skipped = (value.is_none() && decided == before).then(|| self.table(before));
            current = self.link(current, right, (decided, undecided), false, context);
            self.absorb(decided, current);
            self.absorb(undecided, current);
            if let Some(skipped) = skipped
                && let Some(span) = self.spans.get_mut(before)
            {
                span.table.merge(&skipped);
            }
        }
        current
    }

    fn record_dead(&mut self, at: At, expression: Id) {
        let inside = tree::descendants(self.file, expression, true);
        for id in std::iter::once(expression).chain(inside) {
            let Some(declaration) = self.file.types().declaration(id) else {
                continue;
            };
            let key = (declaration, false);
            if let Some(found) = self.definition(at, key).cloned() {
                self.sink(id, key, &found);
            }
        }
    }

    fn repeat(&mut self, parts: &Loop<'_>, at: At, context: Context<'_>) -> At {
        let exit = self.fork_empty(at);
        let next = self.fork_empty(at);
        let labels = self.labels(parts.id);
        for label in &labels {
            self.breaks.named.insert(label, exit);
            self.continues.named.insert(label, next);
        }
        self.breaks.unnamed.push(exit);
        self.continues.unnamed.push(next);
        let mut before = self.list(parts.init, at, context);
        if let Some(condition) = parts.condition.filter(|_| parts.checks_first) {
            let holds = self.fork_empty(before);
            self.link(before, condition, (holds, exit), true, context);
            before = holds;
        }
        let variable = parts.variable.map(|variable| (variable, false));
        if let Some(key) = variable {
            self.assign(before, key, key.0);
        }
        let start = self.fork(before);
        let mut iteration = self.visit(parts.body, start, context);
        self.absorb(iteration, next);
        match variable.filter(|key| self.definition(iteration, *key).is_some()) {
            Some(key) => {
                self.assign(iteration, key, key.0);
            }
            None => iteration = self.list(parts.update, iteration, context),
        }
        if let Some(condition) = parts.condition {
            self.link(iteration, condition, (iteration, exit), true, context);
        }
        if self.visits_left > 0 {
            iteration = self.visit(parts.body, iteration, context);
        }
        self.breaks.unnamed.pop();
        self.continues.unnamed.pop();
        self.absorb(exit, next);
        for label in &labels {
            for target in [
                self.breaks.named.remove(label),
                self.continues.named.remove(label),
            ]
            .into_iter()
            .flatten()
            {
                self.absorb(exit, target);
            }
        }
        self.absorb(exit, iteration);
        if parts.checks_first {
            self.absorb(exit, before);
        }
        if let Some(key) = variable {
            self.delete(exit, key);
        }
        if let Some(span) = self.spans.get_mut(exit) {
            span.targets
                .retain(|target| *target != exit && *target != next);
        }
        exit
    }

    fn guard(&mut self, id: Id, parts: &Try<'_>, before: At, context: Context<'_>) -> At {
        let end = self.breakable(id, before, |pass, before| {
            if parts.finally.is_some() {
                let finally = pass.fork_empty(before);
                pass.guarded += 1;
                if let Some(span) = pass.spans.get_mut(before) {
                    span.finally = Some(finally);
                }
            }
            let mut catches = Vec::new();
            for _ in parts.catches {
                catches.push(pass.fork_empty(before));
            }
            let body = pass.fork(before);
            pass.guarded += 1;
            if let Some(span) = pass.spans.get_mut(body) {
                span.catches.clone_from(&catches);
            }
            let end = pass.list(parts.resources, body, context);
            let end = pass.visit(parts.block, end, context);
            if let Some(span) = pass.spans.get_mut(end) {
                span.catches.clear();
            }
            if end == body {
                pass.guarded -= 1;
            }
            let mut exceptional = None;
            for (catch, start) in parts.catches.iter().zip(catches) {
                pass.absorb(start, end);
                let current = pass.visit(*catch, start, context);
                if let Some(exceptional) = exceptional {
                    pass.absorb(current, exceptional);
                }
                exceptional = Some(current);
            }
            if let Some(exceptional) = exceptional {
                pass.absorb(end, exceptional);
            }
            end
        });
        let Some(finally) = parts.finally else {
            return end;
        };
        let has_exit = self
            .spans
            .get(end)
            .is_some_and(|span| span.targets.contains(&span.exit));
        if has_exit {
            let start = self.spans.get(before).and_then(|span| span.finally);
            if let Some(start) = start {
                self.absorb(start, before);
                if self.visits_left > 0 {
                    self.visit(finally, start, context);
                }
                if let Some(span) = self.spans.get_mut(before) {
                    span.finally = None;
                }
                self.guarded = self.guarded.saturating_sub(1);
                self.throw(start, false);
            }
        }
        let end = self.visit(finally, end, context);
        let targets = self
            .spans
            .get(end)
            .map_or_else(Vec::new, |span| span.targets.clone());
        for target in targets {
            self.absorb(target, end);
        }
        end
    }

    fn key(&self, reference: Id, context: Context<'_>) -> Option<Key> {
        let declaration = self.file.types().declaration(reference)?;
        let is_formal = context.is_compact
            && matches!(self.file.data(reference), Data::Identifier { .. })
            && tree::role(self.file, declaration) == Role::RecordComponent;
        Some((declaration, is_formal))
    }

    fn is_relevant(&self, target: Id, key: Key, context: Context<'_>) -> bool {
        if key.1 {
            return true;
        }
        if !is_field(tree::role(self.file, key.0)) {
            return true;
        }
        let own = context
            .fields
            .binary_search_by_key(&key.0, |(field, _)| *field)
            .ok()
            .and_then(|at| context.fields.get(at));
        match own {
            Some((_, true)) => true,
            Some((_, false)) => {
                let is_plain = match self.file.data(target) {
                    Data::Identifier { .. } => true,
                    Data::MemberSelect { expr, .. } => {
                        matches!(
                            tree::stripped(self.file, *expr),
                            Data::Identifier { name: "this" }
                        )
                    }
                    _ => false,
                };
                is_plain && !context.is_static
            }
            None => false,
        }
    }

    fn write(&mut self, at: At, target: Id, value: Id, reads_first: bool, context: Context<'_>) {
        let target = tree::strip(self.file, target);
        let Some(key) = self.key(target, context) else {
            return;
        };
        if !self.is_relevant(target, key, context) {
            return;
        }
        if reads_first {
            self.read(at, key, Some(target));
        }
        if let Some(previous) = self.assign(at, key, tree::strip(self.file, value)) {
            self.sink(target, key, &previous);
        }
    }

    fn expression(&mut self, root: Id, mut at: At, context: Context<'_>) -> At {
        let file = self.file;
        let mut tasks = vec![Task::Visit(root)];
        while let Some(task) = tasks.pop() {
            let id = match task {
                Task::Visit(id) => id,
                Task::Leave(id) => {
                    at = self.leave(id, at, context);
                    continue;
                }
            };
            let mut then = |ids: &[Id]| tasks.extend(ids.iter().rev().map(|id| Task::Visit(*id)));
            match file.data(id) {
                Data::Identifier { name: "this" } => self.this(id, at, context),
                Data::MemberSelect { name: "this", .. } => self.this(id, at, context),
                Data::Identifier { .. } => {
                    if !tree::is_written(file, id)
                        && let Some(key) = self.key(id, context)
                    {
                        self.read(at, key, Some(id));
                    }
                }
                Data::MemberSelect {
                    name: "class" | "super",
                    ..
                }
                | Data::Literal { .. } => {}
                Data::MemberSelect { expr, .. } => {
                    tasks.push(Task::Leave(id));
                    tasks.push(Task::Visit(*expr));
                }
                Data::Assignment { target, value }
                | Data::CompoundAssignment { target, value, .. } => {
                    tasks.push(Task::Leave(id));
                    tasks.push(Task::Visit(*target));
                    tasks.push(Task::Visit(*value));
                }
                Data::Unary { expr, .. } => {
                    tasks.push(Task::Leave(id));
                    tasks.push(Task::Visit(*expr));
                }
                Data::MethodInvocation { select, args, .. } => {
                    if let Some((target, ..)) = tree::called(file, id) {
                        if !context.is_method && !context.is_static && is_on_this(file, id) {
                            self.leak_this(at, context);
                        }
                        tasks.push(Task::Leave(id));
                        tasks.extend(args.iter().rev().map(|id| Task::Visit(*id)));
                        tasks.extend(target.map(Task::Visit));
                    } else {
                        then(args);
                        if let Data::MemberSelect { expr, .. } = file.data(*select) {
                            then(&[*expr]);
                        }
                    }
                }
                Data::NewClass {
                    enclosing, args, ..
                } => {
                    tasks.push(Task::Leave(id));
                    tasks.extend(args.iter().rev().map(|id| Task::Visit(*id)));
                    tasks.extend(enclosing.map(Task::Visit));
                }
                Data::NewArray {
                    ty,
                    dimensions,
                    initializers,
                    ..
                } => {
                    if ty.is_some() {
                        tasks.push(Task::Leave(id));
                    }
                    let values = initializers.as_deref().unwrap_or_default();
                    tasks.extend(dimensions.iter().rev().map(|id| Task::Visit(*id)));
                    tasks.extend(values.iter().rev().map(|id| Task::Visit(*id)));
                }
                Data::Lambda { body, .. } => {
                    let inner = self.fork_away(at);
                    self.visit(*body, inner, context);
                }
                Data::Conditional {
                    condition,
                    then,
                    otherwise,
                } => at = self.conditional(at, *condition, *then, Some(*otherwise), context),
                Data::SwitchExpression { selector, cases } => {
                    at = self.switch(id, *selector, cases, at, context);
                }
                Data::Parenthesized { expr }
                | Data::InstanceOf { expr, .. }
                | Data::TypeCast { expr, .. }
                | Data::MemberReference { expr, .. } => then(&[*expr]),
                Data::Binary { left, right, .. } => then(&[*left, *right]),
                Data::ArrayAccess { expr, index } => then(&[*expr, *index]),
                _ => {}
            }
        }
        at
    }

    fn this(&mut self, id: Id, at: At, context: Context<'_>) {
        if context.is_static {
            return;
        }
        let file = self.file;
        let Some(above) = tree::parent(file, id) else {
            return;
        };
        let is_allowed = match file.data(above) {
            Data::Synchronized { .. } => true,
            Data::MemberSelect { .. } => !file.parent(above).is_some_and(|call| {
                matches!(file.data(call), Data::MethodInvocation { select, .. } if *select == above)
            }),
            _ => false,
        };
        if !is_allowed {
            self.leak_this(at, context);
        }
    }

    fn leave(&mut self, id: Id, at: At, context: Context<'_>) -> At {
        match self.file.data(id) {
            Data::MemberSelect { .. } => {
                if !tree::is_written(self.file, id)
                    && let Some(key) = self.key(id, context)
                {
                    self.read(at, key, Some(id));
                }
                at
            }
            Data::Assignment { target, value } => {
                self.write(at, *target, *value, false, context);
                at
            }
            Data::CompoundAssignment { target, value, .. } => {
                self.write(at, *target, *value, true, context);
                at
            }
            Data::Unary { op, expr } => {
                if tree::writes(*op) {
                    self.write(at, *expr, id, true, context);
                }
                at
            }
            Data::MethodInvocation { .. } => {
                if context.is_method {
                    self.escape(at, context, context.is_static, true);
                }
                self.throw(at, true)
            }
            Data::NewClass { body, .. } => {
                let at = self.throw(at, true);
                if let Some(body) = body {
                    self.class(*body, at);
                }
                at
            }
            _ => self.throw(at, true),
        }
    }

    fn class(&mut self, id: Id, at: At) {
        let file = self.file;
        let Some(class) = tree::class(file, id) else {
            return;
        };
        let mark = self.spans.len();
        let is_field = |id: &&Id| tree::variable(file, **id).is_some();
        let mut fields: Vec<(Id, bool)> = class
            .record_components
            .iter()
            .chain(class.members.iter().filter(is_field))
            .map(|field| {
                let flags = tree::effective(file, *field);
                (*field, flags.contains(Flags::STATIC))
            })
            .collect();
        fields.sort_unstable();
        let context = Context {
            fields: &fields,
            is_static: false,
            is_method: false,
            is_compact: false,
        };
        self.initializers(&class.members, &class.record_components, at, context);
        let mut entries: [Option<Entered>; 2] = [None, None];
        for member in &class.members {
            match file.data(*member) {
                Data::Method(method) if !method.constructor => {
                    let Some(body) = method.body else {
                        continue;
                    };
                    let is_static = tree::explicit(file, *member, Flags::STATIC);
                    let entered = entries.get_mut(usize::from(is_static));
                    let Some(entered) = entered else {
                        continue;
                    };
                    let entered = entered.get_or_insert_with(|| self.enter(at, context, is_static));
                    let start_of = self.spans.len();
                    let start = self.push(None, entered.table.clone());
                    let context = Context {
                        is_static,
                        is_method: true,
                        ..context
                    };
                    let start = self.list(&method.params, start, context);
                    let end = self.visit(body, start, context);
                    self.escape_method(end, entered);
                    self.spans.truncate(start_of);
                }
                Data::Class(_) => {
                    let start = self.push(None, Table::default());
                    self.class(*member, start);
                }
                _ => {}
            }
        }
        self.spans.truncate(mark);
    }

    fn enter(&mut self, at: At, context: Context<'_>, only_static: bool) -> Entered {
        let mark = self.spans.len();
        let start = self.fork_away(at);
        self.declare_initial(start, context, only_static);
        let table = self.table(start);
        self.spans.truncate(mark);
        let own = context.fields.iter();
        let fields = own
            .filter(|(_, is_static)| !only_static || *is_static)
            .filter_map(|(field, _)| self.slots.get(&(*field, false)).copied())
            .collect();
        Entered { table, fields }
    }

    fn escape_method(&mut self, at: At, entered: &Entered) {
        let table = self.table(at);
        for (slot, found) in table.changed(&entered.table) {
            if !entered.fields.contains(&slot) {
                continue;
            }
            for value in found.values.iter() {
                if let Some(end) = self.result.ends.get_mut(*value as usize) {
                    end.is_kept = true;
                }
            }
            self.mark_used(&found.values);
        }
    }

    fn initializers(&mut self, members: &[Id], formals: &[Id], at: At, context: Context<'_>) {
        let file = self.file;
        let mut shared = self.push(None, Table::default());
        let statics = Context {
            is_static: true,
            ..context
        };
        let mut constructors = Vec::new();
        let mut own = Vec::new();
        for member in members {
            let is_static = match file.data(*member) {
                Data::Variable(_) => tree::effective(file, *member).contains(Flags::STATIC),
                Data::Block { is_static, .. } => *is_static,
                Data::Method(method) if method.constructor => {
                    constructors.push(*member);
                    continue;
                }
                _ => continue,
            };
            if is_static {
                shared = self.visit(*member, shared, statics);
            } else {
                own.push(*member);
            }
        }
        self.escape(shared, context, true, false);
        let header = self.fork_away(at);
        self.absorb(header, shared);
        self.declare_initial(header, context, true);
        let header = self.list(&own, header, context);
        let mut end = constructors.is_empty().then_some(header);
        for constructor in constructors {
            let Some(method) = tree::method(file, constructor) else {
                continue;
            };
            let start = self.fork_away(header);
            self.declare_initial(start, context, true);
            let context = Context {
                is_compact: method.compact,
                ..context
            };
            if method.compact {
                for formal in formals {
                    self.assign(start, (*formal, true), *formal);
                }
            }
            let start = self.list(&method.params, start, context);
            let state = self.list(method.body.as_slice(), start, context);
            if method.compact {
                for formal in formals {
                    self.read(state, (*formal, true), None);
                }
            }
            end = Some(end.map_or(state, |end| self.absorb(end, state)));
        }
        if let Some(end) = end {
            self.escape(end, context, false, false);
        }
    }
}

struct Entered {
    table: Table,
    fields: HashSet<usize>,
}

fn initial() -> Definition {
    Definition {
        has_initial_value: true,
        ..Definition::default()
    }
}

struct Loop<'l> {
    id: Id,
    init: &'l [Id],
    condition: Option<Id>,
    update: &'l [Id],
    body: Id,
    checks_first: bool,
    variable: Option<Id>,
}

impl Loop<'_> {
    const fn new(id: Id, body: Id) -> Self {
        Self {
            id,
            init: &[],
            condition: None,
            update: &[],
            body,
            checks_first: true,
            variable: None,
        }
    }
}

struct Try<'t> {
    resources: &'t [Id],
    block: Id,
    catches: &'t [Id],
    finally: Option<Id>,
}
