//! Delimiter pairing check: the parser's resolver run on the text about to be printed.
//!
//! Marker normalization (`_` to `*`, `__` to `**`) and line joining change the neighbors of every
//! `*` / `_` / `~` run, and with them which runs pair (flanking, the rule of three, family order).
//! Instead of predicting that, the printed text is tokenized into runs and handed to
//! `crate::parser::attention::pairs`; the result must be the tree being printed.
//! When it is not, the paragraph is printed again with its markers as written.

use std::cmp::Reverse;

use crate::parser::{
    Constructs,
    attention::{Pair, Run, pairs},
    escapes_next,
};

/// A printed-offset annotation recorded while collecting phrasing content.
#[derive(Clone, Copy, Debug)]
pub enum Mark {
    /// An emphasis / strong / strikethrough node: the offsets of its opening and closing marker.
    Delimiter { open: u32, close: u32, strong: bool },
    /// Text whose delimiter characters never pair (code span, HTML, autolink, math, ...).
    Opaque { start: u32, end: u32 },
    /// A link's text: its runs resolve on their own (bracket level).
    Group { start: u32, end: u32 },
}

/// A delimiter run of the printed text: where it is, and which group it resolves in.
struct PrintedRun {
    at: u32,
    run: Run,
    group: usize,
}

/// Whether the runs of `flat` (the printed text) form exactly the nodes in `marks`.
pub fn consistent(flat: &str, marks: &[Mark]) -> bool {
    let answer = resolve(flat, marks);
    #[cfg(test)]
    before::compare(flat, marks, answer);
    answer
}

fn resolve(flat: &str, marks: &[Mark]) -> bool {
    let constructs = Constructs::markdown();
    let to_u32 = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    // The whole text is the outermost group; a run or a node belongs to the innermost one
    let mut groups: Vec<(u32, u32)> = vec![(0, to_u32(flat.len()))];
    groups.extend(marks.iter().filter_map(|m| match m {
        Mark::Group { start, end } => Some((*start, *end)),
        _ => None,
    }));
    let innermost = innermost_groups(&groups);
    let group_of = |offset: u32| -> usize {
        match innermost.partition_point(|(start, _)| *start <= offset) {
            0 => 0,
            next => innermost[next - 1].1,
        }
    };

    // Every run outside opaque text (recorded in print order, so a cursor suffices), escapes skipped
    let mut opaque = marks.iter().filter_map(|m| match m {
        Mark::Opaque { start, end } => Some((*start, *end)),
        _ => None,
    });
    let mut next_opaque = opaque.next();
    let bytes = flat.as_bytes();
    let mut runs: Vec<PrintedRun> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let at = to_u32(i);
        if let Some((start, end)) = next_opaque
            && at >= start
        {
            i = i.max(end as usize);
            next_opaque = opaque.next();
            continue;
        }
        match bytes[i] {
            b'\\' if escapes_next(bytes, i) => i += 2,
            marker @ (b'*' | b'_' | b'~') => {
                let len = bytes[i..].iter().take_while(|&&b| b == marker).count();
                let prev = flat[..i].chars().next_back();
                let next = flat[i + len..].chars().next();
                let run = Run::new(marker, len, prev, next, &constructs);
                runs.push(PrintedRun { at, run, group: group_of(at) });
                i += len;
            }
            _ => i += 1,
        }
    }

    let mut members: Vec<Vec<Run>> = groups.iter().map(|_| Vec::new()).collect();
    let mut place = Vec::with_capacity(runs.len());
    for run in &runs {
        place.push(members[run.group].len());
        members[run.group].push(run.run);
    }
    let index_of = |offset: u32, group: usize| -> Option<usize> {
        let index = runs.partition_point(|run| run.at <= offset).checked_sub(1)?;
        let run = &runs[index];
        (run.group == group && offset < run.at + to_u32(run.run.len)).then_some(place[index])
    };
    let mut expected: Vec<Vec<Pair>> = groups.iter().map(|_| Vec::new()).collect();
    for mark in marks {
        if let Mark::Delimiter { open, close, strong } = *mark {
            let group = group_of(open);
            if let (Some(opener), Some(closer)) = (index_of(open, group), index_of(close, group)) {
                expected[group].push(Pair { opener, closer, strong });
            }
        }
    }
    members.iter().zip(&mut expected).enumerate().all(|(group, (runs, expected))| {
        expected.sort_unstable();
        pairs(runs, group != 0) == *expected
    })
}

/// Where the innermost of the nested `groups` changes: every start with the group that holds from there on.
fn innermost_groups(groups: &[(u32, u32)]) -> Vec<(u32, usize)> {
    let mut order: Vec<usize> = (0..groups.len()).filter(|&i| groups[i].0 < groups[i].1).collect();
    order.sort_unstable_by_key(|&i| (groups[i].0, Reverse(groups[i].1), Reverse(i)));
    let mut changes = Vec::with_capacity(order.len() * 2);
    let mut open: Vec<usize> = Vec::new();
    let leave = |open: &mut Vec<usize>, changes: &mut Vec<(u32, usize)>, until: u32| {
        while let Some(&last) = open.last()
            && groups[last].1 <= until
        {
            open.pop();
            changes.push((groups[last].1, open.last().copied().unwrap_or(0)));
        }
    };
    for group in order {
        leave(&mut open, &mut changes, groups[group].0);
        changes.push((groups[group].0, group));
        open.push(group);
    }
    leave(&mut open, &mut changes, u32::MAX);
    changes
}

#[cfg(test)]
mod before {
    use super::*;
    use crate::generate::{Rng, seen};

    pub fn compare(flat: &str, marks: &[Mark], answer: bool) {
        assert_eq!(answer, old_consistent(flat, marks), "{flat:?} {marks:?}");
        seen(if answer { "paired" } else { "not paired" });
    }

    fn old_consistent(flat: &str, marks: &[Mark]) -> bool {
        let constructs = Constructs::markdown();
        let to_u32 = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let mut groups: Vec<(u32, u32)> = vec![(0, to_u32(flat.len()))];
        groups.extend(marks.iter().filter_map(|m| match m {
            Mark::Group { start, end } => Some((*start, *end)),
            _ => None,
        }));
        let group_of = |offset: u32| -> usize {
            groups
                .iter()
                .enumerate()
                .filter(|(_, (start, end))| *start <= offset && offset < *end)
                .min_by_key(|(_, (start, end))| end - start)
                .map_or(0, |(i, _)| i)
        };

        let mut opaque = marks.iter().filter_map(|m| match m {
            Mark::Opaque { start, end } => Some((*start, *end)),
            _ => None,
        });
        let mut next_opaque = opaque.next();
        let bytes = flat.as_bytes();
        let mut runs: Vec<PrintedRun> = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            let at = to_u32(i);
            if let Some((start, end)) = next_opaque
                && at >= start
            {
                i = i.max(end as usize);
                next_opaque = opaque.next();
                continue;
            }
            match bytes[i] {
                b'\\' if escapes_next(bytes, i) => i += 2,
                marker @ (b'*' | b'_' | b'~') => {
                    let len = bytes[i..].iter().take_while(|&&b| b == marker).count();
                    let prev = flat[..i].chars().next_back();
                    let next = flat[i + len..].chars().next();
                    let run = Run::new(marker, len, prev, next, &constructs);
                    runs.push(PrintedRun { at, run, group: group_of(at) });
                    i += len;
                }
                _ => i += 1,
            }
        }

        for group in 0..groups.len() {
            let members: Vec<&PrintedRun> = runs.iter().filter(|r| r.group == group).collect();
            let index_of = |offset: u32| -> Option<usize> {
                members.iter().position(|r| r.at <= offset && offset < r.at + to_u32(r.run.len))
            };
            let mut expected: Vec<Pair> = marks
                .iter()
                .filter_map(|m| match *m {
                    Mark::Delimiter { open, close, strong } if group_of(open) == group => {
                        Some(Pair { opener: index_of(open)?, closer: index_of(close)?, strong })
                    }
                    _ => None,
                })
                .collect();
            expected.sort_unstable();
            let group_runs: Vec<Run> = members.iter().map(|r| r.run).collect();
            if pairs(&group_runs, group != 0) != expected {
                return false;
            }
        }
        true
    }

    fn nested_groups(rng: &mut Rng, start: u32, end: u32, depth: usize, marks: &mut Vec<Mark>) {
        let mut at = start;
        while depth < 6 && at <= end && rng.chance(55) {
            let room = usize::try_from(end - at).unwrap_or(0) + 1;
            let from = at + u32::try_from(rng.below(room)).unwrap_or(0);
            let room = usize::try_from(end - from).unwrap_or(0) + 1;
            let to = from + u32::try_from(rng.below(room)).unwrap_or(0);
            marks.push(Mark::Group { start: from, end: to });
            nested_groups(rng, from, to, depth + 1, marks);
            if rng.chance(10) {
                marks.push(Mark::Group { start: from, end: to });
            }
            at = to + u32::from(from == to);
        }
    }

    #[test]
    fn pairs_generated_runs_like_the_old_check() {
        let pieces = ["*", "*", "**", "***", "_", "__", "~", "~~", "a", "b c", " ", ".", "\\", "é"];
        let mut answers = [0usize; 2];
        for seed in 0..30_000 {
            let rng = &mut Rng::new(seed);
            let mut flat = String::new();
            for _ in 0..rng.below(24) {
                flat.push_str(rng.pick(&pieces));
            }
            let length = u32::try_from(flat.len()).unwrap_or(0);
            let mut marks = Vec::new();
            if rng.chance(50) {
                nested_groups(rng, 0, length, 0, &mut marks);
            }
            let mut at = 0;
            while at < length && rng.chance(30) {
                let start = at + u32::try_from(rng.below(6)).unwrap_or(0);
                let end = start + u32::try_from(rng.below(5)).unwrap_or(0);
                marks.push(Mark::Opaque { start, end: end.min(length) });
                at = end + 1;
            }
            let starts: Vec<u32> = (0u32..)
                .zip(flat.bytes())
                .filter(|(_, byte)| matches!(byte, b'*' | b'_' | b'~'))
                .map(|(offset, _)| offset)
                .collect();
            if starts.is_empty() || rng.chance(20) {
                marks.push(Mark::Delimiter { open: 0, close: length, strong: rng.chance(50) });
            }
            for _ in 0..rng.below(4) {
                if starts.len() > 1 {
                    let open = rng.below(starts.len() - 1);
                    let close = open + 1 + rng.below((starts.len() - open - 1).min(4));
                    let strong = rng.chance(40);
                    marks.push(Mark::Delimiter {
                        open: starts[open],
                        close: starts[close],
                        strong,
                    });
                }
            }
            let new = resolve(&flat, &marks);
            assert_eq!(new, old_consistent(&flat, &marks), "seed {seed}: {flat:?} {marks:?}");
            answers[usize::from(new)] += 1;
        }
        assert!(answers[0] > 1_000 && answers[1] > 1_000, "{answers:?}");
    }
}
