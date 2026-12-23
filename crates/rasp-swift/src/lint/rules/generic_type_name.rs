use super::Rule;
use crate::lint::file::File;
use crate::lint::names::{Limits, NameOptions};
use crate::lint::options::{Levels, Options};
use crate::lint::report::Report;
use crate::syntax::{GenericParameterSyntax, Keyword};

pub const RULE: Rule = Rule::warning("generic_type_name", check);

const LIMITS: Limits = Limits {
    min: Levels {
        warning: 1,
        error: Some(0),
    },
    max: Levels {
        warning: 20,
        error: Some(1000),
    },
    excluded: &[],
};

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    options.check_levels("min_length");
    options.check_levels("max_length");
    _ = options.severity_of("unallowed_symbols_severity");
    let options = NameOptions::new(options, &LIMITS);
    for parameter in file.nodes::<GenericParameterSyntax<'_>>() {
        let is_value = parameter
            .specifier()
            .is_some_and(|specifier| specifier.is_keyword(Keyword::Let));
        let name = parameter.name();
        if !is_value && !options.excludes(name.text()) {
            options.check_type_name(
                "Generic type",
                parameter.start_position(),
                name.text(),
                report,
            );
        }
    }
}
