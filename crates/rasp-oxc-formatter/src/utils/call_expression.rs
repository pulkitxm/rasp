use std::iter;

use oxc_ast::ast::*;
use oxc_span::GetSpan;

use crate::{
    ast_nodes::{AstNode, AstNodes},
    formatter::{Comments, JsFormatter, JsFormatterExt as _},
};

/// This is a specialized function that checks if the current [call expression]
/// resembles a call expression usually used by a testing frameworks.
///
/// If the [call expression] matches the criteria, a different formatting is applied.
///
/// To evaluate the eligibility of a  [call expression] to be a test framework like,
/// we need to check its [callee] and its [arguments].
///
/// 1. The [callee] must contain a name or a chain of names that belongs to the
///    test frameworks, for example: `test()`, `test.only()`, etc.
/// 2. The [arguments] should be at the least 2
/// 3. The first argument has to be a string literal
/// 4. The third argument, if present, has to be a number literal
/// 5. The second argument has to be an [arrow function expression] or [function expression]
/// 6. Both function must have zero or one parameters
/// 7. No comments around the [arguments]
///
/// [call expression]: CallExpression
/// [callee]: Expression
/// [arguments]: CallExpression::arguments
/// [arrow function expression]: ArrowFunctionExpression
/// [function expression]: Function
pub fn is_test_call_expression(call: &AstNode<CallExpression<'_>>, comments: &Comments) -> bool {
    is_test_call_shape(call, comments) && !has_comment_around_arguments(call, comments)
}

/// The compact test call layout joins arguments with spaces, which breaks comment order.
fn has_comment_around_arguments(call: &CallExpression, comments: &Comments) -> bool {
    let first = call.type_arguments.as_ref().map_or(call.callee.span().end, |t| t.span.end);
    let starts = iter::once(first).chain(call.arguments.iter().map(|a| a.span().end));
    let ends = call.arguments.iter().map(|a| a.span().start).chain(iter::once(call.span.end));
    starts.zip(ends).any(|(start, end)| comments.has_any_comment_in_range(start, end))
        || call
            .arguments
            .iter()
            .filter_map(Argument::as_expression)
            .any(|argument| has_dangling_comment(argument, comments))
}

/// Whether a comment has no node around it but the expression itself:
/// `a(/* c */)`, `{/* c */}`, `(/* c */) => b`, `() /* c */ => b`
pub fn has_dangling_comment(expression: &Expression<'_>, comments: &Comments<'_>) -> bool {
    let parameters_without_comment = |parameters: &FormalParameters<'_>| {
        parameters.has_parameter()
            || !comments.has_any_comment_in_range(parameters.span.start, parameters.span.end)
    };
    let (start, end) = match expression {
        Expression::CallExpression(call) if call.arguments.is_empty() => {
            let end = call.type_arguments.as_ref().map_or(call.callee.span().end, |it| it.span.end);
            return comments.has_comment_in_empty_parentheses(end, call.span.end);
        }
        Expression::NewExpression(new) if new.arguments.is_empty() => {
            let end = new.type_arguments.as_ref().map_or(new.callee.span().end, |it| it.span.end);
            return comments.has_comment_in_empty_parentheses(end, new.span.end);
        }
        Expression::ObjectExpression(object) if object.properties.is_empty() => {
            (object.span.start, object.span.end)
        }
        Expression::ArrayExpression(array) if array.elements.is_empty() => {
            (array.span.start, array.span.end)
        }
        Expression::FunctionExpression(function) => {
            return !parameters_without_comment(&function.params);
        }
        Expression::ArrowFunctionExpression(arrow) => {
            return !parameters_without_comment(&arrow.params)
                || comments
                    .has_comment_before_arrow(arrow.params.span.end, arrow.body.span().start);
        }
        _ => return false,
    };
    comments.has_any_comment_in_range(start, end)
}

fn is_test_call_shape(call: &AstNode<CallExpression<'_>>, comments: &Comments) -> bool {
    if call.optional {
        return false;
    }

    let callee = &call.callee;
    let arguments = &call.arguments;

    let mut args = arguments.iter();

    match (args.next(), args.next(), args.next()) {
        (Some(argument), None, None) if arguments.len() == 1 => {
            if is_angular_test_wrapper(call) && {
                if let AstNodes::CallExpression(call) = call.parent() {
                    is_test_call_expression(call, comments)
                } else {
                    false
                }
            } {
                return matches!(
                    argument,
                    Argument::ArrowFunctionExpression(_) | Argument::FunctionExpression(_)
                );
            }

            if is_unit_test_set_up_callee(callee) {
                return argument.as_expression().is_some_and(is_angular_test_wrapper_expression);
            }

            false
        }

        // it("description", ..)
        (Some(first), Some(second), third)
            if arguments.len() <= 3
                && matches!(first, Argument::StringLiteral(_) | Argument::TemplateLiteral(_))
                && contains_a_test_pattern(callee) =>
        {
            // it('name', callback, duration)
            if !matches!(third, None | Some(Argument::NumericLiteral(_))) {
                return false;
            }

            if second.as_expression().is_some_and(is_angular_test_wrapper_expression) {
                return true;
            }

            let (parameter_count, has_block_body) = match second {
                Argument::FunctionExpression(function) => (
                    function.params.parameters_count() + usize::from(function.this_param.is_some()),
                    true,
                ),
                Argument::ArrowFunctionExpression(arrow) => {
                    (arrow.params.parameters_count(), !arrow.is_expression())
                }
                _ => return false,
            };

            arguments.len() == 2 || (parameter_count <= 1 && has_block_body)
        }
        _ => false,
    }
}

/// Note: `inject` is used in AngularJS 1.x, `async` and `fakeAsync` in
/// Angular 2+, although `async` is deprecated and replaced by `waitForAsync`
/// since Angular 12.
///
/// example: <https://docs.angularjs.org/guide/unit-testing#using-beforeall->
///
/// @param {CallExpression} node
/// @returns {boolean}
///
fn is_angular_test_wrapper_expression(expression: &Expression) -> bool {
    matches!(expression, Expression::CallExpression(call) if is_angular_test_wrapper(call))
}

pub fn is_angular_test_wrapper(call: &CallExpression) -> bool {
    matches!(&call.callee,
        Expression::Identifier(ident) if
        matches!(ident.name.as_str(), "async" | "inject" | "fakeAsync" | "waitForAsync")
    )
}

/// Tests if the callee is a `beforeEach`, `beforeAll`, `afterEach` or `afterAll` identifier
/// that is commonly used in test frameworks.
fn is_unit_test_set_up_callee(callee: &Expression) -> bool {
    matches!(callee, Expression::Identifier(ident) if {
        matches!(ident.name.as_str(), "beforeEach" | "beforeAll" | "afterEach" | "afterAll")
    })
}

/// Iterator that returns the callee names in "top down order".
///
/// # Examples
///
/// Some:
///
/// ```javascript
/// it.only() -> [`only`, `it`];
/// describe.skip() -> [`skip`, `describe`];
/// ```
///
/// None:
///
/// ```javascript
/// it().only();
/// describe().skip();
/// ```
///
/// Same as <https://github.com/biomejs/biome/blob/4a5ef84930344ae54f3877da36888a954711f4a6/crates/biome_js_syntax/src/expr_ext.rs#L1402-L1438>.
pub fn callee_name_iterator<'b>(expr: &'b Expression<'_>) -> Option<impl Iterator<Item = &'b str>> {
    let mut names = [Option::None; 5];
    let mut current = Some(expr);

    for index in 0..5 {
        match current {
            Some(Expression::Identifier(ident)) => {
                names[index] = Some(ident.name.as_str());
                return Some(names.into_iter().rev().flatten());
            }
            Some(Expression::StaticMemberExpression(member)) => {
                current = Some(&member.object);
                names[index] = Some(member.property.name.as_str());
            }
            _ => break,
        }
    }

    None
}

pub fn contains_a_test_pattern(expr: &Expression<'_>) -> bool {
    let Some(mut names) = callee_name_iterator(expr) else { return false };

    let matched = match names.next() {
        Some("it" | "describe") => matches!(names.next(), None | Some("only" | "skip")),
        Some("test") => match names.next() {
            None | Some("only" | "skip" | "fixme" | "step") => true,
            Some("describe") => match names.next() {
                None | Some("only" | "skip" | "fixme") => true,
                Some("parallel" | "serial") => matches!(names.next(), None | Some("only")),
                _ => false,
            },
            _ => false,
        },
        Some("skip" | "xit" | "xdescribe" | "xtest" | "fit" | "fdescribe" | "ftest") => true,
        _ => false,
    };
    matched && names.next().is_none()
}

pub fn is_test_each_pattern(expr: &Expression<'_>) -> bool {
    let Some(mut names) = callee_name_iterator(expr) else {
        return false;
    };
    let triggers = matches!(
        names.next(),
        Some(
            "describe"
                | "it"
                | "test"
                | "xdescribe"
                | "xit"
                | "xtest"
                | "fdescribe"
                | "fit"
                | "ftest"
        )
    );
    let each = match names.next() {
        Some("each") => true,
        Some("only" | "skip") => names.next() == Some("each"),
        _ => false,
    };
    triggers && each && names.next().is_none()
}

/// The first byte of the token right after a call's callee: `?.`, `<` or `(`.
pub fn callee_opener(call: &CallExpression<'_>) -> u8 {
    if call.optional {
        b'?'
    } else if call.type_arguments.is_some() {
        b'<'
    } else {
        b'('
    }
}

pub fn comments_kept_by_callee<'a>(
    call: &CallExpression<'_>,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let before_opener = f
        .context()
        .comments()
        .comments_before_character(call.callee.span().end, callee_opener(call));
    if before_opener.is_empty() {
        return before_opener;
    }
    let argument = call.arguments.first().filter(|_| call.type_arguments.is_none());
    // In a member chain, the arguments go on the next line
    if call.callee.is_member_expression()
        && before_opener.last().is_some_and(Comment::followed_by_newline)
        && !before_opener.iter().any(Comment::preceded_by_newline)
    {
        return before_opener;
    }
    comments_kept_in_front_of(before_opener, argument, call.optional, f)
}

/// [`comments_kept_by_callee`] for `new`.
pub fn comments_kept_by_constructor<'a>(
    new: &NewExpression<'_>,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let opener = if new.type_arguments.is_some() { b'<' } else { b'(' };
    let before_opener =
        f.context().comments().comments_before_character(new.callee.span().end, opener);
    // `new (A⏎// c⏎)` has no arguments that end the search
    let before_opener =
        &before_opener[..before_opener.partition_point(|comment| comment.span.end < new.span.end)];
    if before_opener.is_empty() {
        return before_opener;
    }
    let argument = new.arguments.first().filter(|_| new.type_arguments.is_none());
    comments_kept_in_front_of(before_opener, argument, false, f)
}

pub fn comments_kept_in_front_of<'a>(
    before_opener: &'a [Comment],
    argument: Option<&Argument<'_>>,
    optional: bool,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let Some(argument) = argument else {
        return before_opener;
    };
    let comments = f.context().comments();
    // Behind the opener, it would cast an argument that starts with parentheses
    if starts_with_parentheses(argument, f)
        && before_opener.iter().any(|comment| comments.is_type_cast_comment(comment))
    {
        return before_opener;
    }
    let same_line_count =
        before_opener.iter().take_while(|comment| !comment.preceded_by_newline()).count();
    let same_line = &before_opener[..same_line_count];
    if optional || same_line.last().is_none_or(Comment::is_line) {
        return same_line;
    }
    let breaks_before_argument = comments
        .all_comments_in_range(before_opener[0].span.start, argument.span().start)
        .skip(same_line_count)
        .any(|comment| {
            comment.is_line() || (comment.preceded_by_newline() && comment.followed_by_newline())
        });
    if breaks_before_argument { same_line } else { &[] }
}

fn starts_with_parentheses(argument: &Argument<'_>, f: &JsFormatter<'_, '_>) -> bool {
    match argument {
        Argument::SequenceExpression(_) => true,
        Argument::ArrowFunctionExpression(_) => false,
        _ => f.source_text().next_non_whitespace_byte_is(argument.span().start, b'('),
    }
}
