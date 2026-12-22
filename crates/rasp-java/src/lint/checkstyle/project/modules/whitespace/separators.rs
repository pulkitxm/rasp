use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::project::source::Source;
use crate::lint::checkstyle::tree::{Kind, Ref};
use crate::lint::checkstyle::whitespace::{generic_spaces, single_spaces};

pub fn generic_whitespace(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        found.run(generic_spaces);
        for at in source.tree.walk() {
            if is_bracket(source, at) && is_second_on_line(source, source.start(at)) {
                found.node(source, at, "Remove the space before this");
            }
        }
    })
}

fn is_bracket(source: &Source<'_, '_>, at: Ref) -> bool {
    match source.kind(at) {
        Kind::GenericStart => source.parent_kind(at) == Some(Kind::TypeArguments),
        Kind::GenericEnd => source.char_before(source.start(at)) != Some('>'),
        _ => false,
    }
}

fn is_second_on_line(source: &Source<'_, '_>, at: u32) -> bool {
    source.is_spaced_before(at) && source.char_before(at - 1).is_none()
}

pub fn single_space_separator(options: &mut Options<'_>) -> Check {
    if options.flag("validateComments", false) {
        options.refuse("validateComments");
    }
    Box::new(|_, found| found.run(single_spaces))
}
