use rustc_hash::FxHashSet;

use oxc_ast::ast::{ImportDeclaration, ImportDeclarationSpecifier};
use oxc_span::{GetSpan, Span};

use super::{DeclarationAnswers, NoUnusedVars, Symbol, count_whitespace_or_commas};
use crate::{
    context::LintContext,
    fixer::{RuleFix, RuleFixer},
};

impl NoUnusedVars {
    pub(in super::super) fn remove_unused_import_declaration<'a>(
        &self,
        fixer: RuleFixer<'_, 'a>,
        ctx: &LintContext<'a>,
        symbol: &Symbol<'_, 'a>,
        import: &ImportDeclaration<'a>,
        answers: &DeclarationAnswers<'_>,
    ) -> RuleFix {
        let specifiers = import
            .specifiers
            .as_ref()
            .expect("Found an unused variable in an ImportDeclaration with no specifiers. This should be impossible.");

        debug_assert!(
            !specifiers.is_empty(),
            "Found an unused variable in an ImportDeclaration with no specifiers. This should be impossible."
        );

        let Some(position) = symbol.own_position(specifiers, |s| symbol == s) else {
            debug_assert!(
                false,
                "Could not find matching specifier for symbol in ImportDeclaration."
            );
            return fixer.noop();
        };

        let specifier = &specifiers[position];

        // `import foo, { bar, baz } from 'module';` where all specifiers are unused
        let all_unused = answers.all_specifiers_unused(import.node_id(), || {
            self.all_specifiers_unused(ctx, specifiers, answers.exported_names())
        });
        if all_unused {
            return Self::delete_import_declaration(fixer, import);
        }

        // Named imports come after the default import, so they end the list.
        let first_named = specifiers
            .iter()
            .position(|s| matches!(s, ImportDeclarationSpecifier::ImportSpecifier(_)))
            .unwrap_or(specifiers.len());
        let named_imports = &specifiers[first_named..];

        match specifier {
            ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => {
                Self::remove_namespace_import(fixer, specifiers, specifier)
            }
            ImportDeclarationSpecifier::ImportDefaultSpecifier(_) => {
                Self::remove_default_import(fixer, specifiers, specifier)
            }
            ImportDeclarationSpecifier::ImportSpecifier(_) => {
                if named_imports.len() == 1 {
                    return Self::remove_named_imports_block(fixer, import, specifiers);
                }

                Self::remove_specifier_from_list(
                    fixer,
                    named_imports,
                    position - first_named,
                    specifier,
                )
            }
        }
    }

    /// Check if all specifiers in the import are unused (have no references)
    fn all_specifiers_unused(
        &self,
        ctx: &LintContext<'_>,
        specifiers: &[ImportDeclarationSpecifier<'_>],
        exported_names: &FxHashSet<&str>,
    ) -> bool {
        specifiers.iter().all(|specifier| {
            let specifier_symbol = Symbol::new(ctx, specifier.symbol_id());
            !Self::should_skip_symbol(&specifier_symbol)
                && self.is_ignored(&specifier_symbol).is_none()
                && !specifier_symbol.is_exported(exported_names)
                && !specifier_symbol.has_usages(self)
        })
    }

    /// Delete the entire import declaration, preserving blank lines appropriately
    #[expect(clippy::cast_possible_truncation)]
    fn delete_import_declaration<'a>(
        fixer: RuleFixer<'_, 'a>,
        import: &ImportDeclaration<'a>,
    ) -> RuleFix {
        let mut span = import.span;
        let source = fixer.source_text();

        let before_import = &source[..(span.start as usize)];
        let leading_whitespace: u32 = before_import
            .chars()
            .rev()
            .take_while(|c| c.is_whitespace() && *c != '\n' && *c != '\r')
            .map(|c| c.len_utf8() as u32)
            .sum();
        span.start -= leading_whitespace;

        // Remove the line break after the import, keeping a CRLF together.
        let after_import = &source[(span.end as usize)..];
        let trailing_line_break = if after_import.starts_with("\r\n") {
            2
        } else {
            u32::from(after_import.starts_with(['\n', '\r']))
        };
        span.end += trailing_line_break;

        fixer.delete_range(span)
    }

    /// Remove the entire `{ ... }` block when all named imports are removed
    /// Transforms: `import Default, { Unused } from 'module'` -> `import Default from 'module'`
    fn remove_named_imports_block<'a>(
        fixer: RuleFixer<'_, 'a>,
        import: &ImportDeclaration<'a>,
        specifiers: &[ImportDeclarationSpecifier<'a>],
    ) -> RuleFix {
        let default_specifier = specifiers
            .iter()
            .find(|s| matches!(s, ImportDeclarationSpecifier::ImportDefaultSpecifier(_)));

        let Some(default_spec) = default_specifier else {
            debug_assert!(false, "Expected a default import when removing named imports block.");

            return fixer.noop();
        };

        let last_named = specifiers
            .iter()
            .rev()
            .find(|s| matches!(s, ImportDeclarationSpecifier::ImportSpecifier(_)));

        let Some(last_named) = last_named else {
            return fixer.noop();
        };

        let comma_offset = fixer
            .find_next_token_within(default_spec.span().end, last_named.span().start, ",")
            .expect("default and named import specifiers must be separated by a comma");
        let delete_start = default_spec.span().end + comma_offset;

        let brace_offset = fixer
            .find_next_token_within(last_named.span().end, import.span.end, "}")
            .expect("named import specifiers must be followed by a closing brace")
            + 1;
        let delete_end = last_named.span().end + brace_offset;

        let span = Span::new(delete_start, delete_end);
        fixer.delete_range(span)
    }

    /// Remove the default import when there are other imports remaining
    /// Transforms: `import Unused, { Used } from 'module'` -> `import { Used } from 'module'`
    /// Also handles: `import Unused, * as foo from 'module'` -> `import * as foo from 'module'`
    fn remove_default_import<'a>(
        fixer: RuleFixer<'_, 'a>,
        specifiers: &[ImportDeclarationSpecifier<'a>],
        specifier: &ImportDeclarationSpecifier<'a>,
    ) -> RuleFix {
        let default_span = specifier.span();

        let next = specifiers.get(1);

        let Some(next_spec) = next else {
            debug_assert!(
                false,
                "Expected another specifier after default import when removing default import."
            );
            return fixer.noop();
        };

        let next_specifier_start = match next_spec {
            ImportDeclarationSpecifier::ImportSpecifier(specifier) => {
                let next_token =
                    fixer.find_next_token_within(default_span.end, specifier.span.start, "{");

                let Some(next_token) = next_token else {
                    debug_assert!(
                        false,
                        "Could not find expected token after default import when removing default import."
                    );
                    return fixer.noop();
                };

                default_span.end + next_token
            }
            ImportDeclarationSpecifier::ImportNamespaceSpecifier(specifier) => specifier.span.start,
            ImportDeclarationSpecifier::ImportDefaultSpecifier(_) => {
                debug_assert!(
                    false,
                    "Expected named or namespace import after default import when removing default import."
                );
                return fixer.noop();
            }
        };

        let delete_span = Span::new(default_span.start, next_specifier_start);
        fixer.delete_range(delete_span)
    }

    /// Remove the namespace import when there's a default import remaining
    /// Transforms: `import a, * as Unused from 'module'` -> `import a from 'module'`
    fn remove_namespace_import<'a>(
        fixer: RuleFixer<'_, 'a>,
        specifiers: &[ImportDeclarationSpecifier<'a>],
        specifier: &ImportDeclarationSpecifier<'a>,
    ) -> RuleFix {
        let default_specifier = specifiers
            .iter()
            .find(|s| matches!(s, ImportDeclarationSpecifier::ImportDefaultSpecifier(_)));

        let Some(default_spec) = default_specifier else {
            debug_assert!(false, "Expected a default import when removing namespace import.");
            return fixer.noop();
        };

        // `import a, * as foo from 'module'` -> `import a from 'module'`
        let delete_start = default_spec.span().end;
        let delete_end = specifier.span().end;

        let span = Span::new(delete_start, delete_end);
        fixer.delete_range(span)
    }

    /// Remove a specifier from a list, handling comma placement properly
    #[expect(clippy::cast_possible_truncation)]
    fn remove_specifier_from_list<'a>(
        fixer: RuleFixer<'_, 'a>,
        named_imports: &[ImportDeclarationSpecifier<'a>],
        named_pos: usize,
        specifier: &ImportDeclarationSpecifier<'a>,
    ) -> RuleFix {
        let source = fixer.source_text();
        let span = specifier.span();

        let is_last_named = named_pos == named_imports.len() - 1;
        let is_first_named = named_pos == 0;

        if is_last_named
            && !is_first_named
            && let Some(prev) = named_imports.get(named_pos - 1)
        {
            let delete_start = prev.span().end;
            let delete_end = span.end;

            let text_after = &source[(span.end as usize)..];
            let has_trailing_comma = text_after.trim_start().starts_with(',');

            if has_trailing_comma {
                let trailing_space: u32 = text_after
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .map(|c| c.len_utf8() as u32)
                    .sum();
                let delete_span = Span::new(delete_start, delete_end + trailing_space);
                return fixer.delete_range(delete_span);
            }

            let delete_span = Span::new(delete_start, delete_end);
            return fixer.delete_range(delete_span);
        }

        let text_after = &source[(span.end as usize)..];
        let trailing = count_whitespace_or_commas(text_after.chars());
        if let Some(next_specifier) = named_imports.get(named_pos + 1)
            && let Some(offset) =
                fixer.find_next_token_within(span.end, next_specifier.span().start, ",")
            && offset >= trailing
        {
            // A comment stopped the whitespace scan before the separator.
            // Remove the comma separately to preserve the comment.
            let mut fix = fixer.for_multifix().new_fix_with_capacity(2);
            fix.push(fixer.delete_range(span));
            fix.push(fixer.delete_range(Span::sized(span.end + offset, 1)));
            return fix.with_message("Remove unused import");
        }
        fixer.delete_range(span.expand_right(trailing))
    }
}
