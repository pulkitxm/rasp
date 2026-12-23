use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::project::source::Source;
use crate::lint::checkstyle::tree::{Kind, Ref};

pub(super) fn wants_end(options: &mut Options<'_>, default: bool) -> bool {
    options.choice("option", default, &[("nl", false), ("eol", true)])
}

pub(super) fn separator_wrap(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[Kind::Dot, Kind::Comma],
        &[
            Kind::Semi,
            Kind::Ellipsis,
            Kind::At,
            Kind::Lparen,
            Kind::Rparen,
            Kind::ArrayDeclarator,
            Kind::Rbrack,
            Kind::MethodRef,
        ],
    );
    let wants_end = wants_end(options, true);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if !kinds.has(source.kind(at)) {
                continue;
            }
            let (is_bad, place) = if wants_end {
                (source.starts_line(source.start(at)), "previous")
            } else {
                (source.ends_line(source.end(at)), "next")
            };
            if is_bad {
                let text = source.text(at);
                found.node(source, at, format!("Move `{text}` to the {place} line"));
            }
        }
    })
}

pub(super) fn no_line_wrap(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::PackageDef,
            Kind::Import,
            Kind::StaticImport,
            Kind::ModuleImport,
            Kind::ModuleDef,
        ],
        &[
            Kind::ClassDef,
            Kind::CompactCtorDef,
            Kind::CtorDef,
            Kind::EnumDef,
            Kind::InterfaceDef,
            Kind::MethodDef,
            Kind::RecordDef,
        ],
    );
    let skips = options.flag("skipAnnotations", true);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if kinds.has(source.kind(at))
                && header_end(source, at) > header_start(source, at, skips)
            {
                found.node(source, at, "Keep this statement on one line");
            }
        }
    })
}

fn header_end(source: &Source<'_, '_>, at: Ref) -> u32 {
    let body = source
        .child(at, Kind::Slist)
        .or_else(|| source.child(at, Kind::Objblock))
        .or_else(|| source.child(at, Kind::DirectiveBlock));
    source.line(body.unwrap_or_else(|| source.deep_last(at)))
}

fn header_start(source: &Source<'_, '_>, at: Ref, skips: bool) -> u32 {
    let first = source
        .first(at)
        .filter(|first| source.has(*first, Kind::Annotation));
    let after = first.filter(|_| skips).and_then(|first| source.next(first));
    source.line(after.unwrap_or(at))
}
