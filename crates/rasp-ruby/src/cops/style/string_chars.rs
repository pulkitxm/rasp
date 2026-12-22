use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend, Kind::Send],
    methods: &["split"],
    autocorrect: true,
    make: |_| Box::new(StringChars),
    ..CopDef::new("Style/StringChars")
};

struct StringChars;

impl<'a> Cop<'a> for StringChars {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_bad = node.child_count() == 3
            && node
                .first_argument()
                .is_some_and(|argument| ["//", "''", "\"\""].contains(&argument.source()));
        if let Some(selector) = node.loc_selector().filter(|_| is_bad) {
            let range = selector.join(node.range().end());
            let message = format!("Use `chars` instead of `{}`.", range.source());
            cx.add(range, message, |fix| fix.replace(range, "chars"));
        }
    }
}
