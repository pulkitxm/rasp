use std::ops::Range;

use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::{Visitor, walk_stmt, walk_type_param};
use ruff_python_ast::{Stmt, TypeParam};
use ruff_text_size::Ranged;

const JOINED: &str =
    "a backslash above an empty line would join two statements, remove the backslash";

pub fn accepted(source: &str) -> Result<(), &'static str> {
    if comments_behind(source, b"*", follows_an_opener) && comments_a_starred_parameter(source) {
        return Err("a comment behind the star of a type parameter, move it above the definition");
    }
    if may_comment_a_conversion(source.as_bytes()) && comments_a_conversion(source) {
        return Err(
            "a comment beside a conversion with `=` or a format in an f-string field, move it out of the text",
        );
    }
    if switches_off(source)
        && continues_into_a_blank_line(source)
        && continues_code_into_a_blank_line(source)
    {
        return Err(JOINED);
    }
    Ok(())
}

fn continues_code_into_a_blank_line(source: &str) -> bool {
    let Ok(module) = ruff_python_parser::parse_module(source) else {
        return false;
    };
    let code = source.as_bytes();
    memchr::memchr_iter(b'\\', code).any(|slash| {
        continues_blank(code, slash)
            && !module.tokens().iter().any(|token| {
                token.range().start().to_usize() <= slash && slash < token.range().end().to_usize()
            })
    })
}

fn comments_behind(code: &str, word: &[u8], is_opened_by: impl Fn(&[u8]) -> bool) -> bool {
    let code = code.as_bytes();
    memchr::memchr_iter(b'#', code).any(|at| {
        code.get(..at)
            .and_then(|before| without_line_ends(before).strip_suffix(word))
            .is_some_and(&is_opened_by)
    })
}

fn without_line_ends(mut code: &[u8]) -> &[u8] {
    while let [before @ .., last] = code
        && (*last == b'\\' || last.is_ascii_whitespace())
    {
        code = before;
    }
    code
}

fn follows_an_opener(before: &[u8]) -> bool {
    matches!(before.trim_ascii_end().last(), Some(b'[' | b',' | b'*'))
}

fn starts_a_loop(before: &[u8]) -> bool {
    let line = memchr::memrchr(b'\n', before).and_then(|start| before.get(start..));
    matches!(line.unwrap_or(before).trim_ascii(), b"" | b"async")
}

fn switches_off(code: &str) -> bool {
    memchr::memmem::find_iter(code.as_bytes(), b"fmt:").any(|at| {
        let rest = code.get(at + 4..).unwrap_or_default();
        rest.trim_start().starts_with("off")
    })
}

fn may_comment_a_conversion(source: &[u8]) -> bool {
    let marks: [&[u8]; 3] = [b"!r", b"!s", b"!a"];
    let mut line_end = 0;
    memchr::memchr_iter(b'#', source).any(|at| {
        if at >= line_end {
            let rest = source.get(at..).unwrap_or_default();
            line_end = at + memchr::memchr(b'\n', rest).unwrap_or(rest.len());
        }
        let before = source.get(..at).unwrap_or_default().trim_ascii_end();
        let below = source.get(line_end..).unwrap_or_default();
        let below = below.trim_ascii_start();
        marks
            .iter()
            .any(|mark| before.ends_with(mark) || below.starts_with(mark))
    })
}

struct StarredParameters<'a> {
    source: &'a str,
    commented: bool,
}

impl<'a> Visitor<'a> for StarredParameters<'a> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        walk_stmt(self, statement);
    }

    fn visit_type_param(&mut self, parameter: &'a TypeParam) {
        let star = match parameter {
            TypeParam::TypeVarTuple(tuple) => Some((tuple.range.start(), tuple.name.range.start())),
            TypeParam::ParamSpec(spec) => Some((spec.range.start(), spec.name.range.start())),
            TypeParam::TypeVar(_) => None,
        };
        self.commented |= star
            .and_then(|(start, name)| self.source.get(start.to_usize()..name.to_usize()))
            .is_some_and(|between| between.contains('#'));
        walk_type_param(self, parameter);
    }
}

fn comments_a_starred_parameter(source: &str) -> bool {
    ruff_python_parser::parse_module(source).is_ok_and(|module| {
        let mut parameters = StarredParameters {
            source,
            commented: false,
        };
        parameters.visit_body(&module.syntax().body);
        parameters.commented
    })
}

fn comments_a_conversion(source: &str) -> bool {
    ruff_python_parser::parse_module(source).is_ok_and(|module| {
        let kinds: Vec<TokenKind> = module
            .tokens()
            .iter()
            .map(|token| token.kind())
            .filter(|kind| *kind != TokenKind::NonLogicalNewline)
            .collect();
        kinds.windows(4).any(|kinds| {
            use TokenKind::{Colon, Comment, Equal, Exclamation};
            matches!(
                kinds,
                [Comment, Exclamation, _, Colon]
                    | [Exclamation, _, Comment, Colon]
                    | [Equal, Exclamation, _, Comment]
            )
        })
    })
}

pub fn checked(source: &str, output: String) -> Result<String, &'static str> {
    if continues_into_a_blank_line(source) && statements(source) != statements(&output) {
        return Err(JOINED);
    }
    if comments_behind(&output, b"for", starts_a_loop) && statements(&output).is_none() {
        return Err(
            "a comment behind the opening bracket of a loop target, move it above the loop",
        );
    }
    if comments_behind(&output, b"await", |_| true) && statements(&output).is_none() {
        return Err("a comment between await and its value, move it above the statement");
    }
    let output = with_source_gaps(source, output);
    accepted(&output)?;
    Ok(output)
}

fn continues_into_a_blank_line(text: &str) -> bool {
    let text = text.as_bytes();
    memchr::memchr_iter(b'\\', text).any(|slash| continues_blank(text, slash))
}

fn continues_blank(text: &[u8], slash: usize) -> bool {
    let rest = text.get(slash + 1..).unwrap_or_default();
    let next = rest.strip_prefix(b"\r").unwrap_or(rest);
    let Some(next) = next.strip_prefix(b"\n") else {
        return false;
    };
    let line = next.split(|byte| *byte == b'\n').next();
    !next.is_empty() && line.is_some_and(|line| line.trim_ascii().is_empty())
}

struct Statements(usize);

impl<'a> Visitor<'a> for Statements {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        self.0 += 1;
        walk_stmt(self, statement);
    }
}

fn statements(text: &str) -> Option<usize> {
    let module = ruff_python_parser::parse_module(text).ok()?;
    let mut statements = Statements(0);
    statements.visit_body(&module.syntax().body);
    Some(statements.0)
}

fn is_switch(line: &str, state: &str) -> bool {
    line.trim_ascii_start()
        .strip_prefix('#')
        .and_then(|comment| comment.trim_ascii_start().strip_prefix("fmt:"))
        .is_some_and(|rest| rest.trim_ascii() == state)
}

fn comment_only_gaps(lines: &[&str]) -> Vec<Range<usize>> {
    let mut gaps = Vec::new();
    let mut gap = None;
    for (at, line) in lines.iter().enumerate() {
        if is_switch(line, "off") {
            gap = Some(at + 1);
        } else if is_switch(line, "on") {
            gaps.extend(gap.take().map(|start| start..at));
        } else if line.trim_ascii_start().starts_with('#') {
            gap = gap.map(|_| at + 1);
        } else if !line.trim_ascii().is_empty() {
            gap = None;
        }
    }
    gaps
}

fn with_source_gaps(source: &str, output: String) -> String {
    if !switches_off(&output) {
        return output;
    }
    let written: Vec<&str> = source.lines().collect();
    let mut printed: Vec<&str> = output.split_inclusive('\n').collect();
    let (before, after) = (comment_only_gaps(&written), comment_only_gaps(&printed));
    if before.len() != after.len() {
        return output;
    }
    let mut changed = false;
    for (before, after) in before.iter().zip(&after).rev() {
        if after.len() > before.len() {
            changed = true;
            drop(printed.drain(after.start + before.len()..after.end));
        }
    }
    if changed { printed.concat() } else { output }
}
