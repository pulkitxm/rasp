use std::ops::Range;

use super::range::{only_ending, push_with_endings, usual_ending};

type Pair = (Range<usize>, Range<usize>);

const LONGEST_GAP: usize = 256;
const SURE: [usize; 2] = [12, 4];

pub(super) fn parts(text: &str, formatted: &str, lines: (usize, usize)) -> Vec<String> {
    let mut parts: Vec<String> = SURE
        .into_iter()
        .filter_map(|sure| part(text, formatted, lines, sure))
        .collect();
    parts.dedup();
    parts
}

struct Letters {
    bytes: Vec<u8>,
    ends: Vec<usize>,
}

impl Letters {
    fn of(text: &str) -> Self {
        let mut bytes = Vec::with_capacity(text.len());
        let mut ends = Vec::new();
        for line in text.split_inclusive('\n') {
            let letters = line.split_whitespace().flat_map(str::bytes);
            bytes.extend(letters.map(|byte| if byte == b'\'' { b'"' } else { byte }));
            ends.push(bytes.len());
        }
        Self { bytes, ends }
    }

    fn lines_up_to(&self, at: usize) -> usize {
        self.ends.partition_point(|end| *end <= at)
    }

    fn first_line_up_to(&self, at: usize) -> usize {
        match at {
            0 => 0,
            _ => self.ends.partition_point(|end| *end < at) + 1,
        }
    }

    fn last_end(&self, within: &Range<usize>) -> Option<usize> {
        let lines = self.lines_up_to(within.end);
        let end = *self.ends.get(lines.checked_sub(1)?)?;
        (end >= within.start).then_some(end)
    }

    fn rest(&self, at: usize) -> &[u8] {
        self.bytes.get(at..).unwrap_or_default()
    }
}

fn gap(
    old: &Letters,
    new: &Letters,
    (at, to): (usize, usize),
    sure: usize,
) -> Option<(usize, usize)> {
    let is_same = |skipped: usize, added: usize| {
        let start = at + skipped;
        let line = old.lines_up_to(start);
        let left = old.ends.get(line).map_or(0, |end| end - start);
        let length = sure.min(left);
        let (Some(before), Some(after)) = (old.bytes.get(start..), new.bytes.get(to + added..))
        else {
            return false;
        };
        (length > 0 || after.is_empty()) && before.get(..length) == after.get(..length)
    };
    (1..=LONGEST_GAP).find_map(|size| {
        (0..=size)
            .map(|skipped| (skipped, size - skipped))
            .find(|(skipped, added)| is_same(*skipped, *added))
    })
}

fn part(text: &str, formatted: &str, (first, last): (usize, usize), sure: usize) -> Option<String> {
    let (old, new) = (Letters::of(text), Letters::of(formatted));
    let mut pairs: Vec<Pair> = Vec::new();
    let mut done = (0, 0);
    let mut cut = |before: usize, after: usize| {
        if before >= done.0 && after >= done.1 && (before, after) != done {
            pairs.push((done.0..before, done.1..after));
            done = (before, after);
        }
    };
    let mut cut_at = |before: usize, after: usize| {
        cut(old.first_line_up_to(before), new.first_line_up_to(after));
        cut(old.lines_up_to(before), new.lines_up_to(after));
    };
    let (mut at, mut to) = (0, 0);
    while at < old.bytes.len() || to < new.bytes.len() {
        let same = old
            .rest(at)
            .iter()
            .zip(new.rest(to))
            .take_while(|(a, b)| a == b)
            .count();
        let line = old.lines_up_to(at.saturating_sub(1));
        for end in old
            .ends
            .get(line..)?
            .iter()
            .take_while(|end| **end <= at + same)
        {
            let there = to + end.checked_sub(at)?;
            if new.ends.binary_search(&there).is_ok() {
                cut_at(*end, there);
            }
        }
        (at, to) = (at + same, to + same);
        if at == old.bytes.len() && to == new.bytes.len() {
            break;
        }
        let (skipped, added) = gap(&old, &new, (at, to), sure)?;
        if let (Some(before), Some(after)) = (
            old.last_end(&(at..at + skipped)),
            new.last_end(&(to..to + added)),
        ) {
            cut_at(before, after);
        }
        (at, to) = (at + skipped, to + added);
    }
    cut(old.ends.len(), new.ends.len());
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let changed: Vec<&str> = formatted.split_inclusive('\n').collect();
    let mixed = only_ending(text).is_none().then(|| usual_ending(&lines));
    let mut out = String::with_capacity(text.len());
    for (before, after) in pairs {
        let is_chosen = is_touched(&before, first, last);
        if is_chosen && is_swapped(&before, &after, first, last) {
            return None;
        }
        let old = lines.get(before)?;
        if !is_chosen {
            out.extend(old.iter().copied());
            continue;
        }
        let new = changed.get(after)?;
        match mixed {
            Some(usual) => push_with_endings(&mut out, old, new, usual),
            None => out.extend(new.iter().copied()),
        }
    }
    Some(out)
}

fn is_swapped(before: &Range<usize>, after: &Range<usize>, first: usize, last: usize) -> bool {
    let reaches_out = before.start < first || before.end > last + 1;
    reaches_out && before.len() > 1 && before.len() == after.len()
}

const fn is_touched(before: &Range<usize>, first: usize, last: usize) -> bool {
    if before.start == before.end {
        before.start >= first && before.start <= last + 1
    } else {
        before.start <= last && before.end > first
    }
}

#[cfg(test)]
mod tests {
    use super::part;

    #[test]
    fn one_line_of_many_changes_alone() {
        let old: String = "f(){a}\n".repeat(5) + "\n\n" + &"f(){a}\n".repeat(5);
        let new = "f() {\n  a;\n}\n".repeat(5) + "\n" + &"f() {\n  a;\n}\n".repeat(5);
        let one = part(&old, &new, (2, 2), 12).unwrap();
        assert_eq!(
            one,
            old.replacen(
                "f(){a}\nf(){a}\nf(){a}\n",
                "f(){a}\nf(){a}\nf() {\n  a;\n}\n",
                1
            )
        );
        let gap = part(&old, &new, (5, 5), 12).unwrap();
        assert_eq!(gap, old.replacen("\n\n\n", "\n\n", 1));
        let all = part(&old, &new, (0, 11), 12).unwrap();
        assert_eq!(all, new);
    }
}
