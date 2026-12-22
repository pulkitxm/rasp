use super::characters::{character_count, split_newline_characters, write_indentation};
use super::config::Indent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndentingBehavior {
    None,
    FirstLine,
    AllLines,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verbatim {
    pub indenting_behavior: IndentingBehavior,
    pub lines: Vec<String>,
    pub leading_whitespace_counts: Vec<usize>,
}

impl Verbatim {
    pub fn new(text: &str, indenting_behavior: IndentingBehavior) -> Self {
        let mut original: Vec<_> = split_newline_characters(text).collect();
        if original.first().is_some_and(|line| line.is_empty()) {
            original.remove(0);
        }
        let Some(first) = original.iter().find(|line| !line.is_empty()) else {
            return Self {
                indenting_behavior,
                lines: Vec::new(),
                leading_whitespace_counts: Vec::new(),
            };
        };
        if indenting_behavior == IndentingBehavior::None {
            return Self {
                indenting_behavior,
                lines: original.iter().copied().map(str::to_owned).collect(),
                leading_whitespace_counts: vec![0; original.len()],
            };
        }
        let first_count = number_of_leading_spaces(first);
        Self {
            indenting_behavior,
            lines: original
                .iter()
                .map(|line| line.trim_matches(' ').to_owned())
                .collect(),
            leading_whitespace_counts: original
                .iter()
                .map(|line| number_of_leading_spaces(line).saturating_sub(first_count))
                .collect(),
        }
    }

    pub fn pretty_printing_length(&self, maximum: usize) -> usize {
        match self.lines.as_slice() {
            [] => 0,
            [line] => character_count(line),
            _ => maximum,
        }
    }

    pub fn print(&self, indent: &[Indent]) -> String {
        let mut out = String::new();
        for (index, line) in self.lines.iter().enumerate() {
            if index > 0 {
                out.push('\n');
            }
            if line.is_empty() {
                continue;
            }
            if self.is_indented(index) {
                write_indentation(indent, &mut out);
            }
            out.extend(std::iter::repeat_n(
                ' ',
                self.leading_whitespace_counts[index],
            ));
            out.push_str(line);
        }
        out
    }

    fn is_indented(&self, index: usize) -> bool {
        match self.indenting_behavior {
            IndentingBehavior::None => false,
            IndentingBehavior::FirstLine => index == 0,
            IndentingBehavior::AllLines => true,
        }
    }
}

fn number_of_leading_spaces(text: &str) -> usize {
    text.len() - text.trim_start_matches(' ').len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "\n    a \n      b\n\n  c";

    #[test]
    fn all_lines_are_shifted_together() {
        let verbatim = Verbatim::new(TEXT, IndentingBehavior::AllLines);
        assert_eq!(verbatim.print(&[Indent::Spaces(1)]), " a\n   b\n\n c");
        assert_eq!(verbatim.pretty_printing_length(100), 100);
    }

    #[test]
    fn only_the_first_line_is_indented() {
        let verbatim = Verbatim::new(TEXT, IndentingBehavior::FirstLine);
        assert_eq!(verbatim.print(&[Indent::Spaces(1)]), " a\n  b\n\nc");
    }

    #[test]
    fn text_is_kept_without_indentation() {
        let verbatim = Verbatim::new(TEXT, IndentingBehavior::None);
        assert_eq!(verbatim.print(&[Indent::Spaces(1)]), &TEXT[1..]);
        let verbatim = Verbatim::new("ab", IndentingBehavior::None);
        assert_eq!(verbatim.pretty_printing_length(100), 2);
    }

    #[test]
    fn blank_text_prints_nothing() {
        let verbatim = Verbatim::new("\n\n", IndentingBehavior::AllLines);
        assert_eq!(verbatim.pretty_printing_length(100), 0);
        assert_eq!(verbatim.print(&[]), "");
    }
}
