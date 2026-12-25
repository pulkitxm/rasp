use super::file::{File, end_of_blanks};
use super::report::Report;
use crate::syntax::DeclModifierSyntax;

pub fn remove_modifier(
    modifier: DeclModifierSyntax<'_>,
    file: &File<'_>,
    report: &mut Report<'_, '_>,
) {
    let start = modifier.start_position();
    let end = end_of_blanks(file.source, modifier.end_position_before_trailing_trivia());
    report.edit(start, start..end, "");
}
