pub(crate) const ESCAPE: u8 = 0xff;

#[derive(Default, Clone, Copy)]
struct Cell {
    size: usize,
    width: usize,
    hard_tab: bool,
}

#[derive(Default)]
struct Lines {
    cells: Vec<Cell>,
    ends: Vec<usize>,
}

impl Lines {
    const fn len(&self) -> usize {
        self.ends.len() + 1
    }

    fn line(&self, at: usize) -> &[Cell] {
        let start = at
            .checked_sub(1)
            .and_then(|before| self.ends.get(before))
            .copied()
            .unwrap_or_default();
        let end = self.ends.get(at).copied().unwrap_or(self.cells.len());
        self.cells.get(start..end).unwrap_or_default()
    }

    fn last_line(&self) -> usize {
        self.cells.len() - self.ends.last().copied().unwrap_or_default()
    }

    fn cell(&self, line: usize, column: usize) -> Option<Cell> {
        match self.line(line).get(column..) {
            Some([cell, _, ..]) => Some(*cell),
            _ => None,
        }
    }

    fn clear(&mut self) {
        self.cells.clear();
        self.ends.clear();
    }
}

pub(crate) struct Aligner {
    out: Vec<u8>,
    tab_width: usize,
    tab_indent: bool,
    buf: Vec<u8>,
    measured: usize,
    cell: Cell,
    escaped: bool,
    lines: Lines,
    widths: Vec<usize>,
}

fn char_count(bytes: &[u8]) -> usize {
    bytes.iter().filter(|byte| (**byte & 0xc0) != 0x80).count()
}

fn next_special(text: &[u8]) -> Option<(&[u8], &[u8])> {
    const WIDTH: usize = 16;
    let special = |byte: &u8| (*byte == ESCAPE) | (byte.wrapping_sub(b'\t') < 4);
    let blocks = text
        .as_chunks::<WIDTH>()
        .0
        .iter()
        .take_while(|block| {
            !block
                .iter()
                .fold(false, |found, byte| found | special(byte))
        })
        .count();
    let (_, rest) = text.split_at_checked(blocks * WIDTH)?;
    let plain = rest.iter().position(special).unwrap_or(rest.len());
    text.split_at_checked(blocks * WIDTH + plain)
}

impl Aligner {
    pub(crate) fn new(tab_width: usize, tab_indent: bool, capacity: usize) -> Self {
        Self {
            out: Vec::with_capacity(capacity),
            tab_width,
            tab_indent,
            buf: Vec::new(),
            measured: 0,
            cell: Cell::default(),
            escaped: false,
            lines: Lines::default(),
            widths: Vec::new(),
        }
    }

    pub(crate) fn finish(mut self, text: &[u8]) -> Vec<u8> {
        let mut rest = text;
        while let Some((plain, special)) = next_special(rest) {
            self.buf.extend_from_slice(plain);
            self.cell.size += plain.len();
            let Some((byte, after)) = special.split_first() else {
                break;
            };
            self.write(*byte);
            rest = after;
        }
        self.flush();
        self.out
    }

    fn write(&mut self, byte: u8) {
        match byte {
            ESCAPE => {
                self.measure();
                self.escaped = !self.escaped;
            }
            b'\t' | 0x0b | b'\n' | 0x0c if !self.escaped => {
                self.measure();
                let cells = self.end_cell(byte == b'\t');
                if matches!(byte, b'\n' | 0x0c) {
                    self.lines.ends.push(self.lines.cells.len());
                    if byte == 0x0c || cells == 1 {
                        self.flush();
                    }
                }
            }
            _ => {
                self.buf.push(byte);
                self.cell.size += 1;
            }
        }
    }

    fn measure(&mut self) {
        self.cell.width += char_count(self.buf.get(self.measured..).unwrap_or_default());
        self.measured = self.buf.len();
    }

    fn end_cell(&mut self, hard_tab: bool) -> usize {
        let mut cell = std::mem::take(&mut self.cell);
        cell.hard_tab = hard_tab;
        self.lines.cells.push(cell);
        self.lines.last_line()
    }

    fn flush(&mut self) {
        if self.cell.size > 0 {
            if self.escaped {
                self.measure();
                self.escaped = false;
            }
            _ = self.end_cell(false);
        }
        let mut lines = std::mem::take(&mut self.lines);
        _ = self.format(&lines, 0, (0, lines.len()));
        self.buf.clear();
        self.measured = 0;
        self.cell = Cell::default();
        self.escaped = false;
        lines.clear();
        self.lines = lines;
        self.widths.clear();
    }

    fn format(&mut self, lines: &Lines, start: usize, (from, to): (usize, usize)) -> usize {
        let mut pos = start;
        let mut from = from;
        let column = self.widths.len();
        let mut this = from;
        while this < to {
            if lines.cell(this, column).is_none() {
                this += 1;
                continue;
            }
            pos = self.write_lines(lines, pos, (from, this));
            from = this;
            let mut width = 0;
            let mut discardable = true;
            while this < to
                && let Some(cell) = lines.cell(this, column)
            {
                width = width.max(cell.width + 1);
                if cell.width > 0 || cell.hard_tab {
                    discardable = false;
                }
                this += 1;
            }
            self.widths.push(if discardable { 0 } else { width });
            pos = self.format(lines, pos, (from, this));
            _ = self.widths.pop();
            from = this;
            this += 1;
        }
        self.write_lines(lines, pos, (from, to))
    }

    fn pad(&mut self, text: usize, cell: usize, tabs: bool) {
        if tabs {
            if self.tab_width == 0 {
                return;
            }
            let cell = cell.next_multiple_of(self.tab_width);
            let count = cell.saturating_sub(text).div_ceil(self.tab_width);
            self.out.extend(std::iter::repeat_n(b'\t', count));
        } else {
            let count = cell.saturating_sub(text);
            self.out.extend(std::iter::repeat_n(b' ', count));
        }
    }

    fn write_lines(&mut self, lines: &Lines, start: usize, (from, to): (usize, usize)) -> usize {
        let mut pos = start;
        for at in from..to {
            let mut tabs = self.tab_indent;
            for (column, cell) in lines.line(at).iter().enumerate() {
                let end = pos + cell.size;
                if cell.size > 0 {
                    tabs = false;
                    self.out
                        .extend_from_slice(self.buf.get(pos..end).unwrap_or_default());
                    pos = end;
                }
                if let Some(width) = self.widths.get(column).copied() {
                    self.pad(cell.width, width, tabs);
                }
            }
            if at + 1 != lines.len() {
                self.out.push(b'\n');
            }
        }
        pos
    }
}
