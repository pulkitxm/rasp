use super::characters::{character_count, write_indent};
use super::config::Indent;
use super::token::NewlineBehavior;

#[derive(Debug)]
pub struct PrettyPrintBuffer {
    maximum_blank_lines: usize,
    tab_width: usize,
    indentation: Indent,
    pub is_enabled: bool,
    is_at_start_of_line: bool,
    consecutive_newline_count: usize,
    line_number: usize,
    pending_spaces: usize,
    column: usize,
    pub indentation_level: usize,
    output: String,
}

impl PrettyPrintBuffer {
    pub fn new(
        maximum_blank_lines: usize,
        tab_width: usize,
        indentation: Indent,
        capacity: usize,
    ) -> Self {
        Self {
            maximum_blank_lines,
            tab_width,
            indentation,
            is_enabled: true,
            is_at_start_of_line: true,
            consecutive_newline_count: 0,
            line_number: 1,
            pending_spaces: 0,
            column: 0,
            indentation_level: 0,
            output: String::with_capacity(capacity),
        }
    }

    pub const fn is_at_start_of_line(&self) -> bool {
        self.is_at_start_of_line
    }

    pub const fn line_number(&self) -> usize {
        self.line_number
    }

    pub const fn column(&self) -> usize {
        self.column
    }

    pub fn into_output(self) -> String {
        self.output
    }

    pub fn write_newlines(&mut self, newlines: NewlineBehavior, should_indent_blank_lines: bool) {
        let number_to_print = match newlines {
            NewlineBehavior::Elective { .. } => usize::from(self.consecutive_newline_count == 0),
            NewlineBehavior::Soft { count, .. } => count
                .min(self.maximum_blank_lines.saturating_add(1))
                .saturating_sub(self.consecutive_newline_count),
            NewlineBehavior::Hard { count } => count,
            NewlineBehavior::Escaped => 1,
        };
        if number_to_print == 0 {
            return;
        }
        for number in 0..number_to_print {
            if should_indent_blank_lines && number >= 1 {
                self.write_indentation();
            }
            self.write_raw("\n");
        }
        self.line_number += number_to_print;
        self.is_at_start_of_line = true;
        self.consecutive_newline_count += number_to_print;
        self.pending_spaces = 0;
        self.column = 0;
    }

    pub fn write(&mut self, text: &str) {
        if self.is_at_start_of_line {
            self.write_indentation();
            self.column = self.indentation_length();
            self.is_at_start_of_line = false;
        } else if self.is_enabled {
            self.output
                .extend(std::iter::repeat_n(' ', self.pending_spaces));
        }
        self.write_raw(text);
        self.consecutive_newline_count = 0;
        self.pending_spaces = 0;
        match text.rfind('\n') {
            Some(last_newline) => {
                self.line_number += text.matches('\n').count();
                self.column = character_count(&text[last_newline + 1..]);
            }
            None => self.column += character_count(text),
        }
    }

    pub const fn enqueue_spaces(&mut self, count: usize) {
        self.pending_spaces += count;
        self.column += count;
    }

    pub fn write_verbatim(&mut self, verbatim: &str, length: usize) {
        self.write_raw(verbatim);
        self.consecutive_newline_count = 0;
        self.pending_spaces = 0;
        self.column += length;
    }

    pub fn write_verbatim_after_enabling_formatting(&mut self, text: &str) {
        self.write_raw(text);
        let ends_in_newline = text.ends_with('\n') && !text.ends_with("\r\n");
        self.is_at_start_of_line = ends_in_newline;
        self.consecutive_newline_count = usize::from(ends_in_newline);
    }

    const fn indentation_length(&self) -> usize {
        let width = match self.indentation {
            Indent::Spaces(count) => count,
            Indent::Tabs(count) => count * self.tab_width,
        };
        self.indentation_level * width
    }

    fn write_indentation(&mut self) {
        if self.is_enabled {
            for _ in 0..self.indentation_level {
                write_indent(self.indentation, &mut self.output);
            }
        }
    }

    fn write_raw(&mut self, text: &str) {
        if self.is_enabled {
            self.output.push_str(text);
        }
    }
}
