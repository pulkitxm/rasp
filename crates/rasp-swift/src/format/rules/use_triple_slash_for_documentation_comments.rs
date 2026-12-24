use super::FormatRule;
use crate::format::context::Context;
use crate::format::doc_comment::{DocumentationCommentText, Introducer};
use crate::syntax::{Kinds, Syntax, SyntaxKind, SyntaxRewriter, TriviaPiece};

#[derive(Debug)]
pub struct UseTripleSlashForDocumentationComments<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for UseTripleSlashForDocumentationComments<'a> {
    const NAME: &'static str = "UseTripleSlashForDocumentationComments";
    const CHANGES: Kinds = Kinds::of(&[
        SyntaxKind::FunctionDecl,
        SyntaxKind::EnumDecl,
        SyntaxKind::InitializerDecl,
        SyntaxKind::DeinitializerDecl,
        SyntaxKind::SubscriptDecl,
        SyntaxKind::ClassDecl,
        SyntaxKind::VariableDecl,
        SyntaxKind::StructDecl,
        SyntaxKind::ProtocolDecl,
        SyntaxKind::TypeAliasDecl,
        SyntaxKind::ExtensionDecl,
    ]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        match node.kind() {
            SyntaxKind::FunctionDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::InitializerDecl
            | SyntaxKind::DeinitializerDecl
            | SyntaxKind::SubscriptDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::VariableDecl
            | SyntaxKind::StructDecl
            | SyntaxKind::ProtocolDecl
            | SyntaxKind::TypeAliasDecl
            | SyntaxKind::ExtensionDecl => convert_doc_block_comment_to_doc_line_comment(node),
            _ => self.visit_children(node),
        }
    }
}

fn convert_doc_block_comment_to_doc_line_comment(decl: Syntax<'_>) -> Syntax<'_> {
    let leading_trivia = decl.leading_trivia();
    let Some(comment) = DocumentationCommentText::extracted_from(leading_trivia)
        .filter(|comment| comment.introducer != Introducer::Line)
    else {
        return decl;
    };
    let Some(preceding) = leading_trivia.get(..comment.start_index) else {
        return decl;
    };
    let arena = decl.arena();
    let mut pieces = preceding.to_vec();
    let text = comment.text.strip_suffix('\n').unwrap_or(&comment.text);
    for line in text.split('\n') {
        let doc_line = if line.is_empty() {
            "///"
        } else {
            arena.str(&format!("/// {line}"))
        };
        pieces.push(TriviaPiece::DocLineComment(doc_line));
        pieces.push(TriviaPiece::Newlines(1));
    }
    decl.with_leading_trivia(&pieces)
}

#[cfg(test)]
mod tests {
    use super::UseTripleSlashForDocumentationComments;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_exact_formatting;

    const RULE: &str = UseTripleSlashForDocumentationComments::NAME;

    #[test]
    fn remove_doc_block_comments() {
        assert_exact_formatting(
            RULE,
            "/**
 * This comment should not be converted.
 */

/**
 * Returns a docLineComment.
 *
 * - Parameters:
 *   - withOutStar: Indicates if the comment start with a star.
 * - Returns: docLineComment.
 */
func foo(withOutStar: Bool) {}",
            "/**
 * This comment should not be converted.
 */

/// Returns a docLineComment.
///
/// - Parameters:
///   - withOutStar: Indicates if the comment start with a star.
/// - Returns: docLineComment.
func foo(withOutStar: Bool) {}",
        );
    }

    #[test]
    fn remove_doc_block_comments_without_stars() {
        assert_exact_formatting(
            RULE,
            "/**
 Returns a docLineComment.

 - Parameters:
   - withStar: Indicates if the comment start with a star.
 - Returns: docLineComment.
 */
public var test = 1",
            "/// Returns a docLineComment.
///
/// - Parameters:
///   - withStar: Indicates if the comment start with a star.
/// - Returns: docLineComment.
public var test = 1",
        );
    }

    #[test]
    fn multiple_types_of_doc_comments() {
        assert_exact_formatting(
            RULE,
            "/**
 * This is my preamble. It could be important.
 * This comment stays as-is.
 */

/// This decl has a comment.
/// The comment is multiple lines long.
public class AClazz {
}",
            "/**
 * This is my preamble. It could be important.
 * This comment stays as-is.
 */

/// This decl has a comment.
/// The comment is multiple lines long.
public class AClazz {
}",
        );
    }

    #[test]
    fn multiple_doc_line_comments() {
        assert_exact_formatting(
            RULE,
            "/// This is my preamble. It could be important.
/// This comment stays as-is.
///

/// This decl has a comment.
/// The comment is multiple lines long.
public class AClazz {
}",
            "/// This is my preamble. It could be important.
/// This comment stays as-is.
///

/// This decl has a comment.
/// The comment is multiple lines long.
public class AClazz {
}",
        );
    }

    #[test]
    fn many_doc_comments() {
        assert_exact_formatting(
            RULE,
            "/**
 * This is my preamble. It could be important.
 * This comment stays as-is.
 */

/// This is a doc-line comment!

/** This is a fairly short doc-block comment. */

/// Why are there so many comments?
/// Who knows! But there are loads.

/** AClazz is a class with good name. */
public class AClazz {
}",
            "/**
 * This is my preamble. It could be important.
 * This comment stays as-is.
 */

/// This is a doc-line comment!

/** This is a fairly short doc-block comment. */

/// Why are there so many comments?
/// Who knows! But there are loads.

/// AClazz is a class with good name.\x20
public class AClazz {
}",
        );
    }

    #[test]
    fn doc_line_comments_are_not_normalized() {
        assert_exact_formatting(
            RULE,
            "///
///   Normally that initial blank line and these leading spaces
///   would be removed by DocumentationCommentText. But we don't
///   touch the comment if it's already a doc line comment.
///
public class AClazz {
}",
            "///
///   Normally that initial blank line and these leading spaces
///   would be removed by DocumentationCommentText. But we don't
///   touch the comment if it's already a doc line comment.
///
public class AClazz {
}",
        );
    }

    #[test]
    fn every_kind_of_declaration_gets_line_comments() {
        for declaration in [
            "func f() {}",
            "enum A {}",
            "init() {}",
            "deinit {}",
            "subscript(a: B) -> C { 1 }",
            "class A {}",
            "var a = 1",
            "struct A {}",
            "protocol A {}",
            "typealias A = B",
            "extension A {}",
        ] {
            assert_exact_formatting(
                UseTripleSlashForDocumentationComments::NAME,
                &format!("actor S {{\n/** a */\n{declaration}\n}}\n"),
                &format!("actor S {{\n/// a \n{declaration}\n}}\n"),
            );
        }
    }
}
