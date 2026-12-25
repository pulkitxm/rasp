use std::{cell::RefCell, ops::ControlFlow};

use oxc_ast::ast::*;
use oxc_formatter_core::Format;
use oxc_span::{GetSpan, Span};
use rustc_hash::FxHashMap;

use crate::{
    JsLabels,
    ast_nodes::{AstNode, AstNodes},
    format_args,
    formatter::{JsFormatter, prelude::*, trivia::FormatLeadingComments},
    utils::{
        expression::as_call_expression_without_chain_wrappers,
        member_chain::chain_member::FormatComputedMemberExpressionWithoutObject,
        typecast::is_cast_target,
    },
    write,
};

use super::FormatWrite;

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ComputedMemberExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let object = self.object();
        write!(f, object);
        write_boundary_after_object(object.span(), f);
        FormatComputedMemberExpressionWithoutObject(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, StaticMemberExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_non_computed_member(self.object(), self.optional(), self.property(), f);
    }
}

/// `a.#b` is laid out the same as `a.b`.
impl<'a> FormatWrite<'a> for AstNode<'_, 'a, PrivateFieldExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_non_computed_member(self.object(), self.optional(), self.field(), f);
    }
}

/// A line comment behind the object ends its line, the property follows on the next one.
fn write_boundary_after_object(object: Span, f: &mut JsFormatter<'_, '_>) {
    if f.comments()
        .printed_comments()
        .last()
        .is_some_and(|comment| comment.is_line() && comment.span.end > object.start)
    {
        write!(f, line_suffix_boundary());
    }
}

/// Writes `a.b` or `a.#b`.
fn write_non_computed_member<'b, 'a, P: GetSpan>(
    object: AstNode<'b, 'a, Expression<'a>>,
    optional: bool,
    property: AstNode<'b, 'a, P>,
    f: &mut JsFormatter<'_, 'a>,
) where
    AstNode<'b, 'a, P>: Format<'a, JsFormatContext<'a>>,
{
    // Before the recording: printing the object consumes its cast comment
    let object_is_cast_target = is_cast_target(object.span(), f);
    let is_member_chain = {
        let start = f.elements().len();
        write!(f, [object]);
        f.elements()[start..].has_label(LabelId::of(JsLabels::MemberChain))
            && !has_non_null_assertion(&object, f)
    };
    write_boundary_after_object(object.span(), f);
    let property_start = property.span().start;
    // The member expression itself
    let member = property.parent();

    match layout(&object, property_start, member, is_member_chain, object_is_cast_target, f) {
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
        && matches!(object, Expression::Identifier(_))
        && matches!(member, AstNodes::StaticMemberExpression(_))
    {
        return StaticMemberLayout::NoBreak;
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
