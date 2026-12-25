use super::Rule;
use crate::lint::declarations::members_with_conditional;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::test_classes::TestParents;
use crate::syntax::{ClassDeclSyntax, FunctionDeclSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("balanced_xctest_lifecycle", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    for class in TestParents::new(options).top_level_children(file) {
        let has_set_up = has_method(class, &["setUp", "setUpWithError"]);
        let has_tear_down = has_method(class, &["tearDown", "tearDownWithError"]);
        if has_set_up != has_tear_down {
            report.at(
                class.name().start_position(),
                "Test classes must implement balanced setUp and tearDown methods",
            );
        }
    }
}

fn has_method(class: ClassDeclSyntax<'_>, names: &[&str]) -> bool {
    members_with_conditional(class.member_block().members())
        .iter()
        .filter_map(|member| member.as_::<FunctionDeclSyntax<'_>>())
        .any(|function| {
            let clause = function.signature().parameter_clause();
            clause.parameters().is_empty() && names.contains(&function.name().text())
        })
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with};

    const RULE: &str = "balanced_xctest_lifecycle";

    #[test]
    fn methods_with_parameters_do_not_count() {
        let source = "class A: XCTestCase { func setUp(b: Int) {} }\n";
        assert!(positions(RULE, source).is_empty());
    }

    #[test]
    fn more_parent_classes_can_be_configured() {
        let source = "class A: B { func setUp() {} }\nclass C: QuickSpec { func tearDown() {} }\n";
        assert_eq!(positions(RULE, source), [(2, 7)]);
        let options = "{test_parent_classes: [B]}";
        assert_eq!(positions_with(RULE, options, source), [(1, 7), (2, 7)]);
    }

    #[test]
    fn nested_test_classes_are_ignored() {
        let source = "class A { class B: XCTestCase { func setUp() {} } }\n";
        assert!(positions(RULE, source).is_empty());
    }
}
