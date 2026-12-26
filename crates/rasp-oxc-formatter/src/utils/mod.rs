pub mod array;
pub mod assignment_like;
pub mod call_expression;
pub mod called_function;
pub mod conditional;
pub mod experimental_conditional;
pub mod expression;
pub mod format_node_without_trailing_comments;
pub mod jsx;
pub mod member_chain;
pub mod object;
pub mod statement_body;
pub mod string;
pub mod suppressed;
pub mod tailwindcss;
pub mod type_arguments;
pub mod typecast;
pub mod typescript;

use oxc_ast::Comment;
use oxc_ast::ast::{
    CallExpression, ClassElement, Declaration, Decorator, ExportDeclaration,
    ExportDefaultDeclaration, ExportDefaultDeclarationKind, PropertyKey, Statement,
};
use oxc_span::{GetSpan, Span};

use crate::{
    ast_nodes::{AstNode, AstNodes},
    formatter::{JsFormatter, JsFormatterExt as _},
};

/// Statements the formatter drops from statement lists: they produce no output,
/// so following-span computation and emptiness checks must treat them as absent.
pub fn is_dropped_statement(stmt: &Statement<'_>) -> bool {
    matches!(stmt, Statement::EmptyStatement(_))
}

/// Span of an export statement extended over class decorators placed before the `export` keyword
/// (`@dec export class C {}`), which the parser leaves outside the export node's span.
pub fn export_declaration_span(export: &ExportDeclaration<'_>) -> Span {
    if let Declaration::ClassDeclaration(class) = &export.declaration {
        span_with_decorators_before_export(&class.decorators, export.span)
    } else {
        export.span
    }
}

/// A statement's span as the statement lists and the suppression check see it:
/// extended over pre-`export` class decorators (see [`export_declaration_span`]).
pub fn statement_span(stmt: &Statement<'_>) -> Span {
    match stmt {
        Statement::ExportDeclaration(export) => export_declaration_span(export),
        Statement::ExportDefaultDeclaration(export) => export_default_declaration_span(export),
        _ => stmt.span(),
    }
}

/// Where a statement ends, and where its content ends before a `;` on another line or behind a comment.
/// Prettier's `locEnd` leaves out the `;` of these statements, but not the one of a type alias.
pub fn statement_ends(stmt: &Statement<'_>, f: &JsFormatter<'_, '_>) -> (u32, u32) {
    let end = stmt.span().end;
    if matches!(stmt, Statement::TSTypeAliasDeclaration(_)) {
        // A comment on a line of its own before the `;` prints behind the type alias
        let content_end = content_end(end, f);
        let has_own_line_comment = f
            .comments()
            .comments_in_range(content_end, end)
            .iter()
            .any(Comment::preceded_by_newline);
        let end = if has_own_line_comment { content_end } else { end };
        return (end, end);
    }
    if let Statement::FunctionDeclaration(function) = stmt
        && function.body.is_none()
        && function.return_type.is_none()
    {
        let end = signature_end(end, f);
        return (end, end);
    }
    if matches!(
        stmt,
        Statement::TSImportEqualsDeclaration(_)
            | Statement::TSExportAssignment(_)
            | Statement::TSNamespaceExportDeclaration(_)
            | Statement::FunctionDeclaration(_)
            | Statement::TSExternalModuleDeclaration(_)
    ) || matches!(stmt, Statement::ExportDeclaration(export)
        if matches!(export.declaration, Declaration::TSExternalModuleDeclaration(_)))
        || ends_in_empty_statement(stmt)
    {
        return (end, end);
    }
    (end, content_end(end, f))
}

/// Is the innermost body of the statement a lone `;`, which is a node of its own and not the end of the statement?
fn ends_in_empty_statement(mut stmt: &Statement<'_>) -> bool {
    loop {
        stmt = match stmt {
            Statement::EmptyStatement(_) => return true,
            Statement::IfStatement(stmt) => stmt.alternate.as_ref().unwrap_or(&stmt.consequent),
            Statement::ForStatement(stmt) => &stmt.body,
            Statement::ForInStatement(stmt) => &stmt.body,
            Statement::ForOfStatement(stmt) => &stmt.body,
            Statement::WhileStatement(stmt) => &stmt.body,
            Statement::WithStatement(stmt) => &stmt.body,
            Statement::LabeledStatement(stmt) => &stmt.body,
            _ => return false,
        }
    }
}

/// [`statement_ends`] for the members of a class.
pub fn class_element_ends(element: &ClassElement<'_>, f: &JsFormatter<'_, '_>) -> (u32, u32) {
    let end = element.span().end;
    match element {
        ClassElement::PropertyDefinition(_) | ClassElement::AccessorProperty(_) => {
            (end, content_end(end, f))
        }
        ClassElement::MethodDefinition(_) => {
            let end = signature_end(end, f);
            (end, end)
        }
        _ => (end, end),
    }
}

/// [`statement_ends`] for a method of a class or an interface, a call signature, a construct signature
/// or a function without a body:
/// with a comment on its own line in front of the `;` it ends before that comment.
pub fn signature_end(end: u32, f: &JsFormatter<'_, '_>) -> u32 {
    let content_end = content_end(end, f);
    let has_own_line_comment =
        f.comments().comments_in_range(content_end, end).iter().any(Comment::preceded_by_newline);
    if has_own_line_comment { content_end } else { end }
}

fn content_end(end: u32, f: &JsFormatter<'_, '_>) -> u32 {
    let source_text = f.source_text();
    let mut content_end = match source_text.bytes_range(0, end) {
        [.., byte, b';'] if byte.is_ascii_whitespace() || *byte == b'/' => end - 1,
        _ => return end,
    };
    loop {
        #[expect(clippy::cast_possible_truncation)]
        let trimmed = source_text.slice_range(0, content_end).trim_end().len() as u32;
        content_end = match f.comments().all_comments_before(trimmed).last() {
            Some(comment) if comment.span.end == trimmed => comment.span.start,
            _ => return trimmed,
        };
    }
}

/// See [`export_declaration_span`].
pub fn export_default_declaration_span(export: &ExportDefaultDeclaration<'_>) -> Span {
    if let ExportDefaultDeclarationKind::ClassDeclaration(class) = &export.declaration {
        span_with_decorators_before_export(&class.decorators, export.span)
    } else {
        export.span
    }
}

/// First-decorator start when the decorators precede the `export` keyword;
/// `None` for `export @dec class C {}` (decorators inside the export span).
pub fn decorators_before_export_start(decorators: &[Decorator<'_>], span: Span) -> Option<u32> {
    decorators.first().map(|decorator| decorator.span.start).filter(|start| *start < span.start)
}

fn span_with_decorators_before_export(decorators: &[Decorator<'_>], span: Span) -> Span {
    decorators_before_export_start(decorators, span)
        .map_or(span, |start| Span::new(start, span.end))
}

/// Tests if the property key is an identifier named `static`, `get` or `set`,
/// which would parse as a modifier or accessor of the following member
/// if the separating semicolon were omitted, e.g. `get` + `<T>(): T` -> `get <T>(): T`.
/// Computed keys are never `StaticIdentifier`, so they need no extra check.
///
/// Used by the class and interface member no-semi rules, like Prettier's `isKeywordProperty`.
pub fn is_keyword_property_key(key: &PropertyKey<'_>) -> bool {
    matches!(key, PropertyKey::StaticIdentifier(ident) if matches!(ident.name.as_str(), "static" | "get" | "set"))
}

/// Tests if expression is a long curried call
///
/// ```javascript
/// `connect(a, b, c)(d)`
/// ```
pub fn is_long_curried_call(call: &AstNode<'_, '_, CallExpression<'_>>) -> bool {
    if let AstNodes::CallExpression(parent_call) = call.parent()
        && parent_call.is_callee_span(call.span)
    {
        return call.arguments().len() > parent_call.arguments().len()
            && !parent_call.arguments().is_empty();
    }

    false
}
