use std::collections::HashSet;

use super::strings::after_blank_first_line;
use super::{Finding, Linter, comments, ignore};
use crate::ast::{Ast, Node, NodeId};
use crate::ext::{string_contents, unescape};
use crate::scanner::position;
use crate::token::TokenKind;

const MOST_COLUMNS: usize = 80;

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn is_space(c: char) -> bool {
    c != '\u{85}' && (c.is_whitespace() || c == '\u{feff}')
}

fn is_todo(comment: &str) -> bool {
    const TODO: &[u8] = b"todo";
    let text = comment.trim_start_matches('/').trim_start_matches(is_space);
    comment.starts_with("//")
        && text
            .as_bytes()
            .split_at_checked(TODO.len())
            .is_some_and(|(word, after)| {
                word.eq_ignore_ascii_case(TODO) && !after.first().copied().is_some_and(is_word)
            })
}

fn names_its_author(comment: &str) -> bool {
    let text = comment.strip_prefix("//").unwrap_or(comment);
    let author = text.trim_start_matches(is_space).strip_prefix("TODO(");
    author
        .and_then(|author| author.split_once("): "))
        .is_some_and(|(name, _)| {
            name.starts_with(|c: char| c.is_ascii_alphanumeric())
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.'))
        })
}

fn has_slash(text: &str) -> bool {
    text.contains(['/', '\\'])
}

pub(super) fn is_multiline(lexeme: &str) -> bool {
    let quotes = lexeme.strip_prefix('r').unwrap_or(lexeme);
    quotes.starts_with("'''") || quotes.starts_with("\"\"\"")
}

pub(super) fn parts(ast: &Ast, node: NodeId) -> Vec<String> {
    let Node::StringInterpolation(string) = ast.node(node) else {
        return ast.string_value(node).into_iter().collect();
    };
    let elements = ast.list(string.elements);
    let quotes = if is_multiline(ast.lexeme(ast.begin(node))) {
        3
    } else {
        1
    };
    let mut parts = Vec::new();
    for (index, &element) in elements.iter().enumerate() {
        let Node::InterpolationString(part) = ast.node(element) else {
            continue;
        };
        let lexeme = ast.lexeme(part.contents);
        let mut start = if index == 0 { quotes } else { 0 };
        let end = if index + 1 == elements.len() {
            lexeme.len() - quotes
        } else {
            lexeme.len()
        };
        if index == 0 && quotes == 3 {
            start += after_blank_first_line(&lexeme[start..end]);
        }
        parts.push(unescape(&lexeme[start..end]));
    }
    parts
}

impl Linter<'_> {
    pub(super) fn whole_file(&mut self) {
        self.end_of_file();
        self.long_lines();
        self.todos();
        self.undocumented_ignores();
    }

    fn end_of_file(&mut self) {
        const RULE: &str = "eol_at_end_of_file";
        let source = &self.ast.source;
        if !self.is_enabled(RULE) || source.is_empty() {
            return;
        }
        let has_many = ["\n\n", "\r\r", "\r\n\r\n"]
            .iter()
            .any(|end| source.ends_with(end));
        if !has_many && source.ends_with(['\n', '\r']) {
            return;
        }
        let text = source.trim_end_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        let offset = position(text.len());
        let message = if has_many {
            "Too many newlines at the end of the file."
        } else {
            "Missing a newline at the end of the file."
        };
        self.report(RULE, offset, offset, message);
    }

    fn long_lines(&mut self) {
        const RULE: &str = "lines_longer_than_80_chars";
        if !self.is_enabled(RULE) {
            return;
        }
        let ast = self.ast;
        let source_end = position(ast.source.len());
        let mut long = Vec::new();
        for (index, &start) in ast.line_starts.iter().enumerate() {
            let end = ast
                .line_starts
                .get(index + 1)
                .map_or(source_end, |&next| next - 1);
            if (end - start) as usize <= MOST_COLUMNS {
                continue;
            }
            let line = &ast.source[start as usize..end as usize];
            let is_last = index + 1 == ast.line_starts.len();
            let line = line.strip_suffix('\r').filter(|_| !is_last).unwrap_or(line);
            let columns = line.encode_utf16().count();
            if columns > MOST_COLUMNS {
                long.push((index + 1, columns, start, end));
            }
        }
        if long.is_empty() {
            return;
        }
        let allowed = self.lines_with_paths();
        for (line, columns, start, end) in long {
            if !allowed.contains(&line) {
                self.findings.push(Finding {
                    line,
                    column: MOST_COLUMNS + 1,
                    rule: RULE,
                    end_line: line,
                    end_column: columns + 1,
                    message: format!("The line length exceeds the {MOST_COLUMNS}-character limit."),
                    start,
                    end,
                });
            }
        }
    }

    fn lines_with_paths(&self) -> HashSet<usize> {
        let ast = self.ast;
        let mut allowed = HashSet::new();
        for comment in &ast.comments {
            let text = ast.comment_text(comment);
            let line = ast.line(comment.offset);
            if let Some(text) = text.strip_prefix("/*") {
                let body = text.strip_suffix("*/").unwrap_or(text);
                let body = body.replace("\r\n", "\n");
                let parts = (line..).zip(body.split(['\r', '\n']));
                allowed.extend(
                    parts
                        .filter(|(_, part)| has_slash(part))
                        .map(|(line, _)| line),
                );
                continue;
            }
            let is_doc = text.starts_with("///");
            let body = text.get(if is_doc { 3 } else { 2 }..).unwrap_or("");
            if has_slash(body) || (!is_doc && body.trim_start().starts_with("ignore:")) {
                _ = allowed.insert(line);
            }
        }
        let mut stack = vec![ast.root];
        while let Some(node) = stack.pop() {
            if !matches!(
                ast.node(node),
                Node::SimpleStringLiteral(_) | Node::StringInterpolation(_)
            ) {
                ast.for_each_child(node, &mut |child| stack.push(child));
                continue;
            }
            let line = ast.line(ast.offset(node));
            if is_multiline(ast.lexeme(ast.begin(node))) {
                allowed.extend(line..=ast.line(ast.end_offset(node)));
            } else if parts(ast, node).iter().any(|part| has_slash(part)) {
                _ = allowed.insert(line);
            }
        }
        allowed
    }

    fn todos(&mut self) {
        const RULE: &str = "flutter_style_todos";
        if !self.is_enabled(RULE) {
            return;
        }
        let ast = self.ast;
        for comment in &ast.comments {
            let text = ast.comment_text(comment);
            if is_todo(text) && !names_its_author(text) {
                self.report(
                    RULE,
                    comment.offset,
                    comment.end,
                    "To-do comment doesn't follow the Flutter style.",
                );
            }
        }
    }

    fn undocumented_ignores(&mut self) {
        const RULE: &str = "document_ignores";
        if !self.is_enabled(RULE) {
            return;
        }
        let ast = self.ast;
        for comment in &ast.comments {
            let Some(listed) = ignore::ignoring(ast.comment_text(comment)) else {
                continue;
            };
            if !listed.has_elements || listed.has_text {
                continue;
            }
            let line = ast.line(comment.offset);
            let is_explained = line > 1
                && ast.source[ast.line_starts[line - 2] as usize..]
                    .trim_start_matches([' ', '\t'])
                    .starts_with("//");
            if !is_explained {
                self.report(
                    RULE,
                    comment.offset,
                    comment.end,
                    "Missing documentation explaining why the diagnostic is ignored.",
                );
            }
        }
    }

    pub(super) fn code_blocks(&mut self, doc: &comments::Doc) {
        const RULE: &str = "missing_code_block_language_in_doc_comment";
        if !self.is_enabled(RULE) {
            return;
        }
        for (start, end) in comments::unnamed_fences(&self.ast.source, doc) {
            self.report(
                RULE,
                start,
                end,
                "The code block is missing a specified language.",
            );
        }
    }

    pub(super) fn first_line_of_string(&mut self, node: NodeId) {
        const RULE: &str = "leading_newlines_in_multiline_strings";
        let ast = self.ast;
        if !self.is_enabled(RULE) {
            return;
        }
        let lexeme = ast.lexeme(ast.begin(node));
        if !is_multiline(lexeme) || ast.line(ast.offset(node)) == ast.line(ast.end_offset(node)) {
            return;
        }
        let quotes = if lexeme.starts_with('r') { 4 } else { 3 };
        if !lexeme[quotes..].starts_with(['\n', '\r']) {
            self.report_node(
                RULE,
                node,
                "Missing a newline at the beginning of a multiline string.",
            );
        }
    }

    pub(super) fn raw_string(&mut self, node: NodeId) {
        const UNNECESSARY: &str = "unnecessary_raw_strings";
        const USEFUL: &str = "use_raw_strings";
        let ast = self.ast;
        let lexeme = ast.lexeme(ast.begin(node));
        if lexeme.starts_with('r') {
            if self.is_enabled(UNNECESSARY) && !lexeme.contains(['\\', '$']) {
                self.report_node(UNNECESSARY, node, "Unnecessary use of a raw string.");
            }
            return;
        }
        if !self.is_enabled(USEFUL) || !lexeme.contains('\\') {
            return;
        }
        let mut contents = string_contents(lexeme);
        if is_multiline(lexeme) {
            contents = &contents[after_blank_first_line(contents)..];
        }
        let mut chars = contents.chars();
        let mut has_escape = false;
        while let Some(c) = chars.next() {
            if c == '\\' {
                has_escape = true;
                if !matches!(chars.next(), Some('\\' | '$')) {
                    return;
                }
            }
        }
        if has_escape {
            self.report_node(USEFUL, node, "Use a raw string to avoid using escapes.");
        }
    }

    pub(super) fn rounded_integer(&mut self, node: NodeId) {
        const RULE: &str = "avoid_js_rounded_ints";
        let ast = self.ast;
        let Node::IntegerLiteral(integer) = ast.node(node) else {
            return;
        };
        let lexeme = ast.lexeme(integer.literal);
        if !self.is_enabled(RULE) || lexeme.len() < 16 {
            return;
        }
        let digits = lexeme.replace('_', "");
        let value = if ast.kind(integer.literal) == TokenKind::Hexadecimal {
            u64::from_str_radix(&digits[2..], 16)
                .ok()
                .map(u64::cast_signed)
        } else {
            digits.parse().ok()
        };
        if value.is_some_and(is_rounded) {
            self.report_node(
                RULE,
                node,
                "Integer literal can't be represented exactly when compiled to JavaScript.",
            );
        }
    }
}

fn is_rounded(value: i64) -> bool {
    const SIGNIFICANT_BITS: u32 = 53;
    let magnitude = value.unsigned_abs();
    if magnitude == 0 || value == i64::MAX {
        return false;
    }
    u64::BITS - magnitude.leading_zeros() - magnitude.trailing_zeros() > SIGNIFICANT_BITS
}
