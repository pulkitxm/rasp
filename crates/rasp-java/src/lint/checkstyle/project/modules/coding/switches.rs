use super::super::super::super::blocks;
use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

pub(super) fn missing_switch_default(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for at in source.all(Kind::LiteralSwitch) {
            let is_statement = matches!(
                source.parent_kind(at),
                Some(
                    Kind::Slist
                        | Kind::LiteralIf
                        | Kind::LiteralElse
                        | Kind::LiteralFor
                        | Kind::LiteralWhile
                        | Kind::LiteralDo
                        | Kind::LabeledStat
                )
            );
            if is_statement && !is_covered(source, at) {
                found.node(source, at, "Add a `default` to this switch");
            }
        }
    })
}

fn is_covered(source: &Source<'_, '_>, switch: Ref) -> bool {
    source.children(switch).any(|group| {
        source.has(group, Kind::LiteralDefault)
            || source
                .child(group, Kind::LiteralCase)
                .is_some_and(|case| source.children(case).any(|label| covers(source, label)))
    })
}

fn covers(source: &Source<'_, '_>, label: Ref) -> bool {
    match source.kind(label) {
        Kind::PatternVariableDef | Kind::RecordPatternDef | Kind::LiteralDefault => true,
        Kind::Expr => source.has(label, Kind::LiteralNull),
        _ => false,
    }
}

pub(super) fn default_comes_last(options: &mut Options<'_>) -> Check {
    let checks_group = options.flag("skipIfLastAndSharedWithCase", false);
    Box::new(move |source, found| {
        for at in source.all(Kind::LiteralDefault) {
            let Some(group) = source.parent(at) else {
                continue;
            };
            if !matches!(source.kind(group), Kind::CaseGroup | Kind::SwitchRule) {
                continue;
            }
            let is_last = !source.is(source.next(group), Kind::CaseGroup)
                && !source.is(source.next(group), Kind::SwitchRule);
            let shares = checks_group && source.is(source.next(at), Kind::LiteralCase);
            if !is_last || shares {
                found.node(source, at, "Move `default` to the end of the switch");
            }
        }
    })
}

const NAMES_OF_TOKENS: [&str; 6] = ["", "CASE_GROUP", "ELIST", "EXPR", "SLIST", "case"];

pub(super) fn fall_through(options: &mut Options<'_>) -> Check {
    let checks_last = options.flag("checkLastCaseGroup", false);
    let relief = options.pattern("reliefPattern", "falls?[ -]?thr(u|ough)");
    if NAMES_OF_TOKENS.iter().any(|name| relief.finds(name)) {
        options.refuse("reliefPattern");
    }
    Box::new(move |source, found| {
        found.append(|findings| {
            let relieves = |text: &str| relief.finds(text);
            blocks::falls_through(source.file, checks_last, &relieves, findings);
        });
    })
}
