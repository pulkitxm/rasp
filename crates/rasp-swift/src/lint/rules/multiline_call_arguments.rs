use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    FunctionCallExprSyntax, LabeledExprSyntax, SyntaxCollection, SyntaxKind, TokenKind,
};

pub const RULE: Rule = Rule::warning("multiline_call_arguments", check).opt_in();

const SINGLE_LINE_REASON: &str = "Single-line calls with multiple arguments are not allowed";
const LINE_REASON: &str = "In multi-line calls, each argument must start on its own line";
const COMMA_REASON: &str = "In multi-line calls, a newline is required after each comma";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let allows_single_line = options.bool("allows_single_line", true);
    let most = options.usize("max_number_of_single_line_parameters");
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let arguments: Vec<_> = call.arguments().iter().collect();
        let is_pattern = call
            .parent()
            .is_some_and(|parent| parent.kind() == SyntaxKind::ExpressionPattern);
        let [first, second, ..] = arguments.as_slice() else {
            continue;
        };
        if is_pattern {
            continue;
        }
        let line = |argument: &LabeledExprSyntax<'_>| file.line_number(argument.start_position());
        let first_line = line(first);
        if arguments
            .iter()
            .any(|argument| line(argument) != first_line)
        {
            if let Some((argument, reason)) = multiline_violation(file, &arguments) {
                report.at(argument.start_position(), reason);
            }
        } else if !allows_single_line {
            report.at(second.start_position(), SINGLE_LINE_REASON);
        } else if let Some(most) = most
            && let Some(argument) = arguments.get(most)
        {
            report.at(
                argument.start_position(),
                format!("Too many arguments on a single line (max: {most})"),
            );
        }
    }
}

fn multiline_violation<'a>(
    file: &File<'_>,
    arguments: &[LabeledExprSyntax<'a>],
) -> Option<(LabeledExprSyntax<'a>, &'static str)> {
    let line = |argument: &LabeledExprSyntax<'_>| file.line_number(argument.start_position());
    let mut pairs = arguments.array_windows();
    if let Some([_, next]) = pairs.find(|[argument, next]| line(argument) == line(next)) {
        return Some((*next, LINE_REASON));
    }
    arguments
        .array_windows()
        .find(|[argument, next]| {
            let is_followed = argument
                .trailing_comma()
                .is_some_and(|comma| file.line_number(comma.start_position()) == line(next));
            is_followed && !ends_in_block(*argument)
        })
        .map(|[_, next]| (*next, COMMA_REASON))
}

fn ends_in_block(argument: LabeledExprSyntax<'_>) -> bool {
    argument.expression().last_token().is_some_and(|token| {
        matches!(
            token.token_kind(),
            TokenKind::RightBrace | TokenKind::RightSquare
        )
    })
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::{assert_marked, violations};

    const RULE: &str = "multiline_call_arguments";

    #[test]
    fn only_blocks_may_be_followed_on_their_last_line() {
        assert_marked(RULE, "", "a(b: {\n  c\n}, d: [\n  1\n], e: 2)");
        assert_marked(RULE, "", "a(b: c(\n  1\n), ↓d: 2)\ne(f: 1\n  , ↓g: 2)");
    }

    #[test]
    fn patterns_are_no_calls() {
        let options = "{allows_single_line: false}";
        assert_marked(RULE, options, "if case .a(1, 2) = b(1, ↓2) {}");
    }

    #[test]
    fn a_limit_is_named_in_the_reason() {
        let options = "{max_number_of_single_line_parameters: 2}";
        assert_marked(RULE, options, "a(1, 2, ↓3, 4)\nb(1, 2)");
        assert_eq!(
            violations(RULE, options, "a(1, 2, 3)")[0].reason,
            "Too many arguments on a single line (max: 2)"
        );
    }
}
