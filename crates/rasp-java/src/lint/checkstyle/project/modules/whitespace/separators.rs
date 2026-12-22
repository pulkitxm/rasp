use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::whitespace::{generic_spaces, single_spaces};

pub fn generic_whitespace(_: &mut Options<'_>) -> Check {
    Box::new(|_, found| found.run(generic_spaces))
}

pub fn single_space_separator(options: &mut Options<'_>) -> Check {
    if options.flag("validateComments", false) {
        options.refuse("validateComments");
    }
    Box::new(|_, found| found.run(single_spaces))
}
