use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ClosureExprSyntax, DeclReferenceExprSyntax, Syntax, TokenKind};

pub const RULE: Rule = Rule::warning("anonymous_argument_in_multiline_closure", check).opt_in();

const REASON: &str = "Use named arguments in multiline closures";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for reference in file.nodes::<DeclReferenceExprSyntax<'_>>() {
        let name = reference.base_name();
        if name.token_kind() != TokenKind::DollarIdentifier {
            continue;
        }
        let closure = reference
            .ancestors()
            .find_map(Syntax::as_::<ClosureExprSyntax<'_>>);
        let is_on_one_line = closure.is_some_and(|closure| {
            let start = file.line_number(closure.left_brace().start_position());
            start == file.line_number(closure.right_brace().start_position())
        });
        if !is_on_one_line {
            report.at(name.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn looks_at_the_nearest_closure() {
        assert_marked(
            "anonymous_argument_in_multiline_closure",
            "",
            "a {\n  b { $0 }\n  c(↓$0)\n}",
        );
    }

    #[test]
    fn includes_captured_values() {
        assert_marked(
            "anonymous_argument_in_multiline_closure",
            "",
            "a { [b = ↓$0,\n  c] in d }",
        );
    }
}
