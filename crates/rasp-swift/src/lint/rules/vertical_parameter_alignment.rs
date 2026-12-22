use super::Rule;
use crate::characters::character_count;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionParameterListSyntax, SyntaxCollection, SyntaxKind};

pub const RULE: Rule = Rule::warning("vertical_parameter_alignment", check);

const REASON: &str = "Function parameters should be aligned vertically if they're in multiple lines in a declaration";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for list in file.nodes::<FunctionParameterListSyntax<'_>>() {
        if !is_in_function(list) {
            continue;
        }
        let mut positions = list.iter().map(|parameter| parameter.start_position());
        let Some((mut previous_line, first_column)) =
            positions.next().map(|position| place(file, position))
        else {
            continue;
        };
        for position in positions {
            let (line, column) = place(file, position);
            if line > previous_line && column != first_column {
                report.at(position, REASON);
            }
            previous_line = line;
        }
    }
}

fn is_in_function(list: FunctionParameterListSyntax<'_>) -> bool {
    list.ancestors().nth(2).is_some_and(|declaration| {
        matches!(
            declaration.kind(),
            SyntaxKind::FunctionDecl | SyntaxKind::InitializerDecl
        )
    })
}

fn place(file: &File<'_>, position: usize) -> (usize, usize) {
    let line = file.line_number(position);
    let start = file.lines.get(line - 1).map_or(position, |line| line.start);
    (line, character_count(&file.source[start..position]))
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::positions;

    #[test]
    fn columns_count_whole_characters() {
        let aligned = "func 🇺🇸(b: C,\n       d: E) {}\n";
        let shifted = "func 🇺🇸(b: C,\n        d: E) {}\n";
        assert_eq!(positions("vertical_parameter_alignment", "", aligned), []);
        assert_eq!(
            positions("vertical_parameter_alignment", "", shifted),
            [(2, Some(9))]
        );
    }

    #[test]
    fn only_functions_and_initializers_are_checked() {
        let source =
            "subscript(a: B,\n c: D) -> E { f }\ninit(a: B,\n c: D, e: F,\n     g: H) {}\n";
        assert_eq!(
            positions("vertical_parameter_alignment", "", source),
            [(4, Some(2))]
        );
    }
}
