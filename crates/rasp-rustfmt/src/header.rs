/*! Ported from `src/tools/rustfmt/src/header.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use std::borrow::Cow;

use crate::syntax::ast;
use crate::syntax::span::Ident;
use crate::syntax::span::Span;

use crate::comment::{combine_strs_with_missing_comments, contains_comment};
use crate::rewrite::RewriteContext;
use crate::shape::Shape;
use crate::utils::rewrite_ident;

pub(crate) fn format_header(
    context: &RewriteContext<'_>,
    shape: Shape,
    parts: Vec<HeaderPart<'_>>,
) -> String {
    let shape = shape.infinite_width();

    let mut parts = parts.into_iter().filter(|x| !x.snippet.is_empty());
    let Some(part) = parts.next() else {
        return String::new();
    };

    let mut result = part.snippet.into_owned();
    let mut span = part.span;

    for part in parts {
        let comments_span = span.between(part.span);
        let comments_snippet = context.snippet(comments_span);
        result = if contains_comment(comments_snippet) {
            format!("{result}{comments_snippet}{}", part.snippet)
        } else {
            combine_strs_with_missing_comments(
                context,
                &result,
                &part.snippet,
                comments_span,
                shape,
                true,
            )
            .unwrap_or_else(|_| format!("{} {}", result, part.snippet))
        };
        span = part.span;
    }

    result
}

#[derive(Debug)]
pub(crate) struct HeaderPart<'a> {
    snippet: Cow<'a, str>,
    span: Span,
}

impl<'a> HeaderPart<'a> {
    pub(crate) fn new(snippet: impl Into<Cow<'a, str>>, span: Span) -> Self {
        Self {
            snippet: snippet.into(),
            span,
        }
    }

    pub(crate) fn ident(context: &'a RewriteContext<'_>, ident: Ident) -> Self {
        Self::new(rewrite_ident(context, ident), ident.span)
    }

    pub(crate) fn visibility(context: &RewriteContext<'_>, vis: &ast::Visibility) -> Self {
        let snippet = match vis.kind {
            ast::VisibilityKind::Public => Cow::from("pub"),
            ast::VisibilityKind::Inherited => Cow::from(""),
            ast::VisibilityKind::Restricted { ref path, .. } => {
                let ast::Path { ref segments, .. } = **path;
                let mut segments_iter =
                    segments.iter().map(|seg| rewrite_ident(context, seg.ident));
                if path.is_global() {
                    segments_iter.next();
                }
                let is_keyword = |s: &str| s == "crate" || s == "self" || s == "super";
                let path = segments_iter.collect::<Vec<_>>().join("::");
                let in_str = if is_keyword(&path) { "" } else { "in " };

                Cow::from(format!("pub({in_str}{path})"))
            }
        };

        Self::new(snippet, vis.span)
    }
}
