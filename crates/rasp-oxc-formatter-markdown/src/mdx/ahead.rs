use std::collections::BTreeMap;

use super::chars::{at, find, skip_byte, whitespace_len};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Byte(u8),
    Text(&'static str),
    Unescaped(u8),
    LineOr(u8),
    SpaceOr(u8),
    AutoLink,
    NoteLabel,
    EmailEnd { behind_text: bool },
    Special,
    Host,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Walk {
    Emphasis { marker: u8, spaced: bool },
    Deletion,
    Math { double: bool },
}

struct Found {
    mark: Mark,
    from: usize,
    at: Option<usize>,
}

#[derive(Default)]
pub struct Ahead<'v> {
    whole: &'v str,
    found: Vec<Found>,
    walked: Vec<(Walk, Vec<u64>)>,
    last_runs: Option<BTreeMap<usize, usize>>,
    run_end: usize,
    brackets: Vec<Option<usize>>,
    targets: Vec<Option<usize>>,
}

impl<'v> Ahead<'v> {
    pub fn new(whole: &'v str) -> Self {
        Self { whole, ..Self::default() }
    }

    const fn base(&self, value: &str) -> usize {
        self.whole.len() - value.len()
    }

    pub fn find(&mut self, value: &str, from: usize, mark: Mark) -> Option<usize> {
        let base = self.base(value);
        let from = base + from;
        let known = self.found.iter().position(|found| found.mark == mark);
        if let Some(found) = known.map(|known| &self.found[known])
            && found.from <= from
            && found.at.is_none_or(|at| from <= at)
            && self.is_reached(found, from)
        {
            return found.at.map(|at| at - base);
        }
        let at = search(self.whole, from, mark);
        let found = Found { mark, from, at };
        match known {
            Some(known) => self.found[known] = found,
            None => self.found.push(found),
        }
        at.map(|at| at - base)
    }

    fn is_reached(&self, found: &Found, from: usize) -> bool {
        if !matches!(found.mark, Mark::Unescaped(_)) {
            return true;
        }
        let Some(passed) = self.whole.as_bytes().get(found.from..from) else { return false };
        passed.iter().rev().take_while(|byte| **byte == b'\\').count() % 2 == 0
    }

    pub fn is_walked(&mut self, value: &str, walk: Walk, index: usize, flag: bool) -> bool {
        let known = self.walked.iter().position(|(known, _)| *known == walk);
        let known = known.unwrap_or_else(|| {
            self.walked.push((walk, vec![0; self.whole.len() / 32 + 1]));
            self.walked.len() - 1
        });
        let step = (self.base(value) + index) * 2 + usize::from(flag);
        let steps = &mut self.walked[known].1[step / 64];
        let was = *steps;
        *steps |= 1 << (step % 64);
        was == *steps
    }

    pub fn code_run(&mut self, value: &str) -> Option<usize> {
        let whole = self.whole;
        let base = self.base(value);
        if base >= self.run_end {
            self.run_end = skip_byte(whole, base, b'`');
        }
        let count = self.run_end - base;
        let last_runs = self.last_runs.get_or_insert_with(|| last_runs(whole));
        last_runs.get(&count).is_some_and(|&last| last >= self.run_end).then_some(count)
    }

    pub fn bracket_end(&mut self, value: &str, from: usize) -> Option<usize> {
        if self.brackets.is_empty() {
            self.brackets = ends(self.whole, b'[', b']', false);
        }
        let base = self.base(value);
        self.brackets.get(base + from).copied().flatten().map(|end| end - base)
    }

    pub fn target_end(&mut self, value: &str, from: usize) -> usize {
        if self.targets.is_empty() {
            self.targets = ends(self.whole, b'(', b')', true);
        }
        let base = self.base(value);
        let end = self.targets.get(base + from).copied().flatten();
        end.map_or(value.len(), |end| end - base)
    }
}

fn search(whole: &str, from: usize, mark: Mark) -> Option<usize> {
    let rest = whole.as_bytes().get(from..)?;
    let is_space = |index: usize| whitespace_len(whole, from + index) > 0;
    let found = match mark {
        Mark::Byte(byte) => memchr::memchr(byte, rest),
        Mark::LineOr(byte) => memchr::memchr2(byte, b'\n', rest),
        Mark::Text(text) => memchr::memmem::find(rest, text.as_bytes()),
        Mark::Unescaped(byte) => {
            let mut index = 0;
            loop {
                index += memchr::memchr2(byte, b'\\', rest.get(index..)?)?;
                if rest[index] == byte {
                    break Some(index);
                }
                index += 2;
            }
        }
        Mark::SpaceOr(byte) => {
            (0..rest.len()).find(|&index| rest[index] == byte || is_space(index))
        }
        Mark::AutoLink => (0..rest.len()).find(|&index| match rest[index] {
            b'>' | b'@' => true,
            b':' => rest.get(index + 1) == Some(&b'/'),
            _ => is_space(index),
        }),
        Mark::NoteLabel => rest.iter().position(|byte| matches!(byte, b'\n' | b'\t' | b' ' | b']')),
        Mark::EmailEnd { .. } => rest.iter().position(|&byte| !is_email_text(byte)),
        Mark::Special => (0..rest.len()).find(|&index| is_special(&rest[index..])),
        Mark::Host => rest
            .iter()
            .position(|&byte| !byte.is_ascii_alphanumeric() && !matches!(byte, b'-' | b'.' | b'_')),
    };
    found.map(|index| from + index)
}

pub const fn is_email_text(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.' | b'_')
}

fn is_special(rest: &[u8]) -> bool {
    match rest[0] {
        b'\\' | b'<' | b'[' | b'*' | b'_' | b'`' | b'$' | b'{' | b'\n' => true,
        b'!' => rest.get(1) == Some(&b'['),
        b'~' => rest.get(1) == Some(&b'~'),
        b'w' => rest.starts_with(b"www."),
        b'h' => rest.starts_with(b"http://") || rest.starts_with(b"https://"),
        _ => false,
    }
}

fn last_runs(whole: &str) -> BTreeMap<usize, usize> {
    let mut runs = BTreeMap::new();
    let mut index = 0;
    while let Some(start) = find(whole, index, b'`') {
        index = skip_byte(whole, start, b'`');
        runs.insert(index - start, start);
    }
    runs
}

fn ends(whole: &str, open: u8, close: u8, at_space: bool) -> Vec<Option<usize>> {
    let mut ends = vec![None; whole.len()];
    for index in (0..whole.len()).rev() {
        let end_from = |from: usize| ends.get(from).copied().flatten();
        let byte = at(whole, index);
        ends[index] = if byte == close || (at_space && whitespace_len(whole, index) > 0) {
            Some(index)
        } else if byte == open {
            match end_from(index + 1) {
                Some(end) if at(whole, end) == close => end_from(end + 1),
                end => end,
            }
        } else if byte == b'\\' {
            end_from(index + 1 + super::inline::char_len(whole, index + 1))
        } else {
            end_from(index + 1)
        };
    }
    ends
}
