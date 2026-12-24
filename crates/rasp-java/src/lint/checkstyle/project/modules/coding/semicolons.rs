use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

const MESSAGE: &str = "Remove this `;`";

const TYPES: [Kind; 5] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::AnnotationDef,
    Kind::RecordDef,
];

const MEMBERS: [Kind; 13] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::AnnotationDef,
    Kind::VariableDef,
    Kind::AnnotationFieldDef,
    Kind::StaticInit,
    Kind::InstanceInit,
    Kind::CtorDef,
    Kind::MethodDef,
    Kind::EnumConstantDef,
    Kind::CompactCtorDef,
    Kind::RecordDef,
];

pub(super) fn after_outer_type(options: &mut Options<'_>) -> Check {
    let tokens = options.tokens(&TYPES, &[]);
    Box::new(move |source, found| {
        let root = source.tree.root();
        if source.kind(root) != Kind::CompilationUnit {
            return;
        }
        for semicolon in source.children(root) {
            let previous = source.previous(semicolon);
            if source.kind(semicolon) == Kind::Semi
                && previous.is_some_and(|previous| tokens.has(source.kind(previous)))
            {
                found.node(source, semicolon, MESSAGE);
            }
        }
    })
}

pub(super) fn after_member(options: &mut Options<'_>) -> Check {
    let tokens = options.tokens(&MEMBERS, &[]);
    Box::new(move |source, found| {
        for semicolon in source.all(Kind::Semi) {
            let is_extra =
                extra_after(source, semicolon).is_some_and(|owner| tokens.has(source.kind(owner)));
            if is_extra {
                found.node(source, semicolon, MESSAGE);
            }
        }
    })
}

fn extra_after(source: &Source<'_, '_>, semicolon: Ref) -> Option<Ref> {
    let body = source.parent(semicolon)?;
    if !matches!(
        source.kind(body),
        Kind::Objblock | Kind::CompactCompilationUnit
    ) {
        return None;
    }
    let previous = source.previous(semicolon)?;
    match source.kind(previous) {
        Kind::Lcurly => source.parent(body).filter(|owner| {
            TYPES.contains(&source.kind(*owner)) && source.kind(*owner) != Kind::EnumDef
        }),
        Kind::Semi => source
            .previous(previous)
            .filter(|constant| source.kind(*constant) == Kind::EnumConstantDef),
        Kind::EnumConstantDef => None,
        Kind::VariableDef => source.has(previous, Kind::Semi).then_some(previous),
        _ => Some(previous),
    }
}

pub(super) fn in_enumeration(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for declaration in source.all(Kind::EnumDef) {
            let Some(body) = source.child(declaration, Kind::Objblock) else {
                continue;
            };
            let has_members = source.children(body).any(|at| {
                !matches!(
                    source.kind(at),
                    Kind::Lcurly | Kind::Rcurly | Kind::Semi | Kind::Comma | Kind::EnumConstantDef
                )
            });
            for semicolon in source.children(body) {
                let is_repeated = source.is(source.previous(semicolon), Kind::Semi);
                if source.kind(semicolon) == Kind::Semi && (is_repeated || !has_members) {
                    found.node(source, semicolon, MESSAGE);
                }
            }
        }
    })
}

pub(super) fn in_resources(options: &mut Options<'_>) -> Check {
    let allows_wrapped = options.flag("allowWhenNoBraceAfterSemicolon", true);
    Box::new(move |source, found| {
        for resources in source.all(Kind::ResourceSpecification) {
            for semicolon in source.children(resources) {
                let is_wrapped = source
                    .next(semicolon)
                    .is_some_and(|end| source.line(end) != source.line(semicolon));
                if source.kind(semicolon) == Kind::Semi && !(allows_wrapped && is_wrapped) {
                    found.node(source, semicolon, MESSAGE);
                }
            }
        }
    })
}
