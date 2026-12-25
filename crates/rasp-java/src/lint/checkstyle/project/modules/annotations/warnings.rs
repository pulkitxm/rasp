use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::pattern::Pattern;
use super::super::super::source::{Found, Source};

const TARGETS: [Kind; 14] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::AnnotationDef,
    Kind::AnnotationFieldDef,
    Kind::EnumConstantDef,
    Kind::ParameterDef,
    Kind::VariableDef,
    Kind::MethodDef,
    Kind::CtorDef,
    Kind::CompactCtorDef,
    Kind::RecordDef,
    Kind::PatternVariableDef,
    Kind::ModuleDef,
];

const NAMES: [&str; 2] = ["SuppressWarnings", "java.lang.SuppressWarnings"];

pub(super) fn suppress_warnings(options: &mut Options<'_>) -> Check {
    let format = options.pattern("format", r"^\s*+$");
    let tokens = options.tokens(&TARGETS, &[]);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if !tokens.has(source.kind(at)) {
                continue;
            }
            let named = |name: &&str| {
                source
                    .annotations(at)
                    .find(|annotation| source.annotation_name(*annotation) == *name)
            };
            if let Some(annotation) = NAMES.iter().find_map(named) {
                check(source, annotation, &format, found);
            }
        }
    })
}

fn check(source: &Source<'_, '_>, annotation: Ref, format: &Pattern, found: &mut Found<'_>) {
    let holder = source
        .child(annotation, Kind::AnnotationMemberValuePair)
        .unwrap_or(annotation);
    let array = source.child(holder, Kind::AnnotationArrayInit);
    let list = array.unwrap_or(holder);
    let mut open: Vec<Ref> = source
        .children(list)
        .filter(|child| source.kind(*child) == Kind::Expr)
        .filter_map(|value| source.first(value))
        .collect();
    if open.is_empty() && format.is_match("") {
        let at = array.unwrap_or(annotation);
        found.node(source, at, "Name the warnings to suppress");
    }
    while let Some(value) = open.pop() {
        match source.kind(value) {
            Kind::StringLiteral => {
                let warning = inner(source.text(value));
                if format.is_match(warning) {
                    let message = format!("Do not suppress the warning `{warning}`");
                    found.node(source, value, message);
                }
            }
            Kind::Question => {
                let colon = source.child(value, Kind::Colon);
                open.extend(colon.and_then(|colon| source.previous(colon)));
                open.extend(source.last(value));
            }
            _ => {}
        }
    }
}

fn inner(text: &str) -> &str {
    let text = text.strip_prefix('"').unwrap_or(text);
    text.strip_suffix('"').unwrap_or(text)
}
