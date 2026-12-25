use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::shared::annotation_comment::AnnotationKeywords;
use crate::directive::Directive;

crate::regexes! {
    INTERPRETER_DIRECTIVE = r"^#\s*(frozen_string_literal|encoding):";
}

#[must_use]
pub fn has_documentation_comment<'a>(
    cx: &Cx<'a>,
    keywords: &AnnotationKeywords,
    node: Node<'a>,
) -> bool {
    let mut preceding = cx.comments_of(node);
    preceding.retain(|comment| comment.line() < node.first_line());
    let is_adjacent = preceding
        .last()
        .is_some_and(|comment| comment.line() + 1 == node.first_line());
    is_adjacent
        && preceding.iter().any(|comment| {
            !keywords.parse(*comment).is_annotation()
                && !INTERPRETER_DIRECTIVE.is_match(comment.text())
                && Directive::new(*comment).mode.is_none()
        })
}
