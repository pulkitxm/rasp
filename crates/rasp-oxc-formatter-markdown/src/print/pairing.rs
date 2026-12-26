//! Delimiter pairing check: the parser's resolver run on the text about to be printed.
//!
//! Marker normalization (`_` to `*`, `__` to `**`) and line joining change the neighbors of every
//! `*` / `_` / `~` run, and with them which runs pair (flanking, the rule of three, family order).
//! Instead of predicting that, the printed text is tokenized into runs and handed to
//! `oxc_markdown_parser::attention::pairs`; the result must be the tree being printed.
//! When it is not, the paragraph is printed again with its markers as written.

use std::{cmp::Reverse, ops::Range};

use oxc_markdown_parser::{
    Constructs, Span,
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

/// Whose reading of the printed text is checked.
#[derive(Clone, Copy, Debug)]
pub enum Rules {
    Parser,
    CommonMark,
}

/// A delimiter run of the printed text: where it is, and which group it resolves in.
struct PrintedRun {
    at: u32,
    run: Run,
    group: usize,
}

/// Whether the runs of `flat` (the printed text) form exactly the nodes in `marks`.
///
/// `rules`: the parser lets a run next to another `*` / `_` always open and close, CommonMark reads that neighbor as punctuation.
pub fn consistent(flat: &str, marks: &[Mark], rules: Rules) -> bool {
    let constructs = Constructs::markdown();
    let to_u32 = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    // The whole text is the outermost group; a run or a node belongs to the innermost one
    let mut groups: Vec<(u32, u32)> = vec![(0, to_u32(flat.len()))];
    groups.extend(marks.iter().filter_map(|m| match m {
        Mark::Group { start, end } => Some((*start, *end)),
        _ => None,
    }));
    groups[1..].sort_unstable_by_key(|&(start, end)| (start, Reverse(end)));
    let mut around = vec![0; groups.len()];
    for inner in 1..groups.len() {
        let mut outer = inner - 1;
        while outer > 0 && groups[outer].1 < groups[inner].1 {
            outer = around[outer];
        }
        around[inner] = outer;
    }
    let group_of = |offset: u32| -> usize {
        let mut group = groups.partition_point(|(start, _)| *start <= offset).saturating_sub(1);
        while group > 0 && groups[group].1 <= offset {
            group = around[group];
        }
        group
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
                let beside = |c: Option<char>| match rules {
                    Rules::Parser => c,
                    Rules::CommonMark => c.map(|c| if matches!(c, '*' | '_') { '!' } else { c }),
                };
                let run = Run::new(marker, len, beside(prev), beside(next), &constructs);
                runs.push(PrintedRun { at, run, group: group_of(at) });
                i += len;
            }
            _ => i += 1,
        }
    }

    if matches!(rules, Rules::CommonMark) && prints_a_broken_pair(flat, marks) {
        return false;
    }
    if !markers_touch_their_text(bytes, &runs, marks) {
        return false;
    }

    let mut members: Vec<Vec<&PrintedRun>> = vec![Vec::new(); groups.len()];
    for run in &runs {
        members[run.group].push(run);
    }
    let mut delimiters: Vec<Vec<(u32, u32, bool)>> = vec![Vec::new(); groups.len()];
    for mark in marks {
        if let Mark::Delimiter { open, close, strong } = *mark {
            delimiters[group_of(open)].push((open, close, strong));
        }
    }

    for (group, (members, delimiters)) in members.iter().zip(&delimiters).enumerate() {
        let index_of = |offset: u32| -> Option<usize> {
            let index = members.partition_point(|r| r.at <= offset).checked_sub(1)?;
            (offset < members[index].at + to_u32(members[index].run.len)).then_some(index)
        };
        let mut expected: Vec<Pair> = delimiters
            .iter()
            .filter_map(|&(open, close, strong)| {
                Some(Pair { opener: index_of(open)?, closer: index_of(close)?, strong })
            })
            .collect();
        expected.sort_unstable();
        let group_runs: Vec<Run> = members.iter().map(|r| r.run).collect();
        let found = match rules {
            Rules::CommonMark if commonmark_applies(&group_runs) => commonmark_pairs(&group_runs),
            _ => pairs(&group_runs, group != 0),
        };
        if found != expected {
            return false;
        }
    }
    true
}

fn commonmark_applies(runs: &[Run]) -> bool {
    runs.len() <= 64
}

fn commonmark_pairs(runs: &[Run]) -> Vec<Pair> {
    let mut left: Vec<usize> = runs.iter().map(|run| run.len).collect();
    let mut found = Vec::new();
    let mut closer = 0;
    while closer < runs.len() {
        let end = runs[closer];
        if !end.can_close || left[closer] == 0 {
            closer += 1;
            continue;
        }
        let opener = (0..closer).rev().find(|&index| {
            let start = runs[index];
            start.marker == end.marker
                && start.can_open
                && left[index] > 0
                && if end.marker == b'~' {
                    start.len == end.len && end.len <= 2
                } else {
                    !forbidden_by_three(start, end)
                }
        });
        let Some(opener) = opener else {
            if !end.can_open {
                left[closer] = 0;
            }
            closer += 1;
            continue;
        };
        let strong = end.marker != b'~' && left[opener] >= 2 && left[closer] >= 2;
        found.push(Pair { opener, closer, strong });
        left[opener + 1..closer].fill(0);
        let used = if strong || end.len == 2 && end.marker == b'~' { 2 } else { 1 };
        left[opener] -= used;
        left[closer] -= used;
    }
    found.sort_unstable();
    found
}

fn forbidden_by_three(opener: Run, closer: Run) -> bool {
    let either_does_both = opener.can_close || closer.can_open;
    either_does_both
        && !(opener.len.is_multiple_of(3) && closer.len.is_multiple_of(3))
        && (opener.len + closer.len).is_multiple_of(3)
}

pub fn prints_a_broken_pair(flat: &str, marks: &[Mark]) -> bool {
    let mut pairs = PairReader::new(flat);
    marks.iter().any(|mark| match *mark {
        Mark::Delimiter { open, close, strong } if !flat[open as usize..].starts_with('~') => {
            let marker = flat.as_bytes()[open as usize];
            pairs.breaks_rule_of_three(Span::new(open, close + 1 + u32::from(strong)), marker)
        }
        _ => false,
    })
}

pub struct PairReader<'a> {
    source: &'a str,
    constructs: Constructs,
    opener: Option<(Range<usize>, Run)>,
    closer: Option<(Range<usize>, Run)>,
}

impl<'a> PairReader<'a> {
    pub fn new(source: &'a str) -> Self {
        Self { source, constructs: Constructs::markdown(), opener: None, closer: None }
    }

    pub fn breaks_rule_of_three(&mut self, span: Span, marker: u8) -> bool {
        let opener = self.run_around(span.start as usize, marker, self.opener.as_ref());
        let closer = self.run_around(span.end as usize - 1, marker, self.closer.as_ref());
        let forbidden = forbidden_by_three(opener.1, closer.1);
        self.opener = Some(opener);
        self.closer = Some(closer);
        forbidden
    }

    fn run_around(
        &self,
        at: usize,
        marker: u8,
        last: Option<&(Range<usize>, Run)>,
    ) -> (Range<usize>, Run) {
        if let Some((range, run)) = last
            && range.contains(&at)
        {
            return (range.clone(), *run);
        }
        let bytes = self.source.as_bytes();
        let before = bytes[..at].iter().rev().take_while(|&&byte| byte == marker).count();
        let after = bytes[at..].iter().take_while(|&&byte| byte == marker).count();
        let (start, end) = (at - before, at + after);
        let beside = |c: Option<char>| c.map(|c| if matches!(c, '*' | '_') { '!' } else { c });
        let previous = self.source[..start].chars().next_back();
        let next = self.source[end..].chars().next();
        let run = Run::new(marker, end - start, beside(previous), beside(next), &self.constructs);
        (start..end, run)
    }
}

/// How many characters of a run its markers take, and how far they reach from its start and its end.
#[derive(Clone, Copy, Default)]
struct Taken {
    closing: usize,
    close_reach: usize,
    opening: usize,
    open_reach: usize,
}

/// Whether the markers in `marks` are the characters the parser takes from their runs:
/// a run closes from its start and opens from its end, so a literal character
/// before a closing or after an opening marker trades places with it (`**a***`).
fn markers_touch_their_text(bytes: &[u8], runs: &[PrintedRun], marks: &[Mark]) -> bool {
    let mut taken = vec![Taken::default(); runs.len()];
    let run_at = |offset: usize| {
        let index = runs.partition_point(|run| run.at as usize <= offset).checked_sub(1)?;
        let within = offset - runs[index].at as usize;
        (within < runs[index].run.len).then_some((index, within))
    };
    for mark in marks {
        let Mark::Delimiter { open, close, strong } = *mark else { continue };
        if bytes[open as usize] == b'~' {
            continue;
        }
        let len = if strong { 2 } else { 1 };
        if let Some((index, within)) = run_at(open as usize) {
            let from_end = runs[index].run.len - within;
            taken[index].opening += len;
            taken[index].open_reach = taken[index].open_reach.max(from_end);
        }
        if let Some((index, within)) = run_at(close as usize) {
            taken[index].closing += len;
            taken[index].close_reach = taken[index].close_reach.max(within + len);
        }
    }
    taken.iter().all(|run| run.closing == run.close_reach && run.opening == run.open_reach)
}
