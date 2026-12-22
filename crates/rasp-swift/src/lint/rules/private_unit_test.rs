use super::Rule;
use crate::lint::attributes::{has_attribute, has_modifier, inherits_from};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ActorDeclSyntax, AttributeListSyntax, ClassDeclSyntax, DeclModifierListSyntax, EnumDeclSyntax,
    ExtensionDeclSyntax, FunctionDeclSyntax, InitializerDeclSyntax, Keyword, ProtocolDeclSyntax,
    StructDeclSyntax, SubscriptDeclSyntax, Syntax, SyntaxCollection, SyntaxVisitor, TriviaPiece,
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
                self.remove_private(position, function.modifiers());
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
        self.remove_private(position, class.modifiers());
        let functions = class
            .member_block()
            .members()
            .iter()
            .filter_map(|member| member.decl().as_::<FunctionDeclSyntax<'_>>());
        for function in functions.filter(|function| is_private_test(*function)) {
            self.remove_private(position, function.modifiers());
        }
        VisitorContinueKind::SkipChildren
    }

    fn remove_private(&mut self, position: usize, modifiers: DeclModifierListSyntax<'_>) {
        for modifier in modifiers.iter() {
            if modifier.name().is_keyword(Keyword::Private) {
                let blanks: usize = modifier
                    .trailing_trivia()
                    .iter()
                    .take_while(|piece| piece.is_space_or_tab())
                    .map(|piece| TriviaPiece::byte_len(*piece))
                    .sum();
                let end = modifier.end_position_before_trailing_trivia() + blanks;
                self.report
                    .edit(position, modifier.start_position()..end, "");
            }
        }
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
    fn fixes_the_tests_of_a_private_class_with_it() {
        let source = "private class A: XCTestCase {\n    private func testA() {}\n    private func helper() {}\n}\n";
        assert_eq!(positions(RULE, source), [(1, 9)]);
        let expected =
            "class A: XCTestCase {\n    func testA() {}\n    private func helper() {}\n}\n";
        assert_eq!(fixed(RULE, source), expected);
        let source = format!("// swiftlint:disable:next {RULE}\n{source}");
        assert_eq!(fixed(RULE, &source), source);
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

    #[test]
    fn fix_keeps_comments_behind_the_modifier() {
        let source = "class A: QuickSpec { private /* why */ func testA() {} }\n";
        assert_eq!(
            fixed(RULE, source),
            "class A: QuickSpec { /* why */ func testA() {} }\n"
        );
    }
}
