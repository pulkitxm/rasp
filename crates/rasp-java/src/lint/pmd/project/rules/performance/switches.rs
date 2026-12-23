use std::cell::OnceCell;
use std::collections::BTreeMap;

use crate::ast::{Data, Flags, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::types::{ClassId, Ty};
use crate::lint::pmd::typing::{Enums, declared_nodes, is_exhaustive_enum};
use crate::lint::pmd::{File, Violation, tree};

const RULE: Kind = ("TooFewBranchesForSwitch", 3);

pub(super) fn too_few_branches(options: &mut Options<'_>) -> Check {
    let least = options.number("minimumNumberCaseForASwitch", 3);
    Box::new(move |file, found| check(file, least, found))
}

fn check(file: &File<'_>, least: usize, found: &mut Vec<Violation>) {
    let enums = OnceCell::new();
    let classes = OnceCell::new();
    for (id, node) in file.nodes() {
        let (Data::Switch { selector, cases } | Data::SwitchExpression { selector, cases }) =
            &node.data
        else {
            continue;
        };
        if cases.is_empty() || cases.iter().map(|case| labels(file, *case)).sum::<usize>() >= least
        {
            continue;
        }
        let has = |wanted: fn(&Data<'_>) -> bool| {
            cases.iter().any(|case| {
                matches!(file.data(*case), Data::Case { labels, .. }
                    if labels.iter().any(|label| wanted(file.data(*label))))
            })
        };
        let is_reported = has(|label| matches!(label, Data::DefaultCaseLabel))
            || !has(|label| matches!(label, Data::PatternCaseLabel { .. }))
                && !is_closed(file, &classes, *selector)
                && !is_exhaustive_enum(file, enums.get_or_init(|| Enums::new(file)), id);
        if is_reported {
            let message = "A switch with less than three branches is inefficient, use a if statement instead.";
            report(file, found, RULE, tree::location(file, id), message);
        }
    }
}

fn labels(file: &File<'_>, case: Id) -> usize {
    match file.data(case) {
        Data::Case { labels, guard, .. } => labels.len() + usize::from(guard.is_some()),
        _ => 0,
    }
}

fn is_closed(file: &File<'_>, classes: &OnceCell<BTreeMap<ClassId, Id>>, selector: Id) -> bool {
    let types = file.types();
    let ty = types.type_of(tree::strip(file, selector));
    ty == Ty::BOOLEAN
        || types
            .class_of(ty)
            .and_then(|class| {
                let classes = classes.get_or_init(|| declared_nodes(file));
                classes.get(&class).copied()
            })
            .is_some_and(|class| tree::explicit(file, class, Flags::SEALED))
}
