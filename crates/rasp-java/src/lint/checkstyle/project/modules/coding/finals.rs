use crate::arena::Arena;
use std::collections::{HashMap, HashSet};

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::{Found, Source};
use super::assignments::is_assignment;

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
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
    loops: usize,
    frames: usize,
    is_assigned: bool,
    settled: Vec<bool>,
    is_changed: bool,
    escapes: bool,
}

impl Variable {
    fn settle(&mut self, turn: usize, is_settled: bool) {
        if let Some(settled) = self.settled.get_mut(turn) {
            *settled = is_settled;
        }
    }
}

struct Entry {
    variable: usize,
    turn: usize,
    is_first: bool,
    is_dead: bool,
    leaves: bool,
}

struct Walk<'a, 'f, 's> {
    source: &'a Source<'f, 's>,
    wanted: Wanted,
    variables: Arena<Variable>,
    scopes: Vec<HashMap<&'s str, usize>>,
    types: Vec<usize>,
    log: Vec<Entry>,
    marks: Vec<usize>,
    frames: Vec<usize>,
    breaks: Vec<bool>,
    attempts: Vec<bool>,
    loops: usize,
    branches: usize,
    tries: usize,
}

impl<'a, 'f, 's> Walk<'a, 'f, 's> {
    fn new(source: &'a Source<'f, 's>, wanted: Wanted) -> Self {
        Self {
            source,
            wanted,
            variables: Arena::default(),
            scopes: Vec::new(),
            types: Vec::new(),
            log: Vec::new(),
            marks: Vec::new(),
            frames: Vec::new(),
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
                    if let Some(added) = steps.get_mut(first..) {
                        added.reverse();
                    }
                }
            }
        }
    }

    fn report(&self, found: &mut Found<'_>) {
        for variable in &self.variables {
            let name = self.source.text(variable.name);
            if !variable.is_changed {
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
            self.frames.push(self.log.len());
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
            Kind::Lcurly if self.source.parent_kind(at) == Some(Kind::LiteralSwitch) => {
                if let Some(mark) = self.marks.last_mut() {
                    *mark = self.log.len();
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
            _ = self.frames.pop();
        }
        if self.is_block(at) {
            let mark = self.marks.pop().unwrap_or(0);
            if self.tries == 0 && self.throws(at) {
                let rule = self.source.parent(at);
                let rule = rule.filter(|rule| self.source.kind(*rule) == Kind::SwitchRule);
                self.reset(mark, self.has_sibling(rule.unwrap_or(at)));
            }
            if breaks || self.has_sibling(at) {
                self.reopen(at, mark);
                if self.is_bare(at) {
                    self.reopen_outer(mark);
                }
            }
            if self.marks.is_empty() {
                self.log.clear();
            }
        }
        if is_scope(kind) || self.is_frame(at) {
            drop(self.scopes.pop());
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

    fn is_bare(&self, rule: Ref) -> bool {
        self.source.kind(rule) == Kind::SwitchRule && self.source.has(rule, Kind::Expr)
    }

    fn has_sibling(&self, block: Ref) -> bool {
        let next = self.source.next(block);
        match self.source.kind(block) {
            Kind::Slist => {
                self.source.parent_kind(block) == Some(Kind::LiteralIf)
                    && self.source.is(next, Kind::LiteralElse)
            }
            Kind::CaseGroup => next
                .and_then(|next| self.source.child(next, Kind::Slist))
                .is_some_and(|body| self.source.first(body).is_some()),
            Kind::SwitchRule => next.is_some_and(|next| self.source.kind(next) != Kind::Rcurly),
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
        for entry in self.log.iter().skip(mark) {
            let variable = &mut self.variables[entry.variable];
            let is_own = is_case && variable.frames == self.breaks.len();
            if (entry.leaves || !is_own) && !entry.is_dead {
                variable.settle(entry.turn, false);
            }
        }
    }

    fn reopen_outer(&mut self, end: usize) {
        let outer = self.frames.len().saturating_sub(1);
        let below = outer.checked_sub(1).and_then(|at| self.frames.get(at));
        let first = below.copied().unwrap_or(end);
        for entry in self.log.iter().take(end).skip(first) {
            let variable = &mut self.variables[entry.variable];
            if variable.frames < outer && !entry.is_dead {
                variable.settle(entry.turn, false);
            }
        }
    }

    fn reset(&mut self, mark: usize, is_followed: bool) {
        let mut seen = HashSet::new();
        for entry in self.log.iter_mut().skip(mark) {
            let variable = &mut self.variables[entry.variable];
            if !entry.is_dead
                && variable.is_assigned
                && seen.insert(entry.variable)
                && entry.is_first
            {
                variable.is_assigned = false;
                variable.settled.fill(true);
                entry.is_dead |= is_followed;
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
            loops: self.loops,
            frames: self.breaks.len(),
            is_assigned,
            settled: vec![self.source.parent_kind(at) != Some(Kind::ForEachClause)],
            is_changed: false,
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
        let mut scopes = self.scopes.iter().skip(first).rev();
        let Some(index) = scopes.find_map(|scope| scope.get(text).copied()) else {
            return;
        };
        let in_branch = self.branches > 0;
        let variable = &mut self.variables[index];
        let is_first = !variable.is_assigned;
        let open = variable.settled.iter().rposition(|is_settled| !is_settled);
        let turn = match open.filter(|_| in_branch) {
            _ if is_first => {
                variable.settled.push(true);
                variable.is_assigned = true;
                variable.settled.len() - 1
            }
            Some(turn) => turn,
            None => {
                variable.is_changed = true;
                variable.settled.len() - 1
            }
        };
        variable.is_changed |= variable.loops < self.loops;
        variable.settle(turn, true);
        let outermost = self.attempts.get(variable.frames);
        variable.escapes |= outermost == Some(&false);
        self.log.push(Entry {
            variable: index,
            turn,
            is_first,
            is_dead: false,
            leaves: outermost.map_or(variable.escapes, |is_attempt| !is_attempt),
        });
    }
}

const fn is_scope(kind: Kind) -> bool {
    matches!(kind, Kind::MethodDef | Kind::CtorDef | Kind::Lambda)
}

const fn is_loop(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::LiteralFor | Kind::LiteralWhile | Kind::LiteralDo
    )
}

const fn is_branch(kind: Kind) -> bool {
    matches!(kind, Kind::LiteralElse | Kind::CaseGroup | Kind::SwitchRule)
}

const fn changes(kind: Kind) -> bool {
    is_assignment(kind) || matches!(kind, Kind::Inc | Kind::Dec | Kind::PostInc | Kind::PostDec)
}
