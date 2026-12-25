use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["compact"],
    min_ruby: 27,
    autocorrect: true,
    make: |_| Box::new(MapCompact),
    ..CopDef::new("Performance/MapCompact")
};

crate::patterns! {
    CANDIDATE = r"{(call $(call _ {:map :collect} (block_pass (sym _))) _) (call (block $(call _ {:map :collect}) (args ...) _) _)}";
}

struct MapCompact;

fn removed<'a>(node: Node<'a>, map: Range<'a>, compact: Range<'a>) -> Option<Range<'a>> {
    let next = node.parent().filter(|next| next.is_dot())?;
    next.loc_selector()?;
    let is_own_line =
        node.is_multiline() && compact.line() != map.line() && compact.line() != next.last_line();
    is_own_line.then(|| by_whole_lines(compact, true))
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let map = CANDIDATE.captures(node)?[0].node()?.loc_selector()?;
    let (compact, dot) = (node.loc_selector()?, node.loc_dot()?);
    cx.add(map.join(compact), "Use `filter_map` instead.", |fix| {
        fix.replace(map, "filter_map");
        if let Some(lines) = removed(node, map, compact) {
            fix.remove(lines);
        } else {
            fix.remove(dot);
            fix.remove(compact);
        }
    });
    Some(())
}

impl<'a> Cop<'a> for MapCompact {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
