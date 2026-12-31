mod array_element_list;
mod array_expression;
mod array_pattern;
mod arrow_function_expression;
mod as_or_satisfies_expression;
mod assignment_pattern_property_list;
mod binary_like_expression;
mod binding_property_list;
mod block_statement;
mod call_like_expression;
mod class;
mod decorators;
mod embedded;
mod export_declarations;
pub use export_declarations::export_default_needs_wrapping_parens;
mod function;
mod function_type;
mod import_declaration;
mod intersection_type;
mod jsx;
mod mapped_type;
pub mod member_expression;
mod object_like;
mod object_pattern_like;
mod parameters;
mod program;
mod return_or_throw_statement;
pub mod semicolon;
mod sequence_expression;
mod switch_statement;
mod template;
mod try_statement;
mod tuple_type;
mod type_parameters;
pub mod union_type;
mod variable_declaration;

pub use arrow_function_expression::{
    FormatJsArrowFunctionExpression, FormatJsArrowFunctionExpressionOptions,
};
pub use binary_like_expression::{BinaryLikeExpression, BinaryLikeOperator, should_flatten};
pub use call_like_expression::FormatChainArguments;
pub use class::write_static;
pub use embedded::{
    FormatName, FormatRoot, check_root, host_exports, host_js_string, host_markup, host_pipe,
    host_raw_text, object_prints_double_brace, printed_root_wrapper, root_wrapper,
    split_host_suffix,
};
pub use intersection_type::{printed_member, sole_member, union_operand};
pub use member_expression::{comments_leading_member, has_comments_leading_member};
pub use return_or_throw_statement::has_argument_leading_comments;
pub use semicolon::write_comments_before_closing_paren;
pub use template::embed_hug;
pub use union_type::{
    alias_union_breaks_after_operator, alias_union_owns_break, comment_hoist,
    comment_trails_last_member, is_ignored_alias_union, is_line_ending_trailing_jsdoc_comment,
    should_hug_type, trailing_inline_len, type_alias_left_end, union_prints_itself,
    up_to_last_line_ending_comment,
};

use cow_utils::CowUtils;

use oxc_allocator::ArenaVec;
use oxc_ast::{CommentKind, ast::*};
use oxc_formatter_core::{Format, arena_cow_str};
use oxc_span::{GetSpan, Span};

use crate::{
    ast_nodes::{AstNode, AstNodeKind, AstNodes},
    best_fitting, format_args,
    formatter::{
        JsFormatter, TopLevelSemicolons,
        prelude::*,
        separated::FormatSeparatedIter,
        token::number::{format_number_token, format_trimmed_number},
        trivia::{
            DanglingIndentMode, FormatCommentBeforeContent, FormatDanglingComments,
            FormatLeadingComments, FormatTrailingComments, format_leading_comments,
            format_trailing_comments, should_nestle_adjacent_comments,
        },
    },
    options::{FormatTrailingCommas, Semicolons, TrailingSeparator},
    parentheses::{
        NeedsParentheses, reads_as_optional_parameter, suppressed_expression_needs_parentheses,
    },
    print::parameters::can_avoid_parentheses,
    utils::{
        array::write_array_node,
        assignment_like::AssignmentLike,
        call_expression::has_dangling_comment,
        conditional::ConditionalLike,
        expression::ExpressionLeftSide,
        format_node_without_trailing_comments::{
            FormatBeforeSameLineToken, FormatNodeWithoutTrailingComments, format_before_directive,
            format_content_without_comments_after, format_suppressed_content,
            is_suppressed_across_lines, is_type_suppressed_across_lines,
            write_type_behind_line_comments,
        },
        is_keyword_property_key,
        object::{
            format_property_key, is_quoted_new_method_signature, should_preserve_quote,
            should_preserve_quote_for_enum_member,
        },
        signature_end,
        statement_body::{
            FormatStatementBody, has_body_first_comments, ignore_node_behind,
            is_own_line_or_end_of_line_comment, write_body_first_comments, write_body_with_members,
            write_comments_between_blocks, write_head_body_separator,
            write_head_body_separator_moving_into_body, write_node_with_terminator,
            write_node_with_trailing_comments_before, write_trailing_comments_before,
        },
        string::{FormatLiteralStringToken, StringLiteralParentKind, is_number_key},
        suppressed::{FormatSuppressedNode, is_arrow_ignored_in_head, is_default_ignored},
        tailwindcss::{tailwind_context_for_class_list, write_tailwind_string_literal},
        typecast::is_cast_target,
    },
    write,
};

use self::{
    array_expression::FormatArrayExpression,
    block_statement::{is_empty_block, write_block_with_first_comments},
    class::format_grouped_parameters_with_return_type_for_method,
    import_declaration::write_with_clause_keyword,
    object_like::ObjectLike,
    object_pattern_like::ObjectPatternLike,
    program::FormatStatementsWithImports,
    semicolon::{
        FormatContentWithSemicolon, OptionalSemicolon, semicolon_terminated_expression_content_end,
        write_trailing_comments_inside_parens,
    },
    type_parameters::{FormatTSTypeParameters, FormatTSTypeParametersOptions},
};

pub trait FormatWrite<'ast> {
    fn write(&self, f: &mut JsFormatter<'_, 'ast>);

    /// Position bounding the node's leading comments in the generated `fmt`:
    /// pending comments ending at or before it print as the node's leading comments,
    /// OUTSIDE any formatter-added parentheses.
    /// Defaults to the node's span start; overridden when the span starts at a leftmost
    /// descendant's dropped source parenthesis whose inner comments lead the node itself
    /// (`((/* c */ a), b)`: the sequence spans from the dropped `(`, the comment leads the sequence).
    fn leading_comments_start(&self) -> u32
    where
        Self: GetSpan,
    {
        self.span().start
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, IdentifierName<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let text = text_without_whitespace(self.name().as_str());
        let is_property_key_parent = matches!(
            self.parent(),
            AstNodes::ObjectProperty(_)
                | AstNodes::ObjectMethodProperty(_)
                | AstNodes::BindingProperty(_)
                | AstNodes::AssignmentTargetPropertyProperty(_)
                | AstNodes::TSPropertySignature(_)
                | AstNodes::TSMethodSignature(_)
                | AstNodes::MethodDefinition(_)
                | AstNodes::PropertyDefinition(_)
                | AstNodes::AccessorProperty(_)
                | AstNodes::ImportAttribute(_)
                | AstNodes::TSEnumMember(_)
        );
        if is_property_key_parent && f.context().is_quote_needed() {
            let quote_str = f.context().string_quote_style().as_str();
            write!(f, [quote_str, text, quote_str]);
        } else {
            write!(f, text);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, IdentifierReference<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, text_without_whitespace(self.name().as_str()));
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, BindingIdentifier<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, text_without_whitespace(self.name().as_str()));
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, LabelIdentifier<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, text_without_whitespace(self.name().as_str()));
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ThisExpression> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "this");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ArrayExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        FormatArrayExpression::new(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, Elision> {
    fn write(&self, _f: &mut JsFormatter<'_, 'a>) {}
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ObjectExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if f.options().quote_properties.is_consistent() {
            let quote_needed = self
                .properties
                .iter()
                .any(|property| property.key().is_some_and(|key| should_preserve_quote(key, f)));
            f.context_mut().push_quote_needed(quote_needed);
        }

        ObjectLike::ObjectExpression(self).fmt(f);

        if f.options().quote_properties.is_consistent() {
            f.context_mut().pop_quote_needed();
        }
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for AstNode<'_, 'a, ArenaVec<'a, ObjectPropertyKind<'a>>> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        let trailing_separator = FormatTrailingCommas::ES5.trailing_separator(f.options());
        f.join_nodes_with_soft_line().entries_with_trailing_separator(
            self.iter(),
            ",",
            trailing_separator,
        );
    }
}

fn write_comments_leading_property(
    span: Span,
    key: Span,
    value: Span,
    f: &mut JsFormatter<'_, '_>,
) {
    let comments = f.context().comments().comments_leading_property(span, key, value);
    write!(f, FormatLeadingComments::Comments(comments));
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ObjectProperty<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_comments_leading_property(self.span, self.key.span(), self.value.span(), f);
        write!(f, AssignmentLike::ObjectProperty(self));
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ObjectMethodProperty<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        match self.kind() {
            ObjectMethodKind::Method => {}
            ObjectMethodKind::Get => write!(f, ["get", space()]),
            ObjectMethodKind::Set => write!(f, ["set", space()]),
        }

        let value = self.value();
        if value.r#async() {
            write!(f, ["async", space()]);
        }
        if value.generator() {
            write!(f, "*");
        }
        format_property_key(&self.key(), f);

        format_grouped_parameters_with_return_type_for_method(
            value.type_parameters(),
            value.this_param.as_deref(),
            &value.params(),
            value.return_type(),
            f,
        );

        if let Some(body) = &value.body() {
            write!(f, space());
            function::write_function_body(body, f);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ImportMeta> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_meta_property(f, self.span, "import", "meta");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, NewTarget> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_meta_property(f, self.span, "new", "target");
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "`import`, `meta`, `new`, `target`, and `.` have lengths that fit in `u32`"
)]
fn write_meta_property(
    f: &mut JsFormatter<'_, '_>,
    span: Span,
    meta: &'static str,
    property: &'static str,
) {
    debug_assert!(span.size() >= meta.len() as u32 + property.len() as u32 + ".".len() as u32);
    let meta_span = Span::sized(span.start, meta.len() as u32);
    let property_span = Span::sized(span.end - property.len() as u32, span.end);

    write!(f, [meta]);
    format_trailing_comments(span, meta_span, property_span.start).fmt(f);
    write!(f, ["."]);
    format_leading_comments(property_span).fmt(f);
    write!(f, [property]);
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, SpreadElement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["...", self.argument()]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, UpdateExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if self.prefix() {
            write!(f, self.operator().as_str());
        }
        write!(f, self.argument());
        if !self.prefix() {
            write!(f, self.operator().as_str());
        }
    }
}

/// Whether a `UnaryExpression` wraps its argument in its own parentheses
/// to keep the comments around the argument inside them.
/// Two comment positions qualify:
/// - before the argument: `!(/* c */ a && b)`
/// - after it, before the closing source paren: `!(a && b /* c */)`
/// - in the empty parentheses or braces of the argument: `!(a(/* c */))`
/// - on its own line in front of the property of the argument, which moves to the front
///
/// When this holds, these parentheses are the only pair:
/// the argument must skip its own `needs_parentheses` and any paren-driven indent layout.
/// Evaluated at several stages of the same node's formatting, hence the printed-state-independent comment queries.
pub fn unary_argument_takes_comment_parens(
    unary: &AstNode<'_, '_, UnaryExpression<'_>>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let unary_span = unary.span();
    let argument_span = unary.argument.span();
    // Prettier attaches no comment to it, only to the expression in it
    if f.context().source_type().is_typescript()
        && matches!(unary.argument, Expression::ChainExpression(_))
    {
        return false;
    }
    let comments = f.comments();
    comments.has_any_comment_in_range(unary_span.start, argument_span.start)
        || comments.has_any_comment_in_range(argument_span.end, unary_span.end)
        || has_dangling_comment(&unary.argument, comments)
        || match &unary.argument {
            Expression::ChainExpression(chain) => chain.expression.as_member_expression(),
            argument => argument.as_member_expression(),
        }
        .is_some_and(|member| has_comments_leading_member(member, f))
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, UnaryExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        // A type has no parentheses around a number: `type A = -(/* c */ 1)` does not parse
        if matches!(self.parent(), AstNodes::TSLiteralType(_))
            && unary_argument_takes_comment_parens(self, f)
        {
            write!(f, FormatSuppressedNode(self.span));
            return;
        }
        write!(f, self.operator().as_str());
        if self.operator().is_keyword() {
            write!(f, space());
        }
        if unary_argument_takes_comment_parens(self, f) {
            write!(
                f,
                [group(&format_args!(token("("), soft_block_indent(&self.argument()), token(")")))]
            );
        } else {
            write!(f, self.argument());
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, BinaryExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        BinaryLikeExpression::BinaryExpression(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, PrivateInExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        BinaryLikeExpression::PrivateIn(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, LogicalExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        BinaryLikeExpression::LogicalExpression(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ConditionalExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        ConditionalLike::ConditionalExpression(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, AssignmentExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        AssignmentLike::AssignmentExpression(self).fmt(f);
        write_trailing_comments_inside_parens(f, self.parent(), self.span().end, false);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ArrayAssignmentTarget<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "[");

        if self.elements.is_empty() && self.rest.is_none() {
            write!(f, [format_dangling_comments(self.span()).with_soft_block_indent()]);
        } else {
            write!(
                f,
                group(&soft_block_indent(&format_with(|f| {
                    if !self.elements.is_empty() {
                        write_array_node(
                            self.span(),
                            self.rest.as_ref().map(|rest| rest.span.start),
                            self.elements().iter(),
                            ArrayAssignmentTargetElement::is_elision,
                            f,
                        );
                    }
                    if let Some(rest) = self.rest() {
                        write!(f, rest);
                    }
                })))
            );
        }

        write!(f, "]");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ObjectAssignmentTarget<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        ObjectPatternLike::ObjectAssignmentTarget(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, AssignmentTargetRest<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["...", self.target()]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, AssignmentTargetWithDefault<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if is_default_ignored(self.binding.span(), self.init.span(), f) {
            write!(f, FormatSuppressedNode(self.span));
            return;
        }
        write!(f, [self.binding(), space(), "=", space(), self.init()]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, AssignmentTargetPropertyIdentifier<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if let Some(init) = &self.init
            && is_default_ignored(self.binding.span, init.span(), f)
        {
            write!(f, FormatSuppressedNode(self.span));
            return;
        }
        write!(f, self.binding());
        if let Some(expr) = &self.init() {
            write!(f, [space(), "=", space(), expr]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, AssignmentTargetPropertyProperty<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_comments_leading_property(self.span, self.name.span(), self.binding.span(), f);
        AssignmentLike::AssignmentTargetPropertyProperty(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, Super> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "super");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, AwaitExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let format_inner = format_with(|f| write!(f, ["await", space(), self.argument()]));

        // Not the callee of a `new`
        let is_callee_or_object = (self.parent().is_member_object_span(self.span)
            || matches!(self.parent(), AstNodes::CallExpression(call) if call.callee.span() == self.span))
            && !is_cast_target(self.span, f);

        if !is_callee_or_object {
            write!(f, [format_inner]);
            return;
        }

        // Only the nearest enclosing `await` matters:
        // the leftmost walk below never crosses a statement or function boundary.
        let enclosing_await = self
            .ancestors()
            .skip(1)
            // PERF: Early exit only; past any of these, the leftmost check below always fails.
            .take_while(|ancestor| {
                !matches!(
                    ancestor,
                    AstNodes::ArrowFunctionExpression(_)
                        | AstNodes::BlockStatement(_)
                        | AstNodes::FunctionBody(_)
                        | AstNodes::SwitchCase(_)
                        | AstNodes::Program(_)
                        | AstNodes::TSModuleBlock(_)
                )
            })
            .find_map(|ancestor| match ancestor {
                AstNodes::AwaitExpression(expr) => Some(expr),
                _ => None,
            });

        let indented = format_with(|f| write!(f, [soft_block_indent(&format_inner)]));

        // Group unless the enclosing `await`'s argument starts with this expression,
        // to avoid printing `await (await` on one line.
        let should_group = enclosing_await
            .is_none_or(|expr| ExpressionLeftSide::leftmost(&expr.argument).span() != self.span());
        if should_group {
            write!(f, [group(&indented)]);
        } else {
            write!(f, [indented]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ChainExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        self.expression().fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ParenthesizedExpression<'a>> {
    fn write(&self, _f: &mut JsFormatter<'_, 'a>) {
        unreachable!("No `ParenthesizedExpression` as we disabled `preserve_parens` in the parser")
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, EmptyStatement> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if matches!(
            self.parent(),
            AstNodes::DoWhileStatement(_)
                | AstNodes::IfStatement(_)
                | AstNodes::WhileStatement(_)
                | AstNodes::ForStatement(_)
                | AstNodes::ForInStatement(_)
                | AstNodes::ForOfStatement(_)
                | AstNodes::WithStatement(_)
                | AstNodes::LabeledStatement(_)
        ) {
            write!(f, ";");
        }
    }
}

fn takes_semicolon_guard<'a>(
    stmt: &AstNode<'_, 'a, ExpressionStatement<'a>>,
    f: &JsFormatter<'_, 'a>,
) -> bool {
    // The embedded program omits its semicolon (`TopLevelSemicolons::Omitted`): no ASI guard either
    if f.context().top_level_semicolons() == TopLevelSemicolons::Omitted(stmt.span) {
        return false;
    }
    // The program writes the `;` that ends the previous statement (`TopLevelSemicolons::Separated`)
    if f.context().top_level_semicolons() == TopLevelSemicolons::Separated
        && matches!(stmt.parent(), AstNodes::Program(_))
    {
        return false;
    }

    if matches!(
        stmt.parent(),
        // `if (true) (() => {})`
        AstNodes::IfStatement(_)
        // `do ({} => {}) while (true)`
        | AstNodes::DoWhileStatement(_)
        // `while (true) (() => {})`
        | AstNodes::WhileStatement(_)
        // `for (;;) (() => {})`
        | AstNodes::ForStatement(_)
        // `for (i in o) (() => {})`
        | AstNodes::ForInStatement(_)
        // `for (i of o) (() => {})`
        | AstNodes::ForOfStatement(_)
        // `with(true) (() => {})`
        | AstNodes::WithStatement(_)
        // `label: (() => {})`
        | AstNodes::LabeledStatement(_)
    ) {
        return false;
    }

    true
}

pub fn ternary_needs_semicolon_guard<'a>(
    stmt: &AstNode<'_, 'a, ExpressionStatement<'a>>,
    f: &JsFormatter<'_, 'a>,
) -> bool {
    f.options().semicolons == Semicolons::AsNeeded
        && takes_semicolon_guard(stmt, f)
        && follows_open_statement(stmt)
        && !expression_statement_needs_semicolon(stmt, f, false)
}

fn follows_open_statement(stmt: &AstNode<'_, '_, ExpressionStatement<'_>>) -> bool {
    let (directives, statements) = match stmt.parent() {
        AstNodes::Program(parent) => (parent.directives.len(), &parent.body),
        AstNodes::FunctionBody(parent) => (parent.directives.len(), &parent.statements),
        AstNodes::BlockStatement(parent) => (0, &parent.body),
        AstNodes::StaticBlock(parent) => (0, &parent.body),
        AstNodes::TSModuleBlock(parent) => (parent.directives.len(), &parent.body),
        AstNodes::SwitchCase(parent) => (0, &parent.consequent),
        _ => return true,
    };
    let index = statements.partition_point(|other| other.span().start < stmt.span().start);
    let previous = statements[..index]
        .iter()
        .rev()
        .find(|statement| !matches!(statement, Statement::EmptyStatement(_)));
    previous.map_or(directives > 0, |previous| !ends_itself(previous))
}

fn declaration_ends_itself(declaration: &Declaration<'_>) -> bool {
    match declaration {
        Declaration::VariableDeclaration(variables) => {
            variables.declarations.last().is_none_or(|last| last.init.is_none())
        }
        _ => true,
    }
}

fn ends_itself(statement: &Statement<'_>) -> bool {
    if let Some(declaration) = statement.as_declaration() {
        return declaration_ends_itself(declaration);
    }
    match statement {
        Statement::BlockStatement(_)
        | Statement::SwitchStatement(_)
        | Statement::TryStatement(_)
        | Statement::DoWhileStatement(_)
        | Statement::BreakStatement(_)
        | Statement::ContinueStatement(_)
        | Statement::DebuggerStatement(_)
        | Statement::ImportDeclaration(_)
        | Statement::ExportAllDeclaration(_)
        | Statement::ExportNamedDeclaration(_)
        | Statement::ExportFromDeclaration(_) => true,
        Statement::ExportDeclaration(export) => declaration_ends_itself(&export.declaration),
        Statement::ExportDefaultDeclaration(export) => !export.declaration.is_expression(),
        Statement::IfStatement(statement) => {
            ends_itself(statement.alternate.as_ref().unwrap_or(&statement.consequent))
        }
        Statement::ForStatement(statement) => ends_itself(&statement.body),
        Statement::ForInStatement(statement) => ends_itself(&statement.body),
        Statement::ForOfStatement(statement) => ends_itself(&statement.body),
        Statement::WhileStatement(statement) => ends_itself(&statement.body),
        Statement::WithStatement(statement) => ends_itself(&statement.body),
        Statement::LabeledStatement(statement) => ends_itself(&statement.body),
        _ => false,
    }
}

/// Returns `true` if the expression needs a leading semicolon to prevent ASI issues.
///
/// `verbatim` is set for a suppressed statement, whose printed form is the source text:
/// that keeps source parens the reprint would drop, so a leading `(` is a hazard the AST checks below cannot see.
fn expression_statement_needs_semicolon<'a>(
    stmt: &AstNode<'_, 'a, ExpressionStatement<'a>>,
    f: &JsFormatter<'_, 'a>,
    verbatim: bool,
) -> bool {
    if !takes_semicolon_guard(stmt, f) {
        return false;
    }

    let verbatim = verbatim
        || matches!(&stmt.expression, Expression::ArrowFunctionExpression(arrow)
            if is_arrow_ignored_in_head(arrow, f));
    let starts_with = |byte| f.source_text().as_bytes()[stmt.span().start as usize] == byte;
    if verbatim && starts_with(b'(') {
        return true;
    }

    // The kept parentheses of a type cast open the line whatever they hold
    if is_cast_target(stmt.expression.span(), f) {
        return true;
    }

    if !verbatim
        && (starts_with_suppressed_hazard(stmt, f) || is_cast_target(stmt.expression.span(), f))
    {
        return true;
    }

    // Arrow functions need semicolon only if they will have parentheses
    // e.g., `(a) => {}` needs `;(a) => {}` but `a => {}` doesn't need semicolon
    if let Expression::ArrowFunctionExpression(arrow) = &stmt.expression {
        return if verbatim { starts_with(b'<') } else { !can_avoid_parentheses(arrow, f) };
    }

    // Expressions starting with keywords don't need ASI protection
    if matches!(
        &stmt.expression,
        Expression::NewExpression(_)
            | Expression::AwaitExpression(_)
            | Expression::YieldExpression(_)
    ) {
        return false;
    }

    // First check if the expression itself needs protection
    let expr = stmt.expression();

    // Get the leftmost expression to check what the line starts with
    ExpressionLeftSide::from(expr).iter(f.allocator()).any(|current| match current {
        ExpressionLeftSide::Expression(expr) => {
            expr.needs_parentheses(f)
                || match expr.as_ref() {
                    Expression::ArrayExpression(_)
                    | Expression::RegExpLiteral(_)
                    | Expression::TSTypeAssertion(_)
                    | Expression::ArrowFunctionExpression(_)
                    | Expression::JSXElement(_)
                    | Expression::JSXFragment(_)
                    | Expression::TemplateLiteral(_) => true,
                    Expression::UnaryExpression(unary) => {
                        matches!(
                            unary.operator,
                            UnaryOperator::UnaryPlus | UnaryOperator::UnaryNegation
                        )
                    }
                    _ => false,
                }
                // A type cast comment forces parentheses around the expression,
                // so the line starts with `(` even though `needs_parentheses` is false:
                // `/** @type {string} */ (this.s).length`
                // Checked last: this scans source text/comments, unlike the checks above.
                || is_cast_target(expr.span(), f)
        }
        ExpressionLeftSide::AssignmentTarget(assignment) => {
            matches!(
                assignment.as_ref(),
                AssignmentTarget::ArrayAssignmentTarget(_)
                    | AssignmentTarget::TSTypeAssertion(_)
                    | AssignmentTarget::TSAsExpression(_)
                    | AssignmentTarget::TSSatisfiesExpression(_)
            ) || is_cast_target(assignment.span(), f)
        }
        ExpressionLeftSide::SimpleAssignmentTarget(assignment) => {
            matches!(
                assignment.as_ref(),
                SimpleAssignmentTarget::TSTypeAssertion(_)
                    | SimpleAssignmentTarget::TSAsExpression(_)
                    | SimpleAssignmentTarget::TSSatisfiesExpression(_)
            ) || is_cast_target(assignment.span(), f)
        }
    })
}

/// The outermost suppressed node among those that start the statement.
fn suppressed_left_side<'a, 'b>(
    stmt: &'b AstNode<'_, 'a, ExpressionStatement<'a>>,
    f: &JsFormatter<'_, 'a>,
) -> Option<ExpressionLeftSide<'a, 'b>> {
    ExpressionLeftSide::from(stmt.expression())
        .iter(f.allocator())
        .find(|left| f.comments().is_span_suppressed(left.span()))
}

/// Whether `write_called_function` prints the node, with the comments inside its parentheses.
fn is_called_function(left: &ExpressionLeftSide<'_, '_>) -> bool {
    matches!(
        left,
        ExpressionLeftSide::Expression(expression)
            if matches!(
                expression.as_ref(),
                Expression::FunctionExpression(_) | Expression::ArrowFunctionExpression(_)
            ) && matches!(
                expression.parent(),
                AstNodes::CallExpression(_) | AstNodes::TaggedTemplateExpression(_)
            )
    )
}

/// Whether the statement starts with a suppressed node that prints with a `(` in front of it,
/// or whose source text starts with a token that continues the line above.
fn starts_with_suppressed_hazard<'a>(
    stmt: &AstNode<'_, 'a, ExpressionStatement<'a>>,
    f: &JsFormatter<'_, 'a>,
) -> bool {
    suppressed_left_side(stmt, f).is_some_and(|left| {
        matches!(
            f.source_text().as_bytes()[left.span().start as usize],
            b'(' | b'[' | b'`' | b'+' | b'-' | b'/' | b'<'
        ) || matches!(
            &left,
            ExpressionLeftSide::Expression(expression)
                if suppressed_expression_needs_parentheses(expression, f)
        )
    })
}

/// Prints the statement's leading comments with the `semi: false` ASI guard spliced in
/// before a trailing type cast comment: `;/** @type {string[]} */ ([]).forEach(...)`.
/// `/** @type {string[]} */ ;([]).forEach(...)` form breaks type cast.
/// For `verbatim`, see [`expression_statement_needs_semicolon`].
fn write_leading_comments_with_asi_guard<'a>(
    stmt: &AstNode<'_, 'a, ExpressionStatement<'a>>,
    verbatim: bool,
    f: &mut JsFormatter<'_, 'a>,
) {
    let start = stmt.span().start;
    let needs_semicolon = f.options().semicolons == Semicolons::AsNeeded
        && expression_statement_needs_semicolon(stmt, f, verbatim);
    if needs_semicolon
        && !verbatim
        && let Some(left) = suppressed_left_side(stmt, f)
        && f.comments().is_suppressed(left.span().start)
        && !is_called_function(&left)
    {
        let start = left.span().start;
        // The comments in the dropped parentheses go before the `;` too:
        // behind it, they would trail the statement above
        let comments = f.context().comments().comments_before(start);
        if !comments.iter().any(|comment| f.comments().is_type_cast_comment(comment)) {
            write!(f, [FormatLeadingComments::CommentsOfNode(comments, start), ";"]);
            f.context_mut().comments_mut().mark_suppressed(Some(start));
            return;
        }
    }
    let leading_comments = f.context().comments().comments_before(start);
    let split = if needs_semicolon
        && leading_comments.last().is_some_and(|last| f.comments().is_type_cast_comment(last))
    {
        // Nestled comments stay together
        leading_comments
            .windows(2)
            .rposition(|pair| !should_nestle_adjacent_comments(&pair[0], &pair[1], f.source_text()))
            .map_or(0, |index| index + 1)
    } else {
        leading_comments.len()
    };
    write!(f, FormatLeadingComments::CommentsOfNode(&leading_comments[..split], start));
    if needs_semicolon {
        write!(f, ";");
    }
    write!(f, FormatLeadingComments::CommentsOfNode(&leading_comments[split..], start));
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ExpressionStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_leading_comments_with_asi_guard(self, false, f);

        let expression = self.expression();
        if f.context().top_level_semicolons() == TopLevelSemicolons::Omitted(self.span) {
            write!(f, expression);
            return;
        }

        let content_end = semicolon_terminated_expression_content_end(
            f,
            expression.as_ref(),
            expression.span().end,
            self.span().end,
            false,
        );
        write!(
            f,
            FormatContentWithSemicolon::new(&expression, content_end, self.span().end)
                .in_statement(self.parent())
        );
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, DoWhileStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let body = self.body();
        let is_block_body = matches!(body.as_ref(), Statement::BlockStatement(_));
        if is_block_body {
            // The block's trailing pass would claim a comment past the `while` keyword;
            // the keyword site splits the comments instead.
            write!(f, "do");
            let head_comments = f.context().comments().comments_before(body.span().start);
            if !head_comments.is_empty()
                && head_comments.iter().all(|comment| {
                    comment.kind == CommentKind::SingleLineBlock && !comment.preceded_by_newline()
                })
            {
                write!(f, [FormatTrailingComments::Comments(head_comments), space()]);
                ignore_node_behind(head_comments, body.span().start, f);
            } else {
                write_head_body_separator(body.span().start, f);
            }
            FormatNodeWithoutTrailingComments(&body).fmt(f);
        } else {
            write!(f, group(&format_args!("do", FormatStatementBody::new(&body))));
        }

        // Lexical scan for the keyword's first byte: the gap holds only trivia and `while`
        let comments = f.context().comments().comments_before_keyword(body.span().end, b'w');
        let same_line_count =
            comments.iter().take_while(|comment| !comment.preceded_by_newline()).count();
        let comments = &comments[..same_line_count];
        let head_comments = f.context().comments().comments_before_character(body.span().end, b'(');
        // Only the last comment of a line can be a line comment
        let line_comment = head_comments
            .iter()
            .take_while(|comment| !comment.preceded_by_newline())
            .position(Comment::is_line);
        if is_block_body
            && let Some(index) = line_comment
            && !f.comments().is_suppression_comment(&head_comments[index])
        {
            // `do {} // c\n while (a);`: the line comment rides behind the condition
            write!(f, [FormatTrailingComments::Comments(&head_comments[..=index]), space()]);
        } else if write_comments_between_blocks(comments, f) {
            if is_block_body {
                write!(f, space());
            } else {
                write!(f, hard_line_break());
            }
        }

        // Comments inside the parens belong to the test and stay there;
        // only comments between `)` and `;` move behind the semicolon.
        // Scan for the `)` only when a comment is actually around;
        // otherwise `FormatContentWithSemicolon` prints as-is from either position.
        let node_end = self.span().end;
        let test = self.test();
        let test_end = test.span().end;
        let rparen_end = if f.comments().has_comment_in_range(test_end, node_end) {
            f.comments().end_including_source_parens(test_end, node_end)
        } else {
            test_end
        };
        let condition = FormatHeadCondition {
            expression: &test,
            // Just past the `w` of the `while` keyword (the gap holds only trivia and `while`),
            // whichever pass printed the comments before it (the body's or the split above)
            comments_start: f.comments().position_after_character(body.span().end, b'w'),
            head_end: node_end,
        };
        let content = format_with(|f| {
            write!(f, ["while", space(), "(", condition, ")"]);
        });
        write!(f, FormatContentWithSemicolon::new(&content, rparen_end, node_end));
    }
}

/// The rightmost expression inside a statement head's parentheses
/// (if/while/do-while test, with object),
/// printed without its generic trailing pass so the head's `)` bounds its comments.
/// Comments past the `)` are left pending for the statement body's leading pass.
pub struct FormatParenHeadExpression<'a, 'b> {
    pub expression: &'b AstNode<'b, 'a, Expression<'a>>,
    /// Start of the statement's body;
    /// the last `)` before it is the head's closing paren,
    /// and it bounds the lexical scan (see `Comments::end_including_source_parens`).
    pub body_start: u32,
}

impl<'a> Format<'a, JsFormatContext<'a>> for FormatParenHeadExpression<'a, '_> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        let expression_end = self.expression.span().end;
        let comments = f.comments();
        let has_comment_behind = comments.has_comment_in_range(expression_end, self.body_start);
        write!(f, FormatNodeWithoutTrailingComments(self.expression));
        // Comments before the head's closing paren print inside the parens,
        // also from between a parenthesized expression's re-printed `)` and it
        // (`if ((0, 0) /* c */) {}` keeps the comment inside);
        // comments after it lead the body instead.
        if !has_comment_behind {
            return;
        }

        let rparen_end = f.comments().end_including_source_parens(expression_end, self.body_start);
        // `comments_before` returns a prefix of the unprinted comments,
        // as the printed-count cursor requires;
        // the range check above fences out stale pre-`expression_end` entries.
        let comments = f.context().comments().comments_before(rparen_end);
        if !comments.is_empty() {
            // A grouped head (if/while/do-while/with) flushes a pending line comment at its own break.
            // From an ungrouped head (for-in/for-of) it goes behind the `)`.
            write!(f, FormatTrailingComments::Comments(comments));
        }
    }
}

/// A statement head's condition between its `(` `)` (if / while / do-while test, `with` object).
///
/// A negated logical expression (`!(a || b)`, `!!(a || b)`, not `!!!`) hugs the head's parens:
/// it breaks only inside its own parens, keeping the same inner indent as without the `!`.
///
/// ```js
/// if (!(
///   a ||
///   b
/// )) {}
/// ```
///
/// Anything else breaks in the head's own group (`if (` + break),
/// also a negated one with a comment of its own outside its parens (before it, or before the head's `)`):
/// that group's break is what keeps such a comment on its side of the head's parens.
///
/// A `switch` discriminant and a `for` test never hug (as Prettier), so they do not use this.
struct FormatHeadCondition<'a, 'b> {
    expression: &'b AstNode<'b, 'a, Expression<'a>>,
    /// Start of the gap holding the condition's leading comments (from the head's keyword)
    comments_start: u32,
    /// The head's `)` is the last one before it: the body's start, or a do-while's end
    /// (see `FormatParenHeadExpression::body_start`)
    head_end: u32,
}

impl<'a> Format<'a, JsFormatContext<'a>> for FormatHeadCondition<'a, '_> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        // A cast keeps its parens, so a cast operand is not the `!`'s direct argument
        let is_negated_logical = match self.expression.as_ref() {
            Expression::UnaryExpression(unary) if unary.operator.is_not() => {
                let argument = match &unary.argument {
                    Expression::UnaryExpression(inner)
                        if inner.operator.is_not() && !is_cast_target(inner.span, f) =>
                    {
                        &inner.argument
                    }
                    argument => argument,
                };
                matches!(argument, Expression::LogicalExpression(_))
                    && !is_cast_target(argument.span(), f)
            }
            _ => false,
        };
        let span = self.expression.span();
        let comments = f.comments();
        let hugs = is_negated_logical
            && !comments.has_any_comment_in_range(self.comments_start, span.start)
            && !comments.has_any_comment_in_range(
                span.end,
                comments.end_including_source_parens(span.end, self.head_end),
            );
        let content =
            FormatParenHeadExpression { expression: self.expression, body_start: self.head_end };
        if hugs {
            write!(f, content);
        } else {
            write!(f, group(&soft_block_indent(&content)));
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, WhileStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let body = self.body();
        let test = self.test();
        write!(
            f,
            group(&format_args!(
                "while",
                space(),
                "(",
                FormatHeadCondition {
                    expression: &test,
                    comments_start: self.span().start,
                    head_end: body.span().start,
                },
                ")",
                FormatStatementBody::new(&body)
            ))
        );
    }
}

/// A for-head `;`-terminated slot (init/test):
/// the node (if any) with its trailing comments bounded at the slot's closing `;`,
/// the `;` itself, and the `;`'s end-of-line trail
/// (`for (a; // c`: this very shape's re-parse must keep the comment on the slot's line,
/// not lead the next slot's node).
/// Returns the scan cursor advanced past the `;`
/// (the next slot's anchor when that slot has no node).
///
/// The update slot is different:
/// its closing token is the head's `)`, which a parenthesized update's own `)` would false-match.
/// It bounds its comments with `end_including_source_parens` instead, which resolves the right `)`.
///
/// With a node in the next slot (`leads_next`), an own-line comment before the `;` leads that node, as in Prettier.
fn write_for_head_slot<'a, T>(
    node: Option<&T>,
    cursor: u32,
    leads_next: bool,
    f: &mut JsFormatter<'_, 'a>,
) -> u32
where
    T: Format<'a, JsFormatContext<'a>> + GetSpan,
{
    let anchor = node.map_or(cursor, |node| node.span().end);
    // `for /* c */ (; a;)`: nothing here takes the comment before the `(`, so the next slot leads with all of them
    let is_next_slot_first = node.is_none()
        && f.comments()
            .unprinted_comments()
            .first()
            .is_some_and(|comment| comment.span.end < cursor);
    if is_next_slot_first {
        write!(f, ";");
        return f.comments().position_after_character(anchor, b';');
    }
    if leads_next && let Some(node) = node {
        let comments = f.comments().comments_before_character(anchor, b';');
        if comments.iter().any(Comment::preceded_by_newline) {
            write!(f, FormatNodeWithoutTrailingComments(node));
            // Re-queried after the node printed its own
            let comments = f.context().comments().comments_before_character(anchor, b';');
            let kept_len = comments.iter().take_while(|c| !c.preceded_by_newline()).count();
            write!(f, [FormatTrailingComments::Comments(&comments[..kept_len]), ";"]);
            return f.comments().position_after_character(anchor, b';');
        }
    }
    // Discarded flush obligation:
    // a riding line comment's `expand_parent` breaks the head group,
    // so a real break already follows this slot's `;`
    let _line_comment_riding = if let Some(node) = node {
        write_node_with_trailing_comments_before(node, b';', f)
    } else {
        write_trailing_comments_before(anchor, b';', f)
    };
    write!(f, ";");
    let cursor = f.comments().position_after_character(anchor, b';');
    let end_of_line = f.context().comments().end_of_line_comments_after(cursor);
    FormatTrailingComments::Comments(end_of_line).fmt(f);
    cursor
}

/// A slot of a for-head with only block comments, all of them pending when it prints.
/// Those of an empty slot trail the last expression in front of it, or lead the first one behind it
/// when there is none, as Prettier attaches them: `for (a; b; /* c */)` -> `for (a; b /* c */;)`.
fn write_for_head_slot_with_block_comments<'a, T>(
    node: Option<&T>,
    next_start: Option<u32>,
    body_start: u32,
    f: &mut JsFormatter<'_, 'a>,
) where
    T: Format<'a, JsFormatContext<'a>> + GetSpan,
{
    let Some(node) = node else { return };
    FormatNodeWithoutTrailingComments(node).fmt(f);
    let comments = f.context().comments();
    let comments = if let Some(next_start) = next_start {
        comments.split_at_token_before(next_start).0
    } else {
        let end = comments.end_including_source_parens(node.span().end, body_start);
        comments.comments_before(end)
    };
    FormatTrailingComments::Comments(comments).fmt(f);
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ForStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let init = self.init();
        let test = self.test();
        let update = self.update();
        let body = self.body();
        // `for (;;)` prints without the slot separator spaces
        let is_headless = init.is_none() && test.is_none() && update.is_none();

        if is_headless {
            write!(
                f,
                group(&format_args!("for", space(), "(;;)", FormatStatementBody::new(&body)))
            );
            return;
        }

        let format_head = format_once(|f| {
            // Comments keep their side of the head's `;`s and its `)` (comments after the `)` lead the body);
            // each slot owns the comments before its closing token, with or without a node to anchor on.
            // Lexical scans: each gap holds only trivia and `;`.
            let body_start = body.span().start;
            let comments = f.comments().comments_before(body_start);
            let has_empty_slot = init.is_none() || test.is_none() || update.is_none();
            if !comments.is_empty()
                && has_empty_slot
                && comments.iter().all(|comment| {
                    comment.is_block() && !f.comments().is_suppression_comment(comment)
                })
            {
                let update_start = update.as_ref().map(|update| update.span().start);
                let test_start = test.as_ref().map(|test| test.span().start);
                let behind_init = test_start.or(update_start);
                write_for_head_slot_with_block_comments(init.as_ref(), behind_init, body_start, f);
                write!(f, [";", soft_line_break_or_space()]);
                write_for_head_slot_with_block_comments(test.as_ref(), update_start, body_start, f);
                write!(f, [";", update.is_some().then_some(soft_line_break_or_space())]);
                write_for_head_slot_with_block_comments(update.as_ref(), None, body_start, f);
            } else if !comments.is_empty() {
                let mut cursor = f.comments().position_after_character(self.span().start, b'(');
                cursor = write_for_head_slot(init.as_ref(), cursor, test.is_some(), f);
                if !is_headless {
                    write!(f, soft_line_break_or_space());
                }
                cursor = write_for_head_slot(test.as_ref(), cursor, update.is_some(), f);
                if update.is_some() {
                    write!(f, soft_line_break_or_space());
                }
                if let Some(update) = update {
                    write!(f, FormatNodeWithoutTrailingComments(&update));
                    let (end, body_start) = (update.span().end, body.span().start);
                    if f.comments().has_comment_in_range(end, body_start) {
                        let paren_end = f.comments().end_including_source_parens(end, body_start);
                        let comments = f.context().comments().comments_before(paren_end);
                        // An own-line comment leads the body, as if it stood behind the `)`
                        let kept_len =
                            comments.iter().take_while(|c| !c.preceded_by_newline()).count();
                        write!(f, FormatTrailingComments::Comments(&comments[..kept_len]));
                    }
                } else {
                    // Discarded flush obligation:
                    // a riding line comment flushes at the expanded head's closing break,
                    // still before the `)`.
                    let _line_comment_riding = write_trailing_comments_before(cursor, b')', f);
                }
            } else {
                // No comment can need placing; skip the lexical scans
                write!(f, [init, ";"]);
                if !is_headless {
                    write!(f, soft_line_break_or_space());
                }
                write!(f, [test, ";"]);
                if update.is_some() {
                    write!(f, soft_line_break_or_space());
                }
                write!(f, update);
            }
        });
        write!(
            f,
            group(&format_args!(
                "for",
                space(),
                "(",
                group(&soft_block_indent(&format_head)),
                ")",
                FormatStatementBody::new(&body)
            ))
        );
    }
}

/// `(left of right)` or `(left in right)` and the body.
///
/// The comments before the keyword trail the left side, those behind it lead the right side.
/// Behind the right side only block comments on its line stay in front of the `)`:
/// a sole line comment on that line leads the first statement of a block, the others lead the body.
///
/// ```js
/// for (const a // c
///   of b) {
/// }
/// for (const a of b)
/// // c
/// {
/// }
/// ```
fn write_for_each<'a>(
    left: &AstNode<'_, 'a, ForStatementLeft<'a>>,
    keyword: &'static str,
    right: &AstNode<'_, 'a, Expression<'a>>,
    body: &AstNode<'_, 'a, Statement<'a>>,
    f: &mut JsFormatter<'_, 'a>,
) {
    write!(f, "(");
    let left_end = left.span().end;
    let right_span = right.span();
    if f.comments().has_comment_in_range(left_end, right_span.start) {
        let keyword_end = f.comments().position_after_character(left_end, keyword.as_bytes()[0]);
        // In the parentheses of a type cast, it is for what is in them
        let suppression_start = f
            .comments()
            .comments_before_closing_paren(left_end)
            .and_then(<[Comment]>::last)
            .map_or(left_end, |comment| comment.span.end);
        let behind_left = f.comments().comments_in_range(suppression_start, keyword_end);
        let in_parentheses = f.comments().comments_in_range(left_end, suppression_start);
        if f.comments().has_suppression_in(behind_left) {
            format_suppressed_content(left, left.span(), f);
        } else if f.comments().has_suppression_in(in_parentheses) {
            format_content_without_comments_after(left, suppression_start, f);
        } else {
            write!(f, FormatNodeWithoutTrailingComments(left));
        }
        let comments = f.context().comments().comments_before(keyword_end);
        // A type cast leads the right side
        let left_len =
            comments.iter().take_while(|comment| !f.comments().has_type_cast_tag(comment)).count();
        let comments = &comments[..left_len];
        write!(f, FormatTrailingComments::Comments(comments));
        if comments.iter().any(is_own_line_or_end_of_line_comment) {
            write!(f, align(2, &line_suffix_boundary()));
        }
    } else {
        write!(f, left);
    }
    // NOTE: The head is deliberately not grouped, unlike if/while/with:
    // Prettier never breaks a for-in/for-of head at its parens,
    // and a plain `group` would expand on multiline content (arrow bodies, array literals),
    // breaking the hugged layout.
    write!(f, [space(), keyword, space(), FormatNodeWithoutTrailingComments(right)]);
    let body_start = body.span().start;
    if f.comments().has_comment_in_range(right_span.end, body_start) {
        let paren_end = f.comments().end_including_source_parens(right_span.end, body_start);
        let comments = f.context().comments().comments_before(paren_end);
        let kept_len = comments
            .iter()
            .position(|comment| comment.is_line() || comment.preceded_by_newline())
            .unwrap_or(comments.len());
        let (kept, leading_body) = comments.split_at(kept_len);
        write!(f, FormatTrailingComments::Comments(kept));
        if let Statement::BlockStatement(_) = body.as_ref()
            && matches!(leading_body, [comment] if !comment.preceded_by_newline())
            && let AstNodeKind::BlockStatement(block) = body.as_kind()
        {
            write!(f, [line_suffix_boundary(), ")", space()]);
            write_block_with_first_comments(&block, f);
            return;
        }
    }
    write!(f, [line_suffix_boundary(), ")", FormatStatementBody::new(body)]);
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ForInStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let content =
            format_with(|f| write_for_each(&self.left(), "in", &self.right(), &self.body(), f));
        write!(f, group(&format_args!("for", space(), content)));
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ForOfStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let is_await = self.r#await();
        let content =
            format_with(|f| write_for_each(&self.left(), "of", &self.right(), &self.body(), f));
        write!(
            f,
            group(&format_args!(
                "for",
                is_await.then_some(format_args!(space(), "await")),
                space(),
                content
            ))
        );
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, IfStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let test = self.test();
        let consequent = self.consequent();
        let alternate = self.alternate();

        let format_consequent = format_with(|f| {
            let body = FormatStatementBody::new(&consequent);
            // The consequent's trailing pass would claim a comment past the `else` keyword;
            // leave everything after it for the split below.
            // A trailing suppression comment must stay visible to the consequent's own gate
            // (`write_suppressed_statement`).
            if alternate.is_some()
                && !f.comments().has_trailing_suppression_comment(consequent.span().end)
            {
                format_content_without_comments_after(&body, consequent.span().end, f);
            } else {
                body.fmt(f);
            }
        });
        write!(
            f,
            group(&format_args!(
                "if",
                space(),
                "(",
                FormatHeadCondition {
                    expression: &test,
                    comments_start: self.span().start,
                    head_end: consequent.span().start,
                },
                ")",
                format_consequent,
            ))
        );
        if let Some(alternate) = alternate {
            // Lexical scan for the keyword's first byte: the gap holds only trivia and `else`.
            let comments = f
                .context()
                .comments()
                .pending_comments_before_character(consequent.span().end, b'e');
            if write_comments_between_blocks(comments, f) {
                if matches!(consequent.as_ref(), Statement::BlockStatement(_))
                    && !comments.last().is_some_and(Comment::followed_by_newline)
                {
                    write!(f, space());
                } else {
                    write!(f, hard_line_break());
                }
            }

            // `else` + `// c` on its own line + `if (b) {}`: the comment indents the `if` like any other clause
            let has_indenting_comment =
                f.comments().comments_before(alternate.span().start).first().is_some_and(
                    |comment| comment.preceded_by_newline() || comment.is_multiline_block(),
                );
            let stays_on_line =
                matches!(alternate.as_ref(), Statement::IfStatement(_)) && !has_indenting_comment;
            write!(
                f,
                [
                    "else",
                    line_suffix_boundary(),
                    group(&FormatStatementBody::new(&alternate).with_forced_space(stays_on_line))
                ]
            );
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ContinueStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if let Some(label) = self.label() {
            let content = format_with(|f| write!(f, ["continue", space(), label]));
            write!(f, FormatContentWithSemicolon::new(&content, label.span().end, self.span().end));
        } else {
            write!(f, ["continue", OptionalSemicolon]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, BreakStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if let Some(label) = self.label() {
            let content = format_with(|f| write!(f, ["break", space(), label]));
            write!(f, FormatContentWithSemicolon::new(&content, label.span().end, self.span().end));
        } else {
            write!(f, ["break", OptionalSemicolon]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, WithStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let body = self.body();
        let object = self.object();
        write!(
            f,
            group(&format_args!(
                "with",
                space(),
                "(",
                FormatHeadCondition {
                    expression: &object,
                    comments_start: self.span().start,
                    head_end: body.span().start,
                },
                ")",
                FormatStatementBody::new(&body)
            ))
        );
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, LabeledStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let label = self.label();
        let body = self.body();
        let comments = f.context().comments().comments_before(body.span().start);
        if !comments.is_empty()
            && comments.iter().all(|comment| {
                is_own_line_or_end_of_line_comment(comment)
                    && !f.comments().is_suppression_comment(comment)
                    && !f.comments().is_type_cast_comment(comment)
            })
        {
            write!(f, FormatLeadingComments::Comments(comments));
        }
        write_node_with_terminator(&label, ":", f);
        if matches!(body.as_ref(), Statement::EmptyStatement(_)) {
            write!(f, FormatStatementBody::new(&body));
        } else {
            // Not `FormatStatementBody`:
            // a labeled non-block body stays on the label's line instead of soft-indenting.
            write_head_body_separator_moving_into_body(body.span().start, |_| false, f);
            write!(f, body);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, DebuggerStatement> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["debugger", OptionalSemicolon]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, BindingPattern<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        Format::fmt(self, f);
        if let AstNodes::VariableDeclarator(declarator) = self.parent() {
            write!(f, declarator.definite.then_some("!"));
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, FormalParameterRest<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let content = format_with(|f| {
            write!(f, [self.rest(), FormatTypeAnnotation(self.type_annotation())]);
        });
        // Decorators are laid out as on `FormalParameter`, an undecorated rest parameter stays ungrouped
        let decorators = self.decorators();
        if decorators.is_empty() {
            write!(f, [content]);
        } else {
            write!(f, [group(&decorators), group(&content)]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, AssignmentPattern<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if is_default_ignored(self.left.span(), self.right.span(), f) {
            write!(f, FormatSuppressedNode(self.span));
            return;
        }
        let left = self.left().memoized();
        // Format `left` early before writing leading comments, so that comments
        // inside `left` are not treated as leading comments of `= right`
        left.inspect(f);
        let comments = f.context().comments().own_line_comments_before(self.right.span().start);
        write!(
            f,
            [
                FormatLeadingComments::Comments(comments),
                group(&left),
                space(),
                "=",
                space(),
                self.right()
            ]
        );
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ObjectPattern<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        ObjectPatternLike::ObjectPattern(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, BindingProperty<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_comments_leading_property(self.span, self.key.span(), self.value.span(), f);
        AssignmentLike::BindingProperty(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, BindingRestElement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["...", self.argument()]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, V8IntrinsicExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["%", self.name(), self.arguments()]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, BooleanLiteral> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, if self.value() { "true" } else { "false" });
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, NullLiteral> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "null");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, NumericLiteral<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let source_text = f.source_text().text_for(self);
        // JS keeps one trailing decimal zero (`x.00000` -> `x.0`); see `format_trimmed_number`.
        let keep_one_trailing_decimal_zero = true;

        // Check if this numeric literal is a property key (not a value) that should be quoted
        // when quoteProps is "consistent" and another property requires quotes.
        // We need to check that this literal's span matches the key's span, not just that the parent is a property.
        // Computed keys like `[1]` are expressions, so they are never quoted.
        let (key_span, computed) = match self.parent() {
            AstNodes::ObjectProperty(prop) => (prop.key.span(), prop.key.is_computed()),
            AstNodes::ObjectMethodProperty(prop) => (prop.key.span(), prop.key.is_computed()),
            AstNodes::BindingProperty(prop) => (prop.key.span(), prop.key.is_computed()),
            AstNodes::AssignmentTargetPropertyProperty(prop) => {
                (prop.name.span(), prop.name.is_computed())
            }
            AstNodes::TSPropertySignature(prop) => (prop.key.span(), prop.key.is_computed()),
            AstNodes::TSMethodSignature(prop) => (prop.key.span(), prop.key.is_computed()),
            AstNodes::MethodDefinition(prop) => (prop.key.span(), prop.key.is_computed()),
            AstNodes::PropertyDefinition(prop) => (prop.key.span(), prop.key.is_computed()),
            AstNodes::AccessorProperty(prop) => (prop.key.span(), prop.key.is_computed()),
            _ => (Span::default(), true),
        };
        let is_property_key = !computed && key_span == self.span();

        if is_property_key && f.context().is_quote_needed() {
            // Get the formatted number text
            let formatted = format_trimmed_number(source_text, keep_one_trailing_decimal_zero);

            // For TypeScript, quoting numbers is not safe (it changes the type),
            // so we skip this logic for TypeScript files.
            let should_quote =
                !f.context().source_type().is_typescript() && is_number_key(&formatted);

            if should_quote {
                let quote_str = f.context().string_quote_style().as_str();
                write!(f, [quote_str, text(f.allocator().alloc_str(&formatted)), quote_str]);
                return;
            }
        }

        format_number_token(source_text, keep_one_trailing_decimal_zero).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, StringLiteral<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        // Check if we're in a Tailwind context via stack (O(1) lookup)
        // This handles nested string literals inside JSXAttribute/CallExpression values
        if let Some(ctx) = tailwind_context_for_class_list(self, f) {
            // We're inside a Tailwind context - sort this string literal as Tailwind classes
            write_tailwind_string_literal(self, ctx, f);
        } else {
            // Not in Tailwind context - use normal string literal formatting
            FormatLiteralStringToken::of_literal(self, f).fmt(f);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, BigIntLiteral<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        // Already-lowercase bigints (the common case, e.g. `123n`) stay `Cow::Borrowed`, so the
        // arena copy is avoided; only an uppercase literal (e.g. `0xFFn`) is copied.
        let lowered = self.raw().unwrap().as_str().cow_to_ascii_lowercase();
        write!(f, text(arena_cow_str(&lowered, f)));
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, RegExpLiteral<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let raw = self.raw().unwrap().as_str();

        let Some((pattern, flags)) = raw.rsplit_once('/') else {
            return write!(f, text(raw));
        };

        // Regex flags are ASCII and limited to at most 8 unique: d, g, i, m, s, u, v, y
        debug_assert!(flags.len() <= 8 && flags.is_ascii());
        let mut flags_buf = [0u8; 8];
        let len = flags.len();
        flags_buf[..len].copy_from_slice(flags.as_bytes());
        flags_buf[..len].sort_unstable();
        let flags = str::from_utf8(&flags_buf[..len]).unwrap();
        let s = f.allocator().alloc_concat_strs_array([pattern, "/", flags]);
        write!(f, text(s));
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSEnumDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if self.declare() {
            write!(f, ["declare", space()]);
        }
        if self.r#const() {
            write!(f, ["const", space()]);
        }
        let body = self.body();
        write!(f, ["enum", space(), FormatNodeWithoutTrailingComments(&self.id())]);
        write_body_with_members(body.span(), &format_with(|f| body.write(f)), f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSEnumBody<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let body_start = self.span().start;
        let first_member_start = self.members().first().map(|member| member.span().start);
        let first_comments =
            format_with(|f| write_body_first_comments(body_start, first_member_start, f));
        write!(f, "{");
        if self.members().is_empty() && !has_body_first_comments(body_start, f) {
            write!(f, format_dangling_comments(self.span()).with_soft_block_indent());
        } else if self.members().is_empty() {
            let dangling = format_dangling_comments(self.span());
            write!(f, block_indent(&format_args!(first_comments, dangling)));
        } else {
            write!(f, block_indent(&format_args!(first_comments, self.members())));
        }
        write!(f, "}");
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for AstNode<'_, 'a, ArenaVec<'a, TSEnumMember<'a>>> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        if f.options().quote_properties.is_consistent() {
            let quote_needed = self
                .as_ref()
                .iter()
                .any(|member| should_preserve_quote_for_enum_member(&member.id, f));
            f.context_mut().push_quote_needed(quote_needed);
        }

        let trailing_separator = FormatTrailingCommas::ES5.trailing_separator(f.options());
        f.join_nodes_with_soft_line().entries_with_trailing_separator(
            self.iter(),
            ",",
            trailing_separator,
        );

        if f.options().quote_properties.is_consistent() {
            f.context_mut().pop_quote_needed();
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSEnumMember<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let id = self.id();
        let is_computed = matches!(id.as_ref(), TSEnumMemberName::ComputedTemplateString(_));

        if is_computed {
            write!(f, "[");
        }

        // Enum member names behave like object property keys for `quoteProps`;
        // intercept them here (like `ImportAttribute`) so the generic `StringLiteral` writer stays context-free.
        if let (
            // NOTE: `ComputedString` (`['baz']`, rejected by TSC but parsed by Oxc) is included
            TSEnumMemberName::String(_) | TSEnumMemberName::ComputedString(_),
            AstNodeKind::StringLiteral(string),
        ) = (id.as_ref(), id.as_kind())
        {
            let format = FormatLiteralStringToken::new(
                f.source_text().text_for(&string),
                /* jsx */ false,
                StringLiteralParentKind::Member,
            )
            .clean_text(f);

            string.format_leading_comments(f);
            write!(f, format);
            string.format_trailing_comments(f);
        } else {
            write!(f, [id]);
        }

        if is_computed {
            write!(f, "]");
        }

        if let Some(init) = self.initializer() {
            write!(f, [space(), "=", space(), init]);
        }
    }
}

/// The `?` of a member, behind the block comments up to `end`: `f? /* c */: T` -> `f /* c */?: T`.
pub fn write_optional_marker(end: u32, f: &mut JsFormatter<'_, '_>) {
    write_comments_behind_member_name(end, f);
    write!(f, "?");
}

/// The block comments between the name of a member and `end`, on the line of the name: `f /* c */: T`.
fn write_comments_behind_member_name(end: u32, f: &mut JsFormatter<'_, '_>) {
    let comments = f.context().comments().comments_before(end);
    if comments.iter().all(|comment| {
        comment.is_block() && !comment.preceded_by_newline() && !comment.followed_by_newline()
    }) {
        FormatTrailingComments::Comments(comments).fmt(f);
    }
}

/// The type of a variable, a parameter or a member, with a space in front of a comment before its `:`.
pub struct FormatTypeAnnotation<'b, 'a>(pub Option<AstNode<'b, 'a, TSTypeAnnotation<'a>>>);

impl<'a> Format<'a, JsFormatContext<'a>> for FormatTypeAnnotation<'_, 'a> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        if let Some(annotation) = &self.0 {
            let is_behind_comment = f.comments().has_comment_before(annotation.span.start);
            write!(f, [maybe_space(is_behind_comment), annotation]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSTypeAnnotation<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        match self.parent() {
            AstNodes::TSFunctionType(_) | AstNodes::TSConstructorType(_) => {
                write!(f, ["=>", space(), self.type_annotation()]);
            }
            AstNodes::TSTypePredicate(_) => {
                write!(f, [self.type_annotation()]);
            }
            _ => {
                // Line comment after the `:` drops the type to column 0 (`let v: // c` + `Foo`, Prettier too);
                // a break + indent as after `=` would keep it under the name.
                // See AGENTS.md "Known issues".
                let type_annotation = self.type_annotation();
                if f.comments().has_comment_in_range(self.span.start, type_annotation.span().start)
                {
                    // A group of its own, or an enclosing break (a member list's) puts a block comment after `:`
                    // on its own line: `a: /** c */ B` stays on one line when it fits
                    write!(f, [":", space(), group(&type_annotation)]);
                } else {
                    write!(f, [":", space(), type_annotation]);
                }
            }
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSLiteralType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        self.literal().fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSConditionalType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if is_type_suppressed_across_lines(&self.check_type, self.extends_type.span().start, f) {
            FormatSuppressedNode(self.span).fmt(f);
            return;
        }
        ConditionalLike::TSConditionalType(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSParenthesizedType<'a>> {
    fn write(&self, _f: &mut JsFormatter<'_, 'a>) {
        unreachable!("No `TSParenthesizedType` as we disabled `preserve_parens` in the parser")
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSTypeOperator<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, [self.operator().to_str(), space(), self.type_annotation()]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSArrayType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let element_type = self.element_type();
        let is_parenthesized_union = union_operand(&self.element_type).is_some();
        let before_bracket = FormatBeforeSameLineToken {
            node: &element_type,
            node_end: sole_member(&self.element_type).span().end,
            next_start: self.span.end - 1,
            keeps_comments_in_parentheses: is_parenthesized_union,
        };
        let element_end = before_bracket.node_end;
        if is_type_suppressed_across_lines(&self.element_type, before_bracket.next_start, f) {
            FormatSuppressedNode(self.span).fmt(f);
            return;
        }
        let (before, behind) = f.comments().split_at_token_before(self.span.end - 1);
        let moves_behind = !is_parenthesized_union
            && before.iter().all(|comment| comment.span.end <= element_end)
            && behind
                .first()
                .is_some_and(|comment| comment.is_line() || comment.preceded_by_newline());
        if !moves_behind && before_bracket.hidden_comments_start(f).is_some() {
            write!(f, before_bracket);
            let comments = f.context().comments().comments_before(self.span.end);
            let line_break =
                comments.last().is_some_and(Comment::is_line).then_some(hard_line_break());
            let comments =
                FormatDanglingComments::Comments { comments, indent: DanglingIndentMode::None };
            write!(f, ["[", comments, line_break, "]"]);
        } else if is_parenthesized_union {
            write!(f, [element_type, "[]"]);
        } else {
            write!(f, FormatNodeWithoutTrailingComments(&element_type));
            let comments = f.context().comments().comments_before(self.span.end);
            write!(f, [FormatTrailingComments::Comments(comments), "[]"]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSIndexedAccessType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let object_type = FormatBeforeSameLineToken {
            node: &self.object_type(),
            node_end: sole_member(&self.object_type).span().end,
            next_start: self.index_type.span().start,
            keeps_comments_in_parentheses: union_operand(&self.object_type).is_some(),
        };
        if is_type_suppressed_across_lines(&self.object_type, object_type.next_start, f) {
            FormatSuppressedNode(self.span).fmt(f);
            return;
        }
        if !object_type.leaves_line_comments_to(&self.index_type, f)
            && let Some(run_start) = object_type.line_comment_run_start(f)
        {
            let index_type = self.index_type();
            write_type_behind_line_comments(&object_type, run_start, &"[", &index_type, f);
            write!(f, [hard_line_break(), "]"]);
        } else {
            write!(f, [object_type, "[", self.index_type(), "]"]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSNamedTupleMember<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if let Some(ty) = self.element_type.as_ts_type()
            && matches!(sole_member(ty), TSType::JSDocNullableType(_))
        {
            f.context_mut().refuse_unknown_type(ty.span());
        }
        let element_type = self.element_type();
        let label = self.label();
        format_before_directive(&label, label.span().end, element_type.span().start, f);
        if self.optional() {
            write!(f, "?");
        }
        write!(f, [":", space(), element_type]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSOptionalType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if is_type_suppressed_across_lines(&self.type_annotation, self.span.end - 1, f) {
            FormatSuppressedNode(self.span).fmt(f);
            return;
        }
        write!(f, [self.type_annotation(), "?"]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSRestType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["...", self.type_annotation()]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSAnyKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "any");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSStringKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "string");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSBooleanKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "boolean");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSNumberKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "number");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSNeverKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "never");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSIntrinsicKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "intrinsic");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSUnknownKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "unknown");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSNullKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "null");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSUndefinedKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "undefined");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSVoidKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "void");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSSymbolKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "symbol");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSThisType> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "this");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSObjectKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "object");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSBigIntKeyword> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "bigint");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSTypeReference<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let wrap = is_leftmost_intrinsic_in_type_alias(self);
        write!(
            f,
            [wrap.then_some("("), self.type_name(), self.type_arguments(), wrap.then_some(")")]
        );
    }
}

/// The parser treats a leading `intrinsic` identifier in a type alias annotation
/// as `TSIntrinsicKeyword` (e.g. `type t = intrinsic`).
/// Source like `type t = (intrinsic);` loses its parens (`preserve_parens: false`),
/// so without re-emitting them the output re-parses as `TSIntrinsicKeyword`.
/// (or fails to parse when followed by `|`/`&`)
///
/// See: <https://github.com/oxc-project/oxc/issues/20205>
fn is_leftmost_intrinsic_in_type_alias(reference: &AstNode<'_, '_, TSTypeReference<'_>>) -> bool {
    let TSTypeName::IdentifierReference(ident) = &reference.type_name else {
        return false;
    };
    if ident.name != "intrinsic" || reference.type_arguments.is_some() {
        return false;
    }
    let span_start = reference.span().start;
    let mut parent = reference.parent();
    loop {
        match parent {
            AstNodes::TSTypeAliasDeclaration(_) => return true,
            AstNodes::TSUnionType(union) => {
                if union.types.first().is_none_or(|t| t.span().start != span_start) {
                    return false;
                }
                parent = union.parent();
            }
            AstNodes::TSIntersectionType(intersection) => {
                if intersection.types.first().is_none_or(|t| t.span().start != span_start) {
                    return false;
                }
                parent = intersection.parent();
            }
            AstNodes::TSConditionalType(cond) => {
                if cond.check_type().span().start != span_start {
                    return false;
                }
                parent = cond.parent();
            }
            AstNodes::TSArrayType(array) => {
                parent = array.parent();
            }
            _ => return false,
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSQualifiedName<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let right = self.right();
        write!(f, self.left());
        let comments = f.context().comments().comments_before(right.span().start);
        if comments.iter().any(Comment::is_multiline_block) {
            write!(f, FormatLeadingComments::Comments(comments));
        }
        write!(f, [".", right]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSTypeParameterDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        FormatTSTypeParameters::new(self, FormatTSTypeParametersOptions::default()).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSTypeAliasDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let content = AssignmentLike::TSTypeAliasDeclaration(self);
        let mut declaration = FormatContentWithSemicolon::new(
            &content,
            self.type_annotation.span().end,
            self.span.end,
        );
        if !matches!(self.parent(), AstNodes::ExportDeclaration(_)) {
            declaration = declaration.keeping_block_comments();
        }
        write!(f, declaration);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSInterfaceDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let id = self.id();
        let type_parameters = self.type_parameters();
        let extends = self.extends();
        let body = self.body();

        // Determines whether to use group mode for formatting the `extends` clause.
        // 1. If there are multiple `extends`, we always use group mode.
        // 2. If there is a single `extends` that is a member expression without type arguments, we use group mode.
        // 3. If there are comments that print between the `id` and the `extends`, we use group mode.
        let group_mode = extends.len() > 1
            || extends.as_ref().first().is_some_and(|first| {
                (first.type_name.is_qualified_name() && first.type_arguments.is_none()) || {
                    let prev_span = type_parameters.as_ref().map_or(id.span(), GetSpan::span);
                    let trailing = f
                        .comments()
                        .comments_trailing_name_before_heritage(first.span().start, false);
                    trailing.iter().any(|comment| comment.span.end > prev_span.end)
                }
            });

        let format_id = format_with(|f| {
            // The id's trailing pass would cross `extends`; `format_extends` splits there
            if type_parameters.is_none() {
                FormatNodeWithoutTrailingComments(&id).fmt(f);
            } else {
                write!(f, [id]);
            }

            if let Some(type_parameters) = type_parameters {
                let type_parameters_group = Some(f.group_id("type_parameters"));
                write!(
                    f,
                    FormatTSTypeParameters::new(
                        &type_parameters,
                        FormatTSTypeParametersOptions {
                            group_id: type_parameters_group,
                            is_type_or_interface_decl: true
                        }
                    )
                );
            }
        });

        let format_extends = format_with(|f| {
            let Some(first_extend) = extends.as_ref().first() else {
                return;
            };

            let first_start = first_extend.span().start;
            let comments = f.context().comments();
            let trailing = comments.comments_trailing_name_before_heritage(first_start, false);
            write!(f, FormatTrailingComments::Comments(trailing));
            let own_line_block =
                class::has_own_line_block(f.context().comments().comments_before(first_start));

            if extends.len() > 1 {
                write!(
                    f,
                    [
                        soft_line_break_or_space(),
                        "extends",
                        group(&soft_line_indent_or_space(&extends))
                    ]
                );
            } else {
                let format_extends = format_with(|f| {
                    write!(f, "extends");
                    if own_line_block {
                        write!(f, hard_line_break());
                    } else {
                        write!(f, space());
                    }
                    write!(f, extends);
                });
                if group_mode {
                    write!(f, [soft_line_break_or_space(), group(&format_extends)]);
                } else {
                    write!(f, [space(), format_extends]);
                }
            }
        });

        let content = format_with(|f| {
            if self.declare() {
                write!(f, ["declare", space()]);
            }

            write!(f, ["interface", space()]);

            if extends.is_empty() {
                write!(f, [format_id, format_extends]);
            } else if group_mode {
                let indented = format_with(|f| write!(f, [format_id, indent(&format_extends)]));
                let heritage_id = f.group_id("heritageGroup");
                write!(f, [group(&indented).with_group_id(Some(heritage_id)), space()]);
            } else {
                write!(f, [&format_args!(format_id, format_extends)]);
            }

            write_body_with_members(body.span(), &format_with(|f| body.write(f)), f);
        });

        write!(f, group(&content));
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSInterfaceBody<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "{");

        let body_start = self.span.start;
        let first_member_start = self.body.first().map(|member| member.span().start);
        let first_comments =
            format_with(|f| write_body_first_comments(body_start, first_member_start, f));
        if self.body.is_empty() && !has_body_first_comments(body_start, f) {
            write!(f, format_dangling_comments(self.span).with_block_indent());
        } else if self.body.is_empty() {
            let dangling = format_dangling_comments(self.span);
            write!(f, block_indent(&format_args!(first_comments, dangling)));
        } else {
            write!(f, block_indent(&format_args!(first_comments, self.body())));
        }

        write!(f, "}");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSPropertySignature<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if self.readonly() {
            write!(f, ["readonly", space()]);
        }
        let key = self.key();
        if self.type_annotation.is_some()
            && !self.key.is_computed()
            && !f.comments().has_trailing_suppression_comment(key.span().end)
        {
            let content = format_with(|f| {
                format_property_key(&key, f);
            });
            format_content_without_comments_after(&content, key.span().end, f);
        } else {
            let content = format_with(|f| format_property_key(&key, f));
            let next_start =
                self.type_annotation.as_ref().map_or(key.span().end, |it| it.span.start);
            format_before_directive(&content, key.span().end, next_start, f);
        }
        if let Some(type_annotation) = &self.type_annotation {
            // The key and the type are the nodes around these comments, the annotation is not one of them
            let comments = f.context().comments().get_trailing_comments(
                self.span,
                self.key.span(),
                type_annotation.type_annotation.span().start,
            );
            // Behind the colon a block comment leads the type.
            // So does every comment at the end of the line when the type is a union or an intersection.
            let is_compound = matches!(
                type_annotation.type_annotation,
                TSType::TSUnionType(_) | TSType::TSIntersectionType(_)
            );
            // An ignored type prints what is behind its colon as it is
            let is_suppressed =
                f.comments().has_trailing_suppression_comment(type_annotation.span.end);
            let directive = f.comments().next_line_directive_before(
                self.key.span().end,
                type_annotation.type_annotation.span().start,
            );
            let count = comments
                .iter()
                .take_while(|comment| {
                    !(directive == Some(comment.span.start)
                        || is_compound && comment.followed_by_newline()
                        || (is_suppressed || comment.is_block())
                            && comment.span.start > type_annotation.span.start)
                })
                .count();
            write!(f, FormatTrailingComments::Comments(&comments[..count]));
        }
        if self.optional() {
            write!(f, "?");
        }
        if let Some(type_annotation) = self.type_annotation()
            && f.comments()
                .next_line_directive_before(self.key.span().end, type_annotation.span.start)
                .is_none()
            && (f.comments().has_comment_before(type_annotation.span.start)
                || f.comments().has_trailing_suppression_comment(type_annotation.span.end))
        {
            // Those left lead the union or the intersection, the one behind ignores only the type
            type_annotation.write(f);
            type_annotation.format_trailing_comments(f);
        } else {
            write!(f, FormatTypeAnnotation(self.type_annotation()));
        }
    }
}

struct FormatTSSignature<'a, 'b> {
    signature: &'b AstNode<'b, 'a, TSSignature<'a>>,
    next_signature: Option<AstNode<'b, 'a, TSSignature<'a>>>,
}

impl GetSpan for FormatTSSignature<'_, '_> {
    fn span(&self) -> Span {
        self.signature.span()
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for FormatTSSignature<'a, '_> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        // A suppressed member prints whole: its `;`/`,` is a separator, not a terminator
        if f.comments().is_span_suppressed(self.signature.span()) {
            // Without a separator the next member needs a line of its own
            if self.next_signature.is_some()
                && !f.source_text().text_for(&self.span()).ends_with([';', ','])
            {
                write!(f, expand_parent());
            }
            return write!(f, [self.signature]);
        }

        write!(f, [FormatNodeWithoutTrailingComments(self.signature)]);

        if f.options().flow_types {
            let in_literal = matches!(self.signature.parent(), AstNodes::TSTypeLiteral(_));
            let separator = if in_literal { "," } else { ";" };
            if self.next_signature.is_some() {
                write!(f, [token(separator)]);
            } else if !in_literal || !f.options().trailing_commas.is_none() {
                write!(f, [if_group_breaks(&token(separator))]);
            }
            return format_trailing_comments(
                self.signature.parent().span(),
                self.signature.span(),
                self.signature.following_span_start(),
            )
            .fmt(f);
        }

        let untyped = match self.signature.as_ref() {
            TSSignature::TSPropertySignature(property) if property.type_annotation.is_none() => {
                Some(property)
            }
            _ => None,
        };
        let precedes_call_signature = self.next_signature.is_some_and(|next| {
            matches!(next.as_ref(), TSSignature::TSCallSignatureDeclaration(_))
        });
        let as_needed = matches!(f.options().semicolons, Semicolons::AsNeeded);
        let joins_next_line = as_needed
            && untyped.is_some_and(|property| {
                is_keyword_property_key(&property.key) || precedes_call_signature
            });
        let computed_joins_next_line =
            joins_next_line && untyped.is_some_and(|property| property.key.is_computed());

        if self.next_signature.is_none() {
            if !as_needed {
                write!(f, [if_group_breaks(&token(";"))]);
            }
        } else if as_needed && !computed_joins_next_line {
            write!(f, [if_group_fits_on_line(&token(";"))]);
        } else {
            write!(f, [token(";")]);
        }

        format_trailing_comments(
            self.signature.parent().span(),
            self.signature.span(),
            self.signature.following_span_start(),
        )
        .fmt(f);

        if joins_next_line && !computed_joins_next_line {
            write!(f, [if_group_breaks(&token(";"))]);
        }
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for AstNode<'_, 'a, ArenaVec<'a, TSSignature<'a>>> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        if f.options().quote_properties.is_consistent() {
            let quote_needed = self.as_ref().iter().any(|signature| {
                match signature {
                    TSSignature::TSPropertySignature(property) => {
                        should_preserve_quote(&property.key, f)
                    }
                    TSSignature::TSMethodSignature(method) => {
                        // A quoted `new` method keeps its quotes, so it forces quoting the sibling members as well
                        is_quoted_new_method_signature(method)
                            || should_preserve_quote(&method.key, f)
                    }
                    _ => false,
                }
            });
            f.context_mut().push_quote_needed(quote_needed);
        }

        let mut joiner = f.join_nodes_with_soft_line();

        let mut iter = self.iter().peekable();
        while let Some(signature) = iter.next() {
            let end = signature.span().end;
            let end = match signature.as_ref() {
                TSSignature::TSCallSignatureDeclaration(_)
                | TSSignature::TSConstructSignatureDeclaration(_) => {
                    signature_end(end, joiner.fmt())
                }
                TSSignature::TSMethodSignature(method) if method.return_type.is_none() => {
                    signature_end(end, joiner.fmt())
                }
                _ => end,
            };
            joiner.entry_with_content_end(
                end,
                end,
                &FormatTSSignature { signature: &signature, next_signature: iter.peek().copied() },
            );
        }

        if f.options().quote_properties.is_consistent() {
            f.context_mut().pop_quote_needed();
        }
    }
}

impl<'a> Format<'a, JsFormatContext<'a>>
    for AstNode<'_, 'a, ArenaVec<'a, TSInterfaceHeritage<'a>>>
{
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        let last_index = self.len().saturating_sub(1);
        let mut joiner = f.join_with(soft_line_break_or_space());

        for (i, heritage) in FormatSeparatedIter::new(self.into_iter(), ",")
            .with_trailing_separator(TrailingSeparator::Disallowed)
            .enumerate()
        {
            if i == last_index {
                // The trailing comments of the last heritage should be printed inside the interface declaration
                joiner.entry(&FormatNodeWithoutTrailingComments(&heritage));
            } else {
                joiner.entry(&heritage);
            }
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSInterfaceHeritage<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_heritage_name(&self.type_name(), f);
        write!(f, self.type_arguments());
    }
}

pub fn write_heritage_name<'a>(
    name: &AstNode<'_, 'a, TSTypeName<'a>>,
    f: &mut JsFormatter<'_, 'a>,
) {
    if let AstNodeKind::TSQualifiedName(qualified) = name.as_kind() {
        write_heritage_lookup(&qualified, true, f);
    } else {
        write!(f, name);
    }
}

fn write_heritage_lookup<'a>(
    qualified: &AstNode<'_, 'a, TSQualifiedName<'a>>,
    outermost: bool,
    f: &mut JsFormatter<'_, 'a>,
) {
    let left = qualified.left();
    let left_is_identifier = matches!(left.as_ref(), TSTypeName::IdentifierReference(_));
    if let AstNodeKind::TSQualifiedName(inner) = left.as_kind() {
        inner.format_leading_comments(f);
        write_heritage_lookup(&inner, false, f);
        inner.format_trailing_comments(f);
    } else {
        write!(f, left);
    }
    let right = qualified.right();
    if outermost && left_is_identifier {
        write!(f, [".", right]);
    } else {
        write!(f, group(&indent(&format_args!(soft_line_break(), ".", right))));
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSTypePredicate<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let asserts = self.asserts().then_some("asserts ");
        let Some(type_annotation) = self.type_annotation() else {
            write!(f, [asserts, self.parameter_name()]);
            return;
        };
        let next_start = type_annotation.span().start;
        let name_end = self.parameter_name.span().end;
        if !self.asserts() && is_suppressed_across_lines(name_end, next_start, f) {
            FormatSuppressedNode(self.span).fmt(f);
            return;
        }
        let parameter_name = FormatBeforeSameLineToken {
            node: &self.parameter_name(),
            node_end: if self.asserts() { next_start } else { name_end },
            next_start,
            keeps_comments_in_parentheses: false,
        };
        write!(f, asserts);
        if let Some(run_start) = parameter_name.line_comment_run_start(f) {
            write_type_behind_line_comments(
                &parameter_name,
                run_start,
                &" is",
                &type_annotation,
                f,
            );
        } else {
            write!(f, [parameter_name, space(), "is", space(), type_annotation]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSExternalModuleDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if self.declare() {
            write!(f, ["declare", space()]);
        }

        write!(f, ["module", space()]);
        let id = self.id();
        let attributes = self.attributes();
        if let Some(attributes) = &attributes {
            write_with_clause_keyword(&id, attributes, f);
        }
        if let Some(body) = self.body() {
            if let Some(attributes) = &attributes {
                write!(f, FormatNodeWithoutTrailingComments(attributes));
            } else {
                write!(f, FormatNodeWithoutTrailingComments(&id));
            }
            write_body_with_members(body.span(), &format_with(|f| body.write(f)), f);
        } else if let Some(attributes) = attributes {
            write!(f, [attributes, OptionalSemicolon]);
        } else {
            write!(f, [id, OptionalSemicolon]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSNamespaceDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if self.declare() {
            write!(f, ["declare", space()]);
        }

        write!(f, [self.kind().as_str(), space()]);

        let mut id = self.id();
        let mut body = self.body();
        loop {
            match body.as_kind() {
                AstNodeKind::TSNamespaceDeclaration(namespace) => {
                    write!(f, [id, "."]);
                    // In the arena, as it is the parent of the next `id` and `body`
                    let namespace = namespace.in_arena(f.allocator());
                    id = namespace.id();
                    body = namespace.body();
                }
                AstNodeKind::TSModuleBlock(block) => {
                    write!(f, FormatNodeWithoutTrailingComments(&id));
                    write_body_with_members(block.span(), &format_with(|f| block.write(f)), f);
                    break;
                }
                _ => {
                    unreachable!()
                }
            }
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSGlobalDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if self.declare {
            write!(f, ["declare", space()]);
        }
        let comments_before_global = f.context().comments().comments_before(self.global_span.start);
        write!(f, FormatLeadingComments::Comments(comments_before_global));
        let body = self.body();
        write!(f, "global");
        write_body_with_members(body.span(), &format_with(|f| body.write(f)), f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSModuleBlock<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let directives = self.directives();
        let body = self.body();
        let span = self.span();

        write!(f, "{");
        let first_statement_start = directives
            .first()
            .map(|directive| directive.span().start)
            .or_else(|| body.first().map(|statement| statement.span().start));
        let first_comments =
            format_with(|f| write_body_first_comments(span.start, first_statement_start, f));
        if is_empty_block(&self.body)
            && directives.is_empty()
            && !has_body_first_comments(span.start, f)
        {
            write!(f, [format_dangling_comments(span).with_block_indent()]);
        } else if is_empty_block(&self.body) && directives.is_empty() {
            let dangling = format_dangling_comments(span);
            write!(f, [block_indent(&format_args!(first_comments, dangling))]);
        } else {
            // Use `FormatStatementsWithImports` formatter (instead of generic `AstNode<Vec<Statement>>` impl)
            // so imports inside ambient modules (`declare module "foo" { ... }`) are sorted when sorting is enabled
            write!(
                f,
                [block_indent(&format_args!(
                    first_comments,
                    directives,
                    FormatStatementsWithImports(&body)
                ))]
            );
        }
        write!(f, "}");
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSTypeLiteral<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        ObjectLike::TSTypeLiteral(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSInferType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["infer ", self.type_parameter()]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSTypeQuery<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["typeof ", self.expr_name(), self.type_arguments()]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSImportType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["import("]);

        let source = self.source();
        let options = self.options();
        let arguments_end =
            options.as_ref().map_or(source.span().end, |options| options.span().end);
        let comments = f.comments();
        let qualifier = self.qualifier();
        // A comment in front of the qualifier's `.` trails the last argument, as in Prettier,
        // and so does one behind it that ends its line, except for a line comment of its own line
        let trailing_end = qualifier.as_ref().map_or_else(
            || comments.position_after_character(arguments_end, b')'),
            |qualifier| {
                let dot = comments.position_after_character(arguments_end, b'.');
                comments
                    .comments_in_range(dot, qualifier.span().start)
                    .iter()
                    .rfind(|comment| {
                        comment.followed_by_newline()
                            && !(comment.is_line() && comment.preceded_by_newline())
                    })
                    .map_or(dot, |comment| comment.span.end)
            },
        );
        let trailing = comments.comments_in_range(arguments_end, trailing_end);
        let breaks = trailing.iter().any(|comment| {
            comment.is_line() || qualifier.is_none() && comment.preceded_by_newline()
        });
        let has_comment = breaks
            || options.as_ref().map_or_else(
                || comments.has_comment_before(source.span().start),
                |options| {
                    let leading = comments.comments_before(options.span().start);
                    leading.iter().any(Comment::followed_by_newline)
                },
            );
        let format_source = format_with(|f| write!(f, source)).memoized();
        let format_options = format_with(|f| {
            if let Some(options) = &options {
                write!(f, FormatNodeWithoutTrailingComments(options));
            }
        })
        .memoized();
        let format_inner = format_with(|f| {
            if options.is_some() {
                write!(f, [format_source, ",", soft_line_break_or_space(), format_options]);
            } else {
                write!(f, FormatNodeWithoutTrailingComments(&source));
            }
            let comments = f.context().comments().comments_before(trailing_end);
            if breaks {
                write!(f, FormatTrailingComments::Comments(comments));
            } else {
                for comment in comments {
                    write!(f, [space(), FormatCommentBeforeContent::new(comment)]);
                }
            }
        })
        .memoized();

        if has_comment {
            write!(f, group(&soft_block_indent(&format_inner)));
        } else if options.is_some() {
            // Like the last argument of a call, the options break before the parentheses do
            let hugged = format_with(|f| {
                let options = group(&format_options).should_expand(true);
                write!(f, [format_source, ",", space(), options]);
            });
            let expanded = format_with(|f| {
                write!(f, group(&soft_block_indent(&format_inner)).should_expand(true));
            });
            if trailing.is_empty() {
                write!(f, [best_fitting!(format_inner, hugged, expanded)]);
            } else {
                write!(f, [best_fitting!(format_inner, expanded)]);
            }
        } else {
            write!(f, format_inner);
        }

        write!(f, ")");
        if let Some(qualified_name) = &qualifier {
            write!(f, [".", qualified_name]);
        }
        write!(f, self.type_arguments());
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSImportTypeQualifiedName<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, [self.left(), ".", self.right()]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSTypeAssertion<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let break_after_cast = !matches!(
            self.expression,
            Expression::ArrayExpression(_) | Expression::ObjectExpression(_)
        );

        let format_cast = format_with(|f| {
            write!(f, ["<", group(&soft_block_indent(&self.type_annotation())), ">",]);
        });

        if break_after_cast {
            let format_cast = format_cast.memoized();
            let format_expression = format_with(|f| {
                let expression = self.expression();
                if matches!(expression.as_ref(), Expression::ArrowFunctionExpression(_))
                    && !f.comments().has_comment_in_range(expression.span().end, self.span.end)
                {
                    write!(f, group(&expression));
                } else {
                    write!(f, expression);
                }
            })
            .memoized();

            write!(
                f,
                [best_fitting![
                    format_args!(format_cast, format_expression),
                    format_args!(
                        format_cast,
                        group(&format_args!(
                            token("("),
                            block_indent(&format_expression),
                            token(")")
                        ))
                    ),
                    format_args!(format_cast, format_expression)
                ]]
            );
        } else {
            write!(f, [format_cast, self.expression()]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSNonNullExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, [self.expression(), "!"]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSInstantiationExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, [self.expression(), self.type_arguments()]);
    }
}

fn takes_more_than_flow_would(nullable: &JSDocNullableType<'_>, f: &JsFormatter<'_, '_>) -> bool {
    let has_operands = match sole_member(&nullable.type_annotation) {
        TSType::TSUnionType(union) => union.types.len() > 1,
        TSType::TSIntersectionType(intersection) => intersection.types.len() > 1,
        TSType::TSConditionalType(_) => true,
        _ => false,
    };
    let before = Span::new(nullable.span.start, nullable.type_annotation.span().start);
    has_operands && !f.source_text().text_for(&before).contains('(')
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, JSDocNullableType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if f.options().flow_types && takes_more_than_flow_would(self, f) {
            f.context_mut().refuse_loose_nullable(self.span);
        }
        if self.postfix() {
            if self.needs_parentheses(f) && reads_as_optional_parameter(&self.type_annotation) {
                write!(f, ["(", self.type_annotation(), ")?"]);
            } else {
                write!(f, [self.type_annotation(), "?"]);
            }
        } else if f.options().flow_types && matches!(self.type_annotation, TSType::TSArrayType(_)) {
            write!(f, ["?(", self.type_annotation(), ")"]);
        } else {
            write!(f, ["?", self.type_annotation()]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, JSDocNonNullableType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if self.postfix() {
            write!(f, [self.type_annotation(), "!"]);
            return;
        }
        let takes_no_exclamation_mark = match sole_member(&self.type_annotation) {
            TSType::TSArrayType(_) | TSType::TSIndexedAccessType(_) => true,
            TSType::JSDocNonNullableType(operand) => operand.postfix,
            _ => false,
        };
        if takes_no_exclamation_mark {
            write!(f, ["!(", self.type_annotation(), ")"]);
        } else {
            write!(f, ["!", self.type_annotation()]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, JSDocUnknownType> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        f.context_mut().refuse_unknown_type(self.span);
        write!(f, "?");
    }
}
