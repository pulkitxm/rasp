use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::select_by::Filter;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["select", "filter", "find_all", "reject"],
    autocorrect: true,
    make: |_| Box::new(SelectByKind),
    ..CopDef::new("Style/SelectByKind")
};

struct SelectByKind;

impl<'a> Cop<'a> for SelectByKind {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(filter) = Filter::of(node) else {
            return;
        };
        let check = filter.check;
        let is_class_check = check.is(Kind::Send)
            && check.is_method_in(&["is_a?", "kind_of?"])
            && check.child_count() == 3
            && check.receiver().is_some_and(|n| filter.is_variable(n));
        if let Some(class) = check.first_argument().filter(|_| is_class_check) {
            let method = filter.grep();
            let message = format!(
                "Prefer `{method}` to `{}` with a kind check.",
                node.method_name()
            );
            cx.add(filter.block, message, |fix| {
                if !filter.is_using_variable(class) {
                    filter.replace(fix, &format!("{method}({})", class.source()));
                }
            });
        }
    }
}
