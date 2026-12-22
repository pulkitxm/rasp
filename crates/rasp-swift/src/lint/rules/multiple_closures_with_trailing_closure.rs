use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ClosureExprSyntax, FunctionCallExprSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("multiple_closures_with_trailing_closure", check);

const REASON: &str =
    "Trailing closure syntax should not be used when passing more than one closure argument";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if let Some(closure) = call.trailing_closure()
            && has_closure_argument(call)
        {
            report.at(closure.start_position(), REASON);
        }
    }
}

fn has_closure_argument(call: FunctionCallExprSyntax<'_>) -> bool {
    call.arguments()
        .iter()
        .any(|argument| argument.expression().is::<ClosureExprSyntax<'_>>())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "multiple_closures_with_trailing_closure";

    #[test]
    fn the_first_trailing_closure_is_the_finding() {
        assert_marked(RULE, "", "a(b: { 1 }) ↓{ 2 } c: { 3 }");
        assert_marked(RULE, "", "a({ 1 }) ↓{ a({ 1 }) ↓{ 2 } }");
    }

    #[test]
    fn closures_inside_other_expressions_do_not_count() {
        assert_marked(RULE, "", "a(({ 1 }), [{ 1 }], b { 1 }) { 2 }");
    }
}
