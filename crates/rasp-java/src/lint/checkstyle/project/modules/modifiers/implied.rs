use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

type Needs = Vec<(Kind, &'static str)>;

pub(super) fn implied_in_interfaces(options: &mut Options<'_>) -> Check {
    let mut wanted = |name, kind, word| options.flag(name, true).then_some((kind, word));
    let public = (Kind::LiteralPublic, "public");
    let fixed = (Kind::LiteralStatic, "static");
    let fields: Needs = [
        wanted("violateImpliedPublicField", public.0, public.1),
        wanted("violateImpliedStaticField", fixed.0, fixed.1),
        wanted("violateImpliedFinalField", Kind::Final, "final"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let types: Needs = [
        wanted("violateImpliedPublicNested", public.0, public.1),
        wanted("violateImpliedStaticNested", fixed.0, fixed.1),
    ]
    .into_iter()
    .flatten()
    .collect();
    let needs_public = wanted("violateImpliedPublicMethod", public.0, public.1).is_some();
    let needs_abstract =
        wanted("violateImpliedAbstractMethod", Kind::Abstract, "abstract").is_some();
    Box::new(move |source, found| {
        for owner in source.all(Kind::InterfaceDef) {
            let Some(body) = source.child(owner, Kind::Objblock) else {
                continue;
            };
            for member in source.children(body) {
                let missing = match source.kind(member) {
                    Kind::VariableDef => first_missing(source, member, &fields),
                    Kind::ClassDef | Kind::InterfaceDef | Kind::EnumDef => {
                        first_missing(source, member, &types)
                    }
                    Kind::MethodDef => method(source, member, needs_public, needs_abstract),
                    _ => None,
                };
                if let Some(word) = missing {
                    let message = format!("Write the implied modifier `{word}`");
                    found.node(source, member, message);
                }
            }
        }
    })
}

fn first_missing(source: &Source<'_, '_>, member: Ref, needs: &Needs) -> Option<&'static str> {
    let missing = needs
        .iter()
        .find(|(kind, _)| !source.has_modifier(member, *kind));
    missing.map(|(_, word)| *word)
}

fn method(
    source: &Source<'_, '_>,
    method: Ref,
    needs_public: bool,
    needs_abstract: bool,
) -> Option<&'static str> {
    let has = |kind| source.has_modifier(method, kind);
    if has(Kind::LiteralPrivate) {
        return None;
    }
    if needs_public && !has(Kind::LiteralPublic) {
        return Some("public");
    }
    let has_body = has(Kind::LiteralDefault) || has(Kind::LiteralStatic);
    (needs_abstract && !has_body && !has(Kind::Abstract)).then_some("abstract")
}

pub(super) fn implied_in_classes(options: &mut Options<'_>) -> Check {
    let kinds = [
        ("violateImpliedStaticOnNestedEnum", Kind::EnumDef),
        ("violateImpliedStaticOnNestedInterface", Kind::InterfaceDef),
        ("violateImpliedStaticOnNestedRecord", Kind::RecordDef),
    ];
    let kinds: Vec<Kind> = kinds
        .into_iter()
        .filter(|(name, _)| options.flag(name, true))
        .map(|(_, kind)| kind)
        .collect();
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if kinds.contains(&source.kind(at))
                && !source.has_modifier(at, Kind::LiteralStatic)
                && is_in_class(source, at)
            {
                found.node(source, at, "Write the implied modifier `static`");
            }
        }
    })
}

fn is_in_class(source: &Source<'_, '_>, nested: Ref) -> bool {
    if source.parent_kind(nested) == Some(Kind::CompactCompilationUnit) {
        return true;
    }
    let body = source.above(nested, &[Kind::Objblock]);
    body.and_then(|body| source.parent_kind(body))
        .is_some_and(|owner| !matches!(owner, Kind::InterfaceDef | Kind::AnnotationDef))
}
