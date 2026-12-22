use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    FunctionCallExprSyntax, MemberAccessExprSyntax, StringLiteralExprSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("non_optional_string_data_conversion", check);

const REASON: &str =
    "Prefer non-optional `Data(_:)` initializer when converting `String` to `Data`";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let includes_variables = options.bool("include_variables", false);
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let Some(member) = call.called_expression().as_::<MemberAccessExprSyntax<'_>>() else {
            continue;
        };
        let is_convertible = member
            .base()
            .is_some_and(|base| includes_variables || base.is::<StringLiteralExprSyntax<'_>>());
        if is_convertible && name(member) == "data" && is_using_utf8(call) {
            report.at(member.start_position(), REASON);
        }
    }
}

fn is_using_utf8(call: FunctionCallExprSyntax<'_>) -> bool {
    call.arguments().only().is_some_and(|argument| {
        argument
            .label()
            .is_some_and(|label| label.text() == "using")
            && argument
                .expression()
                .as_::<MemberAccessExprSyntax<'_>>()
                .is_some_and(|encoding| name(encoding) == "utf8")
    })
}

fn name<'a>(member: MemberAccessExprSyntax<'a>) -> &'a str {
    member.decl_name().base_name().text()
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "non_optional_string_data_conversion";

    #[test]
    fn variables_are_an_option() {
        let source = "let a = b\n  .c.data(using: String.Encoding.utf8)";
        assert_marked(RULE, "", source);
        let marked = "let a = ↓b\n  .c.data(using: String.Encoding.utf8)";
        assert_marked(RULE, "{include_variables: true}", marked);
    }

    #[test]
    fn other_calls_are_ignored() {
        let source = "\"a\".data(using: .utf8, allowLossyConversion: true)";
        assert_marked(RULE, "", source);
        assert_marked(RULE, "", "\"a\".data(using: utf8)");
        assert_marked(RULE, "{include_variables: true}", ".data(using: .utf8)");
    }
}
