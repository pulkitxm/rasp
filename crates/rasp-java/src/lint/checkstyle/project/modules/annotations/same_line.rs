use super::super::super::super::tree::Kind;
use super::super::super::Check;
use super::super::super::options::Options;

const TARGETS: [Kind; 8] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::MethodDef,
    Kind::CtorDef,
    Kind::VariableDef,
    Kind::RecordDef,
    Kind::CompactCtorDef,
];

const MORE: [Kind; 9] = [
    Kind::AnnotationDef,
    Kind::AnnotationFieldDef,
    Kind::ParameterDef,
    Kind::Typecast,
    Kind::LiteralThrows,
    Kind::ImplementsClause,
    Kind::TypeArgument,
    Kind::LiteralNew,
    Kind::Dot,
];

pub(super) fn annotation_on_same_line(options: &mut Options<'_>) -> Check {
    let tokens = options.tokens(&TARGETS, &MORE);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if !tokens.has(source.kind(at)) {
                continue;
            }
            let cast = source.child(at, Kind::Type);
            let owner = cast.filter(|_| source.kind(at) == Kind::Typecast);
            let owner = owner.unwrap_or(at);
            let list = source
                .child(owner, Kind::Modifiers)
                .or_else(|| source.child(owner, Kind::Annotations));
            let Some(list) = list else {
                continue;
            };
            let Some(target) = source.next(list) else {
                continue;
            };
            let line = source.line(target);
            for annotation in source.children(list) {
                if source.kind(annotation) == Kind::Annotation && source.line(annotation) != line {
                    let message = "Put the annotation on the line of its target";
                    found.node(source, annotation, message);
                }
            }
        }
    })
}
