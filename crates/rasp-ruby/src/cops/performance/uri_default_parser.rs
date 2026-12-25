use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["new"],
    autocorrect: true,
    make: |_| Box::new(UriDefaultParser),
    ..CopDef::new("Performance/UriDefaultParser")
};

crate::patterns! {
    NEW = r"(send (const (const ${nil? cbase} :URI) :Parser) :new)";
}

struct UriDefaultParser;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let found = NEW.captures(node)?;
    let colons = found[0].node().map_or("", |_| "::");
    let better = format!("{colons}URI::DEFAULT_PARSER");
    cx.add(
        node,
        format!("Use `{better}` instead of `{colons}URI::Parser.new`."),
        |fix| fix.replace(node, &better),
    );
    Some(())
}

impl<'a> Cop<'a> for UriDefaultParser {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
