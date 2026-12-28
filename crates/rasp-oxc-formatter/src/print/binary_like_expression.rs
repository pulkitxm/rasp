use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_span::{GetSpan, Span};
use oxc_syntax::precedence::{GetPrecedence, Precedence};

use crate::{
    Format,
    ast_nodes::{AstNode, AstNodeKind, AstNodes},
    formatter::{
        JsFormatter,
        trivia::{FormatLeadingComments, FormatTrailingComments, first_nestled_comment},
    },
    print::{host_pipe, unary_argument_takes_comment_parens},
    utils::{
        suppressed::has_comment_that_breaks_behind_operator,
        type_arguments::{closes_type_arguments_before_line_break, opens_type_arguments},
        typecast::is_cast_target,
    },
};

use crate::{format_args, formatter::prelude::*, write};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum BinaryLikeOperator {
    BinaryOperator(BinaryOperator),
    LogicalOperator(LogicalOperator),
}

impl From<BinaryOperator> for BinaryLikeOperator {
    fn from(value: BinaryOperator) -> Self {
        Self::BinaryOperator(value)
    }
}

impl From<LogicalOperator> for BinaryLikeOperator {
    fn from(value: LogicalOperator) -> Self {
        Self::LogicalOperator(value)
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for BinaryLikeOperator {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        let operator = match self {
            Self::BinaryOperator(op) => op.as_str(),
            Self::LogicalOperator(op) => op.as_str(),
        };

        write!(f, operator);
    }
}

impl BinaryLikeOperator {
    pub fn precedence(self) -> Precedence {
        match self {
            Self::BinaryOperator(op) => op.precedence(),
            Self::LogicalOperator(op) => op.precedence(),
        }
    }

    pub fn is_remainder(self) -> bool {
        matches!(self, Self::BinaryOperator(BinaryOperator::Remainder))
    }
}

#[derive(Debug, Clone, Copy)]
pub enum BinaryLikeExpression<'a, 'b> {
    LogicalExpression(&'b AstNode<'b, 'a, LogicalExpression<'a>>),
    BinaryExpression(&'b AstNode<'b, 'a, BinaryExpression<'a>>),
    PrivateIn(&'b AstNode<'b, 'a, PrivateInExpression<'a>>),
}

impl<'a, 'b> BinaryLikeExpression<'a, 'b> {
    /// Returns the left hand side of the binary expression, but for the private name of `#a in b`.
    fn left(&self) -> Option<AstNode<'b, 'a, Expression<'a>>> {
        match self {
            Self::LogicalExpression(expr) => Some(expr.left()),
            Self::BinaryExpression(expr) => Some(expr.left()),
            Self::PrivateIn(_) => None,
        }
    }

    fn left_span(&self) -> Span {
        match self {
            Self::LogicalExpression(expr) => expr.left.span(),
            Self::BinaryExpression(expr) => expr.left.span(),
            Self::PrivateIn(expr) => expr.left.span,
        }
    }

    fn format_left(&self, f: &mut JsFormatter<'_, 'a>) {
        // Behind the operator, a comment at the end of the line trails the left side: `a + // c⏎ b`
        if f.comments().has_suppressions()
            && let left = self.left_span()
            && f.comments().all_comments_in_range(left.end, self.right().span().start).any(
                |comment| {
                    f.comments().is_suppression_comment(comment)
                        && !comment.preceded_by_newline()
                        && comment.followed_by_newline()
                },
            )
        {
            f.context_mut().comments_mut().mark_suppressed(Some(left.start));
        }
        match self {
            Self::LogicalExpression(expr) => write!(f, [group(&expr.left())]),
            Self::BinaryExpression(expr) => write!(f, [group(&expr.left())]),
            Self::PrivateIn(expr) => write!(f, [expr.left()]),
        }
    }

    /// Returns the right hand side of the binary expression.
    pub fn right(&self) -> AstNode<'b, 'a, Expression<'a>> {
        match self {
            Self::LogicalExpression(expr) => expr.right(),
            Self::BinaryExpression(expr) => expr.right(),
            Self::PrivateIn(expr) => expr.right(),
        }
    }

    fn format_trailing_comments_of_left(&self, f: &mut JsFormatter<'_, 'a>) {
        let Some(left) = self.left() else {
            return;
        };
        if f.comments().printed_line_comment_after(left.span().end).is_some() {
            return;
        }
        match left.as_kind() {
            AstNodeKind::LogicalExpression(logical) => logical.format_trailing_comments(f),
            AstNodeKind::BinaryExpression(binary) => binary.format_trailing_comments(f),
            AstNodeKind::PrivateInExpression(check) => check.format_trailing_comments(f),
            _ => {}
        }
    }

    pub fn parent(&self) -> &AstNodes<'b, 'a> {
        match self {
            Self::LogicalExpression(expr) => expr.parent(),
            Self::BinaryExpression(expr) => expr.parent(),
            Self::PrivateIn(expr) => expr.parent(),
        }
    }

    /// Returns `true` if the expression is inside of a test condition of `parent`.
    ///
    /// # Examples
    ///
    /// ```javascript
    /// if (a + b) {} // true
    /// if (true) { a + b } // false
    /// switch (a + b) {} // true
    /// ```
    fn is_inside_condition(&self, parent: &AstNodes<'_, '_>) -> bool {
        match parent {
            AstNodes::IfStatement(stmt) => stmt.test().span() == self.span(),
            AstNodes::DoWhileStatement(stmt) => stmt.test().span() == self.span(),
            AstNodes::WhileStatement(stmt) => stmt.test().span() == self.span(),
            AstNodes::SwitchStatement(stmt) => stmt.discriminant().span() == self.span(),
            _ => false,
        }
    }

    pub fn operator(&self) -> BinaryLikeOperator {
        match self {
            Self::LogicalExpression(expr) => BinaryLikeOperator::from(expr.operator()),
            Self::BinaryExpression(expr) => BinaryLikeOperator::from(expr.operator()),
            Self::PrivateIn(_) => BinaryOperator::In.into(),
        }
    }

    /// Determines if a binary like expression should be flattened or not.
    /// As a rule of thumb, an expression can be flattened if:
    /// its left hand side has the same operator-precedence,
    /// and has no parens of its own: neither as a type cast target (`/** @type {T} */ (a && b) && c`)
    /// nor as the `a < b` in front of type arguments ([opens_type_arguments])
    fn can_flatten(&self, f: &JsFormatter<'_, '_>) -> bool {
        let Some(left) = self.left() else {
            return false;
        };
        let left_operator = match left.as_ref() {
            Expression::BinaryExpression(expr) => BinaryLikeOperator::from(expr.operator),
            Expression::LogicalExpression(expr) => BinaryLikeOperator::from(expr.operator),
            Expression::PrivateInExpression(_) => BinaryOperator::In.into(),
            _ => return false,
        };

        should_flatten(self.operator(), left_operator)
            && !is_cast_target(left.span(), f)
            && !matches!(left.as_kind(), AstNodeKind::BinaryExpression(left) if opens_type_arguments(&left, f))
    }

    /// Whether it is the left side of an expression that it is printed as a part of.
    fn is_flattened(&self, f: &JsFormatter<'_, '_>) -> bool {
        let parent = match self.parent() {
            AstNodes::LogicalExpression(parent) => BinaryLikeExpression::LogicalExpression(parent),
            AstNodes::BinaryExpression(parent) => BinaryLikeExpression::BinaryExpression(parent),
            _ => return false,
        };
        parent.left_span() == self.span() && parent.can_flatten(f)
    }

    /// Returns the left hand side, which [Self::can_flatten] checked to be a binary like expression.
    ///
    /// It is in the arena, as it is the parent of the sides formatted after it,
    /// so a chain is walked without recursion.
    fn flattened_left(&self, allocator: &'b Allocator) -> Self {
        match self.left().unwrap().as_kind() {
            AstNodeKind::LogicalExpression(left) => {
                Self::LogicalExpression(left.in_arena(allocator))
            }
            AstNodeKind::BinaryExpression(left) => Self::BinaryExpression(left.in_arena(allocator)),
            AstNodeKind::PrivateInExpression(left) => Self::PrivateIn(left.in_arena(allocator)),
            _ => unreachable!(),
        }
    }

    /// A host's pipe ([`host_pipe::is_pipe`]).
    fn is_pipe(&self, f: &JsFormatter<'_, '_>) -> bool {
        matches!(self, Self::BinaryExpression(binary) if host_pipe::is_pipe(binary, f))
    }

    fn is_vue_filter(&self, f: &JsFormatter<'_, '_>) -> bool {
        let Self::BinaryExpression(binary) = self else {
            return false;
        };
        if binary.operator != BinaryOperator::BitwiseOR
            || !f.context().expression_root().is_some_and(|root| root.vue_filters)
        {
            return false;
        }
        let known = f.context().vue_filter();
        let is_filter = match known.get() {
            Some((span, answer)) if span == binary.left.span() => answer,
            _ => {
                let mut parent = binary.parent();
                while let AstNodes::BinaryExpression(outer) = parent
                    && outer.operator == BinaryOperator::BitwiseOR
                {
                    parent = outer.parent();
                }
                f.context().is_embedded_root(parent)
            }
        };
        known.set(Some((binary.span, is_filter)));
        is_filter
    }

    fn should_inline_logical_expression(&self, f: &JsFormatter<'_, '_>) -> bool {
        let Self::LogicalExpression(logical) = self else {
            return false;
        };
        Self::can_inline_logical_expr(logical, f)
    }

    /// The parentheses of a type cast hide what they hold: `a || /** @type {T} */ ({ b })`
    pub fn can_inline_logical_expr(logical: &LogicalExpression, f: &JsFormatter<'_, '_>) -> bool {
        let can_inline = match &logical.right {
            Expression::ObjectExpression(object) => !object.properties.is_empty(),
            Expression::ArrayExpression(array) => !array.elements.is_empty(),
            Expression::JSXElement(_) | Expression::JSXFragment(_) => true,
            _ => false,
        };
        can_inline && !is_cast_target(logical.right.span(), f)
    }

    /// This function checks whether the chain of logical/binary expressions **should not** be indented
    ///
    /// There are some cases where the indentation is done by the parent, so if the parent is already doing
    /// the indentation, then there's no need to do a second indentation.
    /// [Prettier applies]: <https://github.com/prettier/prettier/blob/b0201e01ef99db799eb3716f15b7dfedb0a2e62b/src/language-js/print/binaryish.js#L122-L125>
    pub fn should_not_indent_if_parent_indents(
        &self,
        parent: &AstNodes<'_, 'a>,
        f: &JsFormatter<'_, 'a>,
    ) -> bool {
        match parent {
            // A JSX container (one, or an embedded expression's root laid out as one): an attribute's indents it
            parent if let Some(child) = f.context().reads_as_jsx_container(parent) => !child,
            parent if f.context().is_inline_root(parent) => false,
            // An embedded expression's root, which the host's delimiters indent (apps/oxfmt/DIVERGENCES.md#js-in-vue-bitwise-or),
            // but for a pipe chain, which indents its pipes as Prettier does
            parent if f.context().is_embedded_root(parent) => {
                !f.context().indents_operators()
                    && !self.is_pipe(f)
                    && !matches!(self, Self::BinaryExpression(binary) if binary.operator == BinaryOperator::BitwiseOR)
            }
            // The parent already indents a broken expression
            AstNodes::ReturnStatement(_)
            | AstNodes::ThrowStatement(_)
            | AstNodes::YieldExpression(_)
            | AstNodes::ForStatement(_)
            | AstNodes::TemplateLiteral(_)
            | AstNodes::ArrowFunctionExpression(_) => true,
            AstNodes::ConditionalExpression(conditional) => !matches!(
                conditional.parent(),
                AstNodes::ReturnStatement(_)
                    | AstNodes::ThrowStatement(_)
                    | AstNodes::CallExpression(_)
                    | AstNodes::NewExpression(_)
                    | AstNodes::ImportExpression(_)
                    | AstNodes::ImportMeta(_)
                    | AstNodes::NewTarget(_)
            ),
            // For argument of `Boolean()` calls.
            AstNodes::CallExpression(call) if call.is_argument_span(self.span()) => {
                // https://github.com/prettier/prettier/issues/18057#issuecomment-3472912112
                call.arguments.len() == 1
                    && matches!(&call.callee, Expression::Identifier(ident) if ident.name == "Boolean")
            }
            _ => false,
        }
    }
}

impl GetSpan for BinaryLikeExpression<'_, '_> {
    fn span(&self) -> oxc_span::Span {
        match self {
            Self::LogicalExpression(expr) => expr.span(),
            Self::BinaryExpression(expr) => expr.span(),
            Self::PrivateIn(expr) => expr.span(),
        }
    }
}

impl<'a, 'b> TryFrom<&'b AstNodeKind<'b, 'a>> for BinaryLikeExpression<'a, 'b> {
    type Error = ();

    fn try_from(value: &'b AstNodeKind<'b, 'a>) -> Result<Self, Self::Error> {
        match value {
            AstNodeKind::LogicalExpression(expr) => Ok(Self::LogicalExpression(expr)),
            AstNodeKind::BinaryExpression(expr) => Ok(Self::BinaryExpression(expr)),
            _ => Err(()),
        }
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for BinaryLikeExpression<'a, '_> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        // The kept parentheses of a type cast stand between the expression and its parent
        if is_cast_target(self.span(), f) {
            return self.fmt_indented(false, f);
        }

        let parent = self.parent();
        // A cast keeps its parentheses, so the expression prints as their content and not as that of the parent.
        let is_cast_target = is_cast_target(self.span(), f);
        let is_inside_condition = !is_cast_target && self.is_inside_condition(parent);

        // Don't indent inside of conditions because conditions add their own indent and grouping
        if is_inside_condition {
            return format_flattened_logical_expression(*self, true, f);
        }

        // Add a group with a soft block indent in cases where it is necessary to parenthesize the binary expression.
        // For example, `(a+b)(call)`, `!(a + b)`, `(a + b).test`.
        let is_inside_parenthesis = match parent {
            _ if is_cast_target => false,
            // The unary's own comment parens already provide the group and indent
            AstNodes::UnaryExpression(unary) if unary_argument_takes_comment_parens(unary, f) => {
                return format_flattened_logical_expression(*self, false, f);
            }
            AstNodes::UnaryExpression(_) => true,
            _ => {
                parent.is_non_computed_member_object_span(self.span())
                    || parent.is_call_like_callee_span(self.span())
            }
        };

        if is_inside_parenthesis {
            return write!(
                f,
                [group(&soft_block_indent(&format_once(|f| {
                    // is_inside_condition is always false here (we returned early if true)
                    format_flattened_logical_expression(*self, false, f);
                })))]
            );
        }

        // Check if we can take another early-exit path before building the Vec
        let should_not_indent =
            !is_cast_target && self.should_not_indent_if_parent_indents(self.parent(), f);

        // Optimize: if should_not_indent is true, we can skip building the Vec entirely
        if should_not_indent {
            return write!(
                f,
                [group(&format_with(|f| {
                    // is_inside_condition is always false here (we returned early if true)
                    format_flattened_logical_expression(*self, false, f);
                }))]
            );
        }

        self.fmt_indented(!is_cast_target && should_indent_if_parent_inlines(self.parent()), f);
    }
}

impl<'a> BinaryLikeExpression<'a, '_> {
    fn fmt_indented(&self, should_indent_if_inlines: bool, f: &mut JsFormatter<'_, 'a>) {
        let inline_logical_expression = self.should_inline_logical_expression(f);

        // is_inside_condition is always false here (we returned early if true)
        let parts = split_into_left_and_right_sides(*self, false, f);
        // Every operator of the flattened chain inlines its right side (`a ?? [..] ?? [..]`),
        // so the chain never breaks at an operator and an indent would only shift the last literal.
        let inline_chain = inline_logical_expression
            && parts.iter().all(|part| match part {
                BinaryLeftOrRightSide::Left { .. } => true,
                BinaryLeftOrRightSide::Right { parent, .. } => {
                    parent.should_inline_logical_expression(f)
                }
            });

        if inline_chain || (!inline_logical_expression && should_indent_if_inlines) {
            return write!(
                f,
                [group(&format_once(|f| {
                    f.join().entries(parts);
                }))]
            );
        }

        // `parts` is guaranteed to have at least 2 elements (Left + Right)
        // split_into_left_and_right_sides always pushes at least one Right,
        // and either pushes Left or recursively adds items that include Left(s)
        let first = &parts[0];
        let jsx_element =
            parts.last().filter(|part| part.is_jsx() && !is_cast_target(part.span(), f));
        let tail_parts =
            if jsx_element.is_some() { &parts[1..parts.len() - 1] } else { &parts[1..] };

        let group_id = f.group_id("logicalChain");

        // `( // comment` attaches to the preceding condition and breaks its group:
        // ```jsx
        //   {a &&
        //     b && ( // why this breaks?
        //       <div />
        //     )}
        // ```
        // Own-line comments only break the JSX group:
        // ```jsx
        //   {a && b && (
        //     // this does not break
        //     <div />
        //   )}
        // ```
        // This is a Prettier's comment-attachment artifact, keep it for compatibility now.
        let should_expand_chain = jsx_element.is_some_and(|jsx| {
            f.comments()
                .comments_before_iter(jsx.span().start)
                .any(|comment| comment.is_line() && !comment.preceded_by_newline())
        });

        let format_non_jsx_parts = format_with(|f| {
            write!(
                f,
                [group(&format_args!(
                    first,
                    (!tail_parts.is_empty()).then_some(indent(&format_with(|f| {
                        f.join().entries(tail_parts.iter());
                    })))
                ))
                .with_group_id(Some(group_id))
                .should_expand(should_expand_chain)]
            );
        });

        if let Some(jsx_element) = jsx_element {
            write!(
                f,
                [group(&format_args!(
                    format_non_jsx_parts,
                    indent_if_group_breaks(&jsx_element, group_id),
                ))]
            );
        } else {
            write!(f, format_non_jsx_parts);
        }
    }
}

/// Represents the right or left hand side of a binary expression.
#[derive(Debug)]
enum BinaryLeftOrRightSide<'a, 'b> {
    /// A terminal left hand side of a binary expression.
    ///
    /// Formats the left hand side only.
    Left { parent: BinaryLikeExpression<'a, 'b> },

    /// The right hand side of a binary expression.
    /// Formats the operand together with the right hand side.
    Right {
        parent: BinaryLikeExpression<'a, 'b>,
        /// Is the parent the condition of a `if` / `while` / `do-while` / `for` statement?
        inside_condition: bool,
    },
}

/// Formats a flattened logical expression directly without allocating a Vec.
/// This is used for nested logical expressions with the same operator to avoid
/// the overhead of building a Vec just to immediately iterate over it.
fn format_flattened_logical_expression<'a>(
    binary: BinaryLikeExpression<'a, '_>,
    inside_condition: bool,
    f: &mut JsFormatter<'_, 'a>,
) {
    let mut current = binary;
    let mut depth = 0;
    while current.can_flatten(f) {
        current = current.flattened_left(f.allocator());
        depth += 1;
    }

    // Format the left terminal
    current.format_left(f);

    // Format the right sides with operator, from the innermost one back up `depth` levels to `binary`
    BinaryLeftOrRightSide::Right { parent: current, inside_condition }.fmt(f);
    for _ in 0..depth {
        current = match current.parent() {
            AstNodes::LogicalExpression(expr) => BinaryLikeExpression::LogicalExpression(expr),
            AstNodes::BinaryExpression(expr) => BinaryLikeExpression::BinaryExpression(expr),
            AstNodes::PrivateInExpression(expr) => BinaryLikeExpression::PrivateIn(expr),
            _ => unreachable!(),
        };
        BinaryLeftOrRightSide::Right { parent: current, inside_condition }.fmt(f);
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for BinaryLeftOrRightSide<'a, '_> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        match self {
            Self::Left { parent } => parent.format_left(f),
            Self::Right {
                parent: binary_like_expression,
                inside_condition: inside_parenthesis,
            } => {
                let mut binary_like_expression = *binary_like_expression;
                let outer = binary_like_expression;
                if f.comments().has_suppressions() && outer.is_flattened(f) {
                    f.context_mut().comments_mut().mark_flattened(outer.span().end);
                }
                // // It's only possible to suppress the formatting of the whole binary expression formatting OR
                // // the formatting of the right hand side value but not of a nested binary expression.
                // // This aligns with Prettier's behaviour.
                // f.context().comments().mark_suppression_checked(binary_like_expression.syntax());

                let logical_operator = if let BinaryLikeExpression::LogicalExpression(logical) =
                    binary_like_expression
                {
                    Some(logical.operator())
                } else {
                    None
                };

                // `(longVariable === "long-string") && ((1 <= longVariable) && (longVariable <= 100000000));`
                //  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
                //                            is a LogicalExpression with the `&&` operator
                //
                //                                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
                //                                        the right side of the parent `LogicalExpression` is
                //                                        also a `LogicalExpression` with the `&&` operator
                //
                // In this case, the both are `LogicalExpression`s and have the same operator, then we have to
                // flatten them into the same group, so these three parts, respectively,
                // `longVariable === "long-string"`, `1 <= longVariable` and `longVariable <= 100000000` should
                // be formatted in the same group.
                //
                // In the following logic, we will recursively find the right side of the LogicalExpression to
                // ensure that all parts are in the same group.
                //
                // Example output:
                // ```js
                // longVariable === "long-string" &&
                //  1 <= longVariable &&
                //  longVariable <= 100000000;
                // ```
                //
                // Based on Prettier's rebalancing logic for LogicalExpressions:
                // <https://github.com/prettier/prettier/blob/7584432401a47a26943dd7a9ca9a8e032ead7285/src/language-js/parse/postprocess/index.js#L64-L69>
                loop {
                    if let AstNodeKind::LogicalExpression(right_logical) =
                        binary_like_expression.right().as_kind()
                        && let Some(operator) = logical_operator
                        && operator == right_logical.operator()
                        // A type cast keeps its parens: `a && /** @type {T} */ (b && c)`
                        && !is_cast_target(right_logical.span(), f)
                    {
                        binary_like_expression.format_trailing_comments_of_left(f);
                        format_operator_and_break(
                            operator.into(),
                            binary_like_expression.left_span().end,
                            right_logical.left().span(),
                            f,
                        );

                        // If the left side of the right logical expression is still a logical expression with the same operator,
                        // we need to recursively format it inline.
                        // This way, we can ensure that all parts are in the same group.
                        // We format directly instead of allocating a Vec via `split_into_left_and_right_sides`.
                        let right_binary = BinaryLikeExpression::LogicalExpression(&right_logical);
                        if right_binary.can_flatten(f) {
                            // Format the nested logical expression inline without Vec allocation
                            format_flattened_logical_expression(
                                // SAFETY: `can_flatten()` checked it is a binary like expression
                                BinaryLikeExpression::try_from(&right_logical.left().as_kind())
                                    .unwrap(),
                                *inside_parenthesis,
                                f,
                            );
                        } else {
                            let left_end = right_logical.left().span().end;
                            f.context_mut().comments_mut().mark_flattened(left_end);
                            right_logical.left().fmt(f);
                        }

                        // The parent of the nodes formatted after the loop
                        binary_like_expression = BinaryLikeExpression::LogicalExpression(
                            right_logical.in_arena(f.allocator()),
                        );
                    } else {
                        break;
                    }
                }

                let right = binary_like_expression.right();

                let operator_and_right_expression = format_with(|f| {
                    if binary_like_expression.is_pipe(f) {
                        return host_pipe::write_pipe(&right, f);
                    }
                    if binary_like_expression.is_vue_filter(f) {
                        return write!(f, [soft_line_break_or_space(), "| ", &right]);
                    }
                    if binary_like_expression.should_inline_logical_expression(f) {
                        write!(f, [space(), binary_like_expression.operator(), space()]);

                        if has_comment_that_breaks_behind_operator(&right, f) {
                            return write!(f, soft_line_indent_or_space(&right));
                        }
                    } else if f.options().operator_position.is_end()
                        && matches!(
                            binary_like_expression,
                            BinaryLikeExpression::BinaryExpression(binary)
                                if closes_type_arguments_before_line_break(binary, f)
                        )
                    {
                        write!(f, [space(), binary_like_expression.operator(), space()]);
                    } else {
                        format_operator_and_break(
                            binary_like_expression.operator(),
                            binary_like_expression.left_span().end,
                            right.span(),
                            f,
                        );
                    }

                    write!(f, &right);
                });

                let left = binary_like_expression.left();
                let right_kind = right.as_kind();
                let right_ast_nodes = &right_kind.as_ast_nodes();

                // Doesn't match prettier that only distinguishes between logical and binary
                let same_kind = |other: &AstNodes<'_, '_>| {
                    is_same_binary_expression_kind(binary_like_expression, other, f)
                };
                // A type cast's parentheses hide the kind of what they hold
                let is_cast = |span| is_cast_target(span, f);
                let should_group =
                    !(same_kind(host_pipe::parent_as_read(binary_like_expression.parent(), f))
                        && !is_cast(binary_like_expression.span())
                        || left.as_ref().is_some_and(|left| {
                            same_kind(&left.as_kind().as_ast_nodes()) && !is_cast(left.span())
                        })
                        || same_kind(right_ast_nodes) && !is_cast(right.span())
                        || (*inside_parenthesis && logical_operator.is_some()));

                binary_like_expression.format_trailing_comments_of_left(f);

                if should_group {
                    // `left` side has printed before `right` side, so that trailing comments of `left` side has been printed,
                    // so we need to find if there are any printed comments that are after the `left` side and it is line comment.
                    // If so, it should break the line.
                    // ```js
                    // a = b + // comment
                    // c
                    // ```
                    // // to
                    // ```js
                    // a =
                    //     b || // Comment
                    //     c;
                    let should_break = f
                        .comments()
                        .printed_comments()
                        .iter()
                        .rev()
                        .take_while(|comment| {
                            binary_like_expression.left_span().end <= comment.span.start
                                && right.span().start > comment.span.end
                        })
                        .any(Comment::is_line);

                    write!(f, [group(&operator_and_right_expression).should_expand(should_break)]);
                } else {
                    write!(f, [operator_and_right_expression]);
                }

                // The comments in the parentheses that went away
                if binary_like_expression.span() != outer.span() {
                    let comments = f.context().comments().comments_before(outer.span().end);
                    write!(f, FormatTrailingComments::Comments(comments));
                }
            }
        }
    }
}

impl BinaryLeftOrRightSide<'_, '_> {
    fn is_jsx(&self) -> bool {
        match self {
            BinaryLeftOrRightSide::Left { parent } => {
                parent.left().is_some_and(|left| left.is_jsx())
            }
            BinaryLeftOrRightSide::Right { parent, .. } => parent.right().is_jsx(),
        }
    }
}

impl GetSpan for BinaryLeftOrRightSide<'_, '_> {
    fn span(&self) -> oxc_span::Span {
        match self {
            BinaryLeftOrRightSide::Left { parent } => parent.left_span(),
            BinaryLeftOrRightSide::Right { parent, .. } => parent.right().span(),
        }
    }
}

/// Creates a [BinaryLeftOrRightSide::Left] for the first left hand side that:
/// * isn't a [BinaryLikeExpression]
/// * is a [BinaryLikeExpression] but it should be formatted as its own group (see [BinaryLikeExpression::can_flatten]).
///
/// It then traverses upwards from the left most node and creates [BinaryLeftOrRightSide::Right]s for
/// every [BinaryLikeExpression] until it reaches the root again.
fn split_into_left_and_right_sides<'a, 'b>(
    mut binary: BinaryLikeExpression<'a, 'b>,
    inside_condition: bool,
    f: &JsFormatter<'_, 'a>,
) -> Vec<BinaryLeftOrRightSide<'a, 'b>> {
    // Stores the left and right parts of the binary expression in sequence
    // (rather than nested as they appear in the tree), walking down the left sides in reverse order.
    // `with_capacity(2)` because we expect at least 2 items (left and right).
    let mut items = Vec::with_capacity(2);

    loop {
        items.push(BinaryLeftOrRightSide::Right { parent: binary, inside_condition });

        if !binary.can_flatten(f) {
            break;
        }

        // We can flatten the left hand side,
        // so we need to check if we have a nested binary expression that we can flatten.
        binary = binary.flattened_left(f.allocator());
    }

    items.push(BinaryLeftOrRightSide::Left { parent: binary });
    items.reverse();
    items
}

/// Writes the operator and the break around it for one operand of a binary-like chain, per `operatorPosition`.
///
/// If `operatorPosition: end`, `<space><operator><soft break>`: the operator trails the previous line.
///
/// If `operatorPosition: start`, `<soft break><operator><space>`: with the operand's leading own-line comments hoisted above the operator.
/// Like Prettier, it then puts a second space before the previous operand's flushed trailing line comment (`prev  // comment`).
fn format_operator_and_break(
    operator: BinaryLikeOperator,
    left_end: u32,
    operand_span: Span,
    f: &mut JsFormatter<'_, '_>,
) {
    if f.options().operator_position.is_end() {
        write!(f, [space(), operator, soft_line_break_or_space()]);
    } else {
        let comments = f.context().comments();
        let is_behind_line_comment = comments.has_leading_own_line_comment(operand_span.start)
            && comments.printed_line_comment_after(left_end).is_some();
        let leading = comments.comments_before(operand_span.start);
        let type_cast = leading.iter().position(|comment| comments.is_type_cast_comment(comment));
        if is_behind_line_comment
            && let Some(type_cast) = type_cast
            // An ignored one stays with its comment
            && !comments.has_suppression_in(leading)
        {
            let type_cast = first_nestled_comment(leading, type_cast, f.source_text());
            // Prettier moves them in front of the operator and back again: `a // 1⏎|| // 2⏎/** @type {T} */ (b)`
            let in_front = FormatLeadingComments::Comments(&leading[..type_cast]);
            write!(f, [soft_line_break_or_space(), in_front, operator, space()]);
            return;
        }
        write!(
            f,
            [
                is_behind_line_comment.then_some(token(" ")),
                soft_line_break_or_space(),
                format_hoisted_leading_comments(operand_span),
                operator,
                space()
            ]
        );
    }
}

/// There are cases where the parent decides to inline the element; in
/// these cases the decide to actually break on a new line and indent it.
///
/// This function checks what the parents adheres to this behaviour
fn should_indent_if_parent_inlines(parent: &AstNodes<'_, '_>) -> bool {
    matches!(
        parent,
        AstNodes::AssignmentExpression(_)
            | AstNodes::ObjectProperty(_)
            | AstNodes::ObjectMethodProperty(_)
            | AstNodes::VariableDeclarator(_)
            | AstNodes::PropertyDefinition(_)
    )
}

fn is_same_binary_expression_kind(
    binary: BinaryLikeExpression<'_, '_>,
    other: &AstNodes<'_, '_>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    match binary {
        BinaryLikeExpression::LogicalExpression(_) => {
            matches!(other, AstNodes::LogicalExpression(_))
        }
        // A pipe is a kind of its own, as Prettier's `NGPipeExpression` is
        BinaryLikeExpression::BinaryExpression(binary) => match other {
            AstNodes::BinaryExpression(other) => {
                host_pipe::is_pipe(other, f) == host_pipe::is_pipe(binary, f)
            }
            AstNodes::PrivateInExpression(_) => !host_pipe::is_pipe(binary, f),
            _ => false,
        },
        BinaryLikeExpression::PrivateIn(_) => match other {
            AstNodes::BinaryExpression(other) => !host_pipe::is_pipe(other, f),
            AstNodes::PrivateInExpression(_) => true,
            _ => false,
        },
    }
}

pub fn should_flatten(parent_operator: BinaryLikeOperator, operator: BinaryLikeOperator) -> bool {
    let parent_precedence = parent_operator.precedence();
    let precedence = operator.precedence();

    if parent_precedence != precedence {
        return false;
    }

    match (parent_precedence, precedence) {
        // `(a < b) > c`: TypeScript reads `a < b > (c)` as a call of `a<b>`
        (Precedence::Compare, Precedence::Compare)
            if parent_operator == BinaryOperator::GreaterThan.into()
                && operator == BinaryOperator::LessThan.into() =>
        {
            false
        }
        // `**` is right associative
        (Precedence::Exponentiation, _) |
        // `a == b == c` => `(a == b) == c`
        (Precedence::Equals, Precedence::Equals) |
        // `a << 3 << 4` -> `(a << 3) << 4`
        (Precedence::Shift, Precedence::Shift) => false,
        (Precedence::Multiply, Precedence::Multiply) => {
            // `a * 3 % 5` -> `(a * 3) % 5`
            if parent_operator.is_remainder() || operator.is_remainder() {
                return false;
            }

            // `a * 3 / 5` -> `(a * 3) / 5`
            parent_operator == operator
        }
        _ => true,
    }
}
