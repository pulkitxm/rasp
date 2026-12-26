use oxc_allocator::ArenaVec;
use oxc_ast::ast::*;
use oxc_span::{GetSpan, Span};

use crate::{
    Format, FormatTrailingCommas, JsLabels,
    ast_nodes::{AstNode, AstNodeKind, AstNodes},
    format_args,
    formatter::{
        JsFormatter,
        prelude::*,
        separated::FormatSeparatedIter,
        trivia::{FormatLeadingComments, FormatTrailingComments, format_trailing_comments},
    },
    print::semicolon::{FormatContentWithSemicolon, OptionalSemicolon},
    utils::{
        format_node_without_trailing_comments::FormatNodeWithoutTrailingComments,
        object::should_preserve_string_quote,
        statement_body::{
            FormatBeforeOpener, is_own_line_or_end_of_line_comment, write_comments_between_blocks,
        },
        string::{FormatLiteralStringToken, StringLiteralParentKind},
    },
    write,
};

use super::{FormatWrite, object_like::ObjectLike};

impl<'a> Format<'a, JsFormatContext<'a>> for ImportOrExportKind {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        if self.is_type() {
            write!(f, ["type", space()]);
        }
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for ImportPhase {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, [self.as_str(), space()]);
    }
}

/// Formats `prefix` followed by the module source and its optional with-clause,
/// then the semicolon, moving a same-line trailing comment behind it.
pub fn format_source_with_clause_and_semicolon<'a>(
    prefix: &impl Format<'a, JsFormatContext<'a>>,
    source: &AstNode<'_, 'a, StringLiteral>,
    with_clause: Option<AstNode<'_, 'a, WithClause>>,
    span_end: u32,
    f: &mut JsFormatter<'_, 'a>,
) {
    let content = format_with(|f| {
        prefix.fmt(f);
        if let Some(with_clause) = &with_clause {
            write_with_clause_keyword(source, with_clause, f);
            write!(f, with_clause);
        } else {
            source.fmt(f);
        }
    });
    let content_end = module_source_end(source, with_clause.as_ref().map(AsRef::as_ref));
    write!(f, FormatContentWithSemicolon::new(&content, content_end, span_end));
}

/// Prints `source` (an import/export's, or an ambient module's name), then `with` (or `assert`),
/// each comment around the keyword keeping its side of it, the same as before a body's `{`
/// (DIVERGENCES.md#head-body-comment-relocation).
/// The caller prints `with_clause` (the `{ ... }`) right after.
pub fn write_with_clause_keyword<'a>(
    source: &AstNode<'_, 'a, StringLiteral<'a>>,
    with_clause: &AstNode<'_, 'a, WithClause<'a>>,
    f: &mut JsFormatter<'_, 'a>,
) {
    let keyword = with_clause.keyword().as_str();
    write!(f, [FormatBeforeOpener(source, keyword.as_bytes()[0]), space(), keyword]);
    // `with_clause`'s span starts at `{`
    let comments = f.context().comments().comments_before(with_clause.span.start);
    if write_comments_between_blocks(comments, f) {
        write!(f, space());
    }
}

/// Where an import/export's (or a bodyless ambient module's) content ends:
/// its with-clause, else its source.
pub fn module_source_end(source: &StringLiteral, with_clause: Option<&WithClause>) -> u32 {
    with_clause.map_or(source.span.end, |with| with.span.end)
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ImportDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let prefix = format_with(|f| {
            write!(f, ["import", space()]);
            if let Some(phase) = self.phase() {
                write!(f, phase);
            } else {
                write!(f, self.import_kind);
            }

            if let Some(specifiers) = self.specifiers() {
                write!(f, [specifiers, space(), "from", space()]);
            }
        });
        let decl = format_with(|f| {
            format_source_with_clause_and_semicolon(
                &prefix,
                &self.source(),
                self.with_clause(),
                self.span.end,
                f,
            );
        });

        if f.options().sort_imports.is_some() {
            write!(f, [labelled(LabelId::of(JsLabels::ImportDeclaration), &decl)]);
        } else {
            write!(f, decl);
        }
    }
}

impl<'a> Format<'a, JsFormatContext<'a>>
    for AstNode<'_, 'a, ArenaVec<'a, ImportDeclarationSpecifier<'a>>>
{
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        let mut specifiers_iter = self.iter().peekable();
        let AstNodes::ImportDeclaration(declaration) = self.parent() else {
            unreachable!("only an import has import specifiers")
        };

        while let Some(specifier) = specifiers_iter.peek() {
            match specifier.as_ref() {
                ImportDeclarationSpecifier::ImportDefaultSpecifier(_)
                | ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => {
                    let specifier = specifiers_iter.next().unwrap();
                    if specifiers_iter.peek().is_some() {
                        write!(f, specifier);
                    } else {
                        write!(f, FormatNodeWithoutTrailingComments(&specifier));
                        write!(
                            f,
                            format_trailing_comments(
                                declaration.span,
                                specifier.span(),
                                declaration.source.span.start
                            )
                        );
                    }
                }
                ImportDeclarationSpecifier::ImportSpecifier(_) => {
                    break;
                }
            }

            if specifiers_iter.peek().is_some() {
                write!(f, [",", space()]);
            } else {
                return;
            }
        }

        let should_insert_space_around_brackets = f.options().bracket_spacing.value();

        if self.is_empty() {
            write!(f, ["{}"]);
        } else if self.len() == 1
            && matches!(
                specifiers_iter.peek().map(AsRef::as_ref),
                Some(ImportDeclarationSpecifier::ImportSpecifier(_))
            )
            && f.comments().keeps_single_specifier_on_line(
                declaration.span.start,
                self[0].span(),
                Some(declaration.source.span.start),
            )
        {
            write!(
                f,
                [
                    "{",
                    maybe_space(should_insert_space_around_brackets),
                    specifiers_iter.next().unwrap(),
                    maybe_space(should_insert_space_around_brackets),
                    "}",
                ]
            );
        } else {
            write!(
                f,
                [
                    "{",
                    group(&soft_block_indent_with_maybe_space(
                        &format_once(|f| {
                            let trailing_separator =
                                FormatTrailingCommas::ES5.trailing_separator(f.options());
                            let iter = FormatSeparatedIter::new(specifiers_iter, ",")
                                .with_trailing_separator(trailing_separator);
                            write_specifiers(iter, f);
                        }),
                        should_insert_space_around_brackets
                    )),
                    "}"
                ]
            );
        }
    }
}

/// `{ a as // c⏎ b }`: a comment that ends its line or has its own goes in front of the whole specifier,
/// a type cast stays where it is.
pub fn write_comments_leading_specifier(end: u32, f: &mut JsFormatter<'_, '_>) {
    let comments = f.context().comments().comments_before(end);
    let leading_len = comments
        .iter()
        .take_while(|comment| {
            is_own_line_or_end_of_line_comment(comment) && !f.comments().has_type_cast_tag(comment)
        })
        .count();
    write!(f, FormatLeadingComments::Comments(&comments[..leading_len]));
}

/// Writes the specifiers between the braces of an import or export.
/// Comments that end their line trail the specifier in front of them, so an empty line behind them goes away.
pub fn write_specifiers<'a, S: Format<'a, JsFormatContext<'a>> + GetSpan>(
    specifiers: impl Iterator<Item = S>,
    f: &mut JsFormatter<'_, 'a>,
) {
    f.context_mut().comments_mut().set_in_specifiers(true);
    for (index, specifier) in specifiers.enumerate() {
        if index > 0 {
            let comments = f.context().comments();
            let pending = comments.comments_before(specifier.span().start);
            let cast = pending.iter().position(|comment| comments.is_type_cast_comment(comment));
            let pending = &pending[..cast.unwrap_or(pending.len())];
            let count =
                pending.iter().rposition(Comment::followed_by_newline).map_or(0, |last| last + 1);
            write!(
                f,
                [FormatTrailingComments::Comments(&pending[..count]), soft_line_break_or_space()]
            );
        }
        write!(f, specifier);
    }
    f.context_mut().comments_mut().set_in_specifiers(false);
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ImportSpecifier<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write_comments_leading_specifier(self.local.span.end, f);
        write!(f, self.import_kind());
        if self.local.span == self.imported.span() {
            write!(f, [self.local()]);
        } else {
            write!(f, [self.imported(), space(), "as", space(), self.local()]);
        }
        self.write_comments_behind_last(f);
    }
}

impl<'a> AstNode<'_, 'a, ImportSpecifier<'a>> {
    pub fn write_comments_behind_last(&self, f: &mut JsFormatter<'_, 'a>) {
        let comments = self.comments_behind_last(f);
        write!(f, FormatTrailingComments::Comments(comments));
    }

    pub fn comments_behind_last(&self, f: &JsFormatter<'_, 'a>) -> &'a [Comment] {
        if let AstNodes::ImportDeclaration(declaration) = self.parent()
            && declaration
                .specifiers
                .as_ref()
                .and_then(|specifiers| specifiers.last())
                .is_some_and(|last| last.span() == self.span)
        {
            let source_start = declaration.source.span.start;
            f.context().comments().comments_behind_last_specifier(self.span.end, source_start)
        } else {
            &[]
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ImportDefaultSpecifier<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, [self.local()]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ImportNamespaceSpecifier<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["*", space(), "as", space(), self.local()]);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, WithClause<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if f.options().quote_properties.is_consistent() {
            let quote_needed = self.with_entries.iter().any(|attribute| {
                matches!(&attribute.key, ImportAttributeKey::StringLiteral(string)
                    if should_preserve_string_quote(string, f))
            });

            f.context_mut().push_quote_needed(quote_needed);
        }

        // The parent prints the keyword (`write_with_clause_keyword`)
        if let [attribute] = self.with_entries.as_slice()
            && attribute.key.as_js_str() == "type"
            && !f.comments().has_comment_before(self.span.end)
        {
            // A sole `type` never breaks:
            // no group, nor the list's trailing comma an enclosing break would print
            let maybe_space = maybe_space(f.options().bracket_spacing.value());
            write!(f, ["{", maybe_space, self.with_entries().first(), maybe_space, "}"]);
        } else {
            ObjectLike::WithClause(self).fmt(f);
        }

        if f.options().quote_properties.is_consistent() {
            f.context_mut().pop_quote_needed();
        }
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for AstNode<'_, 'a, ArenaVec<'a, ImportAttribute<'a>>> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        let trailing_separator = FormatTrailingCommas::ES5.trailing_separator(f.options());
        f.join_nodes_with_soft_line().entries_with_trailing_separator(
            self.iter(),
            ",",
            trailing_separator,
        );
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ImportAttribute<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if let AstNodeKind::StringLiteral(string) = &self.key().as_kind() {
            let format = FormatLiteralStringToken::new(
                f.source_text().text_for(string),
                false,
                StringLiteralParentKind::ImportAttribute,
            )
            .clean_text(f);

            string.format_leading_comments(f);
            write!(f, format);
            string.format_trailing_comments(f);
        } else {
            write!(f, self.key());
        }
        write!(f, [":", space()]);

        let has_leading_own_line_comment =
            f.comments().has_leading_own_line_comment(self.value.span.start);

        if has_leading_own_line_comment {
            write!(f, [group(&indent(&format_args!(soft_line_break(), self.value())))]);
        } else {
            write!(f, [self.value()]);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSImportEqualsDeclaration<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(
            f,
            [
                "import",
                space(),
                self.import_kind(),
                self.id(),
                space(),
                "=",
                space(),
                self.module_reference(),
                OptionalSemicolon
            ]
        );
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSExternalModuleReference<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        if f.comments().has_comment_in_span(self.span) {
            let expression = self.expression();
            write!(f, ["require", group(&format_args!("(", soft_block_indent(&expression), ")"))]);
        } else {
            write!(f, ["require(", self.expression(), ")"]);
        }
    }
}
