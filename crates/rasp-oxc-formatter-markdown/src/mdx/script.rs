use oxc_allocator::Allocator;
use oxc_ast::ast::{Expression, ObjectPropertyKind, Program, Statement};
use oxc_parser::Source;
use oxc_span::{GetSpan, SourceType};
use oxc_syntax::identifier::{is_identifier_part, is_identifier_start};

use super::chars::{at, find, is_blank, line_end, skip_byte, skip_whitespace, whitespace_len};

const ATTEMPTS: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Module,
    Expression,
    AttributeValue,
    Spread,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    Whole,
    Unfinished,
    Broken,
}

impl Script {
    pub fn reads(self, code: &str) -> bool {
        self.read(code) == Reading::Whole
    }

    pub fn read(self, code: &str) -> Reading {
        match self {
            Self::Module => program(["", code, ""], |program| {
                program.directives.is_empty()
                    && program.body.iter().all(Statement::is_module_declaration)
            }),
            Self::Expression => match expression(code) {
                Reading::Whole => Reading::Whole,
                _ if program(["", code, ""], holds_no_code) == Reading::Whole => Reading::Whole,
                reading => reading,
            },
            Self::AttributeValue => expression(code),
            Self::Spread => program(["({", code, "\n})"], |program| {
                let [Statement::ExpressionStatement(statement)] = program.body.as_slice() else {
                    return false;
                };
                matches!(statement.expression.without_parentheses(), Expression::ObjectExpression(object)
                    if matches!(object.properties.as_slice(), [ObjectPropertyKind::SpreadProperty(_)]))
            }),
        }
    }
}

fn holds_no_code(program: &Program<'_>) -> bool {
    program.is_empty()
}

fn program(parts: [&str; 3], accepts: impl FnOnce(&Program<'_>) -> bool) -> Reading {
    let source = parts.concat();
    let end = parts[0].len() + parts[1].trim_end().len();
    let allocator = Allocator::default();
    let parsed = Source::from_str(&source, SourceType::jsx(), &allocator).parse();
    let reaches_end = || {
        let mut labels = parsed.diagnostics.iter().flat_map(|error| &error.labels).peekable();
        labels.peek().is_none()
            || labels.any(|label| (label.offset() + label.len()) as usize >= end)
    };
    if parsed.diagnostics.is_empty() && accepts(&parsed.program) {
        Reading::Whole
    } else if parsed.fatal_error && !reaches_end() {
        Reading::Broken
    } else {
        Reading::Unfinished
    }
}

fn expression(code: &str) -> Reading {
    program(["(", code, "\n)"], |program| {
        matches!(program.body.as_slice(), [Statement::ExpressionStatement(statement)]
            if matches!(statement.expression, Expression::ParenthesizedExpression(_))
                && statement.expression.span().size() as usize == code.len() + 3)
    })
}

pub fn expression_end(value: &str, open: usize, script: Script) -> Option<usize> {
    let start = open + 1;
    let rest = value.as_bytes().get(start..)?;
    [true, false].into_iter().find_map(|balanced| {
        let mut depth = 0usize;
        memchr::memchr2_iter(b'{', b'}', rest)
            .filter(|&at| {
                if rest[at] == b'{' {
                    depth += 1;
                    return false;
                }
                let closes = depth == 0;
                depth = depth.saturating_sub(1);
                closes == balanced
            })
            .take(ATTEMPTS)
            .find(|&at| script.reads(&value[start..start + at]))
            .map(|at| start + at + 1)
    })
}

fn count_brackets(open: &mut [i32; 4], code: &[u8]) {
    for byte in code {
        match byte {
            b'{' => open[0] += 1,
            b'}' => open[0] -= 1,
            b'(' => open[1] += 1,
            b')' => open[1] -= 1,
            b'[' => open[2] += 1,
            b']' => open[2] -= 1,
            b'`' => open[3] ^= 1,
            _ => {}
        }
    }
}

pub fn is_balanced(code: &str) -> bool {
    let mut open = [0; 4];
    count_brackets(&mut open, code.as_bytes());
    open == [0; 4]
}

pub fn module_end(value: &str) -> Option<usize> {
    let mut open = [0i32; 4];
    let mut from = 0;
    let mut other = Vec::new();
    let mut attempts = 0;
    while from <= value.len() {
        let end = blank_from(value, from);
        count_brackets(&mut open, &value.as_bytes()[from..end]);
        if open != [0; 4] {
            if other.len() < ATTEMPTS {
                other.push(end);
            }
        } else if attempts < ATTEMPTS {
            attempts += 1;
            if Script::Module.reads(&value[..end]) {
                return Some(end);
            }
        }
        from = end + 1;
    }
    other.into_iter().find(|&end| Script::Module.reads(&value[..end]))
}

fn blank_from(value: &str, from: usize) -> usize {
    let mut end = line_end(value, from);
    while end < value.len() {
        let next = line_end(value, end + 1);
        if is_blank(&value[end + 1..next]) {
            break;
        }
        end = next;
    }
    end
}

fn name_end(value: &str, start: usize) -> Option<usize> {
    let name = value.get(start..)?;
    if !name.starts_with(is_identifier_start) {
        return None;
    }
    let len = name
        .find(|c: char| !is_identifier_part(c) && !matches!(c, '-' | '.' | ':'))
        .unwrap_or(name.len());
    Some(start + len)
}

pub fn tag_end(value: &str, open: usize) -> Option<usize> {
    if at(value, open) != b'<' || whitespace_len(value, open + 1) > 0 {
        return None;
    }
    let closing = at(value, open + 1) == b'/';
    let start = if closing { skip_whitespace(value, open + 2) } else { open + 1 };
    if at(value, start) == b'>' {
        return Some(start + 1);
    }
    let mut index = name_end(value, start)?;
    loop {
        index = skip_whitespace(value, index);
        match at(value, index) {
            b'>' => return Some(index + 1),
            _ if closing => return None,
            b'/' => {
                let end = skip_whitespace(value, index + 1);
                return (at(value, end) == b'>').then_some(end + 1);
            }
            b'{' => index = expression_end(value, index, Script::Spread)?,
            _ => {
                index = name_end(value, index)?;
                let equals = skip_whitespace(value, index);
                if at(value, equals) == b'=' {
                    let start = skip_whitespace(value, equals + 1);
                    index = match at(value, start) {
                        quote @ (b'"' | b'\'') => find(value, start + 1, quote)? + 1,
                        b'{' => expression_end(value, start, Script::AttributeValue)?,
                        _ => return None,
                    };
                }
            }
        }
    }
}

pub fn markup_across(value: &str, scanned: &mut usize, limit: usize) -> Option<usize> {
    while *scanned < limit {
        let index = *scanned;
        let end = match at(value, index) {
            b'{' => expression_end(value, index, Script::Expression),
            b'<' => tag_end(value, index),
            b'`' => {
                let after = skip_byte(value, index, b'`');
                Some(code_span_end(value, after, after - index, limit).unwrap_or(after))
            }
            b'\\' => Some(index + 2),
            _ => None,
        };
        *scanned = end.unwrap_or(index + 1);
        if *scanned > limit && matches!(at(value, index), b'{' | b'<') {
            return Some(*scanned);
        }
    }
    None
}

fn code_span_end(value: &str, mut index: usize, count: usize, limit: usize) -> Option<usize> {
    loop {
        let start = find(value, index, b'`').filter(|&start| start < limit)?;
        index = skip_byte(value, start, b'`');
        if index - start == count {
            return Some(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Reading, Script};

    #[test]
    fn code_is_broken_only_where_more_of_it_cannot_help() {
        for (code, reading) in [
            ("a", Reading::Whole),
            ("/* a */", Reading::Whole),
            ("", Reading::Whole),
            ("a({b: 1", Reading::Unfinished),
            ("`a ${b", Reading::Unfinished),
            ("\"a", Reading::Unfinished),
            ("/* a", Reading::Unfinished),
            ("/[", Reading::Unfinished),
            ("<a>b", Reading::Unfinished),
            ("a,", Reading::Unfinished),
            ("% a %", Reading::Broken),
            ("a b c", Reading::Broken),
            ("\"a\nb", Reading::Broken),
        ] {
            assert!(Script::Expression.read(code) == reading, "{code}");
        }
        assert!(Script::Spread.read("...{a: 1") == Reading::Unfinished);
        assert!(Script::Spread.read("...a b c") == Reading::Broken);
        assert!(Script::AttributeValue.read("a => {b") == Reading::Unfinished);
    }
}
