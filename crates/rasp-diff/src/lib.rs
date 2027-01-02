use rustc_hash::FxHashMap;

mod merge;
mod operations;
mod search;

pub use merge::merge;
pub use operations::{myers, patience};
pub use similar::{DiffOp, DiffTag};

const NOT_IN_OLD: u32 = u32::MAX;
const MIN_LINES: usize = 512;
const LINES_AT_AN_EDGE: usize = 8;
const NEARBY: usize = 100;
const CONFUSING_RATIO: usize = 4;
const MAX_FREQUENCY: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changes {
    pub added: usize,
    pub removed: usize,
}

#[must_use]
pub fn count(before: &str, after: &str) -> Changes {
    let (old, new) = (lines(before), lines(after));
    let common = common(&old, &new);
    Changes {
        added: new.len() - common,
        removed: old.len() - common,
    }
}

fn lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = text;
    while let Some(at) = memchr::memchr2(b'\n', b'\r', rest.as_bytes()) {
        let is_pair = rest.as_bytes()[at..].starts_with(b"\r\n");
        let (line, after) = rest.split_at(at + 1 + usize::from(is_pair));
        lines.push(line);
        rest = after;
    }
    if !rest.is_empty() {
        lines.push(rest);
    }
    lines
}

fn prefix<T: PartialEq>(old: &[T], new: &[T]) -> usize {
    let pairs = old.iter().zip(new);
    pairs.take_while(|(old, new)| old == new).count()
}

fn suffix<T: PartialEq>(old: &[T], new: &[T]) -> usize {
    let pairs = old.iter().rev().zip(new.iter().rev());
    pairs.take_while(|(old, new)| old == new).count()
}

fn trim<'a, T: PartialEq>(old: &'a [T], new: &'a [T]) -> (usize, &'a [T], &'a [T]) {
    let start = prefix(old, new);
    let (old, new) = (&old[start..], &new[start..]);
    let end = suffix(old, new);
    let (old, new) = (&old[..old.len() - end], &new[..new.len() - end]);
    (start + end, old, new)
}

fn common(old: &[&str], new: &[&str]) -> usize {
    let (outside, old, new) = trim(old, new);
    if old.is_empty() || new.is_empty() {
        return outside;
    }
    let mut numbers = FxHashMap::default();
    let old: Vec<u32> = old
        .iter()
        .map(|line| {
            let next = numbers.len() as u32;
            *numbers.entry(*line).or_insert(next)
        })
        .collect();
    let number = |line| numbers.get(line).copied().unwrap_or(NOT_IN_OLD);
    let new: Vec<u32> = new.iter().map(number).collect();
    if !is_worth_reducing(&old, &new) {
        return outside + search::common(&old, &new);
    }
    let in_old = frequencies(&old, numbers.len());
    let in_new = frequencies(&new, numbers.len());
    let (old, new) = (reduced(&old, &in_new), reduced(&new, &in_old));
    let (inside, old, new) = trim(&old, &new);
    outside + inside + search::common(old, new)
}

fn is_worth_reducing(old: &[u32], new: &[u32]) -> bool {
    let is_shifted = |by: usize| {
        let (old_end, new_end) = (old.len() - 1, new.len() - 1);
        new[by] == old[0]
            || new[0] == old[by]
            || new[new_end - by] == old[old_end]
            || new[new_end] == old[old_end - by]
    };
    old.len() >= MIN_LINES && new.len() >= MIN_LINES && !(1..=LINES_AT_AN_EDGE).any(is_shifted)
}

fn frequencies(lines: &[u32], distinct: usize) -> Vec<usize> {
    let mut frequencies = vec![0; distinct];
    for line in lines {
        if let Some(frequency) = frequencies.get_mut(*line as usize) {
            *frequency += 1;
        }
    }
    frequencies
}

#[derive(Clone, Copy, PartialEq)]
enum Line {
    Unmatched,
    Frequent,
    Useful,
}

fn reduced(lines: &[u32], in_the_other: &[usize]) -> Vec<u32> {
    let limit = lines.len().isqrt().clamp(1, MAX_FREQUENCY);
    let kind = |line: &u32| match in_the_other.get(*line as usize) {
        None | Some(0) => Line::Unmatched,
        Some(frequency) if *frequency < limit => Line::Useful,
        Some(_) => Line::Frequent,
    };
    let kinds: Vec<Line> = lines.iter().map(kind).collect();
    let is_kept = |index: usize| match kinds[index] {
        Line::Unmatched => false,
        Line::Useful => true,
        Line::Frequent => !is_confusing(&kinds[..index], &kinds[index + 1..]),
    };
    let kept = lines.iter().enumerate();
    kept.filter(|(index, _)| is_kept(*index))
        .map(|(_, line)| *line)
        .collect()
}

fn is_confusing(before: &[Line], after: &[Line]) -> bool {
    let (unmatched_before, frequent_before) = nearby(before.iter().rev());
    if unmatched_before == 0 {
        return false;
    }
    let (unmatched_after, frequent_after) = nearby(after.iter());
    let unmatched = unmatched_before + unmatched_after;
    let frequent = frequent_before + frequent_after + 1;
    unmatched_after > 0 && frequent * CONFUSING_RATIO < frequent + unmatched
}

fn nearby<'a>(lines: impl Iterator<Item = &'a Line>) -> (usize, usize) {
    lines
        .take(NEARBY)
        .take_while(|line| **line != Line::Useful)
        .fold((0, 0), |(unmatched, frequent), line| match line {
            Line::Unmatched => (unmatched + 1, frequent),
            _ => (unmatched, frequent + 1),
        })
}
