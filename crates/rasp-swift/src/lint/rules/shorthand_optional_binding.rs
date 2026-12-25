use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::swift_version;
use crate::syntax::{
    DeclReferenceExprSyntax, IdentifierPatternSyntax, OptionalBindingConditionSyntax,
};

const FIRST_VERSION: (u32, u32) = (5, 7);

pub const RULE: Rule = Rule::warning("shorthand_optional_binding", check)
    .opt_in()
    .with_aliases(&["if_let_shadowing"]);

const REASON: &str = "Use shorthand syntax for optional binding";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let mut has_the_shorthand = None;
    for binding in file.nodes::<OptionalBindingConditionSyntax<'_>>() {
        let Some(name) = binding.pattern().as_::<IdentifierPatternSyntax<'_>>() else {
            continue;
        };
        let Some(initializer) = binding.initializer() else {
            continue;
        };
        let Some(value) = initializer
            .value()
            .as_::<DeclReferenceExprSyntax<'_>>()
            .filter(|value| value.base_name().text() == name.identifier().text())
        else {
            continue;
        };
        let position = binding.start_position();
        report.at(position, REASON);
        let start = initializer.previous_token().map_or(position, |token| {
            token.end_position_before_trailing_trivia()
        });
        let end = initializer.end_position_before_trailing_trivia();
        if value.module_selector().is_none()
            && file.comments_between(start, end).is_empty()
            && *has_the_shorthand
                .get_or_insert_with(|| swift_version::is_at_least(file.path, FIRST_VERSION))
        {
            report.edit(position, start..end, "");
        }
    }
}
