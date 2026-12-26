use std::cmp::Ordering;

use super::arena::narrow;
use super::splitter::{Splitter, State, value_of};

const DIGEST_FACTOR: u64 = 0x517c_c1b7_2722_0a95;

pub(super) fn add(splitter: &mut Splitter, state: State) {
    let state = splitter.store(state);
    if try_overlap(splitter, state) {
        return;
    }
    let index = splitter.queue.len();
    splitter.queue.push(narrow(state));
    bubble_up(splitter, state, index);
}

pub(super) fn remove_first(splitter: &mut Splitter) -> Option<usize> {
    let first = *splitter.queue.first()?;
    if let Some(last) = splitter.queue.pop()
        && !splitter.queue.is_empty()
    {
        bubble_down(splitter, last as usize);
    }
    Some(first as usize)
}

fn compare(splitter: &Splitter, a: usize, b: usize) -> Ordering {
    compare_score(splitter, a, b).then_with(|| compare_rules(splitter, a, b))
}

fn compare_score(splitter: &Splitter, a: usize, b: usize) -> Ordering {
    let (a, b) = (&splitter.states[a], &splitter.states[b]);
    (a.cost, a.overflow).cmp(&(b.cost, b.overflow))
}

fn compare_rules(splitter: &Splitter, a: usize, b: usize) -> Ordering {
    let (a, b) = (&splitter.states[a], &splitter.states[b]);
    a.values
        .iter()
        .map(|&value| value_of(value))
        .cmp(b.values.iter().map(|&value| value_of(value)))
}

fn try_overlap(splitter: &mut Splitter, state: usize) -> bool {
    let length = splitter.queue.len();
    if length == 0 {
        return false;
    }
    let mut position = 1;
    loop {
        let index = position - 1;
        let enqueued = splitter.queue[index] as usize;
        let mut comparison = compare_score(splitter, enqueued, state);
        if comparison == Ordering::Equal {
            comparison = compare_rules(splitter, enqueued, state);
            if overlaps(splitter, enqueued, state) {
                if comparison == Ordering::Greater {
                    splitter.queue[index] = narrow(state);
                    splitter.forget(enqueued);
                } else {
                    splitter.forget(state);
                }
                return true;
            }
        }
        if comparison == Ordering::Less && position * 2 <= length {
            position *= 2;
            continue;
        }
        loop {
            while position % 2 == 1 {
                position >>= 1;
            }
            position += 1;
            if position <= length {
                break;
            }
        }
        if position == 1 {
            return false;
        }
    }
}

fn digest<T: Copy>(entries: &[(u32, T)], number: impl Fn(T) -> u64) -> u64 {
    let mix = |digest: u64, value: u64| (digest.rotate_left(5) ^ value).wrapping_mul(DIGEST_FACTOR);
    entries.iter().fold(1, |digest, &(rule, value)| {
        mix(mix(digest, rule.into()), number(value))
    })
}

fn overlaps(splitter: &mut Splitter, a: usize, b: usize) -> bool {
    for state in [a, b] {
        if splitter.states[state].bound_lines.is_none() {
            let lines = splitter.bound_rules_in_unbound_lines(state);
            splitter.states[state].bound_lines = Some(digest(&lines, u64::from));
        }
    }
    if splitter.states[a].bound_lines != splitter.states[b].bound_lines {
        return false;
    }
    for state in [a, b] {
        let target = &mut splitter.states[state];
        if target.constraints.is_none() {
            let found = splitter.constraints.on_unbound(&target.values);
            target.constraints = Some(digest(&found, i64::cast_unsigned));
        }
    }
    if splitter.states[a].constraints != splitter.states[b].constraints {
        return false;
    }
    for state in [a, b] {
        let target = &mut splitter.states[state];
        if target.disallowed.is_none() {
            let found = splitter.constraints.disallowed_values(&target.values);
            target.disallowed = Some(digest(&found, u64::from));
        }
    }
    splitter.states[a].disallowed == splitter.states[b].disallowed && is_same(splitter, a, b)
}

fn is_same(splitter: &Splitter, a: usize, b: usize) -> bool {
    if splitter.bound_rules_in_unbound_lines(a) != splitter.bound_rules_in_unbound_lines(b) {
        return false;
    }
    let (a, b) = (&splitter.states[a].values, &splitter.states[b].values);
    let constraints = &splitter.constraints;
    constraints.on_unbound(a) == constraints.on_unbound(b)
        && constraints.disallowed_values(a) == constraints.disallowed_values(b)
}

fn bubble_up(splitter: &mut Splitter, element: usize, mut index: usize) {
    while index > 0 {
        let parent_index = (index - 1) / 2;
        let parent = splitter.queue[parent_index];
        if compare(splitter, element, parent as usize) == Ordering::Greater {
            break;
        }
        splitter.queue[index] = parent;
        index = parent_index;
    }
    splitter.queue[index] = narrow(element);
}

fn bubble_down(splitter: &mut Splitter, element: usize) {
    let length = splitter.queue.len();
    let mut index = 0;
    let mut right = 2;
    while right < length {
        let left = right - 1;
        let (left_child, right_child) = (splitter.queue[left], splitter.queue[right]);
        let left_first =
            compare(splitter, left_child as usize, right_child as usize) == Ordering::Less;
        let (child, child_index) = if left_first {
            (left_child, left)
        } else {
            (right_child, right)
        };
        if compare(splitter, element, child as usize) != Ordering::Greater {
            splitter.queue[index] = narrow(element);
            return;
        }
        splitter.queue[index] = child;
        index = child_index;
        right = index * 2 + 2;
    }
    let left = right - 1;
    if left < length {
        let child = splitter.queue[left];
        if compare(splitter, element, child as usize) == Ordering::Greater {
            splitter.queue[index] = child;
            index = left;
        }
    }
    splitter.queue[index] = narrow(element);
}
