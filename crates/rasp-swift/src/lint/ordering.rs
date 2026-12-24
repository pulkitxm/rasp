use serde_yaml_ng::Value;

use super::options::{Options, strings};

pub trait Ordered: Copy + PartialEq + 'static {
    const ALL: &'static [Self];

    fn name(self) -> &'static str;
}

pub struct Misplaced<T> {
    pub position: usize,
    pub kind: T,
    pub expected: Vec<T>,
}

impl<T: Ordered> Misplaced<T> {
    pub fn reason(&self, container: &str) -> String {
        let name = self.kind.name();
        let article = if name.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "An"
        } else {
            "A"
        };
        let expected: Vec<_> = self.expected.iter().map(|kind| kind.name()).collect();
        let expected = expected.join(",");
        format!("{article} '{name}' should not be placed amongst the {container} '{expected}'")
    }
}

pub fn misplaced<T: Ordered>(members: &[(T, usize)], order: &[Vec<T>]) -> Vec<Misplaced<T>> {
    let mut found = Vec::new();
    let mut start = 0;
    for expected in order {
        let last = members
            .iter()
            .rposition(|(kind, _)| expected.contains(kind));
        let Some(last) = last.filter(|last| *last >= start) else {
            continue;
        };
        for (kind, position) in members.iter().take(last).skip(start) {
            if !expected.contains(kind) {
                found.push(Misplaced {
                    position: *position,
                    kind: *kind,
                    expected: expected.clone(),
                });
            }
        }
        start = last + 1;
    }
    found
}

pub fn configured_order<T: Ordered>(options: &Options) -> Option<Vec<Vec<T>>> {
    let order = read_order(options);
    if order.is_none() {
        options.reject("order");
    }
    order
}

fn read_order<T: Ordered>(options: &Options) -> Option<Vec<Vec<T>>> {
    let groups = match options.get("order") {
        None => return Some(T::ALL.iter().map(|kind| vec![*kind]).collect()),
        Some(Value::Sequence(groups)) => groups.iter().map(strings).collect::<Option<Vec<_>>>()?,
        Some(group) => vec![strings(group)?],
    };
    groups
        .iter()
        .map(|names| names.iter().map(|name| named(name)).collect())
        .collect()
}

fn named<T: Ordered>(name: &str) -> Option<T> {
    T::ALL.iter().copied().find(|kind| kind.name() == name)
}

#[cfg(test)]
mod tests {
    use super::{Ordered, misplaced};

    impl Ordered for char {
        const ALL: &'static [Self] = &['a', 'b', 'c'];

        fn name(self) -> &'static str {
            match self {
                'a' => "a",
                'b' => "b",
                _ => "c",
            }
        }
    }

    fn positions(kinds: &str) -> Vec<usize> {
        let kinds: Vec<_> = kinds.chars().zip(0..).collect();
        misplaced(&kinds, &[vec!['a'], vec!['b'], vec!['c']])
            .iter()
            .map(|misplaced| misplaced.position)
            .collect()
    }

    #[test]
    fn kinds_before_the_last_of_an_earlier_group_are_misplaced() {
        assert!(positions("aabbcc").is_empty());
        assert_eq!(positions("bacb"), [0, 2]);
        assert_eq!(positions("cab"), [0]);
        assert_eq!(positions("cbb"), [0]);
    }
}
