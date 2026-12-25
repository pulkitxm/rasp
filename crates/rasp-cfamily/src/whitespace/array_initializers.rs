/*! Alignment of arrays of structures, ported from `clang/lib/Format/WhitespaceManager.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use super::{Change, Layout};
use crate::kinds::{Kind, Pp, TT};
use crate::style::{ArrayInitializerAlignmentStyle, BracedListStyle};
use crate::token::{FormatToken, OptTok, Tok};

#[derive(Clone, Copy)]
struct Cell {
    index: usize,
    column: u32,
    end_index: usize,
    has_split: bool,
    next: Option<usize>,
}

#[derive(Default)]
struct Cells {
    all: Vec<Cell>,
    counts: Vec<u32>,
    initial_spaces: u32,
}

impl Cells {
    fn is_rectangular(&self) -> bool {
        self.counts.split_first().is_some_and(|(first, rest)| {
            !rest.is_empty() && rest.iter().all(|count| count == first)
        })
    }

    fn columns(&self) -> usize {
        self.counts.first().map_or(0, |count| *count as usize)
    }

    fn below(&self, cell: usize) -> impl Iterator<Item = Cell> + '_ {
        self.column(cell).skip(1)
    }

    fn column(&self, cell: usize) -> impl Iterator<Item = Cell> + '_ {
        std::iter::successors(self.all.get(cell), |cell| self.all.get(cell.next?)).copied()
    }

    fn row_before(&self, row: usize, offset: usize) -> &[Cell] {
        let start = row * self.columns();
        self.all.get(start..start + offset).unwrap_or_default()
    }

    fn is_split(&self, cell: usize) -> bool {
        self.column(cell).any(|next| next.has_split)
    }

    fn link(&mut self) {
        let mut following: Vec<Option<usize>> = Vec::new();
        for (index, cell) in self.all.iter_mut().enumerate().rev() {
            let column = cell.column as usize;
            if column >= following.len() {
                following.resize(column + 1, None);
            }
            cell.next = following
                .get_mut(column)
                .and_then(|below| below.replace(index));
        }
    }
}

impl<'a> Layout<'a, '_> {
    fn starts_line(&self, index: usize) -> bool {
        self.changes
            .get(index)
            .is_some_and(|change| change.newlines_before > 0)
    }

    fn tok(&self, index: usize) -> Option<Tok<'a>> {
        self.changes.get(index).map(|change| change.tok)
    }

    pub(super) fn align_array_initializers(&mut self) {
        let align = self.style.align_array_of_structures;
        if align == ArrayInitializerAlignmentStyle::None {
            return;
        }
        let mut index = 1;
        while let Some(tok) = self.tok(index) {
            if tok.is_array_initializer.get() {
                let mut complete = None;
                for (inside, change) in self.changes.iter().enumerate().skip(index + 1) {
                    if change.tok.is(Pp::Define) {
                        break;
                    }
                    if tok.matching().is_tok(change.tok) {
                        complete = Some(inside);
                        break;
                    }
                }
                let Some(inside) = complete else {
                    return;
                };
                let cells = self.collect_cells(index, inside + 1);
                if cells.is_rectangular() {
                    if align == ArrayInitializerAlignmentStyle::Right {
                        self.justify_right(&cells);
                    } else {
                        self.justify_left(&cells);
                    }
                }
                index = inside + 1;
            }
            index += 1;
        }
    }

    fn brace_padding(&self) -> u32 {
        u32::from(self.style.cpp11_braced_list_style == BracedListStyle::Block)
    }

    fn justify_right(&mut self, cells: &Cells) {
        let brace_padding = self.brace_padding();
        for (column, cell) in cells.all.iter().enumerate().take(cells.columns()) {
            let mut net_width = 0;
            if cells.is_split(column) {
                net_width = self.net_width(cells.row_before(0, column), cells.initial_spaces);
            }
            let cell_width = self.maximum_cell_width(cells, column, net_width);

            if self.tok(cell.index).is(Kind::RBrace) {
                for next in cells.column(column) {
                    if let Some(change) = self.changes.get_mut(next.index)
                        && change.tok.prev().is_some_not(TT::LineComment)
                    {
                        change.newlines_before = 0;
                        self.set_spaces(next.index, brace_padding);
                    }
                }
                if column == 0 {
                    continue;
                }
                let this_net_width =
                    self.net_width(cells.row_before(0, column), cells.initial_spaces);
                let max_net_width = self.maximum_net_width(cells, column);
                if this_net_width < max_net_width {
                    self.set_spaces(cell.index, max_net_width - this_net_width);
                }
                for (row, next) in (1..cells.counts.len()).zip(cells.below(column)) {
                    let this_net_width =
                        self.net_width(cells.row_before(row, column), cells.initial_spaces);
                    if this_net_width < max_net_width {
                        self.set_spaces(next.index, max_net_width - this_net_width);
                    }
                }
            } else {
                let padding = if column > 0 { 1 } else { brace_padding };
                let this_width = self
                    .cell_width(cell.index, cell.end_index)
                    .wrapping_add(net_width);
                if !self.starts_line(cell.index) {
                    let spaces = cell_width
                        .wrapping_sub(this_width.wrapping_add(net_width))
                        .wrapping_add(padding);
                    self.set_spaces(cell.index, spaces);
                }
                self.align_to_start_of_cell(cell.index, cell.end_index);
                for next in cells.below(column) {
                    let this_width = self
                        .cell_width(next.index, next.end_index)
                        .wrapping_add(net_width);
                    if !self.starts_line(next.index) {
                        let spaces = cell_width.wrapping_sub(this_width).wrapping_add(padding);
                        self.set_spaces(next.index, spaces);
                    }
                    self.align_to_start_of_cell(next.index, next.end_index);
                }
            }
        }
    }

    fn justify_left(&mut self, cells: &Cells) {
        let brace_padding = self.brace_padding();
        for next in cells.column(0) {
            let spaces = if self.starts_line(next.index) {
                cells.initial_spaces
            } else {
                brace_padding
            };
            self.set_spaces(next.index, spaces);
        }
        for (column, cell) in cells.all.iter().enumerate().take(cells.columns()).skip(1) {
            let max_net_width = self.maximum_net_width(cells, column);
            let this_net_width = self.net_width(cells.row_before(0, column), cells.initial_spaces);
            self.pad_left_cell(
                cell.index,
                max_net_width.wrapping_sub(this_net_width),
                brace_padding,
            );
            for (row, next) in (1..cells.counts.len()).zip(cells.below(column)) {
                let this_net_width =
                    self.net_width(cells.row_before(row, column), cells.initial_spaces);
                self.pad_left_cell(
                    next.index,
                    max_net_width.wrapping_sub(this_net_width),
                    brace_padding,
                );
            }
        }
    }

    fn pad_left_cell(&mut self, index: usize, missing_width: u32, brace_padding: u32) {
        if let Some(change) = self.changes.get(index)
            && change.newlines_before == 0
        {
            let padding = if change.tok.is_not(Kind::RBrace) {
                1
            } else {
                brace_padding
            };
            self.set_spaces(index, missing_width.wrapping_add(padding));
        }
    }

    fn net_width(&self, cells: &[Cell], initial_spaces: u32) -> u32 {
        let mut net_width = initial_spaces;
        for cell in cells {
            if self.starts_line(cell.index) {
                net_width = 0;
            }
            net_width = net_width
                .wrapping_add(self.cell_width(cell.index, cell.end_index))
                .wrapping_add(1);
        }
        net_width
    }

    fn maximum_cell_width(&self, cells: &Cells, column: usize, net_width: u32) -> u32 {
        cells
            .column(column)
            .map(|cell| {
                let width = self.cell_width(cell.index, cell.end_index);
                if self.starts_line(cell.index) {
                    width
                } else {
                    width.wrapping_add(net_width)
                }
            })
            .max()
            .unwrap_or(0)
    }

    fn maximum_net_width(&self, cells: &Cells, column: usize) -> u32 {
        (1..cells.counts.len())
            .zip(cells.below(column))
            .map(|(row, _)| self.net_width(cells.row_before(row, column), cells.initial_spaces))
            .fold(
                self.net_width(cells.row_before(0, column), cells.initial_spaces),
                u32::max,
            )
    }

    fn cell_width(&self, start: usize, end: usize) -> u32 {
        let mut width = 0_u32;
        for change in self.changes.iter().take(end).skip(start) {
            if change.newlines_before > 0 {
                width = 0;
            }
            width = width
                .wrapping_add(change.token_length)
                .wrapping_add_signed(change.spaces);
        }
        width
    }

    fn align_to_start_of_cell(&mut self, start: usize, end: usize) {
        let Some(spaces) = self.changes.get(start).map(|change| change.spaces) else {
            return;
        };
        for index in start + 1..end {
            if self.starts_line(index) {
                self.set_spaces(index, spaces.cast_unsigned());
            }
        }
    }

    fn collect_cells(&mut self, start: usize, end: usize) -> Cells {
        let mut result = Cells::default();
        let mut depth = 0_u32;
        let mut column = 0_u32;
        let mut initial_token_length = 0_u32;
        let mut end_spaces = 0_u32;
        let mut closing_brace: Option<Tok<'_>> = None;
        let mut index = start;
        while index < end
            && let Some(tok) = self.tok(index)
        {
            if tok.is(Kind::LBrace) {
                depth = depth.wrapping_add(1);
            } else if tok.is(Kind::RBrace) {
                depth = depth.wrapping_sub(1);
            }
            if depth == 2 {
                if tok.is(Kind::LBrace) {
                    column = 0;
                    closing_brace = tok.matching();
                    if result.initial_spaces == 0 {
                        (result.initial_spaces, initial_token_length) =
                            self.initial_widths(start, index);
                    }
                } else if tok.is(Kind::Comma) {
                    if let Some(last) = result.all.last_mut() {
                        last.end_index = index;
                    }
                    if tok.next_non_comment().is_some_not(Kind::RBrace) {
                        column += 1;
                    }
                }
            } else if depth == 1 {
                if closing_brace.is_tok(tok) {
                    if let Some(last) = result.all.last_mut() {
                        last.end_index = index;
                    }
                    column += 1;
                    result.all.push(Cell {
                        index,
                        column,
                        end_index: index + 1,
                        has_split: false,
                        next: None,
                    });
                    result.counts.push(if tok.prev().is(Kind::Comma) {
                        column
                    } else {
                        column + 1
                    });
                    self.break_before_next_row(
                        index,
                        end,
                        result.initial_spaces.wrapping_sub(initial_token_length),
                    );
                } else if tok.is(Kind::Comment) && tok.newlines_before.get() == 0 {
                    let previous = index.checked_sub(1).and_then(|before| self.tok(before));
                    let follows_comma = previous.is(Kind::Comma);
                    self.set_spaces(index, if follows_comma { 1 } else { 2 });
                } else if tok.is(Kind::LBrace) {
                    let before = self.changes.iter().take(index.max(1));
                    let line_start = before
                        .clone()
                        .rfind(|change| change.tok.array_initializer_line_start.get())
                        .or_else(|| before.clone().next());
                    end_spaces = line_start.map_or(0, |change| change.spaces.cast_unsigned());
                }
            } else if depth == 0
                && tok.is(Kind::RBrace)
                && let Some(change) = self.changes.get_mut(index)
            {
                change.newlines_before = 1;
                self.set_spaces(index, end_spaces);
            }
            if tok.starts_column.get() {
                self.unsplit_column(start, index);
                let mut has_split = false;
                while self
                    .changes
                    .get(index)
                    .is_some_and(|change| change.newlines_before > 0 && change.tok.same(tok))
                {
                    self.set_spaces(index, result.initial_spaces);
                    index += 1;
                    has_split = true;
                }
                if !self
                    .changes
                    .get(index)
                    .is_some_and(|change| change.tok.same(tok))
                {
                    index -= 1;
                }
                result.all.push(Cell {
                    index,
                    column,
                    end_index: index,
                    has_split,
                    next: None,
                });
            }
            index += 1;
        }
        result.link();
        result
    }

    fn initial_widths(&self, start: usize, index: usize) -> (u32, u32) {
        let mut spaces = 0_u32;
        let mut token_length = 0_u32;
        let mut add = |change: &Change<'_>| {
            spaces = spaces
                .wrapping_add_signed(change.spaces)
                .wrapping_add(change.token_length);
            token_length = token_length.wrapping_add(change.token_length);
        };
        let brace = self.changes.get(index);
        if let Some(brace) = brace {
            add(brace);
        }
        let first = start.min(index.saturating_sub(1));
        let before = self.changes.get(first..index).unwrap_or_default();
        let mut line_start = before.first();
        for change in before.iter().skip(1).rev() {
            if change.newlines_before != 0 {
                line_start = Some(change);
                break;
            }
            add(change);
        }
        if let Some(change) = line_start
            && brace.is_some_and(|brace| brace.newlines_before == 0)
        {
            add(change);
        }
        (spaces, token_length)
    }

    fn break_before_next_row(&mut self, index: usize, end: usize, spaces: u32) {
        let mut next = self.tok(index).and_then(FormatToken::next_non_comment);
        while let Some(current) = next
            && current.is(Kind::Comma)
        {
            next = current.next_non_comment();
        }
        let found = self
            .changes
            .iter_mut()
            .enumerate()
            .take(end)
            .skip(index)
            .find(|(_, change)| next.is_tok(change.tok));
        if let Some((position, change)) = found
            && change.newlines_before == 0
            && change.tok.is_not(Kind::RBrace)
        {
            change.newlines_before = 1;
            self.set_spaces(position, spaces);
        }
    }

    fn unsplit_column(&mut self, start: usize, index: usize) {
        let Some(first) = index.checked_sub(2).filter(|first| *first > start) else {
            return;
        };
        if let Some([before, previous, change]) = self.changes.get_mut(first..=index)
            && change.newlines_before > 0
            && previous.tok.is(Kind::Comma)
            && before.newlines_before > 0
        {
            let line_limit = before.token_length.wrapping_add_signed(before.spaces);
            if line_limit < self.style.column_limit {
                change.newlines_before = 0;
                self.set_spaces(index, 1);
            }
        }
    }
}
