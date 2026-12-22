//! Delimiter pairing check: the parser's resolver run on the text about to be printed.
//!
//! Marker normalization (`_` to `*`, `__` to `**`) and line joining change the neighbors of every
//! `*` / `_` / `~` run, and with them which runs pair (flanking, the rule of three, family order).
//! Instead of predicting that, the printed text is tokenized into runs and handed to
//! `oxc_markdown_parser::attention::pairs`; the result must be the tree being printed.
//! When it is not, the paragraph is printed again with its markers as written.

use std::cmp::Reverse;

use oxc_markdown_parser::{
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
