use super::super::super::super::super::tree::{Kind, Ref};
use super::super::super::super::Check;
use super::super::super::super::options::Options;
use super::super::super::super::source::Source;
use super::{Step, is_routine};

pub(in super::super) fn statement_count(options: &mut Options<'_>) -> Check {
    let methods = options.number("methodMaximum", 50);
    let classes = options.number("classMaximum", 1500);
    let files = options.number("fileMaximum", 2000);
    let records = options.number("recordMaximum", 150);
    Box::new(move |source, found| {
        let mut count = 0;
        let mut starts = Vec::new();
        let mut steps = vec![Step::Enter(source.tree.root())];
        while let Some(step) = steps.pop() {
            match step {
                Step::Leave(at) => {
                    let own = count - starts.pop().unwrap_or(0);
                    let most = match source.kind(at) {
                        Kind::ClassDef => classes,
                        Kind::RecordDef => records,
                        kind if is_routine(kind) => methods,
                        _ => files,
                    };
                    if own > most {
                        let message = format!("Split this code, it has {own} statements");
                        found.node(source, at, message);
                    }
                }
                Step::Enter(at) => {
                    if is_measured(source, at) {
                        starts.push(count);
                        steps.push(Step::Leave(at));
                    }
                    count += usize::from(is_statement(source, at));
                    let first = steps.len();
                    steps.extend(source.children(at).map(Step::Enter));
                    if let Some(added) = steps.get_mut(first..) {
                        added.reverse();
                    }
                }
            }
        }
    })
}

fn is_measured(source: &Source<'_, '_>, at: Ref) -> bool {
    let kind = source.kind(at);
    source.parent(at).is_none()
        || matches!(kind, Kind::ClassDef | Kind::RecordDef)
        || is_routine(kind)
}

fn is_statement(source: &Source<'_, '_>, at: Ref) -> bool {
    match source.kind(at) {
        Kind::PackageDef
        | Kind::Import
        | Kind::ClassDef
        | Kind::InterfaceDef
        | Kind::RecordDef
        | Kind::MethodDef
        | Kind::CtorDef
        | Kind::CompactCtorDef
        | Kind::StaticInit
        | Kind::InstanceInit
        | Kind::CtorCall
        | Kind::SuperCtorCall
        | Kind::LiteralIf
        | Kind::LiteralElse
        | Kind::LiteralWhile
        | Kind::LiteralDo
        | Kind::LiteralFor
        | Kind::LiteralSwitch
        | Kind::LiteralCase
        | Kind::LiteralCatch
        | Kind::LiteralFinally
        | Kind::LiteralBreak
        | Kind::LiteralContinue
        | Kind::LiteralReturn
        | Kind::LiteralThrow
        | Kind::LiteralDefault
        | Kind::LiteralSynchronized
        | Kind::LabeledStat => true,
        Kind::VariableDef => {
            let is_member = matches!(source.parent_kind(at), Some(Kind::Objblock | Kind::Slist));
            is_member && !source.is(source.previous(at), Kind::Comma)
        }
        Kind::Expr => is_expression_statement(source, at),
        _ => false,
    }
}

fn is_expression_statement(source: &Source<'_, '_>, at: Ref) -> bool {
    let previous = source.previous(at);
    match source.parent_kind(at) {
        Some(Kind::Slist | Kind::LabeledStat | Kind::LiteralElse) => true,
        Some(Kind::LiteralDo) => previous.is_none(),
        Some(Kind::LiteralIf | Kind::LiteralFor | Kind::LiteralWhile) => {
            source.is(previous, Kind::Rparen)
        }
        _ => false,
    }
}
