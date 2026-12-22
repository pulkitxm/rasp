/*! Alignment of arrays of structures, ported from `clang/lib/Format/WhitespaceManager.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use super::Layout;
use crate::kinds::{Kind, Pp, TT};
use crate::style::{ArrayInitializerAlignmentStyle, BracedListStyle};
use crate::token::{OptTok, Tok};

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
    cells: Vec<Cell>,
    counts: Vec<u32>,
    initial_spaces: u32,
}

impl Cells {
    fn is_rectangular(&self) -> bool {
        self.counts.len() >= 2 && self.counts.iter().all(|count| *count == self.counts[0])
    }

    fn columns(&self) -> usize {
        self.counts.first().map_or(0, |count| *count as usize)
    }

    fn below(&self, cell: usize) -> impl Iterator<Item = Cell> + '_ {
        std::iter::successors(self.cells[cell].next.map(|next| self.cells[next]), |cell| {
            cell.next.map(|next| self.cells[next])
        })
    }

    fn row_before(&self, row: usize, offset: usize) -> &[Cell] {
        let start = row * self.columns();
        self.cells.get(start..start + offset).unwrap_or_default()
    }

    fn is_split(&self, cell: usize) -> bool {
        self.cells[cell].has_split || self.below(cell).any(|next| next.has_split)
    }

    fn link(&mut self) {
        let mut following: Vec<Option<usize>> = Vec::new();
        for index in (0..self.cells.len()).rev() {
            let column = self.cells[index].column as usize;
            if column >= following.len() {
                following.resize(column + 1, None);
            }
            self.cells[index].next = following[column].replace(index);
        }
    }
}

impl Layout<'_, '_> {
    pub(super) fn align_array_initializers(&mut self) {
        let align = self.style.align_array_of_structures;
        if align == ArrayInitializerAlignmentStyle::None {
            return;
        }
        let end = self.changes.len();
        let mut index = 1;
        while index < end {
            let tok = self.changes[index].tok;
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
        for column in 0..cells.columns().min(cells.cells.len()) {
            let cell = cells.cells[column];
            let mut net_width = 0;
            if cells.is_split(column) {
                net_width = self.net_width(&cells.cells[..column], cells.initial_spaces);
            }
            let cell_width = self.maximum_cell_width(cells, column, net_width);

            if self.changes[cell.index].tok.is(Kind::RBrace) {
                for next in std::iter::once(cell).chain(cells.below(column)) {
                    let change = &mut self.changes[next.index];
                    if change.tok.prev().is_some_not(TT::LineComment) {
                        change.newlines_before = 0;
                        self.set_spaces(next.index, brace_padding);
                    }
                }
                if column == 0 {
                    continue;
                }
                let this_net_width = self.net_width(&cells.cells[..column], cells.initial_spaces);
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
                if self.changes[cell.index].newlines_before == 0 {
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
                    if self.changes[next.index].newlines_before == 0 {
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
        let Some(first) = cells.cells.first() else {
            return;
        };
        for next in std::iter::once(*first).chain(cells.below(0)) {
            let spaces = if self.changes[next.index].newlines_before == 0 {
                brace_padding
            } else {
                cells.initial_spaces
            };
            self.set_spaces(next.index, spaces);
        }
        for column in 1..cells.columns().min(cells.cells.len()) {
            let max_net_width = self.maximum_net_width(cells, column);
            let this_net_width = self.net_width(&cells.cells[..column], cells.initial_spaces);
            self.pad_left_cell(
                cells.cells[column].index,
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
        let change = &self.changes[index];
        if change.newlines_before == 0 {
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
            if self.changes[cell.index].newlines_before > 0 {
                net_width = 0;
            }
            net_width = net_width
                .wrapping_add(self.cell_width(cell.index, cell.end_index))
                .wrapping_add(1);
        }
        net_width
    }

    fn maximum_cell_width(&self, cells: &Cells, column: usize, net_width: u32) -> u32 {
        std::iter::once(cells.cells[column])
            .chain(cells.below(column))
            .map(|cell| {
                let width = self.cell_width(cell.index, cell.end_index);
                if self.changes[cell.index].newlines_before == 0 {
                    width.wrapping_add(net_width)
                } else {
                    width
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
                self.net_width(&cells.cells[..column], cells.initial_spaces),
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
                .wrapping_add(change.spaces as u32);
        }
        width
    }

    fn align_to_start_of_cell(&mut self, start: usize, end: usize) {
        for index in start + 1..end {
            if self.changes[index].newlines_before > 0 {
                let spaces = self.changes[start].spaces;
                self.set_spaces(index, spaces as u32);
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
        while index < end {
            let tok = self.changes[index].tok;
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
                    if let Some(last) = result.cells.last_mut() {
                        last.end_index = index;
                    }
                    if tok.next_non_comment().is_some_not(Kind::RBrace) {
                        column += 1;
                    }
                }
            } else if depth == 1 {
                if closing_brace.is_tok(tok) {
                    if let Some(last) = result.cells.last_mut() {
                        last.end_index = index;
                    }
                    column += 1;
                    result.cells.push(Cell {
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
                    let follows_comma = index > 0 && self.changes[index - 1].tok.is(Kind::Comma);
                    self.set_spaces(index, if follows_comma { 1 } else { 2 });
                } else if tok.is(Kind::LBrace) {
                    let mut line_start = index.saturating_sub(1);
                    while line_start > 0
                        && !self.changes[line_start]
                            .tok
                            .array_initializer_line_start
                            .get()
                    {
                        line_start -= 1;
                    }
                    end_spaces = self.changes[line_start].spaces as u32;
                }
            } else if depth == 0 && tok.is(Kind::RBrace) {
                self.changes[index].newlines_before = 1;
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
                result.cells.push(Cell {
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
        let change = &self.changes[index];
        let mut spaces = (change.spaces as u32).wrapping_add(change.token_length);
        let mut token_length = change.token_length;
        let starts_line = change.newlines_before != 0;
        let mut add = |index: usize| {
            let change = &self.changes[index];
            spaces = spaces
                .wrapping_add(change.spaces as u32)
                .wrapping_add(change.token_length);
            token_length = token_length.wrapping_add(change.token_length);
        };
        let mut current = index.saturating_sub(1);
        while self.changes[current].newlines_before == 0 && current > start {
            add(current);
            current -= 1;
        }
        if !starts_line {
            add(current);
        }
        (spaces, token_length)
    }

    fn break_before_next_row(&mut self, index: usize, end: usize, spaces: u32) {
        let mut next = self.changes[index].tok.next_non_comment();
        while let Some(current) = next
            && current.is(Kind::Comma)
        {
            next = current.next_non_comment();
        }
        let position = self.changes[index..end]
            .iter()
            .position(|change| next.is_tok(change.tok));
        if let Some(position) = position {
            let change = &mut self.changes[index + position];
            if change.newlines_before == 0 && change.tok.is_not(Kind::RBrace) {
                change.newlines_before = 1;
                self.set_spaces(index + position, spaces);
            }
        }
    }

    fn unsplit_column(&mut self, start: usize, index: usize) {
        if self.changes[index].newlines_before == 0 || index < 2 {
            return;
        }
        let previous = index - 1;
        if previous - 1 > start
            && self.changes[previous].tok.is(Kind::Comma)
            && self.changes[previous - 1].newlines_before > 0
        {
            let before = &self.changes[previous - 1];
            let line_limit = (before.spaces as u32).wrapping_add(before.token_length);
            if line_limit < self.style.column_limit {
                self.changes[index].newlines_before = 0;
                self.set_spaces(index, 1);
            }
        }
    }
}
