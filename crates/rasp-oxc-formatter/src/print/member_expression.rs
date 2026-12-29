use std::{cell::RefCell, ops::ControlFlow};

use oxc_ast::ast::*;
use oxc_formatter_core::Format;
use oxc_span::{GetSpan, Span};
use rustc_hash::FxHashMap;

use crate::{
    JsLabels,
    ast_nodes::{AstNode, AstNodes},
    format_args,
    formatter::{
        JsFormatter,
        prelude::*,
        trivia::{FormatLeadingComments, FormatTrailingComments},
    },
    utils::{
        expression::as_call_expression_without_chain_wrappers,
        member_chain::chain_member::FormatComputedMemberExpressionWithoutObject,
        statement_body::write_boundary_behind_line_comment, typecast::is_cast_target,
    },
    write,
};

use super::FormatWrite;

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ComputedMemberExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let object = self.object();
        let comments = match &self.expression {
            Expression::Identifier(property) => {
                comments_above_property(&object, property.span.start, f)
            }
            _ => &[],
        };
        write_object(&object, comments, self.parent(), f);
        write_boundary_behind_line_comment(f);
        FormatComputedMemberExpressionWithoutObject(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, StaticMemberExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_non_computed_member(self.object(), self.optional(), self.property(), false, f);
    }
}

/// `a.#b` is laid out the same as `a.b`.
impl<'a> FormatWrite<'a> for AstNode<'_, 'a, PrivateFieldExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_non_computed_member(self.object(), self.optional(), self.field(), true, f);
    }
}

/// A line comment behind the object ends its line, the property follows on the next one.
/// Whether the pending comments go in front of the `.`.
/// TypeScript refuses `a./* c` + a line break + `*/ b as T`, so one of several lines never goes behind it.
fn keeps_comments_before_operator(property_start: u32, f: &JsFormatter<'_, '_>) -> bool {
    let comments = f.comments();
    comments.has_leading_own_line_comment(property_start)
        || comments.comments_before(property_start).iter().any(Comment::is_multiline_block)
}

/// Writes `a.b` or `a.#b`.
fn write_non_computed_member<'b, 'a, P: GetSpan>(
    object: AstNode<'b, 'a, Expression<'a>>,
    optional: bool,
    property: AstNode<'b, 'a, P>,
    property_is_private: bool,
    f: &mut JsFormatter<'_, 'a>,
) where
    AstNode<'b, 'a, P>: Format<'a, JsFormatContext<'a>>,
{
    let comments = if property_is_private {
        &[]
    } else {
        comments_above_property(&object, property.span().start, f)
    };
    // Before the recording: printing the object consumes its cast comment
    let object_is_cast_target = is_cast_target(object.span(), f);
    let is_member_chain = {
        let start = f.elements().len();
        write_object(&object, comments, property.parent().parent(), f);
        f.elements()[start..].has_label(LabelId::of(JsLabels::MemberChain))
            && !has_non_null_assertion(&object, f)
    };
    write_boundary_behind_line_comment(f);
    let property_start = property.span().start;
    // The member expression itself
    let member = property.parent();

    match layout(
        &object,
        property_start,
        property_is_private,
        member,
        is_member_chain,
        object_is_cast_target,
        f,
    ) {
        StaticMemberLayout::NoBreak => {
            let format_no_break = format_with(|f| write!(f, [operator_token(optional), property]));

            if is_member_chain {
                write!(f, [labelled(LabelId::of(JsLabels::MemberChain), &format_no_break)]);
            } else {
                write!(f, [format_no_break]);
            }
        }
        StaticMemberLayout::BreakAfterObject => {
            write!(
                f,
                [group(&indent(&format_args!(
                    soft_line_break(),
                    &format_with(|f| {
                        if keeps_comments_before_operator(property_start, f) {
                            let comments = f.context().comments().comments_before(property_start);
                            write!(
                                f,
                                [FormatLeadingComments::Comments(comments), soft_line_break()]
                            );
                        }
                    }),
                    operator_token(optional),
                    property,
                )))]
            );
        }
    }
}

/// The comments that start on lines of their own between an object and a property that is a name.
/// Outside of a member chain they lead the whole member expression:
/// ```js
/// a = b
///   // c
///   .d;
/// ```
/// Those behind the `.` or `[` stay there, and a type cast stays behind its comment.
fn comments_above_property<'a>(
    object: &Expression<'_>,
    property_start: u32,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let unprinted = f.comments().unprinted_comments();
    if unprinted.first().is_none_or(|next| next.span.start >= property_start) {
        return &[];
    }
    all_comments_above_property(object, property_start, f)
}

/// Position-based variant of [`comments_above_property`].
fn all_comments_above_property<'a>(
    object: &Expression<'_>,
    property_start: u32,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let comments = f.context().comments();
    let object_span = object.span();
    let gap = comments.all_comments_in_range(object_span.end, property_start).as_slice();
    let Some(start) = gap.iter().position(Comment::preceded_by_newline) else {
        return &[];
    };
    let behind = &gap[start + 1..];
    let count = behind
        .iter()
        .zip(&gap[start..])
        .take_while(|(comment, previous)| {
            f.source_text().is_blank_between(previous.span.end, comment.span.start, "")
        })
        .count();
    let above = &gap[start..=start + count];
    if above.iter().any(|comment| {
        comments.is_suppression_comment(comment) || comments.is_type_cast_comment(comment)
    }) {
        return &[];
    }
    if is_cast_target(object_span, f) || comments.starts_with_type_cast(object_span.start) {
        &[]
    } else {
        above
    }
}

/// See [`comments_above_property`].
pub fn comments_leading_member<'a>(
    member: &MemberExpression<'_>,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let Some(property_start) = name_start(member) else { return &[] };
    comments_above_property(member.object(), property_start, f)
}

/// Whether comments lead the member expression, printed already or not, see [`comments_above_property`].
pub fn has_comments_leading_member(member: &MemberExpression<'_>, f: &JsFormatter<'_, '_>) -> bool {
    name_start(member)
        .is_some_and(|start| !all_comments_above_property(member.object(), start, f).is_empty())
}

fn name_start(member: &MemberExpression<'_>) -> Option<u32> {
    match member {
        MemberExpression::StaticMemberExpression(member) => Some(member.property.span.start),
        MemberExpression::ComputedMemberExpression(member) => match &member.expression {
            Expression::Identifier(property) => Some(property.span.start),
            _ => None,
        },
        MemberExpression::PrivateFieldExpression(_) => None,
    }
}

/// Writes the object of a member expression behind the comments that lead the whole expression.
fn write_object<'a>(
    object: &AstNode<'_, 'a, Expression<'a>>,
    comments: &'a [Comment],
    member_parent: &AstNodes<'_, 'a>,
    f: &mut JsFormatter<'_, 'a>,
) {
    let (Some(first), Some(last)) = (comments.first(), comments.last()) else {
        return write!(f, object);
    };
    // Behind the `=` of a default value, a comment trails the object in the next run, in front of this one:
    // ```js
    // function f(a = b // c
    // // d
    // .e) {}
    // ```
    let object_span = object.span();
    if f.comments()
        .comments_in_range(object_span.end, first.span.start)
        .iter()
        .any(Comment::is_line)
        && starts_default_value(object_span.start, member_parent)
    {
        return write!(f, object);
    }
    // In the parentheses of a name: `(⏎ // c⏎ a)⏎ // d⏎ .b`
    if matches!(object.as_ref(), Expression::Identifier(_)) {
        let leading = f.context().comments().comments_before(object.span().start);
        if leading.first().is_some_and(Comment::preceded_by_newline) {
            write!(f, FormatLeadingComments::Comments(leading));
        }
    }
    write!(f, FormatLeadingComments::OutOfOrder(comments));
    f.context_mut().comments_mut().note_moved_to_front(first);
    let previous_limit = f.context_mut().comments_mut().limit_comments_up_to(first.span.start);
    write!(f, object);
    let behind_object = f.context().comments().comments_before(first.span.start);
    write!(f, FormatTrailingComments::Comments(behind_object));
    write_boundary_behind_line_comment(f);
    let cursor = f.context_mut().comments_mut();
    cursor.restore_view_limit(previous_limit);
    cursor.skip_comments_before(last.span.end);
}

/// Whether the outermost expression that starts at `start` is the default value of a pattern or the value of an enum member.
fn starts_default_value(start: u32, mut parent: &AstNodes<'_, '_>) -> bool {
    while parent.span().start == start && !matches!(parent, AstNodes::Program(_)) {
        parent = parent.parent();
    }
    matches!(
        parent,
        AstNodes::FormalParameter(_)
            | AstNodes::AssignmentPattern(_)
            | AstNodes::AssignmentTargetWithDefault(_)
            | AstNodes::AssignmentTargetPropertyIdentifier(_)
            | AstNodes::TSEnumMember(_)
    )
}

const STEPS_BEFORE_REMEMBERING: usize = 16;

#[derive(Debug, Default)]
pub struct ChainAnswers {
    non_null_below: Answers,
    breaks_after_object: Answers,
}

type Answers = RefCell<FxHashMap<Span, bool>>;

fn walk_once<T: Copy>(
    answers: &Answers,
    mut node: T,
    span_of: impl Fn(T) -> Span,
    step: impl Fn(T) -> ControlFlow<bool, T>,
) -> bool {
    let mut passed = Vec::new();
    let mut walked = 0;
    let answer = loop {
        match step(node) {
            ControlFlow::Break(answer) => break answer,
            ControlFlow::Continue(next) => {
                if walked >= STEPS_BEFORE_REMEMBERING {
                    let span = span_of(node);
                    if let Some(answer) = answers.borrow().get(&span) {
                        break *answer;
                    }
                    passed.push(span);
                }
                walked += 1;
                node = next;
            }
        }
    };
    answers.borrow_mut().extend(passed.into_iter().map(|span| (span, answer)));
    answer
}

fn has_non_null_assertion<'a>(object: &Expression<'a>, f: &JsFormatter<'_, 'a>) -> bool {
    let answers = &f.context().chain_answers().non_null_below;
    walk_once(answers, object, GetSpan::span, |object| {
        let member = match object {
            Expression::TSNonNullExpression(_) => return ControlFlow::Break(true),
            Expression::ChainExpression(chain) => match &chain.expression {
                ChainElement::TSNonNullExpression(_) => return ControlFlow::Break(true),
                element => element.as_member_expression(),
            },
            _ => object.as_member_expression(),
        };
        member.map_or(ControlFlow::Break(false), |member| ControlFlow::Continue(member.object()))
    })
}

#[derive(Debug, Copy, Clone)]
enum StaticMemberLayout {
    /// Forces that there's no line break between the object, operator, and member
    NoBreak,

    /// Breaks the static member expression after the object if the whole expression doesn't fit on a single line
    BreakAfterObject,
}

fn operator_token(optional: bool) -> &'static str {
    if optional { "?." } else { "." }
}

/// `object_is_cast_target`:
/// a cast-target object is neither a call nor an identifier to the rules below (see `is_cast_target`).
fn layout<'a>(
    object: &Expression<'a>,
    property_start: u32,
    property_is_private: bool,
    member: &AstNodes<'_, 'a>,
    is_member_chain: bool,
    object_is_cast_target: bool,
    f: &JsFormatter<'_, 'a>,
) -> StaticMemberLayout {
    if keeps_comments_before_operator(property_start, f) {
        return StaticMemberLayout::BreakAfterObject;
    }

    // `a.b.c!` and `a.b?.c`
    // `TSNonNullExpression` is a wrapper node for `!`, and `ChainExpression` is a wrapper node for `?.`,
    // so we need to skip them to find the real parent node.
    let mut parent = member.parent();
    while matches!(parent, AstNodes::TSNonNullExpression(_) | AstNodes::ChainExpression(_)) {
        parent = parent.parent();
    }

    let is_nested = match parent {
        AstNodes::AssignmentExpression(_) | AstNodes::VariableDeclarator(_) => {
            let no_break = !object_is_cast_target
                && as_call_expression_without_chain_wrappers(object)
                    .is_some_and(|call| !call.arguments.is_empty());

            if no_break || is_member_chain {
                return StaticMemberLayout::NoBreak;
            }

            false
        }
        _ => parent.is_member_expression() && !is_cast_target(member.span(), f),
    };

    // `a.b` stays together unless it is the object of another member; `this.b`, `super.b` and `a.#b` can break.
    if !is_nested
        && !object_is_cast_target
        && !property_is_private
        && matches!(object, Expression::Identifier(_))
        && matches!(member, AstNodes::StaticMemberExpression(_))
    {
        return StaticMemberLayout::NoBreak;
    }

    if is_cast_target(member.span(), f) {
        return StaticMemberLayout::BreakAfterObject;
    }

    let chain_is_a_node = f.context().source_type().is_typescript();
    let answers = &f.context().chain_answers().breaks_after_object;
    let breaks_after_object = walk_once(answers, member.parent(), AstNodes::span, |ancestor| {
        let is_passed = ancestor.is_member_expression()
            || match ancestor {
                AstNodes::ChainExpression(_) => !chain_is_a_node,
                AstNodes::TSNonNullExpression(_) => true,
                _ => false,
            };
        if is_passed {
            // The parentheses of a type cast end the chain: `/** @type {T} */ (a.b.c).d = e`
            if is_cast_target(ancestor.span(), f) {
                return ControlFlow::Break(true);
            }
            return ControlFlow::Continue(ancestor.parent());
        }
        ControlFlow::Break(match ancestor {
            AstNodes::NewExpression(expr) => !expr.callee.span().contains_inclusive(member.span()),
            AstNodes::AssignmentExpression(assignment) => {
                matches!(assignment.left, AssignmentTarget::AssignmentTargetIdentifier(_))
            }
            _ => true,
        })
    });

    if breaks_after_object {
        StaticMemberLayout::BreakAfterObject
    } else {
        StaticMemberLayout::NoBreak
    }
}
