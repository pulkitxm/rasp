use super::Rule;
use crate::lint::calls::{as_call, called_member};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::MemberAccessExprSyntax;

pub const RULE: Rule = Rule::warning("is_disjoint", check);

const REASON: &str = "Prefer using `Set.isDisjoint(with:)` over `Set.intersection(_:).isEmpty`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for access in file.nodes::<MemberAccessExprSyntax<'_>>() {
        if access.decl_name().base_name().text() != "isEmpty" {
            continue;
        }
        let name = access
            .base()
            .and_then(as_call)
            .and_then(called_member)
            .filter(|name| name.text() == "intersection");
        if let Some(name) = name {
            report.at(name.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    #[test]
    fn looks_through_one_pair_of_parentheses() {
        assert_eq!(
            positions("is_disjoint", "(a.intersection(b)).isEmpty"),
            [(1, 4)]
        );
        assert!(positions("is_disjoint", "a.intersection(b)?.isEmpty").is_empty());
    }
}
