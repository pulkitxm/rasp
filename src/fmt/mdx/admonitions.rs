use std::borrow::Cow;

use crate::fmt::markdown_lines::fence_marker;
use oxc_formatter_markdown::mdx::{Marker, marker};

pub(super) enum Line<'l> {
    Plain,
    Marker { before: String, text: &'l str },
    Outside,
    Code,
}

struct Fence {
    marker: String,
    quotes: usize,
    indent: usize,
}

struct Open {
    size: usize,
    quotes: usize,
    indent: usize,
    column: usize,
}

struct Item {
    quotes: usize,
    start: usize,
    least: usize,
}

#[derive(Default)]
pub(super) struct Admonitions {
    open: Vec<Open>,
    items: Vec<Item>,
    fence: Option<Fence>,
    quotes: usize,
    is_below_text: bool,
    is_in_paragraph: bool,
    is_unclear: bool,
}

struct Place<'l> {
    prefix: &'l str,
    before: &'l str,
    inside: &'l str,
    content: &'l str,
    quotes: usize,
    indent: usize,
}

impl<'l> Place<'l> {
    fn of(line: &'l str, most_quotes: usize) -> Self {
        let mut content = line.trim_start_matches([' ', '\t']);
        for _ in 0..most_quotes {
            let Some(after) = content.strip_prefix('>') else {
                break;
            };
            content = after.trim_start_matches([' ', '\t']);
        }
        let prefix = line.strip_suffix(content).unwrap_or_default();
        let inside = prefix.rsplit_once('>').map_or(prefix, |(_, after)| {
            after.strip_prefix(' ').unwrap_or(after)
        });
        let before = prefix.strip_suffix(inside).unwrap_or_default();
        let start = width_from(0, before);
        Self {
            prefix,
            before,
            inside,
            content,
            quotes: prefix.matches('>').count(),
            indent: width_from(start, inside) - start,
        }
    }

    fn indent_in(&self, quotes: usize) -> usize {
        if quotes == self.quotes {
            return self.indent;
        }
        let end = self.prefix.match_indices('>').nth(quotes);
        let outer = end.and_then(|(end, _)| self.prefix.get(..end));
        outer.map_or(self.indent, |outer| Self::of(outer, quotes).indent)
    }
}

pub(super) fn width_from(start: usize, text: &str) -> usize {
    text.chars().fold(start, |width, c| match c {
        '\t' => width + 4 - width % 4,
        _ => width + 1,
    })
}

fn without_columns(place: &Place<'_>, columns: usize, keeps_tabs: bool) -> String {
    let mut column = width_from(0, place.before);
    let end = column + columns;
    let mut rest = place.inside.chars();
    while column < end
        && let Some(c) = rest.next()
    {
        column = width_from(column, c.encode_utf8(&mut [0; 4]));
    }
    let mut out = " ".repeat(column.saturating_sub(end));
    if keeps_tabs {
        out.push_str(rest.as_str());
    } else {
        out.push_str(&" ".repeat(width_from(column, rest.as_str()) - column));
    }
    out
}

fn is_rule(text: &str) -> bool {
    ['-', '*', '_'].iter().any(|mark| {
        text.matches(*mark).count() >= 3 && text.chars().all(|c| c == *mark || c.is_whitespace())
    })
}

fn item(text: &str, quotes: usize, column: usize, origin: usize) -> Option<(Item, &str)> {
    let after = text.strip_prefix(['-', '*', '+']).or_else(|| {
        let after = text.trim_start_matches(|c: char| c.is_ascii_digit());
        let digits = text.len() - after.len();
        (1..=9)
            .contains(&digits)
            .then(|| after.strip_prefix(['.', ')']))
            .flatten()
    })?;
    let content = after.trim_start();
    if is_rule(text) || (content.len() == after.len() && !after.is_empty()) {
        return None;
    }
    let marker = column + text.len() - after.len();
    let blank = after.strip_suffix(content).unwrap_or_default();
    let least = marker + 1;
    let start = if content.is_empty() {
        least
    } else {
        width_from(marker, blank)
    };
    let least = if start > marker + 4 { least } else { start };
    Some((
        Item {
            quotes,
            start: start - origin,
            least: least - origin,
        },
        content,
    ))
}

fn footnote(text: &str, quotes: usize, container: usize) -> Option<(Item, &str)> {
    let (label, after) = text.strip_prefix("[^")?.split_once(']')?;
    let content = after.strip_prefix(':')?.trim_start();
    let is_label = !label.is_empty() && !label.contains(|c: char| c == '[' || c.is_whitespace());
    let start = container + 4;
    is_label.then_some((
        Item {
            quotes,
            start,
            least: start,
        },
        content,
    ))
}

fn is_titled_in_place(before: &str) -> bool {
    let after = before.trim_start_matches([' ', '>']);
    let quotes = before.strip_suffix(after).unwrap_or_default();
    after.trim_start_matches('\t').is_empty()
        && !(quotes.contains('>') && quotes.starts_with(' '))
        && !quotes.trim_end().contains("  ")
}

fn is_admonition(text: &str, name: &str, before: &str) -> bool {
    let after = text
        .trim_start_matches(':')
        .strip_prefix(name)
        .unwrap_or_default();
    let title = after.trim();
    if title.is_empty() {
        true
    } else if after.starts_with(['[', '{']) {
        title.ends_with([']', '}'])
    } else {
        after.starts_with([' ', '\t']) && is_titled_in_place(before)
    }
}

fn starts_with_text(text: &str) -> bool {
    let bare = text.trim_start_matches(['*', '_', '~', '!']);
    let is_code = bare.starts_with("import ") || bare.starts_with("export ");
    let is_definition = bare.starts_with('[') && bare.contains("]:");
    let is_markup = bare.starts_with(['{', '<']) && !text.trim_end().ends_with(['}', '>']);
    let is_word = |c: char| c.is_alphabetic() || matches!(c, ':' | '[' | '"' | '\'' | '(' | '`');
    is_markup || !is_code && !is_definition && bare.starts_with(is_word)
}

fn continues_text(text: &str) -> bool {
    let text = text.trim_end();
    starts_with_text(text)
        && fence_marker(text).is_none()
        && !matches!(marker(text, false), Some((Marker::Open(_), _)))
}

impl Admonitions {
    fn closed_by(&self, place: &Place<'_>) -> Option<usize> {
        let (Marker::Close(closing), _) = marker(place.content.trim_end(), false)? else {
            return None;
        };
        self.open.iter().position(|open| {
            open.size <= closing && open.quotes == place.quotes && open.indent <= place.indent
        })
    }

    fn open_with(&mut self, new: Open) {
        let beside = || {
            self.open
                .iter()
                .filter(|open| open.quotes == new.quotes && open.indent == new.indent)
        };
        let never_closes = beside().any(|open| open.size <= new.size);
        let holds_no_more = beside().any(|open| open.column >= new.column);
        if !(never_closes && holds_no_more) {
            self.open.push(new);
        }
    }

    pub(super) const fn is_in_code(&self) -> bool {
        self.fence.is_some()
    }

    pub(super) fn dedented<'l>(&self, line: &'l str) -> Cow<'l, str> {
        if self.open.iter().all(|open| open.column <= open.indent) {
            return Cow::Borrowed(line);
        }
        let most_quotes = self.fence.as_ref().map_or(usize::MAX, |fence| fence.quotes);
        let place = Place::of(line, most_quotes);
        let mut indent = 0;
        let mut dedent = 0;
        let mut most = 0;
        for open in &self.open {
            if open.quotes != place.quotes || open.indent > place.indent {
                continue;
            }
            if open.indent != indent {
                dedent += most;
                (indent, most) = (open.indent, 0);
            }
            most = most.max(open.column.saturating_sub(open.indent));
        }
        dedent += most.min(place.indent.saturating_sub(indent));
        if dedent == 0 {
            return Cow::Borrowed(line);
        }
        let inside = without_columns(&place, dedent, self.is_in_code());
        Cow::Owned(format!("{}{inside}{}", place.before, place.content))
    }

    fn stays_in_code(&mut self, line: &str) -> Result<bool, String> {
        let Some(fence) = &self.fence else {
            return Ok(false);
        };
        let place = Place::of(line, fence.quotes);
        let text = place.content.trim_end();
        if self.closed_by(&place).is_some() {
            return Err("an admonition ends inside of a code block".to_owned());
        }
        let is_left =
            place.quotes < fence.quotes || (!text.is_empty() && place.indent < fence.indent);
        let is_closed = text.starts_with(&fence.marker)
            && fence_marker(text).is_some_and(|marker| marker == text);
        if is_left || is_closed {
            self.fence = None;
        }
        Ok(!is_left)
    }

    fn leave(&mut self, place: &Place<'_>, is_below_text: bool, is_in_paragraph: bool) -> bool {
        let origin = width_from(0, place.before);
        let is_item = || item(place.content, place.quotes, origin + place.indent, origin).is_some();
        self.is_unclear |= (!is_below_text || is_item())
            && self.items.iter().any(|item| {
                item.quotes <= place.quotes
                    && (item.least..item.start).contains(&place.indent_in(item.quotes))
            });
        if !(is_in_paragraph && continues_text(place.content)) {
            self.items.retain(|item| {
                item.quotes <= place.quotes && item.start <= place.indent_in(item.quotes)
            });
        }
        let left = self.open.iter().position(|open| {
            open.quotes > place.quotes
                || (open.quotes == place.quotes && open.indent > place.indent)
        });
        if let Some(left) = left {
            self.open.truncate(left);
        }
        left.is_some()
    }

    fn item_start(&self, quotes: usize) -> usize {
        let item = self.items.last().filter(|item| item.quotes == quotes);
        item.map_or(0, |item| item.start)
    }

    fn container(&self, quotes: usize) -> usize {
        let item = self.item_start(quotes);
        let open = self.open.last().filter(|open| open.quotes == quotes);
        open.map_or(item, |open| item.max(open.column))
    }

    fn enter<'l>(&mut self, place: &Place<'l>) -> (&'l str, usize) {
        let (mut text, mut quotes) = (place.content, place.quotes);
        let mut origin = width_from(0, place.before);
        let mut column = origin + place.indent;
        loop {
            if let Some(after) = text.strip_prefix('>') {
                quotes += 1;
                text = after.trim_start();
                let blank = after.strip_suffix(text).unwrap_or_default();
                let inside = blank.strip_prefix(' ').unwrap_or(blank);
                origin = column + 1 + blank.len() - inside.len();
                column = width_from(origin, inside);
            } else if let Some((item, content)) = item(text, quotes, column, origin)
                .or_else(|| footnote(text, quotes, self.container(quotes)))
            {
                column = origin + item.start;
                self.items.push(item);
                text = content;
            } else {
                break;
            }
        }
        self.quotes = quotes;
        (text, column - origin)
    }

    pub(super) fn read<'l>(&mut self, line: &'l str) -> Result<Line<'l>, String> {
        if self.stays_in_code(line)? {
            return Ok(Line::Code);
        }
        let read = self.read_text(line);
        if self.is_unclear {
            return Err("a list or a footnote is not in line with the block around it".to_owned());
        }
        Ok(read)
    }

    fn read_text<'l>(&mut self, line: &'l str) -> Line<'l> {
        let place = Place::of(line, usize::MAX);
        let is_in_paragraph = std::mem::take(&mut self.is_in_paragraph);
        if place.content.trim().is_empty() {
            self.is_below_text = false;
            return Line::Plain;
        }
        let closed = self.closed_by(&place);
        let is_below_text = std::mem::replace(&mut self.is_below_text, closed.is_none());
        if let Some(closed) = closed {
            let indent = self.open.get(closed).map_or(0, |open| open.indent);
            self.open.truncate(closed);
            self.items.retain(|item| {
                item.quotes < place.quotes || (item.quotes == place.quotes && item.start <= indent)
            });
            let quotes = place.prefix.trim_end_matches([' ', '\t']);
            let space = if quotes.is_empty() { "" } else { " " };
            return Line::Marker {
                before: format!("{quotes}{space}{}", " ".repeat(indent)),
                text: place.content,
            };
        }
        let is_outside = self.leave(&place, is_below_text, is_in_paragraph);
        let (text, column) = self.enter(&place);
        let before = line.strip_suffix(text).unwrap_or_default();
        if let Some(marker) = fence_marker(text.trim_end()) {
            self.is_below_text = false;
            self.fence = Some(Fence {
                marker: marker.to_owned(),
                quotes: self.quotes,
                indent: self.item_start(self.quotes),
            });
            return Line::Code;
        }
        if let Some((Marker::Open(size), name)) = marker(text.trim_end(), false)
            && is_admonition(text, name, before)
        {
            self.is_below_text = false;
            self.open_with(Open {
                size,
                quotes: self.quotes,
                indent: self.item_start(self.quotes),
                column,
            });
            return Line::Marker {
                before: before.to_owned(),
                text,
            };
        }
        self.is_in_paragraph = continues_text(text);
        if is_outside && is_below_text && starts_with_text(text) {
            Line::Outside
        } else {
            Line::Plain
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Admonitions, Line};

    fn read(text: &str) -> (usize, usize) {
        let mut admonitions = Admonitions::default();
        let markers = text
            .lines()
            .filter(|line| matches!(admonitions.read(line), Ok(Line::Marker { .. })))
            .count();
        (markers, admonitions.open.len())
    }

    #[test]
    fn a_marker_that_an_earlier_one_covers_is_not_kept_open() {
        assert_eq!(read(&":::a\nx\n\n".repeat(1000)), (1000, 1));
        assert_eq!(read(&"::::a\n\n  :::b\n\n".repeat(1000)), (2000, 2));
        assert_eq!(read("::::a\n:::b\n"), (2, 2));
        assert_eq!(read("::::a\n:::b\nx\n:::\n::::\n"), (4, 0));
        assert_eq!(read(":::a\n::::b\nx\n::::\n:::\n"), (3, 0));
    }
}
