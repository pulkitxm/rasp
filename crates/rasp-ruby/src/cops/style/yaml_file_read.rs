use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["load", "safe_load", "parse"],
    autocorrect: true,
    make: |_| Box::new(YAMLFileRead),
    ..CopDef::new("Style/YAMLFileRead")
};

struct YAMLFileRead;

fn read_path(node: Node<'_>) -> Option<Node<'_>> {
    let read = node.first_argument().filter(|read| {
        read.is(Kind::Send)
            && read.is_method("read")
            && read.child_count() == 3
            && read.receiver().is_some_and(|n| n.is_global_const("File"))
    })?;
    node.receiver()
        .filter(|n| n.is_global_const("YAML"))
        .and_then(|_| read.first_argument())
}

impl<'a> Cop<'a> for YAMLFileRead {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_method("safe_load") && cx.ruby <= 27 {
            return;
        }
        let (Some(path), Some(selector)) = (read_path(node), node.loc_selector()) else {
            return;
        };
        let mut arguments = vec![path.source()];
        arguments.extend(node.arguments().into_iter().skip(1).map(Node::source));
        let prefer = format!("{}_file({})", node.method_name(), arguments.join(", "));
        let range = selector.join(node.range().end());
        let message = format!("Use `{prefer}` instead.");
        cx.add(range, message, |fix| fix.replace(range, &prefer));
    }
}
