use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

mod paths;
mod statements;

pub(super) use paths::path_count;
pub(super) use statements::statement_count;

const DECISIONS: [Kind; 11] = [
    Kind::LiteralWhile,
    Kind::LiteralDo,
    Kind::LiteralFor,
    Kind::LiteralIf,
    Kind::LiteralSwitch,
    Kind::LiteralCase,
    Kind::LiteralCatch,
    Kind::Question,
    Kind::Land,
    Kind::Lor,
    Kind::LiteralWhen,
];

const OPERATORS: [Kind; 5] = [Kind::Land, Kind::Band, Kind::Lor, Kind::Bor, Kind::Bxor];

const COUNTED_IN_SWITCHES: [Kind; 6] = [
    Kind::LiteralNew,
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::RecordDef,
    Kind::AnnotationDef,
];

pub(super) const fn is_routine(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::MethodDef
            | Kind::CtorDef
            | Kind::CompactCtorDef
            | Kind::StaticInit
            | Kind::InstanceInit
    )
}

enum Step {
    Enter(Ref),
    Leave(Ref),
}

pub(super) fn decision_count(options: &mut Options<'_>) -> Check {
    let most = options.number("max", 10);
    let joins_cases = options.flag("switchBlockAsSingleDecisionPoint", false);
    let tokens = options.tokens(&DECISIONS, &[]);
    Box::new(move |source, found| {
        let mut counts: Vec<(Ref, usize)> = Vec::new();
        let mut open = vec![(source.tree.root(), None, false)];
        while let Some((at, mut routine, mut in_switch)) = open.pop() {
            let kind = source.kind(at);
            if is_routine(kind) {
                routine = Some(counts.len());
                counts.push((at, 1));
            }
            in_switch &= !COUNTED_IN_SWITCHES.contains(&kind);
            let is_skipped = in_switch || (!joins_cases && kind == Kind::LiteralSwitch);
            if let Some(index) = routine.filter(|_| tokens.has(kind) && !is_skipped)
                && let Some((_, count)) = counts.get_mut(index)
            {
                *count += 1;
            }
            in_switch |= joins_cases && kind == Kind::LiteralSwitch;
            open.extend(source.children(at).map(|child| (child, routine, in_switch)));
        }
        for (routine, count) in counts {
            if count > most {
                let message = format!("Split this code, it has {count} paths");
                found.node(source, routine, message);
            }
        }
    })
}

pub(super) fn operator_count(options: &mut Options<'_>) -> Check {
    let most = options.number("max", 3);
    let tokens = options.tokens(&OPERATORS, &[]);
    Box::new(move |source, found| {
        let mut counts = Vec::new();
        let mut open = vec![(source.tree.root(), None, false)];
        while let Some((at, mut expression, mut in_method)) = open.pop() {
            let kind = source.kind(at);
            in_method = match kind {
                Kind::MethodDef => !is_equality(source, at),
                Kind::CtorDef | Kind::CompactCtorDef => true,
                _ => in_method,
            };
            if kind == Kind::Expr && in_method {
                expression = Some(counts.len());
                counts.push((at, 0));
            }
            if matches!(kind, Kind::MethodDef | Kind::Type | Kind::TypeParameters) {
                expression = None;
            }
            if let Some(index) = expression
                && tokens.has(kind)
                && !is_plain_argument(source, at)
                && let Some(entry) = counts.get_mut(index)
            {
                let entry: &mut (Ref, usize) = entry;
                entry.1 += 1;
            }
            open.extend(
                source
                    .children(at)
                    .map(|child| (child, expression, in_method)),
            );
        }
        for (expression, count) in counts {
            if count > most {
                let at = source.parent(expression).unwrap_or(expression);
                let message = format!("Split this condition, it has {count} operators");
                found.node(source, at, message);
            }
        }
    })
}

fn is_equality(source: &Source<'_, '_>, method: Ref) -> bool {
    let parameters = source.child(method, Kind::Parameters);
    source.name(method) == "equals"
        && !source.has_modifier(method, Kind::LiteralStatic)
        && parameters.is_some_and(|list| source.count(list, Kind::ParameterDef) == 1)
}

fn is_plain_argument(source: &Source<'_, '_>, operator: Ref) -> bool {
    let list = source.parent(operator).and_then(|at| source.parent(at));
    let call = list.and_then(|list| source.parent_kind(list));
    let is_bitwise = matches!(source.kind(operator), Kind::Band | Kind::Bor | Kind::Bxor);
    is_bitwise
        && source.parent_kind(operator) == Some(Kind::Expr)
        && source.is(list, Kind::Elist)
        && call.is_some_and(|call| {
            matches!(
                call,
                Kind::MethodCall
                    | Kind::LiteralNew
                    | Kind::CtorCall
                    | Kind::SuperCtorCall
                    | Kind::EnumConstantDef
            )
        })
}
