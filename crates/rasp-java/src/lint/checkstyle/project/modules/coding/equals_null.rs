use std::collections::HashMap;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::{Found, Source};
use super::unwrapped;

struct Scope<'s> {
    owner: Ref,
    class: Option<&'s str>,
    strings: HashMap<&'s str, bool>,
}

pub(super) fn equals_avoid_null(options: &mut Options<'_>) -> Check {
    let skips_ignoring_case = options.flag("ignoreEqualsIgnoreCase", false);
    Box::new(move |source, found| {
        let mut scopes: Vec<Scope<'_>> = Vec::new();
        let mut next = Some(source.tree.root());
        while let Some(at) = next {
            enter(source, at, &mut scopes);
            if source.kind(at) == Kind::MethodCall {
                check(source, at, &scopes, skips_ignoring_case, found);
            }
            next = source.first(at).or_else(|| {
                let mut done = at;
                loop {
                    drop(scopes.pop_if(|scope| scope.owner == done));
                    if let Some(sibling) = source.next(done) {
                        break Some(sibling);
                    }
                    done = source.parent(done)?;
                }
            });
        }
    })
}

fn enter<'s>(source: &Source<'_, 's>, at: Ref, scopes: &mut Vec<Scope<'s>>) {
    let opens = match source.kind(at) {
        Kind::CompilationUnit
        | Kind::CompactCompilationUnit
        | Kind::ClassDef
        | Kind::EnumDef
        | Kind::RecordDef
        | Kind::InterfaceDef
        | Kind::AnnotationDef
        | Kind::MethodDef
        | Kind::CtorDef
        | Kind::CompactCtorDef
        | Kind::Lambda
        | Kind::LiteralSwitch
        | Kind::LiteralFor
        | Kind::LiteralCatch => true,
        Kind::Slist => source.parent_kind(at) != Some(Kind::CaseGroup),
        Kind::Objblock => matches!(
            source.parent_kind(at),
            Some(Kind::LiteralNew | Kind::EnumConstantDef)
        ),
        _ => false,
    };
    if opens {
        scopes.push(scope(source, at));
    }
    let declares = matches!(
        source.kind(at),
        Kind::VariableDef
            | Kind::ParameterDef
            | Kind::PatternVariableDef
            | Kind::RecordComponentDef
    );
    if declares && let Some(scope) = scopes.last_mut() {
        _ = scope
            .strings
            .insert(source.name(at), is_string(source, at));
    }
}

fn scope<'s>(source: &Source<'_, 's>, at: Ref) -> Scope<'s> {
    let is_class = matches!(
        source.kind(at),
        Kind::ClassDef | Kind::EnumDef | Kind::RecordDef
    );
    let body = source.child(at, Kind::Objblock).filter(|_| is_class);
    let members = body.into_iter().flat_map(|body| source.children(body));
    Scope {
        owner: at,
        class: is_class.then(|| source.name(at)),
        strings: members
            .filter(|member| source.kind(*member) == Kind::VariableDef)
            .map(|field| (source.name(field), is_string(source, field)))
            .collect(),
    }
}

fn is_string(source: &Source<'_, '_>, declaration: Ref) -> bool {
    let written = source.child(declaration, Kind::Type);
    written
        .and_then(|written| source.first(written))
        .is_some_and(|name| source.kind(name) == Kind::Ident && source.text(name) == "String")
}

fn check(
    source: &Source<'_, '_>,
    call: Ref,
    scopes: &[Scope<'_>],
    skips_ignoring_case: bool,
    found: &mut Found<'_>,
) {
    let Some(dot) = source.first(call).filter(|at| source.kind(*at) == Kind::Dot) else {
        return;
    };
    let method = source.last(dot).map_or("", |name| source.text(name));
    let is_compared = method == "equals" || (method == "equalsIgnoreCase" && !skips_ignoring_case);
    if is_compared
        && has_literal_argument(source, call)
        && source
            .first(dot)
            .is_some_and(|receiver| is_string_variable(source, receiver, scopes))
    {
        let message = format!(
            "String literal expressions should be on the left side of an {method} comparison."
        );
        found.node(source, call, message);
    }
}

fn is_string_variable(source: &Source<'_, '_>, receiver: Ref, scopes: &[Scope<'_>]) -> bool {
    let mut outwards = scopes.iter().rev();
    let declared = match source.kind(receiver) {
        Kind::Ident => outwards.find_map(|scope| scope.strings.get(source.text(receiver))),
        Kind::Dot => {
            let parts: Vec<Ref> = source.children(receiver).collect();
            let &[owner, field] = parts.as_slice() else {
                return false;
            };
            let class = match source.kind(owner) {
                Kind::LiteralThis => outwards.find(|scope| scope.class.is_some()),
                Kind::Ident => outwards.find(|scope| scope.class == Some(source.text(owner))),
                _ => None,
            };
            class.and_then(|class| class.strings.get(source.text(field)))
        }
        _ => None,
    };
    declared == Some(&true)
}

fn has_literal_argument(source: &Source<'_, '_>, call: Ref) -> bool {
    let Some(arguments) = source.child(call, Kind::Elist) else {
        return false;
    };
    let mut all = source.children(arguments);
    let (Some(argument), None) = (all.next(), all.next()) else {
        return false;
    };
    let Some(value) = unwrapped(source, source.first(argument)) else {
        return false;
    };
    let assigned = (source.kind(value) == Kind::Assign)
        .then(|| source.children(value).nth(1))
        .flatten();
    is_literal(source, value) || assigned.is_some_and(|assigned| is_literal(source, assigned))
}

fn is_literal(source: &Source<'_, '_>, value: Ref) -> bool {
    let is_text = |at: Ref| {
        matches!(
            source.kind(at),
            Kind::StringLiteral | Kind::TextBlockLiteralBegin
        )
    };
    is_text(value)
        || (source.kind(value) == Kind::Plus
            && source
                .children(value)
                .any(|term| is_text(term) || source.kind(term) == Kind::Ident))
}
