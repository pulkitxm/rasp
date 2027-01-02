use std::borrow::Cow;
use std::cell::OnceCell;
use std::ops::{Range, RangeInclusive};

use super::links::References;
use super::tokens::{Kind, Token, Tree};

#[derive(Debug, Default)]
pub(super) struct Page<'a> {
    pub(super) text: &'a str,
    pub(super) front: Vec<&'a str>,
    pub(super) lines: Vec<&'a str>,
    pub(super) tree: Tree<'a>,
    pub(super) references: OnceCell<References>,
    starts: Vec<usize>,
}

impl<'a> Page<'a> {
    pub(super) fn new(front: &'a str, text: &'a str, readable: &'a str) -> Self {
        let starts: Vec<usize> = std::iter::once(0)
            .chain(memchr::memchr_iter(b'\n', text.as_bytes()).map(|at| at.saturating_add(1)))
            .collect();
        Self {
            text,
            front: front.lines().collect(),
            lines: readable.split('\n').collect(),
            tree: Tree::parse(text, &starts),
            references: OnceCell::new(),
            starts,
        }
    }

    pub(super) fn line(&self, number: usize) -> &'a str {
        number
            .checked_sub(1)
            .and_then(|at| self.lines.get(at))
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn numbered(&self) -> impl Iterator<Item = (usize, &'a str)> {
        (1..).zip(self.lines.iter().copied())
    }

    pub(super) fn written(&self, number: usize) -> &'a str {
        let start = self.start_of(number);
        let end = self
            .starts
            .get(number)
            .map_or(self.text.len(), |next| next.saturating_sub(1));
        self.text.get(start..end).unwrap_or_default()
    }

    pub(super) fn start_of(&self, number: usize) -> usize {
        number
            .checked_sub(1)
            .and_then(|at| self.starts.get(at))
            .copied()
            .unwrap_or(self.text.len())
    }

    pub(super) fn column(&self, token: &Token) -> usize {
        token.start.saturating_sub(self.start_of(token.start_line))
    }

    pub(super) fn end_column(&self, token: &Token) -> usize {
        token.end.saturating_sub(self.start_of(token.end_line))
    }

    pub(super) fn on_first_line(&self, token: &Token) -> Range<usize> {
        let first = self.tree.text(token).lines().next().unwrap_or_default();
        let start = self.column(token);
        start..start.saturating_add(first.len())
    }

    pub(super) fn is_blank(&self, number: usize) -> bool {
        is_blank(self.line(number))
    }

    pub(super) fn lines_of(&self, kinds: &[Kind]) -> Lines {
        let mut lines = Lines::default();
        for (_, token) in self.tree.of(kinds) {
            lines.add(token.start_line..=token.end_line);
        }
        lines
    }

    pub(super) fn has_title(&self, pattern: Option<&str>) -> bool {
        match pattern {
            None => self.front.iter().any(|line| is_title(line)),
            Some("") => false,
            Some(pattern) => regex::RegexBuilder::new(pattern)
                .case_insensitive(true)
                .build()
                .is_ok_and(|pattern| self.front.iter().any(|line| pattern.is_match(line))),
        }
    }
}

fn is_title(line: &str) -> bool {
    let line = line.trim_start();
    let line = line.strip_prefix('"').unwrap_or(line);
    line.get(..5)
        .filter(|word| word.eq_ignore_ascii_case("title"))
        .and_then(|_| line.get(5..))
        .is_some_and(|rest| {
            let rest = rest.strip_prefix('"').unwrap_or(rest);
            rest.trim_start().starts_with([':', '='])
        })
}

#[derive(Debug, Default)]
pub(super) struct Lines(Vec<bool>);

impl Lines {
    pub(super) fn add(&mut self, lines: RangeInclusive<usize>) {
        let end = lines.end().saturating_add(1);
        if self.0.len() < end {
            self.0.resize(end, false);
        }
        self.set(lines, true);
    }

    pub(super) fn remove(&mut self, line: usize) {
        self.set(line..=line, false);
    }

    fn set(&mut self, lines: RangeInclusive<usize>, value: bool) {
        if let Some(lines) = self.0.get_mut(lines) {
            lines.fill(value);
        }
    }

    pub(super) fn has(&self, line: usize) -> bool {
        self.0.get(line).copied().unwrap_or_default()
    }
}

pub(super) const fn is_space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

pub(super) fn units(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.encode_utf16().count()
    }
}

pub(super) fn is_blank(line: &str) -> bool {
    if line.trim_matches(is_space).is_empty() {
        return true;
    }
    if !line.contains("--") && !line.contains('>') {
        return false;
    }
    without_comments(line)
        .chars()
        .all(|c| c == '>' || is_space(c))
}

fn without_comments(line: &str) -> String {
    const START: &str = "<!--";
    const END: &str = "-->";
    let mut text = line.to_owned();
    while let Some(end) = text.find(END) {
        let start = text.find(START).filter(|start| *start < end);
        drop(text.drain(start.unwrap_or_default()..end.saturating_add(END.len())));
    }
    if let Some(start) = text.find(START) {
        text.truncate(start);
    }
    text
}

pub(super) fn with_plain_lines(source: &str) -> Cow<'_, str> {
    if memchr::memchr(b'\r', source.as_bytes()).is_none() {
        return Cow::Borrowed(source);
    }
    Cow::Owned(source.replace("\r\n", "\n").replace('\r', "\n"))
}

pub(super) fn split_front(text: &str) -> (&str, &str) {
    text.split_at_checked(front_end(text).unwrap_or_default())
        .unwrap_or(("", text))
}

fn front_end(text: &str) -> Option<usize> {
    let is_gap = |c: char| matches!(c, ' ' | '\t' | '\n' | '\u{c}');
    let mut lines = text.split_inclusive('\n');
    let first = lines.next()?;
    let ends: &[&str] = match first.trim_end_matches(is_gap) {
        "---" => &["---"],
        "+++" => &["+++", "..."],
        "{" => &["}"],
        _ => return None,
    };
    if !first.ends_with('\n') {
        return None;
    }
    let mut end = first.len();
    let is_end = |line: &str| ends.contains(&line.trim_end_matches(is_gap));
    loop {
        let line = lines.next()?;
        end = end.saturating_add(line.len());
        if is_end(line) {
            break;
        }
    }
    let blank = lines.take_while(|line| line.trim_matches(is_gap).is_empty());
    Some(blank.fold(end, |end, line| end.saturating_add(line.len())))
}

pub(super) fn without_comment_text(text: &str) -> Cow<'_, str> {
    const START: &str = "<!--";
    const END: &str = "-->";
    let mut cleared = Cow::Borrowed(text);
    let mut from = 0;
    while let Some(start) = find_from(text, START, from) {
        let Some(end) = find_from(text, END, start.saturating_add(2)) else {
            break;
        };
        let inside = start.saturating_add(START.len());
        from = end.saturating_add(END.len());
        if end > inside
            && let Some(comment) = text.get(inside..end)
            && is_comment(before_on_its_line(text, start), comment)
        {
            let dots = with_dots(comment);
            cleared.to_mut().replace_range(inside..end, &dots);
        }
    }
    cleared
}

fn find_from(text: &str, wanted: &str, from: usize) -> Option<usize> {
    text.get(from..)?
        .find(wanted)
        .map(|at| at.saturating_add(from))
}

fn before_on_its_line(text: &str, at: usize) -> &str {
    let before = text.get(..at).unwrap_or_default();
    before.rsplit_once('\n').map_or(before, |(_, line)| line)
}

fn is_comment(before: &str, comment: &str) -> bool {
    let may_be_in_a_table = before.trim_start_matches(' ').starts_with('|');
    before.trim_matches(is_space).is_empty()
        || !((may_be_in_a_table && comment.contains('\n'))
            || comment.starts_with('>')
            || comment.starts_with("->")
            || comment.ends_with('-')
            || comment.contains("--"))
}

fn with_dots(comment: &str) -> String {
    let mut text = String::with_capacity(comment.len());
    for line in comment.split_inclusive('\n') {
        let (line, end) = line
            .strip_suffix('\n')
            .map_or((line, ""), |line| (line, "\n"));
        let kept = if end.is_empty() {
            line.len()
        } else {
            line.trim_end_matches(' ').len()
        };
        let dot = |(at, byte)| if byte == b' ' && at < kept { ' ' } else { '.' };
        text.extend(line.bytes().enumerate().map(dot));
        text.push_str(end);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{is_blank, split_front, without_comment_text};

    #[test]
    fn front_matter_ends_before_the_first_written_line() {
        for (text, front) in [
            ("---\na: 1\n---\n\n\n# A\n", "---\na: 1\n---\n\n\n"),
            ("---\na: 1\n---\n\n  # A\n", "---\na: 1\n---\n\n"),
            ("---\na: 1\n----\n# A\n", ""),
            ("+++\na = 1\n...\nA", "+++\na = 1\n...\n"),
            ("---\na: 1\n---\n\u{a0}\nA", "---\na: 1\n---\n"),
            ("{\n\"a\": 1\n}\nA", "{\n\"a\": 1\n}\n"),
            ("---\na: 1\n---", "---\na: 1\n---"),
            ("# A\n\n---\n\nb\n\n---\n", ""),
        ] {
            assert_eq!(split_front(text).0, front, "{text:?}");
        }
    }

    #[test]
    fn a_line_with_nothing_but_comments_is_blank() {
        for line in [
            "",
            " \t",
            "> >",
            "<!-- a -->",
            "a -->",
            "<!-- a",
            "> <!-- a --> >",
        ] {
            assert!(is_blank(line), "{line:?}");
        }
        for line in ["a", "<!-- a --> b", "a <!-- b -->", "--"] {
            assert!(!is_blank(line), "{line:?}");
        }
    }

    #[test]
    fn comments_keep_their_size() {
        for (text, cleared) in [
            ("a <!-- b c --> d", "a <!-- . . --> d"),
            ("<!-- ä\t \n b-->", "<!-- ....\n .-->"),
            ("a <!-- b -- c -->", "a <!-- b -- c -->"),
            ("<!-- b", "<!-- b"),
        ] {
            assert_eq!(without_comment_text(text), cleared, "{text:?}");
        }
    }
}
