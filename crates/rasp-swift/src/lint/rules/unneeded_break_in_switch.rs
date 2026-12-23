use std::ops::Range;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    BreakStmtSyntax, ClosureExprSyntax, CodeBlockItemListSyntax, CodeBlockItemSyntax,
    IfConfigDeclSyntax, SwitchCaseSyntax, Syntax, SyntaxCollection, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("unneeded_break_in_switch", check);

const REASON: &str = "Avoid using unneeded break statements";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for case in file.nodes::<SwitchCaseSyntax<'_>>() {
        let statements = case.statements();
        let Some(last) = statements.last().filter(|_| statements.len() > 1) else {
            continue;
        };
        let is_plain_break = last
            .item()
            .as_::<BreakStmtSyntax<'_>>()
            .is_some_and(|statement| statement.label().is_none());
        if !is_plain_break {
            continue;
        }
        let position = last.start_position();
        report.at(position, REASON);
        let always_has_statement = statements
            .iter()
            .take(statements.len() - 1)
            .any(|statement| !statement.item().is::<IfConfigDeclSyntax<'_>>());
        if always_has_statement && !gives_a_closure_its_value(*case) {
            report.edit(position, removal(file.source, last), "");
        }
    }
}

fn gives_a_closure_its_value(node: Syntax<'_>) -> bool {
    let mut current = node;
    while let Some(parent) = current.parent() {
        if let Some(list) = parent.as_::<CodeBlockItemListSyntax<'_>>() {
            if current.is::<CodeBlockItemSyntax<'_>>() && list.len() > 1 {
                return false;
            }
            if list
                .parent()
                .is_some_and(|owner| owner.is::<ClosureExprSyntax<'_>>())
            {
                return true;
            }
        }
        if matches!(
            parent.kind(),
            SyntaxKind::FunctionDecl | SyntaxKind::InitializerDecl | SyntaxKind::AccessorDecl
        ) {
            return false;
        }
        current = parent;
    }
    false
}

fn removal(source: &str, item: CodeBlockItemSyntax<'_>) -> Range<usize> {
    let start = item.start_position();
    let end = item.end_position_before_trailing_trivia();
    let (Some(before), Some(after)) = (source.get(..start), source.get(end..)) else {
        return start..start;
    };
    let rest = after.trim_start_matches([' ', '\t']);
    if rest.starts_with(['\n', '\r']) {
        before.trim_end().len()..source.len() - rest.len()
    } else {
        start..end
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "unneeded_break_in_switch";

    fn switch(body: &str) -> String {
        format!("switch x {{\n  case 1:{body}\n  default:\n    b()\n}}\n")
    }

    #[test]
    fn removes_only_the_statement() {
        for (body, expected) in [
            ("\n    a()\n\n    break\n", "\n    a()\n"),
            ("\n    a() // x\n    break", "\n    a() // x"),
            ("\n    a()\n    /* x */ break;", "\n    a()\n    /* x */"),
            ("\n    a()\n    break // x", "\n    a()\n     // x"),
        ] {
            assert_eq!(positions(RULE, "", &switch(body)).len(), 1);
            assert_eq!(fixed(RULE, "", &switch(body)), switch(expected));
        }
    }

    #[test]
    fn keeps_the_statement_when_the_case_could_become_empty() {
        let source = switch("\n#if X\n    a()\n#endif\n    break");
        assert_eq!(positions(RULE, "", &source), [(6, Some(5))]);
        assert_eq!(fixed(RULE, "", &source), source);
    }

    #[test]
    fn allows_breaks_with_a_label() {
        assert!(positions(RULE, "", &switch("\n    a()\n    break outer")).is_empty());
    }

    #[test]
    fn keeps_a_break_in_a_switch_that_is_all_of_a_closure() {
        for source in [
            "run { switch x { case 1: a(); break; default: break } }",
            "run { if c { switch x { case 1: a(); break; default: break } } }",
        ] {
            assert_eq!(
                crate::lint::testing::fixed("unneeded_break_in_switch", source),
                source
            );
        }
        assert_eq!(
            crate::lint::testing::fixed(
                "unneeded_break_in_switch",
                "run { b(); switch x { case 1: a(); break; default: break } }"
            ),
            "run { b(); switch x { case 1: a();  default: break } }"
        );
    }
}
