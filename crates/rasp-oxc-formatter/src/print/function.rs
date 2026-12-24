use std::ops::Deref;

use oxc_ast::ast::*;

use super::{
    FormatWrite,
    arrow_function_expression::{BlockBodyComments, FunctionCacheMode, block_body_comments},
    block_statement::is_empty_block,
    parameters::write_function_parameters,
};
use crate::{
    ast_nodes::{AstNode, AstNodes},
    format_args,
    formatter::{
        prelude::*,
        trivia::{FormatCommentBeforeContent, FormatLeadingComments, FormatTrailingComments},
    },
    print::semicolon::OptionalSemicolon,
    utils::format_node_without_trailing_comments::FormatNodeWithoutTrailingComments,
    write,
};

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, Function<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        FormatFunction::new(self).fmt(f);
    }
}

pub struct FormatFunction<'a, 'b> {
    pub function: &'b AstNode<'b, 'a, Function<'a>>,
    pub cache_mode: FunctionCacheMode,
}

impl<'a, 'b> Deref for FormatFunction<'a, 'b> {
    type Target = AstNode<'b, 'a, Function<'a>>;

    fn deref(&self) -> &Self::Target {
        self.function
    }
}

impl<'a, 'b> FormatFunction<'a, 'b> {
    pub fn new(function: &'b AstNode<'b, 'a, Function<'a>>) -> Self {
        Self { function, cache_mode: FunctionCacheMode::NoCache }
    }

    pub fn new_cached(function: &'b AstNode<'b, 'a, Function<'a>>) -> Self {
        Self { function, cache_mode: FunctionCacheMode::Cache }
    }

    #[inline]
    pub fn format(&self, f: &mut JsFormatter<'_, 'a>) {
        let head = format_with(|f| {
            write!(
                f,
                [
                    self.declare.then_some("declare "),
                    self.r#async.then_some("async "),
                    "function",
                    self.generator().then_some("*"),
                    space(),
                    self.id(),
                    group(&self.type_parameters()),
                ]
            );
        });
        FormatContentWithCacheMode::new(self.span, head, self.cache_mode).fmt(f);

        let params = self.params();
        let parameters = format_with(|f| write_function_parameters(&params, f));
        let format_parameters =
            FormatContentWithCacheMode::new(params.span, parameters, self.cache_mode).memoized();

        let has_body = self.body.is_some();
        let format_return_type = self
            .return_type()
            .map(|return_type| {
                let content = format_with(move |f| {
                    let needs_space =
                        f.context().comments().has_comment_before(return_type.span.start);
                    write!(f, [maybe_space(needs_space)]);
                    if has_body {
                        write!(f, [FormatNodeWithoutTrailingComments(&return_type)]);
                    } else {
                        write!(f, [return_type]);
                    }
                });
                FormatContentWithCacheMode::new(return_type.span, content, self.cache_mode)
            })
            .memoized();

        write!(
            f,
            [group(&format_with(|f| {
                let params = &self.params;
                // Inspect early, in case the `return_type` is formatted before `parameters`
                // in `should_group_function_parameters`.
                format_parameters.inspect(f);

                let group_parameters = should_group_function_parameters(
                    self.type_parameters.as_deref(),
                    params.parameters_count() + usize::from(self.this_param.is_some()),
                    self.return_type.as_deref(),
                    &format_return_type,
                    f,
                );

                if group_parameters {
                    write!(f, [group(&format_parameters)]);
                } else {
                    write!(f, [format_parameters]);
                }

                write!(f, [format_return_type]);
            }))]
        );

        if let Some(body) = self.body() {
            let content = format_with(|f| write_function_body(&body, f));
            write!(
                f,
                [space(), FormatContentWithCacheMode::new(body.span, content, self.cache_mode)]
            );
        }

        if self.is_ts_declare_function() {
            write!(f, [OptionalSemicolon]);
        }
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for FormatFunction<'a, '_> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        self.format(f);
    }
}

/// Whether the ignore comment in front of a body moves into it, as the comments from the first line comment on do.
pub fn ignores_first_statement(comments: &[Comment], f: &JsFormatter<'_, '_>) -> bool {
    let is_ignore = |comment: &Comment| f.comments().is_suppression_comment(comment);
    let (kept, moved) =
        comments.split_at(comments.iter().position(Comment::is_line).unwrap_or(comments.len()));
    !kept.iter().any(is_ignore) && moved.iter().any(is_ignore)
}

/// Writes the body of a function or a method.
/// A line comment in front of the `{` moves into the body, so an ignore comment there is for the first statement.
pub fn write_function_body<'a>(
    body: &AstNode<'_, 'a, FunctionBody<'a>>,
    f: &mut JsFormatter<'_, 'a>,
) {
    let comments = f.comments();
    let moves_inside = ignores_first_statement(comments.comments_before(body.span.start), f)
        && !comments.has_trailing_suppression_comment(body.span.end);
    if moves_inside {
        body.write(f);
    } else {
        body.fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, FunctionBody<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if let AstNodes::ArrowFunctionExpression(arrow) = self.parent() {
            let comments = f.context().comments().comments_before(self.span.start);
            match block_body_comments(arrow, f) {
                BlockBodyComments::BesideBrace => {
                    for comment in comments {
                        write!(f, [FormatCommentBeforeContent::new(comment), space()]);
                    }
                }
                BlockBodyComments::OnOwnLine => {
                    FormatLeadingComments::Comments(comments).fmt(f);
                }
                BlockBodyComments::InsideBody => {}
            }
        } else {
            // The block comments of a function stay on the line of its `)`, a line comment moves into the body
            let comments = f.context().comments().comments_before(self.span.start);
            // as one on its own line in front of the `()` of an object method does
            let method_params_start = match self.parent() {
                AstNodes::Function(function)
                    if matches!(function.parent(), AstNodes::ObjectMethodProperty(_)) =>
                {
                    function.params.span.start
                }
                _ => 0,
            };
            let head_len = comments
                .iter()
                .take_while(|comment| {
                    comment.is_block()
                        && !(comment.preceded_by_newline()
                            && comment.span.end <= method_params_start)
                })
                .count();
            let has_return_type = matches!(self.parent(), AstNodes::Function(function)
                if function.return_type.is_some());
            // `(): T /* c */` + `{`: the comment trails the return type
            let trailing_len = comments[..head_len]
                .iter()
                .take_while(|comment| has_return_type && !comment.preceded_by_newline())
                .count();
            let (trailing, leading) = comments[..head_len].split_at(trailing_len);
            write!(f, [FormatTrailingComments::Comments(trailing), space()]);
            write!(f, FormatLeadingComments::Comments(leading));
        }
        let inner = f.context().comments().comments_before(self.span.start);

        let statements = self.statements();
        let directives = self.directives();
        let body_is_empty = is_empty_block(&statements) && directives.is_empty();
        if inner.is_empty() && body_is_empty {
            write!(f, ["{", format_dangling_comments(self.span).with_block_indent(), "}"]);
        } else if body_is_empty {
            let comments = format_with(|f| {
                let comments = f.context().comments().comments_before(self.span.end);
                for (index, comment) in comments.iter().enumerate() {
                    if index > 0 && f.lines_before(comment.span) > 1 {
                        write!(f, empty_line());
                    } else if index > 0 && !comments[index - 1].is_line() {
                        write!(f, hard_line_break());
                    }
                    write!(f, FormatCommentBeforeContent::new(comment));
                }
            });
            write!(f, ["{", block_indent(&comments), "}"]);
        } else {
            let has_ignored_statement =
                inner.iter().any(|comment| f.comments().is_suppression_comment(comment));
            let comments = format_with(|f| {
                // The ignored statement prints the comments itself
                if has_ignored_statement {
                    return;
                }
                write!(f, FormatLeadingComments::Comments(inner));
                if inner.last().is_some_and(|last| last.is_block() && !last.followed_by_newline()) {
                    write!(f, hard_line_break());
                }
            });
            write!(f, ["{", block_indent(&format_args!(comments, directives, statements)), "}"]);
        }
    }
}

/// Returns `true` if the function parameters should be grouped.
/// Grouping the parameters has the effect that the return type will break first.
pub fn should_group_function_parameters<'a>(
    type_parameters: Option<&TSTypeParameterDeclaration<'a>>,
    parameter_count: usize,
    return_type: Option<&TSTypeAnnotation<'a>>,
    formatted_return_type: &Memoized<'a, impl Format<'a, JsFormatContext<'a>>, JsFormatContext<'a>>,
    f: &mut JsFormatter<'_, 'a>,
) -> bool {
    if let Some(type_parameters) = type_parameters {
        match type_parameters.params.len() {
            0 => {} // fall through
            1 => {
                let first = type_parameters.params.iter().next().unwrap();
                if first.constraint.is_some() || first.default.is_some() {
                    return false;
                }
            }
            _ => return false,
        }
    }

    let return_type = match return_type {
        Some(return_type) => &return_type.type_annotation,
        None => return false,
    };

    parameter_count == 1
        && (matches!(return_type, TSType::TSTypeLiteral(_) | TSType::TSMappedType(_))
            || formatted_return_type.inspect(f).will_break())
}

/// A wrapper that formats content and caches the result based on the given cache mode.
///
/// It is useful in cases like in arguments of [`super::call_like_expression`] because it allows printing a node
/// a few times to find a proper layout.
/// However, the current architecture of the formatter isn't able to do things like this,
/// because it will cause the comments printed after the first printing to be lost in the
/// subsequent printing, because comments only can be printed once.
/// This wrapper solves this problem by caching the result of the first printing
/// and reusing it in the subsequent printing.
pub struct FormatContentWithCacheMode<T> {
    key: Span,
    content: T,
    cache_mode: FunctionCacheMode,
}

impl<T> FormatContentWithCacheMode<T> {
    pub fn new(key: Span, content: T, cache_mode: FunctionCacheMode) -> Self {
        Self { key, content, cache_mode }
    }
}

impl<'a, T> Format<'a, JsFormatContext<'a>> for FormatContentWithCacheMode<T>
where
    T: Format<'a, JsFormatContext<'a>>,
{
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        if matches!(self.cache_mode, FunctionCacheMode::NoCache) {
            self.content.fmt(f);
        } else if let Some(grouped) = f.context().get_cached_element(&self.key) {
            f.write_element(grouped);
        } else if let Some(grouped) = f.intern(&self.content) {
            f.context_mut().cache_element(&self.key, grouped.clone());
            f.write_element(grouped);
        }
    }
}

/// A bodyless function (`declare function f(): void;`, an overload, an abstract method) ends at its signature,
/// extended over dropped source parens; one with a body has no terminator.
pub fn function_content_end(function: &Function<'_>, f: &JsFormatter<'_, '_>) -> Option<u32> {
    function.body.is_none().then(|| function_signature_end(function, f))
}

/// The end of a function's signature (its return type, else its parameters), extended over dropped source parens.
pub fn function_signature_end(function: &Function<'_>, f: &JsFormatter<'_, '_>) -> u32 {
    let signature_end =
        function.return_type.as_ref().map_or(function.params.span.end, |rt| rt.span.end);
    f.comments().end_including_source_parens(signature_end, function.span.end)
}
