use super::super::super::super::super::tree::{Kind, Ref};
use super::super::super::super::Check;
use super::super::super::super::options::Options;
use super::super::super::super::source::Source;
use super::is_routine;
use std::collections::HashMap;

pub(in super::super) fn path_count(options: &mut Options<'_>) -> Check {
    let most = options.number("max", 200);
    Box::new(move |source, found| {
        let mut order: Vec<Ref> = source.tree.walk().collect();
        let mut paths = Paths {
            source,
            done: HashMap::with_capacity(order.len()),
        };
        while let Some(at) = order.pop() {
            let parts = paths.measure(at);
            _ = paths.done.insert(at, parts);
        }
        let mut open = vec![(source.tree.root(), false)];
        while let Some((at, inside)) = open.pop() {
            if is_routine(source.kind(at)) {
                let count = paths.fold(at, inside, |_| true).count(0);
                if count > most {
                    let message = format!("Split this code, it has {count} paths");
                    found.node(source, at, message);
                }
            }
            let children = source.children(at);
            open.extend(children.map(|child| (child, inside || paths.covers(at, child))));
        }
    })
}

#[derive(Clone, Copy)]
struct Flow {
    restarts: bool,
    fresh: Option<usize>,
    factor: usize,
    extra: usize,
}

impl Flow {
    const EMPTY: Self = Self {
        restarts: false,
        fresh: None,
        factor: 1,
        extra: 0,
    };

    const RESTART: Self = Self {
        restarts: true,
        ..Self::EMPTY
    };

    const fn of(count: usize) -> Self {
        Self {
            fresh: Some(count),
            factor: count,
            ..Self::EMPTY
        }
    }

    const fn attempt(count: usize) -> Self {
        Self {
            extra: count,
            ..Self::of(count)
        }
    }

    const fn plus(count: usize) -> Self {
        Self {
            fresh: Some(count),
            extra: count,
            ..Self::EMPTY
        }
    }

    const fn apply(self, count: usize) -> usize {
        count.saturating_mul(self.factor).saturating_add(self.extra)
    }

    fn then(self, next: Self) -> Self {
        if next.restarts {
            return next;
        }
        Self {
            restarts: self.restarts,
            fresh: self
                .fresh
                .map_or(next.fresh, |count| Some(next.apply(count))),
            factor: self.factor.saturating_mul(next.factor),
            extra: next.apply(self.extra),
        }
    }

    fn count(self, none: usize) -> usize {
        self.fresh.unwrap_or(none)
    }
}

#[derive(Clone, Copy)]
struct Parts {
    operators: usize,
    open: Flow,
    inside: Flow,
}

struct Paths<'a, 'f, 's> {
    source: &'a Source<'f, 's>,
    done: HashMap<Ref, Parts>,
}

impl Paths<'_, '_, '_> {
    fn measure(&self, at: Ref) -> Parts {
        let kind = self.source.kind(at);
        let own = match kind {
            Kind::Question => 2,
            Kind::Land | Kind::Lor => 1,
            _ => 0,
        };
        Parts {
            operators: own + self.operators(at, |_| true),
            open: self.flow(at, kind, false),
            inside: self.flow(at, kind, true),
        }
    }

    fn part(&self, at: Ref) -> Parts {
        self.done.get(&at).copied().unwrap_or(Parts {
            operators: 0,
            open: Flow::EMPTY,
            inside: Flow::EMPTY,
        })
    }

    fn operators(&self, at: Ref, takes: impl Fn(Kind) -> bool) -> usize {
        let children = self.source.children(at);
        children
            .filter(|child| takes(self.source.kind(*child)))
            .map(|child| self.part(child).operators)
            .sum()
    }

    fn fold(&self, at: Ref, inside: bool, takes: impl Fn(Kind) -> bool) -> Flow {
        let children = self.source.children(at);
        children
            .filter(|child| takes(self.source.kind(*child)))
            .map(|child| {
                let part = self.part(child);
                if inside { part.inside } else { part.open }
            })
            .fold(Flow::EMPTY, Flow::then)
    }

    fn flow(&self, at: Ref, kind: Kind, inside: bool) -> Flow {
        let every = |_: Kind| true;
        match kind {
            Kind::Question if !inside => {
                let operators = self.operators(at, every);
                Flow::of(self.fold(at, true, every).count(0) + operators + 2)
            }
            Kind::LiteralReturn if !inside => {
                let operators = self.operators(at, every).max(1);
                Flow::of(self.fold(at, true, every).count(0) + operators)
            }
            Kind::LiteralIf => self.condition(at, inside),
            Kind::LiteralWhile | Kind::LiteralDo | Kind::LiteralFor => {
                let count = self.headed(at, inside, every).count(1);
                Flow::of(count.saturating_add(1 + self.header_operators(at)))
            }
            Kind::LiteralSwitch => self.switch(at, inside),
            Kind::LiteralWhen => {
                let count = self.fold(at, true, every).count(1);
                Flow::of(count.saturating_add(1 + self.operators(at, |kind| kind == Kind::Expr)))
            }
            Kind::LiteralTry => {
                Flow::attempt(self.fold(at, inside, every).count(0).saturating_add(1))
            }
            Kind::LiteralCatch => {
                Flow::plus(self.fold(at, inside, every).count(0).saturating_add(1))
            }
            Kind::LiteralElse => Flow::EMPTY,
            Kind::LiteralDefault => Flow::plus(1).then(self.fold(at, inside, every)),
            _ if is_routine(kind) => Flow::RESTART,
            _ => self.fold(at, inside, every),
        }
    }

    fn headed(&self, at: Ref, inside: bool, takes: impl Fn(Kind) -> bool) -> Flow {
        let mut flow = Flow::EMPTY;
        for child in self.source.children(at) {
            let kind = self.source.kind(child);
            if takes(kind) {
                let part = self.part(child);
                let is_inside = inside || self.covers(at, child);
                flow = flow.then(if is_inside { part.inside } else { part.open });
            }
        }
        flow
    }

    fn is_condition(&self, at: Ref) -> bool {
        let source = self.source;
        is_header(source.kind(at)) || source.is(source.previous(at), Kind::Lparen)
    }

    fn covers(&self, at: Ref, child: Ref) -> bool {
        match self.source.kind(at) {
            Kind::Question | Kind::LiteralReturn | Kind::LiteralDo => true,
            Kind::LiteralWhen => self.source.kind(child) == Kind::Expr,
            Kind::LiteralIf | Kind::LiteralWhile | Kind::LiteralFor | Kind::LiteralSwitch => {
                self.is_condition(child)
            }
            _ => false,
        }
    }

    fn condition(&self, at: Ref, inside: bool) -> Flow {
        let taken = self.headed(at, inside, |kind| kind != Kind::LiteralElse);
        let other = self
            .source
            .child(at, Kind::LiteralElse)
            .map_or(1, |other| self.fold(other, inside, |_| true).count(1));
        let operators = self.header_operators(at);
        Flow::of(taken.count(1).saturating_add(other + operators))
    }

    fn header_operators(&self, at: Ref) -> usize {
        let children = self.source.children(at);
        children
            .filter(|child| self.is_condition(*child))
            .map(|child| self.part(child).operators)
            .sum()
    }

    fn switch(&self, at: Ref, inside: bool) -> Flow {
        let mut cases = 0_usize;
        let mut has_default = false;
        for child in self.source.children(at) {
            if matches!(self.source.kind(child), Kind::CaseGroup | Kind::SwitchRule) {
                cases = cases.saturating_add(self.case(child, inside));
                has_default |= self.source.has(child, Kind::LiteralDefault);
            }
        }
        let cases = cases.max(1) + usize::from(!has_default && cases > 0);
        let chosen = source_header(self.source, at).map(|header| self.part(header));
        let chosen_paths = chosen.and_then(|part| part.inside.fresh);
        let count = chosen_paths.map_or_else(|| cases.max(2), |paths| cases.saturating_add(paths));
        Flow::of(count.saturating_add(chosen.map_or(0, |part| part.operators)))
    }

    fn case(&self, at: Ref, inside: bool) -> usize {
        let source = self.source;
        let labels = if source.kind(at) == Kind::CaseGroup {
            source.count(at, Kind::LiteralCase) + source.count(at, Kind::LiteralDefault)
        } else {
            source.child(at, Kind::LiteralCase).map_or(1, |label| {
                let guarded = source.child(label, Kind::PatternDef);
                let guarded = guarded.and_then(|at| source.child(at, Kind::LiteralWhen));
                let commas = guarded.map_or(0, |when| source.count(when, Kind::Comma));
                commas + source.count(label, Kind::Comma) + 1
                    - source.count(label, Kind::LiteralDefault)
            })
        };
        let count = self.fold(at, inside, |_| true).count(1);
        count.saturating_add(labels - 1)
    }
}

fn source_header(source: &Source<'_, '_>, at: Ref) -> Option<Ref> {
    let open = source.child(at, Kind::Lparen)?;
    source.next(open)
}

const fn is_header(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::ForInit | Kind::ForCondition | Kind::ForIterator | Kind::ForEachClause
    )
}
