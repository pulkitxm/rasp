use std::sync::LazyLock;

use rustc_hash::FxHashMap;

const DATA: &str = include_str!("baseline.txt");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaselineTier {
    Limited,
    Newly,
    Widely,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaselineYear {
    Known(u16),
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaselineStatus {
    pub tier: BaselineTier,
    pub year: BaselineYear,
}

pub type Table = FxHashMap<&'static str, BaselineStatus>;

pub static BASELINE_PROPERTIES: LazyLock<Table> = LazyLock::new(|| table("[properties]"));
pub static BASELINE_PROPERTY_VALUES: LazyLock<Table> = LazyLock::new(|| table("[property_values]"));
pub static BASELINE_AT_RULES: LazyLock<Table> = LazyLock::new(|| table("[at_rules]"));
pub static BASELINE_MEDIA_CONDITIONS: LazyLock<Table> =
    LazyLock::new(|| table("[media_conditions]"));
pub static BASELINE_FUNCTIONS: LazyLock<Table> = LazyLock::new(|| table("[functions]"));
pub static BASELINE_SELECTORS: LazyLock<Table> = LazyLock::new(|| table("[selectors]"));

fn table(head: &str) -> Table {
    DATA.lines()
        .skip_while(|line| *line != head)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(entry)
        .collect()
}

fn entry(line: &'static str) -> Option<(&'static str, BaselineStatus)> {
    let (status, name) = line.split_once(' ')?;
    let (tier, year) = status.split_at_checked(1)?;
    let tier = match tier {
        "l" => BaselineTier::Limited,
        "n" => BaselineTier::Newly,
        "w" => BaselineTier::Widely,
        _ => return None,
    };
    let year = match year.parse().ok()? {
        0 => BaselineYear::Unknown,
        year => BaselineYear::Known(year),
    };
    Some((name, BaselineStatus { tier, year }))
}

pub fn find_baseline(table: &Table, name: &str) -> Option<BaselineStatus> {
    table.get(name).copied()
}

pub fn find_property_value_baseline(property: &str, value: &str) -> Option<BaselineStatus> {
    find_baseline(&BASELINE_PROPERTY_VALUES, &format!("{property}:{value}"))
}

#[cfg(test)]
mod tests {
    use super::{
        BASELINE_AT_RULES, BASELINE_FUNCTIONS, BASELINE_MEDIA_CONDITIONS, BASELINE_PROPERTIES,
        BASELINE_PROPERTY_VALUES, BASELINE_SELECTORS, BaselineTier, BaselineYear, DATA,
        find_baseline,
    };

    #[test]
    fn every_line_of_the_data_is_read() {
        let tables = [
            &BASELINE_PROPERTIES,
            &BASELINE_PROPERTY_VALUES,
            &BASELINE_AT_RULES,
            &BASELINE_MEDIA_CONDITIONS,
            &BASELINE_FUNCTIONS,
            &BASELINE_SELECTORS,
        ];
        let read: usize = tables.iter().map(|table| table.len()).sum();
        assert_eq!(read + tables.len(), DATA.lines().count());
        assert!(tables.iter().all(|table| !table.is_empty()));
    }

    #[test]
    fn a_feature_has_its_tier_and_its_year() {
        let found = find_baseline(&BASELINE_PROPERTIES, "-webkit-text-stroke").unwrap();
        assert_eq!(found.tier, BaselineTier::Widely);
        assert_eq!(found.year, BaselineYear::Known(2017));
        assert_eq!(find_baseline(&BASELINE_PROPERTIES, "shop"), None);
    }
}
