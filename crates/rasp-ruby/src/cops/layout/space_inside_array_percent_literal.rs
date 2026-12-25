use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::contents_range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Array],
    autocorrect: true,
    make: |_| Box::new(SpaceInsideArrayPercentLiteral),
    ..CopDef::new("Layout/SpaceInsideArrayPercentLiteral")
};

crate::regexes! {
    SPACES = r"(?:[^\s\\](?:\\ )*)( {2,})(?=\S)";
}

struct SpaceInsideArrayPercentLiteral;

impl<'a> Cop<'a> for SpaceInsideArrayPercentLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(contents) = contents_range(node).filter(|_| node.is_percent_literal_of("iIwW"))
        else {
            return;
        };
        let offset = cx.src.byte(contents.begin_pos());
        for spaces in SPACES
            .captures_iter(contents.source())
            .filter_map(|c| c.get(1))
        {
            let range = cx.range(
                cx.src.char_pos(offset + spaces.start()),
                cx.src.char_pos(offset + spaces.end()),
            );
            cx.add(
                range,
                "Use only a single space inside array percent literal.",
                |fix| fix.replace(range, " "),
            );
        }
    }
}
