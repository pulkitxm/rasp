use std::ops::Range;

use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::{Visitor, walk_stmt, walk_type_param};
use ruff_python_ast::{Stmt, TypeParam};

pub fn accepted(source: &str) -> Result<(), &'static str> {
    let code = |line: &str| {
        line.split_once('#')
            .map(|(code, _)| code.trim_end().to_owned())
    };
    let stars = source
        .lines()
        .any(|line| code(line).is_some_and(|code| code.ends_with('*')));
    if stars && comments_a_starred_parameter(source) {
        return Err("a comment behind the star of a type parameter, move it above the definition");
    }
    let converts = source
        .lines()
        .zip(source.lines().skip(1))
        .any(|(line, next)| {
            code(line).is_some_and(|code| {
                ["!r", "!s", "!a"]
                    .iter()
                    .any(|mark| code.ends_with(mark) || next.trim_start().starts_with(mark))
            })
        });
    if converts && comments_a_conversion(source) {
        return Err(
            "a comment beside the conversion of an f-string field, move it out of the text",
        );
    }
    Ok(())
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
        kinds.windows(3).any(|kinds| {
            matches!(
                kinds,
                [TokenKind::Comment, TokenKind::Exclamation, _]
                    | [TokenKind::Exclamation, _, TokenKind::Comment]
            )
        })
    })
}

pub fn checked(source: &str, output: String) -> Result<String, &'static str> {
    if continues_into_a_blank_line(source) && statements(source) != statements(&output) {
        return Err(
            "a backslash above an empty line would join two statements, remove the backslash",
        );
    }
    if opens_a_target_with_a_comment(&output) && statements(&output).is_none() {
        return Err(
            "a comment behind the opening bracket of a loop target, move it above the loop",
        );
    }
    Ok(with_source_gaps(source, output))
}

fn opens_a_target_with_a_comment(code: &str) -> bool {
    code.lines().any(|line| {
        let line = line.trim_start();
        let line = line.strip_prefix("async ").unwrap_or(line);
        line.strip_prefix("for ")
            .is_some_and(|target| target.trim_start().starts_with('#'))
    })
}

fn continues_into_a_blank_line(text: &str) -> bool {
    text.lines()
        .zip(text.lines().skip(1))
        .any(|(line, next)| line.ends_with('\\') && next.trim().is_empty())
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
    line.trim_start()
        .strip_prefix('#')
        .and_then(|comment| comment.trim_start().strip_prefix("fmt:"))
        .is_some_and(|rest| rest.trim() == state)
}

fn comment_only_gaps(lines: &[&str]) -> Vec<Range<usize>> {
    let mut gaps = Vec::new();
    let mut gap = None;
    for (at, line) in lines.iter().enumerate() {
        if is_switch(line, "off") {
            gap = Some(at + 1);
        } else if is_switch(line, "on") {
            gaps.extend(gap.take().map(|start| start..at));
        } else if line.trim_start().starts_with('#') {
            gap = gap.map(|_| at + 1);
        } else if !line.trim().is_empty() {
            gap = None;
        }
    }
    gaps
}

fn with_source_gaps(source: &str, output: String) -> String {
    if !output.contains("fmt:") {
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
