use super::Rule;
use crate::lint::attributes::{has_attribute, has_modifier, inherits_from};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ActorDeclSyntax, AttributeListSyntax, ClassDeclSyntax, DeclModifierListSyntax, EnumDeclSyntax,
    ExtensionDeclSyntax, FunctionDeclSyntax, InitializerDeclSyntax, Keyword, ProtocolDeclSyntax,
    StructDeclSyntax, SubscriptDeclSyntax, Syntax, SyntaxCollection, SyntaxVisitor,
    VariableDeclSyntax, VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("private_unit_test", check);

const REASON: &str = "Unit tests marked private are silently skipped";
const TEST_CLASSES: [&str; 2] = ["QuickSpec", "XCTestCase"];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let mut test_classes = options.strings("test_parent_classes").unwrap_or_default();
    test_classes.extend(TEST_CLASSES.map(str::to_owned));
    let mut visitor = Visitor {
        test_classes,
        report,
    };
    walk(&mut visitor, *file.root);
}

struct Visitor<'v, 'r, 'a> {
    test_classes: Vec<String>,
    report: &'v mut Report<'r, 'a>,
}

impl<'a> SyntaxVisitor<'a> for Visitor<'_, '_, '_> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if let Some(class) = node.as_::<ClassDeclSyntax<'_>>() {
            return self.visit_class(class);
        }
        if let Some(function) = node.as_::<FunctionDeclSyntax<'_>>() {
            if is_private_test(function) {
                let position = function.func_keyword().start_position();
                self.report.at(position, REASON);
            }
            return VisitorContinueKind::SkipChildren;
        }
        if is_other_declaration(node) {
            VisitorContinueKind::SkipChildren
        } else {
            VisitorContinueKind::VisitChildren
        }
    }
}

impl Visitor<'_, '_, '_> {
    fn visit_class(&mut self, class: ClassDeclSyntax<'_>) -> VisitorContinueKind {
        let is_test_class = inherits_from(class.inheritance_clause(), |name| {
            self.test_classes
                .iter()
                .any(|test_class| test_class == name)
        });
        if !is_test_class {
            return VisitorContinueKind::SkipChildren;
        }
        if !is_private(class.attributes(), class.modifiers()) {
            return VisitorContinueKind::VisitChildren;
        }
        let position = class.class_keyword().start_position();
        self.report.at(position, REASON);
        VisitorContinueKind::SkipChildren
    }
}

fn is_private(attributes: AttributeListSyntax<'_>, modifiers: DeclModifierListSyntax<'_>) -> bool {
    has_modifier(modifiers, Keyword::Private) && !has_attribute(attributes, "objc")
}

fn is_private_test(function: FunctionDeclSyntax<'_>) -> bool {
    let signature = function.signature();
    is_private(function.attributes(), function.modifiers())
        && function.name().text().starts_with("test")
        && signature.parameter_clause().parameters().is_empty()
        && signature.return_clause().is_none()
        && !has_modifier(function.modifiers(), Keyword::Static)
}

fn is_other_declaration(node: Syntax<'_>) -> bool {
    node.is::<ActorDeclSyntax<'_>>()
        || node.is::<EnumDeclSyntax<'_>>()
        || node.is::<ExtensionDeclSyntax<'_>>()
        || node.is::<InitializerDeclSyntax<'_>>()
        || node.is::<ProtocolDeclSyntax<'_>>()
        || node.is::<StructDeclSyntax<'_>>()
        || node.is::<SubscriptDeclSyntax<'_>>()
        || node.is::<VariableDeclSyntax<'_>>()
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions, positions_with};

    const RULE: &str = "private_unit_test";

    #[test]
    fn keeps_private_because_a_signature_may_need_it() {
        let source =
            "private struct H {}\nprivate class A: XCTestCase {\n    func use(_ h: H) {}\n}\n";
        assert_eq!(positions(RULE, source), [(2, 9)]);
        assert_eq!(fixed(RULE, source), source);
    }

    #[test]
    fn leaves_other_classes_alone() {
        let source = "class A {\n    private func testA() {}\n}\n";
        assert!(positions(RULE, source).is_empty());
        assert_eq!(fixed(RULE, source), source);
        let options = "{test_parent_classes: [B]}";
        let source = "class A: B { private func testA() {} }\nclass C: XCTestCase { private func testA() {} }";
        assert_eq!(positions_with(RULE, options, source), [(1, 22), (2, 31)]);
    }
}
