use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;
use crate::util::contents_range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Xstr, Kind::Array],
    autocorrect: true,
    make: |_| Box::new(SpaceInsidePercentLiteralDelimiters),
    ..CopDef::new("Layout/SpaceInsidePercentLiteralDelimiters")
};

struct SpaceInsidePercentLiteralDelimiters;

impl<'a> Cop<'a> for SpaceInsidePercentLiteralDelimiters {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let kinds = if node.is(Kind::Xstr) { "x" } else { "iIwW" };
        let Some(contents) = contents_range(node).filter(|_| node.is_percent_literal_of(kinds))
        else {
            return;
        };
        let forbid = |begin: usize, end: usize| {
            let range = cx.range(begin, end);
            if !range.is_empty() {
                cx.add(
                    range,
                    "Do not use spaces inside percent literal delimiters.",
                    |fix| fix.remove(range),
                );
            }
        };
        let (begin, end, text) = (contents.begin_pos(), contents.end_pos(), contents.source());
        if text.strip_ws().is_empty() {
            forbid(begin, end);
        }
        if !node.is_single_line() {
            return;
        }
        forbid(
            begin,
            begin + text.len() - text.trim_start_matches(' ').len(),
        );
        let kept = text.trim_end_matches(' ');
        let escaped = usize::from(kept.ends_with('\\'));
        let trailing = (text.len() - kept.len()).saturating_sub(escaped);
        forbid(end - trailing, end);
    }
}
