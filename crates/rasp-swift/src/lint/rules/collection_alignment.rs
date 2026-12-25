use unicode_segmentation::UnicodeSegmentation;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ArrayElementListSyntax, DictionaryElementListSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("collection_alignment", check).opt_in();

const REASON: &str = "All elements in a collection literal should be vertically aligned";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let aligns_colons = options.bool("align_colons", false);
    for list in file.nodes::<ArrayElementListSyntax<'_>>() {
        let starts = list.iter().map(|element| element.start_position());
        check_alignment(file, starts, report);
    }
    for list in file.nodes::<DictionaryElementListSyntax<'_>>() {
        let starts = list.iter().map(|element| {
            if aligns_colons {
                element.colon().start_position()
            } else {
                element.start_position()
            }
        });
        check_alignment(file, starts, report);
    }
}

fn check_alignment(
    file: &File<'_>,
    starts: impl Iterator<Item = usize>,
    report: &mut Report<'_, '_>,
) {
    let mut first_column = None;
    let mut previous_line = 0;
    for start in starts {
        let line = file.line_number(start);
        if line > previous_line {
            let before = file.source.get(file.line_start(start)..start);
            let column = before.map_or(0, |text| text.graphemes(true).count());
            if column != *first_column.get_or_insert(column) {
                report.at(start, REASON);
            }
        }
        previous_line = line;
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "collection_alignment";

    #[test]
    fn colons_can_be_aligned() {
        let source = "[\n  a: 1,\n  bcd↓: 2,\n  e  ↓: 3\n]";
        assert_marked(RULE, "{align_colons: true}", source);
        assert_marked(RULE, "", "[\n  a: 1,\n  bcd: 2,\n ↓e: 3\n]");
    }

    #[test]
    fn only_the_first_element_of_a_line_counts() {
        assert_marked(RULE, "", "[a, b,\n c, d,\n  ↓e, f]");
    }

    #[test]
    fn columns_are_visible_characters() {
        assert_marked(
            RULE,
            "",
            "f(\"e\u{301}…\", [a,\n         b,\n          ↓c])",
        );
    }
}
