/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

const OPTIONAL: &[&str] = &[
    "optional",
    "optional_type",
    "optional.none",
    "optional.of",
    "optional.ofNonZeroValue",
    "optMap",
    "optFlatMap",
    "optSelect",
];
const HIDDEN: &[&str] = &["__not_strictly_false__", "_in_", "in"];
const MACROS: &[&str] = &["has", "all", "exists", "exists_one", "map", "filter"];
const TYPES: &[&str] = &[
    "bool",
    "bytes",
    "double",
    "google.protobuf.Duration",
    "int",
    "list",
    "map",
    "null_type",
    "string",
    "google.protobuf.Timestamp",
    "type",
    "uint",
];
const MAX_CELLS: usize = 64 * 64;

#[derive(Debug, Clone)]
pub(super) struct Catalog {
    names: Vec<String>,
}

fn distance(first: &str, second: &str) -> Option<usize> {
    let (first, second): (Vec<char>, Vec<char>) =
        (first.chars().collect(), second.chars().collect());
    let (rows, columns) = (first.len(), second.len());
    if rows == 0 || columns == 0 {
        return Some(rows.max(columns));
    }
    if rows.max(columns) >= 16 && rows.max(columns) * 2 >= rows.min(columns) * 3 {
        return Some(rows.abs_diff(columns));
    }
    if rows * columns > MAX_CELLS {
        return None;
    }
    let threshold = rows.max(columns).checked_div(3)?;
    let mut older: Vec<usize> = Vec::new();
    let mut before: Vec<usize> = (0..=columns).collect();
    for (row, left) in first.iter().enumerate() {
        let mut line = vec![row + 1];
        for (column, right) in second.iter().enumerate() {
            let cost = usize::from(left != right);
            let mut best = (*before.get(column + 1)? + 1).min(*line.last()? + 1);
            best = best.min(*before.get(column)? + cost);
            if row > 0
                && column > 0
                && second.get(column - 1) == Some(left)
                && first.get(row - 1) == Some(right)
            {
                best = best.min(*older.get(column - 1)? + 1);
            }
            line.push(best);
        }
        if line.iter().min().is_none_or(|least| *least > threshold) {
            return None;
        }
        older = std::mem::replace(&mut before, line);
    }
    before.last().copied()
}

fn limit(size: usize) -> usize {
    match size {
        0..=3 => 1,
        4..=8 => 2,
        _ => size.checked_div(3).unwrap_or_default(),
    }
}

fn shortest(mut names: Vec<&str>) -> Vec<&str> {
    names.sort_by_key(|name| (name.len(), *name));
    names.dedup();
    names.truncate(2);
    names
}

impl Catalog {
    pub(super) fn new<'n>(names: impl Iterator<Item = &'n str>) -> Self {
        let fixed = [OPTIONAL, HIDDEN, MACROS, TYPES].concat();
        Self {
            names: names.chain(fixed).map(str::to_owned).collect(),
        }
    }

    fn find<'n>(&'n self, name: &'n str) -> Vec<&'n str> {
        if name.is_empty() {
            return Vec::new();
        }
        if self.names.iter().any(|known| known == name) {
            return vec![name];
        }
        let dotted = name.contains('.');
        let names = self.names.iter().map(String::as_str);
        let near = names.filter(|known| known.contains('.') == dotted);
        let found: Vec<(usize, &str)> = near
            .clone()
            .filter_map(|known| Some((distance(name, known)?, known)))
            .filter(|(size, _)| *size <= limit(name.len()))
            .collect();
        if let Some(least) = found.iter().map(|(size, _)| *size).min() {
            let best = found.into_iter().filter(|(size, _)| *size == least);
            return shortest(best.map(|(_, known)| known).collect());
        }
        if name.len() < 2 {
            return Vec::new();
        }
        shortest(near.filter(|known| known.starts_with(name)).collect())
    }

    pub(super) fn is_related(&self, name: &str) -> bool {
        !self.find(name).is_empty()
    }

    pub(super) fn suggestion(&self, name: &str) -> String {
        let option = |found: &str| OPTIONAL.contains(&found);
        match self.find(name).as_slice() {
            [only] if *only == name && option(only) => {
                " (enable with `cel.OptionalTypes()`)".to_owned()
            }
            [only] if option(only) => {
                format!(" (did you mean '{only}'?, enable with `cel.OptionalTypes()`)")
            }
            [only] if *only != name => format!(" (did you mean '{only}'?)"),
            [first, second, ..] => format!(" (did you mean '{first}' or '{second}'?)"),
            _ => String::new(),
        }
    }
}
