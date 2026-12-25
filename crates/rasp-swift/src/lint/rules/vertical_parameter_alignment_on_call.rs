use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionCallExprSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("vertical_parameter_alignment_on_call", check).opt_in();

const REASON: &str = "Function parameters should be aligned vertically if they're in multiple lines in a method call";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let Some(first) = call.arguments().first() else {
            continue;
        };
        let place = |position| {
            (
                file.line_number(position),
                position - file.line_start(position),
            )
        };
        let (mut first_line, mut column) = place(first.start_position());
        let mut last_line = 0;
        let mut follows_multiline = false;
        for argument in call.arguments().iter() {
            let start = argument.start_position();
            let (line, actual) = place(start);
            let is_first_on_line = line > first_line && line != last_line;
            if line > first_line {
                last_line = line;
            }
            if is_first_on_line && actual != column {
                if follows_multiline {
                    (first_line, column) = (line, actual);
                } else {
                    report.at(start, REASON);
                }
            }
            let expression = argument.expression();
            follows_multiline = file.line_number(expression.start_position())
                != file.line_number(expression.end_position_before_trailing_trivia());
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "vertical_parameter_alignment_on_call";

    #[test]
    fn a_long_argument_moves_the_column() {
        assert_marked(RULE, "", "a(b: {\n  c\n},\n  d: 1,\n  e: 2,\n   ↓f: 3)");
    }
}
