use super::arena::{Arena, BlockId, ChunkId};
use super::splitter;
use crate::{Error, Result};

#[derive(Debug, Default)]
pub(super) struct Layout {
    pub(super) cost: usize,
    pub(super) columns: Vec<Option<u32>>,
}

impl Arena<'_> {
    pub(super) fn block_cost(&mut self, block: BlockId, column: usize) -> Result<usize> {
        let index = block.index();
        let cached = self.blocks[index]
            .layouts
            .iter()
            .find(|(known, _)| *known == column);
        if let Some((_, layout)) = cached {
            return Ok(layout.cost);
        }
        self.check_time()?;
        let children = std::mem::take(&mut self.blocks[index].children);
        let layout = self.lay_out(&children, column);
        self.blocks[index].children = children;
        let layout = layout?;
        let cost = layout.cost;
        self.hold(size_of::<Layout>() + layout.columns.capacity() * size_of::<Option<u32>>())?;
        self.blocks[index].layouts.push((column, layout));
        Ok(cost)
    }

    fn lay_out(&mut self, chunks: &[ChunkId], indentation: usize) -> Result<Layout> {
        let mut layout = Layout {
            cost: 0,
            columns: Vec::with_capacity(chunks.len()),
        };
        let mut start = 0;
        for (i, &chunk) in chunks.iter().enumerate() {
            if self.chunk(chunk).can_divide {
                splitter::split_line(self, &chunks[start..i], indentation, &mut layout)?;
                start = i;
            }
        }
        splitter::split_line(self, &chunks[start..], indentation, &mut layout)?;
        Ok(layout)
    }

    pub(super) fn write_lines(
        &mut self,
        chunks: &[ChunkId],
        line_ending: &str,
        is_compilation_unit: bool,
    ) -> Result<String> {
        let layout = self.lay_out(chunks, 0)?;
        let capacity = self
            .pieces
            .iter()
            .map(|piece| piece.text.len())
            .sum::<usize>()
            .min(self.most_output);
        let mut out = String::with_capacity(capacity + capacity / 2);
        self.write_layout(chunks, &layout.columns, line_ending, &mut out);
        if is_compilation_unit {
            out.push_str(line_ending);
        }
        if out.len() > self.most_output {
            return Err(Error::TooLarge);
        }
        Ok(out)
    }

    fn write_layout(
        &self,
        chunks: &[ChunkId],
        columns: &[Option<u32>],
        line_ending: &str,
        out: &mut String,
    ) {
        let start = out.len();
        for (&id, &column) in chunks.iter().zip(columns) {
            if out.len() > self.most_output {
                return;
            }
            let chunk = self.chunk(id);
            let Some(column) = column else {
                if let Some(block) = chunk.block {
                    self.write_unsplit(block, out);
                }
                if chunk.space_when_unsplit {
                    out.push(' ');
                }
                self.write_text(chunk, out);
                continue;
            };
            if let Some(block) = chunk.block {
                out.push_str(line_ending);
                let block = &self.blocks[block.index()];
                let layout = block
                    .layouts
                    .iter()
                    .find(|(known, _)| *known == column as usize);
                if let Some((_, layout)) = layout {
                    self.write_layout(&block.children, &layout.columns, line_ending, out);
                }
            }
            if out.len() > start {
                out.push_str(line_ending);
                if chunk.is_double {
                    out.push_str(line_ending);
                }
            }
            out.extend(std::iter::repeat_n(' ', column as usize));
            self.write_text(chunk, out);
        }
    }

    fn write_unsplit(&self, block: BlockId, out: &mut String) {
        for &id in &self.blocks[block.index()].children {
            let chunk = self.chunk(id);
            if chunk.space_when_unsplit {
                out.push(' ');
            }
            if let Some(block) = chunk.block {
                self.write_unsplit(block, out);
            }
            self.write_text(chunk, out);
        }
    }
}
