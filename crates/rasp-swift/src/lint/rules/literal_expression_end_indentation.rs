use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ArrayExprSyntax, DictionaryElementListSyntax, DictionaryExprSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("literal_expression_end_indentation", check).opt_in();

const REASON: &str = "Array and dictionary literal end should have the same indentation as the \
                      line that started it";

struct Literal {
    open: usize,
    first: usize,
    last: usize,
    close: usize,
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let arrays = file.nodes::<ArrayExprSyntax<'_>>().filter_map(|array| {
        Some(Literal {
            open: array.start_position(),
            first: array.elements().first()?.start_position(),
            last: array.elements().last()?.start_position(),
            close: array.right_square().start_position(),
        })
    });
    let dictionaries = file
        .nodes::<DictionaryExprSyntax<'_>>()
        .filter_map(|dictionary| {
            let elements = dictionary
                .content()
                .as_::<DictionaryElementListSyntax<'_>>()?;
            Some(Literal {
                open: dictionary.start_position(),
                first: elements.first()?.start_position(),
                last: elements.last()?.value().start_position(),
                close: dictionary.right_square().start_position(),
            })
        });
    for literal in arrays.chain(dictionaries) {
        check_literal(file, &literal, report);
    }
}

fn check_literal(file: &File<'_>, literal: &Literal, report: &mut Report<'_, '_>) {
    let line = |position| file.line_number(position);
    if line(literal.open) == line(literal.first) || line(literal.last) == line(literal.close) {
        return;
    }
    let expected = file.indentation(literal.open);
    let start = file.line_start(literal.close);
    if expected.len() == literal.close - start {
        return;
    }
    let actual = file.source[start..literal.close].chars().count();
    report.at(
        literal.close,
        format!(
            "{REASON}; expected indentation of {}, got {actual}",
            expected.len()
        ),
    );
    if start + file.indentation(literal.close).len() == literal.close {
        report.edit(literal.close, start..literal.close, expected);
    } else {
        let position = literal.close;
        report.edit(position, position..position, format!("\n{expected}"));
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions, violations};

    const RULE: &str = "literal_expression_end_indentation";

    #[test]
    fn a_fix_copies_the_indentation_of_the_first_line() {
        let source = "\ta([\n\t\tb\n])\n\tc = [\n\t\td: e(\n\t\t\tf)]\n";
        assert_eq!(positions(RULE, source), [(3, 1), (6, 6)]);
        assert_eq!(
            fixed(RULE, source),
            "\ta([\n\t\tb\n\t])\n\tc = [\n\t\td: e(\n\t\t\tf)\n\t]\n"
        );
    }

    #[test]
    fn the_reason_names_both_indentations() {
        let found = violations(RULE, "", "  a = [\n    b,\n    \u{e9}(\n    c)]\n");
        assert_eq!(
            found[0].reason,
            "Array and dictionary literal end should have the same indentation as the line that \
             started it; expected indentation of 2, got 6"
        );
    }

    #[test]
    fn literals_need_an_element_on_a_line_of_its_own() {
        assert_eq!(positions(RULE, "a = [b,\n  c\n  ]\nd = [\n  ]\n"), []);
    }
}
