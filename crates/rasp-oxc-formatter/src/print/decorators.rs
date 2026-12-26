use oxc_allocator::ArenaVec;
use oxc_ast::ast::*;
use oxc_span::GetSpan;

use crate::{
    Format,
    ast_nodes::{AstNode, AstNodes},
    format_args,
    formatter::prelude::*,
    write,
};

use super::FormatWrite;

impl<'a> Format<'a, JsFormatContext<'a>> for AstNode<'_, 'a, ArenaVec<'a, Decorator<'a>>> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        if self.is_empty() {
            return;
        }

        // Check parent to determine formatting context
        match self.parent() {
            AstNodes::PropertyDefinition(_)
            | AstNodes::MethodDefinition(_)
            | AstNodes::AccessorProperty(_) => {
                return write!(
                    f,
                    [group(&format_args!(
                        format_with(|f| {
                            f.join_nodes_with_soft_line().entries(self.iter());
                        }),
                        soft_line_break_or_space()
                    ))
                    .should_expand(should_expand_decorators(self, f))]
                );
            }
            // Parameter decorators
            AstNodes::FormalParameter(_) | AstNodes::FormalParameterRest(_) => {
                write!(f, should_expand_decorators(self, f).then_some(expand_parent()));
            }
            AstNodes::ExportDeclaration(_) | AstNodes::ExportDefaultDeclaration(_) => {
                write!(f, [hard_line_break()]);
            }
            _ => {
                write!(f, [expand_parent()]);
            }
        }

        f.join_with(&soft_line_break_or_space()).entries(self.iter());

        write!(f, [soft_line_break_or_space()]);
    }
}

fn is_identifier_or_non_computed_member_only(callee: &Expression) -> bool {
    let mut expr = callee;
    loop {
        match expr {
            Expression::Identifier(_) => return true,
            Expression::StaticMemberExpression(static_member) => {
                expr = &static_member.object;
            }
            Expression::PrivateFieldExpression(private_field) => {
                expr = &private_field.object;
            }
            _ => break,
        }
    }

    false
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, Decorator<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["@"]);

        // Determine if parentheses are required around decorator expressions
        let needs_parentheses = match &self.expression {
            // Call expressions: `@obj.method()` needs no parens, `@(complex().method)()` needs parens
            Expression::CallExpression(call) => {
                !is_identifier_or_non_computed_member_only(&call.callee)
            }
            // `@decorator`, `@obj.prop` and `@obj.#prop` need no parens,
            // all other expressions need parens: `@(complex[key])`, `@(a + b)`
            expression => !is_identifier_or_non_computed_member_only(expression),
        };

        if needs_parentheses {
            write!(f, "(");
        }
        write!(f, [self.expression()]);
        if needs_parentheses {
            write!(f, ")");
        }
    }
}

impl<'a> AstNode<'_, 'a, Decorator<'a>> {
    /// Whether an ignore comment in front of what is decorated trails the decorator:
    /// all but one on the line of the name of a class member.
    pub fn is_ignored(&self, f: &JsFormatter<'_, 'a>) -> bool {
        let comments = f.comments();
        if !comments.has_suppressions() {
            return false;
        }
        let end = comments.start_of_code_behind(self.span.end);
        let is_name_of_member = match self.parent() {
            AstNodes::PropertyDefinition(property) => property.key.span().start == end,
            AstNodes::AccessorProperty(property) => property.key.span().start == end,
            AstNodes::MethodDefinition(method) => method.key.span().start == end,
            _ => false,
        };
        f.source_text().as_bytes().get(end as usize) != Some(&b'@')
            && comments.all_comments_in_range(self.span.end, end).any(|comment| {
                comments.is_suppression_comment(comment)
                    && (!is_name_of_member || comment.preceded_by_newline())
            })
    }
}

/// Check if decorators should expand (have newlines between them)
#[inline]
fn should_expand_decorators<'a>(
    decorators: &AstNode<'_, 'a, ArenaVec<'a, Decorator<'a>>>,
    f: &JsFormatter<'_, 'a>,
) -> bool {
    decorators
        .iter()
        .any(|decorator| f.source_text().has_line_terminator_after(decorator.span().end))
}
