use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax, StringLiteralExprSyntax,
    StringSegmentSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("xctfail_message", check);

const REASON: &str = "An XCTFail call should include a description of the assertion";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if is_failure(call.called_expression()) && has_no_message(call) {
            report.at(call.start_position(), REASON);
        }
    }
}

fn is_failure(called: ExprSyntax<'_>) -> bool {
    called
        .as_::<DeclReferenceExprSyntax<'_>>()
        .is_some_and(|name| name.base_name().text() == "XCTFail")
}

fn has_no_message(call: FunctionCallExprSyntax<'_>) -> bool {
    let arguments = call.arguments();
    arguments.is_empty()
        || arguments
            .only()
            .is_some_and(|argument| is_empty_string(argument.expression()))
}

fn is_empty_string(expression: ExprSyntax<'_>) -> bool {
    expression
        .as_::<StringLiteralExprSyntax<'_>>()
        .and_then(|literal| literal.segments().only())
        .and_then(|segment| segment.as_::<StringSegmentSyntax<'_>>())
        .is_some_and(|segment| segment.content().text().is_empty())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "xctfail_message";

    #[test]
    fn empty_messages_have_many_spellings() {
        assert_marked(
            RULE,
            "",
            "↓XCTFail(#\"\"#)\n↓XCTFail(\"\"\"\n\n\"\"\")\n↓XCTFail {}",
        );
    }

    #[test]
    fn other_arguments_are_messages() {
        assert_marked(
            RULE,
            "",
            "XCTFail(\"\\(a)\")\nXCTFail(\"\", file: a)\nXCTFail((\"\"))",
        );
        assert_marked(RULE, "", "XCTest.XCTFail()");
    }
}
