use super::super::super::tree::Kind;
use super::super::options::Options;
use super::super::{Build, Check};

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("AvoidNestedBlocks", avoid_nested_blocks),
    ("NeedBraces", need_braces),
];

fn avoid_nested_blocks(options: &mut Options<'_>) -> Check {
    let allows_case = options.flag("allowInSwitchCase", false);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if source.kind(at) != Kind::Slist {
                continue;
            }
            let Some(parent) = source
                .parent(at)
                .filter(|up| source.kind(*up) == Kind::Slist)
            else {
                continue;
            };
            let is_case = source.parent_kind(parent) == Some(Kind::CaseGroup);
            let is_alone = source.first(parent) == source.last(parent);
            if source.start(at) < source.end(at) && !(allows_case && is_case && is_alone) {
                found.node(source, at, "Avoid a block inside a block");
            }
        }
    })
}

fn need_braces(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::LiteralDo,
            Kind::LiteralElse,
            Kind::LiteralFor,
            Kind::LiteralIf,
            Kind::LiteralWhile,
        ],
        &[],
    );
    if options.flag("allowSingleLineStatement", false) {
        options.refuse("allowSingleLineStatement");
    }
    let allows_empty = options.flag("allowEmptyLoopBody", false);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            let kind = source.kind(at);
            if !kinds.has(kind) || source.has(at, Kind::Slist) {
                continue;
            }
            let is_loop = matches!(kind, Kind::LiteralFor | Kind::LiteralWhile);
            let is_else_if = kind == Kind::LiteralElse && source.has(at, Kind::LiteralIf);
            let is_empty = is_loop && source.has(at, Kind::EmptyStat);
            if !is_else_if && !(allows_empty && is_empty) {
                let name = source.text(at);
                found.node(source, at, format!("'{name}' needs braces around its body"));
            }
        }
    })
}
