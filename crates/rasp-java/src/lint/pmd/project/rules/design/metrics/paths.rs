use std::collections::BTreeMap;

use super::alternatives;
use crate::ast::{BinaryOp, Data, Flags, Id, UnaryOp};
use crate::lint::pmd::types::{ClassId, Ty};
use crate::lint::pmd::typing::{Enums, declared_nodes, is_exhaustive_enum};
use crate::lint::pmd::{File, expressions, tree};

type Point = usize;

pub(crate) struct Switches {
    enums: Enums,
    classes: BTreeMap<ClassId, Id>,
}

impl Switches {
    pub(crate) fn new(file: &File<'_>) -> Self {
        Self {
            enums: Enums::new(file),
            classes: declared_nodes(file),
        }
    }

    fn is_total(&self, file: &File<'_>, switch: Id, selector: Id, cases: &[Id]) -> bool {
        let is_covering = |label: &Id| {
            matches!(
                file.data(*label),
                Data::DefaultCaseLabel | Data::PatternCaseLabel { .. }
            )
        };
        let is_covered = cases.iter().any(|case| {
            matches!(file.data(*case), Data::Case { labels, .. } if labels.iter().any(is_covering))
        });
        is_covered
            || self.is_sealed(file, selector)
            || is_exhaustive_enum(file, &self.enums, switch)
    }

    fn is_sealed(&self, file: &File<'_>, selector: Id) -> bool {
        let types = file.types();
        let ty = types.type_of(tree::strip(file, selector));
        let node = types
            .class_of(ty)
            .and_then(|class| self.classes.get(&class));
        ty == Ty::BOOLEAN || node.is_some_and(|node| tree::explicit(file, *node, Flags::SEALED))
    }
}

#[derive(Debug, Clone, Copy)]
struct Decision {
    end: Point,
    yes: Point,
    no: Point,
}

#[derive(Debug, Clone)]
struct State<'s> {
    breaks: Vec<(&'s str, Point)>,
    continues: Vec<(&'s str, Point)>,
    break_to: Option<Point>,
    continue_to: Option<Point>,
    yield_to: Option<Point>,
    here: Point,
}

struct Walk<'f, 's> {
    file: &'f File<'s>,
    switches: &'f Switches,
    points: Vec<i64>,
}

struct Exits<'s> {
    before: State<'s>,
    break_to: Point,
    continue_to: Point,
}

const RETURN: Point = 0;
const THROW: Point = 1;
const LOOP: Point = 2;

pub(crate) fn paths(file: &File<'_>, switches: &Switches, method: Id) -> i64 {
    let Some(body) = tree::method(file, method).and_then(|method| method.body) else {
        return 1;
    };
    let mut walk = Walk {
        file,
        switches,
        points: vec![0, 0, 0],
    };
    let here = walk.point(1);
    let state = State {
        breaks: Vec::new(),
        continues: Vec::new(),
        break_to: None,
        continue_to: None,
        yield_to: None,
        here,
    };
    let end = walk.visit(body, state).here;
    [end, RETURN, THROW, LOOP]
        .into_iter()
        .fold(0_i64, |sum, point| sum.saturating_add(walk.count(point)))
}

const fn at(point: Point) -> Decision {
    Decision {
        end: point,
        yes: point,
        no: point,
    }
}

impl<'s> Walk<'_, 's> {
    fn point(&mut self, count: i64) -> Point {
        self.points.push(count);
        self.points.len() - 1
    }

    fn count(&self, point: Point) -> i64 {
        self.points.get(point).copied().unwrap_or(0)
    }

    fn copy(&mut self, point: Point) -> Point {
        self.point(self.count(point))
    }

    fn connect(&mut self, from: Point, to: Point) -> Point {
        let count = self.count(from);
        if let Some(slot) = self.points.get_mut(to) {
            *slot = slot.saturating_add(count);
        }
        to
    }

    fn joined(&mut self, left: Point, right: Point) -> Point {
        let right = self.copy(right);
        self.connect(left, right)
    }

    fn fork(&mut self, state: &State<'s>, point: Point) -> State<'s> {
        State {
            here: self.copy(point),
            ..state.clone()
        }
    }

    fn end(&mut self, state: State<'s>, exit: Option<Point>) -> State<'s> {
        if let Some(exit) = exit {
            _ = self.connect(state.here, exit);
        }
        if let Some(here) = self.points.get_mut(state.here) {
            *here = 0;
        }
        state
    }

    fn list(&mut self, ids: &[Id], mut state: State<'s>) -> State<'s> {
        for id in ids {
            state = self.visit(*id, state);
        }
        state
    }

    fn value(&mut self, expr: Id, state: State<'s>, is_result: bool) -> State<'s> {
        let expr = tree::strip(self.file, expr);
        if let Data::SwitchExpression { .. } = self.file.data(expr) {
            return self.switch_expression(expr, state);
        }
        let start = self.copy(state.here);
        let here = self.decide(expr, &state, start, is_result).end;
        State { here, ..state }
    }

    fn condition(&mut self, expr: Id, state: &State<'s>, from: Point) -> Decision {
        let start = self.copy(from);
        self.decide(expr, state, start, true)
    }

    fn decide(&mut self, expr: Id, state: &State<'s>, point: Point, counts: bool) -> Decision {
        let file = self.file;
        match file.data(expr) {
            Data::Lambda { .. } | Data::Class(_) => at(point),
            Data::Parenthesized { expr } => self.decide(*expr, state, point, counts),
            Data::SwitchExpression { .. } => {
                let inner = self.fork(state, point);
                at(self.switch_expression(expr, inner).here)
            }
            Data::Conditional { .. } => self.choice(expr, state, point, counts),
            Data::Unary {
                op: UnaryOp::Not,
                expr,
            } => {
                let inner = self.decide(*expr, state, point, counts);
                Decision {
                    yes: inner.no,
                    no: inner.yes,
                    ..inner
                }
            }
            Data::Binary { .. } => self.operands(expr, state, point, counts),
            _ => self.chain(expr, state, point, counts),
        }
    }

    fn chain(&mut self, expr: Id, state: &State<'s>, mut point: Point, counts: bool) -> Decision {
        let mut links = vec![vec![expr]];
        let mut next = Some(expr);
        while let Some(id) = next {
            let mut children = Vec::new();
            self.file
                .data(id)
                .children(&mut |child| children.push(child));
            next = children.first().copied().filter(|first| {
                matches!(
                    self.file.data(*first),
                    Data::MethodInvocation { .. }
                        | Data::MemberSelect { .. }
                        | Data::ArrayAccess { .. }
                )
            });
            if let Some(link) = links.last_mut() {
                _ = link.remove(0);
            }
            links.push(children);
        }
        for child in links.into_iter().rev().flatten() {
            point = self.decide(child, state, point, counts).end;
        }
        at(point)
    }

    fn choice(&mut self, expr: Id, state: &State<'s>, point: Point, counts: bool) -> Decision {
        let mut thens = Vec::new();
        let mut last = expr;
        let mut point = point;
        while let Data::Conditional {
            condition,
            then,
            otherwise,
        } = self.file.data(last)
        {
            let start = self.copy(point);
            let condition = self.decide(*condition, state, start, true);
            let start = self.copy(condition.yes);
            thens.push(self.decide(*then, state, start, counts));
            point = self.copy(condition.no);
            last = tree::strip(self.file, *otherwise);
        }
        let last = self.decide(last, state, point, counts);
        thens.into_iter().rev().fold(last, |other, then| Decision {
            end: self.joined(then.end, other.end),
            yes: self.joined(then.yes, other.yes),
            no: self.joined(then.no, other.no),
        })
    }

    fn operands(&mut self, expr: Id, state: &State<'s>, point: Point, counts: bool) -> Decision {
        let mut rights = Vec::new();
        let mut first = expr;
        while let Data::Binary { op, left, right } = self.file.data(first) {
            rights.push((*op, *right));
            first = tree::strip(self.file, *left);
        }
        let mut left = self.decide(first, state, point, counts);
        for (op, right) in rights.into_iter().rev() {
            left = match op {
                BinaryOp::And if counts => {
                    let start = self.copy(left.yes);
                    let right = self.decide(right, state, start, counts);
                    Decision {
                        end: self.joined(left.end, right.end),
                        yes: right.yes,
                        no: self.connect(right.no, left.no),
                    }
                }
                BinaryOp::Or if counts => {
                    let start = self.copy(left.no);
                    let right = self.decide(right, state, start, counts);
                    Decision {
                        end: self.joined(left.end, right.end),
                        yes: self.connect(right.yes, left.yes),
                        no: right.no,
                    }
                }
                _ => at(self.decide(right, state, left.end, counts).end),
            };
        }
        left
    }

    fn visit(&mut self, id: Id, state: State<'s>) -> State<'s> {
        let file = self.file;
        match file.data(id) {
            data if data.is_expression() => self.value(id, state, false),
            Data::Block { statements, .. } => self.list(statements, state),
            Data::Return { expr } => {
                let state = match expr {
                    Some(expr) => self.value(*expr, state, true),
                    None => state,
                };
                self.end(state, Some(RETURN))
            }
            Data::Throw { expr } => {
                let state = self.value(*expr, state, true);
                self.end(state, Some(THROW))
            }
            Data::Yield { expr } => {
                let state = self.value(*expr, state, true);
                let exit = state.yield_to;
                self.end(state, exit)
            }
            Data::Break { label } => {
                let exit = target(*label, &state.breaks, state.break_to);
                self.end(state, exit)
            }
            Data::Continue { label } => {
                let exit = target(*label, &state.continues, state.continue_to);
                self.end(state, exit)
            }
            Data::If {
                condition,
                then,
                otherwise,
            } => self.branch(id, (*condition, *then, *otherwise), state),
            Data::Switch { .. } => {
                let (state, exits) = self.enter(id, state, true, false);
                let end = self.switch(id, state);
                self.leave(end, &exits, false)
            }
            Data::ForEach { expr, body, .. } => {
                let state = self.value(*expr, state, false);
                self.repeat(id, Some(*expr), *body, &[], &state)
            }
            Data::While { condition, body } => {
                self.repeat(id, Some(*condition), *body, &[], &state)
            }
            Data::For {
                init,
                condition,
                update,
                body,
            } => {
                let state = self.list(init, state);
                self.repeat(id, *condition, *body, update, &state)
            }
            Data::DoWhile { body, condition } => self.repeat_after(id, *body, *condition, state),
            Data::Variable(variable) if variable.enum_constant => {
                self.constant(variable.init, state)
            }
            data => {
                let mut children = Vec::new();
                data.children(&mut |child| children.push(child));
                self.list(&children, state)
            }
        }
    }

    fn constant(&mut self, init: Option<Id>, state: State<'s>) -> State<'s> {
        let Some(Data::NewClass { args, body, .. }) = init.map(|init| self.file.data(init)) else {
            return state;
        };
        let state = self.list(args, state);
        self.list(body.as_slice(), state)
    }

    fn branch(
        &mut self,
        id: Id,
        (condition, then, otherwise): (Id, Id, Option<Id>),
        state: State<'s>,
    ) -> State<'s> {
        let is_labeled = !self.labels(id).is_empty();
        let (state, exits) = if is_labeled {
            let (state, exits) = self.enter(id, state, false, false);
            (state, Some(exits))
        } else {
            (state, None)
        };
        let then = self.branches((condition, then, otherwise), state);
        match exits {
            Some(exits) => self.leave(then, &exits, false),
            None => then,
        }
    }

    fn branches(
        &mut self,
        (mut condition, mut then, mut otherwise): (Id, Id, Option<Id>),
        mut state: State<'s>,
    ) -> State<'s> {
        let mut earlier = Vec::new();
        loop {
            let decision = self.condition(condition, &state, state.here);
            let start = self.fork(&state, decision.yes);
            let mut end = self.visit(then, start);
            let next = otherwise.map(|otherwise| (otherwise, self.file.data(otherwise)));
            let no = match next {
                Some((
                    _,
                    Data::If {
                        condition: c,
                        then: t,
                        otherwise: o,
                    },
                )) => {
                    (condition, then, otherwise) = (*c, *t, *o);
                    state = self.fork(&state, decision.no);
                    earlier.push(end);
                    continue;
                }
                Some((otherwise, _)) => {
                    let start = self.fork(&state, decision.no);
                    self.visit(otherwise, start).here
                }
                None => decision.no,
            };
            _ = self.connect(no, end.here);
            while let Some(before) = earlier.pop() {
                _ = self.connect(end.here, before.here);
                end = before;
            }
            return end;
        }
    }

    fn labels(&self, statement: Id) -> Vec<&'s str> {
        let mut labels = Vec::new();
        for above in self.file.ancestors(statement) {
            let Data::Labeled { label, .. } = self.file.data(above) else {
                break;
            };
            labels.push(*label);
        }
        labels
    }

    fn enter(
        &mut self,
        id: Id,
        mut state: State<'s>,
        breaks: bool,
        continues: bool,
    ) -> (State<'s>, Exits<'s>) {
        let exits = Exits {
            before: state.clone(),
            break_to: self.point(0),
            continue_to: self.point(0),
        };
        for label in self.labels(id) {
            state.breaks.push((label, exits.break_to));
            if continues {
                state.continues.push((label, exits.continue_to));
            }
        }
        if breaks {
            state.break_to = Some(exits.break_to);
        }
        if continues {
            state.continue_to = Some(exits.continue_to);
        }
        (state, exits)
    }

    fn leave(&mut self, end: State<'s>, exits: &Exits<'s>, continues: bool) -> State<'s> {
        let end = restored(end, exits);
        _ = self.connect(exits.break_to, end.here);
        if continues {
            _ = self.connect(exits.continue_to, end.here);
        }
        end
    }

    fn repeat(
        &mut self,
        id: Id,
        condition: Option<Id>,
        body: Id,
        update: &[Id],
        state: &State<'s>,
    ) -> State<'s> {
        let decision = condition.map_or_else(
            || at(state.here),
            |condition| self.condition(condition, state, state.here),
        );
        let start = self.fork(state, decision.yes);
        let (start, exits) = self.enter(id, start, true, true);
        let end = self.visit(body, start);
        let end = self.list(update, end);
        let end = self.leave(end, &exits, true);
        let is_foreach = matches!(self.file.data(id), Data::ForEach { .. });
        let is_endless = !is_foreach
            && condition
                .is_none_or(|condition| expressions::boolean(self.file, condition) == Some(true));
        if !is_endless {
            _ = self.connect(decision.no, end.here);
        }
        end
    }

    fn repeat_after(&mut self, id: Id, body: Id, condition: Id, state: State<'s>) -> State<'s> {
        let (state, exits) = self.enter(id, state, true, true);
        let end = self.visit(body, state);
        let end = restored(end, &exits);
        let before = self.connect(end.here, exits.continue_to);
        let decision = self.condition(condition, &end, before);
        _ = self.connect(exits.break_to, decision.no);
        _ = self.connect(decision.yes, LOOP);
        State {
            here: decision.no,
            ..end
        }
    }

    fn switch_expression(&mut self, id: Id, mut state: State<'s>) -> State<'s> {
        let before = state.yield_to;
        let exit = self.point(0);
        state.yield_to = Some(exit);
        let mut end = self.switch(id, state);
        _ = self.connect(exit, end.here);
        end.yield_to = before;
        end
    }

    fn switch(&mut self, id: Id, state: State<'s>) -> State<'s> {
        let file = self.file;
        let (Data::Switch { selector, cases } | Data::SwitchExpression { selector, cases }) =
            file.data(id)
        else {
            return state;
        };
        let is_expression = matches!(file.data(id), Data::SwitchExpression { .. });
        let start = self.value(*selector, state, false);
        let count = self.count(start.here);
        let mut current = start.clone();
        current.here = self.point(0);
        for case in cases {
            let Data::Case {
                labels,
                rule,
                statements,
                body,
                ..
            } = file.data(*case)
            else {
                continue;
            };
            let ways = i64::try_from(alternatives(file, labels)).unwrap_or(i64::MAX);
            let branch = self.point(count.wrapping_mul(ways));
            if !rule {
                _ = self.connect(branch, current.here);
                current = self.list(statements, current);
                continue;
            }
            let branch = self.fork(&start, branch);
            let end = match body {
                Some(body) => self.arrow(*body, branch, is_expression),
                None => branch,
            };
            let exit = if is_expression {
                end.yield_to
            } else {
                end.break_to
            };
            drop(self.end(end, exit));
        }
        if !is_expression && !self.switches.is_total(file, id, *selector, cases) {
            _ = self.connect(start.here, current.here);
        }
        current
    }

    fn arrow(&mut self, body: Id, state: State<'s>, is_expression: bool) -> State<'s> {
        match self.file.data(body) {
            Data::ExpressionStatement { expr } => self.value(*expr, state, is_expression),
            data if data.is_expression() => self.value(body, state, is_expression),
            _ => self.visit(body, state),
        }
    }
}

fn target(label: Option<&str>, named: &[(&str, Point)], unnamed: Option<Point>) -> Option<Point> {
    let Some(label) = label else {
        return unnamed;
    };
    let mut named = named.iter().rev();
    named
        .find(|(name, _)| *name == label)
        .map(|(_, point)| *point)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the signature is shared with other callbacks"
)]
fn restored<'s>(end: State<'s>, exits: &Exits<'s>) -> State<'s> {
    State {
        breaks: exits.before.breaks.clone(),
        continues: exits.before.continues.clone(),
        break_to: exits.before.break_to,
        continue_to: exits.before.continue_to,
        ..end
    }
}
