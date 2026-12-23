use std::cell::OnceCell;

use super::tree::advance;

pub(super) struct Backquote {
    pub(super) start: usize,
    pub(super) stop: usize,
    pub(super) quoted: bool,
}

#[derive(Clone, Copy)]
struct Read {
    at: usize,
    char: char,
}

struct Place {
    at: usize,
    line: usize,
    column: usize,
}

struct Around {
    at: usize,
    chars: Vec<Read>,
    columns: Vec<(usize, usize)>,
}

pub(super) struct Backquotes {
    all: Vec<Backquote>,
    around: Vec<Option<usize>>,
    places: OnceCell<Vec<Vec<Place>>>,
}

impl Backquotes {
    pub(super) fn new(mut all: Vec<Backquote>) -> Self {
        all.sort_by_key(|quote| quote.start);
        let mut around = Vec::with_capacity(all.len());
        let mut open: Vec<(usize, usize)> = Vec::new();
        for (at, quote) in all.iter().enumerate() {
            while open.pop_if(|(_, stop)| *stop < quote.start).is_some() {}
            around.push(open.last().map(|(outer, _)| *outer));
            open.push((at, quote.stop));
        }
        Self {
            all,
            around,
            places: OnceCell::new(),
        }
    }

    fn inside(&self, offset: usize, closes: bool) -> Option<usize> {
        let last = self.all.partition_point(|quote| quote.start <= offset);
        let mut inside = last.checked_sub(1);
        while let Some(at) = inside
            && self.all.get(at)?.stop < offset + usize::from(closes)
        {
            inside = self.around.get(at).copied().flatten();
        }
        inside
    }

    pub(super) fn contain(&self, offset: usize) -> bool {
        self.inside(offset, false).is_some()
    }

    pub(super) fn position(
        &self,
        (offset, closes): (usize, bool),
        src: &str,
        lines: &[usize],
        plain: impl Fn(usize) -> (usize, usize),
    ) -> Option<(usize, usize)> {
        let inside = self.inside(offset, closes)?;
        let places = self
            .places
            .get_or_init(|| self.places(src, lines, plain))
            .get(inside)?;
        let before = places.partition_point(|place| place.at < offset);
        let place = places.get(before).or_else(|| places.last())?;
        Some((place.line, place.column))
    }

    fn places(
        &self,
        src: &str,
        lines: &[usize],
        plain: impl Fn(usize) -> (usize, usize),
    ) -> Vec<Vec<Place>> {
        let mut starts = Cursor::new(src, lines);
        let mut shown = Cursor::new(src, lines);
        let mut places: Vec<Vec<Place>> = Vec::with_capacity(self.all.len());
        let mut open: Vec<Around> = Vec::new();
        for (at, quote) in self.all.iter().enumerate() {
            let around = self.around.get(at).copied().flatten();
            while open.pop_if(|outer| Some(outer.at) != around).is_some() {}
            let (chars, (mut line, mut column)) = open.last().map_or_else(
                || {
                    let text = src.get(quote.start..=quote.stop).unwrap_or_default();
                    let chars = text.char_indices().map(|(at, char)| Read {
                        at: quote.start + at,
                        char,
                    });
                    let (line, column) = plain(quote.start);
                    (chars.collect(), (line, 1 + starts.width(line, column - 1)))
                },
                |Around { chars, columns, .. }| {
                    let start = chars.partition_point(|read| read.at < quote.start);
                    let stop = chars.partition_point(|read| read.at <= quote.stop);
                    let inner = chars.get(start..stop).unwrap_or_default().to_vec();
                    let place = columns.get(start).or_else(|| columns.last());
                    (inner, place.copied().unwrap_or((1, 1)))
                },
            );
            let chars = unescaped(&chars, quote.quoted);
            let mut columns = Vec::with_capacity(chars.len() + 1);
            let mut found = Vec::with_capacity(chars.len() + 1);
            for read in &chars {
                columns.push((line, column));
                found.push(Place {
                    at: read.at,
                    line,
                    column: shown.shown(line, column),
                });
                if read.char == '\n' {
                    line += 1;
                    column = 1;
                } else {
                    column = 1 + advance(column - 1, read.char);
                }
            }
            columns.push((line, column));
            found.push(Place {
                at: quote.stop + 1,
                line,
                column: shown.shown(line, column),
            });
            places.push(found);
            open.push(Around { at, chars, columns });
        }
        places
    }
}

struct Cursor<'a> {
    src: &'a str,
    lines: &'a [usize],
    line: usize,
    rest: std::str::Chars<'a>,
    width: usize,
    passed: usize,
}

impl<'a> Cursor<'a> {
    fn new(src: &'a str, lines: &'a [usize]) -> Self {
        Self {
            src,
            lines,
            line: 0,
            rest: "".chars(),
            width: 0,
            passed: 0,
        }
    }

    fn restart(&mut self, line: usize) {
        let start = self.lines.get(line - 1);
        let rest = start.and_then(|start| self.src.get(*start..));
        let text = rest.and_then(|rest| rest.split('\n').next());
        self.line = line;
        self.rest = text.unwrap_or_default().chars();
        self.width = 0;
        self.passed = 0;
    }

    fn step(&mut self) -> bool {
        let Some(c) = self.rest.next() else {
            return false;
        };
        self.width = advance(self.width, c);
        self.passed += 1;
        true
    }

    fn width(&mut self, line: usize, count: usize) -> usize {
        if line != self.line || count < self.passed {
            self.restart(line);
        }
        while self.passed < count && self.step() {}
        self.width
    }

    fn shown(&mut self, line: usize, column: usize) -> usize {
        if line != self.line || column <= self.width {
            self.restart(line);
        }
        while self.width + 1 < column && self.step() {}
        self.passed + 1 + column.saturating_sub(self.width + 1)
    }
}

fn unescaped(chars: &[Read], quoted: bool) -> Vec<Read> {
    let mut out = Vec::with_capacity(chars.len());
    let mut chars = chars.iter().copied();
    while let Some(read) = chars.next() {
        if read.char != '\\' {
            out.push(read);
            continue;
        }
        match chars.next() {
            Some(next) if next.char == '\n' => {}
            Some(next) if matches!(next.char, '$' | '`' | '\\') || (quoted && next.char == '"') => {
                out.push(next);
            }
            Some(next) => out.extend([read, next]),
            None => out.push(read),
        }
    }
    out
}
