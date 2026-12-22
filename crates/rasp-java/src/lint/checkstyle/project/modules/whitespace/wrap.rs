use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::project::source::Source;
use crate::lint::checkstyle::tree::{Kind, Ref};

fn wants_end(options: &mut Options<'_>, default: bool) -> bool {
    options.choice("option", default, &[("nl", false), ("eol", true)])
}

pub fn operator_wrap(options: &mut Options<'_>) -> Check {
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
        for at in source.tree.walk() {
            let is_case = matches!(
                source.parent_kind(at),
                Some(Kind::LiteralCase | Kind::LiteralDefault)
            );
            if !kinds.has(source.kind(at)) || is_case && source.kind(at) == Kind::Colon {
                continue;
            }
            let line = source.line(at);
            let before = source.file.previous(source.start(at));
            let is_alone = before.is_some_and(|before| source.file.line(before.end) < line);
            let is_bad = if wants_end {
                is_alone
            } else {
                !is_alone && operand_line(source, at).is_some_and(|next| next > line)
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

fn operand_line(source: &Source<'_, '_>, at: Ref) -> Option<u32> {
    let next = source.file.next(source.end(at))?;
    Some(source.file.line(next.start))
}

pub fn separator_wrap(options: &mut Options<'_>) -> Check {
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

pub fn no_line_wrap(options: &mut Options<'_>) -> Check {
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
        .or_else(|| source.child(at, Kind::Objblock));
    source.line(body.unwrap_or_else(|| source.deep_last(at)))
}

fn header_start(source: &Source<'_, '_>, at: Ref, skips: bool) -> u32 {
    let modifiers = source.child(at, Kind::Modifiers).filter(|_| skips);
    let after = modifiers.and_then(|modifiers| source.next(modifiers));
    source.line(after.unwrap_or(at))
}
