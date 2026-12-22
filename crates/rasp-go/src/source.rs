#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pos(pub u32);

impl Pos {
    pub const NONE: Self = Self(0);

    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }

    pub const fn from_offset(offset: usize) -> Self {
        Self(offset as u32 + 1)
    }

    pub const fn offset(self) -> usize {
        self.0.saturating_sub(1) as usize
    }

    #[must_use]
    pub const fn plus(self, bytes: usize) -> Self {
        Self(self.0 + bytes as u32)
    }

    #[must_use]
    pub const fn minus(self, bytes: usize) -> Self {
        Self(self.0.saturating_sub(bytes as u32))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub offset: i32,
    pub line: i32,
    pub column: i32,
}

impl Position {
    pub const fn is_valid(self) -> bool {
        self.line > 0
    }
}

#[derive(Debug)]
pub struct Lines {
    starts: Vec<u32>,
    size: u32,
    formfeeds: bool,
}

const AFTER_LAST_LINE: u32 = u32::MAX;

impl Lines {
    pub fn from_starts(starts: Vec<u32>, src: &str) -> Self {
        let mut starts = starts;
        starts.push(AFTER_LAST_LINE);
        Self {
            starts,
            size: src.len() as u32,
            formfeeds: memchr::memchr(b'\x0C', src.as_bytes()).is_some(),
        }
    }

    pub const fn has_formfeeds(&self) -> bool {
        self.formfeeds
    }

    pub const fn count(&self) -> usize {
        self.starts.len() - 1
    }

    pub fn index(&self, pos: Pos) -> usize {
        let offset = pos.offset() as u32;
        self.starts.partition_point(|start| *start <= offset) - 1
    }

    pub fn index_near(&self, pos: Pos, hint: usize) -> usize {
        let offset = pos.offset() as u32;
        if let Some([start, next, after, ..]) = self.starts.get(hint..)
            && *start <= offset
        {
            if offset < *next {
                return hint;
            }
            if offset < *after {
                return hint + 1;
            }
        }
        self.index_far(offset, hint)
    }

    fn index_far(&self, offset: u32, hint: usize) -> usize {
        let hint = hint.min(self.count() - 1);
        if offset < self.starts[hint] {
            return self.starts[..hint].partition_point(|start| *start <= offset) - 1;
        }
        let mut step = 1;
        while hint + step < self.starts.len() && self.starts[hint + step] <= offset {
            step *= 2;
        }
        let from = hint + step / 2;
        let to = (hint + step).min(self.starts.len());
        from + self.starts[from..to].partition_point(|start| *start <= offset) - 1
    }

    pub fn line(&self, pos: Pos) -> i32 {
        if self.contains(pos) {
            self.index(pos) as i32 + 1
        } else {
            0
        }
    }

    pub fn position(&self, pos: Pos) -> Position {
        if !self.contains(pos) {
            return Position::default();
        }
        self.position_at(pos, self.index(pos))
    }

    pub fn position_at(&self, pos: Pos, index: usize) -> Position {
        let offset = pos.offset() as i32;
        Position {
            offset,
            line: index as i32 + 1,
            column: offset - self.starts[index] as i32 + 1,
        }
    }

    pub const fn contains(&self, pos: Pos) -> bool {
        pos.is_valid() && pos.0 <= self.size + 1
    }
}

pub(crate) struct MergedLines<'l> {
    lines: &'l mut Lines,
    first: Vec<u32>,
    last: Vec<u32>,
}

impl<'l> MergedLines<'l> {
    pub(crate) const fn new(lines: &'l mut Lines) -> Self {
        Self {
            lines,
            first: Vec::new(),
            last: Vec::new(),
        }
    }

    pub(crate) const fn count(&self) -> usize {
        self.lines.count()
    }

    pub(crate) fn line(&mut self, pos: Pos) -> usize {
        self.first_of(self.lines.index(pos))
    }

    pub(crate) fn start(&self, line: usize) -> Pos {
        Pos(self.lines.starts[line] + 1)
    }

    pub(crate) fn next(&self, line: usize) -> usize {
        self.last.get(line).map_or(line, |last| *last as usize) + 1
    }

    pub(crate) fn merge_next(&mut self, line: usize) {
        if self.first.is_empty() {
            self.first = (0..self.count() as u32).collect();
            self.last = self.first.clone();
        }
        let next = self.next(line);
        self.first[next] = line as u32;
        self.last[line] = self.last[next];
    }

    pub(crate) fn apply(self) {
        if self.first.is_empty() {
            return;
        }
        let mut kept = 0;
        for line in 0..self.first.len() {
            if self.first[line] as usize == line {
                self.lines.starts[kept] = self.lines.starts[line];
                kept += 1;
            }
        }
        self.lines.starts.truncate(kept);
        self.lines.starts.push(AFTER_LAST_LINE);
    }

    fn first_of(&mut self, line: usize) -> usize {
        let mut line = line;
        while let Some(first) = self.first.get(line).map(|first| *first as usize)
            && first != line
        {
            let skipped = self.first[first];
            self.first[line] = skipped;
            line = skipped as usize;
        }
        line
    }
}
