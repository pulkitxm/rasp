use super::Rule;
use crate::lint::file::File;
use crate::lint::layout::newlines;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    CodeBlockItemListSyntax, MemberBlockItemListSyntax, Syntax, SyntaxCollection, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("let_var_whitespace", check).opt_in();

const REASON: &str =
    "Variable declarations should be separated from other statements by a blank line";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for list in file.nodes::<CodeBlockItemListSyntax<'_>>() {
        if !is_in_body(*list) {
            check_items(list.iter().map(|entry| (*entry, entry.item())), report);
        }
    }
    for list in file.nodes::<MemberBlockItemListSyntax<'_>>() {
        check_items(list.iter().map(|entry| (*entry, *entry.decl())), report);
    }
}

fn is_in_body(list: Syntax<'_>) -> bool {
    list.ancestors()
        .find_map(|ancestor| match ancestor.kind() {
            SyntaxKind::MemberBlock => Some(false),
            SyntaxKind::AccessorBlock | SyntaxKind::ClosureExpr | SyntaxKind::CodeBlock => {
                Some(true)
            }
            _ => None,
        })
        .unwrap_or(false)
}

fn check_items<'a>(
    items: impl Iterator<Item = (Syntax<'a>, Syntax<'a>)>,
    report: &mut Report<'_, '_>,
) {
    let mut previous = None;
    for (entry, item) in items {
        let is_variable = is_variable(item);
        if let (Some(before), Some(current)) = (previous, is_variable)
            && before != current
            && newlines(entry.leading_trivia()) < 2
        {
            report.at(entry.start_position(), REASON);
        }
        previous = is_variable;
    }
}

fn is_variable(item: Syntax<'_>) -> Option<bool> {
    match item.kind() {
        SyntaxKind::MacroExpansionDecl | SyntaxKind::MacroExpansionExpr => None,
        kind => Some(kind == SyntaxKind::VariableDecl),
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "let_var_whitespace";

    #[test]
    fn bodies_are_free_but_types_inside_are_not() {
        assert_marked(
            RULE,
            "",
            "func a() {\n  let b = 1\n  struct C {\n    let d = 1\n    ↓init() {}\n  }\n}",
        );
        assert_marked(RULE, "", "a {\n  let b = 1\n  c()\n}\n↓let d = 1");
    }

    #[test]
    fn a_line_with_a_comment_is_enough() {
        assert_marked(RULE, "", "let a = 1\n// b\nc()\n\nlet d = 1 // d\n↓c()");
    }

    #[test]
    fn conditional_blocks_are_statements() {
        assert_marked(
            RULE,
            "",
            "let a = 1\n↓#if B\nc()\n↓let d = 1\n#endif\nc()\n#e()\nlet f = 1",
        );
    }
}
