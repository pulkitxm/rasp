use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::pattern::Pattern;
use super::super::super::source::Source;

const NAMES: &str = "^.*Exception$|^.*Error$|^.*Throwable$";

pub(super) fn mutable_exception(options: &mut Options<'_>) -> Check {
    let own = options.pattern("format", NAMES);
    let extended = options.pattern("extendedClassNameFormat", NAMES);
    Box::new(move |source, found| {
        let mut open = vec![(source.tree.root(), false)];
        while let Some((at, mut is_exception)) = open.pop() {
            match source.kind(at) {
                Kind::ClassDef => {
                    is_exception = own.finds(source.name(at)) && extends(source, at, &extended);
                }
                Kind::VariableDef if is_exception && is_open_field(source, at) => {
                    let message = format!("Make the field `{}` final", source.name(at));
                    found.node(source, at, message);
                }
                _ => {}
            }
            open.extend(source.children(at).map(|child| (child, is_exception)));
        }
    })
}

fn extends(source: &Source<'_, '_>, class: Ref, names: &Pattern) -> bool {
    source
        .child(class, Kind::ExtendsClause)
        .is_some_and(|clause| names.is_match(source.text(source.deep_last(clause))))
}

fn is_open_field(source: &Source<'_, '_>, variable: Ref) -> bool {
    source.parent_kind(variable) == Some(Kind::Objblock)
        && !source.has_modifier(variable, Kind::Final)
}

pub(super) fn throws_count(options: &mut Options<'_>) -> Check {
    let most = options.number("max", 4);
    let ignores_private = options.flag("ignorePrivateMethods", true);
    let overrides = ["Override".to_owned(), "java.lang.Override".to_owned()];
    Box::new(move |source, found| {
        for throws in source.all(Kind::LiteralThrows) {
            let Some(method) = source.parent(throws) else {
                continue;
            };
            let is_ignored = source.is_annotated(method, &overrides)
                || (ignores_private && source.has_modifier(method, Kind::LiteralPrivate));
            let count = source.count(throws, Kind::Comma) + 1;
            if count > most && !is_ignored {
                found.node(
                    source,
                    throws,
                    format!("Throw fewer than {count} exceptions"),
                );
            }
        }
    })
}
