use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, RubyStr, is_space};
use std::cell::LazyCell;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(LineContinuationSpacing),
    ..CopDef::new("Layout/LineContinuationSpacing")
};

struct LineContinuationSpacing;

fn is_ignored_literal(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Array => node.is_percent_literal(),
        Kind::Str | Kind::Dstr => {
            node.loc_begin().is_some()
                || node
                    .parent()
                    .is_some_and(|parent| parent.is_any(&[Kind::Regexp, Kind::Xstr]))
        }
        Kind::Gvar => node.source() == "$\\",
        _ => false,
    }
}

fn ignored_ranges<'a>(cx: &Cx<'a>) -> Vec<Range<'a>> {
    let nodes = cx.root.into_iter().flat_map(Node::each_node);
    let literals = nodes.filter_map(|node| {
        let is_text = node.is_any(&[Kind::Str, Kind::Dstr]);
        node.loc(LocKey::HeredocBody)
            .filter(|_| is_text)
            .or_else(|| is_ignored_literal(node).then(|| node.range()))
    });
    literals
        .chain(cx.comments.iter().map(|comment| comment.range))
        .collect()
}

impl<'a> Cop<'a> for LineContinuationSpacing {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        if !cx.src.raw.contains('\\') {
            return;
        }
        let last_line = cx
            .lexed_tokens()
            .last()
            .map_or(cx.line_count(), |token| cx.token_line(token));
        let (wanted, message) = if cx.is_style("no_space") {
            (0, "Use zero spaces in front of backslash.")
        } else {
            (1, "Use one space in front of backslash.")
        };
        let ignored = LazyCell::new(|| ignored_ranges(cx));
        for (number, line) in (1..=last_line).zip(cx.src.raw.split_inclusive('\n')) {
            let text = line.strip_suffix('\n').unwrap_or(line);
            let Some(before) = text.strip_suffix('\\') else {
                continue;
            };
            let spaces = before.len() - before.trim_end_matches(is_space).len();
            if spaces == wanted {
                continue;
            }
            let end = cx.src.line_start(number) + line.char_len() - 1;
            let range = cx.range(end.saturating_sub(spaces + 1), end);
            if !ignored.iter().any(|literal| literal.contains(range)) {
                cx.add(range, message, |fix| {
                    fix.replace(range, format!("{}\\", " ".repeat(wanted)));
                });
            }
        }
    }
}
