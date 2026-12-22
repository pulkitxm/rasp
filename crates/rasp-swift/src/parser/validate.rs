use super::{PResult, ParseError};
use crate::syntax::{
    AttributeSyntax, ClosureExprSyntax, DeclReferenceExprSyntax, Raw, SourceFileSyntax, Syntax,
    SyntaxCollection, SyntaxNode, TokenKind, TokenSyntax,
};

pub fn validate(file: SourceFileSyntax<'_>) -> PResult<()> {
    for placeholder in file.tokens().filter(|token| is_editor_placeholder(*token)) {
        for ancestor in placeholder.ancestors() {
            validate_closure(ancestor)?;
            validate_attribute(ancestor)?;
        }
    }
    Ok(())
}

fn is_editor_placeholder(token: TokenSyntax<'_>) -> bool {
    contains_editor_placeholder(token.raw())
}

pub(super) fn contains_editor_placeholder(raw: Raw<'_>) -> bool {
    match raw.token() {
        Some(token) => {
            token.kind == TokenKind::Identifier
                && token.text.starts_with("<#")
                && token.text.ends_with("#>")
        }
        None => raw
            .children()
            .iter()
            .flatten()
            .any(|child| contains_editor_placeholder(child)),
    }
}

fn diagnostic(node: Syntax<'_>, message: String) -> PResult<()> {
    Err(ParseError {
        offset: node.start_position(),
        message,
    })
}

fn validate_closure(node: Syntax<'_>) -> PResult<()> {
    let Some(closure) = node.as_::<ClosureExprSyntax>() else {
        return Ok(());
    };
    let mut statements = closure.statements().iter();
    let is_only_a_placeholder = statements
        .next()
        .and_then(|statement| statement.item().as_::<DeclReferenceExprSyntax>())
        .is_some_and(|reference| is_editor_placeholder(reference.base_name()))
        && statements.next().is_none();
    if is_only_a_placeholder {
        return diagnostic(node, "editor placeholder in source file".to_owned());
    }
    Ok(())
}

fn validate_attribute(node: Syntax<'_>) -> PResult<()> {
    let Some(attribute) = node.as_::<AttributeSyntax>() else {
        return Ok(());
    };
    let Some(arguments) = attribute.arguments() else {
        return Ok(());
    };
    if arguments.first_token().is_some() {
        return Ok(());
    }
    let name = attribute.attribute_name().trimmed_description();
    diagnostic(
        attribute.at_sign().syntax(),
        format!("expected argument for '@{name}' attribute"),
    )
}
