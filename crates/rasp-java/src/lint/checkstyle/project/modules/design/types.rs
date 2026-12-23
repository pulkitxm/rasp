use super::super::super::super::tree::Kind;
use super::super::super::options::Options;
use super::Check;

#[expect(
    clippy::nonminimal_bool,
    reason = "the written form follows the rule it checks"
)]
pub(super) fn interface_is_type(options: &mut Options<'_>) -> Check {
    let allows_markers = options.flag("allowMarkerInterfaces", true);
    Box::new(move |source, found| {
        for at in source.all(Kind::InterfaceDef) {
            let Some(body) = source.child(at, Kind::Objblock) else {
                continue;
            };
            let is_empty = !source.has(body, Kind::VariableDef);
            if !source.has(body, Kind::MethodDef) && !(is_empty && allows_markers) {
                found.node(source, at, "Give this interface a method, or drop it");
            }
        }
    })
}

pub(super) fn missing_ctor(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for at in source.all(Kind::ClassDef) {
            let has_ctor = source
                .child(at, Kind::Objblock)
                .is_some_and(|body| source.has(body, Kind::CtorDef));
            if !has_ctor && !source.has_modifier(at, Kind::Abstract) {
                found.node(source, at, "Declare a constructor in this class");
            }
        }
    })
}

pub(super) fn hide_utility_class_constructor(options: &mut Options<'_>) -> Check {
    let ignored = options.words("ignoreAnnotatedBy", "");
    Box::new(move |source, found| {
        for at in source.all(Kind::ClassDef) {
            if source.has_modifier(at, Kind::Abstract)
                || source.has_modifier(at, Kind::LiteralStatic)
                || source.has(at, Kind::ExtendsClause)
                || source.is_annotated(at, &ignored)
            {
                continue;
            }
            let Some(body) = source.child(at, Kind::Objblock) else {
                continue;
            };
            let mut has_member = false;
            let mut is_utility = true;
            let mut is_hidden = None;
            for member in source.children(body) {
                let is_private = source.has_modifier(member, Kind::LiteralPrivate);
                match source.kind(member) {
                    Kind::MethodDef | Kind::VariableDef => {
                        is_utility &= source.has_modifier(member, Kind::LiteralStatic);
                        has_member |= !is_private;
                    }
                    Kind::CtorDef => {
                        let hides =
                            is_private || source.has_modifier(member, Kind::LiteralProtected);
                        is_hidden = Some(is_hidden.unwrap_or(true) && hides);
                    }
                    _ => {}
                }
            }
            if is_utility && has_member && is_hidden != Some(true) {
                found.node(source, at, "Hide the constructor of this utility class");
            }
        }
    })
}

pub(super) fn one_top_level_class(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        let root = source.tree.root();
        if source.kind(root) != Kind::CompilationUnit {
            return;
        }
        let types = || {
            source.children(root).filter(|at| {
                matches!(
                    source.kind(*at),
                    Kind::ClassDef
                        | Kind::InterfaceDef
                        | Kind::EnumDef
                        | Kind::RecordDef
                        | Kind::AnnotationDef
                )
            })
        };
        let public = types().find(|at| source.has_modifier(*at, Kind::LiteralPublic));
        let main = public.or_else(|| types().next());
        for at in types().filter(|at| Some(*at) != main) {
            found.node(source, at, "Move this type into a file of its own");
        }
    })
}
