use std::cmp::Reverse;
use std::collections::HashMap;

use crate::outline::Statement;

#[derive(Debug)]
struct Place {
    begin: usize,
    end: usize,
    outer: Option<usize>,
    items: Vec<usize>,
}

#[derive(Debug)]
pub(crate) struct NestedStatements {
    places: Vec<Place>,
}

impl NestedStatements {
    pub(crate) fn new<'a>(items: impl IntoIterator<Item = (usize, Statement<'a>)>) -> Self {
        let mut by_statement: HashMap<u32, Place> = HashMap::new();
        for (item, statement) in items {
            let place = by_statement.entry(statement.node.id());
            let place = place.or_insert_with(|| Place {
                begin: statement.range.begin_pos(),
                end: statement.range.end_pos(),
                outer: None,
                items: Vec::new(),
            });
            place.items.push(item);
        }
        let mut places: Vec<_> = by_statement.into_values().collect();
        places.sort_unstable_by_key(|place| (place.begin, Reverse(place.end), place.items[0]));
        let mut around: Vec<usize> = Vec::new();
        for index in 0..places.len() {
            let end = places[index].end;
            while around.pop_if(|outer| places[*outer].end < end).is_some() {}
            places[index].outer = around.last().copied();
            around.push(index);
        }
        Self { places }
    }

    pub(crate) fn outermost(&self) -> Vec<Vec<usize>> {
        let all = (0..self.places.len()).collect::<Vec<_>>();
        self.trees(&all, None)
    }

    pub(crate) fn items(&self, places: &[usize]) -> Vec<usize> {
        let items = places.iter().flat_map(|&place| &self.places[place].items);
        items.copied().collect()
    }

    pub(crate) fn split(&self, places: &[usize]) -> Vec<Vec<usize>> {
        let [first, rest @ ..] = places else {
            return Vec::new();
        };
        if rest.is_empty() {
            return Vec::new();
        }
        let mut sizes: HashMap<usize, usize> = HashMap::new();
        for &place in places.iter().rev() {
            let size = sizes.entry(place).or_default();
            *size += self.places[place].items.len();
            let size = *size;
            if let Some(outer) = self.places[place].outer {
                *sizes.entry(outer).or_default() += size;
            }
        }
        let half = sizes[first] / 2;
        let heaviest = places.iter().rfind(|place| sizes[place] > half);
        match heaviest.filter(|place| *place != first) {
            None => {
                let mut parts = vec![vec![*first]];
                parts.extend(self.trees(rest, Some(*first)));
                parts
            }
            Some(&heaviest) => {
                let end = self.places[heaviest].end;
                let (inside, outside) = places
                    .iter()
                    .partition(|place| **place >= heaviest && self.places[**place].end <= end);
                vec![outside, inside]
            }
        }
    }

    fn trees(&self, places: &[usize], outer: Option<usize>) -> Vec<Vec<usize>> {
        let mut trees: Vec<Vec<usize>> = Vec::new();
        for &place in places {
            match trees.last_mut() {
                Some(tree) if self.places[place].outer != outer => tree.push(place),
                _ => trees.push(vec![place]),
            }
        }
        trees
    }
}

#[cfg(test)]
mod tests {
    use super::{NestedStatements, Place};

    fn nested(places: &[(usize, usize, Option<usize>)]) -> NestedStatements {
        let place = |(item, &(begin, end, outer))| Place {
            begin,
            end,
            outer,
            items: vec![item],
        };
        NestedStatements {
            places: places.iter().enumerate().map(place).collect(),
        }
    }

    #[test]
    fn a_chain_is_halved_and_siblings_are_taken_apart() {
        let chain = nested(&[
            (0, 80, None),
            (10, 70, Some(0)),
            (20, 60, Some(1)),
            (30, 50, Some(2)),
        ]);
        assert_eq!(chain.outermost(), [[0, 1, 2, 3]]);
        assert_eq!(chain.split(&[0, 1, 2, 3]), [vec![0], vec![1, 2, 3]]);
        let siblings = nested(&[
            (0, 80, None),
            (10, 20, Some(0)),
            (12, 14, Some(1)),
            (30, 40, Some(0)),
            (90, 95, None),
        ]);
        assert_eq!(siblings.outermost(), [vec![0, 1, 2, 3], vec![4]]);
        assert_eq!(
            siblings.split(&[0, 1, 2, 3]),
            [vec![0], vec![1, 2], vec![3]]
        );
        assert!(siblings.split(&[4]).is_empty());
    }
}
