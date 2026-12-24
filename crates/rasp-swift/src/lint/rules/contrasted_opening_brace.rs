use super::Rule;
use crate::lint::braces::follows_its_owner;
use crate::lint::file::File;
use crate::lint::layout::newlines;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::trivia::length_through;
use crate::syntax::{Syntax, SyntaxKind, TokenKind, TokenSyntax, VariableDeclSyntax};

pub const RULE: Rule = Rule::warning("contrasted_opening_brace", check).opt_in();

const REASON: &str = "Opening brace should be on a separate line";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for pair in file.tokens.windows(2) {
        let [previous, brace] = pair else {
            continue;
        };
        if brace.token_kind() != TokenKind::LeftBrace {
            continue;
        }
        if let Some(block) = brace.parent().filter(|block| follows_its_owner(*block)) {
            check_brace(file, *previous, *brace, block, report);
        }
    }
}

fn check_brace(
    file: &File<'_>,
    previous: TokenSyntax<'_>,
    brace: TokenSyntax<'_>,
    block: Syntax<'_>,
    report: &mut Report<'_, '_>,
) {
    let position = brace.start_position();
    let end = previous.end_position_before_trailing_trivia();
    let expected = column(file, start_of_owner(file, previous, block));
    if file.line_number(position) == file.line_number(end) + 1 && column(file, position) == expected
    {
        return;
    }
    report.at(position, REASON);
    let blank = end + length_through_last_comment(previous, brace);
    report.edit(
        position,
        blank..position,
        format!("\n{}", " ".repeat(expected)),
    );
}

fn column(file: &File<'_>, position: usize) -> usize {
    position - file.line_start(position)
}

fn length_through_last_comment(previous: TokenSyntax<'_>, brace: TokenSyntax<'_>) -> usize {
    let trivia = [previous.trailing_trivia(), brace.leading_trivia()].concat();
    trivia
        .iter()
        .rposition(|piece| !piece.is_whitespace())
        .map_or(0, |last| length_through(&trivia, last))
}

fn start_of_owner(file: &File<'_>, previous: TokenSyntax<'_>, block: Syntax<'_>) -> usize {
    let owner = match block.kind() {
        SyntaxKind::SwitchExpr => start_of_switch(block),
        SyntaxKind::PrecedenceGroupDecl => block,
        _ => block.parent().unwrap_or(block),
    };
    let ancestor = match owner.kind() {
        SyntaxKind::FunctionCallExpr => return first_on_line(file, previous.start_position()),
        SyntaxKind::MultipleTrailingClosureElement => {
            let before = owner.first_token().and_then(|token| token.previous_token());
            return first_on_line(file, before.unwrap_or(previous).start_position());
        }
        SyntaxKind::CatchClause => owner
            .ancestors()
            .find(|ancestor| ancestor.kind() == SyntaxKind::DoStmt),
        SyntaxKind::IfExpr => owner
            .ancestors()
            .take_while(|ancestor| ancestor.kind() == SyntaxKind::IfExpr)
            .last(),
        SyntaxKind::PatternBinding => owner
            .ancestors()
            .find(|ancestor| ancestor.is::<VariableDeclSyntax<'_>>()),
        _ => None,
    };
    ancestor.unwrap_or(owner).start_position()
}

fn start_of_switch(expression: Syntax<'_>) -> Syntax<'_> {
    expression.parent().unwrap_or(expression)
}

fn first_on_line(file: &File<'_>, position: usize) -> usize {
    let start = file.line_start(position);
    let index = file
        .tokens
        .partition_point(|token| token.start_position() < start);
    let through_first = file.tokens.get(..=index).unwrap_or_default();
    through_first
        .iter()
        .rfind(|token| newlines(token.leading_trivia()) > 0)
        .or_else(|| file.tokens.first())
        .map_or(position, |token| token.start_position())
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    const RULE: &str = "contrasted_opening_brace";

    #[test]
    fn a_brace_has_the_indentation_of_what_it_belongs_to() {
        assert_eq!(
            fixed(RULE, "  if a,\n     b {\n  } else if c {}\n"),
            "  if a,\n     b\n  {\n  } else if c\n  {}\n"
        );
        assert_eq!(
            fixed(RULE, "  a\n    .b(1) { c } d: { e }\n"),
            "  a\n    .b(1)\n    { c } d:\n    { e }\n"
        );
        assert_eq!(
            fixed(RULE, "let a = if b { c } else { d }\n"),
            "let a = if b\n        { c } else\n        { d }\n"
        );
    }

    #[test]
    fn a_brace_on_a_wrong_column_is_reported() {
        assert_eq!(positions(RULE, "if a\n  { b }"), [(2, 3)]);
        assert_eq!(positions(RULE, "if a\n\n{ b }"), [(3, 1)]);
        assert_eq!(positions(RULE, "if a // b\n{ b }"), []);
    }

    #[test]
    fn comments_stay_before_the_brace() {
        assert_eq!(
            fixed(RULE, "func a() /* b */ {}\nfunc c() // d\n\n  {}\n"),
            "func a() /* b */\n{}\nfunc c() // d\n{}\n"
        );
    }

    #[test]
    fn closures_need_a_call_before_them() {
        assert_eq!(
            positions(RULE, "a = { b }\na({ b }, c: { d })\na.b { c }"),
            [(3, 5)]
        );
    }

    #[test]
    fn a_line_break_that_would_end_a_string_early_is_left_out() {
        let source = "  a(\"\"\"\n      \\(b.map { c })\n      \"\"\")";
        assert_eq!(positions(RULE, source).len(), 1);
        assert_eq!(fixed(RULE, source), source);
    }
}
