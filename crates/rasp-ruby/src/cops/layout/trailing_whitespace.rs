use std::collections::HashMap;

use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::heredoc::indent_level;
use crate::dedent::{counts_blank_lines, joins_a_literal, reads_as_blank};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Dstr, Kind::Xstr],
    autocorrect: true,
    make: |cx| Box::new(TrailingWhitespace::new(cx)),
    ..CopDef::new("Layout/TrailingWhitespace")
};

struct Heredoc<'a> {
    node: Node<'a>,
    level: usize,
    counts_blank_lines: bool,
}

struct Literal<'a> {
    range: Range<'a>,
    interpolations: Vec<Range<'a>>,
}

struct TrailingWhitespace<'a> {
    heredocs: Vec<Heredoc<'a>>,
    literals: Vec<Literal<'a>>,
    heredoc_lines: HashMap<usize, usize>,
    literal_lines: HashMap<usize, Vec<usize>>,
}

const LITERALS: &[Kind] = &[
    Kind::Str,
    Kind::Dstr,
    Kind::Xstr,
    Kind::Regexp,
    Kind::Sym,
    Kind::Dsym,
];

impl<'a> TrailingWhitespace<'a> {
    fn new(cx: &Cx<'a>) -> Self {
        let mut found = Self {
            heredocs: Vec::new(),
            literals: Vec::new(),
            heredoc_lines: HashMap::new(),
            literal_lines: HashMap::new(),
        };
        for node in cx.root.into_iter().flat_map(Node::each_node) {
            if node.is_any(LITERALS) && node.loc(LocKey::Begin).is_some() && node.is_multiline() {
                found.add_literal(node);
            }
            if node.is_any_str()
                && let Some(body) = node.loc(LocKey::HeredocBody)
            {
                for line in body.first_line()..body.last_line() {
                    let index = found.heredocs.len();
                    found.heredoc_lines.entry(line).or_insert(index);
                }
                let level = indent_level(body.source());
                found.heredocs.push(Heredoc {
                    node,
                    level,
                    counts_blank_lines: node.source().starts_with("<<~")
                        && counts_blank_lines(node),
                });
            }
        }
        found
    }

    fn add_literal(&mut self, node: Node<'a>) {
        let range = node.range();
        for line in range.first_line()..=range.last_line() {
            let index = self.literals.len();
            self.literal_lines.entry(line).or_default().push(index);
        }
        let interpolations = node.child_nodes().filter(|part| part.is(Kind::Begin));
        self.literals.push(Literal {
            range,
            interpolations: interpolations.map(Node::range).collect(),
        });
    }

    fn is_text(&self, line: usize, range: Range<'_>) -> bool {
        let around = self.literal_lines.get(&line).into_iter().flatten();
        around
            .map(|&index| &self.literals[index])
            .filter(|literal| literal.range.contains(range))
            .min_by_key(|literal| literal.range.size())
            .is_some_and(|literal| {
                let parts = &literal.interpolations;
                let next = parts.partition_point(|part| part.begin_pos() <= range.begin_pos());
                !parts[..next]
                    .last()
                    .is_some_and(|part| part.contains(range))
            })
    }
}

fn is_blank(c: char) -> bool {
    c == '\t'
        || (c.is_whitespace() && !matches!(c, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}'))
}

impl<'a> Cop<'a> for TrailingWhitespace<'a> {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for (number, line) in cx.lines() {
            let kept = line.trim_end_matches(is_blank);
            if kept.len() == line.len() {
                continue;
            }
            let heredoc = self
                .heredoc_lines
                .get(&number)
                .map(|&index| &self.heredocs[index]);
            if heredoc.is_some() && cx.config.truthy("AllowInHeredoc") {
                continue;
            }
            let start = cx.src.line_start(number);
            let range = cx.range(start + kept.char_len(), start + line.char_len());
            let is_text = self.is_text(number, range);
            cx.add(range, "Trailing whitespace detected.", |fix| {
                if is_text {
                    return;
                }
                let Some(&Heredoc {
                    node,
                    level,
                    counts_blank_lines,
                }) = heredoc
                else {
                    fix.remove(range);
                    return;
                };
                let around = with_surrounding_space(range, Space::BOTH).source();
                let whole_line = around.starts_with('\n') && around.ends_with('\n');
                let is_read_anew =
                    counts_blank_lines && reads_as_blank(kept) || joins_a_literal(node);
                if cx.keeps_code() && is_read_anew {
                    return;
                }
                if whole_line && range.size() <= level {
                    if node.source().starts_with("<<~") {
                        fix.remove(range);
                    }
                } else if !node.source().ends_with('\'') {
                    let begin = range.begin_pos() + if whole_line { level } else { 0 };
                    fix.wrap(cx.range(begin, range.end_pos()), "#{'", "'}");
                }
            });
        }
    }
}
