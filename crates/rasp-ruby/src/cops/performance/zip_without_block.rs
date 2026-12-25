use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["map", "collect"],
    autocorrect: true,
    make: |_| Box::new(ZipWithoutBlock),
    ..CopDef::new("Performance/ZipWithoutBlock")
};

crate::patterns! {
    WRAPPING = r"{(block (call !nil? {:map :collect}) (args (arg _)) (array (lvar _))) (numblock (call !nil? {:map :collect}) 1 (array (lvar _))) (itblock (call !nil? {:map :collect}) :it (array (lvar _)))}";
}

struct ZipWithoutBlock;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let block = node.parent().filter(|parent| WRAPPING.matches(*parent))?;
    let range = node.loc_selector()?.join(block.loc_end()?);
    let message = "Use `zip` without a block argument instead.";
    cx.add(range, message, |fix| fix.replace(range, "zip"));
    Some(())
}

impl<'a> Cop<'a> for ZipWithoutBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
