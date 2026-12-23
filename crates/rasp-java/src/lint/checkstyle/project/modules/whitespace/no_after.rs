use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::project::source::{Source, is_space};
use crate::lint::checkstyle::tree::{Kind, Ref};

pub(super) fn no_whitespace_after(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::ArrayInit,
            Kind::At,
            Kind::Inc,
            Kind::Dec,
            Kind::UnaryMinus,
            Kind::UnaryPlus,
            Kind::Bnot,
            Kind::Lnot,
            Kind::Dot,
            Kind::ArrayDeclarator,
            Kind::IndexOp,
        ],
        &[
            Kind::Typecast,
            Kind::LiteralSynchronized,
            Kind::MethodRef,
            Kind::DoWhile,
            Kind::LiteralFor,
            Kind::LiteralWhile,
            Kind::LiteralIf,
            Kind::LiteralCatch,
        ],
    );
    let allows_break = options.flag("allowLineBreaks", true);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            let kind = source.kind(at);
            let is_modifier = kind == Kind::LiteralSynchronized
                && source.parent_kind(at) == Some(Kind::Modifiers);
            let is_annotated = matches!(kind, Kind::ArrayDeclarator | Kind::IndexOp)
                && source.is(source.previous(at), Kind::Annotations);
            let is_package = source.parent_kind(at) == Some(Kind::PackageDef);
            if !kinds.has(kind) || is_modifier || is_annotated || is_package {
                continue;
            }
            let Some(Before { end, same_line }) = before_gap(source, at) else {
                continue;
            };
            let is_bad = match source.char_after(end) {
                Some(after) if same_line => is_space(after),
                _ => !allows_break,
            };
            if is_bad {
                let message = match kind {
                    Kind::ArrayDeclarator | Kind::IndexOp => "Remove the space before `[`",
                    _ => "Remove the space after this",
                };
                found.node(source, at, message);
            }
        }
    })
}

struct Before {
    end: u32,
    same_line: bool,
}

fn before_gap(source: &Source<'_, '_>, at: Ref) -> Option<Before> {
    let (line, end) = match source.kind(at) {
        Kind::ArrayDeclarator => {
            let (before, end) = before_declarator(source, at)?;
            (source.line(before), end)
        }
        Kind::IndexOp => {
            let before = indexed_part(source, at)?;
            (source.line(before), source.end(before))
        }
        Kind::Typecast => {
            let close = source.child(at, Kind::Rparen)?;
            (source.line(close), source.end(close))
        }
        _ => (source.line(at), source.end(at)),
    };
    Some(Before {
        end,
        same_line: line == source.line(at),
    })
}

fn before_declarator(source: &Source<'_, '_>, at: Ref) -> Option<(Ref, u32)> {
    let parent = source.parent(at)?;
    let token_end = source.file.previous(source.start(at))?.end;
    let previous = source.previous(at);
    let bracket = previous.filter(|previous| source.kind(*previous) == Kind::ArrayDeclarator);
    let bracket = bracket.and_then(|previous| source.last(previous));
    let name = match source.kind(parent) {
        Kind::Type => source.child(source.parent(parent)?, Kind::Ident),
        _ => None,
    };
    let name = name.filter(|name| source.start(*name) < source.start(at));
    match (bracket, name) {
        (Some(bracket), Some(name)) if is_beyond(source, name, bracket) => {
            return Some((name, token_end));
        }
        (Some(before), _) | (None, Some(before)) => return Some((before, token_end)),
        (None, None) => {}
    }
    let first = match source.kind(parent) {
        Kind::Dot | Kind::MethodRef => source.first(parent)?,
        _ => source
            .child(parent, Kind::Dot)
            .or_else(|| source.first(parent))?,
    };
    let is_type = !matches!(source.kind(parent), Kind::Dot | Kind::MethodRef);
    if is_type
        && source.kind(first) != Kind::Dot
        && let Some(arguments) = previous
        && source.kind(arguments) == Kind::TypeArguments
    {
        return Some((source.deep_last(arguments), token_end));
    }
    let part = match source.kind(first) {
        Kind::Dot => second_part(source, first)?,
        _ => first,
    };
    Some((part, name_end(source, part)))
}

fn second_part(source: &Source<'_, '_>, dot: Ref) -> Option<Ref> {
    let first = source.first(dot)?;
    match source.kind(first) {
        Kind::Annotations => source.next(source.next(first)?),
        _ => source.next(first),
    }
}

fn is_beyond(source: &Source<'_, '_>, name: Ref, bracket: Ref) -> bool {
    source.start(name) > source.start(bracket)
        && (source.line(name) == source.line(bracket)
            || column(source, name) > column(source, bracket))
}

fn column(source: &Source<'_, '_>, at: Ref) -> usize {
    let before = source.file.text(0, source.start(at)).chars().rev();
    before.take_while(|c| !matches!(c, '\n' | '\r')).count()
}

fn indexed_part(source: &Source<'_, '_>, at: Ref) -> Option<Ref> {
    let mut part = source.first(at)?;
    while source.kind(part) == Kind::Lparen {
        part = source.next(part)?;
    }
    match source.kind(part) {
        Kind::Ident => Some(part),
        Kind::Dot => source.next(source.first(part)?),
        Kind::MethodCall => source.child(part, Kind::Rparen),
        _ => source
            .next(part)
            .filter(|next| source.kind(*next) == Kind::Rparen)
            .or_else(|| Some(source.deep_last(part))),
    }
}

fn name_end(source: &Source<'_, '_>, at: Ref) -> u32 {
    let length = match source.kind(at) {
        Kind::TypeArguments => "TYPE_ARGUMENTS".len(),
        Kind::Annotations => "ANNOTATIONS".len(),
        _ => return source.end(at),
    };
    let start = source.start(at);
    let rest = source.file.source.get(start as usize..).unwrap_or_default();
    let skipped = rest.chars().take(length);
    let skipped = skipped.take_while(|c| !matches!(c, '\n' | '\r'));
    let length: usize = skipped.map(char::len_utf8).sum();
    start.saturating_add(u32::try_from(length).unwrap_or_default())
}
