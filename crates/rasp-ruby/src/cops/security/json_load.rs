use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["load", "restore"],
    autocorrect: true,
    make: |_| Box::new(JsonLoad),
    ..CopDef::new("Security/JSONLoad")
};

struct JsonLoad;

fn is_create_additions(node: Node<'_>) -> bool {
    node.is(Kind::Pair)
        && node
            .key()
            .is_some_and(|key| key.is(Kind::Sym) && key.sym(0) == Some("create_additions"))
}

fn is_insecure(arguments: &[Node<'_>]) -> bool {
    matches!(arguments, [_, options] if options.is(Kind::Hash))
        || arguments
            .last()
            .is_some_and(|last| !last.each_node().any(is_create_additions))
}

impl<'a> Cop<'a> for JsonLoad {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.receiver().is_some_and(|r| r.is_global_const("JSON"))
            && is_insecure(&node.arguments())
            && let Some(selector) = node.loc_selector()
        {
            let message = format!("Prefer `JSON.parse` over `JSON.{}`.", node.method_name());
            cx.add(selector, message, |fix| fix.replace(selector, "parse"));
        }
    }
}
