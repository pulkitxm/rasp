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
        check_block(file, keyword, keyword, statement.body(), report);
        let otherwise = statement
            .else_body()
            .and_then(|body| body.as_::<CodeBlockSyntax<'_>>());
        if let Some((anchor, body)) = statement.else_keyword().zip(otherwise) {
            check_block(file, keyword, anchor, body, report);
        }
    }
    if options.bool("if_only", false) {
        return;
    }
    for statement in file.nodes::<GuardStmtSyntax<'_>>() {
        let keyword = statement.guard_keyword();
        check_block(file, keyword, keyword, statement.body(), report);
    }
}

fn check_block(
    file: &File<'_>,
    keyword: TokenSyntax<'_>,
    anchor: TokenSyntax<'_>,
    block: CodeBlockSyntax<'_>,
    report: &mut Report<'_, '_>,
) {
    let Some(statement) = block
        .statements()
        .last()
        .and_then(|item| item.item().as_::<ReturnStmtSyntax<'_>>())
    else {
        return;
    };
    let line = |position| file.line_number(position);
    if line(statement.start_position()) == line(anchor.start_position()) {
        report.at(keyword.start_position(), REASON);
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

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
