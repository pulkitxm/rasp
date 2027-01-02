use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::{Layout, Report};
use crate::syntax::{
    ArrayElementListSyntax, DictionaryElementListSyntax, Syntax, SyntaxCollection, TokenSyntax,
};

pub const RULE: Rule = Rule::warning("trailing_comma", check);

const FORBIDDEN: &str = "Collection literals should not have trailing commas";
const MANDATORY: &str = "Multi-line collection literals should have trailing commas";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let is_mandatory = options.bool("mandatory_comma", false);
    for list in file.nodes::<ArrayElementListSyntax<'_>>() {
        if let Some(last) = list.last() {
            check_list(file, *list, last.trailing_comma(), is_mandatory, report);
        }
    }
    for list in file.nodes::<DictionaryElementListSyntax<'_>>() {
        if let Some(last) = list.last() {
            check_list(file, *list, last.trailing_comma(), is_mandatory, report);
        }
    }
}

fn check_list(
    file: &File<'_>,
    list: Syntax<'_>,
    comma: Option<TokenSyntax<'_>>,
    is_mandatory: bool,
    report: &mut Report<'_, '_>,
) {
    let end = list.end_position_before_trailing_trivia();
    match comma {
        Some(comma) if !is_mandatory => {
            let position = comma.start_position();
            report.at(position, FORBIDDEN);
            if is_last_on_its_line(file, comma) {
                report.accept_from_formatter(position, Layout::Always);
            }
            report.edit(position, position..end, "");
        }
        None if is_mandatory
            && file.line_number(list.start_position()) != file.line_number(end) =>
        {
            report.at(end, MANDATORY);
            report.edit(end, end..end, ",");
        }
        _ => {}
    }
}

fn is_last_on_its_line(file: &File<'_>, comma: TokenSyntax<'_>) -> bool {
    comma.next_token().is_some_and(|next| {
        file.line_number(next.start_position()) != file.line_number(comma.start_position())
    })
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    #[test]
    fn comments_around_a_removed_comma_stay() {
        let source = "let a = [1 /* a */ , // b\n]\n";
        assert_eq!(
            fixed("trailing_comma", "", source),
            "let a = [1 /* a */  // b\n]\n"
        );
    }

    #[test]
    fn a_mandatory_comma_is_added_only_to_literals_over_several_lines() {
        let options = "trailing_comma: {mandatory_comma: true}";
        let source = "let a = [1, 2]\nlet b = [\n  1: 2,\n  3: 4 // c\n]\nlet c = [\n  1, 2\n]\n";
        assert_eq!(positions("trailing_comma", options, source), [(4, Some(7))]);
        assert_eq!(
            fixed("trailing_comma", options, source),
            source.replace("4 //", "4, //")
        );
    }
}
