use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::{Space, is_blank, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    incompatible: &["Style/BlockDelimiters", "Style/SymbolProc"],
    make: |_| Box::new(SpaceBeforeBlockBraces),
    ..CopDef::new("Layout/SpaceBeforeBlockBraces")
};

struct SpaceBeforeBlockBraces;

fn before_line_continuation(range: Range<'_>) -> Option<Range<'_>> {
    let mut begin = range.begin_pos();
    if range.src.char_before(begin) != Some('\\') {
        return None;
    }
    while range
        .src
        .char_before(begin)
        .is_some_and(|c| is_blank(c) || c == '\\')
    {
        begin -= 1;
    }
    Some(range.with_begin(begin))
}

impl<'a> Cop<'a> for SpaceBeforeBlockBraces {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(open), Some(close)) = (node.loc_begin(), node.loc_end()) else {
            return;
        };
        let delimiters = cx.all.for_cop("Style/BlockDelimiters");
        let has_conflict = delimiters.str("EnforcedStyle") == Some("line_count_based")
            && cx.is_style("no_space")
            && node.is_multiline();
        if node.is_keywords() || has_conflict {
            return;
        }
        let begin = with_surrounding_space(open, Space::LEFT).begin_pos();
        let is_spaced = begin < open.begin_pos();
        let empty_style = cx.config.str("EnforcedStyleForEmptyBraces");
        let style = empty_style
            .filter(|_| open.end_pos() == close.begin_pos())
            .unwrap_or_else(|| cx.style());
        if is_spaced == (style == "space") {
            return;
        }
        if !is_spaced {
            cx.add(open, "Space missing to the left of {.", |fix| {
                fix.insert_before(open, " ");
            });
            return;
        }
        let space = cx.range(begin, open.begin_pos());
        cx.add(space, "Space detected to the left of {.", |fix| {
            if !space.source().contains('\n') {
                fix.remove(space);
            } else if let Some(range) = before_line_continuation(space) {
                fix.remove(range);
            }
        });
    }
}
