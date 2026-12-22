use super::context::{AnyTestImportState, Context};
use crate::arena::Arena;
use crate::syntax::{
    AttributeListSyntax, AttributeSyntax, CodeBlockItemListSyntax, DeclModifierListSyntax,
    DeclModifierSyntax, FunctionDeclSyntax, IdentifierTypeSyntax, IfConfigDeclSyntax,
    ImportDeclSyntax, Keyword, MemberTypeSyntax, Raw, SourceFileSyntax, Syntax, SyntaxCollection,
    TokenKind, Trivia, TriviaPiece,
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

pub const fn is_newlines_piece(piece: &TriviaPiece<'_>) -> bool {
    matches!(piece, TriviaPiece::Newlines(_))
}

pub fn contains_newlines(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(is_newlines_piece)
}

pub fn contains_spaces(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(|piece| piece.is_space_or_tab())
}

pub fn multiline_string_continuation(trivia: Trivia<'_>) -> Option<String> {
    let mut result = String::new();
    for piece in trivia {
        if matches!(piece, TriviaPiece::Backslashes(_) | TriviaPiece::Pounds(_)) {
            piece.write_to(&mut result);
        }
    }
    (!result.is_empty()).then_some(result)
}

pub fn trimming_superfluous_newlines<'a>(
    arena: &'a Arena,
    trivia: Trivia<'a>,
    from_closing_brace: bool,
) -> (Trivia<'a>, usize) {
    let mut trimmed = 0;
    let mut pending_newline_count = 0;
    let mut pieces: Vec<TriviaPiece<'a>> = Vec::with_capacity(trivia.len());
    for (index, piece) in trivia.iter().copied().enumerate() {
        let is_last = index + 1 == trivia.len();
        if let TriviaPiece::Newlines(count) = piece {
            if from_closing_brace {
                if is_last {
                    trimmed += count - 1;
                    pieces.push(TriviaPiece::Newlines(1));
                } else {
                    pending_newline_count += count;
                }
            } else if pieces.last().is_some_and(is_newlines_piece) {
                trimmed += count;
            } else if index == 0 {
                trimmed += count - 1;
                pieces.push(TriviaPiece::Newlines(1));
            } else {
                pieces.push(piece);
            }
            continue;
        }
        let is_between_newlines = index > 0
            && !is_last
            && is_newlines_piece(&trivia[index - 1])
            && is_newlines_piece(&trivia[index + 1]);
        if piece.is_space_or_tab() && is_between_newlines {
            continue;
        }
        if pending_newline_count > 0 {
            if is_last {
                pieces.push(TriviaPiece::Newlines(1));
            } else {
                pieces.push(TriviaPiece::Newlines(pending_newline_count));
                pending_newline_count = 0;
            }
        }
        pieces.push(piece);
    }
    (arena.slice(&pieces), trimmed)
}

pub fn with_children<'a>(node: Syntax<'a>, children: &[(usize, Option<Syntax<'a>>)]) -> Syntax<'a> {
    let mut layout = node.raw().children().to_vec();
    for (index, child) in children {
        layout[*index] = child.map(Syntax::raw);
    }
    with_layout(node, &layout)
}

pub fn with_layout<'a>(node: Syntax<'a>, layout: &[Option<Raw<'a>>]) -> Syntax<'a> {
    let current = node.raw().children();
    let unchanged = current.len() == layout.len()
        && current
            .iter()
            .zip(layout)
            .all(|(old, new)| match (old, new) {
                (Some(old), Some(new)) => std::ptr::eq(*old, *new),
                (None, None) => true,
                _ => false,
            });
    if unchanged {
        return node;
    }
    node.arena()
        .root(node.arena().raw_layout(node.kind(), layout))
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

const SUPPORTED_TEST_LIBRARY_MODULE_NAMES: [&str; 2] = ["XCTest", "Testing"];

pub fn set_imports_any_test_library<'a>(context: &Context<'a>, source_file: SourceFileSyntax<'a>) {
    let state = if statements_import_any_test_library(source_file.statements()) {
        AnyTestImportState::ImportsATestLibrary
    } else {
        AnyTestImportState::DoesNotImportATestLibrary
    };
    context.imports_any_test_library.set(state);
}

pub fn statements_import_any_test_library(statements: CodeBlockItemListSyntax<'_>) -> bool {
    statements.iter().any(|code_block_item| {
        let item = code_block_item.item();
        if let Some(import) = item.as_::<ImportDeclSyntax<'_>>() {
            return import.path().first().is_some_and(|component| {
                let name = component.name();
                name.token_kind() == TokenKind::Identifier
                    && SUPPORTED_TEST_LIBRARY_MODULE_NAMES.contains(&name.text())
            });
        }
        item.as_::<IfConfigDeclSyntax<'_>>()
            .is_some_and(if_config_imports_any_test_library)
    })
}

fn if_config_imports_any_test_library(if_config: IfConfigDeclSyntax<'_>) -> bool {
    if_config.clauses().iter().any(|clause| {
        clause
            .elements()
            .and_then(|elements| elements.as_::<CodeBlockItemListSyntax<'_>>())
            .is_some_and(statements_import_any_test_library)
    })
}
