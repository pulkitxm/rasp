/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */
mod lexer;
mod markdown;
mod passes;
mod text;
mod token;
mod unicode_tables;
mod writer;

use self::lexer::Lexer;
use self::markdown::Positions;
pub use self::markdown::{Indents, closes_fence, fence_marker, references as markdown_references};
use self::text::{is_line_terminator, is_space_or_tab, lines, utf16_len};
use self::token::Stop;
use self::writer::Writer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JavadocCrash;

#[must_use]
pub fn format_javadoc(input: &str, block_indent: usize, max_line_length: usize) -> String {
    try_format_javadoc(input, block_indent, max_line_length).unwrap_or_else(|_| input.to_owned())
}

#[expect(clippy::missing_errors_doc, reason = "the error type says what failed")]
pub fn try_format_javadoc(
    input: &str,
    block_indent: usize,
    max_line_length: usize,
) -> Result<String, JavadocCrash> {
    let classic = input.starts_with("/**");
    if !classic && !input.starts_with("///") {
        return Err(JavadocCrash);
    }
    let text = if classic {
        classic_comment_text(input)
    } else {
        markdown_comment_text(input)
    };
    let text = text.ok_or(JavadocCrash)?;
    match render(&text, block_indent, classic, max_line_length) {
        Ok(output) if classic => {
            Ok(single_line(&output, block_indent, max_line_length).unwrap_or(output))
        }
        Ok(output) => Ok(output),
        Err(Stop::Rejected) => Ok(input.to_owned()),
        Err(Stop::Crashed) => Err(JavadocCrash),
    }
}

fn render(
    text: &str,
    block_indent: usize,
    classic: bool,
    max_line_length: usize,
) -> Result<String, Stop> {
    let markdown = if classic {
        Positions::default()
    } else {
        Positions::parse(text)?
    };
    let tokens = Lexer::new(text, &markdown, classic).tokenize()?;
    let tokens = passes::deindent_pre_code_blocks(passes::join_tokens(tokens, classic));
    let writer = Writer::new(block_indent, classic, max_line_length, text.len());
    Ok(writer.render(&tokens, &markdown.fences))
}

fn single_line(output: &str, block_indent: usize, max_line_length: usize) -> Option<String> {
    let content = output
        .strip_prefix("/**\n")?
        .trim_start_matches(' ')
        .strip_prefix("* ")?;
    let (line, end) = content.split_once('\n')?;
    if end.trim_start_matches(' ') != "*/" || line.contains(is_line_terminator) {
        return None;
    }
    if line.is_empty() {
        return Some("/** */".to_owned());
    }
    let width = utf16_len(line)
        .saturating_add("/**  */".len())
        .saturating_add(block_indent);
    let only_a_tag = line.starts_with('@') && line != "@hide";
    (width <= max_line_length && !only_a_tag).then(|| format!("/** {line} */"))
}

fn classic_comment_text(input: &str) -> Option<String> {
    let body = input
        .strip_prefix("/**")?
        .strip_suffix("*/")?
        .trim_end_matches('*');
    let mut comment_lines: Vec<&str> = lines(body).collect();
    let Some((_, continuations)) = comment_lines.split_first_mut() else {
        return Some(String::new());
    };
    let star_prefix_length = continuations
        .iter()
        .filter_map(|line| star_prefix(line))
        .min()
        .unwrap_or(0);
    let other_indent = continuations
        .iter()
        .filter(|line| star_prefix(line).is_none())
        .filter_map(|line| indentation(line))
        .min()
        .unwrap_or(0);
    let other_prefix = star_prefix_length.min(other_indent);
    for line in continuations {
        let prefix = star_prefix(line).unwrap_or(other_prefix);
        *line = line.get(prefix..).unwrap_or_default();
    }
    Some(strip_common_indentation(&comment_lines))
}

fn star_prefix(line: &str) -> Option<usize> {
    let star = indentation(line)?;
    let bytes = line.as_bytes();
    let followed = bytes.get(star + 1).copied().is_some_and(is_space_or_tab);
    (bytes.get(star) == Some(&b'*')).then_some(star + 1 + usize::from(followed))
}

fn indentation(line: &str) -> Option<usize> {
    line.bytes().position(|byte| !is_space_or_tab(byte))
}

fn markdown_comment_text(input: &str) -> Option<String> {
    let comment_lines: Option<Vec<&str>> = lines(input)
        .map(|line| line.split_once("///").map(|(_, text)| text))
        .collect();
    Some(strip_common_indentation(&comment_lines?))
}

fn strip_common_indentation(comment_lines: &[&str]) -> String {
    let indent = comment_lines
        .iter()
        .filter_map(|line| indentation(line))
        .min()
        .unwrap_or(0);
    let size = comment_lines.iter().map(|line| line.len() + 1).sum();
    let mut text = String::with_capacity(size);
    for (index, line) in comment_lines.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        text.push_str(line.get(indent..).unwrap_or_default());
    }
    text
}
