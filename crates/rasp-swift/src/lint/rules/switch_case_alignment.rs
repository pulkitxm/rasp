use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::{Layout, Report};
use crate::syntax::{SwitchCaseSyntax, SwitchExprSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("switch_case_alignment", check);

const ALIGNED: &str = "Case statements should vertically aligned with their closing brace";
const INDENTED: &str = "Case statements should be indented within their closing brace";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let are_indented = options.bool("indented_cases", false);
    let ignores_one_liners = options.bool("ignore_one_liners", false);
    let reason = if are_indented { INDENTED } else { ALIGNED };
    for switch in file.nodes::<SwitchExprSyntax<'_>>() {
        let end = file.location(switch.right_brace().start_position());
        let start = file.location(switch.start_position());
        if ignores_one_liners && start.line == end.line {
            continue;
        }
        let cases: Vec<_> = switch
            .cases()
            .iter()
            .filter_map(|case| case.as_::<SwitchCaseSyntax<'_>>())
            .map(|case| case.start_position())
            .collect();
        let columns: Vec<_> = cases
            .iter()
            .map(|case| file.location(*case).character)
            .collect();
        let Some(first) = columns.first() else {
            continue;
        };
        let expected = match (are_indented, *first > end.character) {
            (false, _) => Some(end.character),
            (true, true) => Some(*first),
            (true, false) => None,
        };
        let is_written_below =
            file.written.settings().indent_switch_case_labels && *first > end.character;
        for (case, column) in cases.iter().zip(&columns) {
            if expected != Some(*column) {
                report.at(*case, reason);
                if is_written_below && column == first {
                    report.accept_from_formatter(*case, Layout::Always);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::positions;

    const SOURCE: &str = "switch a {\n  case 1: b\ncase 2: c\n    default: d\n}\n";

    #[test]
    fn cases_align_with_the_closing_brace() {
        assert_eq!(
            positions("switch_case_alignment", "", SOURCE),
            [(2, Some(3)), (4, Some(5))]
        );
    }

    #[test]
    fn indented_cases_align_with_the_first_case() {
        let options = "switch_case_alignment: {indented_cases: true}";
        assert_eq!(
            positions("switch_case_alignment", options, SOURCE),
            [(3, Some(1)), (4, Some(5))]
        );
    }
}
