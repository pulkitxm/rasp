use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

pub(super) fn array_trailing_comma(options: &mut Options<'_>) -> Check {
    let always = options.flag("alwaysDemandTrailingComma", false);
    Box::new(move |source, found| {
        for array in source.all(Kind::ArrayInit) {
            let last = source.last(array).and_then(|end| source.previous(end));
            let Some(last) = last.filter(|last| source.kind(*last) != Kind::Comma) else {
                continue;
            };
            if always || stands_alone(source, array, last) {
                found.node(source, last, "End the last element with a comma");
            }
        }
    })
}

fn stands_alone(source: &Source<'_, '_>, array: Ref, last: Ref) -> bool {
    let line = source.line(last);
    let end = source.last(array).map(|end| source.line(end));
    source.line(array) != line && end != Some(line)
}

pub(super) fn no_array_trailing_comma(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for array in source.all(Kind::ArrayInit) {
            let last = source.last(array).and_then(|end| source.previous(end));
            if let Some(comma) = last.filter(|last| source.kind(*last) == Kind::Comma) {
                found.node(source, comma, "Remove the comma after the last element");
            }
        }
    })
}

pub(super) fn no_enum_trailing_comma(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for owner in source.all(Kind::EnumDef) {
            let Some(block) = source.child(owner, Kind::Objblock) else {
                continue;
            };
            for comma in source.children(block) {
                let ends = source
                    .next(comma)
                    .is_some_and(|after| matches!(source.kind(after), Kind::Semi | Kind::Rcurly));
                if ends && source.kind(comma) == Kind::Comma {
                    found.node(source, comma, "Remove the comma after the last constant");
                }
            }
        }
    })
}
