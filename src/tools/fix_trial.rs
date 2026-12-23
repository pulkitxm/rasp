struct Group<T> {
    items: Vec<T>,
    is_known_to_fail: bool,
}

pub(super) struct Trial<T> {
    kept: Vec<T>,
    waiting: Vec<Group<T>>,
    refused: Vec<T>,
}

impl<T> Trial<T> {
    pub(super) fn new(items: Vec<T>) -> Self {
        let mut trial = Self {
            kept: Vec::new(),
            waiting: Vec::new(),
            refused: Vec::new(),
        };
        trial.wait_for(items, false);
        trial
    }

    fn wait_for(&mut self, items: Vec<T>, is_known_to_fail: bool) {
        if !items.is_empty() {
            self.waiting.push(Group {
                items,
                is_known_to_fail,
            });
        }
    }

    pub(super) fn next(&self) -> Option<(&[T], &[T])> {
        let group = self.waiting.last()?;
        Some((&self.kept, &group.items))
    }

    pub(super) fn accept(&mut self) {
        let Some(group) = self.waiting.pop() else {
            return;
        };
        self.kept.extend(group.items);
        if self
            .waiting
            .last()
            .is_some_and(|next| next.is_known_to_fail)
        {
            self.reject(|_| 0);
        }
    }

    pub(super) fn reject(&mut self, suspicion: impl Fn(&T) -> u8) {
        let Some(Group { items, .. }) = self.waiting.pop() else {
            return;
        };
        if let Some(next) = self.waiting.last_mut() {
            next.is_known_to_fail = false;
        }
        if items.len() < 2 {
            self.refused.extend(items);
            return;
        }
        let highest = items.iter().map(&suspicion).max();
        let (mut suspects, mut others): (Vec<T>, Vec<T>) = items
            .into_iter()
            .partition(|item| Some(suspicion(item)) == highest);
        if others.is_empty() {
            let rest = suspects.split_off(suspects.len().div_ceil(2));
            others = std::mem::replace(&mut suspects, rest);
        }
        self.wait_for(suspects, true);
        self.wait_for(others, false);
    }

    pub(super) fn into_refused_and_open(self) -> (Vec<T>, Vec<T>) {
        let open = self.waiting.into_iter().flat_map(|group| group.items);
        (self.refused, open.collect())
    }
}

#[cfg(test)]
mod tests {
    use super::Trial;

    struct Outcome {
        kept: Vec<u32>,
        refused: Vec<u32>,
        failures: usize,
        runs: usize,
    }

    fn narrowed(
        count: u32,
        breaks: impl Fn(&[u32]) -> bool,
        suspicion: impl Fn(&u32) -> u8,
    ) -> Outcome {
        let mut trial = Trial::new((0..count).collect());
        let (mut runs, mut failures) = (0, 0);
        while let Some((kept, group)) = trial.next() {
            let tried: Vec<u32> = kept.iter().chain(group).copied().collect();
            runs += 1;
            if breaks(&tried) {
                failures += 1;
                trial.reject(&suspicion);
            } else {
                trial.accept();
            }
        }
        let mut kept = trial.kept.clone();
        kept.sort_unstable();
        Outcome {
            kept,
            refused: trial.into_refused_and_open().0,
            failures,
            runs,
        }
    }

    #[test]
    fn only_the_item_that_breaks_is_refused() {
        for count in 1..70 {
            for bad in 0..count {
                let expected: Vec<u32> = (0..count).filter(|item| *item != bad).collect();
                let halvings = count.next_power_of_two().ilog2() as usize;
                for blamed in [bad, (bad + 7) % count] {
                    let outcome = narrowed(
                        count,
                        |tried| tried.contains(&bad),
                        |item| u8::from(*item == blamed),
                    );
                    assert_eq!(
                        (outcome.kept, outcome.refused),
                        (expected.clone(), vec![bad])
                    );
                    assert!(outcome.failures <= halvings + 2, "{count} {bad} {blamed}");
                    assert!(outcome.runs <= 2 * halvings + 3, "{count} {bad} {blamed}");
                }
            }
        }
    }

    #[test]
    fn several_items_that_break_are_all_refused() {
        let outcome = narrowed(40, |tried| tried.iter().any(|item| item % 13 == 5), |_| 0);
        assert_eq!(outcome.kept.len(), 37);
        assert_eq!(outcome.refused, [5, 18, 31]);
    }

    #[test]
    fn two_items_that_only_break_together_lose_one_of_them() {
        let breaks = |tried: &[u32]| tried.contains(&3) && tried.contains(&11);
        let outcome = narrowed(16, breaks, |_| 0);
        assert_eq!((outcome.kept.len(), outcome.refused), (15, vec![11]));
    }

    #[test]
    fn a_trial_that_ends_early_names_what_it_did_not_settle() {
        let mut trial = Trial::new(vec![1, 2, 3, 4]);
        trial.reject(|_| 0);
        trial.accept();
        trial.reject(|_| 0);
        assert_eq!(trial.next().map(|(kept, _)| kept), Some([1, 2].as_slice()));
        assert_eq!(trial.into_refused_and_open(), (vec![3], vec![4]));
        assert!(Trial::<u8>::new(Vec::new()).next().is_none());
    }
}
