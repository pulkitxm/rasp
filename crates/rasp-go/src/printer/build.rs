use std::collections::HashSet;

use crate::constraint::{self, Expr};

use super::ESCAPE;

const fn is_break(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\x0C')
}

fn append_lines(out: &mut Vec<u8>, lines: &[u8]) {
    let ends_blank = match out.as_slice() {
        [] => true,
        [.., a, b] => is_break(*a) && is_break(*b),
        [_] => false,
    };
    let starts_blank = lines.first().is_some_and(|byte| is_break(*byte));
    let skip = usize::from(ends_blank && starts_blank);
    out.extend_from_slice(&lines[skip..]);
}

#[derive(Debug, Default)]
pub(super) struct BuildLines {
    go: Vec<usize>,
    plus: Vec<usize>,
    is_uneven: bool,
}

impl BuildLines {
    pub(super) const fn is_empty(&self) -> bool {
        self.go.is_empty() && self.plus.is_empty()
    }

    pub(super) const fn is_even(&self) -> bool {
        !self.is_uneven
    }

    pub(super) fn record(&mut self, comment: &str, at: usize, is_even: bool) {
        if constraint::is_go_build(comment) {
            self.go.push(at);
        } else if constraint::is_plus_build(comment) {
            self.plus.push(at);
        } else {
            return;
        }
        self.is_uneven |= !is_even;
    }

    pub(super) fn fix(&self, output: Vec<u8>, mark: &[u8]) -> Vec<u8> {
        Fixer {
            build: self,
            output: &output,
            mark,
        }
        .fix()
    }
}

struct Fixer<'o> {
    build: &'o BuildLines,
    output: &'o [u8],
    mark: &'o [u8],
}

impl Fixer<'_> {
    fn push_line(&self, block: &mut Vec<u8>, line: &str) {
        block.extend_from_slice(self.mark);
        block.extend_from_slice(line.as_bytes());
        block.extend_from_slice(self.mark);
        block.push(b'\n');
    }

    fn line_at(&self, start: usize) -> &[u8] {
        let rest = &self.output[start..];
        let length = memchr::memchr2(b'\n', b'\x0C', rest).map_or(rest.len(), |index| index + 1);
        &rest[..length]
    }

    fn comment_text_at(&self, start: usize) -> &str {
        let rest = self.output[start..].strip_prefix(self.mark).unwrap_or(&[]);
        let length = memchr::memchr3(ESCAPE, b'\n', b'\x0C', rest).unwrap_or(rest.len());
        std::str::from_utf8(&rest[..length]).unwrap_or_default()
    }

    fn latest_build_position(&self) -> usize {
        let output = self.output;
        let mut insert = 0;
        let mut pos = 0;
        loop {
            let mut blank = true;
            while matches!(output.get(pos), Some(b' ' | b'\t')) {
                pos += 1;
            }
            if output[pos..]
                .strip_prefix(self.mark)
                .is_some_and(|rest| rest.starts_with(b"//"))
            {
                blank = false;
                while output.get(pos).is_some_and(|byte| !is_break(*byte)) {
                    pos += 1;
                }
            }
            if !output.get(pos).is_some_and(|byte| is_break(*byte)) {
                return insert;
            }
            pos += 1;
            if blank {
                insert = pos;
            }
        }
    }

    fn build_expression(&self) -> Option<Expr> {
        match self.build.go.as_slice() {
            [] => {
                let mut lines = self.build.plus.iter();
                let mut all = constraint::parse(self.comment_text_at(*lines.next()?)).ok()?;
                for pos in lines {
                    let next = constraint::parse(self.comment_text_at(*pos)).ok()?;
                    all = Expr::And(Box::new(all), Box::new(next));
                }
                Some(all)
            }
            [single] => constraint::parse(self.comment_text_at(*single)).ok(),
            _ => None,
        }
    }

    fn has_a_note(&self, expression: &Expr) -> bool {
        let tags: HashSet<&str> = expression.tags().into_iter().collect();
        let has_other_tags = |text| {
            constraint::parse(text).is_ok_and(|expr| expr.tags().iter().any(|t| !tags.contains(t)))
        };
        let mut plus = self.build.plus.iter();
        plus.any(|pos| {
            let text = self.comment_text_at(*pos);
            constraint::has_more_than_tags(text) || has_other_tags(text)
        })
    }

    fn push_as_written(&self, block: &mut Vec<u8>, lines: &[usize]) {
        for pos in lines {
            block.extend_from_slice(self.line_at(*pos));
        }
    }

    fn build_block(&self) -> Vec<u8> {
        let mut block = Vec::new();
        if let Some(expression) = self.build_expression() {
            self.push_line(&mut block, &format!("//go:build {expression}"));
            if self.has_a_note(&expression) {
                self.push_as_written(&mut block, &self.build.plus);
            } else if !self.build.plus.is_empty() {
                let lines = constraint::plus_build_lines(&expression)
                    .unwrap_or_else(|error| vec![format!("// +build error: {error}")]);
                for line in &lines {
                    self.push_line(&mut block, line);
                }
            }
        } else {
            self.push_as_written(&mut block, &self.build.go);
            self.push_as_written(&mut block, &self.build.plus);
        }
        block.push(b'\n');
        block
    }

    fn fix(&self) -> Vec<u8> {
        let mut insert = self.latest_build_position();
        if let Some(first) = self.build.go.first().filter(|first| **first < insert) {
            insert = *first;
        } else if let Some(first) = self.build.plus.first().filter(|first| **first < insert) {
            insert = *first;
        }
        let block = self.build_block();
        let mut deleted: Vec<usize> = self
            .build
            .go
            .iter()
            .chain(&self.build.plus)
            .copied()
            .collect();
        deleted.sort_unstable();
        let mut after = Vec::with_capacity(self.output.len());
        let mut start = insert;
        for end in deleted {
            if end < start {
                continue;
            }
            append_lines(&mut after, &self.output[start..end]);
            start = end + self.line_at(end).len();
        }
        append_lines(&mut after, &self.output[start..]);
        if let [.., a, b] = after.as_slice()
            && is_break(*a)
            && is_break(*b)
        {
            let _ = after.pop();
        }
        let mut fixed = Vec::with_capacity(insert + block.len() + after.len());
        fixed.extend_from_slice(&self.output[..insert]);
        fixed.extend_from_slice(&block);
        fixed.extend_from_slice(&after);
        fixed
    }
}
