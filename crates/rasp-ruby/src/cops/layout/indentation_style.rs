use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::source::{Range, RubyStr, is_space};
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(IndentationStyle),
    ..CopDef::new("Layout/IndentationStyle")
};

struct IndentationStyle;

fn string_range(node: Node<'_>) -> Option<Range<'_>> {
    if let (Some(body), Some(end)) = (node.loc(LocKey::HeredocBody), node.loc(LocKey::HeredocEnd)) {
        return Some(body.join(end.begin()));
    }
    node.loc_begin().map(|_| node.range())
}

impl<'a> Cop<'a> for IndentationStyle {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let forbids_tabs = cx.is_style("spaces");
        let message = if forbids_tabs {
            "Tab detected in indentation."
        } else {
            "Space detected in indentation."
        };
        let nodes = cx.root.into_iter().flat_map(Node::each_node);
        let strings: Vec<_> = nodes
            .filter(|node| node.is_any_str())
            .filter_map(string_range)
            .collect();
        for (number, line) in cx.lines() {
            let length = if forbids_tabs {
                let indentation = &line[..line.len() - line.trim_start_matches(is_space).len()];
                indentation.rfind('\t').map_or(0, |last| last + 1)
            } else {
                line.len() - line.trim_start_matches(' ').len()
            };
            let start = cx.src.line_start(number);
            let range = cx.range(start, start + length);
            if range.is_empty() || strings.iter().any(|string| string.contains(range)) {
                continue;
            }
            cx.add(range, message, |fix| {
                let width = cx.indentation_width();
                if forbids_tabs {
                    fix.replace(range, range.source().replace('\t', &spaces(width)));
                } else if let Some(count) = range.source().char_len().checked_div(width) {
                    fix.replace(range, "\t".repeat(count));
                } else {
                    cx.abort();
                }
            });
        }
    }
}
