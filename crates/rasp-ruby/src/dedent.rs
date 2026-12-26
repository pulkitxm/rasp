use std::collections::HashSet;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use crate::ast::{LocKey, Node};
use crate::kind::Kind;
use crate::source::Range;

const HEREDOCS: &[Kind] = &[Kind::Str, Kind::Dstr, Kind::Xstr];

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

fn indent(line: &str) -> &str {
    let text = line.trim_start_matches([' ', '\t']);
    line.strip_suffix(text).unwrap_or(line)
}

fn is_blank(line: &str) -> bool {
    line.bytes().all(is_space)
}

#[must_use]
pub fn reads_as_blank(line: &str) -> bool {
    let mut parts = line.split('\\');
    let is_space = |text: &str| text.chars().all(char::is_whitespace);
    parts.next().is_none_or(is_space)
        && parts.all(|part| {
            let code = |c: char| c.is_ascii_hexdigit() || matches!(c, '{' | '}');
            let rest = if part.starts_with(['x', 'u', '0', '1', '2', '3', '4', '5', '6', '7']) {
                part.trim_start_matches(['x', 'u']).trim_start_matches(code)
            } else {
                part.strip_prefix(['f', 'n', 'r', 's', 't', 'v'])
                    .unwrap_or(part)
            };
            is_space(rest)
        })
}

#[must_use]
pub fn joins_a_literal(heredoc: Node<'_>) -> bool {
    heredoc.parent().is_some_and(|parent| parent.is(Kind::Dstr))
}

fn is_continued(line: &str) -> bool {
    let kept = line.trim_end_matches('\\');
    !(line.len() - kept.len()).is_multiple_of(2)
}

fn wider(width: usize, byte: u8) -> usize {
    if byte == b'\t' {
        (width / 8 + 1) * 8
    } else {
        width + 1
    }
}

fn bodies<'a>(node: Node<'a>) -> Option<(Range<'a>, Range<'a>)> {
    node.is_any(HEREDOCS).then(|| {
        Some((
            node.loc(LocKey::HeredocBody)?,
            node.loc(LocKey::HeredocEnd)?,
        ))
    })?
}

fn text_lines(node: Node<'_>) -> Vec<&str> {
    let Some((body, _)) = bodies(node) else {
        return Vec::new();
    };
    let mut other = HashSet::new();
    for part in node.each_node().skip(1) {
        if part.is(Kind::Begin) {
            other.extend(part.range().first_line() + 1..=part.last_line());
        } else if let Some((body, end)) = bodies(part) {
            other.extend(body.first_line()..=end.first_line());
        }
    }
    (body.first_line()..)
        .zip(body.source().lines())
        .filter_map(|(number, line)| (!other.contains(&number)).then_some(line))
        .collect()
}

fn width(line: &str, start: usize) -> usize {
    indent(line).bytes().fold(start, wider)
}

struct Widths {
    with_blank_lines: usize,
    without: usize,
}

fn widths(lines: &[&str]) -> Widths {
    let mut found = Widths {
        with_blank_lines: usize::MAX,
        without: usize::MAX,
    };
    let mut carried = 0;
    for line in lines {
        let whole = width(line, carried);
        carried = if is_blank(line) { whole } else { 0 };
        if carried == 0 && !is_blank(line) {
            found.with_blank_lines = found.with_blank_lines.min(whole);
            found.without = found.without.min(width(line, 0));
        }
    }
    found
}

#[must_use]
pub fn counts_blank_lines(node: Node<'_>) -> bool {
    let lines = text_lines(node);
    let found = widths(&lines);
    found.without == usize::MAX
        || found.with_blank_lines != found.without
        || lines.iter().any(|line| is_continued(line))
}

fn written_out(text: &str) -> Option<&str> {
    let spaces = text.strip_prefix("#{'")?.strip_suffix("'}")?;
    spaces
        .chars()
        .all(char::is_whitespace)
        .then(|| indent(spaces))
}

fn hash_rest(line: &str, limit: usize, hasher: &mut impl Hasher) {
    let indent = indent(line);
    let text = line.strip_prefix(indent).unwrap_or(line);
    let mut reached = 0;
    let cut = indent
        .bytes()
        .take_while(|byte| {
            reached = wider(reached, *byte);
            reached <= limit
        })
        .count();
    let left = indent.get(cut..).unwrap_or_default();
    let escaped = text.strip_prefix('\\');
    let kept = escaped.map_or_else(|| written_out(text).unwrap_or_default(), self::indent);
    for byte in left.bytes().chain(kept.bytes()) {
        byte.hash(hasher);
    }
    b'\n'.hash(hasher);
    (escaped.is_some() && reads_as_blank(text)).hash(hasher);
    let column = width(line, 0);
    let missing = limit.saturating_sub(column);
    escaped.map(|_| missing).unwrap_or_default().hash(hasher);
    let may_be_tab =
        |code: &&str| code.starts_with(['t', 'u', 'x', '0', '1', '2', '3', '4', '5', '6', '7']);
    escaped
        .filter(may_be_tab)
        .filter(|_| missing > 0)
        .map(|_| column % 8)
        .hash(hasher);
}

fn hash_lines(lines: &[&str], limit: usize) -> u64 {
    let mut hasher = DefaultHasher::new();
    for line in lines {
        hash_rest(line, limit, &mut hasher);
    }
    hasher.finish()
}

fn readings(node: Node<'_>) -> Vec<u64> {
    let lines = text_lines(node);
    let opener = node.source();
    if !opener.starts_with("<<~") {
        return vec![hash_lines(&lines, 0)];
    }
    let Widths {
        with_blank_lines,
        without,
    } = widths(&lines);
    if opener.starts_with("<<~'") {
        return vec![hash_lines(&lines, without)];
    }
    if lines.iter().any(|line| is_continued(line)) {
        let widths = [with_blank_lines, without].map(|width| width as u64);
        return [&[hash_lines(&lines, 0)], &widths[..]].concat();
    }
    let mut readings = [with_blank_lines, without]
        .map(|limit| hash_lines(&lines, limit))
        .to_vec();
    readings.dedup();
    readings
}

fn may_hold_heredocs(text: &str) -> bool {
    text.match_indices("<<").any(|(at, _)| {
        let next = text.as_bytes().get(at + 2);
        next.is_some_and(|next| !matches!(next, b' ' | b'\n' | b'='))
    })
}

pub fn hash(root: Node<'_>, hasher: &mut impl Hasher) {
    if !may_hold_heredocs(root.source()) {
        return;
    }
    for node in root.each_node().filter(|node| bodies(*node).is_some()) {
        readings(node).hash(hasher);
        if joins_a_literal(node) {
            node.source().hash(hasher);
            bodies(node).map(|(body, _)| body.source()).hash(hasher);
        }
    }
}
