use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClosureParameterClauseSyntax, ClosureParameterSyntax, ClosureSignatureSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("unneeded_parentheses_in_closure_argument", check).opt_in();

const REASON: &str = "Parentheses are not needed when declaring closure arguments";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for signature in file.nodes::<ClosureSignatureSyntax<'_>>() {
        let Some(clause) = signature
            .parameter_clause()
            .and_then(|clause| clause.as_::<ClosureParameterClauseSyntax<'_>>())
        else {
            continue;
        };
        let parameters = clause.parameters();
        if parameters.is_empty()
            || parameters
                .iter()
                .any(|parameter| parameter.type_().is_some())
        {
            continue;
        }
        report.at(clause.start_position(), REASON);
        if parameters.iter().all(is_plain) {
            remove_parentheses(file, clause, report);
        }
    }
}

fn is_plain(parameter: ClosureParameterSyntax<'_>) -> bool {
    parameter.attributes().is_empty()
        && parameter.modifiers().is_empty()
        && parameter.second_name().is_none()
        && parameter.ellipsis().is_none()
}

fn remove_parentheses(
    file: &File<'_>,
    clause: ClosureParameterClauseSyntax<'_>,
    report: &mut Report<'_, '_>,
) {
    let start = clause.start_position();
    let before = clause.previous_token().map_or(clause.position(), |token| {
        token.end_position_before_trailing_trivia()
    });
    if file
        .comments_between(before, clause.end_position())
        .is_empty()
    {
        report.edit(
            start,
            clause.position()..clause.end_position(),
            joined_names(file, clause),
        );
        return;
    }
    let end = clause.end_position_before_trailing_trivia();
    let mut opening = start..clause.parameters().start_position();
    if !file.comments_between(opening.start, opening.end).is_empty() {
        opening.end = start + 1;
    }
    let last = clause.parameters().last();
    let names_end = last.map_or(opening.end, |last| {
        last.first_name().end_position_before_trailing_trivia()
    });
    let mut closing = names_end..end;
    if !file.comments_between(closing.start, closing.end).is_empty() {
        closing.start = end - 1;
    }
    report.edit(start, opening, "");
    for parameter in clause.parameters().iter() {
        let comma_end = parameter.end_position_before_trailing_trivia();
        if parameter.trailing_comma().is_some()
            && comma_end < closing.start
            && !file.source[comma_end..].starts_with(char::is_whitespace)
        {
            report.edit(start, comma_end..comma_end, " ");
        }
    }
    let is_spaced = file.source[end..].starts_with(char::is_whitespace);
    report.edit(start, closing, if is_spaced { "" } else { " " });
}

fn joined_names(file: &File<'_>, clause: ClosureParameterClauseSyntax<'_>) -> String {
    let mut text = String::new();
    for (index, parameter) in clause.parameters().iter().enumerate() {
        if index > 0 {
            text.push_str(", ");
        }
        let name = parameter.first_name();
        let end = if parameter.trailing_comma().is_some() {
            name.end_position()
        } else {
            name.end_position_before_trailing_trivia()
        };
        text.push_str(&file.source[name.position()..end]);
    }
    text.push(' ');
    text
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_names_and_comments() {
        assert_eq!(
            fixed(
                "unneeded_parentheses_in_closure_argument",
                "a { (_ b) in c }"
            ),
            "a { (_ b) in c }"
        );
        assert_eq!(
            fixed(
                "unneeded_parentheses_in_closure_argument",
                "a { (b /* why */) in c }"
            ),
            "a { b /* why */ in c }"
        );
    }
}
