//! Counts what a line break in the wrong place would split or join.
//!
//! JavaScript and TypeScript end a statement or a member at some line breaks,
//! so a comment of several lines that moves to the other side of a token can change the program:
//! `static /* a⏎ b */ readonly c` is one member, `static readonly /* a⏎ b */ c` are two.

use oxc_allocator::Allocator;
use oxc_ast::ast::{ClassElement, Statement, TSSignature};
use oxc_ast_visit::{Visit, walk};
use oxc_diagnostics::OxcDiagnostic;
use oxc_formatter_core::{FormatContext as _, Formatted};
use oxc_parser::Source;
use oxc_span::{SourceType, Span};

use crate::{JsFormatContext, Semicolons, parse};

/// Compares the statements and members of the source and of the printed code.
/// Only parses them when the formatted program holds a comment that can cause a difference.
pub struct StatementCheck<'a> {
    comment: Option<Span>,
    source: &'a str,
    source_type: SourceType,
}

const REFUSAL: &str = "The file stays as it is, or moving the comment would change the code";

impl<'a> StatementCheck<'a> {
    /// Is `error` the answer of a check that failed?
    #[must_use]
    pub fn is_refusal(error: &OxcDiagnostic) -> bool {
        error.message == REFUSAL
    }

    pub(crate) fn of_embedded(comment: Span, source: &'a str, source_type: SourceType) -> Self {
        Self { comment: Some(comment), source, source_type }
    }

    pub fn new(
        formatted: &Formatted<'_, JsFormatContext<'_>>,
        source: &'a str,
        source_type: SourceType,
    ) -> Self {
        let context = formatted.context();
        let comments = context.comments();
        // Without semicolons, the parentheses of a type cast can call the statement above:
        // `a⏎/** @type {T} */ (b)`
        let comment = comments.comment_that_can_split_code().or_else(|| {
            (context.options().semicolons == Semicolons::AsNeeded)
                .then(|| comments.first_type_cast())
                .flatten()
        });
        Self { comment, source, source_type }
    }

    /// Compares the statements and members of the source with those of `printed`.
    ///
    /// # Errors
    /// When they differ: the caller must not use `printed` then.
    pub fn check(&self, printed: &str) -> Result<(), OxcDiagnostic> {
        let Some(comment) = self.comment else {
            return Ok(());
        };
        if count(self.source, self.source_type) == count(printed, self.source_type) {
            return Ok(());
        }
        Err(OxcDiagnostic::error(REFUSAL).with_label(comment))
    }
}

fn count(text: &str, source_type: SourceType) -> Option<Counter> {
    let allocator = Allocator::default();
    let program = parse(Source::from_str(text, source_type, &allocator)).1.ok()?;
    let mut counter = Counter::default();
    counter.visit_program(program);
    Some(counter)
}

#[derive(Default, PartialEq)]
struct Counter {
    statements: usize,
    class_elements: usize,
    signatures: usize,
}

impl<'a> Visit<'a> for Counter {
    fn visit_statement(&mut self, statement: &Statement<'a>) {
        // The formatter leaves out empty statements
        self.statements += usize::from(!matches!(statement, Statement::EmptyStatement(_)));
        walk::walk_statement(self, statement);
    }

    fn visit_class_element(&mut self, element: &ClassElement<'a>) {
        self.class_elements += 1;
        walk::walk_class_element(self, element);
    }

    fn visit_ts_signature(&mut self, signature: &TSSignature<'a>) {
        self.signatures += 1;
        walk::walk_ts_signature(self, signature);
    }
}

#[cfg(test)]
mod tests {
    use oxc_span::{SourceType, Span};

    use super::StatementCheck;

    fn is_same(source: &str, printed: &str) -> bool {
        let comment = Some(Span::new(0, 1));
        StatementCheck { comment, source, source_type: SourceType::ts() }.check(printed).is_ok()
    }

    #[test]
    fn a_split_member_statement_or_type_is_found() {
        assert!(!is_same(
            "class A { static /* é\n */ readonly b = 1 }",
            "class A {\n  static readonly /* é\n */ b = 1;\n}\n",
        ));
        assert!(!is_same("type A = B[/* é\n */];", "type A = B /* é\n */[];\n"));
        assert!(!is_same("a = b /* é\n */ (c)", "a = b;\n/* é\n */ c;\n"));
    }

    #[test]
    fn a_dropped_empty_statement_is_no_difference() {
        assert!(is_same("a /* é\n */;; b", "a;\n/* é\n */\nb;\n"));
    }

    #[test]
    fn a_type_cast_that_calls_the_line_above_is_found() {
        assert!(!is_same("a;\n/** @type {T} */ (b);", "a\n/** @type {T} */ (b)\n"));
        assert!(is_same("a;\n/** @type {T} */ (b);", "a\n;/** @type {T} */ (b)\n"));
    }
}
