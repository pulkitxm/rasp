use super::wrap::wants_end;
use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::project::source::Source;
use crate::lint::checkstyle::tree::{Kind, Ref};

pub(super) fn operator_wrap(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::Question,
            Kind::Colon,
            Kind::Equal,
            Kind::NotEqual,
            Kind::Div,
            Kind::Plus,
            Kind::Minus,
            Kind::Star,
            Kind::Mod,
            Kind::Sr,
            Kind::Bsr,
            Kind::Ge,
            Kind::Gt,
            Kind::Sl,
            Kind::Le,
            Kind::Lt,
            Kind::Bxor,
            Kind::Bor,
            Kind::Lor,
            Kind::Band,
            Kind::Land,
            Kind::TypeExtensionAnd,
            Kind::LiteralInstanceof,
        ],
        &[
            Kind::Assign,
            Kind::DivAssign,
            Kind::PlusAssign,
            Kind::MinusAssign,
            Kind::StarAssign,
            Kind::ModAssign,
            Kind::SrAssign,
            Kind::BsrAssign,
            Kind::SlAssign,
            Kind::BxorAssign,
            Kind::BorAssign,
            Kind::BandAssign,
            Kind::Lambda,
            Kind::MethodRef,
        ],
    );
    let wants_end = wants_end(options, false);
    Box::new(move |source, found| {
        let casts = cast_starts(source);
        for at in source.tree.walk() {
            let is_case = matches!(
                source.parent_kind(at),
                Some(Kind::LiteralCase | Kind::LiteralDefault)
            );
            let is_import =
                source.kind(at) == Kind::Star && source.parent_kind(at) == Some(Kind::Dot);
            if !kinds.has(source.kind(at)) || is_case && source.kind(at) == Kind::Colon || is_import
            {
                continue;
            }
            let line = source.line(at);
            let is_alone = left_line(source, at).is_some_and(|before| before < line);
            let is_bad = if wants_end {
                is_alone
            } else {
                !is_alone && right_line(source, at, &casts).is_some_and(|next| next > line)
            };
            if is_bad {
                let place = if wants_end {
                    "end of the previous"
                } else {
                    "next"
                };
                let text = source.text(at);
                found.node(source, at, format!("Move `{text}` to the {place} line"));
            }
        }
    })
}

fn left_line(source: &Source<'_, '_>, at: Ref) -> Option<u32> {
    let mut before = source.file.previous(source.start(at))?;
    if matches!(source.file.token_text(before), "++" | "--") {
        before = source.file.previous(before.start)?;
    }
    let line = source.file.line(before.end);
    let part = match source.kind(at) {
        Kind::Assign if is_declared(source, at) => source.previous(at),
        Kind::MethodRef => named_part(source, at),
        _ => None,
    };
    let part_line = part.map(|part| source.file.line(source.end(part)));
    Some(part_line.unwrap_or(line).min(line))
}

fn is_declared(source: &Source<'_, '_>, at: Ref) -> bool {
    matches!(
        source.parent_kind(at),
        Some(Kind::VariableDef | Kind::Resource)
    )
}

#[expect(
    clippy::match_same_arms,
    reason = "arms are listed by meaning and keep their order"
)]
fn named_part(source: &Source<'_, '_>, reference: Ref) -> Option<Ref> {
    let first = source.first(reference)?;
    let next = source.next(first)?;
    match source.kind(next) {
        Kind::TypeArguments if source.kind(first) != Kind::Dot => Some(first),
        Kind::ArrayDeclarator if source.kind(first) != Kind::Dot => Some(first),
        Kind::ArrayDeclarator => Some(source.deep_last(first)),
        _ => None,
    }
}

fn right_line(source: &Source<'_, '_>, at: Ref, casts: &[u32]) -> Option<u32> {
    if source.kind(at) == Kind::MethodRef {
        return source.last(at).map(|name| source.line(name));
    }
    let line = source.line(at);
    let mut next = source.file.next(source.end(at))?;
    while source.file.line(next.start) == line
        && (is_prefix(source.file.token_text(next)) || casts.binary_search(&next.start).is_ok())
    {
        next = source.file.next(next.end)?;
    }
    Some(source.file.line(next.start))
}

fn is_prefix(text: &str) -> bool {
    matches!(
        text,
        "+" | "-" | "!" | "~" | "++" | "--" | "new" | "switch" | "throw"
    )
}

fn cast_starts(source: &Source<'_, '_>) -> Vec<u32> {
    let nodes = source.tree.walk();
    let casts = nodes.filter(|at| source.kind(*at) == Kind::Typecast);
    let mut starts: Vec<u32> = casts.map(|at| source.start(at)).collect();
    starts.sort_unstable();
    starts
}
