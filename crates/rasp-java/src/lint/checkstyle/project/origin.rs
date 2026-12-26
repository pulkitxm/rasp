use std::collections::BTreeSet;

use super::super::RULES;
use super::filters::is_allowed;
use super::modules::GROUPS;

const ORIGIN: &str = include_str!("../../../../ORIGIN.md");
const TABLE: &str = include_str!("../../../../data/modules.txt");

fn modules() -> BTreeSet<&'static str> {
    let listed = TABLE.lines().filter_map(|line| line.split(' ').next());
    let filters = listed.filter(|name| is_allowed(name, true).is_some());
    let checks = GROUPS.iter().copied().flatten().map(|(name, _)| *name);
    let containers = ["Checker", "TreeWalker"];
    checks
        .chain(filters)
        .chain(RULES)
        .chain(containers)
        .collect()
}

fn rows() -> BTreeSet<&'static str> {
    let table = ORIGIN.split_once("\n## Modules\n");
    let lines = table.map_or("", |(_, table)| table).lines();
    lines
        .filter_map(|line| {
            let mut cells = line.strip_prefix('|')?.split('|').map(str::trim);
            let name = cells.next()?;
            let page = cells.next()?;
            page.starts_with("https://checkstyle.org/").then_some(name)
        })
        .collect()
}

#[test]
fn every_module_of_rasp_has_a_row_in_origin_md() {
    let (modules, rows) = (modules(), rows());
    let missing: Vec<_> = modules.difference(&rows).collect();
    assert!(missing.is_empty(), "ORIGIN.md has no row for {missing:?}");
    let stale: Vec<_> = rows.difference(&modules).collect();
    assert!(stale.is_empty(), "rasp does not have {stale:?}");
}
