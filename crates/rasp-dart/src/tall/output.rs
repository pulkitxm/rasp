use crate::ast::Ast;

use super::piece::FormatToggle;
use super::solver::{Root, Solved, Solver};
use crate::{Error, Result};

pub(super) trait Sink {
    const EMITS: bool;

    fn write(&mut self, _text: &str) {}
    fn newline(&mut self, _blank: bool, _indent: u32) {}
    fn toggle_formatting(&mut self, _toggle: FormatToggle) {}
    fn write_solved(&mut self, _solver: &mut Solver<'_>, _root: Root, _solved: Solved) {}
}

pub(super) struct Measure;

impl Sink for Measure {
    const EMITS: bool = false;
}

pub(super) struct Output<'a> {
    source: &'a str,
    line_ending: &'a str,
    text: String,
    indent: u32,
    group_has_children: bool,
    disabled_from: Option<u32>,
    most: usize,
    over: bool,
}

impl<'a> Output<'a> {
    pub fn new(ast: &'a Ast, line_ending: &'a str, most: usize) -> Self {
        Self {
            source: &ast.source,
            line_ending,
            text: String::with_capacity(ast.source.len() + ast.source.len() / 8),
            indent: 0,
            group_has_children: false,
            disabled_from: None,
            most,
            over: false,
        }
    }

    pub fn begin_group(&mut self, indent: u32) {
        self.indent = indent;
        self.group_has_children = false;
    }

    pub fn end_group(&mut self) {
        self.group_has_children = true;
    }

    pub fn finish(mut self, ends_with_newline: bool) -> Result<String> {
        if let Some(start) = self.disabled_from {
            self.text.push_str(&self.source[start as usize..]);
        } else if ends_with_newline {
            self.text.push_str(self.line_ending);
        }
        if self.over || self.text.len() > self.most {
            return Err(Error::TooLarge);
        }
        Ok(self.text)
    }
}

impl Sink for Output<'_> {
    const EMITS: bool = true;

    fn write(&mut self, text: &str) {
        self.group_has_children = true;
        self.over |= self.text.len() > self.most;
        if self.disabled_from.is_none() && !self.over {
            let indent = std::mem::take(&mut self.indent) as usize;
            self.text.extend(std::iter::repeat_n(' ', indent));
            self.text.push_str(text);
        }
    }

    fn newline(&mut self, blank: bool, indent: u32) {
        if self.group_has_children && self.disabled_from.is_none() {
            self.text.push_str(self.line_ending);
            if blank {
                self.text.push_str(self.line_ending);
            }
            self.indent = indent;
        }
    }

    fn toggle_formatting(&mut self, toggle: FormatToggle) {
        self.group_has_children = true;
        if !toggle.enable {
            self.disabled_from.get_or_insert(toggle.source_offset);
        } else if let Some(start) = self.disabled_from.take() {
            let unformatted = self
                .source
                .get(start as usize..toggle.source_offset as usize);
            self.text.push_str(unformatted.unwrap_or_default());
        }
    }

    fn write_solved(&mut self, solver: &mut Solver<'_>, root: Root, solved: Solved) {
        solver.write_solved(root, solved, self);
    }
}
