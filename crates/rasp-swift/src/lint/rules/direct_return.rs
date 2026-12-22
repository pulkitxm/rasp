use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AwaitExprSyntax, BinaryOperatorExprSyntax, CodeBlockItemListSyntax, DeclReferenceExprSyntax,
    ExprSyntax, IdentifierPatternSyntax, PatternBindingSyntax, ReturnStmtSyntax,
    SequenceExprSyntax, SyntaxCollection, SyntaxKind, TryExprSyntax, TypeSyntax,
    VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("direct_return", check).opt_in();

const REASON: &str = "Directly return the expression instead of assigning it to a variable first";
const TIGHT_OPERATORS: [&str; 12] = [
    "+", "-", "*", "/", "%", "&+", "&-", "&*", "<<", ">>", "&", "|",
];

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
        if let Some(value) = Value::new(file, variable, binding) {
            if variable.bindings().len() == 1 {
                value.replace_statement(file, variable, statement, returned, report);
            } else {
                value.replace_name(file, variable, returned, report);
            }
        }
    }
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
    prefix: &'static str,
    suffix: String,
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
            && file
                .comments_between(before, expression.start_position())
                .is_empty();
        if !is_plain {
            return None;
        }
        let end = expression.end_position_before_trailing_trivia();
        let Some(annotation) = binding.type_annotation() else {
            return Some(Self {
                binding,
                start: expression.position(),
                end,
                prefix: "",
                suffix: String::new(),
            });
        };
        let (prefix, suffix) = cast(file, expression, annotation.type_())?;
        Some(Self {
            binding,
            start: expression.start_position(),
            end,
            prefix,
            suffix,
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
        let rest = file.source[end..].lines().next().unwrap_or_default();
        let rest = rest.trim_start_matches([' ', '\t', ';']);
        let hides_code = comments.iter().any(|comment| comment.starts_with("//"))
            && !rest.is_empty()
            && !rest.starts_with("//");
        if hides_code {
            return;
        }
        let indent = file.source[..variable.start_position()].trim_end_matches([' ', '\t']);
        let leading = file.source[statement.position()..statement.start_position()]
            .trim_start_matches(['\r', '\n']);
        let start = if leading.is_empty() {
            variable.start_position()
        } else {
            variable.position().max(indent.len())
        };
        let keyword = &file.source[statement.start_position()..returned.start_position()];
        let opening = format!("{leading}{keyword}{}", self.prefix);
        report.edit(self.position(), start..self.start, opening);
        let mut closing = self.suffix.clone();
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
            && file.source[semicolon.end_position()..].starts_with(['\r', '\n'])
            && file
                .comments_between(end, semicolon.end_position())
                .is_empty()
        {
            report.edit(self.position(), end..semicolon.end_position(), "");
        }
    }

    fn replace_name(
        &self,
        file: &File<'a>,
        variable: VariableDeclSyntax<'a>,
        returned: DeclReferenceExprSyntax<'a>,
        report: &mut Report<'_, '_>,
    ) {
        let name = returned.base_name().text();
        let following = variable
            .bindings()
            .iter()
            .skip(self.binding.index_in_parent() + 1);
        let is_used_beside = following
            .into_iter()
            .any(|binding| binding.tokens().any(|token| token.text() == name));
        let removed = if self.binding.trailing_comma().is_some() {
            self.binding.start_position()..self.binding.end_position()
        } else {
            let start = self
                .binding
                .previous_token()
                .map_or(self.end, |comma| comma.position());
            start..self.end
        };
        if !is_used_beside && file.comments_between(removed.start, removed.end).is_empty() {
            report.edit(self.position(), removed, "");
            let value = &file.source[self.start..self.end];
            let text = format!("{}{value}{}", self.prefix, self.suffix);
            let range = returned.start_position()..returned.end_position_before_trailing_trivia();
            report.edit(self.position(), range, text);
        }
    }
}

fn cast(
    file: &File<'_>,
    value: ExprSyntax<'_>,
    target: TypeSyntax<'_>,
) -> Option<(&'static str, String)> {
    let is_impossible = matches!(value.kind(), SyntaxKind::IfExpr | SyntaxKind::SwitchExpr)
        || target.kind() == SyntaxKind::ImplicitlyUnwrappedOptionalType
        || target.tokens().any(|token| token.text() == "some");
    if is_impossible {
        return None;
    }
    let target = file.text(*target);
    Some(if binds_looser_than_a_cast(value) {
        ("(", format!(") as {target}"))
    } else {
        ("", format!(" as {target}"))
    })
}

fn binds_looser_than_a_cast(value: ExprSyntax<'_>) -> bool {
    let mut inner = value;
    loop {
        if let Some(attempt) = inner.as_::<TryExprSyntax<'_>>() {
            inner = attempt.expression();
        } else if let Some(wait) = inner.as_::<AwaitExprSyntax<'_>>() {
            inner = wait.expression();
        } else {
            break;
        }
    }
    inner
        .as_::<SequenceExprSyntax<'_>>()
        .is_some_and(|sequence| {
            sequence.elements().iter().any(|element| {
                element.kind() == SyntaxKind::UnresolvedTernaryExpr
                    || element
                        .as_::<BinaryOperatorExprSyntax<'_>>()
                        .is_some_and(|operator| {
                            !TIGHT_OPERATORS.contains(&operator.operator().text())
                        })
            })
        })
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
}
