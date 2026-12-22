use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::SwitchCaseSyntax;

pub const RULE: Rule = Rule::warning("switch_case_on_newline", check).opt_in();

const REASON: &str = "Cases inside a switch should always be on a newline";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for case in file.nodes::<SwitchCaseSyntax<'_>>() {
        let Some(statement) = case.statements().first_token() else {
            continue;
        };
        let label_end = case.label().end_position_before_trailing_trivia();
        if file.line_number(label_end) == file.line_number(statement.start_position()) {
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
}
