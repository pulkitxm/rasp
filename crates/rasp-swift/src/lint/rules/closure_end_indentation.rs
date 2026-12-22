use super::Rule;
use crate::lint::file::File;
use crate::lint::layout::{indentation, starts_line};
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClosureExprSyntax, ForceUnwrapExprSyntax, FunctionCallExprSyntax, LabeledExprSyntax,
    MemberAccessExprSyntax, OptionalChainingExprSyntax, SubscriptCallExprSyntax, Syntax,
    SyntaxCollection, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("closure_end_indentation", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for closure in file.nodes::<ClosureExprSyntax<'_>>() {
        let brace = closure.right_brace();
        let position = brace.start_position();
        if file.line_number(closure.start_position()) == file.line_number(position) {
            continue;
        }
        let Some(anchor) = anchor(file, closure) else {
            continue;
        };
        let expected = indentation(file, anchor);
        let actual = position - file.line_start(position);
        if expected == actual {
            continue;
        }
        report.at(position, format!("expected {expected}, got {actual}"));
        let indent = " ".repeat(expected);
        if indentation(file, position) == actual {
            report.edit(position, position - actual..position, indent);
        } else {
            report.edit(position, position..position, format!("\n{indent}"));
        }
    }
}

fn anchor(file: &File<'_>, closure: ClosureExprSyntax<'_>) -> Option<usize> {
    let parent = closure.parent()?;
    match parent.kind() {
        SyntaxKind::FunctionCallExpr => {
            let call = parent.as_::<FunctionCallExprSyntax<'_>>()?;
            Some(chain_start(call).unwrap_or_else(|| call.start_position()))
        }
        SyntaxKind::MultipleTrailingClosureElement | SyntaxKind::MacroExpansionExpr => {
            Some(parent.start_position())
        }
        SyntaxKind::LabeledExpr => argument_start(file, parent.as_()?),
        _ => Some(closure.start_position()),
    }
}

fn argument_start(file: &File<'_>, argument: LabeledExprSyntax<'_>) -> Option<usize> {
    let call = argument
        .parent()
        .and_then(Syntax::parent)
        .and_then(Syntax::as_::<FunctionCallExprSyntax<'_>>);
    let is_checked = call.is_none_or(|call| {
        call.arguments().first().is_some_and(|first| {
            let called_end = call
                .called_expression()
                .end_position_before_trailing_trivia();
            file.line_number(first.start_position()) != file.line_number(called_end)
        })
    });
    is_checked.then(|| argument.start_position())
}

fn chain_start(call: FunctionCallExprSyntax<'_>) -> Option<usize> {
    let mut node = *call.called_expression();
    loop {
        node = match node.kind() {
            SyntaxKind::MemberAccessExpr => {
                let access = node.as_::<MemberAccessExprSyntax<'_>>()?;
                let base = access.base()?;
                if starts_line(access.period()) {
                    return Some(access.period().start_position());
                }
                *base
            }
            SyntaxKind::FunctionCallExpr => {
                node.child(FunctionCallExprSyntax::CALLED_EXPRESSION)?
            }
            SyntaxKind::SubscriptCallExpr => {
                node.child(SubscriptCallExprSyntax::CALLED_EXPRESSION)?
            }
            SyntaxKind::OptionalChainingExpr => {
                node.child(OptionalChainingExprSyntax::EXPRESSION)?
            }
            SyntaxKind::ForceUnwrapExpr => node.child(ForceUnwrapExprSyntax::EXPRESSION)?,
            _ => return None,
        };
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    const RULE: &str = "closure_end_indentation";

    #[test]
    fn a_chained_call_starts_at_its_period() {
        let source = "a.b(1)\n  .c?.d(2) {\n}\na.b(\n  1).c {\n  }\n";
        assert_eq!(positions(RULE, source), [(3, 1), (6, 3)]);
        assert_eq!(
            fixed(RULE, source),
            "a.b(1)\n  .c?.d(2) {\n  }\na.b(\n  1).c {\n}\n"
        );
    }

    #[test]
    fn arguments_count_when_the_first_one_starts_a_line() {
        assert_eq!(positions(RULE, "a(1, b: {\n  })\n"), []);
        assert_eq!(positions(RULE, "a(\n  1, b: {\n})\n"), [(3, 1)]);
    }

    #[test]
    fn code_before_the_brace_stays_on_its_line() {
        assert_eq!(
            fixed(RULE, "a {\n  b /* c */ }\n"),
            "a {\n  b /* c */ \n}\n"
        );
    }
}
