use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::{Layout, Report};
use crate::syntax::{
    ClosureExprSyntax, ClosureParameterClauseSyntax, ClosureShorthandParameterListSyntax,
    ClosureSignatureSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("closure_parameter_position", check);

const REASON: &str = "Closure parameters should be on the same line as opening brace";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let keeps_breaks = file.written.settings().respects_existing_line_breaks;
    for closure in file.nodes::<ClosureExprSyntax<'_>>() {
        let Some(signature) = closure.signature() else {
            continue;
        };
        let brace = closure.left_brace().start_position();
        let line = file.line_number(brace);
        let starts_below = file.line_number(signature.start_position()) != line;
        for position in names(signature) {
            if file.line_number(position) != line {
                report.at(position, REASON);
                if starts_below {
                    let layout = if keeps_breaks {
                        Layout::Always
                    } else {
                        Layout::Kept(brace..position)
                    };
                    report.accept_from_formatter(position, layout);
                }
            }
        }
    }
}

fn names(signature: ClosureSignatureSyntax<'_>) -> Vec<usize> {
    let mut found = Vec::new();
    if let Some(capture) = signature.capture() {
        found.extend(
            capture
                .items()
                .iter()
                .map(|item| item.name().start_position()),
        );
    }
    let Some(clause) = signature.parameter_clause() else {
        return found;
    };
    if let Some(list) = clause.as_::<ClosureShorthandParameterListSyntax<'_>>() {
        found.extend(list.iter().map(|parameter| parameter.start_position()));
    }
    if let Some(clause) = clause.as_::<ClosureParameterClauseSyntax<'_>>() {
        found.extend(
            clause
                .parameters()
                .iter()
                .map(|parameter| parameter.start_position()),
        );
    }
    found
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::positions;

    #[test]
    fn captures_and_parameters_are_found_by_name() {
        let source = "a { [weak b, unowned(safe) c = d,\n  e = f,\n  weak g] (h i: J,\n  @K l m: N) -> O in p }\n";
        assert_eq!(
            positions("closure_parameter_position", "", source),
            [(2, Some(3)), (3, Some(8)), (3, Some(12)), (4, Some(3))]
        );
    }
}
