use crate::ast::{Data, Id};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::typing::is_exhaustive_enum;
use crate::lint::pmd::{File, Violation, tree};

const NOT_EXHAUSTIVE: Kind = ("NonExhaustiveSwitch", 3);

pub fn not_exhaustive(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Data::Switch { cases, .. } = &node.data else {
            continue;
        };
        let is_complete = |label: &Id| {
            matches!(
                file.data(*label),
                Data::DefaultCaseLabel | Data::PatternCaseLabel { .. }
            )
        };
        let is_covered = cases.iter().any(|case| {
            matches!(file.data(*case), Data::Case { labels, .. } if labels.iter().any(is_complete))
        });
        if !cases.is_empty() && !is_covered && !is_exhaustive_enum(file, id) {
            let message = "Switch statements or expressions should be exhaustive, add a default case (or missing enum branches)";
            report(
                file,
                found,
                NOT_EXHAUSTIVE,
                tree::location(file, id),
                message,
            );
        }
    }
}
