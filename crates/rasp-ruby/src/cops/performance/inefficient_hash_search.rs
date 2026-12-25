use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["include?"],
    autocorrect: true,
    make: |_| Box::new(InefficientHashSearch),
    ..CopDef::new("Performance/InefficientHashSearch")
};

crate::patterns! {
    INCLUDE = r"(call (call $_ ${:keys :values}) :include? $_)";
}

struct InefficientHashSearch;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let found = INCLUDE.captures(node)?;
    let (hash, current) = (found[0].node()?, found[1].sym());
    let argument = found[2].node()?;
    let config = cx.all.for_enabled_cop("Style/PreferredHashMethods");
    let better = match (config.str("EnforcedStyle") == Some("long"), current) {
        (true, "keys") => "has_key?",
        (true, _) => "has_value?",
        (false, "keys") => "key?",
        (false, _) => "value?",
    };
    let dot = node.receiver()?.loc_dot()?.source();
    cx.add(
        node,
        format!("Use `#{better}` instead of `#{current}.include?`."),
        |fix| {
            let (hash, argument) = (hash.source(), argument.source());
            fix.replace(node, format!("{hash}{dot}{better}({argument})"));
        },
    );
    Some(())
}

impl<'a> Cop<'a> for InefficientHashSearch {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
