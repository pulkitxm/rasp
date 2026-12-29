use std::ops::Range;

use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt, walk_type_param};
use ruff_python_ast::{Expr, Stmt, TypeParam};
use ruff_text_size::Ranged;

const JOINED: &str =
    "a backslash above an empty line would join two statements, remove the backslash";

pub fn parses(code: &str) -> bool {
    ruff_python_parser::parse_module(code).is_ok()
}

pub fn accepted(source: &str) -> Result<(), &'static str> {
    accepts(source, &Commented::find(source))
}

fn accepts(source: &str, commented: &Commented) -> Result<(), &'static str> {
    if commented.star && comments_a_starred_parameter(source) {
        return Err("a comment behind the star of a type parameter, move it above the definition");
    }
    if commented.conversion && comments_a_conversion(source) {
        return Err(
            "a comment beside a conversion with `=` or a format in an f-string field, move it out of the text",
        );
    }
    if continues_into_a_blank_line(source)
        && switches_off(source)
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

#[derive(Default)]
struct Commented {
    star: bool,
    conversion: bool,
    waits: bool,
    switched: bool,
}

impl Commented {
    fn find(code: &str) -> Self {
        let code = code.as_bytes();
        let mut found = Self::default();
        let mut line_end = 0;
        for at in memchr::memchr_iter(b'#', code) {
            let comment = code.get(at + 1..).unwrap_or_default();
            found.switched |= comment.trim_ascii_start().starts_with(b"fmt:");
            if at >= line_end {
                let rest = code.get(at..).unwrap_or_default();
                line_end = at + memchr::memchr(b'\n', rest).unwrap_or(rest.len());
                let below = code.get(line_end..).unwrap_or_default();
                found.conversion |= below.trim_ascii_start().starts_with(b"!");
            }
            match without_line_ends(code.get(..at).unwrap_or_default()) {
                [before @ .., b'*'] => {
                    let before = before.strip_suffix(b"*").unwrap_or(before);
                    found.star |= follows_an_opener(before) || starts_a_line(before);
                }
                [.., b'!', b'r' | b's' | b'a'] => found.conversion = true,
                [.., b'a', b'w', b'a', b'i', b't'] | [.., b'y', b'i', b'e', b'l', b'd'] => {
                    found.waits = true;
                }
                _ => {}
            }
        }
        found
    }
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
    matches!(before.trim_ascii_end().last(), Some(b'[' | b','))
}

fn starts_a_line(before: &[u8]) -> bool {
    let blanks = before
        .iter()
        .rev()
        .find(|byte| !matches!(byte, b' ' | b'\t'));
    matches!(blanks, Some(b'\n' | b'\r'))
}

fn switches_off(code: &str) -> bool {
    memchr::memmem::find_iter(code.as_bytes(), b"fmt:").any(|at| {
        let rest = code.get(at + 4..).unwrap_or_default();
        rest.trim_start().starts_with("off")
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
        let mut kinds: Vec<TokenKind> = module
            .tokens()
            .iter()
            .map(|token| token.kind())
            .filter(|kind| *kind != TokenKind::NonLogicalNewline)
            .collect();
        kinds.dedup_by(|next, kind| *next == TokenKind::Comment && next == kind);
        let between = kinds.windows(5).any(|kinds| {
            use TokenKind::{Comment, Equal, Exclamation};
            matches!(kinds, [Equal, Comment, Exclamation, _, Comment])
        });
        between
            || kinds.windows(4).any(|kinds| {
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
    if output == source {
        return Ok(output);
    }
    if continues_into_a_blank_line(source) && statements(source) != statements(&output) {
        return Err(JOINED);
    }
    if opens_a_with_twice(source) && !keeps_contexts(source, &output) {
        return Err(
            "the brackets behind `with` would switch between one tuple and several context managers, remove the outer ones or name the tuple above",
        );
    }
    let commented = Commented::find(&output);
    if commented.waits && statements(source) != statements(&output) {
        return Err("a comment between await or yield and its value, move it above the statement");
    }
    let output = if commented.switched {
        with_source_gaps(source, output)
    } else {
        output
    };
    accepts(&output, &commented)?;
    Ok(output)
}

fn opens_a_with_twice(source: &str) -> bool {
    let code = source.as_bytes();
    let is_in_name = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
    memchr::memmem::find_iter(code, b"with").any(|at| {
        if at
            .checked_sub(1)
            .and_then(|before| code.get(before))
            .is_some_and(is_in_name)
        {
            return false;
        }
        let behind = |code: &[u8], sign: u8| {
            let blanks = |byte: &u8| byte.is_ascii_whitespace() || *byte == b'\\';
            let start = code.iter().position(|byte| !blanks(byte))?;
            (code.get(start) == Some(&sign)).then_some(start + 1)
        };
        let rest = code.get(at + 4..).unwrap_or_default();
        behind(rest, b'(')
            .and_then(|start| rest.get(start..))
            .is_some_and(|rest| behind(rest, b'(').is_some() || behind(rest, b'#').is_some())
    })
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

struct Tuples(usize);

impl<'a> Visitor<'a> for Tuples {
    fn visit_expr(&mut self, expression: &'a Expr) {
        self.0 += usize::from(expression.is_tuple_expr());
        walk_expr(self, expression);
    }
}

#[derive(Default)]
struct Contexts(Vec<Vec<Vec<usize>>>);

impl<'a> Visitor<'a> for Contexts {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        if let Stmt::With(with) = statement {
            let tuples_in = |value: &Expr| {
                let mut tuples = Tuples(0);
                tuples.visit_expr(value);
                tuples.0
            };
            let values = with.items.iter().map(|item| tuples_in(&item.context_expr));
            let mut readings = vec![values.collect()];
            let mut only = match with.items.as_slice() {
                [item] if item.optional_vars.is_none() => Some(&item.context_expr),
                _ => None,
            };
            while let Some(Expr::Tuple(tuple)) = only {
                readings.push(tuple.elts.iter().map(tuples_in).collect());
                only = match tuple.elts.as_slice() {
                    [value] => Some(value),
                    _ => None,
                };
            }
            self.0.push(readings);
        }
        walk_stmt(self, statement);
    }
}

fn keeps_contexts(source: &str, output: &str) -> bool {
    let contexts = |text: &str| {
        let module = ruff_python_parser::parse_module(text).ok()?;
        let mut contexts = Contexts::default();
        contexts.visit_body(&module.syntax().body);
        Some(contexts.0)
    };
    let (Some(before), Some(after)) = (contexts(source), contexts(output)) else {
        return false;
    };
    let mut pairs = before.iter().zip(&after);
    before.len() == after.len()
        && pairs.all(|(readings, now)| now.first().is_some_and(|now| readings.contains(now)))
}

pub(crate) fn ends_in_a_gap(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    let is_code = |line: &&str| {
        let line = line.trim_ascii();
        !line.is_empty() && !line.starts_with('#')
    };
    comment_only_gaps(&lines)
        .last()
        .and_then(|gap| lines.get(gap.end..))
        .is_some_and(|rest| !rest.iter().any(is_code))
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

pub(crate) fn with_source_gaps(source: &str, output: String) -> String {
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
