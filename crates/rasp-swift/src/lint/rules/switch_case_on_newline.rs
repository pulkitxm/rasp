use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::SwitchCaseSyntax;

pub const RULE: Rule = Rule::warning("switch_case_on_newline", check).opt_in();

const REASON: &str = "Cases inside a switch should always be on a newline";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for case in file.nodes::<SwitchCaseSyntax<'_>>() {
        let label_end = case.label().end_position_before_trailing_trivia();
        let label_line = file.line_number(label_end);
        if case
            .statements()
            .first_token()
            .is_none_or(|token| file.line_number(token.start_position()) == label_line)
        {
            report.at(case.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "switch_case_on_newline";

    #[test]
    fn the_line_of_the_colon_counts() {
        assert_marked(
            RULE,
            "",
            "switch a {\n↓case b,\n     c: d\ncase e: // f\n  g\n↓@unknown default: { h }()\n}",
        );
    }

    #[test]
    fn a_case_without_statements_is_reported() {
        assert_marked(RULE, "", "switch a {\n↓case b:\ncase c:\n  d\n}");
    }
}
