use std::collections::BTreeSet;

use rustc_hash::FxHashMap;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ConditionElementListSyntax, IfExprSyntax, SwitchCaseItemSyntax, SwitchCaseLabelSyntax,
    SwitchCaseListSyntax, SwitchCaseSyntax, Syntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::error("duplicate_conditions", check);

const REASON: &str =
    "Duplicate sets of conditions in the same branch instruction should be avoided";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for statement in file.nodes::<IfExprSyntax<'_>>() {
        let is_continuation = statement
            .parent()
            .is_some_and(|parent| parent.is::<IfExprSyntax<'_>>());
        if !is_continuation {
            let branches = std::iter::successors(Some(statement), |branch| {
                branch.else_body()?.as_::<IfExprSyntax<'_>>()
            });
            report_duplicates(
                branches.map(|branch| {
                    (
                        condition_set(file, branch.conditions()),
                        *branch.conditions(),
                    )
                }),
                report,
            );
        }
    }
    for cases in file.nodes::<SwitchCaseListSyntax<'_>>() {
        let items = cases
            .iter()
            .filter_map(|case| {
                case.as_::<SwitchCaseSyntax<'_>>()?
                    .label()
                    .as_::<SwitchCaseLabelSyntax<'_>>()
            })
            .flat_map(|label| label.case_items().iter());
        report_duplicates(items.map(|item| (item_text(file, item), *item)), report);
    }
}

fn report_duplicates<'a, K: Eq + std::hash::Hash>(
    entries: impl Iterator<Item = (K, Syntax<'a>)>,
    report: &mut Report<'_, '_>,
) {
    let mut groups: FxHashMap<K, Vec<Syntax<'a>>> = FxHashMap::default();
    for (key, node) in entries {
        groups.entry(key).or_default().push(node);
    }
    for node in groups
        .into_values()
        .filter(|group| group.len() > 1)
        .flatten()
    {
        report.at(node.start_position(), REASON);
    }
}

fn condition_set<'a>(
    file: &File<'a>,
    conditions: ConditionElementListSyntax<'a>,
) -> BTreeSet<&'a str> {
    conditions
        .iter()
        .map(|element| file.text(element.condition()))
        .collect()
}

fn item_text<'a>(file: &File<'a>, item: SwitchCaseItemSyntax<'a>) -> (&'a str, Option<&'a str>) {
    let condition = item.where_clause().map(|clause| file.text(*clause));
    (file.text(*item.pattern()), condition)
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "duplicate_conditions";

    #[test]
    fn compares_conditions_as_sets() {
        let source = "if a, b {} else if b, a {} else if a, a, b {} else if a {}";
        assert_eq!(positions(RULE, source), [(1, 4), (1, 20), (1, 36)]);
    }

    #[test]
    fn separates_nested_statements() {
        assert!(positions(RULE, "if a {} else { if a {} }").is_empty());
        assert_eq!(
            positions(RULE, "if a { if b {} else if b {} } else if c {}"),
            [(1, 11), (1, 24)]
        );
    }

    #[test]
    fn compares_the_condition_of_a_case() {
        let source =
            "switch x {\ncase 1 where a: f()\ncase 1: f()\ncase 2, 1 where a: f()\ndefault: f()\n}";
        assert_eq!(positions(RULE, source), [(2, 6), (4, 9)]);
    }
}
