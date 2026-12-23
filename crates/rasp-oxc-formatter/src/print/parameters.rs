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
            FormatLeadingComments, FormatTrailingComments, first_nestled_comment,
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

use super::{FormatTypeAnnotation, FormatWrite, object_pattern_like::has_nested_pattern};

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

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, FormalParameters<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        // `function foo /**/ () {}`
        //               ^^^ keep comments printed before parameters
        let comments = f.context().comments().comments_before(self.span.start);
        // `function /**/ (a) {}` has no name in front of the comment: it leads the first parameter or the body
        let moves_behind = !comments.is_empty()
            && (is_anonymous_function(self)
                || is_signature_with_parameters(self)
                || moves_behind_arrow_parenthesis(self)
                || matches!(self.parent(), AstNodes::Function(function)
                    if !function.params.items.is_empty() || !matches!(function.parent(), AstNodes::MethodDefinition(_)))
                    && comments.iter().any(|comment| f.comments().is_type_cast_comment(comment)));
        if !comments.is_empty() && !moves_behind {
            write!(f, FormatTrailingComments::Comments(comments));
        }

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

        match layout {
            ParameterLayout::NoParameters if moves_behind => {}
            ParameterLayout::NoParameters => {
                write!(f, format_dangling_comments(self.span()).with_soft_block_indent());
            }
            ParameterLayout::Hug => {
                write!(f, ParameterList::with_layout(self, this_param, layout));
            }
            ParameterLayout::Default => {
                write!(
                    f,
                    soft_block_indent(&format_args!(&ParameterList::with_layout(
                        self, this_param, layout
                    )))
                );
            }
        }

        if !parentheses_not_needed {
            write!(f, [")"]);
        }
    }
}

/// Whether a comment behind `async` goes behind the `(` of the arrow function:
/// `async /* c */ (a) => b` -> `async (/* c */ a) => b`, `async /* c */ () => b` -> `async () => /* c */ b`
fn moves_behind_arrow_parenthesis(params: &AstNode<'_, '_, FormalParameters<'_>>) -> bool {
    matches!(params.parent(), AstNodes::ArrowFunctionExpression(arrow)
        if params.has_parameter() || arrow.type_parameters.is_none())
}

/// The parameters of a signature that is no function of its own: a comment in front of the `(` leads the first one.
/// `declare function f /* c */ (a);` -> `declare function f(/* c */ a);`
fn is_signature_with_parameters(params: &AstNode<'_, '_, FormalParameters<'_>>) -> bool {
    (params.has_parameter() || get_this_param(params.parent()).is_some())
        && match params.parent() {
            AstNodes::Function(function) => {
                function.body.is_none()
                    && !matches!(function.parent(), AstNodes::MethodDefinition(_))
            }
            AstNodes::TSFunctionType(_)
            | AstNodes::TSConstructorType(_)
            | AstNodes::TSCallSignatureDeclaration(_)
            | AstNodes::TSConstructSignatureDeclaration(_)
            | AstNodes::TSMethodSignature(_) => true,
            _ => false,
        }
}

fn is_anonymous_function(list: &AstNode<'_, '_, FormalParameters<'_>>) -> bool {
    let AstNodes::Function(function) = list.parent() else { return false };
    function.id.is_none()
        && !matches!(
            list.grand_parent(),
            AstNodes::MethodDefinition(_) | AstNodes::ObjectMethodProperty(_)
        )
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
                let pattern = self.pattern();
                if self.type_annotation.is_some()
                    && matches!(self.pattern, BindingPattern::BindingIdentifier(_))
                {
                    write!(f, FormatNodeWithoutTrailingComments(&pattern));
                } else {
                    write!(f, pattern);
                }
                if self.optional {
                    write!(f, "?");
                }

                write!(f, FormatTypeAnnotation(self.type_annotation()));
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
        let breaks_pattern = self.initializer.is_none()
            && !is_in_function_with_body(self.parent())
            && matches!(&self.pattern, BindingPattern::ObjectPattern(it) if has_nested_pattern(it));

        if is_hug_parameter && decorators.is_empty() {
            write!(f, [&content]);
        } else if decorators.is_empty() {
            write!(f, [group(&content).should_expand(breaks_pattern)]);
        } else {
            write!(f, [group(&format_args!(decorators, group(&content)))]);
        }
    }
}

fn is_in_function_with_body(parameters: &AstNodes<'_, '_>) -> bool {
    match parameters.parent() {
        AstNodes::ArrowFunctionExpression(_) => true,
        AstNodes::Function(function) => function.body.is_some(),
        _ => false,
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
                if following_span_start == 0 {
                    write_comments_behind_last_parameter(list, param.span(), f);
                }
            }
            Self::Formal(param) => {
                param.fmt(f);
                write_comments_behind_parameters(param.parent(), param.span(), f);
            }
            Self::Rest(rest) => {
                rest.fmt(f);
                write_comments_behind_parameters(rest.parent(), rest.span(), f);
            }
        }
    }
}

/// A comment that ends its line between the `)` and the return type trails the last parameter,
/// and so does a block comment in front of the body
/// (Prettier attaches it to the node in front of it).
fn write_comments_behind_parameters<'a>(
    list: &AstNodes<'_, 'a>,
    parameter: Span,
    f: &mut JsFormatter<'_, 'a>,
) {
    if f.comments().unprinted_comments().is_empty() {
        return;
    }
    let AstNodes::FormalParameters(list) = list else { return };
    let last = list
        .rest
        .as_ref()
        .map_or_else(|| list.items.last().map(|item| item.span), |rest| Some(rest.span));
    if last == Some(parameter) {
        write_comments_behind_last_parameter(list, parameter, f);
    }
}

fn write_comments_behind_last_parameter<'a>(
    list: &AstNode<'_, 'a, FormalParameters<'a>>,
    parameter: Span,
    f: &mut JsFormatter<'_, 'a>,
) {
    let return_type = match list.parent() {
        AstNodes::Function(function) => function.return_type.as_deref(),
        AstNodes::TSMethodSignature(method) => method.return_type.as_deref(),
        AstNodes::TSCallSignatureDeclaration(call) => call.return_type.as_deref(),
        AstNodes::TSConstructSignatureDeclaration(construct) => construct.return_type.as_deref(),
        AstNodes::TSFunctionType(function) => Some(function.return_type.as_ref()),
        AstNodes::TSConstructorType(constructor) => Some(constructor.return_type.as_ref()),
        _ => None,
    };
    let comments = f.context().comments();
    let mut is_behind_waiting = false;
    let comments = if let Some(return_type) = return_type {
        comments.get_trailing_comments(
            Span::new(list.span.start, return_type.span.end),
            parameter,
            return_type.span.start,
        )
    } else if matches!(list.parent(), AstNodes::Function(function) if function.body.is_some())
        && !comments.has_comment_before(list.span.end)
    {
        is_behind_waiting = comments
            .all_comments_in_range(parameter.end, list.span.end)
            .any(|comment| comment.is_line() || comment.preceded_by_newline());
        block_comments_in_front_of_body(list.span.end, f)
    } else {
        &[]
    };
    if is_behind_waiting {
        write!(f, FormatTrailingComments::BehindWaiting(comments));
    } else {
        write!(f, FormatTrailingComments::Comments(comments));
    }
}

/// Those behind the `)` or the return type up to the end of the line. A line comment goes into the body,
/// and a type comment stays in front of it.
pub fn block_comments_in_front_of_body<'a>(
    signature_end: u32,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let comments = f.context().comments();
    let run = comments.end_of_line_comments_after(signature_end);
    let count = run
        .iter()
        .take_while(|comment| {
            comment.is_block()
                && !comments.is_type_cast_comment(comment)
                && !comments.is_suppression_comment(comment)
        })
        .count();
    &run[..first_nestled_comment(run, count, f.source_text())]
}

/// Like [`write_comments_behind_parameters`] without parameters: the comment trails the name.
pub fn write_comments_behind_empty_parameters(
    list: &FormalParameters<'_>,
    return_type: Option<&TSTypeAnnotation<'_>>,
    has_body: bool,
    f: &mut JsFormatter<'_, '_>,
) {
    if list.has_parameter() || f.comments().has_comment_before(list.span.end) {
        return;
    }
    let Some(return_type) = return_type else {
        if has_body {
            write!(
                f,
                FormatTrailingComments::Comments(block_comments_in_front_of_body(list.span.end, f))
            );
        }
        return;
    };
    let comments = f.context().comments().comments_before(return_type.span.start);
    let count = comments
        .iter()
        .take_while(|comment| !comment.preceded_by_newline() && comment.followed_by_newline())
        .count();
    write!(f, FormatTrailingComments::Comments(&comments[..count]));
}

/// The comments in front of the first parameter that end their line trail the name or the type parameters:
/// `function f( // c⏎ a);` -> `function f(a); // c`
/// A type stays with the first parameter: `function f(/** @type {T} */⏎ a) {}`
pub fn write_comments_in_front_of_parameters(
    list: &FormalParameters<'_>,
    this: Option<&TSThisParameter<'_>>,
    f: &mut JsFormatter<'_, '_>,
) {
    let first = this
        .map(|this| this.span)
        .or_else(|| list.items.first().map(|parameter| parameter.span))
        .or_else(|| list.rest.as_ref().map(|rest| rest.span));
    let Some(first) = first else { return };
    // Suppressed parameters print their comments themselves
    if f.comments().has_trailing_suppression_comment(list.span.end) {
        return;
    }
    let comments = f.context().comments().comments_before(first.start);
    let same_line = comments.iter().take_while(|comment| !comment.preceded_by_newline()).count();
    let comments = &comments[..same_line];
    // Only the last one can end the line
    if !comments.last().is_some_and(Comment::followed_by_newline) {
        return;
    }
    let is_type = |comment: &Comment| f.comments().is_type_cast_comment(comment);
    let first_type = comments.iter().position(is_type).unwrap_or(comments.len());
    let types = comments[first_type..].iter().take_while(|comment| is_type(comment)).count();
    let (comments, behind) = comments.split_at(first_type + types);
    let (in_front, types) =
        comments.split_at(first_nestled_comment(comments, first_type, f.source_text()));
    write!(f, FormatTrailingComments::Comments(in_front));
    write!(f, FormatTrailingComments::AheadOf(types, behind));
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

/// Returns `true` if parentheses can be safely avoided and the `arrow_parentheses` formatter option allows it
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
        && !f.comments().has_any_comment_in_range(arrow.params.span.start, arrow.params.span.end)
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
    let has_comment_around = |span: Span| {
        f.comments().has_any_comment_in_range(parameters.span.start, span.start)
            || f.comments().has_any_comment_in_range(span.end, parameters.span.end)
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
