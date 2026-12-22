use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::heredoc::indent_level;
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Dstr, Kind::Xstr],
    autocorrect: true,
    make: |cx| {
        Box::new(TrailingWhitespace {
            heredocs: heredocs(cx),
            literals: literals(cx),
        })
    },
    ..CopDef::new("Layout/TrailingWhitespace")
};

struct TrailingWhitespace<'a> {
    heredocs: Vec<(Node<'a>, Range<'a>)>,
    literals: Vec<Node<'a>>,
}

fn literals<'a>(cx: &Cx<'a>) -> Vec<Node<'a>> {
    let nodes = cx.root.into_iter().flat_map(Node::each_node);
    nodes
        .filter(|node| {
            node.is_any(&[
                Kind::Str,
                Kind::Dstr,
                Kind::Xstr,
                Kind::Regexp,
                Kind::Sym,
                Kind::Dsym,
            ]) && node.loc(LocKey::Begin).is_some()
                && node.range().first_line() < node.range().last_line()
        })
        .collect()
}

impl TrailingWhitespace<'_> {
    fn is_text(&self, range: Range<'_>) -> bool {
        let around = self
            .literals
            .iter()
            .filter(|node| node.range().contains(range));
        around
            .min_by_key(|node| node.range().size())
            .is_some_and(|node| {
                !node
                    .child_nodes()
                    .any(|part| part.is(Kind::Begin) && part.range().contains(range))
            })
    }
}

fn heredocs<'a>(cx: &Cx<'a>) -> Vec<(Node<'a>, Range<'a>)> {
    let nodes = cx.root.into_iter().flat_map(Node::each_node);
    nodes
        .filter(|node| node.is_any_str())
        .filter_map(|node| Some((node, node.loc(LocKey::HeredocBody)?)))
        .collect()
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
                .heredocs
                .iter()
                .find(|(_, body)| (body.first_line()..body.last_line()).contains(&number));
            if heredoc.is_some() && cx.config.truthy("AllowInHeredoc") {
                continue;
            }
            let start = cx.src.line_start(number);
            let range = cx.range(start + kept.char_len(), start + line.char_len());
            let is_text = self.is_text(range);
            cx.add(range, "Trailing whitespace detected.", |fix| {
                if is_text {
                    return;
                }
                let Some(&(node, body)) = heredoc else {
                    fix.remove(range);
                    return;
                };
                let level = indent_level(body.source());
                let around = with_surrounding_space(range, Space::BOTH).source();
                let whole_line = around.starts_with('\n') && around.ends_with('\n');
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
