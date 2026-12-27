use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::{Found, Source};

const TARGETS: [Kind; 11] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::PackageDef,
    Kind::EnumConstantDef,
    Kind::EnumDef,
    Kind::MethodDef,
    Kind::CtorDef,
    Kind::VariableDef,
    Kind::RecordDef,
    Kind::CompactCtorDef,
    Kind::ModuleDef,
];

#[derive(Clone, Copy)]
struct Allowed {
    many: bool,
    with_values: bool,
    plain: bool,
}

pub(super) fn annotation_location(options: &mut Options<'_>) -> Check {
    let allowed = Allowed {
        many: options.flag("allowSamelineMultipleAnnotations", false),
        with_values: options.flag("allowSamelineParameterizedAnnotation", false),
        plain: options.flag("allowSamelineSingleParameterlessAnnotation", true),
    };
    let more = [Kind::AnnotationDef, Kind::AnnotationFieldDef];
    let tokens = options.tokens(&TARGETS, &more);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if tokens.has(source.kind(at)) && !is_local(source, at) {
                check(source, at, allowed, found);
            }
        }
    })
}

fn is_local(source: &Source<'_, '_>, at: Ref) -> bool {
    source.kind(at) == Kind::VariableDef
        && !matches!(
            source.parent_kind(at),
            Some(Kind::Objblock | Kind::CompactCompilationUnit)
        )
}

fn check(source: &Source<'_, '_>, at: Ref, allowed: Allowed, found: &mut Found<'_>) {
    let list = source
        .child(at, Kind::Modifiers)
        .or_else(|| source.child(at, Kind::Annotations));
    let annotations: Vec<Ref> = list
        .map(|list| source.children(list))
        .into_iter()
        .flatten()
        .take_while(|child| source.kind(*child) == Kind::Annotation)
        .collect();
    let Some(first) = annotations.first() else {
        return;
    };
    let indent = source.raw_column(source.start(*first));
    let mut line_before = None;
    for annotation in annotations {
        let start = source.start(annotation);
        let line = source.file.line(start);
        let after_other = line_before == Some(line);
        line_before = Some(line);
        let next = next_line(source, annotation);
        let is_allowed = if has_value(source, annotation) {
            allowed.with_values
        } else {
            allowed.plain
        };
        let shares_line = after_other || (next == Some(line) && !is_allowed);
        if shares_line && !allowed.many {
            found.node(source, annotation, "Put the annotation on its own line");
        } else if !after_other && source.raw_column(start) != indent {
            found.node(
                source,
                annotation,
                "Indent the annotation like the first one",
            );
        }
    }
}

fn next_line(source: &Source<'_, '_>, annotation: Ref) -> Option<u32> {
    let list = source.parent(annotation)?;
    if source.next(annotation).is_none()
        && let Some(after) = source.next(list)
        && source.kind(after) == Kind::Type
    {
        return Some(source.line(after));
    }
    let end = source.end(source.deep_last(annotation));
    source
        .file
        .next(end)
        .map(|next| source.file.line(next.start))
}

fn has_value(source: &Source<'_, '_>, annotation: Ref) -> bool {
    source.has(annotation, Kind::Expr) || source.has(annotation, Kind::AnnotationMemberValuePair)
}
