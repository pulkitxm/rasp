use super::config::Indent;
use super::indentation::{write_indent, write_indentation};
use crate::characters::{
    character_count, dropping_first_characters, dropping_last_characters, split_newline_characters,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentKind {
    Line,
    DocLine,
    Block,
    DocBlock,
}

impl CommentKind {
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Line => "//",
            Self::DocLine => "///",
            Self::Block => "/*",
            Self::DocBlock => "/**",
        }
    }

    const fn prefix_length(self) -> usize {
        self.prefix().len()
    }

    pub const fn is_line(self) -> bool {
        matches!(self, Self::Line | Self::DocLine)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub kind: CommentKind,
    pub leading_indent: Option<Indent>,
    pub text: Vec<String>,
    pub length: usize,
}

impl Comment {
    pub fn new(kind: CommentKind, leading_indent: Option<Indent>, text: &str) -> Self {
        let content = dropping_first_characters(text, kind.prefix_length());
        let (text, length) = if kind.is_line() {
            (vec![content.to_owned()], character_count(text))
        } else {
            let lines = block_lines(dropping_last_characters(content, 2));
            let count: usize = lines.iter().map(|line| character_count(line)).sum();
            (lines, count + kind.prefix_length() + 3)
        };
        Self {
            kind,
            leading_indent,
            text,
            length,
        }
    }

    pub fn add_text(&mut self, text: &[String]) {
        for line in text {
            self.length += character_count(line) + self.kind.prefix_length() + 1;
            self.text.push(line.clone());
        }
    }

    pub fn print(&self, indent: &[Indent], should_indent_blank_lines: bool) -> String {
        let mut out = String::from(self.kind.prefix());
        if self.kind.is_line() {
            self.print_line_comments(indent, &mut out);
        } else {
            self.print_block_comment(indent, should_indent_blank_lines, &mut out);
        }
        out
    }

    fn print_line_comments(&self, indent: &[Indent], out: &mut String) {
        for (index, line) in self.text.iter().enumerate() {
            if index > 0 {
                out.push('\n');
                write_indentation(indent, out);
                out.push_str(self.kind.prefix());
            }
            out.push_str(trimming_trailing_whitespace(line));
        }
    }

    fn print_block_comment(
        &self,
        indent: &[Indent],
        should_indent_blank_lines: bool,
        out: &mut String,
    ) {
        let mut stripped = self.lines_without_leading_indent().map(Vec::into_iter);
        for (index, line) in self.text.iter().enumerate() {
            if index > 0 {
                out.push('\n');
            }
            match stripped.as_mut().filter(|_| index > 0) {
                Some(rest) => {
                    if should_indent_blank_lines || !line.is_empty() {
                        write_indentation(indent, out);
                    }
                    out.push_str(rest.next().unwrap_or(line));
                }
                None => out.push_str(line),
            }
        }
        out.push_str("*/");
    }

    fn lines_without_leading_indent(&self) -> Option<Vec<&str>> {
        let mut prefix = String::new();
        write_indent(self.leading_indent?, &mut prefix);
        self.text
            .iter()
            .skip(1)
            .map(|line| {
                if line.is_empty() {
                    Some("")
                } else {
                    line.strip_prefix(prefix.as_str())
                }
            })
            .collect()
    }
}

fn trimming_trailing_whitespace(text: &str) -> &str {
    text.trim_end_matches([' ', '\n', '\t', '\r', '\u{b}', '\u{c}'])
}

fn block_lines(content: &str) -> Vec<String> {
    let mut lines: Vec<_> = split_newline_characters(content)
        .map(str::to_owned)
        .collect();
    if let Some((_, others)) = lines.split_last_mut() {
        for line in others {
            line.truncate(trimming_trailing_whitespace(line).len());
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_comments_lose_trailing_whitespace_when_printed() {
        let mut comment = Comment::new(CommentKind::DocLine, None, "/// a  ");
        assert_eq!(comment.length, 7);
        comment.add_text(&[" b".to_owned()]);
        assert_eq!(comment.length, 13);
        let printed = comment.print(&[Indent::Spaces(2)], false);
        assert_eq!(printed, "/// a\n  /// b");
    }

    #[test]
    fn block_comments_follow_their_indentation() {
        let text = "/* a  \n     b\n\n   c */";
        let comment = Comment::new(CommentKind::Block, Some(Indent::Spaces(3)), text);
        assert_eq!(comment.length, 2 + 6 + 5 + 5);
        let indent = [Indent::Tabs(1)];
        assert_eq!(comment.print(&indent, true), "/* a\n\t  b\n\t\n\tc */");
        assert_eq!(comment.print(&indent, false), "/* a\n\t  b\n\n\tc */");
    }

    #[test]
    fn block_comments_with_shallower_lines_stay_as_written() {
        let text = "/** a\n  b\n c */";
        for leading_indent in [Some(Indent::Spaces(2)), None] {
            let comment = Comment::new(CommentKind::DocBlock, leading_indent, text);
            assert_eq!(comment.print(&[Indent::Spaces(8)], false), text);
        }
    }

    #[test]
    fn carriage_returns_do_not_split_block_comments() {
        let comment = Comment::new(CommentKind::Block, None, "/* a\r\n b */");
        assert_eq!(comment.text.len(), 1);
        assert_eq!(comment.print(&[], false), "/* a\r\n b */");
    }
}
