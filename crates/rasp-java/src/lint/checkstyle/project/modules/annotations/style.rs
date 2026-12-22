use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Expanded,
    Compact,
    CompactNoArray,
    Ignore,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Policy {
    Always,
    Never,
    Ignore,
}

const POLICIES: [(&str, Policy); 3] = [
    ("always", Policy::Always),
    ("never", Policy::Never),
    ("ignore", Policy::Ignore),
];

pub(super) fn annotation_use_style(options: &mut Options<'_>) -> Check {
    let styles = [
        ("expanded", Style::Expanded),
        ("compact", Style::Compact),
        ("compact_no_array", Style::CompactNoArray),
        ("ignore", Style::Ignore),
    ];
    let style = options.choice("elementStyle", Style::CompactNoArray, &styles);
    let parens = options.choice("closingParens", Policy::Never, &POLICIES);
    let commas = options.choice("trailingArrayComma", Policy::Never, &POLICIES);
    Box::new(move |source, found| {
        for at in source.all(Kind::Annotation) {
            if let Some(message) = style_message(source, at, style) {
                found.node(source, at, message);
            }
            if let Some(message) = paren_message(source, at, parens) {
                found.node(source, at, message);
            }
            for array in arrays(source, at) {
                let Some(end) = source.last(array) else {
                    continue;
                };
                let comma = source
                    .previous(end)
                    .filter(|last| source.kind(*last) == Kind::Comma);
                match (commas, comma) {
                    (Policy::Always, None) => {
                        found.node(source, end, "Add a comma after the last element");
                    }
                    (Policy::Never, Some(comma)) => {
                        found.node(source, comma, "Remove the comma after the last element");
                    }
                    _ => {}
                }
            }
        }
    })
}

fn style_message(source: &Source<'_, '_>, at: Ref, style: Style) -> Option<&'static str> {
    let pairs = source.count(at, Kind::AnnotationMemberValuePair);
    match style {
        Style::Expanded => {
            let is_compact = pairs == 0 && has_arguments(source, at) == Some(true);
            is_compact.then_some("Write the element name, as in `value = 1`")
        }
        Style::Compact => {
            let pair = source.child(at, Kind::AnnotationMemberValuePair)?;
            let is_value = pairs == 1 && source.name(pair) == "value";
            is_value.then_some("Leave out `value =`")
        }
        Style::CompactNoArray => arrays(source, at)
            .any(|array| source.count(array, Kind::Expr) == 1)
            .then_some("Leave out the braces around a single element"),
        Style::Ignore => None,
    }
}

fn paren_message(source: &Source<'_, '_>, at: Ref, parens: Policy) -> Option<&'static str> {
    match (parens, has_arguments(source, at)) {
        (Policy::Always, None) => Some("Add `()` to this annotation"),
        (Policy::Never, Some(false)) => Some("Remove the empty `()`"),
        _ => None,
    }
}

fn has_arguments(source: &Source<'_, '_>, at: Ref) -> Option<bool> {
    let open = source.child(at, Kind::Lparen)?;
    Some(!source.is(source.next(open), Kind::Rparen))
}

fn arrays(source: &Source<'_, '_>, at: Ref) -> impl Iterator<Item = Ref> {
    let pairs = source
        .children(at)
        .filter(|child| source.kind(*child) == Kind::AnnotationMemberValuePair);
    let holders = std::iter::once(at).chain(pairs);
    holders
        .flat_map(|holder| source.children(holder))
        .filter(|child| source.kind(*child) == Kind::AnnotationArrayInit)
}
