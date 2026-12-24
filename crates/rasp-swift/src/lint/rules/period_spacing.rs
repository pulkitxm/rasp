use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("period_spacing", check).opt_in();

const REASON: &str = "Periods should not be followed by more than one space";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for comment in &file.comments {
        for (index, _) in comment.text.match_indices('.') {
            let after = comment.text.get(index + 1..).unwrap_or_default();
            let blanks = after.len() - after.trim_start_matches([' ', '\t']).len();
            if blanks > 1 {
                let start = comment.start + index + 2;
                report.at(start, REASON);
                report.edit(start, start..start + blanks - 1, "");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    const RULE: &str = "period_spacing";

    #[test]
    fn only_comments_are_changed() {
        assert_eq!(
            fixed(RULE, "a(\"b.  c\") // é.  B.\t \tC.\n/* D.\n   E..  F */"),
            "a(\"b.  c\") // é. B.\tC.\n/* D.\n   E.. F */"
        );
    }
}
