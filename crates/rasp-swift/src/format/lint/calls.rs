use super::{Report, is_inside};
use crate::lint::file::File;
use crate::syntax::{
    FunctionCallExprSyntax, MacroExpansionExprSyntax, MemberAccessExprSyntax, Syntax,
    SyntaxCollection, SyntaxKind,
};

const LITERALS: [(&str, &[&str], &str); 3] = [
    (
        "colorLiteral",
        &["red", "green", "blue", "alpha"],
        "replace '#colorLiteral' with a call to an initializer on 'NSColor' or 'UIColor'",
    ),
    (
        "fileLiteral",
        &["resourceName"],
        "replace '#fileLiteral' with a call to a method such as 'Bundle.url(forResource:withExtension:)'",
    ),
    (
        "imageLiteral",
        &["resourceName"],
        "replace '#imageLiteral' with a call to an initializer on 'NSImage' or 'UIImage'",
    ),
];

pub fn no_playground_literals(file: &File<'_>, report: &mut Report) {
    for expansion in file.nodes::<MacroExpansionExprSyntax<'_>>() {
        let name = expansion.macro_name().text();
        let Some((_, labels, message)) = LITERALS.iter().find(|(known, ..)| *known == name) else {
            continue;
        };
        let written = expansion.arguments().iter();
        let written = written.map(|argument| argument.label().map(|label| label.text()));
        if expansion.generic_argument_clause().is_none()
            && expansion.trailing_closure().is_none()
            && expansion.additional_trailing_closures().is_empty()
            && written.eq(labels.iter().map(|label| Some(*label)))
        {
            report.at(expansion.start_position(), *message);
        }
    }
}

pub fn only_one_trailing_closure_argument(file: &File<'_>, report: &mut Report) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let has_closure = call
            .arguments()
            .iter()
            .any(|argument| argument.expression().kind() == SyntaxKind::ClosureExpr);
        if has_closure
            && call.trailing_closure().is_some()
            && !is_inside(*call, &[SyntaxKind::FunctionCallExpr])
        {
            report.at(
                call.start_position(),
                "revise this function call to avoid using both closure arguments and a trailing closure",
            );
        }
    }
}

pub fn replace_for_each_with_for_loop(file: &File<'_>, report: &mut Report) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if !call.arguments().is_empty()
            || call.trailing_closure().is_none()
            || !call.additional_trailing_closures().is_empty()
            || call
                .parent()
                .is_some_and(Syntax::is::<MemberAccessExprSyntax<'_>>)
        {
            continue;
        }
        let Some(member) = call.called_expression().as_::<MemberAccessExprSyntax<'_>>() else {
            continue;
        };
        let name = member.decl_name().base_name();
        if name.text() == "forEach" {
            report.at(
                name.start_position(),
                "replace use of '.forEach { ... }' with for-in loop",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::format::lint::testing::{assert_found, findings};

    #[test]
    fn playground_literals_are_found_by_their_labels() {
        let source = "let a = #colorLiteral(red: 1, green: 1, blue: 1, alpha: 1)\nlet b = #colorLiteral(red: 1, green: 1, alpha: 1, blue: 1)\nlet c = #imageLiteral(resourceName: \"a\")\nlet d = #fileLiteral(resourceName: \"a\") { b }\nlet e = #file\n";
        let lines: Vec<_> = findings("NoPlaygroundLiterals", source)
            .into_iter()
            .map(|(line, column, _)| (line, column))
            .collect();
        assert_eq!(lines, [(1, 9), (3, 9)]);
    }

    #[test]
    fn a_closure_argument_beside_a_trailing_closure_is_found() {
        let source =
            "paint(wall: { a }) { b }\npaint(wall: { a })\npaint(wall: a) { wash({ b }) { c } }\n";
        assert_found(
            "OnlyOneTrailingClosureArgument",
            source,
            &[(
                1,
                1,
                "revise this function call to avoid using both closure arguments and a trailing closure",
            )],
        );
    }

    #[test]
    fn a_for_each_that_ends_a_statement_is_found() {
        let source = "walls.forEach { paint($0) }\nwalls.forEach(paint)\nwalls.forEach { a }.b()\nwalls.map { $0 }.forEach { $0.c.forEach { d } }\n";
        let message = "replace use of '.forEach { ... }' with for-in loop";
        assert_found(
            "ReplaceForEachWithForLoop",
            source,
            &[(1, 7, message), (4, 18, message), (4, 33, message)],
        );
    }
}
