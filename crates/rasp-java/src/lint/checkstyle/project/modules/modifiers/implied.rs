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
                    Kind::VariableDef => missing_of(source, member, &fields),
                    Kind::ClassDef | Kind::InterfaceDef | Kind::EnumDef => {
                        missing_of(source, member, &types)
                    }
                    Kind::MethodDef => method(source, member, needs_public, needs_abstract),
                    _ => Vec::new(),
                };
                for word in missing {
                    let message = format!("Write the implied modifier `{word}`");
                    found.node(source, member, message);
                }
            }
        }
    })
}

fn missing_of(source: &Source<'_, '_>, member: Ref, needs: &Needs) -> Vec<&'static str> {
    let missing = needs
        .iter()
        .filter(|(kind, _)| !source.has_modifier(member, *kind));
    missing.map(|(_, word)| *word).collect()
}

fn method(
    source: &Source<'_, '_>,
    method: Ref,
    needs_public: bool,
    needs_abstract: bool,
) -> Vec<&'static str> {
    let has = |kind| source.has_modifier(method, kind);
    if has(Kind::LiteralPrivate) {
        return Vec::new();
    }
    let has_body = has(Kind::LiteralDefault) || has(Kind::LiteralStatic);
    let is_public = !needs_public || has(Kind::LiteralPublic);
    let is_abstract = !needs_abstract || has_body || has(Kind::Abstract);
    let missing = [(is_public, "public"), (is_abstract, "abstract")];
    let missing = missing.into_iter().filter(|(is_there, _)| !is_there);
    missing.map(|(_, word)| word).collect()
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
