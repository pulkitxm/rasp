use crate::arena::Arena;
use std::collections::{HashSet, VecDeque};
use std::hash::BuildHasherDefault;
use std::rc::Rc;

use super::call::{Call, Listener, Site};
use super::mirror::{Mirror, Typing};
use super::model::{ClassId, Engine, Fast, HAS_INFER, Map, Param, Shape, Sig, Ty, access, next};
use super::ops::Conversion;
use super::scope::Variable;
use crate::ast::Id;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum BoundKind {
    Upper,
    Eq,
    Lower,
}

const KINDS: [BoundKind; 3] = [BoundKind::Upper, BoundKind::Eq, BoundKind::Lower];

impl BoundKind {
    const fn complement(self) -> Self {
        match self {
            Self::Upper => Self::Lower,
            Self::Eq => Self::Eq,
            Self::Lower => Self::Upper,
        }
    }

    const fn opposed(self) -> &'static [Self] {
        match self {
            Self::Upper => &[Self::Eq, Self::Lower],
            Self::Eq => &KINDS,
            Self::Lower => &[Self::Upper, Self::Eq],
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Mismatch;

pub(super) type Attempt<T> = Result<T, Mismatch>;

#[derive(Debug)]
struct Unknown {
    context: u32,
    base: Ty,
    bound: Ty,
    set: u32,
    constrained: bool,
}

#[derive(Debug, Default)]
struct BoundSet {
    solution: Option<Ty>,
    bounds: [Vec<Ty>; 3],
}

impl BoundSet {
    const fn of(&self, kind: BoundKind) -> &Vec<Ty> {
        let [upper, equal, lower] = &self.bounds;
        match kind {
            BoundKind::Upper => upper,
            BoundKind::Eq => equal,
            BoundKind::Lower => lower,
        }
    }

    const fn of_mut(&mut self, kind: BoundKind) -> &mut Vec<Ty> {
        let [upper, equal, lower] = &mut self.bounds;
        match kind {
            BoundKind::Upper => upper,
            BoundKind::Eq => equal,
            BoundKind::Lower => lower,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Action {
    Check(Ty, BoundKind, Ty),
    Propagate(Ty, BoundKind, Ty),
    PropagateAll(Ty),
    Replace(Ty, Ty),
    Solved(Ty, Ty),
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug, Default)]
pub(super) struct Context {
    listeners: Vec<(u32, Listener, Vec<Ty>)>,
    dependencies: Vec<(Ty, Vec<Ty>)>,
    changed: bool,
    free: Vec<Ty>,
    vars: Vec<Ty>,
    actions: VecDeque<Action>,
    mapping: Vec<(Ty, Ty)>,
    parent: Option<u32>,
    pub unchecked: bool,
}

impl Context {
    pub(super) fn release(&mut self) {
        self.listeners = Vec::new();
        self.actions = VecDeque::new();
    }
}

#[derive(Debug, Clone)]
pub(super) struct Simulation {
    pub node: Id,
    pub name: String,
    pub searched: Ty,
    pub left: Option<Ty>,
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug, Default)]
pub(super) struct Inference {
    pub simulated: Option<Simulation>,
    pub typing: Vec<Typing>,
    pub mirrors: Arena<Mirror>,
    pub sites: Arena<Site>,
    pub contexts: Arena<Context>,
    unknowns: Vec<Unknown>,
    sets: Arena<BoundSet>,
    listeners: u32,
    pub steps: usize,
    pub depth: u32,
    pub nested: u32,
    pub calls: Map<Id, Call>,
    pub functions: Map<Id, Rc<Sig>>,
    pub symbols: Map<Id, Option<Variable>>,
    pub standalone: HashSet<Id, BuildHasherDefault<Fast>>,
    pub settled: HashSet<Id, BuildHasherDefault<Fast>>,
}

const MOST_STEPS: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Eq,
    Lower,
    Upper,
    Captured,
    Recursive,
}

const WAVES: [&[Step]; 4] = [
    &[Step::Eq],
    &[Step::Eq, Step::Lower],
    &[Step::Eq, Step::Lower, Step::Upper, Step::Captured],
    &[
        Step::Eq,
        Step::Lower,
        Step::Recursive,
        Step::Upper,
        Step::Captured,
    ],
];

#[expect(
    variant_size_differences,
    reason = "boxing the large variant would cost an allocation on a hot path"
)]
#[derive(Debug, Clone, Copy)]
enum Walk {
    All { constrained: bool },
    One(Ty),
}

#[derive(Debug, Default)]
struct Vertex {
    data: Vec<Ty>,
    next: Vec<usize>,
    index: Option<usize>,
    low: usize,
    stacked: bool,
    merged: bool,
    marked: bool,
}

#[derive(Debug, Default)]
struct Graph {
    vertices: Arena<Vertex>,
    index: usize,
    stack: Vec<usize>,
}

impl Graph {
    fn leaf(&mut self, ty: Ty) -> usize {
        let known = self.vertices.iter().position(|v| v.data.contains(&ty));
        known.unwrap_or_else(|| {
            self.vertices.push(Vertex {
                data: vec![ty],
                ..Vertex::default()
            });
            self.vertices.len() - 1
        })
    }

    fn edge(&mut self, from: Ty, to: Ty) {
        let (from, to) = (self.leaf(from), self.leaf(to));
        if from != to && !self.vertices[from].next.contains(&to) {
            self.vertices[from].next.push(to);
        }
    }

    fn connect(&mut self, at: usize) {
        let vertex = &mut self.vertices[at];
        vertex.index = Some(self.index);
        vertex.low = self.index;
        vertex.stacked = true;
        self.index += 1;
        self.stack.push(at);
        for to in self.vertices[at].next.clone() {
            match self.vertices[to].index {
                None => {
                    self.connect(to);
                    self.vertices[at].low = self.vertices[at].low.min(self.vertices[to].low);
                }
                Some(index) if self.vertices[to].stacked => {
                    self.vertices[at].low = self.vertices[at].low.min(index);
                }
                Some(_) => {}
            }
        }
        if Some(self.vertices[at].low) == self.vertices[at].index {
            while let Some(top) = self.stack.pop() {
                self.vertices[top].stacked = false;
                if top == at {
                    break;
                }
                self.absorb(at, top);
            }
        }
    }

    fn absorb(&mut self, at: usize, other: usize) {
        let absorbed = std::mem::take(&mut self.vertices[other]);
        self.vertices[at].data.extend(absorbed.data);
        for to in absorbed.next {
            if !self.vertices[at].next.contains(&to) {
                self.vertices[at].next.push(to);
            }
        }
        for vertex in &mut self.vertices {
            vertex.next.retain(|to| *to != other);
        }
        self.vertices[at].next.retain(|to| *to != at);
        self.vertices[other].merged = true;
        self.vertices[other].index = Some(0);
    }

    fn sort(&mut self, at: usize, sorted: &mut Vec<Vec<Ty>>) {
        if self.vertices[at].marked {
            return;
        }
        for to in self.vertices[at].next.clone() {
            self.sort(to, sorted);
        }
        self.vertices[at].marked = true;
        sorted.push(self.vertices[at].data.clone());
    }
}

impl Engine<'_, '_> {
    fn unknown(&self, ty: Ty) -> Option<&Unknown> {
        match self.shape(ty) {
            Shape::Infer(id) => self.inference.unknowns.get(*id as usize),
            _ => None,
        }
    }

    fn set_of(&self, ty: Ty) -> Option<u32> {
        self.unknown(ty).map(|unknown| unknown.set)
    }

    fn is_equivalent(&self, var: Ty, ty: Ty) -> bool {
        var == ty || self.is_infer(ty) && self.set_of(var) == self.set_of(ty)
    }

    pub(super) fn solution(&self, var: Ty) -> Option<Ty> {
        let set = self.set_of(var)?;
        self.inference.sets.find(set as usize)?.solution
    }

    pub(super) fn bounds(&self, var: Ty, kind: BoundKind) -> Vec<Ty> {
        let set = self
            .set_of(var)
            .and_then(|set| self.inference.sets.find(set as usize));
        set.map_or_else(Vec::new, |set| set.of(kind).clone())
    }

    fn is_captured_unknown(&self, var: Ty) -> bool {
        self.unknown(var)
            .is_some_and(|unknown| self.captured(unknown.base).is_some())
    }

    pub(super) fn add_bound(&mut self, var: Ty, kind: BoundKind, bound: Ty) {
        self.bound(var, kind, bound, false);
    }

    fn bound(&mut self, var: Ty, kind: BoundKind, bound: Ty, primary: bool) {
        if self.is_equivalent(var, bound) || kind == BoundKind::Lower && bound == Ty::NULL {
            return;
        }
        let known = self.bounds(var, kind);
        if self.contains(&known, bound) {
            return;
        }
        let Some(&Unknown { set, context, .. }) = self.unknown(var) else {
            return;
        };
        if let Some(set) = self.inference.sets.find_mut(set as usize) {
            set.of_mut(kind).push(bound);
        }
        if let Shape::Infer(id) = *self.shape(var)
            && let Some(unknown) = self.inference.unknowns.get_mut(id as usize)
            && !primary
        {
            unknown.constrained = true;
        }
        if kind != BoundKind::Upper || bound != Ty::OBJECT {
            let context = self.root_of(context);
            let actions = &mut self.context_mut(context).actions;
            actions.push_back(Action::Check(var, kind, bound));
            actions.push_back(Action::Propagate(var, kind, bound));
        }
    }

    pub(super) fn context(&self, context: u32) -> &Context {
        &self.inference.contexts[context as usize]
    }

    pub(super) fn context_mut(&mut self, context: u32) -> &mut Context {
        &mut self.inference.contexts[context as usize]
    }

    fn root_of(&self, context: u32) -> u32 {
        let mut context = context;
        while let Some(parent) = self.context(context).parent {
            context = parent;
        }
        context
    }

    pub(super) fn empty_context(&mut self) -> u32 {
        if self.inference.contexts.is_empty() {
            self.inference.contexts.push(Context::default());
        }
        0
    }

    pub(super) fn new_context(&mut self, params: &[Param], with_bounds: bool) -> u32 {
        _ = self.empty_context();
        let context = next(self.inference.contexts.len());
        self.inference.contexts.push(Context::default());
        for param in params {
            _ = self.add_unknown(context, *param);
        }
        if with_bounds {
            self.add_primary_bounds(context);
        }
        context
    }

    pub(super) fn add_primary_bounds(&mut self, context: u32) {
        for var in self.context(context).vars.clone() {
            self.add_primary_bound(context, var);
        }
    }

    fn add_unknown(&mut self, context: u32, param: Param) -> Ty {
        let id = next(self.inference.unknowns.len());
        let set = next(self.inference.sets.len());
        self.inference.sets.push(BoundSet::default());
        self.inference.unknowns.push(Unknown {
            context,
            base: param.var,
            bound: param.bound,
            set,
            constrained: false,
        });
        let var = self.intern(Shape::Infer(id));
        let context = self.context_mut(context);
        context.free.push(var);
        context.vars.push(var);
        context.mapping.retain(|(from, _)| *from != param.var);
        context.mapping.push((param.var, var));
        var
    }

    fn add_primary_bound(&mut self, context: u32, var: Ty) {
        let Some(bound) = self.unknown(var).map(|unknown| unknown.bound) else {
            return;
        };
        let parts = match self.shape(bound) {
            Shape::Inter { parts, .. } => parts.to_vec(),
            _ => vec![bound],
        };
        for part in parts {
            let part = self.opened(context, part);
            self.bound(var, BoundKind::Upper, part, true);
        }
    }

    pub(super) fn add_captured(&mut self, context: u32, captured: Ty) {
        let bound = self
            .var_of(captured)
            .map_or(Ty::OBJECT, |var| self.upper_bound(var));
        let param = Param {
            var: captured,
            bound,
        };
        let var = self.add_unknown(context, param);
        self.add_primary_bound(context, var);
        for other in self.context(context).vars.clone() {
            self.replace_bounds(other, &mut |engine, ty| engine.opened(context, ty));
        }
    }

    pub(super) fn opened(&mut self, context: u32, ty: Ty) -> Ty {
        let mapping = self.context(context).mapping.clone();
        self.subst(ty, &mapping)
    }

    pub(super) fn opened_sig(&mut self, context: u32, sig: &Rc<Sig>) -> Rc<Sig> {
        let mapping = self.context(context).mapping.clone();
        self.subst_sig(sig, &mapping)
    }

    pub(super) fn is_ground(&mut self, context: u32, ty: Ty) -> bool {
        self.flags(ty) & HAS_INFER == 0 || {
            let free = self.context(context).free.clone();
            !self.mentions(ty, &free)
        }
    }

    pub(super) fn is_empty_context(&self, context: u32) -> bool {
        self.context(context).vars.is_empty()
    }

    pub(super) fn free_in(&mut self, context: u32, types: &[Ty]) -> Vec<Ty> {
        if types.iter().all(|ty| self.flags(*ty) & HAS_INFER == 0) {
            return Vec::new();
        }
        let mut free = self.context(context).free.clone();
        free.retain(|var| types.iter().any(|ty| self.mentions(*ty, &[*var])));
        free
    }

    pub(super) fn free_in_sig(&mut self, context: u32, sig: &Sig) -> Vec<Ty> {
        let mut types = vec![sig.ret];
        types.extend(sig.params.iter());
        types.extend(sig.thrown.iter());
        self.free_in(context, &types)
    }

    fn map_unknowns(&mut self, ty: Ty, change: &mut dyn FnMut(&mut Self, Ty) -> Ty) -> Ty {
        self.map_vars(ty, HAS_INFER, &mut |engine, var| {
            if engine.is_infer(var) {
                change(engine, var)
            } else {
                var
            }
        })
    }

    pub(super) fn ground(&mut self, ty: Ty) -> Ty {
        self.map_unknowns(ty, &mut |engine, var| engine.solution(var).unwrap_or(var))
    }

    pub(super) fn ground_or(&mut self, ty: Ty, fallback: Ty) -> Ty {
        self.map_unknowns(ty, &mut |engine, var| {
            engine.solution(var).unwrap_or(fallback)
        })
    }

    fn map_sig(&mut self, sig: &Rc<Sig>, change: &mut dyn FnMut(&mut Self, Ty) -> Ty) -> Rc<Sig> {
        Rc::new(Sig {
            params: sig.params.iter().map(|ty| change(self, *ty)).collect(),
            ret: change(self, sig.ret),
            thrown: sig.thrown.iter().map(|ty| change(self, *ty)).collect(),
            vars: Rc::clone(&sig.vars),
            adapted: Some(Self::adapted(sig)),
            ..**sig
        })
    }

    pub(super) fn ground_sig(&mut self, sig: &Rc<Sig>) -> Rc<Sig> {
        self.map_sig(sig, &mut |engine, ty| engine.ground(ty))
    }

    pub(super) fn final_sig(&mut self, sig: &Rc<Sig>) -> Rc<Sig> {
        self.map_sig(sig, &mut |engine, ty| engine.ground_or(ty, Ty::ERROR))
    }

    pub(super) fn copy_context(&mut self, context: u32) -> u32 {
        let from = self.context(context);
        let copy = Context {
            free: from.free.clone(),
            vars: from.vars.clone(),
            actions: from.actions.clone(),
            dependencies: from.dependencies.clone(),
            mapping: from.mapping.clone(),
            ..Context::default()
        };
        let id = next(self.inference.contexts.len());
        self.inference.contexts.push(copy);
        id
    }

    pub(super) fn move_context(&mut self, from: u32, to: u32) {
        let moved = std::mem::take(self.context_mut(from));
        let target = self.context_mut(to);
        target.changed |= !moved.dependencies.is_empty()
            || moved.free.iter().any(|var| !target.free.contains(var));
        for var in &moved.vars {
            if !target.vars.contains(var) {
                target.vars.push(*var);
            }
        }
        for var in &moved.free {
            if !target.free.contains(var) {
                target.free.push(*var);
            }
        }
        target.actions.extend(moved.actions.iter());
        target.listeners.extend(moved.listeners.iter().cloned());
        for (var, on) in &moved.dependencies {
            merge(&mut target.dependencies, *var, on);
        }
        for var in &moved.free {
            target.actions.push_back(Action::PropagateAll(*var));
        }
        *self.context_mut(from) = Context {
            parent: Some(to),
            ..moved
        };
    }

    pub(super) fn depend(&mut self, context: u32, from: &[Ty], on: &[Ty]) {
        let mut on = on.to_vec();
        on.retain(|var| !from.contains(var));
        if on.is_empty() {
            return;
        }
        for var in from {
            merge(&mut self.context_mut(context).dependencies, *var, &on);
        }
    }

    pub(super) fn listen(&mut self, context: u32, types: &[Ty], listener: Listener) -> Attempt<()> {
        let free = self.free_in(context, types);
        self.listen_free(context, free, listener)
    }

    pub(super) fn listen_free(
        &mut self,
        context: u32,
        free: Vec<Ty>,
        listener: Listener,
    ) -> Attempt<()> {
        if free.is_empty() {
            return self.notify(context, listener);
        }
        let id = self.inference.listeners;
        self.inference.listeners += 1;
        self.context_mut(context)
            .listeners
            .push((id, listener, free));
        Ok(())
    }

    #[expect(
        clippy::let_underscore_must_use,
        reason = "only the effect of the call matters here"
    )]
    pub(super) fn call_listeners(&mut self, context: u32) {
        let from = self.context(context);
        if from.listeners.is_empty() {
            return;
        }
        let is_solved = |var: &Ty| from.vars.contains(var) && !from.free.contains(var);
        let ready: Vec<(u32, Listener)> = from
            .listeners
            .iter()
            .filter(|(_, _, vars)| vars.iter().all(is_solved))
            .map(|(id, listener, _)| (*id, listener.clone()))
            .collect();
        for (id, listener) in ready {
            let _ = self.notify(context, listener);
            let listeners = &mut self.context_mut(context).listeners;
            listeners.retain(|(other, ..)| *other != id);
        }
    }

    pub(super) fn count_step(&mut self) -> Attempt<()> {
        self.inference.steps += 1;
        if self.inference.steps > MOST_STEPS + self.file.ast.len() {
            return Err(Mismatch);
        }
        Ok(())
    }

    pub(super) fn incorporate(&mut self, context: u32) -> Attempt<()> {
        while let Some(action) = self.context_mut(context).actions.pop_front() {
            self.count_step()?;
            match action {
                Action::Check(var, kind, bound) if self.solution(var).is_none() => {
                    self.check_bound(context, var, kind, bound)?;
                }
                Action::Propagate(var, kind, bound) if self.solution(var).is_none() => {
                    self.propagate(var, kind, bound);
                }
                Action::PropagateAll(var) if self.solution(var).is_none() => {
                    for kind in KINDS {
                        for bound in self.bounds(var, kind) {
                            self.propagate(var, kind, bound);
                        }
                    }
                }
                Action::Replace(var, with) => self.replace(context, var, with)?,
                Action::Solved(var, with) => {
                    let mut free = self.context(context).free.clone();
                    free.retain(|var| self.solution(*var).is_none());
                    self.context_mut(context).free = free;
                    self.replace(context, var, with)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn replace(&mut self, context: u32, var: Ty, with: Ty) -> Attempt<()> {
        for other in self.context(context).free.clone() {
            self.replace_bounds(other, &mut |engine, ty| {
                engine.map_unknowns(ty, &mut |engine, ty| {
                    if engine.is_equivalent(var, ty) {
                        with
                    } else {
                        ty
                    }
                })
            });
        }
        self.check_bound(context, var, BoundKind::Eq, with)
    }

    fn replace_bounds(&mut self, var: Ty, change: &mut dyn FnMut(&mut Self, Ty) -> Ty) {
        for kind in KINDS {
            let bounds = self.bounds(var, kind);
            let mapped: Vec<Ty> = bounds.iter().map(|bound| change(self, *bound)).collect();
            if mapped == bounds {
                continue;
            }
            let Some(set) = self.set_of(var).map(|set| set as usize) else {
                return;
            };
            self.inference.sets[set].of_mut(kind).clear();
            for (old, new) in bounds.iter().zip(mapped) {
                if *old != new && !self.contains(&bounds, new) {
                    self.add_bound(var, kind, new);
                    continue;
                }
                let known = self.bounds(var, kind);
                if !self.contains(&known, new) {
                    self.inference.sets[set].of_mut(kind).push(new);
                }
            }
        }
        let Some((base, (captured, wild))) = self
            .unknown(var)
            .and_then(|unknown| Some((unknown.base, self.captured(unknown.base)?)))
        else {
            return;
        };
        let (lower, upper) = (self.lower_bound(captured), self.upper_bound(captured));
        let (wild_now, lower_now) = (change(self, wild), change(self, lower));
        let upper_now = change(self, upper);
        if (wild_now, lower_now, upper_now) == (wild, lower, upper) {
            return;
        }
        let renewed = self.fresh_capture(wild_now, lower_now, upper_now);
        if let Shape::Infer(id) = *self.shape(var)
            && let Some(unknown) = self.inference.unknowns.get_mut(id as usize)
            && unknown.base == base
        {
            unknown.base = renewed;
        }
    }

    fn check_bound(&mut self, context: u32, var: Ty, kind: BoundKind, bound: Ty) -> Attempt<()> {
        for other_kind in kind.opposed() {
            for other in self.bounds(var, *other_kind) {
                let fits = match kind.cmp(other_kind) {
                    std::cmp::Ordering::Greater => self.fits(context, bound, other),
                    std::cmp::Ordering::Less => self.fits(context, other, bound),
                    std::cmp::Ordering::Equal => {
                        self.is_same(bound, other, false)
                            || bound.is_special()
                            || other.is_special()
                    }
                };
                if !fits {
                    return Err(Mismatch);
                }
            }
        }
        if kind != BoundKind::Upper || !self.is_class_bound(bound) {
            return Ok(());
        }
        for other in self.bounds(var, BoundKind::Upper) {
            if other != bound
                && self.is_class_bound(other)
                && self.convert_pure(bound, other).never()
                && self.convert_pure(other, bound).never()
            {
                return Err(Mismatch);
            }
        }
        Ok(())
    }

    fn fits(&mut self, context: u32, t: Ty, s: Ty) -> bool {
        let conversion = self.convert(t, s);
        if conversion == Conversion::Unchecked {
            self.context_mut(context).unchecked = true;
        }
        conversion.somehow()
    }

    fn is_class_bound(&self, ty: Ty) -> bool {
        self.component(ty).is_some()
            || self
                .class_of(ty)
                .is_some_and(|class| !self.has(class, access::INTERFACE))
    }

    fn propagate(&mut self, var: Ty, kind: BoundKind, bound: Ty) {
        for other in self.bounds(var, kind.complement()) {
            if self.is_infer(other) {
                let bound = self.ground(bound);
                self.add_bound(other, kind, bound);
            }
        }
        if !self.is_infer(bound) {
            return;
        }
        if kind == BoundKind::Eq {
            self.adopt(bound, var);
            return;
        }
        self.add_bound(bound, kind.complement(), var);
        for other in self.bounds(bound, kind) {
            self.add_bound(var, kind, other);
        }
    }

    fn adopt(&mut self, into: Ty, var: Ty) {
        if self.is_equivalent(into, var) {
            return;
        }
        for kind in KINDS {
            for bound in self.bounds(var, kind) {
                self.add_bound(into, kind, bound);
            }
        }
        let Some(&Unknown { set, context, .. }) = self.unknown(into) else {
            return;
        };
        let Shape::Infer(id) = *self.shape(var) else {
            return;
        };
        let Some(merged) = self.inference.unknowns.get_mut(id as usize) else {
            return;
        };
        merged.set = set;
        let base = merged.base;
        let context = self.root_of(context);
        let context = self.context_mut(context);
        context.mapping.retain(|(from, _)| *from != base);
        context.mapping.push((base, into));
        context.actions.push_front(Action::Replace(var, into));
    }

    pub(super) fn solve(&mut self, context: u32, constrained: bool) -> Attempt<bool> {
        self.solve_by(context, Walk::All { constrained })?;
        Ok(self.context(context).free.is_empty())
    }

    pub(super) fn solve_one(&mut self, context: u32, var: Ty) -> Attempt<()> {
        self.solve_by(context, Walk::One(var))
    }

    fn solve_by(&mut self, context: u32, walk: Walk) -> Attempt<()> {
        loop {
            let batches = match walk {
                Walk::One(var) => vec![vec![var]],
                Walk::All { constrained } => self.batches(context, constrained),
            };
            self.context_mut(context).changed = false;
            self.incorporate(context)?;
            if self.solve_batches(context, &batches)? {
                return Ok(());
            }
        }
    }

    fn solve_batches(&mut self, context: u32, batches: &[Vec<Ty>]) -> Attempt<bool> {
        for batch in batches {
            let mut progress = true;
            while progress {
                let free = &self.context(context).free;
                if !batch.iter().any(|var| free.contains(var)) {
                    break;
                }
                self.count_step()?;
                if std::mem::take(&mut self.context_mut(context).changed) {
                    return Ok(false);
                }
                progress = false;
                for wave in WAVES {
                    if self.solve_wave(context, batch, wave)? {
                        self.incorporate(context)?;
                        progress = true;
                        self.call_listeners(context);
                        break;
                    }
                }
            }
        }
        Ok(true)
    }

    fn solve_wave(&mut self, context: u32, batch: &[Ty], wave: &[Step]) -> Attempt<bool> {
        let mut found = Vec::new();
        for var in batch {
            if !self.context(context).free.contains(var) {
                continue;
            }
            for step in wave {
                if let Some(solution) = self.reduce(context, *var, *step)? {
                    found.push((*var, solution));
                    break;
                }
            }
        }
        for (var, solution) in &found {
            if let Some(set) = self.set_of(*var) {
                self.inference.sets[set as usize].solution = Some(*solution);
            }
            let root = self.root_of(context);
            let actions = &mut self.context_mut(root).actions;
            actions.push_front(Action::Solved(*var, *solution));
        }
        Ok(!found.is_empty())
    }

    fn proper_bounds(&mut self, context: u32, var: Ty, kind: BoundKind) -> Vec<Ty> {
        let mut bounds = self.bounds(var, kind);
        bounds.retain(|bound| *bound != Ty::NULL && self.is_ground(context, *bound));
        bounds
    }

    fn reduce(&mut self, context: u32, var: Ty, step: Step) -> Attempt<Option<Ty>> {
        let captured = self.is_captured_unknown(var);
        let kind = match step {
            Step::Eq => BoundKind::Eq,
            Step::Lower => BoundKind::Lower,
            _ => BoundKind::Upper,
        };
        if step == Step::Recursive {
            let bounds = self.bounds(var, kind);
            if self.free_in(context, &bounds) != [var] {
                return Ok(None);
            }
            let erased: Vec<Ty> = bounds.iter().map(|bound| self.erasure(*bound)).collect();
            return self.glb(&erased).ok_or(Mismatch).map(Some);
        }
        if step == Step::Captured {
            return self.reduce_captured(context, var);
        }
        if captured {
            return Ok(None);
        }
        let bounds = self.proper_bounds(context, var, kind);
        if bounds.is_empty() {
            return Ok(None);
        }
        Ok(Some(match step {
            Step::Eq => match bounds.as_slice() {
                [only] => *only,
                [a, b] if *a == Ty::UNKNOWN => *b,
                [a, b] if *b == Ty::UNKNOWN => *a,
                _ => Ty::ERROR,
            },
            Step::Lower => self.lub(&bounds),
            _ => self.glb(&bounds).ok_or(Mismatch)?,
        }))
    }

    fn reduce_captured(&mut self, context: u32, var: Ty) -> Attempt<Option<Ty>> {
        let base = self
            .unknown(var)
            .and_then(|unknown| self.captured(unknown.base));
        let Some((_, wild)) = base else {
            return Ok(None);
        };
        let (lower, upper) = (
            self.bounds(var, BoundKind::Lower),
            self.bounds(var, BoundKind::Upper),
        );
        let all = lower.iter().chain(&upper);
        if !all.copied().all(|bound| self.is_ground(context, bound)) {
            return Ok(None);
        }
        let upper = self.proper_bounds(context, var, BoundKind::Upper);
        let lower = self.proper_bounds(context, var, BoundKind::Lower);
        let upper = if upper.is_empty() {
            Ty::OBJECT
        } else {
            self.glb(&upper).ok_or(Mismatch)?
        };
        let lower = if lower.is_empty() {
            Ty::NULL
        } else {
            self.lub(&lower)
        };
        Ok(Some(self.fresh_capture(wild, lower, upper)))
    }

    fn is_constrained(&self, var: Ty) -> bool {
        self.unknown(var).is_some_and(|unknown| unknown.constrained)
    }

    fn batches(&mut self, context: u32, constrained: bool) -> Vec<Vec<Ty>> {
        let free = self.context(context).free.clone();
        if let [only] = free.as_slice() {
            if constrained && !self.is_constrained(*only) {
                return Vec::new();
            }
            return vec![free];
        }
        let mut graph = Graph::default();
        for var in &free {
            if constrained && !self.is_constrained(*var) {
                continue;
            }
            _ = graph.leaf(*var);
            let bounds: Vec<Ty> = KINDS
                .iter()
                .flat_map(|kind| self.bounds(*var, *kind))
                .collect();
            for on in self.free_in(context, &bounds) {
                graph.edge(*var, on);
            }
        }
        for (var, on) in &self.context(context).dependencies {
            for on in on {
                graph.edge(*var, *on);
            }
        }
        for at in 0..graph.vertices.len() {
            if graph.vertices[at].index.is_none() {
                graph.connect(at);
            }
        }
        let alive = graph
            .vertices
            .iter()
            .filter(|vertex| !vertex.merged)
            .count();
        if alive == 1 {
            return vec![free];
        }
        let mut sorted = Vec::new();
        for at in 0..graph.vertices.len() {
            if !graph.vertices[at].merged {
                graph.sort(at, &mut sorted);
            }
        }
        sorted
    }

    pub(super) fn subtype_parameterization(&mut self, class: ClassId, superclass: Ty) -> Ty {
        if !self.is_generic(class) {
            return self.type_of(class, false);
        }
        if self
            .class_shape(superclass)
            .is_some_and(|class| class.erased)
        {
            return self.type_of(class, true);
        }
        let params = self.class_params(class);
        let context = self.new_context(&params, true);
        let own = self.declaration(class);
        let own = self.opened(context, own);
        if self.convert(own, superclass).by_subtyping() && self.solve(context, true).is_ok() {
            return self.ground_or(own, Ty::ANY);
        }
        let errors = vec![Ty::ERROR; params.len()];
        self.parameterise(class, &errors)
    }

    pub(super) fn class_params(&mut self, class: ClassId) -> Vec<Param> {
        let vars = self.class_vars(class);
        let params = vars.iter().map(|var| Param {
            var: self.vars[var.at()].ty,
            bound: self.upper_bound(*var),
        });
        params.collect()
    }
}

fn merge(dependencies: &mut Vec<(Ty, Vec<Ty>)>, var: Ty, on: &[Ty]) {
    if let Some((_, known)) = dependencies.iter_mut().find(|(known, _)| *known == var) {
        for var in on {
            if !known.contains(var) {
                known.push(*var);
            }
        }
    } else {
        dependencies.push((var, on.to_vec()));
    }
}
