use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    FallThroughStmtSyntax, SwitchCaseListSyntax, SwitchCaseSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("no_fallthrough_only", check);

const REASON: &str =
    "Fallthroughs can only be used if the `case` contains at least one other statement";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for list in file.nodes::<SwitchCaseListSyntax<'_>>() {
        let mut cases = list
            .iter()
            .filter_map(|case| case.as_::<SwitchCaseSyntax<'_>>())
            .peekable();
        while let Some(case) = cases.next() {
            let is_before_attribute = cases.peek().is_some_and(|next| next.attribute().is_some());
            if let Some(statement) = only_fallthrough(case)
                && !is_before_attribute
            {
                report.at(statement.start_position(), REASON);
            }
        }
    }
}

fn only_fallthrough(case: SwitchCaseSyntax<'_>) -> Option<FallThroughStmtSyntax<'_>> {
    case.statements().only()?.item().as_()
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "no_fallthrough_only";

    #[test]
    fn an_attribute_on_the_next_case_allows_it() {
        let marked =
            "switch a {\ncase 1: fallthrough\n@unknown case 2: ↓fallthrough\ndefault: b\n}";
        assert_marked(RULE, "", marked);
    }

    #[test]
    fn a_conditional_block_hides_the_next_attribute() {
        let marked = "switch a {\ncase 1: ↓fallthrough\n#if b\n@unknown default: c\n#endif\n}";
        assert_marked(RULE, "", marked);
    }

    #[test]
    fn statements_around_it_allow_it() {
        assert_marked(
            RULE,
            "",
            "switch a { case 1: if b { fallthrough }\ndefault: c }",
        );
    }
}
