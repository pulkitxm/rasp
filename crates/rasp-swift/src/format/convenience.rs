use super::context::{Context, XcTestImportState};
use crate::arena::Arena;
use crate::syntax::{
    AttributeListSyntax, AttributeSyntax, DeclModifierListSyntax, DeclModifierSyntax,
    FunctionDeclSyntax, IdentifierTypeSyntax, ImportDeclSyntax, Keyword, MemberTypeSyntax, Syntax,
    SyntaxCollection, SyntaxKind, SyntaxVisitor, Trivia, TriviaPiece, VisitorContinueKind, walk,
};

pub fn has_any_comments(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(|piece| piece.is_comment())
}

pub fn has_line_comment(trivia: Trivia<'_>) -> bool {
    trivia
        .iter()
        .any(|piece| matches!(piece, TriviaPiece::LineComment(_)))
}

pub fn without_leading_spaces(trivia: Trivia<'_>) -> Trivia<'_> {
    let start = trivia
        .iter()
        .position(|piece| !piece.is_space_or_tab())
        .unwrap_or(trivia.len());
    &trivia[start..]
}

pub fn without_trailing_spaces(trivia: Trivia<'_>) -> Trivia<'_> {
    trivia
        .iter()
        .rposition(|piece| piece.is_space_or_tab())
        .map_or(trivia, |last| &trivia[..last])
}

pub fn without_last_line(trivia: Trivia<'_>) -> Trivia<'_> {
    trivia
        .iter()
        .rposition(|piece| piece.is_newline())
        .map_or(trivia, |last| &trivia[..last])
}

pub fn contains_newlines(trivia: Trivia<'_>) -> bool {
    trivia
        .iter()
        .any(|piece| matches!(piece, TriviaPiece::Newlines(_)))
}

pub fn contains_spaces(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(|piece| piece.is_space_or_tab())
}

pub fn contains_backslashes(trivia: Trivia<'_>) -> bool {
    trivia
        .iter()
        .any(|piece| matches!(piece, TriviaPiece::Backslashes(_)))
}

pub fn joined<'a>(arena: &'a Arena, first: Trivia<'a>, second: Trivia<'a>) -> Trivia<'a> {
    if first.is_empty() {
        return second;
    }
    if second.is_empty() {
        return first;
    }
    arena.slice(&[first, second].concat())
}

pub fn all_preceding_trivia(node: Syntax<'_>) -> Trivia<'_> {
    let previous = node
        .previous_token()
        .map_or(&[] as Trivia<'_>, |token| token.trailing_trivia());
    joined(node.arena(), previous, node.leading_trivia())
}

pub fn all_following_trivia(node: Syntax<'_>) -> Trivia<'_> {
    let next = node
        .next_token()
        .map_or(&[] as Trivia<'_>, |token| token.leading_trivia());
    joined(node.arena(), node.trailing_trivia(), next)
}

pub fn has_preceding_line_comment(node: Syntax<'_>) -> bool {
    has_line_comment(node.leading_trivia())
        || node
            .previous_token()
            .is_some_and(|token| has_line_comment(token.trailing_trivia()))
}

pub fn has_any_preceding_comment(node: Syntax<'_>) -> bool {
    has_any_comments(node.leading_trivia())
        || node
            .previous_token()
            .is_some_and(|token| has_any_comments(token.trailing_trivia()))
}

pub fn has_test_ancestor(node: Syntax<'_>) -> bool {
    node.ancestors().any(|ancestor| {
        ancestor
            .as_::<FunctionDeclSyntax<'_>>()
            .is_some_and(|function| has_attribute(function.attributes(), "Test", "Testing"))
    })
}

pub fn has_attribute(attributes: AttributeListSyntax<'_>, name: &str, module: &str) -> bool {
    attributes.iter().any(|attribute| {
        let Some(attribute) = attribute.as_::<AttributeSyntax<'_>>() else {
            return false;
        };
        let attribute_name = attribute.attribute_name();
        if let Some(identifier) = attribute_name.as_::<IdentifierTypeSyntax<'_>>() {
            return identifier.name().text() == name;
        }
        attribute_name
            .as_::<MemberTypeSyntax<'_>>()
            .is_some_and(|member| {
                member.name().text() == name
                    && member
                        .base_type()
                        .as_::<IdentifierTypeSyntax<'_>>()
                        .is_some_and(|base| base.name().text() == module)
            })
    })
}

pub fn access_level_modifier(
    modifiers: DeclModifierListSyntax<'_>,
) -> Option<DeclModifierSyntax<'_>> {
    modifiers.iter().find(|modifier| {
        matches!(
            modifier.name().keyword(),
            Some(
                Keyword::Public
                    | Keyword::Private
                    | Keyword::Fileprivate
                    | Keyword::Internal
                    | Keyword::Package
            )
        )
    })
}

pub fn contains_modifier(modifiers: DeclModifierListSyntax<'_>, keywords: &[Keyword]) -> bool {
    modifiers.iter().any(|modifier| {
        modifier
            .name()
            .keyword()
            .is_some_and(|keyword| keywords.contains(&keyword))
    })
}

pub fn removing_modifiers<'a>(
    modifiers: DeclModifierListSyntax<'a>,
    keywords: &[Keyword],
) -> DeclModifierListSyntax<'a> {
    let kept: Vec<_> = modifiers
        .iter()
        .filter(|modifier| {
            !modifier
                .name()
                .keyword()
                .is_some_and(|keyword| keywords.contains(&keyword))
        })
        .collect();
    modifiers.with_elements(&kept)
}

struct ImportsXcTestVisitor {
    found: bool,
}

impl<'a> SyntaxVisitor<'a> for ImportsXcTestVisitor {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if self.found || node.kind() == SyntaxKind::Token {
            return VisitorContinueKind::SkipChildren;
        }
        let Some(import) = node.as_::<ImportDeclSyntax<'a>>() else {
            return VisitorContinueKind::VisitChildren;
        };
        self.found = import
            .path()
            .first()
            .is_some_and(|component| component.name().text() == "XCTest");
        VisitorContinueKind::SkipChildren
    }
}

pub fn set_imports_xc_test<'a>(context: &Context<'a>, source_file: Syntax<'a>) {
    if context.imports_xc_test.get() != XcTestImportState::NotDetermined {
        return;
    }
    let mut visitor = ImportsXcTestVisitor { found: false };
    walk(&mut visitor, source_file);
    context.imports_xc_test.set(if visitor.found {
        XcTestImportState::ImportsXcTest
    } else {
        XcTestImportState::DoesNotImportXcTest
    });
}
