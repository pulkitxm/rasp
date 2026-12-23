use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::project::source::{Found, Source, is_space};
use crate::lint::checkstyle::tree::{Kind, Ref};

pub(super) fn whitespace_after(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::Comma,
            Kind::Semi,
            Kind::Typecast,
            Kind::LiteralIf,
            Kind::LiteralElse,
            Kind::LiteralWhile,
            Kind::LiteralDo,
            Kind::LiteralFor,
            Kind::LiteralFinally,
            Kind::LiteralReturn,
            Kind::LiteralYield,
            Kind::LiteralCatch,
            Kind::DoWhile,
            Kind::Ellipsis,
            Kind::LiteralSwitch,
            Kind::LiteralSynchronized,
            Kind::LiteralTry,
            Kind::LiteralCase,
            Kind::Lambda,
            Kind::LiteralWhen,
        ],
        &[Kind::Annotations, Kind::SingleLineComment],
    );
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            let kind = source.kind(at);
            if !kinds.has(kind) {
                continue;
            }
            let Some(token) = last_part(source, at) else {
                continue;
            };
            if let Some(after) = source.char_after(source.end(token))
                && !is_space(after)
                && !may_touch(source, at, after)
            {
                found.node(
                    source,
                    token,
                    format!("Put a space after `{}`", source.text(token)),
                );
            }
        }
        if kinds.has(Kind::SingleLineComment) {
            line_comments(source, found);
        }
    })
}

fn last_part(source: &Source<'_, '_>, at: Ref) -> Option<Ref> {
    match source.kind(at) {
        Kind::Typecast => source.child(at, Kind::Rparen),
        Kind::Annotations => {
            let first = source.first(at)?;
            Some(source.deep_last(first))
        }
        _ => Some(at),
    }
}

fn may_touch(source: &Source<'_, '_>, at: Ref, after: char) -> bool {
    match source.kind(at) {
        Kind::Semi => after == ';' || after == ')',
        Kind::Comma | Kind::LiteralReturn => after == ';',
        _ => false,
    }
}

fn line_comments(source: &Source<'_, '_>, found: &mut Found<'_>) {
    for comment in &source.file.lexed.comments {
        let text = source.file.text(comment.start, comment.end);
        if let Some(text) = text.strip_prefix("//")
            && text.chars().next().is_some_and(|first| !is_space(first))
        {
            found.token(comment.start, "Put a space after `//`");
        }
    }
}
