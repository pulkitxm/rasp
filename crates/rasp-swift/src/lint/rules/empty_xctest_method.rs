use super::Rule;
use crate::lint::attributes::has_modifier;
use crate::lint::declarations::is_declaration;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::test_classes::TestParents;
use crate::syntax::{ClassDeclSyntax, FunctionDeclSyntax, Keyword, Syntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("empty_xctest_method", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let parents = TestParents::new(options);
    for method in file.nodes::<FunctionDeclSyntax<'_>>() {
        let is_empty = method
            .body()
            .is_some_and(|body| body.statements().is_empty());
        if is_empty && belongs_to_tests(method) && is_visible(*method, &parents) {
            report.at(
                method.func_keyword().start_position(),
                "Empty XCTest method should be avoided",
            );
        }
    }
}

fn is_visible(method: Syntax<'_>, parents: &TestParents) -> bool {
    method
        .ancestors()
        .filter(|node| is_declaration(*node))
        .all(|node| {
            node.as_::<ClassDeclSyntax<'_>>()
                .is_some_and(|class| parents.has_child(class))
        })
}

fn belongs_to_tests(method: FunctionDeclSyntax<'_>) -> bool {
    let parameters = method.signature().parameter_clause().parameters();
    has_modifier(method.modifiers(), Keyword::Override)
        || (parameters.is_empty() && method.name().text().starts_with("test"))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "empty_xctest_method";

    #[test]
    fn every_override_counts() {
        let source = "class A: XCTestCase { override func b(c: Int) {}; func d() {} }\n";
        assert_eq!(positions(RULE, source), [(1, 32)]);
    }

    #[test]
    fn global_functions_count() {
        let source = "func testA() {}\nfunc b() { func testC() {} }\n";
        assert_eq!(positions(RULE, source), [(1, 1)]);
    }

    #[test]
    fn nested_classes_count_only_in_test_classes() {
        let class = "class A: XCTestCase { func testB() {} }";
        assert_eq!(
            positions(RULE, &format!("class C: XCTestCase {{ {class} }}\n")),
            [(1, 45)]
        );
        assert!(positions(RULE, &format!("class C {{ {class} }}\n")).is_empty());
    }
}
