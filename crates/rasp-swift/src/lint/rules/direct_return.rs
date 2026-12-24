use super::Rule;
use crate::lint::calls::is_plain_value;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClosureExprSyntax, CodeBlockItemListSyntax, DeclReferenceExprSyntax, IdentifierPatternSyntax,
    PatternBindingSyntax, ReturnStmtSyntax, Syntax, SyntaxCollection, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("direct_return", check).opt_in();

const REASON: &str = "Directly return the expression instead of assigning it to a variable first";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for statements in file.nodes::<CodeBlockItemListSyntax<'_>>() {
        let Some(last) = statements.last() else {
            continue;
        };
        let Some(statement) = last.item().as_::<ReturnStmtSyntax<'_>>() else {
            continue;
        };
        let returned = statement
            .expression()
            .and_then(|value| value.as_::<DeclReferenceExprSyntax<'_>>());
        let variable = last
            .previous_sibling()
            .and_then(|item| item.child(0))
            .and_then(|item| item.as_::<VariableDeclSyntax<'_>>());
        let (Some(returned), Some(variable)) = (returned, variable) else {
            continue;
        };
        let name = returned.base_name().text();
        let Some(binding) = variable
            .bindings()
            .iter()
            .find(|binding| is_named(*binding, name))
        else {
            continue;
        };
        report.at(binding.pattern().start_position(), REASON);
        if variable.bindings().len() == 1
            && !is_in_closure(*variable)
            && let Some(value) = Value::new(file, variable, binding)
        {
            value.replace_statement(file, variable, statement, returned, report);
        }
    }
}

fn is_in_closure(node: Syntax<'_>) -> bool {
    node.ancestors()
        .any(|ancestor| ancestor.is::<ClosureExprSyntax<'_>>())
}

fn is_named(binding: PatternBindingSyntax<'_>, name: &str) -> bool {
    binding
        .pattern()
        .as_::<IdentifierPatternSyntax<'_>>()
        .is_some_and(|pattern| pattern.identifier().text() == name)
}

struct Value<'a> {
    binding: PatternBindingSyntax<'a>,
    start: usize,
    end: usize,
}

impl<'a> Value<'a> {
    fn new(
        file: &File<'a>,
        variable: VariableDeclSyntax<'a>,
        binding: PatternBindingSyntax<'a>,
    ) -> Option<Self> {
        let expression = binding.initializer()?.value();
        let before = binding
            .previous_token()?
            .end_position_before_trailing_trivia();
        let is_plain = variable.attributes().is_empty()
            && variable.modifiers().is_empty()
            && binding.accessor_block().is_none()
            && binding.type_annotation().is_none()
            && is_plain_value(expression)
            && file
                .comments_between(before, expression.start_position())
                .is_empty();
        is_plain.then(|| Self {
            binding,
            start: expression.position(),
            end: expression.end_position_before_trailing_trivia(),
        })
    }

    fn position(&self) -> usize {
        self.binding.pattern().start_position()
    }

    fn replace_statement(
        &self,
        file: &File<'a>,
        variable: VariableDeclSyntax<'a>,
        statement: ReturnStmtSyntax<'a>,
        returned: DeclReferenceExprSyntax<'a>,
        report: &mut Report<'_, '_>,
    ) {
        let end = returned.end_position_before_trailing_trivia();
        let comments: Vec<_> = file
            .comments_between(self.end, statement.position())
            .iter()
            .map(|comment| comment.text)
            .collect();
        let rest = file.part(end..).lines().next().unwrap_or_default();
        let rest = rest.trim_start_matches([' ', '\t', ';']);
        let hides_code = comments.iter().any(|comment| comment.starts_with("//"))
            && !rest.is_empty()
            && !rest.starts_with("//");
        if hides_code {
            return;
        }
        let indent = file
            .part(..variable.start_position())
            .trim_end_matches([' ', '\t']);
        let leading = file
            .part(statement.position()..statement.start_position())
            .trim_start_matches(['\r', '\n']);
        let start = if leading.is_empty() {
            variable.start_position()
        } else {
            variable.position().max(indent.len())
        };
        let keyword = file.part(statement.start_position()..returned.start_position());
        let opening = format!("{leading}{keyword}");
        report.edit(self.position(), start..self.start, opening);
        let mut closing = String::new();
        for comment in comments {
            closing.push(' ');
            closing.push_str(comment);
        }
        report.edit(self.position(), self.end..end, closing);
        self.remove_semicolon(file, statement, report);
    }

    fn remove_semicolon(
        &self,
        file: &File<'a>,
        statement: ReturnStmtSyntax<'a>,
        report: &mut Report<'_, '_>,
    ) {
        let end = statement.end_position();
        if let Some(semicolon) = statement.next_token().filter(|token| token.text() == ";")
            && file
                .part(semicolon.end_position()..)
                .starts_with(['\r', '\n'])
            && file
                .comments_between(end, semicolon.end_position())
                .is_empty()
        {
            report.edit(self.position(), end..semicolon.end_position(), "");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_statements_apart() {
        assert_eq!(
            fixed(
                "direct_return",
                "switch a { case 1: let b = 1; return b; default: 2 }"
            ),
            "switch a { case 1: return 1; default: 2 }"
        );
    }

    #[test]
    fn keeps_comments_and_effects() {
        assert_eq!(
            fixed(
                "direct_return",
                "func f() { let b = 1 /* why */\n  return b }"
            ),
            "func f() {   return 1 /* why */ }"
        );
        assert_eq!(
            fixed("direct_return", "func f() { lazy var b = 1\n  return b }"),
            "func f() { lazy var b = 1\n  return b }"
        );
    }

    #[test]
    fn keeps_values_that_the_return_type_could_change() {
        for source in [
            "func f() -> P? { let x = make()\n  return x }",
            "func f() -> CGFloat { let w: CGFloat = d\n  return w }",
            "func f() -> Int { let a = next(), b = 1\n  return a }",
            "let f = { let b = 1\n  return b }",
        ] {
            assert_eq!(fixed("direct_return", source), source);
        }
        assert_eq!(
            fixed(
                "direct_return",
                "func f() -> Int { let b = a.c\n  return b }"
            ),
            "func f() -> Int {   return a.c }"
        );
    }
}
