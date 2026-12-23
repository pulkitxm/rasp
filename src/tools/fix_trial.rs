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
        let group = Group {
            items,
            is_known_to_fail: false,
        };
        Self {
            kept: Vec::new(),
            waiting: vec![group],
            refused: Vec::new(),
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
            self.reject(true);
        }
    }

    pub(super) fn reject(&mut self, may_split: bool) {
        let Some(mut group) = self.waiting.pop() else {
            return;
        };
        if let Some(next) = self.waiting.last_mut() {
            next.is_known_to_fail = false;
        }
        if !may_split {
            let waiting = self.waiting.drain(..).flat_map(|group| group.items);
            self.refused.extend(group.items.into_iter().chain(waiting));
            return;
        }
        if group.items.len() < 2 {
            self.refused.extend(group.items);
            return;
        }
        let rest = group.items.split_off(group.items.len().div_ceil(2));
        self.waiting.push(Group {
            items: rest,
            is_known_to_fail: true,
        });
        self.waiting.push(Group {
            items: group.items,
            is_known_to_fail: false,
        });
    }

    pub(super) fn refused(&self) -> &[T] {
        &self.refused
    }
}

#[cfg(test)]
mod tests {
    use super::Trial;

    fn narrowed(count: u32, breaks: impl Fn(&[u32]) -> bool) -> (Vec<u32>, Vec<u32>, usize) {
        let mut trial = Trial::new((0..count).collect());
        let mut runs = 0;
        while let Some((kept, group)) = trial.next() {
            let tried: Vec<u32> = kept.iter().chain(group).copied().collect();
            runs += 1;
            if breaks(&tried) {
                trial.reject(true);
            } else {
                trial.accept();
            }
        }
        (trial.kept, trial.refused, runs)
    }

    #[test]
    fn only_the_item_that_breaks_is_refused() {
        for count in 1..70 {
            for bad in 0..count {
                let (mut kept, refused, runs) = narrowed(count, |tried| tried.contains(&bad));
                let expected: Vec<u32> = (0..count).filter(|item| *item != bad).collect();
                kept.sort_unstable();
                assert_eq!((kept, refused), (expected, vec![bad]));
                let halvings = count.next_power_of_two().ilog2() as usize;
                assert!(runs <= 2 * halvings + 1, "{count} {bad} took {runs}");
            }
        }
    }

    #[test]
    fn several_items_that_break_are_all_refused() {
        let (kept, refused, _) = narrowed(40, |tried| tried.iter().any(|item| item % 13 == 5));
        assert_eq!(kept.len(), 37);
        assert_eq!(refused, [5, 18, 31]);
    }

    #[test]
    fn two_items_that_only_break_together_lose_one_of_them() {
        let (kept, refused, _) = narrowed(16, |tried| tried.contains(&3) && tried.contains(&11));
        assert_eq!((kept.len(), refused), (15, vec![11]));
    }

    #[test]
    fn a_trial_that_is_given_up_keeps_what_it_accepted() {
        let mut trial = Trial::new(vec![1, 2, 3, 4]);
        trial.reject(true);
        trial.accept();
        trial.reject(false);
        assert!(trial.next().is_none());
        assert_eq!(trial.kept, [1, 2]);
        assert_eq!(trial.refused(), [3, 4]);
    }
}
