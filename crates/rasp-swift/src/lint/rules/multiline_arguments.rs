use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionCallExprSyntax, SyntaxCollection, SyntaxKind};

pub const RULE: Rule = Rule::warning("multiline_arguments", check).opt_in();

const REASON: &str = "Arguments should be either on the same line, or one per line";

#[derive(Clone, Copy, PartialEq, Eq)]
enum FirstArgument {
    Anywhere,
    WithCall,
    BelowCall,
}

struct Argument {
    position: usize,
    line: usize,
    is_closure: bool,
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let first_argument = match options.choice(
        "first_argument_location",
        &["any_line", "same_line", "next_line"],
    ) {
        Some("same_line") => FirstArgument::WithCall,
        Some("next_line") => FirstArgument::BelowCall,
        _ => FirstArgument::Anywhere,
    };
    let allows_before_closure =
        options.bool("only_enforce_after_first_closure_on_first_line", false);
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if call.arguments().len() < 2 {
            continue;
        }
        let arguments: Vec<_> = call
            .arguments()
            .iter()
            .map(|argument| {
                let position = argument.start_position();
                Argument {
                    position,
                    line: file.line_number(position),
                    is_closure: argument.expression().kind() == SyntaxKind::ClosureExpr,
                }
            })
            .collect();
        let call_line = file.line_number(call.start_position());
        let allowed_until = if allows_before_closure {
            first_closure(&arguments)
        } else {
            0
        };
        for position in violations(&arguments, call_line, first_argument) {
            if position > allowed_until {
                report.at(position, REASON);
            }
        }
    }
}

fn violations(arguments: &[Argument], call_line: usize, first: FirstArgument) -> Vec<usize> {
    let mut lines = Vec::new();
    if first == FirstArgument::WithCall {
        lines.push(call_line);
    }
    let mut found = Vec::new();
    for (index, argument) in arguments.iter().enumerate() {
        let is_new_line = lines.last() != Some(&argument.line);
        if is_new_line {
            lines.push(argument.line);
        }
        let is_violation = match first {
            _ if index > 0 => !is_new_line,
            FirstArgument::Anywhere => false,
            FirstArgument::WithCall => argument.line > call_line,
            FirstArgument::BelowCall => argument.line <= call_line,
        };
        if is_violation {
            found.push(argument.position);
        }
    }
    if lines.len() > 1 { found } else { Vec::new() }
}

fn first_closure(arguments: &[Argument]) -> usize {
    let first_line = arguments.first().map(|argument| argument.line);
    arguments
        .iter()
        .find(|argument| argument.is_closure)
        .filter(|closure| first_line == Some(closure.line))
        .map_or(0, |closure| closure.position)
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "multiline_arguments";

    #[test]
    fn the_first_argument_can_be_placed() {
        let options = "{first_argument_location: same_line}";
        assert_marked(RULE, options, "a(\n  ↓b, ↓c)\nd(e, f)\ng(h,\n  i)");
        let options = "{first_argument_location: next_line}";
        assert_marked(RULE, options, "a(\n  b,\n  c)\nd(e, f)\ng(↓h,\n  i)");
    }

    #[test]
    fn arguments_before_the_first_closure_can_be_allowed() {
        let options = "{only_enforce_after_first_closure_on_first_line: true}";
        assert_marked(RULE, options, "a(b, c, { d }, ↓e,\n  f)");
        assert_marked(RULE, options, "a(b, ↓c,\n  d, ↓{ e })");
    }
}
