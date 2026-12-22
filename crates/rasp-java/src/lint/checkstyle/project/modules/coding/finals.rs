use std::collections::{HashMap, HashSet};

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::{Found, Source};
use super::assignments::is_assignment;

#[derive(Clone, Copy)]
struct Wanted {
    variables: bool,
    parameters: bool,
    loops: bool,
    unnamed: bool,
}

pub(super) fn final_local_variable(options: &mut Options<'_>) -> Check {
    let tokens = options.tokens(&[Kind::VariableDef], &[Kind::ParameterDef]);
    let wanted = Wanted {
        variables: tokens.has(Kind::VariableDef),
        parameters: tokens.has(Kind::ParameterDef),
        loops: options.flag("validateEnhancedForLoopVariable", false),
        unnamed: options.flag("validateUnnamedVariables", false),
    };
    Box::new(move |source, found| {
        let mut walk = Walk::new(source, wanted);
        walk.run();
        walk.report(found);
    })
}

enum Step {
    Enter(Ref),
    Leave(Ref),
}

struct Variable {
    name: Ref,
    last: Option<Ref>,
    loops: usize,
    frames: usize,
    is_assigned: bool,
    is_settled: bool,
    was_reopened: bool,
    was_reset: bool,
    is_changed: bool,
    is_unsure: bool,
    escapes: bool,
}

struct Entry {
    variable: usize,
    is_first: bool,
    leaves: bool,
}

struct Walk<'a, 'f, 's> {
    source: &'a Source<'f, 's>,
    wanted: Wanted,
    variables: Vec<Variable>,
    scopes: Vec<HashMap<&'s str, usize>>,
    types: Vec<usize>,
    log: Vec<Entry>,
    marks: Vec<usize>,
    breaks: Vec<bool>,
    attempts: Vec<bool>,
    loops: usize,
    branches: usize,
    tries: usize,
}

impl<'a, 'f, 's> Walk<'a, 'f, 's> {
    const fn new(source: &'a Source<'f, 's>, wanted: Wanted) -> Self {
        Self {
            source,
            wanted,
            variables: Vec::new(),
            scopes: Vec::new(),
            types: Vec::new(),
            log: Vec::new(),
            marks: Vec::new(),
            breaks: Vec::new(),
            attempts: Vec::new(),
            loops: 0,
            branches: 0,
            tries: 0,
        }
    }

    fn run(&mut self) {
        let mut steps = vec![Step::Enter(self.source.tree.root())];
        while let Some(step) = steps.pop() {
            match step {
                Step::Leave(at) => self.leave(at),
                Step::Enter(at) => {
                    self.enter(at);
                    steps.push(Step::Leave(at));
                    let first = steps.len();
                    steps.extend(self.source.children(at).map(Step::Enter));
                    steps[first..].reverse();
                }
            }
        }
    }

    fn report(&self, found: &mut Found<'_>) {
        for variable in &self.variables {
            let name = self.source.text(variable.name);
            if variable.is_unsure {
                let at = self.source.start(variable.name);
                found.give_up(at, format!("`{name}` is assigned in too many ways"));
            } else if !variable.is_changed {
                let message = format!("Declare `{name}` final, it never changes");
                found.node(self.source, variable.name, message);
            }
        }
    }

    fn enter(&mut self, at: Ref) {
        let kind = self.source.kind(at);
        if is_scope(kind) || self.is_frame(at) {
            self.scopes.push(HashMap::new());
        }
        if self.is_frame(at) {
            self.breaks.push(false);
            let owner = self.source.parent_kind(at);
            self.attempts.push(owner == Some(Kind::LiteralTry));
        }
        if self.is_block(at) {
            self.marks.push(self.log.len());
        }
        self.loops += usize::from(is_loop(kind));
        self.branches += usize::from(is_branch(kind));
        self.tries += usize::from(kind == Kind::LiteralTry);
        match kind {
            Kind::Objblock => self.types.push(self.scopes.len()),
            Kind::VariableDef | Kind::ParameterDef => self.declare(at),
            Kind::LiteralBreak => {
                if let Some(breaks) = self.breaks.last_mut() {
                    *breaks = true;
                }
            }
            _ if changes(kind) => self.assign(at),
            _ => {}
        }
    }

    fn leave(&mut self, at: Ref) {
        let kind = self.source.kind(at);
        self.loops -= usize::from(is_loop(kind));
        self.branches -= usize::from(is_branch(kind));
        self.tries -= usize::from(kind == Kind::LiteralTry);
        let breaks = self.is_frame(at) && self.breaks.pop().unwrap_or(false);
        if self.is_frame(at) {
            _ = self.attempts.pop();
        }
        if self.is_block(at) {
            let mark = self.marks.pop().unwrap_or(0);
            if breaks || self.has_sibling(at) {
                self.reopen(at, mark);
            }
            if self.tries == 0 && self.throws(at) {
                self.reset(mark);
            }
            if self.marks.is_empty() {
                self.log.clear();
            }
        }
        if is_scope(kind) || self.is_frame(at) {
            _ = self.scopes.pop();
        }
        if kind == Kind::Objblock {
            _ = self.types.pop();
        }
    }

    fn is_frame(&self, at: Ref) -> bool {
        match self.source.kind(at) {
            Kind::LiteralSwitch | Kind::LiteralFor => true,
            Kind::Slist => self.source.parent_kind(at) != Some(Kind::CaseGroup),
            _ => false,
        }
    }

    fn is_block(&self, at: Ref) -> bool {
        let kind = self.source.kind(at);
        self.is_frame(at) || matches!(kind, Kind::CaseGroup | Kind::SwitchRule)
    }

    fn has_sibling(&self, block: Ref) -> bool {
        let next = self.source.next(block);
        match self.source.kind(block) {
            Kind::Slist => {
                self.source.parent_kind(block) == Some(Kind::LiteralIf)
                    && self.source.is(next, Kind::LiteralElse)
            }
            Kind::CaseGroup | Kind::SwitchRule => {
                next.is_some_and(|next| self.source.kind(next) != Kind::Rcurly)
            }
            _ => false,
        }
    }

    fn throws(&self, block: Ref) -> bool {
        let last = self.source.last(block);
        let last = last.and_then(|end| self.source.previous(end));
        self.source.kind(block) == Kind::Slist && self.source.is(last, Kind::LiteralThrow)
    }

    fn reopen(&mut self, block: Ref, mark: usize) {
        let is_case = !self.is_frame(block);
        for entry in &self.log[mark..] {
            let variable = &mut self.variables[entry.variable];
            let is_own = is_case && variable.frames == self.breaks.len();
            if entry.leaves || !is_own {
                variable.is_settled = false;
                variable.was_reopened = true;
            }
        }
    }

    fn reset(&mut self, mark: usize) {
        let mut seen = HashSet::new();
        for entry in &self.log[mark..] {
            if seen.insert(entry.variable) && entry.is_first {
                let variable = &mut self.variables[entry.variable];
                variable.is_assigned = false;
                variable.is_settled = false;
                variable.was_reset = true;
            }
        }
    }

    fn declare(&mut self, at: Ref) {
        let Some(name) = self.source.child(at, Kind::Ident) else {
            return;
        };
        let is_final = self.source.has_modifier(at, Kind::Final);
        let Some(is_assigned) = self.starts_assigned(at).filter(|_| !is_final) else {
            return;
        };
        let text = self.source.text(name);
        if let Some(scope) = self.scopes.last_mut() {
            let hidden = scope.insert(text, self.variables.len());
            if let Some(hidden) = hidden {
                self.variables[hidden].is_changed = true;
            }
        }
        self.variables.push(Variable {
            name,
            last: None,
            loops: self.loops,
            frames: self.breaks.len(),
            is_assigned,
            is_settled: is_assigned,
            was_reopened: false,
            was_reset: false,
            is_changed: false,
            is_unsure: false,
            escapes: false,
        });
    }

    fn starts_assigned(&self, at: Ref) -> Option<bool> {
        let source = self.source;
        let owner = source.parent(at)?;
        if source.kind(at) == Kind::ParameterDef {
            let is_open = match source.kind(owner) {
                Kind::LiteralCatch => {
                    let ty = source.child(at, Kind::Type);
                    ty.is_some_and(|ty| !source.has(ty, Kind::Bor))
                }
                Kind::Parameters => {
                    let method = source.parent(owner)?;
                    matches!(source.kind(method), Kind::MethodDef | Kind::CtorDef)
                        && source.has(method, Kind::Slist)
                }
                _ => false,
            };
            return (self.wanted.parameters && is_open).then_some(true);
        }
        let is_named = source.name(at) != "_" || self.wanted.unnamed;
        let is_wanted = self.wanted.variables && is_named;
        match source.kind(owner) {
            Kind::Slist => is_wanted.then(|| source.has(at, Kind::Assign)),
            Kind::ForEachClause => (is_wanted && self.wanted.loops).then_some(true),
            _ => None,
        }
    }

    fn assign(&mut self, at: Ref) {
        let Some(name) = self.source.first(at) else {
            return;
        };
        if self.source.kind(name) != Kind::Ident {
            return;
        }
        let text = self.source.text(name);
        let first = self.types.last().copied().unwrap_or(0);
        let mut scopes = self.scopes[first..].iter().rev();
        let Some(index) = scopes.find_map(|scope| scope.get(text).copied()) else {
            return;
        };
        let in_branch = self.branches > 0;
        let is_rule = is_rule(self.source, at);
        let loops = self.loops;
        let variable = &mut self.variables[index];
        let outermost = self.attempts.get(variable.frames);
        variable.escapes |= outermost == Some(&false);
        self.log.push(Entry {
            variable: index,
            is_first: !variable.is_assigned,
            leaves: outermost.map_or(variable.escapes, |is_attempt| !is_attempt),
        });
        if variable.loops < loops {
            variable.is_changed = true;
        }
        if variable.is_assigned && !variable.is_changed {
            let is_open = in_branch && (variable.was_reopened || is_rule);
            let repeats = |last| !excludes(self.source, last, at);
            variable.is_unsure |=
                variable.was_reset || (is_open && variable.last.is_some_and(repeats));
            variable.is_changed = variable.is_settled || !in_branch;
        }
        variable.is_assigned = true;
        variable.is_settled = true;
        variable.last = Some(at);
    }
}

fn is_scope(kind: Kind) -> bool {
    matches!(kind, Kind::MethodDef | Kind::CtorDef | Kind::Lambda)
}

fn is_loop(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::LiteralFor | Kind::LiteralWhile | Kind::LiteralDo
    )
}

fn is_branch(kind: Kind) -> bool {
    matches!(kind, Kind::LiteralElse | Kind::LiteralSwitch)
}

fn changes(kind: Kind) -> bool {
    is_assignment(kind) || matches!(kind, Kind::Inc | Kind::Dec | Kind::PostInc | Kind::PostDec)
}

fn is_rule(source: &Source<'_, '_>, assignment: Ref) -> bool {
    let owner = source.parent(assignment).and_then(|at| source.parent(at));
    source.is(owner, Kind::SwitchRule)
}

fn excludes(source: &Source<'_, '_>, before: Ref, after: Ref) -> bool {
    let above: HashMap<Ref, Ref> = path(source, after).collect();
    let shared = path(source, before).find_map(|(owner, first)| {
        let second = above.get(&owner)?;
        Some((owner, first, *second))
    });
    let Some((owner, first, second)) = shared else {
        return false;
    };
    match source.kind(owner) {
        Kind::LiteralIf => {
            source.next(first) == Some(second) && source.kind(second) == Kind::LiteralElse
        }
        Kind::LiteralSwitch => {
            first != second && matches!(source.kind(first), Kind::CaseGroup | Kind::SwitchRule)
        }
        _ => false,
    }
}

fn path(source: &Source<'_, '_>, at: Ref) -> impl Iterator<Item = (Ref, Ref)> {
    let above = std::iter::successors(Some(at), |at| source.parent(*at));
    above.filter_map(|at| Some((source.parent(at)?, at)))
}
