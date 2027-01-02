use std::cell::OnceCell;

use rustc_hash::FxHashMap;

use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::heredoc::{
    counts_blank_lines, indent_level, joins_a_literal, reads_as_blank,
};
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
    counts_blank_lines: OnceCell<bool>,
}

struct Literal<'a> {
    range: Range<'a>,
    interpolations: Vec<Range<'a>>,
}

struct TrailingWhitespace<'a> {
    heredocs: Vec<Heredoc<'a>>,
    literals: Vec<Literal<'a>>,
    heredoc_lines: FxHashMap<usize, usize>,
    literal_lines: FxHashMap<usize, Vec<usize>>,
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
            heredoc_lines: FxHashMap::default(),
            literal_lines: FxHashMap::default(),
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
                    let outermost = found.heredoc_lines.entry(line).or_insert(index);
                    if cx.keeps_code() {
                        *outermost = index;
                    }
                }
                let level = indent_level(body.source());
                found.heredocs.push(Heredoc {
                    node,
                    level,
                    counts_blank_lines: OnceCell::new(),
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
                let Some(heredoc) = heredoc else {
                    fix.remove(range);
                    return;
                };
                let &Heredoc { node, level, .. } = heredoc;
                let around = with_surrounding_space(range, Space::BOTH).source();
                let whole_line = around.starts_with('\n') && around.ends_with('\n');
                let is_squiggly = node.source().starts_with("<<~");
                let counts_blank_lines = || {
                    *heredoc
                        .counts_blank_lines
                        .get_or_init(|| counts_blank_lines(node))
                };
                let is_read_anew = || {
                    joins_a_literal(node)
                        || is_squiggly && reads_as_blank(kept) && counts_blank_lines()
                };
                if cx.keeps_code() && is_read_anew() {
                    return;
                }
                if whole_line && range.size() <= level {
                    if is_squiggly {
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
