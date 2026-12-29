use std::collections::BTreeMap;

pub fn differences<'a>(
    name: &str,
    found: impl Iterator<Item = &'a str>,
    expected: impl Iterator<Item = &'a str>,
) -> Vec<String> {
    let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for line in found {
        counts.entry(line).or_default().0 += 1;
    }
    for line in expected {
        counts.entry(line).or_default().1 += 1;
    }
    counts
        .into_iter()
        .filter(|(_, (found, expected))| found != expected)
        .map(|(line, (found, expected))| {
            format!("{name}: {line} is there {found} times and not {expected}")
        })
        .collect()
}
