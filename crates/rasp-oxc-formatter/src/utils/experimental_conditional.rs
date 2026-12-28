//! Ternaries with `experimentalTernaries`.
//!
//! Ported from Prettier 3.10.3 (MIT, see `LICENSE-prettier`):
//! <https://github.com/prettier/prettier/blob/3.10.3/src/language-js/print/ternary.js>

use oxc_ast::{Comment, ast::*};
use oxc_span::{GetSpan, Span};

use crate::{
    Format,
    ast_nodes::AstNodes,
    format_args,
    formatter::{
        JsFormatter,
        prelude::*,
        trivia::{
            DanglingIndentMode, FormatDanglingComments, FormatTrailingComments, format_comment_text,
        },
    },
    parentheses::NeedsParentheses,
    print::{host_pipe, sole_member, ternary_needs_semicolon_guard},
    utils::{
        assignment_like::{AssignmentLikeLayout, is_short_argument},
        conditional::ConditionalLike,
        expression::{ExpressionLeftSide, LeftSide},
        format_node_without_trailing_comments::FormatNodeWithoutTrailingComments,
        suppressed::FormatSuppressedNode,
        typecast::is_cast_target,
    },
    write,
};

const SPACES: &str = "                        ";

pub fn write_experimental_conditional<'a>(
    conditional: &ConditionalLike<'a, '_>,
    should_extra_indent: bool,
    f: &mut JsFormatter<'_, 'a>,
) {
    if let ConditionalLike::ConditionalExpression(expression) = conditional
        && dangling_comments(expression, f)
            .any(|comment| f.comments().is_suppression_comment(comment))
    {
        write!(f, [FormatSuppressedNode(expression.span)]);
        return;
    }

    let layout = Layout::new(conditional, should_extra_indent, f);
    let content = format_with(|f| write_content(conditional, &layout, f));

    if layout.is_same_line_assignment && !layout.should_break {
        write!(f, [group(&indent(&format_args!(exact_soft_line_break(), group(&content))))]);
    } else if layout.is_same_line_assignment || layout.is_same_line_return {
        write!(f, [group(&indent(&content))]);
    } else if should_extra_indent || (layout.is_type && layout.is_in_test) {
        write!(
            f,
            [group(&format_args!(
                indent(&format_args!(soft_line_break(), content)),
                layout.breaks_type_closing_paren.then_some(soft_line_break())
            ))]
        );
    } else if layout.is_root {
        write!(f, [group(&content)]);
    } else {
        write!(f, [content]);
    }
}

struct Layout {
    is_type: bool,
    is_in_test: bool,
    ends_in_front_of_line_break: bool,
    is_root: bool,
    is_alternate_nested: bool,
    is_in_chain: bool,
    is_same_line_assignment: bool,
    is_same_line_return: bool,
    is_in_jsx: bool,
    breaks_closing: bool,
    breaks_type_closing_paren: bool,
    should_break: bool,
    hugs_alternate: bool,
    groups_test_and_consequent: bool,
    breaks_before_consequent: bool,
    guards_statement: bool,
    leaves_comments_at_end: bool,
}

impl Layout {
    fn new<'a>(
        conditional: &ConditionalLike<'a, '_>,
        should_extra_indent: bool,
        f: &mut JsFormatter<'_, 'a>,
    ) -> Self {
        let span = conditional.span();
        let is_type = matches!(conditional, ConditionalLike::TSConditionalType(_));
        let assignment_layout = f.context_mut().take_arrow_assignment_layout(span);
        let is_cast = is_cast_target(span, f);
        let parent = conditional.parent();
        let position = if is_cast { Position::Root } else { Position::of(span, parent) };
        let is_child = position != Position::Root;
        let is_in_test = position == Position::Test;

        let (is_consequent_nested, is_alternate_nested) = match conditional {
            ConditionalLike::ConditionalExpression(expression) => (
                is_nested_conditional(&expression.consequent, f),
                is_nested_conditional(&expression.alternate, f),
            ),
            ConditionalLike::TSConditionalType(ty) => (
                matches!(sole_member(&ty.true_type), TSType::TSConditionalType(_)),
                matches!(sole_member(&ty.false_type), TSType::TSConditionalType(_)),
            ),
        };
        let is_in_chain = is_alternate_nested || position == Position::Alternate;
        let has_nested = is_consequent_nested || is_alternate_nested;
        let is_in_jsx = !is_type && !is_cast && is_in_jsx(span, parent);

        let mut comments = AttachedComments::new(conditional, f);
        let hugs_alternate = match conditional {
            ConditionalLike::ConditionalExpression(expression) if !is_in_chain && !is_child => {
                if is_in_jsx {
                    matches!(expression.consequent, Expression::NullLiteral(_))
                } else {
                    !comments.on_consequent
                        && !is_cast_target(expression.consequent.span(), f)
                        && is_short_argument(
                            &expression.consequent,
                            f.options().line_width.value() / 4,
                            None,
                            f,
                        )
                        && has_at_most_nodes(&expression.test, 3, f)
                }
            }
            _ => false,
        };
        comments.has_multiline_block |=
            comments.has_multiline_block_on_alternate && !hugs_alternate;
        let groups_test_and_consequent = is_in_chain
            || (is_type && !is_child)
            || (is_child
                && matches!(
                    conditional,
                    ConditionalLike::ConditionalExpression(expression)
                        if has_at_most_nodes(&expression.test, 1, f)
                ))
            || hugs_alternate;
        let breaks_before_consequent = is_consequent_nested
            || (is_in_jsx
                && (is_child
                    || is_in_chain
                    || matches!(
                        conditional,
                        ConditionalLike::ConditionalExpression(expression)
                            if expression.consequent.is_jsx()
                                && !is_cast_target(expression.consequent.span(), f)
                    )));

        Self {
            is_type,
            is_in_test,
            ends_in_front_of_line_break: is_in_jsx && ends_in_front_of_line_break(span, parent),
            is_root: !is_child || is_in_test,
            is_alternate_nested,
            is_in_chain,
            is_same_line_assignment: !is_cast
                && assignment_layout
                    .is_some_and(|layout| layout != AssignmentLikeLayout::BreakAfterOperator)
                && matches!(
                    parent,
                    AstNodes::AssignmentExpression(_)
                        | AstNodes::VariableDeclarator(_)
                        | AstNodes::PropertyDefinition(_)
                        | AstNodes::ObjectProperty(_)
                ),
            is_same_line_return: !is_cast
                && !has_nested
                && matches!(parent, AstNodes::ReturnStatement(_) | AstNodes::ThrowStatement(_)),
            is_in_jsx,
            breaks_closing: !should_extra_indent
                && !is_cast
                && (parent.is_non_computed_member_object_span(span)
                    || host_pipe::is_left_of_pipe(span, parent, f)),
            breaks_type_closing_paren: matches!(
                conditional,
                ConditionalLike::TSConditionalType(ty) if ty.needs_parentheses(f)
            ),
            should_break: comments.has_multiline_block || has_nested,
            hugs_alternate,
            groups_test_and_consequent,
            breaks_before_consequent,
            guards_statement: matches!(
                parent,
                AstNodes::ExpressionStatement(statement)
                    if ternary_needs_semicolon_guard(statement, f)
            ),
            leaves_comments_at_end: !(is_type || is_cast || (is_in_jsx && hugs_alternate))
                && leaves_comments_at_end(span, parent),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Root,
    Test,
    Consequent,
    Alternate,
}

impl Position {
    fn of(span: Span, parent: &AstNodes<'_, '_>) -> Self {
        match parent {
            AstNodes::ConditionalExpression(parent) => {
                if parent.test.span() == span {
                    Self::Test
                } else if parent.consequent.span() == span {
                    Self::Consequent
                } else {
                    Self::Alternate
                }
            }
            AstNodes::TSConditionalType(parent) => {
                if parent.check_type.span().contains_inclusive(span)
                    || parent.extends_type.span().contains_inclusive(span)
                {
                    Self::Test
                } else if parent.true_type.span().contains_inclusive(span) {
                    Self::Consequent
                } else {
                    Self::Alternate
                }
            }
            _ => Self::Root,
        }
    }
}

pub fn breaks_after_operator(
    conditional: &ConditionalExpression<'_>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    has_nested_conditional(conditional, f) || follows_block_comment(conditional, f)
}

fn follows_block_comment(conditional: &ConditionalExpression<'_>, f: &JsFormatter<'_, '_>) -> bool {
    let span = conditional.span;
    f.context().comments().comments_before(span.start).last().is_some_and(|comment| {
        comment.is_block()
            && !comment.followed_by_newline()
            && f.source_text()
                .bytes_range(comment.span.end, span.start)
                .iter()
                .all(|byte| byte.is_ascii_whitespace() || *byte == b'(')
    }) && !comments_between(span.start, span.end, f).iter().any(Comment::is_multiline_block)
}

pub fn write_comment_after_operator(
    conditional: &ConditionalExpression<'_>,
    f: &mut JsFormatter<'_, '_>,
) {
    let comments = f.context().comments().comments_before(conditional.span.start);
    if has_nested_conditional(conditional, f)
        || !follows_block_comment(conditional, f)
        || comments.iter().any(Comment::followed_by_newline)
    {
        return;
    }
    for (index, comment) in comments.iter().enumerate() {
        if index > 0 {
            write!(f, [space()]);
        }
        write!(f, [format_comment_text(comment)]);
    }
    if comments.last().is_some_and(Comment::is_multiline_block) {
        write!(f, [space()]);
    } else {
        write!(f, [soft_line_break_or_space()]);
    }
    f.context_mut().comments_mut().skip_comments_before(conditional.span.start);
}

pub fn has_nested_conditional(
    conditional: &ConditionalExpression<'_>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    is_nested_conditional(&conditional.consequent, f)
        || is_nested_conditional(&conditional.alternate, f)
}

fn is_nested_conditional(expression: &Expression<'_>, f: &JsFormatter<'_, '_>) -> bool {
    matches!(expression, Expression::ConditionalExpression(_))
        && !is_cast_target(expression.span(), f)
}

fn is_in_jsx(span: Span, parent: &AstNodes<'_, '_>) -> bool {
    let mut child = span;
    let mut ancestor = parent;
    while let AstNodes::ConditionalExpression(conditional) = ancestor {
        if conditional.test.span() == child {
            return false;
        }
        child = conditional.span;
        ancestor = conditional.parent();
    }
    matches!(ancestor, AstNodes::JSXExpressionContainer(_))
        && !matches!(parent.parent(), AstNodes::JSXAttribute(_))
}

/// Whether a line break follows the end of a chain in JSX: in front of the `:` of a ternary around it,
/// or of the `}` of an attribute.
fn ends_in_front_of_line_break(span: Span, parent: &AstNodes<'_, '_>) -> bool {
    let mut child = span;
    let mut ancestor = parent;
    while let AstNodes::ConditionalExpression(conditional) = ancestor {
        if conditional.consequent.span() == child {
            return true;
        }
        child = conditional.span;
        ancestor = conditional.parent();
    }
    matches!(ancestor.parent(), AstNodes::JSXAttribute(_))
}

fn leaves_comments_at_end(span: Span, parent: &AstNodes<'_, '_>) -> bool {
    match parent {
        AstNodes::ConditionalExpression(conditional) => conditional.test.span() != span,
        AstNodes::JSXExpressionContainer(_) => true,
        _ => false,
    }
}

fn has_own_line_comment_at_end(
    conditional: &ConditionalExpression<'_>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let mut last = &conditional.alternate;
    while let Expression::ConditionalExpression(nested) = last {
        last = &nested.alternate;
    }
    comments_between(last.span().end, conditional.span.end, f)
        .iter()
        .any(Comment::preceded_by_newline)
}

fn starts_with_cast_operand(
    conditional: &ConditionalExpression<'_>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let start = conditional.span.start;
    !f.context().comments().all_comments_before(start).is_empty()
        && LeftSide::Expression(&conditional.test).iter().skip(1).any(|left| {
            matches!(
                left,
                LeftSide::Expression(left)
                    if is_cast_target(left.span(), f)
                        && comments_between(start, left.span().start, f).is_empty()
            )
        })
}

fn write_content<'a>(
    conditional: &ConditionalLike<'a, '_>,
    layout: &Layout,
    f: &mut JsFormatter<'_, 'a>,
) {
    let has_wide_indent = f.options().indent_width.value() > 2 || f.options().indent_style.is_tab();
    let [test_end, consequent_start, consequent_end, alternate_start] = operand_bounds(conditional);
    let span_end = conditional.span().end;

    let write_test = format_with(|f| {
        match conditional {
            ConditionalLike::ConditionalExpression(expression) => {
                let test = format_with(|f| {
                    write!(f, FormatNodeWithoutTrailingComments(&expression.test()));
                    write_trailing_comments(test_end, consequent_start, b'?', f);
                });
                if layout.guards_statement {
                    write!(f, [if_group_breaks(&token(";"))]);
                }
                if starts_with_cast_operand(expression, f) {
                    write!(f, [test]);
                } else {
                    write!(f, [ParenthesizedOnBreak(&test)]);
                }
                if is_nested_conditional(&expression.test, f) {
                    write!(f, [expand_parent()]);
                }
            }
            ConditionalLike::TSConditionalType(ty) => {
                let extends_type = format_with(|f| {
                    write!(f, FormatNodeWithoutTrailingComments(&ty.extends_type()));
                    write_trailing_comments(test_end, consequent_start, b'?', f);
                });
                write!(f, [ty.check_type(), space(), "extends", space()]);
                if matches!(
                    sole_member(&ty.extends_type),
                    TSType::TSConditionalType(_) | TSType::TSMappedType(_)
                ) {
                    write!(f, [extends_type]);
                } else {
                    write!(f, [group(&ParenthesizedOnBreak(&extends_type))]);
                }
            }
        }
        write!(f, [space(), "?"]);
    });

    let write_consequent = format_with(|f| {
        let content = format_with(|f| {
            if layout.breaks_before_consequent {
                write!(f, [hard_line_break()]);
            } else {
                write!(f, [soft_line_break_or_space()]);
            }
            match conditional {
                ConditionalLike::ConditionalExpression(expression) => {
                    write!(f, FormatNodeWithoutTrailingComments(&expression.consequent()));
                }
                ConditionalLike::TSConditionalType(ty) => {
                    write!(f, FormatNodeWithoutTrailingComments(&ty.true_type()));
                }
            }
            write_trailing_comments(consequent_end, alternate_start, b':', f);
        });
        write!(f, [indent(&content)]);
    });

    let test_id = f.group_id("conditional_test");
    let test_and_consequent_id = f.group_id("conditional_test_and_consequent");
    let when_grouped = Some(test_and_consequent_id);

    if layout.groups_test_and_consequent {
        let content = format_with(|f| {
            write!(f, [group(&write_test).with_group_id(Some(test_id))]);
            if layout.is_in_chain {
                write!(f, [write_consequent]);
            } else {
                let consequent = (&write_consequent).memoized();
                write!(
                    f,
                    [
                        if_group_breaks(&consequent).with_group_id(Some(test_id)),
                        if_group_fits_on_line(&group(&consequent)).with_group_id(Some(test_id))
                    ]
                );
            }
        });
        write!(f, [group(&content).with_group_id(when_grouped)]);
    } else {
        write!(f, [group(&write_test).with_group_id(Some(test_id)), write_consequent]);
    }

    let dangling = match conditional {
        ConditionalLike::ConditionalExpression(expression) => {
            DanglingComments::new(&expression.alternate, layout.hugs_alternate, f)
        }
        ConditionalLike::TSConditionalType(_) => DanglingComments::default(),
    };
    if !dangling.is_empty() {
        let comments = format_with(|f| {
            write!(f, [hard_line_break()]);
            dangling.write(f);
        });
        write!(f, [indent(&comments), hard_line_break()]);
    } else if layout.is_alternate_nested {
        write!(f, [hard_line_break()]);
    } else if layout.hugs_alternate {
        write!(
            f,
            [
                if_group_breaks(&soft_line_break_or_space()).with_group_id(when_grouped),
                if_group_fits_on_line(&space()).with_group_id(when_grouped)
            ]
        );
    } else {
        write!(f, [soft_line_break_or_space()]);
    }

    write!(f, ":");

    if layout.is_alternate_nested || !has_wide_indent {
        write!(f, [space()]);
    } else {
        let fill = format_with(|f| {
            if f.options().indent_style.is_tab() {
                write!(f, [text("\t")]);
            } else {
                let width = usize::from(f.options().indent_width.value()).saturating_sub(1);
                write!(f, [text(SPACES.get(..width).unwrap_or(SPACES))]);
            }
        });
        let fill_on_break =
            format_with(|f| write!(f, [if_group_breaks(&fill), if_group_fits_on_line(&space())]));
        if layout.groups_test_and_consequent {
            let when_flat = format_with(|f| {
                if layout.is_in_chain || layout.hugs_alternate {
                    write!(f, [space()]);
                } else {
                    write!(f, [fill_on_break]);
                }
            });
            write!(
                f,
                [
                    if_group_breaks(&fill).with_group_id(when_grouped),
                    if_group_fits_on_line(&when_flat).with_group_id(when_grouped)
                ]
            );
        } else {
            write!(f, [fill_on_break]);
        }
    }

    let write_alternate = format_with(|f| {
        dangling.write_remaining(f);
        match conditional {
            ConditionalLike::ConditionalExpression(expression) => {
                write!(f, FormatNodeWithoutTrailingComments(&expression.alternate()));
            }
            ConditionalLike::TSConditionalType(ty) => {
                write!(f, FormatNodeWithoutTrailingComments(&ty.false_type()));
            }
        }
        let comments = f.context().comments().comments_before(span_end);
        let count = if layout.leaves_comments_at_end {
            comments.iter().take_while(|comment| !comment.preceded_by_newline()).count()
        } else {
            comments.len()
        };
        write!(f, [FormatTrailingComments::Comments(&comments[..count])]);
    });

    if layout.is_alternate_nested {
        write!(f, [write_alternate]);
    } else {
        let alternate = format_with(|f| {
            if layout.hugs_alternate {
                let alternate = (&write_alternate).memoized();
                write!(
                    f,
                    [
                        if_group_breaks(&alternate).with_group_id(when_grouped),
                        if_group_fits_on_line(&dedent(&ParenthesizedOnBreak(&alternate)))
                            .with_group_id(when_grouped)
                    ]
                );
            } else {
                write!(f, [write_alternate]);
            }
        });
        write!(
            f,
            [group(&format_args!(
                indent(&alternate),
                format_with(|f| {
                    if !layout.is_in_jsx || layout.hugs_alternate {
                    } else if layout.ends_in_front_of_line_break {
                        // That line break comes on top of this one
                        write!(f, [if_group_breaks(&empty_line().without_expand_parent())]);
                    } else {
                        write!(f, [soft_line_break()]);
                    }
                })
            ))]
        );
    }

    if layout.breaks_closing {
        write!(f, [soft_line_break()]);
    }
    if layout.should_break {
        write!(f, [expand_parent()]);
    }
}

struct ParenthesizedOnBreak<'b, T>(&'b T);

impl<'a, T: Format<'a, JsFormatContext<'a>>> Format<'a, JsFormatContext<'a>>
    for ParenthesizedOnBreak<'_, T>
{
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(
            f,
            [if_group_breaks(&token("(")), soft_block_indent(self.0), if_group_breaks(&token(")"))]
        );
    }
}

fn operand_bounds(conditional: &ConditionalLike<'_, '_>) -> [u32; 4] {
    match conditional {
        ConditionalLike::ConditionalExpression(expression) => [
            expression.test.span().end,
            expression.consequent.span().start,
            expression.consequent.span().end,
            expression.alternate.span().start,
        ],
        ConditionalLike::TSConditionalType(ty) => [
            ty.extends_type.span().end,
            ty.true_type.span().start,
            ty.true_type.span().end,
            ty.false_type.span().start,
        ],
    }
}

fn trailing_comment_count(
    comments: &[Comment],
    mut start: u32,
    operator: u8,
    f: &JsFormatter<'_, '_>,
) -> usize {
    let source_text = f.source_text();
    let mut before_operator = 0;
    let mut operator_seen = false;
    for (index, comment) in comments.iter().enumerate() {
        if comment.span.start < start
            || source_text.contains_newline_between(start, comment.span.start)
            || f.comments().is_type_cast_comment(comment)
        {
            break;
        }
        if comment.is_line() || comment.followed_by_newline() {
            return index + 1;
        }
        operator_seen |= source_text.bytes_contain(start, comment.span.start, operator);
        if !operator_seen {
            before_operator = index + 1;
        }
        start = comment.span.end;
    }
    before_operator
}

fn write_trailing_comments(start: u32, end: u32, operator: u8, f: &mut JsFormatter<'_, '_>) {
    let comments = f.context().comments().comments_before(end);
    if !comments.is_empty() {
        let count = trailing_comment_count(comments, start, operator, f);
        write!(f, [FormatTrailingComments::Comments(&comments[..count])]);
    }
}

fn dangling_comments<'a>(
    conditional: &ConditionalExpression<'_>,
    f: &JsFormatter<'_, 'a>,
) -> impl Iterator<Item = &'a Comment> {
    let consequent_end = conditional.consequent.span().end;
    let on_operands = comments_between(consequent_end, conditional.alternate.span().start, f);
    let trailing = trailing_comment_count(on_operands, consequent_end, b':', f);
    let comments =
        comments_between(consequent_end, alternate_content_start(&conditional.alternate, f), f);
    let hugs_alternate = hugs_jsx_alternate(conditional, f);
    comments[trailing..]
        .iter()
        .filter(move |comment| is_dangling_comment(comment, hugs_alternate, f))
}

fn hugs_jsx_alternate(conditional: &ConditionalExpression<'_>, f: &JsFormatter<'_, '_>) -> bool {
    matches!(conditional.consequent, Expression::NullLiteral(_))
        && !is_nested_conditional(&conditional.alternate, f)
}

pub fn has_comment_that_breaks(
    conditional: &ConditionalExpression<'_>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    dangling_comments(conditional, f).next().is_some()
        || (!hugs_jsx_alternate(conditional, f) && has_own_line_comment_at_end(conditional, f))
        || matches!(
            &conditional.consequent,
            Expression::ConditionalExpression(nested) if has_own_line_comment_at_end(nested, f)
        )
}

fn is_dangling_comment(comment: &Comment, hugs_alternate: bool, f: &JsFormatter<'_, '_>) -> bool {
    let ends_line = comment.preceded_by_newline() || comment.followed_by_newline();
    ((comment.is_line() && ends_line)
        || (comment.is_multiline_block() && (ends_line || hugs_alternate)))
        && !f.comments().is_type_cast_comment(comment)
}

fn alternate_content_start(alternate: &Expression<'_>, f: &JsFormatter<'_, '_>) -> u32 {
    let span = alternate.span();
    if f.source_text().bytes_range(span.start, span.end).first() != Some(&b'(') {
        return span.start;
    }
    match ExpressionLeftSide::leftmost(alternate) {
        Expression::FunctionExpression(_) | Expression::ClassExpression(_) => span.start,
        leftmost => leftmost.span().start,
    }
}

#[derive(Default)]
struct DanglingComments<'a> {
    pending: &'a [Comment],
    count: usize,
    hugs_alternate: bool,
    is_reordered: bool,
}

impl<'a> DanglingComments<'a> {
    fn new(alternate: &Expression<'_>, hugs_alternate: bool, f: &JsFormatter<'_, 'a>) -> Self {
        let pending = f.context().comments().comments_before(alternate_content_start(alternate, f));
        let is_dangling = |comment: &&Comment| is_dangling_comment(comment, hugs_alternate, f);
        let leading_run = pending.iter().take_while(is_dangling).count();
        let count = pending.iter().filter(is_dangling).count();
        let can_reorder = pending.iter().all(|comment| {
            !f.comments().is_type_cast_comment(comment)
                && !f.comments().is_suppression_comment(comment)
        });
        if count > leading_run && can_reorder {
            Self { pending, count, hugs_alternate, is_reordered: true }
        } else {
            Self { pending, count: leading_run, hugs_alternate, is_reordered: false }
        }
    }

    fn is_empty(&self) -> bool {
        self.count == 0
    }

    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if !self.is_reordered {
            let comments = &self.pending[..self.count];
            write!(
                f,
                [FormatDanglingComments::Comments { comments, indent: DanglingIndentMode::None }]
            );
            return;
        }
        let mut is_first = true;
        for comment in self.pending {
            if is_dangling_comment(comment, self.hugs_alternate, f) {
                let has_blank_line = f.lines_before_comment(comment) > 1;
                if has_blank_line && !is_first {
                    write!(f, [empty_line()]);
                } else if !is_first {
                    write!(f, [hard_line_break()]);
                }
                is_first = false;
                write!(f, [format_comment_text(comment)]);
            }
        }
    }

    fn write_remaining(&self, f: &mut JsFormatter<'_, 'a>) {
        let Some(last) = self.pending.last().filter(|_| self.is_reordered) else {
            return;
        };
        let mut starts_line = true;
        for comment in self.pending {
            if !is_dangling_comment(comment, self.hugs_alternate, f) {
                write!(f, [format_comment_text(comment)]);
                if !comment.followed_by_newline() {
                    write!(f, [space()]);
                    starts_line = false;
                } else if starts_line {
                    write!(f, [hard_line_break()]);
                } else {
                    write!(f, [soft_line_break_or_space()]);
                }
            }
        }
        f.context_mut().comments_mut().skip_comments_before(last.span.end);
    }
}

#[derive(Default)]
struct AttachedComments {
    on_consequent: bool,
    has_multiline_block: bool,
    has_multiline_block_on_alternate: bool,
}

impl AttachedComments {
    fn new(conditional: &ConditionalLike<'_, '_>, f: &JsFormatter<'_, '_>) -> Self {
        let span = conditional.span();
        if !f.comments().has_any_comment_in_range(span.start, span.end) {
            return Self::default();
        }
        let [test_end, consequent_start, consequent_end, alternate_start] =
            operand_bounds(conditional);
        let (test_start, alternate_end) = match conditional {
            ConditionalLike::ConditionalExpression(expression) => {
                (expression.test.span().start, expression.alternate.span().end)
            }
            ConditionalLike::TSConditionalType(ty) => {
                (ty.check_type.span().start, ty.false_type.span().end)
            }
        };
        let around_test = comments_between(test_end, consequent_start, f);
        let after_consequent = comments_between(consequent_end, alternate_start, f);
        let on_test = trailing_comment_count(around_test, test_end, b'?', f);
        let trailing = trailing_comment_count(after_consequent, consequent_end, b':', f);

        let is_multiline = |comments: &[Comment]| comments.iter().any(Comment::is_multiline_block);
        let mut has_multiline_block = is_multiline(comments_between(span.start, test_start, f))
            || is_multiline(around_test)
            || is_multiline(&after_consequent[..trailing])
            || is_multiline(comments_between(alternate_end, span.end, f));
        match conditional {
            ConditionalLike::ConditionalExpression(expression) => {
                has_multiline_block |=
                    [&expression.test, &expression.consequent, &expression.alternate]
                        .iter()
                        .any(|operand| is_multiline(comments_in_empty_node(operand, f)));
            }
            ConditionalLike::TSConditionalType(ty) => {
                has_multiline_block |= is_multiline(comments_between(
                    ty.check_type.span().end,
                    ty.extends_type.span().start,
                    f,
                ));
            }
        }

        let on_alternate = after_consequent[trailing..].iter().any(|comment| {
            comment.is_multiline_block()
                && (matches!(conditional, ConditionalLike::TSConditionalType(_))
                    || !is_dangling_comment(comment, false, f))
        });

        Self {
            on_consequent: trailing > 0
                || on_test < around_test.len()
                || f.comments().has_any_comment_in_range(consequent_start, consequent_end),
            has_multiline_block,
            has_multiline_block_on_alternate: on_alternate,
        }
    }
}

fn comments_between<'a>(start: u32, end: u32, f: &JsFormatter<'_, 'a>) -> &'a [Comment] {
    let comments = f.context().comments();
    let skipped = comments.all_comments_before(start).len();
    comments.all_comments_before(end).get(skipped..).unwrap_or_default()
}

fn comments_in_empty_node<'a>(
    expression: &Expression<'_>,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let span = expression.span();
    match expression {
        Expression::ObjectExpression(object) if object.properties.is_empty() => {
            comments_between(span.start, span.end, f)
        }
        Expression::ArrayExpression(array) if array.elements.is_empty() => {
            comments_between(span.start, span.end, f)
        }
        Expression::CallExpression(call) if call.arguments.is_empty() => {
            comments_between(call.callee.span().end, span.end, f)
        }
        _ => &[],
    }
}

fn has_at_most_nodes(expression: &Expression<'_>, limit: usize, f: &JsFormatter<'_, '_>) -> bool {
    let mut count = NodeCount { left: limit, f };
    if is_cast_target(expression.span(), f) {
        count.child(expression)
    } else {
        count.children(expression)
    }
}

struct NodeCount<'b, 'f, 'a> {
    left: usize,
    f: &'b JsFormatter<'f, 'a>,
}

impl NodeCount<'_, '_, '_> {
    fn take(&mut self, nodes: usize) -> bool {
        let Some(left) = self.left.checked_sub(nodes) else {
            return false;
        };
        self.left = left;
        true
    }

    fn child(&mut self, expression: &Expression<'_>) -> bool {
        // The parentheses of a type cast are a node too
        self.take(1 + usize::from(is_cast_target(expression.span(), self.f)))
            && self.children(expression)
    }

    fn private_name(&mut self) -> bool {
        self.take(if self.f.context().source_type().is_typescript() { 1 } else { 2 })
    }

    fn children(&mut self, expression: &Expression<'_>) -> bool {
        match expression {
            Expression::TaggedTemplateExpression(tagged) => {
                self.take(1 + usize::from(tagged.type_arguments.is_some()))
                    && self.child(&tagged.tag)
            }
            Expression::UnaryExpression(unary) => self.child(&unary.argument),
            Expression::AwaitExpression(argument) => self.child(&argument.argument),
            Expression::YieldExpression(argument) => {
                argument.argument.as_ref().is_none_or(|argument| self.child(argument))
            }
            Expression::UpdateExpression(update) => match update.argument.get_expression() {
                Some(argument) => self.child(argument),
                None => {
                    self.take(1)
                        && update
                            .argument
                            .as_member_expression()
                            .is_none_or(|member| self.member(member))
                }
            },
            Expression::BinaryExpression(binary) => {
                self.child(&binary.left) && self.child(&binary.right)
            }
            Expression::LogicalExpression(logical) => {
                self.child(&logical.left) && self.child(&logical.right)
            }
            Expression::PrivateInExpression(private) => {
                self.private_name() && self.child(&private.right)
            }
            Expression::ConditionalExpression(conditional) => {
                self.child(&conditional.test)
                    && self.child(&conditional.consequent)
                    && self.child(&conditional.alternate)
            }
            Expression::CallExpression(call) => {
                self.take(usize::from(call.type_arguments.is_some())) && self.child(&call.callee)
            }
            Expression::NewExpression(new) => {
                self.take(usize::from(new.type_arguments.is_some())) && self.child(&new.callee)
            }
            Expression::ImportExpression(import) => {
                self.child(&import.source)
                    && import.options.as_ref().is_none_or(|options| self.child(options))
            }
            Expression::StaticMemberExpression(_)
            | Expression::ComputedMemberExpression(_)
            | Expression::PrivateFieldExpression(_) => {
                expression.as_member_expression().is_none_or(|member| self.member(member))
            }
            Expression::ChainExpression(chain) => {
                self.take(usize::from(self.f.context().source_type().is_typescript()))
                    && match &chain.expression {
                        ChainElement::CallExpression(call) => {
                            self.take(usize::from(call.type_arguments.is_some()))
                                && self.child(&call.callee)
                        }
                        ChainElement::TSNonNullExpression(assertion) => {
                            self.child(&assertion.expression)
                        }
                        element => {
                            element.as_member_expression().is_none_or(|member| self.member(member))
                        }
                    }
            }
            Expression::AssignmentExpression(assignment) => {
                self.take(1)
                    && assignment
                        .left
                        .get_expression()
                        .is_none_or(|expression| self.child(expression))
                    && assignment
                        .left
                        .as_member_expression()
                        .is_none_or(|member| self.member(member))
                    && self.child(&assignment.right)
            }
            Expression::FunctionExpression(function) => self.take(
                1 + usize::from(function.id.is_some())
                    + usize::from(function.type_parameters.is_some())
                    + 2 * usize::from(function.return_type.is_some()),
            ),
            Expression::ArrowFunctionExpression(arrow) => {
                self.take(
                    usize::from(arrow.type_parameters.is_some())
                        + 2 * usize::from(arrow.return_type.is_some()),
                ) && match arrow.get_expression() {
                    Some(body) => self.child(body),
                    None => self.take(1),
                }
            }
            Expression::ClassExpression(class) => {
                self.take(1 + usize::from(class.id.is_some()))
                    && class.heritage_expression().is_none_or(|heritage| self.child(heritage))
            }
            Expression::ImportMeta(_) | Expression::NewTarget(_) | Expression::JSXFragment(_) => {
                self.take(2)
            }
            Expression::JSXElement(element) => {
                let tags = 1 + usize::from(element.closing_element.is_some());
                self.take(tags * (1 + tag_name_nodes(&element.opening_element.name)))
            }
            Expression::TSAsExpression(cast) => {
                self.child(&cast.expression) && self.type_child(&cast.type_annotation)
            }
            Expression::TSSatisfiesExpression(cast) => {
                self.child(&cast.expression) && self.type_child(&cast.type_annotation)
            }
            Expression::TSTypeAssertion(cast) => {
                self.child(&cast.expression) && self.type_child(&cast.type_annotation)
            }
            Expression::TSNonNullExpression(assertion) => self.child(&assertion.expression),
            Expression::TSInstantiationExpression(instantiation) => {
                self.take(1) && self.child(&instantiation.expression)
            }
            _ => true,
        }
    }

    fn member(&mut self, member: &MemberExpression<'_>) -> bool {
        self.child(member.object())
            && match member {
                MemberExpression::StaticMemberExpression(_) => self.take(1),
                MemberExpression::ComputedMemberExpression(member) => {
                    self.child(&member.expression)
                }
                MemberExpression::PrivateFieldExpression(_) => self.private_name(),
            }
    }

    fn type_child(&mut self, ty: &TSType<'_>) -> bool {
        self.take(1)
            && match ty {
                TSType::TSTypeReference(reference) => {
                    self.take(usize::from(reference.type_arguments.is_some()))
                        && self.take(match &reference.type_name {
                            TSTypeName::QualifiedName(_) => 3,
                            _ => 1,
                        })
                }
                TSType::TSArrayType(array) => self.type_child(&array.element_type),
                TSType::TSLiteralType(_) => self.take(1),
                TSType::TSUnionType(_)
                | TSType::TSIntersectionType(_)
                | TSType::TSTupleType(_)
                | TSType::TSTypeLiteral(_) => true,
                ty => ty.is_keyword() || self.take(usize::MAX),
            }
    }
}

fn tag_name_nodes(name: &JSXElementName<'_>) -> usize {
    match name {
        JSXElementName::NamespacedName(_) => 3,
        JSXElementName::MemberExpression(member) => {
            let mut nodes = 3;
            let mut object = &member.object;
            while let JSXMemberExpressionObject::MemberExpression(member) = object {
                nodes += 2;
                object = &member.object;
            }
            nodes
        }
        _ => 1,
    }
}
