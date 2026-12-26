use super::curly::case_block;
use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::project::source::Source;
use crate::lint::checkstyle::tree::{Kind, Ref};
pub fn avoid_nested_blocks(options: &mut Options<'_>) -> Check {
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

pub fn empty_block(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::LiteralWhile,
            Kind::LiteralTry,
            Kind::LiteralFinally,
            Kind::LiteralDo,
            Kind::LiteralIf,
            Kind::LiteralElse,
            Kind::LiteralFor,
            Kind::InstanceInit,
            Kind::StaticInit,
            Kind::LiteralSwitch,
            Kind::LiteralSynchronized,
        ],
        &[
            Kind::ArrayInit,
            Kind::LiteralCase,
            Kind::LiteralCatch,
            Kind::LiteralDefault,
        ],
    );
    let needs_text = options.choice("option", false, &[("statement", false), ("text", true)]);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if kinds.has(source.kind(at))
                && source.kind(at) != Kind::ArrayInit
                && let Some((open, close)) = block(source, at)
                && is_empty(source, open, close, needs_text)
            {
                found.node(source, open, "Do not leave this block empty");
            }
        }
    })
}

fn block(source: &Source<'_, '_>, at: Ref) -> Option<(Ref, Ref)> {
    let open = match source.kind(at) {
        Kind::LiteralSwitch => {
            return Some((source.child(at, Kind::Lcurly)?, source.last(at)?));
        }
        Kind::LiteralCase | Kind::LiteralDefault => case_block(source, at)?,
        _ => source.child(at, Kind::Slist)?,
    };
    Some((open, source.last(open)?))
}

fn is_empty(source: &Source<'_, '_>, open: Ref, close: Ref, needs_text: bool) -> bool {
    if needs_text {
        let text = source
            .file
            .text(source.start(open) + 1, source.start(close));
        return text.trim().is_empty();
    }
    source.previous(close).is_none_or(|before| before == open)
}

pub fn empty_catch_block(options: &mut Options<'_>) -> Check {
    let name = options.pattern("exceptionVariableName", "^$");
    let comment = options.pattern("commentFormat", ".*");
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if source.kind(at) != Kind::LiteralCatch {
                continue;
            }
            let Some((open, close)) = block(source, at) else {
                continue;
            };
            let variable = source.child(at, Kind::ParameterDef);
            let variable = variable.map_or("", |variable| source.name(variable));
            if is_empty(source, open, close, false)
                && !name.finds(variable)
                && !first_comment(source, open, close).is_some_and(|text| comment.finds(text))
            {
                found.node(
                    source,
                    open,
                    "Handle the exception, or say why it is ignored",
                );
            }
        }
    })
}

fn first_comment<'s>(source: &Source<'_, 's>, open: Ref, close: Ref) -> Option<&'s str> {
    let comments = &source.file.lexed.comments;
    let first = comments.partition_point(|comment| comment.start < source.start(open));
    let comment = comments
        .get(first)
        .filter(|comment| comment.start < source.start(close))?;
    let text = source.file.text(comment.start + 2, comment.end);
    let Some(text) = text.strip_suffix("*/") else {
        return Some(text.split(['\n', '\r']).next().unwrap_or(text));
    };
    text.split(['\n', '\r']).find(|line| !line.is_empty())
}
