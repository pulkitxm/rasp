use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::path::Path;

use super::fixes::Owners;
use super::ignore::ignoring;
use super::{Finding, Libraries, Linted, Linter, check};
use crate::config::Settings;
use crate::options::Options;
use crate::scanner::position;
use crate::{BYTE_ORDER_MARK, Error, Result};

const MOST_ROUNDS: usize = 100;
const MOST_TRIES: usize = 100;
const MOST_RUNS: usize = 10;
const GENERATED: [&str; 6] = [
    ".g.dart",
    ".pb.dart",
    ".pbenum.dart",
    ".pbserver.dart",
    ".pbjson.dart",
    ".template.dart",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Edit {
    pub(super) start: u32,
    pub(super) end: u32,
    pub(super) text: String,
}

impl Edit {
    pub(super) fn delete(start: u32, end: u32) -> Self {
        Self::replace(start, end, "")
    }

    pub(super) fn insert(at: u32, text: impl Into<String>) -> Self {
        Self::replace(at, at, text)
    }

    pub(super) fn replace(start: u32, end: u32, text: impl Into<String>) -> Self {
        Self {
            start,
            end,
            text: text.into(),
        }
    }
}

type Key = (&'static str, u32);

#[derive(Clone, Debug)]
struct Fix {
    key: Key,
    edits: Vec<Edit>,
}

#[derive(Default)]
struct Accepted {
    fixes: Vec<Fix>,
    ends: BTreeMap<u32, u32>,
}

impl Accepted {
    fn has_room_for(&self, place: &Range<u32>) -> bool {
        let before = self.ends.range(..=place.start).next_back();
        let after = self.ends.range(place.start..).next();
        before.is_none_or(|(_, &end)| end < place.start)
            && after.is_none_or(|(&start, _)| place.end < start)
    }

    fn covers(&self, offset: u32) -> bool {
        let before = self.ends.range(..=offset).next_back();
        before.is_some_and(|(_, &end)| offset < end)
    }

    fn accept_alone(&mut self, key: Key, edits: Vec<Edit>) {
        let start = edits.iter().map(|edit| edit.start).min();
        let end = edits.iter().map(|edit| edit.end).max();
        if let (Some(start), Some(end)) = (start, end) {
            _ = self.accept(key, edits, std::slice::from_ref(&(start..end)));
        }
    }

    fn accept_each(&mut self, key: Key, edits: Vec<Edit>) -> bool {
        let places: Vec<_> = edits.iter().map(|edit| edit.start..edit.end).collect();
        self.accept(key, edits, &places)
    }

    fn accept(&mut self, key: Key, edits: Vec<Edit>, places: &[Range<u32>]) -> bool {
        if places.is_empty() || !places.iter().all(|place| self.has_room_for(place)) {
            return false;
        }
        self.ends
            .extend(places.iter().map(|place| (place.start, place.end)));
        self.fixes.push(Fix { key, edits });
        true
    }
}

fn apply(source: &str, edits: &[Edit], offsets: &mut [&mut u32]) -> String {
    offsets.sort_by_key(|offset| **offset);
    let mut offsets = offsets.iter_mut().peekable();
    let mut text = String::with_capacity(source.len());
    let mut at = 0;
    for edit in edits {
        let copied = position(text.len());
        while let Some(offset) = offsets.next_if(|offset| ***offset < edit.start) {
            **offset = **offset - at + copied;
        }
        text.push_str(&source[at as usize..edit.start as usize]);
        let start = position(text.len());
        while let Some(offset) = offsets.next_if(|offset| ***offset < edit.end) {
            **offset = start;
        }
        text.push_str(&edit.text);
        at = edit.end;
    }
    let copied = position(text.len());
    for offset in offsets {
        **offset = **offset - at + copied;
    }
    text.push_str(&source[at as usize..]);
    text
}

pub(super) fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '$')
}

fn joins(before: &str, after: &str) -> bool {
    before.ends_with(is_word) && after.starts_with(is_word)
}

fn comment_words(source: &str, comments: &[Range<u32>], edits: &[Edit]) -> Vec<String> {
    let mut found = Vec::new();
    for comment in comments {
        let (start, end) = (comment.start as usize, comment.end as usize);
        let first = edits.partition_point(|edit| edit.start <= comment.start);
        let inner = edits[first..]
            .iter()
            .take_while(|edit| edit.start < comment.end && edit.end <= comment.end);
        let mut at = start;
        let mut text = String::new();
        for edit in inner {
            text.push_str(&source[at..edit.start as usize]);
            text.push_str(&edit.text);
            at = edit.end as usize;
        }
        text.push_str(&source[at..end]);
        let mut words = String::new();
        if ignoring(&text).is_some() {
            let line = source[..start].rsplit('\n').next().unwrap_or_default();
            words.push(if line.trim().is_empty() { '^' } else { '>' });
        }
        words.extend(
            text.chars()
                .filter(|&c| !c.is_whitespace() && !matches!(c, '*' | '/' | BYTE_ORDER_MARK)),
        );
        found.push(words);
    }
    found
}

fn are_same_comments(mut before: Vec<String>, mut after: Vec<String>) -> bool {
    before.concat() == after.concat() || {
        before.sort_unstable();
        after.sort_unstable();
        before == after
    }
}

type Refused = BTreeSet<Key>;

struct Reading {
    comments: Vec<Range<u32>>,
    found: BTreeSet<Key>,
    fixes: Vec<Fix>,
}

struct Draft {
    text: String,
    reading: Reading,
    refused: Refused,
}

struct Fixer<R> {
    read: R,
}

impl<R: Fn(&str, &Refused) -> Result<Option<Reading>>> Fixer<R> {
    fn with(&self, draft: &Draft, fixes: &[Fix]) -> Result<Option<Draft>> {
        let Draft { text, reading, .. } = draft;
        let mut edits: Vec<Edit> = fixes.iter().flat_map(|fix| fix.edits.clone()).collect();
        edits.sort_by_key(|edit| edit.start);
        let mut fixed: Vec<Key> = fixes.iter().map(|fix| fix.key).collect();
        let done: BTreeSet<Key> = fixed.iter().copied().collect();
        let mut left: Vec<Key> = reading.found.difference(&done).copied().collect();
        let mut keys: Vec<Key> = draft.refused.iter().copied().collect();
        let mut offsets: Vec<&mut u32> = fixed
            .iter_mut()
            .chain(&mut left)
            .chain(&mut keys)
            .map(|(_, offset)| offset)
            .collect();
        let next = apply(text, &edits, &mut offsets);
        let refused: Refused = keys.into_iter().collect();
        let left: BTreeSet<Key> = left.into_iter().collect();
        let Some(after) = (self.read)(&next, &refused)? else {
            return Ok(None);
        };
        let has_its_comments = are_same_comments(
            comment_words(text, &reading.comments, &edits),
            comment_words(&next, &after.comments, &[]),
        );
        let is_fixed = fixed
            .iter()
            .all(|key| !after.found.contains(key) || left.contains(key));
        Ok((has_its_comments && is_fixed).then_some(Draft {
            text: next,
            reading: after,
            refused,
        }))
    }

    fn sort_out(&self, draft: &Draft) -> Result<(Vec<Fix>, Vec<Key>)> {
        let mut fixes = draft.reading.fixes.clone();
        fixes.sort_by_key(|fix| fix.key);
        let (mut good, mut bad) = (Vec::new(), Vec::new());
        let mut open = vec![(fixes, true)];
        let mut tries = 0;
        while let Some((mut group, is_bad)) = open.pop() {
            if tries == MOST_TRIES {
                bad.extend(group.iter().map(|fix| fix.key));
                continue;
            }
            if !is_bad {
                tries += 1;
                let known = good.len();
                good.extend(group);
                if self.with(draft, &good)?.is_some() {
                    continue;
                }
                group = good.split_off(known);
            }
            if let [fix] = &group[..] {
                bad.push(fix.key);
                continue;
            }
            let second = group.split_off(group.len() / 2);
            open.extend([(second, false), (group, false)]);
        }
        Ok((good, bad))
    }

    fn settled(&self, mut draft: Draft) -> Result<Draft> {
        for _ in 0..MOST_ROUNDS {
            if draft.reading.fixes.is_empty() {
                return Ok(draft);
            }
            let mut next = self.with(&draft, &draft.reading.fixes)?;
            if next.is_none() {
                let (good, bad) = self.sort_out(&draft)?;
                draft.refused.extend(bad);
                next = self.with(&draft, &good)?;
            }
            draft = next.ok_or(Error::TooManyRounds)?;
        }
        if draft.reading.fixes.is_empty() {
            Ok(draft)
        } else {
            Err(Error::TooManyRounds)
        }
    }

    fn run(&self, source: &str) -> Result<Option<String>> {
        let mut text = source.to_owned();
        for _ in 0..MOST_RUNS {
            let refused = Refused::new();
            let Some(reading) = (self.read)(&text, &refused)? else {
                return Ok(None);
            };
            let draft = Draft {
                text: text.clone(),
                reading,
                refused,
            };
            let draft = self.settled(draft)?;
            if draft.refused.is_empty() || draft.text == text {
                return Ok(Some(draft.text));
            }
            text = draft.text;
        }
        Err(Error::TooManyRounds)
    }
}

impl Linter<'_> {
    fn reading(&self, linted: Linted, refused: &Refused) -> Reading {
        let mut findings = linted.findings;
        findings.sort_by_key(|finding| (finding.start, finding.rule));
        let key = |finding: &Finding| (finding.rule, finding.start);
        let found = findings.iter().map(key).collect();
        findings.retain(|finding| !refused.contains(&key(finding)));
        let comments = self.ast.comments.iter();
        Reading {
            comments: comments.map(|found| found.offset..found.end).collect(),
            found,
            fixes: self.fixes(&findings),
        }
    }

    fn fixes(&self, findings: &[Finding]) -> Vec<Fix> {
        if findings.is_empty() {
            return Vec::new();
        }
        let owners = Owners::new(self.ast);
        let mut accepted = Accepted::default();
        for finding in findings {
            if accepted.covers(finding.start) {
                continue;
            }
            let edits = self
                .edits(&owners, finding)
                .filter(|edits| self.is_harmless(&owners, finding, edits));
            if let Some(edits) = edits {
                let key = (finding.rule, finding.start);
                if finding.rule == "prefer_initializing_formals" {
                    accepted.accept_each(key, edits);
                } else {
                    accepted.accept_alone(key, edits);
                }
            }
        }
        if accepted.fixes.is_empty() {
            self.renames(&owners, findings)
        } else {
            accepted.fixes
        }
    }

    fn renames(&self, owners: &Owners<'_>, findings: &[Finding]) -> Vec<Fix> {
        let mut accepted = Accepted::default();
        let mut scopes: HashMap<String, Vec<(String, Range<u32>)>> = HashMap::new();
        for finding in findings {
            let Some(rename) = self.renamed(owners, finding) else {
                continue;
            };
            let scopes = scopes.entry(rename.new).or_default();
            let scope = rename.scope;
            let is_free = scopes.iter().all(|(old, other)| {
                *old == rename.old || other.end <= scope.start || scope.end <= other.start
            });
            if is_free && accepted.accept_each((finding.rule, finding.start), rename.edits) {
                scopes.push((rename.old, scope));
            }
        }
        accepted.fixes
    }

    fn keeps_ignored_lines(&self, owners: &Owners<'_>, edit: &Edit) -> bool {
        let source = self.ast.source.as_str();
        let has_break = |start: u32, end: u32| source[start as usize..end as usize].contains('\n');
        let joins_lines = has_break(edit.start, edit.end) && !edit.text.contains('\n');
        if !joins_lines && !edit.text.contains('\n') {
            return true;
        }
        let rest = source[edit.end as usize..].split('\n').next();
        let rest = rest.unwrap_or_default();
        let ends_line = rest.trim().is_empty();
        let first = self.line_start(edit.start);
        let last = edit.end + position(rest.len());
        let starts_line = self.blank_before(edit.start) == first && edit.text.trim().is_empty();
        owners.ignored_in(first..last).all(|ignored| {
            if edit.start >= ignored.end {
                !joins_lines || ends_line || has_break(ignored.end, edit.start)
            } else if edit.end <= ignored.start {
                !joins_lines || starts_line || has_break(edit.end, ignored.start)
            } else {
                false
            }
        })
    }

    pub(super) fn is_harmless(
        &self,
        owners: &Owners<'_>,
        finding: &Finding,
        edits: &[Edit],
    ) -> bool {
        let ast = self.ast;
        let source = ast.source.as_str();
        let is_comment = finding.rule == "slash_for_doc_comments";
        let is_in_string = matches!(
            finding.rule,
            "unnecessary_brace_in_string_interps"
                | "unnecessary_string_escapes"
                | "use_raw_strings"
        );
        edits.iter().all(|edit| {
            let first = ast
                .comments
                .partition_point(|comment| comment.end <= edit.start);
            let keeps_comments = is_comment
                || ast.comments[first..]
                    .iter()
                    .take_while(|comment| comment.offset < edit.end)
                    .all(|comment| {
                        let text = ast.comment_text(comment);
                        edits.iter().any(|edit| edit.text.contains(text))
                    });
            let (start, end) = (edit.start as usize, edit.end as usize);
            let (before, after) = (&source[..start], &source[end..]);
            let is_apart = if edit.text.is_empty() {
                !joins(before, after)
            } else {
                !joins(before, &edit.text) && !joins(&edit.text, after)
            };
            keeps_comments && (is_in_string || is_apart) && self.keeps_ignored_lines(owners, edit)
        })
    }
}

fn is_generated(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| GENERATED.iter().any(|suffix| name.ends_with(suffix)))
}

pub fn fix(
    source: &str,
    path: &Path,
    options: &Options,
    settings: &Settings,
    libraries: &Libraries,
) -> Result<String> {
    if is_generated(path) {
        return Ok(source.to_owned());
    }
    let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
    let mark = &source[..source.len() - text.len()];
    let read = |text: &str, refused: &Refused| {
        let finish = |linter: &Linter<'_>, linted| linter.reading(linted, refused);
        match check(text, path, options, settings, libraries, finish) {
            Ok(reading) => Ok(Some(reading)),
            Err(Error::Syntax { .. } | Error::Unsupported { .. }) => Ok(None),
            Err(error) => Err(error),
        }
    };
    let fixed = Fixer { read }.run(text)?;
    Ok(fixed.map_or_else(|| source.to_owned(), |text| format!("{mark}{text}")))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeSet;

    use super::{Edit, Fix, Fixer, Reading, Refused};
    use crate::{Error, Result};

    fn read(text: &str, refused: &Refused) -> Option<Reading> {
        let found: BTreeSet<_> = (0_u32..)
            .zip(text.chars())
            .filter_map(|(at, c)| match c {
                '-' => Some(("minus", at)),
                '0'..='9' => Some(("number", at)),
                _ => None,
            })
            .collect();
        let new = |(rule, at)| match rule {
            "minus" => "+",
            _ if text[at as usize..].starts_with('0') => "1",
            _ => "0",
        };
        let fixes = found.iter().filter(|key| !refused.contains(key));
        let fixes = fixes.map(|&key| Fix {
            key,
            edits: vec![Edit::replace(key.1, key.1 + 1, new(key))],
        });
        (!text.contains("+!") && !text.contains("+?+")).then(|| Reading {
            comments: Vec::new(),
            fixes: fixes.collect(),
            found: found
                .iter()
                .copied()
                .filter(|key| key.0 == "minus")
                .collect(),
        })
    }

    fn fixed(text: &str) -> Result<Option<String>> {
        Fixer {
            read: |text: &str, refused: &Refused| Ok(read(text, refused)),
        }
        .run(text)
    }

    #[test]
    fn a_wrong_edit_does_not_stop_the_others() {
        for (before, after) in [
            ("---", "+++"),
            ("--!--", "+-!++"),
            ("-!", "-!"),
            ("-?-  -", "+?-  +"),
        ] {
            assert_eq!(fixed(before).unwrap().as_deref(), Some(after));
            assert_eq!(fixed(after).unwrap().as_deref(), Some(after));
        }
        assert_eq!(fixed("+!-").unwrap(), None);
    }

    #[test]
    fn a_text_that_never_settles_stays() {
        assert!(matches!(fixed("-0-!"), Err(Error::TooManyRounds)));
    }

    #[test]
    fn many_wrong_edits_take_a_bounded_time() {
        let text = "-!-".repeat(300);
        let reads = Cell::new(0);
        let fixer = Fixer {
            read: |text: &str, refused: &Refused| {
                reads.set(reads.get() + 1);
                Ok(read(text, refused))
            },
        };
        let once = fixer.run(&text).unwrap().unwrap();
        assert!(reads.get() < 2_000, "{}", reads.get());
        assert_eq!(fixer.run(&once).unwrap().unwrap(), once);
        assert!(!once.contains("+!"));
    }
}
