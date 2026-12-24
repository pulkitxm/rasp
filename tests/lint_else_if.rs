#![cfg(feature = "js")]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use oxc_allocator::Allocator;
use oxc_ast::ast::{Expression, IfStatement, LogicalOperator, Statement};
use oxc_parser::Parser;
use oxc_span::{ContentEq as _, GetSpan as _, SourceType, Span};

type Position = (u64, u64, u64, u64);

struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(bound).unwrap()).unwrap()
    }

    fn condition(&mut self, depth: usize) -> String {
        const LEAVES: [&str; 14] = [
            "a",
            "a",
            "b",
            "b",
            "c",
            "c",
            "d",
            "!a",
            "a === 1",
            "a === 1.0",
            "f(b)",
            "a.b",
            "'x'",
            "1",
        ];
        if depth == 0 || self.below(3) == 0 {
            return LEAVES[self.below(LEAVES.len())].to_owned();
        }
        let (left, right) = (self.condition(depth - 1), self.condition(depth - 1));
        match self.below(5) {
            0 => format!("({left} && {right})"),
            1 => format!("({left} || {right})"),
            2 => format!("{left} && {right}"),
            3 => format!("{left} || {right}"),
            _ => format!("({left})"),
        }
    }

    fn chain(&mut self) -> String {
        let mut chain = format!("if ({}) {{}}", self.condition(3));
        for _ in 0..=self.below(6) {
            let depth = self.below(4);
            write!(chain, " else if ({}) {{}}", self.condition(depth)).unwrap();
        }
        chain
    }
}

fn split<'a, 'b>(
    test: &'a Expression<'b>,
    operator: LogicalOperator,
    parts: &mut Vec<&'a Expression<'b>>,
) {
    match test {
        Expression::LogicalExpression(test) if test.operator == operator => {
            split(&test.left, operator, parts);
            split(&test.right, operator, parts);
        }
        Expression::ParenthesizedExpression(test) => split(&test.expression, operator, parts),
        _ => parts.push(test),
    }
}

fn split_by<'a, 'b>(
    test: &'a Expression<'b>,
    operator: LogicalOperator,
) -> Vec<&'a Expression<'b>> {
    let mut parts = Vec::new();
    split(test, operator, &mut parts);
    parts
}

fn alternatives<'a, 'b>(test: &'a Expression<'b>) -> Vec<Vec<&'a Expression<'b>>> {
    split_by(test, LogicalOperator::Or)
        .into_iter()
        .map(|test| split_by(test, LogicalOperator::And))
        .collect()
}

fn is_equal(one: &Expression<'_>, other: &Expression<'_>) -> bool {
    match (one, other) {
        (Expression::LogicalExpression(one), Expression::LogicalExpression(other))
            if matches!(one.operator, LogicalOperator::And | LogicalOperator::Or)
                && one.operator == other.operator =>
        {
            (is_equal(&one.left, &other.left) && is_equal(&one.right, &other.right))
                || (is_equal(&one.left, &other.right) && is_equal(&one.right, &other.left))
        }
        _ => one.content_eq(other),
    }
}

fn is_subset(one: &[&Expression<'_>], other: &[&Expression<'_>]) -> bool {
    one.iter()
        .all(|one| other.iter().any(|other| is_equal(one, other)))
}

fn old_duplicate_of(earlier: &[&IfStatement<'_>], test: &Expression<'_>) -> Option<Span> {
    let mut conditions = vec![test];
    if let Expression::LogicalExpression(logical) = test
        && logical.operator == LogicalOperator::And
    {
        conditions.extend(split_by(test, LogicalOperator::And));
    }
    let mut left: Vec<_> = conditions.into_iter().map(alternatives).collect();
    earlier.iter().rev().find_map(|statement| {
        let known = alternatives(&statement.test);
        for alternatives in &mut left {
            alternatives.retain(|one| !known.iter().any(|known| is_subset(known, one)));
        }
        left.iter()
            .any(Vec::is_empty)
            .then(|| statement.test.span())
    })
}

fn old_findings(source: &str) -> BTreeSet<Position> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, SourceType::mjs()).parse();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let mut found = BTreeSet::new();
    for statement in &parsed.program.body {
        let Statement::IfStatement(statement) = statement else {
            continue;
        };
        let mut chain: Vec<&IfStatement<'_>> = vec![statement];
        while let Some(Statement::IfStatement(next)) =
            chain.last().and_then(|last| last.alternate.as_ref())
        {
            if let Some(span) = old_duplicate_of(&chain, &next.test) {
                _ = found.insert(position(source, span));
            }
            chain.push(next);
        }
    }
    found
}

fn position(source: &str, span: Span) -> Position {
    let place = |at: u32| {
        let before = source.get(..usize::try_from(at).unwrap()).unwrap();
        let line = before.matches('\n').count() + 1;
        let column = before.len() - before.rfind('\n').map_or(0, |end| end + 1) + 1;
        (u64::try_from(line).unwrap(), u64::try_from(column).unwrap())
    };
    let ((line, column), (end_line, end_column)) = (place(span.start), place(span.end));
    (line, column, end_line, end_column)
}

fn findings(root: &Path) -> Vec<(String, Position)> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["complete"], true, "{report}");
    let diagnostics = report["diagnostics"].as_array().unwrap();
    diagnostics
        .iter()
        .filter(|diagnostic| diagnostic["rule"] == "oxlint/eslint/no-dupe-else-if")
        .map(|diagnostic| {
            let number = |key: &str| diagnostic[key].as_u64().unwrap();
            let position = (
                number("line"),
                number("column"),
                number("end_line"),
                number("end_column"),
            );
            (diagnostic["path"].as_str().unwrap().to_owned(), position)
        })
        .collect()
}

#[test]
fn duplicate_conditions_are_found_like_the_old_rule_did() {
    const FILES: usize = 100;
    const CHAINS: usize = 100;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let sources: Vec<_> = (0..FILES)
        .map(|file| {
            let chains: Vec<_> = (0..CHAINS).map(|_| random.chain()).collect();
            (format!("{file}.js"), chains.join("\n") + "\n")
        })
        .collect();
    for (name, source) in &sources {
        std::fs::write(dir.path().join(name), source).unwrap();
    }
    let found = findings(dir.path());
    let mut duplicates = 0;
    for (name, source) in &sources {
        let new: BTreeSet<_> = found
            .iter()
            .filter(|(path, _)| path == name)
            .map(|(_, position)| *position)
            .collect();
        let old = old_findings(source);
        let differ: Vec<_> = new.symmetric_difference(&old).collect();
        let line = differ
            .first()
            .map(|(line, ..)| usize::try_from(*line).unwrap());
        let shown = line.and_then(|line| source.lines().nth(line - 1));
        assert!(differ.is_empty(), "{name}: {differ:?} {shown:?}");
        duplicates += old.len();
    }
    assert!(duplicates * 10 > CHAINS * FILES, "{duplicates}");
    assert!(duplicates < CHAINS * FILES * 3, "{duplicates}");
}
