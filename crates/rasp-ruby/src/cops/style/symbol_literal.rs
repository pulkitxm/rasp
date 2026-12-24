use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Sym],
    autocorrect: true,
    make: |_| Box::new(SymbolLiteral),
    ..CopDef::new("Style/SymbolLiteral")
};

struct SymbolLiteral;

crate::regexes! {
    QUOTED_WORD = r#"\A:["'][A-Za-z_]\w*["']\z"#;
}

impl<'a> Cop<'a> for SymbolLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let source = node.source();
        if source.ends_with(['"', '\'']) && QUOTED_WORD.is_match(source) {
            let message = "Do not use strings for word-like symbol literals.";
            cx.add(node, message, |fix| {
                fix.replace(node, source.replace(['"', '\''], ""));
            });
        }
    }
}
