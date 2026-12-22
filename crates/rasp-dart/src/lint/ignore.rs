use std::collections::HashMap;

use crate::ast::Ast;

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
    text.is_empty() || text.starts_with([' ', ','])
}

fn names(mut text: &str) -> Vec<String> {
    let mut found = Vec::new();
    loop {
        text = text.trim_start();
        let word = take_word(&mut text).to_ascii_lowercase();
        if word.is_empty() {
            return found;
        }
        if word == "type" {
            let Some(rest) = text.trim_start().strip_prefix('=') else {
                return found;
            };
            text = rest.trim_start();
            let kind = take_word(&mut text).to_ascii_lowercase();
            if kind.is_empty() || !ends_word(text) {
                return found;
            }
            found.push(format!("type={kind}"));
        } else {
            let is_plugin = text.starts_with('/');
            if let Some(rest) = text.strip_prefix('/') {
                text = rest;
                if take_word(&mut text).is_empty() {
                    return found;
                }
            }
            if !ends_word(text) {
                return found;
            }
            if !is_plugin {
                found.push(word);
            }
        }
        let Some(rest) = text.trim_start().strip_prefix(',') else {
            return found;
        };
        text = rest;
    }
}

impl Ignored {
    pub(super) fn new(ast: &Ast) -> Self {
        let mut ignored = Self::default();
        for comment in &ast.comments {
            let text = ast.comment_text(comment);
            let Some(rest) = text.strip_prefix("//") else {
                continue;
            };
            if let Some(list) = rest
                .trim_start_matches('/')
                .trim_start_matches(' ')
                .strip_prefix("ignore:")
            {
                let line = ast.line(comment.offset);
                let start = ast.line_starts[line - 1] as usize;
                let is_alone = ast.source[start..comment.offset as usize].trim().is_empty();
                ignored
                    .on_line
                    .entry(line + usize::from(is_alone))
                    .or_default()
                    .extend(names(list));
            } else if let Some(list) = rest
                .trim_start_matches(' ')
                .strip_prefix("ignore_for_file:")
            {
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
