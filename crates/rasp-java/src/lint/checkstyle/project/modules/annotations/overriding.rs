use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use crate::text::span;

#[expect(
    clippy::nonminimal_bool,
    reason = "the written form follows the rule it checks"
)]
pub(super) fn missing_override(options: &mut Options<'_>) -> Check {
    let is_old = options.flag("javaFiveCompatibility", false);
    let overrides = ["Override".to_owned(), "java.lang.Override".to_owned()];
    Box::new(move |source, found| {
        for method in source.all(Kind::MethodDef) {
            if !doc(source, method).is_some_and(inherits) {
                continue;
            }
            let is_hidden = source.has_modifier(method, Kind::LiteralStatic)
                || source.has_modifier(method, Kind::LiteralPrivate);
            if is_hidden {
                let message = "Remove `{@inheritDoc}`, this method overrides nothing";
                found.node(source, method, message);
            } else if !source.is_annotated(method, &overrides)
                && !(is_old && has_parents(source, method))
            {
                found.node(source, method, "Add `@Override` to this method");
            }
        }
    })
}

fn has_parents(source: &Source<'_, '_>, method: Ref) -> bool {
    let owner = source.parent(method).and_then(|body| source.parent(body));
    owner.is_some_and(|owner| {
        source.kind(owner) == Kind::LiteralNew
            || source.has(owner, Kind::ExtendsClause)
            || source.has(owner, Kind::ImplementsClause)
    })
}

fn doc<'s>(source: &Source<'_, 's>, method: Ref) -> Option<&'s str> {
    let modifiers = source.child(method, Kind::Modifiers)?;
    let first = match source.first(modifiers) {
        Some(modifier) => modifier,
        None => source
            .child(method, Kind::Type)
            .filter(|ty| !source.is(source.first(*ty), Kind::Dot))?,
    };
    source.doc_before(source.leftmost(first))
}

fn inherits(doc: &str) -> bool {
    doc.lines().any(|line| {
        line.match_indices("@inheritDoc").any(|(at, tag)| {
            span(line, 0, at).trim_end().ends_with('{')
                && span(line, at + tag.len(), line.len())
                    .trim_start()
                    .starts_with('}')
        })
    })
}
