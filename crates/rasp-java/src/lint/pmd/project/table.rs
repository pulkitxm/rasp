use std::sync::LazyLock;

use super::Entry;

const QUICKSTART: &str = include_str!("../../../../data/quickstart.txt");

pub(super) static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    include_str!("../../../../data/rules.txt")
        .lines()
        .filter_map(entry)
        .collect()
});

pub(super) fn quickstart() -> impl Iterator<Item = &'static str> {
    QUICKSTART.lines()
}

fn entry(line: &'static str) -> Option<Entry> {
    let mut words = line.split(' ');
    Some(Entry {
        category: words.next()?,
        name: words.next()?,
        priority: words.next()?.parse().ok()?,
        target: words.next().filter(|target| *target != "-"),
        is_deprecated: words.next()? == "deprecated",
    })
}

#[cfg(test)]
mod tests {
    use super::{ENTRIES, quickstart};

    #[test]
    fn every_line_is_a_rule() {
        assert_eq!(ENTRIES.len(), 328);
        assert_eq!(
            ENTRIES.iter().filter(|entry| entry.is_deprecated).count(),
            28
        );
        assert_eq!(
            ENTRIES
                .iter()
                .filter(|entry| entry.target.is_some())
                .count(),
            15
        );
        assert!(
            ENTRIES
                .iter()
                .all(|entry| (1..=5).contains(&entry.priority))
        );
        assert_eq!(quickstart().count(), 122);
        for name in quickstart() {
            let is_listed = |entry: &&super::Entry| entry.name == name && entry.target.is_none();
            assert_eq!(ENTRIES.iter().filter(is_listed).count(), 1, "{name}");
        }
    }
}
