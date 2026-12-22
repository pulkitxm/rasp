use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ArrayExprSyntax, DictionaryElementListSyntax, DictionaryExprSyntax, Syntax, SyntaxCollection,
    TokenSyntax,
};

pub const RULE: Rule = Rule::warning("multiline_literal_brackets", check).opt_in();

const REASON: &str = "Multiline literals should have their surrounding brackets in a new line";

struct Literal<'a> {
    open: TokenSyntax<'a>,
    first: Syntax<'a>,
    last: Syntax<'a>,
    close: TokenSyntax<'a>,
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let arrays = file.nodes::<ArrayExprSyntax<'_>>().filter_map(|array| {
        Some(Literal {
            open: array.left_square(),
            first: *array.elements().first()?.expression(),
            last: *array.elements().last()?.expression(),
            close: array.right_square(),
        })
    });
    let dictionaries = file
        .nodes::<DictionaryExprSyntax<'_>>()
        .filter_map(|dictionary| {
            let elements = dictionary
                .content()
                .as_::<DictionaryElementListSyntax<'_>>()?;
            Some(Literal {
                open: dictionary.left_square(),
                first: *elements.first()?.key(),
                last: *elements.last()?.value(),
                close: dictionary.right_square(),
            })
        });
    for literal in arrays.chain(dictionaries) {
        let open = file.line_number(literal.open.start_position());
        let close = file.line_number(literal.close.start_position());
        if open == close {
            continue;
        }
        if file.line_number(literal.first.start_position()) == open {
            report.at(literal.first.start_position(), REASON);
        }
        let end = literal.last.end_position_before_trailing_trivia();
        if file.line_number(end) == close {
            report.at(literal.close.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "multiline_literal_brackets";

    #[test]
    fn elements_may_share_the_line_of_a_bracket_in_short_literals() {
        assert_marked(RULE, "", "a = [b, c]\nd = [\n  e: f, g: h\n]\ni = [:]");
        assert_marked(RULE, "", "a = [↓b {\n  c\n}↓]");
    }
}
