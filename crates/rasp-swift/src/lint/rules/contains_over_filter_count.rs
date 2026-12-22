use super::Rule;
use crate::lint::calls::{called_before, is_zero};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ExprListSyntax, MemberAccessExprSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("contains_over_filter_count", check).opt_in();

const REASON: &str = "Prefer `contains` over comparing `filter(where:).count` to 0";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for elements in file.nodes::<ExprListSyntax<'_>>() {
        let elements: Vec<_> = elements.iter().collect();
        let [counted, operator, limit] = elements[..] else {
            continue;
        };
        if !matches!(file.text(*operator), "==" | "!=" | ">") || !is_zero(limit) {
            continue;
        }
        let filter = counted
            .as_::<MemberAccessExprSyntax<'_>>()
            .filter(|access| access.decl_name().base_name().text() == "count")
            .and_then(|access| called_before(access, "filter"));
        if filter.is_some() {
            report.at(counted.start_position(), REASON);
        }
    }
}
