use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{DeclReferenceExprSyntax, FunctionCallExprSyntax};

pub const RULE: Rule = Rule::warning("prefer_nimble", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let is_assertion = call
            .called_expression()
            .as_::<DeclReferenceExprSyntax<'_>>()
            .is_some_and(|called| called.base_name().text().starts_with("XCTAssert"));
        if is_assertion {
            report.at(
                call.start_position(),
                "Prefer Nimble matchers over XCTAssert functions",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "prefer_nimble";

    #[test]
    fn other_test_functions_are_allowed() {
        assert!(positions(RULE, "XCTFail()\nself.XCTAssert(a)\n").is_empty());
    }

    #[test]
    fn every_assertion_counts() {
        assert_eq!(positions(RULE, "XCTAssertNoThrow { a }\n"), [(1, 1)]);
    }
}
