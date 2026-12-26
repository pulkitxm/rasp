use oxc_allocator::ArenaVec;
use oxc_ast::ast::*;
use oxc_span::GetSpan;

use crate::{
    FormatTrailingCommas,
    ast_nodes::{AstNode, AstNodeKind, AstNodes},
    format_args,
    formatter::{
        JsFormatter,
        prelude::*,
        separated::FormatSeparatedIter,
        trivia::{
            DanglingIndentMode, FormatDanglingComments, FormatLeadingComments,
            FormatTrailingComments,
        },
    },
    print::{
        function::function_content_end,
        host_exports,
        import_declaration::{
            format_source_with_clause_and_semicolon, write_comments_leading_specifier,
            write_specifiers,
        },
        semicolon::{
            FormatContentWithSemicolon, OptionalSemicolon,
            semicolon_terminated_expression_content_end,
        },
    },
    utils::{
        decorators_before_export_start,
        format_node_without_trailing_comments::format_content_without_comments_after,
    },
    write,
};

use super::FormatWrite;

pub fn export_default_needs_wrapping_parens(expression: &Expression<'_>) -> bool {
    // It has parentheses of its own
    if matches!(expression, Expression::SequenceExpression(_)) {
        return false;
    }
    let mut current = expression;
    let mut depth = 0;
    let mut parent_is_postfix = false;
    loop {
        if parent_is_postfix
            && matches!(
                current,
                Expression::BinaryExpression(_)
                    | Expression::LogicalExpression(_)
                    | Expression::ConditionalExpression(_)
                    | Expression::SequenceExpression(_)
                    | Expression::TSAsExpression(_)
                    | Expression::TSSatisfiesExpression(_)
            )
        {
            return false;
        }
        parent_is_postfix = matches!(
            current,
            Expression::CallExpression(_)
                | Expression::TaggedTemplateExpression(_)
                | Expression::StaticMemberExpression(_)
                | Expression::ComputedMemberExpression(_)
                | Expression::PrivateFieldExpression(_)
                | Expression::ChainExpression(_)
        );
        let next = match current {
            Expression::FunctionExpression(_) | Expression::ClassExpression(_) => {
                return depth > 0;
            }
            Expression::CallExpression(call) => {
                if matches!(
                    call.callee.without_parentheses(),
                    Expression::FunctionExpression(_) | Expression::ClassExpression(_)
                ) {
                    return false;
                }
                &call.callee
            }
            Expression::TaggedTemplateExpression(tagged) => {
                if matches!(
                    tagged.tag.without_parentheses(),
                    Expression::FunctionExpression(_) | Expression::ClassExpression(_)
                ) {
                    return false;
                }
                &tagged.tag
            }
            Expression::StaticMemberExpression(member) => &member.object,
            Expression::ComputedMemberExpression(member) => &member.object,
            Expression::PrivateFieldExpression(member) => &member.object,
            Expression::BinaryExpression(binary) => &binary.left,
            Expression::LogicalExpression(logical) => &logical.left,
            Expression::ConditionalExpression(conditional) => &conditional.test,
            Expression::SequenceExpression(sequence) => &sequence.expressions[0],
            Expression::TSAsExpression(cast) => &cast.expression,
            Expression::TSSatisfiesExpression(cast) => &cast.expression,
            Expression::TSNonNullExpression(non_null) => &non_null.expression,
            Expression::ParenthesizedExpression(paren) => &paren.expression,
            Expression::ChainExpression(chain) => match &chain.expression {
                ChainElement::CallExpression(call) => &call.callee,
                ChainElement::StaticMemberExpression(member) => &member.object,
                ChainElement::ComputedMemberExpression(member) => &member.object,
                ChainElement::PrivateFieldExpression(member) => &member.object,
                ChainElement::TSNonNullExpression(_) => return false,
            },
            _ => return false,
        };
        current = next;
        depth += 1;
    }
}

fn format_export_keyword_with_class_decorators<'a>(
    span: Span,
    keyword: &'static str,
    declaration: &AstNodeKind<'_, 'a>,
    f: &mut JsFormatter<'_, 'a>,
) {
    // `@decorator export class Cls {}`
    //            ^ print leading comments here
    let format_leading_comments = format_with(|f| {
        // This IS the statement's leading pass (the generated one is skipped for the decorator interleaving),
        // so deferred comments need the node bound.
        let comments = f.context().comments().comments_before(span.start);
        FormatLeadingComments::CommentsOfNode(comments, span.start).fmt(f);
    });

    if let AstNodeKind::Class(class) = declaration
        && !class.decorators.is_empty()
        && !class.is_expression()
    {
        // `@decorator export class Cls {}`
        // decorators are placed before the export keyword
        if decorators_before_export_start(&class.decorators, span).is_some() {
            write!(
                f,
                [class.decorators(), hard_line_break(), format_leading_comments, keyword, space()]
            );
        } else {
            // `export @decorator class Cls {}`
            // decorators are placed after the export keyword
            write!(
                f,
                [
                    format_leading_comments,
                    keyword,
                    hard_line_break(),
                    class.decorators(),
                    hard_line_break()
                ]
            );
        }
    } else {
        write!(f, [format_leading_comments, keyword, space()]);
    }
}

/// Formats the `kind { specifiers }` part of
/// - `export { ... }`
/// - and `export { ... } from "..."`
///
/// including the comments around the braces.
fn format_export_specifiers_block<'a>(
    span: Span,
    export_kind: ImportOrExportKind,
    specifiers: &AstNode<'_, 'a, ArenaVec<'a, ExportSpecifier<'a>>>,
    source_start: Option<u32>,
    f: &mut JsFormatter<'_, 'a>,
) {
    let needs_space = f.options().bracket_spacing.value();
    if specifiers.is_empty() {
        // `export { /* c */ };` -> `export /* c */ {};`, and with a source they lead that
        if source_start.is_none() {
            let comments = f.context().comments().comments_before_character(span.start, b'}');
            if !comments.is_empty() {
                write!(
                    f,
                    [
                        FormatDanglingComments::Comments {
                            comments,
                            indent: DanglingIndentMode::None
                        },
                        comments.iter().any(Comment::is_line).then_some(hard_line_break()),
                        " "
                    ]
                );
            }
        }
        write!(f, [export_kind, "{"]);
    } else if specifiers.len() == 1
        && f.comments().keeps_single_specifier_on_line(span.start, specifiers[0].span, source_start)
    {
        let space = maybe_space(needs_space).memoized();
        write!(f, [export_kind, "{", space, specifiers.first(), space]);
    } else {
        write!(
            f,
            [export_kind, "{", group(&soft_block_indent_with_maybe_space(specifiers, needs_space))]
        );
    }
    write!(f, "}");
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ExportDefaultDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let declaration = self.declaration();
        let write_keyword = |f: &mut JsFormatter<'_, 'a>| {
            format_export_keyword_with_class_decorators(
                self.span,
                "export default",
                &declaration.as_kind(),
                f,
            );
        };
        if let Some(expression) = declaration.as_ref().as_expression() {
            let write_expression = |f: &mut JsFormatter<'_, 'a>| {
                write_keyword(f);
                if export_default_needs_wrapping_parens(expression) {
                    write!(f, ["(", declaration, ")", OptionalSemicolon]);
                    return;
                }
                let content_end = semicolon_terminated_expression_content_end(
                    f,
                    expression,
                    declaration.span().end,
                    self.span.end,
                    false,
                );
                write!(
                    f,
                    FormatContentWithSemicolon::new(&declaration, content_end, self.span.end)
                );
            };
            host_exports::write(self.span, self.parent(), write_expression, f);
        } else if let ExportDefaultDeclarationKind::FunctionDeclaration(function) =
            &self.declaration
            && let Some(end) = function_content_end(function, f)
            && !f.comments().is_suppressed(function.span.start)
            && !f.comments().has_trailing_suppression_comment(end)
        {
            write_keyword(f);
            format_content_without_comments_after(&declaration, end, f);
        } else {
            write_keyword(f);
            write!(f, declaration);
        }

        self.format_trailing_comments(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ExportAllDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let prefix = format_with(|f| {
            write!(f, ["export", space(), self.export_kind(), "*", space()]);
            if let Some(name) = &self.exported() {
                write!(f, ["as", space(), name, space()]);
            }
            write!(f, ["from", space()]);
        });
        format_source_with_clause_and_semicolon(
            &prefix,
            &self.source(),
            self.with_clause(),
            self.span.end,
            f,
        );
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ExportDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let write_declaration = |f: &mut JsFormatter<'_, 'a>| {
            let declaration = self.declaration();
            format_export_keyword_with_class_decorators(
                self.span,
                "export",
                &declaration.as_kind(),
                f,
            );
            // `export declare function f(): a /* c */;`: the comment goes behind the semicolon
            let end = match &self.declaration {
                Declaration::FunctionDeclaration(function) => function_content_end(function, f),
                Declaration::TSImportEqualsDeclaration(import) => {
                    Some(import.module_reference.span().end)
                }
                _ => None,
            };
            // No semicolon here: the declaration prints its own,
            // together with its trailing comments
            match end {
                Some(end)
                    if !f.comments().is_suppressed(self.declaration.span().start)
                        && !f.comments().has_trailing_suppression_comment(end) =>
                {
                    format_content_without_comments_after(&declaration, end, f);
                }
                _ => write!(f, declaration),
            }
        };
        // The compiler that cuts an export has no place for its decorators
        if matches!(&self.declaration, Declaration::ClassDeclaration(class) if !class.decorators.is_empty())
        {
            write_declaration(f);
        } else {
            host_exports::write(self.span, self.parent(), write_declaration, f);
        }
        self.format_trailing_comments(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ExportNamedDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        self.format_leading_comments(f);
        write!(f, ["export", space()]);
        format_export_specifiers_block(self.span, self.export_kind(), &self.specifiers(), None, f);
        write!(f, OptionalSemicolon);
        self.format_trailing_comments(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ExportFromDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let write_from = |f: &mut JsFormatter<'_, 'a>| {
            self.format_leading_comments(f);
            write!(f, ["export", space()]);
            format_export_specifiers_block(
                self.span,
                self.export_kind(),
                &self.specifiers(),
                Some(self.source.span.start),
                f,
            );

            format_source_with_clause_and_semicolon(
                &format_args!(space(), "from", space()),
                &self.source(),
                self.with_clause(),
                self.span.end,
                f,
            );
        };
        host_exports::write(self.span, self.parent(), write_from, f);
        self.format_trailing_comments(f);
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for AstNode<'_, 'a, ArenaVec<'a, ExportSpecifier<'a>>> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        let trailing_separator = FormatTrailingCommas::ES5.trailing_separator(f.options());
        let specifiers =
            FormatSeparatedIter::new(self.iter(), ",").with_trailing_separator(trailing_separator);
        write_specifiers(specifiers, f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ExportSpecifier<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_comments_leading_specifier(self.exported.span().end, f);
        write!(f, [self.export_kind()]);
        if self.local.span() == self.exported.span() {
            write!(f, self.exported());
        } else {
            write!(f, [self.local(), space(), "as", space(), self.exported()]);
        }
        self.write_comments_behind_last(f);
    }
}

impl<'a> AstNode<'_, 'a, ExportSpecifier<'a>> {
    pub fn write_comments_behind_last(&self, f: &mut JsFormatter<'_, 'a>) {
        let comments = self.comments_behind_last(f);
        write!(f, FormatTrailingComments::Comments(comments));
    }

    pub fn comments_behind_last(&self, f: &JsFormatter<'_, 'a>) -> &'a [Comment] {
        if let AstNodes::ExportFromDeclaration(declaration) = self.parent()
            && declaration.specifiers.last().is_some_and(|last| last.span == self.span)
        {
            let source_start = declaration.source.span.start;
            f.context().comments().comments_behind_last_specifier(self.span.end, source_start)
        } else {
            &[]
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSExportAssignment<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["export = ", self.expression(), OptionalSemicolon]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSNamespaceExportDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["export as namespace ", self.id(), OptionalSemicolon]);
    }
}
