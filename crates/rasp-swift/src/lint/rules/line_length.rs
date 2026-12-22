use super::Rule;
use crate::characters::character_count;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("line_length", check);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let levels = options.levels(120, Some(200));
    for line in &file.lines {
        let length = character_count(line.text);
        if let Some((severity, limit)) = levels.severity_above(length) {
            report.at_with(
                line.start,
                severity,
                format!(
                    "Line should be {limit} characters or less; currently it has {length} characters"
                ),
            );
        }
    }
}
