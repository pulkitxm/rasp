use oxc_ast::ast::*;
use oxc_formatter_core::Format;
use oxc_span::{GetSpan, Span};

use crate::{
    ast_nodes::{AstNode, AstNodeIterator, AstNodes},
    format_args,
    formatter::{
        JsFormatter,
        prelude::*,
        trivia::{
            FormatCommentBeforeContent, FormatLeadingComments, FormatTrailingComments,
            format_trailing_comments,
        },
    },
    options::{FormatTrailingCommas, TrailingSeparator},
    utils::{
        call_expression::{is_angular_test_wrapper, is_test_call_expression},
        format_node_without_trailing_comments::FormatNodeWithoutTrailingComments,
        suppressed::{FormatSuppressedNode, is_default_ignored},
    },
    write,
};

use super::{FormatTypeAnnotation, FormatWrite, class, function::ignores_first_statement};

/// NOTE: In the AST, `this_param` is a sibling field of `FormalParameters`,
/// but the `FormalParameters` span covers the whole parens INCLUDING `this`.
///
/// Span windows assuming source-ordered, non-overlapping fields are inverted here:
/// the generated `following_span_start` for `this_param` (= params span start) points before it,
/// so the generated trailing-comment pass never captures anything (see [`Parameter::This`]).
pub fn get_this_param<'b, 'a>(
    parent: &'b AstNodes<'b, 'a>,
) -> Option<AstNode<'b, 'a, TSThisParameter<'a>>> {
    match parent {
        AstNodes::Function(func) => func.this_param(),
        AstNodes::TSFunctionType(func) => func.this_param(),
        AstNodes::TSMethodSignature(func) => func.this_param(),
        AstNodes::TSCallSignatureDeclaration(func) => func.this_param(),
        _ => None,
    }
}

/// Writes the parameters of a function or a method.
/// A line comment between the `)` and the `{` moves into the body, so an ignore comment there is not for the parameters.
pub fn write_function_parameters<'a>(
    params: &AstNode<'_, 'a, FormalParameters<'a>>,
    f: &mut JsFormatter<'_, 'a>,
) {
    let moves_into_body = matches!(params.parent(), AstNodes::Function(function)
    if function.return_type.is_none()
        && function.body.as_ref().is_some_and(|body| {
            let comments = f.comments().comments_in_range(params.span.end, body.span.start);
            ignores_first_statement(comments, f)
        }));
    if moves_into_body && !f.comments().is_suppressed(params.span.start) {
        params.write(f);
    } else {
        params.fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, FormalParameters<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        // `function foo /**/ () {}`
        //               ^^^ keep comments printed before parameters
        let comments = f.context().comments().comments_before(self.span.start);
        if let AstNodes::ArrowFunctionExpression(arrow) = self.parent()
            && comments_after_async_start(arrow).is_some()
        {
            // `async /* c */ (a) => {}`: the first parameter prints them
            if !self.has_parameter() {
                write!(f, FormatLeadingComments::Comments(comments));
            }
        } else {
            // Without a parameter to lead, a comment on its own line goes behind the `)`, in front of the body
            let leads_body = !self.has_parameter()
                && matches!(self.parent(), AstNodes::Function(function)
                if function.this_param.is_none()
                    && function.return_type.is_none()
                    && function.body.as_ref().is_some_and(|body| {
                        // It stays in front of another one there
                        matches!(function.parent(), AstNodes::MethodDefinition(_))
                            || !f.comments().has_comment_in_range(self.span.start, body.span.start)
                    }));
            let kept_len = comments
                .iter()
                .take_while(|comment| !leads_body || !comment.preceded_by_newline())
                .count();
            let kept = &comments[..kept_len];
            // Behind the return type they would go behind a comment there too
            let leads_return_type = !self.has_parameter()
                && kept.iter().all(Comment::is_block)
                && matches!(self.parent(), AstNodes::Function(function)
                if function.return_type.is_some()
                    && function.body.is_some()
                    && matches!(function.parent(), AstNodes::MethodDefinition(_)));
            if leads_return_type {
                for comment in kept {
                    write!(f, [space(), FormatCommentBeforeContent::new(comment)]);
                }
            } else if !kept.is_empty() {
                write!(f, [space(), FormatTrailingComments::Comments(kept)]);
            }
            // The line break inside such a comment must not break the parentheses behind it
            // (Prettier moves one on its own line into the parentheses of a function or an overload, but not of another method without type parameters)
            let is_kept_in_front = match self.parent() {
                AstNodes::Function(function) => {
                    let is_method = match function.parent() {
                        AstNodes::MethodDefinition(method) => {
                            function.body.is_some() || method.r#type.is_abstract()
                        }
                        AstNodes::ObjectMethodProperty(_) => true,
                        _ => false,
                    };
                    (is_method && function.type_parameters.is_none())
                        || !kept.iter().any(Comment::preceded_by_newline)
                }
                _ => false,
            };
            if is_kept_in_front && kept.iter().any(Comment::is_multiline_block) {
                let parameters = format_with(|f| self.write_parentheses(f));
                let should_break = class::should_break_function_parameters(self);
                return write!(f, group(&parameters).should_expand(should_break));
            }
        }
        self.write_parentheses(f);
    }
}

impl<'a> AstNode<'_, 'a, FormalParameters<'a>> {
    fn write_parentheses(&self, f: &mut JsFormatter<'_, 'a>) {
        let parentheses_not_needed = if let AstNodes::ArrowFunctionExpression(arrow) = self.parent()
        {
            can_avoid_parentheses(arrow, f)
        } else {
            false
        };

        let this_param = get_this_param(self.parent());

        let has_any_decorated_parameter =
            self.items.iter().any(|param| !param.decorators.is_empty());

        let can_hug = should_hug_function_parameters(self, this_param, parentheses_not_needed, f)
            && !has_any_decorated_parameter;

        let layout = if !self.has_parameter() && this_param.is_none() {
            ParameterLayout::NoParameters
        } else if can_hug || {
            // `self`: FormalParameters
            // `self.parent()`: ArrowFunctionExpression/Function
            // `self.grand_parent()`: CallExpression
            if let AstNodes::CallExpression(call) = self.grand_parent() {
                // Check if parent is a test call, but exclude angular test wrappers
                // like `inject`, `async`, `fakeAsync`, `waitForAsync` because their
                // inner function parameters should still be allowed to break.
                is_test_call_expression(call, f.comments()) && !is_angular_test_wrapper(call)
            } else {
                false
            }
        } {
            ParameterLayout::Hug
        } else {
            ParameterLayout::Default
        };

        if !parentheses_not_needed {
            write!(f, "(");
        }

        if let Some(previous_end) = end_of_node_before_parameters(self.parent())
            && let Some(first_start) = this_param
                .map(|param| param.span.start)
                .or_else(|| self.items.first().map(|param| param.span.start))
                .or_else(|| self.rest.as_ref().map(|rest| rest.span.start))
        {
            let comments = f.context().comments();
            if comments.printed_line_comment_after(previous_end).is_none()
                && let Some(first) = comments.comments_before(first_start).first()
                && first.is_line()
                && first.span.start >= self.span.start
                && !first.preceded_by_newline()
                && !comments.is_suppression_comment(first)
            {
                write!(f, FormatTrailingComments::Comments(std::slice::from_ref(first)));
            }
        }

        match layout {
            ParameterLayout::NoParameters => {
                if f.comments().has_comment_in_span(self.span) {
                    write!(f, format_dangling_comments(self.span()).with_soft_block_indent());
                }
            }
            ParameterLayout::Hug => {
                write!(f, ParameterList::with_layout(self, this_param, layout));
            }
            ParameterLayout::Default => {
                let line_comment = line_comment_before_return_type(self, f);
                write!(
                    f,
                    soft_block_indent(&format_args!(
                        &ParameterList::with_layout(self, this_param, layout),
                        FormatTrailingComments::Comments(line_comment)
                    ))
                );
            }
        }

        if !parentheses_not_needed {
            write!(f, [")"]);
        }

        if matches!(layout, ParameterLayout::NoParameters) {
            let line_comment = line_comment_before_return_type(self, f);
            FormatTrailingComments::Comments(line_comment).fmt(f);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, FormalParameter<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let content = format_with(|f| {
            let modifiers = format_with(|f| {
                if let Some(accessibility) = self.accessibility() {
                    write!(f, [accessibility.as_str(), space()]);
                }
                if self.r#override {
                    write!(f, ["override", space()]);
                }
                if self.readonly {
                    write!(f, ["readonly", space()]);
                }
            });
            let left = format_with(|f| {
                write!(f, modifiers);
                let type_annotation = self.type_annotation();
                if type_annotation.is_some() {
                    write!(f, FormatNodeWithoutTrailingComments(&self.pattern()));
                } else {
                    write!(f, self.pattern());
                }
                if self.optional {
                    write!(f, "?");
                }

                write!(f, FormatTypeAnnotation(type_annotation));
            })
            .memoized();

            if let Some(initializer) = self.initializer() {
                let left_end =
                    self.type_annotation.as_ref().map_or(self.pattern.span().end, |it| it.span.end);
                let left_span = Span::new(self.pattern.span().start, left_end);
                if is_default_ignored(left_span, initializer.span(), f) {
                    write!(
                        f,
                        [modifiers, FormatSuppressedNode(left_span.merge(initializer.span()))]
                    );
                    return;
                }
                // Format `left` early before writing leading comments, so that comments
                // inside `left` are not treated as leading comments of `= right`
                left.inspect(f);

                let leading_comments =
                    f.context().comments().own_line_comments_before(initializer.span().start);
                write!(f, [FormatLeadingComments::Comments(leading_comments)]);
                write!(f, [group(&left), space(), "=", space(), initializer]);
            } else {
                write!(f, [left]);
            }
        });

        let is_hug_parameter = matches!(self.parent(), AstNodes::FormalParameters(params) if {
            let (parentheses_not_needed, this_param) = if let AstNodes::ArrowFunctionExpression(arrow) = params.parent() {
                (can_avoid_parentheses(arrow, f), None)
            } else {
                (false, get_this_param(params.parent()))
            };
            should_hug_function_parameters(params, this_param, parentheses_not_needed, f)
        });

        let decorators = self.decorators();

        if is_hug_parameter && decorators.is_empty() {
            write!(f, [&content]);
        } else if decorators.is_empty() {
            write!(f, [group(&content)]);
        } else {
            write!(f, [group(&format_args!(decorators, group(&content)))]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSThisParameter<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["this", FormatTypeAnnotation(self.type_annotation())]);
    }
}

enum Parameter<'a, 'b> {
    This {
        param: AstNode<'b, 'a, TSThisParameter<'a>>,
        list: &'b AstNode<'b, 'a, FormalParameters<'a>>,
    },
    Formal(AstNode<'b, 'a, FormalParameter<'a>>),
    Rest(AstNode<'b, 'a, FormalParameterRest<'a>>),
}

impl GetSpan for Parameter<'_, '_> {
    fn span(&self) -> Span {
        match self {
            Self::This { param, .. } => param.span(),
            Self::Formal(param) => param.span(),
            Self::Rest(e) => e.span(),
        }
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for Parameter<'a, '_> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        match self {
            Self::This { param, list } => {
                param.fmt(f);
                // The generated trailing pass captures nothing here (inverted window, see `get_this_param`).
                // Capture like any other parameter: up to the next one, or dangling inside the parens when `this` is last
                // (`AST_NODE_WITHOUT_FOLLOWING_NODE_LIST` rule in `ast_nodes.rs` generator gives the list's own last child).
                let following_span_start = list
                    .items
                    .first()
                    .map(|p| p.span.start)
                    .or_else(|| list.rest.as_deref().map(|r| r.span.start))
                    .unwrap_or(0);
                format_trailing_comments(list.span(), param.span(), following_span_start).fmt(f);
            }
            Self::Formal(param) => param.fmt(f),
            Self::Rest(e) => e.fmt(f),
        }
    }
}

struct FormalParametersIter<'a, 'b> {
    this: Option<Parameter<'a, 'b>>,
    params: AstNodeIterator<'b, 'a, FormalParameter<'a>>,
    rest: Option<AstNode<'b, 'a, FormalParameterRest<'a>>>,
}

impl<'a, 'b> From<&'b ParameterList<'a, 'b>> for FormalParametersIter<'a, 'b> {
    fn from(value: &'b ParameterList<'a, 'b>) -> Self {
        Self {
            this: value.this.map(|param| Parameter::This { param, list: value.list }),
            params: value.list.items().iter(),
            rest: value.list.rest(),
        }
    }
}

impl<'a, 'b> Iterator for FormalParametersIter<'a, 'b> {
    type Item = Parameter<'a, 'b>;

    fn next(&mut self) -> Option<Self::Item> {
        self.this.take().or_else(|| {
            self.params
                .next()
                .map(Parameter::Formal)
                .or_else(|| self.rest.take().map(Parameter::Rest))
        })
    }
}

pub struct ParameterList<'a, 'b> {
    list: &'b AstNode<'b, 'a, FormalParameters<'a>>,
    this: Option<AstNode<'b, 'a, TSThisParameter<'a>>>,
    layout: Option<ParameterLayout>,
    trailing_separator_override: Option<TrailingSeparator>,
}

#[derive(Debug, Copy, Clone)]
pub enum ParameterLayout {
    /// ```javascript
    /// function test() {}
    /// ```
    NoParameters,

    /// Enforce that the opening and closing parentheses aren't separated from the first token of the parameter.
    /// For example, to enforce that the `{`  and `}` of an object expression are formatted on the same line
    /// as the `(` and `)` tokens even IF the object expression itself breaks across multiple lines.
    ///
    /// ```javascript
    /// function test({
    ///     aVeryLongObjectBinding,
    ///     thatContinuesAndExceeds,
    ///     theLineWidth
    /// }) {}
    /// ```
    Hug,

    /// The default layout formats all parameters on the same line if they fit or breaks after the `(`
    /// and before the `)`.
    ///
    /// ```javascript
    /// function test(
    ///     firstParameter,
    ///     secondParameter,
    ///     thirdParameter
    /// ) {}
    /// ```
    Default,
}

impl<'a, 'b> ParameterList<'a, 'b> {
    pub fn with_layout(
        list: &'b AstNode<'b, 'a, FormalParameters<'a>>,
        this: Option<AstNode<'b, 'a, TSThisParameter<'a>>>,
        layout: ParameterLayout,
    ) -> Self {
        Self { list, this, layout: Some(layout), trailing_separator_override: None }
    }

    /// Suppresses trailing commas regardless of the `trailingComma` option,
    /// for embedded params ([`crate::JsRoot::FunctionParams`]), whose host puts its own delimiters around them.
    #[must_use]
    pub fn with_omit_trailing_separator(mut self) -> Self {
        self.trailing_separator_override = Some(TrailingSeparator::Omit);
        self
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for ParameterList<'a, '_> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        match self.layout {
            None | Some(ParameterLayout::Default | ParameterLayout::NoParameters) => {
                let has_trailing_rest = self.list.rest().is_some();

                // If it's a rest parameter, the assumption is no more
                // parameters could be added afterward, so no separator is
                // added there either.
                let trailing_separator = if has_trailing_rest {
                    TrailingSeparator::Disallowed
                } else if let Some(ts) = self.trailing_separator_override {
                    ts
                } else {
                    FormatTrailingCommas::All.trailing_separator(f.options())
                };

                let has_modifiers = self.list.items.iter().any(FormalParameter::has_modifier);
                let mut joiner = if has_modifiers {
                    f.join_nodes_with_hardline()
                } else {
                    f.join_nodes_with_soft_line()
                };
                joiner.entries_with_trailing_separator(
                    FormalParametersIter::from(self),
                    ",",
                    trailing_separator,
                );
            }
            Some(ParameterLayout::Hug) => {
                let mut join = f.join_with(space());
                join.entries_with_trailing_separator(
                    FormalParametersIter::from(self),
                    ",",
                    TrailingSeparator::Omit,
                );
            }
        }
    }
}

/// The start of an arrow function whose comments between `async` and the parameters are the first parameter's.
fn comments_after_async_start(arrow: &ArrowFunctionExpression<'_>) -> Option<u32> {
    (arrow.r#async && arrow.type_parameters.is_none()).then_some(arrow.span.start)
}

/// The line comment between the `)` and the `:` of the return type, unless it stays there.
///
/// ```ts
/// function f(a) // c
/// : string {}
/// // ->
/// function f(
///   a, // c
/// ): string {}
/// ```
///
/// Without a parameter it goes behind the signature, but only behind one with a name, as in Prettier.
fn line_comment_before_return_type<'a>(
    params: &AstNode<'_, 'a, FormalParameters<'a>>,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let (return_type, has_name) = match params.parent() {
        AstNodes::Function(function) => {
            (function.return_type.as_deref(), function.id.is_some() || function.body.is_none())
        }
        AstNodes::ArrowFunctionExpression(arrow) => (arrow.return_type.as_deref(), false),
        AstNodes::TSMethodSignature(signature) => (signature.return_type.as_deref(), true),
        AstNodes::TSCallSignatureDeclaration(signature) => {
            (signature.return_type.as_deref(), false)
        }
        AstNodes::TSConstructSignatureDeclaration(signature) => {
            (signature.return_type.as_deref(), false)
        }
        AstNodes::TSFunctionType(function) => (Some(&*function.return_type), false),
        AstNodes::TSConstructorType(constructor) => (Some(&*constructor.return_type), false),
        _ => return &[],
    };
    let Some(return_type) = return_type else { return &[] };
    if !has_name && !params.has_parameter() && get_this_param(params.parent()).is_none() {
        return &[];
    }
    let end = return_type.span.start;
    let mut gap = f.comments().all_comments_in_range(params.span.end, end);
    let is_only_line_comment = gap.next().is_some_and(|comment| {
        comment.is_line()
            && !comment.preceded_by_newline()
            && !f.comments().is_suppression_comment(comment)
    }) && gap.next().is_none();
    if is_only_line_comment {
        f.context().comments().comments_in_range(params.span.end, end)
    } else {
        &[]
    }
}

pub fn can_avoid_parentheses(arrow: &ArrowFunctionExpression<'_>, f: &JsFormatter<'_, '_>) -> bool {
    f.options().arrow_parentheses.is_as_needed()
        && arrow.params.items.len() == 1
        && arrow.params.rest.is_none()
        && arrow.type_parameters.is_none()
        && arrow.return_type.is_none()
        && {
            let param = arrow.params.items.first().unwrap();
            param.type_annotation.is_none()
                && !param.optional
                && param.initializer.is_none()
                && param.pattern.is_binding_identifier()
        }
        // Position-based: queried again inside `FormalParameter::write`, after its leading comments are printed
        && !f.comments().has_any_comment_in_range(
            comments_after_async_start(arrow).unwrap_or(arrow.params.span.start),
            arrow.params.span.end,
        )
}

/// Queried from three print phases for the same list
/// (`FormalParameters` before printing, `FormalParameter` after its leading comments, the type literal while printing),
/// so every comment check here must be position-based to give all of them the same answer.
pub fn should_hug_function_parameters<'a>(
    parameters: &AstNode<'_, 'a, FormalParameters<'a>>,
    this_param: Option<AstNode<'_, 'a, TSThisParameter<'a>>>,
    parentheses_not_needed: bool,
    f: &JsFormatter<'_, 'a>,
) -> bool {
    let list = &parameters.items();

    if list.len() > 1 || parameters.rest.is_some() {
        return false;
    }

    // `(/* comment before */ only_parameter /* comment after */)`
    let start = match parameters.parent() {
        AstNodes::ArrowFunctionExpression(arrow) => comments_after_async_start(arrow),
        _ => None,
    };
    let start = start.unwrap_or(parameters.span.start);
    let has_comment_around = |span: Span| {
        f.comments().has_any_comment_in_range(start, span.start)
            || f.comments().has_any_comment_in_range(span.end, parameters.span.end)
            || !line_comment_before_return_type(parameters, f).is_empty()
    };

    if let Some(this_param) = this_param {
        return list.is_empty()
            && this_param
                .type_annotation
                .as_ref()
                .is_none_or(|ty| matches!(ty.type_annotation, TSType::TSTypeLiteral(_)))
            && !has_comment_around(this_param.span);
    }

    // Safe because of the length check above
    let Some(only_parameter) = list.first() else { return false };

    if only_parameter.has_modifier() {
        return false;
    }

    let shape_allows_hug = match &only_parameter.pattern {
        BindingPattern::AssignmentPattern(assignment) => {
            // AssignmentPattern in catch clauses or other contexts
            assignment.left.is_destructuring_pattern() && is_huggable_expression(&assignment.right)
        }
        BindingPattern::ArrayPattern(_) | BindingPattern::ObjectPattern(_) => {
            only_parameter.initializer.as_deref().is_none_or(is_huggable_expression)
        }
        BindingPattern::BindingIdentifier(_) => {
            only_parameter.initializer.is_none()
                && (parentheses_not_needed
                    || only_parameter.type_annotation.as_ref().is_some_and(|ann| {
                        matches!(
                            &ann.type_annotation,
                            TSType::TSTypeLiteral(_) | TSType::TSMappedType(_)
                        )
                    }))
        }
    };

    shape_allows_hug && !has_comment_around(only_parameter.span)
}

/// The end of the name or the type parameters in front of the `(`, where a line comment behind the `(` stays.
/// Prettier attaches that comment to them. `None` where there is neither, or where Prettier moves the comment into the body.
fn end_of_node_before_parameters(parent: &AstNodes<'_, '_>) -> Option<u32> {
    let type_parameters = match parent {
        AstNodes::Function(function) => return function.id.as_ref().map(|id| id.span.end),
        AstNodes::TSMethodSignature(signature) => {
            let type_parameters = signature.type_parameters.as_ref();
            return Some(
                type_parameters.map_or(signature.key.span().end, |parameters| parameters.span.end),
            );
        }
        AstNodes::TSCallSignatureDeclaration(signature) => &signature.type_parameters,
        AstNodes::TSConstructSignatureDeclaration(signature) => &signature.type_parameters,
        AstNodes::TSFunctionType(function) => &function.type_parameters,
        AstNodes::TSConstructorType(constructor) => &constructor.type_parameters,
        AstNodes::ArrowFunctionExpression(arrow) => &arrow.type_parameters,
        _ => return None,
    };
    type_parameters.as_ref().map(|parameters| parameters.span.end)
}

/// Tests if all of the parameters of `expression` and also `this_param` are
/// simple enough to allow a function to group.
pub fn has_only_simple_parameters(
    parameters: &FormalParameters<'_>,
    this_param: Option<&TSThisParameter<'_>>,
    allow_type_annotations: bool,
) -> bool {
    // NOTE: A rest parameter is never considered simple.
    // Prettier only checks `param.type` is `Identifier` or not.
    // https://github.com/prettier/prettier/blob/7848357af654883e21ed05c0bbbedf89ee88750e/src/language-js/print/function.js#L72-L74
    parameters.rest.is_none()
        // `allow_type_annotations` is an arrow-only rule, and arrows never have `this`.
        && this_param.is_none_or(|this_param| this_param.type_annotation.is_none())
        && parameters
            .items
            .iter()
            .all(|parameter| is_simple_parameter(parameter, allow_type_annotations))
}

/// Tests if the single parameter is "simple", as in a plain identifier with no
/// explicit type annotation and no initializer:
///
/// Examples:
/// foo             => true
/// foo?            => true
/// foo = 'bar'     => false
/// foo: string     => false
/// {a, b}          => false
/// {a, b} = {}     => false
/// [a, b]          => false
///
fn is_simple_parameter(parameter: &FormalParameter<'_>, allow_type_annotations: bool) -> bool {
    parameter.pattern.is_binding_identifier()
        && parameter.initializer.is_none()
        && (allow_type_annotations || parameter.type_annotation.is_none())
}

/// Checks if an expression allows parameter hugging.
/// Returns `true` for empty object `{}`, empty array `[]`, or an identifier.
fn is_huggable_expression(expr: &Expression<'_>) -> bool {
    match expr {
        Expression::ObjectExpression(object) => object.properties.is_empty(),
        Expression::ArrayExpression(array) => array.elements.is_empty(),
        Expression::Identifier(_) => true,
        _ => false,
    }
}
