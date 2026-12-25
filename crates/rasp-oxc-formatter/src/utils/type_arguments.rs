//! TypeScript reads `a<b, c>` as type arguments where the token behind the `>` fits,
//! also when `a < b` and `c > d` are two items of a list:
//! ```ts
//! f((a < b), c > (d || e)); // Two arguments
//! f(a < b, c > (d || e)); // One argument, a call of `a`
//! ```
//! A `>>` closes two such lists and a `>>>` three.
//! The fitting tokens are a `(`, a template, a `/` and, with an error behind it, most of what starts the next line.
//! See `canFollowTypeArgumentsInExpression` in TypeScript's parser.
//!
//! The token is known before the `<` prints, so `a < b` gets parentheses.
//! A line break isn't, so the `>` keeps its right side on its line.

use std::ops::ControlFlow;

use oxc_ast::ast::*;
use oxc_span::GetSpan;

use crate::{
    ast_nodes::{AstNode, AstNodes},
    formatter::{JsFormatter, JsFormatterExt as _},
    parentheses::NeedsParentheses,
};

use super::expression::LeftSide;

/// Whether `less_than` needs parentheses, as its `<` and a `>` behind it would hold type arguments.
pub fn opens_type_arguments(
    less_than: &AstNode<'_, '_, BinaryExpression<'_>>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    less_than.operator == BinaryOperator::LessThan
        && f.context().source_type().is_typescript()
        && is_opening(less_than)
        && is_operand_type(&less_than.right)
        && closing_operator(less_than, f).is_some_and(|greater_than| {
            // Not its parent, but an ancestor
            has_fitting_token_behind(&AstNode::new(greater_than, *less_than.parent()), f)
                || has_line_ending_comment_behind(greater_than, f)
        })
}

/// Whether a line break behind the `>` of `greater_than` would make it the end of type arguments.
pub fn closes_type_arguments_before_line_break(
    greater_than: &AstNode<'_, '_, BinaryExpression<'_>>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    if closing_count(greater_than.operator) == 0
        || !f.context().source_type().is_typescript()
        || !is_operand_type(&greater_than.left)
    {
        return false;
    }

    !is_operator_on_next_line(&greater_than.right, f)
        && is_open_before(greater_than)
        // The `<` is inside of parentheses then
        && !has_fitting_token_behind(greater_than, f)
        && !has_line_ending_comment_behind(greater_than, f)
}

/// These tokens never follow type arguments.
fn is_operator_on_next_line(right: &Expression<'_>, f: &JsFormatter<'_, '_>) -> bool {
    let right = f.source_text().text_for(right).as_bytes();
    right[0] == b'<' || matches!(right, [sign @ (b'+' | b'-'), next, ..] if sign != next)
}

fn has_line_ending_comment_behind(
    greater_than: &BinaryExpression<'_>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let left_end = greater_than.left.span().end;
    let right_start = greater_than.right.span().start;
    f.comments()
        .all_comments_in_range(left_end, right_start)
        .skip_while(|comment| {
            !comment.preceded_by_newline()
                && !f.source_text().bytes_contain(left_end, comment.span.start, b'>')
        })
        .any(|comment| comment.followed_by_newline() || comment.is_multiline_block())
        && !is_operator_on_next_line(&greater_than.right, f)
}

/// The operator behind `less_than` that closes the type arguments that its `<` would open.
fn closing_operator<'t, 'a>(
    less_than: &AstNode<'t, 'a, BinaryExpression<'a>>,
    f: &JsFormatter<'_, '_>,
) -> Option<&'t BinaryExpression<'a>> {
    let mut open = 1;
    let mut steps = MAX_STEPS;
    let mut node = less_than.span;
    let mut parent = *less_than.parent();
    loop {
        let last = match parent {
            AstNodes::BinaryExpression(binary)
                if binary.operator == BinaryOperator::LessThan && binary.left.span() == node =>
            {
                open = match scan_forward(&binary.inner().right, open + 1, &mut steps) {
                    ControlFlow::Continue(open) => open,
                    ControlFlow::Break(found) => return found,
                };
                node = binary.span;
                parent = *binary.parent();
                continue;
            }
            AstNodes::BinaryExpression(binary) => binary.right.span(),
            AstNodes::LogicalExpression(logical) => logical.right.span(),
            AstNodes::AssignmentExpression(assignment) => assignment.right.span(),
            AstNodes::ConditionalExpression(conditional) => conditional.alternate.span(),
            AstNodes::ArrowFunctionExpression(arrow) => arrow.body.span(),
            AstNodes::YieldExpression(r#yield) => r#yield.argument.as_ref()?.span(),
            _ => break,
        };
        if last.end != node.end || parent.needs_parentheses(f) {
            return None;
        }
        node = parent.span();
        parent = *parent.parent();
    }

    let items = Items::of(&parent)?;
    let index = items.index_of(node.start)? + 1;
    items.scan_forward(index, open, &mut steps).break_value()?
}

/// Reads `expression` behind `open` open type argument lists.
///
/// Continues with the number of lists that are open behind it,
/// or breaks with the operator that closes them, if there is one.
fn scan_forward<'t, 'a>(
    mut expression: &'t Expression<'a>,
    mut open: usize,
    steps: &mut usize,
) -> ControlFlow<Option<&'t BinaryExpression<'a>>, usize> {
    // Whether the end of `expression` is the end of the item
    let mut is_whole = true;
    loop {
        if *steps == 0 {
            return ControlFlow::Break(None);
        }
        *steps -= 1;
        expression = match expression {
            Expression::BinaryExpression(binary) => match binary.operator {
                BinaryOperator::LessThan => {
                    open = scan_forward(&binary.left, open, steps)? + 1;
                    &binary.right
                }
                operator if is_type_operator(operator) => {
                    // A loop, as the chain can be long
                    let mut first = &binary.left;
                    let mut others = vec![&binary.right];
                    while let Expression::BinaryExpression(binary) = first
                        && is_type_operator(binary.operator)
                        && others.len() < MAX_STEPS
                    {
                        first = &binary.left;
                        others.push(&binary.right);
                    }
                    // A comparison has parentheses here, so what it opens ends with it
                    scan_forward(first, open, steps)?;
                    for operand in others.into_iter().rev() {
                        scan_forward(operand, open, steps)?;
                    }
                    break;
                }
                operator if closing_count(operator) > 0 && is_operand_type(&binary.left) => {
                    // Not all of them need to close:
                    // the ones behind the first get parentheses as well, and TypeScript goes on behind these
                    let closes = closing_count(operator) <= open;
                    return ControlFlow::Break(closes.then_some(binary));
                }
                _ => {
                    is_whole = false;
                    &binary.left
                }
            },
            Expression::LogicalExpression(logical) => {
                is_whole = false;
                &logical.left
            }
            Expression::ConditionalExpression(conditional) => {
                is_whole = false;
                &conditional.test
            }
            Expression::ArrowFunctionExpression(arrow) if !arrow.r#async => {
                match arrow.body.as_expression() {
                    Some(body) => body,
                    None => break,
                }
            }
            Expression::UnaryExpression(unary) if unary.operator == UnaryOperator::LogicalNot => {
                scan_forward(&unary.argument, open, steps)?;
                break;
            }
            Expression::ArrayExpression(array) => {
                for element in &array.elements {
                    if let Some(item) = element.as_expression()
                        && !is_call(item)
                    {
                        scan_forward(item, open, steps)?;
                    }
                }
                break;
            }
            Expression::SequenceExpression(sequence) => {
                Items::Expressions(&sequence.expressions).scan_forward(0, open, steps)?;
                break;
            }
            Expression::ObjectExpression(object) => {
                for property in &object.properties {
                    let ObjectPropertyKind::ObjectProperty(property) = property else {
                        return ControlFlow::Break(None);
                    };
                    if !is_call(&property.value) {
                        scan_forward(&property.value, open, steps)?;
                    }
                }
                break;
            }
            expression if is_type(expression) => break,
            _ => return ControlFlow::Break(None),
        };
    }
    if is_whole { ControlFlow::Continue(open) } else { ControlFlow::Break(None) }
}

/// Whether as many type argument lists as `greater_than` closes could be open in front of it.
fn is_open_before(greater_than: &AstNode<'_, '_, BinaryExpression<'_>>) -> bool {
    let mut missing = closing_count(greater_than.operator);
    let mut node = greater_than.span;
    let mut parent = *greater_than.parent();
    loop {
        let first = match parent {
            AstNodes::BinaryExpression(binary)
                if binary.operator == BinaryOperator::LessThan && binary.right.span() == node =>
            {
                if !is_opening(binary) {
                    return false;
                }
                missing -= 1;
                if missing == 0 {
                    return true;
                }
                missing = match scan_backward(&binary.left, missing) {
                    ControlFlow::Continue(missing) => missing,
                    ControlFlow::Break(is_open) => return is_open,
                };
                binary.span
            }
            AstNodes::BinaryExpression(binary)
                if binary.operator.is_bitwise() && binary.right.span() == node =>
            {
                if !is_enclosed_type(&binary.left) {
                    return false;
                }
                node
            }
            AstNodes::BinaryExpression(binary) => binary.left.span(),
            AstNodes::LogicalExpression(logical) => logical.left.span(),
            AstNodes::ConditionalExpression(conditional) => conditional.test.span(),
            AstNodes::ArrowFunctionExpression(arrow) if !arrow.r#async => node,
            AstNodes::UnaryExpression(unary) if unary.operator == UnaryOperator::LogicalNot => node,
            AstNodes::ObjectProperty(_) => node,
            AstNodes::ObjectExpression(object) => {
                let properties = &object.properties;
                let index =
                    properties.partition_point(|property| property.span().start < node.start);
                if !properties[..index].iter().rev().all(is_property_type) {
                    return false;
                }
                node
            }
            AstNodes::ArrayExpression(_) | AstNodes::SequenceExpression(_) => {
                match Items::of(&parent).and_then(|items| items.scan_backward(node.start, missing))
                {
                    // What an item opens ends with the brackets, but counts for the items behind it
                    Some(ControlFlow::Continue(_)) => node,
                    Some(ControlFlow::Break(is_open)) => return is_open,
                    None => return false,
                }
            }
            _ => break,
        };
        if first != node && first != parent.span() {
            return false;
        }
        node = parent.span();
        parent = *parent.parent();
    }

    Items::of(&parent)
        .and_then(|items| items.scan_backward(node.start, missing))
        .and_then(ControlFlow::break_value)
        .unwrap_or(false)
}

/// Reads `expression` from its end, in front of an operator that needs `missing` more open type argument lists.
///
/// Continues with the number that is still missing in front of it, or breaks with whether they are all open.
fn scan_backward(mut expression: &Expression<'_>, mut missing: usize) -> ControlFlow<bool, usize> {
    let mut is_whole = true;
    loop {
        if is_type(expression) {
            return if is_whole {
                ControlFlow::Continue(missing)
            } else {
                ControlFlow::Break(false)
            };
        }
        expression = match expression {
            Expression::BinaryExpression(binary) => {
                if binary.operator == BinaryOperator::LessThan
                    && is_opening(binary)
                    && is_operand_type(&binary.right)
                {
                    missing -= 1;
                    if missing == 0 {
                        return ControlFlow::Break(true);
                    }
                    &binary.left
                } else {
                    is_whole = false;
                    &binary.right
                }
            }
            Expression::LogicalExpression(logical) => {
                is_whole = false;
                &logical.right
            }
            Expression::ConditionalExpression(conditional) => {
                is_whole = false;
                &conditional.alternate
            }
            Expression::ArrowFunctionExpression(arrow) => {
                is_whole &= !arrow.r#async;
                match arrow.body.as_expression() {
                    Some(body) => body,
                    None => return ControlFlow::Break(false),
                }
            }
            Expression::YieldExpression(r#yield) => {
                is_whole = false;
                match &r#yield.argument {
                    Some(argument) => argument,
                    None => return ControlFlow::Break(false),
                }
            }
            _ => return ControlFlow::Break(false),
        };
    }
}

/// Whether the right side of `greater_than` starts with a `(`, a template or a regular expression,
/// whose `/` TypeScript reads as an operator.
fn has_fitting_token_behind(
    greater_than: &AstNode<'_, '_, BinaryExpression<'_>>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let right = &greater_than.inner().right;
    let greater_than = AstNodes::BinaryExpression(greater_than);
    if AstNode::new(right, greater_than).as_kind().as_ast_nodes().needs_parentheses(f) {
        return true;
    }
    // Only one parent at a time, as a chain of members can be long.
    // `greater_than` stands for the ones above it, none of them starts further to the left.
    let mut first = LeftSide::Expression(right);
    while let Some(left) = first.left() {
        let kind = match first {
            LeftSide::Expression(expression) => AstNode::new(expression, greater_than).as_kind(),
            LeftSide::SimpleAssignmentTarget(target) => {
                AstNode::new(target, greater_than).as_kind()
            }
            // An assignment has parentheses
            LeftSide::AssignmentTarget(_) => return true,
        };
        let parent = kind.as_ast_nodes();
        let needs_parentheses = match left {
            LeftSide::Expression(left) => {
                if let AstNodes::ChainExpression(chain) = parent {
                    let element = chain.expression();
                    let kind = element.as_kind();
                    let left = AstNode::new(left, kind.as_ast_nodes());
                    left.as_kind().as_ast_nodes().needs_parentheses(f)
                } else {
                    AstNode::new(left, parent).as_kind().as_ast_nodes().needs_parentheses(f)
                }
            }
            LeftSide::SimpleAssignmentTarget(left) => {
                AstNode::new(left, parent).as_kind().as_ast_nodes().needs_parentheses(f)
            }
            LeftSide::AssignmentTarget(_) => true,
        };
        if needs_parentheses {
            return true;
        }
        first = left;
    }
    matches!(
        first,
        LeftSide::Expression(Expression::TemplateLiteral(_) | Expression::RegExpLiteral(_))
    )
}

/// Whether type arguments can follow the left side.
fn is_opening(less_than: &BinaryExpression<'_>) -> bool {
    !matches!(&less_than.left, Expression::UpdateExpression(update) if !update.prefix)
}

/// How many expressions are read behind a `<`.
///
/// Keeps the time linear for a long list of comparisons, also when it is nested.
const MAX_STEPS: usize = 256;

/// How many type argument lists the operator could close.
fn closing_count(operator: BinaryOperator) -> usize {
    match operator {
        BinaryOperator::GreaterThan => 1,
        BinaryOperator::ShiftRight => 2,
        BinaryOperator::ShiftRightZeroFill => 3,
        _ => 0,
    }
}

/// Whether TypeScript could read `operand` of a comparison as a type.
fn is_operand_type(operand: &Expression<'_>) -> bool {
    match operand {
        // Prints with parentheses, and `(a ?` is a type
        Expression::ConditionalExpression(conditional) => is_type(&conditional.test),
        operand => is_type(operand),
    }
}

/// Whether TypeScript could read `expression` as a type.
///
/// It goes on behind most errors inside of brackets, so these only count roughly.
fn is_type(expression: &Expression<'_>) -> bool {
    match expression {
        Expression::Identifier(_)
        | Expression::StringLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BigIntLiteral(_)
        | Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::ThisExpression(_)
        | Expression::ImportExpression(_)
        | Expression::NewTarget(_)
        // Prints with parentheses
        | Expression::AssignmentExpression(_) => true,
        Expression::TemplateLiteral(template) => template.expressions.iter().all(is_enclosed_type),
        Expression::SequenceExpression(sequence) => sequence.expressions.iter().all(is_enclosed_type),
        Expression::ArrayExpression(array) => array.elements.iter().all(|element| {
            element.as_expression().is_none_or(|item| is_call(item) || is_enclosed_type(item))
        }),
        Expression::ObjectExpression(object) => object.properties.iter().all(is_property_type),
        Expression::ArrowFunctionExpression(arrow) => {
            !arrow.r#async && arrow.body.as_expression().is_none_or(is_type)
        }
        Expression::StaticMemberExpression(member) => {
            !member.optional && is_type_name(&member.object)
        }
        Expression::ComputedMemberExpression(member) => {
            !member.optional && is_type(&member.object) && is_enclosed_type(&member.expression)
        }
        Expression::TSNonNullExpression(non_null) => is_type(&non_null.expression),
        Expression::TSInstantiationExpression(instantiation) => {
            is_type_name(&instantiation.expression)
        }
        Expression::UnaryExpression(unary) => match unary.operator {
            UnaryOperator::Typeof => {
                is_type(&unary.argument)
                    || matches!(
                        first_object(&unary.argument),
                        Some(Expression::ThisExpression(_))
                    )
            }
            UnaryOperator::LogicalNot => is_enclosed_type(&unary.argument),
            UnaryOperator::UnaryNegation => matches!(
                unary.argument,
                Expression::NumericLiteral(_) | Expression::BigIntLiteral(_)
            ),
            _ => false,
        },
        Expression::BinaryExpression(binary) if is_type_operator(binary.operator) => {
            // A loop, as the chain can be long
            let mut binary = binary;
            loop {
                if !is_enclosed_type(&binary.right) {
                    return false;
                }
                match &binary.left {
                    Expression::BinaryExpression(left) if is_type_operator(left.operator) => {
                        binary = left;
                    }
                    left => return is_enclosed_type(left),
                }
            }
        }
        _ => false,
    }
}

fn is_type_operator(operator: BinaryOperator) -> bool {
    matches!(operator, BinaryOperator::BitwiseOR | BinaryOperator::BitwiseAnd)
}

/// Whether TypeScript goes on behind `expression` inside of brackets, where it could read a type.
fn is_enclosed_type(expression: &Expression<'_>) -> bool {
    match expression {
        Expression::BinaryExpression(binary) if binary.operator == BinaryOperator::LessThan => {
            is_enclosed_type(&binary.left) && is_type(&binary.right)
        }
        expression => is_type(expression),
    }
}

fn is_property_type(property: &ObjectPropertyKind<'_>) -> bool {
    matches!(
        property,
        ObjectPropertyKind::ObjectProperty(property) if is_call(&property.value) || is_enclosed_type(&property.value)
    )
}

fn is_call(expression: &Expression<'_>) -> bool {
    matches!(expression, Expression::CallExpression(_))
}

fn is_type_name(expression: &Expression<'_>) -> bool {
    matches!(
        first_object(expression),
        Some(Expression::Identifier(_) | Expression::ImportExpression(_))
    )
}

/// The `a` of `a.b.c`, [None] if there is a `?.`.
fn first_object<'t, 'a>(mut expression: &'t Expression<'a>) -> Option<&'t Expression<'a>> {
    while let Expression::StaticMemberExpression(member) = expression {
        if member.optional {
            return None;
        }
        expression = &member.object;
    }
    Some(expression)
}

enum Item<'t, 'a> {
    Expression(&'t Expression<'a>),
    /// TypeScript goes on behind a missing type.
    Hole,
    Spread,
}

/// The items of a list that prints them with a comma between them and no parentheses around them.
#[derive(Clone, Copy)]
enum Items<'t, 'a> {
    Arguments(&'t [Argument<'a>]),
    Elements(&'t [ArrayExpressionElement<'a>]),
    Expressions(&'t [Expression<'a>]),
    Import(&'t ImportExpression<'a>),
}

impl<'t, 'a> Items<'t, 'a> {
    fn of(list: &AstNodes<'t, 'a>) -> Option<Self> {
        match list {
            AstNodes::CallExpression(call) => Some(Self::Arguments(&call.arguments)),
            AstNodes::NewExpression(new) => Some(Self::Arguments(&new.arguments)),
            AstNodes::ArrayExpression(array) => Some(Self::Elements(&array.elements)),
            AstNodes::SequenceExpression(sequence) => {
                Some(Self::Expressions(&sequence.expressions))
            }
            AstNodes::ImportExpression(import) => Some(Self::Import(import.inner())),
            _ => None,
        }
    }

    fn len(self) -> usize {
        match self {
            Self::Arguments(items) => items.len(),
            Self::Elements(items) => items.len(),
            Self::Expressions(items) => items.len(),
            Self::Import(import) => 1 + usize::from(import.options.is_some()),
        }
    }

    fn get(self, index: usize) -> Item<'t, 'a> {
        let expression = match self {
            Self::Arguments(items) => items[index].as_expression(),
            Self::Elements(items) => {
                if items[index].is_elision() {
                    return Item::Hole;
                }
                items[index].as_expression()
            }
            Self::Expressions(items) => Some(&items[index]),
            Self::Import(import) if index == 0 => Some(&import.source),
            Self::Import(import) => import.options.as_ref(),
        };
        expression.map_or(Item::Spread, Item::Expression)
    }

    /// The index of the item at `start`, [None] for a callee.
    fn index_of(self, start: u32) -> Option<usize> {
        let index = match self {
            Self::Arguments(items) => items.binary_search_by_key(&start, |item| item.span().start),
            Self::Elements(items) => items.binary_search_by_key(&start, |item| item.span().start),
            Self::Expressions(items) => {
                items.binary_search_by_key(&start, |item| item.span().start)
            }
            Self::Import(import) => return Some(usize::from(import.source.span().start != start)),
        };
        index.ok()
    }

    /// [scan_forward] for the items from `index` on.
    fn scan_forward(
        self,
        index: usize,
        mut open: usize,
        steps: &mut usize,
    ) -> ControlFlow<Option<&'t BinaryExpression<'a>>, usize> {
        for index in index..self.len() {
            match self.get(index) {
                Item::Expression(expression) => open = scan_forward(expression, open, steps)?,
                Item::Hole => {}
                Item::Spread => return ControlFlow::Break(None),
            }
        }
        ControlFlow::Continue(open)
    }

    /// [scan_backward] for the items in front of the one at `start`, [None] for a callee.
    fn scan_backward(self, start: u32, mut missing: usize) -> Option<ControlFlow<bool, usize>> {
        let mut is_type_list = true;
        for index in (0..self.index_of(start)?).rev() {
            let expression = match self.get(index) {
                Item::Expression(expression) if !is_call(expression) => expression,
                Item::Hole => continue,
                // No type, but TypeScript goes on inside of the brackets of an array
                _ if matches!(self, Self::Elements(_)) => {
                    is_type_list = false;
                    continue;
                }
                _ => return Some(ControlFlow::Break(false)),
            };
            match scan_backward(expression, missing) {
                ControlFlow::Continue(count) => missing = count,
                ControlFlow::Break(is_open) => {
                    return Some(ControlFlow::Break(is_open && is_type_list));
                }
            }
        }
        Some(ControlFlow::Continue(missing))
    }
}
