use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("file_name_no_space", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let Some(name) = file.path.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    let excluded = options.strings("excluded").unwrap_or_default();
    let has_space = name.chars().any(char::is_whitespace);
    if has_space && !excluded.iter().any(|excluded| excluded == name) {
        report.line(1, "File name should not contain any whitespace");
    }
}
