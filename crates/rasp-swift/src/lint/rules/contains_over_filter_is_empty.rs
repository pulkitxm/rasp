use super::Rule;
use crate::lint::calls::called_before;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::MemberAccessExprSyntax;

pub const RULE: Rule = Rule::warning("contains_over_filter_is_empty", check).opt_in();

const REASON: &str = "Prefer `contains` over using `filter(where:).isEmpty`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for access in file.nodes::<MemberAccessExprSyntax<'_>>() {
        if access.decl_name().base_name().text() == "isEmpty"
            && called_before(access, "filter").is_some()
        {
            report.at(access.start_position(), REASON);
        }
    }
}
