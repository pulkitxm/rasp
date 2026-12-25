/*! Ported from `src/tools/rustfmt/src/string.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};
use unicode_segmentation::UnicodeSegmentation;

use crate::bug::{self, Cut};
use crate::config::Config;
use crate::shape::Shape;
use crate::utils::{unicode_str_width, wrap_str};

const MIN_STRING: usize = 10;

pub(crate) struct StringFormat<'a> {
    pub(crate) opener: &'a str,
    pub(crate) closer: &'a str,
    pub(crate) line_start: &'a str,
    pub(crate) line_end: &'a str,
    pub(crate) shape: Shape,
    pub(crate) trim_end: bool,
    pub(crate) config: &'a Config,
}

impl<'a> StringFormat<'a> {
    pub(crate) fn new(shape: Shape, config: &'a Config) -> StringFormat<'a> {
        StringFormat {
            opener: "\"",
            closer: "\"",
            line_start: " ",
            line_end: "\\",
            shape,
            trim_end: false,
            config,
        }
    }

    fn max_width_with_indent(&self) -> Option<usize> {
        Some(
            self.shape
                .width
                .checked_sub(self.opener.len().plus(self.line_end.len()).plus(1))?
                .plus(1),
        )
    }

    fn max_width_without_indent(&self) -> Option<usize> {
        self.config.max_width().checked_sub(self.line_end.len())
    }
}

pub(crate) fn rewrite_string(
    orig: &str,
    fmt: &StringFormat<'_>,
    newline_max_chars: usize,
) -> Option<String> {
    let max_width_with_indent = fmt.max_width_with_indent()?;
    let max_width_without_indent = fmt.max_width_without_indent()?;
    let indent_with_newline = fmt.shape.indent.to_string_with_newline(fmt.config);
    let indent_without_newline = fmt.shape.indent.to_string(fmt.config);

    let strip_line_breaks_re = static_regex!(r"([^\\](\\\\)*)\\[\n\r][[:space:]]*");
    let stripped_str = strip_line_breaks_re.replace_all(orig, "$1");

    let graphemes = UnicodeSegmentation::graphemes(&*stripped_str, false).collect::<Vec<&str>>();

    let last_url = last_url(&stripped_str);
    let mut cur_start = 0;
    let mut result = String::with_capacity(
        stripped_str
            .len()
            .checked_next_power_of_two()
            .unwrap_or(usize::MAX),
    );
    result.push_str(fmt.opener);

    let mut cur_max_width = max_width_with_indent;
    let is_bareline_ok = fmt.line_start.is_empty() || is_whitespace(fmt.line_start);
    loop {
        if fits(graphemes.cut(cur_start..), cur_max_width) {
            for (i, grapheme) in graphemes.cut(cur_start..).iter().enumerate() {
                if is_new_line(grapheme) {
                    result = trim_end_but_line_feed(fmt.trim_end, result);
                    result.push('\n');
                    if !is_bareline_ok && cur_start.plus(i).plus(1) < graphemes.len() {
                        result.push_str(&indent_without_newline);
                        result.push_str(fmt.line_start);
                    }
                } else {
                    result.push_str(grapheme);
                }
            }
            result = trim_end_but_line_feed(fmt.trim_end, result);
            break;
        }

        match break_string(
            cur_max_width,
            fmt.trim_end,
            fmt.line_end,
            graphemes.cut(cur_start..),
            last_url,
        ) {
            SnippetState::LineEnd(line, len) => {
                result.push_str(&line);
                result.push_str(fmt.line_end);
                result.push_str(&indent_with_newline);
                result.push_str(fmt.line_start);
                cur_max_width = newline_max_chars;
                cur_start = cur_start.plus(len);
            }
            SnippetState::EndWithLineFeed(line, len) => {
                if line == "\n" && fmt.trim_end {
                    result = result.trim_end().to_string();
                }
                result.push_str(&line);
                if is_bareline_ok {
                    cur_max_width = max_width_without_indent;
                } else {
                    result.push_str(&indent_without_newline);
                    result.push_str(fmt.line_start);
                    cur_max_width = max_width_with_indent;
                }
                cur_start = cur_start.plus(len);
            }
            SnippetState::EndOfInput(line) => {
                result.push_str(&line);
                break;
            }
        }
    }

    result.push_str(fmt.closer);
    wrap_str(
        result,
        fmt.config.max_width(),
        fmt.config.tab_spaces(),
        fmt.shape,
    )
}

fn last_url(text: &str) -> Option<usize> {
    ["https://", "http://", "ftp://", "file://"]
        .iter()
        .filter_map(|scheme| text.rfind(scheme))
        .max()
        .map(|at| text.as_ptr().addr().plus(at))
}

fn detect_url(s: &[&str], index: usize, last_url: Option<usize>) -> Option<usize> {
    let start = match s.cut(..=index).iter().rposition(|g| is_whitespace(g)) {
        Some(pos) => pos.plus(1),
        None => 0,
    };
    if s.len() < start.plus(8) {
        return None;
    }
    let first = s.get(start)?.as_ptr().addr();
    if last_url.is_some_and(|url| url >= first) {
        match s.cut(index..).iter().position(|g| is_whitespace(g)) {
            Some(pos) => Some(index.plus(pos).minus(1)),
            None => Some(s.len().minus(1)),
        }
    } else {
        None
    }
}

fn trim_end_but_line_feed(trim_end: bool, result: String) -> String {
    let whitespace_except_line_feed = |c: char| c.is_whitespace() && c != '\n';
    if trim_end && result.ends_with(whitespace_except_line_feed) {
        result
            .trim_end_matches(whitespace_except_line_feed)
            .to_string()
    } else {
        result
    }
}

#[derive(Debug, PartialEq)]
enum SnippetState {
    EndOfInput(String),
    LineEnd(String, usize),
    EndWithLineFeed(String, usize),
}

fn not_whitespace_except_line_feed(g: &str) -> bool {
    is_new_line(g) || !is_whitespace(g)
}

fn break_string(
    max_width: usize,
    trim_end: bool,
    line_end: &str,
    input: &[&str],
    last_url: Option<usize>,
) -> SnippetState {
    let break_at = |index| {
        let index_minus_ws = input
            .cut(0..=index)
            .iter()
            .rposition(|grapheme| not_whitespace_except_line_feed(grapheme))
            .unwrap_or(index);
        for (i, grapheme) in input.cut(0..=index).iter().enumerate() {
            if is_new_line(grapheme) {
                if i <= index_minus_ws {
                    let text = input.cut(0..i).concat();
                    let mut line = text.as_str();
                    if trim_end {
                        line = line.trim_end();
                    }
                    return SnippetState::EndWithLineFeed(format!("{line}\n"), i.plus(1));
                }
                break;
            }
        }

        let mut index_plus_ws = index;
        for (i, grapheme) in input.cut(index.plus(1)..).iter().enumerate() {
            if !trim_end && is_new_line(grapheme) {
                return SnippetState::EndWithLineFeed(
                    input.cut(0..=index.plus(1).plus(i)).concat(),
                    index.plus(2).plus(i),
                );
            } else if not_whitespace_except_line_feed(grapheme) {
                index_plus_ws = index.plus(i);
                break;
            }
        }

        if trim_end {
            SnippetState::LineEnd(
                input.cut(0..=index_minus_ws).concat(),
                index_plus_ws.plus(1),
            )
        } else {
            SnippetState::LineEnd(input.cut(0..=index_plus_ws).concat(), index_plus_ws.plus(1))
        }
    };

    let max_width_index_in_input = {
        let mut cur_width = 0;
        let mut cur_index = 0;
        for (i, grapheme) in input.iter().enumerate() {
            cur_width = cur_width.plus(unicode_str_width(grapheme));
            cur_index = i;
            if cur_width > max_width {
                break;
            }
        }
        cur_index
    };
    if max_width_index_in_input == 0 {
        return SnippetState::EndOfInput(input.concat());
    }

    if line_end.is_empty()
        && trim_end
        && let Some([before, at]) =
            input.get(max_width_index_in_input.minus(1)..=max_width_index_in_input)
        && !is_whitespace(before)
        && is_whitespace(at)
    {
        return break_at(max_width_index_in_input.minus(1));
    }
    if let Some(url_index_end) = detect_url(input, max_width_index_in_input, last_url) {
        let index_plus_ws = url_index_end.plus(
            input
                .cut(url_index_end..)
                .iter()
                .skip(1)
                .position(|grapheme| not_whitespace_except_line_feed(grapheme))
                .unwrap_or(0),
        );
        return if trim_end {
            SnippetState::LineEnd(input.cut(..=url_index_end).concat(), index_plus_ws.plus(1))
        } else {
            SnippetState::LineEnd(input.cut(..=index_plus_ws).concat(), index_plus_ws.plus(1))
        };
    }

    match input
        .cut(0..max_width_index_in_input)
        .iter()
        .rposition(|grapheme| is_whitespace(grapheme))
    {
        Some(index) if index >= MIN_STRING => break_at(index),
        _ => match (0..max_width_index_in_input)
            .rev()
            .find(|pos| is_valid_linebreak(input, *pos))
        {
            Some(index) if index >= MIN_STRING => break_at(index),
            _ => match (max_width_index_in_input..input.len())
                .find(|pos| is_valid_linebreak(input, *pos))
            {
                Some(index) => break_at(index),
                None => SnippetState::EndOfInput(input.concat()),
            },
        },
    }
}

fn is_valid_linebreak(input: &[&str], pos: usize) -> bool {
    let Some(grapheme) = input.get(pos) else {
        bug::report();
        return false;
    };
    let is_whitespace = is_whitespace(grapheme);
    if is_whitespace {
        return true;
    }
    let is_punctuation = is_punctuation(grapheme);
    is_punctuation && !is_part_of_type(input, pos)
}

fn is_part_of_type(input: &[&str], pos: usize) -> bool {
    input.get(pos..=pos.plus(1)) == Some(&[":", ":"])
        || input.get(pos.saturating_sub(1)..=pos) == Some(&[":", ":"])
}

fn is_new_line(grapheme: &str) -> bool {
    let bytes = grapheme.as_bytes();
    bytes.starts_with(b"\n") || bytes.starts_with(b"\r\n")
}

fn is_whitespace(grapheme: &str) -> bool {
    grapheme
        .chars()
        .all(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0B' | '\x0C'))
}

fn is_punctuation(grapheme: &str) -> bool {
    grapheme
        .chars()
        .all(|c| c.general_category() == GeneralCategory::OtherPunctuation)
}

fn fits(graphemes: &[&str], width: usize) -> bool {
    graphemes
        .iter()
        .try_fold(width, |left, s| left.checked_sub(unicode_str_width(s)))
        .is_some()
}
