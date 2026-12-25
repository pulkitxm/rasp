use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionDeclSyntax, Syntax, SyntaxKind, TokenKind};

pub const RULE: Rule = Rule::warning("static_operator", check).opt_in();

const REASON: &str = "Operators should be declared as static functions, not free functions";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        if function.name().token_kind() == TokenKind::BinaryOperator && is_at_file_level(*function)
        {
            report.at(function.func_keyword().start_position(), REASON);
        }
    }
}

fn is_at_file_level(function: Syntax<'_>) -> bool {
    function.ancestors().all(|ancestor| {
        matches!(
            ancestor.kind(),
            SyntaxKind::CodeBlockItem
                | SyntaxKind::CodeBlockItemList
                | SyntaxKind::IfConfigClause
                | SyntaxKind::IfConfigClauseList
                | SyntaxKind::IfConfigDecl
                | SyntaxKind::SourceFile
        )
    })
}
