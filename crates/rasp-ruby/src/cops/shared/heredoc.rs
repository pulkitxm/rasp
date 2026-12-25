use crate::source::{RubyStr, is_space};
use crate::util::spaces;

#[must_use]
pub fn indent_level(text: &str) -> usize {
    text.split_inclusive('\n')
        .filter(|line| !(line.is_blank() && line.ends_with('\n')))
        .map(RubyStr::indentation)
        .min()
        .unwrap_or(0)
}

#[must_use]
pub fn reindent(text: &str, from: usize, to: usize) -> String {
    let indentation = spaces(to);
    text.split_inclusive('\n')
        .map(|line| {
            let is_indented = line.bytes().take(from).len() == from
                && line
                    .chars()
                    .take(from)
                    .all(|c| is_space(c) && !matches!(c, '\r' | '\n'));
            if is_indented {
                format!("{indentation}{}", &line[from..])
            } else {
                line.to_owned()
            }
        })
        .collect()
}
