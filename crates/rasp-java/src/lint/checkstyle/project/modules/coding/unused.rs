use crate::arena::Arena;
use std::collections::HashMap;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::{Found, Source};
use super::unwrapped;

pub(super) fn unused_local_variable(options: &mut Options<'_>) -> Check {
    let allows_unnamed = options.flag("allowUnnamedVariables", true);
    let can_be_unnamed = options.java_version("jdkVersion", 22) >= 22;
    Box::new(move |source, found| {
        let mut walk = Walk {
            source,
            allows_unnamed,
            can_be_unnamed,
            types: types(source),
            blocks: Vec::new(),
            scopes: HashMap::new(),
            names: HashMap::new(),
            variables: Arena::default(),
        };
        walk.run(found);
    })
}

enum Step {
    Enter(Ref),
    Leave(Ref),
}

struct Variable<'s> {
    name: &'s str,
    place: Option<Ref>,
    is_used: bool,
}

struct Walk<'a, 'f, 's> {
    source: &'a Source<'f, 's>,
    allows_unnamed: bool,
    can_be_unnamed: bool,
    types: HashMap<&'s str, Vec<Ref>>,
    blocks: Vec<Ref>,
    scopes: HashMap<Ref, Vec<usize>>,
    names: HashMap<&'s str, Vec<usize>>,
    variables: Arena<Variable<'s>>,
}

impl<'s> Walk<'_, '_, 's> {
    fn run(&mut self, found: &mut Found<'_>) {
        let mut steps = vec![Step::Enter(self.source.tree.root())];
        while let Some(step) = steps.pop() {
            match step {
                Step::Leave(at) => self.leave(at, found),
                Step::Enter(at) => {
                    self.enter(at, found);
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

    fn enter(&mut self, at: Ref, found: &mut Found<'_>) {
        match self.source.kind(at) {
            Kind::Slist => self.blocks.push(at),
            Kind::VariableDef => self.declare(at),
            Kind::PatternVariableDef => self.declare_pattern(at),
            Kind::LiteralNew if self.source.has(at, Kind::Objblock) => self.inherit(at, found),
            Kind::Ident if is_use(self.source, at) => self.read(self.source.text(at)),
            _ => {}
        }
    }

    fn leave(&mut self, at: Ref, found: &mut Found<'_>) {
        if self.source.kind(at) == Kind::Slist {
            _ = self.blocks.pop();
        }
        for index in self.scopes.remove(&at).unwrap_or_default() {
            let variable = &self.variables[index];
            if let Some(names) = self.names.get_mut(variable.name)
                && let Some(place) = names.iter().rposition(|other| *other == index)
            {
                _ = names.remove(place);
            }
            if let Some(place) = variable.place.filter(|_| !variable.is_used) {
                let message = format!("Remove the unused variable `{}`", variable.name);
                found.node(self.source, place, message);
            }
        }
    }

    fn add(&mut self, scope: Ref, name: &'s str, place: Option<Ref>) {
        let index = self.variables.len();
        self.variables.push(Variable {
            name,
            place,
            is_used: false,
        });
        self.names.entry(name).or_default().push(index);
        self.scopes.entry(scope).or_default().push(index);
    }

    fn read(&mut self, name: &str) {
        let last = self.names.get(name).and_then(|names| names.last());
        if let Some(index) = last {
            self.variables[*index].is_used = true;
        }
    }

    fn declare(&mut self, at: Ref) {
        let source = self.source;
        let name = source.name(at);
        let Some(owner) = source.parent(at) else {
            return;
        };
        let above = source.parent(owner);
        let place = source.child(at, Kind::Type);
        match source.kind(owner) {
            _ if name == "_" && self.allows_unnamed => {}
            Kind::Slist => self.add(owner, name, place),
            Kind::ForInit | Kind::ForEachClause => {
                if let Some(above) = above {
                    self.add(above, name, place);
                }
            }
            Kind::Objblock if is_class(source, above) => self.add(owner, name, None),
            _ => {}
        }
    }

    fn declare_pattern(&mut self, at: Ref) {
        let (Some(block), name) = (self.blocks.last(), self.source.name(at)) else {
            return;
        };
        if name != "_" && (self.can_be_unnamed || is_simple(self.source, at)) {
            self.add(*block, name, self.source.child(at, Kind::Ident));
        }
    }

    fn inherit(&mut self, creation: Ref, found: &mut Found<'_>) {
        let source = self.source;
        let name = source
            .first(creation)
            .filter(|name| source.kind(*name) == Kind::Ident)
            .filter(|_| source.parent_kind(creation) != Some(Kind::Dot));
        let Some(name) = name else {
            return;
        };
        let types = self.types.get(source.text(name)).cloned();
        let types = types.unwrap_or_default();
        if types.len() > 1 {
            let message = format!("There are many types `{}`", source.text(name));
            found.give_up(source.start(name), message);
        }
        let blocks = types
            .iter()
            .filter_map(|ty| source.child(*ty, Kind::Objblock));
        for field in blocks.flat_map(|block| source.children(block)) {
            let is_field = source.kind(field) == Kind::VariableDef;
            if is_field && !source.has_modifier(field, Kind::LiteralPrivate) {
                self.add(creation, source.name(field), None);
            }
        }
    }
}

fn types<'s>(source: &Source<'_, 's>) -> HashMap<&'s str, Vec<Ref>> {
    let mut types: HashMap<&str, Vec<Ref>> = HashMap::new();
    for at in source.tree.walk() {
        let is_type = matches!(
            source.kind(at),
            Kind::ClassDef | Kind::InterfaceDef | Kind::EnumDef | Kind::RecordDef
        );
        if is_type && source.parent_kind(at) != Some(Kind::Slist) {
            types.entry(source.name(at)).or_default().push(at);
        }
    }
    types
}

fn is_class(source: &Source<'_, '_>, owner: Option<Ref>) -> bool {
    owner.is_some_and(|owner| matches!(source.kind(owner), Kind::ClassDef | Kind::LiteralNew))
}

fn is_simple(source: &Source<'_, '_>, pattern: Ref) -> bool {
    source
        .above(
            pattern,
            &[
                Kind::RecordPatternDef,
                Kind::LiteralCase,
                Kind::LiteralInstanceof,
            ],
        )
        .is_none_or(|above| source.kind(above) == Kind::LiteralInstanceof)
}

fn is_use(source: &Source<'_, '_>, name: Ref) -> bool {
    let Some(owner) = source.parent(name) else {
        return false;
    };
    let is_owner = source.next(name).is_some();
    let last = source.last(owner).map(|last| source.kind(last));
    match source.kind(owner) {
        Kind::Type
        | Kind::VariableDef
        | Kind::PatternVariableDef
        | Kind::LiteralNew
        | Kind::MethodCall => false,
        Kind::Dot => {
            let is_type = matches!(
                last,
                Some(Kind::LiteralClass | Kind::LiteralThis | Kind::LiteralSuper)
            );
            is_owner && !is_type && source.parent_kind(owner) != Some(Kind::LiteralNew)
        }
        Kind::MethodRef => is_owner && last != Some(Kind::LiteralNew),
        Kind::Assign => {
            unwrapped(source, source.first(owner)) != Some(name)
                && !source.is(source.previous(name), Kind::Lparen)
        }
        Kind::Inc | Kind::Dec | Kind::PostInc | Kind::PostDec => is_step_read(source, owner),
        Kind::Bor | Kind::Band => !is_union(source, owner),
        _ => true,
    }
}

fn is_union(source: &Source<'_, '_>, at: Ref) -> bool {
    let above = source.tree.ancestors(at).map(|above| source.kind(above));
    above
        .take_while(|kind| matches!(kind, Kind::Bor | Kind::Band | Kind::Type))
        .any(|kind| kind == Kind::Type)
}

fn is_step_read(source: &Source<'_, '_>, step: Ref) -> bool {
    let Some(owner) = source.parent(step) else {
        return false;
    };
    if source.kind(owner) != Kind::Expr {
        return true;
    }
    let Some(above) = source.parent(owner) else {
        return false;
    };
    match source.kind(above) {
        Kind::Assign | Kind::IndexOp | Kind::LiteralSwitch => true,
        Kind::Elist => source.parent_kind(above) != Some(Kind::ForIterator),
        _ => false,
    }
}
