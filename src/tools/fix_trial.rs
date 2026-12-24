use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Suspicion {
    None,
    Package,
    File,
}

pub(super) trait Item {
    fn file(&self) -> &str;
}

struct Group<T> {
    items: Vec<T>,
    failed: Option<Suspicion>,
}

pub(super) struct Trial<T> {
    kept: Vec<T>,
    waiting: Vec<Group<T>>,
    refused: Vec<T>,
}

pub(super) struct Settled<T> {
    pub(super) kept: Vec<T>,
    pub(super) refused: Vec<T>,
    pub(super) open: Vec<T>,
}

fn later_half_of_each_file<T: Item>(
    items: Vec<T>,
    is_suspect: impl Fn(&T) -> bool,
) -> (Vec<T>, Vec<T>) {
    let mut left: HashMap<String, (usize, usize)> = HashMap::new();
    for item in items.iter().filter(|item| is_suspect(item)) {
        left.entry(item.file().to_owned()).or_default().0 += 1;
    }
    items.into_iter().partition(|item| {
        let Some((count, seen)) = left.get_mut(item.file()) else {
            return false;
        };
        *seen += 1;
        *seen * 2 > *count
    })
}

impl<T: Item> Trial<T> {
    pub(super) fn new(items: Vec<T>) -> Self {
        let mut trial = Self {
            kept: Vec::new(),
            waiting: Vec::new(),
            refused: Vec::new(),
        };
        trial.wait_for(items, None);
        trial
    }

    fn wait_for(&mut self, items: Vec<T>, failed: Option<Suspicion>) {
        if !items.is_empty() {
            self.waiting.push(Group { items, failed });
        }
    }

    pub(super) fn next(&self) -> Option<(&[T], &[T])> {
        let group = self.waiting.last()?;
        Some((&self.kept, &group.items))
    }

    pub(super) fn leave_out(&mut self, is_left: impl Fn(&T) -> bool) {
        self.kept.retain(|item| !is_left(item));
        for group in &mut self.waiting {
            group.items.retain(|item| !is_left(item));
            group.failed = None;
        }
        self.waiting.retain(|group| !group.items.is_empty());
    }

    pub(super) fn accept(&mut self) {
        let Some(group) = self.waiting.pop() else {
            return;
        };
        self.kept.extend(group.items);
        if let Some(suspicion) = self.waiting.last().and_then(|next| next.failed) {
            self.reject(|_| suspicion);
        }
    }

    pub(super) fn reject(&mut self, suspicion: impl Fn(&T) -> Suspicion) {
        let Some(Group { items, .. }) = self.waiting.pop() else {
            return;
        };
        if let Some(next) = self.waiting.last_mut() {
            next.failed = None;
        }
        if items.len() < 2 {
            self.refused.extend(items);
            return;
        }
        let highest = items.iter().map(&suspicion).max();
        let is_highest = |item: &T| Some(suspicion(item)) == highest;
        let (mut suspects, mut others) = if highest == Some(Suspicion::File) {
            later_half_of_each_file(items, is_highest)
        } else {
            items.into_iter().partition(is_highest)
        };
        if others.is_empty() {
            let rest = suspects.split_off(suspects.len().div_ceil(2));
            others = std::mem::replace(&mut suspects, rest);
        }
        self.wait_for(suspects, highest);
        self.wait_for(others, None);
    }

    pub(super) fn end(self) -> Settled<T> {
        let open = self.waiting.into_iter().flat_map(|group| group.items);
        Settled {
            kept: self.kept,
            refused: self.refused,
            open: open.collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Item, Settled, Suspicion, Trial};

    #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct Fix(String, u32);

    impl Item for Fix {
        fn file(&self) -> &str {
            &self.0
        }
    }

    fn fixes(files: u32, each: u32) -> Vec<Fix> {
        (0..files)
            .flat_map(|file| (0..each).map(move |index| Fix(format!("{file:03}"), index)))
            .collect()
    }

    struct Outcome {
        kept: Vec<Fix>,
        refused: Vec<Fix>,
        failures: usize,
        runs: usize,
    }

    fn narrowed(items: &[Fix], errors_in: impl Fn(&[&Fix]) -> Option<Vec<String>>) -> Outcome {
        let mut trial = Trial::new(items.to_vec());
        let (mut runs, mut failures) = (0, 0);
        while let Some((kept, group)) = trial.next() {
            let tried: Vec<&Fix> = kept.iter().chain(group).collect();
            runs += 1;
            if let Some(files) = errors_in(&tried) {
                failures += 1;
                trial.reject(|fix| {
                    if files.contains(&fix.0) {
                        Suspicion::File
                    } else {
                        Suspicion::None
                    }
                });
            } else {
                trial.accept();
            }
        }
        let Settled {
            mut kept,
            mut refused,
            ..
        } = trial.end();
        kept.sort_unstable();
        refused.sort_unstable();
        Outcome {
            kept,
            refused,
            failures,
            runs,
        }
    }

    fn without(items: &[Fix], bad: &[Fix]) -> Vec<Fix> {
        let good = items.iter().filter(|fix| !bad.contains(fix));
        good.cloned().collect()
    }

    #[test]
    fn only_the_fix_that_breaks_is_refused_wherever_the_error_shows() {
        for (files, each) in [(1, 1), (1, 2), (1, 40), (40, 1), (7, 5), (5, 8)] {
            let items = fixes(files, each);
            let halvings = items.len().next_power_of_two().ilog2() as usize;
            for bad in &items {
                for shown in ["elsewhere", "000", &bad.0] {
                    let outcome = narrowed(&items, |tried| {
                        tried.contains(&bad).then(|| vec![shown.to_owned()])
                    });
                    let bad = std::slice::from_ref(bad);
                    assert_eq!(outcome.kept, without(&items, bad));
                    assert_eq!(outcome.refused, bad);
                    assert!(outcome.failures <= 2 * halvings + 2, "{bad:?} {shown}");
                    assert!(outcome.runs <= 3 * halvings + 3, "{bad:?} {shown}");
                }
            }
        }
    }

    #[test]
    fn files_with_their_own_errors_are_narrowed_at_the_same_time() {
        let items = fixes(16, 8);
        let bad: Vec<Fix> = (0..10)
            .map(|file| Fix(format!("{file:03}"), file * 3 % 8))
            .collect();
        let outcome = narrowed(&items, |tried| {
            let broken = bad.iter().filter(|fix| tried.contains(fix));
            let files: Vec<String> = broken.map(|fix| fix.0.clone()).collect();
            (!files.is_empty()).then_some(files)
        });
        assert_eq!(outcome.kept, without(&items, &bad));
        assert_eq!(outcome.refused, bad);
        assert!(outcome.runs <= 30, "{}", outcome.runs);
        assert!(outcome.failures <= 20, "{}", outcome.failures);
    }

    #[test]
    fn one_fix_that_breaks_every_file_does_not_cost_a_run_for_each() {
        let items = fixes(200, 1);
        let bad = &items[150];
        let every: Vec<String> = items.iter().map(|fix| fix.0.clone()).collect();
        let outcome = narrowed(&items, |tried| tried.contains(&bad).then(|| every.clone()));
        assert_eq!(outcome.refused.as_slice(), std::slice::from_ref(bad));
        assert_eq!(outcome.kept.len(), 199);
        assert!(outcome.runs <= 20, "{}", outcome.runs);
    }

    #[test]
    fn two_fixes_that_only_break_together_lose_one_of_them() {
        let items = fixes(4, 4);
        let pair = [Fix("000".to_owned(), 3), Fix("002".to_owned(), 1)];
        let outcome = narrowed(&items, |tried| {
            pair.iter()
                .all(|fix| tried.contains(&fix))
                .then(|| vec!["001".to_owned()])
        });
        assert_eq!(outcome.kept.len(), 15);
        assert_eq!(outcome.refused.len(), 1);
        assert!(pair.contains(outcome.refused.first().unwrap()));
    }

    #[test]
    fn a_file_that_is_left_out_puts_no_blame_on_the_others() {
        let fix = |file: &str, index| Fix(file.to_owned(), index);
        let items = [fix("a", 1), fix("a", 2), fix("a", 3), fix("b", 1)];
        let mut trial = Trial::new(items.to_vec());
        trial.reject(|_| Suspicion::Package);
        trial.leave_out(|item| item.0 == "a");
        assert_eq!(trial.next().map(|(_, group)| group), items.get(3..));
        trial.accept();
        let Settled { kept, refused, .. } = trial.end();
        assert_eq!(kept.as_slice(), &items[3..]);
        assert_eq!(refused, []);
    }

    #[test]
    fn a_trial_that_ends_early_names_what_it_did_not_settle() {
        let items = fixes(1, 4);
        let mut trial = Trial::new(items.clone());
        trial.reject(|_| Suspicion::None);
        trial.accept();
        trial.reject(|_| Suspicion::None);
        assert_eq!(trial.next().map(|(kept, _)| kept), items.get(..2));
        let Settled { refused, open, .. } = trial.end();
        assert_eq!(refused.as_slice(), &items[2..3]);
        assert_eq!(open.as_slice(), &items[3..]);
        assert!(Trial::<Fix>::new(Vec::new()).next().is_none());
    }
}
