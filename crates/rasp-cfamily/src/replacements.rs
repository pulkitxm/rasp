/*! Text replacements, ported from `clang/lib/Tooling/Core/Replacement.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::cmp::Ordering;

use crate::numbers::saturate;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement {
    pub offset: u32,
    pub length: u32,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplacementError {
    Overlap,
    Insert,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replacements(Vec<Replacement>);

impl Replacement {
    pub fn new(offset: u32, length: u32, text: impl Into<String>) -> Self {
        Self {
            offset,
            length,
            text: text.into(),
        }
    }

    pub fn range(start: u32, end: u32, text: impl Into<String>) -> Self {
        Self::new(start, end.wrapping_sub(start), text)
    }

    const fn end(&self) -> u32 {
        self.offset.wrapping_add(self.length)
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.end() > other.offset && self.offset < other.end()
    }

    fn growth(&self) -> u32 {
        saturate(self.text.len()).wrapping_sub(self.length)
    }
}

impl PartialOrd for Replacement {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Replacement {
    fn cmp(&self, other: &Self) -> Ordering {
        self.offset
            .cmp(&other.offset)
            .then(self.length.cmp(&other.length))
            .then_with(|| self.text.cmp(&other.text))
    }
}

struct MergedReplacement {
    merge_second: bool,
    delta: u32,
    delta_first: u32,
    offset: u32,
    length: u32,
    text: Vec<u8>,
}

impl MergedReplacement {
    fn new(r: &Replacement, merge_second: bool, delta: u32) -> Self {
        let growth = r.growth();
        Self {
            merge_second,
            delta: if merge_second {
                delta
            } else {
                delta.wrapping_add(growth)
            },
            delta_first: if merge_second { growth } else { 0 },
            offset: if merge_second {
                r.offset
            } else {
                r.offset.wrapping_add(delta)
            },
            length: r.length,
            text: r.text.clone().into_bytes(),
        }
    }

    fn merge(&mut self, r: &Replacement) {
        if self.merge_second {
            let r_start = r.offset.wrapping_add(self.delta);
            let r_end = r_start.wrapping_add(r.length);
            let end = self.offset.wrapping_add(saturate(self.text.len()));
            if r_end > end {
                self.length = self.length.wrapping_add(r_end.wrapping_sub(end));
                self.merge_second = false;
            }
            let head = (r_start.wrapping_sub(self.offset) as usize).min(self.text.len());
            let tail = (r_end.wrapping_sub(self.offset) as usize).min(self.text.len());
            self.text.splice(head..tail.max(head), r.text.bytes());
            self.delta = self.delta.wrapping_add(r.growth());
        } else {
            let end = self.offset.wrapping_add(self.length);
            let tail = (end.wrapping_sub(r.offset) as usize).min(r.text.len());
            self.text.extend(r.text.bytes().skip(tail));
            if r.offset.wrapping_add(saturate(r.text.len())) > end {
                self.length = r.end().wrapping_sub(self.offset);
                self.merge_second = true;
            } else {
                self.length = self.length.wrapping_sub(r.growth());
            }
            self.delta_first = self.delta_first.wrapping_add(r.growth());
        }
    }

    fn ends_before(&self, r: &Replacement) -> bool {
        if self.merge_second {
            self.offset.wrapping_add(saturate(self.text.len())) < r.offset.wrapping_add(self.delta)
        } else {
            self.offset.wrapping_add(self.length) < r.offset
        }
    }

    fn into_replacement(self) -> Replacement {
        let text = String::from_utf8(self.text)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned());
        Replacement::new(self.offset, self.length, text)
    }
}

impl Replacements {
    pub fn one(r: Replacement) -> Self {
        Self(vec![r])
    }

    fn insert(&mut self, r: Replacement) {
        match self.0.last().map(|last| last.cmp(&r)) {
            None | Some(Ordering::Less) => self.0.push(r),
            Some(Ordering::Equal) => {}
            Some(Ordering::Greater) => {
                if let Err(index) = self.0.binary_search(&r) {
                    self.0.insert(index, r);
                }
            }
        }
    }

    fn lower_bound(&self, offset: u32) -> usize {
        match self.0.last() {
            Some(last) if last.offset >= offset => self.0.partition_point(|r| r.offset < offset),
            _ => self.0.len(),
        }
    }

    pub fn add(&mut self, r: Replacement) -> Result<(), ReplacementError> {
        if r.offset == u32::MAX {
            self.insert(r);
            return Ok(());
        }
        let index = self.lower_bound(r.end());
        if let Some(next) = self.0.get_mut(index)
            && next.offset == r.offset
        {
            if next.length == 0 {
                let text = format!("{}{}", r.text, next.text);
                if text != format!("{}{}", next.text, r.text) {
                    return Err(ReplacementError::Insert);
                }
                next.text = text;
                return Ok(());
            }
            self.insert(r);
            return Ok(());
        }
        let before = self.0.iter().take(index);
        let overlapping = before.rev().take_while(|existing| r.overlaps(existing));
        let begin = index.saturating_sub(overlapping.count());
        let touched: Vec<_> = self.0.iter().take(index).skip(begin).cloned().collect();
        if touched.is_empty() {
            self.insert(r);
            return Ok(());
        }
        let merged = Self(touched).merge_if_order_independent(&r)?;
        self.0.drain(begin..index);
        for replacement in merged {
            self.insert(replacement);
        }
        Ok(())
    }

    fn merge_if_order_independent(&self, r: &Replacement) -> Result<Self, ReplacementError> {
        let single = Self::one(r.clone());
        let shifted_single = Self::one(self.replacement_in_changed_code(r));
        let mut shifted = Self::default();
        for replacement in &self.0 {
            shifted.insert(single.replacement_in_changed_code(replacement));
        }
        let merged = self.merge(&shifted_single);
        if merged.canonical() == single.merge(&shifted).canonical() {
            Ok(merged)
        } else {
            Err(ReplacementError::Overlap)
        }
    }

    fn replacement_in_changed_code(&self, r: &Replacement) -> Replacement {
        let start = self.shifted_code_position(r.offset);
        let end = self.shifted_code_position(r.end());
        Replacement::range(start, end, r.text.clone())
    }

    #[must_use]
    pub fn canonical(&self) -> Self {
        let mut result: Vec<Replacement> = Vec::with_capacity(self.0.len());
        for r in &self.0 {
            match result.last_mut() {
                Some(previous) if previous.end() >= r.offset => {
                    previous.length = previous.length.wrapping_add(r.length);
                    previous.text.push_str(&r.text);
                }
                _ => result.push(r.clone()),
            }
        }
        Self(result)
    }

    #[must_use]
    pub fn merge(&self, other: &Self) -> Self {
        if self.is_empty() {
            return other.clone();
        }
        if other.is_empty() {
            return self.clone();
        }
        let mut firsts = self.0.iter().peekable();
        let mut seconds = other.0.iter().peekable();
        let mut delta = 0_u32;
        let mut result = Self(Vec::with_capacity(self.0.len() + other.0.len()));
        loop {
            let next_is_first = match (firsts.peek(), seconds.peek()) {
                (None, None) => break,
                (Some(first), Some(second)) => first.offset < second.offset.wrapping_add(delta),
                (first, _) => first.is_some(),
            };
            let next = if next_is_first {
                firsts.next()
            } else {
                seconds.next()
            };
            let Some(next) = next else { break };
            let mut merged = MergedReplacement::new(next, next_is_first, delta);
            loop {
                let source = if merged.merge_second {
                    &mut seconds
                } else {
                    &mut firsts
                };
                let Some(r) = source.next_if(|r| !merged.ends_before(r)) else {
                    break;
                };
                merged.merge(r);
            }
            delta = delta.wrapping_sub(merged.delta_first);
            result.insert(merged.into_replacement());
        }
        result
    }

    pub fn shifted_code_position(&self, position: u32) -> u32 {
        let mut position = position;
        let mut offset = 0_u32;
        for r in &self.0 {
            if r.end() <= position {
                offset = offset.wrapping_add(r.growth());
                continue;
            }
            let new_end = r.offset.wrapping_add(saturate(r.text.len()));
            if r.offset < position && new_end <= position {
                position = new_end;
                if !r.text.is_empty() {
                    position = position.wrapping_sub(1);
                }
            }
            break;
        }
        position.wrapping_add(offset)
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Replacement> {
        self.0.iter()
    }

    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub const fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_applicable(&self, code: &str) -> bool {
        let mut end = 0;
        self.0.iter().all(|r| {
            let fits = r.offset >= end
                && code
                    .get(r.offset as usize..r.offset as usize + r.length as usize)
                    .is_some();
            end = r.end();
            fits
        })
    }

    pub fn apply(&self, code: &str) -> Option<String> {
        let added: usize = self.0.iter().map(|r| r.text.len()).sum();
        let mut result = String::with_capacity(code.len() + added);
        let mut end = 0;
        for r in &self.0 {
            let start = r.offset as usize;
            result.push_str(code.get(end..start)?);
            result.push_str(&r.text);
            end = start + r.length as usize;
        }
        result.push_str(code.get(end..)?);
        Some(result)
    }
}

impl IntoIterator for Replacements {
    type Item = Replacement;
    type IntoIter = std::vec::IntoIter<Replacement>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a Replacements {
    type Item = &'a Replacement;
    type IntoIter = std::slice::Iter<'a, Replacement>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::{Replacement, ReplacementError, Replacements};

    type Parts<'t> = (u32, u32, &'t str);

    fn set(parts: &[Parts<'_>]) -> Replacements {
        let mut result = Replacements::default();
        for &part in parts {
            assert_eq!(add(&mut result, part), Ok(()), "{part:?}");
        }
        result
    }

    fn add(replaces: &mut Replacements, part: Parts<'_>) -> Result<(), ReplacementError> {
        replaces.add(Replacement::new(part.0, part.1, part.2))
    }

    fn parts(replaces: &Replacements) -> Vec<Parts<'_>> {
        replaces
            .iter()
            .map(|r| (r.offset, r.length, r.text.as_str()))
            .collect()
    }

    #[test]
    fn rejects_overlaps() {
        let mut replaces = set(&[(0, 10, "3")]);
        for part in [(0, 2, "a"), (2, 2, "a")] {
            assert_eq!(add(&mut replaces, part), Err(ReplacementError::Overlap));
        }
        assert_eq!(parts(&replaces), [(0, 10, "3")]);

        let mut replaces = set(&[(0, 10, "1"), (10, 0, "")]);
        assert_eq!(
            add(&mut replaces, (5, 5, "fail")),
            Err(ReplacementError::Overlap)
        );
        assert_eq!(add(&mut replaces, (10, 0, "")), Ok(()));

        let mut replaces = set(&[(6, 5, "other")]);
        assert_eq!(
            add(&mut replaces, (6, 5, "rehto")),
            Err(ReplacementError::Overlap)
        );
        assert_eq!(parts(&replaces), [(6, 5, "other")]);
    }

    #[test]
    fn merges_independent_additions() {
        for (added, expected) in [
            (
                &[(0, 10, "3"), (0, 2, ""), (2, 2, "")][..],
                &[(0, 10, "3")][..],
            ),
            (&[(0, 3, "345"), (2, 3, "543")], &[(0, 5, "34543")]),
            (
                &[(0, 3, "345"), (2, 3, "543"), (2, 1, "5")],
                &[(0, 5, "34543")],
            ),
            (
                &[(0, 10, ""), (5, 3, ""), (0, 10, ""), (5, 5, "")],
                &[(0, 10, "")],
            ),
            (
                &[(0, 2, ""), (5, 5, ""), (10, 5, ""), (0, 10, "")],
                &[(0, 10, ""), (10, 5, "")],
            ),
            (
                &[(0, 0, "123"), (5, 5, ""), (0, 10, "")],
                &[(0, 0, "123"), (0, 10, "")],
            ),
            (&[(0, 2, ""), (0, 5, "")], &[(0, 5, "")]),
            (&[(0, 2, ""), (0, 5, ""), (1, 5, "")], &[(0, 6, "")]),
            (&[(0, 2, ""), (5, 5, ""), (1, 10, "")], &[(0, 11, "")]),
            (
                &[(6, 5, "new"), (6, 5, "new"), (6, 5, "new")],
                &[(6, 5, "new")],
            ),
        ] {
            assert_eq!(parts(&set(added)), expected, "{added:?}");
        }
    }

    #[test]
    fn keeps_insertions_next_to_replacements() {
        for (added, expected) in [
            (
                &[(10, 3, "replace"), (10, 0, "insert")][..],
                &[(10, 0, "insert"), (10, 3, "replace")][..],
            ),
            (
                &[(10, 0, "insert"), (10, 3, "replace")],
                &[(10, 0, "insert"), (10, 3, "replace")],
            ),
            (&[(10, 2, ""), (10, 0, "")], &[(10, 0, ""), (10, 2, "")]),
            (&[(10, 0, ""), (10, 2, "")], &[(10, 0, ""), (10, 2, "")]),
            (
                &[(10, 0, ""), (10, 3, ""), (10, 0, "")],
                &[(10, 0, ""), (10, 3, "")],
            ),
            (
                &[(10, 5, "a"), (8, 2, "a"), (10, 0, "b")],
                &[(8, 2, "a"), (10, 0, "b"), (10, 5, "a")],
            ),
            (&[(10, 0, "a"), (10, 0, "aa")], &[(10, 0, "aaa")]),
        ] {
            assert_eq!(parts(&set(added)), expected, "{added:?}");
        }
        assert_eq!(
            add(&mut set(&[(10, 0, "a")]), (10, 0, "b")),
            Err(ReplacementError::Insert)
        );
    }

    #[test]
    fn applies_replacements() {
        let code = "line1\nline2\nline3\nline4";
        for (added, expected) in [
            (
                &[(6, 5, "replaced"), (12, 5, "other")][..],
                Some("line1\nreplaced\nother\nline4"),
            ),
            (
                &[(6, 6, ""), (6, 0, "other\n")],
                Some("line1\nother\nline3\nline4"),
            ),
            (
                &[(0, 1, "x"), (1, 1, "y")],
                Some("xyne1\nline2\nline3\nline4"),
            ),
            (&[], Some(code)),
            (&[(20, 40, "x")], None),
        ] {
            let replaces = set(added);
            assert_eq!(replaces.apply(code).as_deref(), expected);
            assert_eq!(replaces.is_applicable(code), expected.is_some());
        }
        assert_eq!(set(&[(1, 1, "x")]).apply("\u{e9}"), None);
        assert!(!set(&[(1, 1, "x")]).is_applicable("\u{e9}"));
    }

    #[test]
    fn shifts_positions() {
        for (added, positions) in [
            (
                &[(0, 1, ""), (4, 3, " ")][..],
                &[
                    (0, 0),
                    (1, 0),
                    (2, 1),
                    (3, 2),
                    (4, 3),
                    (5, 3),
                    (6, 3),
                    (7, 4),
                    (8, 5),
                ][..],
            ),
            (&[(4, 0, "\"\n\"")], &[(3, 3), (4, 7), (5, 8)]),
            (&[(0, 4, "abcd")], &[(0, 0), (1, 1), (2, 2)]),
            (&[(0, 42, "")], &[(0, 0), (39, 0), (45, 3), (42, 0)]),
        ] {
            let replaces = set(added);
            for &(from, to) in positions {
                assert_eq!(replaces.shifted_code_position(from), to, "{added:?} {from}");
            }
        }
    }

    #[test]
    fn merges_consecutive_edits() {
        for (code, intermediate, result, first, second) in [
            (
                "aaa",
                "aabab",
                "cacabab",
                &[(2, 0, "b"), (3, 0, "b")][..],
                &[(0, 0, "c"), (1, 0, "c")][..],
            ),
            (
                "aaa",
                "babaa",
                "babacac",
                &[(0, 0, "b"), (1, 0, "b")],
                &[(4, 0, "c"), (5, 0, "c")],
            ),
            ("aaaa", "aaa", "aac", &[(1, 1, "")], &[(2, 1, "c")]),
            (
                "aa",
                "bbabba",
                "bbabcba",
                &[(0, 0, "bb"), (1, 0, "bb")],
                &[(4, 0, "c")],
            ),
            ("", "a", "ab", &[(0, 0, "a")], &[(1, 0, "b")]),
            ("", "a", "xa", &[(0, 0, "a")], &[(0, 0, "x")]),
            ("aaaa", "abba", "acca", &[(1, 2, "bb")], &[(1, 2, "cc")]),
            ("aaaa", "abba", "abcc", &[(1, 2, "bb")], &[(2, 2, "cc")]),
            ("aaaa", "abba", "ccba", &[(1, 2, "bb")], &[(0, 2, "cc")]),
            (
                "aaaaaa",
                "abbdda",
                "abccda",
                &[(1, 2, "bb"), (3, 2, "dd")],
                &[(2, 2, "cc")],
            ),
            (
                "aaa",
                "bbd",
                "bcbcd",
                &[(0, 1, "bb"), (1, 2, "d")],
                &[(1, 0, "c"), (2, 0, "c")],
            ),
            (
                "aaaa",
                "aabbaa",
                "acccca",
                &[(2, 0, "bb")],
                &[(1, 4, "cccc")],
            ),
            (
                "aaaa",
                "aababa",
                "acccca",
                &[(2, 0, "b"), (3, 0, "b")],
                &[(1, 4, "cccc")],
            ),
            ("aaaaaa", "abbbba", "abba", &[(1, 4, "bbbb")], &[(2, 2, "")]),
            (
                "aaaa",
                "aa",
                "cc",
                &[(1, 1, ""), (2, 1, "")],
                &[(0, 2, "cc")],
            ),
            (
                "aa",
                "abbba",
                "abcbcba",
                &[(1, 0, "bbb")],
                &[(2, 0, "c"), (3, 0, "c")],
            ),
            (
                "aaa",
                "abbab",
                "ccdd",
                &[(0, 1, ""), (2, 0, "bb"), (3, 0, "b")],
                &[(0, 2, "cc"), (2, 3, "dd")],
            ),
            (
                "aa",
                "babbab",
                "ccdd",
                &[(0, 0, "b"), (1, 0, "bb"), (2, 0, "b")],
                &[(0, 3, "cc"), (3, 3, "dd")],
            ),
        ] {
            let (first, second) = (set(first), set(second));
            assert_eq!(first.apply(code).as_deref(), Some(intermediate));
            assert_eq!(second.apply(intermediate).as_deref(), Some(result));
            assert_eq!(first.merge(&second).apply(code).as_deref(), Some(result));
        }
        let first = set(&[(0, 0, "a")]);
        assert_eq!(first.merge(&set(&[(1, 0, "b")])), set(&[(0, 0, "ab")]));
        assert_eq!(first.merge(&set(&[(0, 0, "x")])), set(&[(0, 0, "xa")]));
    }
}
