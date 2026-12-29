use super::TYPES;
use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::{Kinds, Options};
use crate::lint::checkstyle::project::source::Source;
use crate::lint::checkstyle::tree::{Kind, Ref};

const LEFT: &[Kind] = &[
    Kind::AnnotationDef,
    Kind::ClassDef,
    Kind::CtorDef,
    Kind::EnumConstantDef,
    Kind::EnumDef,
    Kind::InterfaceDef,
    Kind::Lambda,
    Kind::LiteralCase,
    Kind::LiteralCatch,
    Kind::LiteralDefault,
    Kind::LiteralDo,
    Kind::LiteralElse,
    Kind::LiteralFinally,
    Kind::LiteralFor,
    Kind::LiteralIf,
    Kind::LiteralSwitch,
    Kind::LiteralSynchronized,
    Kind::LiteralTry,
    Kind::LiteralWhile,
    Kind::MethodDef,
    Kind::Objblock,
    Kind::StaticInit,
    Kind::RecordDef,
    Kind::CompactCtorDef,
    Kind::SwitchRule,
];

const RIGHT: &[Kind] = &[
    Kind::LiteralTry,
    Kind::LiteralCatch,
    Kind::LiteralFinally,
    Kind::LiteralIf,
    Kind::LiteralElse,
];

const MORE_RIGHT: &[Kind] = &[
    Kind::AnnotationDef,
    Kind::ClassDef,
    Kind::CompactCtorDef,
    Kind::CtorDef,
    Kind::EnumDef,
    Kind::InstanceInit,
    Kind::InterfaceDef,
    Kind::LiteralCase,
    Kind::LiteralDefault,
    Kind::LiteralDo,
    Kind::LiteralFor,
    Kind::LiteralSwitch,
    Kind::LiteralWhile,
    Kind::MethodDef,
    Kind::RecordDef,
    Kind::StaticInit,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Left {
    EndOfLine,
    NewLine,
    NewLineIfWrapped,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Right {
    Same,
    Alone,
    AloneOrSingleLine,
}

pub fn left_curly(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(LEFT, &[]);
    let policy = options.choice(
        "option",
        Left::EndOfLine,
        &[
            ("eol", Left::EndOfLine),
            ("nl", Left::NewLine),
            ("nlow", Left::NewLineIfWrapped),
        ],
    );
    let ignores_enums = options.flag("ignoreEnums", true);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            let Some(open) = left_brace(source, at).filter(|_| kinds.has(source.kind(at))) else {
                continue;
            };
            let inside = match source.kind(open) {
                Kind::Slist => source.first(open),
                _ => source.next(open),
            };
            let close = inside.filter(|inside| source.kind(*inside) == Kind::Rcurly);
            if close.is_some_and(|close| source.start(close) == source.end(open)) {
                continue;
            }
            let line = source.line(open);
            let own_line = source.starts_line(source.start(open));
            let is_misplaced = match policy {
                Left::EndOfLine => {
                    let before = source.file.previous(source.start(open));
                    before.is_some_and(|before| source.file.line(before.start) < line)
                }
                Left::NewLine => !own_line,
                Left::NewLineIfWrapped => {
                    let start = start_line(source, at, open);
                    if own_line {
                        start + 1 == line
                    } else {
                        start != line
                    }
                }
            };
            if is_misplaced {
                let place = if own_line { "previous" } else { "next" };
                found.node(source, open, format!("Move `{{` to the {place} line"));
            }
            if policy == Left::EndOfLine
                && !(ignores_enums && is_plain_enum(source, at))
                && !starts_with_initializer(source, at, open)
                && close.is_none()
                && inside.is_some_and(|inside| source.line(inside) == line)
            {
                found.node(source, open, "Break the line after `{`");
            }
        }
    })
}

fn is_plain_enum(source: &Source<'_, '_>, at: Ref) -> bool {
    let modifiers = source.child(at, Kind::Modifiers);
    source.kind(at) == Kind::EnumDef
        && !modifiers.is_some_and(|modifiers| source.has(modifiers, Kind::Annotation))
}

fn starts_with_initializer(source: &Source<'_, '_>, at: Ref, open: Ref) -> bool {
    source.kind(at) == Kind::Objblock && source.is(source.next(open), Kind::InstanceInit)
}

fn start_line(source: &Source<'_, '_>, at: Ref, open: Ref) -> u32 {
    let start = match source.kind(at) {
        Kind::Objblock => open,
        _ => source
            .child(at, Kind::Modifiers)
            .and_then(|modifiers| after_annotations(source, modifiers))
            .unwrap_or(at),
    };
    source.line(start)
}

fn after_annotations(source: &Source<'_, '_>, modifiers: Ref) -> Option<Ref> {
    let mut at = source.child(modifiers, Kind::Annotation)?;
    while source.kind(at) == Kind::Annotation {
        let Some(next) = source.next(at) else {
            return source.next(modifiers);
        };
        at = next;
    }
    Some(at)
}

fn left_brace(source: &Source<'_, '_>, at: Ref) -> Option<Ref> {
    match source.kind(at) {
        Kind::Objblock if source.parent_kind(at) == Some(Kind::LiteralNew) => source.first(at),
        Kind::LiteralSwitch => source.child(at, Kind::Lcurly),
        Kind::LiteralCase | Kind::LiteralDefault => case_block(source, at),
        Kind::EnumConstantDef => source.first(source.child(at, Kind::Objblock)?),
        kind if TYPES.contains(&kind) => source.first(source.child(at, Kind::Objblock)?),
        _ => source.child(at, Kind::Slist),
    }
}

pub fn case_block(source: &Source<'_, '_>, at: Ref) -> Option<Ref> {
    let next = source.next(at)?;
    let block = match source.kind(next) {
        Kind::Slist => source.first(next),
        Kind::Lambda => source.next(next),
        _ => None,
    };
    block.filter(|block| source.kind(*block) == Kind::Slist)
}

struct Close {
    open: Ref,
    close: Ref,
    whole: Ref,
    chained: Option<Ref>,
}

pub fn right_curly(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(RIGHT, MORE_RIGHT);
    let policy = options.choice(
        "option",
        Right::Same,
        &[
            ("same", Right::Same),
            ("alone", Right::Alone),
            ("alone_or_singleline", Right::AloneOrSingleLine),
        ],
    );
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if let Some(close) = close_of(source, at, &kinds)
                && let Some(message) = right_message(source, &close, policy)
            {
                found.node(source, close.close, message);
            }
        }
    })
}

fn close_of(source: &Source<'_, '_>, at: Ref, kinds: &Kinds) -> Option<Close> {
    let kind = source.kind(at);
    if !kinds.has(kind) {
        return None;
    }
    let open = left_brace(source, at)?;
    let switch = match kind {
        Kind::LiteralSwitch => Some(at),
        Kind::LiteralCase | Kind::LiteralDefault => {
            source.parent(at).and_then(|group| source.parent(group))
        }
        _ => None,
    };
    if switch.is_some_and(|switch| {
        !is_statement(source, switch)
            || std::iter::successors(Some(switch), |at| source.parent(*at))
                .any(|at| source.kind(at) == Kind::Expr)
    }) {
        return None;
    }
    let close = match kind {
        Kind::LiteralSwitch => source.last(at)?,
        kind if TYPES.contains(&kind) => source.last(source.parent(open)?)?,
        _ => source.last(open)?,
    };
    let chained = match kind {
        Kind::LiteralDo => source.child(at, Kind::DoWhile),
        Kind::LiteralIf => source.child(at, Kind::LiteralElse),
        Kind::LiteralTry => source.next(open),
        Kind::LiteralCatch => source.next(at),
        _ => None,
    };
    let whole = match kind {
        Kind::LiteralCatch => source.parent(at)?,
        Kind::LiteralCase | Kind::LiteralDefault => open,
        _ => at,
    };
    Some(Close {
        open,
        close,
        whole,
        chained,
    })
}

fn is_statement(source: &Source<'_, '_>, at: Ref) -> bool {
    matches!(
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
    )
}

fn right_message(source: &Source<'_, '_>, close: &Close, policy: Right) -> Option<&'static str> {
    let line = source.line(close.close);
    let is_first = source.starts_line(source.start(close.close));
    let is_single = source.line(close.open) == line;
    let is_on_line = |next: Option<Ref>| next.is_some_and(|next| source.line(next) == line);
    let is_followed = || match close.chained {
        Some(_) if !is_single => is_on_line(close.chained),
        Some(_) if source.kind(close.whole) != Kind::LiteralIf => {
            is_on_line(following(source, close.whole))
        }
        _ if is_single => is_on_line(following_statement(source, close.whole)),
        _ => !is_double_brace(source, close.whole) && is_on_line(following(source, close.whole)),
    };
    let is_bad = match policy {
        Right::Same if close.chained.is_some() => {
            if !is_on_line(close.chained) {
                return Some("Put `}` on the line of the next part of the statement");
            }
            let before = source.file.previous(source.start(close.close));
            !is_single && before.is_some_and(|before| source.file.line(before.end) == line)
        }
        Right::Alone => {
            let next = close.chained.or_else(|| following(source, close.whole));
            let is_double = !is_single && is_double_brace(source, close.whole);
            !is_first || !is_double && is_on_line(next)
        }
        _ => !is_first && !is_single || is_followed(),
    };
    is_bad.then_some("Put `}` on its own line")
}

fn is_double_brace(source: &Source<'_, '_>, block: Ref) -> bool {
    let body = source.parent(block);
    let is_only = source.kind(block) == Kind::InstanceInit
        && body.and_then(|body| source.parent_kind(body)) == Some(Kind::LiteralNew);
    let Some(brace) = source.next(block).filter(|_| is_only) else {
        return false;
    };
    let after = source.file.next(source.end(brace)).map(|after| after.start);
    let after = following(source, brace).filter(|at| after == Some(source.start(*at)));
    let Some(semicolon) = after.filter(|after| source.kind(*after) == Kind::Semi) else {
        return false;
    };
    let line = source.line(source.deep_last(block));
    let rest = source.file.next(source.end(semicolon));
    source.kind(brace) == Kind::Rcurly
        && rest.is_none_or(|rest| source.file.line(rest.start) > line)
}

fn following(source: &Source<'_, '_>, at: Ref) -> Option<Ref> {
    std::iter::once(at)
        .chain(source.tree.ancestors(at))
        .find_map(|at| source.next(at))
}

fn following_statement(source: &Source<'_, '_>, at: Ref) -> Option<Ref> {
    let mut next = following(source, at)?;
    while matches!(source.kind(next), Kind::LiteralElse | Kind::DoWhile) {
        next = following(source, source.parent(next)?)?;
    }
    Some(next).filter(|next| source.kind(*next) != Kind::Semi)
}
