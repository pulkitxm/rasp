use oxc_ast::ast::*;
use oxc_formatter_core::Format;
use oxc_span::GetSpan;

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
        expression::{LeftSide, as_call_expression_without_chain_wrappers},
        member_chain::chain_member::FormatComputedMemberExpressionWithoutObject,
        statement_body::write_boundary_behind_line_comment,
        typecast::is_cast_target,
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
        write_object(&object, comments, f);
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
        write_object(&object, comments, f);
        f.elements()[start..].has_label(LabelId::of(JsLabels::MemberChain))
            && !has_non_null_assertion(&object)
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
                        if f.comments().has_leading_own_line_comment(property_start) {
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

/// The comments on lines of their own between an object and a property that is a name.
/// Outside of a member chain they lead the whole member expression:
/// ```js
/// a = b
///   // c
///   .d;
/// ```
/// Not in front of a type cast, which has to stay behind its comment.
fn comments_above_property<'a>(
    object: &Expression<'_>,
    property_start: u32,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let comments = f.context().comments();
    if comments.unprinted_comments().first().is_none_or(|next| next.span.start >= property_start) {
        return &[];
    }
    let gap = comments.comments_in_range(object.span().end, property_start);
    let start = gap.iter().position(Comment::preceded_by_newline).unwrap_or(gap.len());
    let above = &gap[start..];
    let stays = |comment: &Comment| {
        !comment.preceded_by_newline()
            || comments.is_suppression_comment(comment)
            || comments.is_type_cast_comment(comment)
    };
    if above.is_empty()
        || above.iter().any(stays)
        || (comments.has_type_casts()
            && LeftSide::Expression(object).iter().any(|left| is_cast_target(left.span(), f)))
    {
        return &[];
    }
    above
}

/// See [`comments_above_property`].
pub fn comments_leading_member<'a>(
    member: &MemberExpression<'_>,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let property_start = match member {
        MemberExpression::StaticMemberExpression(member) => member.property.span.start,
        MemberExpression::ComputedMemberExpression(member) => match &member.expression {
            Expression::Identifier(property) => property.span.start,
            _ => return &[],
        },
        MemberExpression::PrivateFieldExpression(_) => return &[],
    };
    comments_above_property(member.object(), property_start, f)
}

/// Writes the object of a member expression behind the comments that lead the whole expression.
fn write_object<'a>(
    object: &AstNode<'_, 'a, Expression<'a>>,
    comments: &'a [Comment],
    f: &mut JsFormatter<'_, 'a>,
) {
    let (Some(first), Some(last)) = (comments.first(), comments.last()) else {
        return write!(f, object);
    };
    write!(f, FormatLeadingComments::OutOfOrder(comments));
    f.context_mut().comments_mut().note_moved_to_front(first);
    let previous_limit = f.context_mut().comments_mut().limit_comments_up_to(first.span.start);
    write!(f, object);
    let behind_object = f.context().comments().comments_before(first.span.start);
    write!(f, FormatTrailingComments::Comments(behind_object));
    let cursor = f.context_mut().comments_mut();
    cursor.restore_view_limit(previous_limit);
    cursor.skip_comments_before(last.span.end);
}

fn has_non_null_assertion(object: &Expression<'_>) -> bool {
    let member = match object {
        Expression::TSNonNullExpression(_) => return true,
        Expression::ChainExpression(chain) => match &chain.expression {
            ChainElement::TSNonNullExpression(_) => return true,
            element => element.as_member_expression(),
        },
        _ => object.as_member_expression(),
    };
    member.is_some_and(|member| has_non_null_assertion(member.object()))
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
    if f.comments().has_leading_own_line_comment(property_start) {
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

    let chain_is_a_node = f.context().source_type().is_typescript();
    let mut first_non_static_member_ancestor = member.parent();
    while first_non_static_member_ancestor.is_member_expression()
        || match first_non_static_member_ancestor {
            AstNodes::ChainExpression(_) => !chain_is_a_node,
            AstNodes::TSNonNullExpression(_) => true,
            _ => false,
        }
    {
        first_non_static_member_ancestor = first_non_static_member_ancestor.parent();
    }

    match first_non_static_member_ancestor {
        AstNodes::NewExpression(expr) if expr.callee.span().contains_inclusive(member.span()) => {
            StaticMemberLayout::NoBreak
        }
        AstNodes::AssignmentExpression(assignment) => {
            if matches!(assignment.left, AssignmentTarget::AssignmentTargetIdentifier(_)) {
                StaticMemberLayout::BreakAfterObject
            } else {
                StaticMemberLayout::NoBreak
            }
        }
        _ => StaticMemberLayout::BreakAfterObject,
    }
}
