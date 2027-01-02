use std::hash::Hash;
use std::time::Instant;

use rustc_hash::FxHashMap;
use similar::DiffOp;
use similar::algorithms::{self, Capture, Compact, Replace};

#[must_use]
pub fn myers<T: Hash + Eq>(old: &[T], new: &[T], deadline: Option<Instant>) -> Vec<DiffOp> {
    let [old, new] = numbered([old, new]);
    between(&old, &new, deadline)
}

#[must_use]
pub fn patience<T: Hash + Eq>(old: &[T], new: &[T]) -> Vec<DiffOp> {
    let [old, new] = numbered([old, new]);
    let mut hook = Compact::new(Replace::new(Capture::new()), &old[..], &new[..]);
    let (all_old, all_new) = (0..old.len(), 0..new.len());
    let Ok(()) = algorithms::patience::diff(&mut hook, &old[..], all_old, &new[..], all_new);
    hook.into_inner().into_inner().into_ops()
}

pub(crate) fn between(old: &[u32], new: &[u32], deadline: Option<Instant>) -> Vec<DiffOp> {
    let mut hook = Compact::new(Replace::new(Capture::new()), old, new);
    let (all_old, all_new) = (0..old.len(), 0..new.len());
    let Ok(()) = algorithms::myers::diff_deadline(&mut hook, old, all_old, new, all_new, deadline);
    hook.into_inner().into_inner().into_ops()
}

pub(crate) fn numbered<T: Hash + Eq, const N: usize>(texts: [&[T]; N]) -> [Vec<u32>; N] {
    let mut numbers = FxHashMap::default();
    texts.map(|lines| {
        let number = |line| {
            let next = numbers.len() as u32;
            *numbers.entry(line).or_insert(next)
        };
        lines.iter().map(number).collect()
    })
}
