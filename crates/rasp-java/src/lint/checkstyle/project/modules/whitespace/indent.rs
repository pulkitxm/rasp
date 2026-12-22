use crate::lint::checkstyle::indentation::{Steps, check};
use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;

pub fn indentation(options: &mut Options<'_>) -> Check {
    let by = Steps {
        basic: offset(options, "basicOffset", 4),
        brace: offset(options, "braceAdjustment", 0),
        case: offset(options, "caseIndent", 4),
        throws: offset(options, "throwsIndent", 4),
        wrap: offset(options, "lineWrappingIndentation", 4),
        array: offset(options, "arrayInitIndent", 4),
        strict: options.flag("forceStrictCondition", false),
    };
    Box::new(move |source, found| found.append(|findings| check(source.file, by, findings)))
}

fn offset(options: &mut Options<'_>, name: &'static str, default: usize) -> i32 {
    let value = options.number(name, default);
    i32::try_from(value).unwrap_or_else(|_| {
        options.refuse(name);
        0
    })
}
