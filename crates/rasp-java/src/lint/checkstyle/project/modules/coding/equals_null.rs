use std::collections::HashMap;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::unwrapped;

pub(super) fn equals_avoid_null(options: &mut Options<'_>) -> Check {
    let ignores_case = options.flag("ignoreEqualsIgnoreCase", false);
    Box::new(move |source, found| {
        let (scopes, calls) = Scopes::new(source, !ignores_case);
        for (scope, call) in calls {
            if scopes.calls_text(source, scope, call) {
                found.node(source, call, "Call `equals` on the literal text");
            }
        }
    })
}

struct Variable {
    at: Ref,
    is_text: bool,
}

struct Scope<'s> {
    above: Option<usize>,
    is_type: bool,
    name: Option<&'s str>,
    variables: HashMap<&'s str, Variable>,
}

struct Scopes<'s>(Vec<Scope<'s>>);

impl<'s> Scopes<'s> {
    fn new(source: &Source<'_, 's>, any_case: bool) -> (Self, Vec<(usize, Ref)>) {
        let mut scopes = Self(Vec::new());
        let mut calls = Vec::new();
        let mut open = vec![(source.tree.root(), None)];
        while let Some((at, above)) = open.pop() {
            let scope = scopes.enter(source, at, above);
            scopes.declare(source, at, scope);
            if source.kind(at) == Kind::MethodCall && compares(source, at, any_case) {
                calls.push((scope, at));
            }
            let first = open.len();
            open.extend(source.children(at).map(|child| (child, Some(scope))));
            if let Some(added) = open.get_mut(first..) {
                added.reverse();
            }
        }
        (scopes, calls)
    }

    fn enter(&mut self, source: &Source<'_, 's>, at: Ref, above: Option<usize>) -> usize {
        let kind = source.kind(at);
        let is_type = is_type(kind);
        let is_scope = match kind {
            Kind::LiteralNew => source.has(at, Kind::Objblock),
            Kind::Slist => source.parent_kind(at) != Some(Kind::CaseGroup),
            _ => is_type || opens(kind),
        };
        if let Some(above) = above.filter(|_| !is_scope) {
            return above;
        }
        let is_named = matches!(kind, Kind::ClassDef | Kind::EnumDef | Kind::RecordDef);
        self.0.push(Scope {
            above,
            is_type,
            name: is_named.then(|| source.name(at)),
            variables: HashMap::new(),
        });
        self.0.len() - 1
    }

    fn declare(&mut self, source: &Source<'_, 's>, at: Ref, scope: usize) {
        let declares = matches!(
            source.kind(at),
            Kind::VariableDef
                | Kind::ParameterDef
                | Kind::PatternVariableDef
                | Kind::RecordComponentDef
        );
        let ty = source.child(at, Kind::Type).filter(|_| declares);
        let name = source.child(at, Kind::Ident);
        if let (Some(ty), Some(name)) = (ty, name) {
            let first = source.first(ty);
            let is_text = first.is_some_and(|ty| source.text(ty) == "String");
            let variable = Variable { at: name, is_text };
            if let Some(scope) = self.0.get_mut(scope) {
                _ = scope.variables.insert(source.text(name), variable);
            }
        }
    }

    fn above(&self, scope: usize) -> impl Iterator<Item = &Scope<'s>> {
        std::iter::successors(self.0.get(scope), |scope| {
            scope.above.and_then(|above| self.0.get(above))
        })
    }

    fn calls_text(&self, source: &Source<'_, 's>, scope: usize, call: Ref) -> bool {
        let Some(on) = source.first(call).and_then(|dot| source.first(dot)) else {
            return false;
        };
        if source.kind(on) == Kind::Ident {
            return self.is_text(source, scope, on);
        }
        let (Some(owner), Some(name)) = (source.first(on), source.last(on)) else {
            return false;
        };
        let mut types = self.above(scope).filter(|scope| scope.name.is_some());
        let owner = match source.kind(owner) {
            Kind::LiteralThis => types.next(),
            Kind::Ident => types.find(|scope| scope.name == Some(source.text(owner))),
            _ => None,
        };
        source.kind(on) == Kind::Dot
            && owner
                .and_then(|owner| owner.variables.get(source.text(name)))
                .is_some_and(|variable| variable.is_text)
    }

    fn is_text(&self, source: &Source<'_, 's>, scope: usize, name: Ref) -> bool {
        let at = source.start(name);
        self.above(scope)
            .find_map(|scope| {
                let variable = scope.variables.get(source.text(name))?;
                let is_known = scope.is_type || source.start(variable.at) < at;
                is_known.then_some(variable.is_text)
            })
            .unwrap_or(false)
    }
}

const fn is_type(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::ClassDef | Kind::InterfaceDef | Kind::EnumDef | Kind::RecordDef | Kind::AnnotationDef
    )
}

const fn opens(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::MethodDef
            | Kind::CtorDef
            | Kind::CompactCtorDef
            | Kind::EnumConstantDef
            | Kind::Lambda
            | Kind::LiteralFor
            | Kind::LiteralSwitch
            | Kind::LiteralTry
            | Kind::LiteralCatch
    )
}

fn compares(source: &Source<'_, '_>, call: Ref, any_case: bool) -> bool {
    let name = source
        .child(call, Kind::Dot)
        .and_then(|dot| source.last(dot))
        .map(|name| source.text(name));
    let is_compared = match name {
        Some("equals") => true,
        Some("equalsIgnoreCase") => any_case,
        _ => false,
    };
    is_compared && passes_text(source, call)
}

fn passes_text(source: &Source<'_, '_>, call: Ref) -> bool {
    let Some(values) = source.child(call, Kind::Elist) else {
        return false;
    };
    let value = source
        .first(values)
        .filter(|_| source.count(values, Kind::Expr) == 1);
    let Some(value) = unwrapped(source, value.and_then(|value| source.first(value))) else {
        return false;
    };
    if source.kind(value) != Kind::Assign {
        return is_text(source, value);
    }
    let assigned = source.first(value).and_then(|name| source.next(name));
    assigned.is_some_and(|value| is_text(source, value))
}

fn is_text(source: &Source<'_, '_>, value: Ref) -> bool {
    let is_literal = |at: Ref| {
        matches!(
            source.kind(at),
            Kind::StringLiteral | Kind::TextBlockLiteralBegin
        )
    };
    is_literal(value)
        || (source.kind(value) == Kind::Plus
            && source
                .children(value)
                .any(|part| is_literal(part) || source.kind(part) == Kind::Ident))
}
