use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["require", "require_relative"],
    autocorrect: true,
    make: |_| Box::new(RedundantFileExtensionInRequire),
    ..CopDef::new("Style/RedundantFileExtensionInRequire")
};

struct RedundantFileExtensionInRequire;

impl<'a> Cop<'a> for RedundantFileExtensionInRequire {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.receiver().is_some() {
            return;
        }
        let &[name] = node.arguments().as_slice() else {
            return;
        };
        let is_ruby_file = |path: &[u8]| path.ends_with(b".rb");
        if !name.is(Kind::Str) || !name.child(0).bytes().is_some_and(is_ruby_file) {
            return;
        }
        let end = name.end_pos();
        let extension = cx.range(end.saturating_sub(4), end.saturating_sub(1));
        let path = name.range().with_end(extension.begin_pos());
        if !path.source().ends_with('\\') {
            let message = "Redundant `.rb` file extension detected.";
            cx.add(extension, message, |fix| fix.remove(extension));
        }
    }
}
