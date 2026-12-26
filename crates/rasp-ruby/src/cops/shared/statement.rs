use std::collections::BTreeSet;

use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::meaning::fingerprint;
use crate::outline::Statement;
use crate::parse::{Parsed, parse};
use crate::rewriter::Corrector;
use crate::source::Source;
use crate::variables::RESERVED_WORDS;

#[derive(Debug)]
pub struct Surroundings<'a> {
    statement: Statement<'a>,
    words: BTreeSet<&'a str>,
    before: String,
    after: &'static str,
}

#[derive(Debug)]
pub enum Corrected<'t> {
    Statements(Vec<Node<'t>>),
    Invalid,
    Unknown,
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_ascii() && !c.is_ascii_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
}

fn is_implicit_parameter(name: &str) -> bool {
    name == "it" || matches!(name.as_bytes(), [b'_', b'1'..=b'9'])
}

fn reads_implicit_parameter(node: Node<'_>) -> bool {
    node.each_node().any(|child| {
        child.is(Kind::Send)
            && child.receiver().is_none()
            && !child.has_arguments()
            && is_implicit_parameter(child.method_name())
    })
}

fn is_apart(cx: &Cx<'_>, statement: Statement<'_>) -> bool {
    let (begin, end) = (statement.range.begin_pos(), statement.range.end_pos());
    let is_apart_from = |c: Option<char>, others: &[char]| {
        c.is_none_or(|c| c.is_ascii_whitespace() || c == ';' || others.contains(&c))
    };
    is_apart_from(cx.src.char_before(begin), &['{', '|'])
        && is_apart_from(cx.src.slice(end, end + 1).chars().next(), &['}'])
}

impl<'a> Surroundings<'a> {
    #[must_use]
    pub fn new(cx: &Cx<'a>, statement: Statement<'a>) -> Option<Self> {
        if !is_apart(cx, statement) || reads_implicit_parameter(statement.node) {
            return None;
        }
        let words: BTreeSet<_> = words(statement.range.source()).collect();
        let mut before = if statement.is_in_method {
            "def a\n"
        } else {
            ""
        }
        .to_owned();
        for name in &words {
            if !RESERVED_WORDS.contains(name) && cx.outline().is_visible(name, statement) {
                before.push_str(name);
                before.push_str(" = ");
            }
        }
        before.push_str("nil\n");
        let after = if statement.is_in_method {
            "\nnil\nend\n"
        } else {
            "\nnil\n"
        };
        Some(Self {
            statement,
            words,
            before,
            after,
        })
    }

    #[must_use]
    pub fn covers(&self, cx: &Cx<'a>, text: &str) -> bool {
        let is_continued = text.trim_end().ends_with('\\');
        let ends_program = text.lines().any(|line| line == "__END__");
        !is_continued
            && !ends_program
            && words(text).all(|word| {
                self.words.contains(word) || !cx.outline().is_visible(word, self.statement)
            })
    }

    #[must_use]
    pub fn corrected<'t>(&self, text: &str, parsed: &'t Parsed<'t>) -> Corrected<'t> {
        if !parsed.is_valid() {
            return if words(text).any(is_implicit_parameter) {
                Corrected::Unknown
            } else {
                Corrected::Invalid
            };
        }
        match self.statements(parsed) {
            Some(statements)
                if !statements
                    .iter()
                    .any(|node| reads_implicit_parameter(*node)) =>
            {
                Corrected::Statements(statements)
            }
            _ => Corrected::Unknown,
        }
    }

    #[must_use]
    pub fn source(&self, cx: &Cx<'_>, text: &str) -> Source {
        cx.src
            .read_alike(format!("{}{text}{}", self.before, self.after))
    }

    #[must_use]
    pub fn statements<'t>(&self, parsed: &'t Parsed<'t>) -> Option<Vec<Node<'t>>> {
        let root = parsed.tree.root().filter(|_| parsed.is_valid())?;
        let sequence = if self.statement.is_in_method {
            root.body().filter(|_| root.is(Kind::Def))?
        } else {
            root
        };
        let children: Vec<_> = sequence.child_nodes().collect();
        match children[..] {
            [first, ref inside @ .., last]
                if sequence.is(Kind::Begin)
                    && first.is_any(&[Kind::Nil, Kind::Lvasgn])
                    && last.is(Kind::Nil) =>
            {
                Some(inside.to_vec())
            }
            _ => None,
        }
    }
}

#[must_use]
pub fn check_alone<'a>(
    cx: &Cx<'a>,
    corrector: &Corrector<'a>,
    is_kept: impl FnOnce(Node<'_>, Node<'a>, &dyn Fn(usize) -> usize) -> bool,
) -> Option<bool> {
    let statement = changed_statement(cx, corrector)?;
    let around = Surroundings::new(cx, statement)?;
    let text = corrector.process_within(statement.range);
    if !around.covers(cx, &text) {
        return None;
    }
    let original = around.source(cx, statement.range.source());
    let original = parse(&original, cx.ruby);
    let [original] = around.statements(&original)?[..] else {
        return None;
    };
    if fingerprint(Some(original)) != fingerprint(Some(statement.node)) {
        return None;
    }
    let corrected = around.source(cx, &text);
    let corrected = parse(&corrected, cx.ruby);
    let corrected = match around.corrected(&text, &corrected) {
        Corrected::Statements(statements) => statements,
        Corrected::Invalid => return Some(false),
        Corrected::Unknown => return None,
    };
    let start = around.before.chars().count();
    let moved = |at: usize| (at + start).saturating_sub(statement.range.begin_pos());
    let [corrected] = corrected[..] else {
        return None;
    };
    Some(is_kept(corrected, statement.node, &moved))
}

#[must_use]
pub fn changed_statement<'a>(cx: &Cx<'a>, corrector: &Corrector<'a>) -> Option<Statement<'a>> {
    let edits = corrector.edits();
    let begin = edits.iter().map(|edit| edit.0).min()?;
    let end = edits.iter().map(|edit| edit.1).max()?;
    cx.outline().statement_around(begin, end)
}
