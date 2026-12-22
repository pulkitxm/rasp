use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

pub(super) const fn is_assignment(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Assign
            | Kind::PlusAssign
            | Kind::MinusAssign
            | Kind::StarAssign
            | Kind::DivAssign
            | Kind::ModAssign
            | Kind::SrAssign
            | Kind::BsrAssign
            | Kind::SlAssign
            | Kind::BandAssign
            | Kind::BxorAssign
            | Kind::BorAssign
    )
}

pub(super) fn inner_assignment(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for at in source.tree.walk() {
            if is_assignment(source.kind(at))
                && !is_initializer(source, at)
                && !is_statement(source, at)
                && !is_loop_idiom(source, at)
            {
                found.node(source, at, "Assign in a statement of its own");
            }
        }
    })
}

fn is_initializer(source: &Source<'_, '_>, assign: Ref) -> bool {
    matches!(
        source.parent_kind(assign),
        Some(
            Kind::VariableDef
                | Kind::Resource
                | Kind::AnnotationMemberValuePair
                | Kind::PatternVariableDef
        )
    )
}

fn is_statement(source: &Source<'_, '_>, assign: Ref) -> bool {
    let Some(expression) = source
        .parent(assign)
        .filter(|up| source.kind(*up) == Kind::Expr)
    else {
        return false;
    };
    let Some(owner) = source.parent(expression) else {
        return false;
    };
    let above = source.parent_kind(owner);
    match source.kind(owner) {
        Kind::Slist | Kind::Lambda | Kind::LiteralElse => true,
        Kind::Elist => matches!(above, Some(Kind::ForInit | Kind::ForIterator)),
        Kind::LiteralIf | Kind::LiteralFor | Kind::LiteralWhile | Kind::LiteralDo => {
            !source.is(source.previous(expression), Kind::Lparen)
        }
        Kind::SwitchRule => {
            let switch = source.parent(owner);
            switch.and_then(|switch| source.parent_kind(switch)) == Some(Kind::Slist)
        }
        _ => false,
    }
}

fn is_loop_idiom(source: &Source<'_, '_>, assign: Ref) -> bool {
    let Some(comparison) = source.parent(assign) else {
        return false;
    };
    if !matches!(
        source.kind(comparison),
        Kind::Equal | Kind::NotEqual | Kind::Lt | Kind::Gt | Kind::Le | Kind::Ge
    ) {
        return false;
    }
    let joins = [Kind::Land, Kind::Lor, Kind::Band, Kind::Bor, Kind::Lnot];
    let mut above = source.tree.ancestors(comparison);
    let expression = above.find(|at| !joins.contains(&source.kind(*at)));
    source.is(expression, Kind::Expr)
        && matches!(
            expression.and_then(|at| source.parent_kind(at)),
            Some(Kind::LiteralWhile | Kind::LiteralDo | Kind::ForCondition)
        )
}

const SCOPES: [Kind; 3] = [Kind::MethodDef, Kind::CtorDef, Kind::Lambda];

pub(super) fn parameter_assignment(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for at in source.tree.walk() {
            let kind = source.kind(at);
            let changes = is_assignment(kind)
                || matches!(kind, Kind::Inc | Kind::Dec | Kind::PostInc | Kind::PostDec);
            let Some(target) = source.first(at).filter(|_| changes) else {
                continue;
            };
            if source.kind(target) != Kind::Ident || is_initializer(source, at) {
                continue;
            }
            let name = source.text(target);
            let scope = source.above(at, &SCOPES);
            if scope.is_some_and(|scope| declares(source, scope, name)) {
                found.node(source, at, format!("Leave the parameter `{name}` as it is"));
            }
        }
    })
}

fn declares(source: &Source<'_, '_>, scope: Ref, name: &str) -> bool {
    let Some(parameters) = source.child(scope, Kind::Parameters) else {
        let first = source.first(scope);
        return first
            .is_some_and(|first| source.kind(first) == Kind::Ident && source.text(first) == name);
    };
    source
        .children(parameters)
        .any(|at| source.kind(at) == Kind::ParameterDef && source.name(at) == name)
}
