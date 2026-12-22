use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use crate::ast::{LocKey, Node};
use crate::cop::Cx;
use crate::kind::Kind;
use crate::source::{Range, RubyStr, is_space};
use crate::tokens::Token;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EqualsAlignment {
    Aligned,
    Unaligned,
    Alone,
}

#[derive(Clone, Copy, Debug)]
pub enum Direction {
    Preceding,
    Subsequent,
}

#[derive(Debug)]
struct Assignments {
    tokens: Vec<Token>,
    lines: HashSet<usize>,
    interrupting_lines: HashSet<usize>,
}

#[derive(Debug, Default)]
pub struct AdjacentAlignment {
    comment_lines: OnceCell<HashSet<usize>>,
    boundary_lines: OnceCell<HashSet<usize>>,
    assignments: OnceCell<Assignments>,
}

#[must_use]
pub fn is_assignment_or_comparison(token: &Token) -> bool {
    matches!(
        token.kind,
        "tEQL" | "tEQ" | "tEQQ" | "tNEQ" | "tLEQ" | "tGEQ" | "tOP_ASGN" | "tLSHFT"
    )
}

fn has_text_at(line: &str, column: usize, text: &str) -> bool {
    let mut chars = line.chars();
    (column == 0 || chars.nth(column - 1).is_some()) && chars.as_str().starts_with(text)
}

fn is_word_start(line: &str, column: usize) -> bool {
    let mut chars = line.chars().skip(column.saturating_sub(1));
    column > 0 && chars.next().is_some_and(is_space) && chars.next().is_some_and(|c| !is_space(c))
}

fn is_equals_aligned(cx: &Cx<'_>, range: Range<'_>, line: usize) -> bool {
    let tokens = cx.tokens_within(cx.src.line_range(line));
    let Some(token) = tokens.iter().find(|t| is_assignment_or_comparison(t)) else {
        return false;
    };
    let text = range.source();
    (text.ends_with('=') || (text == "<<" && token.is_equal_sign()))
        && range.last_column() == token.range(cx.src).last_column()
}

fn lines_from(cx: &Cx<'_>, line: usize, direction: Direction) -> Box<dyn Iterator<Item = usize>> {
    match direction {
        Direction::Preceding => Box::new((1..=line).rev()),
        Direction::Subsequent => Box::new(line..=cx.line_count()),
    }
}

fn relevant_lines(
    cx: &Cx<'_>,
    original: usize,
    direction: Direction,
    boundaries: &HashSet<usize>,
    accept: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let indent = cx.line_indentation(original);
    let mut was_at_level = true;
    let mut found = Vec::new();
    for number in lines_from(cx, original, direction) {
        let current = cx.line_indentation(number);
        let is_blank = cx.line(number).lstrip().is_empty();
        if (number != original && boundaries.contains(&number))
            || (current < indent && !is_blank)
            || (was_at_level && is_blank)
        {
            break;
        }
        if current == indent && accept(number) {
            found.push(number);
        }
        if !is_blank {
            was_at_level = current == indent;
        }
    }
    found
}

fn defined_equals(node: Node<'_>) -> Option<usize> {
    let range = match node.kind() {
        Kind::Def => node.loc(LocKey::Assignment),
        Kind::Optarg => node.loc_operator(),
        _ => None,
    };
    range.map(Range::begin_pos)
}

fn assignments(cx: &Cx<'_>) -> Assignments {
    let mut first_operators = HashMap::new();
    for token in cx
        .lexed_tokens()
        .iter()
        .filter(|t| is_assignment_or_comparison(t))
    {
        first_operators
            .entry(cx.token_line(token))
            .or_insert(*token);
    }
    let ignored: HashSet<_> = cx
        .root
        .into_iter()
        .flat_map(Node::each_node)
        .filter_map(defined_equals)
        .collect();
    let mut seen = HashSet::new();
    let tokens: Vec<_> = cx
        .lexed_tokens()
        .iter()
        .filter(|t| t.is_equal_sign() && !ignored.contains(&(t.begin as usize)))
        .filter(|t| seen.insert(cx.token_line(t)))
        .filter(|t| first_operators.get(&cx.token_line(t)) == Some(*t))
        .copied()
        .collect();
    let lines: HashSet<_> = tokens.iter().map(|t| cx.token_line(t)).collect();
    let operator_lines = first_operators.into_keys();
    Assignments {
        tokens,
        interrupting_lines: operator_lines
            .filter(|line| !lines.contains(line))
            .collect(),
        lines,
    }
}

impl AdjacentAlignment {
    pub fn comment_lines(&self, cx: &Cx<'_>) -> &HashSet<usize> {
        self.comment_lines.get_or_init(|| {
            let own_line = cx.comments.iter().filter(|c| c.range.begins_its_line());
            own_line.map(|c| c.line()).collect()
        })
    }

    pub fn boundary_lines(&self, cx: &Cx<'_>) -> &HashSet<usize> {
        self.boundary_lines.get_or_init(|| {
            let nodes = cx.root.into_iter().flat_map(Node::each_node);
            nodes
                .filter(|node| node.is_any_def())
                .flat_map(|node| [node.first_line(), node.last_line()])
                .collect()
        })
    }

    fn assignments(&self, cx: &Cx<'_>) -> &Assignments {
        self.assignments.get_or_init(|| assignments(cx))
    }

    pub fn is_assignment(&self, cx: &Cx<'_>, token: &Token) -> bool {
        token.is_equal_sign() && self.assignments(cx).tokens.contains(token)
    }

    fn is_line_aligned(
        &self,
        cx: &Cx<'_>,
        lines: impl Iterator<Item = usize>,
        indent: Option<usize>,
        accept: impl Fn(&str, usize) -> bool,
    ) -> bool {
        for number in lines {
            let line = cx.line(number);
            if self.comment_lines(cx).contains(&number) || line.is_blank() {
                continue;
            }
            if let Some(indent) = indent {
                let current = line.indentation();
                if current < indent {
                    return false;
                }
                if current > indent {
                    continue;
                }
            }
            return accept(line, number);
        }
        false
    }

    fn is_aligned(
        &self,
        cx: &Cx<'_>,
        range: Range<'_>,
        accept: impl Fn(&str, usize) -> bool,
    ) -> bool {
        let line = range.line();
        [None, Some(cx.line_indentation(line))]
            .into_iter()
            .any(|indent| {
                self.is_line_aligned(cx, (1..line).rev(), indent, &accept)
                    || self.is_line_aligned(cx, line + 1..=cx.line_count(), indent, &accept)
            })
    }

    pub fn is_aligned_with_something(&self, cx: &Cx<'_>, range: Range<'_>) -> bool {
        let (column, text) = (range.column(), range.source());
        self.is_aligned(cx, range, |line, number| {
            is_word_start(line, column)
                || has_text_at(line, column, text)
                || is_equals_aligned(cx, range, number)
        })
    }

    pub fn is_aligned_with_operator(&self, cx: &Cx<'_>, range: Range<'_>) -> bool {
        let (column, text) = (range.column(), range.source());
        self.is_aligned(cx, range, |line, number| {
            has_text_at(line, column, text) || is_equals_aligned(cx, range, number)
        })
    }

    fn assignment_lines(&self, cx: &Cx<'_>, line: usize, direction: Direction) -> Vec<usize> {
        let assignments = self.assignments(cx);
        relevant_lines(
            cx,
            line,
            direction,
            &assignments.interrupting_lines,
            |line| assignments.lines.contains(&line),
        )
    }

    pub fn equals_alignment(
        &self,
        cx: &Cx<'_>,
        operator: Range<'_>,
        direction: Direction,
    ) -> EqualsAlignment {
        match self.assignment_lines(cx, operator.line(), direction).get(1) {
            None => EqualsAlignment::Alone,
            Some(&line) if is_equals_aligned(cx, operator, line) => EqualsAlignment::Aligned,
            Some(_) => EqualsAlignment::Unaligned,
        }
    }

    pub fn assignment_group(&self, cx: &Cx<'_>, line: usize) -> Vec<Token> {
        let mut lines = self.assignment_lines(cx, line, Direction::Preceding);
        lines.extend(self.assignment_lines(cx, line, Direction::Subsequent));
        let tokens = self.assignments(cx).tokens.iter();
        tokens
            .filter(|t| lines.contains(&cx.token_line(t)))
            .copied()
            .collect()
    }

    pub fn code_group(&self, cx: &Cx<'_>, line: usize) -> Vec<usize> {
        let mut lines: Vec<_> = [Direction::Preceding, Direction::Subsequent]
            .into_iter()
            .flat_map(|direction| {
                relevant_lines(cx, line, direction, self.boundary_lines(cx), |line| {
                    !self.comment_lines(cx).contains(&line)
                })
            })
            .collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }
}
