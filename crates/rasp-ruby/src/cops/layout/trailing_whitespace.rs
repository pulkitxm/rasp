use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Dstr, Kind::Xstr],
    autocorrect: true,
    make: |cx| {
        Box::new(TrailingWhitespace {
            heredocs: heredocs(cx),
        })
    },
    ..CopDef::new("Layout/TrailingWhitespace")
};

struct TrailingWhitespace<'a> {
    heredocs: Vec<(Node<'a>, Range<'a>)>,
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

fn indent_level(text: &str) -> usize {
    text.split_inclusive('\n')
        .filter(|line| !(line.is_blank() && line.ends_with('\n')))
        .map(RubyStr::indentation)
        .min()
        .unwrap_or(0)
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
            cx.add(range, "Trailing whitespace detected.", |fix| {
                let Some(&(node, body)) = heredoc else {
                    fix.remove(range);
                    return;
                };
                let level = indent_level(body.source());
                let around = with_surrounding_space(range, Space::BOTH).source();
                let whole_line = around.starts_with('\n') && around.ends_with('\n');
                if whole_line && range.size() <= level {
                    fix.remove(range);
                } else if !node.source().ends_with('\'') {
                    let begin = range.begin_pos() + if whole_line { level } else { 0 };
                    fix.wrap(cx.range(begin, range.end_pos()), "#{'", "'}");
                }
            });
        }
    }
}
