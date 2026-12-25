use std::ops::Range;

pub(super) struct Margin<'a> {
    quotes: usize,
    column: usize,
    pub(super) text: &'a str,
}

pub(super) fn margin(line: &str) -> Margin<'_> {
    after_margin(line, 0)
}

fn after_margin(line: &str, start: usize) -> Margin<'_> {
    let text = line.trim_start_matches([' ', '\t', '>']);
    let margin = line.get(..line.len() - text.len()).unwrap_or_default();
    Margin {
        quotes: margin.matches('>').count(),
        column: margin.bytes().fold(start, |column, byte| match byte {
            b'\t' => column + 4 - column % 4,
            _ => column + 1,
        }),
        text,
    }
}

pub(super) fn after_list_marker(text: &str) -> Option<&str> {
    let rest = text.strip_prefix(['-', '*', '+']).or_else(|| {
        let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
        rest.strip_prefix(['.', ')'])
            .filter(|_| (1..=9).contains(&(text.len() - rest.len())))
    })?;
    rest.starts_with([' ', '\t']).then_some(rest)
}

pub(super) fn item_column(line: &str) -> Option<usize> {
    let margin = margin(line);
    (margin.text.starts_with('|') || after_list_marker(margin.text).is_some())
        .then_some(margin.column)
}

pub(super) fn code_spans(line: &str) -> Vec<Range<usize>> {
    code_spans_before(line, line.len())
}

pub(super) fn in_code_span(line: &str, at: usize) -> bool {
    code_spans_before(line, at)
        .last()
        .is_some_and(|span| span.contains(&at))
}

fn code_spans_before(line: &str, most: usize) -> Vec<Range<usize>> {
    let run = |from: usize, to: usize| {
        let start = from + line.get(from..to)?.find('`')?;
        let ticks = line.get(start..)?;
        Some(start..start + ticks.len() - ticks.trim_start_matches('`').len())
    };
    let mut spans = Vec::new();
    let mut at = 0;
    while let Some(mut open) = run(at, most) {
        let before = line.get(..open.start).unwrap_or_default();
        let slashes = before.len() - before.trim_end_matches('\\').len();
        open.start += slashes % 2;
        at = open.end;
        if open.is_empty() {
            continue;
        }
        let close = std::iter::successors(run(at, line.len()), |close| run(close.end, line.len()))
            .find(|close| close.len() == open.len());
        at = close.map_or(line.len(), |close| close.end);
        spans.push(open.start..at);
    }
    spans
}

struct Fence<'a> {
    marker: &'a str,
    quotes: usize,
    column: usize,
}

#[derive(Default)]
pub(super) struct FenceTracker<'a> {
    open: Option<Fence<'a>>,
    items: Vec<usize>,
}

impl<'a> FenceTracker<'a> {
    pub(super) fn covers(&mut self, line: &'a str) -> bool {
        let Margin {
            mut quotes,
            mut column,
            mut text,
        } = margin(line);
        let code = text.trim_end();
        if let Some(Fence { marker, .. }) = self
            .open
            .as_ref()
            .filter(|fence| quotes >= fence.quotes && (column >= fence.column || code.is_empty()))
        {
            if code.starts_with(marker) && code.trim_matches(|c| marker.starts_with(c)).is_empty() {
                self.open = None;
            }
            return true;
        }
        self.open = None;
        if code.is_empty() {
            return false;
        }
        while self.items.pop_if(|item| *item > column).is_some() {}
        loop {
            if let Some(marker) = fence_marker(text.trim_end()) {
                self.open = Some(Fence {
                    marker,
                    quotes,
                    column: self.items.last().copied().unwrap_or_default(),
                });
                return true;
            }
            let Some(rest) = after_list_marker(text) else {
                return false;
            };
            let inner = after_margin(rest, column + text.len() - rest.len());
            quotes += inner.quotes;
            column = inner.column;
            text = inner.text;
            self.items.push(column);
        }
    }
}

fn fence_marker(line: &str) -> Option<&str> {
    let first = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let length = line.len() - line.trim_start_matches(first).len();
    let info = line.get(length..)?;
    (length > 2 && !(first == '`' && info.contains('`')))
        .then(|| line.get(..length))
        .flatten()
}
