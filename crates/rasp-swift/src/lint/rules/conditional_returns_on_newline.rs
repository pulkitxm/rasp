use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    CodeBlockSyntax, GuardStmtSyntax, IfExprSyntax, ReturnStmtSyntax, SyntaxCollection, TokenSyntax,
};

pub const RULE: Rule = Rule::warning("conditional_returns_on_newline", check).opt_in();

const REASON: &str = "Conditional statements should always return on the next line";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    for statement in file.nodes::<IfExprSyntax<'_>>() {
        let keyword = statement.if_keyword();
        if returns_on_line_of(file, keyword, statement.body()) {
            report.at(keyword.start_position(), REASON);
            continue;
        }
        let otherwise = statement
            .else_body()
            .and_then(|body| body.as_::<CodeBlockSyntax<'_>>());
        if let Some((anchor, body)) = statement.else_keyword().zip(otherwise)
            && returns_on_line_of(file, anchor, body)
        {
            report.at(keyword.start_position(), REASON);
        }
    }
    if options.bool("if_only", false) {
        return;
    }
    for statement in file.nodes::<GuardStmtSyntax<'_>>() {
        let keyword = statement.guard_keyword();
        if returns_on_line_of(file, keyword, statement.body()) {
            report.at(keyword.start_position(), REASON);
        }
    }
}

fn returns_on_line_of(
    file: &File<'_>,
    anchor: TokenSyntax<'_>,
    block: CodeBlockSyntax<'_>,
) -> bool {
    let line = |position| file.line_number(position);
    block
        .statements()
        .last()
        .and_then(|item| item.item().as_::<ReturnStmtSyntax<'_>>())
        .is_some_and(|statement| line(statement.start_position()) == line(anchor.start_position()))
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::tests::findings;

    const RULE: &str = "conditional_returns_on_newline";

    #[test]
    fn the_return_must_be_the_last_statement() {
        assert_marked(
            RULE,
            "",
            "↓if a { b; return }\nif a { b { return } }\nif a { b\n  return }",
        );
    }

    #[test]
    fn a_statement_is_reported_once() {
        let source = "a { if b { return c } else { return d } }";
        assert_eq!(findings(RULE, "", source), ["1:5"]);
    }

    #[test]
    fn an_else_is_compared_with_its_own_line() {
        assert_marked(
            RULE,
            "",
            "↓if a {\n  b\n} else { return }\nif a {\n  b\n} else {\n  return }",
        );
        assert_marked(
            RULE,
            "{if_only: true}",
            "guard a else { return }\n↓if a { return }",
        );
    }
}
