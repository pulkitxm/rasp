use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::{Layout, Report};
use crate::lint::trivia::has_newline;
use crate::syntax::{FunctionDeclSyntax, TokenKind, TokenSyntax, TriviaPiece, trivia_text};

pub const RULE: Rule =
    Rule::warning("function_name_whitespace", check).with_aliases(&["operator_whitespace"]);

const KEYWORD_REASON: &str = "Too many spaces between 'func' and function name";
const OPERATOR_REASON: &str =
    "Operators should be surrounded by a single whitespace when defining them";

const SPACINGS: [&str; 4] = [
    "no_space",
    "leading_space",
    "trailing_space",
    "leading_trailing_space",
];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let spacing = options
        .choice("generic_spacing", &SPACINGS)
        .unwrap_or(SPACINGS[0]);
    let before_generics = matches!(spacing, "leading_space" | "leading_trailing_space");
    let after_generics = matches!(spacing, "trailing_space" | "leading_trailing_space");
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        let name = function.name();
        let is_operator = matches!(
            name.token_kind(),
            TokenKind::BinaryOperator | TokenKind::PrefixOperator | TokenKind::PostfixOperator
        );
        check_keyword(file, function, is_operator, report);
        let reason = if is_operator && !has_comment(name) {
            OPERATOR_REASON
        } else if before_generics {
            "Missing space between function name and generic parameter(s)"
        } else {
            "Superfluous space between function name and generic parameter(s)"
        };
        check_gap(name, is_operator || before_generics, reason, report);
        if let Some(generics) = function.generic_parameter_clause() {
            let reason = if after_generics {
                "Missing space after generic parameter(s)"
            } else {
                "Superfluous space after generic parameter(s)"
            };
            check_gap(generics.right_angle(), after_generics, reason, report);
        }
    }
}

fn check_keyword(
    file: &File<'_>,
    function: FunctionDeclSyntax<'_>,
    is_operator: bool,
    report: &mut Report<'_, '_>,
) {
    let keyword = function.func_keyword();
    let name = function.name();
    if matches!(keyword.trailing_trivia(), [TriviaPiece::Spaces(1)]) || has_comment(keyword) {
        return;
    }
    let end = keyword.end_position_before_trailing_trivia();
    let reason = if is_operator {
        OPERATOR_REASON
    } else {
        KEYWORD_REASON
    };
    report.at(end, reason);
    let gap = end..name.start_position();
    let has_comment = name.leading_trivia().iter().any(|piece| piece.is_comment());
    if has_newline(name.leading_trivia()) {
        let head = (!has_comment)
            .then(|| file.written.head(*function, gap.clone()))
            .flatten();
        let layout = head.map_or_else(|| Layout::Kept(gap.clone()), Layout::Wrapped);
        report.accept_from_formatter(end, layout);
    }
    if !has_comment {
        report.edit(end, gap, " ");
    }
}

fn check_gap(token: TokenSyntax<'_>, needs_space: bool, reason: &str, report: &mut Report<'_, '_>) {
    let comments: Vec<_> = token
        .trailing_trivia()
        .iter()
        .filter(|piece| piece.is_comment())
        .collect();
    let expected = match comments[..] {
        [] if needs_space => " ".to_owned(),
        [] => String::new(),
        [TriviaPiece::BlockComment(text) | TriviaPiece::DocBlockComment(text)] => {
            format!(" {text} ")
        }
        _ => return,
    };
    if trivia_text(token.trailing_trivia()) != expected {
        let start = token.end_position_before_trailing_trivia();
        report.at(start, reason);
        report.edit(start, start..token.end_position(), expected);
    }
}

fn has_comment(token: TokenSyntax<'_>) -> bool {
    token
        .trailing_trivia()
        .iter()
        .any(|piece| piece.is_comment())
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::{findings, fixed};

    const RULE: &str = "function_name_whitespace";

    #[test]
    fn comments_before_the_name_are_kept() {
        let source = "func\n  // b\n  a (c: Int) {}";
        assert_eq!(findings(RULE, "", source), ["1:5", "3:4"]);
        assert_eq!(fixed(RULE, "", source), "func\n  // b\n  a(c: Int) {}");
    }

    #[test]
    fn line_comments_after_the_name_are_ignored() {
        assert!(findings(RULE, "", "func a // b\n  (c: Int) {}").is_empty());
    }

    #[test]
    fn a_fixed_file_has_no_findings() {
        let source = "func  +/* a */<T> (b: T) {}\nfunc\na\t(b: Int) {}";
        for spacing in [
            "no_space",
            "leading_space",
            "trailing_space",
            "leading_trailing_space",
        ] {
            let options = format!("generic_spacing: {spacing}");
            let text = fixed(RULE, &options, source);
            assert!(findings(RULE, &options, &text).is_empty(), "{text}");
        }
    }
}
