use std::collections::HashMap;
use std::ops::Range;

use crate::ast::Ast;
use crate::scanner::position;

const LINT: &str = "type=lint";

#[derive(Debug, Default)]
pub(super) struct Ignored {
    in_file: Vec<String>,
    on_line: HashMap<usize, Vec<String>>,
}

fn take_word<'a>(text: &mut &'a str) -> &'a str {
    let is_start = |c: char| c.is_ascii_alphabetic() || c == '_';
    let length = if text.starts_with(is_start) {
        text.find(|c: char| !is_start(c) && !c.is_ascii_digit())
            .unwrap_or(text.len())
    } else {
        0
    };
    let (word, rest) = text.split_at(length);
    *text = rest;
    word
}

fn ends_word(text: &str) -> bool {
    text.is_empty() || text.starts_with([' ', '\t', ','])
}

fn skip_whitespace(text: &str) -> &str {
    text.trim_start_matches([' ', '\t', '\r', '\n'])
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Listed {
    pub(super) names: Vec<String>,
    pub(super) has_elements: bool,
    pub(super) has_text: bool,
}

fn listed(mut text: &str) -> Listed {
    let mut found = Listed::default();
    loop {
        text = skip_whitespace(text);
        let word = take_word(&mut text).to_ascii_lowercase();
        if word.is_empty() {
            break;
        }
        if word == "type" {
            let Some(rest) = skip_whitespace(text).strip_prefix('=') else {
                return found;
            };
            text = skip_whitespace(rest);
            let kind = take_word(&mut text).to_ascii_lowercase();
            if kind.is_empty() || !ends_word(text) {
                found.has_text = found.has_elements && !(kind.is_empty() && text.is_empty());
                return found;
            }
            found.names.push(format!("type={kind}"));
        } else {
            let is_plugin = text.starts_with('/');
            if let Some(rest) = text.strip_prefix('/') {
                text = rest;
                if text.is_empty() {
                    return found;
                }
                if take_word(&mut text).is_empty() {
                    break;
                }
            }
            if !ends_word(text) {
                found.has_text = found.has_elements;
                return found;
            }
            if !is_plugin {
                found.names.push(word);
            }
        }
        found.has_elements = true;
        text = skip_whitespace(text);
        if text.is_empty() {
            return found;
        }
        let Some(rest) = text.strip_prefix(',') else {
            break;
        };
        text = rest;
    }
    found.has_text = found.has_elements && !text.is_empty();
    found
}

fn names(text: &str) -> Vec<String> {
    listed(text).names
}

pub(crate) fn on_line(text: &str) -> Option<&str> {
    text.strip_prefix("//")?
        .trim_start_matches('/')
        .trim_start_matches(' ')
        .strip_prefix("ignore:")
}

fn in_file(text: &str) -> Option<&str> {
    text.strip_prefix("//")?
        .trim_start_matches(' ')
        .strip_prefix("ignore_for_file:")
}

pub(super) fn ignoring(text: &str) -> Option<Listed> {
    on_line(text).or_else(|| in_file(text)).map(listed)
}

fn covered_line(ast: &Ast, offset: u32) -> (usize, bool) {
    let line = ast.line(offset);
    let start = ast.line_starts[line - 1] as usize;
    let is_alone = ast.source[start..offset as usize].trim().is_empty();
    (line + usize::from(is_alone), is_alone)
}

pub(super) fn covered_code(ast: &Ast) -> Vec<Range<u32>> {
    let comments = ast.comments.iter();
    comments
        .filter(|comment| on_line(ast.comment_text(comment)).is_some())
        .map(|comment| {
            let (line, is_alone) = covered_line(ast, comment.offset);
            if !is_alone {
                let start = ast.line_starts[line - 1];
                let line = &ast.source[start as usize..comment.end as usize];
                return start + position(line.len() - line.trim_start().len())..comment.end;
            }
            let start = ast.line_starts.get(line - 1);
            let start = start.map_or(ast.source.len(), |&start| start as usize);
            let rest = &ast.source[start..];
            let code = rest.split('\n').next().unwrap_or_default().trim_end();
            comment.offset..position(start + code.len())
        })
        .collect()
}

impl Ignored {
    pub(super) fn new(ast: &Ast) -> Self {
        let mut ignored = Self::default();
        for comment in &ast.comments {
            let text = ast.comment_text(comment);
            if let Some(list) = on_line(text) {
                let (line, _) = covered_line(ast, comment.offset);
                ignored.on_line.entry(line).or_default().extend(names(list));
            } else if let Some(list) = in_file(text) {
                ignored.in_file.extend(names(list));
            }
        }
        ignored
    }

    pub(super) fn contains(&self, rule: &str, line: usize) -> bool {
        let matches = |name: &String| name == rule || name == LINT;
        self.in_file.iter().any(matches)
            || self
                .on_line
                .get(&line)
                .is_some_and(|names| names.iter().any(matches))
    }
}

#[cfg(test)]
mod tests {
    use super::names;

    #[test]
    fn lists() {
        assert_eq!(
            names(" a_b, C ,type = lint, d why"),
            ["a_b", "c", "type=lint", "d"]
        );
        assert_eq!(names("a. b"), Vec::<String>::new());
        assert_eq!(names("plugin/a, b"), ["b"]);
        assert_eq!(names("a -- b, c"), ["a"]);
        assert_eq!(names("http://a"), Vec::<String>::new());
    }
}
