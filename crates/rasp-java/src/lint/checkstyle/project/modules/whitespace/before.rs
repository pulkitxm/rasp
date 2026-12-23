use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::project::source::Source;
use crate::lint::checkstyle::tree::{Kind, Ref};
use crate::lint::checkstyle::whitespace::case_colon;

pub(super) fn no_whitespace_before(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::Comma,
            Kind::Semi,
            Kind::PostInc,
            Kind::PostDec,
            Kind::Ellipsis,
            Kind::LabeledStat,
        ],
        &[
            Kind::Dot,
            Kind::GenericStart,
            Kind::GenericEnd,
            Kind::MethodRef,
        ],
    );
    let allows_break = options.flag("allowLineBreaks", false);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if !kinds.has(source.kind(at)) || is_empty_part(source, at) {
                continue;
            }
            let start = source.start(at);
            let is_bad = if source.starts_line(start) {
                !allows_break
            } else {
                source.is_spaced_before(start)
            };
            if is_bad {
                found.node(
                    source,
                    at,
                    format!("Remove the space before `{}`", source.text(at)),
                );
            }
        }
    })
}

fn is_empty_part(source: &Source<'_, '_>, at: Ref) -> bool {
    source.kind(at) == Kind::Semi
        && source.previous(at).is_some_and(|before| {
            matches!(source.kind(before), Kind::ForInit | Kind::ForCondition)
                && source.first(before).is_none()
        })
}

pub(super) fn no_whitespace_before_colon(_: &mut Options<'_>) -> Check {
    Box::new(|_, found| found.run(case_colon))
}
